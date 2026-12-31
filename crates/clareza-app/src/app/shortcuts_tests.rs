use eframe::egui::{Event, Key, Modifiers};

use super::*;

fn tap(key: Key, modifiers: Modifiers) -> [Event; 2] {
    [true, false].map(|pressed| Event::Key {
        key,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers,
    })
}

#[test]
fn ctrl_released_within_the_frame_still_counts() {
    let of = |key, held| pressed(&tap(key, held));
    assert_eq!(of(Key::Comma, Modifiers::COMMAND), [Shortcut::Settings]);
    assert_eq!(of(Key::Num1, Modifiers::COMMAND), [Shortcut::Navigator]);
    assert_eq!(of(Key::X, Modifiers::COMMAND), []);
    assert_eq!(of(Key::X, Modifiers::NONE), [Shortcut::Xray]);
    assert_eq!(of(Key::H, Modifiers::SHIFT), [Shortcut::ShowAll]);
    assert_eq!(of(Key::H, Modifiers::NONE), [Shortcut::Hide]);
    assert_eq!(of(Key::ArrowLeft, Modifiers::ALT), [Shortcut::Back]);
    assert_eq!(of(Key::ArrowLeft, Modifiers::NONE), []);
    assert_eq!(of(Key::F1, Modifiers::NONE), [Shortcut::Help]);
    assert_eq!(of(Key::F1, Modifiers::COMMAND), [Shortcut::Ribbon]);
}

#[test]
fn a_dialog_keeps_the_keyboard_from_the_window() {
    let ctx = egui::Context::default();
    assert!(!is_covered(&ctx));
    for _ in 0..3 {
        let mut out = ctx.run_ui(Default::default(), |ui| {
            egui::Modal::new(egui::Id::unique("dialog")).show(ui.ctx(), |ui| ui.button("ok"));
        });
        out.textures_delta.clear();
    }
    assert!(is_covered(&ctx));
}
