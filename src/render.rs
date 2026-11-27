//! The renderer: a textured charcoal background, instanced particle pipelines for the
//! tree, vegetation, stars and effects, and one instanced "uber" pipeline that draws
//! every UI primitive (glyphs, rounded rects, rings, segments, arcs, triangles, images).

use crate::gl::*;
use std::collections::HashMap;
use std::ffi::c_void;

/// One particle: position, size (radius px), brightness, and four extra attributes
/// whose meaning depends on the pipeline.
#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct Particle {
    pub x: f32,
    pub y: f32,
    pub size: f32,
    pub bright: f32,
    pub a: f32,
    pub b: f32,
    pub c: f32,
    pub d: f32,
}

/// One UI instance (64 bytes).
#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct UiInst {
    pub rect: [f32; 4],
    pub p: [f32; 4],
    pub e: [f32; 4],
    pub color: [f32; 4],
}

pub mod shape {
    pub const GLYPH: f32 = 0.0;
    pub const RRECT: f32 = 1.0;
    pub const RRECT_STROKE: f32 = 2.0;
    pub const CIRCLE: f32 = 3.0;
    pub const RING: f32 = 4.0;
    pub const SEGMENT: f32 = 5.0;
    pub const ARC: f32 = 6.0;
    pub const TRIANGLE: f32 = 7.0;
    pub const IMAGE: f32 = 8.0;
    pub const DOTTED: f32 = 9.0;
    pub const GLOW: f32 = 10.0;
    pub const VGRAD: f32 = 11.0;
    /// Frosted glass: the blurred frame behind, tinted, with a lit rim and grain.
    pub const GLASS: f32 = 12.0;
}

#[derive(Clone, Copy, Debug)]
pub struct Batch {
    pub start: usize,
    pub end: usize,
    pub image: u64,
    pub clip: Option<[f32; 4]>,
    /// Blur a copy of everything drawn so far before this batch (for glass shapes).
    pub backdrop: bool,
    /// Drawn into the strip above the world (the title bar), not into the world.
    pub strip: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct BgParams {
    pub color: [f32; 3],
    pub frame_color: [f32; 3],
    pub frame_px: f32,
    pub grain: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct TreeParams {
    /// world -> px: px = world * scale + offset
    pub offset: [f32; 2],
    pub scale: f32,
    pub size_scale: f32,
    pub color: [f32; 3],
    pub alpha: f32,
    pub motion: f32,
    /// Growth front for the first launch: 0 = bare ground, >= 1.1 = fully grown.
    pub grow: f32,
    /// Per branch: centre, curl, scale / bud, lean (see VS_TREE).
    pub lobe_a: [[f32; 4]; 32],
    pub lobe_b: [[f32; 4]; 32],
    pub wake: [f32; 4],
    pub fell: [f32; 4],
    pub ripple: [f32; 3],
    pub rise: [f32; 2],
    /// Hanging groves: the leaves part under branches with people in voice (see VS_TREE).
    pub arch_a: [[f32; 4]; 8],
    pub arch_b: [[f32; 4]; 8],
    /// Dormant vector mode coming on: (centre x, y, radius) in px; radius 0 when not.
    pub snap: [f32; 3],
    /// The canopy breathing: its centre (world), its scale now, and the rustle.
    pub breath: [f32; 4],
    /// Reaching for the pointer: (first region, last region, how far) for the branch
    /// under it and the one it just left.
    pub reach: [[f32; 4]; 2],
}

#[derive(Clone, Copy, Debug)]
pub struct GrassParams {
    pub ground_px: f32,
    pub scale: f32,
    pub wind: f32,
    pub color: [f32; 3],
    pub alpha: f32,
    pub motion: f32,
    pub amp: [f32; 16],
    pub slot_x: [f32; 16],
    pub grow: [f32; 16],
    pub slot_r: f32,
    /// A local breeze: where it starts (logical x), when, and how strong.
    pub breeze: [f32; 3],
    /// The pointer's wake: x, horizontal speed, nearness (0..1).
    pub wake: [f32; 3],
    /// The opening's wave of grass: x, age, on.
    pub sow: [f32; 3],
}

pub struct FrameData {
    pub time: f32,
    pub bg: BgParams,
    pub stars_alpha: f32,
    pub tree: Option<TreeParams>,
    pub regions: Vec<[u8; 4]>,
    pub grass: Option<GrassParams>,
    pub ui: Vec<UiInst>,
    pub batches: Vec<Batch>,
    pub fx: Vec<Particle>,
    pub fx_color: [f32; 3],
    pub text_gamma: f32,
    /// Low contrast: text and lines drawn as a scatter of dots (0 solid, 1 sparse)...
    pub ui_sparse: f32,
    /// ...except where they gather: the hovered thing (device px x0, y0, x1, y1) with
    /// its strength, and a small field around the pointer (x, y, radius).
    pub ui_focus: [f32; 4],
    pub ui_focus_k: f32,
    pub ui_pointer: [f32; 3],
    /// The whole picture shaken by this much (device px), for a heavy impact.
    pub shake: [f32; 2],
}

struct Prog {
    id: GLuint,
    u: HashMap<&'static str, GLint>,
}

impl Prog {
    unsafe fn new(gl: &Gl, vs: &str, fs: &str, uniforms: &[&'static str]) -> Result<Prog, String> {
        let id = gl.program(vs, fs)?;
        let mut u = HashMap::new();
        for n in uniforms {
            u.insert(*n, gl.uniform(id, n));
        }
        Ok(Prog { id, u })
    }
    fn loc(&self, n: &str) -> GLint {
        *self.u.get(n).unwrap_or(&-1)
    }
}

struct InstBuf {
    vao: GLuint,
    vbo: GLuint,
    count: usize,
    capacity: usize,
}

pub struct ImageTex {
    pub tex: GLuint,
    pub w: u32,
    pub h: u32,
}

/// An offscreen color target.
struct Target {
    fbo: GLuint,
    tex: GLuint,
    w: i32,
    h: i32,
}

/// Dual Kawase blur chain: a full size copy of the frame, then four halvings and three
/// doublings. The result (half size) is what glass shapes sample.
struct Blur {
    full: Target,
    levels: Vec<Target>,
    size: (u32, u32),
}

pub struct Renderer {
    pub gl: Gl,
    bg: Prog,
    blur_down: Prog,
    blur_up: Prog,
    blur: Option<Blur>,
    /// Blur passes run this frame (for the frame-rate overlay and tests).
    pub blur_passes: u32,
    /// This frame's shake, as a viewport offset (device px, GL's y up).
    shake: (i32, i32),
    tree: Prog,
    grass: Prog,
    dots: Prog,
    ui: Prog,
    corner_vbo: GLuint,
    unit_vbo: GLuint,
    tree_buf: InstBuf,
    grass_buf: InstBuf,
    star_buf: InstBuf,
    fx_buf: InstBuf,
    ui_buf: InstBuf,
    empty_vao: GLuint,
    region_tex: GLuint,
    atlas_tex: GLuint,
    atlas_size: u32,
    white_tex: GLuint,
    pub images: HashMap<u64, ImageTex>,
    pub w: u32,
    pub h: u32,
    pub info: String,
}

const VS_BG: &str = r#"#version 330 core
void main() {
    vec2 p = vec2(float((gl_VertexID << 1) & 2), float(gl_VertexID & 2));
    gl_Position = vec4(p * 2.0 - 1.0, 0.0, 1.0);
}
"#;

const FS_BG: &str = r#"#version 330 core
uniform vec2 u_res;
uniform vec3 u_bg;
uniform vec3 u_frame_col;
uniform float u_frame;
uniform float u_grain;
out vec4 o;
float hash(vec2 p) {
    p = fract(p * vec2(443.897, 441.423));
    p += dot(p, p.yx + 19.19);
    return fract((p.x + p.y) * p.x);
}
void main() {
    vec2 px = gl_FragCoord.xy;
    vec3 col = u_bg;
    float g = hash(floor(px)) - 0.5;
    float g2 = hash(floor(px * 0.37) + 17.0) - 0.5;
    col += (g * 0.012 + g2 * 0.007) * u_grain;
    vec2 uv = px / u_res;
    float vig = smoothstep(1.05, 0.3, length((uv - 0.5) * vec2(1.0, 0.85)));
    col *= mix(0.93, 1.0, vig);
    if (u_frame > 0.0) {
        float e = min(min(px.x, px.y), min(u_res.x - px.x, u_res.y - px.y));
        float shadow = u_frame * 2.3;
        if (e < u_frame) {
            col = u_frame_col;
        } else {
            float k = smoothstep(u_frame + shadow, u_frame, e);
            col = mix(col, u_frame_col * 1.28, k * 0.7);
        }
    }
    o = vec4(col, 1.0);
}
"#;

const FS_DOT: &str = r#"#version 330 core
in vec2 v_local;
flat in float v_radius;
flat in float v_alpha;
flat in vec3 v_color;
out vec4 o;
void main() {
    float d = length(v_local);
    float cov = clamp(v_radius + 0.5 - d, 0.0, 1.0);
    float a = cov * v_alpha;
    if (a <= 0.003) discard;
    o = vec4(min(v_color, vec3(1.0)), a);
}
"#;

const VS_TREE: &str = r#"#version 330 core
layout(location = 0) in vec2 a_corner;
layout(location = 1) in vec4 a_p0;
layout(location = 2) in vec4 a_p1;
uniform vec2 u_res;
uniform vec4 u_cam;
uniform float u_time;
uniform sampler2D u_regions;
uniform vec3 u_color;
uniform float u_alpha;
uniform float u_motion;
uniform float u_grow;
// per branch: centre (world), curl (0 open, 1 a bud), scale around the centre
uniform vec4 u_lobe_a[32];
// per branch: where its bud sits, and how far it leans toward the pointer (world)
uniform vec4 u_lobe_b[32];
// the pointer (world) and its velocity: leaves near it sway along its path
uniform vec4 u_wake;
// felling: lean angle, pivot (world), how far the leaves pull in
uniform vec4 u_fell;
// hanging groves: where people hang in voice the leaves part like a curtain into an
// archway (centre x, top, half width, how open; and its bottom), in world units
uniform vec4 u_arch_a[8];
uniform vec4 u_arch_b[8];
// dormant vector mode coming on: inside this ring (centre px, radius px) the dust is
// gone, already drawn as lines
uniform vec3 u_snap;
// a seed landing: where (world) and how long ago (negative: none)
uniform vec3 u_ripple;
// the canopy breathing: centre (world), scale, rustle
uniform vec4 u_breath;
// reaching for the pointer: first and last region, how far (see below)
uniform vec4 u_reach[2];
// the opening: the whole tree stretched up from its foot (height, width)
uniform vec2 u_rise;
out vec2 v_local;
flat out float v_radius;
flat out float v_alpha;
flat out vec3 v_color;
float th(vec2 p) { return fract(sin(dot(p, vec2(127.1, 311.7))) * 43758.5453); }
// value noise, 0..1, smooth
float vn(vec2 p) {
    vec2 i = floor(p);
    vec2 f = fract(p);
    vec2 u = f * f * (3.0 - 2.0 * f);
    return mix(mix(th(i), th(i + vec2(1.0, 0.0)), u.x), mix(th(i + vec2(0.0, 1.0)), th(i + vec2(1.0, 1.0)), u.x), u.y);
}
void main() {
    // Growth: the trunk rises first, then the crown fills in from the inside out.
    float height = clamp(-a_p0.y / 760.0, 0.0, 1.0);
    float spread = clamp(abs(a_p0.x) / 320.0, 0.0, 1.0);
    float thr = height * 0.78 + spread * 0.14 + a_p1.y * 0.08;
    float g = smoothstep(thr, thr + 0.08, u_grow);
    if (g <= 0.0) { gl_Position = vec4(2.0, 2.0, 2.0, 1.0); return; }
    vec4 rs = texelFetch(u_regions, ivec2(int(a_p1.x + 0.5), 0), 0);
    float hl = rs.r;
    float dim = rs.g;
    float glow = rs.b;
    float act = rs.a;
    float seed = a_p1.y;
    float t = u_time;
    vec2 pos = a_p0.xy;
    float am = 1.0;
    float sm = 1.0;
    float dark = 0.0;
    int li = int(a_p1.x + 0.5) / 16;
    if (li < 31) {
        vec4 la = u_lobe_a[li];
        vec4 lb = u_lobe_b[li];
        vec2 c = la.xy;
        if (a_p1.z < 0.5) {
            vec2 open = c + (pos - c) * la.w * (1.0 - 0.12 * u_fell.w);
            float w = clamp(la.z, 0.0, 1.0);
            if (w > 0.001) {
                // curling up: the leaves wind in around the centre, a few of them make
                // the bud and the rest let go
                float spin = w * (1.0 - w) * 4.0 * (seed - 0.5) * 2.4;
                vec2 d = open - c;
                float cs = cos(spin);
                float sn = sin(spin);
                vec2 mid = c + vec2(d.x * cs - d.y * sn, d.x * sn + d.y * cs) * (1.0 - 0.55 * w);
                float ang = seed * 43.98;
                float rr = sqrt(fract(seed * 13.7));
                // a closed bud: a teardrop leaning out, its tip up
                float tip = 1.0 - rr;
                vec2 bud = lb.xy + vec2(cos(ang) * 3.4 * rr * (0.6 + 0.4 * tip), sin(ang) * 4.8 * rr - 2.2 * tip * tip);
                pos = mix(mid, bud, smoothstep(0.3, 1.0, w));
                am = mix(1.0, step(seed, 0.2), smoothstep(0.15, 0.75, w));
                sm = mix(1.0, 0.85, w);
                dark = 0.3 * w;
            } else {
                pos = open;
            }
        }
        // a branch leans toward the pointer resting on it, its outer parts the most
        pos += lb.zw * clamp(abs(a_p0.x) / 120.0, 0.25, 1.0);
    }
    // reaching: the branch (or the one cluster) under the pointer leans toward it a
    // few pixels, and its outer leaves strain furthest, as if to touch it
    for (int i = 0; i < 2; i++) {
        vec4 rc = u_reach[i];
        if (rc.z <= 0.001 || a_p1.x < rc.x - 0.5 || a_p1.x > rc.y + 0.5) continue;
        vec2 to = u_wake.xy - pos;
        float dl = length(to);
        float outer = smoothstep(30.0, 200.0, abs(pos.x));
        float reach = (1.5 + 4.5 * outer * outer) * rc.z * u_motion;
        pos += to / max(dl, 1.0) * min(dl * 0.2, reach);
    }
    // the canopy breathes: every four seconds it swells a little and settles, and
    // the leaves rustle as it does
    if (a_p1.z < 0.5) {
        pos = u_breath.xy + (pos - u_breath.xy) * u_breath.z;
        pos += vec2(sin(seed * 91.0 + t * 7.0), cos(seed * 67.0 + t * 6.1)) * u_breath.w * a_p1.w;
    }
    // the groves: under a branch with people in voice the leaves draw apart into a
    // hollow, a small arched cave in the crown. Its rim is ragged (noise over where the
    // leaves are, so it wanders the way foliage does), the leaves move out of the way
    // with a push that fades smoothly with distance (so they never pile up into a
    // wall), and the ones left near the opening thin out grain by grain and sink into
    // shadow: it reads as depth in the foliage, never as a shape cut out of it.
    if (a_p1.z < 0.5) {
        for (int i = 0; i < 8; i++) {
            vec4 aa = u_arch_a[i];
            if (aa.w <= 0.001) continue;
            float bottom = u_arch_b[i].x;
            float rx = max(aa.z, 1.0);
            float ry = max((bottom - aa.y) * 0.5, 1.0);
            vec2 cc = vec2(aa.x, aa.y + ry);
            vec2 d = pos - cc;
            vec2 q = d / vec2(rx, ry);
            // an arch: round over the top, a little wider toward the bottom
            q.x /= 1.0 + 0.22 * clamp(q.y, 0.0, 1.0);
            float lq = length(q);
            if (lq > 2.2) continue;
            float ph = aa.x * 0.0131 + float(i) * 1.71;
            float nz = vn(pos * 0.085 + vec2(ph, ph * 0.7)) * 0.34 + vn(pos * 0.23 + vec2(-ph, 3.1)) * 0.16;
            nz += 0.04 * sin(t * 0.37 + ph + pos.x * 0.05) * u_motion;
            float dist = lq / (0.83 + nz);
            float st = fract(seed * 7.31) * 0.3;
            float k = smoothstep(st, st + 0.7, aa.w);
            vec2 dir = lq > 0.0001 ? normalize(d) : vec2(seed < 0.5 ? -1.0 : 1.0, 0.0);
            pos += dir * exp(-dist * dist * 1.6) * min(rx, ry) * 0.38 * k;
            // each leaf its own edge, spread through a band
            float edge = 0.7 + 0.45 * fract(seed * 5.31);
            float keep = smoothstep(edge - 0.28, edge + 0.04, dist);
            // a few stay deep inside, small and in shadow
            float deep = step(fract(seed * 3.77), 0.07) * (1.0 - keep);
            am *= mix(1.0, keep + deep * 0.35, k);
            float shade = 1.0 - smoothstep(0.7, 1.2, dist);
            dark = max(dark, (0.42 * shade + 0.4 * deep) * k);
            sm *= mix(1.0, 1.0 - 0.28 * shade, k);
        }
    }
    // the pointer's wake: the leaves bend away from it as it passes, the more the
    // faster it goes, and trail a little along its path
    vec2 dw = pos - u_wake.xy;
    float d2 = dot(dw, dw);
    float fw = exp(-d2 / 7200.0);
    vec2 away = dw / sqrt(d2 + 40.0);
    pos += (away * min(length(u_wake.zw) * 0.009, 8.0) + clamp(u_wake.zw * 0.008, vec2(-3.0), vec2(3.0))) * fw * u_motion * a_p1.w;
    float b = a_p0.w;
    // a seed landing sends a ring through the leaves
    if (u_ripple.z >= 0.0) {
        vec2 dr = pos - u_ripple.xy;
        float dist = length(dr);
        float band = exp(-pow((dist - u_ripple.z * 160.0) / 14.0, 2.0)) * exp(-u_ripple.z * 2.2);
        pos += dr / max(dist, 1.0) * band * 3.5 * u_motion;
        b += band * 0.4;
    }
    vec2 jitter = vec2(sin(t * 1.7 + seed * 37.0), cos(t * 1.3 + seed * 53.0)) * act * 0.45 * u_motion;
    // Barely perceptible breathing so the tree never looks frozen.
    jitter += vec2(sin(t * 0.35 + seed * 11.0), cos(t * 0.29 + seed * 7.0)) * 0.12 * u_motion * a_p1.w;
    jitter.y += (1.0 - g) * 7.0;
    pos += jitter;
    // erupting out of the ground: stretched up thin, then settling thick
    pos = vec2(pos.x * u_rise.y, pos.y * u_rise.x);
    // felled: everything turns about the foot of the trunk
    if (u_fell.x != 0.0) {
        vec2 d = pos - u_fell.yz;
        float cs = cos(u_fell.x);
        float sn = sin(u_fell.x);
        pos = u_fell.yz + vec2(d.x * cs - d.y * sn, d.x * sn + d.y * cs);
    }
    vec2 px = pos * u_cam.z + u_cam.xy;
    if (u_snap.z > 0.0 && length(px - u_snap.xy) < u_snap.z) { gl_Position = vec4(2.0, 2.0, 2.0, 1.0); return; }
    float r = a_p0.z * u_cam.w * mix(0.3, 1.0, g) * sm;
    b *= mix(1.0, 0.2, dim);
    b *= 1.0 - dark;
    b += hl * 0.12;
    float pulse = 0.6 + 0.4 * sin(t * 2.1 + seed * 20.0);
    b += act * 0.12 * sin(t * 3.0 + seed * 31.0) * u_motion;
    // sap: every three seconds a wave of light runs up the trunk from the roots
    float sap = 0.0;
    if (a_p1.x > 510.5 && a_p1.z > 1.0) {
        float at = fract(t / 3.0) * 1.4 - 0.2;
        sap = exp(-pow((a_p1.z - 1.0 - at) / 0.07, 2.0)) * u_motion;
        b += sap * 0.7;
        r *= 1.0 + 0.3 * sap;
    }
    // (a mention no longer changes the leaves: a ring of light runs up to the
    // branch instead, and a small star hovers over it, drawn by the app)
    float alpha = clamp(b, 0.0, 1.0) * u_alpha * g * am;
    if (r < 0.6) { alpha *= (r / 0.6) * (r / 0.6); r = 0.6; }
    vec2 c2 = a_corner * (r + 1.0);
    v_local = c2;
    v_radius = r;
    v_alpha = alpha;
    v_color = u_color * (1.0 + hl * 0.16 + glow * 0.1 * pulse) * mix(1.0, 0.42, dim) * (1.0 + 0.3 * sap);
    vec2 p = px + c2;
    gl_Position = vec4(p.x / u_res.x * 2.0 - 1.0, 1.0 - p.y / u_res.y * 2.0, 0.0, 1.0);
}
"#;

const VS_GRASS: &str = r#"#version 330 core
layout(location = 0) in vec2 a_corner;
layout(location = 1) in vec4 a_p0;
layout(location = 2) in vec4 a_p1;
uniform vec2 u_res;
uniform float u_scale;
uniform float u_ground;
uniform float u_time;
uniform float u_wind;
uniform float u_motion;
uniform float u_alpha;
uniform vec3 u_color;
uniform float u_amp[16];
uniform float u_slot_x[16];
uniform float u_grow[16];
uniform float u_slot_r;
uniform vec3 u_breeze;
// the pointer's wake: its x (logical), horizontal speed, and how near the meadow it is
uniform vec3 u_wake;
// the opening: where the seed struck (x), how long ago the grass began, on
uniform vec3 u_sow;
out vec2 v_local;
flat out float v_radius;
flat out float v_alpha;
flat out vec3 v_color;
float ghash(float n) { return fract(sin(mod(n, 289.0) * 127.1 + 0.3) * 43758.5453); }
// 1D simplex (gradient) noise, about -1..1
float snoise1(float x) {
    float i0 = floor(x);
    float x0 = x - i0;
    float x1 = x0 - 1.0;
    float t0 = 1.0 - x0 * x0;
    t0 *= t0;
    float t1 = 1.0 - x1 * x1;
    t1 *= t1;
    return 3.2 * (t0 * t0 * (ghash(i0) * 2.0 - 1.0) * x0 + t1 * t1 * (ghash(i0 + 1.0) * 2.0 - 1.0) * x1);
}
void main() {
    float x = a_p0.x;
    float y = a_p0.y;
    int slot = int(a_p1.x + 0.5) - 1;
    float phase = a_p1.y;
    float h = a_p1.z;
    float flex = a_p1.w;
    // a tiny flower's head bobs on its own (marked by a negative flex)
    bool bob = flex < 0.0;
    flex = abs(flex);
    float t = u_time;
    // Every blade and flower keeps its own pace (frequency 0.85 to 1.15 of the others,
    // its own phase), so nothing in the meadow moves in step.
    float fm = 0.85 + 0.3 * fract(phase * 7.31);
    float fm2 = 0.85 + 0.3 * fract(phase * 3.17 + 0.37);
    // the wind: a 1D simplex noise field along the meadow, drifting to the right, so
    // every plant reads the air at its own x and a gust travels across from the left
    // (two octaves for the air, a slower one for the gusts riding on it)
    float field = snoise1(x * 0.0036 - t * 0.85) * 0.7 + snoise1(x * 0.0091 - t * 1.6 + 17.3) * 0.3;
    float gust = smoothstep(0.1, 0.8, snoise1(x * 0.0011 - t * 0.5 + 41.0));
    float strength = 0.62 + 0.38 * sin(t * 0.083 + 0.7) * sin(t * 0.051 + 2.1);
    // each plant's own flutter on top, stronger in a gust
    float flutter = sin(t * 0.83 * fm + phase) * 0.6 + sin(t * 1.61 * fm2 + phase * 2.3) * 0.4;
    float sway = (field * 0.6 + flutter * (0.25 + 0.3 * gust) + 0.35) * strength * u_wind;
    sway += gust * (0.75 + 0.25 * sin(t * 6.0 * fm + phase)) * 0.8 * u_wind;
    // a small local breeze (a toggle in the corner), spreading out from where it began
    float db = t - u_breeze.y - abs(x - u_breeze.x) / 520.0;
    float near = 1.0 - smoothstep(60.0, 280.0, abs(x - u_breeze.x));
    float breeze = smoothstep(-0.1, 0.06, db) * exp(-max(db, 0.0) * 3.2) * near * u_breeze.z;
    sway += breeze * (0.5 * sign(x - u_breeze.x) + 0.4 * sin(db * 12.0 * fm + phase));
    // the pointer passing low over the meadow: the grass bends away from it and along
    // its path
    float dxw = x - u_wake.x;
    float nearw = (1.0 - smoothstep(24.0, 150.0, abs(dxw))) * u_wake.z;
    sway += (sign(dxw) * 0.55 * (1.0 - smoothstep(0.0, 90.0, abs(dxw)) * 0.4) + clamp(u_wake.y * 0.0025, -1.0, 1.0)) * nearw;
    float voice = 0.0;
    float vglow = 0.0;
    for (int i = 0; i < 16; i++) {
        float d = abs(x - u_slot_x[i]);
        float w = 1.0 - smoothstep(u_slot_r * 0.3, u_slot_r, d);
        voice += u_amp[i] * w;
        vglow = max(vglow, u_amp[i] * w);
    }
    sway += voice * (sin(t * 7.0 + phase * 9.0 + x * 0.05) * 0.85 + sin(t * 12.7 + phase * 5.0) * 0.35);
    float bend = pow(h, 1.6) * flex;
    float dx = sway * bend * u_motion;
    float dy = abs(dx) * 0.2 * h;
    if (bob) {
        // nodding on its stem at its own pace, harder in the wind
        float bw = 2.2 + 2.6 * fract(phase * 13.7);
        float air = 0.45 + 0.8 * abs(field) + 0.8 * gust;
        dx += sin(t * bw + phase * 3.1) * 1.4 * air * u_motion;
        dy += (0.5 - 0.5 * cos(t * bw * 2.0 + phase * 3.1)) * 0.7 * air * u_motion;
    }
    float grow = 1.0;
    if (slot >= 0) grow = u_grow[slot];
    // the opening: the grass springs up in a wave from where the seed struck, each
    // blade overshooting its height and snapping back with a shiver
    if (u_sow.z > 0.5) {
        float su = u_sow.y - abs(x - u_sow.x) / 900.0 - fract(phase * 5.3) * 0.08;
        if (su <= 0.0) {
            gl_Position = vec4(2.0, 2.0, 2.0, 1.0);
            return;
        }
        float wn = 16.0;
        float zt = 0.45;
        float wd = wn * sqrt(1.0 - zt * zt);
        float sg = 1.0 - exp(-zt * wn * su) * (cos(wd * su) + zt * wn / wd * sin(wd * su));
        grow *= max(sg, 0.0);
        dx += (1.0 - min(sg, 1.0)) * sin(su * 38.0 + phase) * 3.0 * h;
    }
    vec2 base = vec2(x, y * grow);
    vec2 px = vec2((base.x + dx * grow) * u_scale, u_ground + (base.y + dy) * u_scale);
    float r = a_p0.z * u_scale * (slot >= 0 ? mix(0.25, 1.0, grow) : 1.0);
    float b = a_p0.w * (1.0 + vglow * 0.4);
    float alpha = clamp(b, 0.0, 1.0) * u_alpha * (slot >= 0 ? smoothstep(0.02, 0.3, grow) : 1.0);
    if (r < 0.6) { alpha *= (r / 0.6) * (r / 0.6); r = 0.6; }
    vec2 c = a_corner * (r + 1.0);
    v_local = c;
    v_radius = r;
    v_alpha = alpha;
    v_color = u_color * (1.0 + vglow * 0.12);
    vec2 p = px + c;
    gl_Position = vec4(p.x / u_res.x * 2.0 - 1.0, 1.0 - p.y / u_res.y * 2.0, 0.0, 1.0);
}
"#;

/// Screen-space dots: stars (normalized positions) and effect particles (logical px).
const VS_DOTS: &str = r#"#version 330 core
layout(location = 0) in vec2 a_corner;
layout(location = 1) in vec4 a_p0;
layout(location = 2) in vec4 a_p1;
uniform vec2 u_res;
uniform float u_scale;
uniform float u_time;
uniform float u_alpha;
uniform vec3 u_color;
uniform float u_normalized;
out vec2 v_local;
flat out float v_radius;
flat out float v_alpha;
flat out vec3 v_color;
void main() {
    vec2 pos = u_normalized > 0.5 ? a_p0.xy * u_res : a_p0.xy * u_scale;
    float r = a_p0.z * u_scale;
    float tw = 1.0 + a_p1.y * sin(u_time * (0.4 + a_p1.x * 0.6) + a_p1.x * 40.0);
    float alpha = clamp(a_p0.w * tw, 0.0, 1.0) * u_alpha;
    if (r < 0.6) { alpha *= (r / 0.6) * (r / 0.6); r = 0.6; }
    vec2 c = a_corner * (r + 1.0);
    v_local = c;
    v_radius = r;
    v_alpha = alpha;
    v_color = u_color;
    vec2 p = pos + c;
    gl_Position = vec4(p.x / u_res.x * 2.0 - 1.0, 1.0 - p.y / u_res.y * 2.0, 0.0, 1.0);
}
"#;

const VS_FULL: &str = r#"#version 330 core
out vec2 v_uv;
void main() {
    vec2 p = vec2(float((gl_VertexID << 1) & 2), float(gl_VertexID & 2));
    v_uv = p;
    gl_Position = vec4(p * 2.0 - 1.0, 0.0, 1.0);
}
"#;

const FS_BLUR_DOWN: &str = r#"#version 330 core
in vec2 v_uv;
uniform sampler2D u_src;
uniform vec2 u_half;
out vec4 o;
void main() {
    vec4 s = texture(u_src, v_uv) * 4.0;
    s += texture(u_src, v_uv - u_half);
    s += texture(u_src, v_uv + u_half);
    s += texture(u_src, v_uv + vec2(u_half.x, -u_half.y));
    s += texture(u_src, v_uv - vec2(u_half.x, -u_half.y));
    o = s / 8.0;
}
"#;

const FS_BLUR_UP: &str = r#"#version 330 core
in vec2 v_uv;
uniform sampler2D u_src;
uniform vec2 u_half;
out vec4 o;
void main() {
    vec2 h = u_half;
    vec4 s = texture(u_src, v_uv + vec2(-h.x * 2.0, 0.0));
    s += texture(u_src, v_uv + vec2(-h.x, h.y)) * 2.0;
    s += texture(u_src, v_uv + vec2(0.0, h.y * 2.0));
    s += texture(u_src, v_uv + vec2(h.x, h.y)) * 2.0;
    s += texture(u_src, v_uv + vec2(h.x * 2.0, 0.0));
    s += texture(u_src, v_uv + vec2(h.x, -h.y)) * 2.0;
    s += texture(u_src, v_uv + vec2(0.0, -h.y * 2.0));
    s += texture(u_src, v_uv + vec2(-h.x, -h.y)) * 2.0;
    o = s / 12.0;
}
"#;

const VS_UI: &str = r#"#version 330 core
layout(location = 0) in vec2 a_corner;
layout(location = 1) in vec4 a_rect;
layout(location = 2) in vec4 a_p;
layout(location = 3) in vec4 a_e;
layout(location = 4) in vec4 a_color;
uniform vec2 u_res;
out vec2 v_px;
out vec2 v_uv;
flat out vec4 v_rect;
flat out vec4 v_p;
flat out vec4 v_e;
flat out vec4 v_color;
void main() {
    int t = int(a_e.x + 0.5);
    // Glyphs grow by their blur radius so a focus pull is not clipped; images are exact.
    float pad = t == 0 ? a_e.y * 1.6 : (t == 8 ? 0.0 : 1.5);
    vec2 p = a_rect.xy - pad + a_corner * (a_rect.zw + 2.0 * pad);
    v_px = p;
    vec2 k = t == 8 ? a_corner : (p - a_rect.xy) / max(a_rect.zw, vec2(1e-3));
    v_uv = mix(a_p.xy, a_p.zw, k);
    v_rect = a_rect;
    v_p = a_p;
    v_e = a_e;
    v_color = a_color;
    gl_Position = vec4(p.x / u_res.x * 2.0 - 1.0, 1.0 - p.y / u_res.y * 2.0, 0.0, 1.0);
}
"#;

const FS_UI: &str = r#"#version 330 core
in vec2 v_px;
in vec2 v_uv;
flat in vec4 v_rect;
flat in vec4 v_p;
flat in vec4 v_e;
flat in vec4 v_color;
uniform sampler2D u_atlas;
uniform sampler2D u_image;
uniform sampler2D u_blur;
uniform vec2 u_res;
uniform float u_gamma;
uniform float u_sparse;
uniform vec4 u_focus;
uniform float u_focus_k;
uniform vec3 u_pointer;
out vec4 o;
// Low contrast: the text and lines thin out into a scatter of fine dots; where the
// pointer rests (and on the thing it hovers) they gather back into solid strokes.
// (k: how much of it applies; small letters keep more of their strokes)
float sparse(float a, float k) {
    if (u_sparse <= 0.001 || a <= 0.0) return a;
    vec2 q = clamp(v_px, u_focus.xy, u_focus.zw);
    float f = (1.0 - smoothstep(0.0, 26.0, length(v_px - q))) * u_focus_k;
    f = max(f, (1.0 - smoothstep(u_pointer.z * 0.35, u_pointer.z, length(v_px - u_pointer.xy))) * 0.75);
    float density = mix(1.0, 0.22, u_sparse * k * (1.0 - f));
    float h = fract(sin(dot(floor(gl_FragCoord.xy), vec2(12.9898, 78.233))) * 43758.5453);
    // the dots that stay are a little brighter, so it reads as stipple, not as grey
    return h < density ? min(1.0, a * mix(1.0, 1.6, 1.0 - density)) : 0.0;
}
float sdRoundBox(vec2 p, vec2 b, float r) {
    vec2 q = abs(p) - b + r;
    return length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - r;
}
float sdSegment(vec2 p, vec2 a, vec2 b) {
    vec2 pa = p - a;
    vec2 ba = b - a;
    float h = clamp(dot(pa, ba) / max(dot(ba, ba), 1e-6), 0.0, 1.0);
    return length(pa - ba * h);
}
float sdTriangle(vec2 p, vec2 p0, vec2 p1, vec2 p2) {
    vec2 e0 = p1 - p0, e1 = p2 - p1, e2 = p0 - p2;
    vec2 v0 = p - p0, v1 = p - p1, v2 = p - p2;
    vec2 pq0 = v0 - e0 * clamp(dot(v0, e0) / dot(e0, e0), 0.0, 1.0);
    vec2 pq1 = v1 - e1 * clamp(dot(v1, e1) / dot(e1, e1), 0.0, 1.0);
    vec2 pq2 = v2 - e2 * clamp(dot(v2, e2) / dot(e2, e2), 0.0, 1.0);
    float s = sign(e0.x * e2.y - e0.y * e2.x);
    vec2 d = min(min(vec2(dot(pq0, pq0), s * (v0.x * e0.y - v0.y * e0.x)),
                     vec2(dot(pq1, pq1), s * (v1.x * e1.y - v1.y * e1.x))),
                     vec2(dot(pq2, pq2), s * (v2.x * e2.y - v2.y * e2.x)));
    return -sqrt(d.x) * sign(d.y);
}
void main() {
    int t = int(v_e.x + 0.5);
    vec2 hb = v_rect.zw * 0.5;
    vec2 p = v_px - (v_rect.xy + hb);
    float a = 1.0;
    if (t == 0) {
        float cov;
        if (v_e.y > 0.05) {
            // Blurred while the glyph comes into focus: a ring of taps around the
            // center, staying inside this glyph's own cell of the atlas.
            vec2 texel = 1.0 / vec2(textureSize(u_atlas, 0));
            cov = 0.0;
            float wsum = 0.0;
            for (int i = 0; i < 9; i++) {
                float ang = float(i) * 0.6981317;
                vec2 off = i == 0 ? vec2(0.0) : vec2(cos(ang), sin(ang)) * v_e.y * texel;
                vec2 uv = v_uv + off;
                float inside = step(v_p.x, uv.x) * step(uv.x, v_p.z) * step(v_p.y, uv.y) * step(uv.y, v_p.w);
                float wt = i == 0 ? 2.0 : 1.0;
                cov += texture(u_atlas, uv).r * inside * wt;
                wsum += wt;
            }
            cov /= wsum;
        } else {
            vec2 inside2 = step(v_p.xy, v_uv) * step(v_uv, v_p.zw);
            cov = texture(u_atlas, v_uv).r * inside2.x * inside2.y;
        }
        a = pow(cov, u_gamma);
        if (v_e.z > 0.0) {
            // stippled letters: a fixed scatter of dots through the glyph, the kept
            // ones a little brighter. Near the pointer (about 100 px) the dust gathers
            // back into solid strokes, so what you reach for reads sharp.
            float near = u_pointer.z > 0.0 ? 1.0 - smoothstep(u_pointer.z * 0.9, u_pointer.z * 1.7, length(v_px - u_pointer.xy)) : 0.0;
            float st = v_e.z * (1.0 - near);
            float hs = fract(sin(dot(floor(gl_FragCoord.xy), vec2(12.9898, 78.233))) * 43758.5453);
            a = hs < 1.0 - st ? min(1.0, a * (1.0 + st)) : 0.0;
        }
    } else if (t == 1) {
        float d = sdRoundBox(p, hb, min(v_p.x, min(hb.x, hb.y)));
        a = clamp(0.5 - d, 0.0, 1.0);
    } else if (t == 2) {
        float w = v_p.y;
        float r = max(min(v_p.x, min(hb.x, hb.y)) - w * 0.5, 0.0);
        float d = abs(sdRoundBox(p, hb - w * 0.5, r)) - w * 0.5;
        a = clamp(0.5 - d, 0.0, 1.0);
    } else if (t == 3) {
        float d = length(p) - min(hb.x, hb.y);
        a = clamp(0.5 - d, 0.0, 1.0);
    } else if (t == 4) {
        float w = v_p.y;
        float R = min(hb.x, hb.y) - w * 0.5;
        float d = abs(length(p) - R) - w * 0.5;
        a = clamp(0.5 - d, 0.0, 1.0);
    } else if (t == 5) {
        float d = sdSegment(v_px, v_p.xy, v_p.zw) - v_e.y * 0.5;
        a = clamp(0.5 - d, 0.0, 1.0);
    } else if (t == 6) {
        float R = v_p.x;
        float w = v_p.y;
        float a0 = v_p.z;
        float span = v_p.w - v_p.z;
        float ang = atan(p.y, p.x);
        float rel = mod(ang - a0, 6.2831853);
        float d;
        if (rel <= span) {
            d = abs(length(p) - R) - w * 0.5;
        } else {
            vec2 e0 = vec2(cos(a0), sin(a0)) * R;
            vec2 e1 = vec2(cos(a0 + span), sin(a0 + span)) * R;
            d = min(length(p - e0), length(p - e1)) - w * 0.5;
        }
        a = clamp(0.5 - d, 0.0, 1.0);
    } else if (t == 7) {
        float d = sdTriangle(v_px, v_p.xy, v_p.zw, v_e.yz);
        a = clamp(0.5 - d, 0.0, 1.0);
    } else if (t == 8) {
        vec4 tex = texture(u_image, v_uv);
        int mode = int(v_e.y + 0.5);
        if (mode == 3) {
            // The moss orb: an organic, slowly wobbling round shape that grows out of
            // the middle (e.z how far, e.w the wobble's phase); inside, the picture in
            // hard monochrome dither.
            float grow = v_e.z;
            float ph = v_e.w;
            float th = atan(p.y, p.x);
            float wob = 1.0 - 0.03 * (0.5 + 0.5 * sin(5.0 * th + ph)) - 0.02 * (0.5 + 0.5 * sin(11.0 * th - 1.3 * ph));
            float mc = length(p) / max(min(hb.x, hb.y), 1.0);
            vec2 q = abs(p) / max(hb, vec2(1.0));
            float ms = pow(pow(q.x, 4.0) + pow(q.y, 4.0), 0.25);
            float m = mix(mc, ms, smoothstep(0.3, 1.0, grow));
            float dpx = (m - grow * wob) * length(p) / max(m, 1e-4);
            float lum = smoothstep(0.12, 0.88, dot(tex.rgb, vec3(0.299, 0.587, 0.114)));
            ivec2 c = ivec2(mod(floor(gl_FragCoord.xy / 2.0), 4.0));
            float bayer[16] = float[16](0.0, 8.0, 2.0, 10.0, 12.0, 4.0, 14.0, 6.0, 3.0, 11.0, 1.0, 9.0, 15.0, 7.0, 13.0, 5.0);
            float bit = lum > (bayer[c.x + c.y * 4] + 0.5) / 16.0 ? 1.0 : 0.0;
            o = vec4(mix(v_color.rgb * 0.07, v_color.rgb, bit), v_color.a * clamp(0.5 - dpx / 1.2, 0.0, 1.0));
            if (o.a <= 0.002) discard;
            return;
        }
        if (mode == 4) {
            // A picture unfurling out of a bud: the stippled mask, shown only inside a
            // circle growing from the bud (e.z its radius in px; e.w where the bud is,
            // as 1 + x * 256 + y in 255ths of the rect), its edge a ragged front of grain.
            float code = v_e.w - 1.0;
            float qx = floor(code / 256.0);
            vec2 at = v_rect.xy + v_rect.zw * vec2(qx, code - qx * 256.0) / 255.0;
            float grain = fract(sin(dot(floor(gl_FragCoord.xy), vec2(12.9898, 78.233))) * 43758.5453);
            float front = v_e.z - grain * 14.0;
            float m = clamp((front - length(v_px - at)) / 3.0, 0.0, 1.0);
            o = vec4(v_color.rgb, tex.r * v_color.a * m);
            if (o.a <= 0.002) discard;
            return;
        }
        if (mode == 5) {
            // Prismatic infusion: a picture opening out of its bud. Out from where the
            // bud is (e.w, as in mode 4) its own colours spread like a drop of ink in
            // water (e.z: the front, px), the edge a scatter of bright specks a little
            // more vivid than the picture; just ahead of it the grey dust of the bud
            // (the picture in ordered dither) is pushed outward; beyond that, nothing.
            float code = v_e.w - 1.0;
            float qx = floor(code / 256.0);
            vec2 at = v_rect.xy + v_rect.zw * vec2(qx, code - qx * 256.0) / 255.0;
            float d = length(v_px - at);
            vec2 fc = floor(gl_FragCoord.xy);
            float g1 = fract(sin(dot(fc, vec2(12.9898, 78.233))) * 43758.5453);
            float g2 = fract(sin(dot(fc, vec2(39.3468, 11.1352))) * 24634.6345);
            float R = v_e.z;
            float lum = dot(tex.rgb, vec3(0.299, 0.587, 0.114));
            float colour = clamp((R - g1 * 16.0 - d) / 2.0, 0.0, 1.0);
            float near = 1.0 - smoothstep(0.0, 20.0, abs(d - R));
            float speck = step(0.66, g2) * near * step(d, R + 12.0) * (1.0 - colour);
            vec3 vivid = clamp(mix(vec3(lum), tex.rgb, 1.6), 0.0, 1.0);
            float dust = clamp((R * 1.2 + 34.0 - g2 * 18.0 - d) / 2.0, 0.0, 1.0) * (1.0 - colour);
            ivec2 c = ivec2(mod(floor(gl_FragCoord.xy / 2.0), 4.0));
            float bayer[16] = float[16](0.0, 8.0, 2.0, 10.0, 12.0, 4.0, 14.0, 6.0, 3.0, 11.0, 1.0, 9.0, 15.0, 7.0, 13.0, 5.0);
            float bit = smoothstep(0.1, 0.9, lum) > (bayer[c.x + c.y * 4] + 0.5) / 16.0 ? 1.0 : 0.0;
            vec3 col = tex.rgb * colour + vivid * speck + v_color.rgb * bit * dust;
            float a2 = max(max(colour, speck), bit * dust * 0.9);
            col = a2 > 0.0 ? col / max(colour + speck + bit * dust, 1e-3) : col;
            o = vec4(col, v_color.a * a2);
            if (o.a <= 0.002) discard;
            return;
        }
        if (mode == 6) {
            // A shared screen through the prismatic dither: its colours broken into a
            // grainy, high contrast grid of round dots, each sized by its light, so the
            // dark of the picture sinks into the dark of the world between them. e.z
            // (0..1): how clear (the pointer resting on it, or lucid): the grid tightens
            // until the picture is sharp, a faint grain left. e.w: how far (px) the
            // border dissolves into the moss, grain by grain.
            float clr = v_e.z;
            float cs = mix(3.2, 1.0, clr * clr);
            vec2 fc = gl_FragCoord.xy;
            vec2 cell = floor(fc / cs);
            vec2 cc = (cell + 0.5) * cs;
            vec2 uvc = v_uv + dFdx(v_uv) * (cc.x - fc.x) + dFdy(v_uv) * (cc.y - fc.y);
            vec3 c = texture(u_image, uvc).rgb;
            float lum = dot(c, vec3(0.299, 0.587, 0.114));
            vec3 viv = clamp(mix(vec3(lum), c, 1.35), 0.0, 1.0);
            viv = clamp((viv - 0.5) * 1.3 + 0.5, 0.0, 1.0);
            ivec2 bc = ivec2(mod(cell, 4.0));
            float bayer[16] = float[16](0.0, 8.0, 2.0, 10.0, 12.0, 4.0, 14.0, 6.0, 3.0, 11.0, 1.0, 9.0, 15.0, 7.0, 13.0, 5.0);
            float th = (bayer[bc.x + bc.y * 4] + 0.5) / 16.0;
            vec3 q = clamp(floor(viv * 3.0 + th) / 3.0, 0.0, 1.0);
            float dl = max(max(q.r, q.g), q.b);
            float rad = mix(0.2, 0.66, sqrt(dl));
            float dotm = 1.0 - smoothstep(rad - 0.14, rad + 0.04, length((fc - cc) / cs));
            float grid_a = dotm * smoothstep(0.0, 0.34, dl);
            // sharp: the picture itself, with a fine grain so it never reads as flat
            float grain = 0.93 + 0.07 * fract(sin(dot(floor(fc), vec2(12.9898, 78.233))) * 43758.5453);
            vec3 col = mix(q, tex.rgb * grain, smoothstep(0.35, 1.0, clr));
            float al = mix(grid_a, 1.0, smoothstep(0.35, 1.0, clr));
            o = vec4(col, v_color.a * al);
            if (v_e.w > 0.0) {
                float edge = min(min(p.x + hb.x, hb.x - p.x), min(p.y + hb.y, hb.y - p.y));
                float g = fract(sin(dot(floor(fc / 2.0), vec2(39.3468, 11.1352))) * 24634.6345);
                o.a *= clamp((edge - g * v_e.w * 0.85) / max(v_e.w * 0.25, 1.0), 0.0, 1.0);
            }
            if (o.a <= 0.002) discard;
            return;
        }
        if (mode == 0) {
            o = vec4(tex.rgb * v_color.rgb, tex.a * v_color.a);
        } else if (mode == 1) {
            float g = dot(tex.rgb, vec3(0.299, 0.587, 0.114));
            o = vec4(vec3(g) * v_color.rgb, tex.a * v_color.a);
        } else {
            o = vec4(v_color.rgb, tex.r * v_color.a);
        }
        // optional rounded corners (radius in e.z)
        if (v_e.z > 0.0) {
            o.a *= clamp(0.5 - sdRoundBox(p, hb, v_e.z), 0.0, 1.0);
        }
        if (o.a <= 0.002) discard;
        return;
    } else if (t == 9) {
        vec2 A = v_p.xy;
        vec2 ba = v_p.zw - A;
        float L = length(ba);
        vec2 dir = ba / max(L, 1e-3);
        vec2 q = v_px - A;
        float s = dot(q, dir);
        float perp = abs(dot(q, vec2(-dir.y, dir.x)));
        float sp = max(v_e.z, 1.0);
        float k = clamp(floor(s / sp + 0.5), 0.0, floor(L / sp));
        float d = length(vec2(s - k * sp, perp)) - v_e.y * 0.5;
        a = clamp(0.5 - d, 0.0, 1.0);
    } else if (t == 10) {
        float q = length(p) / max(min(hb.x, hb.y), 1e-3);
        a = pow(clamp(1.0 - q, 0.0, 1.0), 2.0);
    } else if (t == 11) {
        float k = clamp((v_px.y - v_rect.y) / max(v_rect.w, 1e-3), 0.0, 1.0);
        float d = sdRoundBox(p, hb, 0.0);
        a = mix(v_p.x, v_p.y, k) * clamp(0.5 - d, 0.0, 1.0);
    } else if (t == 12) {
        // Glass. p: radius, refraction px, rim width, rim light. e: tint amount, lift.
        float rad = min(v_p.x, min(hb.x, hb.y));
        float d = sdRoundBox(p, hb, rad);
        float m = clamp(0.5 - d, 0.0, 1.0);
        if (m <= 0.0) discard;
        vec2 fc = vec2(gl_FragCoord.x, gl_FragCoord.y);
        // Near the edge the backdrop bends inward a little, like a thick lens.
        float edge = clamp(1.0 + d / max(v_p.z * 3.0, 1.0), 0.0, 1.0);
        vec2 dir = p / max(hb, vec2(1.0));
        vec2 bend = vec2(dir.x, -dir.y) * edge * edge * v_p.y;
        vec3 bl = texture(u_blur, (fc - bend) / u_res).rgb;
        vec3 col = mix(bl, v_color.rgb, v_e.y) + v_e.z;
        // A hairline rim, brighter along the top like light catching the edge.
        float rim = clamp(1.0 - abs(d + v_p.z * 0.5) / max(v_p.z * 0.5, 0.5), 0.0, 1.0);
        float top = clamp(0.5 - p.y / max(hb.y, 1.0) * 0.5, 0.0, 1.0);
        col += rim * v_p.w * mix(0.35, 1.0, top * top);
        // Film grain keeps the glass in the same world as the stippled tree.
        float g = fract(sin(dot(floor(fc), vec2(12.9898, 78.233))) * 43758.5453) - 0.5;
        col += g * 0.022;
        o = vec4(col, v_color.a * m);
        if (o.a <= 0.002) discard;
        return;
    }
    if (t == 0) a = sparse(a, smoothstep(9.0, 15.0, v_e.w));
    else if (t == 2 || t == 4 || t == 5 || t == 6 || t == 9) a = sparse(a, 1.0);
    o = vec4(v_color.rgb, v_color.a * a);
    if (o.a <= 0.002) discard;
}
"#;

unsafe fn make_inst_buf(gl: &Gl, corner_vbo: GLuint, attribs: &[(u32, i32, usize)], stride: usize) -> InstBuf {
    let mut vao = 0;
    let mut vbo = 0;
    gl.GenVertexArrays(1, &mut vao);
    gl.GenBuffers(1, &mut vbo);
    gl.BindVertexArray(vao);
    gl.BindBuffer(ARRAY_BUFFER, corner_vbo);
    gl.EnableVertexAttribArray(0);
    gl.VertexAttribPointer(0, 2, FLOAT, FALSE, 8, std::ptr::null());
    gl.VertexAttribDivisor(0, 0);
    gl.BindBuffer(ARRAY_BUFFER, vbo);
    for &(loc, comps, off) in attribs {
        gl.EnableVertexAttribArray(loc);
        gl.VertexAttribPointer(loc, comps, FLOAT, FALSE, stride as i32, off as *const c_void);
        gl.VertexAttribDivisor(loc, 1);
    }
    gl.BindVertexArray(0);
    InstBuf { vao, vbo, count: 0, capacity: 0 }
}

impl Renderer {
    pub unsafe fn new(gl: Gl) -> Result<Renderer, String> {
        let info = format!("{} / {}", gl.string(RENDERER), gl.string(VERSION));
        let bg = Prog::new(&gl, VS_BG, FS_BG, &["u_res", "u_bg", "u_frame_col", "u_frame", "u_grain"])?;
        let tree = Prog::new(
            &gl,
            VS_TREE,
            FS_DOT,
            &[
                "u_res",
                "u_cam",
                "u_time",
                "u_regions",
                "u_color",
                "u_alpha",
                "u_motion",
                "u_grow",
                "u_lobe_a",
                "u_lobe_b",
                "u_wake",
                "u_fell",
                "u_ripple",
                "u_rise",
                "u_arch_a",
                "u_arch_b",
                "u_snap",
                "u_breath",
                "u_reach",
            ],
        )?;
        let grass = Prog::new(
            &gl,
            VS_GRASS,
            FS_DOT,
            &["u_res", "u_scale", "u_ground", "u_time", "u_wind", "u_motion", "u_alpha", "u_color", "u_amp", "u_slot_x", "u_grow", "u_slot_r", "u_breeze", "u_wake", "u_sow"],
        )?;
        let dots = Prog::new(&gl, VS_DOTS, FS_DOT, &["u_res", "u_scale", "u_time", "u_alpha", "u_color", "u_normalized"])?;
        let ui = Prog::new(&gl, VS_UI, FS_UI, &["u_res", "u_atlas", "u_image", "u_blur", "u_gamma", "u_sparse", "u_focus", "u_focus_k", "u_pointer"])?;
        let blur_down = Prog::new(&gl, VS_FULL, FS_BLUR_DOWN, &["u_src", "u_half"])?;
        let blur_up = Prog::new(&gl, VS_FULL, FS_BLUR_UP, &["u_src", "u_half"])?;

        let mut corner_vbo = 0;
        gl.GenBuffers(1, &mut corner_vbo);
        gl.BindBuffer(ARRAY_BUFFER, corner_vbo);
        let corners: [f32; 8] = [-1.0, -1.0, 1.0, -1.0, -1.0, 1.0, 1.0, 1.0];
        gl.BufferData(ARRAY_BUFFER, 32, corners.as_ptr() as *const c_void, STATIC_DRAW);
        let mut unit_vbo = 0;
        gl.GenBuffers(1, &mut unit_vbo);
        gl.BindBuffer(ARRAY_BUFFER, unit_vbo);
        let unit: [f32; 8] = [0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 1.0, 1.0];
        gl.BufferData(ARRAY_BUFFER, 32, unit.as_ptr() as *const c_void, STATIC_DRAW);

        let pattr = [(1u32, 4i32, 0usize), (2, 4, 16)];
        let tree_buf = make_inst_buf(&gl, corner_vbo, &pattr, 32);
        let grass_buf = make_inst_buf(&gl, corner_vbo, &pattr, 32);
        let star_buf = make_inst_buf(&gl, corner_vbo, &pattr, 32);
        let fx_buf = make_inst_buf(&gl, corner_vbo, &pattr, 32);
        let ui_buf = make_inst_buf(&gl, unit_vbo, &[(1, 4, 0), (2, 4, 16), (3, 4, 32), (4, 4, 48)], 64);
        let mut empty_vao = 0;
        gl.GenVertexArrays(1, &mut empty_vao);

        let mut region_tex = 0;
        gl.GenTextures(1, &mut region_tex);
        gl.BindTexture(TEXTURE_2D, region_tex);
        gl.TexParameteri(TEXTURE_2D, TEXTURE_MIN_FILTER, NEAREST);
        gl.TexParameteri(TEXTURE_2D, TEXTURE_MAG_FILTER, NEAREST);
        gl.TexParameteri(TEXTURE_2D, TEXTURE_WRAP_S, CLAMP_TO_EDGE);
        gl.TexParameteri(TEXTURE_2D, TEXTURE_WRAP_T, CLAMP_TO_EDGE);
        let zeros = vec![0u8; crate::world::REGIONS * 4];
        gl.TexImage2D(TEXTURE_2D, 0, RGBA8, crate::world::REGIONS as i32, 1, 0, RGBA, UNSIGNED_BYTE, zeros.as_ptr() as *const c_void);

        let atlas_size = crate::font::ATLAS_SIZE;
        let mut atlas_tex = 0;
        gl.GenTextures(1, &mut atlas_tex);
        gl.BindTexture(TEXTURE_2D, atlas_tex);
        gl.TexParameteri(TEXTURE_2D, TEXTURE_MIN_FILTER, LINEAR);
        gl.TexParameteri(TEXTURE_2D, TEXTURE_MAG_FILTER, LINEAR);
        gl.TexParameteri(TEXTURE_2D, TEXTURE_WRAP_S, CLAMP_TO_EDGE);
        gl.TexParameteri(TEXTURE_2D, TEXTURE_WRAP_T, CLAMP_TO_EDGE);
        gl.PixelStorei(UNPACK_ALIGNMENT, 1);
        let blank = vec![0u8; (atlas_size * atlas_size) as usize];
        gl.TexImage2D(TEXTURE_2D, 0, R8, atlas_size as i32, atlas_size as i32, 0, RED, UNSIGNED_BYTE, blank.as_ptr() as *const c_void);

        let mut white_tex = 0;
        gl.GenTextures(1, &mut white_tex);
        gl.BindTexture(TEXTURE_2D, white_tex);
        let white = [255u8; 4];
        gl.TexImage2D(TEXTURE_2D, 0, RGBA8, 1, 1, 0, RGBA, UNSIGNED_BYTE, white.as_ptr() as *const c_void);
        gl.TexParameteri(TEXTURE_2D, TEXTURE_MIN_FILTER, NEAREST);
        gl.TexParameteri(TEXTURE_2D, TEXTURE_MAG_FILTER, NEAREST);

        Ok(Renderer {
            gl,
            bg,
            blur_down,
            blur_up,
            blur: None,
            blur_passes: 0,
            shake: (0, 0),
            tree,
            grass,
            dots,
            ui,
            corner_vbo,
            unit_vbo,
            tree_buf,
            grass_buf,
            star_buf,
            fx_buf,
            ui_buf,
            empty_vao,
            region_tex,
            atlas_tex,
            atlas_size,
            white_tex,
            images: HashMap::new(),
            w: 1,
            h: 1,
            info,
        })
    }

    unsafe fn upload(gl: &Gl, buf: &mut InstBuf, data: *const c_void, bytes: usize, count: usize, usage: GLenum) {
        gl.BindBuffer(ARRAY_BUFFER, buf.vbo);
        if bytes > buf.capacity {
            let cap = (bytes * 3 / 2).max(4096);
            gl.BufferData(ARRAY_BUFFER, cap as isize, std::ptr::null(), usage);
            buf.capacity = cap;
        }
        if bytes > 0 {
            gl.BufferSubData(ARRAY_BUFFER, 0, bytes as isize, data);
        }
        buf.count = count;
    }

    pub fn set_tree(&mut self, p: &[Particle]) {
        unsafe { Self::upload(&self.gl, &mut self.tree_buf, p.as_ptr() as *const c_void, std::mem::size_of_val(p), p.len(), STATIC_DRAW) }
    }
    pub fn set_grass(&mut self, p: &[Particle]) {
        unsafe { Self::upload(&self.gl, &mut self.grass_buf, p.as_ptr() as *const c_void, std::mem::size_of_val(p), p.len(), STATIC_DRAW) }
    }
    pub fn set_stars(&mut self, p: &[Particle]) {
        unsafe { Self::upload(&self.gl, &mut self.star_buf, p.as_ptr() as *const c_void, std::mem::size_of_val(p), p.len(), STATIC_DRAW) }
    }

    /// Upload changed atlas rows.
    pub fn sync_atlas(&mut self, atlas: &mut crate::font::Atlas) {
        if let Some((y0, y1)) = atlas.dirty.take() {
            let y1 = y1.min(atlas.size);
            if y1 > y0 {
                unsafe {
                    let gl = &self.gl;
                    gl.BindTexture(TEXTURE_2D, self.atlas_tex);
                    gl.PixelStorei(UNPACK_ALIGNMENT, 1);
                    let off = (y0 * atlas.size) as usize;
                    gl.TexSubImage2D(TEXTURE_2D, 0, 0, y0 as i32, atlas.size as i32, (y1 - y0) as i32, RED, UNSIGNED_BYTE, atlas.data[off..].as_ptr() as *const c_void);
                }
            }
        }
    }

    pub fn atlas_size(&self) -> f32 {
        self.atlas_size as f32
    }

    pub fn upload_image(&mut self, key: u64, img: &crate::platform::RgbaImage, nearest: bool) {
        unsafe {
            let gl = &self.gl;
            let mut tex = 0;
            gl.GenTextures(1, &mut tex);
            gl.BindTexture(TEXTURE_2D, tex);
            let f = if nearest { NEAREST } else { LINEAR };
            gl.TexParameteri(TEXTURE_2D, TEXTURE_MIN_FILTER, f);
            gl.TexParameteri(TEXTURE_2D, TEXTURE_MAG_FILTER, f);
            gl.TexParameteri(TEXTURE_2D, TEXTURE_WRAP_S, CLAMP_TO_EDGE);
            gl.TexParameteri(TEXTURE_2D, TEXTURE_WRAP_T, CLAMP_TO_EDGE);
            gl.PixelStorei(UNPACK_ALIGNMENT, 1);
            gl.TexImage2D(TEXTURE_2D, 0, RGBA8, img.w as i32, img.h as i32, 0, RGBA, UNSIGNED_BYTE, img.px.as_ptr() as *const c_void);
            if let Some(old) = self.images.insert(key, ImageTex { tex, w: img.w, h: img.h }) {
                gl.DeleteTextures(1, &old.tex);
            }
        }
    }

    /// Upload a streamed BGRA frame (screen sharing), reusing the texture while the
    /// size holds. Capture alpha means nothing, so the texture reads it as opaque.
    pub fn stream_image(&mut self, key: u64, w: u32, h: u32, bgra: &[u8]) {
        if w == 0 || h == 0 || bgra.len() < (w as usize) * (h as usize) * 4 {
            return;
        }
        unsafe {
            let gl = &self.gl;
            gl.PixelStorei(UNPACK_ALIGNMENT, 4);
            match self.images.get(&key) {
                Some(t) if t.w == w && t.h == h => {
                    gl.BindTexture(TEXTURE_2D, t.tex);
                    gl.TexSubImage2D(TEXTURE_2D, 0, 0, 0, w as i32, h as i32, BGRA, UNSIGNED_BYTE, bgra.as_ptr() as *const c_void);
                }
                _ => {
                    let mut tex = 0;
                    gl.GenTextures(1, &mut tex);
                    gl.BindTexture(TEXTURE_2D, tex);
                    gl.TexParameteri(TEXTURE_2D, TEXTURE_MIN_FILTER, LINEAR);
                    gl.TexParameteri(TEXTURE_2D, TEXTURE_MAG_FILTER, LINEAR);
                    gl.TexParameteri(TEXTURE_2D, TEXTURE_WRAP_S, CLAMP_TO_EDGE);
                    gl.TexParameteri(TEXTURE_2D, TEXTURE_WRAP_T, CLAMP_TO_EDGE);
                    gl.TexParameteri(TEXTURE_2D, TEXTURE_SWIZZLE_A, ONE as GLint);
                    gl.TexImage2D(TEXTURE_2D, 0, RGBA8, w as i32, h as i32, 0, BGRA, UNSIGNED_BYTE, bgra.as_ptr() as *const c_void);
                    if let Some(old) = self.images.insert(key, ImageTex { tex, w, h }) {
                        gl.DeleteTextures(1, &old.tex);
                    }
                }
            }
            gl.PixelStorei(UNPACK_ALIGNMENT, 1);
        }
    }

    pub fn drop_image(&mut self, key: u64) {
        if let Some(t) = self.images.remove(&key) {
            unsafe { self.gl.DeleteTextures(1, &t.tex) };
        }
    }

    pub fn resize(&mut self, w: u32, h: u32) {
        self.w = w.max(1);
        self.h = h.max(1);
    }

    unsafe fn make_target(gl: &Gl, w: i32, h: i32) -> Option<Target> {
        let mut tex = 0;
        gl.GenTextures(1, &mut tex);
        gl.BindTexture(TEXTURE_2D, tex);
        gl.TexParameteri(TEXTURE_2D, TEXTURE_MIN_FILTER, LINEAR);
        gl.TexParameteri(TEXTURE_2D, TEXTURE_MAG_FILTER, LINEAR);
        gl.TexParameteri(TEXTURE_2D, TEXTURE_WRAP_S, CLAMP_TO_EDGE);
        gl.TexParameteri(TEXTURE_2D, TEXTURE_WRAP_T, CLAMP_TO_EDGE);
        gl.TexImage2D(TEXTURE_2D, 0, RGBA8, w, h, 0, RGBA, UNSIGNED_BYTE, std::ptr::null());
        let mut fbo = 0;
        gl.GenFramebuffers(1, &mut fbo);
        gl.BindFramebuffer(FRAMEBUFFER, fbo);
        gl.FramebufferTexture2D(FRAMEBUFFER, COLOR_ATTACHMENT0, TEXTURE_2D, tex, 0);
        let ok = gl.CheckFramebufferStatus(FRAMEBUFFER) == FRAMEBUFFER_COMPLETE;
        gl.BindFramebuffer(FRAMEBUFFER, 0);
        if !ok {
            gl.DeleteFramebuffers(1, &fbo);
            gl.DeleteTextures(1, &tex);
            return None;
        }
        Some(Target { fbo, tex, w, h })
    }

    unsafe fn drop_target(gl: &Gl, t: &Target) {
        gl.DeleteFramebuffers(1, &t.fbo);
        gl.DeleteTextures(1, &t.tex);
    }

    /// (Re)build the blur chain for the current size. None if the driver refuses.
    unsafe fn ensure_blur(&mut self) -> bool {
        let size = (self.w, self.h);
        if let Some(b) = &self.blur {
            if b.size == size {
                return true;
            }
        }
        if let Some(b) = self.blur.take() {
            Self::drop_target(&self.gl, &b.full);
            for t in &b.levels {
                Self::drop_target(&self.gl, t);
            }
        }
        let (w, h) = (self.w as i32, self.h as i32);
        let Some(full) = Self::make_target(&self.gl, w, h) else { return false };
        let mut levels = Vec::new();
        for k in 1..=4 {
            match Self::make_target(&self.gl, (w >> k).max(1), (h >> k).max(1)) {
                Some(t) => levels.push(t),
                None => {
                    Self::drop_target(&self.gl, &full);
                    for t in &levels {
                        Self::drop_target(&self.gl, t);
                    }
                    return false;
                }
            }
        }
        self.blur = Some(Blur { full, levels, size });
        true
    }

    /// Copy the frame drawn so far and blur it (four halvings, three doublings). The
    /// result lands in level 0 (half size) and is bound to texture unit 3.
    unsafe fn capture_backdrop(&mut self) -> bool {
        if !self.ensure_blur() {
            return false;
        }
        let gl = &self.gl;
        let b = self.blur.as_ref().unwrap();
        let (w, h) = (self.w as i32, self.h as i32);
        gl.Disable(SCISSOR_TEST);
        gl.Disable(BLEND);
        gl.BindFramebuffer(READ_FRAMEBUFFER, 0);
        gl.BindFramebuffer(DRAW_FRAMEBUFFER, b.full.fbo);
        gl.BlitFramebuffer(0, 0, w, h, 0, 0, w, h, COLOR_BUFFER_BIT, NEAREST as GLenum);
        gl.BindVertexArray(self.empty_vao);
        gl.ActiveTexture(TEXTURE0);
        let pass = |prog: &Prog, src: &Target, dst: &Target| {
            gl.BindFramebuffer(FRAMEBUFFER, dst.fbo);
            gl.Viewport(0, 0, dst.w, dst.h);
            gl.UseProgram(prog.id);
            gl.Uniform1i(prog.loc("u_src"), 0);
            gl.Uniform2f(prog.loc("u_half"), 0.5 / src.w as f32, 0.5 / src.h as f32);
            gl.BindTexture(TEXTURE_2D, src.tex);
            gl.DrawArrays(TRIANGLES, 0, 3);
        };
        let l = &b.levels;
        pass(&self.blur_down, &b.full, &l[0]);
        pass(&self.blur_down, &l[0], &l[1]);
        pass(&self.blur_down, &l[1], &l[2]);
        pass(&self.blur_down, &l[2], &l[3]);
        pass(&self.blur_up, &l[3], &l[2]);
        pass(&self.blur_up, &l[2], &l[1]);
        pass(&self.blur_up, &l[1], &l[0]);
        gl.BindFramebuffer(FRAMEBUFFER, 0);
        gl.Viewport(self.shake.0, self.shake.1, w, h);
        gl.ActiveTexture(TEXTURE0 + 3);
        gl.BindTexture(TEXTURE_2D, l[0].tex);
        gl.ActiveTexture(TEXTURE0);
        gl.Enable(BLEND);
        self.blur_passes += 7;
        true
    }

    /// The strip above the world (Yui's title bar): the frame's batches marked for it,
    /// drawn after the world into the top `strip_h` device px of a window `full_h` tall.
    /// (The world itself was drawn into the rest: the renderer's own size.)
    pub fn render_strip(&mut self, f: &FrameData, full_h: u32, strip_h: u32) {
        if strip_h == 0 || f.ui.is_empty() || !f.batches.iter().any(|b| b.strip && b.end > b.start) {
            return;
        }
        unsafe {
            let gl = &self.gl;
            let (w, h) = (self.w as f32, strip_h as f32);
            gl.Viewport(0, full_h as i32 - strip_h as i32, self.w as i32, strip_h as i32);
            gl.Disable(SCISSOR_TEST);
            gl.Enable(BLEND);
            gl.BlendFuncSeparate(SRC_ALPHA, ONE_MINUS_SRC_ALPHA, ONE, ONE_MINUS_SRC_ALPHA);
            gl.UseProgram(self.ui.id);
            gl.Uniform2f(self.ui.loc("u_res"), w, h);
            gl.Uniform1i(self.ui.loc("u_atlas"), 0);
            gl.Uniform1i(self.ui.loc("u_image"), 1);
            gl.Uniform1i(self.ui.loc("u_blur"), 3);
            gl.Uniform1f(self.ui.loc("u_gamma"), f.text_gamma);
            gl.Uniform1f(self.ui.loc("u_sparse"), 0.0);
            gl.Uniform4f(self.ui.loc("u_focus"), 0.0, 0.0, 0.0, 0.0);
            gl.Uniform1f(self.ui.loc("u_focus_k"), 0.0);
            gl.Uniform3f(self.ui.loc("u_pointer"), -1.0e4, -1.0e4, 0.0);
            gl.ActiveTexture(TEXTURE0);
            gl.BindTexture(TEXTURE_2D, self.atlas_tex);
            gl.BindVertexArray(self.ui_buf.vao);
            let stride = 64usize;
            for b in f.batches.iter().filter(|b| b.strip && b.end > b.start) {
                gl.ActiveTexture(TEXTURE0 + 1);
                let tex = self.images.get(&b.image).map(|t| t.tex).unwrap_or(self.white_tex);
                gl.BindTexture(TEXTURE_2D, tex);
                gl.ActiveTexture(TEXTURE0);
                gl.BindBuffer(ARRAY_BUFFER, self.ui_buf.vbo);
                let base = b.start * stride;
                for (i, loc) in [1u32, 2, 3, 4].iter().enumerate() {
                    gl.VertexAttribPointer(*loc, 4, FLOAT, FALSE, stride as i32, (base + i * 16) as *const c_void);
                }
                gl.DrawArraysInstanced(TRIANGLE_STRIP, 0, 4, (b.end - b.start) as i32);
            }
            gl.BindVertexArray(0);
            gl.Viewport(0, 0, self.w as i32, self.h as i32);
        }
    }

    pub fn render(&mut self, f: &FrameData) {
        unsafe {
            let gl = &self.gl;
            let (w, h) = (self.w as f32, self.h as f32);
            self.shake = (f.shake[0].round() as i32, -(f.shake[1].round() as i32));
            gl.Viewport(self.shake.0, self.shake.1, self.w as i32, self.h as i32);
            gl.Disable(DEPTH_TEST);
            gl.Disable(CULL_FACE);
            gl.Disable(SCISSOR_TEST);
            gl.Disable(BLEND);
            gl.ClearColor(f.bg.color[0], f.bg.color[1], f.bg.color[2], 1.0);
            gl.Clear(COLOR_BUFFER_BIT);

            // Background
            gl.UseProgram(self.bg.id);
            gl.Uniform2f(self.bg.loc("u_res"), w, h);
            gl.Uniform3f(self.bg.loc("u_bg"), f.bg.color[0], f.bg.color[1], f.bg.color[2]);
            gl.Uniform3f(self.bg.loc("u_frame_col"), f.bg.frame_color[0], f.bg.frame_color[1], f.bg.frame_color[2]);
            gl.Uniform1f(self.bg.loc("u_frame"), f.bg.frame_px);
            gl.Uniform1f(self.bg.loc("u_grain"), f.bg.grain);
            gl.BindVertexArray(self.empty_vao);
            gl.DrawArrays(TRIANGLES, 0, 3);

            gl.Enable(BLEND);
            gl.BlendFuncSeparate(SRC_ALPHA, ONE_MINUS_SRC_ALPHA, ONE, ONE_MINUS_SRC_ALPHA);

            let scale = f.grass.map(|g| g.scale).unwrap_or(1.0);
            // Stars
            if self.star_buf.count > 0 && f.stars_alpha > 0.001 {
                gl.UseProgram(self.dots.id);
                gl.Uniform2f(self.dots.loc("u_res"), w, h);
                gl.Uniform1f(self.dots.loc("u_scale"), scale);
                gl.Uniform1f(self.dots.loc("u_time"), f.time);
                gl.Uniform1f(self.dots.loc("u_alpha"), f.stars_alpha);
                gl.Uniform3f(self.dots.loc("u_color"), 0.86, 0.86, 0.9);
                gl.Uniform1f(self.dots.loc("u_normalized"), 1.0);
                gl.BindVertexArray(self.star_buf.vao);
                gl.DrawArraysInstanced(TRIANGLE_STRIP, 0, 4, self.star_buf.count as i32);
            }

            // Tree
            if let Some(t) = f.tree {
                if self.tree_buf.count > 0 {
                    gl.ActiveTexture(TEXTURE0 + 2);
                    gl.BindTexture(TEXTURE_2D, self.region_tex);
                    if f.regions.len() >= crate::world::REGIONS {
                        gl.TexSubImage2D(TEXTURE_2D, 0, 0, 0, crate::world::REGIONS as i32, 1, RGBA, UNSIGNED_BYTE, f.regions.as_ptr() as *const c_void);
                    }
                    gl.ActiveTexture(TEXTURE0);
                    gl.UseProgram(self.tree.id);
                    gl.Uniform2f(self.tree.loc("u_res"), w, h);
                    gl.Uniform4f(self.tree.loc("u_cam"), t.offset[0], t.offset[1], t.scale, t.size_scale);
                    gl.Uniform1f(self.tree.loc("u_time"), f.time);
                    gl.Uniform1i(self.tree.loc("u_regions"), 2);
                    gl.Uniform3f(self.tree.loc("u_color"), t.color[0], t.color[1], t.color[2]);
                    gl.Uniform1f(self.tree.loc("u_alpha"), t.alpha);
                    gl.Uniform1f(self.tree.loc("u_motion"), t.motion);
                    gl.Uniform1f(self.tree.loc("u_grow"), t.grow);
                    gl.Uniform4fv(self.tree.loc("u_lobe_a"), 32, t.lobe_a.as_ptr() as *const f32);
                    gl.Uniform4fv(self.tree.loc("u_lobe_b"), 32, t.lobe_b.as_ptr() as *const f32);
                    gl.Uniform4f(self.tree.loc("u_wake"), t.wake[0], t.wake[1], t.wake[2], t.wake[3]);
                    gl.Uniform4f(self.tree.loc("u_fell"), t.fell[0], t.fell[1], t.fell[2], t.fell[3]);
                    gl.Uniform3f(self.tree.loc("u_ripple"), t.ripple[0], t.ripple[1], t.ripple[2]);
                    gl.Uniform2f(self.tree.loc("u_rise"), t.rise[0], t.rise[1]);
                    gl.Uniform4fv(self.tree.loc("u_arch_a"), 8, t.arch_a.as_ptr() as *const f32);
                    gl.Uniform4fv(self.tree.loc("u_arch_b"), 8, t.arch_b.as_ptr() as *const f32);
                    gl.Uniform3f(self.tree.loc("u_snap"), t.snap[0], t.snap[1], t.snap[2]);
                    gl.Uniform4f(self.tree.loc("u_breath"), t.breath[0], t.breath[1], t.breath[2], t.breath[3]);
                    gl.Uniform4fv(self.tree.loc("u_reach"), 2, t.reach.as_ptr() as *const f32);
                    gl.BindVertexArray(self.tree_buf.vao);
                    gl.DrawArraysInstanced(TRIANGLE_STRIP, 0, 4, self.tree_buf.count as i32);
                }
            }

            // Vegetation
            if let Some(g) = f.grass {
                if self.grass_buf.count > 0 {
                    gl.UseProgram(self.grass.id);
                    gl.Uniform2f(self.grass.loc("u_res"), w, h);
                    gl.Uniform1f(self.grass.loc("u_scale"), g.scale);
                    gl.Uniform1f(self.grass.loc("u_ground"), g.ground_px);
                    gl.Uniform1f(self.grass.loc("u_time"), f.time);
                    gl.Uniform1f(self.grass.loc("u_wind"), g.wind);
                    gl.Uniform1f(self.grass.loc("u_motion"), g.motion);
                    gl.Uniform1f(self.grass.loc("u_alpha"), g.alpha);
                    gl.Uniform3f(self.grass.loc("u_color"), g.color[0], g.color[1], g.color[2]);
                    gl.Uniform1fv(self.grass.loc("u_amp"), 16, g.amp.as_ptr());
                    gl.Uniform1fv(self.grass.loc("u_slot_x"), 16, g.slot_x.as_ptr());
                    gl.Uniform1fv(self.grass.loc("u_grow"), 16, g.grow.as_ptr());
                    gl.Uniform1f(self.grass.loc("u_slot_r"), g.slot_r);
                    gl.Uniform3f(self.grass.loc("u_breeze"), g.breeze[0], g.breeze[1], g.breeze[2]);
                    gl.Uniform3f(self.grass.loc("u_wake"), g.wake[0], g.wake[1], g.wake[2]);
                    gl.Uniform3f(self.grass.loc("u_sow"), g.sow[0], g.sow[1], g.sow[2]);
                    gl.BindVertexArray(self.grass_buf.vao);
                    gl.DrawArraysInstanced(TRIANGLE_STRIP, 0, 4, self.grass_buf.count as i32);
                }
            }

            // UI
            self.blur_passes = 0;
            if !f.ui.is_empty() {
                Self::upload(gl, &mut self.ui_buf, f.ui.as_ptr() as *const c_void, f.ui.len() * 64, f.ui.len(), STREAM_DRAW);
                let stride = 64usize;
                let mut need_state = true;
                for b in &f.batches {
                    if b.end <= b.start || b.strip {
                        continue;
                    }
                    if b.backdrop && self.capture_backdrop() {
                        need_state = true;
                    }
                    let gl = &self.gl;
                    if need_state {
                        need_state = false;
                        gl.Enable(BLEND);
                        gl.BlendFuncSeparate(SRC_ALPHA, ONE_MINUS_SRC_ALPHA, ONE, ONE_MINUS_SRC_ALPHA);
                        gl.UseProgram(self.ui.id);
                        gl.Uniform2f(self.ui.loc("u_res"), w, h);
                        gl.Uniform1i(self.ui.loc("u_atlas"), 0);
                        gl.Uniform1i(self.ui.loc("u_image"), 1);
                        gl.Uniform1i(self.ui.loc("u_blur"), 3);
                        gl.Uniform1f(self.ui.loc("u_gamma"), f.text_gamma);
                        gl.Uniform1f(self.ui.loc("u_sparse"), f.ui_sparse);
                        gl.Uniform4f(self.ui.loc("u_focus"), f.ui_focus[0], f.ui_focus[1], f.ui_focus[2], f.ui_focus[3]);
                        gl.Uniform1f(self.ui.loc("u_focus_k"), f.ui_focus_k);
                        gl.Uniform3f(self.ui.loc("u_pointer"), f.ui_pointer[0], f.ui_pointer[1], f.ui_pointer[2]);
                        gl.ActiveTexture(TEXTURE0);
                        gl.BindTexture(TEXTURE_2D, self.atlas_tex);
                        gl.BindVertexArray(self.ui_buf.vao);
                    }
                    gl.ActiveTexture(TEXTURE0 + 1);
                    let tex = self.images.get(&b.image).map(|t| t.tex).unwrap_or(self.white_tex);
                    gl.BindTexture(TEXTURE_2D, tex);
                    gl.ActiveTexture(TEXTURE0);
                    match b.clip {
                        Some(c) => {
                            gl.Enable(SCISSOR_TEST);
                            let x0 = c[0].max(0.0) as i32;
                            let y0 = c[1].max(0.0);
                            let cw = (c[2]).max(0.0) as i32;
                            let ch = (c[3]).max(0.0);
                            gl.Scissor(x0, (h - y0 - ch) as i32, cw, ch as i32);
                        }
                        None => gl.Disable(SCISSOR_TEST),
                    }
                    // Re-point instance attributes at this batch's range.
                    gl.BindBuffer(ARRAY_BUFFER, self.ui_buf.vbo);
                    let base = b.start * stride;
                    for (i, loc) in [1u32, 2, 3, 4].iter().enumerate() {
                        gl.VertexAttribPointer(*loc, 4, FLOAT, FALSE, stride as i32, (base + i * 16) as *const c_void);
                    }
                    gl.DrawArraysInstanced(TRIANGLE_STRIP, 0, 4, (b.end - b.start) as i32);
                }
                self.gl.Disable(SCISSOR_TEST);
            }
            let gl = &self.gl;

            // Effects on top
            if !f.fx.is_empty() {
                Self::upload(gl, &mut self.fx_buf, f.fx.as_ptr() as *const c_void, std::mem::size_of_val(&f.fx[..]), f.fx.len(), STREAM_DRAW);
                gl.UseProgram(self.dots.id);
                gl.Uniform2f(self.dots.loc("u_res"), w, h);
                gl.Uniform1f(self.dots.loc("u_scale"), scale);
                gl.Uniform1f(self.dots.loc("u_time"), f.time);
                gl.Uniform1f(self.dots.loc("u_alpha"), 1.0);
                gl.Uniform3f(self.dots.loc("u_color"), f.fx_color[0], f.fx_color[1], f.fx_color[2]);
                gl.Uniform1f(self.dots.loc("u_normalized"), 0.0);
                gl.BindVertexArray(self.fx_buf.vao);
                gl.DrawArraysInstanced(TRIANGLE_STRIP, 0, 4, self.fx_buf.count as i32);
            }
            gl.BindVertexArray(0);
        }
    }

    /// Read back the window (`full_h` rows: the world and the strip above it) as
    /// tightly packed RGB rows, top row first.
    pub fn read_pixels(&self, full_h: u32) -> Vec<u8> {
        let (w, h) = (self.w as usize, full_h.max(self.h) as usize);
        let mut buf = vec![0u8; w * h * 4];
        unsafe {
            self.gl.PixelStorei(PACK_ALIGNMENT, 1);
            self.gl.ReadPixels(0, 0, w as i32, h as i32, RGBA, UNSIGNED_BYTE, buf.as_mut_ptr() as *mut c_void);
        }
        let mut out = vec![0u8; w * h * 3];
        for y in 0..h {
            let src = (h - 1 - y) * w * 4;
            for x in 0..w {
                out[(y * w + x) * 3..(y * w + x) * 3 + 3].copy_from_slice(&buf[src + x * 4..src + x * 4 + 3]);
            }
        }
        out
    }
}
