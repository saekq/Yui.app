//! The stippled lock. While you are in a call, a small padlock of dots sits in the
//! grass by the foot of the tree. Closed, the call is end to end encrypted; click it
//! and its safety code rises above it in large figures (the twelve digits everyone in
//! the call should see alike: if they match, nobody sits in between). Open and dim,
//! the call is not encrypted. If anything that arrives fails its check (someone
//! tampering with the call, or a broken connection), the lock cracks and a grey mist
//! creeps in from the edges of the window until the call ends.
//!
//! It only ever says what the call's own keys say: there is no lock for text, which
//! is not end to end encrypted yet.

use super::App;
use crate::anim;
use crate::font::Font;
use crate::platform::CursorIcon;
use crate::text::Style;
use crate::ui::{self, Rect, TextFx};

#[derive(Default)]
pub struct LockState {
    /// The code shown above the lock (since when), or hidden.
    pub open_at: Option<f32>,
    /// When the lock cracked in this call (a failed check), for the mist.
    pub cracked_at: Option<f32>,
    last_call: Option<u64>,
}

impl App {
    /// Every frame: the lock in the grass while in a call, its code, and the mist.
    pub(super) fn lock_ui(&mut self) {
        let t = self.time;
        let pal = self.ui.pal;
        let still = self.motion() <= 0.0 || self.store.settings.reduced_motion;
        if self.voice.channel != self.lock.last_call {
            self.lock.last_call = self.voice.channel;
            self.lock.open_at = None;
            self.lock.cracked_at = None;
        }
        if self.voice.channel.is_none() || !self.tree_ready() || !self.awake() || self.fell_busy() {
            return;
        }
        let (code, ok, rejected) = match self.voice.crypto.as_ref() {
            Some(c) => (c.code.clone(), true, c.rejected),
            None => (String::new(), false, 0),
        };
        if rejected > 0 && self.lock.cracked_at.is_none() {
            self.lock.cracked_at = Some(t);
        }
        let cracked = self.lock.cracked_at.is_some();
        let (ox, _, _) = self.tree_xf();
        let alpha = self.tree_alpha() * (1.0 - self.dive());
        if alpha <= 0.05 {
            return;
        }
        let (lx, ly) = (ox - 46.0, self.ground_y() - 14.0);
        let id = ui::id("call-lock");
        let resp = self.ui.interact(id, Rect::new(lx - 13.0, ly - 18.0, 26.0, 30.0), CursorIcon::Hand);
        self.hints.extra.push((id, if ok { "this call's lock: click for its safety code".into() } else { "this call is not encrypted".into() }));
        if resp.clicked {
            self.lock.open_at = if self.lock.open_at.is_some() { None } else { Some(t) };
        }
        // a little dark round it so it reads in the grass
        self.ui.glow(lx, ly - 2.0, 20.0, ui::with_alpha(pal.bg, 0.7 * alpha));
        let lit = if ok && !cracked { 0.9 } else { 0.45 };
        let col = ui::with_alpha(ui::mix(pal.soft, pal.ink, if ok && !cracked { 0.8 } else { 0.2 } + 0.2 * resp.hover_t), lit * alpha);
        // the body: a block of dots
        for j in 0..7 {
            for i in 0..8 {
                let (x, y) = (lx - 6.3 + i as f32 * 1.8, ly - 4.0 + j as f32 * 1.7);
                // the keyhole
                if (i == 3 || i == 4) && (j == 2 || j == 3) {
                    continue;
                }
                self.ui.circle(x, y, 0.62, col);
            }
        }
        // the shackle: closed, or raised and turned aside when open
        let open = !ok;
        let (sx, rise) = if open { (3.2, 3.5) } else { (0.0, 0.0) };
        for j in 0..15 {
            let a = std::f32::consts::PI * (1.0 + j as f32 / 14.0);
            let (x, y) = (lx + sx + a.cos() * 4.6, ly - 5.0 - rise + a.sin() * 5.4);
            self.ui.circle(x, y, 0.6, col);
        }
        if cracked {
            // a crack across the body, and a little dust fallen from it
            let pts = [(-6.0, -3.5), (-2.5, -0.5), (-3.5, 1.5), (0.5, 3.5), (-0.5, 6.0)];
            for w in pts.windows(2) {
                self.ui.line(lx + w[0].0, ly + w[0].1, lx + w[1].0, ly + w[1].1, 1.0, ui::with_alpha(pal.bg, 0.95 * alpha));
            }
            for k in 0..5u64 {
                let h = anim::hash01(k ^ 0xc8);
                self.ui.circle(lx - 4.0 + h * 8.0, ly + 9.0 + anim::hash01(k ^ 0x1) * 2.0, 0.5, ui::with_alpha(pal.soft, 0.5 * alpha));
            }
            // the mist: grey fog creeping in from every edge, slowly breathing
            let (w, h) = self.logical();
            let k = if still { 1.0 } else { anim::smoothstep(0.0, 2.0, t - self.lock.cracked_at.unwrap_or(t)) * (0.8 + 0.2 * (t * 0.7).sin()) };
            let fog = ui::with_alpha(ui::mix(pal.bg, pal.soft, 0.4), 0.34 * k);
            for i in 0..8 {
                let u = i as f32 / 7.0;
                self.ui.glow(w * u, -30.0, 180.0, fog);
                self.ui.glow(w * u, h + 30.0, 180.0, fog);
                self.ui.glow(-30.0, h * u, 180.0, fog);
                self.ui.glow(w + 30.0, h * u, 180.0, fog);
            }
            if !still {
                self.ui.wants_frame = true;
            }
        }
        // ---- the code, risen above it
        let Some(at) = self.lock.open_at else { return };
        let age = t - at;
        let k = if still { 1.0 } else { anim::spring_step(age, 14.0, 0.7).clamp(0.0, 1.1) };
        let ts = self.ts();
        let (title, body) = if !ok {
            ("not encrypted".to_string(), "this call has no end to end encryption".to_string())
        } else if cracked {
            (code.clone(), "something in this call failed its check. compare these digits with the others".to_string())
        } else {
            (code.clone(), "the same twelve digits for everyone here means nobody sits in between".to_string())
        };
        let big = Style::new(Font::Light, 20.0 * ts, ui::with_alpha(if cracked { pal.soft } else { pal.ink }, k.min(1.0) * alpha));
        let small = Style::new(Font::Regular, 11.0 * ts, ui::with_alpha(pal.dim, k.min(1.0) * alpha));
        let tw = self.ui.measure(&title, big);
        let bw = self.ui.measure(&body, small);
        let wbox = tw.max(bw) + 28.0;
        let (bx, by) = ((lx - wbox * 0.35).max(12.0), ly - 30.0 - 64.0 * k);
        let r = Rect::new(bx, by, wbox, 54.0 * ts.max(1.0));
        self.ui.rect(r, ui::with_alpha(pal.bg, 0.9 * k.min(1.0) * alpha), 10.0);
        self.ui.rect_stroke(r, ui::with_alpha(pal.faint, k.min(1.0) * alpha), 10.0, 1.0);
        // a thread of dots from the lock up to it
        for j in 0..10 {
            let u = j as f32 / 10.0;
            self.ui.circle(lx + (r.x + 22.0 - lx) * u, ly - 12.0 + (r.bottom() - ly + 12.0) * u, 0.5, ui::with_alpha(pal.soft, 0.6 * k.min(1.0) * alpha));
        }
        self.ui.label(&title, r.x + 14.0, r.y + 6.0, big, TextFx::Words { t: age - 0.05, stagger: 0.06 });
        self.ui.label(&body, r.x + 14.0, r.y + 34.0 * ts.max(1.0), small, TextFx::None);
        if age < 1.0 {
            self.ui.wants_frame = true;
        }
    }
}
