//! Settings as a garden. No panel: a glowing dot drops from the top of the screen and,
//! as it falls, leaves a trail of dots behind it that draws a tall stalk down to the
//! grass. The categories sprout off it as it passes, like leaves on a vine, popping
//! into place with a soft bounce. A bud blooms when the pointer comes near and its name
//! floats up beside it; choosing one twists the stalk and grows branches out to the
//! left with a quick, elastic stretch, one per setting.
//!
//! The settings live on the branches. A slider is a taut string of dust: pull it and it
//! bends toward the pointer, thinning and brightening where the pull is strongest; let
//! go and it snaps back and rings. A switch is two pods, one hollow, one full of light;
//! the light runs across like a drop of water and settles heavily. A choice is a row of
//! buds that pass the light between them. On the profile branch your own figure floats
//! larger, ringed by four rings of dust, one for each status.
//!
//! There is no close button: clicking anywhere in the dark pulls the branches back into
//! the stalk, the stalk sinks into the grass, and its dots fall like rain.

use super::overlays::SettingsUi;
use super::App;
use crate::anim::{self, Spring};
use crate::font::Font;
use crate::model::*;
use crate::platform::{CursorIcon, Host, Key};
use crate::text::{self, Style};
use crate::textedit::TextEdit;
use crate::ui::{self, Rect, TextFx};

const PI: f32 = std::f32::consts::PI;
const TAU: f32 = std::f32::consts::TAU;
/// How long the glowing dot takes to fall from the top of the screen to the grass.
const DROP: f32 = 0.55;
const CATS: [&str; 10] = ["profile", "appearance", "accessibility", "notifications", "audio", "devices", "privacy", "advanced", "keys", "about"];

/// The garden's shape this frame.
#[derive(Clone, Copy)]
struct G {
    /// The stalk: its x, where it meets the grass, and its full height's top.
    sx: f32,
    foot: f32,
    top: f32,
    /// How far the branches reach to the left of the stalk.
    reach: f32,
    /// Seconds since it began to close (0 while open): then every dot falls.
    fall: f32,
    still: bool,
}

/// A row: where its branch is and how far it has grown (0..1, a little over while it
/// stretches).
#[derive(Clone, Copy)]
struct Row {
    y: f32,
    grow: f32,
}

impl Row {
    /// How visible things on the branch are, by how far it has reached them (0 at the
    /// stalk, 1 at the far end).
    fn at(&self, along: f32) -> f32 {
        anim::smoothstep(along - 0.05, along + 0.12, self.grow)
    }
}

impl App {
    /// A dot of the garden: when it closes, it falls (each a moment apart) and fades
    /// only at the very end.
    fn gd(&mut self, g: &G, x: f32, y: f32, r: f32, col: ui::Color, seed: u64) {
        let (mut yy, mut a) = (y, col[3]);
        if g.fall > 0.0 {
            let h = anim::hash01(seed);
            let tau = (g.fall - h * 0.2).max(0.0);
            yy += 0.5 * 1500.0 * tau * tau;
            a *= 1.0 - anim::smoothstep(0.34, 0.62, g.fall);
        }
        if a > 0.004 {
            self.ui.circle(x, yy, r, ui::with_alpha(col, a));
        }
    }

    /// Text fades as the garden closes (only the dots fall).
    fn gtext_a(&self, g: &G) -> f32 {
        1.0 - anim::smoothstep(0.0, 0.18, g.fall)
    }

    pub(super) fn settings_ui(&mut self, mut s: SettingsUi, host: &mut dyn Host) -> Option<SettingsUi> {
        let pal = self.ui.pal;
        let ts = self.ts();
        let (w, h) = self.logical();
        let t = self.time;
        let still = self.motion() <= 0.0 || self.store.settings.reduced_motion;
        let age = t - s.born;
        let fall = match s.closing {
            Some(c) => {
                let f = t - c;
                if f > 0.66 || still {
                    return None;
                }
                f
            }
            None => 0.0,
        };
        // the dark gathers in the middle and to the left, where the branches grow; the
        // world stays at the edges (the tree dims behind it)
        let fade = (if still { 1.0 } else { anim::smoothstep(0.0, 0.22, age) }) * (1.0 - anim::smoothstep(0.2, 0.6, fall));
        let sx = (w - 300.0).max(w * 0.62);
        let reach = (sx - 70.0).min(540.0);
        let deep = if matches!(self.view, super::View::Home | super::View::Branch(_)) { 0.86 } else { 0.94 };
        for (cx, cy, rad, a) in
            [(sx - reach * 0.45, h * 0.5, w.max(h) * 0.8, deep), (sx - reach * 0.45, h * 0.32, reach * 1.05, 0.92), (sx - reach * 0.45, h * 0.55, reach * 0.95, 0.85), (sx, h * 0.5, h * 0.6, 0.5)]
        {
            self.ui.glow(cx, cy, rad, ui::with_alpha(pal.bg, a * fade));
        }
        let g = G { sx, foot: h - 18.0, top: 70.0, reach, fall, still };
        let full = Rect::new(0.0, 0.0, w, h);
        // the garden itself takes clicks (the stalk with its buds, and the branches as far
        // down as they reach); the dark around and below them closes it
        let stalk_r = Rect::new(sx - 24.0, g.top - 20.0, 254.0, g.foot - g.top + 20.0);
        let rows_r = Rect::new(sx - reach - 20.0, g.top - 14.0, reach - 4.0, (s.extent - g.top + 14.0).max(0.0));
        let dark = self.ui.interact(ui::id("garden-dark"), full, CursorIcon::Arrow);
        self.ui.block(stalk_r);
        self.ui.block(rows_r);
        let open = s.closing.is_none();
        if dark.clicked && open && !self.ui.hovering(stalk_r) && !self.ui.hovering(rows_r) {
            s.closing = Some(t);
        }
        // a bind listening for its keys takes them first (it writes the store itself)
        self.listen_for_bind(&mut s);
        if open && s.capture.is_none() && self.ui.input.take_key(Key::Escape) && s.editing.is_none() {
            s.closing = Some(t);
        }

        // ---- the line drops: a glowing dot falls from the top of the screen, faster and
        // faster, drawing the stalk behind it as a trail of dots (it sinks back into the
        // grass when the garden closes)
        let drop_k = if still { 1.0 } else { (age / DROP).min(1.0).powi(2) };
        let head_y = g.foot * drop_k;
        // when the falling dot passed a height (the stalk and its buds start there)
        let passed = |y: f32| -> f32 {
            if still {
                -1.0
            } else {
                age - DROP * (y.max(0.0) / g.foot).sqrt()
            }
        };
        let sprout = drop_k;
        let sink = anim::ease_in_out(((fall - 0.12) / 0.3).clamp(0.0, 1.0));
        let top_now = g.top + (g.foot - g.top) * sink;
        let twist_age = t - s.twist;
        let stalk_x = |y: f32| -> f32 {
            let sway = if still { 0.0 } else { (y * 0.012 + t * 0.7).sin() * 1.4 };
            let twist = if still || twist_age > 1.2 { 0.0 } else { 7.0 * (-4.0 * twist_age).exp() * (12.0 * twist_age - (g.foot - y) * 0.03).sin() };
            sx + sway + twist
        };
        let mut k = 0u64;
        let mut y = top_now;
        let bottom_now = head_y.min(g.foot);
        while y < bottom_now {
            let x = stalk_x(y);
            let up = (g.foot - y) / (g.foot - g.top);
            // just laid down: the dots are still scattered a little and bright, settling
            // into the line behind the falling dot
            let p = passed(y);
            let settle = if p < 0.0 || p > 0.3 { 1.0 } else { anim::ease_out_cubic(p / 0.3) };
            let trail = if p < 0.0 || p > 0.4 { 0.0 } else { 1.0 - p / 0.4 };
            for o in [-1.0f32, 0.0, 1.0] {
                k += 1;
                let a = if o == 0.0 { 0.85 } else { 0.42 };
                let spread = (anim::hash01(k ^ 0x51) - 0.5) * 7.0 * (1.0 - settle);
                let col = ui::mix(ui::mix(pal.particle, pal.ink, 0.3 * (1.0 - up)), pal.ink, trail);
                self.gd(&g, x + o * 1.1 + spread, y, 0.62, ui::with_alpha(col, (a + 0.3 * trail).min(1.0)), k);
            }
            y += 2.2;
        }
        // its glow
        let mut gy = top_now + 20.0;
        while gy < bottom_now {
            self.ui.glow(stalk_x(gy), gy, 14.0, ui::with_alpha(pal.ink, 0.03 * fade));
            gy += 26.0;
        }
        // the falling dot itself, glowing, with a short smear of light above it
        if drop_k < 1.0 && fall <= 0.0 {
            let x = stalk_x(head_y);
            let speed = 2.0 * g.foot * (age / DROP).min(1.0) / DROP;
            for j in 0..5 {
                let up = j as f32 * speed * 0.008;
                self.ui.glow(x, head_y - up, 16.0 - j as f32 * 2.0, ui::with_alpha(pal.ink, 0.16 * (1.0 - j as f32 / 5.0)));
            }
            self.ui.circle(x, head_y, 2.1, ui::with_alpha(pal.ink, 1.0));
            self.ui.wants_frame = true;
        } else if !s.landed && fall <= 0.0 {
            // it lands in the grass: a small splash of dust
            s.landed = true;
            if !still {
                for j in 0..14 {
                    let a = PI + (j as f32 + 0.5) / 14.0 * PI;
                    self.fx.push(super::Fx { x: sx, y: g.foot - 2.0, vx: a.cos() * 70.0, vy: a.sin() * 90.0, life: 0.0, max: 0.5, size: 0.6, bright: 0.8, kind: super::FxKind::Burst });
                }
            }
        }
        // the line's top: a small bright knot it hangs from
        if fall < 0.3 && head_y > g.top {
            self.gd(&g, stalk_x(top_now), top_now - 2.0, 1.3, ui::with_alpha(pal.ink, 0.9), 7);
        }

        // ---- the categories: buds along the right of the stalk
        let mut chosen_cat = None;
        for (i, c) in CATS.iter().enumerate() {
            let by = g.top + 26.0 + i as f32 * 34.0 * ts;
            if by < top_now + 4.0 || by > head_y {
                continue;
            }
            // it sprouts off the line as the falling dot passes, popping into place
            let pop = if still { 1.0 } else { anim::spring_step(passed(by) - 0.03, 15.0, 0.42) };
            if pop <= 0.01 {
                continue;
            }
            let x0 = stalk_x(by);
            let id = ui::id(&format!("garden-bud{c}"));
            let r = Rect::new(x0 + 2.0, by - 15.0, 160.0, 26.0);
            let resp = if open { self.ui.interact(id, r, CursorIcon::Hand) } else { ui::Resp::default() };
            let sel = s.cat == i;
            let bloom = {
                let dt = self.ui.dt;
                let a = self.ui.anim(id ^ 0xb100);
                (a.hover.omega, a.hover.zeta) = anim::PLAYFUL;
                a.hover.set(if sel { 1.0 } else { resp.hover_t });
                a.hover.update(dt);
                if still {
                    a.hover.snap(a.hover.target);
                }
                a.hover.pos
            };
            // a short twig up and out, the bud at its end
            let (bx, by2) = (x0 + 12.0 * pop, by - 4.0 * pop);
            for j in 0..5 {
                let u = j as f32 / 4.0 * pop;
                self.gd(&g, x0 + 9.0 * u, by - 3.0 * u * u, 0.5, ui::with_alpha(pal.particle, 0.55), 1000 + i as u64 * 31 + j);
            }
            let rb = (3.0 + 2.8 * bloom) * pop;
            let n = 18 + (10.0 * bloom.max(0.0)) as usize;
            for j in 0..n {
                let a = j as f32 * 2.399;
                let d = ((j as f32 + 0.5) / n as f32).sqrt() * rb;
                let lit = if sel { 1.0 } else { 0.25 + 0.6 * bloom.clamp(0.0, 1.0) };
                self.gd(&g, bx + a.cos() * d, by2 + a.sin() * d, 0.55, ui::with_alpha(ui::mix(pal.particle, pal.ink, lit), 0.6 + 0.4 * lit), 2000 + i as u64 * 53 + j as u64);
            }
            // its name floats up beside it (faint until the bud blooms)
            let na = (0.38 + 0.62 * bloom.clamp(0.0, 1.0)) * self.gtext_a(&g) * anim::smoothstep(0.1, 0.5, sprout) * pop.clamp(0.0, 1.0);
            let st = Style::new(Font::Regular, 12.5 * ts, ui::with_alpha(ui::mix(pal.soft, pal.ink, bloom.clamp(0.0, 1.0)), na));
            self.ui.label(c, bx + rb + 8.0 + (1.0 - bloom.clamp(0.0, 1.0)) * -2.0, by2 - 8.5 * ts - 2.0 * bloom.clamp(0.0, 1.0), st, TextFx::None);
            if resp.clicked && !sel {
                chosen_cat = Some(i);
            }
        }
        if let Some(i) = chosen_cat {
            s.cat = i;
            s.cat_born = t;
            s.twist = t;
            s.editing = None;
            s.confirm_reset = false;
        }

        // ---- the branches
        let cat_age = t - s.cat_born;
        let first = (s.cat_born - s.born).abs() < 0.01;
        let start = if first { DROP * 0.55 } else { 0.0 };
        let ta = self.gtext_a(&g);
        let title_y = g.top + 6.0;
        let title_a = ta * anim::smoothstep(start + 0.05, start + 0.3, cat_age);
        self.ui.label(CATS[s.cat], sx - reach, title_y, Style::new(Font::Light, 26.0 * ts, ui::with_alpha(pal.ink, title_a)), TextFx::Appear { t: cat_age - start, stagger: 0.025, rise: 7.0 });
        let mut rows = 0usize;
        let row_h = 44.0 * ts;
        let y0 = g.top + 64.0 * ts;
        let retract = anim::ease_in_out((fall / 0.2).clamp(0.0, 1.0));
        let row = |i: usize| -> Row {
            // the first time, each branch grows once the falling dot has passed it
            let tg = if first { passed(y0 + i as f32 * row_h) - 0.06 } else { cat_age - start - 0.04 - i as f32 * 0.035 };
            let grow = if still { 1.0 } else { anim::spring_step(tg, 12.0, 0.5) };
            Row { y: y0 + i as f32 * row_h, grow: (grow * (1.0 - retract)).max(0.0) }
        };
        macro_rules! next {
            () => {{
                let r = row(rows);
                rows += 1;
                self.branch(&g, r, rows as u64);
                r
            }};
        }
        let x1 = sx - 26.0;
        let lx = sx - reach + 6.0;
        let mut st = self.store.settings.clone();
        let mut changed = false;
        let mut bottom = 0.0f32;
        match s.cat {
            0 => {
                let me = self.store.me().clone();
                for (fi, (label, value)) in [("display name", me.name.clone()), ("status", me.status.clone()), ("pronouns", me.pronouns.clone()), ("about you", me.bio.clone())].into_iter().enumerate()
                {
                    let r = next!();
                    self.g_label(&g, label, lx, r);
                    if let Some(v) = self.g_text(&g, &mut s, fi as u8, &value, x1, r, host) {
                        if let Some(u) = self.store.user_mut(self.store.me) {
                            match fi {
                                0 => u.name = if v.trim().is_empty() { u.username.clone() } else { v },
                                1 => u.status = v,
                                2 => u.pronouns = v,
                                _ => u.bio = v,
                            }
                        }
                        self.store.touch();
                    }
                }
                let r = next!();
                self.g_label(&g, "picture", lx, r);
                let has_pic = !me.avatar.is_empty();
                let mut chosen = None;
                let mut pic_changed = false;
                let pick_label = if has_pic { "change" } else { "choose an image" };
                let mut bx = x1;
                if has_pic {
                    let rw = self.button_w("remove");
                    bx -= rw;
                    if self.g_button(&g, "set-pic-rm", "remove", bx, r) {
                        if let Some(u) = self.store.user_mut(self.store.me) {
                            u.avatar.clear();
                        }
                        pic_changed = true;
                    }
                    bx -= 16.0;
                }
                bx -= self.button_w(pick_label);
                if self.g_button(&g, "set-pic-pick", pick_label, bx, r) {
                    chosen = host.pick_files().into_iter().next();
                }
                if chosen.is_none() {
                    // an image dropped on the profile page becomes the picture
                    chosen = std::mem::take(&mut self.ui.input.dropped).into_iter().next();
                }
                if let Some(p) = chosen {
                    if let Some(img) = host.load_image(&p).filter(|i| i.w > 0 && i.h > 0) {
                        let thumb = crate::image::avatar_thumb(&img, AVATAR_SIDE);
                        if let Some(u) = self.store.user_mut(self.store.me) {
                            u.avatar = thumb;
                        }
                        pic_changed = true;
                    }
                }
                let me_id = self.store.me;
                if pic_changed {
                    self.pic_dots.retain(|k, _| k.0 != me_id);
                    self.store.touch();
                }
                self.avatar(me_id, bx - 22.0, r.y + 9.0, 10.0, r.at(0.4) * ta, true);
                // your own figure, larger, ringed by the four statuses
                let ry = r.y + 40.0 * ts;
                bottom = self.status_rings(&g, lx, ry, (sx - lx - 40.0).max(200.0), cat_age - start);
            }
            1 => {
                let r = next!();
                self.g_label(&g, "animation", lx, r);
                changed |= self.g_slider(&g, &mut s, "motion", &mut st.motion, 0.0, 1.5, x1, r);
                let r = next!();
                self.g_label(&g, "tree detail", lx, r);
                changed |= self.g_slider(&g, &mut s, "density", &mut st.particle_density, 0.4, 1.6, x1, r);
                let r = next!();
                self.g_label(&g, "grass", lx, r);
                changed |= self.g_slider(&g, &mut s, "grass", &mut st.grass_density, 0.2, 1.6, x1, r);
                let r = next!();
                self.g_label(&g, "text size", lx, r);
                changed |= self.g_slider(&g, &mut s, "text", &mut st.text_scale, 0.85, 1.35, x1, r);
                let r = next!();
                self.g_label(&g, "background texture", lx, r);
                changed |= self.g_toggle(&g, "texture", &mut st.texture, x1, r);
                let r = next!();
                self.g_label(&g, "stars", lx, r);
                changed |= self.g_toggle(&g, "stars", &mut st.stars, x1, r);
                let r = next!();
                self.g_label(&g, "frame", lx, r);
                changed |= self.g_toggle(&g, "frame", &mut st.frame, x1, r);
                let r = next!();
                self.g_label(&g, "image previews", lx, r);
                if let Some(c) = self.g_choice(&g, "previews", &["auto", "ordered", "stippled"], st.image_previews as usize, x1, r) {
                    st.image_previews = c as u8;
                    self.images.previews.clear();
                    changed = true;
                }
                let r = next!();
                self.g_label(&g, "your figure is made of", lx, r);
                if let Some(c) = self.g_choice(&g, "fig-texture", &["dust", "shards", "nebula"], st.familiar_texture.min(2) as usize, x1, r) {
                    st.familiar_texture = c as u8;
                    changed = true;
                }
                let r = next!();
                self.g_label(&g, "the star over your head", lx, r);
                if let Some(c) = self.g_choice(&g, "fig-star", &["star", "moon", "crystal", "flower"], st.star_shape.min(3) as usize, x1, r) {
                    st.star_shape = c as u8;
                    changed = true;
                }
            }
            2 => {
                let r = next!();
                self.g_label(&g, "reduce motion", lx, r);
                changed |= self.g_toggle(&g, "reduced", &mut st.reduced_motion, x1, r);
                let r = next!();
                self.g_label(&g, "contrast", lx, r);
                changed |= self.g_slider(&g, &mut s, "contrast", &mut st.contrast, -1.0, 1.0, x1, r);
                let r = next!();
                self.g_label(&g, "text size", lx, r);
                changed |= self.g_slider(&g, &mut s, "text2", &mut st.text_scale, 0.85, 1.35, x1, r);
                let r = next!();
                self.g_label(&g, "calm landscape", lx, r);
                let mut calm = st.grass_density < 0.5;
                if self.g_toggle(&g, "calm", &mut calm, x1, r) {
                    st.grass_density = if calm { 0.35 } else { 1.0 };
                    changed = true;
                }
            }
            3 => {
                let r = next!();
                self.g_label(&g, "notify me about", lx, r);
                if let Some(c) = self.g_choice(&g, "notify", &["everything", "mentions", "nothing"], st.notify as usize, x1, r) {
                    st.notify = [Notify::All, Notify::Mentions, Notify::Nothing][c];
                    changed = true;
                }
                let r = next!();
                self.g_label(&g, "lively demo members", lx, r);
                changed |= self.g_toggle(&g, "demo", &mut st.demo_activity, x1, r);
            }
            4 => {
                // the microphone is open only while this page shows
                self.mic_meter = true;
                let lvl = if self.mic_host_on && self.voice.mic_ok { host.mic_level() } else { 0.0 };
                let r = next!();
                self.g_label(&g, "input level", lx, r);
                let mw = 200.0;
                let mx0 = x1 - mw;
                let lv = (lvl / 0.12).clamp(0.0, 1.0).powf(0.6);
                let a = r.at(0.3) * ta;
                for i in 0..40 {
                    let u = i as f32 / 39.0;
                    let on = u <= lv;
                    let col = if on { pal.ink } else { pal.faint };
                    self.gd(&g, mx0 + u * mw, r.y + 12.0 - if on { 2.0 } else { 0.0 }, if on { 1.5 } else { 0.9 }, ui::with_alpha(col, a), 3000 + i);
                }
                let gate = mx0 + st.mic_threshold * mw;
                for j in 0..5 {
                    self.gd(&g, gate, r.y + 4.0 + j as f32 * 3.5, 0.6, ui::with_alpha(pal.soft, a), 3100 + j);
                }
                if !host.mic_available() {
                    let nst = Style::new(Font::Regular, 12.0 * ts, ui::with_alpha(pal.dim, a));
                    let nw = self.ui.measure("no microphone", nst);
                    self.ui.label("no microphone", mx0 - 14.0 - nw, r.y + 3.0, nst, TextFx::None);
                }
                let r = next!();
                self.g_label(&g, "sensitivity", lx, r);
                changed |= self.g_slider(&g, &mut s, "gate", &mut st.mic_threshold, 0.0, 1.0, x1, r);
                let r = next!();
                self.g_label(&g, "push to talk (ctrl + space)", lx, r);
                changed |= self.g_toggle(&g, "ptt", &mut st.push_to_talk, x1, r);
                let r = next!();
                self.g_label(&g, "noise suppression", lx, r);
                changed |= self.g_toggle(&g, "noise", &mut st.noise_suppression, x1, r);
                let r = next!();
                self.g_label(&g, "echo cancellation", lx, r);
                changed |= self.g_toggle(&g, "echo", &mut st.echo_cancellation, x1, r);
                self.ui.wants_frame = true;
            }
            5 => {
                let (b, ch) = self.g_devices(&g, &mut s, &mut st, lx, x1, &row, &mut rows, host);
                bottom = b;
                changed |= ch;
            }
            6 => {
                let r = next!();
                self.g_label(&g, "direct messages from", lx, r);
                if let Some(c) = self.g_choice(&g, "dm", &["everyone", "friends", "nobody"], st.dm_from as usize, x1, r) {
                    st.dm_from = [Privacy::Everyone, Privacy::Friends, Privacy::Nobody][c];
                    changed = true;
                }
                let r = next!();
                self.g_label(&g, "friend requests", lx, r);
                changed |= self.g_toggle(&g, "freq", &mut st.friend_requests, x1, r);
                let r = next!();
                self.g_label(&g, "show when i'm online", lx, r);
                changed |= self.g_toggle(&g, "presence", &mut st.show_presence, x1, r);
                let r = next!();
                self.g_label(&g, "show what i'm playing or listening to", lx, r);
                changed |= self.g_toggle(&g, "activity", &mut st.show_activity, x1, r);
                let r = next!();
                self.g_label(&g, "show gifs from tenor and giphy links (fetched from those sites)", lx, r);
                changed |= self.g_toggle(&g, "giflinks", &mut st.gif_links, x1, r);
                let r = next!();
                self.g_label(&g, "giphy key for searching gifs (what you search goes to giphy)", lx, r);
                if let Some(v) = self.g_text(&g, &mut s, 40, &st.giphy_key, x1, r, host) {
                    st.giphy_key = v.chars().filter(|c| c.is_ascii_alphanumeric()).take(64).collect();
                    changed = true;
                }
                let blocked: Vec<(Id, String)> = self.store.users.iter().filter(|u| u.blocked).map(|u| (u.id, u.name.clone())).collect();
                for (u, name) in blocked {
                    let r = next!();
                    self.g_label(&g, &format!("blocked: {name}"), lx, r);
                    let bw = self.button_w("unblock");
                    if self.g_button(&g, &format!("unblock{u}"), "unblock", x1 - bw, r) {
                        if let Some(x) = self.store.user_mut(u) {
                            x.blocked = false;
                        }
                        self.store.touch();
                    }
                }
            }
            7 => {
                let r = next!();
                self.g_label(&g, "low power", lx, r);
                changed |= self.g_toggle(&g, "lowpower", &mut st.low_power, x1, r);
                let r = next!();
                self.g_label(&g, "hold still while a game fills the screen", lx, r);
                changed |= self.g_toggle(&g, "autostill", &mut st.auto_still, x1, r);
                let r = next!();
                self.g_label(&g, "hold still whenever yui is in the background", lx, r);
                changed |= self.g_toggle(&g, "bgstill", &mut st.focus_mode, x1, r);
                let r = next!();
                self.g_label(&g, "still lines when frames are slow", lx, r);
                changed |= self.g_toggle(&g, "autovector", &mut st.auto_vector, x1, r);
                let r = next!();
                self.g_label(&g, "still lines (dormant vector mode)", lx, r);
                changed |= self.g_toggle(&g, "vector", &mut st.vector_mode, x1, r);
                let r = next!();
                self.g_label(&g, "show frame rate", lx, r);
                changed |= self.g_toggle(&g, "fps", &mut st.show_fps, x1, r);
                let r = next!();
                self.g_label(&g, "renderer", lx, r);
                let ist = Style::new(Font::Regular, 11.5 * ts, ui::with_alpha(pal.dim, r.at(0.4) * ta));
                let mut info = self.r.info.clone();
                while self.ui.measure(&info, ist) > 260.0 && info.chars().count() > 4 {
                    info.pop();
                }
                let iw = self.ui.measure(&info, ist);
                self.ui.label(&info, x1 - iw, r.y + 2.0, ist, TextFx::None);
                let r = next!();
                self.g_label(&g, "data folder", lx, r);
                let bw = self.button_w("open");
                if self.g_button(&g, "open-data", "open", x1 - bw, r) {
                    host.open_path(&crate::persist::data_dir());
                }
                let r = next!();
                self.g_label(&g, "start over with fresh demo data", lx, r);
                let label = if s.confirm_reset { "really reset" } else { "reset" };
                let bw = self.button_w(label);
                if self.g_button(&g, "reset-demo", label, x1 - bw, r) {
                    if s.confirm_reset {
                        self.start_over();
                        return None;
                    }
                    s.confirm_reset = true;
                }
            }
            8 => {
                let r = next!();
                self.g_label(&g, "shortcuts anywhere in windows", lx, r);
                if self.g_orb(&g, "globalkeys", &mut st.global_keys, x1, r) {
                    changed = true;
                }
                let r = next!();
                if let Some(c) = self.g_choice(&g, "keygroup", &crate::binds::GROUPS, s.key_group, x1, r) {
                    s.key_group = c;
                    s.capture = None;
                }
                let group_row = r;
                let r = next!();
                if let Some(c) = self.g_choice(&g, "keywhere", &["in yui", "anywhere"], s.key_where as usize, x1, r) {
                    s.key_where = c == 1;
                    s.capture = None;
                }
                let group = s.key_group;
                let anywhere = s.key_where;
                let mut names: Vec<(crate::binds::Action, f32, f32)> = Vec::new();
                let mut clash_hover = None;
                for info in crate::binds::ACTIONS.iter().filter(|i| i.group == group) {
                    let r = next!();
                    let (name_end, hov) = self.g_bind_row(&g, &mut s, &st, info.action, anywhere, lx, x1, r);
                    names.push((info.action, name_end, r.y));
                    if hov.is_some() {
                        clash_hover = hov;
                    }
                }
                // a clash, hovered: a glowing thread shoots across to the other action
                // that holds the same keys (or up to its group, when it is elsewhere)
                if let Some((owner, (cx, cy))) = clash_hover {
                    let target = match names.iter().find(|n| n.0 == owner) {
                        Some(&(_, ne, y)) => Some((ne + 4.0, y + 2.0, String::new())),
                        None => {
                            let og = crate::binds::info_of(owner).group;
                            let (bx, by) = self.choice_spot(&crate::binds::GROUPS, og, x1, group_row);
                            Some((bx, by + 12.0, crate::binds::info_of(owner).name.to_string()))
                        }
                    };
                    if let Some((tx, ty, label)) = target {
                        let n = (((tx - cx).hypot(ty - cy)) / 3.0) as usize;
                        for j in 0..=n {
                            let u = j as f32 / n.max(1) as f32;
                            let bow = (u * std::f32::consts::PI).sin() * 18.0;
                            let x = cx + (tx - cx) * u;
                            let y = cy + (ty - cy) * u - bow;
                            self.ui.circle(x, y, 0.6, ui::with_alpha(pal.ink, 0.75 * (0.5 + 0.5 * (t * 6.0 - u * 9.0).sin().abs())));
                        }
                        if !label.is_empty() {
                            let st2 = Style::new(Font::Regular, 12.5 * ts, ui::with_alpha(pal.ink, 0.9));
                            self.ui.label(&label, tx + 6.0, ty + 6.0, st2, TextFx::None);
                        }
                        self.ui.wants_frame = true;
                    }
                }
            }
            _ => {
                let version = format!("yui {}", env!("CARGO_PKG_VERSION"));
                let lines = [
                    (version.as_str(), pal.ink),
                    ("\u{a9} 2026 saekq, free and open source under the mit license", pal.soft),
                    ("running locally on this computer, no server connected", pal.soft),
                    ("communities, people and messages here are a demo world", pal.soft),
                    ("type: Supreme by Indian Type Foundry (itf free font license)", pal.dim),
                    ("built in rust with its own renderer, no dependencies", pal.dim),
                ];
                for (line, c) in lines {
                    let r = next!();
                    let a = r.at(0.9) * ta;
                    self.ui.label(line, lx, r.y + 2.0, Style::new(Font::Regular, 13.0 * ts, ui::with_alpha(c, a)), TextFx::None);
                }
            }
        }
        if (s.cat != 5 || s.closing.is_some()) && (s.dev_open.is_some() || s.dev_trying.is_some()) {
            self.end_trial(&mut s, &st, host);
            s.dev_open = None;
        }
        s.extent = bottom.max(y0 + rows as f32 * row_h) + 6.0;
        if changed {
            let regrow = (st.particle_density - self.store.settings.particle_density).abs() > 0.001;
            self.store.settings = st;
            self.store.touch();
            if regrow {
                self.tree_key = 0;
            }
        }
        s.pluck.retain(|p| t - p.1 < 1.4);
        self.ui.wants_frame = true;
        Some(s)
    }

    /// Devices: four tracks. Display draws the screens as stippled rectangles, the one
    /// holding Yui outlined in bright dots (click another and the window dissolves and
    /// gathers again over there). Screenshare sprouts two nodes on its line under the
    /// pointer, monitor and window. Input and output end in the name of the device in
    /// use; clicking it melts the letters into dust and drips the other devices down as
    /// droplets that land in a column. Hovering a microphone tries it for real (a line
    /// of dots bouncing with your voice); hovering a speaker pulses a small speaker.
    /// Choosing snaps the column back into one name, with a soft white shockwave.
    #[allow(clippy::too_many_arguments)]
    fn g_devices(&mut self, g: &G, s: &mut SettingsUi, st: &mut Settings, lx: f32, x1: f32, row: &dyn Fn(usize) -> Row, rows: &mut usize, host: &mut dyn Host) -> (f32, bool) {
        let pal = self.ui.pal;
        let ts = self.ts();
        let t = self.time;
        let dt = self.ui.dt;
        let ta = self.gtext_a(g);
        let still = g.still;
        let mut changed = false;
        let mut bottom = 0.0f32;
        let take = |rows: &mut usize| -> Row {
            let r = row(*rows);
            *rows += 1;
            r
        };

        // ---- display: the screens, as they sit on the desk
        if t - s.mon_at > 0.5 {
            s.monitors = host.monitors();
            s.mon_at = t;
        }
        let r = take(rows);
        self.branch(g, r, *rows as u64);
        self.g_label(g, "display", lx, r);
        let _ = take(rows);
        let a = r.at(0.4) * ta;
        let mons = if s.monitors.is_empty() { vec![crate::platform::Monitor { x: 0, y: 0, w: 1920, h: 1080, primary: true, current: true }] } else { s.monitors.clone() };
        let (bx0, by0) = (mons.iter().map(|m| m.x).min().unwrap_or(0), mons.iter().map(|m| m.y).min().unwrap_or(0));
        let (bx1, by1) = (mons.iter().map(|m| m.x + m.w).max().unwrap_or(1), mons.iter().map(|m| m.y + m.h).max().unwrap_or(1));
        let (aw, ah) = (250.0, 56.0 * ts);
        let k = (aw / (bx1 - bx0).max(1) as f32).min(ah / (by1 - by0).max(1) as f32);
        let ox = x1 - (bx1 - bx0) as f32 * k;
        let oy = r.y + 18.0;
        let migrating = self.migrate.is_some();
        let mut cur_rect = None;
        for (i, m) in mons.iter().enumerate() {
            let rr = Rect::new(ox + (m.x - bx0) as f32 * k + 3.0, oy + (m.y - by0) as f32 * k + 3.0, m.w as f32 * k - 6.0, m.h as f32 * k - 6.0);
            let can = !m.current && s.monitors.len() > 1 && !migrating && s.closing.is_none();
            let resp = if can { self.ui.interact(ui::id2(ui::id("dev-mon"), i as u64), rr, CursorIcon::Hand) } else { ui::Resp::default() };
            let col = ui::mix(pal.particle, pal.ink, 0.35 * resp.hover_t);
            self.stipple_rect(g, rr, 3.4 - resp.hover_t, ui::with_alpha(col, a * (0.5 + 0.35 * resp.hover_t)), 7000 + i as u64 * 97);
            // a sparse grain inside, like a dim screen
            let n = ((rr.w * rr.h) / 70.0) as u64;
            for j in 0..n.min(400) {
                let (hx, hy) = (anim::hash01(j * 31 + i as u64 * 7 + 1), anim::hash01(j * 17 + i as u64 * 13 + 2));
                self.gd(g, rr.x + hx * rr.w, rr.y + hy * rr.h, 0.45, ui::with_alpha(pal.particle, a * 0.16), 7300 + j);
            }
            if m.current {
                cur_rect = Some(rr);
            }
            if resp.clicked {
                self.migrate = Some((i, t));
                self.migrate_moved = false;
                s.dev_flash = Some((rr.cx(), rr.cy(), t));
            }
        }
        // the bright outline moves to the screen the window is on
        if let Some(cr) = cur_rect {
            let target = [cr.x, cr.y, cr.w, cr.h];
            let springs = s.mon_k.get_or_insert_with(|| target.map(|v| Spring::new(v, (10.0, 0.74))));
            for (sp, v) in springs.iter_mut().zip(target) {
                sp.set(v);
                if still {
                    sp.snap(v);
                } else {
                    sp.update(dt);
                }
            }
            let o = Rect::new(springs[0].pos, springs[1].pos, springs[2].pos, springs[3].pos);
            self.stipple_rect(g, o, 1.4, ui::with_alpha(pal.ink, a), 7900);
        }
        bottom = bottom.max(oy + ah + 10.0);

        // ---- screenshare: monitor or window, two nodes on the line
        let r = take(rows);
        self.branch(g, r, *rows as u64);
        self.g_label(g, "screenshare", lx, r);
        let a = r.at(0.5) * ta;
        let hovering = self.ui.hovering(Rect::new(lx, r.y - 8.0, x1 - lx + 12.0, 32.0));
        let sprout = {
            let an = self.ui.anim(ui::id("dev-share-sprout"));
            (an.hover.omega, an.hover.zeta) = anim::PLAYFUL;
            an.hover.set(if hovering { 1.0 } else { 0.0 });
            an.hover.update(dt);
            if still {
                an.hover.snap(an.hover.target);
            }
            an.hover.pos
        };
        let nst = Style::new(Font::Regular, 13.0 * ts, pal.ink);
        let (sel_name, other_name, other_window) = if st.share_window { ("window", "monitor", false) } else { ("monitor", "window", true) };
        let sw = self.ui.measure(sel_name, nst);
        let ow = self.ui.measure(other_name, nst);
        let spots = [(x1 - sw, sw, sel_name, true, !other_window), (x1 - sw - 30.0 - ow, ow, other_name, false, other_window)];
        for (x, w, name, sel, is_window) in spots {
            let show = if sel { 1.0 } else { sprout.clamp(0.0, 1.15) };
            if show <= 0.01 {
                continue;
            }
            let id = ui::id2(ui::id("dev-share"), is_window as u64);
            let resp = if !sel && show > 0.6 && s.closing.is_none() { self.ui.interact(id, Rect::new(x - 16.0, r.y - 6.0, w + 20.0, 26.0), CursorIcon::Hand) } else { ui::Resp::default() };
            // a short stem up from the line, a glowing node on it
            let (dx, dy) = (x - 9.0, r.y + 4.0);
            for j in 0..4 {
                let u = j as f32 / 3.0 * show.min(1.0);
                self.gd(g, dx, r.y + 12.0 - 8.0 * u, 0.5, ui::with_alpha(pal.particle, a * 0.7), 7600 + j + is_window as u64 * 10);
            }
            let lit = if sel { 1.0 } else { 0.35 + 0.65 * resp.hover_t };
            self.ui.glow(dx, dy, 7.0 * show, ui::with_alpha(pal.ink, a * 0.12 * lit));
            self.gd(g, dx, dy, (1.1 + 0.9 * lit) * show, ui::with_alpha(ui::mix(pal.particle, pal.ink, lit), a), 7650 + is_window as u64);
            let col = ui::with_alpha(ui::mix(pal.soft, pal.ink, lit), a * show.min(1.0));
            self.ui.label(name, x + (1.0 - show.min(1.0)) * 8.0, r.y - 1.0, Style::new(Font::Regular, 13.0 * ts, col), TextFx::None);
            if resp.clicked {
                st.share_window = is_window;
                changed = true;
                s.dev_flash = Some((x + w * 0.5, r.y + 4.0, t));
            }
        }

        // ---- input and output: the name of the device in use, at the end of the line
        let mut anchors = [(0.0f32, 0.0f32); 2];
        for input in [true, false] {
            let r = take(rows);
            self.branch(g, r, *rows as u64);
            self.g_label(g, if input { "input" } else { "output" }, lx, r);
            let a = r.at(0.5) * ta;
            let cur = if input { st.input_device.clone() } else { st.output_device.clone() };
            let name = if cur.is_empty() { "system default".to_string() } else { cur };
            let nst = Style::new(Font::Regular, 13.0 * ts, ui::with_alpha(pal.ink, a));
            let nw = self.ui.measure(&name, nst);
            let (nx, ny) = (x1 - nw, r.y - 1.0);
            anchors[input as usize] = (x1, r.y + 12.0);
            let this_open = s.dev_open.filter(|o| o.0 == input);
            // the output's name steps back while the inputs hang over it
            let under = !input && s.dev_open.map_or(false, |o| o.0);
            let dim = if under { 0.12 } else { 1.0 };
            let id = ui::id(if input { "dev-in" } else { "dev-out" });
            let resp = if !under && s.closing.is_none() { self.ui.interact(id, Rect::new(nx - 8.0, r.y - 6.0, nw + 16.0, 26.0), CursorIcon::Hand) } else { ui::Resp::default() };
            let l = text::layout_plain(&mut self.ui.fonts, &name, nst, f32::INFINITY, 18.0 * ts);
            let snap = s.dev_snap.filter(|d| d.0 == input && t - d.1 < 0.7);
            if let Some((_, since)) = this_open {
                // the letters melt into dust and drift down after the droplets
                let k = if still { 1.0 } else { ((t - since) / 0.3).clamp(0.0, 1.0) };
                if k < 1.0 {
                    self.ui.text_ex(&l, nx, ny, a * dim, TextFx::None, |gl| {
                        let h1 = anim::hash01(gl.idx as u64 ^ 0x77);
                        let h2 = anim::hash01(gl.idx as u64 ^ 0x1f3);
                        Some(((h1 - 0.5) * 26.0 * k, (h2 * 0.8 + 0.2) * 24.0 * k * k, 1.0 - 0.5 * k, 1.0 - k))
                    });
                    for j in 0..20u64 {
                        let h1 = anim::hash01(j ^ 0x9d);
                        let h2 = anim::hash01(j ^ 0x3c1);
                        let gx = nx + h1 * nw + (h2 - 0.5) * 20.0 * k;
                        let gy = ny + 9.0 + 30.0 * k * k * (0.5 + h2);
                        self.ui.circle(gx, gy, 0.6, ui::with_alpha(pal.ink, a * (1.0 - k) * 0.8));
                    }
                }
            } else if let Some((_, at)) = snap {
                // back together with an elastic pop
                let e = if still { 1.0 } else { anim::spring_step(t - at, 16.0, 0.38) };
                self.ui.text_ex(&l, nx, ny, a * dim, TextFx::None, |gl| {
                    let h1 = anim::hash01(gl.idx as u64 ^ 0x51);
                    let off = (1.0 - e) * (h1 - 0.5) * 18.0;
                    Some((off, (1.0 - e) * -6.0, 0.7 + 0.3 * e, (e * 1.4).clamp(0.0, 1.0)))
                });
            } else {
                self.ui.text(&l, nx, ny, a * dim * (0.82 + 0.18 * resp.hover_t), TextFx::None);
            }
            if resp.clicked {
                if this_open.is_some() {
                    self.end_trial(s, st, host);
                    s.dev_open = None;
                    s.dev_snap = Some((input, t));
                } else {
                    self.end_trial(s, st, host);
                    let mut list = host.audio_devices(input);
                    list.insert(0, "system default".to_string());
                    s.dev_list = list;
                    s.dev_open = Some((input, t));
                    s.dev_hover = None;
                }
            }
        }

        // ---- the list, dripped down under its line
        if let Some((input, since)) = s.dev_open {
            if input {
                // the microphone opens while its list is out, for the live test
                self.mic_meter = true;
            }
            let lvl = if input && self.mic_host_on && self.voice.mic_ok { host.mic_level() } else { 0.0 };
            let (ax, ay) = anchors[input as usize];
            let gap = 30.0 * ts;
            let cur = if input { st.input_device.clone() } else { st.output_device.clone() };
            let list = s.dev_list.clone();
            let n = list.len();
            for j in 0..n {
                self.ui.glow(ax - 90.0, ay + (j as f32 + 1.0) * gap, 130.0, ui::with_alpha(pal.bg, 0.6));
            }
            let mut hovered = None;
            let mut chosen = None;
            for (i, dev) in list.iter().enumerate() {
                let land = ay + (i as f32 + 1.0) * gap - 6.0;
                let tt = if still { 9.0 } else { t - since - 0.12 - i as f32 * 0.07 };
                if tt <= 0.0 {
                    continue;
                }
                let st_ = Style::new(Font::Regular, 13.0 * ts, pal.ink);
                let dw = self.ui.measure(dev, st_);
                let x = ax - dw;
                // a droplet falls from the line, faster and faster, and lands
                let grav = 2600.0;
                let t_land = (2.0 * (land - ay) / grav).sqrt();
                if tt < t_land {
                    let y = ay + 0.5 * grav * tt * tt;
                    let speed = grav * tt;
                    let stretch = 1.0 + speed / 900.0;
                    for k in 0..9 {
                        let u = k as f32 / 8.0;
                        let wdt = (1.0 - u) * 2.2;
                        let side = (anim::hash01(k as u64 ^ i as u64 * 7) - 0.5) * wdt;
                        self.ui.circle(ax - 6.0 + side, y - u * 6.0 * stretch, 0.55 + 0.4 * (1.0 - u), ui::with_alpha(pal.ink, 0.9 - 0.5 * u));
                    }
                    self.ui.wants_frame = true;
                    continue;
                }
                let after = tt - t_land;
                if after < 0.3 {
                    // a splash where it lands
                    let q = after / 0.3;
                    self.ui.ring(ax - 6.0, land + 7.0, 2.0 + 12.0 * anim::ease_out_cubic(q), 0.8, ui::with_alpha(pal.ink, 0.5 * (1.0 - q)));
                    self.ui.wants_frame = true;
                }
                let resp = if s.closing.is_none() {
                    self.ui.interact(ui::id2(ui::id("dev-item"), i as u64 + input as u64 * 100), Rect::new(x - 60.0, land - 6.0, dw + 68.0, gap - 2.0), CursorIcon::Hand)
                } else {
                    ui::Resp::default()
                };
                let is_cur = (i == 0 && cur.is_empty()) || *dev == cur;
                let lit = resp.hover_t.max(if is_cur { 1.0 } else { 0.0 });
                let col = ui::mix(pal.soft, pal.ink, lit);
                // the name forms out of the droplet, letter by letter from the right
                let l = text::layout_plain(&mut self.ui.fonts, dev, Style::new(Font::Regular, 13.0 * ts, col), f32::INFINITY, 18.0 * ts);
                let count = l.glyphs.len().max(1) as f32;
                self.ui.text_ex(&l, x, land, 1.0, TextFx::None, |gl| {
                    if still {
                        return None;
                    }
                    let from_right = (count - gl.idx as f32) / count;
                    let ti = after - from_right * 0.12;
                    let e = anim::spring_step(ti, 18.0, 0.5);
                    Some(((1.0 - e) * 10.0, (1.0 - e) * -4.0, 0.6 + 0.4 * e, anim::smoothstep(0.0, 0.08, ti)))
                });
                if is_cur {
                    self.ui.circle(ax + 8.0, land + 8.0, 1.6, ui::with_alpha(pal.ink, 0.9));
                }
                if resp.hover_t > 0.02 {
                    let ha = resp.hover_t;
                    if input {
                        // the live test: a line of dots bouncing with your voice
                        let v = (lvl / 0.1).clamp(0.0, 1.0).powf(0.6);
                        for d in 0..22 {
                            let u = d as f32 / 21.0;
                            let bounce = if still { 0.0 } else { (d as f32 * 0.9 - t * 17.0).sin() * v * 7.0 * (u * std::f32::consts::PI).sin() };
                            self.ui.circle(x - 120.0 + u * 100.0, land + 8.0 + bounce, 0.7 + 0.5 * v, ui::with_alpha(pal.ink, ha * (0.35 + 0.65 * v)));
                        }
                    } else {
                        // a small speaker, pulsing
                        let p = if still { 0.5 } else { 0.5 + 0.5 * (t * 6.0).sin() };
                        let (sx0, sy0) = (x - 24.0, land + 8.0);
                        for (dx, dy) in [(-4.0f32, -2.0f32), (-4.0, 0.0), (-4.0, 2.0), (-2.0, -2.0), (-2.0, 2.0), (0.0, -4.0), (0.0, 4.0), (1.5, -5.5), (1.5, 5.5), (0.0, -1.5), (0.0, 1.5)] {
                            self.ui.circle(sx0 + dx, sy0 + dy, 0.65, ui::with_alpha(pal.ink, ha * 0.9));
                        }
                        for (ri, rad) in [6.0f32, 10.0].iter().enumerate() {
                            let ph = (p + ri as f32 * 0.3).fract();
                            self.ui.arc(sx0 + 2.0, sy0, rad + ph * 3.0, 0.8, -0.7, 0.7, ui::with_alpha(pal.ink, ha * (1.0 - ph) * 0.8));
                        }
                    }
                    self.ui.wants_frame = true;
                }
                if resp.hovered {
                    hovered = Some(i);
                }
                if resp.clicked {
                    chosen = Some((i, x + dw * 0.5, land + 8.0));
                }
            }
            // a microphone hovered a moment is tried for real (put back if not chosen)
            if input {
                match hovered {
                    Some(i) => match s.dev_hover {
                        Some((true, j, at)) if j == i => {
                            let key = list[i].clone();
                            if t - at > 0.35 && s.dev_trying.as_deref() != Some(key.as_str()) {
                                host.set_audio_device(true, if i == 0 { None } else { Some(key.as_str()) });
                                s.dev_trying = Some(key);
                            }
                        }
                        _ => s.dev_hover = Some((true, i, t)),
                    },
                    None => s.dev_hover = None,
                }
            }
            if let Some((i, fx, fy)) = chosen {
                let name = if i == 0 { String::new() } else { list[i].clone() };
                let pick = if name.is_empty() { None } else { Some(name.as_str()) };
                host.set_audio_device(input, pick);
                if input {
                    st.input_device = name.clone();
                } else {
                    st.output_device = name.clone();
                }
                changed = true;
                s.dev_trying = None;
                s.dev_hover = None;
                s.dev_open = None;
                s.dev_snap = Some((input, t));
                s.dev_flash = Some((fx, fy, t));
            }
            bottom = bottom.max(ay + (n as f32 + 1.0) * gap);
            self.ui.wants_frame = true;
        }
        // ---- the soft white shockwave of a switch, lighting the dark for a moment
        if let Some((fx, fy, ft)) = s.dev_flash {
            let k = (t - ft) / 0.65;
            if k < 1.0 && !still {
                self.ui.glow(fx, fy, 40.0 + 300.0 * k, ui::with_alpha(pal.ink, 0.1 * (1.0 - k)));
                self.ui.ring(fx, fy, 4.0 + 140.0 * anim::ease_out_cubic(k), 1.0, ui::with_alpha(pal.ink, 0.5 * (1.0 - k) * (1.0 - k)));
                self.ui.wants_frame = true;
            } else {
                s.dev_flash = None;
            }
        }
        (bottom, changed)
    }

    /// A microphone tried from the list goes back to the chosen one.
    fn end_trial(&mut self, s: &mut SettingsUi, st: &Settings, host: &mut dyn Host) {
        if s.dev_trying.take().is_some() {
            host.set_audio_device(true, if st.input_device.is_empty() { None } else { Some(st.input_device.as_str()) });
        }
        s.dev_hover = None;
    }

    /// A rectangle drawn as dots along its edges, `gap` apart.
    fn stipple_rect(&mut self, g: &G, r: Rect, gap: f32, col: ui::Color, seed: u64) {
        let per = 2.0 * (r.w + r.h);
        let n = ((per / gap.max(0.8)) as usize).min(2000);
        for i in 0..n {
            let d = i as f32 * gap;
            let (x, y) = if d < r.w {
                (r.x + d, r.y)
            } else if d < r.w + r.h {
                (r.right(), r.y + d - r.w)
            } else if d < 2.0 * r.w + r.h {
                (r.right() - (d - r.w - r.h), r.bottom())
            } else {
                (r.x, r.bottom() - (d - 2.0 * r.w - r.h))
            };
            self.gd(g, x, y, 0.6, col, seed + i as u64);
        }
    }

    /// A branch from the stalk out to the left: dots along a gentle sag, a few small
    /// leaves, grown out as far as `r.grow` (a little past while it stretches).
    fn branch(&mut self, g: &G, r: Row, seed: u64) {
        if r.grow <= 0.001 {
            return;
        }
        let pal = self.ui.pal;
        let len = g.reach * r.grow;
        let y = r.y + 12.0;
        let n = (len / 3.0) as usize;
        let (mx, my) = self.ui.mouse();
        let near = (my - y).abs() < 70.0 && g.fall <= 0.0 && !g.still;
        for i in 0..=n {
            let u = i as f32 / n.max(1) as f32;
            let mut x = g.sx - 2.0 - len * u;
            let mut yy = y + 5.0 * (len * u / g.reach).powi(2);
            // a faint magnetic pull: the dots lean toward the pointer and settle back
            if near {
                let (dx, dy) = (mx - x, my - yy);
                let d2 = dx * dx + dy * dy;
                if d2 < 4900.0 {
                    let f = (1.0 - d2.sqrt() / 70.0).powi(2) * 0.2;
                    x += dx * f;
                    yy += dy * f;
                }
            }
            let a = 0.5 * (1.0 - 0.45 * u);
            // thicker where it leaves the stalk
            let r = 0.75 - 0.25 * u;
            self.gd(g, x, yy, r, ui::with_alpha(pal.particle, a), seed * 977 + i as u64);
            if u < 0.25 && i % 2 == 0 {
                self.gd(g, x, yy + 1.1, 0.5, ui::with_alpha(pal.particle, a * 0.7), seed * 7907 + i as u64);
            }
        }
        // small leaves, alternating sides
        for (j, at) in [0.28f32, 0.57, 0.86].iter().enumerate() {
            if r.grow < *at + 0.05 {
                continue;
            }
            let x = g.sx - 2.0 - g.reach * at;
            let yy = y + 5.0 * at * at;
            let side = if (seed + j as u64) % 2 == 0 { -1.0 } else { 1.0 };
            let ang = PI * 0.5 * side + 0.6 * if j % 2 == 0 { 1.0 } else { -1.0 } + PI;
            let open = anim::smoothstep(*at, at + 0.15, r.grow);
            for i in 0..6 {
                let u = i as f32 / 5.0 * open;
                let half = (u * PI).sin() * 1.2;
                for s2 in [-1.0f32, 1.0] {
                    let (ax, ay) = (x + ang.cos() * 5.0 * u, yy + ang.sin() * 5.0 * u);
                    self.gd(g, ax - ang.sin() * half * s2, ay + ang.cos() * half * s2, 0.5, ui::with_alpha(pal.particle, 0.4), seed * 131 + j as u64 * 17 + i as u64);
                }
            }
        }
    }

    fn g_label(&mut self, g: &G, text: &str, x: f32, r: Row) {
        let pal = self.ui.pal;
        let ts = self.ts();
        let a = r.at(0.92) * self.gtext_a(g);
        // the name settles onto the far end of its branch as the branch reaches it
        let dy = (1.0 - r.at(0.92)) * 5.0;
        self.ui.label(text, x, r.y - 6.0 + dy, Style::new(Font::Regular, 13.5 * ts, ui::with_alpha(pal.text, a)), TextFx::None);
    }

    /// A slider as a taut string of dust along the branch: minus at its left end, plus
    /// at its right, the part up to the value denser and brighter. Pulled, it bends
    /// toward the pointer, thinning and brightening where the pull is strongest; let go,
    /// it snaps back and rings.
    fn g_slider(&mut self, g: &G, s: &mut SettingsUi, key: &str, v: &mut f32, lo: f32, hi: f32, x1: f32, r: Row) -> bool {
        let pal = self.ui.pal;
        let ts = self.ts();
        let t = self.time;
        let w = 200.0;
        let x0 = x1 - w;
        let y = r.y + 12.0;
        let a = r.at(0.25) * self.gtext_a(g).max(if g.fall > 0.0 { 1.0 } else { 0.0 });
        let id = ui::id(&format!("sld{key}"));
        let hit = Rect::new(x0 - 10.0, y - 14.0, w + 20.0, 28.0);
        let resp = if g.fall <= 0.0 && r.grow > 0.3 { self.ui.interact(id, hit, CursorIcon::Hand) } else { ui::Resp::default() };
        let (mx, my) = self.ui.mouse();
        let mut changed = false;
        if resp.pressed {
            s.drag = Some(id);
        }
        if s.drag == Some(id) {
            if self.ui.input.down[0] {
                let f = ((mx - x0) / w).clamp(0.0, 1.0);
                let nv = ((lo + (hi - lo) * f) * 100.0).round() / 100.0;
                if (nv - *v).abs() > 1e-4 {
                    *v = nv;
                    changed = true;
                }
            } else {
                s.drag = None;
                // let go: it snaps back and rings
                let pull = (my - y).clamp(-18.0, 18.0);
                s.pluck.retain(|p| p.0 != id);
                s.pluck.push((id, t, pull, ((mx - x0) / w).clamp(0.0, 1.0)));
            }
        }
        let held = s.drag == Some(id);
        let f = ((*v - lo) / (hi - lo)).clamp(0.0, 1.0);
        let pull = if held { (my - y).clamp(-18.0, 18.0) } else { 0.0 };
        let at = if held { ((mx - x0) / w).clamp(0.0, 1.0) } else { f };
        let ring = s.pluck.iter().find(|p| p.0 == id).map(|p| (t - p.1, p.2, p.3));
        if ring.map_or(false, |r| r.0 < 1.4) || held {
            self.ui.wants_frame = true;
        }
        let n = 66;
        let mut knot = (x0 + w * f, y);
        for i in 0..=n {
            let u = i as f32 / n as f32;
            let tent = (1.0 - (u - at).abs() / 0.5).max(0.0);
            let bend = pull * tent;
            let ringing = match ring {
                Some((tau, amp, ux)) if !g.still => {
                    let tent2 = (1.0 - (u - ux).abs() / 0.5).max(0.0);
                    amp * tent2 * (-6.0 * tau).exp() * (28.0 * tau).cos()
                }
                _ => 0.0,
            };
            let x = x0 + w * u;
            let yy = y + bend + ringing;
            if (u - f).abs() < 0.5 / n as f32 {
                knot = (x, yy);
            }
            let tension = (pull.abs() / 18.0) * tent;
            // thinning out where the pull is strongest
            if tension > 0.45 && i % 2 == 1 {
                continue;
            }
            let filled = u <= f;
            let lit = (if filled { 0.35 } else { 0.0 } + tension * 0.9).min(1.0);
            let al = if filled { 0.85 } else { 0.32 } * (1.0 - 0.3 * tension) + 0.35 * tension;
            let col = ui::with_alpha(ui::mix(pal.particle, pal.ink, lit), al * a);
            self.gd(g, x, yy, if filled { 0.62 } else { 0.5 }, col, id ^ (i as u64 * 7919));
            if filled && i % 2 == 0 {
                self.gd(g, x + 1.4, yy + 0.8, 0.5, ui::with_alpha(col, al * a * 0.7), id ^ (i as u64 * 104_729));
            }
        }
        // minus at the left end, plus at the right, drawn in dots
        let ea = a * (0.5 + 0.5 * resp.hover_t.max(if held { 1.0 } else { 0.0 }));
        for j in 0..4 {
            let o = -2.4 + 1.6 * j as f32;
            self.gd(g, x0 - 10.0 + o, y, 0.5, ui::with_alpha(pal.soft, ea), id ^ (500 + j));
            self.gd(g, x1 + 10.0 + o, y, 0.5, ui::with_alpha(pal.soft, ea), id ^ (600 + j));
            self.gd(g, x1 + 10.0, y + o, 0.5, ui::with_alpha(pal.soft, ea), id ^ (700 + j));
        }
        // where the value sits: a small knot of light
        let kr = 2.2 + 0.8 * resp.hover_t + if held { 1.0 } else { 0.0 };
        for j in 0..10 {
            let ang = j as f32 * 2.399;
            let d = ((j as f32 + 0.5) / 10.0).sqrt() * kr;
            self.gd(g, knot.0 + ang.cos() * d, knot.1 + ang.sin() * d, 0.55, ui::with_alpha(pal.ink, a), id ^ (800 + j));
        }
        let label = format!("{:.0}%", *v * 100.0);
        let lst = Style::new(Font::Regular, 11.5 * ts, ui::with_alpha(pal.dim, a * self.gtext_a(g)));
        let lw = self.ui.measure(&label, lst);
        self.ui.label(&label, x0 - 22.0 - lw, y - 8.0 * ts, lst, TextFx::None);
        changed
    }

    /// A switch as two pods on the branch: the left one is off, the right one on, and
    /// the light sits in one of them. Switched, the light runs across like a drop of
    /// water, a thin bridge between the two for a moment, and settles heavily.
    fn g_toggle(&mut self, g: &G, key: &str, v: &mut bool, x1: f32, r: Row) -> bool {
        let pal = self.ui.pal;
        let dt = self.ui.dt;
        let y = r.y + 12.0;
        let a = r.at(0.12) * if g.fall > 0.0 { 1.0 } else { 1.0 };
        let id = ui::id(&format!("tog{key}"));
        let (pa, pb) = (x1 - 40.0, x1 - 10.0);
        let hit = Rect::new(pa - 12.0, y - 13.0, pb - pa + 24.0, 26.0);
        let resp = if g.fall <= 0.0 && r.grow > 0.2 { self.ui.interact(id, hit, CursorIcon::Hand) } else { ui::Resp::default() };
        let mut changed = false;
        if resp.clicked {
            *v = !*v;
            changed = true;
        }
        let (p, vel) = {
            let on = *v;
            let an = self.ui.anim(id ^ 0x5151);
            (an.hover.omega, an.hover.zeta) = (13.0, 0.42);
            an.hover.set(if on { 1.0 } else { 0.0 });
            an.hover.update(dt);
            if g.still {
                an.hover.snap(an.hover.target);
            }
            (an.hover.pos, an.hover.vel)
        };
        if vel.abs() > 0.01 {
            self.ui.wants_frame = true;
        }
        // the pods: rings of dots, the empty one hollow
        let hover = resp.hover_t;
        for (pi, px) in [pa, pb].into_iter().enumerate() {
            let rr = 5.4 + 0.6 * hover;
            for j in 0..14 {
                let ang = j as f32 / 14.0 * TAU + pi as f32 * 0.2;
                self.gd(g, px + ang.cos() * rr, y + ang.sin() * rr * 0.86, 0.5, ui::with_alpha(pal.soft, (0.45 + 0.3 * hover) * a), id ^ (900 + pi as u64 * 20 + j));
            }
        }
        // the light: a dense drop, stretched by its speed, squashed when it lands
        let lx = pa + (pb - pa) * p;
        let stretch = (vel.abs() * 0.05).min(0.9);
        let land = (p - if *v { 1.0 } else { 0.0 }).abs().min(0.2) * 2.0;
        let (rx, ry) = (3.6 * (1.0 + stretch + 0.25 * land), 3.6 * (1.0 - 0.35 * stretch - 0.15 * land));
        let lit = if *v { 1.0 } else { 0.55 };
        for j in 0..26 {
            let ang = j as f32 * 2.399;
            let d = ((j as f32 + 0.5) / 26.0).sqrt();
            self.gd(g, lx + ang.cos() * d * rx, y + ang.sin() * d * ry, 0.6, ui::with_alpha(ui::mix(pal.particle, pal.ink, lit), a), id ^ (1000 + j));
        }
        // a thin bridge of light while it crosses
        let mid = (p * PI).sin();
        if mid > 0.05 {
            for j in 0..10 {
                let u = j as f32 / 9.0;
                self.gd(g, pa + (pb - pa) * u, y, 0.45, ui::with_alpha(pal.ink, 0.5 * mid * a), id ^ (1100 + j));
            }
        }
        changed
    }

    /// A choice as a row of buds on the branch, each with its name; the light passes
    /// from bud to bud like the switch's drop.
    fn g_choice(&mut self, g: &G, key: &str, options: &[&str], cur: usize, x1: f32, r: Row) -> Option<usize> {
        let pal = self.ui.pal;
        let ts = self.ts();
        let dt = self.ui.dt;
        let y = r.y + 12.0;
        let a = r.at(0.3);
        let ta = a * self.gtext_a(g);
        let st = Style::new(Font::Regular, 12.5 * ts, pal.soft);
        let widths: Vec<f32> = options.iter().map(|o| self.ui.measure(o, st)).collect();
        let gap = 18.0;
        let total: f32 = widths.iter().map(|w| w + 14.0).sum::<f32>() + gap * (options.len() as f32 - 1.0);
        let mut x = x1 - total;
        let mut buds = Vec::with_capacity(options.len());
        let mut out = None;
        for (i, o) in options.iter().enumerate() {
            let id = ui::id(&format!("ch{key}{o}"));
            let hit = Rect::new(x - 8.0, y - 13.0, widths[i] + 22.0, 26.0);
            let resp = if g.fall <= 0.0 && r.grow > 0.3 { self.ui.interact(id, hit, CursorIcon::Hand) } else { ui::Resp::default() };
            let sel = i == cur;
            let bx = x + 3.0;
            buds.push(bx);
            for j in 0..10 {
                let ang = j as f32 / 10.0 * TAU;
                self.gd(g, bx + ang.cos() * 4.0, y + ang.sin() * 3.5, 0.48, ui::with_alpha(pal.soft, (0.4 + 0.3 * resp.hover_t) * a), id ^ (j as u64 * 31));
            }
            let col = if sel { pal.ink } else { ui::mix(pal.dim, pal.text, resp.hover_t) };
            let sc = resp.scale();
            self.ui.label_scaled(o, x + 12.0, y - 9.0 * ts, Style::new(Font::Regular, 12.5 * ts, ui::with_alpha(col, ta)), TextFx::None, sc, x + 12.0 + widths[i] * 0.5, y);
            if resp.clicked && !sel {
                out = Some(i);
            }
            x += widths[i] + 14.0 + gap;
        }
        // the light, passed from bud to bud
        let target = buds.get(cur).copied().unwrap_or(x1);
        let (lx, vel) = {
            let an = self.ui.anim(ui::id(&format!("chl{key}")));
            (an.hover.omega, an.hover.zeta) = (13.0, 0.45);
            if an.hover.pos == 0.0 && an.hover.target == 0.0 {
                an.hover.snap(target);
            }
            an.hover.set(target);
            an.hover.update(dt);
            if g.still {
                an.hover.snap(target);
            }
            (an.hover.pos, an.hover.vel)
        };
        if vel.abs() > 0.5 {
            self.ui.wants_frame = true;
        }
        let stretch = (vel.abs() * 0.004).min(0.9);
        for j in 0..20 {
            let ang = j as f32 * 2.399;
            let d = ((j as f32 + 0.5) / 20.0).sqrt();
            self.gd(g, lx + ang.cos() * d * 3.0 * (1.0 + stretch), y + ang.sin() * d * 2.8 * (1.0 - 0.3 * stretch), 0.55, ui::with_alpha(pal.ink, a), ui::id(key) ^ (1200 + j));
        }
        out
    }

    /// A text on its branch; click to write. The branch under it is its line.
    fn g_text(&mut self, g: &G, s: &mut SettingsUi, field: u8, value: &str, x1: f32, r: Row, host: &mut dyn Host) -> Option<String> {
        let pal = self.ui.pal;
        let ts = self.ts();
        let w = 240.0;
        let x0 = x1 - w;
        let y = r.y - 6.0;
        let a = r.at(0.3) * self.gtext_a(g);
        let id = ui::id(&format!("field{field}"));
        let hit = Rect::new(x0 - 6.0, y - 4.0, w + 12.0, 26.0);
        let resp = if g.fall <= 0.0 && r.grow > 0.3 { self.ui.interact(id, hit, CursorIcon::Text) } else { ui::Resp::default() };
        let editing = s.editing.as_ref().map_or(false, |e| e.0 == field);
        if resp.clicked && !editing {
            let mut e = TextEdit::default();
            e.set(value);
            s.editing = Some((field, e));
        }
        let st = Style::new(Font::Regular, 13.5 * ts, ui::with_alpha(pal.ink, a));
        if let Some((f, e)) = s.editing.as_mut() {
            if *f == field {
                let mut keys = std::mem::take(&mut self.ui.input.keys);
                let mut txt = std::mem::take(&mut self.ui.input.text);
                let res = e.handle(&mut keys, &mut txt, host, self.time, false, None);
                self.ui.input.keys = keys;
                self.ui.input.text = txt;
                let t = e.text();
                let l = text::layout_plain(&mut self.ui.fonts, &t, st, f32::INFINITY, 20.0 * ts);
                self.ui.text(&l, x0, y, 1.0, TextFx::None);
                let cx = x0 + l.caret_x.get(e.cursor).copied().unwrap_or(0.0) + 1.0;
                let pulse = 0.55 + 0.45 * ((self.time - e.last_edit) * 5.4).cos();
                self.ui.line(cx, y + 1.0, cx, y + 18.0 * ts, 1.2, ui::with_alpha(pal.ink, if self.time - e.last_edit < 0.5 { 1.0 } else { pulse } * a));
                // the branch under it lights up while you write
                for i in 0..48 {
                    let u = i as f32 / 47.0;
                    self.gd(g, x0 + w * u, r.y + 12.0, 0.6, ui::with_alpha(pal.ink, 0.5 * a), id ^ (i as u64 * 13));
                }
                let mut commit = None;
                if res.submit {
                    commit = Some(t);
                    s.editing = None;
                } else if res.escape {
                    self.ui.input.take_key(Key::Escape);
                    s.editing = None;
                }
                return commit;
            }
        }
        let shown = if value.is_empty() { "add".to_string() } else { value.to_string() };
        let col = if value.is_empty() { pal.faint } else { ui::mix(pal.text, pal.ink, resp.hover_t) };
        let fst = Style::new(Font::Regular, 13.5 * ts, ui::with_alpha(col, a));
        let mut t = shown;
        while self.ui.measure(&t, fst) > w && t.chars().count() > 3 {
            t.pop();
        }
        let tw = self.ui.measure(&t, fst);
        self.ui.label(&t, x1 - tw, y, fst, TextFx::None);
        if resp.hover_t > 0.01 {
            for i in 0..(tw / 3.0) as usize {
                self.gd(g, x1 - tw + i as f32 * 3.0, r.y + 12.0, 0.55, ui::with_alpha(pal.ink, 0.45 * resp.hover_t * a), id ^ (i as u64 * 17));
            }
        }
        None
    }

    fn button_w(&mut self, label: &str) -> f32 {
        let ts = self.ts();
        self.ui.measure(label, Style::new(Font::Regular, 12.5 * ts, self.ui.pal.soft)) + 14.0
    }

    /// A small seed and its word: the seed opens when the pointer comes near.
    fn g_button(&mut self, g: &G, key: &str, label: &str, x: f32, r: Row) -> bool {
        let pal = self.ui.pal;
        let ts = self.ts();
        let a = r.at(0.3) * self.gtext_a(g);
        let st = Style::new(Font::Regular, 12.5 * ts, pal.soft);
        let tw = self.ui.measure(label, st);
        let y = r.y + 12.0;
        let id = ui::id(key);
        let hit = Rect::new(x - 4.0, y - 13.0, tw + 22.0, 26.0);
        let resp = if g.fall <= 0.0 && r.grow > 0.3 { self.ui.interact(id, hit, CursorIcon::Hand) } else { ui::Resp::default() };
        let open = resp.hover_t;
        let rb = 2.2 + 1.6 * open;
        for j in 0..9 {
            let ang = j as f32 * 2.399;
            let d = ((j as f32 + 0.5) / 9.0).sqrt() * rb;
            self.gd(g, x + 3.0 + ang.cos() * d, y + ang.sin() * d, 0.5, ui::with_alpha(ui::mix(pal.soft, pal.ink, open), a), id ^ (j as u64 * 41));
        }
        let col = ui::mix(pal.soft, pal.ink, open);
        let sc = resp.scale();
        self.ui.label_scaled(label, x + 12.0, y - 9.0 * ts, Style::new(Font::Regular, 12.5 * ts, ui::with_alpha(col, a)), TextFx::None, sc, x + 12.0 + tw * 0.5, y);
        resp.clicked
    }

    /// Keys as small words in a dotted outline, right aligned at `right`. Returns the
    /// left edge.
    fn g_keycaps(&mut self, g: &G, keys: &[&str], right: f32, y: f32, a: f32, seed: u64) -> f32 {
        let pal = self.ui.pal;
        let ts = self.ts();
        let st = Style::new(Font::Regular, 12.5 * ts, ui::with_alpha(pal.ink, a * self.gtext_a(g)));
        let mut x = right;
        for (i, k) in keys.iter().rev().enumerate() {
            let w = self.ui.measure(k, st) + 14.0;
            x -= w;
            let hh = 20.0 * ts.max(1.0);
            // the outline in dots
            let per = 2.0 * (w + hh);
            let n = (per / 3.2) as usize;
            for j in 0..n {
                let d = j as f32 / n as f32 * per;
                let (px, py) = if d < w {
                    (x + d, y - 1.0)
                } else if d < w + hh {
                    (x + w, y - 1.0 + d - w)
                } else if d < 2.0 * w + hh {
                    (x + w - (d - w - hh), y - 1.0 + hh)
                } else {
                    (x, y - 1.0 + hh - (d - 2.0 * w - hh))
                };
                self.gd(g, px, py, 0.45, ui::with_alpha(pal.faint, a * 1.4), seed * 1000 + i as u64 * 97 + j as u64);
            }
            self.ui.label(k, x + 7.0, y + 2.0, st, TextFx::None);
            x -= 6.0;
        }
        x
    }

    /// Listening for a bind's keys: the first key that isn't a lone modifier, with the
    /// modifiers held, becomes the bind. Esc stops listening, backspace or delete clears
    /// it, a click elsewhere stops listening. Returns whether binds changed.
    fn listen_for_bind(&mut self, s: &mut SettingsUi) -> bool {
        let Some((a, anywhere, _)) = s.capture else { return false };
        let t = self.time;
        let keys = std::mem::take(&mut self.ui.input.keys);
        let mut changed = false;
        for (k, m, repeat) in keys {
            if s.capture.is_none() || repeat || k.lone_modifier() {
                continue;
            }
            let plain = !m.ctrl && !m.alt && !m.shift;
            match k {
                Key::Escape if plain => {
                    // the waiting dust blows away, the old capsules come back
                    s.capture = None;
                    s.blown = Some((a, anywhere, t));
                    s.formed.retain(|f| !(f.0 == a && f.1 == anywhere));
                    s.formed.push((a, anywhere, t + 0.12));
                }
                Key::Backspace | Key::Delete if plain => {
                    crate::binds::set(&mut self.store.settings.binds, a, anywhere, None);
                    s.capture = None;
                    s.blown = Some((a, anywhere, t));
                    changed = true;
                }
                _ => {
                    let c = crate::binds::Chord::of(k, m);
                    if anywhere && !c.global_ok() {
                        // a plain key can't be claimed from every other program
                        s.reject = Some((a, anywhere, t));
                    } else {
                        crate::binds::set(&mut self.store.settings.binds, a, anywhere, Some(c));
                        s.capture = None;
                        // the dust snaps together into the new capsules
                        s.formed.retain(|f| !(f.0 == a && f.1 == anywhere));
                        s.formed.push((a, anywhere, t));
                        changed = true;
                    }
                }
            }
        }
        if changed {
            self.store.touch();
        }
        s.formed.retain(|f| t - f.2 < 2.0);
        changed
    }

    /// Where an option of a `g_choice` row sits (the middle of its name).
    fn choice_spot(&mut self, options: &[&str], i: usize, x1: f32, r: Row) -> (f32, f32) {
        let ts = self.ts();
        let st = Style::new(Font::Regular, 12.5 * ts, self.ui.pal.soft);
        let widths: Vec<f32> = options.iter().map(|o| self.ui.measure(o, st)).collect();
        let gap = 18.0;
        let total: f32 = widths.iter().map(|w| w + 14.0).sum::<f32>() + gap * (options.len() as f32 - 1.0);
        let mut x = x1 - total;
        for (j, w) in widths.iter().enumerate() {
            if j == i {
                return (x + 12.0 + w * 0.5, r.y + 2.0);
            }
            x += w + 14.0 + gap;
        }
        (x1, r.y)
    }

    /// A switch as a little sphere of dust: on, dense and bright; off, it loosens into
    /// a ring of dust.
    fn g_orb(&mut self, g: &G, key: &str, v: &mut bool, x1: f32, r: Row) -> bool {
        let pal = self.ui.pal;
        let dt = self.ui.dt;
        let t = self.time;
        let (cx, cy) = (x1 - 14.0, r.y + 12.0);
        let id = ui::id(&format!("orb{key}"));
        let resp = if g.fall <= 0.0 && r.grow > 0.2 { self.ui.interact(id, Rect::new(cx - 16.0, cy - 14.0, 32.0, 28.0), CursorIcon::Hand) } else { ui::Resp::default() };
        let mut changed = false;
        if resp.clicked {
            *v = !*v;
            changed = true;
        }
        let p = {
            let an = self.ui.anim(id ^ 0x0b5);
            (an.hover.omega, an.hover.zeta) = (11.0, 0.5);
            an.hover.set(if *v { 1.0 } else { 0.0 });
            an.hover.update(dt);
            if g.still {
                an.hover.snap(an.hover.target);
            }
            an.hover.pos
        };
        let a = r.at(0.12);
        let spin = if g.still { 0.0 } else { t * 0.6 };
        for j in 0..34 {
            let h1 = anim::hash01(id ^ j);
            let h2 = anim::hash01(id ^ (j << 8));
            // on: points packed in a ball; off: the same points spread out on a ring
            let ang = h1 * TAU + spin * (0.5 - h2);
            let ball = h2.sqrt() * 5.5;
            let ring = 9.0 + h2 * 1.5;
            let rad = ball + (ring - ball) * (1.0 - p);
            let x = cx + ang.cos() * rad;
            let y = cy + ang.sin() * rad * (0.75 + 0.25 * p);
            let core = (1.0 - h2) * p;
            self.gd(g, x, y, 0.5 + 0.35 * core, ui::with_alpha(ui::mix(pal.dim, pal.ink, 0.35 + 0.65 * p), (0.4 + 0.5 * p + 0.2 * resp.hover_t).min(1.0) * a), id ^ (j * 77));
        }
        if p > 0.05 {
            self.ui.glow(cx, cy, 10.0, ui::with_alpha(pal.ink, 0.18 * p * a));
        }
        if (p - if *v { 1.0 } else { 0.0 }).abs() > 0.003 {
            self.ui.wants_frame = true;
        }
        changed
    }

    /// A stippled pebble with a key's name in it, ending at `right`. The key itself is
    /// brighter and denser than its modifiers; a matte one (a clash, or taken by another
    /// program) is dull grey and shivers. Returns its width.
    #[allow(clippy::too_many_arguments)]
    fn capsule(&mut self, g: &G, text: &str, right: f32, y: f32, primary: bool, matte: f32, alpha: f32, scale: f32, seed: u64) -> f32 {
        let pal = self.ui.pal;
        let ts = self.ts();
        let st = Style::new(Font::Regular, 12.5 * ts, pal.ink);
        let tw = self.ui.measure(text, st);
        let (w, h) = (tw + 16.0, 20.0 * ts.max(1.0));
        if alpha <= 0.01 || scale <= 0.01 {
            return w;
        }
        let cx = right - w * 0.5;
        let cy = y + h * 0.5;
        let (sw, sh) = (w * scale, h * scale);
        let rr = sh * 0.5;
        let col = ui::mix(if primary { pal.ink } else { pal.soft }, pal.dim, matte);
        let dense = if primary { 2.0 } else { 2.8 };
        // the outline, a stadium of dots
        let straight = (sw - sh).max(0.0);
        let per = 2.0 * straight + TAU * rr;
        let n = (per / dense) as usize;
        for j in 0..n {
            let d = j as f32 / n as f32 * per;
            let (x, yy) = if d < straight {
                (cx - straight * 0.5 + d, cy - rr)
            } else if d < straight + std::f32::consts::PI * rr {
                let a = -std::f32::consts::FRAC_PI_2 + (d - straight) / rr;
                (cx + straight * 0.5 + a.cos() * rr, cy + a.sin() * rr)
            } else if d < 2.0 * straight + std::f32::consts::PI * rr {
                (cx + straight * 0.5 - (d - straight - std::f32::consts::PI * rr), cy + rr)
            } else {
                let a = std::f32::consts::FRAC_PI_2 + (d - 2.0 * straight - std::f32::consts::PI * rr) / rr;
                (cx - straight * 0.5 + a.cos() * rr, cy + a.sin() * rr)
            };
            self.gd(g, x, yy, 0.5, ui::with_alpha(col, (if primary { 0.85 } else { 0.55 }) * alpha), seed ^ j as u64);
        }
        if primary && matte < 0.5 {
            self.ui.glow(cx, cy, sw * 0.55, ui::with_alpha(pal.ink, 0.1 * alpha));
        }
        let tcol = ui::with_alpha(ui::mix(if primary { pal.ink } else { pal.text }, pal.dim, matte), alpha * self.gtext_a(g));
        self.ui.label_scaled(text, cx - tw * 0.5, cy - 8.0 * ts, Style::new(Font::Regular, 12.5 * ts, tcol), TextFx::None, scale, cx, cy);
        w
    }

    /// One action: its name, a dotted thread running right, and its keys as capsules at
    /// the end (an unbound action's thread just fades into the dark). Click the row to
    /// rebind: the capsules shatter into a cloud of shivering dust that waits for keys,
    /// then snaps into new capsules one after another. Returns where the name ends and,
    /// while a clash is hovered, the other action holding the keys and where the
    /// capsules are.
    #[allow(clippy::too_many_arguments)]
    fn g_bind_row(
        &mut self,
        g: &G,
        s: &mut SettingsUi,
        st: &crate::model::Settings,
        a: crate::binds::Action,
        anywhere: bool,
        lx: f32,
        x1: f32,
        r: Row,
    ) -> (f32, Option<(crate::binds::Action, (f32, f32))>) {
        let pal = self.ui.pal;
        let ts = self.ts();
        let t = self.time;
        let dt = self.ui.dt;
        let info = crate::binds::info_of(a);
        let b = crate::binds::get(&st.binds, a);
        let chord = if anywhere { b.anywhere } else { b.here };
        let idx = crate::binds::ACTIONS.iter().position(|i| i.action == a).unwrap_or(0) as u64;
        let id = ui::id2(ui::id(if anywhere { "bindrow-any" } else { "bindrow-here" }), idx);
        let listening = s.capture.map(|c| c.0 == a && c.1 == anywhere).unwrap_or(false);
        let row = Rect::new(lx - 6.0, r.y - 8.0, x1 - lx + 12.0, 30.0 * ts.max(1.0));
        let resp = if g.fall <= 0.0 && r.grow > 0.3 { self.ui.interact(id, row, CursorIcon::Hand) } else { ui::Resp::default() };
        if resp.clicked {
            if listening {
                s.capture = None;
                s.blown = Some((a, anywhere, t));
            } else {
                s.capture = Some((a, anywhere, t));
            }
            s.reject = None;
        }
        if listening && self.ui.input.pressed[0] && !resp.hovered {
            // a click elsewhere: the waiting dust blows away
            s.capture = None;
            s.blown = Some((a, anywhere, t));
            s.formed.retain(|f| !(f.0 == a && f.1 == anywhere));
            s.formed.push((a, anywhere, t + 0.12));
        }
        // focus: the name leans in a little and the thread brightens
        let focus = {
            let an = self.ui.anim(id ^ 0x2d9);
            (an.hover.omega, an.hover.zeta) = (14.0, 0.5);
            an.hover.set(if resp.hovered || listening { 1.0 } else { 0.0 });
            an.hover.update(dt);
            an.hover.pos
        };
        let ra = r.at(0.92) * self.gtext_a(g);
        let mut col_a = 1.0;
        if anywhere && !st.global_keys {
            col_a = 0.4;
        }
        let name_st = Style::new(Font::Regular, 13.5 * ts, ui::with_alpha(ui::mix(pal.text, pal.ink, focus), ra));
        let name_w = self.ui.measure(info.name, name_st);
        let dy = (1.0 - r.at(0.92)) * 5.0;
        self.ui.label(info.name, lx + 2.0 * focus, r.y - 6.0 + dy, name_st, TextFx::None);
        let name_end = lx + 2.0 * focus + name_w;
        // the keys as capsules (the key last, the brightest)
        let caps: Vec<String> = chord.map(|c| c.caps()).unwrap_or_default();
        let cst = Style::new(Font::Regular, 12.5 * ts, pal.ink);
        let gap = 5.0;
        let widths: Vec<f32> = caps.iter().map(|c| self.ui.measure(c, cst) + 16.0).collect();
        let caps_w: f32 = widths.iter().sum::<f32>() + gap * (widths.len().saturating_sub(1)) as f32;
        let caps_left = x1 - caps_w;
        let cy = r.y - 4.0;
        // clash with another action, or taken by another program: matte and shivering
        let clash = crate::binds::clash(&st.binds, a, anywhere);
        let taken = anywhere && st.global_keys && chord.is_some() && self.globals.live(idx as u32) == Some(false);
        let matte = if clash.is_some() || taken { 1.0 } else { 0.0 };
        let shiver = if self.motion() <= 0.0 {
            0.0
        } else if clash.is_some() {
            (t * 41.0 + idx as f32).sin() * 1.3
        } else if taken {
            (t * 9.0 + idx as f32).sin() * 0.7
        } else {
            0.0
        };
        if matte > 0.0 {
            self.ui.wants_frame = true;
        }
        // a combination that can't be used here jolts the waiting dust
        let jolt = match s.reject {
            Some((ra2, rany, when)) if ra2 == a && rany == anywhere && t - when < 0.45 => {
                self.ui.wants_frame = true;
                let u = t - when;
                (u * 52.0).sin() * 5.0 * (1.0 - u / 0.45)
            }
            _ => 0.0,
        };
        // the thread from the name to the capsules (or out into the dark)
        let line_from = name_end + 10.0;
        let line_to = if chord.is_some() && !listening {
            caps_left - 8.0
        } else if listening {
            x1 - 130.0
        } else {
            line_from + (x1 - line_from) * 0.8
        };
        let ly = r.y + 3.0 * ts;
        let steps = ((line_to - line_from) / 4.0).max(0.0) as usize;
        for j in 0..steps {
            let u = j as f32 / steps.max(1) as f32;
            let fade = if chord.is_some() || listening { 1.0 } else { (1.0 - u).powf(1.4) };
            let la = (0.22 + 0.45 * focus) * fade * ra * col_a;
            // the pointer pulls the dots of the line toward it a little
            let (mx, my) = self.ui.mouse();
            let x = line_from + (line_to - line_from) * u;
            let pull = if resp.hovered { (1.0 - ((mx - x).abs() / 60.0).min(1.0)) * (my - ly).clamp(-3.0, 3.0) } else { 0.0 };
            self.gd(g, x, ly + pull, 0.5, ui::with_alpha(ui::mix(pal.dim, pal.ink, focus), la), idx * 997 + j as u64);
        }
        if listening {
            // the capsules have shattered into a cloud of shivering dust, waiting
            for j in 0..46 {
                let h1 = anim::hash01(id ^ j);
                let h2 = anim::hash01(id ^ (j << 9));
                let x = x1 - 120.0 + h1 * 118.0 + (t * 37.0 + j as f32).sin() * 1.4 + jolt;
                let y = cy + 10.0 + (h2 - 0.5) * 12.0 + (t * 29.0 + j as f32 * 1.3).cos() * 1.2;
                self.gd(g, x, y, 0.55, ui::with_alpha(pal.ink, (0.35 + 0.5 * h2) * ra * col_a), id ^ (j * 13));
            }
            self.ui.wants_frame = true;
        } else {
            // blown away to the right after a cancelled listen
            if let Some((ba, bany, when)) = s.blown {
                let u = t - when;
                if ba == a && bany == anywhere && u < 0.5 {
                    for j in 0..46 {
                        let h1 = anim::hash01(id ^ j);
                        let h2 = anim::hash01(id ^ (j << 9));
                        let x = x1 - 120.0 + h1 * 118.0 + u * u * 900.0 * (0.4 + h2);
                        let y = cy + 10.0 + (h2 - 0.5) * 12.0 - u * 20.0 * h1;
                        self.ui.circle(x, y, 0.55, ui::with_alpha(pal.ink, (1.0 - u / 0.5) * 0.6 * ra));
                    }
                    self.ui.wants_frame = true;
                }
            }
            // the capsules pop into place one after another when they (re)form
            let formed = s.formed.iter().rev().find(|f| f.0 == a && f.1 == anywhere).map(|f| f.2);
            let mut x = x1;
            let n = caps.len();
            for (i, c) in caps.iter().enumerate().rev() {
                let k = n - 1 - i;
                let sc = match formed {
                    Some(f) if !g.still => anim::spring_step(t - f - k as f32 * 0.07, 16.0, 0.42).max(0.0),
                    _ => 1.0,
                };
                if sc < 1.0 || formed.map(|f| t - f < 0.8).unwrap_or(false) {
                    self.ui.wants_frame = true;
                }
                let w = self.capsule(g, c, x + shiver * (if i == n - 1 { 1.0 } else { 0.6 }), cy, i == n - 1, matte, ra * col_a, sc, id ^ (i as u64 * 1013));
                x -= w + gap;
            }
        }
        let hov = if resp.hovered && !listening { clash.map(|o| (o, (caps_left + caps_w * 0.5, cy))) } else { None };
        (name_end, hov)
    }

    /// Your figure, larger, with four rings of dust turning around it, one for each
    /// status. The chosen ring is dense and bright; hover one to see its name, click to
    /// choose it.
    /// Returns how far down it reaches.
    fn status_rings(&mut self, g: &G, x0: f32, y_top: f32, width: f32, age: f32) -> f32 {
        let pal = self.ui.pal;
        let ts = self.ts();
        let t = self.time;
        let (_, h) = self.logical();
        let k = ((g.foot - y_top - 40.0) / 230.0).clamp(0.55, 1.15);
        let cx = x0 + width * 0.35;
        let ground = (y_top + 215.0 * k).min(h - 40.0);
        let a = anim::smoothstep(0.15, 0.6, age) * self.gtext_a(g).max(if g.fall > 0.0 { 1.0 - g.fall * 2.0 } else { 0.0 });
        if a <= 0.01 {
            return ground + 12.0;
        }
        let chest = self.figure_portrait((cx, ground), k, a);
        let me = self.store.me().presence;
        let rings = [(Presence::Online, 1.0f32), (Presence::Idle, 1.32), (Presence::Dnd, 1.64), (Presence::Offline, 1.96)];
        let (mx, my) = self.ui.mouse();
        let mut picked = None;
        // which ring the pointer is on, if any: the one whose line it is nearest
        let geo = |i: usize, sc: f32| -> (f32, f32, f32, f32) { (34.0 * k * sc, 9.0 * k * sc, 0.12 - 0.06 * i as f32, chest.1 + 6.0 * k - i as f32 * 3.0 * k) };
        let mut nearest = None;
        let mut best = 0.18f32;
        for (i, (_, sc)) in rings.iter().enumerate() {
            let (rx, ry, tilt, cy) = geo(i, *sc);
            let (dx, dy) = (mx - cx, my - cy);
            let (ux, uy) = (dx * tilt.cos() + dy * tilt.sin(), -dx * tilt.sin() + dy * tilt.cos());
            let e = ((ux / rx).powi(2) + (uy / ry).powi(2)).sqrt();
            if (e - 1.0).abs() < best && dy.abs() < ry + 14.0 {
                best = (e - 1.0).abs();
                nearest = Some(i);
            }
        }
        let (orx, ory, _, ocy) = geo(3, 1.96);
        let area = Rect::new(cx - orx - 6.0, ocy - ory - 16.0, orx * 2.0 + 12.0, ory * 2.0 + 40.0);
        let resp = if g.fall <= 0.0 && nearest.is_some() { self.ui.interact(ui::id("garden-rings"), area, CursorIcon::Hand) } else { ui::Resp::default() };
        for (i, (p, sc)) in rings.iter().enumerate() {
            let (rx, ry, tilt, cy) = geo(i, *sc);
            let sel = *p == me;
            let near = nearest == Some(i);
            let id = ui::id2(ui::id("garden-ring"), i as u64);
            let hover = {
                let dt = self.ui.dt;
                let an = self.ui.anim(id);
                (an.hover.omega, an.hover.zeta) = anim::HOVER;
                an.hover.set(if near { 1.0 } else { 0.0 });
                an.hover.update(dt);
                an.hover.pos
            };
            if near && resp.clicked {
                picked = Some(*p);
            }
            let n = if sel { 150 } else { 70 };
            let spin = if g.still { 0.0 } else { t * (0.18 + 0.07 * i as f32) * if i % 2 == 0 { 1.0 } else { -1.0 } };
            for j in 0..n {
                let ang = j as f32 / n as f32 * TAU + spin;
                let (ex, ey) = (rx * ang.cos(), ry * ang.sin());
                let (x, y) = (cx + ex * tilt.cos() - ey * tilt.sin(), cy + ex * tilt.sin() + ey * tilt.cos());
                let front = ang.sin() > 0.0;
                let lit = if sel { 1.0 } else { 0.35 * hover };
                let al = (if sel { 0.85 } else { 0.5 } + 0.35 * hover) * if front { 1.0 } else { 0.5 } * a;
                // the gap in do not disturb's ring, the dashes of invisible
                if (*p == Presence::Offline && j % 3 == 0) || (*p == Presence::Dnd && (ang.cos() < -0.85)) {
                    continue;
                }
                self.gd(g, x, y, if sel { 0.62 } else { 0.58 }, ui::with_alpha(ui::mix(pal.particle, pal.ink, lit), al), 5000 + i as u64 * 400 + j as u64);
            }
            if hover > 0.01 || sel {
                let name = if *p == Presence::Offline { "invisible" } else { p.label() };
                let na = hover.max(if sel { 0.55 } else { 0.0 }) * a;
                let st = Style::new(Font::Regular, 12.0 * ts, ui::with_alpha(if sel { pal.ink } else { pal.text }, na));
                let (lx, ly) = (cx + rx * tilt.cos() + 10.0, cy + rx * tilt.sin() - 8.0 * ts);
                self.ui.label(name, lx, ly, st, TextFx::None);
            }
        }
        if let Some(p) = picked {
            self.set_presence(p);
        }
        ground + 12.0
    }
}
