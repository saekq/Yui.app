//! Screen sharing: a stage in the voice room that grows out of the share button.
//! Frames are always at most 1920x1080 and 30 per second (fixed in the capture layer,
//! never a setting). Clicking the stage brings it forward over everything.
//!
//! The stage is a sharp rectangle that grows out of its middle, the shared screen in
//! its own full colours (the world around it stays grey). Its border is no line but a
//! living fringe of stippled moss, grass and small ferns that sway gently. Resting the
//! pointer on the picture, its colour gives a little and a faint grid of dots shows
//! over it. Lucid (the pill under the picture, or the lucid key) strips the moss away
//! for whoever is watching: only the picture is left.

use super::overlays::Overlay;
use super::{App, View};
use crate::anim::{self, Spring};
use crate::font::Font;
use crate::model::{now, Id};
use crate::platform::{CursorIcon, Host, Key, ShareSource};
use crate::text::{self, Style};
use crate::textedit::TextEdit;
use crate::ui::{self, Icon, Rect, TextFx};

/// How a share sits beside a conversation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    /// The share and the chat split the window (the default).
    Side,
    /// The share is a small tile floating over the chat.
    Pip,
}

/// Texture key of the shared picture.
pub const SHARE_TEX: u64 = 0x5a4e_0001_7e11_0001;

pub struct Share {
    pub source: ShareSource,
    pub born: f32,
    /// Number of the newest frame on the stage.
    pub seen: u64,
    pub size: (u32, u32),
    /// The stage rectangle (x, y, w, h); it springs out of the share button.
    pub rect: [Spring; 4],
    /// Brought forward over everything.
    pub focus: bool,
    pub focus_k: Spring,
    pub ending: Option<f32>,
    /// Beside a conversation: split or tile.
    pub layout: Layout,
    /// Side by side: how much of the width the share takes.
    pub split: f32,
    /// The tile: where it is, which corner it rests in, and where it was grabbed.
    pub tile: [Spring; 2],
    pub corner: u8,
    pub grab: Option<(f32, f32, f32, f32)>,
    /// The chat dock while the stage is forward.
    pub dock_open: bool,
    pub dock_k: Spring,
    pub dock_edit: TextEdit,
    pub dock_seen: usize,
    /// The pointer resting on the picture.
    pub hover: Spring,
}

impl Share {
    fn new(source: ShareSource, time: f32, from: Rect) -> Share {
        let s = |v: f32| Spring::new(v, anim::BLOOM);
        Share {
            source,
            born: time,
            seen: 0,
            size: (1920, 1080),
            rect: [s(from.x), s(from.y), s(from.w), s(from.h)],
            focus: false,
            focus_k: Spring::new(0.0, anim::BLOOM),
            ending: None,
            layout: Layout::Side,
            split: 0.56,
            tile: [s(24.0), s(84.0)],
            corner: 0,
            grab: None,
            dock_open: true,
            dock_k: Spring::new(1.0, anim::BLOOM),
            dock_edit: TextEdit::default(),
            dock_seen: 0,
            hover: Spring::new(0.0, anim::SUBTLE),
        }
    }

    pub fn live(&self) -> bool {
        self.ending.is_none()
    }
}

pub enum ShareReq {
    /// Open the list of things to share, at this point.
    Pick((f32, f32)),
    Start(ShareSource),
    Stop,
}

pub struct SharePick {
    pub sources: Vec<ShareSource>,
    pub at: (f32, f32),
    pub born: f32,
    pub closing: Option<f32>,
    pub sel_y: Spring,
    pub sel_on: Spring,
}

impl App {
    pub(super) fn sharing(&self) -> bool {
        self.share.as_ref().map_or(false, |s| s.live())
    }

    pub(super) fn share_focused(&self) -> bool {
        self.share.as_ref().map_or(false, |s| s.focus && s.live())
    }

    /// The share button: open the list, or stop when already sharing.
    pub(super) fn share_button(&mut self, origin: Rect) {
        self.share_origin = origin;
        self.share_req = Some(if self.sharing() { ShareReq::Stop } else { ShareReq::Pick((origin.x, origin.bottom() + 8.0)) });
    }

    /// Requests from the UI, the end of a share, and the newest frame. Runs after the
    /// UI is built, where the host is at hand.
    pub(super) fn tend_share(&mut self, host: &mut dyn Host) {
        let mut note: Option<&str> = None;
        match self.share_req.take() {
            Some(ShareReq::Pick(at)) => {
                let sources = host.share_sources();
                self.overlay = Overlay::Share(SharePick { sources, at, born: self.time, closing: None, sel_y: Spring::new(0.0, anim::BLOOM), sel_on: Spring::new(0.0, anim::HOVER) });
            }
            Some(ShareReq::Start(src)) if self.voice.channel.is_some() => {
                if self.share.is_some() {
                    host.stop_share();
                    self.share = None;
                }
                if host.start_share(&src) {
                    self.share = Some(Share::new(src, self.time, self.share_origin));
                } else {
                    note = Some("that window cannot be shared");
                }
            }
            Some(ShareReq::Stop) => {
                host.stop_share();
                if let Some(s) = self.share.as_mut() {
                    if s.ending.is_none() {
                        s.ending = Some(self.time);
                    }
                }
            }
            _ => {}
        }
        let in_call = self.voice.channel.is_some();
        // the share is in view everywhere but other voice rooms: on the stage, beside a
        // conversation, or as the tile
        let on_stage = !matches!(self.view, View::Voice(c) if Some(c) != self.voice.channel);
        if let Some(s) = self.share.as_mut() {
            if s.ending.is_none() && (!in_call || !host.share_alive()) {
                host.stop_share();
                s.ending = Some(self.time);
                if in_call {
                    note = Some("sharing stopped");
                }
            }
            // frames are only taken while someone can see them
            if s.ending.is_none() && (on_stage || s.focus) {
                let r = &mut self.r;
                let mut size = None;
                s.seen = host.share_frame(s.seen, &mut |f| {
                    r.stream_image(SHARE_TEX, f.w, f.h, &f.px);
                    size = Some((f.w, f.h));
                });
                if let Some(z) = size {
                    s.size = z;
                }
            }
            if s.ending.map_or(false, |e| self.time - e > 0.32) {
                self.share = None;
                self.r.drop_image(SHARE_TEX);
            }
        }
        if let Some(n) = note {
            self.toast_note(n);
        }
    }

    /// Where the stage sits in the voice room (aspect kept, fits the column).
    fn stage_target(&self, x: f32, top: f32, w: f32, max_h: f32) -> Rect {
        let (fw, fh) = self.share.as_ref().map_or((1920, 1080), |s| s.size);
        let aspect = (fw.max(1) as f32 / fh.max(1) as f32).clamp(0.3, 4.0);
        let sw = w.min(max_h * aspect);
        Rect::new(x, top, sw, sw / aspect)
    }

    /// Brought forward: as large as the window allows, above a darkened room.
    fn focus_target(&self) -> Rect {
        let (lw, lh) = self.logical();
        let (fw, fh) = self.share.as_ref().map_or((1920, 1080), |s| s.size);
        let aspect = (fw.max(1) as f32 / fh.max(1) as f32).clamp(0.3, 4.0);
        // the chat dock keeps a column of its own on the right
        let dock = if self.dock_channel().is_some() { self.share.as_ref().map_or(0.0, |s| s.dock_k.pos.clamp(0.0, 1.0)) * 326.0 } else { 0.0 };
        let (aw, ah) = (lw - 64.0 - dock, lh - 64.0 - 56.0);
        let sw = aw.min(ah * aspect);
        let sh = sw / aspect;
        Rect::new((lw - dock - sw) * 0.5, 32.0 + (ah - sh) * 0.5, sw, sh)
    }

    /// Advance the stage springs toward where it belongs now; returns the drawn rect
    /// and its opacity.
    fn stage_motion(&mut self, home: Rect) -> Option<(Rect, f32)> {
        let target = if self.share_focused() { self.focus_target() } else { home };
        let dt = self.ui.dt;
        let motion = self.motion();
        let time = self.time;
        let s = self.share.as_mut()?;
        s.focus_k.set(if s.focus && s.ending.is_none() { 1.0 } else { 0.0 });
        s.focus_k.update(dt);
        for (sp, v) in s.rect.iter_mut().zip([target.x, target.y, target.w, target.h]) {
            sp.set(v);
            sp.update(dt);
            if motion <= 0.0 {
                sp.snap(v);
            }
        }
        if motion <= 0.0 {
            s.focus_k.snap(s.focus_k.target);
        }
        let mut r = Rect::new(s.rect[0].pos, s.rect[1].pos, s.rect[2].pos.max(1.0), s.rect[3].pos.max(1.0));
        let mut a = if motion > 0.0 { anim::smoothstep(0.0, 0.16, time - s.born) } else { 1.0 };
        if let Some(e) = s.ending {
            // leaving: settles back 4% and fades
            let k = if motion > 0.0 { anim::ease_out_cubic(((time - e) / 0.22).min(1.0)) } else { 1.0 };
            let sc = 1.0 - 0.04 * k;
            r = Rect::new(r.cx() - r.w * 0.5 * sc, r.cy() - r.h * 0.5 * sc, r.w * sc, r.h * sc);
            a *= 1.0 - k;
        }
        Some((r, a))
    }

    /// The stage inside the voice room. Returns the height it takes in the layout.
    pub(super) fn stage_in_room(&mut self, x: f32, top: f32, w: f32, max_h: f32) -> f32 {
        if self.share.is_none() {
            return 0.0;
        }
        let home = self.stage_target(x, top, w, max_h);
        let focused = self.share.as_ref().map_or(false, |s| s.focus_k.pos > 0.02);
        if focused {
            // drawn by the focus layer, above everything
            return home.h;
        }
        let Some((r, a)) = self.stage_motion(home) else { return 0.0 };
        self.draw_stage(r, a, 0.0);
        let live = self.sharing();
        if live && self.last_text.is_some() {
            self.layout_buttons(Rect::new(r.right() - 120.0, r.y - 38.0, 120.0, 28.0), a);
        }
        let resp = if live { self.ui.interact(ui::id("share-stage"), r, CursorIcon::Hand) } else { ui::Resp::default() };
        if resp.clicked {
            if let Some(s) = self.share.as_mut() {
                s.focus = true;
            }
        }
        self.ui.wants_frame = true;
        home.h
    }

    /// The stage brought forward, drawn over the whole window.
    pub(super) fn stage_focus_layer(&mut self, host: &mut dyn Host) {
        let Some(k) = self.share.as_ref().map(|s| s.focus_k.pos) else { return };
        if k <= 0.02 && !self.share_focused() {
            return;
        }
        let (lw, lh) = self.logical();
        let pal = self.ui.pal;
        let home = {
            let (x, w) = self.column();
            let (_, h) = self.logical();
            let top = 128.0 * self.ts();
            self.stage_target(x, top, w, (h - top - 290.0).max(160.0))
        };
        // darken the room (a flat scrim: the world behind is never blurred live)
        let scrim = k.clamp(0.0, 1.0);
        let all = Rect::new(0.0, 0.0, lw, lh);
        self.ui.rect(all, ui::with_alpha(pal.bg, 0.9 * scrim), 0.0);
        let out = self.ui.interact(ui::id("share-scrim"), all, CursorIcon::Arrow);
        let Some((r, a)) = self.stage_motion(home) else { return };
        self.draw_stage(r, a, scrim);
        self.layout_buttons(Rect::new(r.right() - 120.0, (r.y - 38.0).max(4.0), 120.0, 28.0), a * scrim);
        // who is here, in a small pill under the stage
        self.focus_people(r.cx(), r.bottom() + 16.0, scrim * a);
        // and the conversation, in a dock: watching never stops the talking
        let dock_focus = self.ui.focus == Some(ui::id("dock-composer"));
        if let Some(ch) = self.dock_channel() {
            self.chat_dock(ch, scrim * a, host);
        }
        let leave = (out.clicked && !dock_focus) || (!dock_focus && self.ui.input.take_key(Key::Escape));
        if out.clicked && dock_focus {
            self.ui.focus = None;
        }
        if leave {
            if let Some(s) = self.share.as_mut() {
                s.focus = false;
            }
        }
        self.ui.wants_frame = true;
    }

    fn draw_stage(&mut self, r: Rect, a: f32, focus: f32) {
        if a <= 0.003 {
            return;
        }
        let pal = self.ui.pal;
        let ts = self.ts();
        let t = self.time;
        let still = self.motion() <= 0.0 || self.store.settings.reduced_motion;
        let has_frame = self.share.as_ref().map_or(false, |s| s.seen > 0);
        // the moss spreads out from the middle (and draws back in when the share ends)
        let (born, ending) = self.share.as_ref().map_or((t, None), |s| (s.born, s.ending));
        let mut grow = if still { 1.0 } else { anim::spring_step(t - born, 4.2, 0.78) };
        if let Some(e) = ending {
            grow *= 1.0 - 0.5 * ((t - e) / 0.25).clamp(0.0, 1.0);
        }
        let grow = grow.max(0.02);
        let ph = if still { 0.0 } else { t * 0.55 };
        let lucid = self.store.settings.share_lucid;
        // the picture grows out of its middle as a sharp rectangle
        let gr = Rect::new(r.cx() - r.w * 0.5 * grow, r.cy() - r.h * 0.5 * grow, r.w * grow, r.h * grow);
        let (mx, my) = self.ui.mouse();
        let over = self.ui.input.mouse_in && gr.contains(mx, my);
        let dt = self.ui.dt;
        let hov = match self.share.as_mut() {
            Some(s) => {
                s.hover.set(if over { 1.0 } else { 0.0 });
                s.hover.update(dt);
                if still {
                    s.hover.snap(s.hover.target);
                }
                s.hover.pos.clamp(0.0, 1.0)
            }
            None => 0.0,
        };
        if has_frame {
            // through the prismatic dither; sharp while the pointer rests on it (or lucid)
            self.ui.image_share(SHARE_TEX, gr, if lucid { 1.0 } else { hov }, if lucid { 0.0 } else { 16.0 }, a);
        } else {
            // the first frame is a moment away: a faint, slow shimmer
            let b = 0.05 + 0.03 * (t * 3.0).sin().abs();
            self.ui.rect(gr, ui::with_alpha(pal.ink, b * a), 2.0);
        }
        if !lucid {
            self.moss_fringe(1, gr, a * (0.6 + 0.4 * focus.max(0.6)), still);
        }
        let _ = ph;
        // what is shared, and how (fixed: 1080p, 30 frames per second)
        let Some(label) = self.share.as_ref().map(|s| s.source.label().to_string()) else { return };
        let ls = Style::new(Font::Regular, 12.0 * ts, ui::with_alpha(pal.ink, a));
        let qs = Style::new(Font::Regular, 12.0 * ts, ui::with_alpha(pal.dim, a));
        let mut name = label;
        while self.ui.measure(&name, ls) > (r.w * 0.5).max(80.0) && name.chars().count() > 4 {
            name.pop();
        }
        let q = "1080p 30fps";
        let lw_ = "lucid";
        let nw = self.ui.measure(&name, ls);
        let qw = self.ui.measure(q, qs);
        let luw = self.ui.measure(lw_, qs);
        let pw = 34.0 + nw + 14.0 + qw + 14.0 + luw + 22.0;
        // inside the picture, near its foot
        let ph_ = 26.0 * ts.max(1.0);
        let pr = Rect::new(r.cx() - pw * 0.5, r.bottom() - ph_ - 14.0, pw, ph_);
        if pw < r.w * 0.9 && r.h > 120.0 && grow > 0.9 {
            self.ui.rect(pr, ui::with_alpha(pal.bg, 0.78 * a), pr.h * 0.5);
            let breath = 0.55 + 0.45 * (self.time * 2.4).sin().abs();
            self.ui.circle(pr.x + 15.0, pr.cy(), 3.2, ui::with_alpha(pal.ink, a * breath));
            self.ui.label(&name, pr.x + 26.0, pr.cy() - 8.0 * ts, ls, TextFx::None);
            self.ui.label(q, pr.x + 26.0 + nw + 14.0, pr.cy() - 8.0 * ts, qs, TextFx::None);
            // lucid: the moss goes, only the picture is left (for you, the one watching)
            let lx = pr.x + 26.0 + nw + 14.0 + qw + 14.0;
            let lr = Rect::new(lx - 6.0, pr.y + 3.0, luw + 12.0, pr.h - 6.0);
            let lres = self.ui.interact(ui::id("share-lucid"), lr, CursorIcon::Hand);
            let on = if lucid { 1.0 } else { lres.hover_t * 0.6 };
            self.ui.rect(lr, ui::with_alpha(pal.ink, 0.1 * on * a), lr.h * 0.5);
            self.ui.label(lw_, lx, pr.cy() - 8.0 * ts, Style::new(Font::Regular, 12.0 * ts, ui::with_alpha(ui::mix(pal.dim, pal.ink, on), a)), TextFx::None);
            if lres.clicked {
                self.toggle_share_lucid();
            }
        }
    }

    /// Lucid for shared screens: the moss around them goes (or comes back), for you.
    pub(super) fn toggle_share_lucid(&mut self) {
        self.store.settings.share_lucid = !self.store.settings.share_lucid;
        self.store.touch();
    }

    /// While the stage is forward: the people in the call stay in view.
    fn focus_people(&mut self, cx0: f32, y: f32, a: f32) {
        if a <= 0.01 {
            return;
        }
        let pal = self.ui.pal;
        let parts: Vec<(crate::model::Id, f32)> = self.voice.participants.iter().filter(|p| !p.leaving).map(|p| (p.user, p.amp)).collect();
        if parts.is_empty() {
            return;
        }
        let step = 30.0;
        let pw = parts.len() as f32 * step + 18.0;
        let pr = Rect::new(cx0 - pw * 0.5, y, pw, 34.0);
        self.ui.rect(pr, ui::with_alpha(pal.bg, 0.86 * a), 17.0);
        self.ui.rect_stroke(pr, ui::with_alpha(pal.faint, a), 17.0, 1.0);
        for (i, (u, amp)) in parts.into_iter().enumerate() {
            let cx = pr.x + 24.0 + i as f32 * step;
            if amp > 0.05 {
                self.ui.ring(cx, pr.cy(), 11.0 + amp * 2.5, 1.0, ui::with_alpha(pal.ink, a * (0.3 + 0.7 * amp)));
            }
            let me = u == self.store.me;
            self.avatar(u, cx, pr.cy(), 9.0, a, me);
        }
    }

    // ------------------------------------------------------------------ beside a conversation

    /// Side by side is on: the share on the left, the conversation on the right.
    pub(super) fn share_side(&self) -> Option<f32> {
        let s = self.share.as_ref().filter(|s| s.live() && !s.focus)?;
        let (w, _) = self.logical();
        if s.layout != Layout::Side || !matches!(self.view, View::Channel(_)) || w < 980.0 {
            return None;
        }
        Some(w * s.split)
    }

    /// The conversation the dock shows: the open one, or the last one.
    fn dock_channel(&self) -> Option<Id> {
        match self.view {
            View::Channel(ch) => Some(ch),
            _ => self.last_text,
        }
    }

    /// While sharing, a conversation keeps the share in view: beside the chat with a
    /// divider to drag, or as a tile over it that can be dragged to any corner.
    pub(super) fn share_in_conversation(&mut self) {
        if !self.sharing() || matches!(self.view, View::Voice(_)) || self.share_focused() {
            return;
        }
        let (w, h) = self.logical();
        let pal = self.ui.pal;
        let dt = self.ui.dt;
        let motion = self.motion();
        let (fw, fh) = self.share.as_ref().map_or((1920, 1080), |s| s.size);
        let aspect = (fw.max(1) as f32 / fh.max(1) as f32).clamp(0.3, 4.0);
        if let Some(split) = self.share_side() {
            // ---- side by side
            let area = Rect::new(28.0, 84.0, split - 52.0, h - 84.0 - 120.0);
            let cw = area.w.min(area.h * aspect);
            let ch = cw / aspect;
            let target = Rect::new(area.x, area.y + (area.h - ch) * 0.35, cw, ch);
            let Some((r, a)) = self.stage_motion(target) else { return };
            self.draw_stage(r, a, 0.0);
            self.layout_buttons(Rect::new(r.right() - 120.0, r.bottom() + 10.0, 120.0, 28.0), a);
            // the divider: drag to give the share more or less room
            let dx = split - 2.0;
            let dr = Rect::new(dx - 7.0, 120.0, 14.0, h - 300.0);
            let div = self.ui.interact(ui::id("share-divider"), dr, CursorIcon::Move);
            let col = ui::with_alpha(ui::mix(pal.faint, pal.soft, div.hover_t.max(if div.down { 1.0 } else { 0.0 })), a);
            self.ui.line(dx, dr.y + 40.0, dx, dr.bottom() - 40.0, 1.0, col);
            self.ui.rect(Rect::new(dx - 2.0, dr.cy() - 16.0, 4.0, 32.0), col, 2.0);
            if div.down {
                let (mx, _) = self.ui.mouse();
                if let Some(s) = self.share.as_mut() {
                    s.split = (mx / w).clamp(0.4, 0.66);
                }
            }
            let clicked = self.ui.interact(ui::id("share-side-stage"), r, CursorIcon::Hand).clicked;
            if clicked {
                if let Some(s) = self.share.as_mut() {
                    s.focus = true;
                }
            }
            self.ui.wants_frame = true;
            return;
        }
        // ---- picture in picture
        let tw = (w * 0.22).clamp(220.0, 340.0);
        let th = tw / aspect;
        let top = 84.0;
        let corners = [(24.0, top), (w - 24.0 - tw, top), (24.0, h - th - 76.0), (w - 24.0 - tw, self.corner_top() - th - 16.0)];
        let (mx, my) = self.ui.mouse();
        let Some(s) = self.share.as_ref() else { return };
        let cur = Rect::new(s.tile[0].pos, s.tile[1].pos, tw, th);
        let resp = self.ui.interact(ui::id("share-tile"), cur, CursorIcon::Hand);
        let s = self.share.as_mut().unwrap();
        if resp.pressed {
            s.grab = Some((mx - cur.x, my - cur.y, mx, my));
        }
        let mut go_stage = false;
        if let Some((gx, gy, sx, sy)) = s.grab {
            let moved = (mx - sx).abs() + (my - sy).abs() > 5.0;
            if resp.down || self.ui.input.down[0] {
                if moved {
                    // follow the hand closely while dragged
                    s.tile[0].snap(mx - gx);
                    s.tile[1].snap(my - gy);
                }
            } else {
                // let go: rest in the nearest corner (or a click: back to the stage)
                if moved {
                    let c = (cur.x + tw * 0.5, cur.y + th * 0.5);
                    let best = corners.iter().enumerate().min_by(|a, b| {
                        let da = (a.1 .0 + tw * 0.5 - c.0).powi(2) + (a.1 .1 + th * 0.5 - c.1).powi(2);
                        let db = (b.1 .0 + tw * 0.5 - c.0).powi(2) + (b.1 .1 + th * 0.5 - c.1).powi(2);
                        da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
                    });
                    if let Some((i, _)) = best {
                        s.corner = i as u8;
                    }
                } else {
                    go_stage = true;
                }
                s.grab = None;
            }
        }
        if s.grab.is_none() {
            let (tx, ty) = corners[s.corner as usize % 4];
            for (sp, v) in s.tile.iter_mut().zip([tx, ty]) {
                sp.set(v);
                sp.update(dt);
                if motion <= 0.0 {
                    sp.snap(v);
                }
            }
        }
        let r = Rect::new(s.tile[0].pos, s.tile[1].pos, tw, th);
        let lift = if s.grab.is_some() { 1.02 } else { 1.0 };
        let r = Rect::new(r.cx() - r.w * 0.5 * lift, r.cy() - r.h * 0.5 * lift, r.w * lift, r.h * lift);
        // the tile grows in from the stage's place
        let a = if motion > 0.0 { anim::smoothstep(0.0, 0.18, self.time - self.view_changed_at) } else { 1.0 };
        self.ui.rect(Rect::new(r.x - 1.0, r.y + 3.0, r.w + 2.0, r.h + 2.0), ui::with_alpha([0.0, 0.0, 0.0, 1.0], 0.25 * a), 12.0);
        self.draw_stage_plain(r, a);
        if resp.hover_t > 0.01 || resp.down {
            self.layout_buttons(Rect::new(r.cx() - 60.0, r.bottom() - 36.0, 120.0, 28.0), a * resp.hover_t.max(if resp.down { 1.0 } else { 0.0 }));
        }
        self.ui.block(r);
        if go_stage {
            if let Some(ch) = self.voice.channel {
                self.go(View::Voice(ch));
            }
        }
        self.ui.wants_frame = true;
    }

    /// Just the picture, rounded (for the tile).
    fn draw_stage_plain(&mut self, r: Rect, a: f32) {
        let pal = self.ui.pal;
        if self.share.as_ref().map_or(false, |s| s.seen > 0) {
            self.ui.image_rounded(SHARE_TEX, r, [0.0, 0.0, 1.0, 1.0], 0, [1.0, 1.0, 1.0, a], 10.0);
        } else {
            self.ui.rect(r, ui::with_alpha(pal.ink, 0.06 * a), 10.0);
        }
        self.ui.rect_stroke(r, ui::with_alpha(pal.soft, 0.4 * a), 10.0, 1.0);
    }

    /// Side by side, tile, forward, and stop: a small segmented control.
    fn layout_buttons(&mut self, r: Rect, a: f32) {
        if a <= 0.01 {
            return;
        }
        let pal = self.ui.pal;
        let cur = self
            .share
            .as_ref()
            .map(|s| {
                if s.focus {
                    2
                } else if s.layout == Layout::Pip {
                    1
                } else {
                    0
                }
            })
            .unwrap_or(0);
        self.ui.rect(r, ui::with_alpha(pal.bg, 0.86 * a), r.h * 0.5);
        self.ui.rect_stroke(r, ui::with_alpha(pal.faint, a), r.h * 0.5, 1.0);
        self.ui.block(r);
        let n = 4;
        let bw = r.w / n as f32;
        // the selected segment: a soft pill that springs between them
        let sel_x = {
            let dt = self.ui.dt;
            let target = r.x + bw * cur as f32;
            let an = self.ui.anim(ui::id("share-seg"));
            (an.hover.omega, an.hover.zeta) = anim::PLAYFUL;
            if an.hover.pos == 0.0 && an.hover.target == 0.0 {
                an.hover.snap(target);
            }
            an.hover.set(target);
            an.hover.update(dt);
            an.hover.pos
        };
        if cur < 3 {
            self.ui.rect(Rect::new(sel_x + 3.0, r.y + 3.0, bw - 6.0, r.h - 6.0), ui::with_alpha(pal.ink, 0.1 * a), (r.h - 6.0) * 0.5);
        }
        for i in 0..n {
            let br = Rect::new(r.x + bw * i as f32, r.y, bw, r.h);
            let resp = self.ui.interact(ui::id2(ui::id("share-seg-btn"), i as u64), br, CursorIcon::Hand);
            let sc = resp.scale();
            let col = ui::with_alpha(ui::mix(if i == cur { pal.ink } else { pal.soft }, pal.ink, resp.hover_t), a);
            let (cx, cy) = (br.cx(), br.cy());
            match i {
                0 => {
                    // two panes
                    self.ui.rect_stroke(Rect::new(cx - 7.0 * sc, cy - 4.5 * sc, 7.5 * sc, 9.0 * sc), col, 1.5, 1.0);
                    self.ui.rect_stroke(Rect::new(cx + 1.5 * sc, cy - 4.5 * sc, 5.5 * sc, 9.0 * sc), col, 1.5, 1.0);
                }
                1 => {
                    // a window with a small one in its corner
                    self.ui.rect_stroke(Rect::new(cx - 7.0 * sc, cy - 5.0 * sc, 14.0 * sc, 10.0 * sc), col, 1.5, 1.0);
                    self.ui.rect(Rect::new(cx + 0.5 * sc, cy - 3.0 * sc, 5.0 * sc, 3.6 * sc), col, 1.0);
                }
                2 => {
                    // forward: four corners opening out
                    let q = 6.0 * sc;
                    for (sx, sy) in [(-1.0f32, -1.0f32), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                        self.ui.line(cx + sx * q, cy + sy * q, cx + sx * (q - 3.5), cy + sy * q, 1.1, col);
                        self.ui.line(cx + sx * q, cy + sy * q, cx + sx * q, cy + sy * (q - 3.5), 1.1, col);
                    }
                }
                _ => self.ui.icon(Icon::ScreenOff, cx, cy, 12.0 * sc, col),
            }
            if resp.clicked {
                match i {
                    0 | 1 => {
                        if let Some(s) = self.share.as_mut() {
                            s.focus = false;
                            s.layout = if i == 0 { Layout::Side } else { Layout::Pip };
                        }
                        if !matches!(self.view, View::Channel(_)) {
                            if let Some(ch) = self.last_text {
                                self.go(View::Channel(ch));
                            }
                        }
                    }
                    2 => {
                        if let Some(s) = self.share.as_mut() {
                            s.focus = true;
                        }
                    }
                    _ => self.share_req = Some(ShareReq::Stop),
                }
            }
        }
    }

    /// The conversation in a small dock while the stage is forward: the last few
    /// messages as compact bubbles and a slim composer. Collapses to a capsule.
    fn chat_dock(&mut self, ch: Id, a: f32, host: &mut dyn Host) {
        if a <= 0.01 {
            return;
        }
        let pal = self.ui.pal;
        let ts = self.ts();
        let (w, h) = self.logical();
        let dt = self.ui.dt;
        let count = self.store.channel(ch).map_or(0, |c| c.messages.iter().filter(|m| self.store.in_timeline(ch, m)).count());
        let Some(s) = self.share.as_mut() else { return };
        s.dock_k.set(if s.dock_open { 1.0 } else { 0.0 });
        s.dock_k.update(dt);
        let k = s.dock_k.pos.clamp(0.0, 1.0);
        if s.dock_open {
            s.dock_seen = count;
        }
        let unread = count.saturating_sub(s.dock_seen);
        let dw = 300.0;
        let full_h = 252.0 * ts.max(1.0);
        let cap_h = 34.0;
        let dh = cap_h + (full_h - cap_h) * k;
        let r = Rect::new(w - dw - 22.0, h - dh - 22.0, dw, dh);
        // no box: the conversation floats in the dark beside the picture, its words
        // made of fine, trembling dust
        self.ui.block(r);
        // the head of the dock: whose conversation, and the fold
        let title = self.store.channel_title(ch);
        let head = Rect::new(r.x, r.y, r.w, cap_h);
        let hres = self.ui.interact(ui::id("dock-head"), head, CursorIcon::Hand);
        self.ui.icon(if self.store.channel(ch).map_or(false, |c| c.kind.is_dm()) { Icon::At } else { Icon::Hash }, r.x + 18.0, head.cy(), 11.0, ui::with_alpha(pal.soft, a));
        self.ui.label(&title, r.x + 32.0, head.cy() - 8.0 * ts, Style::new(Font::Medium, 12.5 * ts, ui::with_alpha(ui::mix(pal.text, pal.ink, hres.hover_t), a)), TextFx::None);
        if unread > 0 && k < 0.5 {
            let badge = format!("{unread}");
            let bs = Style::new(Font::Medium, 11.0 * ts, ui::with_alpha(pal.bg, a));
            let bw = self.ui.measure(&badge, bs) + 12.0;
            let pop = anim::pop(self.time - self.toast_bump.get(&ch).copied().unwrap_or(-9.0), 0.15);
            let br = Rect::new(r.right() - 46.0 - bw * 0.5 * (pop - 1.0), head.cy() - 8.0 * pop, bw * pop, 16.0 * pop);
            self.ui.rect(br, ui::with_alpha(pal.ink, a), 8.0 * pop);
            self.ui.label(&badge, br.x + 6.0, br.y + 1.0, bs, TextFx::None);
        }
        // a small chevron that turns over as the dock folds
        {
            let (cx, cy) = (r.right() - 20.0, head.cy());
            let d = 3.0 * (1.0 - 2.0 * k);
            let col = ui::with_alpha(ui::mix(pal.soft, pal.ink, hres.hover_t), a);
            self.ui.line(cx - 4.0, cy - d * 0.5, cx, cy + d * 0.5, 1.1, col);
            self.ui.line(cx, cy + d * 0.5, cx + 4.0, cy - d * 0.5, 1.1, col);
        }
        if hres.clicked {
            if let Some(s) = self.share.as_mut() {
                s.dock_open = !s.dock_open;
            }
        }
        if k < 0.05 {
            return;
        }
        let ka = a * k;
        // the last few messages, newest at the bottom, as compact bubbles
        let body = Rect::new(r.x + 14.0, r.y + cap_h, r.w - 28.0, r.h - cap_h - 46.0);
        self.ui.push_clip(body);
        let me_id = self.store.me;
        let msgs: Vec<(String, String, bool)> = match self.store.channel(ch) {
            Some(c) => c
                .messages
                .iter()
                .rev()
                .filter(|m| self.store.in_timeline(ch, m))
                .take(6)
                .map(|m| (if m.author == me_id { self.store.me().name.clone() } else { self.store.user(m.author).name.clone() }, m.text.clone(), m.author == me_id))
                .collect(),
            None => Vec::new(),
        };
        let mut y = body.bottom() - 6.0;
        for (name, body_text, mine) in msgs {
            let st = Style::new(Font::Regular, 12.5 * ts, ui::with_alpha(pal.text, ka));
            let l = text::layout_plain(&mut self.ui.fonts, &body_text, st, body.w - 24.0, 17.0 * ts);
            let lines = l.lines.len().clamp(1, 2) as f32;
            let bh = 22.0 * ts + lines * 17.0 * ts;
            y -= bh;
            // only whole bubbles
            if y < body.y + 2.0 {
                break;
            }
            let br = Rect::new(body.x, y, body.w, bh - 6.0);
            let indent = if mine { 18.0 } else { 0.0 };
            self.ui.text_stipple = 0.14;
            self.ui.text_jitter = 0.35;
            self.ui.label(&name, br.x + indent, br.y + 5.0, Style::new(Font::Medium, 11.5 * ts, ui::with_alpha(pal.soft, ka)), TextFx::None);
            let mut first = body_text.clone();
            let maxw = br.w - 20.0 - indent;
            while self.ui.measure(&first, st) > maxw * 2.0 && first.chars().count() > 4 {
                first.pop();
            }
            let l2 = text::layout_plain(&mut self.ui.fonts, &first, Style::new(Font::Regular, 12.5 * ts, ui::with_alpha(pal.ink, ka)), maxw, 17.0 * ts);
            self.ui.text_ex(&l2, br.x + indent, br.y + 20.0 * ts, ka, TextFx::None, |_| None);
            self.ui.text_stipple = 0.0;
            self.ui.text_jitter = 0.0;
        }
        self.ui.pop_clip();
        // the slim composer
        let cr = Rect::new(r.x + 12.0, r.bottom() - 40.0, r.w - 24.0, 28.0);
        let focus = self.ui.focus == Some(ui::id("dock-composer"));
        let cres = self.ui.interact(ui::id("dock-composer-area"), cr, CursorIcon::Text);
        if cres.pressed {
            self.ui.focus = Some(ui::id("dock-composer"));
        }
        // the composer: only a line of dust to write on
        let n = (cr.w / 3.0) as usize;
        for j in 0..n {
            let u = j as f32 / n as f32;
            let lit = if focus { 0.75 } else { 0.35 + 0.25 * cres.hover_t };
            self.ui.circle(cr.x + 4.0 + u * (cr.w - 8.0), cr.bottom() - 2.0, 0.6, ui::with_alpha(pal.soft, ka * lit * (0.6 + 0.4 * (u * 23.0).sin().abs())));
        }
        let mut submit = false;
        let mut edit = std::mem::take(&mut self.share.as_mut().unwrap().dock_edit);
        if focus {
            let mut keys = std::mem::take(&mut self.ui.input.keys);
            let mut txt = std::mem::take(&mut self.ui.input.text);
            let res = edit.handle(&mut keys, &mut txt, host, self.time, false, None);
            if res.escape {
                keys.retain(|k| k.0 != Key::Escape);
                self.ui.focus = None;
            }
            self.ui.input.keys = keys;
            self.ui.input.text = txt;
            submit = res.submit;
        }
        let now_text = edit.text();
        let st = Style::new(Font::Regular, 13.0 * ts, ui::with_alpha(pal.ink, ka));
        if now_text.is_empty() {
            self.ui.label(&format!("message {}", self.store.channel_title(ch)), cr.x + 14.0, cr.cy() - 8.5 * ts, Style::new(Font::Italic, 13.0 * ts, ui::with_alpha(pal.faint, ka)), TextFx::None);
        }
        // keep the end of a long line in view
        let mut shown = now_text.clone();
        while self.ui.measure(&shown, st) > cr.w - 30.0 && !shown.is_empty() {
            shown.remove(0);
        }
        self.ui.label(&shown, cr.x + 14.0, cr.cy() - 8.5 * ts, st, TextFx::None);
        if focus {
            let cx = cr.x + 14.0 + self.ui.measure(&shown, st) + 1.0;
            self.ui.line(cx, cr.cy() - 7.0, cx, cr.cy() + 7.0, 1.2, ui::with_alpha(pal.ink, ka));
            self.ui.wants_frame = true;
        }
        if submit && !now_text.trim().is_empty() {
            let me = self.store.me;
            let id = self.store.post_ex(ch, me, now_text.trim().to_string(), None, None, None, Vec::new(), now());
            edit.clear();
            self.sent_at = self.time;
            self.sim.on_user_post(&self.store, ch, id, self.time);
        }
        if let Some(s) = self.share.as_mut() {
            s.dock_edit = edit;
        }
    }

    // ------------------------------------------------------------------ choosing

    pub(super) fn share_pick_ui(&mut self, mut p: SharePick) -> Option<SharePick> {
        let pal = self.ui.pal;
        let ts = self.ts();
        let (w, h) = self.logical();
        let motion = self.motion();
        let age = self.time - p.born;
        let (k, done) = self.presence(p.born, p.closing);
        if done {
            return None;
        }
        let open = p.closing.is_none();
        let row = 32.0 * ts;
        let n = p.sources.len();
        let mw = 300.0;
        // the screen first, then a quiet divider, then windows
        let gap = if n > 1 { 12.0 } else { 0.0 };
        let mh = 34.0 * ts + n as f32 * row + gap + 10.0;
        let x = p.at.0.clamp(12.0, w - mw - 12.0);
        let y = (p.at.1).clamp(12.0, h - mh - 60.0);
        let sc = 0.96 + 0.04 * k;
        let (ox, oy) = (p.at.0.clamp(x, x + mw), p.at.1.clamp(y, y + mh));
        let region = Rect::new(ox + (x - ox) * sc, oy + (y - oy) * sc, mw * sc, mh * sc);
        let alpha = (k * 1.5).clamp(0.0, 1.0);
        let outside = if open { self.ui.interact(ui::id("share-out"), Rect::new(0.0, 0.0, w, h), CursorIcon::Arrow) } else { ui::Resp::default() };
        self.ui.backdrop();
        self.ui.glass(region, 14.0 * sc, pal.bg, 0.55, 0.035, alpha);
        self.ui.block(region);
        self.ui.label("share", region.x + 16.0, region.y + 11.0 * ts, Style::new(Font::Regular, 12.0 * ts, ui::with_alpha(pal.dim, alpha)), TextFx::Words { t: age, stagger: 0.04 });
        let top = region.y + 34.0 * ts;
        let row_y = |i: usize| top + (i as f32 * row + if i > 0 { gap } else { 0.0 }) * sc;
        let mut hover_row = None;
        for i in 0..n {
            if open && self.ui.hovering(Rect::new(region.x, row_y(i), region.w, row * sc)) {
                hover_row = Some(i);
            }
        }
        p.sel_on.set(if hover_row.is_some() { 1.0 } else { 0.0 });
        p.sel_on.update(self.ui.dt);
        if let Some(i) = hover_row {
            let target = row_y(i) - top;
            if p.sel_on.pos < 0.05 {
                p.sel_y.snap(target);
            }
            let mut sy = std::mem::replace(&mut p.sel_y, Spring::new(0.0, anim::BLOOM));
            self.magnetic(&mut sy, target, region.x + 5.0, top, region.w - 10.0, row * sc, alpha * p.sel_on.pos.min(1.0));
            p.sel_y = sy;
        }
        if n > 1 {
            let ly = row_y(1) - gap * 0.5 * sc;
            self.ui.line(region.x + 16.0, ly, region.right() - 16.0, ly, 0.8, ui::with_alpha(pal.faint, alpha));
        }
        let mut pick = None;
        for i in 0..n {
            let iy = row_y(i);
            let resp = if open { self.ui.interact(ui::id2(ui::id("share-src"), i as u64), Rect::new(region.x, iy, region.w, row * sc), CursorIcon::Hand) } else { ui::Resp::default() };
            let e = if motion > 0.0 { anim::ease_out_cubic((age - i as f32 * 0.014) / 0.16) } else { 1.0 };
            let ra = alpha * e;
            let cy = iy + row * sc * 0.5;
            let (icon, mut text) = match &p.sources[i] {
                ShareSource::Screen => (Icon::Screen, "entire screen".to_string()),
                ShareSource::Window { title, .. } => (Icon::Image, title.clone()),
            };
            let st = Style::new(Font::Regular, 13.5 * ts, ui::with_alpha(ui::mix(pal.text, pal.ink, resp.hover_t), ra));
            while self.ui.measure(&text, st) > region.w - 70.0 && text.chars().count() > 4 {
                text.pop();
            }
            self.ui.icon(icon, region.x + 24.0, cy, 12.0, ui::with_alpha(ui::mix(pal.soft, pal.ink, resp.hover_t), ra));
            self.ui.label(&text, region.x + 44.0 + (1.0 - e) * -6.0, cy - 9.0 * ts, st, TextFx::None);
            if resp.clicked {
                pick = Some(i);
            }
        }
        self.ui.wants_frame = true;
        if !open {
            return Some(p);
        }
        if let Some(i) = pick {
            self.share_req = Some(ShareReq::Start(p.sources[i].clone()));
            p.closing = Some(self.time);
            return Some(p);
        }
        if (outside.clicked && !region.contains(self.ui.mouse().0, self.ui.mouse().1)) || self.ui.input.take_key(Key::Escape) {
            p.closing = Some(self.time);
        }
        Some(p)
    }
}
