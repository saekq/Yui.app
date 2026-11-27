//! The Ghost HUD: for when a game fills the screen. Alt+Y (from anywhere) puts a tiny,
//! see-through cluster of dots in the top left corner of the screen: only the
//! lanterns of the people in your call, nothing else. Someone speaking makes their
//! lantern pulse and tremble. Rest the pointer on one for the name; drag it up or
//! down for their volume, click it to mute them for you. When nobody speaks and
//! nobody touches it, it fades away almost to nothing.
//!
//! It is a separate small window drawn here, dot by dot, on the processor (no hooks
//! into the game, so nothing an anti-cheat would mind), redrawn at most thirty times
//! a second and only while it is showing.

use super::App;
use crate::anim;
use crate::font::Font;
use crate::model::Id;
use crate::platform::Host;

const CELL: f32 = 38.0;
const H: f32 = 74.0;

#[derive(Default)]
pub struct HudState {
    pub on: bool,
    /// Asked to show or hide (its key), done where the host is at hand.
    pub toggle: bool,
    shown: bool,
    last_draw: f32,
    /// Someone spoke or the pointer was on it, last.
    active_at: f32,
    fade: f32,
    hover: Option<(f32, f32)>,
    drag: Option<(Id, f32, f32, bool)>,
}

impl HudState {
    /// On and showing over the screen.
    pub fn live(&self) -> bool {
        self.on && self.shown
    }
}

/// A picture to draw into: premultiplied BGRA.
struct Canvas {
    w: usize,
    h: usize,
    px: Vec<u8>,
}

impl Canvas {
    /// A soft round dot (light over what is there).
    fn dot(&mut self, x: f32, y: f32, r: f32, lum: f32, a: f32) {
        let (x0, x1) = ((x - r - 1.0).floor().max(0.0) as usize, ((x + r + 1.0).ceil() as usize).min(self.w));
        let (y0, y1) = ((y - r - 1.0).floor().max(0.0) as usize, ((y + r + 1.0).ceil() as usize).min(self.h));
        for py in y0..y1 {
            for px in x0..x1 {
                let d = ((px as f32 + 0.5 - x).powi(2) + (py as f32 + 0.5 - y).powi(2)).sqrt();
                let cover = (r + 0.5 - d).clamp(0.0, 1.0) * a;
                if cover <= 0.0 {
                    continue;
                }
                let i = (py * self.w + px) * 4;
                let src = (lum * 255.0 * cover) as u32;
                let sa = (cover * 255.0) as u32;
                // premultiplied "over"
                let da = self.px[i + 3] as u32;
                for c in 0..3 {
                    let d = self.px[i + c] as u32;
                    self.px[i + c] = (src + d * (255 - sa) / 255).min(255) as u8;
                }
                self.px[i + 3] = (sa + da * (255 - sa) / 255).min(255) as u8;
            }
        }
    }

    /// A dark halo (so the dots read over a bright game).
    fn shade(&mut self, x: f32, y: f32, r: f32, a: f32) {
        let (x0, x1) = ((x - r).floor().max(0.0) as usize, ((x + r).ceil() as usize).min(self.w));
        let (y0, y1) = ((y - r).floor().max(0.0) as usize, ((y + r).ceil() as usize).min(self.h));
        for py in y0..y1 {
            for px in x0..x1 {
                let d = ((px as f32 + 0.5 - x).powi(2) + (py as f32 + 0.5 - y).powi(2)).sqrt() / r;
                if d >= 1.0 {
                    continue;
                }
                let sa = ((1.0 - d * d) * a * 255.0) as u32;
                let i = (py * self.w + px) * 4;
                let da = self.px[i + 3] as u32;
                for c in 0..3 {
                    let v = self.px[i + c] as u32;
                    self.px[i + c] = (8 * sa / 255 + v * (255 - sa) / 255) as u8;
                }
                self.px[i + 3] = (sa + da * (255 - sa) / 255).min(255) as u8;
            }
        }
    }
}

impl App {
    pub(super) fn toggle_hud(&mut self, host: &mut dyn Host) {
        if !host.hud_supported() {
            self.toast_note("the ghost hud is for Windows");
            return;
        }
        self.hud.on = !self.hud.on;
        self.hud.active_at = self.time;
        if !self.hud.on {
            host.hud(None);
            self.hud.shown = false;
        } else if self.voice.channel.is_none() {
            self.toast_note("the ghost hud shows your call: join a voice room");
        }
    }

    /// Every frame: the HUD's picture (when it changed) and what was done on it.
    pub(super) fn tend_hud(&mut self, host: &mut dyn Host, dt: f32) {
        if std::mem::take(&mut self.hud.toggle) {
            self.toggle_hud(host);
        }
        if !self.hud.on {
            return;
        }
        let t = self.time;
        let dt = dt.min(0.1);
        let scale = self.scale.max(1.0);
        let parts: Vec<(Id, f32)> = self.voice.participants.iter().filter(|p| !p.leaving).map(|p| (p.user, p.amp)).collect();
        if self.voice.channel.is_none() || parts.is_empty() {
            if self.hud.shown {
                host.hud(None);
                self.hud.shown = false;
            }
            return;
        }
        let me = self.store.me;
        let n = parts.len().min(12);
        let w = ((CELL * n as f32 + 16.0) * scale).ceil() as usize;
        let h = (H * scale).ceil() as usize;
        // what was done on it
        for (kind, x, y) in host.hud_events() {
            let (x, y) = (x as f32 / scale, y as f32 / scale);
            let at = ((x - 8.0) / CELL).floor();
            let who = if at >= 0.0 && (at as usize) < n { Some(parts[at as usize].0) } else { None };
            match kind {
                0 => {
                    if let Some(u) = who {
                        self.hud.drag = Some((u, y, self.user_volume(u), false));
                    }
                    self.hud.hover = Some((x, y));
                }
                1 => {
                    self.hud.hover = Some((x, y));
                    if let Some((u, y0, v0, _)) = self.hud.drag {
                        let moved = (y - y0).abs() > 3.0;
                        if moved && u != me {
                            self.set_user_volume(u, (v0 + (y0 - y) / 40.0).clamp(0.0, 2.0));
                        }
                        if let Some(d) = self.hud.drag.as_mut() {
                            d.3 |= moved;
                        }
                    }
                }
                2 => {
                    if let Some((u, _, _, moved)) = self.hud.drag.take() {
                        if !moved && u != me {
                            self.toggle_user_mute(u);
                        }
                    }
                }
                _ => self.hud.hover = None,
            }
            self.hud.active_at = t;
        }
        let speaking = parts.iter().any(|p| p.1 > 0.12);
        if speaking || self.hud.hover.is_some() {
            self.hud.active_at = t;
        }
        // nobody speaking, nobody touching it: it fades almost to nothing
        let want = if t - self.hud.active_at < 4.0 { 1.0 } else { 0.0 };
        self.hud.fade += (want - self.hud.fade) * (1.0 - (-dt * 3.0).exp());
        if t - self.hud.last_draw < 1.0 / 30.0 && self.hud.shown {
            return;
        }
        self.hud.last_draw = t;
        let mut c = Canvas { w, h, px: vec![0; w * h * 4] };
        let vis = 0.06 + 0.94 * self.hud.fade;
        for (i, &(u, amp)) in parts.iter().take(n).enumerate() {
            let cx = (8.0 + CELL * (i as f32 + 0.5)) * scale;
            let cy = 24.0 * scale;
            let vol = self.user_volume(u);
            let muted = self.store.settings.user_muted.contains(&u) || (u == me && (self.voice.muted || self.voice.deafened));
            c.shade(cx, cy + 6.0 * scale, 17.0 * scale, 0.35 * vis);
            // the lantern: a teardrop of dots, its core lit by the voice
            let pulse = 1.0 + 0.25 * amp;
            let jit = amp * 1.4 * scale;
            for j in 0..54u64 {
                let h1 = anim::hash01(u.wrapping_mul(31) ^ j);
                let h2 = anim::hash01(u.wrapping_mul(17) ^ (j << 8));
                let h3 = anim::hash01(u.wrapping_mul(13) ^ (j << 16));
                let v = h1.powf(0.7);
                let prof = (std::f32::consts::PI * v.powf(0.8)).sin().max(0.0) * (0.35 + 0.65 * v);
                let a = h2 * std::f32::consts::TAU;
                let rr = h3.sqrt();
                let (dx, dy) = (a.cos() * prof * rr * 6.0 * scale * pulse, (v * 14.0 - 4.0) * scale * pulse);
                let shake = if jit > 0.0 { ((t * 43.0 + j as f32 * 1.7).sin() * jit, (t * 37.0 + j as f32).cos() * jit * 0.6) } else { (0.0, 0.0) };
                let core = 1.0 - rr;
                let lum = if muted { 0.45 } else { 0.55 + 0.45 * core };
                let al = (0.35 + 0.65 * core) * (0.5 + 0.5 * vol.min(1.5) / 1.5) * if muted { 0.45 } else { 1.0 } * (1.0 + amp * core).min(1.4);
                c.dot(cx + dx + shake.0, cy + dy + shake.1, (0.55 + 0.35 * core) * scale, lum, (al * vis).min(1.0));
            }
            // its thread up to the top edge
            for j in 0..6 {
                c.dot(cx, cy - 6.0 * scale - j as f32 * 2.2 * scale, 0.5 * scale, 0.7, 0.4 * vis);
            }
        }
        // the name of the one under the pointer (or being dragged), and its volume
        let pointed = self.hud.drag.map(|d| d.0).or_else(|| {
            self.hud.hover.and_then(|(x, _)| {
                let at = ((x - 8.0) / CELL).floor();
                (at >= 0.0 && (at as usize) < n).then(|| parts[at as usize].0)
            })
        });
        if let Some(u) = pointed {
            let name = if u == me { self.store.me().name.clone() } else { self.store.user(u).name.clone() };
            let label = if self.hud.drag.map_or(false, |d| d.3) { format!("{name} {:.0}%", self.user_volume(u) * 100.0) } else { name };
            let i = parts.iter().position(|p| p.0 == u).unwrap_or(0) as f32;
            let x0 = (8.0 + CELL * i) * scale;
            self.hud_text(&mut c, &label, x0, 58.0 * scale, 11.0 * scale, vis);
        }
        host.hud(Some((w as u32, h as u32, &c.px)));
        self.hud.shown = true;
    }

    /// Text into the HUD's picture, from the app's own glyphs.
    fn hud_text(&mut self, c: &mut Canvas, text: &str, x: f32, y: f32, size: f32, a: f32) {
        let mut pen = x;
        for ch in text.chars().take(40) {
            let gid = self.ui.fonts.gid(Font::Regular, ch);
            if let Some(g) = self.ui.fonts.glyph(Font::Regular, gid, size, 0) {
                let atlas = &self.ui.fonts.atlas;
                for gy in 0..g.h {
                    for gx in 0..g.w {
                        let cov = atlas.data[((g.y + gy) * atlas.size + g.x + gx) as usize] as f32 / 255.0;
                        if cov <= 0.02 {
                            continue;
                        }
                        let (px, py) = (pen as i32 + g.left + gx as i32, y as i32 - g.top + gy as i32);
                        if px < 0 || py < 0 || px as usize >= c.w || py as usize >= c.h {
                            continue;
                        }
                        let i = (py as usize * c.w + px as usize) * 4;
                        let sa = (cov * a * 255.0) as u32;
                        let da = c.px[i + 3] as u32;
                        for k in 0..3 {
                            let d = c.px[i + k] as u32;
                            c.px[i + k] = (sa * 235 / 255 + d * (255 - sa) / 255).min(255) as u8;
                        }
                        c.px[i + 3] = (sa + da * (255 - sa) / 255).min(255) as u8;
                    }
                }
            }
            pen += self.ui.fonts.advance(Font::Regular, gid, size);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Canvas;

    #[test]
    fn dots_land_premultiplied_and_inside() {
        let mut c = Canvas { w: 20, h: 20, px: vec![0; 20 * 20 * 4] };
        c.dot(10.0, 10.0, 2.0, 1.0, 1.0);
        c.dot(-5.0, 30.0, 3.0, 1.0, 1.0);
        let i = (10 * 20 + 10) * 4;
        assert_eq!(c.px[i + 3], 255);
        // premultiplied: no colour brighter than its alpha
        assert!(c.px.chunks(4).all(|p| p[0] <= p[3] && p[1] <= p[3] && p[2] <= p[3]));
        c.shade(10.0, 10.0, 6.0, 0.5);
        assert!(c.px.chunks(4).all(|p| p[0] <= p[3]));
    }
}
