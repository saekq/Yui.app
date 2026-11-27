//! Threads: a small stippled bud grows off the side of a message that sparked one.
//! Clicking it makes the bud bloom into a miniature branch of its own that floats
//! beside the conversation: a stalk of dots with a twig to each reply, tied back to
//! the bud by a living, wavering thread. No panel; just a hush of darkness behind it.
//! It has its own list, its own jump to top and latest, and its own composer.

use super::*;
use crate::anim::Scroller;
use crate::text::{self, Layout};
use crate::textedit::TextEdit;
use crate::ui::Resp;

pub struct ThreadView {
    pub ch: Id,
    pub root: Id,
    pub born: f32,
    pub closing: Option<f32>,
    pub edit: TextEdit,
    pub scroll: Scroller,
    pub seen: usize,
    /// Where the root message's bud sat in the conversation this frame (the living
    /// thread runs from it to the floating branch).
    pub anchor: Option<(f32, f32)>,
    /// Where the thread lands on the floating branch (the branch sprouts from there).
    pub land: Option<f32>,
    pub arrived: Vec<(Id, f32)>,
    pub highlight: Option<(Id, f32)>,
}

/// Width of the drawer for a window this wide.
pub fn drawer_width(w: f32) -> f32 {
    (w * 0.3).clamp(320.0, 430.0)
}

impl App {
    pub(super) fn open_thread(&mut self, ch: Id, root: Id) {
        if let Some(t) = &self.thread {
            if t.ch == ch && t.root == root && t.closing.is_none() {
                return;
            }
        }
        self.thread =
            Some(ThreadView { ch, root, born: self.time, closing: None, edit: TextEdit::default(), scroll: Scroller::new(), seen: 0, anchor: None, land: None, arrived: Vec::new(), highlight: None });
        self.store.mark_thread_read(ch, root);
    }

    pub(super) fn close_thread(&mut self) {
        if let Some(t) = self.thread.as_mut() {
            if t.closing.is_none() {
                t.closing = Some(self.time);
            }
        }
    }

    /// The drawer's share of the screen right now (0 closed, 1 open), for the column.
    pub(super) fn thread_open_for(&self, ch: Id) -> bool {
        self.thread.as_ref().map(|t| t.ch == ch && t.closing.is_none()).unwrap_or(false)
    }

    pub(super) fn thread_ui(&mut self, ch: Id, host: &mut dyn Host) {
        let Some(mut t) = self.thread.take() else { return };
        if t.ch != ch {
            // Another conversation: the drawer belongs to its own conversation only.
            self.thread = Some(t);
            return;
        }
        let pal = self.ui.pal;
        let ts = self.ts();
        let (w, h) = self.logical();
        let motion = self.motion();
        let age = self.time - t.born;
        // Slides in on a spring; closing folds the line first, then the drawer (200 ms).
        let k = match t.closing {
            Some(c) => {
                let ct = self.time - c;
                if motion <= 0.0 || ct >= 0.2 {
                    return;
                }
                1.0 - anim::ease_in_out(((ct - 0.06) / 0.14).max(0.0))
            }
            None => {
                if motion > 0.0 {
                    anim::spring_step(age, anim::SUBTLE.0, anim::SUBTLE.1)
                } else {
                    1.0
                }
            }
        };
        let open = t.closing.is_none();
        let dw = drawer_width(w);
        let x0 = w - dw - 18.0 + (1.0 - k) * (dw * 0.35 + 30.0);
        // leaves the lower right corner to the control pill
        let panel = Rect::new(x0, 18.0, dw, h - 18.0 - 72.0);
        let alpha = k.clamp(0.0, 1.0);
        let still = motion <= 0.0 || self.store.settings.reduced_motion;
        let time = self.time;
        // a hush of darkness behind the branch so it reads (no panel)
        for i in 0..6 {
            let gy = panel.y + panel.h * (i as f32 + 0.5) / 6.0;
            self.ui.glow(panel.cx() + 10.0, gy, panel.w * 0.78, ui::with_alpha(pal.bg, 0.8 * alpha));
        }
        // the stalk of the floating branch: it sprouts up and down from where the
        // thread lands on it, level with the bud it grew from
        let sx = panel.x + 8.0;
        let (top0, bot0) = (panel.y + 14.0, panel.bottom() - 16.0);
        if let Some((_, ay)) = t.anchor {
            t.land = Some(ay.clamp(top0 + 30.0, bot0 - 30.0));
        }
        let land = t.land.unwrap_or(top0 + 60.0);
        let grow = if still { 1.0 } else { anim::spring_step(age - 0.22, 8.0, 0.8) } * if t.closing.is_some() { alpha } else { 1.0 };
        let g = grow.clamp(0.0, 1.03);
        let (stalk_top, stalk_bot) = (land - (land - top0) * g, land + (bot0 - land) * g);
        let sway = |y: f32| if still { 0.0 } else { (y * 0.011 + time * 0.8).sin() * 1.3 };
        let mut yy = stalk_top;
        let mut n = 0u64;
        while yy < stalk_bot {
            let up = (yy - stalk_top) / panel.h.max(1.0);
            for o in [-0.9f32, 0.0, 0.9] {
                n += 1;
                let a = if o == 0.0 { 0.75 } else { 0.32 };
                self.ui.circle(sx + sway(yy) + o, yy, 0.6, ui::with_alpha(ui::mix(pal.particle, pal.ink, 0.25 * (1.0 - up)), a * alpha * (1.0 - 0.5 * up)));
            }
            yy += 2.3;
        }
        let _ = n;
        // the living thread back to the bud on the message it grew from
        if let Some((ax, ay)) = t.anchor {
            let reach = if still { 1.0 } else { anim::ease_out_cubic(((age - 0.02) / 0.3).clamp(0.0, 1.0)) } * alpha;
            // it dips just under the bud's row and runs across to the branch
            let (bx, by) = (sx + sway(land), land);
            let (c1, c2) = ((ax + 30.0, ay + 16.0), (bx - (bx - ax) * 0.35, by + 6.0));
            let len = (bx - ax).hypot(by - ay);
            let steps = ((len / 4.0) as usize).clamp(12, 400);
            for i in 0..steps {
                let u = i as f32 / steps as f32;
                if u > reach {
                    break;
                }
                let v = 1.0 - u;
                let px_ = v * v * v * ax + 3.0 * v * v * u * c1.0 + 3.0 * v * u * u * c2.0 + u * u * u * bx;
                let py_ = v * v * v * ay + 3.0 * v * v * u * c1.1 + 3.0 * v * u * u * c2.1 + u * u * u * by;
                let wv = if still { 0.0 } else { (u * std::f32::consts::PI).sin() * (time * 1.2 + u * 7.0).sin() * 2.6 };
                self.ui.circle(px_, py_ + wv, 0.55, ui::with_alpha(pal.ink, 0.38 * alpha * (0.5 + 0.5 * (u * std::f32::consts::PI).sin())));
            }
            // the head of the thread while it travels
            if reach < 1.0 && reach > 0.0 {
                let u = reach;
                let v = 1.0 - u;
                let hx = v * v * v * ax + 3.0 * v * v * u * c1.0 + 3.0 * v * u * u * c2.0 + u * u * u * bx;
                let hy = v * v * v * ay + 3.0 * v * v * u * c1.1 + 3.0 * v * u * u * c2.1 + u * u * u * by;
                self.ui.glow(hx, hy, 9.0, ui::with_alpha(pal.ink, 0.25));
            }
        }
        // where the thread meets the branch: a small knot
        self.ui.circle(sx + sway(land), land, 1.8, ui::with_alpha(pal.ink, 0.85 * alpha));
        t.anchor = None;
        self.ui.block(panel);
        if k < 1.0 || age < 1.3 || !still {
            self.ui.wants_frame = true;
        }
        let px = panel.x + 22.0;
        let pw = panel.w - 44.0;
        // header
        let hy = panel.y + 20.0;
        self.ui.icon(Icon::Thread, px + 7.0, hy + 12.0, 14.0, ui::with_alpha(pal.soft, alpha));
        self.ui.label("thread", px + 22.0, hy, Style::new(Font::Light, 22.0 * ts, ui::with_alpha(pal.ink, alpha)), TextFx::Appear { t: age - 0.08, stagger: 0.03, rise: 7.0 });
        let place = self.store.channel_title(ch);
        let tw = self.ui.measure("thread", Style::new(Font::Light, 22.0 * ts, pal.ink));
        self.ui.label(&format!("in {place}"), px + 32.0 + tw, hy + 8.0 * ts, Style::new(Font::Regular, 12.0 * ts, ui::with_alpha(pal.dim, alpha)), TextFx::Words { t: age - 0.2, stagger: 0.05 });
        let close = if open { self.ui.interact(ui::id("thread-close"), Rect::new(panel.right() - 40.0, hy - 2.0, 28.0, 28.0), CursorIcon::Hand) } else { Resp::default() };
        self.ui.icon(Icon::Close, panel.right() - 26.0, hy + 12.0, 10.0 * close.scale_quiet(), ui::with_alpha(ui::mix(pal.dim, pal.ink, close.hover_t), alpha));
        if close.clicked {
            t.closing = Some(self.time);
        }
        // the root message
        let Some(root) = self.store.message(ch, t.root).cloned() else {
            t.closing.get_or_insert(self.time);
            self.thread = Some(t);
            return;
        };
        let mut y = hy + 48.0 * ts;
        let root_l = self.thread_text_layout(&root, pw - 26.0);
        let rh = 22.0 * ts + root_l.h;
        self.avatar(root.author, px + 8.0, y + 8.0, 8.0, alpha, root.author == self.store.me);
        let rn = self.store.user(root.author).name.clone();
        let ns = Style::new(Font::Medium, 13.0 * ts, ui::with_alpha(pal.ink, alpha));
        self.ui.label(&rn, px + 24.0, y, ns, TextFx::None);
        let nw = self.ui.measure(&rn, ns);
        self.ui.label(&crate::timefmt::stamp(root.ts), px + 32.0 + nw, y + 1.5, Style::new(Font::Regular, 11.0 * ts, ui::with_alpha(pal.dim, alpha)), TextFx::None);
        self.ui.text(&root_l, px + 24.0, y + 22.0 * ts, alpha, TextFx::Arrive { t: age - 0.1 });
        y += rh + 14.0;
        let replies: Vec<Message> = self.store.thread(ch, t.root).into_iter().cloned().collect();
        let n = replies.len();
        let label = match n {
            0 => "no replies yet".to_string(),
            1 => "1 reply".to_string(),
            _ => format!("{n} replies"),
        };
        let ls = Style::new(Font::Regular, 11.5 * ts, ui::with_alpha(pal.dim, alpha));
        let lw = self.ui.measure(&label, ls);
        self.ui.label(&label, px, y - 7.0 * ts, ls, TextFx::None);
        self.ui.line(px + lw + 10.0, y, panel.right() - 22.0, y, 0.7, ui::with_alpha(pal.faint, alpha));
        y += 12.0;
        // composer at the bottom
        let comp_y = panel.bottom() - 54.0 * ts;
        let list_top = y;
        let list_bottom = comp_y - 16.0;
        let view_h = (list_bottom - list_top).max(40.0);
        // replies: bottom-anchored, newest last, scrolls on its own
        let mut items: Vec<(Message, Layout, f32)> = Vec::with_capacity(n);
        let mut total = 0.0;
        for r in &replies {
            let l = self.thread_text_layout(r, pw - 26.0);
            let ih = 24.0 * ts + l.h + 12.0 + if r.quote.is_some() { self.quote_height(r) } else { 0.0 };
            total += ih;
            items.push((r.clone(), l, ih));
        }
        if n != t.seen {
            if n > t.seen && t.seen != 0 {
                if let Some(last) = replies.last() {
                    t.arrived.push((last.id, self.time));
                }
                if t.scroll.target() < 6.0 {
                    t.scroll.scroll_to(0.0);
                }
            }
            t.seen = n;
            self.store.mark_thread_read(ch, t.root);
        }
        t.scroll.set_max(total - view_h);
        let over = self.ui.hovering(Rect::new(panel.x, list_top, panel.w, view_h));
        if over && self.ui.input.wheel.1 != 0.0 && open {
            t.scroll.scroll_by(self.ui.input.wheel.1 * 104.0);
        }
        t.scroll.update(self.ui.dt);
        if motion <= 0.0 {
            let tt = t.scroll.target().clamp(0.0, t.scroll.max);
            t.scroll.jump(tt);
        }
        if t.scroll.is_moving() {
            self.ui.wants_frame = true;
        }
        let off = (t.scroll.pos * self.scale).round() / self.scale;
        self.ui.push_clip(Rect::new(panel.x, list_top - 2.0, panel.w, view_h + 4.0));
        // A short thread reads from the top, right under its root; a long one sits on its newest reply.
        let mut yb = if total < view_h { list_top + total } else { list_bottom + off };
        let mut acts: Vec<chat::MsgAction> = Vec::new();
        for (m, l, ih) in items.iter().rev() {
            let top = yb - ih;
            yb = top;
            if top > list_bottom + 20.0 {
                continue;
            }
            if top + ih < list_top - 20.0 {
                break;
            }
            let at = t.arrived.iter().find(|a| a.0 == m.id).map(|a| self.time - a.1);
            let (dy, a_in) = match at {
                Some(tt) if tt < 0.3 && motion > 0.0 => {
                    let e = anim::ease_out_cubic(tt / 0.18);
                    self.ui.wants_frame = true;
                    ((1.0 - e) * 4.0, e)
                }
                _ => (0.0, 1.0),
            };
            let hl = t.highlight.filter(|h| h.0 == m.id).map(|h| self.time - h.1).filter(|&x| x < 2.0);
            if let Some(ht) = hl {
                let kk = (1.0 - ht / 2.0).powf(1.4);
                self.ui.rect(Rect::new(panel.x + 10.0, top - 2.0, panel.w - 20.0, ih - 4.0), ui::with_alpha(pal.ink, 0.07 * kk), 8.0);
                self.ui.wants_frame = true;
            }
            let ra = alpha * a_in;
            let ty = top + dy;
            // a twig from the branch's stalk out to each reply
            if ty + 8.0 < stalk_bot {
                let x_from = sx + sway(ty + 8.0);
                let x_to = px - 1.0;
                for j in 0..7 {
                    let u = (j as f32 + 0.5) / 7.0;
                    let lift = (u * std::f32::consts::PI).sin() * -2.0;
                    self.ui.circle(x_from + (x_to - x_from) * u, ty + 8.0 + lift, 0.55, ui::with_alpha(pal.particle, ra * (0.75 - 0.3 * u)));
                }
            }
            self.avatar(m.author, px + 8.0, ty + 8.0, 7.5, ra, m.author == self.store.me);
            let name = self.store.user(m.author).name.clone();
            let ns = Style::new(Font::Medium, 12.5 * ts, ui::with_alpha(pal.ink, ra));
            self.ui.label(&name, px + 24.0, ty, ns, TextFx::None);
            let nw = self.ui.measure(&name, ns);
            self.ui.label(&crate::timefmt::stamp(m.ts), px + 32.0 + nw, ty + 1.5, Style::new(Font::Regular, 10.5 * ts, ui::with_alpha(pal.dim, ra)), TextFx::None);
            let mut by = ty + 22.0 * ts;
            if let Some((qc, qm)) = m.quote {
                self.draw_quote(m.id, qc, qm, px + 24.0, by + 2.0, pw - 26.0, ra, &mut acts);
                by += self.quote_height(m);
            }
            self.ui.text(l, px + 24.0, by, ra, TextFx::None);
        }
        self.ui.pop_clip();
        for a in acts {
            if let chat::MsgAction::JumpTo(c, id) = a {
                self.jump_to(c, id);
            }
        }
        // jump to top / latest inside the thread
        let near_top = t.scroll.max - t.scroll.pos < 6.0;
        let near_bottom = t.scroll.pos < 6.0;
        if t.scroll.max > 40.0 && open {
            let bx = panel.right() - 30.0;
            if !near_top {
                let r = self.ui.interact(ui::id("thread-top"), Rect::new(bx - 13.0, list_top + 4.0, 26.0, 26.0), CursorIcon::Hand);
                self.round_button(Icon::ToTop, bx, list_top + 17.0, &r, alpha);
                if r.clicked {
                    let m = t.scroll.max;
                    t.scroll.scroll_to(m);
                }
            }
            if !near_bottom {
                let r = self.ui.interact(ui::id("thread-bottom"), Rect::new(bx - 13.0, list_bottom - 30.0, 26.0, 26.0), CursorIcon::Hand);
                self.round_button(Icon::ToBottom, bx, list_bottom - 17.0, &r, alpha);
                if r.clicked {
                    t.scroll.scroll_to(0.0);
                }
            }
        }
        // the thread's own composer
        self.ui.line(px, comp_y + 30.0 * ts, panel.right() - 22.0, comp_y + 30.0 * ts, 0.8, ui::with_alpha(pal.faint, alpha));
        let focus_mine = open && self.ui.focus == Some(ui::id("thread-composer"));
        let area = Rect::new(px - 4.0, comp_y - 4.0, pw + 8.0, 36.0 * ts);
        let ares = if open { self.ui.interact(ui::id("thread-composer-area"), area, CursorIcon::Text) } else { Resp::default() };
        if ares.pressed {
            self.ui.focus = Some(ui::id("thread-composer"));
        }
        let st = Style::new(Font::Regular, 14.0 * ts, ui::with_alpha(pal.ink, alpha));
        let mut submit = false;
        if focus_mine {
            let mut keys = std::mem::take(&mut self.ui.input.keys);
            let mut txt = std::mem::take(&mut self.ui.input.text);
            let r = t.edit.handle(&mut keys, &mut txt, host, self.time, false, None);
            if r.escape {
                // Escape leaves the thread composer; it does not also step out of the view.
                keys.retain(|k| k.0 != Key::Escape);
                self.ui.focus = None;
            }
            self.ui.input.keys = keys;
            self.ui.input.text = txt;
            submit = r.submit;
        }
        let text_now = t.edit.text();
        if text_now.is_empty() {
            let ph = if focus_mine { "reply in this thread" } else { "click to reply in this thread" };
            self.ui.label(ph, px, comp_y + 4.0, Style::new(Font::Italic, 13.5 * ts, ui::with_alpha(pal.faint, alpha)), TextFx::Arrive { t: age - 0.3 });
        }
        let l = text::layout_plain(&mut self.ui.fonts, &text_now, st, f32::INFINITY, 22.0 * ts);
        let born = t.edit.born.clone();
        let time = self.time;
        self.ui.text_ex(&l, px, comp_y + 4.0, alpha, TextFx::None, |g| {
            let a = time - born.get(g.idx as usize).copied().unwrap_or(-9.0);
            if a > 0.6 || motion <= 0.0 {
                return None;
            }
            let kk = anim::spring_step(a, 24.0, 0.42);
            Some((0.0, (1.0 - kk) * 7.0, 0.6 + 0.4 * kk, (a * 14.0).clamp(0.0, 1.0)))
        });
        if focus_mine {
            let cx = px + l.caret_x.get(t.edit.cursor).copied().unwrap_or(0.0) + 1.0;
            let since = self.time - t.edit.last_edit;
            let pulse = if since < 0.5 || motion <= 0.0 { 1.0 } else { 0.55 + 0.45 * ((since - 0.5) * std::f32::consts::TAU / 1.15).cos() };
            self.ui.line(cx, comp_y + 7.0, cx, comp_y + 24.0 * ts, 1.3, ui::with_alpha(pal.ink, pulse * alpha));
            self.ui.wants_frame = true;
        }
        if submit && !text_now.trim().is_empty() {
            let me = self.store.me;
            let id = self.store.post_ex(ch, me, text_now.trim().to_string(), None, None, Some(t.root), Vec::new(), now());
            t.edit.clear();
            t.arrived.push((id, self.time));
            t.scroll.scroll_to(0.0);
            self.sent_at = self.time;
            self.sim.on_user_post(&self.store, ch, id, self.time);
        }
        // Escape closes the drawer when its composer is not focused.
        if open && !focus_mine && matches!(self.overlay, Overlay::None) && self.ui.input.take_key(Key::Escape) {
            t.closing = Some(self.time);
        }
        let _ = h;
        self.thread = Some(t);
    }

    fn thread_text_layout(&mut self, m: &Message, w: f32) -> Layout {
        let ts = self.ts();
        let pal = self.ui.pal;
        let st = Style::new(Font::Regular, 13.5 * ts, pal.text);
        let t = crate::markdown::plain(&m.text);
        text::layout_plain(&mut self.ui.fonts, &t, st, w, 20.0 * ts)
    }

    /// A small round glass button with an icon (jump controls and the like).
    pub(super) fn round_button(&mut self, icon: Icon, cx: f32, cy: f32, r: &Resp, alpha: f32) {
        let pal = self.ui.pal;
        let sc = r.scale();
        let rad = 13.0 * sc;
        let rect = Rect::new(cx - rad, cy - rad + r.lift(), rad * 2.0, rad * 2.0);
        self.ui.rect(rect, ui::with_alpha(pal.bg, 0.72 * alpha), rad);
        self.ui.rect(rect, ui::with_alpha(pal.ink, (0.05 + 0.06 * r.hover_t) * alpha), rad);
        self.ui.rect_stroke(rect, ui::with_alpha(ui::mix(pal.faint, pal.soft, r.hover_t), alpha), rad, 1.0);
        let bl = r.bloom();
        if bl > 0.0 {
            self.ui.glow(cx, cy, 26.0, ui::with_alpha(pal.ink, 0.1 * bl));
        }
        self.ui.icon(icon, cx, rect.cy(), 11.0 * sc, ui::with_alpha(ui::mix(pal.soft, pal.ink, r.hover_t), alpha));
    }
}
