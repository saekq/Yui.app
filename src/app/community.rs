//! Community life beyond the conversation: how settled someone is in a place (roles
//! and taking part shape their figure), quiet moderation (a grey mist that muffles,
//! and a calm removal: the figure melts into the grass), the place's spirits (a wisp
//! that keeps watch, a firefly that keeps the beat), and its rules as a constellation
//! agreed to by holding still among them.

use super::{App, Branch, LabelTarget, View};
use crate::anim;
use crate::font::Font;
use crate::model::*;
use crate::platform::{CursorIcon, Key};
use crate::text::{self, Style};
use crate::ui::{self, Rect, TextFx};

const TAU: f32 = std::f32::consts::TAU;

/// A place's rules on screen: a constellation in the void before its tree opens.
pub struct Rules {
    pub cid: Id,
    pub born: f32,
    /// How far your figure has resonated with them (0..1, all agreed at 1).
    pub hold: f32,
    /// Agreed (they lift away and the branch opens), or turned back from.
    pub done: Option<f32>,
    pub leaving: Option<f32>,
}

impl Rules {
    pub fn new(cid: Id, time: f32) -> Rules {
        Rules { cid, born: time, hold: 0.0, done: None, leaving: None }
    }
}

/// Names of roles that keep a place (their figures are the most defined).
const KEEPERS: [&str; 7] = ["moderators", "maintainers", "gardeners", "hosts", "officers", "admins", "mods"];

impl App {
    /// What you seem to be doing right now: (1, song) listening, (2, title) playing.
    pub(super) fn my_activity(&self) -> Option<(u8, String)> {
        if !self.store.settings.show_activity {
            return None;
        }
        self.activity_now.clone()
    }

    /// The community a channel belongs to.
    pub(super) fn community_of(&self, ch: Id) -> Option<Id> {
        self.store.channel(ch).and_then(|c| c.community)
    }

    /// How settled someone is in the place a channel belongs to (0..1): a keeper is
    /// solid, a newcomer sparse; everyone fills in as they take part.
    pub(super) fn standing_of(&self, user: Id, ch: Id) -> f32 {
        let Some(cid) = self.community_of(ch) else { return 0.8 };
        let Some(com) = self.store.community(cid) else { return 0.8 };
        if com.roles.iter().any(|r| KEEPERS.contains(&r.name.to_lowercase().as_str()) && r.members.contains(&user)) {
            return 1.0;
        }
        let said: usize = self.store.community_channels(cid).iter().filter_map(|c| self.store.channel(*c)).map(|c| c.messages.iter().filter(|m| m.author == user).count()).sum();
        0.4 + 0.45 * (said as f32 / 12.0).min(1.0)
    }

    /// Whether someone keeps this place (moderation is theirs to use). The test
    /// account keeps every place.
    pub(super) fn keeps(&self, user: Id, cid: Id) -> bool {
        if self.admin && user == self.store.me {
            return true;
        }
        self.store.community(cid).map(|c| c.roles.iter().any(|r| KEEPERS.contains(&r.name.to_lowercase().as_str()) && r.members.contains(&user)) || c.members.first() == Some(&user)).unwrap_or(false)
    }

    /// Quiet someone in a place for a while: a grey mist settles around their figure
    /// and their voice is muffled (again: let them speak).
    pub(super) fn quiet(&mut self, cid: Id, user: Id) {
        let me = self.store.me;
        let name = self.store.user(user).name.clone();
        if self.quieted.remove(&(cid, user)).is_none() {
            self.quieted.insert((cid, user), self.time);
            self.toast_note(&format!("{name} is quiet here for a while"));
            self.audit(cid, me, user, "quieted");
        } else {
            self.audit(cid, me, user, &format!("let {name} speak again"));
        }
    }

    /// Remove someone from a place, calmly: their figure melts into the grass, their
    /// lantern falls, and they're gone from the members.
    pub(super) fn remove_member(&mut self, cid: Id, user: Id) {
        if user == self.store.me {
            return;
        }
        self.removed.insert((cid, user), self.time);
        self.quieted.remove(&(cid, user));
        let me = self.store.me;
        self.audit(cid, me, user, "removed");
        if let Some(c) = self.store.community_mut(cid) {
            c.members.retain(|m| *m != user);
            for r in c.roles.iter_mut() {
                r.members.retain(|m| *m != user);
            }
        }
        // out of the place's voice groves too (their lantern melts into the grass)
        let rooms = self.store.community_channels(cid);
        for (ch, people) in self.sim.voice.iter_mut() {
            if rooms.contains(ch) {
                people.retain(|p| *p != user);
            }
        }
        self.store.touch();
        let name = self.store.user(user).name.clone();
        self.toast_note(&format!("{name} has left {}", self.store.community(cid).map(|c| c.name.clone()).unwrap_or_default()));
    }

    /// The mist around someone quieted in a place, and how far a removed one has melted.
    pub(super) fn moderation_look(&self, user: Id, ch: Id) -> (f32, f32) {
        let Some(cid) = self.community_of(ch) else { return (0.0, 0.0) };
        let mist = self.quieted.get(&(cid, user)).map(|&at| anim::smoothstep(0.0, 0.8, self.time - at)).unwrap_or(0.0);
        let melt = self.removed.get(&(cid, user)).map(|&at| ((self.time - at) / 1.6).clamp(0.0, 1.0)).unwrap_or(0.0);
        (mist, melt)
    }

    /// A watch wisp, for a place with a moderation helper: a tiny cluster of light by
    /// the name of its busiest conversation, bobbing in a slow figure of eight with a
    /// short tail. Now and then it catches something that shouldn't be there: it
    /// flares, a ring goes out, and a few dark grains drop away. It leans toward the
    /// pointer; clicked, it loops once round it and settles back.
    pub(super) fn spirits(&mut self) {
        let View::Branch(Branch::Community(cid)) = self.view else { return };
        let Some(com) = self.store.community(cid) else { return };
        if com.spirits & SPIRIT_WISP == 0 || !com.agreed || self.rules.is_some() {
            return;
        }
        let target = self.store.community_channels(cid).into_iter().filter_map(|c| self.store.channel(c)).filter(|c| c.kind != ChannelKind::Voice).max_by_key(|c| c.messages.len()).map(|c| c.id);
        let Some(ch) = target else { return };
        let Some(&(_, tx, ty, tw, side)) = self.label_spots.iter().find(|s| s.0 == LabelTarget::Channel(ch)) else { return };
        let pal = self.ui.pal;
        let t = self.time;
        let still = self.still_world();
        let a_all = self.tree_alpha();
        if a_all <= 0.02 {
            return;
        }
        let home = if side > 0.0 { (tx + tw + 34.0, ty - 3.0) } else { (tx - 34.0, ty - 3.0) };
        let path = |tt: f32| -> (f32, f32) {
            if still {
                home
            } else {
                (home.0 + (tt * 0.9).sin() * 9.0, home.1 + (tt * 1.8).sin() * 4.0)
            }
        };
        let (mut x, mut y) = path(t);
        let (mx, my) = self.ui.mouse();
        let lean = (1.0 - (mx - x).hypot(my - y) / 70.0).clamp(0.0, 1.0);
        x += (mx - x) * 0.2 * lean;
        y += (my - y) * 0.2 * lean;
        if let Some((lt, (lx, ly))) = self.wisp_loop {
            let u = (t - lt) / 0.9;
            if u < 1.0 && !still {
                // once round the pointer, then home
                let ang = u * TAU - std::f32::consts::FRAC_PI_2;
                let k = (u * std::f32::consts::PI).sin();
                x += (lx + ang.cos() * 18.0 - x) * k;
                y += (ly + ang.sin() * 18.0 - y) * k;
            } else {
                self.wisp_loop = None;
            }
        }
        let resp = self.ui.interact(ui::id("watch-wisp"), Rect::new(x - 11.0, y - 11.0, 22.0, 22.0), CursorIcon::Hand);
        if resp.clicked {
            self.wisp_loop = Some((t, (mx, my)));
        }
        // now and then: something caught
        let period = 22.0 + 16.0 * anim::hash01(cid ^ 0x3157);
        let shifted = t + anim::hash01(cid ^ 0x51) * period;
        let cycle = (shifted / period) as u64;
        let phase = shifted % period;
        let flare = if still || phase > 0.7 { 0.0 } else { 1.0 - phase / 0.7 };
        if flare > 0.0 && cycle != self.wisp_cycle {
            self.wisp_cycle = cycle;
            for j in 0..7 {
                let h = anim::hash01(j as u64 ^ cycle);
                self.fx.push(super::Fx { x: x + (h - 0.5) * 6.0, y, vx: (h - 0.5) * 20.0, vy: 10.0, life: -h * 0.1, max: 0.9, size: 0.6, bright: 0.35, kind: super::FxKind::Fall(y + 46.0) });
            }
        }
        // its tail, where it was a moment ago
        for k in 1..6 {
            let (px, py) = path(t - k as f32 * 0.08);
            self.ui.circle(px + (x - home.0) * 0.0, py, 0.6, ui::with_alpha(pal.ink, a_all * 0.28 * (1.0 - k as f32 / 6.0)));
        }
        let lit = 0.6 + 0.4 * flare.max(resp.hover_t);
        self.ui.glow(x, y, 9.0 + 12.0 * flare, ui::with_alpha(pal.ink, a_all * (0.1 + 0.3 * flare)));
        for j in 0..14 {
            let ang = j as f32 * 2.399 + if still { 0.0 } else { t * 2.0 };
            let r = (j as f32 / 14.0).sqrt() * (3.0 + 2.5 * flare);
            self.ui.circle(x + ang.cos() * r, y + ang.sin() * r * 0.8, 0.6, ui::with_alpha(pal.ink, a_all * lit * (0.45 + 0.55 * (1.0 - r / 5.5).max(0.0))));
        }
        if flare > 0.0 {
            self.ui.ring(x, y, 4.0 + 28.0 * (1.0 - flare), 0.8, ui::with_alpha(pal.ink, a_all * 0.5 * flare));
        }
        if !still {
            self.ui.wants_frame = true;
        }
    }

    /// A place's rules before its tree opens: the void, and the rules as a
    /// constellation of stippled glyphs, each with its words in faint grain. At its
    /// middle a small heart of light breathes; holding it makes your figure's dots
    /// stream out and resonate with the glyphs, lighting them one by one. When all are
    /// lit they lift away, the path opens and the branches sway in welcome. Letting go
    /// early lets the resonance fade; a click in the dark (or escape) turns back.
    pub(super) fn rules_ui(&mut self) {
        let Some(mut r) = self.rules.take() else { return };
        let Some(com) = self.store.community(r.cid).cloned() else { return };
        if !matches!(self.view, View::Branch(Branch::Community(c)) if c == r.cid) && r.done.is_none() && r.leaving.is_none() {
            return;
        }
        let pal = self.ui.pal;
        let ts = self.ts();
        let t = self.time;
        let dt = self.ui.dt;
        let still = self.motion() <= 0.0 || self.store.settings.reduced_motion;
        let (w, h) = self.logical();
        let age = t - r.born;
        let out = match (r.done, r.leaving) {
            (Some(d), _) => ((t - d - 0.35) / 0.6).clamp(0.0, 1.0),
            (None, Some(l)) => ((t - l) / 0.3).clamp(0.0, 1.0),
            _ => 0.0,
        };
        if out >= 1.0 || (still && (r.done.is_some() || r.leaving.is_some())) {
            if r.leaving.is_some() {
                self.go(View::Home);
            }
            return;
        }
        let fade = (if still { 1.0 } else { anim::smoothstep(0.0, 0.4, age) }) * (1.0 - out);
        let (cx, cy) = (w * 0.47, h * 0.45);
        // the void before the tree
        self.ui.rect(full_rect(w, h), ui::with_alpha(pal.bg, 0.7 * fade), 0.0);
        for (rad, a) in [(w.max(h) * 0.9, 0.93), (w.max(h) * 0.5, 0.85), (h * 0.35, 0.6)] {
            self.ui.glow(cx, cy, rad, ui::with_alpha(pal.bg, a * fade));
        }
        let open = r.done.is_none() && r.leaving.is_none();
        let full = Rect::new(0.0, 0.0, w, h);
        let dark = if open { self.ui.interact(ui::id("rules-void"), full, CursorIcon::Arrow) } else { ui::Resp::default() };
        // the place's name, above
        let name_st = Style::new(Font::Light, 26.0 * ts, ui::with_alpha(pal.ink, fade));
        let nw = self.ui.measure(&com.name, name_st);
        self.ui.label(&com.name, cx - nw * 0.5, cy - h * 0.3, name_st, TextFx::Appear { t: age - 0.1, stagger: 0.03, rise: 6.0 });
        // the glyphs on a loose ring, joined by faint lines
        let n = com.rules.len().max(1);
        let spot = |i: usize| -> (f32, f32) {
            let a = -std::f32::consts::FRAC_PI_2 + (i as f32 + 0.5) / n as f32 * TAU;
            let j = anim::hash01(r.cid ^ i as u64 * 977);
            (cx + a.cos() * w.min(1100.0) * (0.25 + 0.04 * j), cy + a.sin() * h * (0.2 + 0.03 * j))
        };
        let lit_of = |i: usize, hold: f32| anim::smoothstep(i as f32 / n as f32 * 0.9, (i as f32 + 1.0) / n as f32 * 0.9, hold);
        for i in 0..n {
            let (x0, y0) = spot(i);
            let (x1, y1) = spot((i + 1) % n);
            let d = (x1 - x0).hypot(y1 - y0);
            let steps = (d / 7.0) as usize;
            let lk = lit_of(i, r.hold).min(lit_of((i + 1) % n, r.hold));
            for k in 1..steps {
                let u = k as f32 / steps as f32;
                self.ui.circle(x0 + (x1 - x0) * u, y0 + (y1 - y0) * u, 0.5, ui::with_alpha(pal.ink, fade * (0.1 + 0.35 * lk)));
            }
        }
        let rise = |i: usize| if r.done.is_some() && !still { -60.0 * out * out - 8.0 * i as f32 * out } else { 0.0 };
        for (i, rule) in com.rules.iter().enumerate() {
            let (x, y0) = spot(i);
            let y = y0 + rise(i);
            let lit = lit_of(i, r.hold);
            let appear = if still { 1.0 } else { anim::smoothstep(0.15 + i as f32 * 0.12, 0.6 + i as f32 * 0.12, age) };
            let a = fade * appear;
            // the glyph: a small star of dots, its own shape for its words
            let seed = anim::hash_str(rule);
            let pts = 9 + (seed % 5) as usize;
            for k in 0..pts {
                let h1 = anim::hash01(seed ^ k as u64 * 31);
                let h2 = anim::hash01(seed ^ k as u64 * 57 + 3);
                let ang = h1 * TAU;
                let rr = 2.0 + h2 * 8.0;
                let tw_ = if still { 1.0 } else { 0.7 + 0.3 * (t * 2.3 + k as f32 * 1.7).sin() };
                let shake = if lit > 0.0 && lit < 1.0 && !still { (t * 40.0 + k as f32).sin() * 0.8 } else { 0.0 };
                self.ui.circle(x + ang.cos() * rr + shake, y + ang.sin() * rr * 0.8, 0.6 + 0.5 * lit, ui::with_alpha(pal.ink, a * tw_ * (0.35 + 0.65 * lit)));
            }
            self.ui.glow(x, y, 12.0 + 10.0 * lit, ui::with_alpha(pal.ink, a * (0.05 + 0.22 * lit)));
            // its words, in faint grain under it
            let st = Style::new(Font::Regular, 13.0 * ts, ui::with_alpha(ui::mix(pal.soft, pal.ink, lit), a));
            let l = text::layout_plain(&mut self.ui.fonts, rule, st, 240.0 * ts, 18.0 * ts);
            self.ui.text_stipple = 0.22 * (1.0 - lit);
            self.ui.text(&l, x - l.w * 0.5, y + 16.0, 1.0, TextFx::None);
            self.ui.text_stipple = 0.0;
        }
        // the heart of light in the middle: hold it
        let heart = Rect::new(cx - 22.0, cy - 22.0, 44.0, 44.0);
        let hr = if open { self.ui.interact(ui::id("rules-heart"), heart, CursorIcon::Hand) } else { ui::Resp::default() };
        let holding = open && (hr.down || (hr.pressed && self.ui.input.down[0]));
        if open {
            if holding {
                r.hold = (r.hold + dt / 2.2).min(1.0);
            } else {
                r.hold = (r.hold - dt / 0.8).max(0.0);
            }
        }
        let breath = if still { 1.0 } else { 1.0 + 0.12 * (t * 1.6).sin() };
        let hk = 0.4 + 0.6 * r.hold.max(hr.hover_t * 0.5);
        self.ui.glow(cx, cy, 18.0 * breath + 26.0 * r.hold, ui::with_alpha(pal.ink, fade * (0.1 + 0.25 * hk)));
        for k in 0..18 {
            let ang = k as f32 * 2.399 + if still { 0.0 } else { t * (0.6 + 2.0 * r.hold) };
            let rr = (k as f32 / 18.0).sqrt() * 6.0 * breath;
            self.ui.circle(cx + ang.cos() * rr, cy + ang.sin() * rr, 0.65, ui::with_alpha(pal.ink, fade * hk));
        }
        // holding: your figure's dots stream out and resonate with the glyphs
        if holding && !still {
            let (fx, fy) = self.figure_chest();
            let mut rng = anim::Rng::new((t * 1000.0) as u64 ^ 0x9e50);
            for _ in 0..3 {
                let i = rng.int(n);
                let (gx, gy) = spot(i);
                self.fx.push(super::Fx {
                    x: fx + rng.range(-6.0, 6.0),
                    y: fy + rng.range(-10.0, 10.0),
                    vx: rng.range(-40.0, 40.0),
                    vy: rng.range(-80.0, -20.0),
                    life: 0.0,
                    max: rng.range(0.6, 0.9),
                    size: 0.6,
                    bright: 0.8,
                    kind: super::FxKind::Seek(gx, gy),
                });
            }
            // and into the heart
            self.fx.push(super::Fx { x: fx, y: fy, vx: 0.0, vy: -60.0, life: 0.0, max: 0.7, size: 0.6, bright: 0.8, kind: super::FxKind::Seek(cx, cy) });
        }
        if r.hold >= 1.0 && r.done.is_none() {
            // agreed: the path opens and the branches sway in welcome
            r.done = Some(t);
            if let Some(c) = self.store.community_mut(r.cid) {
                c.agreed = true;
            }
            self.store.touch();
            self.wake[0] += 2600.0;
        }
        if open && (dark.clicked && !self.ui.hovering(heart) || self.ui.input.take_key(Key::Escape)) {
            r.leaving = Some(t);
        }
        self.ui.wants_frame = true;
        self.rules = Some(r);
    }
}

fn full_rect(w: f32, h: f32) -> Rect {
    Rect::new(0.0, 0.0, w, h)
}
