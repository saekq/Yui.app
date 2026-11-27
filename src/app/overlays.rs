//! Overlays: command palette, message search, the settings environment, profile
//! regions, context menus, the reaction picker and the image viewer.

use super::{App, Branch, View};
use crate::anim::{self, Spring};
use crate::font::Font;
use crate::model::*;
use crate::platform::{CursorIcon, Host, Key};
use crate::text::{self, Style};
use crate::textedit::TextEdit;
use crate::ui::{self, Icon, Rect, TextFx};

/// Go anywhere: drawn as a sphere of dots (see `sphere`).
pub struct Palette {
    pub born: f32,
    pub edit: TextEdit,
    pub sel: usize,
    pub list_born: f32,
    pub last_query: String,
    pub closing: Option<f32>,
    /// When keys struck the sphere (each sends a ripple through it).
    pub strikes: Vec<f32>,
    /// The results, as nodes on a ring around it.
    pub nodes: Vec<super::sphere::Node>,
    /// The node that was chosen and when (it is squeezed in, the rest fall apart).
    pub chosen: Option<(usize, f32)>,
    pub ran: bool,
    /// The collapse has landed (the thud was heard).
    pub thud: bool,
    /// Old messages found for `mem_q` (searched once per query).
    pub mem_q: String,
    pub(super) mem: Vec<(PItem, String, String, i32)>,
}

pub use super::pool::{Cloud, Search};

/// Settings: drawn as a garden (see `garden`).
pub struct SettingsUi {
    pub born: f32,
    pub cat: usize,
    pub cat_born: f32,
    pub editing: Option<(u8, TextEdit)>,
    pub drag: Option<u64>,
    pub confirm_reset: bool,
    pub closing: Option<f32>,
    /// Strings let go of: (which, when, how far it was pulled, where along it).
    pub pluck: Vec<(u64, f32, f32, f32)>,
    /// When the stalk last twisted (a category was chosen).
    pub twist: f32,
    /// How far down the branches reached last frame: the dark below them closes the
    /// garden like the rest of the dark.
    pub extent: f32,
    /// Listening for the keys of a bind: (action, anywhere, since).
    pub capture: Option<(crate::binds::Action, bool, f32)>,
    /// A combination that can't be used there shakes its keycap: (action, anywhere, when).
    pub reject: Option<(crate::binds::Action, bool, f32)>,
    /// Which group of actions the keys page shows, and which of their keys: inside Yui
    /// or anywhere in Windows.
    pub key_group: usize,
    pub key_where: bool,
    /// When a bind's capsules last formed (they pop into place one after another), and
    /// a cancelled listen whose dust is blowing away: (action, anywhere, when).
    pub formed: Vec<(crate::binds::Action, bool, f32)>,
    pub blown: Option<(crate::binds::Action, bool, f32)>,
    /// The falling dot has reached the grass.
    pub landed: bool,
    /// Devices: the list dripping open under input (true) or output, and since when.
    pub dev_open: Option<(bool, f32)>,
    /// The devices there are, read from the system when the list opened.
    pub dev_list: Vec<String>,
    /// A device name forming again after a choice, or after the list closed: (input, when).
    pub dev_snap: Option<(bool, f32)>,
    /// The device hovered in the list (input, index, since), and the microphone being
    /// tried for it.
    pub dev_hover: Option<(bool, usize, f32)>,
    pub dev_trying: Option<String>,
    /// The soft white shockwave of a switch: where and when.
    pub dev_flash: Option<(f32, f32, f32)>,
    /// The displays (read now and then), and the bright outline moving between them.
    pub monitors: Vec<crate::platform::Monitor>,
    pub mon_at: f32,
    pub mon_k: Option<[Spring; 4]>,
}

impl SettingsUi {
    pub fn new(time: f32, cat: usize) -> SettingsUi {
        SettingsUi {
            born: time,
            cat,
            cat_born: time,
            editing: None,
            drag: None,
            confirm_reset: false,
            closing: None,
            pluck: Vec::new(),
            twist: -10.0,
            extent: 0.0,
            capture: None,
            reject: None,
            key_group: 0,
            key_where: false,
            formed: Vec::new(),
            blown: None,
            landed: false,
            dev_open: None,
            dev_list: Vec::new(),
            dev_snap: None,
            dev_hover: None,
            dev_trying: None,
            dev_flash: None,
            monitors: Vec::new(),
            mon_at: -10.0,
            mon_k: None,
        }
    }
}

pub struct Profile {
    pub user: Id,
    pub at: (f32, f32),
    pub born: f32,
    pub closing: Option<f32>,
}

pub struct Menu {
    pub ch: Id,
    pub msg: Id,
    pub at: (f32, f32),
    pub born: f32,
    pub confirm_delete: bool,
    pub closing: Option<f32>,
    pub sel_y: Spring,
    pub sel_on: Spring,
}

pub struct Viewer {
    pub ch: Id,
    pub msg: Id,
    pub att: Attachment,
    pub from: Rect,
    pub born: f32,
    pub open: Spring,
    pub zoom: Spring,
    pub pan: (f32, f32),
    pub drag: Option<((f32, f32), (f32, f32))>,
    pub mode: u8,
    pub rot: i32,
    pub closing: bool,
}

/// Choosing how long messages stay in a conversation.
pub struct TimerPick {
    pub ch: Id,
    pub at: (f32, f32),
    pub born: f32,
    pub closing: Option<f32>,
    pub sel_y: Spring,
    pub sel_on: Spring,
}

pub enum Overlay {
    None,
    Timer(TimerPick),
    Share(super::share::SharePick),
    Bind(super::corner::BindMenu),
    Sheet(super::grove::Sheet),
    Palette(Palette),
    Search(Search),
    /// Searching inside one conversation: the Pollen Cloud.
    Cloud(Box<Cloud>),
    Settings(SettingsUi),
    Profile(Profile),
    Menu(Menu),
    Spore(Box<super::expr::Spore>),
    Viewer(Box<Viewer>),
}

impl Overlay {
    pub fn palette(time: f32) -> Overlay {
        Overlay::palette_with(time, "")
    }
    pub fn timer(ch: Id, at: (f32, f32), time: f32) -> Overlay {
        Overlay::Timer(TimerPick { ch, at, born: time, closing: None, sel_y: Spring::new(0.0, anim::BLOOM), sel_on: Spring::new(0.0, anim::HOVER) })
    }
    pub fn palette_with(time: f32, text: &str) -> Overlay {
        let mut e = TextEdit::default();
        e.insert(text, time);
        Overlay::Palette(Palette {
            born: time,
            edit: e,
            sel: 0,
            list_born: time,
            last_query: String::new(),
            closing: None,
            strikes: Vec::new(),
            nodes: Vec::new(),
            chosen: None,
            ran: false,
            thud: false,
            mem_q: String::new(),
            mem: Vec::new(),
        })
    }
    pub fn search(time: f32) -> Overlay {
        Overlay::Search(Search::new(time, ""))
    }
    pub fn search_with(time: f32, text: &str) -> Overlay {
        Overlay::Search(Search::new(time, text))
    }
    pub fn settings(time: f32) -> Overlay {
        Overlay::Settings(SettingsUi::new(time, 1))
    }
    pub fn profile(user: Id, at: (f32, f32), time: f32) -> Overlay {
        Overlay::Profile(Profile { user, at, born: time, closing: None })
    }
    pub fn menu(ch: Id, msg: Id, at: (f32, f32), time: f32) -> Overlay {
        Overlay::Menu(Menu { ch, msg, at, born: time, confirm_delete: false, closing: None, sel_y: Spring::new(0.0, anim::BLOOM), sel_on: Spring::new(0.0, anim::HOVER) })
    }
    /// The reaction picker: a spore bloom that drops by the message.
    pub fn picker(ch: Id, msg: Id, at: (f32, f32), place: Option<Id>, time: f32) -> Overlay {
        Overlay::Spore(Box::new(super::expr::Spore::new(super::expr::SporeFor::React(ch, msg), at, place, time)))
    }
    pub fn viewer(ch: Id, msg: Id, att: Attachment, from: Rect, time: f32) -> Overlay {
        let mut open = Spring::new(0.0, (14.0, 0.82));
        open.set(1.0);
        Overlay::Viewer(Box::new(Viewer { ch, msg, att, from, born: time, open, zoom: Spring::new(1.0, (16.0, 0.9)), pan: (0.0, 0.0), drag: None, mode: 0, rot: 0, closing: false }))
    }
}

#[derive(Clone)]
pub(super) enum PItem {
    Branch(Branch),
    Home,
    Channel(Id),
    User(Id),
    Action(&'static str),
    /// A message found by its words: (channel, message).
    Message(Id, Id),
}

/// Whether `hay` holds `needle` (already lower case), ignoring case, without
/// allocating a lowered copy of every message.
fn contains_folded(hay: &str, needle: &str) -> bool {
    if needle.is_empty() {
        return true;
    }
    let n: Vec<char> = needle.chars().collect();
    let h: Vec<char> = hay.chars().collect();
    if n.len() > h.len() {
        return false;
    }
    'outer: for i in 0..=h.len() - n.len() {
        for (j, &nc) in n.iter().enumerate() {
            let hc = h[i + j];
            if hc != nc && !hc.to_lowercase().eq(std::iter::once(nc)) {
                continue 'outer;
            }
        }
        return true;
    }
    false
}

/// Subsequence fuzzy match. Higher is better; None when it doesn't match.
fn fuzzy(q: &str, s: &str) -> Option<i32> {
    if q.is_empty() {
        return Some(0);
    }
    let s = s.to_lowercase();
    let q = q.to_lowercase();
    if s.starts_with(&q) {
        return Some(1000 - s.len() as i32);
    }
    if let Some(p) = s.find(&q) {
        return Some(700 - p as i32 - s.len() as i32);
    }
    let sc: Vec<char> = s.chars().collect();
    let mut si = 0;
    let mut score = 300;
    let mut last = 0usize;
    for qc in q.chars() {
        let mut found = false;
        while si < sc.len() {
            if sc[si] == qc {
                score -= (si - last) as i32;
                last = si;
                si += 1;
                found = true;
                break;
            }
            si += 1;
        }
        if !found {
            return None;
        }
    }
    Some(score - sc.len() as i32)
}

impl App {
    pub fn draw_overlay(&mut self, host: &mut dyn Host) {
        let ov = std::mem::replace(&mut self.overlay, Overlay::None);
        let keep = match ov {
            Overlay::None => None,
            Overlay::Timer(t) => self.timer_ui(t).map(Overlay::Timer),
            Overlay::Share(p) => self.share_pick_ui(p).map(Overlay::Share),
            Overlay::Bind(m) => self.bind_menu_ui(m).map(Overlay::Bind),
            Overlay::Sheet(s) => self.sheet_ui(s, host).map(Overlay::Sheet),
            Overlay::Palette(p) => self.sphere_ui(p, host).map(Overlay::Palette),
            Overlay::Search(s) => self.search_ui(s, host).map(Overlay::Search),
            Overlay::Cloud(c) => self.cloud_ui(*c, host).map(|c| Overlay::Cloud(Box::new(c))),
            Overlay::Settings(s) => self.settings_ui(s, host).map(Overlay::Settings),
            Overlay::Profile(p) => self.profile_ui(p).map(Overlay::Profile),
            Overlay::Menu(m) => self.menu_ui(m, host).map(Overlay::Menu),
            Overlay::Spore(p) => self.spore_ui(*p, host).map(|p| Overlay::Spore(Box::new(p))),
            Overlay::Viewer(v) => self.viewer_ui(*v, host).map(|v| Overlay::Viewer(Box::new(v))),
        };
        // An action inside the overlay may have opened another one.
        if matches!(self.overlay, Overlay::None) {
            if let Some(k) = keep {
                self.overlay = k;
            }
        }
    }

    /// A modal backdrop: the world behind goes soft (frosted, pulled toward the
    /// background) and swallows clicks. `alpha` fades the material; the blur radius is
    /// fixed. Returns true when the backdrop itself was clicked.
    fn backdrop(&mut self, alpha: f32) -> bool {
        let (w, h) = self.logical();
        let pal = self.ui.pal;
        let full = Rect::new(0.0, 0.0, w, h);
        self.ui.backdrop();
        self.ui.glass(full, 0.0, pal.bg, 0.74, 0.0, alpha.clamp(0.0, 1.0));
        let r = self.ui.interact(ui::id("backdrop"), full, CursorIcon::Arrow);
        r.clicked
    }

    // ------------------------------------------------------------------ palette

    pub(super) fn palette_items(&self, q: &str) -> Vec<(PItem, String, String, i32)> {
        let mut v: Vec<(PItem, String, String, i32)> = Vec::new();
        let mut add = |item: PItem, label: String, sub: String, boost: i32| {
            if let Some(s) = fuzzy(q, &label) {
                v.push((item, label, sub, s + boost));
            }
        };
        add(PItem::Home, "home".into(), String::new(), -50);
        for b in [Branch::Messages, Branch::Friends, Branch::Saved, Branch::Updates] {
            add(PItem::Branch(b), self.branch_name(b), String::new(), -10);
        }
        for c in &self.store.communities {
            add(PItem::Branch(Branch::Community(c.id)), c.name.clone(), "space".into(), 20);
        }
        for c in &self.store.channels {
            if c.kind.is_dm() {
                add(PItem::Channel(c.id), self.store.dm_title(c), "conversation".into(), 15);
            } else {
                let com = c.community.and_then(|x| self.store.community(x)).map(|x| x.name.clone()).unwrap_or_default();
                let sub = if c.kind == ChannelKind::Voice { format!("voice in {com}") } else { format!("in {com}") };
                add(PItem::Channel(c.id), c.name.clone(), sub, 10 - (self.store.unread(c.id) == 0) as i32 * 2);
            }
        }
        for u in &self.store.users {
            if u.id != self.store.me {
                add(PItem::User(u.id), u.name.clone(), if u.friend { "friend".into() } else { "person".into() }, 0);
            }
        }
        let actions: Vec<&'static str> = vec![
            "settings",
            "search messages",
            if self.voice.muted { "unmute" } else { "mute" },
            if self.voice.deafened { "undeafen" } else { "deafen" },
            if self.store.settings.reduced_motion { "turn motion back on" } else { "reduce motion" },
            "mark everything read",
        ];
        for a in actions {
            add(PItem::Action(a), a.to_string(), String::new(), -20);
        }
        if self.voice.channel.is_some() {
            add(PItem::Action("leave voice"), "leave voice".into(), String::new(), 5);
        }
        add(PItem::Action("plant a community"), "plant a community".into(), format!("{} of 25", self.store.communities.len()), -5);
        if let Some(c) = self.current_community().and_then(|c| self.store.community(c)) {
            add(PItem::Action("leave this community"), format!("leave {}", c.name), String::new(), -5);
        }
        v.sort_by(|a, b| b.3.cmp(&a.3));
        if q.is_empty() {
            // Without a query: what's active and recent first.
            v.retain(|x| matches!(x.0, PItem::Channel(_) | PItem::Branch(_)));
            v.sort_by_key(|x| match x.0 {
                PItem::Channel(c) => -(self.store.last_activity(c) / 60) as i64,
                _ => 0,
            });
        }
        v.truncate(9);
        v
    }

    /// Old conversations for the sphere: up to three messages holding the words,
    /// newest first (only for three letters or more).
    pub(super) fn memories(&self, q: &str) -> Vec<(PItem, String, String, i32)> {
        let words = q.trim().to_lowercase();
        if words.chars().count() < 3 {
            return Vec::new();
        }
        let mut found: Vec<(i64, Id, Id)> = Vec::new();
        for c in &self.store.channels {
            let mut n = 0;
            for m in c.messages.iter().rev() {
                if contains_folded(&m.text, &words) {
                    found.push((m.ts, c.id, m.id));
                    n += 1;
                    if n >= 3 {
                        break;
                    }
                }
            }
        }
        found.sort_by(|a, b| b.0.cmp(&a.0));
        found.truncate(3);
        let mut out = Vec::new();
        for (_, ch, mid) in found {
            let Some(c) = self.store.channel(ch) else { continue };
            let Some(m) = c.messages.iter().find(|m| m.id == mid) else { continue };
            let who = self.store.user(m.author).name.clone();
            let place = if c.kind.is_dm() { self.store.dm_title(c) } else { c.name.clone() };
            let line = crate::markdown::plain(&m.text);
            let line = line.split_whitespace().collect::<Vec<_>>().join(" ");
            // the words around the match, so the label shows why it was found
            let lower = line.to_lowercase();
            let at = lower.find(&words).map(|b| lower[..b].chars().count()).unwrap_or(0);
            let from = at.saturating_sub(8);
            let mut short: String = line.chars().skip(from).take(26).collect();
            if from > 0 {
                short = format!("...{}", short.trim_start());
            }
            if line.chars().count() > from + 26 {
                short.push_str("...");
            }
            out.push((PItem::Message(ch, mid), short, format!("{who} in {place}"), 0));
        }
        out
    }

    pub(super) fn palette_run(&mut self, item: PItem) {
        match item {
            PItem::Home => {
                self.go(View::Home);
            }
            PItem::Branch(b) => self.open_branch(b),
            PItem::Channel(c) => self.open_channel(c),
            PItem::Message(c, m) => self.jump_to(c, m),
            PItem::User(u) => {
                let (w, _) = self.logical();
                self.overlay = Overlay::profile(u, (w * 0.5 - 150.0, 180.0), self.time);
            }
            PItem::Action(a) => match a {
                "settings" => self.overlay = Overlay::settings(self.time),
                "search messages" => {
                    self.overlay = Overlay::search(self.time);
                    self.pool_open = true;
                    self.aim_camera();
                }
                "mute" | "unmute" => self.voice.toggle_mute(self.time),
                "deafen" | "undeafen" => self.voice.toggle_deafen(self.time),
                "reduce motion" | "turn motion back on" => {
                    self.store.settings.reduced_motion = !self.store.settings.reduced_motion;
                    self.store.touch();
                }
                "mark everything read" => {
                    let ids: Vec<Id> = self.store.channels.iter().map(|c| c.id).collect();
                    for c in ids {
                        self.store.mark_read(c);
                    }
                }
                "leave voice" => self.leave_voice(),
                "plant a community" => self.plant(),
                "leave this community" => {
                    if let Some(c) = self.current_community() {
                        self.overlay = Overlay::Sheet(super::grove::Sheet::new(super::grove::SheetKind::Leave(c), self.time));
                    }
                }
                _ => {}
            },
        }
    }

    /// How present a floating layer is: blooms in on a spring (0 to about 1.02), folds
    /// away in 110 ms when closing. `done` once fully closed.
    pub(super) fn presence(&self, born: f32, closing: Option<f32>) -> (f32, bool) {
        let motion = self.motion();
        let open_k = if motion > 0.0 { anim::spring_step(self.time - born, anim::BLOOM.0, anim::BLOOM.1) } else { 1.0 };
        match closing {
            Some(c) => {
                let t = self.time - c;
                if motion <= 0.0 || t >= 0.11 {
                    (0.0, true)
                } else {
                    (open_k.min(1.0) * (1.0 - anim::ease_in_out(t / 0.11)), false)
                }
            }
            None => (open_k, false),
        }
    }

    /// The magnetic highlight under the selected row of a list: one rounded shape that
    /// springs to the row and stretches a little while it travels.
    pub(super) fn magnetic(&mut self, spring: &mut Spring, target: f32, x: f32, top: f32, w: f32, row_h: f32, alpha: f32) {
        spring.set(target);
        if self.motion() <= 0.0 {
            spring.snap(target);
        }
        spring.update(self.ui.dt);
        if !spring.settled() {
            self.ui.wants_frame = true;
        }
        let stretch = (spring.vel.abs() * 0.018).min(row_h * 0.6);
        let pal = self.ui.pal;
        let r = Rect::new(x, top + spring.pos - stretch * 0.5, w, row_h + stretch);
        self.ui.rect(r, ui::with_alpha(pal.ink, 0.075 * alpha), (row_h * 0.5).min(12.0));
    }

    // ------------------------------------------------------------------ search

    /// What matches inside one conversation, newest first (the Pollen Cloud).
    pub(super) fn run_search_in(&self, ch: Id, q: &str) -> Vec<Id> {
        self.run_search(q).into_iter().filter(|r| r.0 == ch).map(|r| r.1).collect()
    }

    pub(super) fn run_search(&self, q: &str) -> Vec<(Id, Id)> {
        let mut from: Option<Id> = None;
        let mut inch: Option<String> = None;
        let mut has: Vec<String> = Vec::new();
        let mut pinned = false;
        let mut terms: Vec<String> = Vec::new();
        for tok in q.split_whitespace() {
            let t = tok.to_lowercase();
            if let Some(n) = t.strip_prefix("from:") {
                from = self.store.user_by_name(n.trim_start_matches('@')).map(|u| u.id).or(Some(u64::MAX));
            } else if let Some(n) = t.strip_prefix("in:") {
                inch = Some(n.trim_start_matches('#').to_string());
            } else if let Some(n) = t.strip_prefix("has:") {
                has.push(n.to_string());
            } else if t == "is:pinned" {
                pinned = true;
            } else {
                terms.push(t);
            }
        }
        if terms.is_empty() && from.is_none() && inch.is_none() && has.is_empty() && !pinned {
            return Vec::new();
        }
        let mut out: Vec<(i64, Id, Id)> = Vec::new();
        for c in &self.store.channels {
            if let Some(n) = &inch {
                let title = self.store.channel_title(c.id).to_lowercase();
                if !title.contains(n.as_str()) {
                    continue;
                }
            }
            for m in &c.messages {
                if self.store.user(m.author).blocked || self.store.hidden.contains(&(c.id, m.id)) {
                    continue;
                }
                if let Some(f) = from {
                    if m.author != f {
                        continue;
                    }
                }
                if pinned && !m.pinned {
                    continue;
                }
                let lower = m.text.to_lowercase();
                if has.iter().any(|h| match h.as_str() {
                    "image" => !m.attachments.iter().any(|a| a.image),
                    "file" => m.attachments.is_empty(),
                    "link" => !lower.contains("http"),
                    "code" => !lower.contains('`'),
                    _ => false,
                }) {
                    continue;
                }
                if terms.iter().all(|t| lower.contains(t.as_str()) || m.attachments.iter().any(|a| a.name.to_lowercase().contains(t.as_str()))) {
                    out.push((m.ts, c.id, m.id));
                }
            }
        }
        out.sort_by_key(|x| -x.0);
        out.truncate(80);
        out.into_iter().map(|x| (x.1, x.2)).collect()
    }

    // ------------------------------------------------------------------ settings

    pub(super) fn set_label(&mut self, t: &str, x: f32, y: f32, fx: TextFx, a: f32) {
        let pal = self.ui.pal;
        let ts = self.ts();
        self.ui.label(t, x, y, Style::new(Font::Regular, 13.5 * ts, ui::with_alpha(pal.text, a)), fx);
    }

    pub(super) fn set_toggle(&mut self, key: &str, v: &mut bool, right: f32, y: f32) -> bool {
        let pal = self.ui.pal;
        let ts = self.ts();
        let id = ui::id(&format!("tog{key}"));
        let r = Rect::new(right - 76.0, y - 4.0, 80.0, 26.0);
        let resp = self.ui.interact(id, r, CursorIcon::Hand);
        let mut changed = false;
        if resp.clicked {
            *v = !*v;
            changed = true;
            let t = self.time;
            self.ui.anim(id ^ 0x7a7a).born = t as f64;
        }
        // The knob springs across; its speed squashes and stretches it like jelly.
        let (knob, vel) = {
            let dt = self.ui.dt;
            let on = *v;
            let a = self.ui.anim(id ^ 0x5151);
            (a.hover.omega, a.hover.zeta) = anim::apple(0.32, 0.58);
            a.hover.set(if on { 1.0 } else { 0.0 });
            a.hover.update(dt);
            let moving = !a.hover.settled();
            let out = (a.hover.pos, a.hover.vel);
            if moving {
                self.ui.wants_frame = true;
            }
            out
        };
        let still = self.motion() <= 0.0;
        let knob = if still {
            if *v {
                1.0
            } else {
                0.0
            }
        } else {
            knob
        };
        let vel = if still { 0.0 } else { vel };
        let px = right - 32.0;
        let pill = Rect::new(px, y + 1.0, 30.0, 16.0);
        // the track crossfades from outline to filled over about 200 ms
        let on_k = {
            let dt = self.ui.dt;
            let a = self.ui.anim(id ^ 0x3c3c);
            a.press.omega = 22.0;
            a.press.zeta = 1.0;
            a.press.set(if *v { 1.0 } else { 0.0 });
            a.press.update(dt);
            if still {
                a.press.snap(if *v { 1.0 } else { 0.0 });
            }
            a.press.pos.clamp(0.0, 1.0)
        };
        let col = ui::mix(pal.dim, pal.ink, on_k);
        self.ui.rect(pill, ui::with_alpha(pal.ink, 0.16 * on_k), 8.0);
        self.ui.rect_stroke(pill, ui::with_alpha(col, 0.85), 8.0, 1.0);
        // once, when it turns on: a band of light sweeps along the track
        let since_on = (self.time as f64 - self.ui.anim(id ^ 0x7a7a).born) as f32;
        if *v && !still && since_on < 0.5 {
            let t = since_on / 0.5;
            let sx = pill.x + pill.w * anim::ease_in_out(t);
            self.ui.push_clip(pill.grow(-1.0));
            self.ui.glow(sx, pill.cy(), 9.0, ui::with_alpha(pal.ink, 0.35 * (1.0 - t)));
            self.ui.pop_clip();
            self.ui.wants_frame = true;
        }
        let stretch = (vel.abs() * 0.045).min(0.55);
        let press = resp.press_t.clamp(0.0, 1.0);
        let kw = 5.0 * (1.0 + stretch + 0.25 * press);
        let kh = 5.0 * (1.0 - stretch * 0.45);
        let kx = px + 8.0 + 14.0 * knob;
        let ky = y + 9.0;
        self.ui.rect(Rect::new(kx - kw, ky - kh, kw * 2.0, kh * 2.0), ui::mix(col, pal.ink, on_k), kh);
        let state = if *v { "on" } else { "off" };
        let st = Style::new(Font::Regular, 11.5 * ts, pal.dim);
        let tw = self.ui.measure(state, st);
        self.ui.label(state, px - 8.0 - tw, y + 1.0, st, TextFx::None);
        changed
    }

    // ------------------------------------------------------------------ profile

    fn profile_ui(&mut self, mut p: Profile) -> Option<Profile> {
        let pal = self.ui.pal;
        let ts = self.ts();
        let (w, h) = self.logical();
        let age = self.time - p.born;
        let (k, done) = self.presence(p.born, p.closing);
        if done {
            return None;
        }
        let open = p.closing.is_none();
        let user = self.store.user(p.user).clone();
        let is_me = user.id == self.store.me;
        let pw = 310.0;
        // Measure the content first so the region hugs it.
        let bio_l = if user.bio.is_empty() { None } else { Some(text::layout_plain(&mut self.ui.fonts, &user.bio, Style::new(Font::Regular, 13.5 * ts, pal.text), pw - 24.0, 20.0 * ts)) };
        let shared = self.store.shared_communities(user.id);
        let shared_l = if shared.is_empty() || is_me {
            None
        } else {
            Some(text::layout_plain(&mut self.ui.fonts, &format!("also in {}", shared.join(", ")), Style::new(Font::Regular, 12.0 * ts, pal.dim), pw - 24.0, 18.0 * ts))
        };
        let ph = 84.0 + 26.0 * ts + bio_l.as_ref().map(|l| l.h + 10.0).unwrap_or(0.0) + shared_l.as_ref().map(|l| l.h + 8.0).unwrap_or(0.0) + 44.0;
        let x = p.at.0.clamp(20.0, w - pw - 20.0);
        let y = (p.at.1 + 10.0).clamp(20.0, h - ph - 70.0);
        let region = Rect::new(x, y, pw, ph);
        let (w0, h0) = self.logical();
        let outside = if open { self.ui.interact(ui::id("profile-out"), Rect::new(0.0, 0.0, w0, h0), CursorIcon::Arrow) } else { ui::Resp::default() };
        // Blooms out of the name or avatar that was clicked.
        let sc = 0.96 + 0.04 * k;
        let card = region.grow(8.0);
        let (ox, oy) = (p.at.0.clamp(card.x, card.right()), p.at.1.clamp(card.y, card.bottom()));
        let rr = Rect::new(ox + (card.x - ox) * sc, oy + (card.y - oy) * sc, card.w * sc, card.h * sc);
        let alpha = (k * 1.5).clamp(0.0, 1.0);
        self.ui.backdrop();
        self.ui.glass(rr, 18.0 * sc, pal.bg, 0.55, 0.03, alpha);
        self.ui.block(card);
        let ax = x + 34.0;
        let ay = y + 40.0;
        let ak = if self.motion() > 0.0 { anim::spring_step(age - 0.04, anim::PLAYFUL.0, anim::PLAYFUL.1) } else { 1.0 };
        self.avatar(user.id, ax, ay, 24.0 * ak.max(0.0), 0.95 * alpha, false);
        if !open {
            self.ui.wants_frame = true;
            return Some(p);
        }
        let fx = |d: f32| TextFx::Words { t: age - d, stagger: 0.045 };
        self.ui.label(&user.name, x + 70.0, y + 18.0, Style::new(Font::Light, 22.0 * ts, pal.ink), TextFx::Appear { t: age - 0.05, stagger: 0.025, rise: 7.0 });
        let handle = if user.pronouns.is_empty() { format!("@{}", user.username) } else { format!("@{}   {}", user.username, user.pronouns) };
        self.ui.label(&handle, x + 70.0, y + 48.0 * ts, Style::new(Font::Regular, 12.0 * ts, pal.dim), fx(0.1));
        let mut yy = y + 84.0;
        let presence = if user.status.is_empty() { user.presence.label().to_string() } else { format!("{}, {}", user.presence.label(), user.status) };
        self.ui.label(&presence, x + 12.0, yy, Style::new(Font::Regular, 12.5 * ts, pal.soft), fx(0.15));
        yy += 26.0 * ts;
        if let Some(l) = &bio_l {
            self.ui.text(l, x + 12.0, yy, 1.0, fx(0.2));
            yy += l.h + 10.0;
        }
        if let Some(l) = &shared_l {
            self.ui.text(l, x + 12.0, yy, 1.0, fx(0.25));
            yy += l.h + 8.0;
        }
        let by = yy + 8.0;
        let mut bx = x + 12.0;
        let mut close = false;
        if is_me {
            if self.text_button("prof-edit", "edit profile", bx, by) {
                self.overlay = Overlay::Settings(SettingsUi::new(self.time, 0));
                return None;
            }
        } else {
            let acts: Vec<(&str, &str)> = vec![
                ("message", "msg"),
                ("call", "call"),
                (
                    if user.friend {
                        "remove friend"
                    } else if user.request_out {
                        "requested"
                    } else {
                        "add friend"
                    },
                    "friend",
                ),
                (if user.blocked { "unblock" } else { "block" }, "block"),
            ];
            for (label, key) in acts {
                let st = Style::new(Font::Regular, 12.5 * ts, pal.soft);
                let tw = self.ui.measure(label, st);
                if self.text_button(&format!("prof-{key}{}", user.id), label, bx, by) {
                    match key {
                        "msg" => {
                            let dm = self.store.dm_with(user.id);
                            self.go(View::Channel(dm));
                            close = true;
                        }
                        "call" => {
                            let dm = self.store.dm_with(user.id);
                            if !self.sim.voice.iter().any(|v| v.0 == dm) {
                                self.sim.voice.push((dm, vec![user.id]));
                            }
                            self.join_voice(dm);
                            self.go(View::Voice(dm));
                            close = true;
                        }
                        "friend" => {
                            if let Some(u) = self.store.user_mut(user.id) {
                                if u.friend {
                                    u.friend = false;
                                } else {
                                    u.request_out = true;
                                    // In the demo, friends say yes.
                                    u.friend = true;
                                    u.request_out = false;
                                }
                            }
                            self.store.touch();
                        }
                        _ => {
                            if let Some(u) = self.store.user_mut(user.id) {
                                u.blocked = !u.blocked;
                                if u.blocked {
                                    u.friend = false;
                                }
                            }
                            self.store.touch();
                        }
                    }
                }
                bx += tw + 18.0;
            }
        }
        self.ui.wants_frame = age < 1.0;
        if close {
            return None;
        }
        if (outside.clicked && !card.contains(self.ui.mouse().0, self.ui.mouse().1)) || self.ui.input.take_key(Key::Escape) {
            p.closing = Some(self.time);
        }
        Some(p)
    }

    // ------------------------------------------------------------------ menu

    fn menu_ui(&mut self, mut m: Menu, host: &mut dyn Host) -> Option<Menu> {
        let pal = self.ui.pal;
        let ts = self.ts();
        let (w, h) = self.logical();
        let motion = self.motion();
        let age = self.time - m.born;
        let me = self.store.me;
        let Some(msg) = self.store.message(m.ch, m.msg).cloned() else { return None };
        let (k, done) = self.presence(m.born, m.closing);
        if done {
            return None;
        }
        let open = m.closing.is_none();
        let own = msg.author == me;
        let saved = self.store.is_saved(m.ch, m.msg);
        let in_thread = msg.thread_root.is_some();
        let mut items: Vec<(Icon, &str, &str)> = vec![(Icon::Reply, "reply", "reply"), (Icon::React, "react", "react")];
        if !in_thread {
            items.push((Icon::Thread, "reply in thread", "thread"));
        }
        items.push((Icon::Quote, "quote", "quote"));
        items.push((Icon::Copy, "copy text", "copy"));
        items.push((if saved { Icon::BookmarkFilled } else { Icon::Bookmark }, if saved { "unsave" } else { "save" }, "save"));
        items.push((Icon::Pin, if msg.pinned { "unpin" } else { "pin" }, "pin"));
        if own {
            items.push((Icon::Pencil, "edit", "edit"));
        } else {
            items.push((Icon::Bell, "mark unread", "unread"));
        }
        items.push((Icon::EyeOff, "delete for me", "hide"));
        // someone who keeps the place (or the test account) can tend it: take any
        // message away, quiet someone (a grey mist) or remove them (they melt away)
        let place = self.community_of(m.ch);
        let keeper = self.admin || place.map(|c| self.keeps(me, c)).unwrap_or(false);
        let quieted = place.map(|c| self.quieted.contains_key(&(c, msg.author))).unwrap_or(false);
        if own || keeper {
            items.push((Icon::Trash, if m.confirm_delete { "really delete for everyone" } else { "delete for everyone" }, "delete"));
        }
        if !own {
            items.push((Icon::Megaphone, "report", "report"));
        }
        if keeper && !own && place.is_some() {
            items.push((Icon::EyeOff, if quieted { "let them speak again" } else { "quiet them for a while" }, "quiet"));
            items.push((Icon::Trash, "remove them from here", "remove"));
        }
        let row = 30.0 * ts;
        let mw = 214.0;
        let mh = items.len() as f32 * row + 12.0;
        // Place it by the pointer, opening toward the free side.
        let left = m.at.0 + mw + 16.0 > w;
        let up = m.at.1 + mh + 16.0 > h - 40.0;
        let x = if left { (m.at.0 - mw).max(12.0) } else { m.at.0.min(w - mw - 12.0) };
        let y = if up { (m.at.1 - mh).max(12.0) } else { m.at.1 };
        // Origin bloom: grows from the click point, 0.96 to 1, and collapses back to it.
        let sc = 0.96 + 0.04 * k;
        let ox = m.at.0.clamp(x, x + mw);
        let oy = m.at.1.clamp(y, y + mh);
        let region = Rect::new(ox + (x - ox) * sc, oy + (y - oy) * sc, mw * sc, mh * sc);
        let alpha = (k * 1.5).clamp(0.0, 1.0);
        let outside = if open { self.ui.interact(ui::id("menu-out"), Rect::new(0.0, 0.0, w, h), CursorIcon::Arrow) } else { ui::Resp::default() };
        self.ui.backdrop();
        self.ui.glass(region, 14.0 * sc, pal.bg, 0.55, 0.035, alpha);
        self.ui.block(region);
        // liquid selection under the hovered row
        let mut hover_row = None;
        for i in 0..items.len() {
            let ry = region.y + 6.0 + i as f32 * row * sc;
            if open && self.ui.hovering(Rect::new(region.x, ry, region.w, row * sc)) {
                hover_row = Some(i);
            }
        }
        m.sel_on.set(if hover_row.is_some() { 1.0 } else { 0.0 });
        m.sel_on.update(self.ui.dt);
        if let Some(i) = hover_row {
            let target = i as f32 * row * sc;
            if m.sel_on.pos < 0.05 {
                m.sel_y.snap(target);
            }
            let mut sy = std::mem::replace(&mut m.sel_y, Spring::new(0.0, anim::BLOOM));
            self.magnetic(&mut sy, target, region.x + 5.0, region.y + 6.0, region.w - 10.0, row * sc, alpha * m.sel_on.pos.min(1.0));
            m.sel_y = sy;
        } else if m.sel_on.pos > 0.01 {
            let r = Rect::new(region.x + 5.0, region.y + 6.0 + m.sel_y.pos, region.w - 10.0, row * sc);
            self.ui.rect(r, ui::with_alpha(pal.ink, 0.075 * alpha * m.sel_on.pos), 10.0);
        }
        let mut act = None;
        for (i, (icon, label, key)) in items.iter().enumerate() {
            let iy = region.y + 6.0 + i as f32 * row * sc;
            let rid = ui::id(&format!("menu-{key}"));
            let resp = if open { self.ui.interact(rid, Rect::new(region.x, iy, region.w, row * sc), CursorIcon::Hand) } else { ui::Resp::default() };
            // items cascade 14 ms apart, sliding out of the side the menu grew from
            let ia = age - i as f32 * 0.014;
            let e = if motion > 0.0 { anim::ease_out_cubic(ia / 0.16) } else { 1.0 };
            if e < 1.0 {
                self.ui.wants_frame = true;
            }
            let dx = (1.0 - e) * if left { 6.0 } else { -6.0 };
            let danger = *key == "delete" || *key == "hide";
            let col = ui::mix(if danger { pal.soft } else { pal.text }, pal.ink, resp.hover_t);
            let ra = alpha * e;
            let cy = iy + row * sc * 0.5;
            let isc = resp.scale_quiet();
            self.ui.icon(*icon, region.x + 22.0 + dx, cy, 12.0 * isc, ui::with_alpha(ui::mix(pal.dim, pal.ink, resp.hover_t), ra));
            self.ui.label_scaled(label, region.x + 40.0 + dx, cy - 9.0 * ts, Style::new(Font::Regular, 13.5 * ts, ui::with_alpha(col, ra)), TextFx::None, isc * sc, region.x + 40.0, cy);
            if resp.clicked {
                act = Some(*key);
            }
        }
        if open && (age < 0.5 || hover_row.is_some() || !m.sel_on.settled()) {
            self.ui.wants_frame = true;
        }
        if !open {
            self.ui.wants_frame = true;
            return Some(m);
        }
        if let Some(key) = act {
            let anchor = (region.x, region.y);
            match key {
                "reply" => self.composer_mode = super::chat::ComposerMode::Reply(m.msg),
                "react" => {
                    self.overlay = Overlay::picker(m.ch, m.msg, anchor, self.community_of(m.ch), self.time);
                    return None;
                }
                "thread" => self.open_thread(m.ch, m.msg),
                "quote" => self.composer_mode = super::chat::ComposerMode::Quote(m.ch, m.msg),
                "copy" => host.set_clipboard_text(&msg.text),
                "save" => {
                    self.store.toggle_saved(m.ch, m.msg);
                }
                "pin" => self.store.toggle_pin(m.ch, m.msg),
                "edit" => self.message_action(m.ch, super::chat::MsgAction::Edit(m.msg), host),
                "hide" => self.dissolve_message(m.ch, m.msg, true),
                "delete" => {
                    if !m.confirm_delete {
                        m.confirm_delete = true;
                        return Some(m);
                    }
                    self.message_action(m.ch, super::chat::MsgAction::Delete(m.msg), host);
                }
                "unread" => {
                    if let Some(c) = self.store.channel_mut(m.ch) {
                        c.last_read = m.msg.saturating_sub(1);
                    }
                    self.store.touch();
                }
                "quiet" => {
                    if let Some(c) = self.community_of(m.ch) {
                        self.quiet(c, msg.author);
                    }
                }
                "remove" => {
                    if let Some(c) = self.community_of(m.ch) {
                        self.remove_member(c, msg.author);
                    }
                }
                _ => {
                    self.toast_note("reported, thank you");
                }
            }
            m.closing = Some(self.time);
            return Some(m);
        }
        if (outside.clicked && !region.contains(self.ui.mouse().0, self.ui.mouse().1)) || self.ui.input.take_key(Key::Escape) {
            m.closing = Some(self.time);
        }
        Some(m)
    }

    /// A small glass card of choices for disappearing messages, blooming from its button.
    fn timer_ui(&mut self, mut t: TimerPick) -> Option<TimerPick> {
        let pal = self.ui.pal;
        let ts = self.ts();
        let (w, h) = self.logical();
        let motion = self.motion();
        let age = self.time - t.born;
        let (k, done) = self.presence(t.born, t.closing);
        if done {
            return None;
        }
        let open = t.closing.is_none();
        let cur = self.store.channel(t.ch).map(|c| c.disappear).unwrap_or(0);
        let row = 30.0 * ts;
        let mw = 230.0;
        let mh = 34.0 * ts + DISAPPEAR_CHOICES.len() as f32 * row + 10.0;
        let x = t.at.0.clamp(12.0, w - mw - 12.0);
        let y = t.at.1.clamp(12.0, h - mh - 60.0);
        let sc = 0.96 + 0.04 * k;
        let (ox, oy) = (t.at.0.clamp(x, x + mw), t.at.1.clamp(y, y + mh));
        let region = Rect::new(ox + (x - ox) * sc, oy + (y - oy) * sc, mw * sc, mh * sc);
        let alpha = (k * 1.5).clamp(0.0, 1.0);
        let outside = if open { self.ui.interact(ui::id("timer-out"), Rect::new(0.0, 0.0, w, h), CursorIcon::Arrow) } else { ui::Resp::default() };
        self.ui.backdrop();
        self.ui.glass(region, 14.0 * sc, pal.bg, 0.55, 0.035, alpha);
        self.ui.block(region);
        self.ui.label("messages disappear after", region.x + 16.0, region.y + 11.0 * ts, Style::new(Font::Regular, 12.0 * ts, ui::with_alpha(pal.dim, alpha)), TextFx::Words { t: age, stagger: 0.04 });
        let top = region.y + 34.0 * ts;
        let mut hover_row = None;
        for i in 0..DISAPPEAR_CHOICES.len() {
            if open && self.ui.hovering(Rect::new(region.x, top + i as f32 * row * sc, region.w, row * sc)) {
                hover_row = Some(i);
            }
        }
        t.sel_on.set(if hover_row.is_some() { 1.0 } else { 0.0 });
        t.sel_on.update(self.ui.dt);
        if let Some(i) = hover_row {
            let target = i as f32 * row * sc;
            if t.sel_on.pos < 0.05 {
                t.sel_y.snap(target);
            }
            let mut sy = std::mem::replace(&mut t.sel_y, Spring::new(0.0, anim::BLOOM));
            self.magnetic(&mut sy, target, region.x + 5.0, top, region.w - 10.0, row * sc, alpha * t.sel_on.pos.min(1.0));
            t.sel_y = sy;
        }
        let mut pick = None;
        for (i, secs) in DISAPPEAR_CHOICES.iter().enumerate() {
            let iy = top + i as f32 * row * sc;
            let resp = if open { self.ui.interact(ui::id(&format!("timer{secs}")), Rect::new(region.x, iy, region.w, row * sc), CursorIcon::Hand) } else { ui::Resp::default() };
            let e = if motion > 0.0 { anim::ease_out_cubic((age - i as f32 * 0.014) / 0.16) } else { 1.0 };
            let ra = alpha * e;
            let on = *secs == cur;
            let cy = iy + row * sc * 0.5;
            if on {
                self.ui.icon(Icon::Check, region.x + 22.0, cy, 11.0, ui::with_alpha(pal.ink, ra));
            }
            let col = ui::mix(if on { pal.ink } else { pal.text }, pal.ink, resp.hover_t);
            self.ui.label(disappear_label(*secs), region.x + 40.0 + (1.0 - e) * -6.0, cy - 9.0 * ts, Style::new(Font::Regular, 13.5 * ts, ui::with_alpha(col, ra)), TextFx::None);
            if resp.clicked {
                pick = Some(*secs);
            }
        }
        self.ui.wants_frame = true;
        if !open {
            return Some(t);
        }
        if let Some(secs) = pick {
            if secs != cur {
                self.store.set_disappear(t.ch, secs);
                let note = if secs == 0 { "new messages here stay".to_string() } else { format!("new messages here disappear after {}", disappear_label(secs)) };
                self.toast_note(&note);
            }
            t.closing = Some(self.time);
            return Some(t);
        }
        if (outside.clicked && !region.contains(self.ui.mouse().0, self.ui.mouse().1)) || self.ui.input.take_key(Key::Escape) {
            t.closing = Some(self.time);
        }
        Some(t)
    }

    pub(super) fn toast_note(&mut self, text: &str) {
        let id = anim::hash_str(text) ^ (self.time * 1000.0) as u64;
        self.toasts.push(super::Toast { id, born: self.time, title: text.to_string(), body: String::new(), channel: 0, message: 0, count: 1 });
    }

    // ------------------------------------------------------------------ reaction picker

    // ------------------------------------------------------------------ image viewer

    fn viewer_ui(&mut self, mut v: Viewer, host: &mut dyn Host) -> Option<Viewer> {
        let pal = self.ui.pal;
        let ts = self.ts();
        let (w, h) = self.logical();
        let dt = self.ui.dt;
        if self.motion() <= 0.0 {
            v.open.snap(v.open.target);
        }
        v.open.update(dt);
        v.zoom.update(dt);
        let k = v.open.pos.clamp(0.0, 1.2);
        if v.closing && v.open.pos < 0.02 {
            return None;
        }
        // full-quality texture
        let key = anim::hash_str(&format!("full:{}", v.att.path));
        let tex = match self.images.full.get(&v.att.path) {
            Some(t) => Some(*t),
            None => match host.load_image(std::path::Path::new(&v.att.path)) {
                Some(img) => {
                    self.r.upload_image(key, &img, false);
                    let t = (key, img.w, img.h);
                    self.images.full.insert(v.att.path.clone(), t);
                    // a stippled version for the "stippled" mode, at screen resolution
                    let sw = ((w * 0.8 * self.scale) as u32).min(img.w * 2).max(64);
                    let sh = (sw as f32 * img.h as f32 / img.w as f32) as u32;
                    let mask = crate::image::stipple(&img, sw, sh.max(1), crate::image::Dither::ErrorDiffusion, key);
                    self.r.upload_image(key ^ 1, &mask, false);
                    Some(t)
                }
                None => None,
            },
        };
        let dim = Rect::new(0.0, 0.0, w, h);
        self.ui.backdrop();
        self.ui.glass(dim, 0.0, pal.bg, 0.86, 0.0, k.clamp(0.0, 1.0));
        let back = self.ui.interact(ui::id("viewer-back"), dim, CursorIcon::Arrow);
        let Some((tk, iw, ih)) = tex else {
            self.ui.label("this image could not be opened", w * 0.5 - 120.0, h * 0.5, Style::new(Font::Regular, 14.0 * ts, pal.dim), TextFx::None);
            if back.clicked || self.ui.input.take_key(Key::Escape) {
                return None;
            }
            return Some(v);
        };
        let rotated = v.rot % 2 != 0;
        let (bw, bh) = if rotated { (ih as f32, iw as f32) } else { (iw as f32, ih as f32) };
        let fit = (w * 0.84 / bw).min(h * 0.76 / bh).min(2.0);
        let z = v.zoom.pos;
        let tw = bw * fit * z;
        let th = bh * fit * z;
        let target = Rect::new((w - tw) * 0.5 + v.pan.0, (h - th) * 0.5 - 16.0 + v.pan.1, tw, th);
        let lerp = |a: f32, b: f32| a + (b - a) * k;
        let r = Rect::new(lerp(v.from.x, target.x), lerp(v.from.y, target.y), lerp(v.from.w, target.w), lerp(v.from.h, target.h));
        // input: zoom with the wheel, pan by dragging
        let img_resp = self.ui.interact(ui::id("viewer-img"), r, CursorIcon::Move);
        if self.ui.input.wheel.1 != 0.0 {
            let nz = (v.zoom.target * (1.0 + self.ui.input.wheel.1 * 0.15)).clamp(0.5, 8.0);
            v.zoom.set(nz);
        }
        if img_resp.pressed {
            v.drag = Some((self.ui.mouse(), v.pan));
        }
        if let Some((m0, p0)) = v.drag {
            if self.ui.input.down[0] {
                let m = self.ui.mouse();
                v.pan = (p0.0 + m.0 - m0.0, p0.1 + m.1 - m0.1);
            } else {
                v.drag = None;
            }
        }
        // draw the image (rotation in 90 degree steps via uv)
        let uv = match v.rot.rem_euclid(4) {
            0 => [0.0, 0.0, 1.0, 1.0],
            2 => [1.0, 1.0, 0.0, 0.0],
            _ => [0.0, 0.0, 1.0, 1.0],
        };
        let alpha = k.min(1.0);
        // a moving picture keeps moving here (a little slower, blended frame to frame)
        let is_gif = v.att.path.to_lowercase().ends_with(".gif");
        let frames = if is_gif && v.mode == 0 && v.rot % 4 == 0 {
            let side = (iw.max(ih) as f32).min(960.0) / iw.max(ih).max(1) as f32;
            self.gif_frames(&v.att.path, ((iw as f32 * side) as u32).max(1), ((ih as f32 * side) as u32).max(1), "view")
        } else {
            None
        };
        match (v.mode, frames) {
            (0, Some(f)) => self.draw_gif(&f, r, alpha, 0.0),
            (1, _) => self.ui.image(tk, r, uv, 1, ui::with_alpha([1.0, 1.0, 1.0, 1.0], alpha)),
            (2, _) => self.ui.image(tk ^ 1, r, uv, 2, ui::with_alpha(pal.particle, alpha)),
            _ => self.ui.image(tk, r, uv, 0, ui::with_alpha([1.0, 1.0, 1.0, 1.0], alpha)),
        }
        // the monochrome world frames the colour: living moss round its edge
        if k > 0.6 {
            let still = self.motion() <= 0.0 || self.store.settings.reduced_motion;
            self.moss_fringe(2, r, alpha * anim::smoothstep(0.6, 1.0, k), still);
        }
        // caption + controls
        let cy = (r.bottom() + 22.0).min(h - 60.0);
        let cap = format!("{}   {} x {}", v.att.name, iw, ih);
        let cst = Style::new(Font::Regular, 12.0 * ts, ui::with_alpha(pal.dim, alpha));
        let cw = self.ui.measure(&cap, cst);
        self.ui.label(&cap, w * 0.5 - cw * 0.5, cy, cst, TextFx::None);
        let modes = ["original", "monochrome", "stippled"];
        let st = Style::new(Font::Regular, 12.5 * ts, pal.soft);
        let widths: Vec<f32> = modes.iter().map(|m| self.ui.measure(m, st)).collect();
        let total: f32 = widths.iter().sum::<f32>() + 20.0 * 2.0;
        let mut mx = w * 0.5 - total * 0.5;
        let my = cy + 26.0;
        for (i, m) in modes.iter().enumerate() {
            let id = ui::id(&format!("vmode{m}"));
            let resp = self.ui.interact(id, Rect::new(mx - 5.0, my - 4.0, widths[i] + 10.0, 24.0), CursorIcon::Hand);
            let sel = v.mode == i as u8;
            let col = ui::with_alpha(if sel { pal.ink } else { ui::mix(pal.dim, pal.text, resp.hover_t) }, alpha);
            let sc = resp.scale();
            self.ui.label_scaled(m, mx, my, Style::new(Font::Regular, 12.5 * ts, col), TextFx::None, sc, mx + widths[i] * 0.5, my + 9.0 * ts);
            if sel {
                self.ui.circle(mx + widths[i] * 0.5, my + 21.0, 1.8, col);
            }
            if resp.clicked {
                v.mode = i as u8;
            }
            mx += widths[i] + 20.0;
        }
        // keys
        let inp = &mut self.ui.input;
        if inp.take_key(Key::Char('m')) {
            v.mode = (v.mode + 1) % 3;
        }
        if inp.take_key(Key::Char('r')) {
            v.rot += 2;
        }
        if inp.take_key(Key::Char('=')) || inp.take_key(Key::Char('+')) {
            let t = (v.zoom.target * 1.25).min(8.0);
            v.zoom.set(t);
        }
        if inp.take_key(Key::Char('-')) {
            let t = (v.zoom.target / 1.25).max(0.5);
            v.zoom.set(t);
        }
        if inp.take_key(Key::Char('0')) {
            v.zoom.set(1.0);
            v.pan = (0.0, 0.0);
        }
        let close = inp.take_key(Key::Escape) || (back.clicked && !r.contains(self.ui.input.mouse.0, self.ui.input.mouse.1));
        if close && !v.closing {
            v.closing = true;
            v.open.set(0.0);
            v.pan = (0.0, 0.0);
            v.zoom.set(1.0);
        }
        self.ui.wants_frame = true;
        Some(v)
    }
}

/// A host that does nothing (for actions that never touch the OS).
struct NoHost;
impl Host for NoHost {
    fn set_cursor(&mut self, _icon: CursorIcon) {}
    fn clipboard_text(&mut self) -> Option<String> {
        None
    }
    fn set_clipboard_text(&mut self, _text: &str) {}
}

#[cfg(test)]
mod tests {
    use super::contains_folded;

    #[test]
    fn words_are_found_whatever_their_case() {
        assert!(contains_folded("Cargo Clippy found three bugs", "clippy"));
        assert!(contains_folded("ÉTÉ à Paris", "été"));
        assert!(contains_folded("anything", ""));
        assert!(!contains_folded("short", "much longer words"));
        assert!(!contains_folded("let chains", "chainz"));
    }
}
