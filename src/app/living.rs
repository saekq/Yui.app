//! The tree's own life. Branches you haven't visited in weeks wilt into dormant buds on
//! the trunk and bloom, springing open, while the pointer rests on them. A branch leans
//! toward the pointer, the leaves sway in its wake, and now and then one lets go and
//! floats off into the dark. A message seed landing sends a ring through the leaves.
//! A branch you leave pours down as dust; a conversation opened from the tree breaks
//! its branch off and floats it to the middle. Voice rooms with people in them are
//! groves: the people sit among the leaves on a shared glow.

use super::{App, Branch, FxKind, Overlay, SubTarget, View};
use crate::anim::{self, Spring};
use crate::model::*;
use crate::ui;
use crate::world::{self, MAX_SUBS};

/// Per branch: how curled up it is (1 a bud), its size (a dormant one blooms to twice
/// the size it was grown at), and its lean toward the pointer (world units).
pub struct LobeFx {
    pub curl: Spring,
    pub scale: Spring,
    pub lean: [Spring; 2],
    pub blooming: bool,
}

impl LobeFx {
    pub fn new(curled: bool) -> LobeFx {
        LobeFx {
            curl: Spring::new(if curled { 1.0 } else { 0.0 }, (8.0, 0.85)),
            scale: Spring::new(1.0, (8.0, 0.85)),
            lean: [Spring::new(0.0, (7.0, 0.5)), Spring::new(0.0, (7.0, 0.5))],
            blooming: false,
        }
    }
}

/// A message on its way: a seed of light from the figure's chest to the branch of the
/// conversation (world point), along a curve.
pub struct Seed {
    pub from: (f32, f32),
    pub to: (f32, f32),
    pub born: f32,
    pub bow: f32,
}

/// Where a seed landed: a tiny flower that opens, stays a while, and fades (world).
pub struct Flower {
    pub at: (f32, f32),
    pub born: f32,
    pub seed: u64,
}

const SEED_FLIGHT: f32 = 1.05;

/// A branch broken off the tree, floating to the middle: (from, to, size, brightness).
pub struct Breakaway {
    pub born: f32,
    pub dots: Vec<(f32, f32, f32, f32, f32, f32)>,
}

impl App {
    pub(super) fn still_world(&self) -> bool {
        self.motion() <= 0.0 || self.store.settings.reduced_motion || self.stillness() > 0.5 || self.vector_k().0 >= 1.0
    }

    /// Whether a branch is a dormant bud (communities not visited in weeks).
    pub(super) fn dormant(&self, b: Branch) -> bool {
        match b {
            Branch::Community(c) => self.store.community(c).map(|c| c.dormant(now())).unwrap_or(false),
            _ => false,
        }
    }

    /// Going into a community counts as a visit (it wakes a dormant branch).
    pub(super) fn visit(&mut self, b: Branch) {
        if let Branch::Community(c) = b {
            let t = now();
            if let Some(com) = self.store.community_mut(c) {
                if t - com.last_visit > 60 {
                    com.last_visit = t;
                    self.store.touch();
                }
            }
        }
    }

    /// The tree was grown again: every branch starts where it was (a branch that just
    /// woke up unfurls from its bud, one that just went dormant curls up).
    pub(super) fn reset_lobes(&mut self, was_dormant: &std::collections::HashSet<u64>, first: bool) {
        self.lobe_fx = self
            .tree
            .lobes
            .iter()
            .map(|l| {
                let before = if first { l.dormant } else { was_dormant.contains(&l.key) };
                LobeFx::new(before)
            })
            .collect();
    }

    /// Springs of every branch, and what the tree shader needs of them.
    pub(super) fn update_lobes(&mut self, dt: f32) -> ([[f32; 4]; 32], [[f32; 4]; 32]) {
        let mut a = [[0.0, 0.0, 0.0, 1.0f32]; 32];
        let mut b = [[0.0f32; 4]; 32];
        let still = self.still_world();
        let hovered = self.hover_region.or(self.label_hover).map(|h| h.0);
        let (mx, my) = self.ui.mouse();
        let (ox, oy, z) = self.tree_xf();
        let (wx, wy) = ((mx - ox) / z.max(0.01), (my - oy) / z.max(0.01));
        let pointer_in = self.ui.input.mouse_in && matches!(self.overlay, Overlay::None) && self.awake();
        let time = self.time;
        let mut bloom_started = Vec::new();
        // the rituals: asleep, the canopy pulls in tight; opening, every branch is a knot
        // until its turn comes to burst open
        let sleep = self.sleep();
        let sleep_feel = self.sleep_feel();
        let sowing: Vec<Option<f32>> = (0..self.lobe_fx.len()).map(|li| self.sow_lobe_curl(li)).collect();
        for (li, fx) in self.lobe_fx.iter_mut().enumerate() {
            let Some(l) = self.tree.lobes.get(li) else { break };
            let hov = hovered == Some(li) && pointer_in;
            let bloom = l.dormant && hov;
            if bloom && !fx.blooming {
                bloom_started.push(li);
            }
            fx.blooming = bloom;
            let (curl_t, mut scale_t) = if l.dormant {
                if bloom {
                    (0.0, 1.0 / world::DORMANT_SCALE)
                } else {
                    (1.0, 1.0)
                }
            } else {
                (0.0, 1.0)
            };
            if !l.dormant {
                scale_t *= 1.0 - 0.24 * sleep;
            }
            // blooming springs open with a bounce; closing settles back quietly
            let feel = if bloom || (!l.dormant && fx.curl.pos > 0.02) { (12.0, 0.45) } else { (8.0, 0.9) };
            (fx.curl.omega, fx.curl.zeta) = feel;
            (fx.scale.omega, fx.scale.zeta) = if bloom {
                feel
            } else if sleep > 0.0 || !matches!(self.rite, super::ceremony::Stage::Awake) {
                sleep_feel
            } else {
                feel
            };
            fx.curl.set(curl_t);
            fx.scale.set(scale_t);
            if let Some(Some(c)) = sowing.get(li) {
                if !l.dormant {
                    fx.curl.snap(*c);
                }
            }
            // leaning toward the pointer, like a plant toward the sun
            let open = fx.curl.pos < 0.5;
            let (lx, ly) = if hov && open {
                let (dx, dy) = (wx - l.center.0, wy - l.center.1);
                let d = dx.hypot(dy).max(1.0);
                let m = (d * 0.06).min(6.0);
                (dx / d * m, dy / d * m * 0.6)
            } else {
                (0.0, 0.0)
            };
            fx.lean[0].set(lx);
            fx.lean[1].set(ly);
            let [l0, l1] = &mut fx.lean;
            for s in [&mut fx.curl, &mut fx.scale, l0, l1] {
                if still {
                    s.snap(s.target);
                } else {
                    s.update(dt);
                }
            }
            if li < 31 {
                a[li] = [l.center.0, l.center.1, fx.curl.pos.clamp(-0.2, 1.0), fx.scale.pos];
                // a living branch curls (opening) into a knot at its own centre
                let bud = if l.dormant { l.bud } else { l.center };
                b[li] = [bud.0, bud.1, fx.lean[0].pos, fx.lean[1].pos];
            }
        }
        if self.lobe_fx.iter().any(|f| !(f.curl.settled() && f.scale.settled() && f.lean[0].settled() && f.lean[1].settled())) {
            self.ui.wants_frame = true;
        }
        // a bloom shoots its label out again
        for li in bloom_started {
            if let Some(&br) = self.lobes.get(li) {
                let text = self.branch_name(br);
                let lid = ui::id(&format!("label:{}:{:?}", text, super::LabelTarget::Branch(br)));
                self.ui.reset_age(lid);
            }
            let _ = time;
        }
        (a, b)
    }

    /// A dormant branch under the pointer: its bud, or the whole of it while in bloom.
    pub(super) fn bud_hit(&self, mx: f32, my: f32) -> Option<usize> {
        let (ox, oy, z) = self.tree_xf();
        for (li, l) in self.tree.lobes.iter().enumerate() {
            if !l.dormant {
                continue;
            }
            let Some(fx) = self.lobe_fx.get(li) else { continue };
            let (bx, by) = (l.bud.0 * z + ox, l.bud.1 * z + oy);
            if (mx - bx).hypot(my - by) < 16.0 {
                return Some(li);
            }
            if fx.scale.pos > 1.3 {
                let (cx, cy) = (l.center.0 * z + ox, l.center.1 * z + oy);
                if (mx - cx).hypot(my - cy) < l.radius * fx.scale.pos * z * 1.05 {
                    return Some(li);
                }
            }
        }
        None
    }

    /// Is this branch drawn open (not a closed bud)?
    pub(super) fn lobe_open(&self, li: usize) -> bool {
        self.lobe_fx.get(li).map(|f| f.curl.pos < 0.5).unwrap_or(true)
    }

    /// The pointer's speed, smoothed (logical px per second).
    pub(super) fn track_wake(&mut self, dt: f32) {
        let (mx, my) = self.ui.mouse();
        let (px, py) = self.wake_prev;
        self.wake_prev = (mx, my);
        if dt <= 0.0 {
            return;
        }
        let (vx, vy) = (((mx - px) / dt).clamp(-4000.0, 4000.0), ((my - py) / dt).clamp(-4000.0, 4000.0));
        let k = 1.0 - (-10.0 * dt).exp();
        self.wake[0] += (vx - self.wake[0]) * k;
        self.wake[1] += (vy - self.wake[1]) * k;
        if self.wake[0].abs() + self.wake[1].abs() > 4.0 {
            self.ui.wants_frame = true;
        }
        // fast through the crown, the pointer shakes leaves loose: a shower of them
        // glinting down to the grass
        let speed = vx.hypot(vy).max(self.wake[0].hypot(self.wake[1]));
        let over = self.ui.input.mouse_in && matches!(self.overlay, Overlay::None) && !self.still_world() && matches!(self.view, View::Home | View::Branch(_)) && {
            let (ox, oy, z) = self.tree_xf();
            self.tree.grid.region_at((mx - ox) / z.max(0.01), (my - oy) / z.max(0.01)).is_some()
        };
        if over && speed > 800.0 {
            self.shed_owed += ((speed - 800.0) / 700.0).min(2.5) * 60.0 * dt;
        } else {
            self.shed_owed = 0.0;
        }
        let ground = self.ground_y();
        let mut rng = anim::Rng::new((self.time * 1000.0) as u64 ^ 0x5bed);
        while self.shed_owed >= 1.0 {
            self.shed_owed -= 1.0;
            let (nx, ny) = (-self.wake[1] / speed.max(1.0), self.wake[0] / speed.max(1.0));
            let side = if rng.f() < 0.5 { -1.0 } else { 1.0 };
            let toss = rng.range(20.0, 60.0);
            self.fx.push(super::Fx {
                x: mx + rng.range(-12.0, 12.0),
                y: my + rng.range(-10.0, 10.0),
                vx: nx * side * toss + self.wake[0] * 0.06,
                vy: ny * side * toss + self.wake[1] * 0.06 - rng.range(10.0, 30.0),
                life: 0.0,
                max: 9.0,
                size: rng.range(1.2, 1.9),
                bright: 1.0,
                kind: FxKind::Shed(ground + rng.range(0.0, 7.0), rng.range(0.0, 6.28)),
            });
        }
    }

    /// The canopy breathing: in for four seconds and out, two parts in a hundred, the
    /// leaves rustling as it turns (centre in world units, scale, rustle).
    pub(super) fn breath(&self, motion: f32) -> [f32; 4] {
        let lobes = &self.tree.lobes;
        if lobes.is_empty() || motion <= 0.0 {
            return [0.0, 0.0, 1.0, 0.0];
        }
        let n = lobes.len() as f32;
        let cx = lobes.iter().map(|l| l.center.0).sum::<f32>() / n;
        let cy = lobes.iter().map(|l| l.center.1).sum::<f32>() / n;
        let ph = self.time / 4.0 * std::f32::consts::TAU;
        let b = 0.5 - 0.5 * ph.cos();
        [cx, cy, 1.0 + 0.02 * b * motion, ph.sin().abs() * 0.55 * motion]
    }

    /// Reaching for the pointer: the branch under it (all of it, or the one cluster
    /// when a branch is open) and the one it just left, for the tree shader.
    pub(super) fn reach_params(&mut self, dt: f32) -> [[f32; 4]; 2] {
        let still = self.still_world();
        let on = self.ui.input.mouse_in && matches!(self.overlay, Overlay::None);
        let want = if on { self.hover_region } else { None };
        let range = want.map(|(li, si)| match si {
            Some(s) => ((li * MAX_SUBS + s) as f32, (li * MAX_SUBS + s) as f32),
            None => ((li * MAX_SUBS) as f32, (li * MAX_SUBS + MAX_SUBS - 1) as f32),
        });
        // a whole branch already leans as one: its reach is only the straining
        let weight = if want.map_or(false, |w| w.1.is_none()) { 0.6 } else { 1.0 };
        if range != self.reach[0].0 {
            let mut gone = std::mem::replace(&mut self.reach[0], (range, Spring::new(0.0, anim::HOVER), weight));
            gone.1.set(0.0);
            if gone.0.is_some() && gone.1.pos > 0.01 {
                self.reach[1] = gone;
            }
        }
        self.reach[0].1.set(if range.is_some() { 1.0 } else { 0.0 });
        let mut out = [[0.0f32; 4]; 2];
        for (i, r) in self.reach.iter_mut().enumerate() {
            if still {
                r.1.snap(r.1.target);
            } else {
                r.1.update(dt);
            }
            if !r.1.settled() {
                self.ui.wants_frame = true;
            }
            if let Some((lo, hi)) = r.0 {
                out[i] = [lo, hi, r.1.pos.max(0.0) * r.2, 0.0];
            }
        }
        out
    }

    /// Now and then a leaf lets go of the crown and floats off into the dark.
    pub(super) fn let_leaves_go(&mut self) {
        if self.still_world() || !matches!(self.view, View::Home | View::Branch(_)) || self.tree.particles.is_empty() {
            return;
        }
        if self.time < self.leaf_at {
            return;
        }
        let mut rng = anim::Rng::new((self.time * 1000.0) as u64 ^ 0x1eaf);
        self.leaf_at = self.time + rng.range(1.4, 3.6);
        let (ox, oy, z) = self.tree_xf();
        for _ in 0..rng.int(2) + 1 {
            let i = rng.int(self.tree.particles.len());
            let p = self.tree.particles[i];
            let li = p.a as usize / MAX_SUBS;
            if p.c > 0.5 || li >= self.tree.lobes.len() || self.tree.lobes[li].dormant {
                continue;
            }
            let side = self.tree.lobes[li].side;
            self.fx.push(super::Fx {
                x: p.x * z + ox,
                y: p.y * z + oy,
                vx: side * rng.range(4.0, 14.0),
                vy: rng.range(-10.0, -2.0),
                life: 0.0,
                max: rng.range(3.5, 6.0),
                size: p.size * z.powf(0.42) * 0.9,
                bright: 0.85,
                kind: FxKind::Drift(rng.range(0.0, 6.28)),
            });
        }
    }

    /// Leaving a community: the branch loses hold all at once and pours straight down
    /// as dust, gone before it reaches the ground.
    pub(super) fn pour_branch(&mut self, b: Branch) {
        let Some(li) = self.lobe_of(b) else { return };
        if self.still_world() {
            return;
        }
        let (ox, oy, z) = self.tree_xf();
        let ground = self.ground_y();
        let mut rng = anim::Rng::new(li as u64 ^ (self.time * 977.0) as u64);
        let parts: Vec<_> = self.tree.particles.iter().filter(|p| p.a as usize / MAX_SUBS == li && p.a < world::TRUNK_REGION).copied().collect();
        let step = (parts.len() / 2600).max(1);
        for p in parts.iter().step_by(step) {
            self.fx.push(super::Fx {
                x: p.x * z + ox,
                y: p.y * z + oy,
                vx: rng.range(-6.0, 6.0),
                vy: rng.range(-4.0, 10.0),
                life: -rng.range(0.0, 0.22),
                max: rng.range(1.4, 2.2),
                size: p.size * z.powf(0.42),
                bright: p.bright * 0.9,
                kind: FxKind::Fall(ground),
            });
        }
    }

    /// Opening a conversation from the tree: its little branch breaks off and floats to
    /// the middle, growing, then falls apart as the conversation comes in.
    pub(super) fn break_away(&mut self, ch: Id) {
        if self.still_world() {
            return;
        }
        let Some((li, si)) = self.sub_of_channel(ch) else { return };
        let region = (li * MAX_SUBS + si) as f32;
        let (ox, oy, z) = self.tree_xf();
        let parts: Vec<_> = self.tree.particles.iter().filter(|p| p.a == region).copied().collect();
        if parts.is_empty() {
            return;
        }
        let (cx, cy) = parts.iter().fold((0.0, 0.0), |a, p| (a.0 + p.x, a.1 + p.y));
        let (cx, cy) = (cx / parts.len() as f32, cy / parts.len() as f32);
        let (col_x, col_w) = self.column();
        let (_, h) = self.logical();
        let (tx, ty) = (col_x + col_w * 0.5, h * 0.36);
        let grow = 2.2;
        let step = (parts.len() / 700).max(1);
        let dots = parts.iter().step_by(step).map(|p| ((p.x * z + ox), (p.y * z + oy), tx + (p.x - cx) * z * grow, ty + (p.y - cy) * z * grow, p.size * z.powf(0.42), p.bright)).collect();
        self.breakaway = Some(Breakaway { born: self.time, dots });
    }

    pub(super) fn draw_breakaway(&mut self) {
        let Some(bk) = self.breakaway.as_ref() else { return };
        let age = self.time - bk.born;
        if age > 1.1 {
            self.breakaway = None;
            return;
        }
        let pal = self.ui.pal;
        let p = anim::spring_step(age, 9.0, 0.62);
        let fade = 1.0 - anim::smoothstep(0.45, 1.05, age);
        let dots: Vec<_> = bk.dots.iter().map(|&(x0, y0, x1, y1, s, b)| (x0 + (x1 - x0) * p, y0 + (y1 - y0) * p - (p.min(1.0) * std::f32::consts::PI).sin() * 26.0, s, b)).collect();
        for (i, (x, y, s, b)) in dots.into_iter().enumerate() {
            // it falls apart from the edges in
            let f = fade * (1.0 - anim::smoothstep(0.55, 1.0, age + anim::hash01(i as u64) * 0.25));
            self.ui.circle(x, y, s.max(0.6), ui::with_alpha(pal.particle, b * f));
        }
        self.ui.wants_frame = true;
    }

    /// A message was sent: a seed leaves the figure's chest for the conversation's branch.
    pub(super) fn launch_seed(&mut self, ch: Id) {
        if self.still_world() {
            return;
        }
        let Some((li, si)) = self.sub_of_channel(ch) else { return };
        let Some(lobe) = self.tree.lobes.get(li) else { return };
        let to = lobe.subs.get(si).map(|s| s.centroid).unwrap_or(lobe.center);
        let from = self.figure_chest();
        let bow = 0.35 + 0.2 * anim::hash01((self.time * 1000.0) as u64);
        self.seeds.push(Seed { from, to, born: self.time, bow });
    }

    /// Seeds in flight and the flowers where they landed.
    pub(super) fn seeds_and_flowers(&mut self) {
        if self.seeds.is_empty() && self.flowers.is_empty() {
            return;
        }
        let pal = self.ui.pal;
        let (ox, oy, z) = self.tree_xf();
        let t = self.time;
        let mut landed = Vec::new();
        let seeds = std::mem::take(&mut self.seeds);
        let mut keep = Vec::new();
        for sd in seeds {
            let u = ((t - sd.born) / SEED_FLIGHT).clamp(0.0, 1.0);
            let to = (sd.to.0 * z + ox, sd.to.1 * z + oy);
            // up and over in an arc: a curve whose middle rises well above both ends
            let mid = ((sd.from.0 + to.0) * 0.5, sd.from.1.min(to.1) - (sd.from.0 - to.0).abs() * sd.bow);
            let e = anim::ease_in_out(u);
            let v = 1.0 - e;
            let p = (v * v * sd.from.0 + 2.0 * v * e * mid.0 + e * e * to.0, v * v * sd.from.1 + 2.0 * v * e * mid.1 + e * e * to.1);
            // the seed: a tight knot of bright dots in a little glow, dust trailing
            self.ui.glow(p.0, p.1, 9.0, ui::with_alpha(pal.ink, 0.22));
            for j in 0..9 {
                let a = j as f32 * 2.399 + t * 3.0;
                let r = (j as f32 / 9.0).sqrt() * 2.4;
                self.ui.circle(p.0 + a.cos() * r, p.1 + a.sin() * r, 0.75, ui::with_alpha(pal.ink, 0.95));
            }
            for j in 1..7 {
                let ub = (u - j as f32 * 0.025).max(0.0);
                let eb = anim::ease_in_out(ub);
                let vb = 1.0 - eb;
                let q = (vb * vb * sd.from.0 + 2.0 * vb * eb * mid.0 + eb * eb * to.0, vb * vb * sd.from.1 + 2.0 * vb * eb * mid.1 + eb * eb * to.1);
                self.ui.circle(q.0, q.1, 0.6, ui::with_alpha(pal.particle, 0.5 * (1.0 - j as f32 / 7.0)));
            }
            if u >= 1.0 {
                landed.push(sd.to);
            } else {
                keep.push(sd);
            }
        }
        self.seeds = keep;
        for at in landed {
            // it lands: a ring runs through the leaves and a tiny flower opens there
            self.ripple = Some((at.0, at.1, t));
            self.flowers.push(Flower { at, born: t, seed: (t * 977.0) as u64 });
            let p = (at.0 * z + ox, at.1 * z + oy);
            self.burst(p.0, p.1, 10, 0.4);
        }
        self.flowers.retain(|f| t - f.born < 9.0);
        if self.flowers.len() > 12 {
            self.flowers.remove(0);
        }
        let flowers: Vec<(f32, f32, f32, u64)> = self.flowers.iter().map(|f| (f.at.0 * z + ox, f.at.1 * z + oy, t - f.born, f.seed)).collect();
        let size = (z / self.base().max(0.01)).clamp(1.1, 2.5);
        for (x, y, age, seed) in flowers {
            let open = anim::spring_step(age, 10.0, 0.45);
            let fade = 1.0 - anim::smoothstep(6.5, 9.0, age);
            let tilt = anim::hash01(seed) * 6.28;
            // five petals of dots around a bright heart
            for p in 0..5 {
                let a = tilt + p as f32 / 5.0 * std::f32::consts::TAU;
                for d in 1..4 {
                    let r = d as f32 * 1.45 * open * size;
                    let w = (d as f32 * 0.6).sin() * 0.9 * size;
                    let (px, py) = (x + a.cos() * r - a.sin() * w * 0.3, y + a.sin() * r + a.cos() * w * 0.3);
                    self.ui.circle(px, py, 0.6 * size.min(1.4), ui::with_alpha(pal.ink, 0.85 * fade));
                }
            }
            self.ui.circle(x, y, 0.9 * size.min(1.4), ui::with_alpha(pal.ink, fade));
        }
        self.ui.wants_frame = true;
    }

    /// How visible the tree is right now (overlays quiet it).
    pub(super) fn tree_alpha(&self) -> f32 {
        match self.overlay {
            Overlay::Settings(_) | Overlay::Viewer(_) => 0.45,
            Overlay::Palette(_) => 0.3,
            // the cloud's words read over it; its branch still shows the thread
            Overlay::Cloud(_) => 0.5,
            _ => 1.0,
        }
    }

    /// Voice rooms with people in them, as groves on the tree: (channel, where on screen,
    /// people in it, how big a figure is drawn, how far its branch has stepped back).
    pub(super) fn grove_spots(&self) -> Vec<(Id, (f32, f32), Vec<Id>, f32, f32)> {
        let (ox, oy, z) = self.tree_xf();
        let base = self.base();
        let mut out = Vec::new();
        for (li, subs) in self.subs.iter().enumerate() {
            let Some(lobe) = self.tree.lobes.get(li) else { continue };
            if !self.lobe_open(li) {
                continue;
            }
            for (si, s) in subs.iter().enumerate() {
                let SubTarget::Channel(ch) = *s else { continue };
                if self.store.channel(ch).map(|c| c.kind != ChannelKind::Voice).unwrap_or(true) {
                    continue;
                }
                let mut people = self.sim.voice_users(ch);
                if self.voice.channel == Some(ch) && !people.contains(&self.store.me) {
                    people.push(self.store.me);
                }
                // from the underside of the branch, so they hang in the open
                let c = lobe.subs.get(si).map(|x| (x.centroid.0, x.low.1 - 3.0)).unwrap_or(lobe.center);
                let k = 0.19 * (z / base.max(0.01)).clamp(0.6, 3.0).max(1.0);
                let dim = self.region_hl.get(li * MAX_SUBS + si).map(|r| r[1]).unwrap_or(0.0);
                out.push((ch, (c.0 * z + ox, c.1 * z + oy), people, k, dim));
            }
        }
        out
    }

    /// Hanging groves: under a branch with people in voice the leaves part like a
    /// curtain into an archway and the lanterns hang in the dark it opens; when the last
    /// one leaves, the leaves fall gently back together. For the tree shader, per grove:
    /// (centre x, top, half width, how open) and (bottom), in world units.
    pub(super) fn arches(&mut self, dt: f32) -> ([[f32; 4]; 8], [[f32; 4]; 8]) {
        let mut a = [[0.0f32; 4]; 8];
        let mut b = [[0.0f32; 4]; 8];
        let (_, _, z) = self.tree_xf();
        let z = z.max(0.01);
        let base = self.base();
        let still = self.still_world();
        let me = self.store.me;
        let mut rooms: Vec<(Id, bool, [f32; 4], f32)> = Vec::new();
        for (li, subs) in self.subs.iter().enumerate() {
            let Some(lobe) = self.tree.lobes.get(li) else { continue };
            if !self.lobe_open(li) {
                continue;
            }
            for (si, s) in subs.iter().enumerate() {
                let SubTarget::Channel(ch) = *s else { continue };
                if self.store.channel(ch).map_or(true, |c| c.kind != ChannelKind::Voice) {
                    continue;
                }
                let mut n = self.sim.voice_users(ch).len();
                if self.voice.channel == Some(ch) && !self.sim.voice_users(ch).contains(&me) {
                    n += 1;
                }
                let Some(sub) = lobe.subs.get(si) else { continue };
                // the lanterns' scale on screen (as in `grove_spots`), back in world units
                let k = 0.19 * (z / base.max(0.01)).clamp(0.6, 3.0).max(1.0);
                let zs = (k / 0.19).max(1.3) / z;
                let (half, top, bottom) = if n > super::chorus::CHORUS_MIN {
                    // room for the orb on its vine
                    let (vine, r) = super::chorus::chorus_size(n, zs);
                    (r * 1.45 + 6.0 / z, sub.low.1 - 7.0, sub.low.1 + 4.0 * zs + vine + r * 2.25 + 12.0 / z)
                } else {
                    ((n.max(1) as f32 - 1.0) * 4.0 * zs + 15.0 * zs + 6.0 / z, sub.low.1 - 9.0, sub.low.1 + 56.0 * zs + 16.0 / z)
                };
                rooms.push((ch, n > 0, [sub.centroid.0, top, half, 0.0], bottom));
            }
        }
        // felled: the hollows stay open while the lanterns swing (it all shatters
        // together when the crown lands)
        let felled = self.fell_dead();
        for (ch, busy, _, _) in &rooms {
            let sp = self.arch_open.entry(*ch).or_insert_with(|| Spring::new(0.0, anim::apple(1.1, 0.9)));
            sp.set(if *busy && !felled { 1.0 } else { 0.0 });
            sp.update(dt);
            if still {
                sp.snap(sp.target);
            }
            if !sp.settled() {
                self.ui.wants_frame = true;
            }
        }
        let known: std::collections::HashSet<Id> = rooms.iter().map(|r| r.0).collect();
        self.arch_open.retain(|ch, sp| known.contains(ch) || sp.pos > 0.01);
        let mut open: Vec<([f32; 4], f32)> = rooms
            .iter()
            .filter_map(|(ch, _, g, bottom)| {
                let k = self.arch_open.get(ch).map_or(0.0, |s| s.pos.clamp(0.0, 1.0));
                (k > 0.001).then(|| ([g[0], g[1], g[2], k], *bottom))
            })
            .collect();
        open.sort_by(|x, y| y.0[3].partial_cmp(&x.0[3]).unwrap_or(std::cmp::Ordering::Equal));
        for (i, (g, bottom)) in open.into_iter().take(8).enumerate() {
            a[i] = g;
            b[i] = [bottom, 0.0, 0.0, 0.0];
        }
        (a, b)
    }

    /// The voice room whose grove is under a point (dropping your figure there joins it).
    pub(super) fn grove_at(&self, x: f32, y: f32) -> Option<Id> {
        self.grove_spots()
            .into_iter()
            .filter(|g| (x - g.1 .0).hypot(y - g.1 .1) < 34.0 + 60.0 * g.3)
            .min_by(|a, b| {
                let da = (x - a.1 .0).hypot(y - a.1 .1);
                let db = (x - b.1 .0).hypot(y - b.1 .1);
                da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
            })
            .map(|g| g.0)
    }

    /// People in voice rooms hang from their branch as Resonance Lanterns: a silk
    /// thread from a dark knot in the leaves, a teardrop of light at its end. Several
    /// hang at different heights like a wind chime and sway on the air. Speaking lights
    /// the core and shakes it, the thread goes taut and bright, loud peaks send a ring
    /// out and a ripple up into the leaves. Muted: dim, a little shrunk, sagging.
    /// Deafened: a hard dark shell on a dead thread, still. Hover one for the name, drag
    /// it up or down for their volume, click it to mute them for yourself. Joining, a
    /// thread drops and a seed blooms into the lantern; leaving, the thread snaps and
    /// the lantern falls away as dust. While your figure is carried, every knot glows
    /// as a place to put it down.
    pub(super) fn groves(&mut self) {
        if !self.tree_ready() || matches!(self.overlay, Overlay::Settings(_) | Overlay::Palette(_)) || self.fell_dead() {
            return;
        }
        let pal = self.ui.pal;
        let t = self.time;
        let dt = self.ui.dt.min(0.05);
        let still = self.still_world();
        let alpha_all = self.tree_alpha() * self.fell_tree_alpha();
        let carrying = self.corner_carrying();
        let (mx, my) = self.ui.mouse();
        let target = if carrying { self.grove_at(mx, my) } else { None };
        let me = self.store.me;
        let spots = self.grove_spots();
        // who left since last frame: their lanterns fall
        let present: std::collections::HashSet<(Id, Id)> = spots.iter().flat_map(|g| g.2.iter().map(move |u| (g.0, *u))).collect();
        let (ox, oy, z) = self.tree_xf();
        for (key, l) in self.lanterns.iter_mut() {
            if !present.contains(key) && l.gone.is_none() {
                l.gone = Some(t);
            }
        }
        let mut falls: Vec<(f32, f32, f32, bool)> = Vec::new();
        for (ch, (cx, cy), people, k, dim) in spots.iter().cloned() {
            let zs = (k / 0.19).max(1.3);
            let offer = if carrying {
                if target == Some(ch) {
                    1.0
                } else {
                    0.45
                }
            } else {
                0.0
            };
            let alpha = alpha_all * (1.0 - 0.8 * dim.clamp(0.0, 1.0)).max(offer);
            let gone_here: Vec<Id> = self.lanterns.iter().filter(|(kk, l)| kk.0 == ch && l.gone.is_some()).map(|(kk, _)| kk.1).collect();
            if people.is_empty() && gone_here.is_empty() && offer <= 0.0 {
                continue;
            }
            // the knot in the leaves they hang from (it goes over with the tree when it
            // is felled, and what hangs from it swings)
            let ((kx, ky), kacc) = self.fell_hang(cx, cy + 4.0 * zs);
            // a crowd: one Chorus Node instead of a lantern each (the branch swells)
            let chorus = people.len() > super::chorus::CHORUS_MIN;
            let (knots, kr) = if chorus { (34, 6.0) } else { (16, 3.6) };
            for j in 0..knots {
                let a = j as f32 * 2.399;
                let r = (j as f32 / knots as f32).sqrt() * kr * zs;
                self.ui.circle(kx + a.cos() * r, ky + a.sin() * r * 0.7, 0.75 * zs.max(0.8), ui::with_alpha(ui::mix(pal.bg, pal.dim, 0.6), 0.9 * alpha));
            }
            self.chorus_node(ch, (kx, ky), &people, zs, alpha, chorus, kacc);
            if chorus {
                for (kk, l) in self.lanterns.iter_mut() {
                    if kk.0 == ch && l.retract.is_none() && l.gone.is_none() {
                        l.retract = Some(t);
                    }
                }
            }
            if offer > 0.0 {
                // a ring of dust where the figure would be put down
                let r = 16.0 * zs + 8.0;
                for j in 0..36 {
                    let ang = j as f32 / 36.0 * std::f32::consts::TAU + t * 0.5;
                    self.ui.circle(kx + ang.cos() * r, ky + 14.0 * zs + ang.sin() * r * 0.45, 0.7, ui::with_alpha(pal.ink, 0.5 * offer * alpha));
                }
                self.ui.wants_frame = true;
            }
            let mut hang: Vec<Id> = people.clone();
            hang.extend(gone_here.iter().copied());
            let n = people.len().max(1);
            for (i, u) in hang.iter().enumerate() {
                let key = (ch, *u);
                let fresh = !self.lanterns.contains_key(&key);
                if fresh && chorus {
                    continue;
                }
                if fresh {
                    // someone new: a thread drops and a seed blooms (a chime when it's
                    // your room)
                    let born = if self.lanterns_seen { t } else { t - 5.0 };
                    if self.lanterns_seen {
                        self.weave_on_voice(ch, *u);
                    }
                    self.lanterns.insert(key, Lantern::new(*u, born));
                }
                // how loud, and whether muted or deafened
                let (amp, muted, deaf) = if *u == me {
                    (if self.voice.muted || self.voice.deafened { 0.0 } else { self.voice.my_level.min(1.0) }, self.voice.muted, self.voice.deafened)
                } else if self.voice.channel == Some(ch) {
                    let a = self.voice.participants.iter().find(|p| p.user == *u).map(|p| p.amp).unwrap_or(0.0);
                    (a, sim_muted(*u), sim_deaf(*u))
                } else {
                    let l = self.lanterns.get_mut(&key).unwrap();
                    let a = if sim_muted(*u) || sim_deaf(*u) { 0.0 } else { l.speech.update(t, dt, false) };
                    (a, sim_muted(*u), sim_deaf(*u))
                };
                let vol = self.user_volume(*u);
                let local_mute = self.store.settings.user_muted.contains(u);
                // how settled they are here (a keeper's lantern is fuller and brighter,
                // a newcomer's sparse and faint), and a grey mist when quieted
                let standing = self.standing_of(*u, ch);
                let (mist, _) = self.moderation_look(*u, ch);
                let removed = self.community_of(ch).map_or(false, |c| self.removed.contains_key(&(c, *u)));
                let ph = anim::hash01(*u ^ ch) * std::f32::consts::TAU;
                let slot = i.min(n - 1) as f32 - (n as f32 - 1.0) * 0.5;
                let base_len = (16.0 + 13.0 * anim::hash01(*u ^ 0x7a11 ^ ch)) * zs;
                let l = self.lanterns.get_mut(&key).unwrap();
                l.amp = amp;
                let age = t - l.born;
                // the thread: shorter the louder you've made them, longer when muted
                let len = base_len * (1.38 - 0.38 * vol.min(2.0) / 1.0).max(0.55) * if muted { 1.15 } else { 1.0 };
                let drop = if still { 1.0 } else { anim::ease_out_cubic((age / 0.35).clamp(0.0, 1.0)) };
                let bloom = if still { 1.0 } else { anim::spring_step(age - 0.3, 11.0, 0.45).max(0.0) };
                // the sway on the air (a deafened one hangs frozen), and the swing when
                // the tree it hangs from falls
                l.swing.step(dt, kacc, len + 5.0 * zs);
                let sway = if deaf || still { 0.0 } else { (t * 0.7 + ph).sin() * 0.11 + (t * 0.31 + ph * 1.7).sin() * 0.05 + (self.wake[0] * 0.0004).clamp(-0.2, 0.2) } + l.swing.th;
                let ax = kx + slot * 7.0 * zs;
                // a crowd forming: the thread draws back up into the branch
                let retract = l.retract.map_or(0.0, |r| if still { 1.0 } else { anim::ease_in_out(((t - r) / 0.35).min(1.0)) });
                let len = len * (1.0 - retract);
                let mut lx = ax + sway.sin() * len * drop;
                let mut ly = ky + sway.cos() * len * drop;
                if retract >= 1.0 {
                    continue;
                }
                // the pointer: a lantern reaches toward it
                let near = (mx - lx).hypot(my - ly) < 13.0 * zs.max(1.0) + 6.0 && l.gone.is_none() && self.ui.input.mouse_in;
                l.hover.set(if near || l.dragging.is_some() { 1.0 } else { 0.0 });
                l.hover.update(dt);
                if l.hover.pos > 0.01 {
                    let (dx, dy) = (mx - lx, my - ly);
                    let d = dx.hypot(dy).max(1.0);
                    lx += dx / d * (d.min(10.0)) * 0.4 * l.hover.pos;
                    ly += dy / d * (d.min(10.0)) * 0.4 * l.hover.pos;
                }
                // muting snaps back with a bounce when lifted
                let mute_k = if still {
                    if muted {
                        1.0
                    } else {
                        0.0
                    }
                } else {
                    let since = t - l.mute_at;
                    if muted != l.was_muted {
                        l.was_muted = muted;
                        l.mute_at = t;
                    }
                    if muted {
                        anim::smoothstep(0.0, 0.25, since)
                    } else {
                        1.0 - anim::spring_step(since, 14.0, 0.35)
                    }
                };
                if let Some(gone) = l.gone {
                    // the thread snaps and pulls back up; the lantern falls as dust
                    let ga = t - gone;
                    if !l.fell {
                        l.fell = true;
                        falls.push((lx, ly, zs, removed));
                    }
                    let back = 1.0 - anim::ease_out_cubic((ga / 0.4).clamp(0.0, 1.0));
                    let n2 = (8.0 * back) as usize;
                    for j in 0..n2 {
                        let u2 = j as f32 / 8.0;
                        self.ui.circle(ax + (lx - ax) * u2 * back, ky + (ly - ky) * u2 * back, 0.55, ui::with_alpha(pal.soft, 0.4 * alpha));
                    }
                    continue;
                }
                l.pos = (lx, ly, zs);
                let bright = (0.55 + 0.45 * vol.min(1.5)) * if local_mute { 0.35 } else { 1.0 } * (0.68 + 0.32 * standing) * (1.0 - 0.45 * mist) * (1.0 - retract);
                // the silk thread: bright and straight while they speak, sagging muted,
                // dark when deafened
                let taut = (amp * 2.0).min(1.0);
                let ta = if deaf { 0.08 } else { 0.22 + 0.5 * taut * (1.0 - mute_k) } * alpha;
                let threads = (len * drop / 2.2).max(3.0) as usize;
                for j in 0..threads {
                    let u2 = j as f32 / threads as f32;
                    let sag = (u2 * std::f32::consts::PI).sin() * (2.5 * mute_k + 0.8 * (1.0 - taut)) * zs;
                    let shake = if taut > 0.2 && !still { (t * 61.0 + u2 * 9.0).sin() * 0.5 * taut * (u2 * std::f32::consts::PI).sin() } else { 0.0 };
                    let (x, y) = (ax + (lx - ax) * u2 + sag * 0.6 + shake, ky + (ly - ky) * u2 + sag * 0.3);
                    self.ui.circle(x, y, 0.5 * zs.max(0.9), ui::with_alpha(ui::mix(pal.soft, pal.ink, taut), ta));
                }
                if bloom <= 0.0 {
                    // still dropping: a seed of light at the end of the thread
                    self.ui.circle(lx, ly, 1.1 * zs.max(0.9), ui::with_alpha(pal.ink, 0.9 * alpha));
                    continue;
                }
                // (no dark behind it: the leaves have drawn apart, the dark of the
                // hollow is the open night itself)
                // the lantern: a teardrop, dense and bright at the core, sparse at the edge
                let breathe = if still { 1.0 } else { 1.0 + 0.08 * (t / 4.0 * std::f32::consts::TAU + ph).sin() };
                let size = (1.0 + 0.22 * amp * (1.0 - mute_k)) * (1.0 - 0.15 * mute_k) * bloom * breathe * (0.86 + 0.2 * standing);
                let (w, h) = (5.4 * zs * size, 10.0 * zs * size);
                let jit = if still || deaf { 0.0 } else { amp * 1.3 * zs.max(1.0) * (1.0 - mute_k) * (1.0 - 0.7 * mist) };
                let core_boost = 1.0 + 1.6 * amp * (1.0 - mute_k);
                let n_dots = ((if deaf { 40.0 } else { 46.0 + amp * 24.0 }) * (0.62 + 0.45 * standing)) as usize;
                for j in 0..n_dots {
                    let h1 = anim::hash01((*u).wrapping_mul(31) ^ j as u64);
                    let h2 = anim::hash01((*u).wrapping_mul(17) ^ (j as u64) << 8);
                    let h3 = anim::hash01((*u).wrapping_mul(13) ^ (j as u64) << 16);
                    let (x, y, rr) = if deaf {
                        // crystallised: a hard little sphere
                        let a = h1 * std::f32::consts::TAU;
                        let r = 0.55 + 0.45 * h2.sqrt();
                        (a.cos() * r * w * 0.8, h * 0.55 + a.sin() * r * w * 0.8, r)
                    } else {
                        let v = h1.powf(0.7);
                        let prof = (std::f32::consts::PI * v.powf(0.8)).sin().max(0.0) * (0.35 + 0.65 * v);
                        let a = h2 * std::f32::consts::TAU;
                        let rr = h3.sqrt();
                        (a.cos() * prof * rr * w, v * h, rr)
                    };
                    let jx = if jit > 0.0 { (t * 43.0 + j as f32 * 1.7).sin() * jit } else { 0.0 };
                    let jy = if jit > 0.0 { (t * 37.0 + j as f32 * 2.3).cos() * jit * 0.6 } else { 0.0 };
                    let core = 1.0 - rr;
                    let col = if deaf { ui::mix(pal.dim, pal.soft, 0.3 * (1.0 - rr)) } else { ui::mix(pal.dim, pal.ink, (0.25 + 0.75 * core * (1.0 - 0.7 * mute_k)).min(1.0)) };
                    let a = if deaf { 0.85 } else { (0.3 + 0.7 * core) * (core_boost * core + (1.0 - core)).min(1.6) * (1.0 - 0.5 * mute_k) };
                    self.ui.circle(lx + x + jx, ly + y + jy, (0.5 + 0.35 * core) * zs.max(0.85), ui::with_alpha(col, (a * bright).min(1.0) * alpha));
                }
                if !deaf {
                    self.ui.glow(lx, ly + h * 0.6, w * 2.2, ui::with_alpha(pal.ink, (0.08 + 0.3 * amp * (1.0 - mute_k)) * bright * alpha));
                }
                // a keeper of the place: a small crown of light over the lantern
                if standing >= 0.99 && !deaf {
                    for c in 0..3 {
                        let cxo = (c as f32 - 1.0) * 2.2 * zs;
                        self.ui.circle(lx + cxo, ly - 2.6 * zs - (c == 1) as i32 as f32 * 1.2 * zs, 0.6 * zs.max(0.9), ui::with_alpha(pal.ink, 0.8 * alpha * bright.min(1.0)));
                    }
                }
                // quieted here: a grey mist settles round it, muffling its light
                if mist > 0.01 {
                    for j in 0..30u64 {
                        let h1 = anim::hash01(j ^ *u ^ 0x4d15);
                        let h2 = anim::hash01(j.wrapping_mul(7) ^ *u);
                        let ang = h1 * std::f32::consts::TAU + if still { 0.0 } else { t * (0.15 + 0.2 * h2) };
                        let rr = 0.5 + 0.5 * h2;
                        let (x, y) = (lx + ang.cos() * rr * w * 2.3, ly + h * 0.5 + ang.sin() * rr * h * 0.95);
                        self.ui.circle(x, y, 0.7 * zs.max(0.9), ui::with_alpha(ui::mix(pal.dim, pal.soft, 0.3), 0.42 * mist * alpha));
                    }
                    self.ui.glow(lx, ly + h * 0.5, w * 2.6, ui::with_alpha(pal.dim, 0.1 * mist * alpha));
                }
                // muted for you: a fine vine wound around it
                if local_mute {
                    for j in 0..18 {
                        let u2 = j as f32 / 18.0;
                        let a = u2 * 9.0;
                        self.ui.circle(lx + a.cos() * w * 0.9, ly + u2 * h + a.sin() * 0.8, 0.5 * zs.max(0.9), ui::with_alpha(pal.soft, 0.7 * alpha));
                    }
                }
                // a loud peak: a ring out across the dark, and a ripple up into the leaves
                if amp > 0.72 && t - l.peak_at > 0.6 && !still && (1.0 - mute_k) > 0.5 {
                    l.peak_at = t;
                    let wy = (ky - oy) / z.max(0.01);
                    let wx = (ax - ox) / z.max(0.01);
                    self.ripple = Some((wx, wy, t));
                    for j in 0..22 {
                        let a = j as f32 / 22.0 * std::f32::consts::TAU;
                        self.fx.push(super::Fx { x: lx, y: ly + h * 0.6, vx: a.cos() * 46.0, vy: a.sin() * 12.0, life: 0.0, max: 0.55, size: 0.6, bright: 0.7, kind: FxKind::Burst });
                    }
                }
                // now and then one sheds a mote of light that drifts down
                if !still && !deaf && anim::hash01((t * 2.0) as u64 ^ *u) < 0.004 {
                    self.fx.push(super::Fx { x: lx + (h1_of(*u, t) - 0.5) * w, y: ly + h, vx: 0.0, vy: 6.0, life: 0.0, max: 2.4, size: 0.55, bright: 0.7, kind: FxKind::Drift(ph) });
                }
                // hovered: the name, made of a little dust
                let l = self.lanterns.get_mut(&key).unwrap();
                let hv = l.hover.pos;
                let rect = ui::Rect::new(lx - w - 6.0, ly - 4.0, w * 2.0 + 12.0, h + 10.0);
                let id = ui::id2(ui::id("lantern"), *u ^ ch.rotate_left(17));
                let resp = self.ui.interact(id, rect, crate::platform::CursorIcon::Hand);
                if resp.pressed {
                    let music_host = self.echo.playing.as_ref().map_or(false, |p| p.ch == ch && p.host == *u);
                    let v0 = if music_host { self.store.settings.music_volume } else { self.user_volume(*u) };
                    if let Some(l) = self.lanterns.get_mut(&key) {
                        l.dragging = Some((my, v0));
                    }
                }
                let drag = self.lanterns.get(&key).and_then(|l| l.dragging);
                if let Some((y0, v0)) = drag {
                    if self.ui.input.down[0] {
                        // up is louder (whoever plays music: only the music, for you)
                        let v = (v0 + (y0 - my) / (60.0 * zs.max(1.0))).clamp(0.0, 2.0);
                        if self.echo.playing.as_ref().map_or(false, |p| p.ch == ch && p.host == *u) {
                            self.store.settings.music_volume = v.min(1.5);
                            self.store.touch();
                        } else {
                            self.set_user_volume(*u, v);
                        }
                    } else {
                        let moved = (my - y0).abs() > 4.0;
                        if let Some(l) = self.lanterns.get_mut(&key) {
                            l.dragging = None;
                        }
                        if !moved && *u != me {
                            self.toggle_user_mute(*u);
                        }
                    }
                }
                if hv > 0.02 {
                    let name = self.store.user(*u).name.clone();
                    let ts = self.ts();
                    let st = crate::text::Style::new(crate::font::Font::Regular, 12.0 * ts, ui::with_alpha(pal.ink, hv * alpha));
                    let music_host = self.echo.playing.as_ref().map_or(false, |p| p.ch == ch && p.host == *u && !p.paused);
                    let label = if music_host {
                        format!("{name}  music {:.0}%", self.store.settings.music_volume * 100.0)
                    } else if drag.is_some() || (vol - 1.0).abs() > 0.02 {
                        format!("{name}  {:.0}%", vol * 100.0)
                    } else {
                        name
                    };
                    self.ui.label(&label, lx + w + 8.0, ly + h * 0.35 - 7.0 * ts, st, crate::ui::TextFx::Appear { t: hv * 0.4, stagger: 0.015, rise: 3.0 });
                    self.ui.wants_frame = true;
                }
            }
            // a music helper: a firefly orbiting the grove, flashing on the beat
            // (clicked, it rests on the knot and the music pauses; again, it flies)
            // (the jellyfish has taken its place: see echo.rs)
            let firefly = false;
            if firefly && !people.is_empty() && alpha > 0.05 {
                let paused = self.firefly_paused.contains(&ch);
                let beat = t * 92.0 / 60.0;
                let flash = if paused || still { 0.25 } else { (1.0 - beat.fract()).powi(5) };
                let orbit = |tt: f32| -> (f32, f32) {
                    let a = tt * 0.85 + anim::hash01(ch) * 6.0;
                    (kx + a.cos() * 30.0 * zs, ky + 18.0 * zs + a.sin() * 10.0 * zs)
                };
                let (fx, fy) = if paused || still {
                    (kx + 4.0 * zs, ky + 1.0 * zs)
                } else {
                    let (x, y) = orbit(t);
                    (x, y - flash * 2.0)
                };
                if !paused && !still {
                    for k in 1..5 {
                        let (px, py) = orbit(t - k as f32 * 0.07);
                        self.ui.circle(px, py, 0.5, ui::with_alpha(pal.ink, alpha * 0.22 * (1.0 - k as f32 / 5.0)));
                    }
                }
                let resp = self.ui.interact(ui::id2(ui::id("firefly"), ch), ui::Rect::new(fx - 9.0, fy - 9.0, 18.0, 18.0), crate::platform::CursorIcon::Hand);
                if resp.clicked {
                    if !self.firefly_paused.remove(&ch) {
                        self.firefly_paused.insert(ch);
                    }
                }
                self.ui.glow(fx, fy, (6.0 + 13.0 * flash) * zs.min(1.6), ui::with_alpha(pal.ink, alpha * (0.2 + 0.5 * flash + 0.15 * resp.hover_t)));
                self.ui.circle(fx, fy, 1.5 + 0.7 * flash, ui::with_alpha(pal.ink, alpha * (0.65 + 0.35 * flash)));
                self.ui.wants_frame = true;
            }
            if !people.is_empty() {
                self.ui.wants_frame = true;
            }
        }
        // lanterns that fell: a loose cloud of grey dust raining into the grass (someone
        // removed melts down into it slowly and calmly, one grain after another)
        let ground = self.ground_y();
        for (x, y, zs, calm) in falls {
            if still {
                continue;
            }
            let (n, spread, wait, max) = if calm { (56, 12.0, 0.9, 2.8) } else { (30, 8.0, 0.12, 1.6) };
            for j in 0..n {
                let h = anim::hash01(j as u64 ^ (x.to_bits() as u64));
                self.fx.push(super::Fx {
                    x: x + (h - 0.5) * spread * zs,
                    y: y + anim::hash01(j as u64 * 7) * 10.0 * zs,
                    vx: (h - 0.5) * if calm { 4.0 } else { 10.0 },
                    vy: 0.0,
                    life: -h * wait,
                    max,
                    size: 0.6,
                    bright: if calm { 0.45 } else { 0.6 },
                    kind: FxKind::Fall(ground),
                });
            }
        }
        self.lanterns.retain(|_, l| l.gone.map(|g| t - g < 0.6).unwrap_or(true) && l.retract.map_or(true, |r| t - r < 0.4));
        self.lanterns_seen = true;
    }

    /// Your own volume for someone (0 to 2, 1 as they are).
    pub(super) fn user_volume(&self, u: Id) -> f32 {
        self.store.settings.user_volume.iter().find(|x| x.0 == u).map(|x| x.1).unwrap_or(1.0)
    }

    pub(super) fn set_user_volume(&mut self, u: Id, v: f32) {
        let v = (v * 100.0).round() / 100.0;
        let list = &mut self.store.settings.user_volume;
        match list.iter_mut().find(|x| x.0 == u) {
            Some(x) => x.1 = v,
            None => list.push((u, v)),
        }
        list.retain(|x| (x.1 - 1.0).abs() > 0.001);
        self.store.touch();
    }

    /// Mute someone for yourself only (their lantern dims, a vine winds round it).
    pub(super) fn toggle_user_mute(&mut self, u: Id) {
        let list = &mut self.store.settings.user_muted;
        if let Some(i) = list.iter().position(|x| *x == u) {
            list.remove(i);
        } else {
            list.push(u);
        }
        self.store.touch();
    }
}

/// A person hanging in a grove as a lantern.
pub struct Lantern {
    pub born: f32,
    pub gone: Option<f32>,
    pub fell: bool,
    pub speech: crate::demo::Speech,
    pub amp: f32,
    pub hover: Spring,
    /// Being dragged: where the press began and the volume then.
    pub dragging: Option<(f32, f32)>,
    pub peak_at: f32,
    pub was_muted: bool,
    pub mute_at: f32,
    /// Swinging on its thread (the tree falling).
    pub swing: super::chorus::Pendulum,
    /// Drawing back up into the branch (a crowd became a Chorus Node): since when.
    pub retract: Option<f32>,
    /// Where it was last drawn, and the groves' scale then (for the burst).
    pub pos: (f32, f32, f32),
}

impl Lantern {
    pub fn new(u: Id, born: f32) -> Lantern {
        Lantern {
            born,
            gone: None,
            fell: false,
            speech: crate::demo::Speech::new(u ^ 0x1a47),
            amp: 0.0,
            hover: Spring::new(0.0, (14.0, 0.8)),
            dragging: None,
            peak_at: -10.0,
            was_muted: false,
            mute_at: -10.0,
            swing: Default::default(),
            retract: None,
            pos: (0.0, 0.0, 0.0),
        }
    }
}

/// In the demo, some people sit muted or deafened.
fn sim_muted(u: Id) -> bool {
    anim::hash01(u ^ 0x3a7e) < 0.18
}

fn sim_deaf(u: Id) -> bool {
    !sim_muted(u) && anim::hash01(u ^ 0xdea7) < 0.1
}

fn h1_of(u: Id, t: f32) -> f32 {
    anim::hash01(u ^ (t * 10.0) as u64)
}
