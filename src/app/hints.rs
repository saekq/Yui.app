//! Teaching by showing. The things you use in Yui have no names on them, so they
//! teach themselves:
//!
//! - Resting the pointer on one (the star, the face, the side of the head, the
//!   volume stalk, the foot of the trunk, a mention's star) lets a tiny label fall
//!   into place beside it out of a little falling dust: what it does, in a few words.
//!   It drifts apart again when the pointer leaves.
//! - Down by the foot of the trunk, a pickaxe gathers out of dust in the hand, with
//!   "hold to fell the tree" beside it: that is how Yui is closed (fell.rs).
//! - Left alone for a while, the star over your figure breathes: a slow swell of
//!   light every few seconds, so the world is never quite still.
//!
//! (The volume stalk's own sap and lean live with the stalk, in corner.rs.)

use super::App;
use crate::anim;
use crate::font::Font;
use crate::text::{self, Style};
use crate::ui::{self, Rect, TextFx};

/// Hover this long before a label falls into place.
const DELAY: f32 = 0.3;

#[derive(Default)]
pub struct Hints {
    /// What is under the pointer and since when.
    over: Option<(u64, f32)>,
    /// The label on show: its text, the rect of what it names, when it came, and when
    /// it began to go.
    label: Option<(String, Rect, f32, Option<f32>)>,
    /// When the pointer last moved (for the star's breathing).
    still_since: f32,
    last_mouse: (f32, f32),
    /// Labels for things made this frame that the list below does not know (a
    /// mention's star): (their id, what to say).
    pub extra: Vec<(u64, String)>,
}

impl App {
    /// What a hovered thing does, in a few words (None: it names itself already).
    fn hint_for(&self, id: u64) -> Option<String> {
        let me_muted = self.voice.muted;
        let deaf = self.voice.deafened;
        let s = if id == ui::id("corner-cog") {
            "click for settings, hold to sleep"
        } else if id == ui::id("corner-mouth") {
            if me_muted {
                "click to unmute"
            } else {
                "click to mute"
            }
        } else if id == ui::id("corner-ears") {
            if deaf {
                "click to hear again"
            } else {
                "click to deafen"
            }
        } else if id == ui::id("corner-volume") {
            "drag to adjust volume, click to mute"
        } else if id == ui::id("corner-body") {
            "carry me into a voice room"
        } else if id == ui::id("composer-attach") {
            "attach a file"
        } else if id == ui::id("composer-emoji") {
            "emoji and stickers"
        } else if id == ui::id("composer-send") {
            "send"
        } else if let Some((_, s)) = self.hints.extra.iter().find(|e| e.0 == id) {
            return Some(s.clone());
        } else {
            return None;
        };
        Some(s.to_string())
    }

    /// Every frame, near the end: the label and the star's breath.
    pub(super) fn hints_ui(&mut self) {
        let t = self.time;
        let still = self.motion() <= 0.0 || self.store.settings.reduced_motion;
        let (mx, my) = self.ui.mouse();
        if (mx - self.hints.last_mouse.0).abs() + (my - self.hints.last_mouse.1).abs() > 0.5 {
            self.hints.still_since = t;
            self.hints.last_mouse = (mx, my);
        }
        // ---- the label for what the pointer rests on
        let hot = self.ui.hot.filter(|_| self.ui.input.mouse_in && !self.ui.input.down[0]);
        let text = hot.and_then(|id| self.hint_for(id).map(|s| (id, s)));
        match (&text, self.hints.over) {
            (Some((id, _)), Some((cur, _))) if *id == cur => {}
            (Some((id, _)), _) => self.hints.over = Some((*id, t)),
            (None, _) => self.hints.over = None,
        }
        let rect = self.ui.hot_rect;
        if let (Some((_, s)), Some((_, since)), Some(r)) = (&text, self.hints.over, rect) {
            if t - since >= DELAY {
                let same = self.hints.label.as_ref().map_or(false, |l| &l.0 == s && l.3.is_none());
                if !same {
                    self.hints.label = Some((s.clone(), r, t, None));
                } else if let Some(l) = self.hints.label.as_mut() {
                    l.1 = r;
                }
            } else {
                self.ui.wants_frame = true;
            }
        } else if let Some(l) = self.hints.label.as_mut() {
            if l.3.is_none() {
                l.3 = Some(t);
            }
        }
        if let Some((s, r, born, gone)) = self.hints.label.clone() {
            if gone.map_or(false, |g| t - g > 0.35) {
                self.hints.label = None;
            } else {
                self.draw_hint(&s, r, t - born, gone.map(|g| t - g), still);
            }
        }
        self.hints.extra.clear();
        // ---- left alone, the star over the figure breathes
        if !still && self.awake() && t - self.hints.still_since > 5.0 {
            let ph = ((t - self.hints.still_since - 5.0) / 5.5).fract();
            let k = (ph * std::f32::consts::PI / 0.35).sin().max(0.0) * (ph < 0.35) as u8 as f32;
            if k > 0.0 {
                let (sx, sy) = self.figure_star_rest();
                let pal = self.ui.pal;
                self.ui.glow(sx, sy, 16.0 + 6.0 * k, ui::with_alpha(pal.ink, 0.13 * k));
            }
            self.ui.wants_frame = true;
        }
    }

    /// A tiny label beside what it names, falling into place out of dust; `gone` is
    /// how long ago it began to leave (its letters drift down and apart).
    fn draw_hint(&mut self, s: &str, r: Rect, age: f32, gone: Option<f32>, still: bool) {
        let pal = self.ui.pal;
        let ts = self.ts();
        let (w, h) = self.logical();
        let st = Style::new(Font::Regular, 10.5 * ts.max(1.0), ui::with_alpha(pal.text, 0.86));
        let l = text::layout_plain(&mut self.ui.fonts, s, st, f32::INFINITY, 0.0);
        // beside small things, on the side with room; above tall or wide ones; and
        // up out of the grass for things down by the ground
        let right_room = w - r.right();
        let small = r.w < 160.0 && r.h < 80.0;
        let low = r.bottom() > h - 70.0;
        let (x, y) = if low && small {
            if right_room > l.w + 24.0 {
                (r.right() + 8.0, r.y - 26.0 * ts)
            } else {
                (r.x - 8.0 - l.w, r.y - 26.0 * ts)
            }
        } else if small && right_room > l.w + 24.0 {
            (r.right() + 10.0, r.cy() - 7.0 * ts)
        } else if small && r.x > l.w + 24.0 {
            (r.x - 10.0 - l.w, r.cy() - 7.0 * ts)
        } else {
            ((r.cx() - l.w * 0.5).clamp(8.0, w - l.w - 8.0), (r.y - 22.0 * ts).max(8.0))
        };
        let y = y.min(h - 20.0);
        // a soft dark pill behind it, so it reads over leaves, grass and the figure
        let a_in = if still { 1.0 } else { anim::smoothstep(0.0, 0.25, age) };
        let a_out = gone.map_or(1.0, |g| 1.0 - (g / 0.35).clamp(0.0, 1.0));
        let a = a_in * a_out;
        let pill = Rect::new(x - 7.0, y - 3.0, l.w + 14.0, 17.0 * ts.max(1.0));
        self.ui.rect(pill, ui::with_alpha(pal.bg, 0.82 * a), pill.h * 0.5);
        let t = self.time;
        self.ui.text_ex(&l, x, y, a, TextFx::None, |g| {
            if still {
                return None;
            }
            let h1 = anim::hash01(g.idx as u64 ^ 0x417);
            let h2 = anim::hash01(g.idx as u64 ^ 0x9a1);
            // each letter falls in from a little above, out of the dust, and settles
            let ti = age - h1 * 0.16;
            let k = anim::ease_out_cubic((ti / 0.3).clamp(0.0, 1.0));
            let mut dy = -(1.0 - k) * 12.0;
            let mut dx = (1.0 - k) * (h2 - 0.5) * 6.0;
            let mut am = anim::smoothstep(0.0, 0.1, ti);
            if let Some(gn) = gone {
                // leaving: the letters sink and drift apart
                dy += gn * gn * 60.0 * (0.6 + h1);
                dx += (h2 - 0.5) * gn * 20.0;
                am *= 1.0 - (gn / 0.35).clamp(0.0, 1.0);
            }
            let _ = t;
            Some((dx, dy, 1.0, am))
        });
        // the dust it falls out of
        if !still && age < 0.45 && gone.is_none() {
            for j in 0..14u64 {
                let h1 = anim::hash01(j ^ 0x33);
                let h2 = anim::hash01(j ^ 0x71);
                let u = ((age - h1 * 0.15) / 0.4).clamp(0.0, 1.0);
                if u <= 0.0 || u >= 1.0 {
                    continue;
                }
                let px = x + h2 * l.w;
                let py = y - 14.0 + u * 26.0;
                self.ui.circle(px, py, 0.5, ui::with_alpha(pal.ink, 0.6 * (1.0 - u)));
            }
        }
        if age < 0.6 || gone.is_some() {
            self.ui.wants_frame = true;
        }
    }
}
