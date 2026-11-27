//! Searching, without a box.
//!
//! **The Echo Pool** (Ctrl+F): the bottom of the window opens into a pool of the void,
//! a shallow dark hollow ringed by hovering dust. A white pebble drops into it with a
//! splash and the ripples run out across it. What you type rises out of the middle as
//! letters of dust, every key sending a small shock through the pool; backspace is a
//! gust that tears the last letter away into the dark. What is found blooms out of the
//! pool as small glowing spheres that float up and hang above it, each tied by a
//! thread of light to the branch it grew on. The sphere nearest the pointer opens: the
//! message flows out of it and hangs in the air, its writer and its time circling it
//! like small moons. Click it (or Enter) and it flies back up its thread into the tree,
//! and the conversation opens there.
//!
//! **The Pollen Cloud** (Ctrl+F inside a conversation): a slow vortex of dust at the
//! foot of the tree. Its dust is drawn out into the letters you type. A thick glowing
//! thread shoots up from it and winds round the conversation's branch; going through
//! what was found (the wheel, or up and down) the thread pulses and pulls each message
//! out of the leaves, down into the cloud, to be read there, while the conversation
//! scrolls to it. Enter stays there; Ctrl+F again widens the search into the pool.

use super::{App, View};
use crate::anim::{self, Spring};
use crate::font::Font;
use crate::model::Id;
use crate::platform::{CursorIcon, Host, Key};
use crate::text::{self, Style};
use crate::textedit::TextEdit;
use crate::ui::{self, Rect, TextFx};
use std::collections::HashMap;

const TAU: f32 = std::f32::consts::TAU;
const PI: f32 = std::f32::consts::PI;
/// Spheres shown at once.
const PADS: usize = 30;

/// The letters typed, as dust (which letter, where, how much ink), and the text they
/// were made for: what the wind takes when letters go.
#[derive(Default)]
pub(super) struct Letters {
    text: String,
    dots: Vec<(u32, f32, f32, f32)>,
    /// The last keystroke (its shock through the pool or the cloud).
    key_at: f32,
}

pub struct Search {
    pub born: f32,
    pub edit: TextEdit,
    pub sel: usize,
    pub results: Vec<(Id, Id)>,
    pub query: String,
    pub list_born: f32,
    pub closing: Option<f32>,
    letters: Letters,
    /// How open each sphere is (the one nearest the pointer opens).
    grow: HashMap<Id, Spring>,
    /// The sphere in focus and since when (its message flows out).
    focus: Option<(Id, f32)>,
    /// A sphere on its way back up into the tree: which, from where, since when.
    chosen: Option<(Id, Id, (f32, f32), f32)>,
    /// Ripples across the pool: when, how strong.
    ripples: Vec<(f32, f32)>,
    splashed: bool,
}

impl Search {
    pub fn new(time: f32, text: &str) -> Search {
        let mut edit = TextEdit::default();
        if !text.is_empty() {
            edit.insert(text, time);
        }
        Search {
            born: time,
            edit,
            sel: 0,
            results: Vec::new(),
            query: String::from("\u{0}"),
            list_born: time,
            closing: None,
            letters: Letters::default(),
            grow: HashMap::new(),
            focus: None,
            chosen: None,
            ripples: Vec::new(),
            splashed: false,
        }
    }
}

pub struct Cloud {
    pub ch: Id,
    pub born: f32,
    pub edit: TextEdit,
    pub sel: usize,
    pub results: Vec<Id>,
    pub query: String,
    pub closing: Option<f32>,
    letters: Letters,
    /// When the thread last pulled a message down (the current one).
    pull_at: f32,
    /// When the thread first shot up.
    thread_at: Option<f32>,
}

impl Cloud {
    pub fn new(ch: Id, time: f32) -> Cloud {
        Cloud { ch, born: time, edit: TextEdit::default(), sel: 0, results: Vec::new(), query: String::from("\u{0}"), closing: None, letters: Letters::default(), pull_at: -9.0, thread_at: None }
    }
}

impl App {
    /// Typed letters as dust at (x, y): new ones rise from `from` (a point and a spread),
    /// old ones shiver from the last keystroke; letters that are gone blow away.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn dust_letters(&mut self, lt: &mut Letters, edit: &TextEdit, x: f32, y: f32, st: Style, from: (f32, f32, f32, f32), alpha: f32, gust: f32) {
        let t = self.time;
        let pal = self.ui.pal;
        let still = self.motion() <= 0.0 || self.store.settings.reduced_motion;
        let q = edit.text();
        // what changed: the letters past the common start went (the wind takes them)
        let common = lt.text.chars().zip(q.chars()).take_while(|(a, b)| a == b).count() as u32;
        if q != lt.text {
            if q.chars().count() as u32 > common || q.len() != lt.text.len() {
                lt.key_at = t;
            }
            if !still {
                let mut rng = anim::Rng::new((t * 1000.0) as u64 ^ 0x9057);
                for d in lt.dots.iter().filter(|d| d.0 >= common) {
                    let sp = rng.range(260.0, 640.0) * gust;
                    self.fx.push(super::Fx {
                        x: d.1,
                        y: d.2,
                        vx: sp,
                        vy: rng.range(-90.0, 50.0),
                        life: -rng.range(0.0, 0.06),
                        max: rng.range(0.35, 0.8),
                        size: 0.6,
                        bright: 0.85,
                        kind: super::FxKind::Burst,
                    });
                }
            }
            lt.text = q.clone();
        }
        let l = text::layout_plain(&mut self.ui.fonts, &q, st, f32::INFINITY, 0.0);
        let dots = self.ui.glyph_dots(&l, x, y, 1.15);
        let since_key = t - lt.key_at;
        let shock = if still { 0.0 } else { (-since_key * 9.0).exp() };
        for (i, d) in dots.iter().enumerate() {
            let born = edit.born.get(d.0 as usize).copied().unwrap_or(-9.0);
            let a = if still { 9.0 } else { t - born };
            let h1 = anim::hash01(i as u64 ^ 0x1e77);
            let h2 = anim::hash01((i as u64).wrapping_mul(31) ^ 0x2e77);
            let u = anim::ease_out_cubic(((a - h1 * 0.08) / 0.42).clamp(0.0, 1.0));
            // from somewhere in the pool (or the cloud), up into its place
            let ang = h1 * TAU;
            let (sx, sy) = (from.0 + ang.cos() * from.2 * h2, from.1 + ang.sin() * from.3 * h2);
            let (mut px, mut py) = (sx + (d.1 - sx) * u, sy + (d.2 - sy) * u);
            // floating, never quite still
            if !still {
                px += (t * 21.0 + i as f32 * 1.3).sin() * 0.35;
                py += (t * 17.0 + i as f32 * 0.7).cos() * 0.35 + (t * 1.4 + d.1 * 0.02).sin() * 0.8;
            }
            // a key scatters the letters a little, and they gather again
            if shock > 0.01 && a > 0.05 {
                let (dx, dy) = (d.1 - from.0, d.2 - from.1);
                let dl = dx.hypot(dy).max(1.0);
                px += dx / dl * 3.0 * shock * (0.4 + h2);
                py += dy / dl * 3.0 * shock * (0.4 + h2) + (h1 - 0.5) * 2.0 * shock;
            }
            self.ui.circle(px, py, 0.55 + 0.15 * d.3, ui::with_alpha(pal.ink, alpha * (0.4 + 0.6 * d.3) * (0.3 + 0.7 * u)));
        }
        lt.dots = dots;
        if !still && (since_key < 1.0 || edit.born.iter().any(|b| t - b < 0.6)) {
            self.ui.wants_frame = true;
        }
    }

    // ------------------------------------------------------------------ the pool

    pub(super) fn search_ui(&mut self, mut s: Search, host: &mut dyn Host) -> Option<Search> {
        let t = self.time;
        let pal = self.ui.pal;
        let ts = self.ts();
        let (w, h) = self.logical();
        let still = self.motion() <= 0.0 || self.store.settings.reduced_motion;
        let age = if still { 9.0 } else { t - s.born };
        let shut = s.closing.map_or(0.0, |c| if still { 1.0 } else { ((t - c) / 0.35).clamp(0.0, 1.0) });
        if shut >= 1.0 {
            self.pool_open = false;
            self.aim_camera();
            return None;
        }
        let open_k = anim::ease_out_cubic((age / 0.35).clamp(0.0, 1.0)) * (1.0 - anim::ease_in_out(shut));
        // the world steps back a little; a click in the empty dark closes
        self.ui.rect(Rect::new(0.0, 0.0, w, h), ui::with_alpha(pal.bg, 0.45 * open_k), 0.0);
        let back = self.ui.interact(ui::id("pool-dark"), Rect::new(0.0, 0.0, w, h), CursorIcon::Arrow);
        // ---- input
        let mut open: Option<(Id, Id)> = None;
        if s.closing.is_none() && s.chosen.is_none() {
            let mut keys = std::mem::take(&mut self.ui.input.keys);
            let mut txt = std::mem::take(&mut self.ui.input.text);
            let r = s.edit.handle(&mut keys, &mut txt, host, t, false, None);
            for (key, _, _) in keys.iter() {
                match key {
                    Key::Down | Key::Right => s.sel = (s.sel + 1).min(s.results.len().min(PADS).saturating_sub(1)),
                    Key::Up | Key::Left => s.sel = s.sel.saturating_sub(1),
                    _ => {}
                }
            }
            keys.retain(|k| !matches!(k.0, Key::Down | Key::Up | Key::Left | Key::Right));
            self.ui.input.keys = keys;
            self.ui.input.text = txt;
            if r.escape || back.clicked {
                s.closing = Some(t);
            }
            if r.submit {
                open = s.results.get(s.sel).copied();
            }
        }
        let q = s.edit.text();
        if q != s.query {
            s.results = self.run_search(&q);
            s.query = q.clone();
            s.sel = 0;
            s.list_born = t;
            s.focus = None;
        }
        // ---- the pool itself
        let home = matches!(self.view, View::Home);
        let pcx = if home { w * 0.62 } else { w * 0.5 };
        let pcy = h - 92.0;
        let rx = (w * 0.2).clamp(150.0, 270.0) * open_k;
        let ry = rx * 0.2;
        let deep = ui::mix(pal.bg, [0.0, 0.0, 0.0, 1.0], 0.45);
        if rx > 1.0 {
            // a shallow dark hollow, deepest in the middle
            for row in 0..36 {
                let v = (row as f32 + 0.5) / 36.0 * 2.0 - 1.0;
                let half = rx * (1.0 - v * v).max(0.0).sqrt();
                let y = pcy + v * ry;
                let depth = 1.0 - v.abs();
                self.ui.rect(Rect::new(pcx - half, y - ry / 36.0, half * 2.0, ry * 2.0 / 36.0 + 0.5), ui::with_alpha(deep, (0.35 + 0.5 * depth) * open_k), ry / 36.0);
            }
            // a slow sheen across the surface
            for line in 0..3 {
                let ly = pcy + (line as f32 - 1.0) * ry * 0.4;
                let lw = rx * (0.5 - 0.12 * (line as f32 - 1.0).abs());
                let drift = if still { 0.0 } else { (t * 0.25 + line as f32).sin() * rx * 0.15 };
                let mut x = pcx - lw + drift;
                while x < pcx + lw + drift {
                    self.ui.circle(x, ly, 0.45, ui::with_alpha(pal.soft, 0.12 * open_k));
                    x += 5.0;
                }
            }
            // its rim: a ring of dust hovering just above the edge
            for i in 0..110 {
                let a = i as f32 / 110.0 * TAU;
                let bob = if still { 0.0 } else { (t * 1.3 + i as f32 * 0.7).sin() * 1.6 };
                let jr = 1.0 + (anim::hash01(i as u64 ^ 0x9001) - 0.5) * 0.05;
                self.ui.circle(pcx + a.cos() * rx * jr, pcy + a.sin() * ry * jr - 2.0 + bob, 0.6, ui::with_alpha(pal.soft, (0.35 + 0.35 * a.sin().max(0.0)) * open_k));
            }
        }
        // ---- the pebble: it forms above the pool and drops in with a splash
        const DROP: (f32, f32) = (0.1, 0.34);
        if !still && age < DROP.1 {
            let u = ((age - DROP.0) / (DROP.1 - DROP.0)).clamp(0.0, 1.0);
            let y = pcy - 170.0 + 170.0 * u * u;
            let fade = (age / DROP.0).min(1.0);
            for j in 0..22 {
                let a = j as f32 * 2.399;
                let r = (j as f32 / 22.0).sqrt();
                self.ui.circle(pcx + a.cos() * r * 4.2, y + a.sin() * r * 3.0, 0.7, ui::with_alpha(pal.ink, fade * (0.6 + 0.4 * (1.0 - r))));
            }
            self.ui.glow(pcx, y, 12.0, ui::with_alpha(pal.ink, 0.35 * fade));
            self.ui.wants_frame = true;
        } else if !s.splashed {
            s.splashed = true;
            s.ripples.push((t, 1.0));
            if !still {
                let mut rng = anim::Rng::new((t * 1000.0) as u64 ^ 0x5b1a);
                for _ in 0..28 {
                    let sp = rng.range(90.0, 230.0);
                    let a = rng.range(-PI * 0.85, -PI * 0.15);
                    self.fx.push(super::Fx {
                        x: pcx + rng.range(-6.0, 6.0),
                        y: pcy,
                        vx: a.cos() * sp * 0.6,
                        vy: a.sin() * sp,
                        life: 0.0,
                        max: rng.range(0.5, 0.9),
                        size: 0.7,
                        bright: 0.9,
                        kind: super::FxKind::Fall(pcy + 4.0),
                    });
                }
            }
        }
        // every key sends a small ripple out from the middle
        if s.letters.key_at > s.born + DROP.1 && s.ripples.last().map_or(true, |r| r.0 < s.letters.key_at) && t - s.letters.key_at < 0.02 {
            s.ripples.push((t, 0.45));
        }
        s.ripples.retain(|r| t - r.0 < 1.4);
        for &(at, strength) in &s.ripples {
            let u = ((t - at) / 1.3).clamp(0.0, 1.0);
            let rr = 6.0 + (rx - 6.0) * anim::ease_out_cubic(u);
            let n = (rr * 0.5) as usize + 12;
            for j in 0..n {
                let a = j as f32 / n as f32 * TAU;
                self.ui.circle(pcx + a.cos() * rr, pcy + a.sin() * rr * 0.2, 0.55, ui::with_alpha(pal.ink, 0.6 * strength * (1.0 - u) * open_k));
            }
            self.ui.wants_frame = true;
        }
        // ---- the letters, rising out of the middle
        let st = Style::new(Font::Light, 28.0 * ts, pal.ink);
        let tw = self.ui.measure(&q, st);
        let ly = pcy - ry - 64.0 * ts;
        let mut lt = std::mem::take(&mut s.letters);
        let letters_a = open_k * (1.0 - shut);
        self.dust_letters(&mut lt, &s.edit, pcx - tw * 0.5, ly + shut * 50.0, st, (pcx, pcy, rx * 0.5, ry * 0.5), letters_a, 1.0);
        s.letters = lt;
        // where the next letter will come: a small light, breathing
        if s.closing.is_none() {
            let cx = pcx + tw * 0.5 + 6.0;
            let pulse = if still { 1.0 } else { 0.55 + 0.45 * ((t - s.edit.last_edit) * 5.0).cos() };
            self.ui.circle(cx, ly + 19.0 * ts, 1.4, ui::with_alpha(pal.ink, pulse * open_k));
            self.ui.glow(cx, ly + 19.0 * ts, 6.0, ui::with_alpha(pal.ink, 0.25 * pulse * open_k));
        }
        if !q.trim().is_empty() && s.results.is_empty() && t - s.list_born > 0.25 {
            let nst = Style::new(Font::Regular, 12.5 * ts, ui::with_alpha(pal.dim, open_k));
            let nw = self.ui.measure("nothing found", nst);
            self.ui.label("nothing found", pcx - nw * 0.5, pcy + ry + 10.0, nst, TextFx::Arrive { t: t - s.list_born - 0.25 });
        }
        // ---- what was found: spheres floating up out of the pool
        let n = s.results.len().min(PADS);
        let per_row = 8usize;
        let base_y = ly - 70.0 * ts;
        let mut pads: Vec<(f32, f32)> = Vec::with_capacity(n);
        for i in 0..n {
            let row = i / per_row;
            let in_row = (n - row * per_row).min(per_row);
            let col = (i % per_row) as f32 - (in_row as f32 - 1.0) * 0.5;
            let span = (in_row as f32 * 0.5).max(1.0);
            // loosely, like lilies on water, never a grid
            let jx = (anim::hash01(i as u64 ^ 0x1111) - 0.5) * 34.0;
            let jy = (anim::hash01(i as u64 ^ 0x2222) - 0.5) * 26.0;
            let x = pcx + col * 78.0 + if row % 2 == 1 { 20.0 } else { 0.0 } + jx;
            let y = base_y - row as f32 * 66.0 + (col / span).powi(2) * 26.0 + jy;
            pads.push((x.clamp(30.0, w - 30.0), y.max(40.0)));
        }
        let (mx, my) = self.ui.mouse();
        let near = if self.ui.input.mouse_in && s.chosen.is_none() && s.closing.is_none() {
            pads.iter().enumerate().map(|(i, p)| (i, (p.0 - mx).hypot(p.1 - my))).filter(|(_, d)| *d < 60.0).min_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal)).map(|x| x.0)
        } else {
            None
        };
        if let Some(i) = near {
            if self.ui.input.moved {
                s.sel = i;
            }
        }
        let focus_i = if n > 0 { Some(s.sel.min(n - 1)) } else { None };
        let focus_msg = focus_i.and_then(|i| s.results.get(i)).map(|r| r.1);
        if s.focus.map(|f| f.0) != focus_msg {
            s.focus = focus_msg.map(|m| (m, t));
        }
        let (ox, oy, z) = self.tree_xf();
        let mut drawn: Vec<(usize, (f32, f32), f32)> = Vec::new();
        for i in 0..n {
            let (ch, msg) = s.results[i];
            let ia = if still { 9.0 } else { t - s.list_born - i as f32 * 0.025 };
            if ia <= 0.0 {
                continue;
            }
            let rise = if still { 1.0 } else { anim::spring_step(ia, 11.0, 0.62) };
            let (tx, ty) = pads[i];
            let drift = if still { (0.0, 0.0) } else { ((t * 0.6 + i as f32).sin() * 2.5, (t * 0.5 + i as f32 * 1.3).cos() * 2.0) };
            let sink = shut * 60.0;
            let (px, py) = (pcx + (tx - pcx) * rise + drift.0, pcy + (ty - pcy) * rise + drift.1 + sink);
            let g = s.grow.entry(msg).or_insert_with(|| Spring::new(0.0, anim::HOVER));
            g.set(if Some(i) == focus_i { 1.0 } else { 0.0 });
            g.update(self.ui.dt);
            if still {
                g.snap(g.target);
            }
            let gk = g.pos.max(0.0);
            if !g.settled() {
                self.ui.wants_frame = true;
            }
            // a fine stem down to the water, like a lily's
            let stem_n = ((pcy - py) / 6.0).max(0.0) as usize;
            for j in 0..stem_n {
                let u = j as f32 / stem_n.max(1) as f32;
                let sway = (u * PI).sin() * 6.0 * (anim::hash01(msg) - 0.5);
                self.ui.circle(px + (pcx + (tx - pcx) * 0.25 - px) * u + sway, py + (pcy - py) * u, 0.4, ui::with_alpha(pal.soft, 0.16 * open_k * (1.0 - u * 0.5)));
            }
            drawn.push((i, (px, py), gk));
            // the thread of light up to the branch it grew on
            if let Some((li, si)) = self.star_sub(ch) {
                if let Some(tip) = self.sub_tip(li, si) {
                    let to = (tip.0 * z + ox, tip.1 * z + oy);
                    let grow_t = if still { 1.0 } else { anim::ease_out_cubic(((t - s.list_born - 0.2 - i as f32 * 0.02) / 0.5).clamp(0.0, 1.0)) };
                    let bright = 0.09 + 0.6 * gk;
                    let d = (to.0 - px).hypot(to.1 - py);
                    let nn = (d / 5.0) as usize + 2;
                    let bow = if px < to.0 { -40.0 } else { 40.0 };
                    for j in 0..nn {
                        let u = j as f32 / nn as f32;
                        if u > grow_t {
                            break;
                        }
                        let (bx, by) = (px + (to.0 - px) * u + (u * PI).sin() * bow * 0.3, py + (to.1 - py) * u - (u * PI).sin() * 30.0);
                        self.ui.circle(bx, by, 0.45 + 0.2 * gk, ui::with_alpha(pal.ink, bright * open_k * if gk > 0.1 { 1.0 } else { 0.7 }));
                    }
                    if gk > 0.05 && grow_t >= 1.0 {
                        self.ui.glow(to.0, to.1, 9.0, ui::with_alpha(pal.ink, 0.35 * gk * open_k));
                        // a bead of light running up it
                        let u = if still { 0.5 } else { (t * 0.8).fract() };
                        let (bx, by) = (px + (to.0 - px) * u + (u * PI).sin() * bow * 0.3, py + (to.1 - py) * u - (u * PI).sin() * 30.0);
                        self.ui.circle(bx, by, 1.2, ui::with_alpha(pal.ink, gk * open_k));
                    }
                }
            }
        }
        // the spheres over their threads
        for &(i, (px, py), gk) in &drawn {
            let msg = s.results[i].1;
            let r = 5.2 * (1.0 + 1.3 * gk);
            let dots = 26 + (40.0 * gk) as usize;
            for j in 0..dots {
                let a = j as f32 * 2.399 + msg as f32 * 0.01;
                let rr = (j as f32 / dots as f32).sqrt();
                let (x, y) = (px + a.cos() * rr * r, py + a.sin() * rr * r);
                // lit from above left, like a small moon
                let light = 0.55 + 0.45 * (-(a.cos() * rr * 0.7 + a.sin() * rr * 0.7)).clamp(-1.0, 1.0);
                self.ui.circle(x, y, 0.6, ui::with_alpha(pal.ink, open_k * (0.35 + 0.55 * (1.0 - rr)) * light));
            }
            self.ui.glow(px, py, r * 2.6, ui::with_alpha(pal.ink, (0.12 + 0.18 * gk) * open_k));
            let id = ui::id2(ui::id("pool-pad"), msg);
            let resp = if s.closing.is_none() && s.chosen.is_none() { self.ui.interact(id, Rect::new(px - 16.0, py - 16.0, 32.0, 32.0), CursorIcon::Hand) } else { ui::Resp::default() };
            if resp.clicked {
                open = Some(s.results[i]);
            }
        }
        // ---- the sphere in focus: its message flows out and hangs in the air, its
        // writer and its time circling it
        if let (Some(i), Some((fm, since))) = (focus_i, s.focus) {
            if let Some(&(_, (px, py), gk)) = drawn.iter().find(|d| d.0 == i) {
                let (ch, msg) = s.results[i];
                if msg == fm && gk > 0.05 {
                    if let Some(m) = self.store.message(ch, msg).cloned() {
                        let fa = if still { 9.0 } else { t - since };
                        let plain = crate::markdown::plain(&m.text);
                        let snippet: String = plain.chars().take(220).collect();
                        let tw_max = 300.0f32.min(w * 0.3);
                        let right = px + 40.0 + tw_max < w - 20.0;
                        let terms: Vec<String> = q.split_whitespace().filter(|t| !t.contains(':')).map(|t| t.to_lowercase()).collect();
                        let base = Style::new(Font::Regular, 14.0 * ts, ui::with_alpha(pal.text, open_k));
                        let hi = Style::new(Font::Medium, 14.0 * ts, ui::with_alpha(pal.ink, open_k));
                        let spans = highlight(&snippet, &terms, base, hi);
                        let mut l = text::layout(&mut self.ui.fonts, &spans, tw_max, 20.0 * ts);
                        if l.lines.len() > 4 {
                            let cut = l.lines[3].g1;
                            l.glyphs.truncate(cut);
                            l.lines.truncate(4);
                            l.h = l.lines[3].top + l.lines[3].height;
                        }
                        let lw = l.lines.iter().map(|x| x.width).fold(0.0f32, f32::max);
                        let tx = if right { px + 40.0 } else { px - 40.0 - lw };
                        let ty = (py - l.h * 0.5 - 4.0).max(16.0);
                        // the dust streams out of the sphere into the words, then the words
                        // settle crisp
                        let crisp = anim::smoothstep(0.35, 0.6, fa);
                        if crisp < 1.0 {
                            let dots = self.ui.layout_dots(&l, tx, ty, 1.3);
                            let far = dots.iter().map(|d| (d.0 - px).hypot(d.1 - py)).fold(1.0f32, f32::max);
                            for (j, d) in dots.iter().enumerate() {
                                let near = (d.0 - px).hypot(d.1 - py) / far;
                                let u = anim::ease_out_cubic(((fa - near * 0.2 - anim::hash01(j as u64) * 0.05) / 0.25).clamp(0.0, 1.0));
                                let (x, y) = (px + (d.0 - px) * u, py + (d.1 - py) * u);
                                self.ui.circle(x, y, 0.55, ui::with_alpha(pal.ink, open_k * (1.0 - crisp) * (0.3 + 0.7 * d.2) * u.max(0.2)));
                            }
                            self.ui.wants_frame = true;
                        }
                        if crisp > 0.0 {
                            self.ui.text(&l, tx, ty, crisp, TextFx::None);
                        }
                        // the writer and the time, circling it
                        let name = self.store.user(m.author).name.clone();
                        let when = crate::timefmt::stamp(m.ts);
                        let place = self.store.channel_title(ch);
                        let orbit = if still { 0.6 } else { t * 0.7 };
                        let (orx, ory) = (28.0 + 12.0 * gk, 18.0 + 7.0 * gk);
                        for (k2, (label, font, col)) in [(name, Font::Medium, pal.ink), (format!("{when}, {place}"), Font::Regular, pal.dim)].into_iter().enumerate() {
                            let a = orbit + k2 as f32 * PI;
                            let sst = Style::new(font, 11.0 * ts, ui::with_alpha(col, open_k * gk));
                            let sw = self.ui.measure(&label, sst);
                            let (ex, ey) = (px + a.cos() * orx, py + a.sin() * ory);
                            self.ui.label(&label, ex - sw * 0.5, ey - 7.0 * ts, sst, TextFx::None);
                        }
                        if !still {
                            self.ui.wants_frame = true;
                        }
                    }
                }
            }
        }
        // ---- chosen: it flies back up its thread into the tree, and there it opens
        if let Some((ch, msg)) = open {
            if s.chosen.is_none() {
                let from = s.results.iter().position(|r| r.1 == msg).and_then(|i| drawn.iter().find(|d| d.0 == i)).map(|d| d.1).unwrap_or((pcx, pcy));
                s.chosen = Some((ch, msg, from, t));
            }
        }
        if let Some((ch, msg, from, at)) = s.chosen {
            let u = if still { 1.0 } else { ((t - at) / 0.4).clamp(0.0, 1.0) };
            let to = self.star_sub(ch).and_then(|(li, si)| self.sub_tip(li, si)).map(|tip| (tip.0 * z + ox, tip.1 * z + oy)).unwrap_or((w * 0.4, h * 0.4));
            let e = u * u;
            let (x, y) = (from.0 + (to.0 - from.0) * e, from.1 + (to.1 - from.1) * e - (u * PI).sin() * 30.0);
            for b in 0..6 {
                let bu = (u - b as f32 * 0.04).max(0.0);
                let be = bu * bu;
                self.ui.circle(from.0 + (to.0 - from.0) * be, from.1 + (to.1 - from.1) * be - (bu * PI).sin() * 30.0, 1.6 - b as f32 * 0.2, ui::with_alpha(pal.ink, 1.0 - b as f32 * 0.15));
            }
            self.ui.glow(x, y, 12.0, ui::with_alpha(pal.ink, 0.4));
            self.ui.wants_frame = true;
            if u >= 1.0 {
                s.closing = Some(t);
                s.chosen = None;
                self.pool_open = false;
                self.jump_to(ch, msg);
                self.aim_camera();
            }
        }
        if s.closing.is_some() && self.pool_open {
            self.pool_open = false;
            self.aim_camera();
        }
        self.ui.wants_frame = true;
        Some(s)
    }

    // ------------------------------------------------------------------ the cloud

    pub(super) fn cloud_ui(&mut self, mut c: Cloud, host: &mut dyn Host) -> Option<Cloud> {
        let t = self.time;
        let pal = self.ui.pal;
        let ts = self.ts();
        let (w, h) = self.logical();
        let still = self.motion() <= 0.0 || self.store.settings.reduced_motion;
        if self.view != View::Channel(c.ch) {
            return None;
        }
        let age = if still { 9.0 } else { t - c.born };
        let shut = c.closing.map_or(0.0, |x| if still { 1.0 } else { ((t - x) / 0.35).clamp(0.0, 1.0) });
        if shut >= 1.0 {
            return None;
        }
        let k = anim::ease_out_cubic((age / 0.4).clamp(0.0, 1.0)) * (1.0 - shut);
        // ---- input
        if c.closing.is_none() {
            let mut keys = std::mem::take(&mut self.ui.input.keys);
            let mut txt = std::mem::take(&mut self.ui.input.text);
            let r = c.edit.handle(&mut keys, &mut txt, host, t, false, None);
            let n = c.results.len();
            let mut moved = 0i32;
            for (key, _, _) in keys.iter() {
                match key {
                    Key::Down => moved += 1,
                    Key::Up => moved -= 1,
                    _ => {}
                }
            }
            keys.retain(|k| !matches!(k.0, Key::Down | Key::Up));
            self.ui.input.keys = keys;
            self.ui.input.text = txt;
            // the wheel goes through what was found too
            let wheel = self.ui.input.wheel.1;
            if wheel != 0.0 && n > 0 {
                self.ui.input.wheel.1 = 0.0;
                moved += if wheel > 0.0 { -1 } else { 1 };
            }
            if moved != 0 && n > 0 {
                c.sel = (c.sel as i32 + moved).clamp(0, n as i32 - 1) as usize;
                c.pull_at = t;
                self.jump_to(c.ch, c.results[c.sel]);
            }
            if r.escape {
                c.closing = Some(t);
            }
            if r.submit {
                if let Some(&m) = c.results.get(c.sel) {
                    self.jump_to(c.ch, m);
                }
                c.closing = Some(t);
            }
        }
        let q = c.edit.text();
        if q != c.query {
            c.results = self.run_search_in(c.ch, &q);
            c.query = q.clone();
            c.sel = 0;
            if !c.results.is_empty() {
                c.pull_at = t;
                if c.thread_at.is_none() {
                    c.thread_at = Some(t);
                }
                self.jump_to(c.ch, c.results[0]);
            }
        }
        // ---- the cloud at the foot of the tree
        let (ox, oy, z) = self.tree_xf();
        let col_x = self.column().0;
        // round the foot of the tree, its words held inside it
        let rr = ((col_x - 24.0) * 0.5).clamp(90.0, 150.0);
        let lo = rr + 12.0;
        let hi = (col_x - rr - 12.0).max(lo);
        let ccx = ox.clamp(lo, hi);
        let ccy = self.ground_y() - 100.0;
        let st = Style::new(Font::Light, 20.0 * ts, pal.ink);
        let tw = self.ui.measure(&q, st);
        let breathe = if still { 1.0 } else { 1.0 + 0.05 * (t * 1.2).sin() };
        let spin = if still { 0.0 } else { t * 0.6 };
        for i in 0..260u64 {
            let h1 = anim::hash01(i ^ 0xc10d);
            let h2 = anim::hash01(i.wrapping_mul(13) ^ 0xc10e);
            let r = (0.25 + 0.75 * h1.sqrt()) * rr * breathe * k;
            // inner dust turns faster
            let a = h2 * TAU + spin * (1.6 - h1);
            let (x, y) = (ccx + a.cos() * r, ccy + a.sin() * r * 0.5);
            self.ui.circle(x, y, 0.55, ui::with_alpha(pal.soft, (0.18 + 0.4 * (1.0 - h1)) * k));
        }
        // ---- the letters, drawn out of the cloud's dust
        let mut lt = std::mem::take(&mut c.letters);
        let ly = ccy - rr * 0.32 - 12.0 * ts;
        self.dust_letters(&mut lt, &c.edit, ccx - tw * 0.5, ly, st, (ccx, ccy, rr * 0.9, rr * 0.45), k, 0.7);
        c.letters = lt;
        if c.closing.is_none() {
            let cx = ccx + tw * 0.5 + 5.0;
            let pulse = if still { 1.0 } else { 0.55 + 0.45 * ((t - c.edit.last_edit) * 5.0).cos() };
            self.ui.circle(cx, ly + 14.0 * ts, 1.3, ui::with_alpha(pal.ink, pulse * k));
        }
        // ---- the thread up to the conversation's branch, wound round it
        let tip = self.star_sub(c.ch).and_then(|(li, si)| self.sub_tip(li, si)).map(|p| (p.0 * z + ox, p.1 * z + oy));
        if let (Some(to), Some(at)) = (tip, c.thread_at) {
            let up = if still { 1.0 } else { anim::ease_out_cubic(((t - at) / 0.35).clamp(0.0, 1.0)) };
            let from = (ccx, ccy - rr * 0.5);
            let pull = if still { 9.0 } else { t - c.pull_at };
            let d = (to.0 - from.0).hypot(to.1 - from.1);
            let nn = (d / 2.6) as usize + 2;
            let at_u = |u: f32| (from.0 + (to.0 - from.0) * u + (u * PI).sin() * 26.0, from.1 + (to.1 - from.1) * u);
            // a pulse runs up and comes back down with what it pulled
            let bead_up = (pull / 0.25).clamp(0.0, 1.0);
            let bead_down = ((pull - 0.25) / 0.35).clamp(0.0, 1.0);
            for j in 0..nn {
                let u = j as f32 / nn as f32;
                if u > up {
                    break;
                }
                let p = at_u(u);
                let near_bead = if pull < 0.6 {
                    let b = if pull < 0.25 { bead_up } else { 1.0 - bead_down };
                    (1.0 - ((u - b).abs() / 0.08).min(1.0)) * 0.8
                } else {
                    0.0
                };
                // three strands twisting round each other: thick and alive
                for strand in 0..3 {
                    let ph = strand as f32 * TAU / 3.0 + u * 22.0 - if still { 0.0 } else { t * 3.0 };
                    let off = ph.sin() * 1.6;
                    self.ui.circle(p.0 + off, p.1 + ph.cos() * 0.6, 0.55, ui::with_alpha(pal.ink, (0.4 + near_bead) * k));
                }
            }
            if up >= 1.0 {
                // wound round the branch
                for j in 0..54 {
                    let u = j as f32 / 54.0;
                    let a = u * TAU * 3.0 + if still { 0.0 } else { t * 2.0 };
                    self.ui.circle(to.0 + a.cos() * 9.0, to.1 + 8.0 - u * 16.0 + a.sin() * 3.0, 0.55, ui::with_alpha(pal.ink, 0.7 * k * (0.5 + 0.5 * a.sin().abs())));
                }
                self.ui.glow(to.0, to.1, 12.0, ui::with_alpha(pal.ink, 0.3 * k));
            }
            // ---- the message pulled down out of the leaves, to be read under the cloud
            if let Some(&msg) = c.results.get(c.sel) {
                if let Some(m) = self.store.message(c.ch, msg).cloned() {
                    let plain = crate::markdown::plain(&m.text);
                    let snippet: String = plain.chars().take(200).collect();
                    let terms: Vec<String> = q.split_whitespace().filter(|t| !t.contains(':')).map(|t| t.to_lowercase()).collect();
                    let tw_max = rr * 1.65;
                    let base = Style::new(Font::Regular, 13.5 * ts, ui::with_alpha(pal.text, k));
                    let hi = Style::new(Font::Medium, 13.5 * ts, ui::with_alpha(pal.ink, k));
                    let spans = highlight(&snippet, &terms, base, hi);
                    let mut l = text::layout(&mut self.ui.fonts, &spans, tw_max, 19.0 * ts);
                    if l.lines.len() > 3 {
                        let cut = l.lines[2].g1;
                        l.glyphs.truncate(cut);
                        l.lines.truncate(3);
                        l.h = l.lines[2].top + l.lines[2].height;
                    }
                    let lw = l.lines.iter().map(|x| x.width).fold(0.0f32, f32::max);
                    let tx = (ccx - lw * 0.5).max(16.0);
                    let ty = ccy - rr * 0.12;
                    let land = ((pull - 0.25) / 0.45).clamp(0.0, 1.0);
                    if land < 1.0 {
                        // down the thread from the leaves, into the words
                        let dots = self.ui.layout_dots(&l, tx, ty, 1.35);
                        for (j, d) in dots.iter().enumerate() {
                            let hj = anim::hash01(j as u64 ^ 0x7011);
                            let u = ((land - hj * 0.3) / 0.7).clamp(0.0, 1.0);
                            let (x, y) = if u < 0.5 {
                                let p = at_u(1.0 - u * 2.0);
                                (p.0 + (hj - 0.5) * 6.0, p.1)
                            } else {
                                let e = anim::ease_out_cubic((u - 0.5) * 2.0);
                                (from.0 + (d.0 - from.0) * e, from.1 + (d.1 - from.1) * e)
                            };
                            if pull >= 0.25 {
                                self.ui.circle(x, y, 0.55, ui::with_alpha(pal.ink, k * (0.4 + 0.6 * d.2)));
                            }
                        }
                        self.ui.wants_frame = true;
                    } else {
                        self.ui.text(&l, tx, ty, 1.0, TextFx::Arrive { t: pull - 0.7 });
                    }
                    // who and when, and which of how many
                    let name = self.store.user(m.author).name.clone();
                    let meta = format!("{name}, {}   {} of {}", crate::timefmt::stamp(m.ts), c.sel + 1, c.results.len());
                    let mst = Style::new(Font::Regular, 11.0 * ts, ui::with_alpha(pal.dim, k * land));
                    let mw = self.ui.measure(&meta, mst);
                    self.ui.label(&meta, ccx - mw * 0.5, ty + l.h + 6.0 * ts, mst, TextFx::None);
                }
            }
        }
        if !q.trim().is_empty() && c.results.is_empty() {
            let nst = Style::new(Font::Regular, 12.5 * ts, ui::with_alpha(pal.dim, k));
            let nw = self.ui.measure("not in this conversation", nst);
            self.ui.label("not in this conversation", ccx - nw * 0.5, ccy - rr * 0.08, nst, TextFx::None);
        }
        let _ = (w, h);
        self.ui.wants_frame = true;
        Some(c)
    }
}

/// A snippet with the words searched for brighter.
fn highlight(snippet: &str, terms: &[String], base: Style, hi: Style) -> Vec<text::Span> {
    let mut spans = Vec::new();
    let sl = snippet.to_lowercase();
    let mut i0 = 0;
    while i0 < snippet.len() {
        let next = terms.iter().filter(|t| !t.is_empty()).filter_map(|t| sl.get(i0..).and_then(|rest| rest.find(t.as_str())).map(|p| (p + i0, t.len()))).min();
        match next {
            Some((p, len)) if snippet.is_char_boundary(p) && snippet.is_char_boundary(p + len) => {
                if p > i0 {
                    spans.push(text::Span::new(&snippet[i0..p], base));
                }
                spans.push(text::Span::new(&snippet[p..p + len], hi));
                i0 = p + len;
            }
            _ => {
                spans.push(text::Span::new(&snippet[i0..], base));
                break;
            }
        }
    }
    spans
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn found_words_are_marked_whatever_the_letters_around_them() {
        let st = Style::new(Font::Regular, 12.0, [1.0; 4]);
        let sp = highlight("Good night, rustaceans", &["night".to_string()], st, st);
        assert_eq!(sp.iter().map(|s| s.text.as_str()).collect::<Vec<_>>(), vec!["Good ", "night", ", rustaceans"]);
        // letters whose lower case is longer never split a character
        let sp = highlight("İstanbul at night", &["night".to_string()], st, st);
        assert_eq!(sp.iter().map(|s| s.text.as_str()).collect::<String>(), "İstanbul at night");
        assert!(highlight("", &["x".to_string()], st, st).is_empty());
    }
}
