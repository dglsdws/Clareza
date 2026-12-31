// Shader of the Clareza 3D viewport.
//
// Each vertex carries the index of its element; the state (hidden, selected,
// ghost) and any color override (color by property) come from storage buffers,
// so that visual changes do not require sending the geometry again.

struct Uniforms {
    view_proj: mat4x4<f32>,
    eye: vec4<f32>,
    // x: opacity of the ghost elements (X-Ray), y: number of active clipping planes,
    // z: 1 with the eyes inside the model (Fly/Walk), w: pixels per point of the screen
    params: vec4<f32>,
    // Clipping planes (nx, ny, nz, d): keeps dot(world, n) + d >= 0.
    clip_planes: array<vec4<f32>, 6>,
    // x, y: image size, z: line thickness (pixels), w: brightness of the background.
    screen: vec4<f32>,
};

@group(0) @binding(0) var<uniform> u: Uniforms;
@group(0) @binding(1) var<storage, read> states: array<u32>;
@group(0) @binding(2) var<storage, read> overrides: array<u32>;

const HIDDEN: u32 = 1u;
const SELECTED: u32 = 2u;
const GHOST: u32 = 4u;

struct VsIn {
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec4<f32>,
    @location(3) element: u32,
};

struct VsOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec4<f32>,
    @location(3) @interpolate(flat) state: u32,
};

fn color_of(v: VsIn) -> vec4<f32> {
    let ov = overrides[v.element];
    if (ov == 0u) {
        return v.color;
    }
    return vec4<f32>(
        f32(ov & 255u) / 255.0,
        f32((ov >> 8u) & 255u) / 255.0,
        f32((ov >> 16u) & 255u) / 255.0,
        f32((ov >> 24u) & 255u) / 255.0,
    );
}

@vertex
fn vs_main(v: VsIn) -> VsOut {
    var o: VsOut;
    o.clip = u.view_proj * vec4<f32>(v.pos, 1.0);
    o.world = v.pos;
    o.normal = v.normal;
    o.color = color_of(v);
    o.state = states[v.element];
    // The selection gets a sliver of depth: with a copy in the same place (the
    // same wall in architecture and structure) the highlight does not vanish in
    // the depth fight. 1e-6 in NDC is millimeters near the target.
    if ((o.state & SELECTED) != 0u) {
        o.clip.z = o.clip.z - 1e-6 * o.clip.w;
    }
    return o;
}

fn is_clipped(world: vec3<f32>) -> bool {
    let n = u32(u.params.y);
    for (var k = 0u; k < n; k = k + 1u) {
        let pl = u.clip_planes[k];
        if (dot(world, pl.xyz) + pl.w < 0.0) {
            return true;
        }
    }
    return false;
}

// Orange of the selection, as seen on screen.
const PICKED = vec3<f32>(1.0, 0.38, 0.02);

// The light is computed on linear values; the image keeps the ones the screen
// shows (sRGB), which egui passes on as they are.
fn shade(i: VsOut, front: bool) -> vec3<f32> {
    return pow(min(lit(i, front), vec3<f32>(1.0)), vec3<f32>(1.0 / 2.2));
}

fn lit(i: VsOut, front: bool) -> vec3<f32> {
    var n = normalize(i.normal);
    if (!front) {
        n = -n;
    }
    let view_dir = normalize(u.eye.xyz - i.world);
    let key = normalize(vec3<f32>(0.35, 0.55, 0.75));
    // IFC colors are sRGB: converts to linear before lighting.
    var base = pow(i.color.rgb, vec3<f32>(2.2));
    if ((i.state & SELECTED) != 0u) {
        base = pow(PICKED, vec3<f32>(2.2));
    } else if (!front && u.params.y > 0.5) {
        // An interior exposed by a clipping plane is slightly darkened to read clearly.
        base = base * 0.65;
    }
    if (u.params.z > 0.5) {
        // Inside the model there is no sun: more even light, with the ceiling readable
        // and neighboring walls still different from each other.
        let side = 0.5 + 0.5 * dot(n, key);
        base = mix(base, vec3<f32>(0.2), 0.06);
        return base * (0.38 + 0.3 * side + 0.32 * max(dot(n, view_dir), 0.0));
    }
    let diffuse = max(dot(n, key), 0.0) * 0.68;
    let head = max(dot(n, view_dir), 0.0) * 0.25;
    let ambient = 0.18 + 0.08 * n.z;
    return base * (ambient + diffuse + head);
}

@fragment
fn fs_opaque(i: VsOut, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    if ((i.state & (HIDDEN | GHOST)) != 0u || i.color.a < 0.999 || is_clipped(i.world)) {
        discard;
    }
    return vec4<f32>(shade(i, front), 1.0);
}

@fragment
fn fs_transparent(i: VsOut, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    if ((i.state & HIDDEN) != 0u || is_clipped(i.world)) {
        discard;
    }
    let ghost = (i.state & GHOST) != 0u;
    if (!ghost && i.color.a >= 0.999) {
        discard;
    }
    // Some files have 100% transparent glass: without a minimum, there would be no
    // way to see that it exists, or that it is selected.
    let least = select(0.15, 0.5, (i.state & SELECTED) != 0u);
    var a = max(i.color.a, least);
    var c = shade(i, front);
    if (ghost) {
        a = u.params.x;
        c = mix(c, vec3<f32>(0.55, 0.6, 0.68), 0.6);
    }
    // Premultiplied alpha.
    return vec4<f32>(c * a, a);
}

// What a script draws over the model. It has no element, so no state either.

// In front of everything: a sliver of the depth, closer than any element, where
// what is on top still hides what is behind it.
fn depth_of(z: f32, on_top: bool) -> f32 {
    return select(z, z * 0.001, on_top);
}

// `element`: 1 when it goes in front of the model. With no normal, the color is exact.
@vertex
fn vs_mark(v: VsIn) -> VsOut {
    var o: VsOut;
    o.clip = u.view_proj * vec4<f32>(v.pos, 1.0);
    o.clip.z = depth_of(o.clip.z, v.element == 1u);
    o.world = v.pos;
    o.normal = v.normal;
    o.color = v.color;
    o.state = 0u;
    return o;
}

@fragment
fn fs_mark(i: VsOut, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    if (is_clipped(i.world)) {
        discard;
    }
    var c = i.color.rgb;
    if (dot(i.normal, i.normal) > 0.5) {
        c = shade(i, front);
    }
    return vec4<f32>(c * i.color.a, i.color.a);
}

struct StrokeOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) color: vec4<f32>,
    // Where it is in the line, in pixels: along, across. Times w, so that it goes
    // straight on screen; z is w itself.
    @location(2) place: vec3<f32>,
    // Length and half of the width, in pixels.
    @location(3) @interpolate(flat) size: vec2<f32>,
};

struct Segment {
    a: vec4<f32>,
    b: vec4<f32>,
    wa: vec3<f32>,
    wb: vec3<f32>,
};

// What is behind the eyes has no position on screen: clips at the near plane.
fn in_front(v: VsIn) -> Segment {
    var s: Segment;
    s.wa = v.pos;
    s.wb = v.normal;
    s.a = u.view_proj * vec4<f32>(s.wa, 1.0);
    s.b = u.view_proj * vec4<f32>(s.wb, 1.0);
    if (s.a.z < 0.0 && s.b.z > 0.0) {
        let t = s.a.z / (s.a.z - s.b.z);
        s.a = mix(s.a, s.b, t);
        s.wa = mix(s.wa, s.wb, t);
    } else if (s.b.z < 0.0 && s.a.z > 0.0) {
        let t = s.b.z / (s.b.z - s.a.z);
        s.b = mix(s.b, s.a, t);
        s.wb = mix(s.wb, s.wa, t);
    }
    return s;
}

// `element`: the width in points, negative when it goes in front of the model.
@vertex
fn vs_stroke(v: VsIn, @builtin(vertex_index) corner: u32) -> StrokeOut {
    var o: StrokeOut;
    let s = in_front(v);
    let width = bitcast<f32>(v.element);
    let half_width = 0.5 * max(abs(width) * u.params.w, 1.0);
    let half_size = 0.5 * u.screen.xy;
    var along = (s.b.xy / s.b.w - s.a.xy / s.a.w) * half_size;
    let len = length(along);
    along = select(vec2<f32>(1.0, 0.0), along / max(len, 1e-6), len > 1e-6);
    let across = vec2<f32>(-along.y, along.x);
    let k = array<u32, 6>(0u, 1u, 2u, 2u, 1u, 3u)[corner];
    let at_end = k >= 2u;
    let side = select(-1.0, 1.0, (k & 1u) == 1u);
    let forward = select(-1.0, 1.0, at_end);
    let p = select(s.a, s.b, at_end);
    let shift = (across * side + along * forward) * half_width / half_size;
    // Slightly in front of the surface the line lies on.
    let z = depth_of(p.z - 2e-6 * p.w, width < 0.0);
    o.clip = vec4<f32>(p.xy + shift * p.w, z, p.w);
    o.world = select(s.wa, s.wb, at_end);
    o.color = v.color;
    let from_start = select(-half_width, len + half_width, at_end);
    o.place = vec3<f32>(vec2<f32>(from_start, side * half_width) * p.w, p.w);
    o.size = vec2<f32>(len, half_width);
    return o;
}

@fragment
fn fs_stroke(i: StrokeOut) -> @location(0) vec4<f32> {
    // Round ends: joints without a notch, and a line with no length is a dot.
    let at = i.place.xy / i.place.z;
    let past = at.x - clamp(at.x, 0.0, i.size.x);
    if (length(vec2<f32>(past, at.y)) > i.size.y + 0.25 || is_clipped(i.world)) {
        discard;
    }
    return vec4<f32>(i.color.rgb * i.color.a, i.color.a);
}

// Lines: each segment is an instance (`pos` and `normal` are the ends) opened
// into a rectangle with a fixed thickness on screen.
@vertex
fn vs_line(v: VsIn, @builtin(vertex_index) corner: u32) -> VsOut {
    var o: VsOut;
    let s = in_front(v);
    let a = s.a;
    let b = s.b;
    let half_size = 0.5 * u.screen.xy;
    var along = (b.xy / b.w - a.xy / a.w) * half_size;
    let len = length(along);
    along = select(vec2<f32>(1.0, 0.0), along / max(len, 1e-6), len > 1e-6);
    let across = vec2<f32>(-along.y, along.x);
    // Corners: 0-1-2 and 2-1-3; even ones on the lower side, 2 and 3 at the second end.
    let k = array<u32, 6>(0u, 1u, 2u, 2u, 1u, 3u)[corner];
    let at_end = k >= 2u;
    let side = select(-1.0, 1.0, (k & 1u) == 1u);
    let forward = select(-1.0, 1.0, at_end);
    o.state = states[v.element];
    let selected = (o.state & SELECTED) != 0u;
    let width = 0.5 * u.screen.z * select(1.0, 1.7, selected);
    o.clip = select(a, b, at_end);
    let shift = (across * side + along * forward) * width / half_size;
    // Slightly in front of the surface the line lies on.
    let nearer = select(2e-6, 3e-6, selected);
    o.clip = vec4<f32>(
        o.clip.xy + shift * o.clip.w,
        o.clip.z - nearer * o.clip.w,
        o.clip.w,
    );
    o.world = select(s.wa, s.wb, at_end);
    o.normal = vec3<f32>(0.0, 0.0, 1.0);
    o.color = color_of(v);
    return o;
}

fn line_color(i: VsOut) -> vec3<f32> {
    if ((i.state & SELECTED) != 0u) {
        return PICKED;
    }
    var c = i.color.rgb;
    // Black on a dark background and white on a light one would vanish.
    let light = dot(c, vec3<f32>(0.299, 0.587, 0.114));
    if (abs(light - u.screen.w) < 0.18) {
        c = mix(c, vec3<f32>(select(0.0, 1.0, u.screen.w < 0.5)), 0.55);
    }
    // Without lighting, the color goes straight through.
    return c;
}

@fragment
fn fs_line(i: VsOut) -> @location(0) vec4<f32> {
    if ((i.state & (HIDDEN | GHOST)) != 0u || is_clipped(i.world)) {
        discard;
    }
    return vec4<f32>(line_color(i), 1.0);
}

@fragment
fn fs_line_ghost(i: VsOut) -> @location(0) vec4<f32> {
    if ((i.state & HIDDEN) != 0u || (i.state & GHOST) == 0u || is_clipped(i.world)) {
        discard;
    }
    let a = max(u.params.x, 0.3);
    return vec4<f32>(mix(line_color(i), vec3<f32>(0.55, 0.6, 0.68), 0.6) * a, a);
}
