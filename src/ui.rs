//! Immediate-mode UI context: input, hit testing with one-frame hover resolution,
//! per-widget spring animations (hover lift, press squash, bouncy release), and the
//! drawing API that turns shapes and text into renderer instances.

#![allow(dead_code)]

use crate::anim::{self, Spring};
use crate::font::{Fonts, SUBPIXEL_STEPS};
use crate::platform::{CursorIcon, Key, Mods};
use crate::render::{shape, Batch, UiInst};
use crate::text::{Layout, PGlyph};
use std::collections::HashMap;
use std::path::PathBuf;

pub type Id = u64;

pub fn id(s: &str) -> Id {
    anim::hash_str(s)
}
pub fn id2(a: Id, b: u64) -> Id {
    anim::hash64(a ^ b.wrapping_mul(0x9E3779B97F4A7C15))
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect { x, y, w, h }
    }
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
    pub fn grow(&self, d: f32) -> Rect {
        Rect::new(self.x - d, self.y - d, self.w + 2.0 * d, self.h + 2.0 * d)
    }
    pub fn grow_xy(&self, dx: f32, dy: f32) -> Rect {
        Rect::new(self.x - dx, self.y - dy, self.w + 2.0 * dx, self.h + 2.0 * dy)
    }
    pub fn cx(&self) -> f32 {
        self.x + self.w * 0.5
    }
    pub fn cy(&self) -> f32 {
        self.y + self.h * 0.5
    }
    pub fn right(&self) -> f32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }
    pub fn union(&self, o: &Rect) -> Rect {
        let x0 = self.x.min(o.x);
        let y0 = self.y.min(o.y);
        let x1 = self.right().max(o.right());
        let y1 = self.bottom().max(o.bottom());
        Rect::new(x0, y0, x1 - x0, y1 - y0)
    }
}

pub type Color = [f32; 4];

pub const fn rgb(r: u8, g: u8, b: u8) -> Color {
    [r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, 1.0]
}

pub fn with_alpha(c: Color, a: f32) -> Color {
    [c[0], c[1], c[2], c[3] * a.clamp(0.0, 1.0)]
}

pub fn mix(a: Color, b: Color, t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t, a[3] + (b[3] - a[3]) * t]
}

/// Yui's monochrome palette. Hierarchy comes from brightness only.
#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub bg: Color,
    pub frame: Color,
    pub ink: Color,
    pub text: Color,
    pub soft: Color,
    pub dim: Color,
    pub faint: Color,
    pub line: Color,
    pub particle: Color,
}

impl Palette {
    /// `contrast` from -1 to 1, 0 the usual. Up, the text and lines pack into solid
    /// bright white. Down, nothing turns grey: the text and lines thin out into sparse
    /// dots instead (see `Ui::sparse`, drawn by the renderer), and gather back wherever
    /// the pointer rests.
    pub fn new(contrast: f32) -> Palette {
        let up = contrast.clamp(0.0, 1.0);
        let bg = rgb(42, 40, 44);
        let f = |col: Color, amt: f32| mix(col, rgb(250, 250, 252), up * amt);
        Palette {
            bg,
            frame: rgb(18, 17, 19),
            ink: f(rgb(232, 232, 238), 0.5),
            text: f(rgb(200, 200, 208), 0.55),
            soft: f(rgb(160, 160, 168), 0.6),
            dim: f(rgb(118, 117, 125), 0.6),
            faint: f(rgb(82, 81, 88), 0.5),
            line: f(rgb(92, 91, 99), 0.5),
            particle: f(rgb(182, 184, 192), 0.6),
        }
    }

    /// How sparse text and lines are drawn for a contrast (0 solid, 1 a scatter of dots).
    pub fn sparse(contrast: f32) -> f32 {
        (-contrast).clamp(0.0, 1.0)
    }
}

#[derive(Clone, Debug, Default)]
pub struct Input {
    pub mouse: (f32, f32),
    pub mouse_in: bool,
    pub down: [bool; 3],
    pub pressed: [bool; 3],
    pub released: [bool; 3],
    pub double: bool,
    pub wheel: (f32, f32),
    pub keys: Vec<(Key, Mods, bool)>,
    pub keys_up: Vec<Key>,
    pub text: Vec<char>,
    pub mods: Mods,
    pub dropped: Vec<PathBuf>,
    pub moved: bool,
}

impl Input {
    pub fn key(&self, k: Key) -> bool {
        self.keys.iter().any(|(kk, m, _)| *kk == k && !m.ctrl && !m.alt)
    }
    pub fn key_mods(&self, k: Key, ctrl: bool, shift: bool) -> bool {
        self.keys.iter().any(|(kk, m, _)| *kk == k && m.ctrl == ctrl && m.shift == shift && !m.alt)
    }
    pub fn take_key(&mut self, k: Key) -> bool {
        if let Some(i) = self.keys.iter().position(|(kk, m, _)| *kk == k && !m.ctrl && !m.alt) {
            self.keys.remove(i);
            true
        } else {
            false
        }
    }
    pub fn take_key_mods(&mut self, k: Key, ctrl: bool, shift: bool) -> bool {
        if let Some(i) = self.keys.iter().position(|(kk, m, _)| *kk == k && m.ctrl == ctrl && m.shift == shift && !m.alt) {
            self.keys.remove(i);
            true
        } else {
            false
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Anim {
    pub hover: Spring,
    pub press: Spring,
    pub born: f64,
    pub seen: u64,
    /// When this widget was last clicked (for the release bloom), or a long time ago.
    pub clicked_at: f64,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Resp {
    pub id: Id,
    pub rect: Rect,
    pub hovered: bool,
    pub pressed: bool,
    pub down: bool,
    pub clicked: bool,
    pub right_clicked: bool,
    pub double_clicked: bool,
    pub hover_t: f32,
    pub press_t: f32,
    /// Seconds since the last click on this widget (large when never clicked).
    pub since_click: f32,
}

impl Resp {
    /// Press feedback for things that should feel springy (send, reactions, toggles,
    /// primary buttons): squash to 0.96 while held, spring back past 1 by a hair on
    /// release. Hover never scales.
    pub fn scale(&self) -> f32 {
        1.0 - 0.04 * self.press_t
    }
    /// Press feedback for icon buttons and rows: a small dip, no overshoot.
    pub fn scale_quiet(&self) -> f32 {
        1.0 - 0.03 * self.press_t.clamp(0.0, 1.0)
    }
    /// Primary buttons lift a pixel while hovered.
    pub fn lift(&self) -> f32 {
        -self.hover_t * (1.0 - self.press_t.clamp(0.0, 1.0))
    }
    /// The soft glow that blooms behind a button when it is released (0..1, fades in 180 ms).
    pub fn bloom(&self) -> f32 {
        let t = self.since_click;
        if !(0.0..0.36).contains(&t) {
            return 0.0;
        }
        (t / 0.06).min(1.0) * (1.0 - (t / 0.36)).powi(2)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TextFx {
    None,
    /// Letters bounce in one by one, rising from below and coming into focus.
    /// For short labels and titles. `t` = seconds since appearance.
    Appear {
        t: f32,
        stagger: f32,
        rise: f32,
    },
    /// Words rise in one at a time, fading up from gray and sharpening from a slight
    /// blur, landing with a small settle (the reveal from the reference videos).
    Words {
        t: f32,
        stagger: f32,
    },
    /// Whole block slides from `dy` with a spring.
    Drop {
        t: f32,
        dy: f32,
    },
    /// Body text arriving: fades in and lifts 4 px. No bounce, it is meant to be read.
    Arrive {
        t: f32,
    },
    /// Letters made out of a swarm of vibrating dust: each comes in from a scatter,
    /// shivering, and freezes into place. `t` = seconds since it began.
    Swarm {
        t: f32,
    },
}

pub struct Ui {
    pub fonts: Fonts,
    pub inst: Vec<UiInst>,
    pub batches: Vec<Batch>,
    cur_image: u64,
    cur_clip: Option<[f32; 4]>,
    cur_strip: bool,
    clip_stack: Vec<Option<[f32; 4]>>,
    pub scale: f32,
    pub w: f32,
    pub h: f32,
    pub time: f64,
    pub dt: f32,
    pub frame: u64,
    pub input: Input,
    hits: Vec<(Id, Rect, CursorIcon)>,
    prev_hits: Vec<(Id, Rect, CursorIcon)>,
    pub hot: Option<Id>,
    /// Where the hovered thing is (logical px), for the dots that gather onto it.
    pub hot_rect: Option<Rect>,
    hot_cursor: CursorIcon,
    pub active: Option<Id>,
    press_pos: (f32, f32),
    pub focus: Option<Id>,
    anims: HashMap<Id, Anim>,
    pub motion: f32,
    pub pal: Palette,
    pub atlas_size: f32,
    pub text_scale: f32,
    /// While the text size is changing, letters tremble a little as they resize.
    pub text_jitter: f32,
    /// Letters drawn as stipple (0 solid, 1 almost gone): a fixed scatter of dots
    /// through each glyph, for text that floats in the world rather than on a page.
    pub text_stipple: f32,
    pub wants_frame: bool,
    pub pictos: Vec<Vec<(f32, f32, f32)>>,
    /// A place's own emoji, ready to draw as pictograms 128 and up: (texture key, the
    /// colour of its aura, width over height). Set by the app for the place in view.
    pub sprites: Vec<(u64, [f32; 3], f32)>,
    last_click: (f64, (f32, f32)),
    pub drag_delta: (f32, f32),
    pub mouse_prev: (f32, f32),
}

impl Ui {
    pub fn new(atlas_size: f32) -> Ui {
        Ui {
            fonts: Fonts::new(),
            inst: Vec::with_capacity(8192),
            batches: Vec::new(),
            cur_image: 0,
            cur_clip: None,
            cur_strip: false,
            clip_stack: Vec::new(),
            scale: 1.0,
            w: 1.0,
            h: 1.0,
            time: 0.0,
            dt: 0.016,
            frame: 0,
            input: Input::default(),
            hits: Vec::new(),
            prev_hits: Vec::new(),
            hot: None,
            hot_rect: None,
            hot_cursor: CursorIcon::Arrow,
            active: None,
            press_pos: (0.0, 0.0),
            focus: None,
            anims: HashMap::new(),
            motion: 1.0,
            pal: Palette::new(0.0),
            atlas_size,
            text_scale: 1.0,
            text_jitter: 0.0,
            text_stipple: 0.0,
            wants_frame: false,
            pictos: crate::ui::pictograms(),
            sprites: Vec::new(),
            last_click: (-10.0, (0.0, 0.0)),
            drag_delta: (0.0, 0.0),
            mouse_prev: (0.0, 0.0),
        }
    }

    pub fn begin(&mut self, dt: f32, w: f32, h: f32, scale: f32) {
        self.dt = dt;
        self.time += dt as f64;
        self.frame += 1;
        self.w = w;
        self.h = h;
        self.scale = scale;
        self.inst.clear();
        self.batches.clear();
        self.cur_strip = false;
        self.batches.push(Batch { start: 0, end: 0, image: 0, clip: None, backdrop: false, strip: false });
        self.cur_image = 0;
        self.cur_clip = None;
        self.clip_stack.clear();
        self.hits.clear();
        self.wants_frame = false;
        self.resolve_hot();
        if self.input.pressed[0] {
            let now = self.time;
            let (t, p) = self.last_click;
            let m = self.input.mouse;
            self.input.double = now - t < 0.4 && (p.0 - m.0).abs() < 5.0 && (p.1 - m.1).abs() < 5.0;
            self.last_click = (if self.input.double { -10.0 } else { now }, m);
            self.press_pos = m;
        }
        if self.input.down[0] {
            self.drag_delta = (self.input.mouse.0 - self.press_pos.0, self.input.mouse.1 - self.press_pos.1);
        }
    }

    /// Hover target under the pointer, from the previous frame's hit areas.
    fn resolve_hot(&mut self) {
        let (mx, my) = self.input.mouse;
        let mut hot = None;
        let mut hot_rect = None;
        let mut cursor = CursorIcon::Arrow;
        if self.input.mouse_in {
            for (id, r, c) in self.prev_hits.iter().rev() {
                if r.contains(mx, my) {
                    hot = Some(*id);
                    hot_rect = Some(*r);
                    cursor = *c;
                    break;
                }
            }
        }
        if hot != self.hot {
            self.wants_frame = true;
        }
        self.hot = hot;
        self.hot_rect = hot_rect;
        self.hot_cursor = cursor;
    }

    /// Finish the frame: keep this frame's hit areas and clear per-frame input.
    pub fn end(&mut self) -> CursorIcon {
        std::mem::swap(&mut self.hits, &mut self.prev_hits);
        self.resolve_hot();
        let cursor = self.hot_cursor;
        if self.input.released[0] {
            self.active = None;
        }
        let input = &mut self.input;
        input.pressed = [false; 3];
        input.released = [false; 3];
        input.double = false;
        input.wheel = (0.0, 0.0);
        input.keys.clear();
        input.keys_up.clear();
        input.text.clear();
        input.dropped.clear();
        input.moved = false;
        self.mouse_prev = self.input.mouse;
        if self.frame % 600 == 0 {
            let f = self.frame;
            self.anims.retain(|_, a| f - a.seen < 1200);
        }
        if let Some(b) = self.batches.last_mut() {
            b.end = self.inst.len();
        }
        cursor
    }

    pub fn finish_batches(&mut self) {
        if let Some(b) = self.batches.last_mut() {
            b.end = self.inst.len();
        }
    }

    // ------------------------------------------------------------------ interaction

    pub fn anim(&mut self, id: Id) -> &mut Anim {
        let t = self.time;
        let f = self.frame;
        let a = self.anims.entry(id).or_insert(Anim { hover: Spring::new(0.0, anim::HOVER), press: Spring::new(0.0, anim::RELEASE), born: t, seen: f, clicked_at: -100.0 });
        a.seen = f;
        a
    }

    /// Seconds since this id was first seen (for entrance animations).
    pub fn age(&mut self, id: Id) -> f32 {
        let t = self.time;
        let a = self.anim(id);
        (t - a.born) as f32
    }

    pub fn reset_age(&mut self, id: Id) {
        let t = self.time;
        self.anim(id).born = t;
    }

    /// Register an interactive rect and get its response.
    pub fn interact(&mut self, id: Id, r: Rect, cursor: CursorIcon) -> Resp {
        self.hits.push((id, r, cursor));
        let hovered = self.hot == Some(id);
        let mut pressed = false;
        if hovered && self.input.pressed[0] && self.active.is_none() {
            self.active = Some(id);
            pressed = true;
        }
        let down = self.active == Some(id) && self.input.down[0];
        let clicked = self.active == Some(id) && self.input.released[0] && hovered;
        let right_clicked = hovered && self.input.pressed[1];
        let double_clicked = hovered && self.input.double;
        let dt = self.dt;
        let motion = self.motion;
        let now = self.time;
        let a = self.anim(id);
        a.hover.set(if hovered { 1.0 } else { 0.0 });
        // Press in fast and flat; let go with a spring that overshoots by a hair.
        let held = down && hovered;
        a.press.set(if held { 1.0 } else { 0.0 });
        (a.press.omega, a.press.zeta) = if held { anim::PRESS_IN } else { anim::RELEASE };
        if clicked {
            a.clicked_at = now;
        }
        a.hover.update(dt);
        a.press.update(dt);
        let (mut ht, mut pt) = (a.hover.pos, a.press.pos);
        let since_click = (now - a.clicked_at) as f32;
        let moving = !a.hover.settled() || !a.press.settled() || since_click < 0.4;
        if motion <= 0.01 {
            ht = if hovered { 1.0 } else { 0.0 };
            pt = if down { 1.0 } else { 0.0 };
        }
        if moving {
            self.wants_frame = true;
        }
        let since_click = if motion <= 0.01 { 100.0 } else { since_click };
        Resp { id, rect: r, hovered, pressed, down, clicked, right_clicked, double_clicked, hover_t: ht, press_t: pt, since_click }
    }

    /// A rect that swallows the pointer (modal backdrops, panels).
    pub fn block(&mut self, r: Rect) -> Resp {
        self.interact(id("__block") ^ self.hits.len() as u64, r, CursorIcon::Arrow)
    }

    pub fn mouse(&self) -> (f32, f32) {
        self.input.mouse
    }

    pub fn hovering(&self, r: Rect) -> bool {
        self.input.mouse_in && r.contains(self.input.mouse.0, self.input.mouse.1)
    }

    // ------------------------------------------------------------------ batching

    fn ensure_batch(&mut self, image: u64) {
        if image != self.cur_image {
            self.cur_image = image;
            self.new_batch();
        }
    }

    fn new_batch(&mut self) {
        let n = self.inst.len();
        if let Some(b) = self.batches.last_mut() {
            b.end = n;
            if b.start == n {
                b.image = self.cur_image;
                b.clip = self.cur_clip;
                b.strip = self.cur_strip;
                return;
            }
        }
        self.batches.push(Batch { start: n, end: n, image: self.cur_image, clip: self.cur_clip, backdrop: false, strip: self.cur_strip });
    }

    /// Everything drawn after this point can show a blurred copy of everything drawn
    /// before it (see `glass`). Each call costs one small blur on the GPU, so floating
    /// layers call it once, and only while they are visible.
    pub fn backdrop(&mut self) {
        let n = self.inst.len();
        if let Some(b) = self.batches.last_mut() {
            b.end = n;
            if b.start == n {
                b.image = self.cur_image;
                b.clip = self.cur_clip;
                b.backdrop = true;
                b.strip = self.cur_strip;
                return;
            }
        }
        self.batches.push(Batch { start: n, end: n, image: self.cur_image, clip: self.cur_clip, backdrop: true, strip: self.cur_strip });
    }

    /// What is drawn from here on goes into the strip above the world (the title bar),
    /// in its own coordinates (0 at the strip's top), until this is turned off again.
    pub fn set_strip(&mut self, on: bool) {
        self.cur_strip = on;
        self.new_batch();
    }

    pub fn push_clip(&mut self, r: Rect) {
        self.clip_stack.push(self.cur_clip);
        let s = self.scale;
        let mut c = [r.x * s, r.y * s, r.w * s, r.h * s];
        if let Some(p) = self.cur_clip {
            let x0 = c[0].max(p[0]);
            let y0 = c[1].max(p[1]);
            let x1 = (c[0] + c[2]).min(p[0] + p[2]);
            let y1 = (c[1] + c[3]).min(p[1] + p[3]);
            c = [x0, y0, (x1 - x0).max(0.0), (y1 - y0).max(0.0)];
        }
        self.cur_clip = Some(c);
        self.new_batch();
    }

    pub fn pop_clip(&mut self) {
        self.cur_clip = self.clip_stack.pop().unwrap_or(None);
        self.new_batch();
    }

    #[inline]
    fn push(&mut self, i: UiInst) {
        self.inst.push(i);
    }

    // ------------------------------------------------------------------ shapes

    pub fn rect(&mut self, r: Rect, color: Color, radius: f32) {
        if color[3] <= 0.002 {
            return;
        }
        self.ensure_batch(0);
        let s = self.scale;
        self.push(UiInst { rect: [r.x * s, r.y * s, r.w * s, r.h * s], p: [radius * s, 0.0, 0.0, 0.0], e: [shape::RRECT, 0.0, 0.0, 0.0], color });
    }

    /// Frosted glass over whatever was drawn before the last `backdrop()`: blurred,
    /// pulled toward `tint` by `tint_amt`, lifted by `lift`, with a lit hairline rim.
    /// `alpha` fades the whole material (the blur itself never animates).
    pub fn glass(&mut self, r: Rect, radius: f32, tint: Color, tint_amt: f32, lift: f32, alpha: f32) {
        if alpha <= 0.002 || r.w <= 0.0 || r.h <= 0.0 {
            return;
        }
        self.ensure_batch(0);
        let s = self.scale;
        let refract = 2.5 * s;
        let rim = 1.0 * s;
        let rim_light = 0.07;
        self.push(UiInst { rect: [r.x * s, r.y * s, r.w * s, r.h * s], p: [radius * s, refract, rim, rim_light], e: [shape::GLASS, tint_amt, lift, 0.0], color: [tint[0], tint[1], tint[2], alpha] });
    }

    pub fn rect_stroke(&mut self, r: Rect, color: Color, radius: f32, width: f32) {
        if color[3] <= 0.002 {
            return;
        }
        self.ensure_batch(0);
        let s = self.scale;
        self.push(UiInst { rect: [r.x * s, r.y * s, r.w * s, r.h * s], p: [radius * s, (width * s).max(0.75), 0.0, 0.0], e: [shape::RRECT_STROKE, 0.0, 0.0, 0.0], color });
    }

    pub fn circle(&mut self, cx: f32, cy: f32, r: f32, color: Color) {
        if color[3] <= 0.002 {
            return;
        }
        self.ensure_batch(0);
        let s = self.scale;
        self.push(UiInst { rect: [(cx - r) * s, (cy - r) * s, 2.0 * r * s, 2.0 * r * s], p: [0.0; 4], e: [shape::CIRCLE, 0.0, 0.0, 0.0], color });
    }

    pub fn ring(&mut self, cx: f32, cy: f32, r: f32, width: f32, color: Color) {
        if color[3] <= 0.002 {
            return;
        }
        self.ensure_batch(0);
        let s = self.scale;
        self.push(UiInst { rect: [(cx - r) * s, (cy - r) * s, 2.0 * r * s, 2.0 * r * s], p: [0.0, (width * s).max(0.75), 0.0, 0.0], e: [shape::RING, 0.0, 0.0, 0.0], color });
    }

    pub fn glow(&mut self, cx: f32, cy: f32, r: f32, color: Color) {
        if color[3] <= 0.002 {
            return;
        }
        self.ensure_batch(0);
        let s = self.scale;
        self.push(UiInst { rect: [(cx - r) * s, (cy - r) * s, 2.0 * r * s, 2.0 * r * s], p: [0.0; 4], e: [shape::GLOW, 0.0, 0.0, 0.0], color });
    }

    pub fn line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, width: f32, color: Color) {
        if color[3] <= 0.002 {
            return;
        }
        self.ensure_batch(0);
        let s = self.scale;
        let wpx = (width * s).max(0.7);
        // Thin lines fade instead of thinning so they stay crisp.
        let mut c = color;
        if width * s < 0.7 {
            c[3] *= width * s / 0.7;
        }
        let (ax, ay, bx, by) = (x0 * s, y0 * s, x1 * s, y1 * s);
        let pad = wpx * 0.5 + 1.0;
        let rx = ax.min(bx) - pad;
        let ry = ay.min(by) - pad;
        let rw = (ax - bx).abs() + 2.0 * pad;
        let rh = (ay - by).abs() + 2.0 * pad;
        self.push(UiInst { rect: [rx, ry, rw, rh], p: [ax, ay, bx, by], e: [shape::SEGMENT, wpx, 0.0, 0.0], color: c });
    }

    pub fn dotted(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, dot: f32, spacing: f32, color: Color) {
        if color[3] <= 0.002 {
            return;
        }
        self.ensure_batch(0);
        let s = self.scale;
        let (ax, ay, bx, by) = (x0 * s, y0 * s, x1 * s, y1 * s);
        let pad = dot * s + 1.0;
        let rx = ax.min(bx) - pad;
        let ry = ay.min(by) - pad;
        self.push(UiInst { rect: [rx, ry, (ax - bx).abs() + 2.0 * pad, (ay - by).abs() + 2.0 * pad], p: [ax, ay, bx, by], e: [shape::DOTTED, (dot * s).max(1.0), spacing * s, 0.0], color });
    }

    /// Arc around (cx, cy). Angles in radians, screen space (y down), a0 < a1.
    pub fn arc(&mut self, cx: f32, cy: f32, r: f32, width: f32, a0: f32, a1: f32, color: Color) {
        if color[3] <= 0.002 {
            return;
        }
        self.ensure_batch(0);
        let s = self.scale;
        let ext = r + width;
        self.push(UiInst { rect: [(cx - ext) * s, (cy - ext) * s, 2.0 * ext * s, 2.0 * ext * s], p: [r * s, (width * s).max(0.75), a0, a1], e: [shape::ARC, 0.0, 0.0, 0.0], color });
    }

    pub fn tri(&mut self, a: (f32, f32), b: (f32, f32), c: (f32, f32), color: Color) {
        if color[3] <= 0.002 {
            return;
        }
        self.ensure_batch(0);
        let s = self.scale;
        let xs = [a.0 * s, b.0 * s, c.0 * s];
        let ys = [a.1 * s, b.1 * s, c.1 * s];
        let x0 = xs.iter().cloned().fold(f32::MAX, f32::min);
        let x1 = xs.iter().cloned().fold(f32::MIN, f32::max);
        let y0 = ys.iter().cloned().fold(f32::MAX, f32::min);
        let y1 = ys.iter().cloned().fold(f32::MIN, f32::max);
        self.push(UiInst { rect: [x0, y0, x1 - x0, y1 - y0], p: [xs[0], ys[0], xs[1], ys[1]], e: [shape::TRIANGLE, xs[2], ys[2], 0.0], color });
    }

    pub fn vgrad(&mut self, r: Rect, a_top: f32, a_bottom: f32, color: Color) {
        self.ensure_batch(0);
        let s = self.scale;
        self.push(UiInst { rect: [r.x * s, r.y * s, r.w * s, r.h * s], p: [a_top, a_bottom, 0.0, 0.0], e: [shape::VGRAD, 0.0, 0.0, 0.0], color });
    }

    /// Draw a texture. `mode`: 0 = color, 1 = grayscale, 2 = red channel as alpha mask.
    pub fn image(&mut self, key: u64, r: Rect, uv: [f32; 4], mode: u8, color: Color) {
        self.ensure_batch(key);
        let s = self.scale;
        self.push(UiInst { rect: [r.x * s, r.y * s, r.w * s, r.h * s], p: uv, e: [shape::IMAGE, mode as f32, 0.0, 0.0], color });
        self.ensure_batch(0);
    }

    /// A texture with rounded corners (`radius` in logical px).
    pub fn image_rounded(&mut self, key: u64, r: Rect, uv: [f32; 4], mode: u8, color: Color, radius: f32) {
        self.ensure_batch(key);
        let s = self.scale;
        self.push(UiInst { rect: [r.x * s, r.y * s, r.w * s, r.h * s], p: uv, e: [shape::IMAGE, mode as f32, radius * s, 0.0], color });
        self.ensure_batch(0);
    }

    /// A picture inside the moss orb: an organic round shape grown `grow` of the way
    /// (0..1) with a slow wobble at phase `ph`, the picture in hard monochrome dither.
    /// The edge is the same as `moss_edge` (the fringe is drawn along it).
    pub fn image_moss(&mut self, key: u64, r: Rect, grow: f32, ph: f32, color: Color) {
        self.ensure_batch(key);
        let s = self.scale;
        self.push(UiInst { rect: [r.x * s, r.y * s, r.w * s, r.h * s], p: [0.0, 0.0, 1.0, 1.0], e: [shape::IMAGE, 3.0, grow, ph], color });
        self.ensure_batch(0);
    }

    /// A stippled preview at exact physical pixels, shown only inside a circle of
    /// `radius` (logical px) around (fx, fy) of its rect (0..1 each): it unfurls.
    pub fn image_reveal(&mut self, key: u64, x: f32, y: f32, wpx: f32, hpx: f32, fx: f32, fy: f32, radius: f32, color: Color) {
        self.ensure_batch(key);
        let s = self.scale;
        let code = 1.0 + (fx.clamp(0.0, 1.0) * 255.0).round() * 256.0 + (fy.clamp(0.0, 1.0) * 255.0).round();
        self.push(UiInst { rect: [(x * s).round(), (y * s).round(), wpx, hpx], p: [0.0, 0.0, 1.0, 1.0], e: [shape::IMAGE, 4.0, radius * s, code], color });
        self.ensure_batch(0);
    }

    /// A picture opening out of its bud in its own colours (prismatic infusion): out
    /// from (fx, fy) of its rect (0..1 each) the colour spreads like a drop of ink,
    /// its front `radius` (logical px) a scatter of bright specks, and just ahead of it
    /// the grey dust of the bud (the picture dithered in `color`) is pushed outward.
    pub fn image_prism(&mut self, key: u64, x: f32, y: f32, wpx: f32, hpx: f32, fx: f32, fy: f32, radius: f32, color: Color) {
        self.ensure_batch(key);
        let s = self.scale;
        let code = 1.0 + (fx.clamp(0.0, 1.0) * 255.0).round() * 256.0 + (fy.clamp(0.0, 1.0) * 255.0).round();
        self.push(UiInst { rect: [(x * s).round(), (y * s).round(), wpx, hpx], p: [0.0, 0.0, 1.0, 1.0], e: [shape::IMAGE, 5.0, radius * s, code], color });
        self.ensure_batch(0);
    }

    /// A shared screen in full colour in a plain rectangle. `hover` (0..1): the colour
    /// gives a little and a faint grid of dots shows over it. `radius`: its corners.
    /// A shared screen through the prismatic dither: `clear` 0 (a grainy grid of
    /// coloured dots sinking into the dark) to 1 (the picture, sharp); `edge`: how far
    /// (logical px) its border dissolves into the moss round it.
    pub fn image_share(&mut self, key: u64, r: Rect, clear: f32, edge: f32, alpha: f32) {
        self.ensure_batch(key);
        let s = self.scale;
        let pal = self.pal;
        self.push(UiInst {
            rect: [r.x * s, r.y * s, r.w * s, r.h * s],
            p: [0.0, 0.0, 1.0, 1.0],
            e: [shape::IMAGE, 6.0, clear.clamp(0.0, 1.0), edge * s],
            color: [pal.particle[0], pal.particle[1], pal.particle[2], alpha],
        });
        self.ensure_batch(0);
    }

    /// Image placed at exact physical pixels (crisp dithered previews).
    pub fn image_px(&mut self, key: u64, x: f32, y: f32, wpx: f32, hpx: f32, mode: u8, color: Color) {
        self.ensure_batch(key);
        let s = self.scale;
        self.push(UiInst { rect: [(x * s).round(), (y * s).round(), wpx, hpx], p: [0.0, 0.0, 1.0, 1.0], e: [shape::IMAGE, mode as f32, 0.0, 0.0], color });
        self.ensure_batch(0);
    }

    // ------------------------------------------------------------------ text

    /// Draw a laid-out block at (x, y) (top-left). Returns the drawn rect.
    pub fn text(&mut self, l: &Layout, x: f32, y: f32, alpha: f32, fx: TextFx) -> Rect {
        self.text_ex(l, x, y, alpha, fx, |_| None)
    }

    /// Draw text with a per-glyph override: return Some((dx, dy, scale, alpha_mul)).
    pub fn text_ex(&mut self, l: &Layout, x: f32, y: f32, alpha: f32, fx: TextFx, per: impl Fn(&PGlyph) -> Option<(f32, f32, f32, f32)>) -> Rect {
        if alpha <= 0.002 {
            return Rect::new(x, y, l.w, l.h);
        }
        self.ensure_batch(0);
        let s = self.scale;
        let motion = self.motion;
        let still = motion <= 0.01;
        let (block_dy, block_alpha) = match fx {
            TextFx::Drop { t, dy } if !still => {
                let k = anim::spring_step(t, 18.0, 0.55);
                if t < 0.9 {
                    self.wants_frame = true;
                }
                ((1.0 - k) * dy * motion, (t * 7.0).clamp(0.0, 1.0))
            }
            TextFx::Arrive { t } if !still => {
                // 180 ms, ease out: opacity up, a 4 px lift. Nothing else moves.
                let e = anim::ease_out_cubic(t / 0.18);
                if t < 0.2 {
                    self.wants_frame = true;
                }
                (4.0 * (1.0 - e) * motion, e)
            }
            TextFx::Arrive { .. } | TextFx::Drop { .. } => (0.0, 1.0),
            _ => (0.0, 1.0),
        };
        let mut need_frame = false;
        // Word numbering for the word reveal: a new word starts after any skipped
        // character (spaces are not glyphs) or a line change.
        let mut word = 0usize;
        let mut prev: Option<(u32, f32)> = None;
        for gi in 0..l.glyphs.len() {
            let g = l.glyphs[gi];
            if let Some((pi, py)) = prev {
                if g.idx as u32 > pi + 1 || (g.y - py).abs() > 0.5 {
                    word += 1;
                }
            }
            prev = Some((g.idx as u32, g.y));
            let (mut dx, mut dy, mut sc, mut am) = (0.0f32, block_dy, 1.0f32, block_alpha);
            if self.text_jitter > 0.01 {
                let (tt, p) = (self.time as f32, g.idx as f32);
                dx += self.text_jitter * (tt * 41.0 + p * 1.7).sin();
                dy += self.text_jitter * (tt * 37.0 + p * 2.3).cos();
            }
            let mut blur = 0.0f32;
            match fx {
                TextFx::Appear { t, stagger, rise } if !still => {
                    let ti = t - g.idx as f32 * stagger;
                    let k = anim::spring_step(ti, 19.0, 0.5);
                    dy += (1.0 - k) * rise * motion;
                    sc = 0.72 + 0.28 * k;
                    am *= anim::smoothstep(0.0, 0.1, ti);
                    blur = 1.8 * (1.0 - anim::smoothstep(0.0, 0.16, ti));
                    if ti < 0.8 {
                        need_frame = true;
                    }
                }
                TextFx::Swarm { t } if !still => {
                    let h1 = anim::hash01(g.idx as u64 ^ 0x5a3);
                    let h2 = anim::hash01(g.idx as u64 ^ 0x9e1);
                    let ti = t - h1 * 0.18;
                    let k = anim::ease_out_cubic((ti / 0.32).clamp(0.0, 1.0));
                    let a2 = h2 * std::f32::consts::TAU;
                    let far = (1.0 - k) * 26.0 * motion;
                    let shiver = (1.0 - k) * 2.2 * motion;
                    let tt = self.time as f32;
                    dx += a2.cos() * far + (tt * 53.0 + h1 * 40.0).sin() * shiver;
                    dy += a2.sin() * far * 0.6 + (tt * 47.0 + h2 * 40.0).cos() * shiver;
                    sc = 0.6 + 0.4 * k;
                    am *= anim::smoothstep(0.0, 0.12, ti);
                    blur = 2.2 * (1.0 - k);
                    if ti < 0.5 {
                        need_frame = true;
                    }
                }
                TextFx::Words { t, stagger } if !still => {
                    let ti = t - word as f32 * stagger;
                    let k = anim::spring_step(ti, 15.0, 0.62);
                    dy += (1.0 - k) * g.size * 0.42 * motion;
                    sc = 0.965 + 0.035 * k;
                    // Fades in quickly to gray, then warms up to full over a third of a second.
                    am *= anim::smoothstep(0.0, 0.08, ti) * (0.38 + 0.62 * anim::smoothstep(0.0, 0.34, ti));
                    blur = 2.4 * (1.0 - anim::smoothstep(0.0, 0.2, ti));
                    if ti < 0.9 {
                        need_frame = true;
                    }
                }
                _ => {}
            }
            if let Some((ox, oy, os, oa)) = per(&g) {
                dx += ox;
                dy += oy;
                sc *= os;
                am *= oa;
            }
            let a = alpha * am * g.color[3];
            if a <= 0.002 {
                continue;
            }
            let color = [g.color[0], g.color[1], g.color[2], a];
            if g.pict != 0 {
                let size = g.size * sc;
                self.pictogram(g.pict, x + g.x + dx + g.adv * 0.5, y + g.y + dy - g.size * 0.36, size * 0.95, color);
                continue;
            }
            let animated = dx.abs() > 0.01 || dy.abs() > 0.01 || (sc - 1.0).abs() > 0.001;
            let px = (x + g.x + dx) * s;
            let py = (y + g.y + dy) * s;
            let (xi, sub, yi) = if animated {
                (px.floor(), ((px - px.floor()) * SUBPIXEL_STEPS).round() as u8 % SUBPIXEL_STEPS as u8, py)
            } else {
                let fl = px.floor();
                let mut sub = ((px - fl) * SUBPIXEL_STEPS).round() as u8;
                let mut xi = fl;
                if sub as f32 >= SUBPIXEL_STEPS {
                    sub = 0;
                    xi += 1.0;
                }
                (xi, sub, py.round())
            };
            let Some(slot) = self.fonts.glyph(g.font, g.gid, g.size * s, sub) else { continue };
            let a_sz = self.atlas_size;
            let mut q = [xi + slot.left as f32, yi + slot.top as f32, slot.w as f32, slot.h as f32];
            if (sc - 1.0).abs() > 0.001 {
                let cx = px + g.adv * s * 0.5;
                let cy = py - g.size * s * 0.35;
                q = [cx + (q[0] - cx) * sc, cy + (q[1] - cy) * sc, q[2] * sc, q[3] * sc];
            }
            let uv = [slot.x as f32 / a_sz, slot.y as f32 / a_sz, (slot.x + slot.w) as f32 / a_sz, (slot.y + slot.h) as f32 / a_sz];
            // A focus pull: the glyph is sampled with a small blur while it settles.
            let blur = if blur > 0.05 { blur * s } else { 0.0 };
            // small letters keep their shape: the stipple and the low contrast scatter
            // both thin out below about 14 px (the shader reads the size from e.w)
            let stip = self.text_stipple * anim::smoothstep(9.0, 15.0, g.size * s);
            self.inst.push(UiInst { rect: q, p: uv, e: [shape::GLYPH, blur, stip, g.size * s], color });
        }
        if need_frame {
            self.wants_frame = true;
        }
        Rect::new(x, y, l.w, l.h)
    }

    /// A label scaled as one piece around (ox, oy). The glyph quads scale; the text is
    /// not re-rasterized at a new size, so a press animation costs nothing extra.
    #[allow(clippy::too_many_arguments)]
    pub fn label_scaled(&mut self, text: &str, x: f32, y: f32, style: crate::text::Style, fx: TextFx, sc: f32, ox: f32, oy: f32) -> Rect {
        let l = crate::text::layout_plain(&mut self.fonts, text, style, f32::INFINITY, 0.0);
        if (sc - 1.0).abs() < 0.0005 {
            return self.text(&l, x, y, 1.0, fx);
        }
        self.text_ex(&l, x, y, 1.0, fx, |g| {
            let gx = x + g.x + g.adv * 0.5;
            let gy = y + g.y - g.size * 0.35;
            Some(((gx - ox) * (sc - 1.0), (gy - oy) * (sc - 1.0), sc, 1.0))
        })
    }

    /// Lay out and draw a single-style string. Returns its rect.
    pub fn label(&mut self, text: &str, x: f32, y: f32, style: crate::text::Style, fx: TextFx) -> Rect {
        let l = crate::text::layout_plain(&mut self.fonts, text, style, f32::INFINITY, 0.0);
        self.text(&l, x, y, 1.0, fx)
    }

    pub fn measure(&mut self, text: &str, style: crate::text::Style) -> f32 {
        crate::text::measure(&mut self.fonts, style, text)
    }

    /// Where the ink of a line of text falls, as dots (logical px, how much ink), for
    /// a label drawn with `label(text, x, y, style, ..)`: what its letters break into
    /// when they come apart. `step` is the spacing in physical px.
    pub fn text_dots(&mut self, text: &str, x: f32, y: f32, style: crate::text::Style, step: f32) -> Vec<(f32, f32, f32)> {
        let l = crate::text::layout_plain(&mut self.fonts, text, style, f32::INFINITY, 0.0);
        self.layout_dots(&l, x, y, step)
    }

    /// The same for text already laid out (several lines, several styles), drawn at
    /// (x, y).
    pub fn layout_dots(&mut self, l: &crate::text::Layout, x: f32, y: f32, step: f32) -> Vec<(f32, f32, f32)> {
        self.glyph_dots(l, x, y, step).into_iter().map(|d| (d.1, d.2, d.3)).collect()
    }

    /// The same, each dot with the index of the character it belongs to (letters
    /// that come and go one by one).
    pub fn glyph_dots(&mut self, l: &crate::text::Layout, x: f32, y: f32, step: f32) -> Vec<(u32, f32, f32, f32)> {
        let s = self.scale;
        let step = step.max(1.0);
        let mut out = Vec::new();
        for g in &l.glyphs {
            if g.pict != 0 {
                // a pictogram: a small round cluster where it stood
                let (cx, cy) = (x + g.x + g.adv * 0.5, y + g.y - g.size * 0.36);
                for k in 0..12 {
                    let a = k as f32 * 2.399;
                    let r = (k as f32 / 12.0).sqrt() * g.size * 0.36;
                    out.push((g.idx, cx + a.cos() * r, cy + a.sin() * r, 0.8));
                }
                continue;
            }
            let xi = ((x + g.x) * s).floor();
            let yi = ((y + g.y) * s).round();
            let Some(slot) = self.fonts.glyph(g.font, g.gid, g.size * s, 0) else { continue };
            let side = self.fonts.atlas.size;
            let mut j = 0.0f32;
            while j < slot.h as f32 {
                let mut i = 0.0f32;
                while i < slot.w as f32 {
                    let (ax, ay) = (slot.x + i as u32, slot.y + j as u32);
                    let c = self.fonts.atlas.data.get((ay * side + ax) as usize).copied().unwrap_or(0) as f32 / 255.0;
                    if c > 0.38 {
                        out.push((g.idx, (xi + slot.left as f32 + i + 0.5) / s, (yi + slot.top as f32 + j + 0.5) / s, c));
                    }
                    i += step;
                }
                j += step;
            }
        }
        out
    }

    // ------------------------------------------------------------------ pictograms

    /// Stippled pictogram (heart, star, smile...) made of tiny dots.
    /// A reaction as an abstract sigil of a few dots (not a picture): a plus one is a
    /// bright vertical dash, a heart a soft glowing knot, a star four short rays, a
    /// smile a little upward arc, a flame dots rising and flickering, a sparkle three
    /// bright points, eyes two dots, laughter a small wave. `t` keeps them alive.
    pub fn sigil(&mut self, kind: u8, cx: f32, cy: f32, size: f32, color: Color, t: f32) {
        let s = size / 13.0;
        let a = color[3];
        let dot = |ui: &mut Ui, x: f32, y: f32, r: f32, k: f32| ui.circle(cx + x * s, cy + y * s, (r * s).max(0.45), with_alpha(color, a * k));
        match kind {
            1 => {
                // a soft glowing knot
                self.glow(cx, cy, 7.0 * s, with_alpha(color, a * 0.25));
                for i in 0..9 {
                    let ang = i as f32 * 2.399;
                    let r = (i as f32 / 9.0).sqrt() * 3.0;
                    dot(self, ang.cos() * r, ang.sin() * r * 0.9, 0.85, 0.9);
                }
            }
            2 => {
                for i in 0..4 {
                    let ang = i as f32 * std::f32::consts::FRAC_PI_2 + 0.785;
                    for d in 1..4 {
                        dot(self, ang.cos() * d as f32 * 1.6, ang.sin() * d as f32 * 1.6, 0.6, 1.0 - d as f32 * 0.2);
                    }
                }
                dot(self, 0.0, 0.0, 0.9, 1.0);
            }
            3 => {
                for i in 0..7 {
                    let u = i as f32 / 6.0;
                    let ang = std::f32::consts::PI * (0.15 + 0.7 * u);
                    dot(self, ang.cos() * 4.5, ang.sin() * 3.2 - 1.0, 0.65, 0.9);
                }
            }
            4 => {
                for i in 0..6 {
                    let u = ((t * 0.9 + i as f32 / 6.0) % 1.0).abs();
                    let x = (t * 5.0 + i as f32 * 2.1).sin() * 1.2 * (1.0 - u);
                    dot(self, x, 4.0 - u * 9.0, 0.75 * (1.0 - 0.5 * u), 1.0 - u * 0.7);
                }
            }
            5 => {
                for (x, y, r) in [(-3.0f32, 2.0f32, 0.9f32), (2.5, -3.0, 0.75), (3.2, 2.8, 0.55)] {
                    let tw = 0.65 + 0.35 * (t * 3.0 + x).sin();
                    dot(self, x, y, r, tw);
                }
            }
            6 => {
                dot(self, -2.4, 0.0, 1.0, 1.0);
                dot(self, 2.4, 0.0, 1.0, 1.0);
            }
            7 => {
                // a bright vertical dash
                for i in 0..6 {
                    dot(self, 0.0, -4.0 + i as f32 * 1.6, 0.75, 1.0);
                }
            }
            _ => {
                for i in 0..9 {
                    let u = i as f32 / 8.0;
                    dot(self, -5.0 + u * 10.0, (u * std::f32::consts::TAU * 1.5).sin() * 1.6, 0.6, 0.9);
                }
            }
        }
    }

    /// A pictogram alive: every dot shivering a little on its own, with a glowing
    /// heart of colour when it has one (a flame's orange, a heart's red).
    pub fn pictogram_alive(&mut self, kind: u8, cx: f32, cy: f32, size: f32, color: Color, t: f32, core: Option<[f32; 3]>) {
        let k = kind as usize;
        if k == 0 || k > self.pictos.len() {
            self.pictogram(kind, cx, cy, size, color);
            return;
        }
        if let Some(c) = core {
            self.glow(cx, cy + size * 0.05, size * 0.55, [c[0], c[1], c[2], 0.42 * color[3]]);
            self.glow(cx, cy + size * 0.1, size * 0.22, [c[0], c[1], c[2], 0.5 * color[3]]);
        }
        let n = self.pictos[k - 1].len();
        for i in 0..n {
            let (px, py, r) = self.pictos[k - 1][i];
            let h = anim::hash01(i as u64 ^ (kind as u64) << 8);
            let jx = (t * (2.0 + 3.0 * h) + i as f32).sin() * 0.35;
            let jy = (t * (1.7 + 2.5 * h) + i as f32 * 1.3).cos() * 0.35;
            // a flame's dots also rise and flicker
            let rise = if kind == 4 { ((t * 1.3 + h) % 1.0) * -0.9 * (1.0 - (py + 1.0) * 0.5) } else { 0.0 };
            let rr = (r * size).max(0.42);
            let near_core = core.map_or(0.0, |_| (1.0 - (px * px + py * py).sqrt()).max(0.0));
            let col = match core {
                Some(c) => mix(color, [c[0], c[1], c[2], color[3]], 0.35 * near_core),
                None => color,
            };
            self.circle(cx + px * size * 0.5 + jx, cy + py * size * 0.5 + jy + rise, rr, col);
        }
    }

    pub fn pictogram(&mut self, kind: u8, cx: f32, cy: f32, size: f32, color: Color) {
        if kind >= 128 {
            // a place's own emoji, as a sprite: its stippled shape over a faint aura of
            // its own main colour
            if let Some(&(key, aura, aspect)) = self.sprites.get((kind - 128) as usize) {
                let a = color[3];
                self.glow(cx, cy, size * 0.75, [aura[0], aura[1], aura[2], 0.22 * a]);
                let (w, h) = if aspect >= 1.0 { (size, size / aspect) } else { (size * aspect, size) };
                let tint = mix([color[0], color[1], color[2], 1.0], [aura[0], aura[1], aura[2], 1.0], 0.3);
                self.image_rounded(key, Rect::new(cx - w * 0.5, cy - h * 0.5, w, h), [0.0, 0.0, 1.0, 1.0], 2, [tint[0], tint[1], tint[2], a], 0.0);
            }
            return;
        }
        let k = kind as usize;
        if k == 0 || k > self.pictos.len() {
            return;
        }
        let n = self.pictos[k - 1].len();
        for i in 0..n {
            let (px, py, r) = self.pictos[k - 1][i];
            let rr = (r * size).max(0.42);
            self.circle(cx + px * size * 0.5, cy + py * size * 0.5, rr, color);
        }
    }
}

/// Build the dot sets for the stippled pictograms (unit space, -1..1).
pub fn pictograms() -> Vec<Vec<(f32, f32, f32)>> {
    use std::f32::consts::PI;
    let mut out = Vec::new();
    let sample = |f: &dyn Fn(f32, f32) -> bool, n: usize, seed: u64, r: f32| -> Vec<(f32, f32, f32)> {
        let mut rng = anim::Rng::new(seed);
        let mut v = Vec::new();
        let mut tries = 0;
        while v.len() < n && tries < n * 60 {
            tries += 1;
            let x = rng.range(-1.0, 1.0);
            let y = rng.range(-1.0, 1.0);
            if f(x, y) && v.iter().all(|&(a, b, _): &(f32, f32, f32)| (a - x).powi(2) + (b - y).powi(2) > 0.022) {
                v.push((x, y, r * rng.range(0.8, 1.15)));
            }
        }
        v
    };
    // 1 heart
    out.push(sample(
        &|x, y| {
            let (x, y) = (x * 1.15, -y * 1.15 + 0.2);
            let a = x * x + y * y - 1.0;
            a * a * a - x * x * y * y * y <= 0.0
        },
        58,
        1,
        0.06,
    ));
    // 2 star
    out.push(sample(
        &|x, y| {
            let a = y.atan2(x) + PI / 2.0;
            let r = (x * x + y * y).sqrt();
            let k = ((a * 5.0 / (2.0 * PI)).fract() - 0.5).abs() * 2.0;
            r < 0.42 + 0.55 * k
        },
        52,
        2,
        0.06,
    ));
    // 3 smile: ring + eyes + mouth
    let mut smile = Vec::new();
    for i in 0..30 {
        let a = i as f32 / 30.0 * 2.0 * PI;
        smile.push((a.cos() * 0.92, a.sin() * 0.92, 0.065));
    }
    smile.push((-0.33, -0.25, 0.1));
    smile.push((0.33, -0.25, 0.1));
    for i in 0..9 {
        let a = PI * 0.2 + i as f32 / 8.0 * PI * 0.6;
        smile.push((a.cos() * 0.5, a.sin() * 0.5 + 0.02, 0.06));
    }
    out.push(smile);
    // 4 flame
    out.push(sample(
        &|x, y| {
            let yy = (y + 1.0) / 2.0; // 0 top .. 1 bottom
            let w = if yy < 0.6 { yy / 0.6 * 0.75 } else { 0.75 * (1.0 - ((yy - 0.6) / 0.4).powi(2)).max(0.0).sqrt() };
            x.abs() < w * (1.0 - 0.25 * (yy * 8.0).sin().abs() * (1.0 - yy))
        },
        46,
        4,
        0.065,
    ));
    // 5 sparkle (4-point star)
    out.push(sample(&|x, y| x.abs().sqrt() + y.abs().sqrt() < 1.0, 34, 5, 0.06));
    // 6 eyes: two rings with pupils
    let mut eyes = Vec::new();
    for e in [-0.5f32, 0.5] {
        for i in 0..14 {
            let a = i as f32 / 14.0 * 2.0 * PI;
            eyes.push((e + a.cos() * 0.4, a.sin() * 0.55, 0.06));
        }
        eyes.push((e + 0.08, 0.1, 0.13));
    }
    out.push(eyes);
    // 7 plus one
    let mut plus = Vec::new();
    for i in 0..7 {
        let t = i as f32 / 6.0 * 1.0 - 0.5;
        plus.push((-0.45 + t * 0.8, 0.0, 0.07));
        plus.push((-0.45, t * 0.8, 0.07));
    }
    for i in 0..9 {
        let t = i as f32 / 8.0;
        plus.push((0.55, -0.7 + t * 1.4, 0.07));
    }
    plus.push((0.42, -0.55, 0.07));
    out.push(plus);
    // 8 laugh: smile with closed eyes
    let mut laugh = Vec::new();
    for i in 0..30 {
        let a = i as f32 / 30.0 * 2.0 * PI;
        laugh.push((a.cos() * 0.92, a.sin() * 0.92, 0.065));
    }
    for e in [-0.35f32, 0.35] {
        for i in 0..4 {
            let a = PI * 1.15 + i as f32 / 3.0 * PI * 0.7;
            laugh.push((e + a.cos() * 0.16, -0.18 + a.sin() * 0.16, 0.055));
        }
    }
    for i in 0..12 {
        let a = PI * 0.05 + i as f32 / 11.0 * PI * 0.9;
        laugh.push((a.cos() * 0.52, 0.05 + a.sin() * 0.5, 0.065));
    }
    out.push(laugh);
    // 9 party: burst of rays
    let mut party = Vec::new();
    for i in 0..10 {
        let a = i as f32 / 10.0 * 2.0 * PI;
        for k in 0..4 {
            let r = 0.35 + k as f32 * 0.2;
            party.push((a.cos() * r, a.sin() * r, 0.07 - k as f32 * 0.008));
        }
    }
    out.push(party);
    // 10 check
    let mut check = Vec::new();
    for i in 0..6 {
        let t = i as f32 / 5.0;
        check.push((-0.75 + t * 0.5, 0.0 + t * 0.5, 0.075));
    }
    for i in 0..10 {
        let t = i as f32 / 9.0;
        check.push((-0.25 + t * 1.0, 0.5 - t * 1.15, 0.075));
    }
    out.push(check);
    // 11 sprout
    let mut sprout = Vec::new();
    for i in 0..8 {
        let t = i as f32 / 7.0;
        sprout.push((0.0, 0.95 - t * 1.1, 0.06));
    }
    sprout.extend(sample(&|x, y| ((x + 0.45) / 0.45).powi(2) + ((y + 0.35) / 0.25).powi(2) < 1.0, 12, 11, 0.06));
    sprout.extend(sample(&|x, y| ((x - 0.45) / 0.45).powi(2) + ((y + 0.55) / 0.25).powi(2) < 1.0, 12, 12, 0.06));
    out.push(sprout);
    // 12 moon
    out.push(sample(&|x, y| x * x + y * y < 0.85 && (x - 0.38).powi(2) + (y + 0.15).powi(2) > 0.5, 40, 13, 0.06));
    // 13 skull: a hollow dome, two deep eyes, a nose and a jaw of teeth
    let mut skull = Vec::new();
    for i in 0..26 {
        let a = PI * (0.92 + i as f32 / 25.0 * 1.16);
        skull.push((a.cos() * 0.8, a.sin() * 0.78 - 0.05, 0.065));
    }
    for e in [-0.34f32, 0.34] {
        for i in 0..9 {
            let a = i as f32 / 9.0 * 2.0 * PI;
            skull.push((e + a.cos() * 0.2, -0.05 + a.sin() * 0.22, 0.055));
        }
    }
    skull.push((0.0, 0.3, 0.06));
    for i in 0..6 {
        let x = -0.4 + i as f32 * 0.16;
        skull.push((x, 0.62, 0.06));
        skull.push((x, 0.8, 0.05));
    }
    for y in [0.45f32, 0.6, 0.75] {
        skull.push((-0.55, y, 0.055));
        skull.push((0.55, y, 0.055));
    }
    out.push(skull);
    out
}

// ---------------------------------------------------------------------- icons

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Mic,
    MicOff,
    Headphones,
    HeadphonesOff,
    Gear,
    Play,
    Leave,
    Reply,
    React,
    Bookmark,
    BookmarkFilled,
    Pencil,
    Trash,
    Dots,
    Search,
    Plus,
    Hash,
    Voice,
    Screen,
    At,
    Check,
    Close,
    Back,
    Paperclip,
    Pin,
    Copy,
    ArrowDown,
    Bell,
    Megaphone,
    Image,
    Person,
    Sprout,
    ArrowUp,
    Thread,
    Quote,
    Lock,
    Timer,
    EyeOff,
    ToTop,
    ToBottom,
    ScreenOff,
}

impl Ui {
    /// Draw a vector icon centred at (cx, cy) in a box of `size`.
    pub fn icon(&mut self, icon: Icon, cx: f32, cy: f32, size: f32, color: Color) {
        use std::f32::consts::PI;
        let s = size / 16.0; // design grid: 16 units
        let w = 1.15 * s.max(0.8);
        let p = |x: f32, y: f32| (cx + x * s, cy + y * s);
        macro_rules! seg {
            ($x0:expr, $y0:expr, $x1:expr, $y1:expr) => {{
                let a = p($x0, $y0);
                let b = p($x1, $y1);
                self.line(a.0, a.1, b.0, b.1, w, color);
            }};
        }
        match icon {
            Icon::Mic | Icon::MicOff => {
                let r = p(-2.6, -6.5);
                self.rect_stroke(Rect::new(r.0, r.1, 5.2 * s, 9.0 * s), color, 2.6 * s, w);
                self.arc(cx, cy - 0.5 * s, 4.8 * s, w, 0.15, PI - 0.15, color);
                seg!(0.0, 4.4, 0.0, 6.6);
                seg!(-2.5, 6.6, 2.5, 6.6);
                if icon == Icon::MicOff {
                    seg!(-6.0, -6.0, 6.0, 6.5);
                }
            }
            Icon::Headphones | Icon::HeadphonesOff => {
                self.arc(cx, cy + 1.0 * s, 6.0 * s, w, PI + 0.05, 2.0 * PI - 0.05, color);
                let l = p(-6.6, 1.0);
                self.rect(Rect::new(l.0, l.1, 2.6 * s, 5.0 * s), color, 1.0 * s);
                let r = p(4.0, 1.0);
                self.rect(Rect::new(r.0, r.1, 2.6 * s, 5.0 * s), color, 1.0 * s);
                if icon == Icon::HeadphonesOff {
                    seg!(-6.5, -6.0, 6.5, 6.5);
                }
            }
            Icon::Gear => {
                self.ring(cx, cy, 4.2 * s, w, color);
                self.ring(cx, cy, 1.6 * s, w * 0.9, color);
                for i in 0..8 {
                    let a = i as f32 / 8.0 * 2.0 * PI;
                    seg!(a.cos() * 4.6, a.sin() * 4.6, a.cos() * 6.4, a.sin() * 6.4);
                }
            }
            Icon::Play => {
                self.tri(p(-3.0, -4.5), p(-3.0, 4.5), p(4.5, 0.0), color);
            }
            Icon::Leave => {
                // A receiver laid down.
                self.arc(cx, cy + 3.0 * s, 6.0 * s, w * 1.2, PI + 0.6, 2.0 * PI - 0.6, color);
                seg!(-5.2, 0.4, -5.6, 2.6);
                seg!(5.2, 0.4, 5.6, 2.6);
            }
            Icon::Reply => {
                seg!(-5.5, -1.0, -1.5, -5.0);
                seg!(-5.5, -1.0, -1.5, 3.0);
                self.arc(cx - 0.5 * s, cy + 5.0 * s, 6.0 * s, w, PI * 1.5, PI * 2.0, color);
                seg!(-5.5, -1.0, -0.5, -1.0);
            }
            Icon::React => {
                self.ring(cx, cy, 6.2 * s, w, color);
                self.circle(cx - 2.2 * s, cy - 1.6 * s, 0.9 * s, color);
                self.circle(cx + 2.2 * s, cy - 1.6 * s, 0.9 * s, color);
                self.arc(cx, cy + 0.2 * s, 3.4 * s, w, 0.35, PI - 0.35, color);
            }
            Icon::Bookmark | Icon::BookmarkFilled => {
                if icon == Icon::BookmarkFilled {
                    self.tri(p(-4.0, -6.0), p(4.0, -6.0), p(-4.0, 6.5), color);
                    self.tri(p(4.0, -6.0), p(4.0, 6.5), p(-4.0, 6.5), color);
                    self.tri(p(-4.2, 6.8), p(4.2, 6.8), p(0.0, 2.8), with_alpha(color, 0.0));
                }
                seg!(-4.0, -6.0, 4.0, -6.0);
                seg!(-4.0, -6.0, -4.0, 6.5);
                seg!(4.0, -6.0, 4.0, 6.5);
                seg!(-4.0, 6.5, 0.0, 3.0);
                seg!(4.0, 6.5, 0.0, 3.0);
            }
            Icon::Pencil => {
                seg!(-5.0, 5.0, 3.5, -3.5);
                seg!(-3.0, 6.0, 5.5, -2.5);
                seg!(3.5, -3.5, 5.5, -2.5);
                seg!(-5.0, 5.0, -5.5, 6.5);
                seg!(-5.5, 6.5, -3.0, 6.0);
            }
            Icon::Trash => {
                seg!(-5.5, -4.0, 5.5, -4.0);
                seg!(-2.0, -6.0, 2.0, -6.0);
                seg!(-4.2, -4.0, -3.4, 6.0);
                seg!(4.2, -4.0, 3.4, 6.0);
                seg!(-3.4, 6.0, 3.4, 6.0);
            }
            Icon::Dots => {
                for x in [-5.0f32, 0.0, 5.0] {
                    let c = p(x, 0.0);
                    self.circle(c.0, c.1, 1.3 * s, color);
                }
            }
            Icon::Search => {
                self.ring(cx - 1.2 * s, cy - 1.2 * s, 4.6 * s, w, color);
                seg!(2.2, 2.2, 6.0, 6.0);
            }
            Icon::Plus => {
                seg!(-5.5, 0.0, 5.5, 0.0);
                seg!(0.0, -5.5, 0.0, 5.5);
            }
            Icon::Hash => {
                seg!(-2.0, -6.0, -3.0, 6.0);
                seg!(3.0, -6.0, 2.0, 6.0);
                seg!(-5.5, -2.2, 5.5, -2.2);
                seg!(-6.0, 2.2, 5.0, 2.2);
            }
            Icon::Voice => {
                self.circle(cx - 4.5 * s, cy, 1.4 * s, color);
                self.arc(cx - 4.5 * s, cy, 4.0 * s, w, -0.75, 0.75, color);
                self.arc(cx - 4.5 * s, cy, 7.0 * s, w, -0.7, 0.7, color);
                self.arc(cx - 4.5 * s, cy, 10.0 * s, w, -0.6, 0.6, color);
            }
            Icon::Screen => {
                let r = p(-6.5, -5.0);
                self.rect_stroke(Rect::new(r.0, r.1, 13.0 * s, 9.0 * s), color, 1.2 * s, w);
                seg!(-3.0, 6.5, 3.0, 6.5);
                seg!(0.0, 4.0, 0.0, 6.5);
            }
            Icon::At => {
                self.ring(cx, cy, 2.6 * s, w, color);
                self.arc(cx, cy, 6.2 * s, w, 0.6, 2.0 * PI - 0.1, color);
                seg!(2.6, -2.5, 2.6, 2.2);
                self.arc(cx + 4.4 * s, cy + 2.2 * s, 1.8 * s, w, 0.0, PI, color);
            }
            Icon::Check => {
                seg!(-5.5, 0.5, -1.8, 4.5);
                seg!(-1.8, 4.5, 5.5, -4.5);
            }
            Icon::Close => {
                seg!(-4.5, -4.5, 4.5, 4.5);
                seg!(-4.5, 4.5, 4.5, -4.5);
            }
            Icon::Back => {
                seg!(2.5, -5.5, -3.0, 0.0);
                seg!(-3.0, 0.0, 2.5, 5.5);
            }
            Icon::ArrowDown => {
                seg!(0.0, -5.5, 0.0, 5.0);
                seg!(-4.0, 1.5, 0.0, 5.5);
                seg!(4.0, 1.5, 0.0, 5.5);
            }
            Icon::Paperclip => {
                self.arc(cx, cy - 2.5 * s, 2.6 * s, w, PI, 2.0 * PI, color);
                seg!(-2.6, -2.5, -2.6, 4.0);
                seg!(2.6, -2.5, 2.6, 3.0);
                self.arc(cx - 0.6 * s, cy + 4.0 * s, 2.0 * s, w, 0.0, PI, color);
                seg!(-0.6, 3.0, -0.6, -2.0);
            }
            Icon::Pin => {
                self.ring(cx, cy - 3.0 * s, 3.2 * s, w, color);
                seg!(0.0, 0.2, 0.0, 6.5);
            }
            Icon::Copy => {
                let a = p(-5.0, -5.5);
                self.rect_stroke(Rect::new(a.0, a.1, 7.5 * s, 8.5 * s), color, 1.2 * s, w);
                let b = p(-2.0, -2.5);
                self.rect_stroke(Rect::new(b.0, b.1, 7.5 * s, 8.5 * s), color, 1.2 * s, w);
            }
            Icon::Bell => {
                self.arc(cx, cy - 1.0 * s, 4.6 * s, w, PI, 2.0 * PI, color);
                seg!(-4.6, -1.0, -5.4, 4.0);
                seg!(4.6, -1.0, 5.4, 4.0);
                seg!(-6.0, 4.0, 6.0, 4.0);
                self.circle(cx, cy + 6.0 * s, 1.1 * s, color);
            }
            Icon::Megaphone => {
                seg!(-5.5, -2.0, -5.5, 2.5);
                seg!(-5.5, -2.0, 4.5, -6.0);
                seg!(-5.5, 2.5, 4.5, 6.0);
                seg!(4.5, -6.0, 4.5, 6.0);
                seg!(-3.5, 2.8, -2.0, 6.5);
            }
            Icon::Image => {
                let a = p(-6.5, -5.0);
                self.rect_stroke(Rect::new(a.0, a.1, 13.0 * s, 10.0 * s), color, 1.2 * s, w);
                seg!(-5.0, 3.5, -1.0, -0.5);
                seg!(-1.0, -0.5, 1.5, 2.0);
                seg!(1.0, 1.5, 3.0, 0.0);
                seg!(3.0, 0.0, 5.0, 3.0);
                self.circle(cx + 2.8 * s, cy - 2.5 * s, 1.0 * s, color);
            }
            Icon::Sprout => {
                seg!(0.0, 6.5, 0.0, -1.5);
                self.arc(cx - 3.2 * s, cy - 1.5 * s, 3.2 * s, w, -0.2, 1.75, color);
                self.arc(cx + 3.4 * s, cy - 3.5 * s, 3.4 * s, w, 1.4, 3.35, color);
            }
            Icon::Person => {
                self.ring(cx, cy - 2.8 * s, 3.0 * s, w, color);
                self.arc(cx, cy + 7.5 * s, 6.0 * s, w, PI + 0.35, 2.0 * PI - 0.35, color);
            }
            Icon::ArrowUp => {
                seg!(0.0, 5.5, 0.0, -5.0);
                seg!(-4.0, -1.5, 0.0, -5.5);
                seg!(4.0, -1.5, 0.0, -5.5);
            }
            Icon::Thread => {
                // a stem with three short replies hanging off it
                seg!(-5.0, -6.0, -5.0, 3.5);
                self.arc(cx - 1.5 * s, cy + 3.5 * s, 3.5 * s, w, PI * 0.5, PI, color);
                seg!(-1.5, 7.0, 6.0, 7.0);
                seg!(-2.0, -5.0, 6.0, -5.0);
                seg!(-2.0, -1.0, 4.0, -1.0);
            }
            Icon::Quote => {
                for dx in [-3.2f32, 3.2] {
                    let c = p(dx, -1.0);
                    self.circle(c.0, c.1, 2.0 * s, color);
                    self.arc(c.0 + 1.6 * s, c.1 + 0.5 * s, 3.6 * s, w, PI * 0.55, PI * 0.95, color);
                }
            }
            Icon::Lock => {
                let r = p(-5.0, -0.5);
                self.rect_stroke(Rect::new(r.0, r.1, 10.0 * s, 7.5 * s), color, 1.6 * s, w);
                self.arc(cx, cy - 1.0 * s, 3.4 * s, w, PI, 2.0 * PI, color);
                seg!(-3.4, -1.0, -3.4, -0.4);
                seg!(3.4, -1.0, 3.4, -0.4);
                let k = p(0.0, 3.2);
                self.circle(k.0, k.1, 0.9 * s, color);
            }
            Icon::Timer => {
                self.ring(cx, cy + 1.0 * s, 5.8 * s, w, color);
                seg!(0.0, 1.0, 0.0, -2.6);
                seg!(0.0, 1.0, 2.4, 2.4);
                seg!(-1.8, -6.8, 1.8, -6.8);
            }
            Icon::EyeOff => {
                self.arc(cx, cy + 4.5 * s, 8.0 * s, w, PI * 1.22, PI * 1.78, color);
                self.arc(cx, cy - 4.5 * s, 8.0 * s, w, PI * 0.22, PI * 0.78, color);
                self.ring(cx, cy, 2.2 * s, w, color);
                seg!(-6.0, 6.0, 6.0, -6.0);
            }
            Icon::ToTop => {
                seg!(-5.0, -6.0, 5.0, -6.0);
                seg!(0.0, 6.0, 0.0, -3.0);
                seg!(-3.6, 0.5, 0.0, -3.2);
                seg!(3.6, 0.5, 0.0, -3.2);
            }
            Icon::ToBottom => {
                seg!(-5.0, 6.0, 5.0, 6.0);
                seg!(0.0, -6.0, 0.0, 3.0);
                seg!(-3.6, -0.5, 0.0, 3.2);
                seg!(3.6, -0.5, 0.0, 3.2);
            }
            Icon::ScreenOff => {
                let r = p(-6.5, -5.0);
                self.rect_stroke(Rect::new(r.0, r.1, 13.0 * s, 9.0 * s), color, 1.2 * s, w);
                seg!(-3.0, 6.5, 3.0, 6.5);
                seg!(0.0, 4.0, 0.0, 6.5);
                seg!(-7.0, -6.5, 7.0, 6.0);
            }
        }
    }
}

/// Where the moss orb's edge is in direction `th` (radians, y down) for a rect of half
/// size (hx, hy): the distance from its centre. The same shape the image shader cuts.
pub fn moss_edge(hx: f32, hy: f32, grow: f32, ph: f32, th: f32) -> f32 {
    let (c, s) = (th.cos(), th.sin());
    let wob = 1.0 - 0.03 * (0.5 + 0.5 * (5.0 * th + ph).sin()) - 0.02 * (0.5 + 0.5 * (11.0 * th - 1.3 * ph).sin());
    let mc = 1.0 / hx.min(hy).max(1.0);
    let ms = ((c.abs() / hx.max(1.0)).powi(4) + (s.abs() / hy.max(1.0)).powi(4)).powf(0.25);
    let k = anim::smoothstep(0.3, 1.0, grow);
    let m = mc + (ms - mc) * k;
    grow * wob / m.max(1e-6)
}
