//! The You Corner: you, as a figure of dots at the bottom right in the tall grass,
//! watching the tree.
//!
//! The figure is the control surface. Its face is the microphone, the side of its head
//! the headphones, the star above its head opens settings and the four dots floating
//! behind its head set the status. Face and headphones can be bound to another action
//! (right click): toggle mute, push to talk (hold), open mic, toggle deafen, or nothing.
//! It stands, sits down and gets up again as one body of dots: see `familiar`.

mod familiar;

use super::overlays::Overlay;
use super::{App, View};
use crate::anim::{self, Spring};
use crate::font::Font;
use crate::model::Presence;
use crate::platform::{CursorIcon, Key};
use crate::text::Style;
use crate::ui::{self, Icon, Rect, TextFx};

/// What a part of the figure does when used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bind {
    Nothing,
    ToggleMute,
    /// Hold the part to talk.
    PushToTalk,
    /// Switch between open mic and push to talk.
    OpenMic,
    ToggleDeafen,
}

impl Bind {
    pub fn code(self) -> u8 {
        match self {
            Bind::Nothing => 0,
            Bind::ToggleMute => 1,
            Bind::PushToTalk => 2,
            Bind::OpenMic => 3,
            Bind::ToggleDeafen => 4,
        }
    }
    pub fn from_code(c: u8) -> Bind {
        match c {
            1 => Bind::ToggleMute,
            2 => Bind::PushToTalk,
            3 => Bind::OpenMic,
            4 => Bind::ToggleDeafen,
            _ => Bind::Nothing,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Bind::Nothing => "no action",
            Bind::ToggleMute => "toggle mute",
            Bind::PushToTalk => "push to talk",
            Bind::OpenMic => "open mic",
            Bind::ToggleDeafen => "toggle deafen",
        }
    }
}

pub const MOUTH_DEFAULT: Bind = Bind::ToggleMute;
pub const EARS_DEFAULT: Bind = Bind::ToggleDeafen;
const CHOICES: [Bind; 5] = [Bind::ToggleMute, Bind::PushToTalk, Bind::OpenMic, Bind::ToggleDeafen, Bind::Nothing];
const STATUSES: [Presence; 4] = [Presence::Online, Presence::Idle, Presence::Dnd, Presence::Offline];

/// How much of the meadow's right end the corner uses (the figure, someone seated
/// beside it in a call for two, and the call chip). The flowers that grow for people in
/// a call keep clear of it.
pub const MEADOW_KEEP: f32 = 520.0;

pub struct Corner {
    /// The figure, its star, its status dots, and a companion in a call for two.
    fig: familiar::Figure,
    /// The tall grass in front of the feet.
    grass: Vec<Blade>,
    /// Per session, so the idle life never starts the same way twice.
    phase: f32,
    gear: Spring,
    status_open: Spring,
    /// A part held for push to talk (0 face, 1 headphones).
    held: Option<u8>,
    /// Other people's figures, built once each (groves, the voice room).
    bodies: std::collections::HashMap<crate::model::Id, crate::figure::Body>,
    /// Your figure picked up and carried (to put it down in a grove): since when.
    carry: Option<f32>,
    /// The star held down (a long hold signs out): since when.
    star_hold: Option<f32>,
    /// The volume stalk: its top (a spring that lags the hand and rings when let go),
    /// where it was grabbed (and from where), and how far it has fallen flat (muted).
    vol_top: Option<Spring>,
    vol_drag: Option<(f32, f32)>,
    vol_mute: Spring,
    /// Leaning toward the pointer (px at its top), and its dots drawn together (0..1).
    vol_lean: Spring,
    vol_focus: Spring,
    /// Where the figure's body was last drawn (resting on it grows the Spore Vine).
    pub body_r: Option<Rect>,
}

/// A blade of the tall grass the person stands in (figure space): where it stands, its
/// height from the meadow's ground (`GRASS_ROOT` below the feet) and lean, and its
/// dots as (along 0..1, across, radius).
struct Blade {
    x: f32,
    h: f32,
    bend: f32,
    ph: f32,
    fq: f32,
    b: f32,
    pts: Vec<(f32, f32, f32)>,
}

/// The person stands a little back in the meadow: its ground is this far below the
/// feet (figure space), and the tall grass in front of them grows from there.
const GRASS_ROOT: f32 = 18.0;

/// Tall grass in front of the feet, drawn like the meadow's own blades: thickest and
/// tallest where the feet are, thinning out to both sides.
fn tall_grass(seed: u64) -> Vec<Blade> {
    let mut rng = anim::Rng::new(seed ^ 0x6a55_0f1e);
    let n = 46;
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let x = -40.0 + 78.0 * (i as f32 + rng.f()) / n as f32;
        let near = 1.0 - ((x + 4.0) / 36.0).abs().min(1.0);
        let h = GRASS_ROOT + rng.range(0.62, 1.0) * (11.0 + 25.0 * near.sqrt());
        let thick = rng.range(1.0, 1.8);
        let steps = ((h / 0.85) as usize).max(4);
        let mut pts = Vec::with_capacity(steps * 2);
        for s in 0..=steps {
            let q = s as f32 / steps as f32;
            let wdt = thick * (1.0 - q * 0.65);
            for _ in 0..if wdt > 1.1 { 2 } else { 1 } {
                pts.push((q, rng.range(-wdt, wdt) * 0.5, rng.range(0.42, 0.7)));
            }
        }
        out.push(Blade { x, h, bend: rng.range(-0.3, 0.3) * (h - GRASS_ROOT * 0.5), ph: rng.range(0.0, std::f32::consts::TAU), fq: rng.range(0.8, 1.25), b: rng.range(0.74, 0.96), pts });
    }
    out
}

impl Corner {
    pub fn new(seed: u64) -> Corner {
        let mut rng = anim::Rng::new(seed ^ 0xc0e2);
        let phase = rng.range(0.0, 100.0);
        Corner {
            fig: familiar::Figure::new(seed),
            grass: tall_grass(seed),
            phase,
            gear: Spring::new(0.0, anim::PLAYFUL),
            status_open: Spring::new(0.0, anim::HOVER),
            held: None,
            bodies: std::collections::HashMap::new(),
            carry: None,
            star_hold: None,
            vol_top: None,
            vol_drag: None,
            vol_mute: Spring::new(0.0, (9.0, 0.7)),
            vol_lean: Spring::new(0.0, (11.0, 0.5)),
            vol_focus: Spring::new(0.0, crate::anim::SUBTLE),
            body_r: None,
        }
    }
}

/// What a part shows while hovered: the action it is bound to.
fn bind_icon(b: Bind, muted: bool, deaf: bool) -> Icon {
    match b {
        Bind::ToggleMute | Bind::OpenMic | Bind::PushToTalk => {
            if muted {
                Icon::MicOff
            } else {
                Icon::Mic
            }
        }
        Bind::ToggleDeafen => {
            if deaf {
                Icon::HeadphonesOff
            } else {
                Icon::Headphones
            }
        }
        Bind::Nothing => Icon::Close,
    }
}

pub struct BindMenu {
    /// 0 mouth, 1 headphones.
    pub part: u8,
    pub at: (f32, f32),
    pub born: f32,
    pub closing: Option<f32>,
    pub sel_y: Spring,
    pub sel_on: Spring,
}

/// How the corner sits this frame.
#[derive(Clone, Copy)]
pub(super) struct Place {
    /// The ground under the figure (screen).
    pub x: f32,
    pub y: f32,
    /// Figure units to logical pixels.
    pub k: f32,
    /// No room to stand (a narrow window, an open thread): the figure sits, smaller.
    pub compact: bool,
    /// How far the meadow has fallen below the window (zoomed into a branch): the tall
    /// grass goes with it, the figure stays.
    pub drop: f32,
}

impl App {
    /// Room kept at the right for the corner, when the window allows it (more while
    /// someone sits beside the figure).
    pub(super) fn corner_room(&self) -> f32 {
        if self.corner.fig.paired() {
            340.0
        } else {
            212.0
        }
    }

    pub(super) fn corner_place(&self) -> Place {
        let (w, h) = self.logical();
        let small = if h < 700.0 || w < 1000.0 { 0.84 } else { 1.0 };
        // no room to stand when something already fills the bottom right
        let col_right = match self.view {
            View::Home | View::Branch(_) => 0.0,
            _ => {
                let (x, cw) = self.column();
                x + cw
            }
        };
        let drawer = matches!(self.view, View::Channel(ch) if self.thread_open_for(ch));
        let compact = drawer || w - col_right < 182.0 * small || h < 520.0;
        // seated it fits under the conversation; under an open thread, in the strip the
        // drawer leaves free
        let k = if drawer {
            0.56
        } else if compact {
            0.8
        } else {
            small
        };
        let drop = (self.ground_y() - h).max(0.0);
        let x = w - (150.0 + if compact { 20.0 } else { 0.0 }) * k - 26.0;
        // the roots open: the ground rises to show the soil, and the figure with it
        let rise = if self.tend.roots_k.pos > 0.001 { (h - 4.0 - self.ground_y()).max(0.0) } else { 0.0 };
        let y = h - if compact { 12.0 * k / 0.8 } else { 15.0 } - rise;
        Place { x, y, k, compact, drop }
    }

    /// The top of the corner (screen), so notes can rise above it.
    pub(super) fn corner_top(&self) -> f32 {
        let p = self.corner_place();
        self.figure_top(&p)
    }

    /// How still the meadow should be: deafened, the grass stops moving.
    pub(super) fn grass_hush(&self) -> f32 {
        self.corner.fig.hush()
    }

    pub(super) fn breeze_here(&mut self) {
        let p = self.corner_place();
        self.breeze = [p.x, self.time, 1.0];
    }

    /// Do what a part of the figure is bound to (a click; push to talk is a hold).
    fn use_bind(&mut self, b: Bind) {
        match b {
            Bind::ToggleMute => self.voice.toggle_mute(self.time),
            Bind::ToggleDeafen => self.voice.toggle_deafen(self.time),
            Bind::OpenMic => {
                self.store.settings.push_to_talk = !self.store.settings.push_to_talk;
                self.store.touch();
                let n = if self.store.settings.push_to_talk { "push to talk" } else { "open mic" };
                self.toast_note(n);
            }
            Bind::PushToTalk | Bind::Nothing => return,
        }
        self.breeze_here();
    }

    fn bind_of(&self, part: u8) -> Bind {
        Bind::from_code(if part == 0 { self.store.settings.bind_mouth } else { self.store.settings.bind_ears })
    }

    fn set_bind(&mut self, part: u8, b: Bind) {
        if part == 0 {
            self.store.settings.bind_mouth = b.code();
        } else {
            self.store.settings.bind_ears = b.code();
        }
        // holding a part to talk only means something in push to talk mode
        if b == Bind::PushToTalk {
            self.store.settings.push_to_talk = true;
        }
        self.store.touch();
    }

    pub(super) fn set_presence(&mut self, p: Presence) {
        if let Some(u) = self.store.user_mut(self.store.me) {
            if u.presence == p {
                return;
            }
            u.presence = p;
        }
        self.store.touch();
        self.breeze_here();
    }

    /// The whole corner: the figure and its controls, and during a call a small chip
    /// with the room and a way out.
    pub(super) fn corner(&mut self) {
        let place = self.corner_place();
        self.figure(place);
        self.call_chip(place);
        self.carried();
    }

    /// The figure's body on screen (None while it isn't there to touch).
    pub(super) fn corner_body_rect(&self) -> Option<Rect> {
        self.corner.body_r
    }

    pub(super) fn corner_carrying(&self) -> bool {
        self.corner.carry.is_some()
    }

    /// Your figure in hand: it follows the pointer over the tree, and put down in a
    /// grove it joins that room (its dots settle in with the others).
    fn carried(&mut self) {
        let Some(since) = self.corner.carry else { return };
        let (mx, my) = self.ui.mouse();
        if !self.ui.input.down[0] {
            self.corner.carry = None;
            if let Some(ch) = self.grove_at(mx, my) {
                if self.voice.channel != Some(ch) {
                    self.join_voice(ch);
                    let p = self.grove_spots().into_iter().find(|g| g.0 == ch).map(|g| g.1).unwrap_or((mx, my));
                    self.burst(p.0, p.1, 26, 0.8);
                }
            } else {
                // let go anywhere else: it drifts back home
                let place = self.corner_place();
                self.burst(mx, my, 14, 0.5);
                let _ = place;
            }
            return;
        }
        let age = self.time - since;
        let lift = anim::smoothstep(0.0, 0.25, age);
        let k = 0.26 * (0.7 + 0.3 * lift);
        let me = self.store.me;
        let sway = if self.motion() > 0.0 { (self.time * 2.2).sin() * 2.0 } else { 0.0 };
        // hanging from the pointer by its star, in a little pocket of dark so it reads
        // over the leaves
        let pal = self.ui.pal;
        self.ui.glow(mx + sway, my + 70.0 * k, 110.0 * k, ui::with_alpha(pal.bg, 0.85 * lift));
        self.other_figure(me, (mx + sway, my + 160.0 * k), k, lift, false, 1.0, 0.0, 0.0, 0.0);
        self.ui.wants_frame = true;
    }

    /// The four statuses as shapes: a dot, a crescent, a dot with a bar, a ring.
    /// The volume of everything Yui plays: a stalk of dots standing up out of the grass
    /// beside the status dots, as tall as it is loud and brighter the louder. Grab it
    /// anywhere and drag up or down; pulled fast it stretches like a rubber band,
    /// thinning and trailing the hand, and let go it snaps back to its level and rings.
    /// A click on it mutes everything: the stalk falls into a flat smudge on the ground.
    /// It is alive so it reads as something to touch: now and then a drop of bright sap
    /// forms at its top, runs down it and sinks into the ground, and with the pointer
    /// near it leans toward the hand and its dots draw together into a solid line.
    pub(super) fn volume_stalk(&mut self, bx: f32, by: f32, left: bool, alpha: f32) {
        let pal = self.ui.pal;
        let t = self.time;
        let dt = self.ui.dt;
        let still = self.motion() <= 0.0 || self.store.settings.reduced_motion;
        if alpha <= 0.01 {
            self.corner.vol_drag = None;
            return;
        }
        let (_, h) = self.logical();
        let x = if left { bx - 26.0 } else { bx + 24.0 };
        let ground = h - 14.0;
        let hmax = (ground - (by - 6.0)).max(60.0);
        let vol = self.store.settings.volume.clamp(0.0, 1.0);
        let muted = !self.store.settings.sounds;
        let level = ground - hmax * vol;
        let (mx, my) = self.ui.mouse();
        // the top dot follows the hand while held (a little past the ends: it stretches)
        let knob = match self.corner.vol_drag {
            Some((grab, _)) => (my - grab).clamp(ground - hmax * 1.3, ground),
            None => level,
        };
        let top = self.corner.vol_top.get_or_insert_with(|| Spring::new(level, (26.0, 0.22)));
        top.set(knob);
        if still {
            top.snap(knob);
        } else {
            top.update(dt);
        }
        let shown = top.pos;
        let mute_k = {
            let m = &mut self.corner.vol_mute;
            m.set(if muted { 1.0 } else { 0.0 });
            m.update(dt);
            if still {
                m.snap(m.target);
            }
            m.pos.clamp(0.0, 1.0)
        };
        let knob_shown = if self.corner.vol_drag.is_some() { knob } else { shown };
        // the whole stalk is the handle (from a little above its top to the ground)
        let top_y = knob_shown.min(ground - 16.0);
        let kr = Rect::new(x - 12.0, top_y - 12.0, 24.0, ground - top_y + 14.0);
        let resp = self.ui.interact(ui::id("corner-volume"), kr, CursorIcon::Hand);
        if resp.pressed {
            // grabbed by the top dot it keeps its place; grabbed lower, the top jumps
            // to the hand
            let off = if (my - knob_shown).abs() < 12.0 { my - knob_shown } else { 0.0 };
            self.corner.vol_drag = Some((off, my));
        }
        // the pointer near it: it leans toward the hand
        let near = self.ui.input.mouse_in && (mx - x).abs() < 60.0 && my > top_y - 40.0 && my < ground + 10.0;
        let lean_to = if near && self.corner.vol_drag.is_none() { ((mx - x) * 0.22).clamp(-7.0, 7.0) } else { 0.0 };
        let lean = {
            let l = &mut self.corner.vol_lean;
            l.set(lean_to);
            l.update(dt);
            if still {
                l.snap(lean_to);
            }
            l.pos
        };
        let focus = {
            let f = &mut self.corner.vol_focus;
            f.set(if near || self.corner.vol_drag.is_some() { 1.0 } else { 0.0 });
            f.update(dt);
            if still {
                f.snap(f.target);
            }
            f.pos.clamp(0.0, 1.0)
        };
        if let Some((_, from)) = self.corner.vol_drag {
            if self.ui.input.down[0] {
                if (my - from).abs() > 3.0 {
                    let v = ((ground - knob) / hmax).clamp(0.0, 1.0);
                    self.store.settings.volume = v;
                    if !self.store.settings.sounds && v > 0.0 {
                        self.store.settings.sounds = true;
                    }
                }
            } else {
                // let go: a click mutes or unmutes; a drag keeps its level
                if (my - from).abs() <= 3.0 {
                    self.store.settings.sounds = !self.store.settings.sounds;
                }
                self.store.touch();
                self.corner.vol_drag = None;
            }
        }
        // the stalk: from the ground up to its (lagging) top, thinning when stretched
        let up = (1.0 - mute_k) * (ground - shown);
        let stretch = (up / hmax).max(1.0);
        let gap = 2.4 * stretch;
        let lit = vol * (1.0 - mute_k);
        let col = ui::mix(pal.particle, pal.ink, 0.25 + 0.75 * lit);
        let base_a = alpha * (0.4 + 0.5 * lit) / stretch.sqrt();
        let sway = |y: f32| {
            let along = ((ground - y) / hmax).clamp(0.0, 1.3);
            let s = if still { 0.0 } else { (t * 0.9 + y * 0.02).sin() * 1.3 * along.min(1.0) };
            s + lean * along.powf(1.5)
        };
        let mut y = ground;
        let mut i = 0u64;
        while y > ground - up {
            let along = (ground - y) / hmax.max(1.0);
            let sx = x + sway(y);
            self.ui.circle(sx, y, 0.62, ui::with_alpha(col, base_a));
            if along < 0.35 && i % 2 == 0 {
                self.ui.circle(sx + 1.0, y, 0.5, ui::with_alpha(col, base_a * 0.6));
            }
            y -= gap;
            i += 1;
        }
        // with the hand near, the dust draws together into a solid line
        if focus > 0.01 && up > 2.0 {
            let n = ((up / 6.0) as usize).max(2);
            for j in 0..n {
                let (y0, y1) = (ground - up * j as f32 / n as f32, ground - up * (j + 1) as f32 / n as f32);
                self.ui.line(x + sway(y0), y0, x + sway(y1), y1, 1.1, ui::with_alpha(pal.ink, 0.75 * focus * alpha * (1.0 - mute_k)));
            }
        }
        // a drop of sap: it forms at the top, runs down the stalk faster and faster and
        // sinks into the ground with a small ring (every few seconds, not while held)
        if !still && mute_k < 0.5 && self.corner.vol_drag.is_none() && up > 12.0 {
            let ph = (t + 2.0) % 6.5;
            let topy = ground - up;
            if ph < 0.9 {
                let k = anim::smoothstep(0.0, 0.9, ph);
                self.ui.glow(x + sway(topy), topy + 1.0, 4.0 + 3.0 * k, ui::with_alpha(pal.ink, 0.12 * k * alpha));
                self.ui.circle(x + sway(topy), topy + 1.0 + 1.5 * k, 0.6 + 0.9 * k, ui::with_alpha(pal.ink, (0.5 + 0.5 * k) * alpha));
            } else if ph < 2.3 {
                let u = (ph - 0.9) / 1.4;
                let yy = topy + 2.5 + (up - 2.5) * u * u;
                self.ui.glow(x + sway(yy), yy, 6.0, ui::with_alpha(pal.ink, 0.14 * alpha));
                self.ui.circle(x + sway(yy), yy, 1.5, ui::with_alpha(pal.ink, 0.95 * alpha));
                // a faint wet trail behind it
                for j in 1..5 {
                    let y2 = (yy - j as f32 * 3.0).max(topy);
                    self.ui.circle(x + sway(y2), y2, 0.7, ui::with_alpha(pal.ink, 0.35 * alpha / j as f32));
                }
            } else if ph < 2.8 {
                let u = (ph - 2.3) / 0.5;
                for j in 0..12 {
                    let a = j as f32 / 12.0 * std::f32::consts::TAU;
                    self.ui.circle(x + a.cos() * 7.0 * u, ground + a.sin() * 1.8 * u, 0.5, ui::with_alpha(pal.ink, 0.6 * (1.0 - u) * alpha));
                }
            }
            self.ui.wants_frame = true;
        }
        // pulled fast, a thin trail runs on from the stalk to the hand
        if self.corner.vol_drag.is_some() && (knob - shown).abs() > 4.0 {
            let n = ((knob - shown).abs() / 5.0) as usize;
            for j in 0..n {
                let u = j as f32 / n.max(1) as f32;
                let yy = shown + (knob - shown) * u;
                self.ui.circle(x + sway(yy), yy, 0.5, ui::with_alpha(col, alpha * 0.3));
            }
        }
        // the top dot
        if mute_k < 0.95 {
            let ty = if self.corner.vol_drag.is_some() { knob } else { ground - up };
            let r = 1.6 + 0.8 * resp.hover_t + 0.6 * lit;
            if resp.hover_t > 0.01 || self.corner.vol_drag.is_some() {
                self.ui.glow(x + sway(ty), ty, 9.0, ui::with_alpha(pal.ink, 0.14 * alpha));
            }
            self.ui.circle(x + sway(ty), ty, r, ui::with_alpha(pal.ink, alpha * (0.55 + 0.45 * lit.max(resp.hover_t)) * (1.0 - mute_k)));
        }
        // muted: a flat smudge of dots on the ground
        if mute_k > 0.01 {
            for j in 0..26u64 {
                let h1 = anim::hash01(j ^ 0x5e);
                let h2 = anim::hash01(j ^ 0x1a7);
                let spread = 11.0 * mute_k;
                self.ui.circle(x + (h1 - 0.5) * 2.0 * spread, ground + 1.5 - h2 * 3.0 * mute_k, 0.55, ui::with_alpha(pal.particle, alpha * 0.55 * mute_k));
            }
        }
        if !still
            && (!self.corner.vol_mute.settled()
                || !self.corner.vol_lean.settled()
                || !self.corner.vol_focus.settled()
                || self.corner.vol_top.as_ref().map_or(false, |s| !s.settled())
                || self.corner.vol_drag.is_some())
        {
            self.ui.wants_frame = true;
        }
    }

    fn status_glyph(&mut self, p: Presence, x: f32, y: f32, r: f32, col: ui::Color) {
        let pal = self.ui.pal;
        match p {
            Presence::Online => self.ui.circle(x, y, r, col),
            Presence::Idle => {
                self.ui.circle(x, y, r, col);
                self.ui.circle(x + r * 0.55, y - r * 0.45, r * 0.78, pal.bg);
            }
            Presence::Dnd => {
                self.ui.circle(x, y, r, col);
                self.ui.line(x - r * 0.55, y, x + r * 0.55, y, (r * 0.45).max(0.9), pal.bg);
            }
            Presence::Offline => self.ui.ring(x, y, r * 0.86, 1.0, col),
        }
    }

    /// The local breeze through the corner's own blades (0 when still).
    fn breeze_at(&self, x: f32) -> f32 {
        let [bx, bt, s] = self.breeze;
        let d = self.time - bt - (x - bx).abs() / 520.0;
        if s <= 0.0 || d < -0.1 || d > 1.6 {
            return 0.0;
        }
        anim::smoothstep(-0.1, 0.06, d) * (-d.max(0.0) * 3.2).exp() * s * (0.5 * (x - bx).signum() + 0.4 * (d * 12.0).sin())
    }

    /// In a call: a small chip beside the person with the room, and a way out.
    fn call_chip(&mut self, place: Place) {
        let Some(ch) = self.voice.channel else { return };
        let pal = self.ui.pal;
        let ts = self.ts();
        let title = self.store.channel_title(ch);
        let st = Style::new(Font::Regular, 12.0 * ts, pal.text);
        let mut name = title;
        while self.ui.measure(&name, st) > 110.0 && name.chars().count() > 3 {
            name.pop();
        }
        let nw = self.ui.measure(&name, st);
        let cw = 26.0 + nw + 34.0;
        // to the left of the figure (and of whoever sits beside it), low over the grass
        let right = self.figure_left(&place) - 10.0;
        let y = place.y - 22.0 * place.k;
        let r = Rect::new(right - cw, y - 12.0, cw, 24.0);
        let age = self.time - self.voice.joined_at;
        let e = if self.motion() > 0.0 { anim::ease_out_cubic(age / 0.22) } else { 1.0 };
        let a = e.clamp(0.0, 1.0);
        if a <= 0.01 {
            return;
        }
        let r = Rect::new(r.x + (1.0 - e) * 8.0, r.y, r.w, r.h);
        self.ui.rect(r, ui::with_alpha(pal.bg, 0.86 * a), 12.0);
        self.ui.rect_stroke(r, ui::with_alpha(pal.faint, a), 12.0, 1.0);
        self.ui.block(r);
        let go = self.ui.interact(ui::id("corner-call"), Rect::new(r.x, r.y, r.w - 26.0, r.h), CursorIcon::Hand);
        if self.sharing() {
            let k = 0.6 + 0.4 * (self.time * 2.4).sin().abs();
            self.ui.icon(Icon::Screen, r.x + 14.0, r.cy(), 11.0, ui::with_alpha(pal.ink, k * a));
        } else {
            let k = self.voice.loudest().min(1.0);
            self.ui.icon(Icon::Voice, r.x + 14.0, r.cy(), 10.5 + k * 2.0, ui::with_alpha(ui::mix(pal.soft, pal.ink, k), a));
        }
        self.ui.label(&name, r.x + 26.0, r.cy() - 7.5 * ts, Style::new(Font::Regular, 12.0 * ts, ui::with_alpha(ui::mix(pal.text, pal.ink, go.hover_t), a)), TextFx::None);
        let lr = Rect::new(r.right() - 28.0, r.y, 28.0, r.h);
        let leave = self.ui.interact(ui::id("corner-leave"), lr, CursorIcon::Hand);
        self.ui.icon(Icon::Leave, lr.cx() - 2.0, r.cy(), 12.0 * leave.scale(), ui::with_alpha(ui::mix(pal.soft, pal.ink, leave.hover_t), a));
        if go.clicked {
            self.go(View::Voice(ch));
        }
        if leave.clicked {
            self.leave_voice();
        }
    }

    // ------------------------------------------------------------------ binding

    pub(super) fn bind_menu_ui(&mut self, mut m: BindMenu) -> Option<BindMenu> {
        let pal = self.ui.pal;
        let ts = self.ts();
        let (w, h) = self.logical();
        let motion = self.motion();
        let age = self.time - m.born;
        let (k, done) = self.presence(m.born, m.closing);
        if done {
            return None;
        }
        let open = m.closing.is_none();
        let row = 30.0 * ts;
        let items: Vec<(Option<Bind>, &str)> = CHOICES.iter().map(|b| (Some(*b), b.label())).chain(std::iter::once((None, "reset to default"))).collect();
        let n = items.len();
        let mw = 196.0;
        let gap = 10.0;
        let mh = 32.0 * ts + n as f32 * row + gap + 8.0;
        let x = (m.at.0 - mw).clamp(12.0, w - mw - 12.0);
        let y = (m.at.1 - mh).clamp(12.0, h - mh - 12.0);
        let sc = 0.96 + 0.04 * k;
        let (ox, oy) = (m.at.0.clamp(x, x + mw), m.at.1.clamp(y, y + mh));
        let region = Rect::new(ox + (x - ox) * sc, oy + (y - oy) * sc, mw * sc, mh * sc);
        let alpha = (k * 1.5).clamp(0.0, 1.0);
        let outside = if open { self.ui.interact(ui::id("bind-out"), Rect::new(0.0, 0.0, w, h), CursorIcon::Arrow) } else { ui::Resp::default() };
        self.ui.backdrop();
        self.ui.glass(region, 14.0 * sc, pal.bg, 0.55, 0.035, alpha);
        self.ui.block(region);
        let title = if m.part == 0 { "mouth" } else { "headphones" };
        self.ui.label(title, region.x + 16.0, region.y + 10.0 * ts, Style::new(Font::Regular, 12.0 * ts, ui::with_alpha(pal.dim, alpha)), TextFx::Words { t: age, stagger: 0.04 });
        let top = region.y + 32.0 * ts;
        let row_y = |i: usize| top + (i as f32 * row + if i + 1 == n { gap } else { 0.0 }) * sc;
        let mut hover_row = None;
        for i in 0..n {
            if open && self.ui.hovering(Rect::new(region.x, row_y(i), region.w, row * sc)) {
                hover_row = Some(i);
            }
        }
        m.sel_on.set(if hover_row.is_some() { 1.0 } else { 0.0 });
        m.sel_on.update(self.ui.dt);
        if let Some(i) = hover_row {
            let target = row_y(i) - top;
            if m.sel_on.pos < 0.05 {
                m.sel_y.snap(target);
            }
            let mut sy = std::mem::replace(&mut m.sel_y, Spring::new(0.0, anim::BLOOM));
            self.magnetic(&mut sy, target, region.x + 5.0, top, region.w - 10.0, row * sc, alpha * m.sel_on.pos.min(1.0));
            m.sel_y = sy;
        }
        let ly = row_y(n - 1) - gap * 0.5 * sc;
        self.ui.line(region.x + 16.0, ly, region.right() - 16.0, ly, 0.8, ui::with_alpha(pal.faint, alpha));
        let current = self.bind_of(m.part);
        let mut pick: Option<Option<Bind>> = None;
        for (i, (b, label)) in items.iter().enumerate() {
            let iy = row_y(i);
            let resp = if open { self.ui.interact(ui::id2(ui::id("bind-row"), i as u64), Rect::new(region.x, iy, region.w, row * sc), CursorIcon::Hand) } else { ui::Resp::default() };
            let e = if motion > 0.0 { anim::ease_out_cubic((age - i as f32 * 0.014) / 0.16) } else { 1.0 };
            let ra = alpha * e;
            let cy = iy + row * sc * 0.5;
            let on = *b == Some(current);
            let st = Style::new(Font::Regular, 13.5 * ts, ui::with_alpha(ui::mix(if on { pal.ink } else { pal.text }, pal.ink, resp.hover_t), ra));
            self.ui.label(label, region.x + 34.0 + (1.0 - e) * -6.0, cy - 9.0 * ts, st, TextFx::None);
            if on {
                self.ui.icon(Icon::Check, region.x + 19.0, cy, 11.0, ui::with_alpha(pal.ink, ra));
            }
            if resp.clicked {
                pick = Some(*b);
            }
        }
        self.ui.wants_frame = true;
        if !open {
            return Some(m);
        }
        if let Some(b) = pick {
            let b = b.unwrap_or(if m.part == 0 { MOUTH_DEFAULT } else { EARS_DEFAULT });
            self.set_bind(m.part, b);
            m.closing = Some(self.time);
            return Some(m);
        }
        if (outside.clicked && !region.contains(self.ui.mouse().0, self.ui.mouse().1)) || self.ui.input.take_key(Key::Escape) {
            m.closing = Some(self.time);
        }
        Some(m)
    }
}
