//! Removing one of two equal elements: which one goes, what is lost with it and
//! what passes to the other, before it is done.

use clareza_clash::{ClashKind, ClashRecord, ClashStatus};
use clareza_core::draft::Draft;
use clareza_core::duplicates::{self, Copy, Pair, lost_line};
use clareza_core::scene::ElemKey;
use clareza_i18n::t;
use eframe::egui::{self, RichText, Ui};
use egui_phosphor::regular as icon;

use super::ClarezaApp;
use crate::app::navigator::icon_button;
use crate::theme;

/// How many pairs are listed.
const LISTED: usize = 100;

/// What the question shows.
pub(super) struct Removal {
    pairs: Vec<Pair>,
    plan: Vec<Copy>,
    /// In two files: nothing is suggested, and the person says which one goes.
    between: Option<(ElemKey, ElemKey)>,
    /// Marked, but not here: they are in two files, or were approved.
    left_out: usize,
    with_issue: bool,
}

impl Removal {
    /// How many can go.
    fn ready(&self) -> usize {
        self.plan.iter().filter(|c| c.done.is_ok()).count()
    }
}

pub(super) fn is_duplicate(r: &ClashRecord) -> bool {
    matches!(r.kind, ClashKind::Duplicate { .. })
}

impl ClarezaApp {
    fn elements_of(&self, r: &ClashRecord) -> Option<(ElemKey, ElemKey)> {
        let scene = &self.project.scene;
        Some((scene.key_of(r.elem_a?)?, scene.key_of(r.elem_b?)?))
    }

    /// Of these clashes, the pairs that can go together: in the same file and
    /// not approved.
    fn removable(&self, ids: &[u32]) -> Vec<(ElemKey, ElemKey)> {
        let here = self.project.clashes.iter().filter(|r| ids.contains(&r.id));
        here.filter(|r| is_duplicate(r) && r.status != ClashStatus::Approved)
            .filter_map(|r| self.elements_of(r))
            .filter(|(a, b)| a.model == b.model)
            .collect()
    }

    /// The button for the marked ones, if there are duplicates in the list.
    pub(super) fn remove_marked_button(&mut self, ui: &mut Ui, shown: &[u32], marked: &[u32]) {
        let mut all = self.project.clashes.iter();
        if !all.any(|r| is_duplicate(r) && shown.contains(&r.id)) {
            return;
        }
        let pairs = self.removable(marked);
        let button = egui::Button::new(format!("{}  {}", icon::ERASER, t!("dup-button")));
        if ui
            .add_enabled(!pairs.is_empty(), button)
            .on_hover_text(t!("dup-button-tip"))
            .on_disabled_hover_text(t!("dup-button-none"))
            .clicked()
        {
            let left_out = marked.len() - pairs.len();
            let pairs = duplicates::suggest(&self.project.scene, &pairs);
            self.ask_removal(pairs.into_iter().flatten().collect(), None, left_out);
        }
    }

    /// The button of a single pair.
    pub(super) fn remove_one(&mut self, id: u32) {
        let rec = self.project.clashes.iter().find(|r| r.id == id);
        let Some(pair) = rec.and_then(|r| self.elements_of(r)) else {
            return;
        };
        match duplicates::suggest(&self.project.scene, &[pair])[0] {
            Some(p) => self.ask_removal(vec![p], None, 0),
            None => self.ask_removal(Vec::new(), Some(pair), 0),
        }
    }

    fn ask_removal(
        &mut self,
        pairs: Vec<Pair>,
        between: Option<(ElemKey, ElemKey)>,
        left_out: usize,
    ) {
        self.clash.removal = Some(Removal {
            plan: duplicates::plan(&self.project.scene, &pairs),
            pairs,
            between,
            left_out,
            with_issue: false,
        });
    }

    pub(in crate::app) fn remove_duplicates_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut ask) = self.clash.removal.take() else {
            return;
        };
        let scene = &self.project.scene;
        let has = |k: ElemKey| {
            let m = scene.model(k.model);
            m.is_some_and(|m| m.model.entity(k.id).is_some())
        };
        let both = ask.between.iter().flat_map(|(a, b)| [*a, *b]);
        let mut all = (ask.pairs.iter().flat_map(|p| [p.gone, p.keep])).chain(both);
        if !all.all(has) {
            // The model was closed or changed meanwhile.
            return;
        }
        let (mut go, mut cancel, mut changed) = (false, false, false);
        let ready = ask.ready();
        let modal = egui::Modal::new(egui::Id::unique("clareza-duplicates")).show(ctx, |ui| {
            ui.set_width(620.0);
            ui.heading(format!("{}  {}", icon::ERASER, t!("dup-title")));
            ui.label(match ask.between {
                Some(_) => t!("dup-about-between"),
                None => t!("dup-about"),
            });
            if ask.left_out > 0 {
                let text = t!("dup-left-out", n = ask.left_out);
                ui.label(RichText::new(text).color(theme::text_dim()));
            }
            ui.add_space(6.0);
            if let Some((a, b)) = ask.between {
                for (gone, keep) in [(a, b), (b, a)] {
                    let pair = Pair { gone, keep };
                    let file = scene.model(gone.model).map_or("", |m| m.name.as_str());
                    let name = duplicates::label(scene, gone);
                    let text = t!("dup-from-file", file = file, name = name);
                    if ui.radio(ask.pairs == [pair], text).clicked() {
                        ask.pairs = vec![pair];
                        changed = true;
                    }
                }
                ui.add_space(6.0);
            }
            let mut swap = None;
            egui::ScrollArea::vertical()
                .max_height((ctx.content_rect().height() - 330.0).max(120.0))
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    for (i, c) in ask.plan.iter().take(LISTED).enumerate() {
                        if i > 0 {
                            ui.separator();
                        }
                        ui.push_id(i, |ui| {
                            let can_swap = ask.between.is_none();
                            if self.copy_row(ui, c, can_swap) {
                                swap = Some(c.pair.gone);
                            }
                        });
                    }
                    if ask.plan.len() > LISTED {
                        ui.label(t!("and-more", n = ask.plan.len() - LISTED));
                    }
                });
            if let Some(gone) = swap {
                for p in ask.pairs.iter_mut().filter(|p| p.gone == gone) {
                    *p = p.swapped();
                }
                changed = true;
            }
            ui.add_space(6.0);
            ui.label(format!("{}  {}", icon::INFO, t!("dup-comes-back")));
            ui.checkbox(&mut ask.with_issue, t!("dup-with-issue"));
            ui.add_space(8.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                cancel = ui.button(t!("cancel")).clicked();
                let text = RichText::new(t!("dup-go", n = ready)).strong();
                go = ui.add_enabled(ready > 0, egui::Button::new(text)).clicked();
            });
        });
        if go {
            self.remove_copies(&ask);
        } else if !cancel && !modal.should_close() {
            if changed {
                ask.plan = duplicates::plan(&self.project.scene, &ask.pairs);
            }
            self.clash.removal = Some(ask);
        }
    }

    /// `true`: the other one should go.
    fn copy_row(&self, ui: &mut Ui, c: &Copy, can_swap: bool) -> bool {
        let scene = &self.project.scene;
        let (gone, keep) = duplicates::names(scene, c.pair);
        let mut swap = false;
        ui.horizontal(|ui| {
            swap = can_swap && icon_button(ui, icon::ARROWS_DOWN_UP, t!("dup-swap"));
            ui.vertical(|ui| {
                let row = |ui: &mut Ui, what: &str, name: String| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(what).strong());
                        ui.label(name);
                    });
                };
                row(ui, t!("dup-goes-short"), gone);
                row(ui, t!("dup-stays-short"), keep);
            });
        });
        if let Err(why) = &c.done {
            let text = t!("dup-cannot", why = why);
            ui.colored_label(theme::warn(), format!("{}  {text}", icon::WARNING));
            return swap;
        }
        let small = |ui: &mut Ui, text: String| {
            ui.label(RichText::new(text).small().color(theme::text_dim()));
        };
        for note in c.notes(scene) {
            small(ui, note);
        }
        if !c.lost.is_empty() {
            let title = RichText::new(t!("dup-only-there", n = c.lost.len())).small();
            egui::CollapsingHeader::new(title).show(ui, |ui| {
                for d in &c.lost {
                    small(ui, lost_line(d));
                }
            });
        }
        swap
    }

    fn remove_copies(&mut self, ask: &Removal) {
        let scene = &self.project.scene;
        // Of now: something may have changed with the question open.
        let plan = duplicates::plan(scene, &ask.pairs);
        let goes: Vec<Copy> = plan.into_iter().filter(|c| c.done.is_ok()).collect();
        let Some(first) = goes.first() else { return };
        let draft = (ask.with_issue)
            .then(|| Draft::from_copies(scene, &self.project.clashes, &goes))
            .flatten();
        let key = first.pair.gone;
        let label = match goes.len() {
            1 => t!("dup-step", name = duplicates::label(scene, key)),
            n => t!("dup-removed", n = n),
        };
        let ops = duplicates::ops(scene, &goes);
        self.leave_clash();
        self.apply_edit_step(label, ops);
        let m = self.project.scene.model(key.model);
        if m.is_some_and(|m| m.model.entity(key.id).is_none()) {
            self.clash.marked.clear();
            self.open_draft(draft);
        }
    }
}
