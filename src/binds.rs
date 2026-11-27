//! Everything Yui does on its own has a name here, and each can be bound twice: a key
//! (or a mouse button) inside Yui, and another that works anywhere in Windows while Yui
//! is in the background (a Stream Deck button, a macro pad, a mouse side button in a
//! game). Keyboard combinations go through the system's hotkeys only; nothing reads
//! keys typed into other programs.

use crate::platform::{Key, Mods};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Chord {
    pub key: Key,
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
}

impl Chord {
    pub const fn new(key: Key, ctrl: bool, alt: bool, shift: bool) -> Chord {
        Chord { key, ctrl, alt, shift }
    }

    pub fn of(key: Key, m: Mods) -> Chord {
        Chord { key, ctrl: m.ctrl, alt: m.alt, shift: m.shift }
    }

    pub fn matches(&self, key: Key, m: Mods) -> bool {
        self.key == key && self.ctrl == m.ctrl && self.alt == m.alt && self.shift == m.shift
    }

    /// Only these can be claimed system wide: a plain key there would be taken away from
    /// every other program.
    pub fn global_ok(&self) -> bool {
        self.ctrl || self.alt || matches!(self.key, Key::F(13..=24) | Key::Mouse(4) | Key::Mouse(5))
    }

    /// A plain key (or shift and a key) types into a text field instead of firing.
    pub fn types(&self) -> bool {
        !(self.ctrl || self.alt || matches!(self.key, Key::F(_) | Key::Mouse(_) | Key::Insert | Key::PageUp | Key::PageDown))
    }

    pub fn key_name(key: Key) -> String {
        match key {
            Key::Escape => "esc".into(),
            Key::Enter => "enter".into(),
            Key::Tab => "tab".into(),
            Key::Backspace => "backspace".into(),
            Key::Delete => "delete".into(),
            Key::Left => "left".into(),
            Key::Right => "right".into(),
            Key::Up => "up".into(),
            Key::Down => "down".into(),
            Key::Home => "home".into(),
            Key::End => "end".into(),
            Key::PageUp => "page up".into(),
            Key::PageDown => "page down".into(),
            Key::Space => "space".into(),
            Key::Insert => "insert".into(),
            Key::F(n) => format!("F{n}"),
            Key::Char('+') => "plus".into(),
            Key::Char(c) => c.to_uppercase().collect(),
            Key::Mouse(3) => "middle click".into(),
            Key::Mouse(4) => "mouse back".into(),
            Key::Mouse(5) => "mouse forward".into(),
            Key::Mouse(n) => format!("mouse {n}"),
            Key::Other(n) => format!("key {n}"),
        }
    }

    /// The parts as they sit on keycaps: "ctrl", "alt", "shift", "F13".
    pub fn caps(&self) -> Vec<String> {
        let mut v = Vec::new();
        if self.ctrl {
            v.push("ctrl".into());
        }
        if self.alt {
            v.push("alt".into());
        }
        if self.shift {
            v.push("shift".into());
        }
        v.push(Self::key_name(self.key));
        v
    }

    /// Stored form: "ctrl+alt+shift+f13", "alt+up", "mouse4".
    pub fn to_text(&self) -> String {
        let mut s = String::new();
        for (on, n) in [(self.ctrl, "ctrl+"), (self.alt, "alt+"), (self.shift, "shift+")] {
            if on {
                s.push_str(n);
            }
        }
        let k = match self.key {
            Key::Escape => "esc".to_string(),
            Key::Enter => "enter".into(),
            Key::Tab => "tab".into(),
            Key::Backspace => "backspace".into(),
            Key::Delete => "delete".into(),
            Key::Left => "left".into(),
            Key::Right => "right".into(),
            Key::Up => "up".into(),
            Key::Down => "down".into(),
            Key::Home => "home".into(),
            Key::End => "end".into(),
            Key::PageUp => "pageup".into(),
            Key::PageDown => "pagedown".into(),
            Key::Space => "space".into(),
            Key::Insert => "insert".into(),
            Key::F(n) => format!("f{n}"),
            Key::Char('+') => "plus".into(),
            Key::Char(c) => c.to_string(),
            Key::Mouse(n) => format!("mouse{n}"),
            Key::Other(n) => format!("vk{n}"),
        };
        s.push_str(&k);
        s
    }

    pub fn parse(text: &str) -> Option<Chord> {
        let t = text.trim().to_lowercase();
        if t.is_empty() {
            return None;
        }
        let mut c = Chord::new(Key::Space, false, false, false);
        let mut rest = t.as_str();
        loop {
            if let Some(r) = rest.strip_prefix("ctrl+") {
                c.ctrl = true;
                rest = r;
            } else if let Some(r) = rest.strip_prefix("alt+") {
                c.alt = true;
                rest = r;
            } else if let Some(r) = rest.strip_prefix("shift+") {
                c.shift = true;
                rest = r;
            } else {
                break;
            }
        }
        c.key = match rest {
            "esc" => Key::Escape,
            "enter" => Key::Enter,
            "tab" => Key::Tab,
            "backspace" => Key::Backspace,
            "delete" => Key::Delete,
            "left" => Key::Left,
            "right" => Key::Right,
            "up" => Key::Up,
            "down" => Key::Down,
            "home" => Key::Home,
            "end" => Key::End,
            "pageup" => Key::PageUp,
            "pagedown" => Key::PageDown,
            "space" => Key::Space,
            "insert" => Key::Insert,
            "plus" => Key::Char('+'),
            r if r.starts_with("mouse") => Key::Mouse(r[5..].parse().ok().filter(|n| (3..=5).contains(n))?),
            r if r.starts_with("vk") => Key::Other(r[2..].parse().ok()?),
            r if r.len() > 1 && r.starts_with('f') && r[1..].chars().all(|c| c.is_ascii_digit()) => Key::F(r[1..].parse().ok().filter(|n| (1..=24).contains(n))?),
            r => {
                let mut ch = r.chars();
                let k = ch.next()?;
                if ch.next().is_some() {
                    return None;
                }
                Key::Char(k)
            }
        };
        Some(c)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Action {
    Mute,
    Deafen,
    Talk,
    OpenMic,
    Share,
    Leave,
    Rejoin,
    Anywhere,
    Search,
    Home,
    Back,
    PrevChannel,
    NextChannel,
    NextUnread,
    Latest,
    NextMention,
    MarkRead,
    Messages,
    Friends,
    Saved,
    Updates,
    Online,
    Idle,
    Dnd,
    Invisible,
    Settings,
    ReduceMotion,
    Bigger,
    Smaller,
    Sounds,
    Fps,
    Fell,
    Lucid,
    Photosynthesis,
    Vector,
    Shears,
    Roots,
    Weaver,
    Music,
    Hud,
}

pub struct Info {
    pub action: Action,
    /// Stored name (never changes).
    pub id: &'static str,
    pub name: &'static str,
    pub group: usize,
    /// Held down rather than pressed (push to talk).
    pub hold: bool,
    pub here: Option<Chord>,
    pub anywhere: Option<Chord>,
}

pub const GROUPS: [&str; 5] = ["call", "moving", "places", "you", "the app"];

const fn k(c: char, ctrl: bool, alt: bool, shift: bool) -> Option<Chord> {
    Some(Chord::new(Key::Char(c), ctrl, alt, shift))
}

const fn deck(n: u8) -> Option<Chord> {
    Some(Chord::new(Key::F(n), true, true, true))
}

const fn info(action: Action, id: &'static str, name: &'static str, group: usize, here: Option<Chord>, anywhere: Option<Chord>) -> Info {
    Info { action, id, name, group, hold: false, here, anywhere }
}

pub const ACTIONS: &[Info] = &[
    info(Action::Mute, "mute", "mute", 0, k('m', true, false, true), deck(13)),
    info(Action::Deafen, "deafen", "deafen", 0, k('d', true, false, true), deck(14)),
    Info { action: Action::Talk, id: "talk", name: "push to talk (hold)", group: 0, hold: true, here: Some(Chord::new(Key::Space, true, false, false)), anywhere: deck(17) },
    info(Action::OpenMic, "open-mic", "open mic or push to talk", 0, None, None),
    info(Action::Share, "share", "share the screen", 0, None, deck(15)),
    info(Action::Leave, "leave", "leave the call", 0, None, deck(16)),
    info(Action::Rejoin, "rejoin", "back to the last call", 0, None, None),
    info(Action::Anywhere, "anywhere", "go anywhere", 1, k('k', true, false, false), None),
    info(Action::Search, "search", "search messages", 1, k('f', true, false, false), None),
    info(Action::Home, "home", "home", 1, None, None),
    info(Action::Back, "back", "step back out", 1, Some(Chord::new(Key::Left, false, true, false)), None),
    info(Action::PrevChannel, "prev-channel", "previous conversation", 1, Some(Chord::new(Key::Up, false, true, false)), None),
    info(Action::NextChannel, "next-channel", "next conversation", 1, Some(Chord::new(Key::Down, false, true, false)), None),
    info(Action::NextUnread, "next-unread", "next unread", 1, Some(Chord::new(Key::Down, false, true, true)), None),
    info(Action::Latest, "latest", "jump to the latest", 2, None, None),
    info(Action::NextMention, "next-mention", "next mention of you", 2, None, None),
    info(Action::MarkRead, "mark-read", "mark as read", 2, None, None),
    info(Action::Messages, "messages", "your messages", 2, None, None),
    info(Action::Friends, "friends", "friends", 2, None, None),
    info(Action::Saved, "saved", "saved", 2, None, None),
    info(Action::Updates, "updates", "updates", 2, None, None),
    info(Action::Online, "online", "online", 3, None, None),
    info(Action::Idle, "idle", "idle", 3, None, None),
    info(Action::Dnd, "dnd", "do not disturb", 3, None, None),
    info(Action::Invisible, "invisible", "invisible", 3, None, None),
    info(Action::Settings, "settings", "settings", 4, k(',', true, false, false), None),
    info(Action::ReduceMotion, "reduce-motion", "reduce motion", 4, None, None),
    info(Action::Bigger, "bigger", "bigger text", 4, k('=', true, false, false), None),
    info(Action::Smaller, "smaller", "smaller text", 4, k('-', true, false, false), None),
    info(Action::Sounds, "sounds", "mute or unmute", 4, None, None),
    info(Action::Fps, "fps", "frame rate", 4, None, None),
    info(Action::Fell, "fell", "fell the tree and quit", 4, None, None),
    info(Action::Lucid, "lucid", "lucid: pictures open at once, shares without moss", 4, None, None),
    info(Action::Photosynthesis, "photosynthesis", "photosynthesis: the tree holds still", 4, None, None),
    info(Action::Vector, "vector", "dormant vector mode: still lines for dust", 4, None, None),
    info(Action::Shears, "shears", "pruning shears (keepers)", 2, None, None),
    info(Action::Roots, "roots", "the roots: what keepers did", 2, None, None),
    info(Action::Weaver, "weaver", "the weaver (keepers)", 2, None, None),
    info(Action::Music, "music", "rest or wake the music", 0, None, None),
    info(Action::Hud, "hud", "the ghost hud over a game", 0, None, k('y', false, true, false)),
];

pub fn info_of(a: Action) -> &'static Info {
    ACTIONS.iter().find(|i| i.action == a).unwrap_or(&ACTIONS[0])
}

/// One action as the person has bound it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bind {
    pub action: Action,
    pub here: Option<Chord>,
    pub anywhere: Option<Chord>,
}

pub fn defaults() -> Vec<Bind> {
    ACTIONS.iter().map(|i| Bind { action: i.action, here: i.here, anywhere: i.anywhere }).collect()
}

pub fn get(binds: &[Bind], a: Action) -> Bind {
    binds.iter().find(|b| b.action == a).copied().unwrap_or(Bind { action: a, here: None, anywhere: None })
}

/// Bind `chord` to `a` (inside Yui or anywhere). If another action already has it
/// there, both keep it and it does nothing until one lets go (the keys page shows the
/// clash), so one press never means two things.
pub fn set(binds: &mut Vec<Bind>, a: Action, anywhere: bool, chord: Option<Chord>) {
    match binds.iter_mut().find(|b| b.action == a) {
        Some(b) => {
            if anywhere {
                b.anywhere = chord;
            } else {
                b.here = chord;
            }
        }
        None => binds.push(Bind { action: a, here: if anywhere { None } else { chord }, anywhere: if anywhere { chord } else { None } }),
    }
}

/// Another action holding the same chord as `a` in the same place (a clash).
pub fn clash(binds: &[Bind], a: Action, anywhere: bool) -> Option<Action> {
    let mine = get(binds, a);
    let c = if anywhere { mine.anywhere } else { mine.here }?;
    binds.iter().find(|b| b.action != a && if anywhere { b.anywhere == Some(c) } else { b.here == Some(c) }).map(|b| b.action)
}

/// The action a chord fires inside Yui (none while two actions clash over it).
pub fn here_action(binds: &[Bind], key: Key, m: Mods) -> Option<Action> {
    let mut found = binds.iter().filter(|b| b.here.map(|c| c.matches(key, m)).unwrap_or(false));
    let first = found.next()?;
    if found.next().is_some() {
        return None;
    }
    Some(first.action)
}

/// The global bindings to register, numbered by their place in `ACTIONS` (clashing
/// ones left out).
pub fn globals(binds: &[Bind]) -> Vec<(u32, Chord, bool)> {
    ACTIONS
        .iter()
        .enumerate()
        .filter(|(_, info)| clash(binds, info.action, true).is_none())
        .filter_map(|(i, info)| get(binds, info.action).anywhere.filter(|c| c.global_ok()).map(|c| (i as u32, c, info.hold)))
        .collect()
}

pub fn action_by_index(i: u32) -> Option<Action> {
    ACTIONS.get(i as usize).map(|x| x.action)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chords_survive_the_round_trip() {
        for info in ACTIONS {
            for c in [info.here, info.anywhere].into_iter().flatten() {
                assert_eq!(Chord::parse(&c.to_text()), Some(c), "{}", c.to_text());
            }
        }
        for t in ["ctrl+plus", "mouse4", "alt+shift+pagedown", "f24", "ctrl+,", "vk186"] {
            let c = Chord::parse(t).unwrap();
            assert_eq!(c.to_text(), t);
        }
        assert_eq!(Chord::parse(""), None);
        assert_eq!(Chord::parse("ctrl+"), None);
        assert_eq!(Chord::parse("mouse9"), None);
        assert_eq!(Chord::parse("f99"), None);
    }

    #[test]
    fn one_press_means_one_thing() {
        let mut b = defaults();
        let m = get(&b, Action::Mute).here;
        set(&mut b, Action::Deafen, false, m);
        // both hold it: a clash, and the key does nothing until it is resolved
        assert_eq!(get(&b, Action::Deafen).here, m);
        assert_eq!(clash(&b, Action::Deafen, false), Some(Action::Mute));
        let c = m.unwrap();
        assert_eq!(here_action(&b, c.key, Mods { ctrl: c.ctrl, alt: c.alt, shift: c.shift, meta: false }), None);
        set(&mut b, Action::Mute, false, None);
        assert_eq!(here_action(&b, c.key, Mods { ctrl: c.ctrl, alt: c.alt, shift: c.shift, meta: false }), Some(Action::Deafen));
        // the system wide one of mute is untouched
        assert!(get(&b, Action::Mute).anywhere.is_some());
        // a clash anywhere is not claimed from the system
        let f = get(&b, Action::Mute).anywhere;
        set(&mut b, Action::Leave, true, f);
        assert!(!globals(&b).iter().any(|g| Some(g.1) == f));
        // plain letters are never claimed system wide
        assert!(!Chord::new(Key::Char('v'), false, false, false).global_ok());
        assert!(Chord::new(Key::Mouse(4), false, false, false).global_ok());
        let ids: std::collections::HashSet<&str> = ACTIONS.iter().map(|a| a.id).collect();
        assert_eq!(ids.len(), ACTIONS.len());
    }
}
