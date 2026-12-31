//! First-person navigation: Fly goes through everything; Walk has gravity,
//! climbs steps and stops at walls.
//!
//! The user is a vertical capsule with its base raised by [`STEP`]: anything
//! lower than that (steps, thresholds) doesn't block, and the floor under the
//! feet sets the height.

use clareza_clash::{closest_point_on_triangle, closest_points_segments};
use clareza_geometry::ElementMesh;
use glam::{Vec2, Vec3, Vec4};

use crate::camera::OrbitCamera;

/// Body radius: fits through a 60 cm opening.
const RADIUS: f32 = 0.22;
/// Highest step that can be climbed (or descended) without falling.
const STEP: f32 = 0.35;
/// From the eye to the top of the head.
const HEAD: f32 = 0.1;
const GRAVITY: f32 = 9.81;
const MAX_FALL: f32 = 20.0;
/// Largest movement between two collision checks.
const SUBSTEP: f32 = 0.08;
const RUN: f32 = 3.0;
/// Minimum distance to the orbit point when going back to the regular camera.
const MIN_PIVOT: f32 = 0.5;

/// Distance from the eyes to what is in the middle of the screen, given eyes
/// and direction.
pub type Pivot<'a> = &'a dyn Fn(Vec3, Vec3) -> f32;

type Tri = [Vec3; 3];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Fly,
    Walk,
}

/// What the keys ask for, from -1 to 1.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Input {
    pub forward: f32,
    pub right: f32,
    /// Fly only.
    pub up: f32,
    /// Turn with the keyboard.
    pub turn: f32,
    pub run: bool,
}

impl Input {
    pub fn is_idle(&self) -> bool {
        self.forward == 0.0 && self.right == 0.0 && self.up == 0.0 && self.turn == 0.0
    }
}

/// Measurements of the walker.
#[derive(Debug, Clone, Copy)]
pub struct Body {
    /// Eye height (m).
    pub eye: f32,
    /// Vertical field of view (radians).
    pub fov: f32,
}

/// What there is in the scene to step on and bump into.
pub struct World<'a> {
    pub elements: &'a [ElementMesh],
    /// What was cut away neither supports nor blocks.
    pub clip_planes: &'a [Vec4],
    pub visible: &'a dyn Fn(usize) -> bool,
}

/// Doors can be walked through; spaces, voids and annotations are not solid.
fn is_solid(class: &str) -> bool {
    const PASS: [&str; 10] = [
        "IfcDoor",
        "IfcDoorStandardCase",
        "IfcSpace",
        "IfcSpatialZone",
        "IfcExternalSpatialElement",
        "IfcOpeningElement",
        "IfcOpeningStandardCase",
        "IfcVirtualElement",
        "IfcAnnotation",
        "IfcGrid",
    ];
    !PASS.iter().any(|c| c.eq_ignore_ascii_case(class))
}

fn touches(lo: Vec3, hi: Vec3, a: Vec3, b: Vec3) -> bool {
    a.cmple(hi).all() && b.cmpge(lo).all()
}

fn tri_touches(lo: Vec3, hi: Vec3, [a, b, c]: &Tri) -> bool {
    touches(lo, hi, a.min(*b).min(*c), a.max(*b).max(*c))
}

/// Column around the walker, from the top to the bottom of the model. A site
/// can have hundreds of thousands of triangles: everything is read again only
/// when leaving the column.
#[derive(Debug, Clone, Default)]
struct Near {
    lo: Vec2,
    hi: Vec2,
    /// Solid, visible elements that touch the column, with the box of each one.
    elements: Vec<(usize, Vec3, Vec3)>,
    tris: Vec<Tri>,
}

impl Near {
    const REACH: f32 = 4.0;

    /// Ensures that the column covers `margin` around `at` and that the
    /// elements are still the same (hiding, isolating or realigning changes
    /// that).
    fn refresh(&mut self, world: &World, at: Vec2, margin: f32) {
        let m = Vec2::splat(margin);
        let inside = (at - m).cmpge(self.lo).all() && (at + m).cmple(self.hi).all();
        if !inside {
            let r = Vec2::splat(margin.max(Self::REACH));
            (self.lo, self.hi) = (at - r, at + r);
        }
        let (lo, hi) = (self.lo.extend(f32::MIN), self.hi.extend(f32::MAX));
        let elements = world.solids(lo, hi);
        if !inside || elements != self.elements {
            self.tris = world.triangles_of(&elements, lo, hi);
            self.elements = elements;
        }
    }

    fn within(&self, lo: Vec3, hi: Vec3) -> Vec<Tri> {
        let near = self.tris.iter().filter(|t| tri_touches(lo, hi, t));
        near.copied().collect()
    }
}

impl World<'_> {
    /// Solid, visible elements whose box touches `lo..hi`.
    fn solids(&self, lo: Vec3, hi: Vec3) -> Vec<(usize, Vec3, Vec3)> {
        self.elements
            .iter()
            .enumerate()
            .map(|(i, el)| (i, Vec3::from(el.bounds.0), Vec3::from(el.bounds.1)))
            .filter(|(i, a, b)| {
                touches(lo, hi, *a, *b) && is_solid(&self.elements[*i].class) && (self.visible)(*i)
            })
            .collect()
    }

    fn triangles_of(&self, solids: &[(usize, Vec3, Vec3)], lo: Vec3, hi: Vec3) -> Vec<Tri> {
        let mut out = Vec::new();
        for (i, _, _) in solids {
            for part in &self.elements[*i].parts {
                for tri in part.indices.as_chunks::<3>().0 {
                    let t = tri.map(|k| Vec3::from(part.positions[k as usize]));
                    if tri_touches(lo, hi, &t) {
                        out.push(t);
                    }
                }
            }
        }
        out
    }

    /// Solid triangles that touch the box `lo..hi`.
    fn triangles(&self, lo: Vec3, hi: Vec3) -> Vec<Tri> {
        self.triangles_of(&self.solids(lo, hi), lo, hi)
    }

    fn cut(&self, p: Vec3) -> bool {
        self.clip_planes
            .iter()
            .any(|pl| p.dot(pl.truncate()) + pl.w < 0.0)
    }

    /// Height of the highest floor below `top`, under the body at `at`.
    fn floor(&self, tris: &[Tri], at: Vec2, top: f32) -> Option<f32> {
        const D: f32 = RADIUS * 0.6 * std::f32::consts::FRAC_1_SQRT_2;
        const R: f32 = RADIUS * 0.6;
        // Several points, so as not to fall into gaps (gratings, open-riser
        // steps).
        let feet = [
            (0.0, 0.0),
            (R, 0.0),
            (-R, 0.0),
            (0.0, R),
            (0.0, -R),
            (D, D),
            (D, -D),
            (-D, D),
            (-D, -D),
        ]
        .map(|(x, y)| at + Vec2::new(x, y));
        let mut best: Option<f32> = None;
        for t in tris {
            for p in feet {
                if let Some(z) = height_at(t, p)
                    && z <= top
                    && best.is_none_or(|b| z > b)
                    && !self.cut(p.extend(z))
                {
                    best = Some(z);
                }
            }
        }
        best
    }

    /// Nearest floor below `top`, at any distance.
    fn floor_below(&self, at: Vec2, top: f32) -> Option<f32> {
        let r = Vec2::splat(RADIUS);
        let tris = self.triangles((at - r).extend(f32::MIN), (at + r).extend(top));
        self.floor(&tris, at, top)
    }

    /// Deepest penetration of the body into the walls and the offset in plan
    /// that undoes it.
    fn deepest(&self, tris: &[Tri], feet: Vec3, height: f32) -> Option<Vec2> {
        let lo = feet + Vec3::Z * (STEP + RADIUS);
        let hi = feet + Vec3::Z * (height - RADIUS).max(STEP + RADIUS + 0.01);
        let mut best: Option<(f32, Vec2)> = None;
        for t in tris {
            let (p, q) = closest_to_triangle(lo, hi, t);
            let d = p - q;
            let flat = d.truncate();
            let reach = RADIUS * RADIUS - d.z * d.z;
            let len = flat.length();
            // With no direction in plan (slab overhead, body already in the
            // middle of the wall), there is nowhere to push to.
            if reach <= 0.0 || len < 1e-4 {
                continue;
            }
            let push = reach.sqrt() - len;
            if push > 1e-4 && best.is_none_or(|(b, _)| push > b) && !self.cut(q) {
                best = Some((push, flat / len * push));
            }
        }
        best.map(|(_, v)| v)
    }

    /// Gets the body out of the walls; `None` if it did not fit.
    fn push_out(&self, tris: &[Tri], mut feet: Vec3, height: f32) -> Option<Vec3> {
        for _ in 0..8 {
            match self.deepest(tris, feet, height) {
                None => return Some(feet),
                Some(v) => feet += v.extend(0.0),
            }
        }
        self.deepest(tris, feet, height)
            .is_none_or(|v| v.length() < 0.02)
            .then_some(feet)
    }
}

/// Height of the triangle on the vertical through `p`.
fn height_at([a, b, c]: &Tri, p: Vec2) -> Option<f32> {
    let (e1, e2) = ((*b - *a).truncate(), (*c - *a).truncate());
    let det = e1.perp_dot(e2);
    if det.abs() < 1e-9 {
        return None;
    }
    let s = p - a.truncate();
    let u = s.perp_dot(e2) / det;
    let v = e1.perp_dot(s) / det;
    (u >= 0.0 && v >= 0.0 && u + v <= 1.0).then_some(a.z + u * (b.z - a.z) + v * (c.z - a.z))
}

/// Closest points between segment `p0 p1` and the triangle.
fn closest_to_triangle(p0: Vec3, p1: Vec3, t: &Tri) -> (Vec3, Vec3) {
    let [a, b, c] = *t;
    let face = clareza_clash::Tri { a, b, c };
    let n = (b - a).cross(c - a);
    let (d0, d1) = ((p0 - a).dot(n), (p1 - a).dot(n));
    if d0 * d1 < 0.0 {
        let x = p0 + (p1 - p0) * (d0 / (d0 - d1));
        if (closest_point_on_triangle(x, face) - x).length_squared() < 1e-10 {
            return (x, x);
        }
    }
    [
        (p0, closest_point_on_triangle(p0, face)),
        (p1, closest_point_on_triangle(p1, face)),
        closest_points_segments(p0, p1, a, b),
        closest_points_segments(p0, p1, b, c),
        closest_points_segments(p0, p1, c, a),
    ]
    .into_iter()
    .min_by(|x, y| {
        let d = |(p, q): &(Vec3, Vec3)| p.distance_squared(*q);
        d(x).total_cmp(&d(y))
    })
    .unwrap_or((p0, a))
}

/// Camera left by the last frame, to notice when another command has moved it.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Pose {
    target: Vec3,
    distance: f32,
    yaw: f32,
    pitch: f32,
    ortho: bool,
}

impl Pose {
    fn of(c: &OrbitCamera) -> Self {
        Self {
            target: c.target,
            distance: c.distance,
            yaw: c.yaw,
            pitch: c.pitch,
            ortho: c.ortho,
        }
    }

    fn forward(&self) -> Vec3 {
        OrbitCamera {
            yaw: self.yaw,
            pitch: self.pitch,
            ..Default::default()
        }
        .forward()
    }

    fn eye(&self) -> Vec3 {
        self.target - self.forward() * self.distance
    }
}

#[derive(Debug, Clone, Copy)]
struct Active {
    mode: Mode,
    /// Feet in Walk; in Fly, the point under the eyes.
    feet: Vec3,
    fall: f32,
    /// How far the eyes still lag behind the feet, so that a step doesn't jolt.
    lag: f32,
    /// There is no floor below: the height is kept.
    no_floor: bool,
    /// Regular camera from before entering the mode, and its field of view.
    before: (Pose, f32),
    pose: Pose,
}

#[derive(Debug, Clone)]
pub struct Walker {
    active: Option<Active>,
    /// Walk was requested and a click on the floor is still needed.
    pub placing: bool,
    walk_speed: f32,
    fly_speed: f32,
    near: Near,
}

impl Default for Walker {
    fn default() -> Self {
        Self {
            active: None,
            placing: false,
            walk_speed: 1.8,
            fly_speed: 5.0,
            near: Near::default(),
        }
    }
}

impl Walker {
    pub fn mode(&self) -> Option<Mode> {
        self.active.map(|a| a.mode)
    }

    pub fn no_floor(&self) -> bool {
        self.active.is_some_and(|a| a.no_floor)
    }

    /// Speed of the current mode (m/s).
    pub fn speed(&self) -> f32 {
        match self.mode() {
            Some(Mode::Fly) => self.fly_speed,
            _ => self.walk_speed,
        }
    }

    pub fn change_speed(&mut self, steps: f32) {
        let k = 1.15f32.powf(steps);
        match self.mode() {
            Some(Mode::Fly) => self.fly_speed = (self.fly_speed * k).clamp(0.5, 100.0),
            _ => self.walk_speed = (self.walk_speed * k).clamp(0.4, 6.0),
        }
    }

    /// Flies from where the camera is.
    pub fn fly(&mut self, camera: &mut OrbitCamera, body: Body) {
        let eye = camera.eye();
        self.start(Mode::Fly, eye - Vec3::Z * body.eye, camera, body);
    }

    /// Walks from where the user is flying. `false` if there is no floor below.
    pub fn land(&mut self, world: &World, camera: &mut OrbitCamera, body: Body) -> bool {
        let feet = camera.eye() - Vec3::Z * body.eye;
        if world.floor_below(feet.truncate(), feet.z + STEP).is_none() {
            return false;
        }
        self.start(Mode::Walk, feet, camera, body);
        true
    }

    /// Places the user at `point`, the clicked point: on the floor, or in front
    /// of the wall.
    pub fn place(&mut self, point: Vec3, world: &World, camera: &mut OrbitCamera, body: Body) {
        // A bit toward the viewer's side: on a click on a wall, moves out of
        // it.
        let back = -camera.forward().truncate().normalize_or_zero() * (RADIUS + 0.05);
        let near = point + back.extend(0.0);
        let feet = [near, point]
            .into_iter()
            .find_map(|p| {
                world
                    .floor_below(p.truncate(), p.z + 0.05)
                    .map(|z| p.truncate().extend(z))
            })
            .unwrap_or(point);
        let height = body.eye + HEAD;
        let r = Vec3::splat(1.0);
        let tris = world.triangles(feet - r, feet + r + Vec3::Z * height);
        let feet = world.push_out(&tris, feet, height).unwrap_or(feet);
        if self.active.is_none() {
            camera.pitch = 0.0;
        }
        self.start(Mode::Walk, feet, camera, body);
    }

    fn start(&mut self, mode: Mode, feet: Vec3, camera: &mut OrbitCamera, body: Body) {
        let before = self
            .active
            .map_or((Pose::of(camera), camera.fov_y), |a| a.before);
        camera.ortho = false;
        let mut a = Active {
            mode,
            feet,
            fall: 0.0,
            lag: 0.0,
            no_floor: false,
            before,
            pose: Pose::of(camera),
        };
        a.aim(camera, body);
        self.active = Some(a);
        self.placing = false;
    }

    /// Goes back to the camera that orbits the model, in the same place.
    pub fn stop(&mut self, camera: &mut OrbitCamera, pivot: Pivot) {
        self.placing = false;
        if let Some(a) = self.active.take() {
            camera.first_person = false;
            a.release(camera, pivot);
        }
    }

    /// Leaves the mode if another command moved the camera (frame, cube, saved
    /// view…), without undoing what it did.
    pub fn check_camera(&mut self, camera: &mut OrbitCamera, pivot: Pivot) {
        let Some(a) = self.active else { return };
        let now = Pose::of(camera);
        if now == a.pose {
            return;
        }
        let shift = now.target - a.pose.target;
        if camera.first_person
            && now
                == (Pose {
                    target: now.target,
                    ..a.pose
                })
        {
            // Only the scene origin changed (models realigned): carries on.
            if let Some(a) = &mut self.active {
                a.feet += shift;
                a.before.0.target += shift;
                a.pose = now;
            }
            return;
        }
        self.active = None;
        if shift == Vec3::ZERO && now.distance == a.pose.distance {
            a.release(camera, pivot);
        } else if camera.first_person {
            camera.ortho |= a.before.0.ortho;
        }
        camera.first_person = false;
    }

    /// Turns the gaze (deltas in pixels, with the speed already applied).
    pub fn look(&mut self, dx: f32, dy: f32, camera: &mut OrbitCamera, body: Body) {
        if let Some(a) = &mut self.active {
            camera.orbit(dx * 0.6, dy * 0.6);
            a.aim(camera, body);
        }
    }

    /// Advances `dt` seconds. `true` if there is still movement.
    pub fn step(
        &mut self,
        input: Input,
        dt: f32,
        world: &World,
        camera: &mut OrbitCamera,
        body: Body,
    ) -> bool {
        let speed = self.speed() * if input.run { RUN } else { 1.0 };
        let Some(a) = &mut self.active else {
            return false;
        };
        let dt = dt.clamp(0.0, 0.1);
        camera.yaw -= input.turn * 1.6 * dt;
        let forward = camera.forward();
        let side = camera.right();
        let moving = match a.mode {
            Mode::Fly => {
                let dir = forward * input.forward + side * input.right + Vec3::Z * input.up;
                a.feet += dir.normalize_or_zero() * speed * dt;
                false
            }
            Mode::Walk => {
                let ahead = Vec2::from_angle(camera.yaw + std::f32::consts::PI);
                let dir = ahead * input.forward + side.truncate() * input.right;
                {
                    let delta = dir.normalize_or_zero() * speed * dt;
                    a.walk(delta, dt, world, &mut self.near, body)
                }
            }
        };
        a.aim(camera, body);
        moving || !input.is_idle()
    }
}

impl Active {
    fn eye(&self, body: Body) -> Vec3 {
        self.feet + Vec3::Z * (body.eye + self.lag)
    }

    fn aim(&mut self, camera: &mut OrbitCamera, body: Body) {
        camera.first_person = true;
        camera.fov_y = body.fov;
        camera.distance = 1.0;
        camera.target = self.eye(body) + camera.forward();
        self.pose = Pose::of(camera);
    }

    /// Regular camera with the eyes at the same point.
    ///
    /// A user who did not move gets the previous center and zoom back;
    /// otherwise the camera starts orbiting what is in the middle of the
    /// screen.
    fn release(&self, camera: &mut OrbitCamera, pivot: Pivot) {
        let (before, fov) = self.before;
        let (eye, dir) = (self.pose.eye(), self.pose.forward());
        camera.ortho |= before.ortho;
        camera.fov_y = fov;
        let still = eye.distance(before.eye()) < 1e-3 * before.distance.max(1.0)
            && (self.pose.yaw, self.pose.pitch) == (before.yaw, before.pitch);
        if still {
            camera.target = before.target;
            camera.distance = before.distance;
        } else {
            camera.distance = pivot(eye, dir).max(MIN_PIVOT);
            camera.target = eye + dir * camera.distance;
        }
    }

    /// Moves in plan with collision and applies gravity. `true` if there is
    /// still movement (falling or the eyes settling).
    fn walk(&mut self, delta: Vec2, dt: f32, world: &World, near: &mut Near, body: Body) -> bool {
        let height = body.eye + HEAD;
        let margin = delta.length() + RADIUS + 0.1;
        let reach = Vec3::new(margin, margin, 1.0 + STEP);
        near.refresh(world, self.feet.truncate(), margin + RADIUS);
        let tris = near.within(self.feet - reach, self.feet + reach + Vec3::Z * height);
        let from = self.feet.z;
        let grounded = self.fall == 0.0;
        let n = (delta.length() / SUBSTEP).ceil().max(1.0);
        for _ in 0..n as usize {
            let next = self.feet + (delta / n).extend(0.0);
            if let Some(p) = world.push_out(&tris, next, height) {
                self.feet = p;
            }
            if grounded
                && let Some(z) = world.floor(&tris, self.feet.truncate(), self.feet.z + STEP)
                && z >= self.feet.z - STEP
            {
                self.feet.z = z;
            }
        }
        self.lag -= self.feet.z - from;

        let top = self.feet.z + if grounded { STEP } else { 0.02 };
        let at = self.feet.truncate();
        let r = Vec2::splat(RADIUS);
        let column = near.within((at - r).extend(f32::MIN), (at + r).extend(top));
        let floor = world.floor(&column, at, top);
        self.no_floor = floor.is_none();
        match floor {
            None => self.fall = 0.0,
            Some(z) if self.feet.z - z <= 1e-3 => {
                self.feet.z = z;
                self.fall = 0.0;
            }
            Some(z) => {
                self.fall = (self.fall + GRAVITY * dt).min(MAX_FALL);
                self.feet.z -= self.fall * dt;
                if self.feet.z <= z {
                    self.feet.z = z;
                    self.fall = 0.0;
                }
            }
        }
        self.lag *= (-14.0 * dt).exp();
        if self.lag.abs() < 1e-3 {
            self.lag = 0.0;
        }
        self.fall > 0.0 || self.lag != 0.0
    }
}

#[cfg(test)]
#[path = "walk_tests.rs"]
mod tests;
