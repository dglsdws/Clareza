use super::*;
use glam::DVec3;

fn axis(tag: &str, a: [f64; 2], b: [f64; 2]) -> GridAxis {
    GridAxis {
        tag: tag.into(),
        start: DVec3::new(a[0], a[1], 0.0),
        end: DVec3::new(b[0], b[1], 0.0),
    }
}

/// Grid with unequal spacings: 1, 2, 3, 4 and A, B, C.
fn grid() -> Vec<GridAxis> {
    let mut g = Vec::new();
    for (t, x) in [("1", 0.0), ("2", 5.0), ("3", 11.0), ("4", 15.0)] {
        g.push(axis(t, [x, -2.0], [x, 14.0]));
    }
    for (t, y) in [("A", 0.0), ("B", 7.0), ("C", 12.0)] {
        g.push(axis(t, [-2.0, y], [17.0, y]));
    }
    g
}

fn moved(axes: &[GridAxis], angle: f64, shift: DVec2) -> Vec<GridAxis> {
    let r = DMat2::from_angle(angle);
    let go = |p: DVec3| (r * p.truncate() + shift).extend(p.z);
    axes.iter()
        .map(|a| GridAxis {
            tag: a.tag.clone(),
            start: go(a.start),
            end: go(a.end),
        })
        .collect()
}

fn assert_fits(fixed: &[GridAxis], moving: &[GridAxis], fit: &AxesFit) {
    for a in moved(moving, fit.motion.angle, fit.motion.shift) {
        let b = fixed.iter().find(|b| b.tag == a.tag).unwrap();
        let (ang, dist) = crate::survey::axis_deviation(b, &a);
        let ok = ang < 1e-6 && dist < 1e-6;
        assert_eq!(ok, !fit.off.contains(&a.tag), "{}: {ang} {dist}", a.tag);
    }
}

#[test]
fn undoes_shift_and_rotation() {
    let fixed = grid();
    for degrees in [0.0, 0.3, 37.0, 90.0, 135.0, 180.0, -110.0] {
        let shift = DVec2::new(680_000.3, 7_400_000.7);
        let moving = moved(&fixed, f64::to_radians(degrees), shift);
        let fit = fit_axes(&fixed, &moving).unwrap();
        assert_eq!((fit.matched, fit.off.len()), (7, 0), "{degrees}");
        assert_fits(&fixed, &moving, &fit);
    }
}

#[test]
fn axes_drawn_backwards_still_match() {
    let fixed = grid();
    let mut moving = moved(&fixed, 0.2, DVec2::new(3.0, -4.0));
    for a in moving.iter_mut().step_by(2) {
        std::mem::swap(&mut a.start, &mut a.end);
    }
    let fit = fit_axes(&fixed, &moving).unwrap();
    assert!((fit.motion.angle + 0.2).abs() < 1e-9);
    assert_fits(&fixed, &moving, &fit);
}

#[test]
fn a_misplaced_axis_is_reported_and_ignored() {
    let fixed = grid();
    let mut moving = moved(&fixed, 0.0, DVec2::new(0.3, 0.0));
    moving[2].start.x += 0.15;
    moving[2].end.x += 0.15;
    let fit = fit_axes(&fixed, &moving).unwrap();
    assert_eq!(fit.off, ["3"]);
    assert!((fit.motion.shift - DVec2::new(-0.3, 0.0)).length() < 1e-9);
}

#[test]
fn two_axes_take_the_smaller_turn() {
    let fixed = vec![grid()[0].clone(), grid()[4].clone()];
    let moving = moved(&fixed, 0.1, DVec2::new(1.0, 2.0));
    let fit = fit_axes(&fixed, &moving).unwrap();
    assert!((fit.motion.angle + 0.1).abs() < 1e-9);
}

#[test]
fn explains_when_it_cannot_fit() {
    let g = grid();
    assert_eq!(fit_axes(&g, &g[..1]), Err(AxesError::NothingInCommon));
    assert_eq!(fit_axes(&g, &g[..3]), Err(AxesError::OneDirection));
    // A repeated name cannot serve as a reference.
    let twice = [g.clone(), moved(&g, 0.0, DVec2::splat(50.0))].concat();
    assert_eq!(fit_axes(&twice, &g), Err(AxesError::NothingInCommon));
    // All spacings different.
    let mut other = g.clone();
    for (i, a) in other.iter_mut().enumerate() {
        let d = DVec3::splat((i * i) as f64);
        (a.start, a.end) = (a.start + d, a.end + d);
    }
    assert_eq!(fit_axes(&g, &other), Err(AxesError::Disagree));
}
