//! Issue creation: the "New issue" window and the images. The texts and the
//! views come from the core ([`clareza_core::draft`]); each image is rendered
//! off screen, one per frame.

use clareza_core::issues::{people, types};
use clareza_i18n::t;
use std::time::{Duration, Instant};

use clareza_bcf::Viewpoint;
use clareza_core::bench::Bench;
use clareza_core::draft::{ASPECT, Draft, Finding, Picture, Screen};
use eframe::egui::{self, RichText, Ui, vec2};
use egui_phosphor::regular as icon;

use super::ClarezaApp;
use super::issues_ui::{due_field, priority_combo, status_combo, type_combo};
use crate::camera::OrbitCamera;
use crate::colorize::color_scheme_from_groups;
use crate::renderer::Shot;
use crate::scene::STATE_SELECTED;
use crate::scene::{ElemKey, ModelId, ViewState};
use crate::session;
use crate::theme;
use clareza_core::result_colors::{CLASH_A, CLASH_B};

/// Width of a view's image (BCF recommends up to 1500 pixels).
const SHOT_WIDTH: f64 = 960.0;
/// "New issue" window open.
pub(super) struct OpenDraft {
    pub draft: Draft,
    focus_title: bool,
}

impl From<Draft> for OpenDraft {
    fn from(draft: Draft) -> Self {
        Self {
            draft,
            focus_title: true,
        }
    }
}

impl ClarezaApp {
    // ------------------------------------------------------------- drafts

    /// Opens the window with this issue, if there is one.
    pub(super) fn open_draft(&mut self, draft: Option<Draft>) {
        if let Some(d) = draft {
            self.issues.draft = Some(d.into());
        }
    }

    /// Issue written by hand, with the current view and selection.
    pub(super) fn new_manual_issue(&mut self) {
        self.open_draft(Some(Draft::by_hand(
            &self.project.scene,
            &self.project.view,
        )));
    }

    pub(super) fn draft_from_clashes(&mut self, ids: &[u32]) {
        self.open_draft(Draft::from_clashes(
            &self.project.scene,
            &self.project.clashes,
            ids,
        ));
    }

    /// Failed elements of a specification (`only`: one element).
    pub(super) fn draft_from_ids(&mut self, fi: usize, si: usize, only: Option<ElemKey>) {
        let Some(file) = self.project.ids.get(fi) else {
            return;
        };
        let Some(spec) = file.ids.specifications.get(si) else {
            return;
        };
        let reports = (file.reports.iter()).map(|(model, name, rep)| (*model, name.as_str(), rep));
        self.open_draft(Draft::from_ids(&file.name, &spec.name, si, reports, only));
    }

    /// Failed elements of a custom rule (`only`: one element, even with no
    /// data).
    pub(super) fn draft_from_rule(&mut self, g: usize, r: usize, only: Option<ElemKey>) {
        let draft = (self.rule_findings(g, r)).and_then(|(group, rule, rep)| {
            Draft::from_rule(&self.project.scene, group, rule, rep, only)
        });
        self.open_draft(draft);
    }

    /// Integrity findings with the same code.
    pub(super) fn draft_from_findings(
        &mut self,
        model: ModelId,
        code: &str,
        findings: Vec<Finding>,
        about: Option<&'static str>,
    ) {
        self.open_draft(Draft::from_findings(
            &self.project.scene,
            model,
            code,
            findings,
            about,
        ));
    }

    // --------------------------------------------------------------- window

    pub(super) fn draft_window(&mut self, ctx: &egui::Context) {
        let Some(mut d) = self.issues.draft.take() else {
            return;
        };
        let users = people(&self.project.issues, &self.project.author);
        let types = types(&self.project.issues);
        let (mut open, mut create, mut cancel) = (true, false, false);
        let screen = ctx.content_rect();
        egui::Window::new(format!("{}  {}", icon::FLAG, t!("ribbon-new-issue")))
            .id(egui::Id::unique("clareza-new-issue"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_pos(egui::pos2(screen.center().x - 260.0, screen.top() + 150.0))
            .show(ctx, |ui| {
                ui.set_width(520.0);
                self.draft_form(ui, &mut d, &users, &types);
                ui.add_space(6.0);
                let count = d.draft.count();
                let problem = d.draft.problem(&self.project.author);
                ui.allocate_ui_with_layout(
                    vec2(ui.available_width(), 24.0),
                    egui::Layout::right_to_left(egui::Align::Center),
                    |ui| {
                        cancel = ui.button(t!("cancel")).clicked();
                        let label = if count == 1 {
                            t!("create-issue").to_owned()
                        } else {
                            t!("issue-create-many", count = count)
                        };
                        create = ui
                            .add_enabled(
                                problem.is_none(),
                                egui::Button::new(RichText::new(label).strong()),
                            )
                            .clicked();
                        if let Some(p) = problem {
                            ui.label(RichText::new(p).small().color(theme::warn()));
                        }
                    },
                );
            });
        if create {
            self.create_issues(d.draft, ctx);
        } else if open && !cancel {
            self.issues.draft = Some(d);
        }
    }

    fn draft_form(
        &mut self,
        ui: &mut Ui,
        open: &mut OpenDraft,
        users: &[String],
        types: &[String],
    ) {
        let OpenDraft {
            draft: d,
            focus_title,
        } = open;
        if d.items.len() > 1 {
            ui.horizontal(|ui| {
                ui.radio_value(&mut d.split, false, t!("issue-one-for-all"));
                ui.radio_value(&mut d.split, true, t!("issue-one-each", n = d.items.len()));
            });
            ui.add_space(4.0);
        }
        let t = &mut d.issue.topic;
        egui::Grid::new("issue_draft")
            .num_columns(2)
            .spacing([10.0, 6.0])
            .show(ui, |ui| {
                const W: f32 = 400.0;
                ui.label(t!("issue-title"));
                if d.split {
                    ui.add(
                        egui::Label::new(
                            RichText::new(t!("issue-title-each", title = d.items[0].title))
                                .color(theme::text_dim()),
                        )
                        .truncate(),
                    );
                } else {
                    let r = ui.add(egui::TextEdit::singleline(&mut t.title).desired_width(W));
                    if std::mem::take(focus_title) && t.title.is_empty() {
                        r.request_focus();
                    }
                }
                ui.end_row();
                ui.label(t!("type"));
                ui.horizontal(|ui| {
                    type_combo(ui, "draft_type", &mut t.topic_type, types);
                    ui.label(t!("issue-status"));
                    status_combo(ui, "draft_status", &mut t.status);
                });
                ui.end_row();
                ui.label(t!("issue-priority"));
                ui.horizontal(|ui| {
                    priority_combo(ui, "draft_priority", &mut t.priority);
                    ui.label(t!("issue-due"));
                    due_field(ui, &mut d.due);
                });
                ui.end_row();
                ui.label(t!("issue-assignee"));
                super::issues_ui::person_field(ui, &mut t.assigned_to, users, W);
                ui.end_row();
                ui.label(t!("issue-labels"));
                ui.add(
                    egui::TextEdit::singleline(&mut d.labels)
                        .desired_width(W)
                        .hint_text(t!("issue-labels-hint")),
                );
                ui.end_row();
                ui.label(t!("description"));
                if d.split {
                    ui.label(RichText::new(t!("issue-description-each")).color(theme::text_dim()));
                } else {
                    egui::ScrollArea::vertical()
                        .id_salt("draft_description")
                        .max_height(150.0)
                        .show(ui, |ui| {
                            ui.add(
                                egui::TextEdit::multiline(&mut t.description)
                                    .desired_width(W)
                                    .desired_rows(5),
                            );
                        });
                }
                ui.end_row();
                ui.label(t!("issue-view"));
                let has_view = if d.items.is_empty() {
                    !self.project.scene.is_empty()
                } else {
                    d.items
                        .iter()
                        .flat_map(|i| &i.elements)
                        .any(|&k| self.project.scene.global_of(k).is_some())
                };
                let label = if d.items.is_empty() {
                    t!("issue-attach-current")
                } else {
                    t!("issue-attach-elements")
                };
                if has_view {
                    ui.checkbox(&mut d.include_view, label);
                } else {
                    ui.label(RichText::new(t!("issue-no-3d")).color(theme::text_dim()));
                }
                ui.end_row();
                ui.label(t!("issue-created-by"));
                ui.add(
                    egui::TextEdit::singleline(&mut self.project.author)
                        .desired_width(W)
                        .hint_text(t!("issue-you-hint")),
                );
                ui.end_row();
            });
    }

    // -------------------------------------------------------------- creation

    fn create_issues(&mut self, d: Draft, ctx: &egui::Context) {
        let me = self.project.author.trim().to_owned();
        let (_, created) = self.add_issues(d, me, "");
        let only = (created.len() == 1).then(|| created[0].0.clone());
        self.issues.reset_filters();
        self.issues.open_detail(&self.project.issues, only);
        self.show_issues_tab();
        ctx.request_repaint();
    }

    /// What is being seen in the 3D area.
    pub(super) fn on_screen(&self) -> Screen<'_> {
        let r = self.viewport_rect;
        Screen {
            scene: &self.project.scene,
            view: &self.project.view,
            camera: &self.project.camera,
            section: &self.project.section,
            aspect: f64::from(r.width() / r.height().max(1.0)),
        }
    }

    // -------------------------------------------------------------- images

    /// Renders the requested images, without holding up the screen for long.
    pub(super) fn poll_issue_snapshots(&mut self, ctx: &egui::Context) {
        if self.issues.shots.is_empty() || self.upload_pending {
            return;
        }
        self.render_shots(Some(Duration::from_millis(40)));
        ctx.request_repaint();
    }

    /// Renders the missing images (all of them, without `budget`).
    pub(super) fn render_shots(&mut self, budget: Option<Duration>) {
        if self.issues.shots.is_empty() || self.upload_pending {
            return;
        }
        let start = Instant::now();
        while let Some(req) = self.issues.shots.pop_front() {
            let view = self
                .project
                .issue(&req.issue)
                .and_then(|i| i.topic.viewpoints.iter().find(|v| v.guid == req.view))
                .cloned();
            if self.project.issue(&req.issue).is_none() {
                // Deleted while waiting: the image is made if it comes back.
                self.issues.parked.push(req);
                continue;
            }
            if let Some(v) = view
                && let Some((png, seen_from)) = self.shoot(&v, &req)
                && let Some(i) = self.project.issue_mut(&req.issue)
                && let Some(v) = i.topic.viewpoints.iter_mut().find(|v| v.guid == req.view)
            {
                v.snapshot = Some(session::base64_encode(&png));
                if let Some(c) = seen_from {
                    v.perspective_camera = c.perspective_camera;
                    v.orthogonal_camera = c.orthogonal_camera;
                }
                self.issues.forget_image(&req.view);
            }
            if budget.is_some_and(|b| start.elapsed() >= b) {
                break;
            }
        }
        // The GPU was left with the states and colors of the last image.
        self.project.view.dirty = true;
        if let (Some(rs), Some(r)) = (&self.issues.gpu, &self.renderer)
            && self.color_scheme.overrides.len() == self.project.scene.geometry.elements.len()
        {
            r.set_color_overrides(rs, &self.color_scheme.overrides);
        } else {
            self.color_dirty = true;
        }
    }

    /// Image of a view. In a clash the camera may change sides, so both
    /// elements show; in that case also returns the new view.
    fn shoot(&self, v: &Viewpoint, req: &Picture) -> Option<(Vec<u8>, Option<Viewpoint>)> {
        let (rs, renderer) = (self.issues.gpu.as_ref()?, self.renderer.as_ref()?);
        let geom = &self.project.scene.geometry;
        let n = geom.elements.len();
        let mut view = ViewState {
            meshless: self.project.view.meshless.clone(),
            ..Default::default()
        };
        let mut camera = self.project.camera.clone();
        let mut section = self.project.section.clone();
        session::restore(v, &self.project.scene, &mut view, &mut camera, &mut section);
        // Models that are turned off stay out, unless the issue is about them.
        view.hidden_models = self
            .project
            .view
            .hidden_models
            .iter()
            .filter(|r| !view.selected.iter().any(|i| r.contains(i)))
            .cloned()
            .collect();
        view.superseded = &self.project.view.superseded - &view.selected;
        let mut states = view.states(geom);
        let pair = req.pair.and_then(|(a, b)| {
            self.project
                .scene
                .global_of(a)
                .zip(self.project.scene.global_of(b))
        });
        let overrides = match pair {
            Some((a, b)) => {
                for i in [a, b] {
                    states[i] &= !STATE_SELECTED;
                }
                let groups = vec![
                    ("A".into(), CLASH_A, vec![a]),
                    ("B".into(), CLASH_B, vec![b]),
                ];
                color_scheme_from_groups(n, groups).overrides
            }
            None if req.screen_colors && self.color_scheme.overrides.len() == n => {
                self.color_scheme.overrides.clone()
            }
            None => vec![0; n],
        };
        renderer.set_states(rs, &states);
        renderer.set_color_overrides(rs, &overrides);
        let aspect = session::view_aspect(v).unwrap_or(ASPECT);
        let size = [
            SHOT_WIDTH.min(SHOT_WIDTH * aspect) as u32,
            (SHOT_WIDTH / aspect).min(SHOT_WIDTH) as u32,
        ];
        let planes = section.active_planes();
        // Always the default background: the image goes to other people.
        let look = crate::prefs::View::default();
        let screen = self.viewport_rect.height().max(1.0);
        let render = |camera: &OrbitCamera, size: [u32; 2]| {
            renderer.snapshot(
                rs,
                size,
                &Shot {
                    view_proj: camera.view_proj(aspect as f32),
                    eye: camera.eye(),
                    ghost_alpha: look.ghost_alpha,
                    inside: false,
                    background: look.background,
                    clip_planes: &planes,
                    // What was drawn is of the screen, and so are its colors.
                    strokes: (req.screen_colors).then(|| size[1] as f32 / screen),
                },
            )
        };
        let mut seen_from = None;
        if pair.is_some() {
            let trial = [TRIAL_WIDTH, (f64::from(TRIAL_WIDTH) / aspect) as u32];
            let score = |c: &OrbitCamera| render(c, trial).map_or(0, |i| both_sides(&i));
            if let Some(best) = best_side(&camera, score) {
                camera = best;
                let mut c =
                    session::capture(String::new(), &self.project.scene, &view, &camera, &section);
                session::set_view_aspect(&mut c, aspect);
                seen_from = Some(c);
            }
        }
        let rgba = render(&camera, size)?;
        Some((session::encode_png(size[0], size[1], &rgba)?, seen_from))
    }
}

/// Width of the test images used to choose which side to view a clash from.
const TRIAL_WIDTH: u32 = 192;

/// Another direction, if both sides of the clash show much more in it than in
/// the current one (a pipe behind a wall, for example).
fn best_side(camera: &OrbitCamera, score: impl Fn(&OrbitCamera) -> usize) -> Option<OrbitCamera> {
    use std::f32::consts::{FRAC_PI_2, PI};
    let now = score(camera);
    let others = [
        (PI, 0.5),
        (FRAC_PI_2, 0.5),
        (-FRAC_PI_2, 0.5),
        (0.0, 1.2),
        (0.0, -0.5),
    ];
    let (best, seen) = others
        .into_iter()
        .map(|(turn, pitch)| {
            let mut c = camera.clone();
            c.yaw += turn;
            c.pitch = pitch;
            let s = score(&c);
            (c, s)
        })
        .max_by_key(|(_, s)| *s)?;
    (seen > now * 2 && seen > 0).then_some(best)
}

/// Visible pixels of the side that shows the least: A in red, B in cyan.
fn both_sides(rgba: &[u8]) -> usize {
    let (mut a, mut b) = (0, 0);
    for p in rgba.as_chunks::<4>().0 {
        let [r, g, bl, _] = p.map(u32::from);
        if r > 40 && r * 2 > g * 3 && r * 2 > bl * 3 {
            a += 1;
        } else if bl > 40 && bl * 2 > r * 3 && g * 2 > r * 3 {
            b += 1;
        }
    }
    a.min(b)
}

#[cfg(test)]
#[path = "issue_draft_tests.rs"]
mod tests;
