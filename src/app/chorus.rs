//! The Chorus Node. A voice room with more than five people in it does not hang a
//! lantern for each: their threads draw back up into the branch, the branch swells,
//! and a single orb forms under it on a thick braided vine, a small galaxy of pollen.
//! The more people, the denser and brighter it is (six make a delicate one, eighty a
//! big bright sphere).
//!
//! - It always trembles: as hard as the room is loud (a full room talking looks about
//!   to burst), and when the room is silent it rests on a slow heartbeat.
//! - Someone speaking sends a bright streak from its middle out through its surface,
//!   lingering a moment. Rest the pointer on a streak and their name comes up.
//! - Click it and it breaks into a ring: the core stays, everyone is a dot circling
//!   it. The ring slows and parts round the pointer; rest on a dot for the name. Drag
//!   a dot in toward the core and they get louder (it sinks into it), out and they get
//!   quieter (dimmer, slower), all the way off the ring and it turns into a small grey
//!   stone and drops away: muted. The stones rest in a little cairn under the ring;
//!   click one to hear them again. While you tune someone a faint thread runs from
//!   your figure's chest to their dot.
//! - Someone joining is a spark shooting in out of the dark and sinking into it (it
//!   brightens and swells a hair); someone leaving, a spark thrown out that fades.
//! - Felled, it swings on its vine as the tree goes over, its ring scattering in a
//!   spiral, and when the crown hits the ground it bursts into dust and the ring's
//!   dots rain into the grass.
//!
//! Lanterns hang from the falling tree the same way, as pendulums on their threads
//! (`Pendulum`), and burst when it lands.

use super::{App, Fx, FxKind};
use crate::anim::{self, Spring};
use crate::font::Font;
use crate::model::Id;
use crate::platform::CursorIcon;
use crate::text::Style;
use crate::ui::{self, Rect, TextFx};
use std::collections::HashMap;

const TAU: f32 = std::f32::consts::TAU;
const PI: f32 = std::f32::consts::PI;

/// More than this many people in a room: a Chorus Node instead of lanterns.
pub const CHORUS_MIN: usize = 5;

/// The node's vine and orb radius on screen for `n` people (`zs`: the groves' scale).
pub fn chorus_size(n: usize, zs: f32) -> (f32, f32) {
    (20.0 * zs, (7.0 + 3.2 * (n as f32).sqrt()) * zs)
}

/// Something hanging on a thread from a point that moves (a lantern, the orb): the
/// angle from straight down (positive to the right) and how fast it turns.
#[derive(Clone, Copy, Default, Debug)]
pub struct Pendulum {
    pub th: f32,
    pub w: f32,
}

impl Pendulum {
    /// A step: `acc` is the acceleration of the point it hangs from (px/s², y down).
    pub fn step(&mut self, dt: f32, acc: (f32, f32), len: f32) {
        const G: f32 = 1500.0;
        let n = ((dt / 0.004).ceil() as usize).clamp(1, 24);
        let h = dt / n as f32;
        let l = len.max(4.0);
        for _ in 0..n {
            let a = (-acc.0 * self.th.cos() - (G - acc.1) * self.th.sin()) / l - 1.1 * self.w;
            self.w += a * h;
            self.th += self.w * h;
        }
        self.th = self.th.clamp(-2.9, 2.9);
        if !self.th.is_finite() || !self.w.is_finite() {
            *self = Pendulum::default();
        }
    }
}

pub struct Chorus {
    pub born: f32,
    /// Too few now (back to lanterns): when it began to dissolve.
    pub gone: Option<f32>,
    /// Orb (0) or ring (1).
    pub open: Spring,
    /// Swells a hair when someone joins.
    pub swell: Spring,
    /// Brightens when someone joins, fading.
    pub flash: f32,
    pub members: Vec<Id>,
    seen: bool,
    /// Sparks: when, joining (in) or leaving (out), the direction, where from.
    sparks: Vec<(f32, bool, f32, (f32, f32))>,
    /// Streaks from the middle: who, (when, which way).
    flares: HashMap<Id, (f32, f32)>,
    speech: HashMap<Id, crate::demo::Speech>,
    energy: f32,
    ring_phase: f32,
    ring_speed: Spring,
    drag: Option<Id>,
    /// Muted just now: their stone dropping out of the ring (who, when, from).
    falling: Vec<(Id, f32, (f32, f32))>,
    /// Heard again: rising back from the cairn into the ring (since when).
    rising: HashMap<Id, f32>,
    pub swing: Pendulum,
    /// As last drawn: the orb's middle and radius, how many dots, and the ring's dots.
    pub last: (f32, f32, f32, usize),
    pub ring_dots: Vec<(f32, f32)>,
}

impl Chorus {
    fn new(t: f32, members: &[Id]) -> Chorus {
        Chorus {
            born: t,
            gone: None,
            open: Spring::new(0.0, anim::apple(0.55, 0.62)),
            swell: Spring::new(1.0, anim::apple(0.5, 0.45)),
            flash: 0.0,
            members: members.to_vec(),
            seen: false,
            sparks: Vec::new(),
            flares: HashMap::new(),
            speech: HashMap::new(),
            energy: 0.0,
            ring_phase: 0.0,
            ring_speed: Spring::new(0.3, (4.0, 1.0)),
            drag: None,
            falling: Vec::new(),
            rising: HashMap::new(),
            swing: Pendulum::default(),
            last: (0.0, 0.0, 0.0, 0),
            ring_dots: Vec::new(),
        }
    }
}

/// A heartbeat: two quick beats, then rest (0..1).
fn heartbeat(t: f32) -> f32 {
    let b = (t * 0.95).fract();
    (-((b - 0.04) / 0.035).powi(2)).exp() + 0.6 * (-((b - 0.2) / 0.035).powi(2)).exp()
}

impl App {
    /// The node for a room (formed, forming or dissolving). `active`: enough people
    /// for one. `acc`: how the knot is speeding up (the tree falling).
    pub(super) fn chorus_node(&mut self, ch: Id, knot: (f32, f32), people: &[Id], zs: f32, alpha: f32, active: bool, acc: (f32, f32)) {
        let t = self.time;
        let dt = self.ui.dt.min(0.05);
        let still = self.still_world();
        match self.choruses.get_mut(&ch) {
            None if !active => return,
            None => {
                self.choruses.insert(ch, Chorus::new(if self.lanterns_seen { t } else { t - 5.0 }, people));
            }
            Some(c) => {
                if active && c.gone.is_some() {
                    c.gone = None;
                    c.born = t - 0.3;
                } else if !active && c.gone.is_none() {
                    c.gone = Some(t);
                    c.open.set(0.0);
                }
            }
        }
        let Some(mut c) = self.choruses.remove(&ch) else { return };
        if let Some(g) = c.gone {
            if t - g > 0.5 || still {
                return;
            }
        }
        let pal = self.ui.pal;
        let me = self.store.me;
        let (mx, my) = self.ui.mouse();
        let form = if still { 1.0 } else { anim::smoothstep(0.0, 0.7, t - c.born) };
        let fade = c.gone.map_or(1.0, |g| 1.0 - anim::smoothstep(0.0, 0.45, t - g));
        let a = alpha * fade;
        let n = people.len().max(1);
        let (vine, r0) = chorus_size(n, zs);
        // ---- who is speaking, and how loud the room is
        let mine = self.voice.channel == Some(ch);
        let mut amps: Vec<(Id, f32)> = Vec::with_capacity(people.len());
        for &u in people {
            let amp = if u == me {
                if self.voice.muted || self.voice.deafened {
                    0.0
                } else {
                    self.voice.my_level.min(1.0)
                }
            } else if mine && self.voice.participants.iter().any(|p| p.user == u) {
                self.voice.participants.iter().find(|p| p.user == u).map_or(0.0, |p| p.amp)
            } else if anim::hash01(u ^ 0xc405) < 0.14 {
                // in a crowd most listen; a few talk now and then
                c.speech.entry(u).or_insert_with(|| crate::demo::Speech::new(u ^ 0xc405)).update(t, dt, false)
            } else {
                0.0
            };
            let muted_here = self.store.settings.user_muted.contains(&u);
            amps.push((u, if muted_here { 0.0 } else { amp * self.user_volume(u).min(1.5) }));
        }
        let total: f32 = amps.iter().map(|x| x.1).sum();
        let target = (total / 2.2).min(1.0);
        c.energy += (target - c.energy) * (1.0 - (-dt * 6.0).exp());
        let e = if still { 0.0 } else { c.energy };
        // ---- joining and leaving: sparks
        if c.seen && c.gone.is_none() && !still {
            let (lw, lh) = self.logical();
            for &u in people {
                if !c.members.contains(&u) {
                    let ang = anim::hash01(u ^ (t * 100.0) as u64) * TAU;
                    let from = (lw * 0.5 + ang.cos() * lw * 0.75, lh * 0.4 + ang.sin() * lh * 0.7);
                    c.sparks.push((t, true, ang, from));
                }
            }
            for &u in &c.members {
                if !people.contains(&u) {
                    let ang = anim::hash01(u ^ 0x5eed ^ (t * 100.0) as u64) * TAU;
                    c.sparks.push((t, false, ang, (0.0, 0.0)));
                }
            }
        }
        c.members = people.to_vec();
        c.seen = true;
        c.flash = (c.flash - dt * 1.4).max(0.0);
        c.swell.update(dt);
        // ---- hanging: on the vine from the knot, swinging when the tree falls
        let len = vine + r0;
        c.swing.step(dt, acc, len);
        let sway = if still { 0.0 } else { (t * 0.6 + anim::hash01(ch) * 6.0).sin() * 0.05 + (self.wake[0] * 0.0003).clamp(-0.15, 0.15) };
        let th = c.swing.th + sway;
        let grow_len = len * (0.35 + 0.65 * form);
        let o = (knot.0 + th.sin() * grow_len, knot.1 + th.cos() * grow_len);
        let hb = if still { 0.0 } else { heartbeat(t + anim::hash01(ch) * 3.0) };
        let r = r0 * form * c.swell.pos * (1.0 + 0.045 * hb * (1.0 - e) + 0.1 * e);
        // a dark hollow behind it, so its light reads against the leaves
        self.ui.glow(o.0, o.1, r * 1.7, ui::with_alpha(pal.bg, 0.55 * a));
        // ---- the vine: three strands braided round each other
        let top = (o.0 - th.sin() * r, o.1 - th.cos() * r);
        let (vx, vy) = (top.0 - knot.0, top.1 - knot.1);
        let vl = vx.hypot(vy).max(1.0);
        let (nx, ny) = (-vy / vl, vx / vl);
        let steps = (vl / 1.6) as usize + 2;
        for s in 0..3 {
            for j in 0..steps {
                let u = j as f32 / steps as f32;
                let tw = u * 13.0 + s as f32 * TAU / 3.0;
                let off = tw.sin() * 1.5 * zs.min(1.8);
                let depth = 0.5 + 0.5 * tw.cos();
                self.ui.circle(knot.0 + vx * u + nx * off, knot.1 + vy * u + ny * off, 0.5 + 0.25 * depth, ui::with_alpha(ui::mix(pal.dim, pal.soft, depth), a * (0.45 + 0.4 * depth)));
            }
        }
        // ---- the orb: a swirl of pollen, denser in the middle, two loose arms
        let open_k = if still {
            c.open.target
        } else {
            c.open.update(dt);
            c.open.pos
        };
        let core_k = 1.0 - 0.45 * open_k.clamp(0.0, 1.0);
        let m = (50 + 9 * n).min(720);
        let bright = (0.55 + 0.45 * ((n as f32).sqrt() / 9.0).min(1.0) + c.flash * 0.5).min(1.3);
        self.ui.glow(o.0, o.1, r * (1.5 + 0.6 * e), ui::with_alpha(pal.ink, a * (0.07 + 0.16 * e + 0.12 * c.flash) * bright));
        for i in 0..m {
            let h1 = anim::hash01((ch ^ 0x0c40).wrapping_add(i as u64 * 7919));
            let h2 = anim::hash01((ch ^ 0x51).wrapping_add(i as u64 * 104729));
            let h3 = anim::hash01((ch ^ 0x9a).wrapping_add(i as u64 * 1299709));
            let mut rr = h1.powf(0.95) * core_k;
            // a loud room throws some of it out past the surface
            rr += e * 0.3 * h3.powi(6);
            let arm = i % 3 == 0;
            let spin = if still { 0.0 } else { t * 0.32 / (0.22 + rr) };
            let ang = if arm { (i % 2) as f32 * PI + rr * 5.2 + spin * 0.6 } else { h2 * TAU + spin + rr * 2.4 };
            let jit = if still { 0.0 } else { zs * (0.2 + 3.0 * e) * (0.5 + 0.5 * h3) };
            let jx = if jit > 0.0 { (t * (31.0 + 17.0 * h3) + i as f32 * 1.7).sin() * jit } else { 0.0 };
            let jy = if jit > 0.0 { (t * (29.0 + 13.0 * h2) + i as f32 * 2.3).cos() * jit } else { 0.0 };
            let (x, y) = (o.0 + ang.cos() * rr * r + jx, o.1 + ang.sin() * rr * r * 0.86 + jy);
            let core = (1.0 - rr).max(0.0);
            let col = ui::mix(pal.soft, pal.ink, (0.35 + 0.65 * core).min(1.0));
            let al = a * form * (0.5 + 0.5 * core) * bright.min(1.0) * if arm { 1.0 } else { 0.88 };
            self.ui.circle(x, y, (0.5 + 0.45 * core) * zs.clamp(0.9, 1.6), ui::with_alpha(col, al.min(1.0)));
        }
        // its bright heart
        self.ui.glow(o.0, o.1, r * 0.55, ui::with_alpha(pal.ink, a * form * (0.16 + 0.2 * e + 0.15 * hb)));
        c.last = (o.0, o.1, r, m);
        // ---- streaks: someone speaking
        if !still && c.gone.is_none() {
            for &(u, amp) in &amps {
                let fresh = c.flares.get(&u).map_or(true, |f| t - f.0 > 1.35);
                if amp > 0.42 && fresh {
                    let ang = anim::hash01(u ^ 0xf1a2) * TAU + (t * 0.7).sin() * 0.3;
                    c.flares.insert(u, (t, ang));
                }
            }
        }
        c.flares.retain(|_, f| t - f.0 < 1.3);
        let mut flare_names: Vec<(Id, (f32, f32))> = Vec::new();
        for (&u, &(at, ang)) in c.flares.iter() {
            let age = t - at;
            let grow = anim::ease_out_cubic((age / 0.14).min(1.0));
            let k = (1.0 - age / 1.3).max(0.0).powf(1.5);
            let reach = r * (0.15 + 1.15 * grow);
            let (dx, dy) = (ang.cos(), ang.sin() * 0.86);
            let steps = (reach / 1.4) as usize + 2;
            for j in 0..steps {
                let u2 = j as f32 / steps as f32;
                let (x, y) = (o.0 + dx * reach * u2, o.1 + dy * reach * u2);
                self.ui.circle(x, y, 0.65 + 0.35 * u2, ui::with_alpha(pal.ink, a * k * (0.35 + 0.65 * u2)));
            }
            let tip = (o.0 + dx * reach, o.1 + dy * reach);
            self.ui.glow(tip.0, tip.1, 6.0 * zs.min(1.6), ui::with_alpha(pal.ink, a * k * 0.4));
            // the pointer on the streak: their name
            let (sx, sy) = (tip.0 - o.0, tip.1 - o.1);
            let l2 = (sx * sx + sy * sy).max(1.0);
            let w = (((mx - o.0) * sx + (my - o.1) * sy) / l2).clamp(0.0, 1.0);
            let near = (mx - (o.0 + sx * w)).hypot(my - (o.1 + sy * w)) < 6.0;
            if near && k > 0.15 && open_k < 0.5 {
                flare_names.push((u, tip));
            }
        }
        for (u, tip) in flare_names.into_iter().take(1) {
            let name = self.store.user(u).name.clone();
            let st = Style::new(Font::Regular, 11.5 * self.ts(), ui::with_alpha(pal.ink, a));
            self.ui.text_stipple = 0.12;
            self.ui.label(&name, tip.0 + 6.0, tip.1 - 7.0, st, TextFx::Appear { t: 0.3, stagger: 0.02, rise: 2.0 });
            self.ui.text_stipple = 0.0;
        }
        // ---- sparks in and out
        let mut keep = Vec::new();
        for (at, joining, ang, from) in std::mem::take(&mut c.sparks) {
            let age = t - at;
            if joining {
                let u = (age / 0.7).min(1.0);
                if u >= 1.0 {
                    c.flash = (c.flash + 0.6).min(1.0);
                    c.swell.pos += 0.06;
                    continue;
                }
                let e2 = anim::ease_in_out(u);
                let (x, y) = (from.0 + (o.0 - from.0) * e2, from.1 + (o.1 - from.1) * e2 - (u * PI).sin() * 40.0);
                for k in 0..6 {
                    let back = (u - k as f32 * 0.025).max(0.0);
                    let e3 = anim::ease_in_out(back);
                    self.ui.circle(from.0 + (o.0 - from.0) * e3, from.1 + (o.1 - from.1) * e3 - (back * PI).sin() * 40.0, 0.7, ui::with_alpha(pal.ink, a * 0.5 * (1.0 - k as f32 / 6.0)));
                }
                self.ui.glow(x, y, 7.0, ui::with_alpha(pal.ink, a * 0.5));
                self.ui.circle(x, y, 1.3, ui::with_alpha(pal.ink, a));
            } else {
                let u = (age / 0.8).min(1.0);
                if u >= 1.0 {
                    continue;
                }
                let d = r + 60.0 * anim::ease_out_cubic(u);
                let (x, y) = (o.0 + ang.cos() * d, o.1 + ang.sin() * d);
                self.ui.circle(x, y, 1.1, ui::with_alpha(pal.ink, a * (1.0 - u)));
                self.ui.glow(x, y, 6.0, ui::with_alpha(pal.ink, a * 0.3 * (1.0 - u)));
            }
            keep.push((at, joining, ang, from));
        }
        c.sparks = keep;
        // ---- the orb itself: click to open the ring (or gather it back)
        let orb_id = ui::id2(ui::id("chorus"), ch);
        let ores = if c.gone.is_none() && a > 0.1 { self.ui.interact(orb_id, Rect::new(o.0 - r, o.1 - r, r * 2.0, r * 2.0), CursorIcon::Hand) } else { ui::Resp::default() };
        if ores.hover_t > 0.3 {
            let label = if open_k > 0.5 { "click to gather them back".to_string() } else { format!("{} here, click to see everyone", people.len()) };
            self.hints.extra.push((orb_id, label));
        }
        if ores.clicked {
            c.open.set(if c.open.target > 0.5 { 0.0 } else { 1.0 });
        }
        // ---- the ring
        c.ring_dots.clear();
        let ring_r = r0 * 2.35;
        let flat = 0.38;
        let fell_u = self.fell_progress();
        if open_k > 0.01 || fell_u > 0.0 {
            let near_ring = {
                let (dx, dy) = ((mx - o.0) / ring_r, (my - o.1) / (ring_r * flat));
                let d = dx.hypot(dy);
                (0.55..1.5).contains(&d) && self.ui.input.mouse_in
            };
            c.ring_speed.set(if near_ring || c.drag.is_some() { 0.04 } else { 0.3 });
            c.ring_speed.update(dt);
            if !still {
                c.ring_phase += c.ring_speed.pos * dt;
            }
            let mut on_ring: Vec<Id> = people.iter().copied().filter(|u| !self.store.settings.user_muted.contains(u)).collect();
            on_ring.sort();
            let cnt = on_ring.len().max(1);
            let mut hovered: Option<(Id, (f32, f32))> = None;
            let mut best = 9.0f32;
            let mut dots: Vec<(Id, (f32, f32), f32)> = Vec::with_capacity(cnt);
            for (i, &u) in on_ring.iter().enumerate() {
                let v = self.user_volume(u);
                let base = i as f32 / cnt as f32 * TAU;
                let ph = base + c.ring_phase * (0.6 + 0.4 * v.min(1.5)) + fell_u * fell_u * 7.0;
                let rf = (1.2 - 0.35 * v.min(2.0)) * (1.0 + 2.6 * fell_u * fell_u);
                let rise = c.rising.get(&u).map_or(1.0, |at| anim::ease_out_cubic(((t - at) / 0.6).min(1.0)));
                let mut p = (o.0 + ph.cos() * ring_r * rf, o.1 + ph.sin() * ring_r * flat * rf);
                // the ring breaks out of the orb, and parts round the pointer
                let k = open_k.max(fell_u.min(1.0));
                p = (o.0 + (p.0 - o.0) * k, o.1 + (p.1 - o.1) * k);
                let (dx, dy) = (p.0 - mx, p.1 - my);
                let d = dx.hypot(dy);
                if d < 32.0 && d > 0.1 && c.drag != Some(u) && self.ui.input.mouse_in {
                    let push = (32.0 - d) * 0.5;
                    p = (p.0 + dx / d * push, p.1 + dy / d * push);
                }
                if rise < 1.0 {
                    let cairn = (o.0, o.1 + ring_r * flat + 26.0);
                    p = (cairn.0 + (p.0 - cairn.0) * rise, cairn.1 + (p.1 - cairn.1) * rise);
                }
                if c.drag == Some(u) {
                    p = (mx, my);
                }
                if d < best && d < 8.0 && open_k > 0.6 {
                    best = d;
                    hovered = Some((u, p));
                }
                dots.push((u, p, v));
            }
            c.rising.retain(|_, at| t - *at < 0.6);
            for (u, p, v) in &dots {
                let on = hovered.map_or(false, |h| h.0 == *u) || c.drag == Some(*u);
                let off = c.drag == Some(*u) && (p.0 - o.0).hypot(p.1 - o.1) / ring_r > 1.85;
                let lit = (0.4 + 0.6 * (v.min(1.5) / 1.5)) * if on { 1.3 } else { 1.0 };
                let speaking = amps.iter().find(|x| x.0 == *u).map_or(0.0, |x| x.1);
                if off {
                    // pulled off the ring: already a small grey stone
                    self.ui.circle(p.0, p.1, 2.6, ui::with_alpha(ui::mix(pal.bg, pal.dim, 0.7), a));
                    self.ui.ring(p.0, p.1, 2.6, 0.7, ui::with_alpha(pal.soft, a * 0.6));
                } else {
                    self.ui.glow(p.0, p.1, 4.0 + 5.0 * speaking + if on { 4.0 } else { 0.0 }, ui::with_alpha(pal.ink, a * (0.12 + 0.3 * speaking) * lit.min(1.0)));
                    self.ui.circle(p.0, p.1, (1.0 + 0.6 * speaking) * if on { 1.6 } else { 1.0 }, ui::with_alpha(pal.ink, (a * lit).min(1.0)));
                }
                c.ring_dots.push(*p);
            }
            // rest on a dot: the name; press it: tune them
            if let Some((u, p)) = hovered {
                if c.drag.is_none() {
                    let name = self.store.user(u).name.clone();
                    let st = Style::new(Font::Regular, 11.5 * self.ts(), ui::with_alpha(pal.ink, a));
                    self.ui.label(&name, p.0 + 7.0, p.1 - 16.0, st, TextFx::Appear { t: 0.3, stagger: 0.02, rise: 2.0 });
                    if self.ui.input.pressed[0] && u != me {
                        c.drag = Some(u);
                        self.ui.input.pressed[0] = false;
                    }
                }
            }
            if let Some(u) = c.drag {
                let d = (mx - o.0).hypot(my - o.1) / ring_r;
                let v = ((1.2 - d) / 0.35).clamp(0.0, 2.0);
                let chest = self.figure_chest();
                // a faint thread from your figure to the one you are tuning
                let steps = (((mx - chest.0).hypot(my - chest.1)) / 7.0) as usize + 2;
                for j in 0..steps {
                    let u2 = j as f32 / steps as f32;
                    let sag = (u2 * PI).sin() * 26.0;
                    self.ui.circle(chest.0 + (mx - chest.0) * u2, chest.1 + (my - chest.1) * u2 + sag, 0.55, ui::with_alpha(pal.soft, 0.55 * a));
                }
                let name = self.store.user(u).name.clone();
                let st = Style::new(Font::Regular, 11.5 * self.ts(), ui::with_alpha(pal.ink, a));
                let label = if d > 1.85 { format!("{name}  let go to mute") } else { format!("{name}  {:.0}%", v * 100.0) };
                self.ui.label(&label, mx + 10.0, my - 20.0, st, TextFx::None);
                if !self.ui.input.down[0] {
                    c.drag = None;
                    if d > 1.85 {
                        c.falling.push((u, t, (mx, my)));
                        if !self.store.settings.user_muted.contains(&u) {
                            self.toggle_user_mute(u);
                        }
                    } else {
                        self.set_user_volume(u, v);
                    }
                }
            }
            // the cairn: the muted, as stones under the ring (click one to hear them)
            let muted: Vec<Id> = people.iter().copied().filter(|u| self.store.settings.user_muted.contains(u) && !c.falling.iter().any(|f| f.0 == *u)).collect();
            let cairn_y = o.1 + ring_r * flat + 26.0;
            for (k, u) in muted.iter().enumerate() {
                let x = o.0 + (k as f32 - (muted.len() as f32 - 1.0) * 0.5) * 8.0;
                let y = cairn_y - if k % 2 == 1 { 3.0 } else { 0.0 };
                let sid = ui::id2(ui::id("chorus-stone"), *u ^ ch);
                let sres = if open_k > 0.6 { self.ui.interact(sid, Rect::new(x - 5.0, y - 5.0, 10.0, 10.0), CursorIcon::Hand) } else { ui::Resp::default() };
                self.ui.circle(x, y, 2.6 + 0.6 * sres.hover_t, ui::with_alpha(ui::mix(pal.bg, pal.dim, 0.7), a * open_k.min(1.0)));
                self.ui.ring(x, y, 2.6 + 0.6 * sres.hover_t, 0.7, ui::with_alpha(pal.soft, a * open_k.min(1.0) * 0.6));
                if sres.hover_t > 0.3 {
                    let name = self.store.user(*u).name.clone();
                    self.hints.extra.push((sid, format!("click to hear {name} again")));
                }
                if sres.clicked {
                    self.toggle_user_mute(*u);
                    c.rising.insert(*u, t);
                }
            }
            // a stone just pulled off: dropping into the dark
            let ground = self.ground_y();
            c.falling.retain(|f| t - f.1 < 1.1);
            for &(_, at, from) in &c.falling {
                let age = t - at;
                let y = from.1 + 0.5 * 1400.0 * age * age;
                let k = 1.0 - anim::smoothstep(ground - 60.0, ground, y);
                self.ui.circle(from.0, y, 2.6, ui::with_alpha(ui::mix(pal.bg, pal.dim, 0.7), a * k));
            }
            // a press anywhere else gathers the ring back
            if open_k > 0.6 && c.drag.is_none() && self.ui.input.pressed[0] && !ores.pressed {
                let (dx, dy) = ((mx - o.0) / ring_r, (my - o.1) / (ring_r * flat));
                if dx.hypot(dy) > 1.9 && (my - cairn_y).abs() > 10.0 {
                    c.open.set(0.0);
                }
            }
        }
        if !still {
            self.ui.wants_frame = true;
        }
        self.choruses.insert(ch, c);
    }

    /// The tree has landed: the lanterns' threads snap and they burst in a spray; a
    /// Chorus Node bursts into a bright cloud and its ring rains into the grass.
    pub(super) fn shatter_hanging(&mut self) {
        let ground = self.ground_y();
        let mut rng = anim::Rng::new((self.time * 1000.0) as u64 ^ 0x1a7e);
        for l in self.lanterns.values_mut() {
            if l.gone.is_some() || l.pos.2 <= 0.0 {
                continue;
            }
            l.gone = Some(self.time);
            l.fell = true;
            let (x, y, zs) = l.pos;
            for _ in 0..42 {
                let ang = rng.range(0.0, TAU);
                let sp = rng.range(60.0, 260.0);
                self.fx.push(Fx {
                    x: x + rng.range(-3.0, 3.0) * zs,
                    y: y + rng.range(0.0, 9.0) * zs,
                    vx: ang.cos() * sp,
                    vy: ang.sin() * sp - 90.0,
                    life: 0.0,
                    max: rng.range(1.4, 2.4),
                    size: rng.range(0.5, 0.95),
                    bright: rng.range(0.7, 1.0),
                    kind: FxKind::Fall(ground + 30.0),
                });
            }
        }
        for c in self.choruses.values_mut() {
            let (ox, oy, r, m) = c.last;
            if r <= 0.0 {
                continue;
            }
            // a brilliant burst of dust
            for _ in 0..m.min(520) {
                let ang = rng.range(0.0, TAU);
                let d = rng.f().powf(0.7) * r;
                let sp = rng.range(140.0, 520.0) * (0.4 + d / r);
                self.fx.push(Fx {
                    x: ox + ang.cos() * d,
                    y: oy + ang.sin() * d,
                    vx: ang.cos() * sp,
                    vy: ang.sin() * sp - 120.0,
                    life: 0.0,
                    max: rng.range(1.6, 2.8),
                    size: rng.range(0.5, 1.0),
                    bright: 1.0,
                    kind: FxKind::Fall(ground + 40.0),
                });
            }
            // and the ring's dots rain into the grass
            for &(x, y) in &c.ring_dots {
                self.fx.push(Fx { x, y, vx: rng.range(-30.0, 30.0), vy: rng.range(-40.0, 20.0), life: -rng.range(0.0, 0.3), max: 2.4, size: 1.0, bright: 1.0, kind: FxKind::Fall(ground + 6.0) });
            }
            c.gone = Some(self.time - 10.0);
        }
        self.choruses.clear();
    }
}
