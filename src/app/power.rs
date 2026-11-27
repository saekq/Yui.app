//! Sparing the computer.
//!
//! Photosynthesis. While a game (or anything) fills the screen in front of Yui, or
//! whenever Yui is in the background if you choose so, or at once with the
//! photosynthesis key, the world holds still: the wind dies, the leaves stop
//! swaying and the tree stays as it is, like a charcoal etching. Yui then draws only
//! about once a second. The moment you come back to it (or join a voice room) the wind
//! picks up again with a gust through the grass and everything breathes.
//!
//! Dormant vector mode. On a computer that can't keep up (frames slower than about 40
//! a second for five seconds in a row), or by choice, the world is drawn as still
//! lines instead of dust: the trunk and branches as single strokes, every cluster of
//! leaves as its outline, the grass as short upright lines. It switches with one snap:
//! a white ring runs out from the middle of the window and wherever it passes the dust
//! freezes into lines. Nothing moves in it, so Yui draws only when something changes.

use super::{App, View};
use crate::anim::{self, Spring};
use crate::platform::Host;
use crate::ui;
use crate::world::{MAX_SUBS, TRUNK_REGION};

/// How fast the snap ring runs out from the middle (px a second).
const SNAP_V: f32 = 2400.0;

pub struct Power {
    /// Held still by the key (until you come back to Yui or press it again).
    pub manual: bool,
    /// How still the world is (0 alive, 1 still).
    pub still: Spring,
    /// The time the world stopped at (stars and leaves hold there).
    pub frozen: f32,
    pub fullscreen: bool,
    next_check: f32,
    was_focused: bool,
    was_call: Option<crate::model::Id>,
    /// A voice room came alive: awake until then even if the screen is still covered.
    wake_until: f32,
    /// Lines instead of dust: on, since when (the snap), and whether Yui chose it.
    pub vector: bool,
    pub vector_at: f32,
    pub auto_vector: bool,
    slow_since: Option<f32>,
    /// The outline of the tree (world units), for the tree it was made from.
    lines: Vec<(f32, f32, f32, f32)>,
    lines_for: u64,
}

impl Default for Power {
    fn default() -> Power {
        Power {
            manual: false,
            still: Spring::new(0.0, anim::apple(0.9, 1.0)),
            frozen: 0.0,
            fullscreen: false,
            next_check: 0.0,
            was_focused: true,
            was_call: None,
            wake_until: 0.0,
            vector: false,
            vector_at: -10.0,
            auto_vector: false,
            slow_since: None,
            lines: Vec::new(),
            lines_for: u64::MAX,
        }
    }
}

impl App {
    /// The photosynthesis key: hold the world still now (or let it breathe again).
    pub(super) fn toggle_photosynthesis(&mut self) {
        self.power.manual = !self.power.manual;
        if !self.power.manual {
            self.wake_gust();
        }
    }

    /// The vector key: still lines instead of dust (or the dust back).
    pub(super) fn toggle_vector(&mut self) {
        let on = !(self.store.settings.vector_mode || self.power.auto_vector);
        self.store.settings.vector_mode = on;
        self.power.auto_vector = false;
        self.store.touch();
    }

    /// How still the world is right now (0 alive, 1 holding still).
    pub(super) fn stillness(&self) -> f32 {
        self.power.still.pos.clamp(0.0, 1.0)
    }

    /// Lines instead of dust: how far the snap has gone (0 dust, 1 all lines), and
    /// the ring's radius while it runs (px from the middle of the window).
    pub(super) fn vector_k(&self) -> (f32, f32) {
        if !self.power.vector {
            return (0.0, 0.0);
        }
        let (w, h) = self.logical();
        let far = (w * w + h * h).sqrt() * 0.5 + 40.0;
        let r = if self.motion() <= 0.0 { far } else { (self.time - self.power.vector_at) * SNAP_V };
        ((r / far).clamp(0.0, 1.0), r)
    }

    /// A gust when the world wakes: through the grass, and a few leaves let go.
    fn wake_gust(&mut self) {
        let (w, _) = self.logical();
        self.breeze = [w * 0.15, self.time, 1.0];
        self.leaf_at = self.time;
        self.ui.wants_frame = true;
    }

    /// Every frame, before the world is drawn.
    pub(super) fn tend_power(&mut self, host: &mut dyn Host, dt: f32) {
        let t = self.time;
        let focused = self.focused;
        let st = &self.store.settings;
        let (auto_still, background_still) = (st.auto_still, st.focus_mode);
        // what is in front, looked at every two seconds while Yui is behind it
        if !focused && auto_still && t >= self.power.next_check {
            self.power.next_check = t + 2.0;
            self.power.fullscreen = host.fullscreen_in_front();
        }
        if focused {
            self.power.fullscreen = false;
        }
        // coming back to Yui wakes it, and so does a voice room coming alive
        if focused && !self.power.was_focused {
            if self.power.manual || self.stillness() > 0.5 {
                self.wake_gust();
            }
            self.power.manual = false;
        }
        self.power.was_focused = focused;
        if self.voice.channel.is_some() && self.voice.channel != self.power.was_call {
            self.power.manual = false;
            self.power.wake_until = t + 4.0;
            if self.stillness() > 0.5 {
                self.wake_gust();
            }
        }
        self.power.was_call = self.voice.channel;
        let want = self.power.manual || (!focused && t > self.power.wake_until && (background_still || (auto_still && self.power.fullscreen)));
        let was = self.stillness();
        self.power.still.set(if want { 1.0 } else { 0.0 });
        self.power.still.update(dt);
        if self.motion() <= 0.0 {
            let tg = self.power.still.target;
            self.power.still.snap(tg);
        }
        if self.stillness() < 0.999 {
            self.power.frozen = t;
        } else if was < 0.999 {
            self.power.frozen = t;
        }
        // ---- dormant vector mode: by choice, or when frames stay slow
        if !self.store.settings.auto_vector {
            self.power.auto_vector = false;
        }
        let want_vector = self.store.settings.vector_mode || self.power.auto_vector;
        if want_vector != self.power.vector {
            self.power.vector = want_vector;
            self.power.vector_at = t;
        }
        if self.power.vector && self.lines_for_tree() {
            self.ui.wants_frame = true;
        }
    }

    /// Frames slower than about 40 a second for five seconds while things move: switch
    /// to lines (once; the key or the setting brings the dust back).
    pub(super) fn watch_frame_rate(&mut self, animating: bool) {
        if self.autotest.is_some() || !self.store.settings.auto_vector || self.power.vector || self.minimized || !self.focused {
            self.power.slow_since = None;
            return;
        }
        let slow = animating && self.fps.1 > 0.0 && self.fps.1 < 40.0;
        if !slow {
            self.power.slow_since = None;
            return;
        }
        let since = *self.power.slow_since.get_or_insert(self.time);
        if self.time - since > 5.0 {
            self.power.auto_vector = true;
            self.power.slow_since = None;
            self.toast_note("frames were slow, so the world is drawn in still lines for now");
        }
    }

    /// (Re)make the outline of the tree when the tree has changed. True while the snap
    /// is still running.
    fn lines_for_tree(&mut self) -> bool {
        if self.power.lines_for != self.tree_key {
            self.power.lines_for = self.tree_key;
            self.power.lines = tree_outline(&self.tree);
        }
        self.vector_k().0 < 1.0
    }

    /// The world as still lines (drawn under the names, in place of the dust).
    pub(super) fn vector_world(&mut self) {
        let (k, ring) = self.vector_k();
        if k <= 0.0 || !self.tree_ready() || matches!(self.view, View::Channel(_) | View::Voice(_) | View::Saved | View::Updates) && self.dive() > 0.99 {
            return;
        }
        let pal = self.ui.pal;
        let (w, h) = self.logical();
        let (cx, cy) = (w * 0.5, h * 0.5);
        let (ox, oy, z) = self.tree_xf();
        let alpha = self.tree_alpha() * self.fell_tree_alpha();
        let col = ui::with_alpha(pal.particle, 0.85 * alpha);
        let inside = |x: f32, y: f32| (x - cx).hypot(y - cy) < ring;
        for &(x0, y0, x1, y1) in &self.power.lines {
            let (a, b) = ((x0 * z + ox, y0 * z + oy), (x1 * z + ox, y1 * z + oy));
            if k < 1.0 && !(inside(a.0, a.1) && inside(b.0, b.1)) {
                continue;
            }
            self.ui.line(a.0, a.1, b.0, b.1, 1.0, col);
        }
        // the grass as short upright lines along the ground
        let ground = self.ground_y();
        if ground < h + 10.0 {
            let mut x = 4.0;
            let mut i = 0u64;
            while x < w {
                let h1 = anim::hash01(i ^ 0x9a55);
                let h2 = anim::hash01(i ^ 0x17);
                let len = 6.0 + 24.0 * h1 * h1;
                let lean = (h2 - 0.5) * 4.0;
                if k >= 1.0 || inside(x, ground) {
                    self.ui.line(x, ground + 3.0, x + lean, ground + 3.0 - len, 1.0, ui::with_alpha(pal.particle, 0.7));
                }
                x += 5.0 + 6.0 * h2;
                i += 1;
            }
        }
        // the snap: a white ring running out from the middle
        if k < 1.0 && self.motion() > 0.0 {
            let n = 120;
            for j in 0..n {
                let a = j as f32 / n as f32 * std::f32::consts::TAU;
                self.ui.circle(cx + a.cos() * ring, cy + a.sin() * ring, 1.1, ui::with_alpha(pal.ink, 0.8 * (1.0 - k)));
            }
            self.ui.wants_frame = true;
        }
    }
}

/// The tree as lines (world units): the trunk, each branch as a bowed stroke, and the
/// outline of every cluster of leaves.
fn tree_outline(tree: &crate::world::TreeGeom) -> Vec<(f32, f32, f32, f32)> {
    let mut out = Vec::new();
    let trunk_top = tree.particles.iter().filter(|p| p.a == TRUNK_REGION).map(|p| p.y).fold(0.0f32, f32::min);
    let mut prev = (0.0f32, 0.0f32);
    let mut y = 0.0f32;
    while y > trunk_top {
        y = (y - 12.0).max(trunk_top);
        let p = ((y * 0.006).sin() * 1.6, y);
        out.push((prev.0, prev.1, p.0, p.1));
        prev = p;
    }
    for (li, l) in tree.lobes.iter().enumerate() {
        if l.dormant {
            // a bud on a short twig
            let start = (l.bud.0 - l.side * 22.0, l.bud.1 + 6.0);
            out.push((start.0, start.1, l.bud.0, l.bud.1));
            ring(&mut out, l.bud, 4.0, 3.0, 10);
            continue;
        }
        let start = (0.0f32, (l.center.1 + 34.0).min(-20.0).max(trunk_top));
        let end = (l.center.0 * 0.8, l.center.1 - 4.0);
        let mut p0 = start;
        for k in 1..=8 {
            let u = k as f32 / 8.0;
            let p = (start.0 + (end.0 - start.0) * u, start.1 + (end.1 - start.1) * u - (u * std::f32::consts::PI).sin() * 7.0);
            out.push((p0.0, p0.1, p.0, p.1));
            p0 = p;
        }
        // each cluster: how far its leaves reach in each direction from its middle
        for (si, s) in l.subs.iter().enumerate() {
            let region = (li * MAX_SUBS + si) as f32;
            const BINS: usize = 40;
            let mut reach = [0.0f32; BINS];
            for p in tree.particles.iter().filter(|p| p.a == region && p.c < 0.5) {
                let (dx, dy) = (p.x - s.centroid.0, p.y - s.centroid.1);
                let b = (((dy.atan2(dx) / std::f32::consts::TAU) + 1.0).fract() * BINS as f32) as usize % BINS;
                reach[b] = reach[b].max(dx.hypot(dy));
            }
            if reach.iter().all(|r| *r <= 0.0) {
                continue;
            }
            // smooth it a little (and fill empty directions from their neighbours)
            let mut sm = [0.0f32; BINS];
            for b in 0..BINS {
                let (a, c) = (reach[(b + BINS - 1) % BINS], reach[(b + 1) % BINS]);
                sm[b] = (reach[b] * 2.0 + a + c) / 4.0;
            }
            let pt = |b: usize| {
                let a = (b as f32 + 0.5) / BINS as f32 * std::f32::consts::TAU;
                (s.centroid.0 + a.cos() * sm[b], s.centroid.1 + a.sin() * sm[b])
            };
            for b in 0..BINS {
                let (p, q) = (pt(b), pt((b + 1) % BINS));
                out.push((p.0, p.1, q.0, q.1));
            }
        }
    }
    out
}

fn ring(out: &mut Vec<(f32, f32, f32, f32)>, c: (f32, f32), rx: f32, ry: f32, n: usize) {
    for j in 0..n {
        let (a, b) = (j as f32 / n as f32 * std::f32::consts::TAU, (j + 1) as f32 / n as f32 * std::f32::consts::TAU);
        out.push((c.0 + a.cos() * rx, c.1 + a.sin() * ry, c.0 + b.cos() * rx, c.1 + b.sin() * ry));
    }
}
