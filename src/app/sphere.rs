//! Go anywhere (Ctrl+K) as a sphere of dots, not a box: the Resonance Sphere.
//!
//! The middle of the screen darkens and a swirling ball of dots gathers out of the dark,
//! breathing slowly. What you type floats as stippled letters orbiting its lower edge,
//! and every key pokes it like a drop of water: the skin dents where it was struck,
//! the whole ball wobbles, and a ripple runs through the dots. Results drift out of it
//! as small nodes on thin, wavering threads: a tiny figure for a person, a twig for a
//! community, a leaf for a conversation, a small tree for home, a spark for an action,
//! a seed for an old message found by its words. Their names settle in beside them
//! like falling sand. Hovering one leans it toward the pointer, its thread taut, and a
//! ghostly snippet of what is there floats beside it (the last words in a
//! conversation, a person's status, the message found). Choosing pulls it into the
//! present: the sphere collapses in on itself with a heavy thud and dissolves.
//!
//! Up and down walk the ring, enter chooses, escape or a click in the dark closes.

use super::overlays::{PItem, Palette};
use super::App;
use crate::anim::{self, Spring};
use crate::font::Font;
use crate::model::ChannelKind;
use crate::platform::{CursorIcon, Host, Key};
use crate::text::{self, Style};
use crate::ui::{self, Rect, TextFx};
use std::sync::OnceLock;

const TAU: f32 = std::f32::consts::TAU;
const PI: f32 = std::f32::consts::PI;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Person,
    Community,
    Channel,
    Voice,
    Home,
    Action,
    Memory,
}

/// A result on the ring.
pub struct Node {
    key: String,
    label: String,
    sub: String,
    kind: Kind,
    born: f32,
    gone: Option<f32>,
    /// Where on the ring (it glides when the results change around it).
    ang: Spring,
    pull_x: Spring,
    pull_y: Spring,
    at: (f32, f32),
    /// What is there, as a ghostly line shown while it is in focus.
    snippet: String,
    ghost: f32,
}

/// The dots of the sphere: a direction (unit vector), how far in (1 at the surface),
/// and a seed.
fn ball() -> &'static [[f32; 5]] {
    static B: OnceLock<Vec<[f32; 5]>> = OnceLock::new();
    B.get_or_init(|| {
        let mut rng = anim::Rng::new(0x5fe2e);
        let mut v = Vec::with_capacity(820);
        // the shell, evenly spread (a Fibonacci sphere)
        let n = 900;
        let golden = PI * (3.0 - 5f32.sqrt());
        for i in 0..n {
            let y = 1.0 - 2.0 * (i as f32 + 0.5) / n as f32;
            let r = (1.0 - y * y).sqrt();
            let a = golden * i as f32;
            v.push([a.cos() * r, y, a.sin() * r, rng.range(0.93, 1.03), rng.f()]);
        }
        // and a looser inside
        for _ in 0..380 {
            let (a, z) = (rng.range(0.0, TAU), rng.range(-1.0, 1.0));
            let r = (1.0 - z * z).sqrt();
            v.push([a.cos() * r, z, a.sin() * r, rng.f().cbrt() * 0.92, rng.f()]);
        }
        v
    })
}

/// The small shape a node takes, as dots around its centre (px at scale 1).
fn shape(kind: Kind) -> &'static [(f32, f32, f32)] {
    static S: OnceLock<Vec<Vec<(f32, f32, f32)>>> = OnceLock::new();
    let all = S.get_or_init(|| {
        let mut rng = anim::Rng::new(0x5aa9e);
        let mut out = Vec::new();
        for k in 0..7 {
            let mut v: Vec<(f32, f32, f32)> = Vec::new();
            let fill = |v: &mut Vec<(f32, f32, f32)>, rng: &mut anim::Rng, n: usize, f: &dyn Fn(f32, f32) -> bool, b: f32| {
                let mut tries = 0;
                while v.len() < n && tries < 4000 {
                    tries += 1;
                    let (x, y) = (rng.range(-9.0, 9.0), rng.range(-9.0, 9.0));
                    if f(x, y) {
                        v.push((x, y, b * rng.range(0.85, 1.0)));
                    }
                }
            };
            match k {
                // a tiny figure: a head, and shoulders fading out
                0 => {
                    fill(&mut v, &mut rng, 22, &|x, y| ((x / 3.0).powi(2) + ((y + 4.0) / 3.4).powi(2)) <= 1.0, 1.0);
                    let n0 = v.len();
                    fill(&mut v, &mut rng, n0 + 30, &|x, y| y > 0.2 && y < 6.5 && x.abs() < 6.5 - (y - 0.2) * 0.1 && ((x / 6.5).powi(2) + ((y - 6.5) / 6.3).powi(2)) <= 1.0, 0.85);
                }
                // a twig with three leaves
                1 => {
                    for i in 0..18 {
                        let u = i as f32 / 17.0;
                        v.push((-7.0 + 14.0 * u, 4.0 - 6.0 * u * u, 0.9));
                    }
                    for (lx, ly, a) in [(-3.0f32, 2.6f32, -2.2f32), (1.5, 0.6, -0.9), (5.5, -2.0, -0.4)] {
                        for i in 0..7 {
                            let u = i as f32 / 6.0;
                            let half = (u * PI).sin() * 1.3;
                            for s in [-1.0f32, 1.0] {
                                let (ax, ay) = (lx + a.cos() * 4.5 * u, ly + a.sin() * 4.5 * u);
                                v.push((ax - a.sin() * half * s, ay + a.cos() * half * s, 1.0));
                            }
                        }
                    }
                }
                // a leaf (text) and a leaf with a small ring of sound (voice)
                2 | 3 => {
                    fill(
                        &mut v,
                        &mut rng,
                        46,
                        &|x, y| {
                            let (u, w) = (x / 8.0, y / 3.6);
                            u.abs() <= 1.0 && w.abs() <= (1.0 - u * u) * (1.0 - 0.25 * u)
                        },
                        0.95,
                    );
                    for i in 0..14 {
                        v.push((-8.0 + 16.0 * i as f32 / 13.0, 0.0, 1.0));
                    }
                    if k == 3 {
                        for i in 0..16 {
                            let a = i as f32 / 16.0 * TAU;
                            v.push((a.cos() * 9.5, a.sin() * 9.5, 0.6));
                        }
                    }
                }
                // a small tree: a trunk and a round crown
                4 => {
                    fill(&mut v, &mut rng, 44, &|x, y| (x / 6.5).powi(2) + ((y + 2.5) / 5.5).powi(2) <= 1.0, 0.95);
                    for i in 0..9 {
                        v.push((rng.range(-0.6, 0.6), 2.0 + 6.0 * i as f32 / 8.0, 0.85));
                    }
                }
                // a seed: a small teardrop with a bright point (an old message)
                6 => {
                    fill(
                        &mut v,
                        &mut rng,
                        30,
                        &|x, y| {
                            let u = (y + 6.0) / 12.0;
                            (0.0..=1.0).contains(&u) && x.abs() <= 4.2 * (u * PI).sin().powf(0.8) * (0.35 + 0.65 * u)
                        },
                        0.85,
                    );
                    v.push((0.0, 2.2, 1.0));
                    v.push((0.4, 1.6, 1.0));
                }
                // a twinkle: a four pointed star with curved sides
                _ => {
                    fill(&mut v, &mut rng, 40, &|x, y| (x.abs() / 6.5).sqrt() + (y.abs() / 8.5).sqrt() <= 1.0, 1.0);
                }
            }
            out.push(v);
        }
        out
    });
    &all[match kind {
        Kind::Person => 0,
        Kind::Community => 1,
        Kind::Channel => 2,
        Kind::Voice => 3,
        Kind::Home => 4,
        Kind::Action => 5,
        Kind::Memory => 6,
    }]
}

impl App {
    fn kind_of(&self, item: &PItem) -> Kind {
        match item {
            PItem::User(_) => Kind::Person,
            PItem::Branch(_) => Kind::Community,
            PItem::Home => Kind::Home,
            PItem::Action(_) => Kind::Action,
            PItem::Message(..) => Kind::Memory,
            PItem::Channel(c) => match self.store.channel(*c).map(|x| x.kind) {
                Some(ChannelKind::Voice) => Kind::Voice,
                Some(ChannelKind::Dm) | Some(ChannelKind::Group) => Kind::Person,
                _ => Kind::Channel,
            },
        }
    }

    pub(super) fn sphere_ui(&mut self, mut p: Palette, host: &mut dyn Host) -> Option<Palette> {
        let pal = self.ui.pal;
        let ts = self.ts();
        let (w, h) = self.logical();
        let t = self.time;
        let dt = self.ui.dt;
        let still = self.motion() <= 0.0 || self.store.settings.reduced_motion;
        let age = t - p.born;
        // ---- closing: everything comes apart into dust and drifts off
        let out = match p.closing {
            Some(c) => {
                let q = if still { 1.0 } else { ((t - c) / 0.32).clamp(0.0, 1.0) };
                if q >= 1.0 {
                    return None;
                }
                q
            }
            None => 0.0,
        };
        let open = p.closing.is_none();
        let fade = (if still { 1.0 } else { anim::smoothstep(0.0, 0.2, age) }) * (1.0 - out);
        let (cx, cy) = (w * 0.5, h * 0.46);
        let r0 = (w.min(h) * 0.12).clamp(70.0, 110.0);
        // the middle of the screen darkens (the tree itself dims too); the world stays,
        // fainter, toward the edges
        for (rad, a) in [(w.max(h) * 0.85, 0.9), (w.max(h) * 0.45, 0.8), (r0 * 3.4, 0.6)] {
            self.ui.glow(cx, cy, rad, ui::with_alpha(pal.bg, a * fade));
        }
        let full = Rect::new(0.0, 0.0, w, h);
        let back = self.ui.interact(ui::id("sphere-dark"), full, CursorIcon::Arrow);
        if back.clicked && open && p.chosen.is_none() {
            p.closing = Some(t);
        }

        // ---- typing
        let mut run = false;
        let mut keys = std::mem::take(&mut self.ui.input.keys);
        let mut txt = std::mem::take(&mut self.ui.input.text);
        let q = if open && p.chosen.is_none() {
            let before = p.edit.text().chars().count();
            let r = p.edit.handle(&mut keys, &mut txt, host, t, false, None);
            let q = p.edit.text();
            if q.chars().count() != before {
                // every key strikes the sphere
                p.strikes.push(t);
                if p.strikes.len() > 6 {
                    p.strikes.remove(0);
                }
            }
            if q != p.last_query {
                p.sel = 0;
                p.list_born = t;
                p.last_query = q.clone();
            }
            if r.escape {
                p.closing = Some(t);
            }
            if r.submit {
                run = true;
            }
            q
        } else {
            p.edit.text()
        };
        let mut items = self.palette_items(q.trim());
        // old messages holding the words: searched once per query, not every frame
        if p.mem_q != q.trim() {
            p.mem_q = q.trim().to_string();
            p.mem = self.memories(&p.mem_q);
        }
        if !p.mem.is_empty() {
            items.truncate(9 - p.mem.len().min(3));
            items.extend(p.mem.iter().cloned());
        }
        if open && p.chosen.is_none() {
            for (key, _, _) in keys.iter() {
                match key {
                    Key::Down | Key::Right => p.sel = (p.sel + 1) % items.len().max(1),
                    Key::Up | Key::Left => p.sel = (p.sel + items.len().max(1) - 1) % items.len().max(1),
                    _ => {}
                }
            }
        }
        self.ui.input.keys = keys;
        self.ui.input.text = txt;
        p.strikes.retain(|s| t - s < 1.0);

        // ---- the results as nodes on a ring around the sphere: new ones burst out,
        // kept ones glide to their new place, missing ones fall apart
        let n = items.len();
        let slot = |i: usize| -> f32 {
            if n <= 1 {
                0.0
            } else {
                // clockwise from the upper right, round the bottom, to the upper left
                (-58.0 + 296.0 * i as f32 / (n - 1) as f32).to_radians()
            }
        };
        for nd in p.nodes.iter_mut() {
            if nd.gone.is_none() && !items.iter().any(|it| format!("{}|{}", it.1, it.2) == nd.key) {
                nd.gone = Some(t);
            }
        }
        p.nodes.retain(|nd| nd.gone.map_or(true, |g| t - g < 0.3));
        let mut order: Vec<usize> = Vec::with_capacity(n);
        for (i, it) in items.iter().enumerate() {
            let key = format!("{}|{}", it.1, it.2);
            let kind = self.kind_of(&it.0);
            let found = p.nodes.iter().position(|nd| nd.gone.is_none() && nd.key == key);
            let idx = match found {
                Some(j) => j,
                None => {
                    let a = slot(i);
                    p.nodes.push(Node {
                        key,
                        label: it.1.clone(),
                        sub: it.2.clone(),
                        kind,
                        born: t + i as f32 * 0.03,
                        gone: None,
                        ang: Spring::new(a, (9.0, 0.8)),
                        pull_x: Spring::new(0.0, (16.0, 0.55)),
                        pull_y: Spring::new(0.0, (16.0, 0.55)),
                        at: (cx, cy),
                        snippet: self.snippet_of(&it.0),
                        ghost: 0.0,
                    });
                    p.nodes.len() - 1
                }
            };
            p.nodes[idx].ang.set(slot(i));
            order.push(idx);
        }

        // ---- the sphere
        let breath = if still { 0.0 } else { (t * 1.25).sin() };
        let rr = r0 * (1.0 + 0.035 * breath);
        let spin = if still { 0.3 } else { t * 0.35 };
        let tilt: f32 = 0.38;
        let (tc, tsn) = (tilt.cos(), tilt.sin());
        // the newest letter's place on the rim, where the strikes land
        let rt = rr + 30.0 * ts;
        let st = Style::new(Font::Light, 22.0 * ts, ui::with_alpha(pal.ink, fade));
        let l = text::layout_plain(&mut self.ui.fonts, &q, st, f32::INFINITY, 30.0 * ts);
        let span = (l.w / rt).min(TAU * 0.8);
        // the letters orbit the lower edge, left to right, drifting slowly round
        let a_start = PI * 0.5 + span * 0.5 + self.orbit_sway();
        let hit = (a_start - span).cos();
        let hit_y = (a_start - span).sin();
        let gather_t = age;
        let sel_node = order.get(p.sel.min(n.saturating_sub(1))).copied();
        let chosen = p.chosen;
        for (i, d) in ball().iter().enumerate() {
            // swirl: the inside turns a little faster than the shell
            let a = spin * (1.0 + (1.0 - d[3]) * 0.6) + d[4] * 0.2;
            let (ca, sa) = (a.cos(), a.sin());
            let (x1, z1) = (d[0] * ca - d[2] * sa, d[0] * sa + d[2] * ca);
            let (y2, z2) = (d[1] * tc - z1 * tsn, d[1] * tsn + z1 * tc);
            let mut r = d[3];
            // struck: like a drop of water poked, the skin dents where the letter
            // landed, the whole ball wobbles, and a ripple runs out from the dent
            let mut sq = 0.0f32;
            for (si, &s) in p.strikes.iter().enumerate() {
                let tau = t - s;
                // each key lands a little apart from the last
                let off = (si as f32 * 1.7 + s * 3.1).sin() * 0.5;
                let (hx, hy) = (hit * off.cos() - hit_y * off.sin(), hit * off.sin() + hit_y * off.cos());
                let ang = ((x1 * hx + y2 * hy).clamp(-1.0, 1.0)).acos();
                let k = (-5.5 * tau).exp();
                r *= 1.0 + 0.09 * k * (24.0 * tau - ang * 5.0).sin();
                r *= 1.0 - 0.22 * (-9.0 * tau).exp() * (-(ang / 0.45).powi(2)).exp();
                sq += 0.07 * (-4.0 * tau).exp() * (17.0 * tau).sin();
            }
            // chosen: it collapses in on itself, heavily, before it dissolves
            let fall = chosen.map_or(0.0, |(_, ct)| (t - ct).max(0.0));
            let (crush, sag) = if fall > 0.0 && !still {
                // falling in faster and faster, and sinking a little as it goes
                ((1.0 - 10.0 * fall * fall).max(0.1), 24.0 * (fall / 0.3).min(1.0).powi(2))
            } else {
                (1.0, 0.0)
            };
            let mut x = cx + x1 * rr * r * (1.0 + sq) * crush;
            let mut y = cy + sag + y2 * rr * r * (1.0 - sq) * crush;
            let depth = z2 * 0.5 + 0.5;
            let mut a = 0.25 + 0.75 * depth;
            // gathering out of the dark when it opens
            if !still && gather_t < 1.2 {
                let delay = (i % 97) as f32 / 97.0 * 0.18;
                let e = anim::spring_step(gather_t - delay, 9.0, 0.62);
                let sx = cx + (d[4] - 0.5) * w * 0.9;
                let sy = cy + ((d[4] * 7.31).fract() - 0.5) * h * 0.9;
                x = sx + (x - sx) * e;
                y = sy + (y - sy) * e;
                a *= (e * 1.6).clamp(0.0, 1.0);
            }
            // closing or chosen: it comes apart and drifts off (chosen, after the thud)
            let apart = out.max(chosen.map_or(0.0, |(_, ct)| ((t - ct - 0.34) / 0.3).clamp(0.0, 1.0)));
            if apart > 0.0 {
                x += x1 * 90.0 * apart;
                y += y2 * 90.0 * apart + 30.0 * apart * apart;
                a *= 1.0 - apart;
            }
            self.ui.circle(x, y, 0.5 + 0.38 * depth, ui::with_alpha(pal.particle, a * fade));
        }
        if !still {
            self.ui.wants_frame = true;
        }

        // ---- the query: stippled letters orbiting the lower edge
        let letters = if p.chosen.is_some() { fade * (1.0 - ((t - p.chosen.map_or(t, |c| c.1)) / 0.25).clamp(0.0, 1.0)) } else { fade };
        self.ui.text_stipple = 0.5;
        if q.is_empty() {
            let ph = Style::new(Font::Light, 18.0 * ts, ui::with_alpha(pal.faint, fade));
            let l2 = text::layout_plain(&mut self.ui.fonts, "go anywhere", ph, f32::INFINITY, 26.0 * ts);
            self.arc_text(&l2, cx, cy, rt, None, letters);
        } else {
            let born = p.edit.born.clone();
            self.arc_text(&l, cx, cy, rt, Some(&born), letters);
        }
        self.ui.text_stipple = 0.0;
        if open && p.chosen.is_none() {
            // the caret: a trembling dot just past the last letter
            let a = a_start - span - 6.0 / rt;
            let pulse = 0.55 + 0.45 * ((t - p.edit.last_edit) * 5.4).cos();
            let j = if still { 0.0 } else { 0.6 * (t * 31.0).sin() };
            self.ui.circle(cx + rt * a.cos(), cy + rt * a.sin() + j, 1.6, ui::with_alpha(pal.ink, if t - p.edit.last_edit < 0.5 { 1.0 } else { pulse } * fade));
        }

        // ---- the nodes
        let (rx, ry) = (rr + 190.0 * ts, rr + 112.0 * ts);
        let (mx, my) = self.ui.mouse();
        let mut clicked = None;
        let mut hovered_any = None;
        for (ni, nd) in p.nodes.iter_mut().enumerate() {
            if still {
                nd.ang.snap(nd.ang.target);
            } else {
                nd.ang.update(dt);
            }
            let rank = order.iter().position(|&o| o == ni);
            let a = nd.ang.pos;
            // a little irregular, like things floating
            let wob = if still { 0.0 } else { (t * 0.6 + a * 3.0).sin() * 5.0 };
            let home = (cx + (rx + wob) * a.cos(), cy + (ry + wob * 0.6) * a.sin());
            let burst = if still { 1.0 } else { anim::spring_step(t - nd.born, 11.0, 0.55) };
            let mut pos = (cx + (home.0 - cx) * burst, cy + (home.1 - cy) * burst);
            let r = Rect::new(pos.0 - 22.0, pos.1 - 18.0, 44.0, 36.0);
            let id = ui::id(&format!("sphere-node{}", nd.key));
            let live = open && nd.gone.is_none() && chosen.is_none() && burst > 0.6;
            let resp = if live { self.ui.interact(id, r, CursorIcon::Hand) } else { ui::Resp::default() };
            if resp.hovered && self.ui.input.moved {
                if let Some(rk) = rank {
                    hovered_any = Some(rk);
                }
            }
            let focus = resp.hover_t.max(if sel_node == Some(ni) { 1.0 } else { 0.0 });
            // leaning toward the pointer, as if pulled
            let (px, py) = if resp.hover_t > 0.01 {
                let (dx, dy) = (mx - pos.0, my - pos.1);
                let l = dx.hypot(dy).max(1.0);
                let pull = (l * 0.22).min(12.0) * resp.hover_t;
                (dx / l * pull, dy / l * pull)
            } else {
                (0.0, 0.0)
            };
            nd.pull_x.set(px);
            nd.pull_y.set(py);
            for s in [&mut nd.pull_x, &mut nd.pull_y] {
                if still {
                    s.snap(s.target);
                } else {
                    s.update(dt);
                }
            }
            pos.0 += nd.pull_x.pos;
            pos.1 += nd.pull_y.pos;
            nd.at = pos;
            // falling apart when it leaves, or when another one was chosen
            let dust = match (nd.gone, chosen) {
                (Some(g), _) => ((t - g) / 0.28).clamp(0.0, 1.0),
                (None, Some((c, ct))) if c != ni => ((t - ct) / 0.25).clamp(0.0, 1.0),
                _ => out,
            };
            // chosen: squeezed in with a soft bounce, then gone into the sphere
            let squeeze = match chosen {
                Some((c, ct)) if c == ni => {
                    let k = anim::spring_step(t - ct, 18.0, 0.42);
                    (1.0 + 0.3 * (1.0 - k) * ((t - ct) * 30.0).sin().abs()) * (1.0 - ((t - ct - 0.1) / 0.22).clamp(0.0, 1.0))
                }
                _ => 1.0,
            };
            let na = fade.max(if chosen.is_some() { 1.0 } else { 0.0 }) * (burst * 1.4).clamp(0.0, 1.0) * (1.0 - dust);
            if na <= 0.01 && dust >= 1.0 {
                continue;
            }
            // the thread from the sphere's skin, wavering; drawn taut when in focus
            let (dx, dy) = (pos.0 - cx, pos.1 - cy);
            let dl = dx.hypot(dy).max(1.0);
            let (sx0, sy0) = (cx + dx / dl * rr, cy + dy / dl * rr);
            let steps = (dl / 3.2) as usize;
            for k in 0..steps {
                let u = k as f32 / steps as f32;
                let (bx, by) = (sx0 + (pos.0 - sx0) * u, sy0 + (pos.1 - sy0) * u);
                let pin = (u * PI).sin();
                let wv = if still { 0.0 } else { 2.4 * (1.0 - focus) * (TAU * (u * 1.6 - t * 0.5) + a).sin() * pin };
                let (nx, ny) = (-dy / dl, dx / dl);
                let ta = (0.16 + 0.3 * focus) * na * (0.4 + 0.6 * pin.max(u));
                self.ui.circle(bx + nx * wv, by + ny * wv, 0.5 + 0.2 * focus, ui::with_alpha(pal.particle, ta));
            }
            // the node itself, stretched a little toward the pointer
            let sc = (1.0 + 0.18 * focus) * squeeze;
            let (ux, uy) = if resp.hover_t > 0.01 {
                let l = (mx - pos.0).hypot(my - pos.1).max(1.0);
                ((mx - pos.0) / l, (my - pos.1) / l)
            } else {
                (1.0, 0.0)
            };
            let stretch = 0.16 * resp.hover_t;
            for (k, &(x, y, b)) in shape(nd.kind).iter().enumerate() {
                let along = x * ux + y * uy;
                let (mut x, mut y) = (x + ux * along * stretch, y + uy * along * stretch);
                if dust > 0.0 {
                    let ang = (k as f32 * 2.399) % TAU;
                    x += ang.cos() * 26.0 * dust;
                    y += ang.sin() * 18.0 * dust + 14.0 * dust * dust;
                }
                let shimmer = if still { 0.0 } else { 0.3 * (t * 2.0 + k as f32).sin() };
                let col = ui::mix(pal.particle, pal.ink, focus);
                self.ui.circle(pos.0 + x * sc, pos.1 + y * sc + shimmer, 0.62 * sc.max(0.6), ui::with_alpha(col, b * na));
            }
            // its name, settling in beside it like falling sand
            let side = a.cos();
            let label_t = t - nd.born - 0.18;
            let lst = Style::new(Font::Regular, 14.0 * ts, ui::with_alpha(ui::mix(pal.text, pal.ink, focus), na));
            let lw = self.ui.measure(&nd.label, lst);
            let sub_st = Style::new(Font::Regular, 11.5 * ts, ui::with_alpha(pal.dim, na));
            let sw = if nd.sub.is_empty() { 0.0 } else { self.ui.measure(&nd.sub, sub_st) };
            let (lx, ly) = if side > 0.35 {
                (pos.0 + 18.0, pos.1 - 9.0 * ts)
            } else if side < -0.35 {
                (pos.0 - 18.0 - lw.max(sw), pos.1 - 9.0 * ts)
            } else {
                (pos.0 - lw * 0.5, pos.1 + 14.0)
            };
            let ll = text::layout_plain(&mut self.ui.fonts, &nd.label, lst, f32::INFINITY, 18.0 * ts);
            self.sand_text(&ll, lx, ly, label_t, na, still);
            if !nd.sub.is_empty() {
                let sx = if side < -0.35 {
                    lx + lw.max(sw) - sw
                } else if side > 0.35 {
                    lx
                } else {
                    pos.0 - sw * 0.5
                };
                let sl = text::layout_plain(&mut self.ui.fonts, &nd.sub, sub_st, f32::INFINITY, 15.0 * ts);
                self.sand_text(&sl, sx, ly + 18.0 * ts, label_t - 0.08, na, still);
            }
            // in focus a while: a ghostly snippet of what is there drifts up beside it
            let want = if focus > 0.6 && dust <= 0.0 && chosen.is_none() && !nd.snippet.is_empty() { 1.0 } else { 0.0 };
            nd.ghost = if still { want } else { nd.ghost + (want - nd.ghost) * (1.0 - (-dt * if want > nd.ghost { 3.2 } else { 9.0 }).exp()) };
            if nd.ghost > 0.02 {
                let gst = Style::new(Font::Light, 12.5 * ts, ui::with_alpha(pal.dim, 0.75 * nd.ghost * na));
                let gl = text::layout_plain(&mut self.ui.fonts, &nd.snippet, gst, 230.0 * ts, 16.0 * ts);
                let gy = ly + if nd.sub.is_empty() { 22.0 } else { 38.0 } * ts + (1.0 - nd.ghost) * 6.0 + if still { 0.0 } else { (t * 0.9 + a).sin() * 1.5 };
                let gx = if side < -0.35 {
                    lx + lw.max(sw) - gl.w
                } else if side > 0.35 {
                    lx
                } else {
                    pos.0 - gl.w * 0.5
                };
                self.ui.text_stipple = 0.3;
                self.ui.text(&gl, gx, gy, 1.0, TextFx::None);
                self.ui.text_stipple = 0.0;
            }
            if resp.clicked {
                clicked = rank;
            }
        }
        if let Some(rk) = hovered_any {
            p.sel = rk;
        }
        if let Some(rk) = clicked {
            p.sel = rk;
            run = true;
        }

        // ---- choosing
        if run && open && p.chosen.is_none() {
            if let Some(&ni) = order.get(p.sel) {
                p.chosen = Some((ni, t));
            }
        }
        if let Some((ni, ct)) = p.chosen {
            if !p.thud && t - ct >= 0.3 {
                // the collapse lands: a heavy thud and a ring of dust thrown out
                p.thud = true;
                if !still {
                    for j in 0..40 {
                        let a = j as f32 / 40.0 * TAU;
                        self.fx.push(super::Fx {
                            x: cx + a.cos() * 6.0,
                            y: cy + 24.0 + a.sin() * 4.0,
                            vx: a.cos() * 190.0,
                            vy: a.sin() * 60.0 - 20.0,
                            life: 0.0,
                            max: 0.6,
                            size: 0.7,
                            bright: 0.8,
                            kind: super::FxKind::Burst,
                        });
                    }
                }
            }
            if !p.ran && (t - ct >= 0.42 || still) {
                p.ran = true;
                let key = p.nodes.get(ni).map(|nd| nd.key.clone());
                if let Some(item) = items.iter().find(|it| Some(format!("{}|{}", it.1, it.2)) == key).map(|it| it.0.clone()) {
                    self.palette_run(item);
                }
                if p.closing.is_none() {
                    p.closing = Some(t);
                }
            }
        }
        Some(p)
    }

    /// The typed line drifts slowly back and forth round the lower edge, in orbit.
    fn orbit_sway(&self) -> f32 {
        if self.motion() <= 0.0 || self.store.settings.reduced_motion {
            0.0
        } else {
            0.08 * (self.time * 0.42).sin()
        }
    }

    /// What a result holds, as one ghostly line: the last words in a conversation, a
    /// person's status, a community's description, the message that was found.
    fn snippet_of(&self, item: &PItem) -> String {
        let cut = |s: &str, n: usize| -> String {
            let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
            if s.chars().count() <= n {
                s
            } else {
                let mut c: String = s.chars().take(n).collect();
                if let Some(sp) = c.rfind(' ') {
                    c.truncate(sp);
                }
                c + "..."
            }
        };
        match item {
            PItem::Channel(c) => {
                let Some(ch) = self.store.channel(*c) else { return String::new() };
                if ch.kind == ChannelKind::Voice {
                    let here = self.sim.voice_users(ch.id).len() + (self.voice.channel == Some(ch.id)) as usize;
                    return if here == 0 { "quiet, nobody here".into() } else { format!("{here} here now") };
                }
                match ch.messages.iter().rev().find(|m| m.thread_root.is_none()) {
                    Some(m) => {
                        let who = &self.store.user(m.author).name;
                        cut(&format!("{who}: {}", crate::markdown::plain(&m.text)), 84)
                    }
                    None => "nothing said yet".into(),
                }
            }
            PItem::User(u) => {
                let u = self.store.user(*u);
                if !u.status.trim().is_empty() {
                    cut(&u.status, 84)
                } else if !u.bio.trim().is_empty() {
                    cut(u.bio.lines().next().unwrap_or(""), 84)
                } else {
                    String::new()
                }
            }
            PItem::Branch(super::Branch::Community(c)) => match self.store.community(*c) {
                Some(com) if com.dormant(crate::model::now()) => {
                    let weeks = (crate::model::now() - com.last_visit) / (7 * 86400);
                    format!("asleep, unvisited for {weeks} weeks")
                }
                Some(com) => cut(&com.description, 84),
                None => String::new(),
            },
            // the found words are already its label: say when, and what came next
            PItem::Message(c, m) => {
                let Some(ch) = self.store.channel(*c) else { return String::new() };
                let Some(i) = ch.messages.iter().position(|x| x.id == *m) else { return String::new() };
                let when = crate::timefmt::ago(ch.messages[i].ts);
                match ch.messages[i + 1..].iter().find(|x| x.thread_root.is_none()) {
                    Some(next) => {
                        let who = &self.store.user(next.author).name;
                        cut(&format!("{when}, then {who}: {}", crate::markdown::plain(&next.text)), 96)
                    }
                    None => format!("{when}, the last word there"),
                }
            }
            _ => String::new(),
        }
    }

    /// Letters set around a circle (their centres on it, upright), each trembling a
    /// little; new ones (with `born`) drop in from further out.
    fn arc_text(&mut self, l: &text::Layout, cx: f32, cy: f32, rt: f32, born: Option<&Vec<f32>>, alpha: f32) {
        let t = self.time;
        let still = self.motion() <= 0.0 || self.store.settings.reduced_motion;
        let span = (l.w / rt).min(TAU * 0.8);
        let shrink = if l.w / rt > TAU * 0.8 { TAU * 0.8 / (l.w / rt) } else { 1.0 };
        // along the lower edge, read left to right
        let a0 = PI * 0.5 + span * 0.5 + self.orbit_sway();
        self.ui.text_ex(l, 0.0, 0.0, alpha, TextFx::None, |g| {
            let mid = g.x + g.adv * 0.5;
            let a = a0 - mid / rt * shrink;
            let fresh = born.and_then(|b| b.get(g.idx as usize)).map_or(9.0, |b| t - b);
            let drop = if still || fresh > 0.5 { 0.0 } else { (1.0 - anim::spring_step(fresh, 22.0, 0.42)) * 14.0 };
            let r = rt + drop;
            let tremble = if still { 0.0 } else { 0.55 * (t * 29.0 + g.idx as f32 * 1.7).sin() };
            let (px, py) = (cx + r * a.cos(), cy + r * a.sin() + tremble);
            let dx = px - (g.x + g.adv * 0.5);
            let dy = py - (g.y - g.size * 0.35);
            Some((dx, dy, shrink.max(0.6), if fresh < 0.08 { fresh / 0.08 } else { 1.0 }))
        });
    }

    /// A name that settles in like falling sand: each letter drops in from above, one
    /// after another, with a few grains of dust falling through it.
    fn sand_text(&mut self, l: &text::Layout, x: f32, y: f32, at: f32, alpha: f32, still: bool) {
        let pal = self.ui.pal;
        if still {
            self.ui.text_ex(l, x, y, alpha, TextFx::None, |_| None);
            return;
        }
        self.ui.text_ex(l, x, y, alpha, TextFx::None, |g| {
            let ti = at - g.idx as f32 * 0.018;
            let e = anim::ease_out_cubic((ti / 0.22).clamp(0.0, 1.0));
            Some((0.0, -(1.0 - e) * 7.0, 1.0, anim::smoothstep(0.0, 0.16, ti)))
        });
        if at > -0.1 && at < 0.6 {
            // grains falling through the letters as they arrive
            for i in 0..l.glyphs.len().min(40) {
                let g = l.glyphs[i];
                let ti = at - g.idx as f32 * 0.018;
                if !(0.0..0.35).contains(&ti) {
                    continue;
                }
                for k in 0..3 {
                    let seed = anim::hash01(g.idx as u64 * 7 + k);
                    let gy = y + g.y - g.size * (0.9 - ti * 2.6) + seed * 4.0;
                    let gx = x + g.x + g.adv * seed;
                    self.ui.circle(gx, gy, 0.5, ui::with_alpha(pal.particle, (1.0 - ti / 0.35) * 0.8 * alpha));
                }
            }
            self.ui.wants_frame = true;
        }
    }
}
