use clareza_geometry::MeshPart;

use super::*;

const BODY: Body = Body {
    eye: 1.65,
    fov: 1.0,
};
const DT: f32 = 1.0 / 60.0;

fn block(class: &str, lo: [f32; 3], hi: [f32; 3]) -> ElementMesh {
    let positions: Vec<[f32; 3]> = (0..8)
        .map(|k| std::array::from_fn(|a| if k >> a & 1 == 1 { hi[a] } else { lo[a] }))
        .collect();
    let quads = [
        [0, 1, 3, 2],
        [4, 5, 7, 6],
        [0, 1, 5, 4],
        [2, 3, 7, 6],
        [0, 2, 6, 4],
        [1, 3, 7, 5],
    ];
    ElementMesh {
        id: 1,
        class: class.into(),
        parts: vec![MeshPart {
            normals: vec![[0.0, 0.0, 1.0]; 8],
            positions,
            indices: quads
                .iter()
                .flat_map(|[a, b, c, d]| [*a, *b, *c, *a, *c, *d])
                .collect(),
            color: [1.0; 4],
        }],
        lines: Vec::new(),
        default_visible: true,
        far_away: false,
        bounds: (lo, hi),
    }
}

fn floor() -> ElementMesh {
    block("IfcSlab", [-10.0, -10.0, -0.2], [10.0, 10.0, 0.0])
}

struct Test {
    elements: Vec<ElementMesh>,
    clips: Vec<Vec4>,
    walker: Walker,
    camera: OrbitCamera,
}

impl Test {
    /// Someone at `at`, looking toward +X.
    fn new(elements: Vec<ElementMesh>, at: Vec3) -> Self {
        let mut t = Self {
            elements,
            clips: Vec::new(),
            walker: Walker::default(),
            camera: OrbitCamera {
                yaw: std::f32::consts::PI,
                pitch: 0.0,
                ..Default::default()
            },
        };
        t.walker.start(Mode::Walk, at, &mut t.camera, BODY);
        t
    }

    fn run(&mut self, input: Input, seconds: f32, dt: f32) {
        let world = World {
            elements: &self.elements,
            clip_planes: &self.clips,
            visible: &|_| true,
        };
        for _ in 0..(seconds / dt).round() as usize {
            self.walker.step(input, dt, &world, &mut self.camera, BODY);
        }
    }

    fn ahead(&mut self, seconds: f32) {
        self.run(FORWARD, seconds, DT);
    }

    fn feet(&self) -> Vec3 {
        self.walker.active.expect("andando").feet
    }
}

const FORWARD: Input = Input {
    forward: 1.0,
    right: 0.0,
    up: 0.0,
    turn: 0.0,
    run: false,
};

#[test]
fn walks_on_the_floor_at_eye_height() {
    let mut t = Test::new(vec![floor()], Vec3::ZERO);
    t.ahead(1.0);
    let f = t.feet();
    assert!((f - Vec3::new(1.8, 0.0, 0.0)).length() < 0.02, "{f}");
    assert!((t.camera.eye().z - 1.65).abs() < 1e-3);
}

#[test]
fn walls_stop_and_let_slide() {
    let wall = || block("IfcWall", [2.0, -9.0, 0.0], [2.1, 9.0, 3.0]);
    // Running and at a low frame rate, to try to get through.
    for (run, dt) in [(false, DT), (true, 0.1)] {
        let mut t = Test::new(vec![floor(), wall()], Vec3::ZERO);
        t.run(Input { run, ..FORWARD }, 3.0, dt);
        assert!((t.feet().x - (2.0 - RADIUS)).abs() < 0.02, "{}", t.feet());
    }
    // Diagonally, slides along the wall.
    let mut t = Test::new(vec![floor(), wall()], Vec3::ZERO);
    t.run(
        Input {
            right: 1.0,
            ..FORWARD
        },
        3.0,
        DT,
    );
    assert!(t.feet().x < 2.0 - RADIUS + 0.02, "{}", t.feet());
    assert!(t.feet().y < -3.0, "{}", t.feet());
}

#[test]
fn stairs_go_up_and_down() {
    let mut els = vec![floor()];
    for k in 0..10 {
        let (x, z) = (1.0 + k as f32 * 0.25, (k + 1) as f32 * 0.19);
        els.push(block(
            "IfcStairFlight",
            [x, -1.0, z - 0.19],
            [x + 0.25, 1.0, z],
        ));
    }
    els.push(block("IfcSlab", [3.5, -5.0, 1.7], [9.0, 5.0, 1.9]));
    let mut t = Test::new(els, Vec3::ZERO);
    t.ahead(3.0);
    assert!((t.feet().z - 1.9).abs() < 1e-3, "{}", t.feet());
    t.run(
        Input {
            forward: -1.0,
            ..FORWARD
        },
        3.0,
        DT,
    );
    assert!(t.feet().z.abs() < 1e-3, "{}", t.feet());
}

/// Wavy terrain of `n × n` squares of 0.5 m, surface only.
fn terrain(n: u32) -> ElementMesh {
    let height = |x: f32, y: f32| 3.0 * (x * 0.2).sin() + 2.0 * (y * 0.15).cos();
    let half = n as f32 * 0.25;
    let mut el = block(
        "IfcGeographicElement",
        [-half, -half, -5.0],
        [half, half, 5.0],
    );
    let part = &mut el.parts[0];
    part.positions.clear();
    part.indices.clear();
    for j in 0..=n {
        for i in 0..=n {
            let (x, y) = (i as f32 * 0.5 - half, j as f32 * 0.5 - half);
            part.positions.push([x, y, height(x, y)]);
            if i < n && j < n {
                let k = j * (n + 1) + i;
                let up = k + n + 1;
                part.indices.extend([k, k + 1, up, k + 1, up + 1, up]);
            }
        }
    }
    el
}

#[test]
fn follows_the_terrain() {
    // Ramps of up to 33 degrees, running uphill and downhill.
    let mut t = Test::new(vec![terrain(120)], Vec3::Z * 2.0);
    for _ in 0..40 {
        t.run(
            Input {
                run: true,
                ..FORWARD
            },
            0.1,
            DT,
        );
        let f = t.feet();
        let ground = 3.0 * (f.x * 0.2).sin() + 2.0 * (f.y * 0.15).cos();
        assert!((f.z - ground).abs() < 0.15, "{f} ground {ground}");
        assert!(!t.walker.no_floor());
    }
    assert!(t.feet().x > 20.0, "{}", t.feet());
}

#[test]
fn high_ledges_block() {
    for h in [0.4, 0.5, 0.9, 1.5] {
        let ledge = block("IfcSlab", [2.0, -9.0, 0.0], [6.0, 9.0, h]);
        let mut t = Test::new(vec![floor(), ledge], Vec3::ZERO);
        t.ahead(3.0);
        assert_eq!(t.feet().z, 0.0, "h={h}");
        assert!(t.feet().x < 2.0, "h={h} {}", t.feet());
    }
}

#[test]
fn falls_to_the_floor_below() {
    let upper = block("IfcSlab", [-1.0, -1.0, 2.8], [1.0, 1.0, 3.0]);
    let mut t = Test::new(vec![floor(), upper], Vec3::Z * 3.0);
    t.ahead(0.3);
    assert_eq!(t.feet().z, 3.0);
    t.ahead(0.5);
    let z = t.feet().z;
    assert!(z < 3.0 && z > 0.0, "ainda caindo: {z}");
    t.ahead(1.0);
    assert_eq!(t.feet().z, 0.0);
}

#[test]
fn keeps_the_height_where_there_is_no_floor() {
    let mut t = Test::new(vec![floor()], Vec3::X * 9.5);
    t.ahead(2.0);
    assert!(t.walker.no_floor());
    assert_eq!(t.feet().z, 0.0);
    assert!(t.feet().x > 12.0);
}

#[test]
fn doors_and_clipped_walls_do_not_block() {
    let wall = |class| block(class, [2.0, -9.0, 0.0], [2.1, 9.0, 3.0]);
    let mut t = Test::new(vec![floor(), wall("IfcDoor")], Vec3::ZERO);
    t.ahead(2.0);
    assert!(t.feet().x > 3.0);
    // A clip that hides everything above 10 cm: the wall doesn't block.
    let mut t = Test::new(vec![floor(), wall("IfcWall")], Vec3::ZERO);
    t.clips = vec![Vec4::new(0.0, 0.0, -1.0, 0.1)];
    t.ahead(2.0);
    assert!(t.feet().x > 3.0);
}

#[test]
fn hiding_a_wall_opens_the_way() {
    let wall = block("IfcWall", [2.0, -9.0, 0.0], [2.1, 9.0, 3.0]);
    let mut t = Test::new(vec![floor(), wall], Vec3::ZERO);
    t.ahead(2.0);
    assert!(t.feet().x < 2.0);
    let world = World {
        elements: &t.elements,
        clip_planes: &[],
        visible: &|i| i != 1,
    };
    for _ in 0..60 {
        t.walker.step(FORWARD, DT, &world, &mut t.camera, BODY);
    }
    assert!(t.feet().x > 3.0, "{}", t.feet());
}

#[test]
fn passes_under_a_beam_but_not_a_low_one() {
    for (z, passes) in [(2.0, true), (1.5, false)] {
        let beam = block("IfcBeam", [2.0, -9.0, z], [2.3, 9.0, z + 0.4]);
        let mut t = Test::new(vec![floor(), beam], Vec3::ZERO);
        t.ahead(3.0);
        assert_eq!(t.feet().x > 3.0, passes, "z={z} {}", t.feet());
    }
}

#[test]
fn placing_on_a_wall_starts_in_front_of_it() {
    let els = vec![floor(), block("IfcWall", [2.0, -9.0, 0.0], [2.1, 9.0, 3.0])];
    let mut t = Test::new(els, Vec3::ZERO);
    let world = World {
        elements: &t.elements,
        clip_planes: &[],
        visible: &|_| true,
    };
    t.walker
        .place(Vec3::new(2.0, 1.0, 1.4), &world, &mut t.camera, BODY);
    let f = t.feet();
    assert!(f.x < 2.0 - RADIUS + 0.02 && f.x > 1.5, "{f}");
    assert_eq!(f.z, 0.0);
}

#[test]
fn flying_goes_through_and_leaves_the_eye_in_place() {
    let mut t = Test::new(
        vec![block("IfcWall", [2.0, -9.0, 0.0], [2.1, 9.0, 3.0])],
        Vec3::ZERO,
    );
    t.camera.pitch = 0.3;
    t.walker.fly(&mut t.camera, BODY);
    t.ahead(1.0);
    let eye = t.camera.eye();
    assert!(eye.x > 4.0 && eye.z < 1.0, "{eye}");
    t.walker.stop(&mut t.camera, &|_, _| 30.0);
    assert!(!t.camera.first_person);
    assert_eq!(t.camera.distance, 30.0);
    assert!((t.camera.eye() - eye).length() < 1e-3);
}

/// Turning it on and off without moving changes neither center nor zoom,
/// and the cube keeps rotating around the same center.
#[test]
fn leaving_without_moving_restores_the_orbit() {
    for ortho in [false, true] {
        let mut cam = OrbitCamera {
            ortho,
            ..Default::default()
        };
        cam.fit(Vec3::ZERO, Vec3::new(80.0, 40.0, 30.0));
        let (pose, fov) = (Pose::of(&cam), cam.fov_y);
        let nowhere = |_: Vec3, _: Vec3| -> f32 { panic!("did not move") };

        let mut w = Walker::default();
        w.fly(&mut cam, BODY);
        w.stop(&mut cam, &nowhere);
        assert_eq!((Pose::of(&cam), cam.fov_y), (pose, fov));

        w.fly(&mut cam, BODY);
        cam.yaw += 0.1;
        w.check_camera(&mut cam, &nowhere);
        assert!(w.mode().is_none());
        assert_eq!((cam.target, cam.distance), (pose.target, pose.distance));
    }
}

#[test]
fn looking_around_turns_in_place() {
    let mut t = Test::new(vec![floor()], Vec3::ZERO);
    let eye = t.camera.eye();
    t.walker.look(100.0, 50.0, &mut t.camera, BODY);
    let f = t.camera.forward();
    assert!((t.camera.eye() - eye).length() < 1e-4);
    // Dragging right and down looks right and down.
    assert!(f.y < -0.2 && f.z < -0.1, "{f}");
    t.walker.check_camera(&mut t.camera, &|_, _| 30.0);
    assert_eq!(t.walker.mode(), Some(Mode::Walk));
}

#[test]
fn other_camera_commands_leave_the_mode() {
    let (lo, hi) = (Vec3::ZERO, Vec3::splat(10.0));
    let mut fitted = OrbitCamera::default();
    fitted.fit(lo, hi);

    let mut t = Test::new(vec![floor()], Vec3::ZERO);
    t.camera.fit(lo, hi);
    t.walker.check_camera(&mut t.camera, &|_, _| 30.0);
    assert!(t.walker.mode().is_none());
    assert_eq!(t.camera.distance, fitted.distance);
    assert_eq!(t.camera.fov_y, fitted.fov_y);

    // Realigning the models only shifts the scene: the walk goes on.
    let mut t = Test::new(vec![floor()], Vec3::ZERO);
    t.camera.target += Vec3::new(5.0, 0.0, 0.0);
    t.walker.check_camera(&mut t.camera, &|_, _| 30.0);
    assert_eq!(t.feet(), Vec3::new(5.0, 0.0, 0.0));
}

#[test]
#[ignore = "measures the time"]
fn terrain_cost() {
    let mut t = Test::new(vec![terrain(500)], Vec3::Z * 2.0);
    let start = std::time::Instant::now();
    t.run(
        Input {
            run: true,
            ..FORWARD
        },
        2.0,
        DT,
    );
    let ms = start.elapsed().as_secs_f64() * 1000.0 / 120.0;
    println!(
        "{} triangles: {ms:.2} ms per frame",
        t.elements[0].triangle_count()
    );
}

/// Walks over the sites of the file in `CLAREZA_IFC`.
#[test]
#[ignore = "needs a real file"]
fn walks_on_real_terrain() {
    let path = std::env::var("CLAREZA_IFC").expect("CLAREZA_IFC");
    let model = crate::scene::LoadedModel::load(path.into()).expect("leitura");
    let mut scene = crate::scene::Scene::default();
    scene.add(model);
    let mut elements = std::mem::take(&mut scene.geometry.elements);
    elements.retain(|e| e.class.eq_ignore_ascii_case("IfcGeographicElement"));
    assert!(!elements.is_empty(), "no site");
    for el in elements {
        let (lo, hi) = (Vec3::from(el.bounds.0), Vec3::from(el.bounds.1));
        let triangles = el.triangle_count();
        let mut t = Test::new(vec![el], lo);
        let (mut on, mut off, mut low, mut high) = (0, 0, f32::MAX, f32::MIN);
        for k in 0..100 {
            let f = |m: usize| ((k * m) % 100) as f32 / 100.0;
            let at = lo + (hi - lo) * Vec3::new(f(37), f(73), 1.0);
            t.camera.yaw = k as f32;
            t.walker.start(Mode::Walk, at, &mut t.camera, BODY);
            t.run(FORWARD, 4.0, DT);
            if t.walker.no_floor() {
                off += 1;
            } else {
                on += 1;
                low = low.min(t.feet().z);
                high = high.max(t.feet().z);
            }
        }
        println!(
            "{triangles} triangles, {:?} m: {on} on the site (z {low:.2} to {high:.2}), \
                 {off} outside the border; box z {:.2} to {:.2}",
            (hi - lo).truncate(),
            lo.z,
            hi.z
        );
    }
}

/// `cargo test -p clareza-app --release -- --ignored walk_cost` with
/// `CLAREZA_IFC` pointing to a file.
#[test]
#[ignore = "measures on a real file"]
fn walk_cost() {
    let path = std::env::var("CLAREZA_IFC").expect("CLAREZA_IFC");
    let model = crate::scene::LoadedModel::load(path.into()).expect("leitura");
    let mut scene = crate::scene::Scene::default();
    scene.add(model);
    let (lo, hi) = scene.geometry.bounds().expect("caixa");
    let (lo, hi) = (Vec3::from(lo), Vec3::from(hi));
    let mut t = Test::new(std::mem::take(&mut scene.geometry.elements), lo);
    let (mut worst, mut total, mut n) = (0.0f64, 0.0f64, 0);
    for k in 0..200 {
        let f = |m: usize| ((k * m) % 200) as f32 / 200.0;
        let at = lo + (hi - lo) * Vec3::new(f(37), f(73), 1.0);
        t.walker.start(Mode::Walk, at, &mut t.camera, BODY);
        for _ in 0..10 {
            let start = std::time::Instant::now();
            t.run(
                Input {
                    run: true,
                    ..FORWARD
                },
                DT,
                DT,
            );
            let ms = start.elapsed().as_secs_f64() * 1000.0;
            worst = worst.max(ms);
            total += ms;
            n += 1;
        }
    }
    println!(
        "average {:.3} ms, worst {worst:.3} ms",
        total / f64::from(n)
    );
}
