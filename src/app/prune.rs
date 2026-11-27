//! Pruning: a keeper takes a message away. Its letters break into dust where they
//! stand, a small pair of shears made of dots forms beside it and snips the air, and
//! the dust is drawn into the cut as if into the dark behind it. Then the gap closes.

use super::App;
use crate::anim;
use crate::model::Id;
use crate::ui::{self, Rect};
use std::collections::HashMap;

const TAU: f32 = std::f32::consts::TAU;
/// How long it all takes (the message is gone when it ends).
pub const PRUNE_LEN: f32 = 1.05;
/// When the blades meet.
const SNIP: f32 = 0.46;

pub struct PruneFx {
    born: f32,
    /// The letters as dots, on screen as they were when the cut came (and the frame
    /// they were taken in: a message of several blocks adds each in that frame).
    dots: Option<(f32, Vec<(f32, f32, f32)>)>,
    rect: Option<Rect>,
}

#[derive(Default)]
pub struct Prunes {
    map: HashMap<(Id, Id), PruneFx>,
}

impl Prunes {
    pub fn active(&self, ch: Id, msg: Id) -> bool {
        self.map.contains_key(&(ch, msg))
    }

    /// Whether the letters drawn now should be taken as dust.
    pub fn wants_dots(&self, ch: Id, msg: Id, now: f32) -> bool {
        self.map.get(&(ch, msg)).map_or(false, |p| p.dots.as_ref().map_or(true, |d| d.0 == now))
    }

    pub fn add_dots(&mut self, ch: Id, msg: Id, now: f32, mut dots: Vec<(f32, f32, f32)>) {
        if let Some(p) = self.map.get_mut(&(ch, msg)) {
            match p.dots.as_mut() {
                Some(d) if d.0 == now => d.1.append(&mut dots),
                None => p.dots = Some((now, dots)),
                _ => {}
            }
        }
    }
}

impl App {
    /// A keeper's cut: the message goes the pruned way where it can be seen (and
    /// simply goes where it can't, or with motion off).
    pub(super) fn prune_message(&mut self, ch: Id, msg: Id) {
        let visible = self.current_channel() == Some(ch) || self.thread.as_ref().map_or(false, |t| t.ch == ch);
        if self.motion() > 0.01 && !self.store.settings.reduced_motion && visible && !self.prunes.map.contains_key(&(ch, msg)) {
            self.prunes.map.insert((ch, msg), PruneFx { born: self.time, dots: None, rect: None });
        }
        self.dissolve_message(ch, msg, false);
    }

    pub(super) fn pruning(&self, ch: Id, msg: Id) -> bool {
        self.prunes.active(ch, msg)
    }

    /// Every frame, over the conversation: the dust, the shears, the cut.
    pub(super) fn prune_ui(&mut self) {
        if self.prunes.map.is_empty() {
            return;
        }
        let t = self.time;
        let pal = self.ui.pal;
        let keys: Vec<(Id, Id)> = self.prunes.map.keys().copied().collect();
        for key in keys {
            let rect_now = self.tend.msg_rects.iter().find(|r| r.0 == key.0 && r.1 == key.1).map(|r| r.2);
            let Some(fx) = self.prunes.map.get_mut(&key) else { continue };
            if fx.rect.is_none() {
                fx.rect = rect_now;
            }
            let age = t - fx.born;
            if age > PRUNE_LEN + 0.15 {
                self.prunes.map.remove(&key);
                continue;
            }
            let Some(r) = fx.rect else { continue };
            let dots = fx.dots.as_ref().map(|d| d.1.clone()).unwrap_or_default();
            self.ui.wants_frame = true;
            // the cut: just past the end of the words, level with their middle
            let right = dots.iter().map(|d| d.0).fold(r.x + 70.0, f32::max);
            let cy = if dots.is_empty() { r.cy() } else { dots.iter().map(|d| d.1).sum::<f32>() / dots.len() as f32 };
            let cut = ((right + 22.0).min(r.right() - 14.0), cy);
            let far = dots.iter().map(|d| (d.0 - cut.0).hypot(d.1 - cut.1)).fold(1.0f32, f32::max);
            // 1. the letters break into dust where they stood, a shiver and a little
            //    burst apart; 2. drawn into the cut, the nearest first, faster and
            //    faster, turning round it as they go
            for (i, d) in dots.iter().enumerate() {
                let h1 = anim::hash01(i as u64 ^ key.1);
                let h2 = anim::hash01((i as u64).wrapping_mul(7) ^ key.1 ^ 0x5157);
                let ang = h1 * TAU;
                let burst = anim::ease_out_cubic((age / 0.3).clamp(0.0, 1.0)) * (1.5 + 5.0 * h2);
                let shiver = if age < 0.4 { (t * 50.0 + i as f32).sin() * 0.4 } else { 0.0 };
                let (bx, by) = (d.0 + ang.cos() * burst + shiver, d.1 + ang.sin() * burst * 0.7 - burst * 0.25);
                let near = (d.0 - cut.0).hypot(d.1 - cut.1) / far;
                let start = SNIP - 0.04 + 0.26 * near + 0.06 * h2;
                let u = ((age - start) / 0.3).clamp(0.0, 1.0);
                let e = u * u * u;
                let (vx, vy) = (cut.0 - bx, cut.1 - by);
                let len = vx.hypot(vy).max(1.0);
                let swirl = (1.0 - u) * u * 4.0 * 12.0 * (h2 - 0.5);
                let (px, py) = (bx + vx * e - vy / len * swirl, by + vy * e + vx / len * swirl);
                let a = (1.0 - e) * (0.5 + 0.5 * d.2) * (age / 0.05).min(1.0);
                if a > 0.01 {
                    self.ui.circle(px, py, 0.55 + 0.25 * (1.0 - e), ui::with_alpha(pal.ink, a));
                }
            }
            // the shears form beside the words, open, and snip the air at the cut
            let form = anim::smoothstep(0.06, 0.26, age);
            let close = anim::ease_in_out(((age - SNIP + 0.1) / 0.1).clamp(0.0, 1.0));
            let gone = 1.0 - anim::smoothstep(0.62, 0.9, age);
            let open = 0.46 * (1.0 - close);
            let recoil = if age > SNIP { (1.0 - ((age - SNIP) / 0.12).min(1.0)) * 2.0 } else { 0.0 };
            draw_shears(self, cut.0 + 16.0 + recoil, cut.1, open, form * gone, 1.0);
            // the spark where the blades meet
            if age > SNIP && age < SNIP + 0.25 {
                let u = (age - SNIP) / 0.25;
                for j in 0..10 {
                    let a = j as f32 / 10.0 * TAU;
                    let rr = 2.0 + 10.0 * anim::ease_out_cubic(u);
                    self.ui.circle(cut.0 + a.cos() * rr, cut.1 + a.sin() * rr * 0.7, 0.6, ui::with_alpha(pal.ink, 0.9 * (1.0 - u)));
                }
                self.ui.glow(cut.0, cut.1, 9.0, ui::with_alpha(pal.ink, 0.35 * (1.0 - u)));
            }
            // the dark the dust goes into: it opens at the cut and closes behind it
            let void = anim::smoothstep(SNIP - 0.05, SNIP + 0.1, age) * (1.0 - anim::smoothstep(PRUNE_LEN - 0.2, PRUNE_LEN, age));
            if void > 0.01 {
                self.ui.glow(cut.0, cut.1, 8.0 * void, ui::with_alpha(pal.bg, 0.9 * void));
                for j in 0..12 {
                    let a = j as f32 / 12.0 * TAU - age * 9.0;
                    let rr = 6.0 * void * (0.6 + 0.4 * ((age * 13.0 + j as f32).sin() * 0.5 + 0.5));
                    self.ui.circle(cut.0 + a.cos() * rr, cut.1 + a.sin() * rr, 0.5, ui::with_alpha(pal.soft, 0.6 * void));
                }
            }
            // a last glint as it closes
            let shut = ((age - (PRUNE_LEN - 0.12)) / 0.12).clamp(0.0, 1.0);
            if shut > 0.0 && shut < 1.0 {
                self.ui.circle(cut.0, cut.1, 1.2 * (1.0 - shut) + 0.4, ui::with_alpha(pal.ink, 1.0 - shut));
            }
        }
    }
}

/// A small pair of shears of dots: two blades crossing at a pivot, open by `open`
/// (radians either side), pointing left, their rings to the right.
pub fn draw_shears(app: &mut App, px: f32, py: f32, open: f32, alpha: f32, scale: f32) {
    if alpha <= 0.01 {
        return;
    }
    let pal = app.ui.pal;
    let col = ui::with_alpha(pal.ink, alpha);
    for side in [-1.0f32, 1.0] {
        let a = std::f32::consts::PI + side * open;
        // the blade: thick at the pivot, coming to a point
        for j in 0..12 {
            let u = j as f32 / 11.0;
            let w = (1.0 - u) * 1.1;
            let (bx, by) = (px + a.cos() * 15.0 * u * scale, py + a.sin() * 15.0 * u * scale);
            app.ui.circle(bx, by, (0.45 + 0.35 * w) * scale, col);
            if w > 0.4 {
                let (nx, ny) = (-a.sin(), a.cos());
                app.ui.circle(bx + nx * side * w * scale, by + ny * side * w * scale, 0.4 * scale, ui::with_alpha(pal.soft, alpha * 0.8));
            }
        }
        // the handle and its ring, crossed over to the other side
        let h = side * open * 1.3;
        let (hx, hy) = (px + h.cos() * 7.0 * scale, py - side * 4.5 * scale + h.sin() * 2.0 * scale);
        for j in 0..10 {
            let b = j as f32 / 10.0 * TAU;
            app.ui.circle(hx + 3.0 * scale + b.cos() * 3.2 * scale, hy + b.sin() * 2.4 * scale, 0.45 * scale, col);
        }
        for j in 0..4 {
            let u = j as f32 / 4.0;
            app.ui.circle(px + (hx - px) * u, py + (hy - py) * u, 0.5 * scale, col);
        }
    }
    app.ui.circle(px, py, 0.9 * scale, col);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cut_takes_its_letters_once() {
        let mut p = Prunes::default();
        p.map.insert((1, 2), PruneFx { born: 0.0, dots: None, rect: None });
        assert!(p.wants_dots(1, 2, 0.5));
        p.add_dots(1, 2, 0.5, vec![(0.0, 0.0, 1.0)]);
        // another block of the same message, drawn in the same frame
        assert!(p.wants_dots(1, 2, 0.5));
        p.add_dots(1, 2, 0.5, vec![(1.0, 0.0, 1.0)]);
        // later frames add nothing
        assert!(!p.wants_dots(1, 2, 0.6));
        p.add_dots(1, 2, 0.6, vec![(2.0, 0.0, 1.0)]);
        assert_eq!(p.map[&(1, 2)].dots.as_ref().map(|d| d.1.len()), Some(2));
        assert!(!p.wants_dots(3, 4, 0.5));
    }
}
