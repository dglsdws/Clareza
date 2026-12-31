//! The issue open in the panel: views, fields, attachments and comments.

use crate::app::navigator::icon_button;
use crate::app::undo_ui::quoted;
use crate::app::{ClarezaApp, file_name};
use crate::dock::Pane;
use crate::issues::{self, Issue, IssueSource, is_late};
use crate::session;
use crate::theme;
use clareza_bcf::{Comment, Fields, Topic};
use clareza_clash::ClashStatus;
use clareza_core::actions::Place;
use clareza_core::draft::Picture;
use clareza_core::issues::{people, types};
use clareza_core::undo;
use clareza_i18n::t;
use eframe::egui::{self, Align, CornerRadius, Layout, RichText, Ui};
use egui_phosphor::regular as icon;

use super::{
    IssuesState, due_field, issue_image, issue_status_color, or_dash, person_field, priority_combo,
    status_combo, texture, type_combo,
};

/// What was asked for in the details, done after they are drawn.
enum Act {
    Back,
    View(usize),
    Select(bool),
    Clash(u32),
    Delete,
    Comment,
    AddView,
    SaveDocument(usize),
}

impl ClarezaApp {
    pub(super) fn issue_detail(&mut self, ui: &mut Ui, k: usize) {
        let users = people(&self.project.issues, &self.project.author);
        let types = types(&self.project.issues);
        // Out of the list while it is drawn, to edit it without copying.
        let mut issue = std::mem::take(&mut self.project.issues[k]);
        let before = issue.topic.fields();
        let clashes: Vec<(u32, ClashStatus)> = self
            .project
            .clashes
            .iter()
            .filter(|r| issue.clash_keys().contains(&r.key))
            .map(|r| (r.id, r.status))
            .collect();
        let has_scene = !self.project.scene.is_empty();
        let st = &mut self.issues;

        let mut act = header_row(ui, st);
        ui.separator();

        egui::ScrollArea::vertical()
            // Per issue: each one opens from the top.
            .id_salt(("issue_detail", &issue.topic.guid))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let t = &mut issue.topic;
                let w = ui.available_width();
                ui.add(
                    egui::TextEdit::multiline(&mut t.title)
                        .desired_rows(1)
                        .desired_width(w)
                        .font(egui::TextStyle::Body)
                        .hint_text(t!("issue-title")),
                );
                // The title is a single line.
                if t.title.contains('\n') {
                    t.title = t.title.replace('\n', " ");
                }
                if let Some(id) = &t.server_id {
                    ui.label(RichText::new(t!("issue-server-id", id = id)).small());
                }
                act = views_section(ui, st, t, has_scene).or(act.take());
                ui.add_space(4.0);
                fields_grid(ui, st, t, (&users, &types));
                ui.add_space(4.0);
                ui.label(RichText::new(t!("description")).strong());
                // Its own scroll: a long text would push the comments away.
                egui::ScrollArea::vertical()
                    .id_salt("issue_description")
                    .max_height(190.0)
                    .show(ui, |ui| {
                        ui.add(
                            egui::TextEdit::multiline(&mut t.description)
                                .desired_rows(3)
                                .desired_width(w),
                        );
                    });
                ui.label(
                    RichText::new(t!(
                        "issue-created-info",
                        who = or_dash(&t.author),
                        date = session::short_date(&t.created)
                    ))
                    .small()
                    .color(theme::text_dim()),
                );
                if !t.modified.is_empty() {
                    ui.label(
                        RichText::new(t!(
                            "issue-changed-info",
                            who = or_dash(&t.modified_author),
                            date = session::short_date(&t.modified)
                        ))
                        .small()
                        .color(theme::text_dim()),
                    );
                }
                source_line(ui, issue.source.as_ref(), &clashes, |id| {
                    act = Some(Act::Clash(id));
                });
                let t = &issue.topic;
                act = documents_section(ui, t).or(act.take());
                let signed = !self.project.author.trim().is_empty();
                act = comments_section(ui, st, t, has_scene, signed).or(act.take());
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(t!("issue-you"))
                            .small()
                            .color(theme::text_dim()),
                    );
                    ui.add(
                        egui::TextEdit::singleline(&mut self.project.author)
                            .desired_width((ui.available_width() - 8.0).max(60.0))
                            .clip_text(true)
                            .hint_text(t!("issue-you-hint")),
                    );
                });
            });

        // Field change: records who and when.
        if let Some(field) = changed_field(&before, &issue.topic.fields()) {
            let mut old = issue.clone();
            old.topic.set_fields(before);
            let me = self.project.author.trim().to_owned();
            issue.touch(&me);
            st.dirty = true;
            self.project.steps.record_typing(
                t!(
                    "issue-step-field",
                    field = field,
                    title = quoted(&old.topic.title)
                ),
                format!("issue {} {field}", issue.topic.guid),
                vec![undo::Change::issue(old, &issue)],
            );
        }
        let guid = issue.topic.guid.clone();
        self.project.issues[k] = issue;
        if let Some(act) = act {
            self.issue_act(k, guid, act);
        }
    }

    fn issue_act(&mut self, k: usize, guid: String, act: Act) {
        match act {
            Act::Back => self.issues.open_detail(&self.project.issues, None),
            Act::View(i) => self.go_to(Place::Issue { guid, view: i }),
            Act::Select(fit) => self.select_issue_elements(k, fit),
            Act::Clash(id) => {
                self.go_to(Place::Clash { id, isolate: true });
                self.open_pane(Pane::Clashes);
            }
            Act::Delete => {
                let issue = self.project.issues.remove(k);
                let label = t!("issue-step-delete", title = quoted(&issue.topic.title));
                let change = undo::Change::issue_removed(k, issue);
                self.project.steps.record(label, vec![change]);
                self.issues.dirty = true;
                self.issues.open_detail(&self.project.issues, None);
            }
            Act::Comment => {
                let before = self.project.issues[k].clone();
                let attach = self.issues.comment_view && !self.project.scene.is_empty();
                let view = attach.then(|| self.attach_view(k));
                let st = &mut self.issues;
                let me = self.project.author.trim().to_owned();
                let text = std::mem::take(&mut st.comment).trim().to_owned();
                st.comment_view = false;
                let i = &mut self.project.issues[k];
                i.topic.comments.push(Comment {
                    guid: session::new_guid(),
                    date: session::now_iso(),
                    author: me.clone(),
                    text,
                    viewpoint: view,
                    ..Default::default()
                });
                i.touch(&me);
                st.dirty = true;
                self.issue_edited(t!("issue-step-comment"), before, k);
            }
            Act::AddView => {
                let before = self.project.issues[k].clone();
                self.attach_view(k);
                let me = self.project.author.trim().to_owned();
                self.project.issues[k].touch(&me);
                self.issues.dirty = true;
                self.issue_edited(t!("issue-step-view"), before, k);
            }
            Act::SaveDocument(i) => self.save_document(k, i),
        }
    }

    /// Issue `k` changed in place: one step in the history.
    pub(super) fn issue_edited(&mut self, what: &str, before: Issue, k: usize) {
        let label = format!("{what} {}", quoted(&before.topic.title));
        let change = undo::Change::issue(before, &self.project.issues[k]);
        self.project.steps.record(label, vec![change]);
    }

    /// Adds the current view to the issue; returns the GUID.
    fn attach_view(&mut self, k: usize) -> String {
        let v = self.on_screen().viewpoint();
        let guid = v.guid.clone();
        let shot = Picture::of_screen(&self.project.issues[k].topic.guid, &guid);
        self.issues.shots.push_back(shot);
        let views = &mut self.project.issues[k].topic.viewpoints;
        views.push(v);
        self.issues.shown_view = views.len() - 1;
        guid
    }

    fn save_document(&mut self, k: usize, i: usize) {
        let Some(d) = self.project.issues[k].topic.documents.get(i) else {
            return;
        };
        let Some(bytes) = d.data.as_deref().and_then(session::base64_decode) else {
            return;
        };
        let name = d.filename.clone();
        if let Some(p) = self.file_dialog().set_file_name(name).save_file()
            && let Err(e) = std::fs::write(&p, bytes)
        {
            self.error = Some(format!("{}: {e}", file_name(&p)));
        }
    }
}

/// Back to the list, and deleting.
fn header_row(ui: &mut Ui, st: &mut IssuesState) -> Option<Act> {
    let mut act = None;
    ui.horizontal(|ui| {
        if ui
            .button(format!("{}  {}", icon::ARROW_LEFT, t!("pane-issues")))
            .on_hover_text(t!("issue-back"))
            .clicked()
        {
            act = Some(Act::Back);
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if st.confirm_delete {
                if ui
                    .button(RichText::new(t!("delete")).color(theme::error()))
                    .clicked()
                {
                    act = Some(Act::Delete);
                }
                if ui.button(t!("issue-keep")).clicked() {
                    st.confirm_delete = false;
                }
            } else if icon_button(ui, icon::TRASH, t!("issue-delete-tip")) {
                st.confirm_delete = true;
            }
        });
    });
    act
}

/// Featured view, the others and what they do in 3D.
fn views_section(ui: &mut Ui, st: &mut IssuesState, t: &Topic, has_scene: bool) -> Option<Act> {
    let mut act = None;
    let w = ui.available_width();
    if !t.viewpoints.is_empty() {
        st.shown_view = st.shown_view.min(t.viewpoints.len() - 1);
        let v = &t.viewpoints[st.shown_view];
        if st.full.as_ref().is_none_or(|(g, _)| *g != v.guid) {
            st.full = Some((v.guid.clone(), texture(ui.ctx(), v, None)));
        }
        let image = st.full.as_ref().and_then(|(_, t)| t.as_ref());
        if issue_image(ui, image, w).clicked() {
            act = Some(Act::View(st.shown_view));
        }
        if t.viewpoints.len() > 1 {
            ui.horizontal_wrapped(|ui| {
                for i in 0..t.viewpoints.len() {
                    if ui
                        .selectable_label(i == st.shown_view, t!("issue-view-n", n = i + 1))
                        .clicked()
                    {
                        st.shown_view = i;
                        act = Some(Act::View(i));
                    }
                }
            });
        }
    }
    let elements = t
        .viewpoints
        .get(st.shown_view)
        .map_or(0, |v| v.components.selection.len());
    ui.horizontal_wrapped(|ui| {
        if !t.viewpoints.is_empty()
            && ui
                .add_enabled(
                    has_scene,
                    egui::Button::new(format!("{}  {}", icon::CAMERA, t!("issue-go-view"))),
                )
                .clicked()
        {
            act = Some(Act::View(st.shown_view));
        }
        if elements > 0
            && ui
                .add_enabled(
                    has_scene,
                    egui::Button::new(format!("{}  {elements}", icon::CURSOR_CLICK)),
                )
                .on_hover_text(t!("issue-select-tip"))
                .clicked()
        {
            act = Some(Act::Select(true));
        }
        if ui
            .add_enabled(
                has_scene,
                egui::Button::new(format!("{}  {}", icon::CAMERA_PLUS, t!("issue-attach"))),
            )
            .on_hover_text(t!("issue-attach-tip"))
            .clicked()
        {
            act = Some(Act::AddView);
        }
    });
    act
}

/// `known`: the people and the types to suggest.
fn fields_grid(ui: &mut Ui, st: &mut IssuesState, t: &mut Topic, known: (&[String], &[String])) {
    let (users, types) = known;
    let w = ui.available_width();
    egui::Grid::new("issue_fields")
        .num_columns(2)
        .spacing([8.0, 6.0])
        .show(ui, |ui| {
            let w = (w - 90.0).max(80.0);
            ui.label(t!("issue-status"));
            ui.horizontal(|ui| {
                status_combo(ui, "issue_status", &mut t.status);
                ui.label(
                    RichText::new(icon::CIRCLE)
                        .small()
                        .color(issue_status_color(&t.status)),
                );
            });
            ui.end_row();
            ui.label(t!("issue-assignee"));
            person_field(ui, &mut t.assigned_to, users, w);
            ui.end_row();
            ui.label(t!("issue-due"));
            ui.horizontal(|ui| {
                if due_field(ui, &mut st.due) {
                    if st.due.trim().is_empty() {
                        t.due.clear();
                    } else if let Some(d) = issues::parse_due(&st.due) {
                        t.due = d;
                    }
                }
                if is_late(t, session::today()) {
                    ui.label(
                        RichText::new(t!("issue-late"))
                            .small()
                            .color(theme::error()),
                    );
                }
            });
            ui.end_row();
            ui.label(t!("type"));
            type_combo(ui, "issue_type", &mut t.topic_type, types);
            ui.end_row();
            ui.label(t!("issue-priority"));
            priority_combo(ui, "issue_priority", &mut t.priority);
            ui.end_row();
            ui.label(t!("issue-labels"));
            if ui
                .add(
                    egui::TextEdit::singleline(&mut st.labels)
                        .desired_width(w)
                        .clip_text(true)
                        .hint_text(t!("issue-labels-hint")),
                )
                .changed()
            {
                t.labels = issues::parse_labels(&st.labels);
            }
            ui.end_row();
            if !t.stage.is_empty() {
                ui.label(t!("issue-stage"));
                ui.label(&t.stage);
                ui.end_row();
            }
        });
}

fn documents_section(ui: &mut Ui, t: &Topic) -> Option<Act> {
    let mut act = None;
    if !t.documents.is_empty() || !t.reference_links.is_empty() {
        ui.add_space(4.0);
        ui.label(RichText::new(t!("issue-attachments")).strong());
        for (i, d) in t.documents.iter().enumerate() {
            let name = [&d.filename, &d.description, &d.url]
                .into_iter()
                .find(|s| !s.is_empty())
                .map_or(t!("issue-document"), |s| s.as_str());
            ui.horizontal(|ui| {
                ui.label(icon::PAPERCLIP);
                if d.data.is_some() && ui.button(t!("issue-save-document")).clicked() {
                    act = Some(Act::SaveDocument(i));
                }
                ui.add(egui::Label::new(name).truncate())
                    .on_hover_text(&d.url);
            });
        }
        for l in &t.reference_links {
            ui.horizontal(|ui| {
                ui.label(icon::LINK);
                ui.add(egui::Label::new(l).truncate());
            });
        }
    }
    act
}

/// The comments and the field of a new one. `signed`: who is writing is known.
fn comments_section(
    ui: &mut Ui,
    st: &mut IssuesState,
    t: &Topic,
    has_scene: bool,
    signed: bool,
) -> Option<Act> {
    let mut act = None;
    let w = ui.available_width();
    ui.add_space(6.0);
    ui.label(RichText::new(t!("issue-comments", n = t.comments.len())).strong());
    for c in &t.comments {
        egui::Frame::new()
            .fill(theme::bg_widget().gamma_multiply(0.45))
            .corner_radius(CornerRadius::same(theme::RADIUS))
            .inner_margin(egui::Margin::symmetric(8, 5))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    RichText::new(format!(
                        "{} · {}",
                        or_dash(&c.author),
                        session::short_date(&c.date)
                    ))
                    .small()
                    .color(theme::text_dim()),
                );
                if !c.text.is_empty() {
                    ui.add(egui::Label::new(&c.text).wrap());
                }
                let view = c
                    .viewpoint
                    .as_ref()
                    .and_then(|g| t.viewpoints.iter().position(|v| v.guid == *g));
                if let Some(i) = view
                    && ui
                        .small_button(format!(
                            "{}  {}",
                            icon::CAMERA,
                            t!("issue-view-n", n = i + 1)
                        ))
                        .clicked()
                {
                    st.shown_view = i;
                    act = Some(Act::View(i));
                }
            });
    }
    ui.add(
        egui::TextEdit::multiline(&mut st.comment)
            .desired_rows(2)
            .desired_width(w)
            .hint_text(t!("issue-comment-hint")),
    );
    ui.horizontal_wrapped(|ui| {
        ui.add_enabled(
            has_scene,
            egui::Checkbox::new(&mut st.comment_view, t!("issue-comment-view")),
        );
        let ready = signed && (!st.comment.trim().is_empty() || st.comment_view);
        if ui
            .add_enabled(
                ready,
                egui::Button::new(format!(
                    "{}  {}",
                    icon::CHAT_CIRCLE_TEXT,
                    t!("issue-comment")
                )),
            )
            .on_disabled_hover_text(t!("issue-comment-need"))
            .clicked()
        {
            act = Some(Act::Comment);
        }
    });
    act
}

/// The field that changed between two versions, for the step text.
fn changed_field(a: &Fields, b: &Fields) -> Option<&'static str> {
    [
        (a.title != b.title, t!("issue-title")),
        (a.topic_type != b.topic_type, t!("type")),
        (a.status != b.status, t!("issue-status")),
        (a.priority != b.priority, t!("issue-priority")),
        (a.assigned_to != b.assigned_to, t!("issue-assignee")),
        (a.due != b.due, t!("issue-due")),
        (a.labels != b.labels, t!("issue-labels")),
        (a.stage != b.stage, t!("issue-stage")),
        (a.description != b.description, t!("description")),
    ]
    .into_iter()
    .find_map(|(changed, name)| changed.then_some(name))
}

/// Where the issue came from, with the current state of the clashes.
fn source_line(
    ui: &mut Ui,
    source: Option<&IssueSource>,
    clashes: &[(u32, ClashStatus)],
    mut go: impl FnMut(u32),
) {
    let dim = |t: String| RichText::new(t).small().color(theme::text_dim());
    match source {
        None => {}
        Some(IssueSource::Ids {
            file,
            specification,
        }) => {
            ui.label(dim(t!(
                "issue-from-ids",
                file = file,
                specification = specification
            )));
        }
        Some(IssueSource::Rule { group, rule }) => {
            ui.label(dim(t!("issue-from-rule", group = group, rule = rule)));
        }
        Some(IssueSource::Integrity { code }) => {
            ui.label(dim(t!("issue-from-integrity", code = code)));
        }
        Some(IssueSource::Clash { .. }) => {
            ui.horizontal_wrapped(|ui| {
                ui.label(dim(t!("issue-from").into()));
                if clashes.is_empty() {
                    ui.label(dim(t!("issue-from-gone").into()));
                }
                for (id, status) in clashes.iter().take(12) {
                    if ui
                        .small_button(format!("Clash #{id} · {}", status.label()))
                        .on_hover_text(t!("issue-see-clash"))
                        .clicked()
                    {
                        go(*id);
                    }
                }
                if clashes.len() > 12 {
                    ui.label(dim(t!("and-more", n = clashes.len() - 12)));
                }
            });
        }
    }
}
