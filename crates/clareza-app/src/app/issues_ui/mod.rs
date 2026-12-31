//! Project issues: list with filters, details (fields, views, comments) and
//! exchange through BCF files.

mod bcf;
mod detail;

use clareza_core::actions::{Change, Place};
use clareza_core::bench::issue_note;
use clareza_core::issues::{matches_text, open_issues};
use clareza_i18n::{t, text};
use std::collections::{BTreeSet, HashMap, VecDeque};

use clareza_bcf::{Topic, Version};
use clareza_core::draft::Picture;
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, FontId, Layout, Popup, Rect, RichText, Sense,
    Stroke, Ui, vec2,
};
use eframe::egui_wgpu::RenderState;
use egui_phosphor::regular as icon;

use super::ClarezaApp;
use super::issue_draft::OpenDraft;
use super::navigator::empty_state;
use crate::colorize::ColorMode;
use crate::dock::Pane;
use crate::issues::{
    self, Imported, Issue, PRIORITIES, STATUSES, due_text, is_closed, is_late, priority_label,
    status_label,
};
use crate::measure::MeasureState;
use crate::session;
use crate::theme;

const AUTHOR_KEY: &str = "clareza-author";
const CARD_H: f32 = 64.0;
const THUMB: egui::Vec2 = vec2(80.0, 50.0);
/// Thumbnails kept on the GPU.
const MAX_THUMBS: usize = 300;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Show {
    #[default]
    Open,
    Closed,
    All,
}

/// Image on the GPU (`None`: it could not be read).
type Texture = Option<egui::TextureHandle>;

/// "Export BCF" window.
struct Export {
    version: Version,
    /// Only the issues that pass the panel filters.
    filtered: bool,
    result: Option<Result<String, String>>,
    warnings: Vec<String>,
}

pub(super) struct IssuesState {
    /// There are changes that the saved session does not have.
    pub dirty: bool,
    pub draft: Option<OpenDraft>,
    pub shots: VecDeque<Picture>,
    /// Images of issues that left the list before the images did (they may come
    /// back).
    pub parked: Vec<Picture>,
    pub gpu: Option<RenderState>,
    /// Issue open in the details.
    detail: Option<String>,
    /// View shown in the details.
    shown_view: usize,
    query: String,
    show: Show,
    kind: Option<String>,
    who: Option<String>,
    export: Option<Export>,
    pub(super) import: Option<Imported>,
    comment: String,
    comment_view: bool,
    /// Text of the due date and the labels being edited.
    due: String,
    labels: String,
    confirm_delete: bool,
    thumbs: HashMap<String, Texture>,
    /// Large image of the view shown: (GUID, texture).
    full: Option<(String, Texture)>,
}

/// Who is using it signs the issues and comments.
pub(super) fn load_author(storage: Option<&dyn eframe::Storage>) -> String {
    storage
        .and_then(|s| s.get_string(AUTHOR_KEY))
        .unwrap_or_default()
}

pub(super) fn save_author(me: &str, storage: &mut dyn eframe::Storage) {
    storage.set_string(AUTHOR_KEY, me.trim().to_owned());
}

impl IssuesState {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        Self {
            dirty: false,
            draft: None,
            shots: VecDeque::new(),
            parked: Vec::new(),
            gpu: cc.wgpu_render_state.clone(),
            detail: None,
            shown_view: 0,
            query: String::new(),
            show: Show::default(),
            kind: None,
            who: None,
            export: None,
            import: None,
            comment: String::new(),
            comment_view: false,
            due: String::new(),
            labels: String::new(),
            confirm_delete: false,
            thumbs: HashMap::new(),
            full: None,
        }
    }

    /// Goes back to empty (new session).
    pub fn clear(&mut self) {
        self.list_replaced();
        self.draft = None;
        self.reset_filters();
    }

    /// Session opened, or closed.
    pub fn list_replaced(&mut self) {
        self.dirty = false;
        self.shots.clear();
        self.parked.clear();
        self.thumbs.clear();
        self.full = None;
        self.open_detail(&[], None);
    }

    /// Undo or redo touched the list.
    pub fn after_undo(&mut self, list: &[Issue]) {
        self.dirty = true;
        self.shots.extend(self.parked.drain(..));
        self.thumbs.clear();
        self.full = None;
        // The window choices were about the version that is gone.
        self.import = None;
        self.confirm_delete = false;
        let open = self
            .detail
            .as_deref()
            .and_then(|g| list.iter().find(|i| i.topic.guid == g));
        let Some(i) = open else {
            self.open_detail(list, None);
            return;
        };
        let (due, labels) = (due_text(&i.topic.due), i.topic.labels.join(", "));
        let last = i.topic.viewpoints.len().saturating_sub(1);
        self.due = due;
        self.labels = labels;
        self.shown_view = self.shown_view.min(last);
    }

    /// The due dates being typed, to rewrite them when the date format changes:
    /// "05/08" must not turn from May into August.
    pub fn typed_dues(&self) -> [Option<String>; 2] {
        let draft = self.draft.as_ref().map_or("", |d| &d.draft.due);
        [&*self.due, draft].map(issues::parse_due)
    }

    pub fn rewrite_dues(&mut self, [detail, draft]: [Option<String>; 2]) {
        if let Some(due) = detail {
            self.due = due_text(&due);
        }
        if let (Some(due), Some(d)) = (draft, &mut self.draft) {
            d.draft.due = due_text(&due);
        }
    }

    pub fn reset_filters(&mut self) {
        self.query.clear();
        self.show = Show::Open;
        self.kind = None;
        self.who = None;
    }

    pub fn open_detail(&mut self, list: &[Issue], guid: Option<String>) {
        if let Some(i) = guid
            .as_deref()
            .and_then(|g| list.iter().find(|i| i.topic.guid == g))
        {
            let (due, labels) = (due_text(&i.topic.due), i.topic.labels.join(", "));
            self.due = due;
            self.labels = labels;
        }
        self.detail = guid;
        self.shown_view = 0;
        self.comment.clear();
        self.comment_view = false;
        self.confirm_delete = false;
    }

    pub fn open_export(&mut self) {
        self.export = Some(Export {
            version: Version::V2_1,
            filtered: false,
            result: None,
            warnings: Vec::new(),
        });
    }

    /// The view image changed: discards the old textures.
    pub fn forget_image(&mut self, view: &str) {
        self.thumbs.remove(view);
        if self.full.as_ref().is_some_and(|(g, _)| g == view) {
            self.full = None;
        }
    }

    /// Issues that pass the filters: newest first.
    fn filtered(&self, list: &[Issue]) -> Vec<usize> {
        let q = self.query.trim().to_lowercase();
        let mut out: Vec<usize> = (0..list.len())
            .filter(|&k| {
                let t = &list[k].topic;
                let shown = match self.show {
                    Show::Open => !is_closed(&t.status),
                    Show::Closed => is_closed(&t.status),
                    Show::All => true,
                };
                shown
                    && self.kind.as_ref().is_none_or(|x| *x == t.topic_type)
                    && self.who.as_ref().is_none_or(|x| *x == t.assigned_to)
                    && (q.is_empty() || matches_text(t, &q))
            })
            .collect();
        out.sort_by(|&a, &b| {
            let (a, b) = (&list[a].topic, &list[b].topic);
            b.created.cmp(&a.created).then(a.title.cmp(&b.title))
        });
        out
    }

    fn thumb(
        &mut self,
        list: &[Issue],
        k: usize,
        ctx: &egui::Context,
    ) -> Option<&egui::TextureHandle> {
        let v = list[k].topic.viewpoints.first()?;
        if v.snapshot.is_some() && !self.thumbs.contains_key(&v.guid) {
            if self.thumbs.len() >= MAX_THUMBS {
                self.thumbs.clear();
            }
            let t = texture(ctx, v, Some(THUMB.x as usize * 2));
            self.thumbs.insert(v.guid.clone(), t);
        }
        self.thumbs.get(&v.guid)?.as_ref()
    }
}

fn texture(
    ctx: &egui::Context,
    v: &clareza_bcf::Viewpoint,
    width: Option<usize>,
) -> Option<egui::TextureHandle> {
    let bytes = session::base64_decode(v.snapshot.as_deref()?)?;
    let (mut w, mut h, mut rgba) = session::decode_image(&bytes)?;
    if let Some(max) = width {
        (w, h, rgba) = session::thumbnail([w, h], &rgba, [0, 0, w, h], max);
    }
    Some(ctx.load_texture(
        format!("issue-{}", v.guid),
        egui::ColorImage::from_rgba_unmultiplied([w, h], &rgba),
        egui::TextureOptions::LINEAR,
    ))
}

fn issue_status_color(status: &str) -> Color32 {
    match status.to_ascii_lowercase().as_str() {
        s if is_closed(s) => theme::ok(),
        "in progress" | "inprogress" => theme::accent_text(),
        _ => theme::warn(),
    }
}

// ------------------------------------------------------------------- fields

/// List of standard values; a value from another program shows as is.
fn value_combo(
    ui: &mut Ui,
    salt: &str,
    value: &mut String,
    table: &[(&str, &'static str)],
    shown: impl Fn(&str) -> String,
) {
    egui::ComboBox::from_id_salt(salt)
        .width(125.0)
        .selected_text(shown(value))
        .show_ui(ui, |ui| {
            for (v, label) in table {
                if ui
                    .selectable_label(v.eq_ignore_ascii_case(value), text(label))
                    .clicked()
                {
                    *value = (*v).to_owned();
                }
            }
        });
}

pub(super) fn status_combo(ui: &mut Ui, salt: &str, value: &mut String) {
    value_combo(ui, salt, value, &STATUSES, |v| status_label(v).to_owned());
}

pub(super) fn priority_combo(ui: &mut Ui, salt: &str, value: &mut String) {
    value_combo(ui, salt, value, &PRIORITIES, |v| {
        priority_label(v).to_owned()
    });
}

pub(super) fn type_combo(ui: &mut Ui, salt: &str, value: &mut String, types: &[String]) {
    egui::ComboBox::from_id_salt(salt)
        .width(150.0)
        .selected_text(value.as_str())
        .show_ui(ui, |ui| {
            for t in types {
                ui.selectable_value(value, t.clone(), t);
            }
        });
}

/// Due date field with shortcuts.
pub(super) fn due_field(ui: &mut Ui, text: &mut String) -> bool {
    let bad = !text.trim().is_empty() && issues::parse_due(text).is_none();
    let mut edit = egui::TextEdit::singleline(text)
        .desired_width(92.0)
        .hint_text(session::date_hint());
    if bad {
        edit = edit.text_color(theme::error());
    }
    let mut changed = ui.add(edit).changed();
    let menu = ui.add(egui::Button::new(icon::CALENDAR_BLANK).frame(false));
    Popup::menu(&menu).show(|ui| {
        let today = session::today();
        for days in [0, 7, 15, 30] {
            let label = match days {
                0 => t!("issue-due-today").to_owned(),
                n => t!("issue-due-in", n = n),
            };
            if ui.button(label).clicked() {
                let day = today.saturating_add(jiff::Span::new().days(days));
                *text = day.strftime(session::date_format()).to_string();
                changed = true;
            }
        }
        if ui.button(t!("issue-no-due")).clicked() {
            text.clear();
            changed = true;
        }
    });
    changed
}

/// Free text with the previously used people at hand.
pub(super) fn person_field(ui: &mut Ui, value: &mut String, people: &[String], width: f32) {
    ui.horizontal(|ui| {
        ui.add(
            egui::TextEdit::singleline(value)
                .desired_width(width - 32.0)
                .clip_text(true)
                .hint_text(t!("issue-person-hint")),
        );
        let menu = ui.add_enabled(
            !people.is_empty(),
            egui::Button::new(icon::CARET_DOWN).frame(false),
        );
        Popup::menu(&menu).show(|ui| {
            for p in people {
                if ui.button(p).clicked() {
                    value.clone_from(p);
                }
            }
        });
    });
}

/// Colored label.
fn chip(ui: &mut Ui, text: &str, color: Color32) {
    egui::Frame::new()
        .fill(color.gamma_multiply(0.22))
        .corner_radius(CornerRadius::same(3))
        .inner_margin(egui::Margin::symmetric(5, 0))
        .show(ui, |ui| {
            ui.label(RichText::new(text).small().color(color));
        });
}

impl ClarezaApp {
    pub(super) fn show_issues_tab(&mut self) {
        self.open_pane(Pane::Issues);
    }

    /// There are issues (or their deletion) that no saved session has.
    pub(super) fn has_unsaved_issues(&self) -> bool {
        self.issues.dirty && (!self.project.issues.is_empty() || self.project.session.is_some())
    }

    /// Shows an issue and goes back to its view.
    pub(super) fn open_issue(&mut self, guid: &str) {
        self.issues
            .open_detail(&self.project.issues, Some(guid.to_owned()));
        self.show_issues_tab();
        self.go_to(Place::Issue {
            guid: guid.to_owned(),
            view: 0,
        });
    }

    pub(super) fn issue_windows(&mut self, ctx: &egui::Context) {
        self.draft_window(ctx);
        self.export_window(ctx);
        self.import_window(ctx);
    }

    // ---------------------------------------------------------------- list

    pub(super) fn issues_tab(&mut self, ui: &mut Ui) {
        if let Some(guid) = self.issues.detail.clone() {
            if let Some(k) = self
                .project
                .issues
                .iter()
                .position(|i| i.topic.guid == guid)
            {
                self.issue_detail(ui, k);
                return;
            }
            self.issues.open_detail(&self.project.issues, None);
        }
        let mut act_new = false;
        let mut act_import = false;
        ui.horizontal_wrapped(|ui| {
            act_new = ui
                .button(format!("{}  {}", icon::PLUS, t!("issue-new")))
                .on_hover_text(t!("ribbon-new-issue-tip"))
                .clicked();
            act_import = ui
                .button(format!("{}  {}", icon::DOWNLOAD_SIMPLE, t!("issue-import")))
                .on_hover_text(t!("issue-import-tip"))
                .clicked();
            if ui
                .add_enabled(
                    !self.project.issues.is_empty(),
                    egui::Button::new(format!("{}  {}", icon::UPLOAD_SIMPLE, t!("issue-export"))),
                )
                .on_hover_text(t!("issue-export-tip"))
                .clicked()
            {
                self.issues.open_export();
            }
            if !self.issues.shots.is_empty() {
                ui.add(egui::Spinner::new().size(14.0))
                    .on_hover_text(t!("issue-shots", n = self.issues.shots.len()));
            }
        });
        if act_new {
            self.new_manual_issue();
        }
        if act_import {
            self.import_bcf_dialog();
        }
        if self.project.issues.is_empty() {
            empty_state(ui, icon::FLAG, t!("issue-empty"));
            return;
        }
        self.issue_filters(ui);
        ui.separator();

        let shown = self.issues.filtered(&self.project.issues);
        if shown.is_empty() {
            empty_state(ui, icon::FUNNEL, t!("issue-none-shown"));
            return;
        }
        let ctx = ui.ctx().clone();
        let mut open = None;
        egui::ScrollArea::vertical()
            .id_salt("issues_list")
            .auto_shrink([false, false])
            .show_rows(ui, CARD_H, shown.len(), |ui, rows| {
                for k in &shown[rows] {
                    let thumb = self.issues.thumb(&self.project.issues, *k, &ctx).cloned();
                    if issue_card(ui, &self.project.issues[*k].topic, thumb.as_ref()) {
                        open = Some(self.project.issues[*k].topic.guid.clone());
                    }
                }
            });
        if let Some(g) = open {
            self.open_issue(&g);
        }
    }

    fn issue_filters(&mut self, ui: &mut Ui) {
        let st = &mut self.issues;
        let list = &self.project.issues;
        let open = open_issues(list);
        let closed = list.len() - open;
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut st.show, Show::Open, t!("issue-show-open", open = open));
            ui.selectable_value(
                &mut st.show,
                Show::Closed,
                t!("issue-show-closed", closed = closed),
            )
            .on_hover_text(t!("issue-show-closed-tip"));
            ui.selectable_value(&mut st.show, Show::All, t!("issue-show-all"));
        });
        let distinct = |f: fn(&Topic) -> &String| -> BTreeSet<String> {
            list.iter()
                .map(|i| f(&i.topic).clone())
                .filter(|s| !s.is_empty())
                .collect()
        };
        let kinds = distinct(|t| &t.topic_type);
        let people = distinct(|t| &t.assigned_to);
        ui.horizontal(|ui| {
            let w = ((ui.available_width() - 6.0) / 2.0 - 8.0).max(60.0);
            for (salt, all, options, value) in [
                ("issue_kind", t!("issue-all-types"), kinds, &mut st.kind),
                ("issue_who", t!("issue-all-people"), people, &mut st.who),
            ] {
                egui::ComboBox::from_id_salt(salt)
                    .width(w)
                    .truncate()
                    .selected_text(value.as_deref().unwrap_or(all))
                    .show_ui(ui, |ui| {
                        ui.selectable_value(value, None, all);
                        for o in options {
                            ui.selectable_value(value, Some(o.clone()), o);
                        }
                    });
            }
        });
        ui.add(
            egui::TextEdit::singleline(&mut st.query)
                .hint_text(format!(
                    "{}  {}",
                    icon::MAGNIFYING_GLASS,
                    t!("issue-search")
                ))
                .clip_text(true)
                .desired_width(ui.available_width()),
        );
    }

    // -------------------------------------------------------------- details

    /// Goes back to view `i` of an issue. In a clash, with the A/B colors.
    /// Returns what was missing from it.
    pub(super) fn go_to_issue_view(&mut self, guid: &str, i: usize) -> Option<String> {
        if self.project.scene.is_empty() {
            return None;
        }
        let issue = self.project.issue(guid)?;
        let clash = match issue.clash_keys() {
            [key] => self
                .project
                .clashes
                .iter()
                .find(|r| r.key == *key)
                .map(|r| r.id),
            _ => None,
        };
        let vp = issue.topic.viewpoints.get(i)?.clone();
        let r = session::restore(
            &vp,
            &self.project.scene,
            &mut self.project.view,
            &mut self.project.camera,
            &mut self.project.section,
        );
        // Screen narrower than the view: moves back so that what was visible
        // fits.
        let screen = f64::from(self.viewport_rect.width() / self.viewport_rect.height().max(1.0));
        if let Some(a) = session::view_aspect(&vp)
            && screen > 0.1
            && a > screen
        {
            self.project.camera.distance *= (a / screen) as f32;
        }
        self.info = self.info_of(self.project.view.primary);
        self.project.measure = MeasureState::default();
        self.active_view = None;
        let selected: Vec<usize> = self.project.view.selected.iter().copied().collect();
        self.show_models_of(&selected);
        if i == 0 && clash.is_some() {
            self.clash.active_clash = clash;
            self.hold_clash(&[]);
            self.set_color_mode(ColorMode::ByClash);
            self.color_dirty = true;
        } else {
            // The isolation is already the issue's: only the previous clash
            // leaves the scene.
            let focus = std::mem::take(&mut self.project.view.focus);
            let clash = self.clash.active_clash.is_some();
            self.leave_clash();
            self.project.view.focus = focus;
            if clash && self.project.colors == ColorMode::ByClash {
                self.set_color_mode(ColorMode::Original);
            }
        }
        self.error = issue_note(&r);
        self.error.clone()
    }

    fn select_issue_elements(&mut self, k: usize, fit: bool) {
        let views = &self.project.issues[k].topic.viewpoints;
        let Some(v) = views.get(self.issues.shown_view) else {
            return;
        };
        let guids = session::GuidIndex::new(&self.project.scene);
        let (found, missing) = guids.resolve(&v.components.selection);
        drop(guids);
        if missing > 0 {
            self.error = Some(t!("issue-missing", missing = missing));
        }
        if found.is_empty() {
            return;
        }
        self.run(Change::ShowAll);
        self.run(Change::Xray(false));
        self.reveal_for_focus(&found);
        self.select_many(&found);
        if fit {
            self.fit_indices(&found);
        }
        self.reveal_properties();
    }
}

fn or_dash(s: &str) -> &str {
    if s.is_empty() { "—" } else { s }
}

/// View image, at the panel width.
fn issue_image(ui: &mut Ui, image: Option<&egui::TextureHandle>, w: f32) -> egui::Response {
    let Some(t) = image else {
        let (rect, resp) = ui.allocate_exact_size(vec2(w, 60.0), Sense::click());
        super::ribbon::a11y(&resp, t!("issue-go-view-3d"), false, true);
        placeholder(ui, rect);
        return resp;
    };
    let ts = t.resolution_vec2();
    let scale = (w / ts.x).min(320.0 / ts.y);
    ui.add(
        egui::Image::from_texture(egui::load::SizedTexture::from_handle(t))
            .fit_to_exact_size(ts * scale)
            .corner_radius(CornerRadius::same(3))
            .sense(Sense::click()),
    )
    .on_hover_text(t!("issue-go-view-3d"))
}

fn placeholder(ui: &Ui, rect: Rect) {
    ui.painter()
        .rect_filled(rect, CornerRadius::same(3), theme::bg_deep());
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        icon::IMAGE,
        FontId::proportional(20.0),
        theme::text_disabled(),
    );
}

/// List card; returns whether it was clicked.
fn issue_card(ui: &mut Ui, t: &Topic, thumb: Option<&egui::TextureHandle>) -> bool {
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(vec2(w, CARD_H), Sense::click());
    super::ribbon::a11y(&resp, &t.title, false, true);
    let fill = if resp.hovered() {
        theme::bg_hover().gamma_multiply(0.6)
    } else {
        theme::bg_widget().gamma_multiply(0.45)
    };
    let radius = CornerRadius::same(theme::RADIUS);
    ui.painter().rect_filled(rect, radius, fill);
    // Strip with the status color.
    let bar = Rect::from_min_size(rect.min, vec2(3.0, rect.height()));
    ui.painter()
        .rect_filled(bar, radius, issue_status_color(&t.status));

    let inner = rect.shrink2(vec2(9.0, 7.0));
    let image = Rect::from_min_size(inner.min, THUMB);
    match thumb {
        Some(tex) => {
            let ts = tex.resolution_vec2();
            let size = ts * (THUMB.x / ts.x).min(THUMB.y / ts.y);
            ui.painter().image(
                tex.id(),
                Rect::from_center_size(image.center(), size),
                Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        }
        None => placeholder(ui, image),
    }
    let text = Rect::from_min_max(egui::pos2(image.right() + 8.0, inner.top()), inner.max);
    let mut ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(text)
            .layout(Layout::top_down(Align::Min)),
    );
    ui.set_clip_rect(ui.clip_rect().intersect(text));
    ui.style_mut().interaction.selectable_labels = false;
    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
    ui.spacing_mut().item_spacing = vec2(6.0, 2.0);
    // Otherwise each line would have the height of a button and the third one
    // would not fit.
    ui.spacing_mut().interact_size.y = 14.0;
    ui.label(RichText::new(&t.title).strong());
    ui.horizontal(|ui| {
        chip(ui, status_label(&t.status), issue_status_color(&t.status));
        let mut what = t.topic_type.clone();
        if !t.priority.is_empty() && !t.priority.eq_ignore_ascii_case("Normal") {
            what = format!("{} · {what}", priority_label(&t.priority));
        }
        ui.label(RichText::new(what).small().color(theme::text_dim()));
    });
    ui.horizontal(|ui| {
        if !t.comments.is_empty() {
            ui.label(
                RichText::new(format!("{} {}", icon::CHAT_CIRCLE_TEXT, t.comments.len())).small(),
            );
        }
        if !t.due.is_empty() {
            let color = if is_late(t, session::today()) {
                theme::error()
            } else {
                theme::text_dim()
            };
            ui.label(
                RichText::new(format!("{} {}", icon::CALENDAR_BLANK, due_text(&t.due)))
                    .small()
                    .color(color),
            );
        }
        let who = if t.assigned_to.is_empty() {
            t!("issue-unassigned")
        } else {
            &t.assigned_to
        };
        ui.label(
            RichText::new(format!("{} {who}", icon::USER))
                .small()
                .color(theme::text_dim()),
        );
    });
    if resp.has_focus() {
        ui.painter().rect_stroke(
            rect,
            radius,
            Stroke::new(1.0, theme::accent()),
            egui::StrokeKind::Inside,
        );
    }
    resp.on_hover_text(&t.title).clicked()
}
