//! `clareza.window`: a window that the script opens and from which it waits for
//! the answer. The blocks are those of [`super::content_ui`], and the footer
//! says whose it is, so it cannot pass for one of the program's.

use clareza_core::work::By;
use clareza_i18n::t;
use std::time::Instant;

use clareza_core::actions::{Change, Pick, Target};
use eframe::egui::{self, Align, Layout, RichText, vec2};
use egui_phosphor::regular as icon;
use serde_json::Value;

use super::ClarezaApp;
use super::content_ui::{Content, Did, Fields, Press};
use super::script_ui::Answer;
use crate::theme;

/// What the script receives when the user presses the main button.
const OK: &str = "ok";
const TITLE: usize = 80;

pub(super) struct Ask {
    title: String,
    content: Content,
    fields: Fields,
    /// The main button, if there is one.
    ok: Option<String>,
    cancel: String,
    /// Empty while the script works with the answer. The window stays visible:
    /// the next one is usually the same, with other data.
    reply: Option<Answer>,
    /// When the window appeared.
    since: Instant,
}

impl Ask {
    fn read(args: &Value) -> Result<Self, String> {
        let known = ["title", "content", "ok", "cancel"];
        let none = serde_json::Map::new();
        let map = match args {
            Value::Object(o) => o,
            Value::Null => &none,
            _ => {
                return Err(t!("ask-table").into());
            }
        };
        if let Some(k) = map.keys().find(|k| !known.contains(&&***k)) {
            return Err(t!(
                "content-has-keys",
                at = "clareza.window",
                key = k,
                names = known.join(", ")
            ));
        }
        let text = |key: &str, default: &str| match map.get(key) {
            None | Some(Value::Null) => Ok(default.to_owned()),
            Some(Value::String(s)) if !s.trim().is_empty() => {
                Ok(s.trim().chars().take(TITLE).collect())
            }
            Some(_) => Err(t!("content-text", at = "clareza.window", key = key)),
        };
        let content = Content::read(map.get("content").unwrap_or(&Value::Array(Vec::new())))
            .map_err(|e| format!("clareza.window: {e}"))?;
        Ok(Self {
            title: text("title", "Script")?,
            fields: content.fields(&Fields::new(), false),
            content,
            ok: match map.get("ok") {
                Some(Value::Bool(false)) => None,
                _ => Some(text("ok", "OK")?),
            },
            cancel: text("cancel", t!("cancel"))?,
            reply: None,
            since: Instant::now(),
        })
    }

    pub fn is_waiting(&self) -> bool {
        self.reply.is_some()
    }

    fn answer(&mut self, press: Option<&Press>) {
        if let Some(reply) = self.reply.take() {
            let value = press.map_or(Value::Null, |p| Value::Object(p.args(&self.fields)));
            let _ = reply.send(Ok(value));
        }
    }
}

impl ClarezaApp {
    /// A script asked for a window.
    pub(super) fn open_ask(&mut self, args: &Value, reply: Answer) {
        let by = self.project.work.by;
        let ask = match by {
            By::Ai | By::AiScript => Err(t!("ask-from-ai").into()),
            By::Script | By::Extension => Ask::read(args),
        };
        match ask {
            Err(e) => {
                let _ = reply.send(Err(e));
            }
            Ok(mut ask) => {
                ask.reply = Some(reply);
                self.script.ask = Some(ask);
            }
        }
    }

    pub(super) fn ask_window(&mut self, ctx: &egui::Context) {
        let Some(mut ask) = self.script.ask.take() else {
            return;
        };
        let owner = match self.project.work.by {
            By::Extension => t!(
                "window-from-extension",
                name = self.extensions.running_name()
            ),
            _ => t!("window-from-script").to_owned(),
        };
        let mut open = true;
        let mut did = Did::default();
        let waiting = ask.is_waiting();
        let mut closed = false;
        let width = if ask.content.has_table() {
            640.0
        } else {
            440.0
        };
        let screen = ctx.content_rect();
        // With a table, the user chooses the height; without one, the window
        // has the height of its contents.
        let tall = ask.content.has_table();
        egui::Window::new(format!("{}  {}", icon::PUZZLE_PIECE, ask.title))
            .id(egui::Id::unique(("clareza-script-ask", tall)))
            .open(&mut open)
            .collapsible(false)
            .default_width(width)
            .min_width(280.0)
            .resizable([true, tall])
            .max_height(screen.height() - 120.0)
            .default_pos(screen.center() - vec2(width / 2.0, 200.0))
            .show(ctx, |ui| {
                let foot = |ui: &mut egui::Ui, did: &mut Did| {
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(owner).small().color(theme::text_dim()));
                        if !waiting {
                            ui.add(egui::Spinner::new().size(12.0));
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if let Some(ok) = &ask.ok {
                                let ok = egui::Button::new(RichText::new(ok).strong());
                                did.enter |= ui.add_enabled(waiting, ok).clicked();
                            }
                            closed = ui.button(&ask.cancel).clicked();
                        });
                    });
                };
                if tall {
                    egui::Panel::bottom("ask-buttons").show(ui, |ui| foot(ui, &mut did));
                    egui::CentralPanel::no_frame().show(ui, |ui| {
                        (ask.content).show(ui, &mut ask.fields, waiting, &mut did);
                    });
                } else {
                    let room = (screen.height() - 220.0).max(120.0);
                    egui::ScrollArea::vertical()
                        .max_height(room)
                        .min_scrolled_height(room)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            (ask.content).show_inline(ui, &mut ask.fields, waiting, &mut did);
                        });
                    ui.separator();
                    foot(ui, &mut did);
                }
            });
        if let Some(e) = did.show.take() {
            self.show_element(e);
        }
        if did.press.is_none() && did.enter && ask.ok.is_some() {
            did.press = Some(Press {
                action: OK.into(),
                value: Value::Null,
            });
        }
        self.script.ask = Some(ask);
        if let Some(p) = &did.press {
            self.answer_ask(Some(p));
        } else if closed || !open {
            if waiting {
                self.answer_ask(None);
            } else {
                // The script is working: closing means giving up on it.
                self.script.stop();
            }
        }
    }

    /// Responds to the script. Without a button, the user closed the window,
    /// and it disappears.
    pub(super) fn answer_ask(&mut self, press: Option<&Press>) {
        let Some(ask) = &mut self.script.ask else {
            return;
        };
        let time = ask.since.elapsed();
        ask.answer(press);
        if press.is_none() {
            self.script.ask = None;
        }
        self.script.waited(time);
    }

    /// A click on an element in a table.
    pub(super) fn show_element(&mut self, element: clareza_core::actions::ElementRef) {
        self.run(Change::Select {
            target: Target::Refs(vec![element]),
            pick: Pick::Replace,
            primary: None,
        });
        self.run(Change::Frame(Some(Target::Selection)));
    }
}

#[cfg(test)]
#[path = "ask_ui_tests.rs"]
mod tests;
