//! The web tether, on Yui's side: /tether in a conversation opens it (the link is
//! copied, ready to send to a friend's phone), /tether stop closes it. While friends
//! are joined through it a thin glowing dotted line runs from the conversation's
//! branch off the right side of the window, and a small orb for each of them floats
//! out along it. What they write arrives in the conversation under their name, marked
//! as from a phone. Click the knot where the line leaves the branch to cut it.

use super::App;
use crate::anim;
use crate::model::{now, Id, Presence, User};
use crate::platform::{CursorIcon, Host};
use crate::tether::{Mode, Tether};
use crate::ui::{self, Rect};
use std::time::Duration;

pub struct TetherState {
    pub ch: Id,
    pub tether: Tether,
    pub born: f32,
    copy: Option<String>,
    synced_at: f32,
    synced_version: u64,
    /// Guests seen, and when each first came (for the spark along the line).
    seen: Vec<(String, f32)>,
}

impl App {
    pub(super) fn start_tether(&mut self, ch: Id) {
        let title = self.store.channel_title(ch);
        match Tether::start(&title, Mode::Chat) {
            Some(t) => {
                let url = t.url.clone();
                self.tether = Some(TetherState { ch, tether: t, born: self.time, copy: Some(url.clone()), synced_at: -9.0, synced_version: 0, seen: Vec::new() });
                self.toast_note(&format!("tether link copied: {url} (phones on the same Wi-Fi)"));
                // the test harness needs the link to play the phone
                #[cfg(feature = "autotest")]
                if self.autotest.is_some() {
                    if let Ok(d) = std::env::var("YUI_SHOT_DIR") {
                        let _ = std::fs::write(format!("{d}/tether.txt"), &url);
                    }
                }
            }
            None => self.toast_note("the tether could not open (is something else using ports 7790 to 7799?)"),
        }
    }

    pub(super) fn stop_tether(&mut self) {
        if self.tether.take().is_some() {
            self.toast_note("the tether is cut");
        }
    }

    /// Every frame: the link to the clipboard, the conversation out to the phones,
    /// and what they wrote in.
    pub(super) fn tend_tether(&mut self, host: &mut dyn Host) {
        let t = self.time;
        let Some(ts) = self.tether.as_mut() else { return };
        if let Some(url) = ts.copy.take() {
            host.set_clipboard_text(&url);
        }
        let ch = ts.ch;
        if self.store.channel(ch).is_none() {
            self.tether = None;
            return;
        }
        // the conversation out (when it changed, at most twice a second)
        let version = self.store.version;
        if version != ts.synced_version && t - ts.synced_at > 0.5 {
            ts.synced_version = version;
            ts.synced_at = t;
            let msgs: Vec<(u64, String, String)> = self
                .store
                .channel(ch)
                .map(|c| {
                    let tl: Vec<_> = c.messages.iter().filter(|m| self.store.in_timeline(ch, m)).collect();
                    tl.iter()
                        .rev()
                        .take(60)
                        .rev()
                        .map(|m| {
                            let who = m.tag("as").map(|s| s.to_string()).unwrap_or_else(|| self.store.user(m.author).name.clone());
                            let mut text = crate::markdown::plain(&m.text);
                            if !m.attachments.is_empty() {
                                text.push_str(if text.is_empty() { "(a picture)" } else { " (and a picture)" });
                            }
                            if let Some(r) = m.tag("roll") {
                                text = format!("rolled {}", r.split(':').take(2).collect::<Vec<_>>().join(", got "));
                            }
                            (m.id, who, text)
                        })
                        .collect()
                })
                .unwrap_or_default();
            if let Some(ts) = self.tether.as_ref() {
                let mut sh = ts.tether.shared.lock().unwrap_or_else(|e| e.into_inner());
                sh.messages = msgs;
            }
        }
        // what came in from the phones
        let (inbox, guests): (Vec<(String, String)>, Vec<String>) = match self.tether.as_ref() {
            Some(ts) => {
                let mut sh = ts.tether.shared.lock().unwrap_or_else(|e| e.into_inner());
                let g = sh.guests.iter().filter(|g| g.1.elapsed() < Duration::from_secs(20)).map(|g| g.0.clone()).collect();
                (std::mem::take(&mut sh.inbox), g)
            }
            None => return,
        };
        if let Some(ts) = self.tether.as_mut() {
            for g in &guests {
                if !ts.seen.iter().any(|s| &s.0 == g) {
                    ts.seen.push((g.clone(), t));
                }
            }
            ts.seen.retain(|s| guests.contains(&s.0));
        }
        for (name, text) in inbox {
            let handle: String = format!("{}-phone", name.to_lowercase().chars().filter(|c| c.is_alphanumeric()).take(20).collect::<String>());
            let uid = match self.store.users.iter().find(|u| u.username == handle).map(|u| u.id) {
                Some(id) => id,
                None => {
                    let id = self.store.new_id();
                    self.store.users.push(User {
                        id,
                        username: handle.clone(),
                        name: format!("{name} (phone)"),
                        pronouns: String::new(),
                        bio: "joined through a web tether".into(),
                        status: String::new(),
                        presence: Presence::Online,
                        friend: false,
                        blocked: false,
                        request_in: false,
                        request_out: false,
                        since: now(),
                        avatar: Vec::new(),
                    });
                    id
                }
            };
            if self.store.user(uid).blocked {
                continue;
            }
            let id = self.store.post(ch, uid, text, None, Vec::new(), now());
            if let Some(st) = self.chats.get_mut(&ch) {
                st.arrived(id, t);
            }
            self.notify(ch, id);
            self.fox_watch(ch, id);
        }
    }

    /// The tether on the tree: the line off the window's edge, and an orb per friend.
    pub(super) fn tether_ui(&mut self) {
        let Some(ts) = self.tether.as_ref() else { return };
        let (ch, born) = (ts.ch, ts.born);
        let seen = ts.seen.clone();
        let t = self.time;
        let pal = self.ui.pal;
        let still = self.motion() <= 0.0 || self.store.settings.reduced_motion;
        let alpha = self.tree_alpha() * self.fell_tree_alpha();
        let Some((li, si)) = self.star_sub(ch) else { return };
        let Some(tip) = self.sub_tip(li, si) else { return };
        let (ox, oy, z) = self.tree_xf();
        let from = (tip.0 * z + ox, tip.1 * z + oy);
        let (w, _) = self.logical();
        let to = (w + 20.0, from.1 - 40.0);
        // it shoots out when it opens (and brightens while someone is on it)
        let shoot = if still { 1.0 } else { anim::ease_out_cubic(((t - born) / 0.5).clamp(0.0, 1.0)) };
        let live = !seen.is_empty();
        let len = ((to.0 - from.0).hypot(to.1 - from.1)).max(1.0);
        let n = (len / 4.0) as usize;
        let point = |u: f32| (from.0 + (to.0 - from.0) * u, from.1 + (to.1 - from.1) * u - (u * std::f32::consts::PI).sin() * 30.0);
        for j in 0..n {
            let u = j as f32 / n as f32;
            if u > shoot {
                break;
            }
            let shimmer = if still { 1.0 } else { 0.6 + 0.4 * (t * 3.0 - u * 20.0).sin() };
            let p = point(u);
            self.ui.circle(p.0, p.1, 0.6, ui::with_alpha(pal.ink, alpha * (if live { 0.55 } else { 0.25 }) * shimmer));
        }
        // the friends on it: an orb each, drifting out near the far end
        for (i, (name, since)) in seen.iter().enumerate() {
            let arrive = if still { 1.0 } else { anim::ease_out_cubic(((t - since) / 1.2).clamp(0.0, 1.0)) };
            let home = 0.62 + 0.3 * ((i as f32 * 0.37) % 1.0);
            let drift = if still { 0.0 } else { (t * 0.4 + i as f32).sin() * 0.03 };
            let u = 1.0 - (1.0 - home - drift) * arrive;
            let p = point(u.clamp(0.0, 1.0));
            self.ui.glow(p.0, p.1, 9.0, ui::with_alpha(pal.ink, alpha * 0.3));
            self.ui.circle(p.0, p.1, 2.0, ui::with_alpha(pal.ink, alpha));
            let id = ui::id2(ui::id("tether-orb"), anim::hash_str(name));
            let r = self.ui.interact(id, Rect::new(p.0 - 7.0, p.1 - 7.0, 14.0, 14.0), CursorIcon::Arrow);
            if r.hover_t > 0.3 {
                self.hints.extra.push((id, format!("{name}, on a phone")));
            }
        }
        // the knot at the branch: cut it here
        let kid = ui::id("tether-knot");
        let kr = self.ui.interact(kid, Rect::new(from.0 - 8.0, from.1 - 8.0, 16.0, 16.0), CursorIcon::Hand);
        self.ui.ring(from.0, from.1, 3.0 + kr.hover_t, 0.9, ui::with_alpha(pal.ink, alpha * (0.6 + 0.4 * kr.hover_t)));
        if kr.hover_t > 0.3 {
            self.hints.extra.push((kid, "the tether to phones: click to cut it".to_string()));
        }
        if kr.clicked {
            self.stop_tether();
        }
        if !still {
            self.ui.wants_frame = true;
        }
    }
}
