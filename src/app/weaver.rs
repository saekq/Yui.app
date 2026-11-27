//! The Weaver: automations without code, on a loom. A keeper opens it for their place
//! (/weave, or its key). Spools of what can happen hang on the left beam (someone
//! joins the place, someone joins voice, a message says certain words, someone
//! reacts), spools of what to do on the right (send a message, give a role, remove the
//! message, quiet them). Pull a thread off a spool on the left and carry it across:
//! it sags with its own weight and snaps taut when it reaches a spool on the right.
//! A thread missing what it needs (the words to listen for, the message to send, the
//! role to give) hangs dark, matte and fraying until it is filled in. Click a thread
//! to fill it in or unweave it.
//!
//! The symbiotes' seeds lie at the top of the loom: drag the fox's seed onto one of
//! the place's conversations below to plant it there, the jellyfish's onto a voice
//! room.

use super::App;
use crate::anim::{self, Spring};
use crate::font::Font;
use crate::model::{ChannelKind, Id, Weave};
use crate::platform::{CursorIcon, Host, Key};
use crate::text::Style;
use crate::textedit::TextEdit;
use crate::ui::{self, Rect, TextFx};

const PI: f32 = std::f32::consts::PI;

pub const TRIGGERS: [&str; 4] = ["someone joins the place", "someone joins voice", "a message says...", "someone reacts"];
pub const ACTIONS: [&str; 4] = ["send a message", "give a role", "remove the message", "quiet them"];

pub struct Loom {
    pub cid: Id,
    pub born: f32,
    pub closing: Option<f32>,
    /// A thread being pulled off a trigger spool.
    pulling: Option<u8>,
    /// Threads just connected: (which, when), for the snap.
    snaps: Vec<(usize, f32)>,
    /// The thread being filled in, its field (0 the words, 1 the text), the editor.
    sel: Option<usize>,
    field: u8,
    edit: TextEdit,
    /// A seed being carried: 0 the fox, 1 the jellyfish.
    seed: Option<u8>,
    sel_k: Spring,
}

/// Whether a weave has everything it needs.
pub fn complete(w: &Weave) -> bool {
    (w.trigger != 2 || !w.words.trim().is_empty()) && (w.action > 1 || !w.text.trim().is_empty())
}

impl App {
    pub(super) fn open_weaver(&mut self, cid: Id) {
        self.weaver =
            Some(Loom { cid, born: self.time, closing: None, pulling: None, snaps: Vec::new(), sel: None, field: 0, edit: TextEdit::default(), seed: None, sel_k: Spring::new(0.0, anim::BLOOM) });
    }

    /// The loom, over a darkened world.
    pub(super) fn weaver_ui(&mut self, host: &mut dyn Host) {
        let Some(mut lm) = self.weaver.take() else { return };
        let t = self.time;
        let pal = self.ui.pal;
        let ts = self.ts();
        let still = self.motion() <= 0.0 || self.store.settings.reduced_motion;
        let (w, h) = self.logical();
        let age = t - lm.born;
        let out = lm.closing.map_or(0.0, |c| ((t - c) / 0.25).clamp(0.0, 1.0));
        if out >= 1.0 || (still && lm.closing.is_some()) {
            return;
        }
        let k = (if still { 1.0 } else { anim::smoothstep(0.0, 0.3, age) }) * (1.0 - out);
        let all = Rect::new(0.0, 0.0, w, h);
        self.ui.rect(all, ui::with_alpha(pal.bg, 0.95 * k), 0.0);
        let back = self.ui.interact(ui::id("loom-back"), all, CursorIcon::Arrow);
        let (mx, my) = self.ui.mouse();
        let place = self.store.community(lm.cid).map(|c| c.name.clone()).unwrap_or_default();
        // the frame: two beams and the warp between them
        let (lx, rx) = (w * 0.5 - (w * 0.3).min(330.0), w * 0.5 + (w * 0.3).min(330.0));
        let (top, bottom) = (h * 0.22, h * 0.68);
        let title = format!("the weaver: {place}");
        let tst = Style::new(Font::Light, 24.0 * ts, ui::with_alpha(pal.ink, k));
        let tw = self.ui.measure(&title, tst);
        self.ui.label(&title, w * 0.5 - tw * 0.5, top - 96.0, tst, TextFx::Appear { t: age - 0.05, stagger: 0.02, rise: 6.0 });
        for x in [lx, rx] {
            let n = ((bottom - top) / 3.0) as usize;
            for j in 0..n {
                self.ui.circle(x, top + j as f32 * 3.0, 0.9, ui::with_alpha(pal.soft, 0.7 * k));
            }
        }
        for i in 1..12 {
            let x = lx + (rx - lx) * i as f32 / 12.0;
            let n = ((bottom - top) / 7.0) as usize;
            for j in 0..n {
                self.ui.circle(x, top + j as f32 * 7.0, 0.45, ui::with_alpha(pal.faint, 0.6 * k));
            }
        }
        let spool_y = |i: usize| top + 30.0 + (bottom - top - 60.0) * i as f32 / 3.0;
        // ---- the spools
        let mut over_trigger = None;
        let mut over_action = None;
        for side in 0..2 {
            for i in 0..4 {
                let (x, y) = (if side == 0 { lx } else { rx }, spool_y(i));
                let id = ui::id2(ui::id(if side == 0 { "loom-t" } else { "loom-a" }), i as u64);
                let resp = if lm.closing.is_none() { self.ui.interact(id, Rect::new(x - 16.0, y - 14.0, 32.0, 28.0), CursorIcon::Hand) } else { ui::Resp::default() };
                if resp.hovered {
                    if side == 0 {
                        over_trigger = Some(i);
                    } else {
                        over_action = Some(i);
                    }
                }
                if side == 0 && resp.pressed {
                    lm.pulling = Some(i as u8);
                }
                let lit = resp.hover_t.max(if lm.pulling == Some(i as u8) && side == 0 { 1.0 } else { 0.0 });
                // the spool: two discs, the thread wound between them
                for (dx, r) in [(-7.0f32, 6.5f32), (7.0, 6.5)] {
                    for j in 0..14 {
                        let a = j as f32 / 14.0 * std::f32::consts::TAU;
                        self.ui.circle(x + dx + a.cos() * 1.6, y + a.sin() * r, 0.6, ui::with_alpha(ui::mix(pal.soft, pal.ink, lit), k));
                    }
                }
                for j in 0..9 {
                    let yy = y - 4.0 + j as f32;
                    for q in 0..6 {
                        self.ui.circle(x - 5.0 + q as f32 * 2.0, yy, 0.5, ui::with_alpha(ui::mix(pal.dim, pal.ink, lit), k * 0.8));
                    }
                }
                self.ui.glow(x, y, 16.0, ui::with_alpha(pal.ink, (0.04 + 0.1 * lit) * k));
                let label = if side == 0 { TRIGGERS[i] } else { ACTIONS[i] };
                let st = Style::new(Font::Regular, 13.0 * ts, ui::with_alpha(ui::mix(pal.soft, pal.ink, lit), k));
                let lw = self.ui.measure(label, st);
                let lx2 = if side == 0 { x - 26.0 - lw } else { x + 26.0 };
                self.ui.label(label, lx2, y - 8.0 * ts, st, TextFx::Appear { t: age - 0.15 - i as f32 * 0.04, stagger: 0.012, rise: 3.0 });
            }
        }
        // ---- the threads woven
        let weaves = self.store.place(lm.cid).weaves;
        let mut clicked_thread = None;
        for (i, wv) in weaves.iter().enumerate() {
            let a = (lx + 9.0, spool_y(wv.trigger.min(3) as usize));
            let b = (rx - 9.0, spool_y(wv.action.min(3) as usize));
            let ok = complete(wv);
            let snap = lm.snaps.iter().find(|s| s.0 == i).map(|s| t - s.1);
            // taut (a little give) when whole; slack and fraying when not
            let mut sag = if ok { 10.0 } else { 46.0 };
            if let Some(st) = snap {
                if !still {
                    sag += 70.0 * (-st * 5.0).exp() * (st * 18.0).cos();
                }
            }
            let sel = lm.sel == Some(i);
            let n = (((b.0 - a.0).hypot(b.1 - a.1)) / 3.0) as usize + 2;
            let mut near = f32::MAX;
            for j in 0..=n {
                let u = j as f32 / n as f32;
                let shake = if !ok && !still { (t * 31.0 + u * 20.0).sin() * 1.2 } else { 0.0 };
                let (x, y) = (a.0 + (b.0 - a.0) * u, a.1 + (b.1 - a.1) * u + (u * PI).sin() * sag + shake);
                near = near.min((mx - x).hypot(my - y));
                let col = if ok { ui::mix(pal.soft, pal.ink, if sel { 1.0 } else { 0.6 }) } else { ui::mix(pal.bg, pal.dim, 0.75) };
                self.ui.circle(x, y, if sel { 1.0 } else { 0.75 }, ui::with_alpha(col, k));
                // frayed: loose fibres sticking out of it
                if !ok && j % 5 == 2 {
                    let h1 = anim::hash01(i as u64 * 131 + j as u64);
                    let ang = h1 * std::f32::consts::TAU;
                    for q in 1..4 {
                        let f = q as f32 * (2.0 + 2.0 * h1);
                        self.ui.circle(x + ang.cos() * f, y + ang.sin() * f, 0.45, ui::with_alpha(ui::mix(pal.bg, pal.dim, 0.6), k * 0.8));
                    }
                }
            }
            if near < 6.0 && self.ui.input.pressed[0] && lm.pulling.is_none() && lm.closing.is_none() {
                clicked_thread = Some(i);
            }
        }
        if let Some(i) = clicked_thread {
            lm.sel = Some(i);
            lm.field = if weaves[i].trigger == 2 && weaves[i].words.trim().is_empty() { 0 } else { 1 };
            let cur = if lm.field == 0 { weaves[i].words.clone() } else { weaves[i].text.clone() };
            lm.edit.set(&cur);
            self.ui.input.pressed[0] = false;
        }
        // ---- a thread being pulled across, sagging under its own weight
        if let Some(tr) = lm.pulling {
            let a = (lx + 9.0, spool_y(tr as usize));
            let d = (mx - a.0).hypot(my - a.1);
            let sag = (d * 0.25).min(70.0);
            let n = (d / 3.0) as usize + 2;
            for j in 0..=n {
                let u = j as f32 / n as f32;
                self.ui.circle(a.0 + (mx - a.0) * u, a.1 + (my - a.1) * u + (u * PI).sin() * sag, 0.8, ui::with_alpha(pal.ink, k));
            }
            if !self.ui.input.down[0] {
                lm.pulling = None;
                if let Some(ac) = over_action {
                    let p = self.store.place_mut(lm.cid);
                    if p.weaves.len() < 24 {
                        p.weaves.push(Weave { trigger: tr, words: String::new(), action: ac as u8, text: String::new(), channel: 0 });
                        let idx = p.weaves.len() - 1;
                        lm.snaps.push((idx, t));
                        lm.sel = Some(idx);
                        lm.field = if tr == 2 { 0 } else { 1 };
                        lm.edit.clear();
                        let me = self.store.me;
                        self.audit(lm.cid, me, 0, &format!("wove \"{}\" to \"{}\"", TRIGGERS[tr as usize], ACTIONS[ac]));
                    }
                    self.store.touch();
                }
            }
            self.ui.wants_frame = true;
        }
        lm.snaps.retain(|s| t - s.1 < 1.2);
        // ---- filling in the chosen thread
        let weaves = self.store.place(lm.cid).weaves;
        let sel = lm.sel.filter(|i| *i < weaves.len());
        lm.sel_k.set(if sel.is_some() { 1.0 } else { 0.0 });
        lm.sel_k.update(self.ui.dt);
        if let Some(i) = sel {
            let wv = weaves[i].clone();
            let ey = bottom + 46.0;
            let st = Style::new(Font::Regular, 13.5 * ts, ui::with_alpha(pal.soft, k));
            let ist = Style::new(Font::Regular, 14.5 * ts, ui::with_alpha(pal.ink, k));
            let ph = Style::new(Font::Italic, 14.5 * ts, ui::with_alpha(pal.faint, k));
            let x = lx;
            let mut fields: Vec<(u8, &str)> = Vec::new();
            if wv.trigger == 2 {
                fields.push((0, "the words to listen for"));
            }
            if wv.action == 0 {
                fields.push((1, "the message ({name} is who it was)"));
            } else if wv.action == 1 {
                fields.push((1, "the role to give"));
            }
            let head = format!("when {}, {}", TRIGGERS[wv.trigger.min(3) as usize].trim_end_matches("..."), ACTIONS[wv.action.min(3) as usize]);
            self.ui.label(&head, x, ey, st, TextFx::None);
            let mut fy = ey + 30.0 * ts;
            for (f, hint) in fields.iter() {
                let focused = lm.field == *f;
                let value = if focused {
                    lm.edit.text()
                } else if *f == 0 {
                    wv.words.clone()
                } else {
                    wv.text.clone()
                };
                let fr = Rect::new(x, fy - 4.0, rx - lx, 26.0 * ts);
                let fres = self.ui.interact(ui::id2(ui::id("loom-field"), *f as u64), fr, CursorIcon::Text);
                if fres.pressed {
                    lm.field = *f;
                    lm.edit.set(&value);
                }
                // a line of dust to write on
                let n = (fr.w / 3.0) as usize;
                for j in 0..n {
                    self.ui.circle(fr.x + j as f32 * 3.0, fr.bottom(), 0.55, ui::with_alpha(pal.soft, k * if focused { 0.8 } else { 0.35 }));
                }
                if value.is_empty() {
                    self.ui.label(hint, x, fy, ph, TextFx::None);
                } else {
                    self.ui.label(&value, x, fy, ist, TextFx::None);
                }
                if focused && lm.closing.is_none() {
                    let cx = x + self.ui.measure(&value, ist) + 1.0;
                    self.ui.line(cx, fy + 1.0, cx, fy + 17.0 * ts, 1.2, ui::with_alpha(pal.ink, k));
                }
                fy += 40.0 * ts;
            }
            // unweave it
            let ust = Style::new(Font::Regular, 12.5 * ts, ui::with_alpha(pal.dim, k));
            let uw = self.ui.measure("unweave", ust);
            let ur = Rect::new(rx - uw - 4.0, ey - 2.0, uw + 8.0, 20.0);
            let ures = self.ui.interact(ui::id("loom-unweave"), ur, CursorIcon::Hand);
            self.ui.label("unweave", ur.x + 4.0, ey, Style::new(Font::Regular, 12.5 * ts, ui::with_alpha(ui::mix(pal.dim, pal.ink, ures.hover_t), k)), TextFx::None);
            if ures.clicked {
                self.store.place_mut(lm.cid).weaves.remove(i);
                self.store.touch();
                lm.sel = None;
            } else if !fields.is_empty() && lm.closing.is_none() {
                // typing goes into the chosen field
                let mut keys = std::mem::take(&mut self.ui.input.keys);
                let mut txt = std::mem::take(&mut self.ui.input.text);
                let r = lm.edit.handle(&mut keys, &mut txt, host, t, false, None);
                if keys.iter().any(|k| k.0 == Key::Tab) {
                    keys.retain(|k| k.0 != Key::Tab);
                    if let Some(next) = fields.iter().map(|f| f.0).find(|f| *f != lm.field) {
                        lm.field = next;
                        let cur = if next == 0 { wv.words.clone() } else { wv.text.clone() };
                        lm.edit.set(&cur);
                    }
                }
                self.ui.input.keys = keys;
                self.ui.input.text = txt;
                if r.changed || r.submit {
                    let v: String = lm.edit.text().chars().take(200).collect();
                    let p = self.store.place_mut(lm.cid);
                    if let Some(wv) = p.weaves.get_mut(i) {
                        if lm.field == 0 {
                            wv.words = v.to_lowercase();
                        } else {
                            wv.text = v;
                        }
                    }
                    self.store.touch();
                }
                if r.submit {
                    lm.sel = None;
                }
                if r.escape {
                    lm.sel = None;
                }
            }
        }
        // ---- the seeds, and the place's conversations to plant them on
        let seeds = [("the fox", 0u8), ("the jellyfish", 1u8)];
        let sy = top - 46.0;
        let mut seed_spots = Vec::new();
        for (j, (name, which)) in seeds.iter().enumerate() {
            let sx = w * 0.5 + (j as f32 - 0.5) * 170.0;
            seed_spots.push((sx, sy));
            let id = ui::id2(ui::id("loom-seed"), *which as u64);
            let resp = if lm.closing.is_none() { self.ui.interact(id, Rect::new(sx - 50.0, sy - 12.0, 100.0, 24.0), CursorIcon::Hand) } else { ui::Resp::default() };
            if resp.pressed {
                lm.seed = Some(*which);
            }
            let carried = lm.seed == Some(*which);
            let (px, py) = if carried { (mx, my) } else { (sx - 40.0, sy) };
            for q in 0..16 {
                let a = q as f32 * 2.399 + if still { 0.0 } else { t * 0.8 };
                let r = (q as f32 / 16.0).sqrt();
                self.ui.circle(px + a.cos() * r * 4.0, py + a.sin() * r * 5.5, 0.65, ui::with_alpha(pal.ink, k * (0.6 + 0.4 * resp.hover_t)));
            }
            let st = Style::new(Font::Regular, 12.5 * ts, ui::with_alpha(ui::mix(pal.soft, pal.ink, resp.hover_t), k));
            self.ui.label(&format!("{name}'s seed"), sx - 30.0, sy - 8.0 * ts, st, TextFx::None);
        }
        let chans: Vec<(Id, String, bool)> =
            self.store.community_channels(lm.cid).into_iter().filter_map(|c| self.store.channel(c).map(|x| (c, x.name.clone(), x.kind == ChannelKind::Voice))).collect();
        let fox_on = self.store.place(lm.cid).fox;
        let jelly_on = self.store.place(lm.cid).jelly;
        let ty = h * 0.9;
        let tst = Style::new(Font::Regular, 12.5 * ts, ui::with_alpha(pal.soft, k));
        let total: f32 = chans.iter().map(|c| self.ui.measure(&c.1, tst) + 28.0).sum();
        let mut tx = w * 0.5 - total * 0.5;
        let mut drop_on: Option<(Id, bool)> = None;
        for (c, name, voice) in &chans {
            let cw = self.ui.measure(name, tst);
            let r = Rect::new(tx - 6.0, ty - 6.0, cw + 12.0, 24.0);
            let hit = r.contains(mx, my);
            let fits = match lm.seed {
                Some(0) => !voice,
                Some(1) => *voice,
                _ => false,
            };
            let lit: f32 = if fits && hit {
                1.0
            } else if fits {
                0.5
            } else {
                0.0
            };
            let planted = (fox_on == Some(*c)) || (*voice && jelly_on);
            self.ui.label(name, tx, ty, Style::new(Font::Regular, 12.5 * ts, ui::with_alpha(ui::mix(pal.soft, pal.ink, lit.max(if planted { 0.6 } else { 0.0 })), k)), TextFx::None);
            if planted {
                self.ui.circle(tx + cw * 0.5, ty + 20.0, 1.6, ui::with_alpha(pal.ink, k));
            }
            if hit && fits {
                drop_on = Some((*c, *voice));
            }
            tx += cw + 28.0;
        }
        if lm.seed.is_some() && !self.ui.input.down[0] {
            let which = lm.seed.take();
            if let (Some(which), Some((ch, _))) = (which, drop_on) {
                let me = self.store.me;
                if which == 0 {
                    self.store.place_mut(lm.cid).fox = Some(ch);
                    self.audit(lm.cid, me, 0, "planted the fox");
                    self.toast_note(&format!("the fox lives on {} now", self.store.channel_title(ch)));
                } else {
                    self.store.place_mut(lm.cid).jelly = true;
                    self.audit(lm.cid, me, 0, "planted the jellyfish");
                    self.toast_note("the jellyfish floats in the voice grove");
                }
                self.store.touch();
            }
        }
        let _ = (over_trigger, seed_spots);
        // leave: escape, or a click in the dark away from it all
        if lm.closing.is_none() && lm.sel.is_none() && (self.ui.input.take_key(Key::Escape) || (back.clicked && lm.pulling.is_none() && my > h * 0.95)) {
            lm.closing = Some(t);
        }
        if lm.closing.is_none() && lm.sel.is_some() && back.clicked && my < top - 60.0 {
            lm.sel = None;
        }
        self.ui.wants_frame = true;
        self.weaver = Some(lm);
    }

    /// A message arrived in a place: the threads that listen for words.
    pub(super) fn weave_on_message(&mut self, ch: Id, msg: Id) {
        let Some(cid) = self.community_of(ch) else { return };
        let weaves = self.store.place(cid).weaves;
        if weaves.is_empty() {
            return;
        }
        let Some(m) = self.store.message(ch, msg).cloned() else { return };
        if m.tag("woven").is_some() {
            return;
        }
        let text = m.text.to_lowercase();
        for wv in weaves.iter().filter(|w| w.trigger == 2 && complete(w)) {
            let hit = wv.words.split(',').map(|s| s.trim()).any(|wd| !wd.is_empty() && text.contains(wd));
            if hit {
                self.weave_act(cid, ch, m.author, Some(msg), wv);
            }
        }
    }

    /// Someone joined a voice room.
    pub(super) fn weave_on_voice(&mut self, ch: Id, who: Id) {
        let Some(cid) = self.community_of(ch) else { return };
        let weaves = self.store.place(cid).weaves;
        for wv in weaves.iter().filter(|w| w.trigger == 1 && complete(w)) {
            let to = self.store.community_channels(cid).into_iter().find(|c| self.store.channel(*c).map_or(false, |x| x.kind != ChannelKind::Voice)).unwrap_or(ch);
            self.weave_act(cid, to, who, None, wv);
        }
    }

    /// Someone reacted to a message.
    pub(super) fn weave_on_react(&mut self, ch: Id, msg: Id) {
        let Some(cid) = self.community_of(ch) else { return };
        let weaves = self.store.place(cid).weaves;
        if !weaves.iter().any(|w| w.trigger == 3) {
            return;
        }
        let who = self.store.message(ch, msg).and_then(|m| m.reactions.last().and_then(|r| r.users.last().copied()));
        let Some(who) = who else { return };
        for wv in weaves.iter().filter(|w| w.trigger == 3 && complete(w)) {
            self.weave_act(cid, ch, who, Some(msg), wv);
        }
    }

    fn weave_act(&mut self, cid: Id, ch: Id, who: Id, msg: Option<Id>, wv: &Weave) {
        let name = self.store.user(who).name.clone();
        match wv.action {
            0 => {
                let author = self.store.community(cid).and_then(|c| c.members.first().copied()).unwrap_or(self.store.me);
                let text = wv.text.replace("{name}", &name);
                let to = if wv.channel != 0 { wv.channel } else { ch };
                let id = self.store.post_ex(to, author, text.chars().take(500).collect(), None, None, None, Vec::new(), crate::model::now());
                if let Some(m) = self.store.channel_mut(to).and_then(|c| c.messages.iter_mut().find(|m| m.id == id)) {
                    m.extra = "woven".into();
                }
                let time = self.time;
                if let Some(st) = self.chats.get_mut(&to) {
                    st.arrived(id, time);
                }
            }
            1 => {
                let role = wv.text.trim().to_string();
                if let Some(c) = self.store.community_mut(cid) {
                    match c.roles.iter_mut().find(|r| r.name.eq_ignore_ascii_case(&role)) {
                        Some(r) => {
                            if !r.members.contains(&who) {
                                r.members.push(who);
                            }
                        }
                        None => c.roles.push(crate::model::Role { name: role.clone(), members: vec![who] }),
                    }
                }
                self.audit(cid, 0, who, &format!("the weaver gave {name} the role {role}"));
            }
            2 => {
                if let Some(m) = msg {
                    self.prune_message(ch, m);
                    self.audit(cid, 0, who, &format!("the weaver removed a message from {name}"));
                }
            }
            _ => {
                if !self.quieted.contains_key(&(cid, who)) {
                    self.quieted.insert((cid, who), self.time);
                    self.audit(cid, 0, who, &format!("the weaver quieted {name}"));
                }
            }
        }
        self.store.touch();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_thread_needs_what_it_asks_for() {
        let mut w = Weave { trigger: 2, words: String::new(), action: 0, text: "welcome {name}".into(), channel: 0 };
        assert!(!complete(&w));
        w.words = "hello".into();
        assert!(complete(&w));
        w.action = 2;
        w.text.clear();
        assert!(complete(&w));
        w.action = 1;
        assert!(!complete(&w));
    }
}
