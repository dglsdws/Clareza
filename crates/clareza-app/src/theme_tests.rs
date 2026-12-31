use super::*;

#[test]
fn number_fields_show_the_decimal_mark() {
    let ctx = egui::Context::default();
    apply(&ctx, Colors::PRESETS[0].1);
    let format = ctx.global_style().number_formatter.clone();
    assert_eq!(format.format(1.5, 1..=3), "1.5");
    assert_eq!(format.format(2.0, 3..=3), "2.000");
}

#[test]
fn text_is_legible_on_any_background() {
    let steps = [0u8, 60, 110, 128, 150, 200, 255];
    let mut all: Vec<Colors> = Colors::PRESETS.iter().map(|(_, c)| *c).collect();
    for r in steps {
        for g in steps {
            for b in steps {
                all.push(Colors {
                    base: [r, g, b],
                    accent: [b, r, g],
                });
            }
        }
    }
    for c in all {
        let p = Palette::new(c);
        let bg = p.bg_panel;
        // On a medium gray not even pure black reaches 7.
        assert!(contrast(p.strong, bg) >= 4.5, "{c:?}");
        assert!(contrast(p.text, bg) >= 4.5, "{c:?}");
        assert!(contrast(p.text_dim, bg) >= 4.5, "{c:?}");
        assert!(contrast(p.on_accent, p.accent) >= 3.0, "{c:?}");
        for t in [p.accent_text, p.ok, p.warn, p.error] {
            assert!(contrast(t, bg) >= MIN_CONTRAST, "{c:?}");
        }
    }
}

#[test]
fn default_theme_keeps_the_original_look() {
    let p = Palette::new(Colors::default());
    assert!(p.dark);
    for (got, was) in [
        (p.bg_deep, [0x17, 0x19, 0x1d]),
        (p.bg_float, [0x25, 0x29, 0x30]),
        (p.bg_widget, [0x38, 0x3e, 0x48]),
        (p.bg_hover, [0x42, 0x49, 0x55]),
        (p.border, [0x34, 0x39, 0x42]),
        (p.accent_text, [0x4a, 0x82, 0xd7]),
        (p.text, [0xd6, 0xd9, 0xde]),
        (p.text_dim, [0x8b, 0x91, 0x9a]),
        (p.error, [0xe0, 0x5a, 0x50]),
    ] {
        let got = [got.r(), got.g(), got.b()];
        let near = got.iter().zip(was).all(|(a, b)| a.abs_diff(b) <= 10);
        assert!(near, "{got:?} != {was:?}");
    }
}
