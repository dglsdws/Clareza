use super::*;

impl SectionState {
    /// `true` if point `p` is on the clipped (invisible) side of any active
    /// plane.
    fn is_clipped(&self, p: Vec3) -> bool {
        self.active_planes()
            .into_iter()
            .any(|pl| p.dot(pl.truncate()) + pl.w < 0.0)
    }
}

#[test]
fn section_follows_realignment_and_new_bounds() {
    let mut s = SectionState::default();
    s.reset_to_bounds(Vec3::ZERO, Vec3::splat(10.0));
    s.planes[2].position = 3.0;
    s.box_min = Vec3::splat(2.0);
    s.box_max = Vec3::splat(8.0);
    s.translate(Vec3::new(100.0, 0.0, -1.0));
    assert_eq!(s.planes[2].position, 2.0);
    assert_eq!(s.box_min, Vec3::new(102.0, 2.0, 1.0));
    assert!(s.model_bounds.0.x > 99.0);
    // A model was removed: the limits shrink, the section stays within
    // them.
    s.update_bounds(Vec3::new(100.0, 0.0, -1.0), Vec3::new(105.0, 5.0, 4.0));
    assert!(s.box_max.x <= s.model_bounds.1.x && s.box_max.x < 108.0);
    assert_eq!(s.box_min, Vec3::new(102.0, 2.0, 1.0));
    // Whole box outside the new limits: goes back to covering everything.
    s.update_bounds(Vec3::splat(-50.0), Vec3::splat(-40.0));
    assert_eq!((s.box_min, s.box_max), s.model_bounds);
}

#[test]
fn section_box_clips_outside_points() {
    let mut s = SectionState::default();
    s.reset_to_bounds(Vec3::ZERO, Vec3::splat(10.0));
    s.mode = SectionMode::Box;
    s.box_min = Vec3::new(1.0, 2.0, 3.0);
    s.box_max = Vec3::new(5.0, 6.0, 7.0);

    assert!(!s.is_clipped(Vec3::new(3.0, 4.0, 5.0)));
    assert!(s.is_clipped(Vec3::new(0.5, 4.0, 5.0)));
    assert!(s.is_clipped(Vec3::new(3.0, 4.0, 7.5)));
    assert_eq!(s.active_planes().len(), 6);
}

#[test]
fn axis_plane_normal_and_invert() {
    let mut s = SectionState::default();
    s.reset_to_bounds(Vec3::ZERO, Vec3::splat(10.0));
    s.mode = SectionMode::Planes;
    s.planes[2] = AxisPlane {
        enabled: true,
        position: 4.0,
        inverted: false,
    };
    // Default: keeps z <= 4.0.
    assert!(!s.is_clipped(Vec3::new(0.0, 0.0, 3.0)));
    assert!(s.is_clipped(Vec3::new(0.0, 0.0, 5.0)));

    s.planes[2].inverted = true;
    // Inverted: keeps z >= 4.0.
    assert!(s.is_clipped(Vec3::new(0.0, 0.0, 3.0)));
    assert!(!s.is_clipped(Vec3::new(0.0, 0.0, 5.0)));
}
