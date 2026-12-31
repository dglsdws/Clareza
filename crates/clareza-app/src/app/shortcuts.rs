//! Keyboard shortcuts of the main window. Opening, saving, undoing and redoing
//! are in `ClarezaApp::ui`, since they also work while typing.

use eframe::egui;

use super::*;

/// Shortcuts of the main window.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Shortcut {
    Fit,
    Escape,
    Hide,
    ShowAll,
    Isolate,
    Xray,
    Ortho,
    Back,
    Forward,
    Settings,
    Navigator,
    Properties,
    Tools,
    Table,
    Ribbon,
    Focus,
    Help,
}

impl Shortcut {
    /// `held` is what was down when the key went down. By the end of the frame,
    /// on a slow computer, Ctrl may already be up: Ctrl+X would become X.
    fn of(key: egui::Key, held: egui::Modifiers) -> Option<Self> {
        use egui::Key;
        let ctrl = held.command;
        Some(match key {
            Key::F11 => Self::Focus,
            Key::ArrowLeft if held.alt && !held.shift => Self::Back,
            Key::ArrowRight if held.alt && !held.shift => Self::Forward,
            Key::Comma if ctrl => Self::Settings,
            Key::Num1 if ctrl => Self::Navigator,
            Key::Num2 if ctrl => Self::Properties,
            Key::Num3 if ctrl => Self::Tools,
            Key::Num4 if ctrl => Self::Table,
            Key::F1 if ctrl => Self::Ribbon,
            _ if ctrl || held.alt => return None,
            Key::F1 => Self::Help,
            Key::F => Self::Fit,
            Key::Escape => Self::Escape,
            Key::H if held.shift => Self::ShowAll,
            Key::H => Self::Hide,
            Key::I => Self::Isolate,
            Key::X => Self::Xray,
            Key::O => Self::Ortho,
            _ => return None,
        })
    }
}

/// Shortcuts among the events of a frame, each one only once.
fn pressed(events: &[egui::Event]) -> Vec<Shortcut> {
    let mut found = Vec::new();
    for event in events {
        if let egui::Event::Key {
            key,
            pressed: true,
            // Held down, it would turn on and off without stopping.
            repeat: false,
            modifiers,
            ..
        } = event
            && let Some(s) = Shortcut::of(*key, *modifiers)
            && !found.contains(&s)
        {
            found.push(s);
        }
    }
    found
}

/// A dialog covers the window, and the keys are for it. Without a text field it
/// does not ask for the keyboard: Ctrl+Z would undo what it is asking about.
pub(super) fn is_covered(ctx: &egui::Context) -> bool {
    ctx.memory(|m| m.top_modal_layer()).is_some()
}

impl ClarezaApp {
    pub(super) fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        // Esc cancels the drag of a panel, without clearing the selection.
        if self.dock.dragging() {
            return;
        }
        if ctx.egui_wants_keyboard_input() || is_covered(ctx) {
            return;
        }
        let pressed = ctx.input(|i| pressed(&i.events));
        for shortcut in pressed {
            self.run_shortcut(ctx, shortcut);
        }
    }

    fn run_shortcut(&mut self, ctx: &egui::Context, shortcut: Shortcut) {
        // Like their buttons, some only with a model open.
        let has_model = !self.project.scene.models.is_empty();
        match shortcut {
            Shortcut::Fit => self.fit_selection(),
            // With a menu open, Esc only closes the menu.
            Shortcut::Escape if egui::Popup::is_any_open(ctx) => {}
            Shortcut::Escape => self.escape(),
            Shortcut::Hide => self.hide_selection(),
            Shortcut::Isolate => self.isolate_selection(),
            Shortcut::ShowAll if has_model => {
                self.run(Change::ShowAll);
            }
            Shortcut::Xray if has_model => {
                self.run(Change::Xray(!self.project.view.xray));
            }
            Shortcut::Ortho if has_model => {
                self.run(Change::Ortho(!self.project.camera.ortho));
            }
            Shortcut::ShowAll | Shortcut::Xray | Shortcut::Ortho => {}
            Shortcut::Back => {
                let _ = self.act(Action::Back);
            }
            Shortcut::Forward => {
                let _ = self.act(Action::Forward);
            }
            Shortcut::Settings => self.settings.open = !self.settings.open,
            Shortcut::Navigator => self.toggle_navigator(),
            Shortcut::Properties => self.toggle_pane(Pane::Properties),
            Shortcut::Tools => {
                self.show_tools = self.focus_mode || !self.show_tools;
                self.focus_mode = false;
            }
            Shortcut::Table => self.toggle_pane(Pane::Table),
            Shortcut::Ribbon => self.ribbon_collapsed = !self.ribbon_collapsed,
            Shortcut::Focus => self.toggle_focus_mode(),
            Shortcut::Help => self.open_help(),
        }
    }

    /// Leaves what is going on, one thing at a time; with nothing, clears the
    /// selection.
    fn escape(&mut self) {
        if self.script.is_asking() {
            self.answer_ask(None);
        } else if self.walker.placing {
            self.walker.placing = false;
        } else if self.walking() {
            self.stop_walking();
        } else if self.align_points.is_some() {
            self.cancel_point_align();
        } else if self.lives.is_picking() {
            self.lives.cancel_pick();
        } else if self.project.measure.mode != MeasureMode::Off {
            if self.project.measure.pending_point.is_some()
                || self.project.measure.pending_element.is_some()
            {
                self.project.measure.pending_point = None;
                self.project.measure.pending_element = None;
            } else {
                self.project.measure.set_mode(MeasureMode::Off);
            }
        } else {
            self.select_geometry(None, false);
        }
    }
}

#[cfg(test)]
#[path = "shortcuts_tests.rs"]
mod tests;
