//! A mention, as light. A thin ring of dots starts at the foot of the trunk, runs up
//! it, turns into the branch the conversation lives on and out to its tip, and there
//! blooms into a small turning star that hovers just above the leaves until the
//! mention is read. Click the star to go to it. The tree's own dots are left exactly
//! as they are: nothing on the branch turns white.
//!
//! An ordinary message does the same, quieter: a fainter ring, and a tiny star that
//! spins slowly and pulses at the tip until the conversation is read.

use super::{App, LabelTarget, Overlay, SubTarget};
use crate::anim::{self, Spring};
use crate::model::{ChannelKind, Id};
use crate::platform::CursorIcon;
use crate::ui::{self, Rect};
use crate::world::MAX_SUBS;
use std::collections::HashMap;

const TAU: f32 = std::f32::consts::TAU;
/// How fast the ring travels along the tree, in px a second on screen.
const SPEED: f32 = 430.0;
/// The bloom at the tip: the ring opening out while the star forms.
const BLOOM: f32 = 0.4;

pub struct Ring {
    pub ch: Id,
    pub born: f32,
    /// For you (a mention) or only a new message.
    pub mention: bool,
}

pub struct Star {
    pub born: f32,
    pub gone: Option<f32>,
    /// Came in on a ring (it blooms), or was already waiting (it simply appears).
    pub bloomed: bool,
    pub scale: Spring,
    /// A mention's star (bigger, brighter) or a new message's (tiny).
    pub mention: bool,
    /// A ring has just arrived at it again: a flash.
    pub flash: f32,
}

#[derive(Default)]
pub struct PulseState {
    pub rings: Vec<Ring>,
    pub stars: HashMap<Id, Star>,
    /// When each conversation last sent a ring (they come at most every few seconds).
    last_ring: HashMap<Id, f32>,
    /// The top of each cluster of leaves (world units), for the tree it was measured on.
    tips: HashMap<(usize, usize), (f32, f32)>,
    tips_for: u64,
}

impl App {
    /// Someone mentioned you here: send the ring up the tree.
    pub(super) fn mention_pulse(&mut self, ch: Id) {
        self.send_ring(ch, true);
    }

    /// A new message here (not for you): a fainter ring, at most every few seconds
    /// for a conversation, and only a few on their way at once.
    pub(super) fn message_pulse(&mut self, ch: Id) {
        let t = self.time;
        if self.pulse.last_ring.get(&ch).map_or(false, |&at| t - at < 8.0) || self.pulse.rings.len() >= 3 {
            return;
        }
        self.send_ring(ch, false);
    }

    fn send_ring(&mut self, ch: Id, mention: bool) {
        if self.star_sub(ch).is_none() {
            return;
        }
        if self.motion() <= 0.0 || self.store.settings.reduced_motion {
            return;
        }
        if let Some(r) = self.pulse.rings.iter_mut().find(|r| r.ch == ch) {
            r.mention |= mention;
            return;
        }
        self.pulse.last_ring.insert(ch, self.time);
        self.pulse.rings.push(Ring { ch, born: self.time, mention });
        self.ui.wants_frame = true;
    }

    /// Which branch and cluster a conversation lives on (a direct conversation lives
    /// on the person it is with).
    pub(super) fn star_sub(&self, ch: Id) -> Option<(usize, usize)> {
        let other = self.store.channel(ch).filter(|c| c.kind.is_dm()).and_then(|c| c.members.iter().copied().find(|u| *u != self.store.me));
        for (li, subs) in self.subs.iter().enumerate() {
            for (si, s) in subs.iter().enumerate() {
                match *s {
                    SubTarget::Channel(c) if c == ch => return Some((li, si)),
                    SubTarget::User(u) if Some(u) == other => return Some((li, si)),
                    _ => {}
                }
            }
        }
        None
    }

    /// The top of a cluster of leaves, in world units (measured once per tree).
    pub(super) fn sub_tip(&mut self, li: usize, si: usize) -> Option<(f32, f32)> {
        if self.pulse.tips_for != self.tree_key {
            self.pulse.tips.clear();
            self.pulse.tips_for = self.tree_key;
        }
        if let Some(p) = self.pulse.tips.get(&(li, si)) {
            return Some(*p);
        }
        let lobe = self.tree.lobes.get(li)?;
        let sub = lobe.subs.get(si.min(lobe.subs.len().saturating_sub(1)))?;
        let region = (li * MAX_SUBS + si) as f32;
        let cx = sub.centroid.0;
        let mut top = sub.centroid.1;
        for p in &self.tree.particles {
            if p.a == region && p.c < 0.5 && (p.x - cx).abs() < 14.0 && p.y < top {
                top = p.y;
            }
        }
        let tip = if lobe.dormant { (lobe.bud.0, lobe.bud.1 - 8.0) } else { (cx, top) };
        self.pulse.tips.insert((li, si), tip);
        Some(tip)
    }

    /// The way the ring goes, on screen: up the trunk, along the branch, up to the tip.
    pub(super) fn pulse_path(&mut self, li: usize, si: usize) -> Option<Vec<(f32, f32)>> {
        let tip = self.sub_tip(li, si)?;
        let (ox, oy, z) = self.tree_xf();
        let lobe = self.tree.lobes.get(li)?;
        let sub = lobe.subs.get(si.min(lobe.subs.len().saturating_sub(1)))?.clone();
        let mut w: Vec<(f32, f32)> = vec![(0.0, -2.0)];
        if lobe.dormant {
            w.push((0.0, lobe.bud.1 + 6.0));
            w.push((lobe.bud.0 - lobe.side * 22.0, lobe.bud.1 + 6.0));
            w.push(lobe.bud);
        } else {
            // the branch leaves the trunk a little below its pad and bows up into it
            let top = self.tree.top;
            let start = (0.0f32, (lobe.center.1 + 34.0).min(-20.0).max(top * 0.9));
            let end = (lobe.center.0 * 0.8, lobe.center.1 - 4.0);
            w.push(start);
            for k in 1..=6 {
                let u = k as f32 / 6.0;
                w.push((start.0 + (end.0 - start.0) * u, start.1 + (end.1 - start.1) * u - (u * std::f32::consts::PI).sin() * 7.0));
            }
            w.push(sub.centroid);
        }
        w.push((tip.0, tip.1 - 4.0));
        Some(w.into_iter().map(|(x, y)| (x * z + ox, y * z + oy)).collect())
    }

    /// The rings on their way and the stars over the leaves.
    pub(super) fn mention_stars(&mut self) {
        let t = self.time;
        let dt = self.ui.dt.min(0.05);
        let pal = self.ui.pal;
        let still = self.motion() <= 0.0 || self.store.settings.reduced_motion;
        let hidden = !self.tree_ready() || !self.awake() || matches!(self.overlay, Overlay::Settings(_) | Overlay::Palette(_));
        let felling = self.fell_busy();
        let alpha = self.tree_alpha() * self.fell_tree_alpha();
        // every conversation with an unread mention has a star (once its ring arrives),
        // and every one with unread messages a tiny one
        let mut want: Vec<(Id, usize, usize, bool)> = Vec::new();
        for (li, subs) in self.subs.iter().enumerate() {
            for (si, s) in subs.iter().enumerate() {
                let ch = match *s {
                    SubTarget::Channel(c) => c,
                    SubTarget::User(u) => {
                        let me = self.store.me;
                        match self.store.channels.iter().find(|c| c.kind == ChannelKind::Dm && c.members.contains(&u) && c.members.contains(&me)) {
                            Some(c) => c.id,
                            None => continue,
                        }
                    }
                    SubTarget::None => continue,
                };
                let muted = self.store.channel(ch).map_or(true, |c| c.muted);
                let looking = matches!(self.view, super::View::Channel(v) if v == ch);
                if !muted && self.store.unread_mentions(ch) > 0 {
                    want.push((ch, li, si, true));
                } else if !muted && !looking && self.store.unread(ch) > 0 {
                    want.push((ch, li, si, false));
                }
            }
        }
        for &(ch, _, _, mention) in &want {
            if !felling && !self.pulse.stars.contains_key(&ch) && !self.pulse.rings.iter().any(|r| r.ch == ch) {
                let mut sc = Spring::new(1.0, anim::BOUNCY);
                sc.snap(1.0);
                self.pulse.stars.insert(ch, Star { born: t - 5.0, gone: None, bloomed: false, scale: sc, mention, flash: -9.0 });
            }
        }
        for (ch, st) in self.pulse.stars.iter_mut() {
            match want.iter().find(|w| w.0 == *ch) {
                None if st.gone.is_none() => st.gone = Some(t),
                Some(w) if st.gone.is_none() && st.mention != w.3 => {
                    // a mention arrived where only messages waited (or it was read)
                    st.mention = w.3;
                    st.scale.pos *= 0.6;
                }
                _ => {}
            }
        }
        self.pulse.stars.retain(|_, s| s.gone.map_or(true, |g| t - g < 0.6));
        // ---- the rings
        let rings = std::mem::take(&mut self.pulse.rings);
        let mut keep = Vec::new();
        for r in rings {
            let Some(&(_, li, si, _)) = want.iter().find(|w| w.0 == r.ch) else { continue };
            let Some(path) = self.pulse_path(li, si) else { continue };
            let lens: Vec<f32> = path.windows(2).map(|p| (p[1].0 - p[0].0).hypot(p[1].1 - p[0].1)).collect();
            let total: f32 = lens.iter().sum();
            let d = (t - r.born) * SPEED;
            if d >= total || still {
                // it arrives: the star blooms out of it (or the star waiting there
                // flashes)
                let mention = want.iter().find(|w| w.0 == r.ch).map_or(r.mention, |w| w.3);
                match self.pulse.stars.get_mut(&r.ch) {
                    Some(st) if st.gone.is_none() => st.flash = t,
                    _ => {
                        let mut sc = Spring::new(0.0, anim::BOUNCY);
                        sc.set(1.0);
                        self.pulse.stars.insert(r.ch, Star { born: t, gone: None, bloomed: true, scale: sc, mention, flash: -9.0 });
                    }
                }
                continue;
            }
            if !hidden && !felling {
                for back in 0..6 {
                    let dd = (d - back as f32 * 6.0).max(0.0);
                    let (mut acc, mut p) = (0.0, path[0]);
                    for (i, l) in lens.iter().enumerate() {
                        if acc + l >= dd {
                            let u = (dd - acc) / l.max(1e-3);
                            p = (path[i].0 + (path[i + 1].0 - path[i].0) * u, path[i].1 + (path[i + 1].1 - path[i].1) * u);
                            break;
                        }
                        acc += l;
                    }
                    // a message's ring is smaller and fainter than a mention's
                    let (rr, ra) = if r.mention { (5.6, 0.95) } else { (4.0, 0.6) };
                    if back == 0 {
                        // a thin hollow ring of dots, a soft light inside it; a little
                        // dark around it so it reads as it passes through the leaves
                        self.ui.glow(p.0, p.1, rr * 2.7, ui::with_alpha(pal.bg, 0.55 * alpha * ra));
                        for j in 0..18 {
                            let a = j as f32 / 18.0 * TAU + t * 3.0;
                            self.ui.circle(p.0 + a.cos() * rr, p.1 + a.sin() * rr, 0.68, ui::with_alpha(pal.ink, ra * alpha));
                        }
                        self.ui.glow(p.0, p.1, rr * 1.8, ui::with_alpha(pal.ink, 0.2 * ra * alpha));
                    } else {
                        self.ui.circle(p.0, p.1, 0.6, ui::with_alpha(pal.ink, 0.35 * ra * alpha / back as f32));
                    }
                }
            }
            keep.push(r);
        }
        self.pulse.rings = keep;
        if !self.pulse.rings.is_empty() {
            self.ui.wants_frame = true;
        }
        if hidden || alpha <= 0.01 {
            return;
        }
        // ---- the stars
        let chans: Vec<Id> = self.pulse.stars.keys().copied().collect();
        let mut open = None;
        for ch in chans {
            let Some((li, si)) = self.star_sub(ch) else { continue };
            let Some(tip) = self.sub_tip(li, si) else { continue };
            let (ox, oy, z) = self.tree_xf();
            // felled: the shock from the strike breaks it apart as it passes
            let shock = self.fell_shock_at(tip.0 * z + ox, tip.1 * z + oy).map_or(false, |at| t >= at);
            let Some(st) = self.pulse.stars.get_mut(&ch) else { continue };
            if shock && st.gone.is_none() {
                st.gone = Some(t);
            }
            st.scale.update(dt);
            if still {
                st.scale.snap(st.scale.target);
            }
            let (born, gone, bloomed, k, mention, flash) = (st.born, st.gone, st.bloomed, st.scale.pos.max(0.0), st.mention, st.flash);
            let age = t - born;
            let bob = if still { 0.0 } else { (t * 1.6 + ch as f32 * 0.37).sin() * 1.6 };
            let (sx, sy) = (tip.0 * z + ox, tip.1 * z + oy - 11.0 + bob);
            let fade = gone.map_or(1.0, |g| 1.0 - ((t - g) / 0.6).clamp(0.0, 1.0));
            let rot = if still { 0.0 } else { t * 0.7 };
            if bloomed && age < BLOOM && !still {
                // the ring opens out and fades as the star takes its place
                let u = age / BLOOM;
                let rr = 4.2 + 12.0 * anim::ease_out_cubic(u);
                for j in 0..18 {
                    let a = j as f32 / 18.0 * TAU;
                    self.ui.circle(sx + a.cos() * rr, sy + a.sin() * rr, 0.6, ui::with_alpha(pal.ink, 0.8 * (1.0 - u) * alpha));
                }
            }
            if !still && (age < 1.0 || gone.is_some()) {
                self.ui.wants_frame = true;
            }
            // leaving (read): it lifts and comes apart
            let lift = gone.map_or(0.0, |g| (t - g) * 18.0);
            let spread = gone.map_or(0.0, |g| (t - g) * 10.0);
            // it pulses as it turns (and flashes when another ring comes in)
            let beat = if still { 0.0 } else { (t * 2.2 + ch as f32 * 0.7).sin() };
            let fl = if still { 0.0 } else { (1.0 - (t - flash) / 0.5).clamp(0.0, 1.0) };
            let (size, light) = if mention { (6.2, 1.0) } else { (3.6, 0.62) };
            let k = k * (1.0 + 0.1 * beat + 0.35 * fl);
            let light = (light * (0.85 + 0.15 * beat) + 0.4 * fl).min(1.0);
            // a little dark behind it, so it reads over the leaves
            self.ui.glow(sx, sy - lift, size * 1.7 * k.min(1.2), ui::with_alpha(pal.bg, 0.4 * alpha * fade * light));
            draw_star(self, sx, sy - lift, size * k, rot, spread, alpha * fade * light);
            self.ui.glow(sx, sy - lift, size * 1.45 * k, ui::with_alpha(pal.ink, 0.22 * alpha * fade * light));
            if fl > 0.0 {
                self.ui.wants_frame = true;
            }
            if gone.is_none() {
                let id = ui::id2(ui::id("mention-star"), ch);
                let place = self.store.channel_title(ch);
                self.hints.extra.push((id, if mention { format!("you were mentioned in {place}") } else { format!("new in {place}") }));
                let resp = self.ui.interact(id, Rect::new(sx - 9.0, sy - 9.0, 18.0, 18.0), CursorIcon::Hand);
                if resp.clicked {
                    open = Some(ch);
                }
            }
        }
        if !self.pulse.stars.is_empty() && !still {
            // it turns slowly the whole time it waits
            self.ui.wants_frame = true;
        }
        if let Some(ch) = open {
            let is_voice = self.store.channel(ch).map_or(false, |c| c.kind == ChannelKind::Voice);
            if !is_voice {
                self.activate(LabelTarget::Channel(ch));
            }
        }
    }
}

/// A small five pointed star of dots, like the one over your figure: its outline
/// traced in dots and a bright one in the middle (`spread` pushes the dots apart).
fn draw_star(app: &mut App, x: f32, y: f32, r: f32, rot: f32, spread: f32, alpha: f32) {
    if r <= 0.2 || alpha <= 0.01 {
        return;
    }
    let pal = app.ui.pal;
    let pt = |i: usize| -> (f32, f32) {
        let a = rot - std::f32::consts::FRAC_PI_2 + i as f32 * TAU / 10.0;
        let rr = if i % 2 == 0 { r } else { r * 0.42 };
        (x + a.cos() * rr, y + a.sin() * rr)
    };
    let mut n = 0u64;
    for i in 0..10 {
        let (a, b) = (pt(i), pt(i + 1));
        for k in 0..4 {
            let u = k as f32 / 4.0;
            let (mut px, mut py) = (a.0 + (b.0 - a.0) * u, a.1 + (b.1 - a.1) * u);
            if spread > 0.0 {
                let h = anim::hash01(n ^ 0x57a2) * TAU;
                px += h.cos() * spread;
                py += h.sin() * spread;
            }
            n += 1;
            app.ui.circle(px, py, 0.62, ui::with_alpha(pal.ink, 0.92 * alpha));
        }
    }
    app.ui.circle(x, y, 1.0, ui::with_alpha(pal.ink, alpha));
}
