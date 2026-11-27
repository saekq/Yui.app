//! Tending a place: its keepers' tools.
//!
//! - **The fox** (the AutoMod symbiote): a small fox of dots that trots along the
//!   branch it was planted on. When a message in its place has one of the place's
//!   banned words in it, the fox leaps across, bites it, and the message tears apart
//!   into dust. Keepers plant it with /fox (or by dragging its seed in the Weaver) and
//!   keep its words with /ban and /unban.
//! - **The pruning shears**: a keeper turns them on (their key, or the shears by the
//!   conversation's name) and drags a swipe across the conversation; a line of
//!   stippled light follows the pointer, and every message it crosses shatters into
//!   dust and is gone.
//! - **The root system** (the audit log): click the foot of the trunk (hold it, as
//!   ever, for the pickaxe) and the world rises to show the soil under it: a dense
//!   web of roots, one running out for everything the keepers did (who quieted,
//!   removed, banned or pruned whom, and when), fine threads joining them like nerves
//!   and faint impulses running along them. Whenever a keeper acts, a pulse of light
//!   runs down the trunk into the ground, and with the soil open, on into that root to
//!   flash at its end. Rest the pointer on a root: the soil round it trembles and the
//!   roots themselves grow out into the words of what happened.

use super::{App, Fx, FxKind, LabelTarget, View};
use crate::anim::{self, Spring};
use crate::font::Font;
use crate::model::{now, Audit, Id};
use crate::platform::{CursorIcon, Key};
use crate::text::Style;
use crate::ui::{self, Rect, TextFx};

const TAU: f32 = std::f32::consts::TAU;
const PI: f32 = std::f32::consts::PI;

/// The fox, out on a hunt: which message, from where, since when.
pub struct Hunt {
    ch: Id,
    msg: Id,
    from: (f32, f32),
    born: f32,
    bit: bool,
}

pub struct Tend {
    /// The fox's walk along its branch (0..1), which way it faces, and a pause.
    along: f32,
    dir: f32,
    rest: f32,
    /// Where it was drawn last.
    pub fox_at: Option<(f32, f32)>,
    hunts: Vec<Hunt>,
    hop: f32,
    /// The shears: on, the swipe's trail (x, y, when), what it has cut.
    pub shears: bool,
    trail: Vec<(f32, f32, f32)>,
    /// Message rects in the conversation as last drawn: (channel, message, rect).
    pub msg_rects: Vec<(Id, Id, Rect)>,
    /// The root system: open (0..1), whose (None: every place), since when.
    pub roots: Option<(Option<Id>, f32)>,
    pub roots_k: Spring,
    /// Pulses of light on their way down for what keepers just did (the entry, since
    /// when), and the root the pointer rests on (since when).
    pulses: Vec<((i64, Id, Id), f32)>,
    root_hover: Option<(usize, f32)>,
}

impl Default for Tend {
    fn default() -> Tend {
        Tend {
            along: 0.4,
            dir: 1.0,
            rest: 0.0,
            fox_at: None,
            hunts: Vec::new(),
            hop: -9.0,
            shears: false,
            trail: Vec::new(),
            msg_rects: Vec::new(),
            roots: None,
            roots_k: Spring::new(0.0, anim::apple(0.6, 0.85)),
            pulses: Vec::new(),
            root_hover: None,
        }
    }
}

impl App {
    // ------------------------------------------------------------------ the record

    /// Note something a keeper (or a symbiote, actor 0) did in a place.
    pub(super) fn audit(&mut self, cid: Id, actor: Id, target: Id, what: &str) {
        let ts = now();
        // a pulse of light runs down the trunk into the roots
        if self.motion() > 0.0 && !self.store.settings.reduced_motion {
            self.tend.pulses.push(((ts, actor, target), self.time));
            self.tend.pulses.retain(|p| self.time - p.1 < 4.0);
        }
        let p = self.store.place_mut(cid);
        p.audit.push(Audit { ts, actor, target, what: what.chars().take(80).collect() });
        if p.audit.len() > 200 {
            let n = p.audit.len() - 200;
            p.audit.drain(..n);
        }
        self.store.touch();
    }

    fn actor_name(&self, id: Id) -> String {
        if id == 0 {
            "the fox".into()
        } else if id == self.store.me {
            "you".into()
        } else {
            self.store.user(id).name.clone()
        }
    }

    // ------------------------------------------------------------------ keepers' commands

    /// Commands only keepers use: /ban, /unban, /banned, /fox, /jelly, /roots, /weave,
    /// /shears.
    pub(super) fn moderation_slash(&mut self, ch: Id, cmd: &str, args: &str) -> bool {
        let Some(cid) = self.community_of(ch) else {
            if matches!(cmd, "ban" | "unban" | "banned" | "fox" | "jelly" | "roots" | "weave" | "shears") {
                self.toast_note("that is for a place's keepers, in the place");
                return true;
            }
            return false;
        };
        let me = self.store.me;
        let keeper = self.keeps(me, cid);
        let words = args.trim().to_lowercase();
        match cmd {
            "banned" => {
                let list = self.store.place(cid).banned;
                self.toast_note(&if list.is_empty() { "the fox bites nothing here yet".to_string() } else { format!("the fox bites: {}", list.join(", ")) });
            }
            "ban" | "unban" | "fox" | "jelly" | "weave" | "shears" if !keeper => self.toast_note("only this place's keepers can do that"),
            "ban" if !words.is_empty() => {
                let w: String = words.chars().take(40).collect();
                let p = self.store.place_mut(cid);
                if !p.banned.contains(&w) && p.banned.len() < 64 {
                    p.banned.push(w.clone());
                }
                self.audit(cid, me, 0, &format!("banned the words \"{w}\""));
                self.toast_note(&format!("the fox will bite \"{w}\""));
            }
            "unban" if !words.is_empty() => {
                self.store.place_mut(cid).banned.retain(|b| *b != words);
                self.audit(cid, me, 0, &format!("let \"{words}\" be said again"));
                self.toast_note(&format!("\"{words}\" can be said again"));
            }
            "ban" | "unban" => self.toast_note("which words? /ban free nitro"),
            "fox" => {
                if words == "away" {
                    self.store.place_mut(cid).fox = None;
                    self.audit(cid, me, 0, "sent the fox away");
                    self.toast_note("the fox has gone");
                } else {
                    self.store.place_mut(cid).fox = Some(ch);
                    self.audit(cid, me, 0, "planted the fox");
                    self.toast_note(&format!("the fox lives on {} now", self.store.channel_title(ch)));
                }
                self.store.touch();
            }
            "jelly" => {
                let away = words == "away";
                self.store.place_mut(cid).jelly = !away;
                self.audit(cid, me, 0, if away { "sent the jellyfish away" } else { "planted the jellyfish" });
                self.toast_note(if away { "the jellyfish has gone" } else { "the jellyfish floats in the voice grove" });
                self.store.touch();
            }
            "roots" => self.open_roots(Some(cid)),
            "weave" => self.open_weaver(cid),
            "shears" => self.toggle_shears(),
            _ => return false,
        }
        true
    }

    // ------------------------------------------------------------------ the fox

    /// A message just arrived: the fox checks it for its place's banned words.
    pub(super) fn fox_watch(&mut self, ch: Id, msg: Id) {
        let Some(cid) = self.community_of(ch) else { return };
        let place = self.store.place(cid);
        if place.fox.is_none() || place.banned.is_empty() {
            return;
        }
        let Some(m) = self.store.message(ch, msg) else { return };
        if self.keeps(m.author, cid) {
            return;
        }
        let text = m.text.to_lowercase();
        if !place.banned.iter().any(|b| !b.is_empty() && text.contains(b.as_str())) {
            return;
        }
        let author = m.author;
        let from = self.tend.fox_at.unwrap_or((0.0, 0.0));
        if self.current_channel() == Some(ch) && self.motion() > 0.0 && !self.store.settings.reduced_motion {
            self.tend.hunts.push(Hunt { ch, msg, from, born: self.time, bit: false });
        } else {
            self.dissolve_message(ch, msg, false);
            let place_name = self.store.community(cid).map(|c| c.name.clone()).unwrap_or_default();
            self.toast_note(&format!("the fox bit a message in {place_name}"));
        }
        let who = self.store.user(author).name.clone();
        self.audit(cid, 0, author, &format!("bit a message from {who}"));
    }

    /// The fox on its branch, and out on its hunts.
    pub(super) fn fox_ui(&mut self) {
        let t = self.time;
        let dt = self.ui.dt.min(0.05);
        let still = self.still_world();
        let pal = self.ui.pal;
        // where it lives: a place with a fox whose branch is in view
        let mut perch: Option<((f32, f32, f32, f32), Id)> = None;
        for c in self.store.communities.iter() {
            let Some(fch) = self.store.place(c.id).fox else { continue };
            // its own conversation's label if it shows, else its place's
            let spot = self
                .label_spots
                .iter()
                .find(|s| s.0 == LabelTarget::Channel(fch))
                .or_else(|| self.label_spots.iter().find(|s| s.0 == LabelTarget::Branch(super::Branch::Community(c.id))))
                .map(|s| (s.1, s.2));
            if let Some((tx, ty)) = spot {
                if let Some(snap) = self.last_labels.iter().find(|l| (l.tx - tx).abs() < 1.0 && (l.y - ty).abs() < 1.0) {
                    perch = Some((snap.line, c.id));
                    break;
                }
            }
        }
        let a_all = self.tree_alpha() * self.fell_tree_alpha();
        let hunting = !self.tend.hunts.is_empty();
        if let Some(((x0, y0, x1, y1), cid)) = perch.filter(|_| a_all > 0.05 && !self.fell_dead()) {
            // trotting back and forth along its branch, now and then stopping to sniff
            if !still && !hunting {
                if self.tend.rest > 0.0 {
                    self.tend.rest -= dt;
                } else {
                    if self.tend.dir == 0.0 {
                        self.tend.dir = 1.0;
                    }
                    self.tend.along += self.tend.dir * dt * 0.16;
                    if self.tend.along > 0.85 || self.tend.along < 0.12 {
                        self.tend.along = self.tend.along.clamp(0.12, 0.85);
                        self.tend.dir = -self.tend.dir;
                        self.tend.rest = 1.2 + anim::hash01((t * 10.0) as u64) * 2.5;
                    }
                }
            }
            let u = self.tend.along.clamp(0.0, 1.0);
            let (x, y) = (x0 + (x1 - x0) * u, y0 + (y1 - y0) * u);
            let facing = if (x1 - x0) * self.tend.dir >= 0.0 { 1.0 } else { -1.0 };
            let trotting = !still && self.tend.rest <= 0.0 && !hunting;
            let hop = if t - self.tend.hop < 0.4 && !still { (((t - self.tend.hop) / 0.4) * PI).sin() * 9.0 } else { 0.0 };
            if !hunting {
                let rid = ui::id("fox");
                let resp = self.ui.interact(rid, Rect::new(x - 16.0, y - 20.0, 32.0, 22.0), CursorIcon::Hand);
                if resp.clicked {
                    self.tend.hop = t;
                }
                if resp.hover_t > 0.3 {
                    let banned = self.store.place(cid).banned;
                    let txt = if self.keeps(self.store.me, cid) && !banned.is_empty() { format!("the fox keeps out: {}", banned.join(", ")) } else { "the fox keeps this place tidy".to_string() };
                    self.hints.extra.push((rid, txt));
                }
                self.draw_fox(x, y - 1.5 - hop, 1.0, facing, if trotting { t * 9.0 } else { 0.0 }, 0, a_all);
            }
            self.tend.fox_at = Some((x, y));
            if trotting || hop > 0.0 {
                self.ui.wants_frame = true;
            }
        } else {
            self.tend.fox_at = None;
        }
        // ---- the hunts: a leap across to the message, a bite, and back
        let mut hunts = std::mem::take(&mut self.tend.hunts);
        for h in hunts.iter_mut() {
            let age = t - h.born;
            let target = self.tend.msg_rects.iter().find(|r| r.0 == h.ch && r.1 == h.msg).map(|r| (r.2.x + 18.0, r.2.y + 16.0));
            let Some(to) = target.or(if h.bit { Some((h.from.0 + 200.0, h.from.1)) } else { None }) else {
                // not on screen: it bites at once
                if !h.bit {
                    h.bit = true;
                    self.dissolve_message(h.ch, h.msg, false);
                }
                continue;
            };
            let from = if h.from == (0.0, 0.0) { (to.0 - 260.0, to.1 + 120.0) } else { h.from };
            const LEAP: f32 = 0.55;
            if age < LEAP {
                let u = anim::ease_in_out(age / LEAP);
                let (x, y) = (from.0 + (to.0 - from.0) * u, from.1 + (to.1 - from.1) * u - (u * PI).sin() * 90.0);
                self.draw_fox(x, y, 1.15, if to.0 >= from.0 { 1.0 } else { -1.0 }, t * 14.0, 1, 1.0);
            } else if age < LEAP + 0.35 {
                if !h.bit {
                    h.bit = true;
                    // the bite: the text tears apart into dust
                    let mut rng = anim::Rng::new(h.msg ^ 0xb17e);
                    if let Some(r) = self.tend.msg_rects.iter().find(|r| r.0 == h.ch && r.1 == h.msg).map(|r| r.2) {
                        for _ in 0..140 {
                            let (px, py) = (r.x + 30.0 + rng.f() * (r.w - 40.0).max(10.0), r.y + 8.0 + rng.f() * (r.h - 12.0).max(6.0));
                            let ang = ((py - to.1).atan2(px - to.0)) + rng.range(-0.6, 0.6);
                            let sp = rng.range(60.0, 260.0);
                            self.fx.push(Fx {
                                x: px,
                                y: py,
                                vx: ang.cos() * sp,
                                vy: ang.sin() * sp - 60.0,
                                life: 0.0,
                                max: rng.range(0.7, 1.3),
                                size: rng.range(0.5, 0.9),
                                bright: 0.9,
                                kind: FxKind::Fall(self.ground_y()),
                            });
                        }
                    }
                    self.dissolve_message(h.ch, h.msg, false);
                }
                self.draw_fox(to.0, to.1, 1.15, 1.0, 0.0, 2, 1.0);
            } else if age < LEAP * 2.0 + 0.35 {
                let u = anim::ease_in_out((age - LEAP - 0.35) / LEAP);
                let (x, y) = (to.0 + (from.0 - to.0) * u, to.1 + (from.1 - to.1) * u - (u * PI).sin() * 70.0);
                self.draw_fox(x, y, 1.1, if from.0 >= to.0 { 1.0 } else { -1.0 }, t * 14.0, 1, 1.0);
            }
            self.ui.wants_frame = true;
        }
        hunts.retain(|h| t - h.born < 0.55 * 2.0 + 0.4);
        self.tend.hunts = hunts;
        let _ = pal;
    }

    /// A fox of dots: feet at (x, y), `s` its size, facing +1 right or -1 left, `gait`
    /// the phase of its trot, `pose` 0 trotting, 1 leaping, 2 biting.
    pub(super) fn draw_fox(&mut self, x: f32, y: f32, s: f32, facing: f32, gait: f32, pose: u8, alpha: f32) {
        let pal = self.ui.pal;
        let body = ui::with_alpha(ui::mix(pal.soft, pal.ink, 0.75), alpha);
        let dim = ui::with_alpha(ui::mix(pal.dim, pal.soft, 0.6), alpha);
        let dot = |app: &mut App, px: f32, py: f32, r: f32, c: ui::Color| app.ui.circle(x + px * facing * s, y + py * s, r, c);
        // a little dark behind it so it reads over the leaves
        self.ui.glow(x, y - 7.0 * s, 16.0 * s, ui::with_alpha(pal.bg, 0.5 * alpha));
        let tilt = if pose == 1 { -0.18 } else { 0.0 };
        let lift = |px: f32| px * tilt;
        // the body
        for i in 0..44 {
            let a = i as f32 * 2.399;
            let r = (i as f32 / 44.0).sqrt();
            let (px, py) = (a.cos() * 8.0 * r, -7.5 + a.sin() * 3.4 * r);
            dot(self, px, py + lift(px), 0.6, body);
        }
        // the neck and head, a sharp snout and two tall ears
        for i in 0..8 {
            let u = i as f32 / 7.0;
            dot(self, 6.5 + 3.0 * u, -9.0 - 3.0 * u + lift(8.0), 0.65, body);
        }
        for i in 0..18 {
            let a = i as f32 * 2.399;
            let r = (i as f32 / 18.0).sqrt();
            dot(self, 11.0 + a.cos() * 2.8 * r, -13.0 + a.sin() * 2.4 * r + lift(11.0), 0.6, body);
        }
        let jaw = if pose == 2 { 0.45 } else { 0.0 };
        for i in 0..6 {
            let u = i as f32 / 5.0;
            dot(self, 13.0 + 4.0 * u, -13.6 + 1.0 * u - jaw * 4.0 * u + lift(14.0), 0.55, body);
            if jaw > 0.0 {
                dot(self, 13.0 + 3.6 * u, -12.2 + 2.6 * u * jaw * 2.0 + lift(14.0), 0.5, body);
            }
        }
        for (ex, lean) in [(9.6f32, -0.6f32), (12.0, 0.3)] {
            for i in 0..5 {
                let u = i as f32 / 4.0;
                dot(self, ex + lean * u, -15.0 - 4.2 * u + lift(ex), 0.55, body);
            }
        }
        dot(self, 12.2, -13.8 + lift(12.0), 0.7, ui::with_alpha(pal.bg, alpha));
        // the brush of a tail, its tip the brightest
        let wag = (gait * 0.5).sin() * 0.15;
        for i in 0..34 {
            let u = i as f32 / 33.0;
            let (cx, cy) = (-7.5 - 9.0 * u, -8.0 - 6.0 * (u * PI * 0.8).sin() + wag * 10.0 * u);
            let thick = (u * PI).sin() * 2.4 + 0.6;
            let j = anim::hash01(i as u64 * 31) - 0.5;
            let c = if u > 0.82 { ui::with_alpha(pal.ink, alpha) } else { body };
            dot(self, cx, cy + j * thick + lift(cx), 0.6, c);
            dot(self, cx + 0.6, cy - j * thick * 0.8 + lift(cx), 0.5, c);
        }
        // the legs, trotting (stretched out in a leap)
        for (k, lx) in [-5.0f32, -3.0, 3.5, 5.5].into_iter().enumerate() {
            let ph = gait + k as f32 * PI * 0.5 + if k >= 2 { PI } else { 0.0 };
            let swing = match pose {
                1 => {
                    if k < 2 {
                        -3.0
                    } else {
                        3.0
                    }
                }
                _ => ph.sin() * 2.0,
            };
            for i in 0..5 {
                let u = i as f32 / 4.0;
                dot(self, lx + swing * u, -4.5 + 4.5 * u + lift(lx), 0.5, dim);
            }
        }
    }

    // ------------------------------------------------------------------ the shears

    pub(super) fn toggle_shears(&mut self) {
        let keeper = self.current_channel().and_then(|ch| self.community_of(ch)).map_or(false, |cid| self.keeps(self.store.me, cid));
        if !keeper && !self.tend.shears {
            self.toast_note("the shears are for a place's keepers, in its conversations");
            return;
        }
        self.tend.shears = !self.tend.shears;
        self.tend.trail.clear();
        self.toast_note(if self.tend.shears { "the shears are out: swipe across what should go" } else { "the shears are put away" });
    }

    /// While the shears are out: the swipe, its light, and what it cuts.
    pub(super) fn shears_ui(&mut self) {
        let Some(ch) = self.current_channel() else {
            self.tend.shears = false;
            return;
        };
        if !self.tend.shears {
            return;
        }
        let t = self.time;
        let pal = self.ui.pal;
        let (mx, my) = self.ui.mouse();
        let (w, h) = self.logical();
        // take the conversation for the swipe
        let resp = self.ui.interact(ui::id("shears"), Rect::new(0.0, 0.0, w, h), CursorIcon::Crosshair);
        if self.ui.input.take_key(Key::Escape) {
            self.tend.shears = false;
            return;
        }
        if resp.down || (resp.pressed && self.ui.input.down[0]) {
            let last = self.tend.trail.last().copied();
            if last.map_or(true, |l| (l.0 - mx).hypot(l.1 - my) > 3.0) {
                self.tend.trail.push((mx, my, t));
                // whatever the blade passes through is cut
                if let Some((lx, ly, _)) = last {
                    let hit: Vec<Id> = self.tend.msg_rects.iter().filter(|r| r.0 == ch && seg_hits_rect((lx, ly), (mx, my), r.2)).map(|r| r.1).collect();
                    for msg in hit {
                        if self.dissolve_t(ch, msg).is_none() {
                            let author = self.store.message(ch, msg).map(|m| m.author).unwrap_or(0);
                            let mut rng = anim::Rng::new(msg ^ 0x5ea5);
                            for _ in 0..16 {
                                let a = rng.range(0.0, TAU);
                                let sp = rng.range(40.0, 160.0);
                                self.fx.push(Fx { x: mx, y: my, vx: a.cos() * sp, vy: a.sin() * sp, life: 0.0, max: rng.range(0.3, 0.6), size: 0.6, bright: 0.9, kind: FxKind::Burst });
                            }
                            self.prune_message(ch, msg);
                            if let Some(cid) = self.community_of(ch) {
                                let who = self.store.user(author).name.clone();
                                self.audit(cid, self.store.me, author, &format!("pruned a message from {who}"));
                            }
                        }
                    }
                }
            }
        }
        // the trail of light, fading behind the blade
        self.tend.trail.retain(|p| t - p.2 < 0.45);
        let pts = self.tend.trail.clone();
        for win in pts.windows(2) {
            let (a, b) = (win[0], win[1]);
            let k = 1.0 - (t - b.2) / 0.45;
            let n = (((b.0 - a.0).hypot(b.1 - a.1)) / 2.0) as usize + 1;
            for j in 0..n {
                let u = j as f32 / n as f32;
                self.ui.circle(a.0 + (b.0 - a.0) * u, a.1 + (b.1 - a.1) * u, 0.7 + 0.6 * k, ui::with_alpha(pal.ink, k));
            }
            self.ui.glow(b.0, b.1, 8.0, ui::with_alpha(pal.ink, 0.2 * k));
        }
        // the blades by the pointer
        let open = if resp.down { 0.1 } else { 0.35 + 0.08 * (t * 3.0).sin() };
        for s in [-1.0f32, 1.0] {
            let a = -PI * 0.25 + s * open;
            for j in 0..8 {
                let u = j as f32 / 7.0;
                self.ui.circle(mx + 14.0 + a.cos() * 12.0 * u, my - 14.0 + a.sin() * 12.0 * u, 0.7, ui::with_alpha(pal.ink, 0.9));
            }
        }
        self.ui.ring(mx + 14.0, my - 14.0, 2.0, 0.8, ui::with_alpha(pal.ink, 0.9));
        self.ui.wants_frame = true;
    }

    // ------------------------------------------------------------------ the root system

    pub(super) fn open_roots(&mut self, cid: Option<Id>) {
        self.tend.roots = Some((cid, self.time));
        self.tend.roots_k.set(1.0);
        if !matches!(self.view, View::Home) {
            self.go(View::Home);
        }
        self.aim_camera();
    }

    pub(super) fn toggle_roots(&mut self) {
        if self.tend.roots.is_some() {
            self.tend.roots = None;
            self.tend.roots_k.set(0.0);
            self.aim_camera();
        } else {
            let cid = self.current_community();
            self.open_roots(cid);
        }
    }

    /// How far the world has risen to show the soil (0..1).
    pub(super) fn roots_lift(&self) -> f32 {
        self.tend.roots_k.pos.clamp(0.0, 1.2)
    }

    /// The soil under the tree, and a root for everything the keepers did.
    pub(super) fn roots_ui(&mut self) {
        let dt = self.ui.dt.min(0.05);
        let still = self.still_world();
        self.tend.roots_k.update(dt);
        if still {
            let tgt = self.tend.roots_k.target;
            self.tend.roots_k.snap(tgt);
        }
        if !self.tend.roots_k.settled() {
            self.ui.wants_frame = true;
        }
        let k = self.tend.roots_k.pos.clamp(0.0, 1.0);
        if !matches!(self.view, View::Home) && self.tend.roots.is_some() {
            self.tend.roots = None;
            self.tend.roots_k.set(0.0);
            self.aim_camera();
        }
        let pal = self.ui.pal;
        let t = self.time;
        let ts = self.ts();
        let (w, h) = self.logical();
        let (ox, oy, z) = self.tree_xf();
        let ground = self.ground_y();
        let foot = (ox, ground + 2.0);
        // ---- what keepers did: a pulse down the trunk (drawn whether the soil is open
        // or not; with it closed, the pulse sinks into the ground at the foot)
        const DOWN: f32 = 650.0;
        let crown = if self.tree.lobes.is_empty() { -200.0 } else { self.tree.lobes.iter().map(|l| l.center.1).sum::<f32>() / self.tree.lobes.len() as f32 };
        let top = (ox, oy + crown * z);
        let trunk_len = (foot.1 - top.1).max(1.0);
        let trunk_t = trunk_len / DOWN;
        let open = k > 0.5;
        let tree_shown = self.tree_ready() && !self.fell_busy() && self.tree_alpha() > 0.5;
        let mut into_roots: Vec<((i64, Id, Id), f32)> = Vec::new();
        let pulses = std::mem::take(&mut self.tend.pulses);
        let mut keep = Vec::new();
        for (key, born) in pulses {
            let age = t - born;
            if age < trunk_t {
                if tree_shown {
                    let y = top.1 + age * DOWN;
                    for b in 0..7 {
                        let yy = y - b as f32 * 5.0;
                        if yy < top.1 {
                            break;
                        }
                        self.ui.circle(ox + 0.5, yy, if b == 0 { 1.6 } else { 0.9 }, ui::with_alpha(pal.ink, if b == 0 { 1.0 } else { 0.55 / b as f32 }));
                    }
                    self.ui.glow(ox, y, 11.0, ui::with_alpha(pal.ink, 0.3));
                }
                self.ui.wants_frame = true;
                keep.push((key, born));
            } else if open {
                into_roots.push((key, born));
                keep.push((key, born));
            } else if age < trunk_t + 0.6 {
                // into the ground: a flash at the foot, spreading along the soil
                if tree_shown {
                    let u = (age - trunk_t) / 0.6;
                    for j in 0..16 {
                        let a = j as f32 / 16.0 * TAU;
                        let rr = 3.0 + 26.0 * anim::ease_out_cubic(u);
                        self.ui.circle(foot.0 + a.cos() * rr, foot.1 + 2.0 + a.sin() * rr * 0.22, 0.65, ui::with_alpha(pal.ink, 0.85 * (1.0 - u)));
                    }
                    self.ui.glow(foot.0, foot.1, 14.0, ui::with_alpha(pal.ink, 0.35 * (1.0 - u)));
                }
                self.ui.wants_frame = true;
                keep.push((key, born));
            }
        }
        self.tend.pulses = keep;
        if k <= 0.01 {
            self.tend.root_hover = None;
            return;
        }
        // the soil: a darker band with a little grain in it
        let soil = Rect::new(0.0, ground + 6.0, w, (h - ground).max(0.0));
        self.ui.vgrad(Rect::new(0.0, ground - 2.0, w, 40.0), 0.0, 0.5 * k, ui::mix(pal.bg, [0.0, 0.0, 0.0, 1.0], 0.3));
        self.ui.rect(Rect::new(0.0, ground + 38.0, w, (h - ground - 38.0).max(0.0)), ui::with_alpha(ui::mix(pal.bg, [0.0, 0.0, 0.0, 1.0], 0.3), 0.5 * k), 0.0);
        // whose roots
        let whose = self.tend.roots.and_then(|r| r.0);
        let mut entries: Vec<(Id, Audit)> = Vec::new();
        for c in self.store.communities.iter() {
            if whose.map_or(true, |x| x == c.id) {
                for a in self.store.place(c.id).audit.iter() {
                    entries.push((c.id, a.clone()));
                }
            }
        }
        entries.sort_by_key(|e| std::cmp::Reverse(e.1.ts));
        entries.truncate(36);
        let title = match whose.and_then(|c| self.store.community(c)) {
            Some(c) => format!("under {}: what its keepers did", c.name),
            None => "under the tree: what the keepers did".to_string(),
        };
        let st = Style::new(Font::Light, 15.0 * ts, ui::with_alpha(pal.soft, k));
        self.ui.label(&title, 40.0, ground + 18.0, st, TextFx::Appear { t: t - self.tend.roots.map_or(t, |r| r.1) - 0.2, stagger: 0.015, rise: 4.0 });
        if entries.is_empty() {
            let st2 = Style::new(Font::Italic, 13.0 * ts, ui::with_alpha(pal.dim, k));
            self.ui.label("nothing yet: the soil is quiet", 40.0, ground + 44.0, st2, TextFx::None);
        }
        let born = self.tend.roots.map_or(t, |r| r.1);
        let (mx, my) = self.ui.mouse();
        let n = entries.len().max(1);
        let deep = (h - ground - 14.0).max(30.0);
        // each root its own way down and out, the newest the longest, with a fork or
        // two off it
        let mut paths: Vec<Vec<(f32, f32)>> = Vec::with_capacity(entries.len());
        let mut forks: Vec<Vec<(f32, f32)>> = Vec::new();
        for (i, (_, e)) in entries.iter().enumerate() {
            let seed = e.ts as u64 ^ (e.actor << 20) ^ (e.target << 40) ^ i as u64;
            let side = if i % 2 == 0 { 1.0 } else { -1.0 };
            let mut ang = PI * 0.5 - side * (0.35 + 1.0 * anim::hash01(seed));
            let len = (w * 0.18 + w * 0.32 * (1.0 - i as f32 / n as f32)) * (0.7 + 0.3 * anim::hash01(seed ^ 9));
            let grow = if still { 1.0 } else { anim::ease_out_cubic(((t - born - i as f32 * 0.03) / 0.7).clamp(0.0, 1.0)) };
            let mut p = foot;
            let mut path = vec![p];
            let steps = (len * grow / 3.0) as usize;
            for s in 0..steps {
                ang += super::moss::simplex1(s as f32 * 0.05, seed) * 0.08;
                // roots bend out sideways as they go deeper
                let depth = (p.1 - foot.1) / deep;
                ang += (if side > 0.0 { -1.0 } else { 1.0 }) * 0.012 * depth;
                p = (p.0 + ang.cos() * 3.0, (p.1 + ang.sin() * 3.0).min(h - 4.0).max(ground + 4.0));
                path.push(p);
                // a fork now and then, shorter, bending the other way
                if s > 20 && s % 41 == (seed % 13) as usize + 7 {
                    let mut fa = ang + side * (0.5 + 0.4 * anim::hash01(seed ^ s as u64));
                    let mut fp = p;
                    let mut fork = vec![fp];
                    for fs in 0..(18 + (seed % 17) as usize) {
                        fa += super::moss::simplex1(fs as f32 * 0.09, seed ^ 0xf0) * 0.12;
                        fp = (fp.0 + fa.cos() * 3.0, (fp.1 + fa.sin() * 3.0).min(h - 4.0).max(ground + 4.0));
                        fork.push(fp);
                    }
                    forks.push(fork);
                }
            }
            paths.push(path);
        }
        // the pointer on a root
        let mut best: Option<(usize, f32, (f32, f32))> = None;
        for (i, path) in paths.iter().enumerate() {
            for q in path.iter().step_by(2) {
                let d = (mx - q.0).hypot(my - q.1);
                if d < 8.0 && best.map_or(true, |b| d < b.1) {
                    best = Some((i, d, *q));
                }
            }
        }
        match (best, self.tend.root_hover) {
            (Some(b), Some(h)) if h.0 == b.0 => {}
            (Some(b), _) => self.tend.root_hover = Some((b.0, t)),
            (None, _) => self.tend.root_hover = None,
        }
        // the grain of the soil, trembling round the pointer on a root
        let shake = best.map(|b| b.2);
        for i in 0..300u64 {
            let (mut gx, mut gy) = (anim::hash01(i * 7 + 1) * w, ground + 8.0 + anim::hash01(i * 13 + 5) * (h - ground - 8.0).max(1.0));
            let mut a = 0.35 * anim::hash01(i * 3);
            if let Some((sx, sy)) = shake {
                let d = (gx - sx).hypot(gy - sy);
                if d < 80.0 {
                    let f = (1.0 - d / 80.0).powi(2);
                    gx += (t * 47.0 + i as f32 * 1.3).sin() * 1.6 * f;
                    gy += (t * 41.0 + i as f32 * 0.7).cos() * 1.2 * f;
                    a += 0.3 * f;
                }
            }
            self.ui.circle(gx, gy, 0.5, ui::with_alpha(pal.dim, a * k));
        }
        if let Some((sx, sy)) = shake {
            // and the soil right round it, stirred up
            for i in 0..46u64 {
                let a = anim::hash01(i ^ 0x50a1) * TAU;
                let r = 6.0 + 40.0 * anim::hash01(i.wrapping_mul(31) ^ 0x50a1).sqrt();
                let f = 1.0 - r / 46.0;
                let (gx, gy) = (sx + a.cos() * r + (t * 53.0 + i as f32).sin() * 1.4 * f, sy + a.sin() * r * 0.75 + (t * 47.0 + i as f32 * 2.1).cos() * 1.1 * f);
                if gy > ground + 6.0 {
                    self.ui.circle(gx, gy, 0.5, ui::with_alpha(pal.soft, 0.45 * f * k));
                }
            }
            self.ui.wants_frame = true;
        }
        // the web: fine threads between roots that pass near each other, a small knot
        // where each meets a root, like nerves
        let mut threads = 0;
        for i in 0..paths.len() {
            if threads > 140 {
                break;
            }
            for a_i in (16..paths[i].len()).step_by(17) {
                let a = paths[i][a_i];
                let mut near: Option<(usize, usize, f32)> = None;
                for j in (i + 1)..paths.len() {
                    for (b_i, b) in paths[j].iter().enumerate().skip(10).step_by(5) {
                        let d = (a.0 - b.0).hypot(a.1 - b.1);
                        if d > 6.0 && d < 46.0 && near.map_or(true, |x| d < x.2) {
                            near = Some((j, b_i, d));
                        }
                    }
                }
                let Some((j, b_i, d)) = near else { continue };
                let b = paths[j][b_i];
                threads += 1;
                let fresh = 1.0 - (i.min(j) as f32 / n as f32);
                let nn = (d / 2.5) as usize + 2;
                let sag = (anim::hash01((i * 977 + a_i) as u64) - 0.5) * d * 0.35;
                let (px, py) = (-(b.1 - a.1) / d, (b.0 - a.0) / d);
                for m in 0..=nn {
                    let u = m as f32 / nn as f32;
                    let bow = (u * PI).sin() * sag;
                    self.ui.circle(a.0 + (b.0 - a.0) * u + px * bow, a.1 + (b.1 - a.1) * u + py * bow, 0.4, ui::with_alpha(pal.dim, (0.22 + 0.18 * fresh) * k));
                }
                for q in [a, b] {
                    self.ui.circle(q.0, q.1, 0.85, ui::with_alpha(pal.soft, (0.45 + 0.3 * fresh) * k));
                }
            }
        }
        for fork in &forks {
            for (j, q) in fork.iter().enumerate() {
                let u = j as f32 / fork.len().max(1) as f32;
                self.ui.circle(q.0, q.1, 0.55 * (1.0 - u) + 0.3, ui::with_alpha(pal.dim, 0.45 * (1.0 - 0.6 * u) * k));
            }
        }
        // the roots themselves, root hairs along them, and their knots at the ends
        for (i, path) in paths.iter().enumerate() {
            let on = best.map_or(false, |b| b.0 == i);
            let fresh = 1.0 - i as f32 / n as f32;
            for (j, q) in path.iter().enumerate() {
                let u = j as f32 / path.len().max(1) as f32;
                let thick = (1.0 - u) * 0.6 + 0.45;
                let a = k * (0.38 + 0.5 * fresh + if on { 0.4 } else { 0.0 }) * (1.0 - 0.45 * u);
                self.ui.circle(q.0, q.1, thick + if on { 0.25 } else { 0.0 }, ui::with_alpha(if on { pal.ink } else { ui::mix(pal.dim, pal.soft, fresh) }, a));
                if j % 9 == 4 && j + 1 < path.len() {
                    let hs = anim::hash01((i * 131 + j) as u64);
                    let ha = (path[j + 1].1 - q.1).atan2(path[j + 1].0 - q.0) + if hs < 0.5 { 1.2 } else { -1.2 } + (hs - 0.5);
                    for r in 1..4 {
                        let rr = r as f32 * 1.6;
                        self.ui.circle(q.0 + ha.cos() * rr, q.1 + ha.sin() * rr, 0.35, ui::with_alpha(pal.dim, a * (1.0 - r as f32 / 4.0)));
                    }
                }
            }
            // a faint impulse running out along it now and then
            if !still && path.len() > 20 && anim::hash01(i as u64 ^ 0x1e9) < 0.4 {
                let ph = (t * 0.22 + anim::hash01(i as u64 ^ 0x77)).fract();
                let at = (ph * path.len() as f32) as usize;
                for b in 0..5 {
                    if let Some(q) = path.get(at.saturating_sub(b * 2)) {
                        self.ui.circle(q.0, q.1, 0.8, ui::with_alpha(pal.ink, 0.5 * k * (1.0 - b as f32 / 5.0) * (ph * PI).sin()));
                    }
                }
            }
            if let Some(&end) = path.last() {
                let r = 2.0 + if on { 0.8 + 0.4 * (t * 6.0).sin() } else { 0.0 };
                for m in 0..8 {
                    let a = m as f32 / 8.0 * TAU + i as f32;
                    self.ui.circle(end.0 + a.cos() * r, end.1 + a.sin() * r, 0.45, ui::with_alpha(if on { pal.ink } else { pal.soft }, k * (0.4 + 0.4 * fresh)));
                }
                self.ui.circle(end.0, end.1, 0.8, ui::with_alpha(pal.ink, k * (0.5 + 0.4 * fresh)));
            }
        }
        // a pulse that came down the trunk runs on into its root and flashes at the end
        for (key, pborn) in into_roots {
            let Some(i) = entries.iter().position(|e| (e.1.ts, e.1.actor, e.1.target) == key) else {
                self.tend.pulses.retain(|p| p.0 != key);
                continue;
            };
            let path = &paths[i];
            if path.len() < 2 {
                continue;
            }
            let along = (t - pborn - trunk_t) * DOWN / 3.0;
            if along < path.len() as f32 {
                let at = along as usize;
                for b in 0..6 {
                    if let Some(q) = path.get(at.saturating_sub(b * 2)) {
                        self.ui.circle(q.0, q.1, if b == 0 { 1.5 } else { 0.9 }, ui::with_alpha(pal.ink, if b == 0 { 1.0 } else { 0.5 / b as f32 } * k));
                    }
                }
                if let Some(q) = path.get(at) {
                    self.ui.glow(q.0, q.1, 10.0, ui::with_alpha(pal.ink, 0.3 * k));
                }
            } else {
                let u = (along - path.len() as f32) * 3.0 / DOWN / 0.6;
                if u < 1.0 {
                    let end = path[path.len() - 1];
                    for j in 0..14 {
                        let a = j as f32 / 14.0 * TAU;
                        let rr = 2.0 + 16.0 * anim::ease_out_cubic(u);
                        self.ui.circle(end.0 + a.cos() * rr, end.1 + a.sin() * rr, 0.6, ui::with_alpha(pal.ink, (1.0 - u) * k));
                    }
                    self.ui.glow(end.0, end.1, 14.0, ui::with_alpha(pal.ink, 0.5 * (1.0 - u) * k));
                } else {
                    self.tend.pulses.retain(|p| p.0 != key);
                }
            }
            self.ui.wants_frame = true;
        }
        // the pointer on a root: the roots grow out into the words of what happened
        if let Some((i, _, q)) = best {
            let since = self.tend.root_hover.map_or(t, |r| r.1);
            let (cid, e) = &entries[i];
            let place = self.store.community(*cid).map(|c| c.name.clone()).unwrap_or_default();
            let target = if e.target == 0 || e.what.contains(&self.store.user(e.target).name) { String::new() } else { format!(" {}", self.actor_name(e.target)) };
            let when = crate::timefmt::stamp(e.ts);
            let who = if e.actor == 0 && e.what.starts_with("the ") { String::new() } else { format!("{} ", self.actor_name(e.actor)) };
            let line = if whose.is_some() { format!("{who}{}{target}, {when}", e.what) } else { format!("{who}{}{target} in {place}, {when}", e.what) };
            let st = Style::new(Font::Regular, 14.0 * ts, pal.ink);
            let tw = self.ui.measure(&line, st);
            let lx = (q.0 + 14.0).min(w - tw - 16.0).max(16.0);
            let ly = q.1 - 30.0 * ts;
            let dots = self.ui.text_dots(&line, lx, ly, st, 1.25);
            let age = if still { 9.0 } else { t - since };
            let far = dots.iter().map(|d| (d.0 - q.0).hypot(d.1 - q.1)).fold(1.0f32, f32::max);
            // rootlets from the root up to the words
            let base_y = ly + 12.0 * ts;
            for (f, fx) in [lx + 4.0, lx + tw * 0.5, lx + tw - 4.0].into_iter().enumerate() {
                let grow = anim::ease_out_cubic(((age - f as f32 * 0.05) / 0.3).clamp(0.0, 1.0));
                let nn = 22;
                for m in 0..nn {
                    let u = m as f32 / nn as f32;
                    if u > grow {
                        break;
                    }
                    let wob = (u * 9.0 + f as f32 * 2.0).sin() * 2.0 * (u * PI).sin();
                    self.ui.circle(q.0 + (fx - q.0) * u + wob, q.1 + (base_y - q.1) * u, 0.4, ui::with_alpha(pal.soft, 0.4 * k));
                }
            }
            for (j, d) in dots.iter().enumerate() {
                let near = (d.0 - q.0).hypot(d.1 - q.1) / far;
                let start = 0.08 + near * 0.3 + anim::hash01(j as u64 ^ 0x7007) * 0.06;
                let u = ((age - start) / 0.22).clamp(0.0, 1.0);
                if u <= 0.0 {
                    continue;
                }
                let e2 = anim::ease_out_cubic(u);
                // they creep out along a slight curve, the way a root feels its way
                let bow = (u * PI).sin() * 6.0 * (anim::hash01(j as u64) - 0.5);
                let (x, y) = (q.0 + (d.0 - q.0) * e2 + bow, q.1 + (d.1 - q.1) * e2);
                let wob = if still { 0.0 } else { (t * 3.0 + j as f32).sin() * 0.15 };
                self.ui.circle(x + wob, y, 0.5 + 0.12 * d.2, ui::with_alpha(pal.ink, (0.35 + 0.65 * d.2) * k * (0.4 + 0.6 * u)));
            }
            if age < 1.0 {
                self.ui.wants_frame = true;
            }
        }
        // a click in the soil away from the roots, or escape, closes it
        let sres = self.ui.interact(ui::id("roots-soil"), soil, CursorIcon::Arrow);
        if self.tend.roots.is_some() && ((sres.clicked && best.is_none()) || self.ui.input.take_key(Key::Escape)) {
            self.tend.roots = None;
            self.tend.roots_k.set(0.0);
            self.aim_camera();
        }
        if !still {
            self.ui.wants_frame = true;
        }
    }
}

/// Whether the segment a-b crosses the rect.
fn seg_hits_rect(a: (f32, f32), b: (f32, f32), r: Rect) -> bool {
    if r.contains(a.0, a.1) || r.contains(b.0, b.1) {
        return true;
    }
    let edges = [((r.x, r.y), (r.right(), r.y)), ((r.right(), r.y), (r.right(), r.bottom())), ((r.right(), r.bottom()), (r.x, r.bottom())), ((r.x, r.bottom()), (r.x, r.y))];
    edges.iter().any(|&(c, d)| seg_cross(a, b, c, d))
}

fn seg_cross(p1: (f32, f32), p2: (f32, f32), p3: (f32, f32), p4: (f32, f32)) -> bool {
    let d = |a: (f32, f32), b: (f32, f32), c: (f32, f32)| (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0);
    let (d1, d2, d3, d4) = (d(p3, p4, p1), d(p3, p4, p2), d(p1, p2, p3), d(p1, p2, p4));
    ((d1 > 0.0) != (d2 > 0.0)) && ((d3 > 0.0) != (d4 > 0.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_swipe_cuts_what_it_crosses() {
        let r = Rect::new(10.0, 10.0, 100.0, 20.0);
        assert!(seg_hits_rect((0.0, 0.0), (120.0, 40.0), r));
        assert!(seg_hits_rect((50.0, 0.0), (50.0, 100.0), r));
        assert!(!seg_hits_rect((0.0, 50.0), (200.0, 60.0), r));
        assert!(seg_hits_rect((20.0, 15.0), (21.0, 16.0), r));
    }
}
