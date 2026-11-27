//! The saved library and the updates (activity) view.

use super::App;
use crate::anim::Scroller;
use crate::font::Font;
use crate::model::*;
use crate::platform::CursorIcon;
use crate::text::Style;
use crate::ui::{self, Rect, TextFx};

pub struct ListState {
    pub scroll: Scroller,
}

impl App {
    fn list_header(&mut self, title: &str, sub: &str) -> (f32, f32, f32) {
        let pal = self.ui.pal;
        let ts = self.ts();
        let (x, w) = self.column();
        let age = self.time - self.view_changed_at;
        self.ui.label(title, x, 52.0, Style::new(Font::Light, 30.0 * ts, pal.ink), TextFx::Appear { t: age - 0.1, stagger: 0.02, rise: 8.0 });
        if !sub.is_empty() {
            self.ui.label(sub, x, 96.0 * ts, Style::new(Font::Regular, 13.0 * ts, pal.dim), TextFx::Appear { t: age - 0.2, stagger: 0.01, rise: 4.0 });
        }
        (x, w, 136.0 * ts)
    }

    /// Scrollable list of entries; each entry is drawn by `draw` and returns its height.
    fn scroll_list(&mut self, key: &str, top: f32, total: f32) -> f32 {
        let (_, h) = self.logical();
        let view_h = (h - 150.0 - top).max(100.0);
        let sid = ui::id(key);
        let wheel = self.ui.input.wheel.1;
        let (x, w) = self.column();
        let over = self.ui.hovering(Rect::new(x - 20.0, top, w + 40.0, view_h));
        let st = self.lists.entry(sid).or_insert_with(|| ListState { scroll: Scroller::new() });
        st.scroll.set_max(total - view_h);
        if over && wheel != 0.0 {
            st.scroll.scroll_by(-wheel * 90.0);
        }
        st.scroll.update(self.ui.dt);
        if st.scroll.is_moving() {
            self.ui.wants_frame = true;
        }
        st.scroll.pos
    }

    pub fn saved_view(&mut self) {
        let pal = self.ui.pal;
        let ts = self.ts();
        let n = self.store.saved.len();
        let sub = if n == 0 { String::new() } else { format!("{n} saved") };
        let (x, w, top) = self.list_header("saved", &sub);
        let age = self.time - self.view_changed_at;
        if n == 0 {
            self.ui.label("nothing saved yet", x, top, Style::new(Font::Regular, 14.0 * ts, pal.dim), TextFx::Appear { t: age - 0.3, stagger: 0.01, rise: 4.0 });
            return;
        }
        let items: Vec<SavedItem> = self.store.saved.iter().rev().cloned().collect();
        let (_, h) = self.logical();
        let row_h = 92.0 * ts;
        let off = self.scroll_list("saved-list", top, items.len() as f32 * row_h);
        self.ui.push_clip(Rect::new(x - 30.0, top - 10.0, w + 60.0, h - top - 140.0));
        let mut open = None;
        let mut remove = None;
        for (i, it) in items.iter().enumerate() {
            let y = top + i as f32 * row_h - off;
            if y < top - row_h || y > h {
                continue;
            }
            let Some(m) = self.store.message(it.channel, it.message).cloned() else { continue };
            let author = self.store.user(m.author).name.clone();
            let place = self.store.channel_title(it.channel);
            let rid = ui::id2(ui::id("saved-row"), it.message);
            let resp = self.ui.interact(rid, Rect::new(x - 10.0, y - 6.0, w + 20.0, row_h - 8.0), CursorIcon::Hand);
            let fx = TextFx::Appear { t: age - 0.25 - i as f32 * 0.05, stagger: 0.008, rise: 5.0 };
            self.avatar(m.author, x + 8.0, y + 8.0, 8.0, 0.9, m.author == self.store.me);
            self.ui.label(&author, x + 24.0, y, Style::new(Font::Medium, 13.0 * ts, ui::mix(pal.text, pal.ink, resp.hover_t)), fx);
            let aw = self.ui.measure(&author, Style::new(Font::Medium, 13.0 * ts, pal.text));
            self.ui.label(&format!("in {place}   {}", crate::timefmt::stamp(m.ts)), x + 32.0 + aw, y + 1.0, Style::new(Font::Regular, 11.5 * ts, pal.dim), fx);
            let plain = crate::markdown::plain(&m.text);
            let l = crate::text::layout_plain(&mut self.ui.fonts, &plain, Style::new(Font::Regular, 14.0 * ts, pal.text), w - 120.0, 21.0 * ts);
            let lines = l.lines.len().min(2);
            let mut lt = l.clone();
            if l.lines.len() > 2 {
                let cut = l.lines[1].g1;
                lt.glyphs.truncate(cut);
            }
            self.ui.text(&lt, x + 24.0, y + 20.0 * ts, 1.0, fx);
            let _ = lines;
            if self.text_button(&format!("saved-open{}", it.message), "open", x + w - 80.0, y) {
                open = Some((it.channel, it.message));
            }
            if self.text_button(&format!("saved-rm{}", it.message), "remove", x + w - 80.0, y + 24.0 * ts) {
                remove = Some((it.channel, it.message));
            } else if resp.clicked && open.is_none() {
                open = Some((it.channel, it.message));
            }
        }
        self.ui.pop_clip();
        if let Some((c, m)) = remove {
            self.store.toggle_saved(c, m);
        } else if let Some((c, m)) = open {
            self.jump_to(c, m);
        }
    }

    pub fn updates_view(&mut self) {
        let pal = self.ui.pal;
        let ts = self.ts();
        let unread = self.store.unread_activity();
        let sub = if unread > 0 { format!("{unread} new") } else { String::new() };
        let (x, w, top) = self.list_header("updates", &sub);
        let age = self.time - self.view_changed_at;
        let (_, h) = self.logical();
        if unread > 0 && self.text_button("updates-readall", "mark all read", x + w - 110.0, 60.0) {
            for a in self.store.activity.iter_mut() {
                a.read = true;
            }
            self.store.touch();
        }
        let mut rows: Vec<(i64, u8, Id, Id, Id, bool)> = self.store.activity.iter().map(|a| (a.ts, a.kind.code(), a.channel, a.message, a.user, a.read)).collect();
        for u in self.store.users.iter().filter(|u| u.request_in) {
            rows.push((now() - 600, ActivityKind::FriendRequest.code(), 0, 0, u.id, false));
        }
        rows.sort_by_key(|r| -r.0);
        if rows.is_empty() {
            self.ui.label("all quiet", x, top, Style::new(Font::Regular, 14.0 * ts, pal.dim), TextFx::Appear { t: age - 0.3, stagger: 0.01, rise: 4.0 });
            return;
        }
        let row_h = 78.0 * ts;
        let off = self.scroll_list("updates-list", top, rows.len() as f32 * row_h);
        self.ui.push_clip(Rect::new(x - 30.0, top - 10.0, w + 60.0, h - top - 140.0));
        let mut open = None;
        for (i, (ts_, kind, ch, msg, user, read)) in rows.into_iter().enumerate() {
            let y = top + i as f32 * row_h - off;
            if y < top - row_h || y > h {
                continue;
            }
            let fx = TextFx::Appear { t: age - 0.25 - i as f32 * 0.05, stagger: 0.008, rise: 5.0 };
            let name = self.store.user(user).name.clone();
            let kind = ActivityKind::from_code(kind);
            let what = match kind {
                ActivityKind::Mention => format!("{name} mentioned you in {}", self.store.channel_title(ch)),
                ActivityKind::Reply => format!("{name} replied to you in {}", self.store.channel_title(ch)),
                ActivityKind::Reaction => format!("{name} reacted in {}", self.store.channel_title(ch)),
                ActivityKind::FriendRequest => format!("{name} wants to be friends"),
            };
            let rid = ui::id2(ui::id("upd-row"), msg ^ user.wrapping_mul(977));
            let resp = self.ui.interact(rid, Rect::new(x - 10.0, y - 6.0, w + 20.0, row_h - 8.0), CursorIcon::Hand);
            if !read {
                self.ui.circle(x - 12.0, y + 8.0, 2.4, pal.ink);
            }
            self.avatar(user, x + 8.0, y + 8.0, 8.0, 0.9, false);
            let col = if read { pal.soft } else { pal.text };
            self.ui.label(&what, x + 24.0, y, Style::new(Font::Regular, 13.5 * ts, ui::mix(col, pal.ink, resp.hover_t)), fx);
            self.ui.label(&crate::timefmt::ago(ts_), x + 24.0, y + 40.0 * ts, Style::new(Font::Regular, 11.0 * ts, pal.faint), fx);
            if kind == ActivityKind::FriendRequest {
                let by = y + 20.0 * ts;
                if self.text_button(&format!("upd-acc{user}"), "accept", x + 24.0, by) {
                    if let Some(u) = self.store.user_mut(user) {
                        u.request_in = false;
                        u.friend = true;
                    }
                    self.store.touch();
                }
                if self.text_button(&format!("upd-dec{user}"), "decline", x + 94.0, by) {
                    if let Some(u) = self.store.user_mut(user) {
                        u.request_in = false;
                    }
                    self.store.touch();
                }
            } else if let Some(m) = self.store.message(ch, msg) {
                let plain = crate::markdown::plain(&m.text);
                let st = Style::new(Font::Regular, 13.0 * ts, pal.dim);
                let mut t = plain.clone();
                let mut cut = false;
                while self.ui.measure(&t, st) > w - 60.0 && t.chars().count() > 3 {
                    t.pop();
                    cut = true;
                }
                if cut {
                    t.push_str("...");
                }
                self.ui.label(&t, x + 24.0, y + 20.0 * ts, st, fx);
                if resp.clicked {
                    open = Some((ch, msg));
                }
            }
        }
        self.ui.pop_clip();
        if let Some((c, m)) = open {
            self.jump_to(c, m);
        }
    }
}
