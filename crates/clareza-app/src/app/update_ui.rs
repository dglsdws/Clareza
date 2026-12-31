//! Notice that there is a new version. Clareza only reads the number of the
//! latest one from its site: it sends nothing, and whoever wants the new
//! version downloads it from the page and installs it over this one.

use std::io::Read;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use clareza_core::help;
use clareza_i18n::t;
use eframe::egui::{self, RichText, Ui, vec2};
use egui_phosphor::regular as icon;
use jiff::civil::Date;
use serde::Deserialize;

use super::ClarezaApp;
use super::background::{Job, Poll};
use super::settings_ui::{grid, heading};
use crate::prefs::CheckUpdates;
use crate::{session, theme};

const INSTALLED: &str = env!("CARGO_PKG_VERSION");
/// The real file has less than 100 bytes.
const MAX_BYTES: u64 = 4096;
/// In all, with a slow or blocked connection.
const PATIENCE: Duration = Duration::from_secs(20);

/// `CLAREZA_SITE` swaps the site for another one or for a folder, to see the
/// notice before publishing a version.
fn site() -> String {
    let mut site = std::env::var("CLAREZA_SITE").unwrap_or_else(|_| help::SITE.to_owned());
    if !site.ends_with('/') {
        site.push('/');
    }
    site
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Found {
    /// This one is the latest.
    Current,
    Newer(String),
    /// No internet, site blocked or strange answer.
    Failed,
}

#[derive(Default)]
pub(super) struct Updates {
    job: Option<Job<Found>>,
    /// It already ran, or decided not to, when the program opened.
    started: bool,
    found: Option<Found>,
    /// "Not now" on the notice: quiet until the program opens again.
    hidden: bool,
}

#[derive(Deserialize)]
struct Latest {
    version: String,
}

/// `1.2.0` and `1.2.0-rc1`, which comes before `1.2.0`: numbers, whether it is
/// final, and the name and number of the early one.
fn version(text: &str) -> Option<([u32; 3], bool, &str, u32)> {
    let number = |t: &str| {
        let digits = t.bytes().all(|b| b.is_ascii_digit());
        digits.then(|| t.parse::<u32>().ok()).flatten()
    };
    let (numbers, early) = match text.split_once('-') {
        Some((n, early)) => (n, Some(early)),
        None => (text, None),
    };
    let mut parts = numbers.split('.').map(number);
    let v = [parts.next()??, parts.next()??, parts.next()??];
    if parts.next().is_some() {
        return None;
    }
    let Some(early) = early else {
        return Some((v, true, "", 0));
    };
    let name = early.trim_end_matches(|c: char| c.is_ascii_digit());
    let known = ["alpha", "beta", "rc"].contains(&name);
    known.then_some((v, false, name, number(&early[name.len()..])?))
}

fn compare(installed: &str, answer: &str) -> Found {
    let latest = serde_json::from_str::<Latest>(answer).ok();
    let latest = latest.as_ref().map(|l| l.version.trim());
    match (version(installed), latest.and_then(version), latest) {
        (Some(a), Some(b), Some(name)) if b > a => Found::Newer(name.to_owned()),
        (Some(_), Some(_), _) => Found::Current,
        _ => Found::Failed,
    }
}

fn read(site: &str) -> Option<String> {
    let address = format!("{site}version.json");
    let source: Box<dyn Read> = if site.starts_with("http") {
        Box::new(get(&address)?)
    } else {
        Box::new(std::fs::File::open(address).ok()?)
    };
    let mut bytes = Vec::new();
    source.take(MAX_BYTES + 1).read_to_end(&mut bytes).ok()?;
    let small = bytes.len() as u64 <= MAX_BYTES;
    small.then(|| String::from_utf8(bytes).ok()).flatten()
}

/// Asks for a page, with nothing about who asks.
///
/// `ring` does not protect against the computers of the future, which matters
/// for secrets that someone records today. The number of a version is not one.
#[expect(deprecated)]
fn get(address: &str) -> Option<impl Read + use<>> {
    let tls = ureq::tls::TlsConfig::builder()
        .unversioned_rustls_crypto_provider(Arc::new(rustls::crypto::ring::default_provider()))
        .root_certs(ureq::tls::RootCerts::PlatformVerifier)
        .build();
    let agent = ureq::Agent::config_builder()
        .tls_config(tls)
        // A redirect cannot take it to an open connection.
        .https_only(address.starts_with("https:"))
        .timeout_global(Some(PATIENCE))
        .user_agent("Clareza")
        .build()
        .new_agent();
    let answer = agent.get(address).call().ok()?;
    Some(answer.into_body().into_reader())
}

fn is_due(when: CheckUpdates, last: Option<Date>, today: Date) -> bool {
    match when {
        CheckUpdates::OnOpen => true,
        // Different and not earlier: a clock that was ahead does not leave
        // the check stopped.
        CheckUpdates::Daily => last != Some(today),
        CheckUpdates::Never => false,
    }
}

impl ClarezaApp {
    /// Once per opening, according to the settings.
    pub(super) fn watch_updates(&mut self, ctx: &egui::Context) {
        if !self.updates.started {
            self.updates.started = true;
            let u = &self.prefs.updates;
            let last = u.last.as_deref().and_then(|d| d.parse().ok());
            if is_due(u.when, last, session::today()) {
                self.check_updates(ctx);
            }
        }
        if let Some(job) = &self.updates.job {
            let found = match job.poll() {
                Poll::Ready(f) => f,
                Poll::Waiting => return,
                Poll::Crashed => Found::Failed,
            };
            self.updates.job = None;
            if found != Found::Failed {
                self.prefs.updates.last = Some(session::today().to_string());
            }
            self.updates.found = Some(found);
        }
        self.update_notice(ctx);
    }

    fn check_updates(&mut self, ctx: &egui::Context) {
        let site = site();
        self.updates.job = Some(Job::start(ctx, move || {
            read(&site).map_or(Found::Failed, |a| compare(INSTALLED, &a))
        }));
    }

    fn update_notice(&mut self, ctx: &egui::Context) {
        let Some(Found::Newer(new)) = &self.updates.found else {
            return;
        };
        if self.updates.hidden {
            return;
        }
        let new = new.clone();
        let corner = self.viewport_rect.right_bottom() - vec2(12.0, 12.0);
        egui::Area::new(egui::Id::unique("clareza-update"))
            .order(egui::Order::Middle)
            .pivot(egui::Align2::RIGHT_BOTTOM)
            .fixed_pos(corner)
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_max_width(320.0);
                    let title = t!("update-available", version = new);
                    ui.label(RichText::new(title).strong());
                    let note = t!("update-installed", version = INSTALLED);
                    ui.label(RichText::new(note).small().color(theme::text_dim()));
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        if download_button(ui) || ui.button(t!("update-later")).clicked() {
                            self.updates.hidden = true;
                        }
                    });
                });
            });
    }

    pub(super) fn updates_page(&mut self, ui: &mut Ui) {
        heading(ui, t!("settings-updates"), t!("settings-updates-note"));
        let name = |w| match w {
            CheckUpdates::OnOpen => t!("settings-updates-open"),
            CheckUpdates::Daily => t!("settings-updates-daily"),
            CheckUpdates::Never => t!("settings-updates-never"),
        };
        let when = &mut self.prefs.updates.when;
        grid(ui, "settings_updates", |ui| {
            ui.label(t!("settings-updates-when"));
            egui::ComboBox::from_id_salt("settings_updates_when")
                .width(270.0)
                .selected_text(name(*when))
                .show_ui(ui, |ui| {
                    for w in CheckUpdates::ALL {
                        ui.selectable_value(when, w, name(w));
                    }
                });
            ui.end_row();
            ui.label(t!("settings-updates-installed"));
            ui.label(INSTALLED);
            ui.end_row();
        });
        ui.add_space(12.0);
        let checking = self.updates.job.is_some();
        ui.horizontal(|ui| {
            let text = format!("{}  {}", icon::ARROWS_CLOCKWISE, t!("settings-updates-now"));
            if ui.add_enabled(!checking, egui::Button::new(text)).clicked() {
                self.updates.found = None;
                self.updates.hidden = true;
                self.check_updates(ui.ctx());
            }
            match &self.updates.found {
                _ if checking => {
                    ui.spinner();
                }
                Some(Found::Current) => {
                    ui.colored_label(theme::ok(), t!("update-current"));
                }
                Some(Found::Newer(v)) => {
                    ui.label(RichText::new(t!("update-available", version = v)).strong());
                    download_button(ui);
                }
                Some(Found::Failed) => {
                    ui.colored_label(theme::warn(), t!("update-failed"));
                }
                None => {}
            }
        });
        ui.add_space(8.0);
        let how = RichText::new(t!("settings-updates-how")).small();
        ui.label(how.color(theme::text_dim()));
    }
}

fn download_button(ui: &mut Ui) -> bool {
    let text = format!("{}  {}", icon::DOWNLOAD_SIMPLE, t!("update-download"));
    let clicked = ui.button(text).clicked();
    if clicked {
        // Only this page: the answer of the site does not choose what opens.
        super::report_ui::open_file(Path::new(&help::Page::Install.address()));
    }
    clicked
}

#[cfg(test)]
#[path = "update_ui_tests.rs"]
mod tests;
