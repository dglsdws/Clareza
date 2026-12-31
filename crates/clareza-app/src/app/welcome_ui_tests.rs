use super::*;

#[test]
fn both_drawings_open() {
    for png in [ON_LIGHT, ON_DARK] {
        assert!(clareza_core::session::decode_image(png).is_some());
    }
}

#[test]
fn shrinking_keeps_the_edge_colour() {
    // Half opaque, half empty: the average is the same color, half
    // transparent.
    let blue = Color32::from_rgb(40, 100, 200);
    let image = ColorImage::new([2, 2], vec![blue, Color32::TRANSPARENT, blue, blue]);
    let small = shrink(&image, 1);
    assert_eq!(small.resolution(), [1, 1]);
    assert_eq!(small.pixels()[0].to_array(), [30, 75, 150, 191]);
}
