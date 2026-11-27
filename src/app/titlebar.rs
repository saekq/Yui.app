//! Yui's own title bar, inside the window where the system's frame used to be: where
//! you are on the left, the voice room you are in (if any) in the middle, and on the
//! right two quiet controls, down into the tray and maximized or a window. There is no
//! close button: the tree is felled. The rest of the bar drags the window, and a double
//! click on it maximizes, as any title bar does.
//!
//! It is drawn into its own strip above the world (the world is the window less the
//! bar), in the strip's coordinates; the pointer, kept in the world's, is above the
//! world there, at a negative height.

use super::{App, Branch, View};
use crate::font::Font;
use crate::platform::{CursorIcon, Host};
use crate::text::Style;
use crate::ui::{self, Color, Rect, TextFx, Ui};

/// The bar's height (logical px).
pub const BAR: f32 = 30.0;
/// Each control's width.
const BUTTON: f32 = 46.0;

impl App {
    /// Where you are, as the bar says it: "night garden / general", "messages / mira",
    /// "friends", "home".
    fn where_you_are(&self) -> (String, String) {
        let me = self.store.me;
        let in_channel = |ch| match self.store.channel(ch) {
            Some(c) => match c.community.and_then(|id| self.store.community(id)) {
                Some(p) => (p.name.clone(), c.name.clone()),
                None => {
                    let other = c.members.iter().find(|&&u| u != me).map(|&u| self.store.user(u).name.clone());
                    ("messages".to_string(), if c.name.is_empty() { other.unwrap_or_default() } else { c.name.clone() })
                }
            },
            None => ("yui".to_string(), String::new()),
        };
        match self.view {
            View::Channel(ch) | View::Voice(ch) => in_channel(ch),
            View::Branch(Branch::Community(id)) => (self.store.community(id).map_or("yui".to_string(), |p| p.name.clone()), String::new()),
            View::Branch(Branch::Messages) => ("messages".to_string(), String::new()),
            View::Branch(Branch::Friends) => ("friends".to_string(), String::new()),
            View::Branch(Branch::Saved) | View::Saved => ("saved".to_string(), String::new()),
            View::Branch(Branch::Updates) | View::Updates => ("updates".to_string(), String::new()),
            View::Home => ("home".to_string(), String::new()),
        }
    }

    /// The title bar, for one frame (only when the window has no frame of its own).
    pub(super) fn title_bar(&mut self, host: &mut dyn Host) {
        if self.bar_px == 0 {
            return;
        }
        let s = self.scale;
        let bar = self.bar_px as f32 / s;
        let (w, _) = self.logical();
        let pal = self.ui.pal;
        let t = self.time;
        let still = self.motion() <= 0.0 || self.store.settings.reduced_motion;
        self.ui.set_strip(true);
        // the frame's own dark, with a seam of dust where the world begins
        self.ui.rect(Rect::new(0.0, 0.0, w, bar), pal.frame, 0.0);
        let mut x = 2.0;
        while x < w {
            self.ui.circle(x, bar - 0.8, 0.45, ui::with_alpha(pal.line, 0.55));
            x += 4.0;
        }
        let mid = bar * 0.5;
        let st = |c, a| Style::new(Font::Regular, 12.0, ui::with_alpha(c, a));
        // where you are
        let (place, room) = self.where_you_are();
        let mut lx = 14.0;
        let ps = st(if room.is_empty() { pal.text } else { pal.dim }, 1.0);
        self.ui.label(&place, lx, mid - 7.5, ps, TextFx::None);
        lx += self.ui.measure(&place, ps);
        if !room.is_empty() {
            let sep = st(pal.faint, 1.0);
            self.ui.label("  /  ", lx, mid - 7.5, sep, TextFx::None);
            lx += self.ui.measure("  /  ", sep);
            self.ui.label(&room, lx, mid - 7.5, st(pal.text, 1.0), TextFx::None);
        }
        let mut buttons: Vec<(i32, i32, i32, i32)> = Vec::new();
        let px = |r: Rect| ((r.x * s) as i32, 0, (r.w * s).ceil() as i32, (r.h * s).ceil() as i32);
        // the voice room you are in, in the middle: a lantern's light and its name
        if let Some(ch) = self.voice.channel {
            let (vp, vr) = match self.store.channel(ch) {
                Some(c) => (c.community.and_then(|id| self.store.community(id)).map(|p| p.name.clone()).unwrap_or_default(), c.name.clone()),
                None => (String::new(), String::new()),
            };
            let label = if vp.is_empty() { vr } else { format!("{vp}  /  {vr}") };
            let ls = st(pal.text, 1.0);
            let lw = self.ui.measure(&label, ls) + 16.0;
            let r = Rect::new(w * 0.5 - lw * 0.5 - 8.0, 0.0, lw + 16.0, bar);
            let resp = self.ui.interact(ui::id("bar-voice"), Rect::new(r.x, -bar, r.w, r.h), CursorIcon::Hand);
            if resp.hover_t > 0.01 {
                self.ui.rect(Rect::new(r.x, 4.0, r.w, bar - 8.0), ui::with_alpha(pal.line, 0.3 * resp.hover_t), (bar - 8.0) * 0.5);
            }
            let beat = if still { 0.7 } else { 0.55 + 0.45 * (t * 2.2).sin().abs() };
            let (dx, dy) = (r.x + 14.0, mid);
            self.ui.glow(dx, dy, 9.0, ui::with_alpha(pal.ink, 0.22 * beat));
            self.ui.circle(dx, dy, 2.6, ui::with_alpha(pal.ink, 0.6 + 0.4 * beat));
            self.ui.label(&label, dx + 10.0, mid - 7.5, ls, TextFx::None);
            if resp.clicked {
                self.open_channel(ch);
            }
            buttons.push(px(r));
        }
        // down into the tray, and maximized or a window
        let maxed = host.is_maximized();
        for (i, id) in ["bar-tray", "bar-max"].into_iter().enumerate() {
            let r = Rect::new(w - BUTTON * (2 - i) as f32, 0.0, BUTTON, bar);
            let resp = self.ui.interact(ui::id(id), Rect::new(r.x, -bar, r.w, r.h), CursorIcon::Arrow);
            let h = resp.hover_t;
            if h > 0.01 {
                self.ui.rect(r, ui::with_alpha(pal.line, 0.45 * h), 0.0);
            }
            let c = ui::with_alpha(ui::mix(pal.soft, pal.ink, h), 0.85 + 0.15 * h);
            let (cx, cy) = (r.cx(), mid);
            if i == 0 {
                // a small drop into a tray
                self.ui.line(cx - 6.0, cy + 4.5, cx + 6.0, cy + 4.5, 1.0, c);
                self.ui.line(cx, cy - 5.0, cx, cy + 1.5, 1.0, c);
                self.ui.line(cx - 3.0, cy - 1.5, cx, cy + 1.5, 1.0, c);
                self.ui.line(cx + 3.0, cy - 1.5, cx, cy + 1.5, 1.0, c);
            } else if maxed {
                // a window behind a window: back down to one
                let o = 2.0;
                self.ui.line(cx - 3.0 + o, cy - 5.0, cx + 5.0, cy - 5.0, 1.0, c);
                self.ui.line(cx + 5.0, cy - 5.0, cx + 5.0, cy + 3.0 - o, 1.0, c);
                outline(&mut self.ui, Rect::new(cx - 5.0, cy - 3.0, 8.0, 8.0), c);
            } else {
                outline(&mut self.ui, Rect::new(cx - 5.0, cy - 5.0, 10.0, 10.0), c);
            }
            if resp.clicked {
                if i == 0 {
                    host.minimize_to_tray();
                } else {
                    host.toggle_maximize();
                }
            }
            buttons.push(px(r));
        }
        self.ui.set_strip(false);
        host.set_caption(self.bar_px as i32, &buttons);
    }
}

/// A square drawn with a thin line.
fn outline(ui: &mut Ui, r: Rect, c: Color) {
    ui.line(r.x, r.y, r.x + r.w, r.y, 1.0, c);
    ui.line(r.x + r.w, r.y, r.x + r.w, r.y + r.h, 1.0, c);
    ui.line(r.x + r.w, r.y + r.h, r.x, r.y + r.h, 1.0, c);
    ui.line(r.x, r.y + r.h, r.x, r.y, 1.0, c);
}
