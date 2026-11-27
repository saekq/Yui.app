//! Binds at work: keys pressed inside Yui, system wide shortcuts arriving from the
//! operating system, and what every action does.

use super::App;
use super::{Branch, Overlay, SubTarget, View};
use crate::binds::{self, Action, Chord};
use crate::model::*;
use crate::platform::{Host, Key};

/// What the app last asked the system for, and which of those are live.
#[derive(Default)]
pub struct Globals {
    pub sent: Option<Vec<(u32, Chord, bool)>>,
    /// Live per action number.
    pub live: Vec<(u32, bool)>,
}

impl Globals {
    pub fn live(&self, action_index: u32) -> Option<bool> {
        self.live.iter().find(|x| x.0 == action_index).map(|x| x.1)
    }
}

impl App {
    /// Claim the system wide shortcuts when they changed (or were turned off).
    pub(super) fn sync_globals(&mut self, host: &mut dyn Host) {
        let want = if self.store.settings.global_keys { binds::globals(&self.store.settings.binds) } else { Vec::new() };
        if self.globals.sent.as_ref() == Some(&want) {
            return;
        }
        let live = host.set_global_binds(&want);
        // where the system has no such thing (the test host) nothing is "taken"
        let supported = host.global_binds_supported();
        self.globals.live = want.iter().enumerate().map(|(i, w)| (w.0, live.get(i).copied().unwrap_or(!supported))).collect();
        self.globals.sent = Some(want);
    }

    /// Something is taking typed text: a plain key types instead of firing a bind.
    fn typing(&self) -> bool {
        self.ui.focus.is_some() || matches!(self.view, View::Channel(_)) || matches!(self.overlay, Overlay::Palette(_) | Overlay::Search(_) | Overlay::Cloud(_) | Overlay::Spore(_))
    }

    /// A key chosen in settings is being listened for: nothing fires meanwhile.
    fn capturing(&self) -> bool {
        matches!(&self.overlay, Overlay::Settings(s) if s.capture.is_some())
    }

    /// Keys pressed inside Yui that are bound to something. Runs before the views see
    /// the keys; a key that fires is taken.
    pub(super) fn bound_keys(&mut self) {
        if self.capturing() {
            return;
        }
        let typing = self.typing();
        let overlay = !matches!(self.overlay, Overlay::None);
        // held binds end when their key comes up (or the window loses the keyboard)
        let ups: Vec<Key> = self.ui.input.keys_up.clone();
        let mut released = Vec::new();
        self.held_binds.retain(|(a, k)| {
            if ups.contains(k) {
                released.push(*a);
                false
            } else {
                true
            }
        });
        for a in released {
            self.run_action(a, false);
        }
        let globals_on = self.store.settings.global_keys;
        let mut i = 0;
        while i < self.ui.input.keys.len() {
            let (key, mods, repeat) = self.ui.input.keys[i];
            let chord = Chord::of(key, mods);
            let found = binds::here_action(&self.store.settings.binds, key, mods);
            // a mouse side button bound system wide is reported by the system (the hook
            // sees it in here too): don't let it fire twice
            let global_mouse = globals_on && matches!(key, Key::Mouse(_)) && self.store.settings.binds.iter().any(|b| b.anywhere == Some(chord));
            let Some(a) = found.filter(|_| !global_mouse) else {
                i += 1;
                continue;
            };
            if typing && chord.types() {
                i += 1;
                continue;
            }
            // with an overlay open only the call, and the overlay's own key, go through
            let allowed = !overlay
                || binds::info_of(a).group == 0
                || matches!((a, &self.overlay), (Action::Anywhere, Overlay::Palette(_)) | (Action::Search, Overlay::Search(_) | Overlay::Cloud(_)) | (Action::Settings, Overlay::Settings(_)));
            if !allowed {
                i += 1;
                continue;
            }
            self.ui.input.keys.remove(i);
            if repeat {
                continue;
            }
            if binds::info_of(a).hold {
                if !self.held_binds.iter().any(|h| h.0 == a) {
                    self.held_binds.push((a, key));
                    self.run_action(a, true);
                }
            } else {
                self.run_action(a, true);
            }
        }
    }

    /// A system wide shortcut arrived (Yui may be in the background).
    pub(super) fn global_event(&mut self, id: u32, down: bool) {
        if let Some(a) = binds::action_by_index(id) {
            if down || binds::info_of(a).hold {
                self.run_action(a, down);
            }
        }
    }

    /// Let go of every held bind (the window lost the keyboard).
    pub(super) fn release_held(&mut self) {
        let held: Vec<Action> = self.held_binds.drain(..).map(|h| h.0).collect();
        for a in held {
            self.run_action(a, false);
        }
    }

    pub(super) fn run_action(&mut self, a: Action, down: bool) {
        let in_call = self.voice.channel.is_some();
        match a {
            Action::Talk => {
                self.voice.ptt_down = down;
                return;
            }
            _ if !down => return,
            Action::Mute => {
                self.voice.toggle_mute(self.time);
                self.breeze_here();
            }
            Action::Deafen => {
                self.voice.toggle_deafen(self.time);
                self.breeze_here();
            }
            Action::OpenMic => {
                self.store.settings.push_to_talk = !self.store.settings.push_to_talk;
                self.store.touch();
                let n = if self.store.settings.push_to_talk { "push to talk" } else { "open mic" };
                self.toast_note(n);
                self.breeze_here();
            }
            Action::Share if in_call => {
                if self.sharing() {
                    self.share_req = Some(super::share::ShareReq::Stop);
                } else {
                    // the stage grows out of the corner
                    let p = self.corner_place();
                    self.share_origin = crate::ui::Rect::new(p.x - 40.0, p.y - 120.0, 80.0, 80.0);
                    self.share_req = Some(super::share::ShareReq::Start(crate::platform::ShareSource::Screen));
                }
            }
            Action::Share => {}
            Action::Leave => self.leave_voice(),
            Action::Rejoin => {
                if let Some(ch) = self.last_voice.filter(|_| !in_call) {
                    if self.store.channel(ch).is_some() {
                        self.open_channel(ch);
                    }
                }
            }
            Action::Anywhere => {
                self.overlay = if matches!(self.overlay, Overlay::Palette(_)) { Overlay::None } else { Overlay::palette(self.time) };
            }
            Action::Search => {
                // in a conversation the Pollen Cloud searches it; again (or anywhere else)
                // the Echo Pool searches everything; again closes it
                match std::mem::replace(&mut self.overlay, Overlay::None) {
                    Overlay::Search(mut s) => {
                        if s.closing.is_none() {
                            s.closing = Some(self.time);
                        }
                        self.overlay = Overlay::Search(s);
                    }
                    Overlay::Cloud(c) => {
                        self.overlay = Overlay::search_with(self.time, &c.edit.text());
                        self.pool_open = true;
                        self.aim_camera();
                    }
                    _ => {
                        if let View::Channel(ch) = self.view {
                            self.overlay = Overlay::Cloud(Box::new(super::overlays::Cloud::new(ch, self.time)));
                        } else {
                            self.overlay = Overlay::search(self.time);
                            self.pool_open = true;
                            self.aim_camera();
                        }
                    }
                }
            }
            Action::Settings => self.toggle_settings(),
            Action::Home => self.go(View::Home),
            Action::Back => self.back(),
            Action::PrevChannel => self.step_channel(-1),
            Action::NextChannel => self.step_channel(1),
            Action::NextUnread => self.next_unread(),
            Action::Latest => {
                if let Some(ch) = self.current_channel() {
                    if let Some(s) = self.chats.get_mut(&ch) {
                        s.scroll.scroll_to(0.0);
                        s.new_below = 0;
                    }
                }
            }
            Action::NextMention => {
                if let Some(ch) = self.current_channel() {
                    let mentions = self.store.mentions_in(ch);
                    if !mentions.is_empty() {
                        let st = self.chats.entry(ch).or_default();
                        let n = mentions.len();
                        st.mention_cursor = (st.mention_cursor + 1) % n;
                        st.pending_jump = Some(mentions[n - 1 - (st.mention_cursor % n)]);
                    }
                }
            }
            Action::MarkRead => {
                if let Some(ch) = self.current_channel() {
                    self.store.mark_read(ch);
                }
            }
            Action::Messages => self.open_branch(Branch::Messages),
            Action::Friends => self.open_branch(Branch::Friends),
            Action::Saved => self.open_branch(Branch::Saved),
            Action::Updates => self.open_branch(Branch::Updates),
            Action::Online => self.set_presence(Presence::Online),
            Action::Idle => self.set_presence(Presence::Idle),
            Action::Dnd => self.set_presence(Presence::Dnd),
            Action::Invisible => self.set_presence(Presence::Offline),
            Action::ReduceMotion => {
                self.store.settings.reduced_motion = !self.store.settings.reduced_motion;
                self.store.touch();
            }
            Action::Bigger | Action::Smaller => {
                let d = if a == Action::Bigger { 0.05 } else { -0.05 };
                let v = &mut self.store.settings.text_scale;
                *v = ((*v + d) * 20.0).round() / 20.0;
                *v = v.clamp(0.85, 1.35);
                self.store.touch();
            }
            Action::Sounds => {
                self.store.settings.sounds = !self.store.settings.sounds;
                self.store.touch();
            }
            Action::Fps => {
                self.store.settings.show_fps = !self.store.settings.show_fps;
                self.store.touch();
            }
            Action::Fell => self.fell_by_key(),
            Action::Lucid => self.toggle_lucid(),
            Action::Photosynthesis => self.toggle_photosynthesis(),
            Action::Vector => self.toggle_vector(),
            Action::Shears => self.toggle_shears(),
            Action::Roots => self.toggle_roots(),
            Action::Weaver => match self.current_community() {
                Some(cid) if self.keeps(self.store.me, cid) => self.open_weaver(cid),
                Some(_) => self.toast_note("the weaver is for a place's keepers"),
                None => self.toast_note("open a place first, then its weaver"),
            },
            Action::Hud => self.hud.toggle = true,
            Action::Music => {
                if let Some(p) = self.echo.playing.as_mut() {
                    p.paused = !p.paused;
                } else {
                    self.toast_note("no music is playing");
                }
            }
        }
    }

    /// The next conversation with something unread, in the tree's order, after this one.
    fn next_unread(&mut self) {
        let mut order: Vec<Id> = Vec::new();
        for subs in &self.subs {
            for s in subs {
                if let SubTarget::Channel(c) = s {
                    let ok = self.store.channel(*c).map(|x| x.kind != ChannelKind::Voice && !x.muted).unwrap_or(false);
                    if ok {
                        order.push(*c);
                    }
                }
            }
        }
        let start = self.current_channel().and_then(|c| order.iter().position(|&x| x == c)).map(|i| i + 1).unwrap_or(0);
        let n = order.len();
        for k in 0..n {
            let c = order[(start + k) % n];
            if self.store.unread(c) > 0 && Some(c) != self.current_channel() {
                self.open_channel(c);
                return;
            }
        }
    }
}
