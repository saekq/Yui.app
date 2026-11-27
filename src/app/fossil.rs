//! The fossil record. Leaving a place does not make it vanish: as its branch pours
//! away, a dense stippled fossil (a spiral shell in stone) drops from the tree and
//! buries itself in the grass. It is a real file, a .yui archive in the data folder
//! with the place's conversations, people, roles and its own parts (emoji, the fox's
//! words, the record of what its keepers did). Rest the pointer on a fossil to see
//! what it was; drag it to the middle of the screen and the place grows back from
//! it, exactly as it was.

use super::{App, Fx, FxKind};
use crate::anim;
use crate::font::Font;
use crate::model::{now, Fossil, Id, Store};
use crate::platform::CursorIcon;
use crate::text::Style;
use crate::ui::{self, Rect, TextFx};
use std::collections::HashMap;

const TAU: f32 = std::f32::consts::TAU;

/// A fossil on its way down, and one being carried.
#[derive(Default)]
pub struct Fossils {
    /// Dropping out of the tree: file name, from where, since when.
    falling: HashMap<String, ((f32, f32), f32)>,
    carried: Option<String>,
}

fn safe_name(s: &str) -> String {
    let n: String = s.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' }).take(32).collect();
    let n = n.trim_matches('-').to_string();
    if n.is_empty() {
        "place".into()
    } else {
        n
    }
}

/// A fossil's file name as Yui makes them: letters, digits and dashes, ending .yui.
pub fn fossil_file_ok(file: &str) -> bool {
    file.len() < 120 && file.ends_with(".yui") && !file.starts_with('.') && file.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.') && !file.contains("..")
}

impl App {
    /// A place is being left: keep it as a fossil (a .yui archive), and let it drop.
    pub(super) fn make_fossil(&mut self, cid: Id) {
        let Some(com) = self.store.community(cid).cloned() else { return };
        let chans = self.store.community_channels(cid);
        let mut part = Store { communities: vec![com.clone()], channels: self.store.channels.iter().filter(|c| chans.contains(&c.id)).cloned().collect(), ..self.store.clone() };
        // only who it needs: its members and everyone who spoke there
        let mut people: std::collections::HashSet<Id> = com.members.iter().copied().collect();
        for c in &part.channels {
            for m in &c.messages {
                people.insert(m.author);
            }
        }
        part.users.retain(|u| people.contains(&u.id) || u.id == part.me);
        part.saved.clear();
        part.activity.clear();
        part.drafts.clear();
        part.hidden.clear();
        part.extra.personas.clear();
        part.extra.persona = None;
        part.extra.fossils.clear();
        part.extra.places.retain(|p| p.community == cid);
        let text = crate::json::to_string(&crate::persist::store_to(&part));
        let dir = crate::persist::data_dir().join("fossils");
        let _ = std::fs::create_dir_all(&dir);
        let file = format!("{}-{}.yui", safe_name(&com.name), now());
        if std::fs::write(dir.join(&file), text).is_err() {
            return;
        }
        self.store.extra.fossils.retain(|f| f.file != file);
        self.store.extra.fossils.push(Fossil { name: com.name.clone(), file: file.clone(), ts: now() });
        if self.store.extra.fossils.len() > 12 {
            self.store.extra.fossils.remove(0);
        }
        self.store.touch();
        // it drops from about where the branch was
        let (ox, oy, z) = self.tree_xf();
        let from = self.lobe_of(super::Branch::Community(cid)).and_then(|li| self.tree.lobes.get(li)).map(|l| (ox + l.center.0 * z, oy + l.center.1 * z)).unwrap_or((ox, oy - 200.0));
        self.fossils.falling.insert(file, (from, self.time));
    }

    /// Bring a place back from its fossil.
    fn revive(&mut self, file: &str) -> bool {
        // only a plain file name of our own making (never a path)
        if !fossil_file_ok(file) {
            return false;
        }
        let path = crate::persist::data_dir().join("fossils").join(file);
        let Some(text) = std::fs::metadata(&path).ok().filter(|m| m.len() < 256 << 20).and_then(|_| std::fs::read_to_string(&path).ok()) else { return false };
        let Some(old) = crate::json::parse(&text).ok().and_then(|j| crate::persist::store_from(&j)) else { return false };
        let Some(com) = old.communities.first().cloned() else { return false };
        if self.store.communities.len() >= crate::world::MAX_COMMUNITIES || self.store.community(com.id).is_some() {
            return false;
        }
        for u in old.users.iter() {
            if self.store.users.iter().all(|x| x.id != u.id) && u.id != old.me {
                self.store.users.push(u.clone());
            }
        }
        // its own ids never come back into use, so they slot straight in
        for c in old.channels.iter() {
            if self.store.channel(c.id).is_none() {
                let mut c = c.clone();
                for m in c.messages.iter_mut() {
                    if m.author == old.me {
                        m.author = self.store.me;
                    }
                }
                self.store.channels.push(c);
            }
        }
        let mut com = com;
        for m in com.members.iter_mut() {
            if *m == old.me {
                *m = self.store.me;
            }
        }
        com.last_visit = now();
        self.store.communities.push(com.clone());
        if let Some(p) = old.extra.places.into_iter().find(|p| p.community == com.id) {
            self.store.extra.places.retain(|x| x.community != com.id);
            self.store.extra.places.push(p);
        }
        self.store.next_id = self.store.next_id.max(old.next_id);
        self.store.extra.fossils.retain(|f| f.file != file);
        self.store.touch();
        self.toast_note(&format!("{} grows back", com.name));
        true
    }

    /// The fossils in the grass (and one dropping, or being carried).
    pub(super) fn fossils_ui(&mut self) {
        if self.store.extra.fossils.is_empty() || !self.awake() {
            return;
        }
        let t = self.time;
        let pal = self.ui.pal;
        let ts = self.ts();
        let still = self.still_world();
        let (w, h) = self.logical();
        let ground = self.ground_y();
        let fade = (1.0 - self.dive()) * self.fell_grass();
        if fade <= 0.02 {
            return;
        }
        let list = self.store.extra.fossils.clone();
        let (mx, my) = self.ui.mouse();
        let mut revive: Option<String> = None;
        for (i, f) in list.iter().enumerate() {
            // resting places along the meadow, left of the figure
            let rest = (w * (0.12 + 0.62 * ((i as f32 * 0.37 + 0.11) % 1.0)), ground - 3.0);
            let carried = self.fossils.carried.as_deref() == Some(f.file.as_str());
            let mut p = rest;
            let mut buried = 1.0;
            if let Some(&(from, at)) = self.fossils.falling.get(&f.file) {
                let age = t - at;
                let fall = 0.9;
                if age < fall && !still {
                    let u = age / fall;
                    p = (from.0 + (rest.0 - from.0) * u, from.1 + (rest.1 - from.1) * u * u);
                    buried = 0.0;
                } else {
                    if age < fall + 0.05 && !still {
                        // the thud: dirt flung up
                        let mut rng = anim::Rng::new(at.to_bits() as u64);
                        for _ in 0..34 {
                            self.fx.push(Fx {
                                x: rest.0 + rng.range(-14.0, 14.0),
                                y: rest.1,
                                vx: rng.range(-90.0, 90.0),
                                vy: rng.range(-170.0, -50.0),
                                life: 0.0,
                                max: rng.range(0.5, 0.9),
                                size: rng.range(0.5, 0.9),
                                bright: 0.55,
                                kind: FxKind::Burst,
                            });
                        }
                    }
                    buried = if still { 1.0 } else { anim::smoothstep(fall, fall + 0.6, age) };
                    if age > fall + 1.0 {
                        self.fossils.falling.remove(&f.file);
                    }
                }
                self.ui.wants_frame = true;
            }
            if carried {
                p = (mx, my);
                buried = 0.0;
            }
            let id = ui::id2(ui::id("fossil"), anim::hash_str(&f.file));
            let r = Rect::new(p.0 - 14.0, p.1 - 16.0, 28.0, 20.0);
            let resp = self.ui.interact(id, r, CursorIcon::Hand);
            if resp.pressed {
                self.fossils.carried = Some(f.file.clone());
            }
            if resp.hover_t > 0.3 && !carried {
                let when = crate::timefmt::stamp(f.ts);
                self.hints.extra.push((id, format!("{}, left {when}: drag it to the middle to bring it back", f.name)));
            }
            // the shell in stone: a spiral of dense dots, sunk into the grass
            let s = 1.0 + 0.15 * resp.hover_t;
            let sink = 7.0 * buried;
            self.ui.glow(p.0, p.1 - 6.0 + sink, 18.0, ui::with_alpha(pal.bg, 0.5 * fade));
            for j in 0..120 {
                let u = j as f32 / 119.0;
                let a = u * TAU * 2.6;
                let rad = (1.5 + 10.5 * u) * s;
                let (x, y) = (p.0 + a.cos() * rad, p.1 - 8.0 + sink + a.sin() * rad * 0.78);
                // the ground hides what is buried
                if y > ground + 1.0 && !carried && buried > 0.0 {
                    continue;
                }
                let ribs = (a * 3.0).sin().abs();
                self.ui.circle(x, y, 0.6 + 0.3 * ribs, ui::with_alpha(ui::mix(pal.dim, pal.soft, 0.4 + 0.4 * ribs), fade * (0.6 + 0.3 * resp.hover_t)));
            }
            if carried {
                // let go near the middle: it grows back
                let mid = (w * 0.5, h * 0.45);
                let near = (mx - mid.0).hypot(my - mid.1) < (w.min(h) * 0.22);
                if near {
                    for j in 0..40 {
                        let a = j as f32 / 40.0 * TAU + t;
                        self.ui.circle(mid.0 + a.cos() * 60.0, mid.1 + a.sin() * 60.0, 0.8, ui::with_alpha(pal.ink, 0.5));
                    }
                    let st = Style::new(Font::Regular, 12.5 * ts, ui::with_alpha(pal.ink, 0.9));
                    let line = format!("let go to bring {} back", f.name);
                    let lw = self.ui.measure(&line, st);
                    self.ui.label(&line, mid.0 - lw * 0.5, mid.1 + 72.0, st, TextFx::None);
                }
                if !self.ui.input.down[0] {
                    self.fossils.carried = None;
                    if near {
                        revive = Some(f.file.clone());
                    }
                }
                self.ui.wants_frame = true;
            }
        }
        if let Some(file) = revive {
            if !self.revive(&file) {
                self.toast_note("that fossil could not be brought back (the garden may be full)");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fossil_names_are_never_paths() {
        assert!(fossil_file_ok("book-club-1700000000.yui"));
        assert!(!fossil_file_ok("../yui.json"));
        assert!(!fossil_file_ok("..\\accounts.yui"));
        assert!(!fossil_file_ok("a/b.yui"));
        assert!(!fossil_file_ok("c:.yui"));
        assert!(!fossil_file_ok("notes.txt"));
        assert_eq!(safe_name("Book Club!"), "book-club");
    }
}
