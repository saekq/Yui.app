//! Expression: how people show what they feel, in the world's own dust.
//!
//! - **Reactions as a constellation.** A reaction is a small living object of dots
//!   (a flame with an orange heart, a hollow grey skull, a heart with a red one...).
//!   Added, it drops in from above with a heavy little thud and a bounce and settles
//!   beside the message. Many of the same don't show a number: they merge into one
//!   bigger, brighter object that drifts slowly round its place like a small moon.
//!   Rest the pointer on it and faint threads run to the figures of who reacted.
//! - **A place's own emoji, as sprites.** Its keepers add pictures (PNG, GIF, any
//!   picture); each is turned into a stippled silhouette over a faint aura of its own
//!   main colour, typed as :name: anywhere in that place. Sending one, it flies out of
//!   your figure and splats onto the conversation with a ring of dust.
//! - **Stickers worn on your figure.** A sticker (a wizard hat, cat ears, a crown, a
//!   halo, horns, a bow) flies from the conversation onto your figure's head and
//!   stays for five minutes; on someone else, it sits on their small figure by their
//!   name.
//! - **The Emoji Nest** (nest.rs): the emoji button lowers a nest of glowing vines
//!   that stays put until you click outside it; a vortex of dust over its rim is its
//!   search, and three nodes on the rim weave it into emoji, stickers or GIFs.
//! - **Fruit to pick.** A role a place offers (say a headset for its players) hangs as
//!   a glowing fruit under its branch. Pick it and a stream of its colour flows into
//!   your figure, which wears the role's emblem from then on; your roles there orbit
//!   your figure as small glyphs (a keeper's sharp triangle, a newcomer's soft
//!   circle).
//! - **Moving pictures.** GIFs play in the conversation, a little slower and blended
//!   from frame to frame so they sit calmly in the dark.

use super::overlays::Overlay;
use super::{App, View};
use crate::anim;
use crate::font::Font;
use crate::model::{now, Id, Message};
use crate::platform::{CursorIcon, Host};
use crate::text::Style;
use crate::ui::{self, Rect, TextFx};
use std::collections::HashMap;

const TAU: f32 = std::f32::consts::TAU;

/// The emoji every place has: (pictogram, the character, its name).
pub const EMOJI: &[(u8, char, &str)] = &[
    (1, '\u{2764}', "heart"),
    (4, '\u{1F525}', "fire"),
    (8, '\u{1F602}', "laughing"),
    (13, '\u{1F480}', "skull"),
    (7, '\u{1F44D}', "plus one"),
    (6, '\u{1F440}', "eyes"),
    (2, '\u{2B50}', "star"),
    (5, '\u{2728}', "sparkles"),
    (3, '\u{1F642}', "smile"),
    (9, '\u{1F389}', "party"),
    (10, '\u{2705}', "check"),
    (11, '\u{1F331}', "sprout"),
    (12, '\u{1F319}', "moon"),
];

pub const STICKERS: &[&str] = &["", "wizard hat", "cat ears", "crown", "halo", "horns", "bow"];
pub const EMBLEMS: &[&str] = &["", "headset", "brush", "book", "controller", "leaf", "note", "shell"];
/// How long a sticker stays worn (seconds).
pub const STICKER_FOR: i64 = 300;

/// The colour at the heart of a reaction, if it has one (prismatic infusion: the
/// world grey, feelings a little warm).
pub fn core_of(kind: u8) -> Option<[f32; 3]> {
    match kind {
        4 => Some([1.0, 0.55, 0.18]),
        1 => Some([0.95, 0.32, 0.42]),
        2 => Some([1.0, 0.86, 0.42]),
        9 => Some([0.55, 0.78, 1.0]),
        11 => Some([0.5, 0.9, 0.55]),
        _ => None,
    }
}

/// An emblem's colour when it streams into the figure.
fn emblem_colour(e: u8) -> [f32; 3] {
    match e {
        1 => [0.55, 0.75, 1.0],
        2 => [1.0, 0.6, 0.75],
        3 => [0.95, 0.8, 0.5],
        4 => [0.7, 0.6, 1.0],
        5 => [0.55, 0.9, 0.55],
        6 => [1.0, 0.75, 0.4],
        _ => [0.6, 0.95, 0.9],
    }
}

pub use super::nest::{Spore, SporeFor};

#[derive(Default)]
pub struct ExprState {
    /// Sprites by picture path: (texture key, aura colour, aspect), or None when it
    /// couldn't be read.
    pub sprites: HashMap<String, Option<(u64, [f32; 3], f32)>>,
    /// The place whose emoji the sprites are set for (and the version of its list).
    pub sprites_for: Option<(Id, usize)>,
    /// Emoji flying from your figure to the conversation: (pictogram, when, to).
    pub splats: Vec<(u8, f32, (f32, f32))>,
    /// A sticker worn on your figure: which, since when.
    pub worn: Option<(u8, f32)>,
    /// Picked fruit streaming into the figure: (from, when, emblem).
    pub harvest: Vec<((f32, f32), f32, u8)>,
    /// GIF frames (texture key, how long it shows) by preview key.
    pub gifs: HashMap<String, Vec<(u64, f32)>>,
    /// The place whose emoji messages are being laid out for.
    pub layout_place: Option<Id>,
}

impl App {
    // ------------------------------------------------------------------ reactions

    /// A reaction as a small living object beside a message: `count` of the same make
    /// it bigger and brighter (no number); `since` (seconds since it was added) drops
    /// it in from above with a thud and a bounce. Returns how wide it is.
    pub(super) fn reaction_object(&mut self, kind: u8, count: usize, x: f32, y: f32, alpha: f32, since: f32, seed: u64, hover: f32) -> f32 {
        let t = self.time;
        let pal = self.ui.pal;
        let still = self.motion() <= 0.0 || self.store.settings.reduced_motion;
        let n = count.max(1) as f32;
        let size = 13.0 * (1.0 + 0.32 * n.ln()) * (1.0 + 0.12 * hover);
        let bright = (0.62 + 0.12 * n.ln()).min(1.0);
        // dropping in: it falls, lands at 0.32 s, bounces once and settles
        let mut dy = 0.0;
        if since < 0.8 && !still {
            if since < 0.32 {
                let u = since / 0.32;
                dy = -(1.0 - u * u) * 150.0;
            } else {
                let b = since - 0.32;
                dy = -(b * 9.0).sin().max(0.0) * 7.0 * (-b * 5.0).exp();
                if b < 0.3 {
                    // a puff of dust where it lands
                    let k = b / 0.3;
                    for j in 0..10 {
                        let a = j as f32 / 10.0 * TAU;
                        self.ui.circle(x + a.cos() * (4.0 + 12.0 * k), y + size * 0.4 + a.sin() * 2.0 * k, 0.5, ui::with_alpha(pal.soft, 0.6 * (1.0 - k) * alpha));
                    }
                }
            }
            self.ui.wants_frame = true;
        }
        // a slow small orbit round its place, like a moon
        let ph = anim::hash01(seed) * TAU;
        let (ox, oy) = if still { (0.0, 0.0) } else { ((t * 0.7 + ph).cos() * (1.2 + 0.6 * n.ln()), (t * 0.7 + ph).sin() * (0.8 + 0.4 * n.ln())) };
        let col = ui::with_alpha(ui::mix(pal.soft, pal.ink, bright), alpha);
        // a skull stays a hollow grey; the rest glow a little
        let core = core_of(kind);
        if kind != 13 {
            self.ui.glow(x + ox, y + oy + dy, size * 0.7, ui::with_alpha(pal.ink, 0.05 * bright * alpha));
        }
        self.ui.pictogram_alive(kind, x + ox, y + oy + dy, size, if kind == 13 { ui::with_alpha(pal.soft, alpha * 0.9) } else { col }, if still { 0.0 } else { t }, core);
        if !still {
            self.ui.wants_frame = true;
        }
        size + 8.0
    }

    /// Faint threads from a reaction to the small figures of who reacted (pointer on it).
    pub(super) fn reaction_threads(&mut self, users: &[Id], x: f32, y: f32, k: f32) {
        if k <= 0.02 || users.is_empty() {
            return;
        }
        let pal = self.ui.pal;
        let n = users.len().min(8);
        for (i, u) in users.iter().take(n).enumerate() {
            let a = std::f32::consts::PI * (1.1 + 0.8 * if n == 1 { 0.5 } else { i as f32 / (n - 1) as f32 });
            let (ax, ay) = (x + a.cos() * 44.0, y + a.sin() * 30.0 - 6.0);
            let steps = 12;
            for j in 0..steps {
                let v = j as f32 / steps as f32;
                let sag = (v * std::f32::consts::PI).sin() * 4.0;
                self.ui.circle(x + (ax - x) * v, y + (ay - y) * v + sag, 0.5, ui::with_alpha(pal.soft, 0.55 * k));
            }
            self.ui.glow(ax, ay, 9.0, ui::with_alpha(pal.bg, 0.8 * k));
            self.avatar(*u, ax, ay, 6.0, 0.95 * k, *u == self.store.me);
        }
    }

    // ------------------------------------------------------------------ the place's own emoji

    /// Make the place's own emoji ready to draw (as pictograms 128 and up).
    pub(super) fn place_sprites(&mut self, place: Option<Id>, host: &mut dyn Host) {
        let list: Vec<(String, String)> = place.map(|p| self.store.place(p).emoji).unwrap_or_default();
        let want = place.map(|p| (p, list.len()));
        if self.expr.sprites_for == want && self.ui.sprites.len() == list.len() {
            return;
        }
        let mut out = Vec::with_capacity(list.len());
        for (_, path) in list.iter().take(128) {
            if !self.expr.sprites.contains_key(path) {
                let made = host.load_image(std::path::Path::new(path)).map(|img| self.make_sprite(&img, path));
                self.expr.sprites.insert(path.clone(), made);
            }
            out.push(self.expr.sprites.get(path).cloned().flatten().unwrap_or((0, [0.5, 0.5, 0.5], 1.0)));
        }
        self.ui.sprites = out;
        self.expr.sprites_for = want;
        // layouts made with the old list are stale
        for st in self.chats.values_mut() {
            st.cache.clear();
        }
    }

    /// A picture turned into a sprite: a stippled silhouette, and its main colour.
    fn make_sprite(&mut self, img: &crate::platform::RgbaImage, path: &str) -> (u64, [f32; 3], f32) {
        let aspect = img.w.max(1) as f32 / img.h.max(1) as f32;
        let side = 48u32;
        let (w, h) = if aspect >= 1.0 { (side, ((side as f32 / aspect).round() as u32).max(1)) } else { (((side as f32 * aspect).round() as u32).max(1), side) };
        // its main colour: the average of its colourful, solid pixels
        let (mut r, mut g, mut b, mut wsum) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
        for px in img.px.chunks_exact(4).step_by(((img.px.len() / 4) / 4096).max(1)) {
            let (pr, pg, pb, pa) = (px[0] as f32 / 255.0, px[1] as f32 / 255.0, px[2] as f32 / 255.0, px[3] as f32 / 255.0);
            let mx = pr.max(pg).max(pb);
            let mn = pr.min(pg).min(pb);
            let wgt = (mx - mn) * pa + 0.02 * pa;
            r += pr * wgt;
            g += pg * wgt;
            b += pb * wgt;
            wsum += wgt;
        }
        let aura = if wsum > 0.0 { [r / wsum, g / wsum, b / wsum] } else { [0.6, 0.6, 0.6] };
        // the silhouette: transparent parts stay empty, the rest stippled by light
        let small = crate::image::resize(img, w, h);
        let mut mask = crate::image::stipple(img, w, h, crate::image::Dither::ErrorDiffusion, anim::hash_str(path));
        for (i, px) in mask.px.chunks_exact_mut(4).enumerate() {
            let a = small.px.get(i * 4 + 3).copied().unwrap_or(255);
            if a < 60 {
                px[0] = 0;
            } else if a > 200 && px[0] < 128 {
                // dark solid parts (eyes, mouths) still show, a little denser
                px[0] = if (i * 7 + i / w as usize) % 3 == 0 { 255 } else { 0 };
            }
        }
        let key = anim::hash_str(&format!("sprite:{path}"));
        self.r.upload_image(key, &mask, true);
        (key, aura, aspect)
    }

    /// A message's text with the place's own emoji (:name:) put in as the characters
    /// that draw them.
    pub(super) fn with_sprites(&self, place: Option<Id>, text: &str) -> String {
        let Some(p) = place else { return text.to_string() };
        if !text.contains(':') {
            return text.to_string();
        }
        let list = self.store.place(p).emoji;
        let mut out = text.to_string();
        for (i, (name, _)) in list.iter().enumerate().take(128) {
            let tag = format!(":{name}:");
            if out.contains(&tag) {
                out = out.replace(&tag, &char::from_u32(0xE000 + i as u32).unwrap_or(' ').to_string());
            }
        }
        out
    }

    /// Add pictures as the place's own emoji (named after the file).
    pub(super) fn add_own_emoji(&mut self, place: Id, host: &mut dyn Host) {
        let files = host.pick_files();
        let mut added = 0;
        for f in files.iter().take(20) {
            let Some(stem) = f.file_stem().map(|s| s.to_string_lossy().to_lowercase()) else { continue };
            let name: String = stem.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).take(24).collect();
            let name = name.trim_matches('_').to_string();
            if name.is_empty() || host.load_image(f).is_none() {
                continue;
            }
            let path = f.to_string_lossy().into_owned();
            let p = self.store.place_mut(place);
            if !p.emoji.iter().any(|(n, _)| *n == name) {
                p.emoji.push((name, path));
                added += 1;
            }
        }
        if added > 0 {
            self.store.touch();
            self.expr.sprites_for = None;
            self.toast_note(&format!("{added} new emoji here"));
        }
    }

    /// Emoji you sent flying from your figure onto the conversation.
    pub(super) fn splat(&mut self, kinds: &[u8], to: (f32, f32)) {
        if self.motion() <= 0.0 || self.store.settings.reduced_motion {
            return;
        }
        for (i, k) in kinds.iter().take(6).enumerate() {
            self.expr.splats.push((*k, self.time + i as f32 * 0.08, (to.0 + i as f32 * 16.0, to.1)));
        }
    }

    pub(super) fn splats_ui(&mut self) {
        if self.expr.splats.is_empty() {
            return;
        }
        let t = self.time;
        let pal = self.ui.pal;
        let from = self.figure_chest();
        let fly = 0.55;
        let list = std::mem::take(&mut self.expr.splats);
        let mut keep = Vec::new();
        for (k, at, to) in list {
            let age = t - at;
            if age < 0.0 {
                keep.push((k, at, to));
                continue;
            }
            if age < fly {
                let u = anim::ease_in_out(age / fly);
                let mid = ((from.0 + to.0) * 0.5, from.1.min(to.1) - 120.0);
                let v = 1.0 - u;
                let (x, y) = (v * v * from.0 + 2.0 * v * u * mid.0 + u * u * to.0, v * v * from.1 + 2.0 * v * u * mid.1 + u * u * to.1);
                self.ui.pictogram(k, x, y, 16.0 + 6.0 * (u * std::f32::consts::PI).sin(), ui::with_alpha(pal.ink, 0.95));
            } else if age < fly + 0.45 {
                // it splats: a shockwave of dust ripples out over the conversation
                let u = (age - fly) / 0.45;
                for j in 0..24 {
                    let a = j as f32 / 24.0 * TAU;
                    let r = 6.0 + 40.0 * anim::ease_out_cubic(u);
                    self.ui.circle(to.0 + a.cos() * r, to.1 + a.sin() * r * 0.45, 0.6, ui::with_alpha(pal.ink, 0.6 * (1.0 - u)));
                }
                self.ui.pictogram(k, to.0, to.1, 16.0 * (1.0 + 0.3 * (1.0 - u)), ui::with_alpha(pal.ink, 0.9 * (1.0 - u)));
            } else {
                continue;
            }
            keep.push((k, at, to));
        }
        self.expr.splats = keep;
        self.ui.wants_frame = true;
    }

    // ------------------------------------------------------------------ stickers

    /// Send a sticker: a message that is the sticker, and it lands on your figure.
    pub(super) fn send_sticker(&mut self, ch: Id, kind: u8) {
        self.post_extra(ch, String::new(), format!("sticker:{kind}"));
        self.expr.worn = Some((kind, self.time));
    }

    /// The sticker someone is wearing in a conversation (their latest, if recent).
    pub(super) fn worn_by(&self, ch: Id, user: Id) -> Option<u8> {
        let c = self.store.channel(ch)?;
        let cut = now() - STICKER_FOR;
        c.messages.iter().rev().take(60).take_while(|m| m.ts >= cut).find(|m| m.author == user).and_then(|m| m.tag("sticker")).and_then(|k| k.parse().ok())
    }

    /// A sticker on a head: (cx, cy) its middle, (rx, ry) its radii; `grow` 0..1 as the
    /// head's dots reorganise into it.
    pub(super) fn draw_sticker(&mut self, kind: u8, cx: f32, cy: f32, rx: f32, ry: f32, alpha: f32, grow: f32) {
        let pal = self.ui.pal;
        let g = grow.clamp(0.0, 1.0);
        let col = ui::with_alpha(ui::mix(pal.soft, pal.ink, 0.8), alpha);
        let dot = |ui: &mut ui::Ui, x: f32, y: f32| {
            // each dot comes up out of the head's middle as it forms
            let (px, py) = (cx + x * rx * g, cy + (y * ry) * g + (1.0 - g) * 0.0);
            ui.circle(px, py, 0.62, col);
        };
        match kind {
            1 => {
                // a wizard's hat: a brim and a cone leaning back, a few stars on it
                for i in 0..18 {
                    let a = i as f32 / 18.0 * TAU;
                    dot(&mut self.ui, a.cos() * 1.25, -0.82 + a.sin() * 0.18);
                }
                for j in 0..14 {
                    let u = j as f32 / 13.0;
                    let (tx, ty) = (0.45 * u * u, -0.85 - 1.9 * u);
                    let half = 0.8 * (1.0 - u);
                    for s in [-1.0f32, 1.0] {
                        dot(&mut self.ui, tx + s * half, ty);
                    }
                }
                dot(&mut self.ui, -0.2, -1.5);
                dot(&mut self.ui, 0.25, -1.9);
            }
            2 => {
                // cat ears
                for s in [-1.0f32, 1.0] {
                    let base = (s * 0.62, -0.78);
                    let tip = (s * 0.95, -1.75);
                    for j in 0..10 {
                        let u = j as f32 / 9.0;
                        dot(&mut self.ui, base.0 - s * 0.35 * (1.0 - u) + (tip.0 - base.0) * u, base.1 + (tip.1 - base.1) * u);
                        dot(&mut self.ui, base.0 + s * 0.35 * (1.0 - u) + (tip.0 - base.0) * u * 0.6, base.1 + (tip.1 - base.1) * u);
                    }
                }
            }
            3 => {
                // a crown: a band and five points
                for j in 0..20 {
                    let u = j as f32 / 19.0 * 2.0 - 1.0;
                    dot(&mut self.ui, u * 0.9, -0.95);
                    let zig = ((u + 1.0) * 2.0).fract();
                    let up = 1.0 - (zig * 2.0 - 1.0).abs();
                    dot(&mut self.ui, u * 0.9, -1.0 - 0.55 * up);
                }
            }
            4 => {
                // a halo, floating
                for i in 0..26 {
                    let a = i as f32 / 26.0 * TAU;
                    dot(&mut self.ui, a.cos() * 0.85, -1.55 + a.sin() * 0.2);
                }
                if g > 0.9 {
                    self.ui.glow(cx, cy - 1.55 * ry, rx * 1.1, ui::with_alpha(pal.ink, 0.1 * alpha));
                }
            }
            5 => {
                // two curved horns
                for s in [-1.0f32, 1.0] {
                    for j in 0..12 {
                        let u = j as f32 / 11.0;
                        let a = std::f32::consts::PI * (0.15 + 0.55 * u);
                        let (x, y) = (s * (0.55 + 0.45 * a.cos()), -0.7 - 0.9 * a.sin());
                        dot(&mut self.ui, x, y);
                        if u < 0.7 {
                            dot(&mut self.ui, x - s * 0.12, y + 0.08);
                        }
                    }
                }
            }
            _ => {
                // a bow on the side of the head
                let (bx, by) = (0.7, -0.75);
                for s in [-1.0f32, 1.0] {
                    for i in 0..10 {
                        let a = i as f32 / 10.0 * TAU;
                        dot(&mut self.ui, bx + s * (0.3 + 0.25 * a.cos()), by + 0.22 * a.sin() * (1.0 - 0.5 * a.cos().abs()));
                    }
                }
                dot(&mut self.ui, bx, by);
            }
        }
    }

    /// The sticker on your own figure, for five minutes after you sent it.
    pub(super) fn worn_ui(&mut self) {
        let Some((kind, at)) = self.expr.worn else { return };
        let age = self.time - at;
        if age > STICKER_FOR as f32 || !self.awake() || self.fell_dead() {
            if age > STICKER_FOR as f32 {
                self.expr.worn = None;
            }
            return;
        }
        let (hx, hy, rx, ry) = self.figure_head();
        let still = self.motion() <= 0.0 || self.store.settings.reduced_motion;
        // it flies over from the conversation first, then the head grows it
        let grow = if still { 1.0 } else { anim::spring_step(age - 0.35, 12.0, 0.5).clamp(0.0, 1.2) };
        if age < 0.35 && !still {
            let (w, h) = self.logical();
            let u = anim::ease_in_out(age / 0.35);
            let (sx, sy) = (w * 0.5, h - 140.0);
            let (x, y) = (sx + (hx - sx) * u, sy + (hy - sy) * u - (u * std::f32::consts::PI).sin() * 80.0);
            let pal = self.ui.pal;
            for j in 0..8 {
                self.ui.circle(x + (j as f32 * 1.7).sin() * 3.0, y + (j as f32 * 2.3).cos() * 3.0, 0.8, ui::with_alpha(pal.ink, 0.9));
            }
            self.ui.wants_frame = true;
            return;
        }
        let fade = 1.0 - anim::smoothstep(STICKER_FOR as f32 - 2.0, STICKER_FOR as f32, age);
        self.draw_sticker(kind, hx, hy, rx, ry, fade, grow);
        let id = ui::id("worn-sticker");
        let r = Rect::new(hx - rx * 1.4, hy - ry * 2.6, rx * 2.8, ry * 1.8);
        let _ = self.ui.interact(id, r, CursorIcon::Hand);
        self.hints.extra.push((id, format!("{}, sent by you", STICKERS.get(kind as usize).copied().unwrap_or(""))));
        if grow < 1.0 {
            self.ui.wants_frame = true;
        }
    }

    // ------------------------------------------------------------------ emblems, fruit, role glyphs

    /// A role's emblem: a tiny stippled icon.
    pub(super) fn draw_emblem(&mut self, kind: u8, x: f32, y: f32, s: f32, col: ui::Color) {
        let d = |ui: &mut ui::Ui, a: f32, b: f32| ui.circle(x + a * s, y + b * s, (0.55 * s.max(0.8)).min(0.9), col);
        match kind {
            1 => {
                // a headset
                for i in 0..9 {
                    let a = std::f32::consts::PI * (1.05 + 0.9 * i as f32 / 8.0);
                    d(&mut self.ui, a.cos() * 3.0, a.sin() * 3.0);
                }
                for (a, b) in [(-3.2, 0.6), (-3.2, 1.6), (3.2, 0.6), (3.2, 1.6), (2.4, 2.8), (1.4, 3.3)] {
                    d(&mut self.ui, a, b);
                }
            }
            2 => {
                // a brush
                for i in 0..5 {
                    d(&mut self.ui, -2.0 + i as f32 * 0.9, 2.0 - i as f32 * 0.9);
                }
                for (a, b) in [(2.4, -2.2), (2.9, -2.8), (1.9, -2.9), (2.6, -3.4)] {
                    d(&mut self.ui, a, b);
                }
            }
            3 => {
                // an open book
                for i in 0..5 {
                    let u = i as f32 / 4.0;
                    d(&mut self.ui, -3.0 + 3.0 * u, -1.0 + 0.6 * u);
                    d(&mut self.ui, 3.0 - 3.0 * u, -1.0 + 0.6 * u);
                    d(&mut self.ui, -3.0 + 3.0 * u, 1.8 + 0.6 * u);
                    d(&mut self.ui, 3.0 - 3.0 * u, 1.8 + 0.6 * u);
                }
            }
            4 => {
                // a game controller
                for i in 0..10 {
                    let a = i as f32 / 10.0 * TAU;
                    d(&mut self.ui, a.cos() * 3.6, a.sin() * 1.8);
                }
                d(&mut self.ui, -1.6, 0.0);
                d(&mut self.ui, 1.4, -0.4);
                d(&mut self.ui, 2.0, 0.4);
            }
            5 => {
                // a leaf
                for i in 0..7 {
                    let u = i as f32 / 6.0;
                    let w = (u * std::f32::consts::PI).sin() * 1.6;
                    d(&mut self.ui, -3.0 + 6.0 * u, -w);
                    d(&mut self.ui, -3.0 + 6.0 * u, w);
                }
            }
            6 => {
                // a note
                for i in 0..5 {
                    d(&mut self.ui, 1.0, -2.6 + i as f32 * 1.0);
                }
                for (a, b) in [(0.0, 2.2), (-0.8, 1.8), (-0.6, 2.6), (1.8, -2.4), (2.4, -1.8)] {
                    d(&mut self.ui, a, b);
                }
            }
            _ => {
                // a spiral shell
                for i in 0..12 {
                    let a = i as f32 * 0.7;
                    let r = 0.4 + i as f32 * 0.26;
                    d(&mut self.ui, a.cos() * r, a.sin() * r);
                }
            }
        }
    }

    /// The place's offered roles hang as glowing fruit under its branch: pick one to
    /// wear it (pick it again to give it back).
    pub(super) fn fruits_ui(&mut self) {
        if !self.tree_ready() || !self.awake() || self.fell_busy() || !matches!(self.view, View::Home | View::Branch(_)) || !matches!(self.overlay, Overlay::None) {
            return;
        }
        let pal = self.ui.pal;
        let t = self.time;
        let still = self.motion() <= 0.0 || self.store.settings.reduced_motion;
        let me = self.store.me;
        let (ox, oy, z) = self.tree_xf();
        let mut picked = None;
        for (li, b) in self.lobes.clone().into_iter().enumerate() {
            let super::Branch::Community(cid) = b else { continue };
            let Some(lobe) = self.tree.lobes.get(li).cloned() else { continue };
            if lobe.dormant {
                continue;
            }
            let offers: Vec<(String, u8)> = self.store.place(cid).emblems.iter().filter(|e| e.2).map(|e| (e.0.clone(), e.1)).collect();
            let n = offers.len();
            for (i, (role, emblem)) in offers.into_iter().enumerate() {
                let have = self.store.community(cid).map_or(false, |c| c.roles.iter().any(|r| r.name == role && r.members.contains(&me)));
                let wx = lobe.center.0 + (i as f32 - (n as f32 - 1.0) * 0.5) * 14.0;
                let wy = lobe.bounds.3 + 5.0;
                let sway = if still { 0.0 } else { (t * 1.1 + i as f32 + li as f32).sin() * 1.5 };
                let (x, y) = (wx * z + ox + sway, wy * z + oy + 6.0);
                // a short stalk and the fruit, glowing softly in its colour
                let c = emblem_colour(emblem);
                for j in 0..4 {
                    self.ui.circle(x - sway * (1.0 - j as f32 / 4.0), y - 8.0 + j as f32 * 1.6, 0.5, ui::with_alpha(pal.soft, 0.7));
                }
                let pulse = if still { 1.0 } else { 0.8 + 0.2 * (t * 2.0 + i as f32).sin() };
                let a = if have { 0.35 } else { 1.0 };
                self.ui.glow(x, y, 12.0 * pulse, [c[0], c[1], c[2], 0.28 * a]);
                for j in 0..14 {
                    let ang = j as f32 * 2.399;
                    let r = (j as f32 / 14.0).sqrt() * 4.2;
                    self.ui.circle(x + ang.cos() * r, y + ang.sin() * r * 1.1, 0.7, ui::with_alpha(ui::mix(pal.ink, [c[0], c[1], c[2], 1.0], 0.45), 0.9 * a));
                }
                let id = ui::id2(ui::id2(ui::id("fruit"), cid), i as u64);
                let resp = self.ui.interact(id, Rect::new(x - 9.0, y - 10.0, 18.0, 20.0), CursorIcon::Hand);
                self.hints.extra.push((id, if have { format!("you wear {role}: pick again to give it back") } else { format!("pick to wear {role}") }));
                if resp.clicked {
                    picked = Some((cid, role.clone(), emblem, (x, y), have));
                }
                if !still {
                    self.ui.wants_frame = true;
                }
            }
        }
        if let Some((cid, role, emblem, at, have)) = picked {
            if let Some(c) = self.store.community_mut(cid) {
                if let Some(r) = c.roles.iter_mut().find(|r| r.name == role) {
                    if have {
                        r.members.retain(|m| *m != me);
                    } else if !r.members.contains(&me) {
                        r.members.push(me);
                    }
                }
            }
            self.store.touch();
            if !have {
                // it bursts, and a stream of its colour flows into your figure
                self.expr.harvest.push((at, self.time, emblem));
                self.burst(at.0, at.1, 18, 0.9);
            }
        }
    }

    /// The glyphs of your roles in the place you are in, orbiting your figure: a
    /// keeper's sharp triangle, a newcomer's soft circle, and the emblems you wear.
    pub(super) fn role_glyphs_ui(&mut self) {
        let t = self.time;
        let pal = self.ui.pal;
        let still = self.motion() <= 0.0 || self.store.settings.reduced_motion;
        // the stream from a picked fruit
        let flows = std::mem::take(&mut self.expr.harvest);
        let chest = self.figure_chest();
        let mut keep = Vec::new();
        for (from, at, emblem) in flows {
            let age = t - at;
            if age > 1.0 || still {
                continue;
            }
            let c = emblem_colour(emblem);
            for j in 0..18 {
                let lag = j as f32 * 0.025;
                let u = ((age - lag) / 0.8).clamp(0.0, 1.0);
                if u <= 0.0 || u >= 1.0 {
                    continue;
                }
                let e = anim::ease_in_out(u);
                let mid = ((from.0 + chest.0) * 0.5, from.1.min(chest.1) - 70.0);
                let v = 1.0 - e;
                let (x, y) = (v * v * from.0 + 2.0 * v * e * mid.0 + e * e * chest.0, v * v * from.1 + 2.0 * v * e * mid.1 + e * e * chest.1);
                self.ui.circle(x, y, 0.9, [c[0], c[1], c[2], 0.9 * (1.0 - u * 0.4)]);
            }
            keep.push((from, at, emblem));
            self.ui.wants_frame = true;
        }
        self.expr.harvest = keep;
        if !self.awake() || self.fell_dead() {
            return;
        }
        let Some(cid) = self.current_community() else { return };
        let me = self.store.me;
        let mut glyphs: Vec<u8> = Vec::new(); // 200 keeper, 201 newcomer, else emblem
        if self.keeps(me, cid) {
            glyphs.push(200);
        } else {
            let said: usize = self.store.community_channels(cid).iter().filter_map(|c| self.store.channel(*c)).map(|c| c.messages.iter().filter(|m| m.author == me).count()).sum();
            if said < 5 {
                glyphs.push(201);
            }
        }
        let emblems = self.store.place(cid).emblems;
        if let Some(c) = self.store.community(cid) {
            for (role, e, _) in emblems.iter() {
                if c.roles.iter().any(|r| &r.name == role && r.members.contains(&me)) && *e > 0 {
                    glyphs.push(*e);
                }
            }
        }
        if glyphs.is_empty() {
            return;
        }
        let (hx, hy, rx, _) = self.figure_head();
        let n = glyphs.len();
        for (i, g) in glyphs.into_iter().enumerate() {
            let a = if still { i as f32 / n as f32 * TAU } else { t * 0.45 + i as f32 / n as f32 * TAU };
            let (x, y) = (hx + a.cos() * rx * 2.6, hy - rx * 0.4 + a.sin() * rx * 0.9);
            // the far side of the orbit passes behind the head (dimmer)
            let behind = a.sin() < -0.2;
            let al = if behind { 0.35 } else { 0.85 };
            match g {
                200 => {
                    for j in 0..3 {
                        let (a0, a1) = (j as f32 / 3.0 * TAU - 1.57, (j + 1) as f32 / 3.0 * TAU - 1.57);
                        for k in 0..4 {
                            let u = k as f32 / 4.0;
                            let (px, py) = (x + (a0.cos() * (1.0 - u) + a1.cos() * u) * 4.0, y + (a0.sin() * (1.0 - u) + a1.sin() * u) * 4.0);
                            self.ui.circle(px, py, 0.6, ui::with_alpha(pal.ink, al));
                        }
                    }
                }
                201 => {
                    for k in 0..12 {
                        let h = anim::hash01(k as u64 ^ 0x5f);
                        let aa = k as f32 / 12.0 * TAU;
                        self.ui.circle(x + aa.cos() * (2.5 + h), y + aa.sin() * (2.5 + h), 0.5, ui::with_alpha(pal.soft, al * 0.8));
                    }
                }
                e => {
                    let c = emblem_colour(e);
                    self.draw_emblem(e, x, y, 0.85, ui::with_alpha(ui::mix(pal.ink, [c[0], c[1], c[2], 1.0], 0.4), al));
                }
            }
        }
        if !still {
            self.ui.wants_frame = true;
        }
    }

    // ------------------------------------------------------------------ the spore bloom

    // ------------------------------------------------------------------ moving pictures

    /// The frames of a GIF at a size (made once): (texture key, how long it shows).
    pub(super) fn gif_frames(&mut self, path: &str, wpx: u32, hpx: u32, tag: &str) -> Option<Vec<(u64, f32)>> {
        let key = format!("{tag}:{path}@{wpx}x{hpx}");
        if let Some(f) = self.expr.gifs.get(&key) {
            return if f.is_empty() { None } else { Some(f.clone()) };
        }
        let data = std::fs::metadata(path).ok().filter(|m| m.len() <= 64 << 20).and_then(|_| std::fs::read(path).ok());
        let frames = data.and_then(|d| crate::gif::decode(&d)).unwrap_or_default();
        let mut out = Vec::new();
        if frames.len() > 1 {
            for (i, f) in frames.iter().enumerate().take(64) {
                let small = crate::image::resize(&f.img, wpx.max(1), hpx.max(1));
                let k = anim::hash_str(&format!("{key}#{i}"));
                self.r.upload_image(k, &small, false);
                out.push((k, f.delay));
            }
        }
        self.expr.gifs.insert(key, out.clone());
        if out.is_empty() {
            None
        } else {
            Some(out)
        }
    }

    /// A GIF playing in a rect: a little slower than it was made, and blended from
    /// one frame into the next so it moves calmly.
    pub(super) fn draw_gif(&mut self, frames: &[(u64, f32)], r: Rect, alpha: f32, radius: f32) {
        let total: f32 = frames.iter().map(|f| f.1 * 1.3).sum::<f32>().max(0.05);
        let still = self.motion() <= 0.0 || self.store.settings.reduced_motion;
        let mut at = if still { 0.0 } else { self.time % total };
        let mut i = 0;
        while i < frames.len() && at > frames[i].1 * 1.3 {
            at -= frames[i].1 * 1.3;
            i += 1;
        }
        let i = i.min(frames.len() - 1);
        let d = frames[i].1 * 1.3;
        let blend = anim::smoothstep(0.6, 1.0, at / d.max(1e-3));
        self.ui.image_rounded(frames[i].0, r, [0.0, 0.0, 1.0, 1.0], 0, [1.0, 1.0, 1.0, alpha], radius);
        if blend > 0.01 {
            let next = frames[(i + 1) % frames.len()].0;
            self.ui.image_rounded(next, r, [0.0, 0.0, 1.0, 1.0], 0, [1.0, 1.0, 1.0, alpha * blend], radius);
        }
        if !still {
            self.ui.wants_frame = true;
        }
    }

    /// The extra rows a message has (a sticker, a dice roll), and their height.
    pub(super) fn extra_height(&self, m: &Message) -> f32 {
        let ts = self.ts();
        let mut h = 0.0;
        if m.tag("sticker").is_some() {
            h += 70.0 * ts;
        }
        if m.tag("roll").is_some() {
            h += 64.0 * ts;
        }
        if self.has_art_row(m) {
            h += super::vine::ART_ROW * ts;
        }
        h
    }

    /// A message shows a sticker of the vine's kind (or a GIF site's link as one).
    pub(super) fn has_art_row(&self, m: &Message) -> bool {
        m.tag("art").is_some() || (self.store.settings.gif_links && super::vine::gif_link(&m.text).is_some())
    }

    /// A sticker message: the sticker on a ghost of a head, and what it is.
    pub(super) fn draw_sticker_row(&mut self, m: &Message, x: f32, y: f32, alpha: f32) {
        let Some(k) = m.tag("sticker").and_then(|k| k.parse::<u8>().ok()) else { return };
        let pal = self.ui.pal;
        let ts = self.ts();
        let (cx, cy) = (x + 26.0, y + 44.0 * ts);
        for j in 0..22 {
            let a = j as f32 / 22.0 * TAU;
            self.ui.circle(cx + a.cos() * 10.0, cy + a.sin() * 12.0, 0.5, ui::with_alpha(pal.soft, 0.35 * alpha));
        }
        self.draw_sticker(k, cx, cy, 10.0, 12.0, alpha, 1.0);
        let name = STICKERS.get(k as usize).copied().unwrap_or("");
        self.ui.label(&format!("sent {name}"), x + 52.0, cy - 8.0 * ts, Style::new(Font::Italic, 12.5 * ts, ui::with_alpha(pal.dim, alpha)), TextFx::None);
    }

    /// The small figure by someone's name wears their sticker while it lasts.
    pub(super) fn worn_on_avatar(&mut self, ch: Id, user: Id, cx: f32, cy: f32, r: f32, alpha: f32) {
        if let Some(k) = self.worn_by(ch, user) {
            self.draw_sticker(k, cx, cy, r * 0.95, r * 0.95, alpha, 1.0);
        }
    }
}

/// Which pictograms a message's text holds (for the splat when it is sent).
pub fn pictograms_in(text: &str) -> Vec<u8> {
    text.chars().map(crate::text::pictogram_for).filter(|k| *k != 0).collect()
}
