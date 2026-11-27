//! The figure in the corner, alive. One body of dots (see `figure`) that stands, sits
//! down and gets back up, and goes down into a smudge when invisible. The dots really
//! travel: sitting down, the legs come apart into dust and splash out into a pool, the
//! rest drops, lands heavily and bounces once, and the star above the head follows on
//! its tether a moment later. Standing up, the pool rushes in and shoots up into legs
//! and body, a little too tall at first, then settles.
//!
//! It stands while you are online and about, and sits when you are idle, busy, in a
//! call (it gets up while you speak), watching a share up close, or when there is no
//! room to stand. The face is the microphone (a vine of grey dots snaps across it when
//! muted), the side of the head is the headphones (a dome rises from the shoulders over
//! the head and the star when deafened, the figure goes dark and the grass stops
//! moving). The star opens settings, and the four status dots behind the head hang on
//! a thread that is taut, drooping, zig-zag or limp. In a call with one other person
//! their figure sits beside yours, you move over to it, and the two stars dance.

use super::*;
use crate::anim::Rng;
use crate::figure::{self, at, Class};
use crate::model::Id;

const TAU: f32 = std::f32::consts::TAU;
const PI: f32 = std::f32::consts::PI;
/// After this long a pose change has settled and every dot is where it belongs.
const SETTLED: f32 = 1.8;
/// How hard a figure falls when it goes invisible (units per second squared).
const GRAVITY: f32 = 1500.0;
/// Seated beside someone in a call: where they sit and where I move to (my units,
/// from where I stand).
pub const PAIR_THEM: f32 = -112.0;
const PAIR_ME: f32 = -58.0;
/// The status dots, from the head's centre: across, up, and the step between them.
const BOX: (f32, f32, f32) = (36.0, -12.0, 11.5);
const RING_N: usize = 150;

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Pose {
    #[default]
    Stand,
    Sit,
    Fallen,
}

impl Pose {
    fn head(self) -> (f32, f32) {
        match self {
            Pose::Stand => at::HEAD_S,
            Pose::Sit => at::HEAD_M,
            Pose::Fallen => (0.0, -2.0),
        }
    }
    /// Where the star rests: over the head (fallen, over where the seated head was).
    fn star(self) -> (f32, f32) {
        let h = if self == Pose::Stand { at::HEAD_S } else { at::HEAD_M };
        (h.0, h.1 - at::HEAD_R.1 - at::STAR_GAP)
    }
}

/// The landing of a figure sitting down: falls faster and faster, lands, sinks a
/// little too far and bounces back once.
fn drop_e(tau: f32) -> f32 {
    const T: f32 = 0.34;
    if tau < T {
        (tau / T).powi(2)
    } else {
        let u = tau - T;
        1.0 + 0.08 * (-7.0 * u).exp() * (15.0 * u).sin()
    }
}

/// One figure and how its dots are moving between poses.
pub struct Being {
    pub body: figure::Body,
    pose: Pose,
    from: Pose,
    since: f32,
    /// Where every dot was when the current move began (a move can begin mid move).
    snap: Vec<(f32, f32)>,
    head_snap: (f32, f32),
    star_x: Spring,
    star_y: Spring,
    star_due: f32,
    star_goal: (f32, f32),
    star_feel: (f32, f32),
    /// The glide over to sit beside someone (units, from where it stands).
    pub x: Spring,
    phase: f32,
}

impl Being {
    pub fn new(seed: u64) -> Being {
        let body = figure::build(seed);
        let snap = body.dots.iter().map(|d| d.s).collect();
        let star = Pose::Stand.star();
        Being {
            body,
            pose: Pose::Stand,
            from: Pose::Stand,
            since: -100.0,
            snap,
            head_snap: at::HEAD_S,
            star_x: Spring::new(star.0, (8.0, 0.8)),
            star_y: Spring::new(star.1, (8.0, 0.8)),
            star_due: -100.0,
            star_goal: star,
            star_feel: (8.0, 0.8),
            x: Spring::new(0.0, (4.2, 0.95)),
            phase: anim::hash01(seed) * TAU,
        }
    }

    /// A stand in while the real one is being drawn.
    fn empty() -> Being {
        Being {
            body: figure::Body::default(),
            pose: Pose::Stand,
            from: Pose::Stand,
            since: -100.0,
            snap: Vec::new(),
            head_snap: at::HEAD_S,
            star_x: Spring::new(0.0, (8.0, 0.8)),
            star_y: Spring::new(0.0, (8.0, 0.8)),
            star_due: -100.0,
            star_goal: (0.0, 0.0),
            star_feel: (8.0, 0.8),
            x: Spring::new(0.0, (4.2, 0.95)),
            phase: 0.0,
        }
    }

    pub fn pose(&self) -> Pose {
        self.pose
    }

    /// Sit down, stand up or fall, starting from wherever every dot is right now.
    pub fn go(&mut self, pose: Pose, t: f32, still: bool) {
        if pose == self.pose {
            return;
        }
        for i in 0..self.body.dots.len() {
            self.snap[i] = self.at(i, t);
        }
        self.head_snap = self.head_at(t);
        self.from = self.pose;
        self.pose = pose;
        self.since = if still { t - 100.0 } else { t };
        self.star_goal = pose.star();
        let (due, feel) = match (self.from, pose) {
            // the star drops after the body, with a soft bounce to a stop
            (Pose::Stand, Pose::Sit) => (0.14, (9.0, 0.32)),
            // pulled up by its tether a moment after the head, it shoots up and bobs
            // until it settles
            (_, Pose::Stand) => (0.06, (13.5, 0.34)),
            (_, Pose::Fallen) => (0.05, (5.0, 0.9)),
            _ => (0.0, (10.0, 0.5)),
        };
        self.star_due = self.since + due;
        self.star_feel = feel;
    }

    fn target(&self, d: &figure::Dot) -> (f32, f32) {
        match self.pose {
            Pose::Stand => d.s,
            Pose::Sit => d.m,
            Pose::Fallen => d.c,
        }
    }

    /// Where dot `i` is at time `t` (before the small idle motions).
    pub fn at(&self, i: usize, t: f32) -> (f32, f32) {
        let d = &self.body.dots[i];
        let to = self.target(d);
        if t - self.since > SETTLED {
            return to;
        }
        self.moved(d.class, self.snap[i], to, t - self.since - d.delay, d.j)
    }

    pub fn head_at(&self, t: f32) -> (f32, f32) {
        let to = self.pose.head();
        if t - self.since > SETTLED {
            return to;
        }
        self.moved(Class::Head, self.head_snap, to, t - self.since, (0.0, 0.0))
    }

    fn moved(&self, class: Class, from: (f32, f32), to: (f32, f32), tau: f32, j: (f32, f32)) -> (f32, f32) {
        if tau <= 0.0 {
            return from;
        }
        match (self.from, self.pose) {
            (Pose::Stand, Pose::Sit) => {
                if class == Class::Leg {
                    // the legs lose their shape into dust, then splash out into the pool
                    if tau < 0.12 {
                        let q = tau / 0.12;
                        return (from.0 + j.0 * 6.0 * q, from.1 + j.1 * 3.0 * q);
                    }
                    let u = tau - 0.12;
                    let b0 = (from.0 + j.0 * 6.0, from.1 + j.1 * 3.0);
                    let ex = anim::spring_step(u, 9.5, 0.5);
                    let ey = if u < 0.3 { (u / 0.3).powi(2) } else { 1.0 + 0.06 * (-8.0 * (u - 0.3)).exp() * (16.0 * (u - 0.3)).sin() };
                    return (b0.0 + (to.0 - b0.0) * ex, b0.1 + (to.1 - b0.1) * ey);
                }
                // the rest drops with gravity, lands, and bounces back once
                let e = drop_e(tau);
                let (x, y) = (from.0 + (to.0 - from.0) * e, from.1 + (to.1 - from.1) * e);
                if class == Class::Arm {
                    // the arms come apart on the way down and form again as wings
                    let bump = (PI * ((tau - 0.1) / 0.5).clamp(0.0, 1.0)).sin();
                    return (x + j.0 * 9.0 * bump, y + j.1 * 9.0 * bump);
                }
                (x, y)
            }
            (Pose::Sit, Pose::Stand) => {
                // the pool rushes in to the middle and up, then everything shoots up into
                // legs and body, a little too tall and thin, and settles back
                let (from, start, omega) = if class == Class::Leg {
                    let suck = (from.0 * 0.2, from.1 - 10.0);
                    if tau < 0.12 {
                        let q = anim::ease_in_out(tau / 0.12);
                        return (from.0 + (suck.0 - from.0) * q, from.1 + (suck.1 - from.1) * q);
                    }
                    (suck, 0.12, 12.5)
                } else {
                    (from, 0.06, 11.0)
                };
                let e = anim::spring_step(tau - start, omega, 0.42);
                let x = from.0 + (to.0 - from.0) * e;
                let y = from.1 + (to.1 - from.1) * e;
                (x * (1.0 - 0.6 * (e - 1.0).max(0.0)), y)
            }
            (_, Pose::Fallen) => {
                // everything drops at once and lies flat
                let h = (to.1 - from.1).max(0.0);
                let tl = (2.0 * h / GRAVITY).sqrt().max(0.08);
                if tau < tl {
                    let q = anim::ease_out_cubic(tau / tl);
                    (from.0 + (to.0 - from.0) * q, (from.1 + 0.5 * GRAVITY * tau * tau).min(to.1))
                } else {
                    let u = tau - tl;
                    (to.0, to.1 - 2.0 * (-10.0 * u).exp() * (18.0 * u).sin().abs())
                }
            }
            _ => {
                // up from the smudge: a soft spring
                let e = anim::spring_step(tau, 10.0, 0.5);
                (from.0 + (to.0 - from.0) * e, from.1 + (to.1 - from.1) * e)
            }
        }
    }

    /// Moves the star (and the glide). `goal` overrides where the star rests: seated
    /// beside someone, the two stars dance.
    fn step(&mut self, t: f32, dt: f32, goal: Option<(f32, f32)>, still: bool) {
        let (g, feel) = match goal {
            Some(g) => (g, (4.5, 0.9)),
            None => (self.star_goal, self.star_feel),
        };
        if t >= self.star_due || goal.is_some() {
            for (s, v) in [(&mut self.star_x, g.0), (&mut self.star_y, g.1)] {
                (s.omega, s.zeta) = feel;
                s.set(v);
            }
        }
        for s in [&mut self.star_x, &mut self.star_y, &mut self.x] {
            if still {
                s.snap(s.target);
            } else {
                s.update(dt);
            }
        }
    }

    pub fn star(&self) -> (f32, f32) {
        (self.star_x.pos, self.star_y.pos)
    }

    fn moving(&self, t: f32) -> bool {
        t - self.since < SETTLED || !self.star_x.settled() || !self.star_y.settled() || !self.x.settled()
    }

    /// How seated it is right now (0 standing, 1 seated or lower), from the head.
    pub fn sat(&self, t: f32) -> f32 {
        ((self.head_at(t).1 - at::HEAD_S.1) / (at::HEAD_M.1 - at::HEAD_S.1)).clamp(0.0, 1.0)
    }
}

/// Someone else's figure, seated beside mine in a call for two.
pub struct Companion {
    user: Id,
    being: Being,
    born: f32,
    leaving: Option<f32>,
}

/// Light in the hollow of the face while speaking.
struct Spark {
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    age: f32,
    life: f32,
}

/// Everything the figure in the corner keeps from frame to frame.
pub struct Figure {
    pub me: Being,
    pair: Option<Companion>,
    orbit: f32,
    spin: Spring,
    ring_on: Spring,
    tight: Spring,
    dim: Spring,
    hush: Spring,
    stray: Spring,
    box_x: Spring,
    box_y: Spring,
    muted: bool,
    deaf: bool,
    mute_at: f32,
    unmute_at: f32,
    deaf_at: f32,
    undeaf_at: f32,
    sparks: Vec<Spark>,
    spark_acc: f32,
    /// Dust left behind while it glides (x, y on screen, when).
    trail: Vec<(f32, f32, f32)>,
    leaves: Vec<(f32, f32, f32, f32)>,
    strand: Vec<bool>,
    rng: Rng,
    /// Standing up for a moment: just sent a message, or speaking in a call.
    pub stand_until: f32,
    look_at: f32,
    tap_at: f32,
    /// A mention: the star flashes (since when) and the figure looks over at the branch
    /// (where on screen, until when).
    pub flash_at: f32,
    pub glance: Option<((f32, f32), f32)>,
    /// The head turned toward something (units), springing.
    turn: [Spring; 2],
}

impl Figure {
    pub fn new(seed: u64) -> Figure {
        let mut rng = Rng::new(seed ^ 0xf16e);
        let leaves = (0..9).map(|i| (i as f32 / 9.0 * TAU + rng.range(-0.22, 0.22), rng.range(4.6, 6.4), rng.range(2.0, 2.8), rng.range(-0.7, 0.7))).collect();
        let (s1, s2, s3) = (rng.range(0.0, TAU), rng.range(0.0, TAU), rng.range(0.0, TAU));
        let strand = (0..RING_N)
            .map(|j| {
                let a = j as f32 / RING_N as f32 * TAU;
                (a * 3.0 + s1).sin() * 0.5 + (a * 5.0 + s2).sin() * 0.3 + (a * 11.0 + s3).sin() * 0.2 > -0.38
            })
            .collect();
        let head = Pose::Stand.head();
        Figure {
            me: Being::new(seed),
            pair: None,
            orbit: rng.range(0.0, TAU),
            spin: Spring::new(1.0, anim::SOFT),
            ring_on: Spring::new(0.0, anim::GENTLE),
            tight: Spring::new(0.0, anim::PLAYFUL),
            dim: Spring::new(1.0, anim::SOFT),
            hush: Spring::new(0.0, anim::GENTLE),
            stray: Spring::new(0.03, anim::GENTLE),
            box_x: Spring::new(head.0 + BOX.0, (7.0, 0.72)),
            box_y: Spring::new(head.1 + BOX.1, (7.0, 0.72)),
            muted: false,
            deaf: false,
            mute_at: -10.0,
            unmute_at: -10.0,
            deaf_at: -10.0,
            undeaf_at: -10.0,
            sparks: Vec::new(),
            spark_acc: 0.0,
            trail: Vec::new(),
            leaves,
            strand,
            rng,
            stand_until: -10.0,
            look_at: 20.0 + anim::hash01(seed ^ 9) * 20.0,
            tap_at: 15.0 + anim::hash01(seed ^ 5) * 20.0,
            flash_at: -10.0,
            glance: None,
            turn: [Spring::new(0.0, (7.0, 0.7)), Spring::new(0.0, (7.0, 0.7))],
        }
    }

    fn placeholder() -> Figure {
        Figure {
            me: Being::empty(),
            pair: None,
            orbit: 0.0,
            spin: Spring::new(1.0, anim::SOFT),
            ring_on: Spring::new(0.0, anim::GENTLE),
            tight: Spring::new(0.0, anim::PLAYFUL),
            dim: Spring::new(1.0, anim::SOFT),
            hush: Spring::new(0.0, anim::GENTLE),
            stray: Spring::new(0.0, anim::GENTLE),
            box_x: Spring::new(0.0, anim::SOFT),
            box_y: Spring::new(0.0, anim::SOFT),
            muted: false,
            deaf: false,
            mute_at: -10.0,
            unmute_at: -10.0,
            deaf_at: -10.0,
            undeaf_at: -10.0,
            sparks: Vec::new(),
            spark_acc: 0.0,
            trail: Vec::new(),
            leaves: Vec::new(),
            strand: Vec::new(),
            rng: Rng::new(1),
            stand_until: -10.0,
            look_at: 0.0,
            tap_at: 0.0,
            flash_at: -10.0,
            glance: None,
            turn: [Spring::new(0.0, (7.0, 0.7)), Spring::new(0.0, (7.0, 0.7))],
        }
    }

    /// How still the meadow is (deafened: the grass stops moving).
    pub fn hush(&self) -> f32 {
        self.hush.pos.clamp(0.0, 1.0)
    }

    pub fn paired(&self) -> bool {
        self.pair.as_ref().map_or(false, |p| p.leaving.is_none())
    }
}

/// How a figure is drawn this frame.
struct Look {
    alpha: f32,
    /// 1 formed; less, its dots still drifting in (or out) from around it.
    gather: f32,
    level: f32,
    dim: f32,
    /// Online: a low, quick tremble through the dots.
    hum: f32,
    /// The head turned toward something (units): the face moves the most.
    turn: (f32, f32),
    /// The rituals: gathering out of a swirl of dust (seconds since), a hollow ghost
    /// (0..1), evaporating from the feet up (0..1).
    form: Option<f32>,
    hollow: f32,
    evap: f32,
    /// Losing its glow and sinking straight down into the grass (0..1).
    sink: f32,
    /// Share of the dots that wander off (idle lets more go).
    stray: f32,
    /// The dome over the head (the head fades under it).
    cover: f32,
    mirror: bool,
    /// What it is made of: 0 fine dust, 1 grey shards, 2 a slow nebula inside.
    texture: u8,
}

/// A heartbeat over one period of `phase`: a strong beat and a softer second one.
fn heartbeat(phase: f32) -> f32 {
    let p = phase.fract();
    (-((p - 0.06) / 0.035).powi(2)).exp() + 0.6 * (-((p - 0.24) / 0.045).powi(2)).exp()
}

impl App {
    fn still(&self) -> bool {
        self.motion() <= 0.0 || self.store.settings.reduced_motion
    }

    /// My voice as the figure shows it (0 when not sending).
    fn figure_level(&self) -> f32 {
        if self.voice.transmitting(&self.store.settings) {
            (self.voice.my_level * 3.0).clamp(0.0, 1.0)
        } else {
            0.0
        }
    }

    /// The one other person in my call, if there is exactly one.
    fn pair_partner(&self) -> Option<Id> {
        self.voice.channel?;
        let mut others = self.voice.participants.iter().filter(|p| !p.leaving && p.user != self.store.me).map(|p| p.user);
        let first = others.next()?;
        others.next().is_none().then_some(first)
    }

    /// Where my figure wants to be right now.
    fn wanted_pose(&self, place: &Place, paired: bool, arrived: bool) -> Pose {
        let me = self.store.me().presence;
        if me == Presence::Offline {
            return Pose::Fallen;
        }
        // no room to stand
        if place.compact {
            return Pose::Sit;
        }
        let t = self.time;
        let calm = me == Presence::Idle || me == Presence::Dnd || self.share_focused();
        if paired {
            // across the grass standing (unless already settled), then down beside them
            return if arrived || calm { Pose::Sit } else { Pose::Stand };
        }
        // up for a moment: speaking, or just sent something
        if t < self.corner.fig.stand_until {
            return Pose::Stand;
        }
        if calm || self.voice.channel.is_some() {
            return Pose::Sit;
        }
        Pose::Stand
    }

    /// Someone sent something from here: the figure gets up for a moment.
    pub(in crate::app) fn figure_active(&mut self) {
        self.corner.fig.stand_until = self.time + 3.0;
    }

    /// Every frame: the figure, its star and status dots, and a companion in a call for
    /// two. Returns nothing; the call chip is drawn by the corner afterwards.
    pub(super) fn figure(&mut self, place: Place) {
        let t = self.time;
        let dt = self.ui.dt;
        let still = self.still();
        // a ritual playing: how the figure is drawn, and nothing in it to touch
        let rite = self.fig_rite();
        let ritual = !self.awake() || self.fell_busy();
        if rite.absent {
            return;
        }
        let me = self.store.me().presence;
        let level = self.figure_level();
        let partner = self.pair_partner();
        let mut fig = std::mem::replace(&mut self.corner.fig, Figure::placeholder());

        // ---- who sits beside me
        let keep = match (&fig.pair, partner) {
            (Some(c), Some(u)) => c.user == u,
            _ => false,
        };
        if let Some(c) = fig.pair.as_mut() {
            if !keep && c.leaving.is_none() {
                c.leaving = Some(t);
            }
        }
        if fig.pair.as_ref().map_or(false, |c| c.leaving.map_or(false, |l| t - l > 0.7)) {
            fig.pair = None;
        }
        if fig.pair.is_none() {
            if let Some(u) = partner {
                let mut b = Being::new(anim::hash64(u ^ 0xc0de));
                b.go(Pose::Sit, t, true);
                b.step(t, dt, None, true);
                fig.pair = Some(Companion { user: u, being: b, born: t, leaving: None });
            }
        }
        let paired = fig.paired();
        fig.me.x.set(if paired { PAIR_ME } else { 0.0 });
        let arrived = (fig.me.x.pos - PAIR_ME).abs() < 10.0;

        // ---- speaking makes me stand (not beside someone: there we stay seated)
        if level > 0.12 && !paired && !place.compact {
            fig.stand_until = fig.stand_until.max(t + 2.5);
        }
        self.corner.fig.stand_until = fig.stand_until;
        let want = self.wanted_pose(&place, paired, arrived);
        if want != fig.me.pose() {
            if want == Pose::Sit && fig.me.pose() == Pose::Stand && !still {}
            fig.me.go(want, t, still);
        }

        // ---- the moods and the voice states, eased
        let muted = self.voice.muted || self.voice.deafened;
        let deaf = self.voice.deafened;
        let at = if still { -10.0 } else { t };
        if muted != fig.muted {
            fig.muted = muted;
            if muted {
                fig.mute_at = at;
            } else {
                fig.unmute_at = at;
            }
        }
        if deaf != fig.deaf {
            fig.deaf = deaf;
            if deaf {
                fig.deaf_at = at;
            } else {
                fig.undeaf_at = at;
            }
        }
        let fallen = fig.me.pose() == Pose::Fallen;
        fig.spin.set(if deaf { 0.06 } else { 1.0 });
        fig.ring_on.set(if self.voice.channel.is_some() || me == Presence::Dnd { 1.0 } else { 0.0 });
        fig.tight.set(if me == Presence::Dnd { 1.0 } else { 0.0 });
        let mut dim = 1.0;
        if me == Presence::Idle {
            dim *= 0.72;
        }
        if muted {
            dim *= 0.9;
        }
        if deaf {
            dim *= 0.55;
        }
        if fallen {
            dim *= 0.45;
        }
        fig.dim.set(dim);
        fig.hush.set(if deaf { 1.0 } else { 0.0 });
        fig.stray.set(if me == Presence::Idle { 0.16 } else { 0.03 });
        for s in [&mut fig.spin, &mut fig.ring_on, &mut fig.tight, &mut fig.dim, &mut fig.hush, &mut fig.stray] {
            if still {
                s.snap(s.target);
            } else {
                s.update(dt);
            }
        }
        if !still {
            fig.orbit = (fig.orbit + dt * TAU / 24.0 * fig.spin.pos) % TAU;
        }

        // ---- the pair's stars dance in a slow figure eight above both heads
        let k = place.k;
        let o = (place.x, place.y);
        let glide = fig.me.x.pos;
        let head = fig.me.head_at(t);
        let dancing = paired && arrived && !deaf && !fallen && !still;
        let mut my_goal = None;
        if let Some(c) = fig.pair.as_mut() {
            let ch = c.being.head_at(t);
            // their figure faces mine, so their head is mirrored
            let (h1, h2) = ((glide + head.0, head.1), (PAIR_THEM - ch.0, ch.1));
            let cx = (h1.0 + h2.0) * 0.5;
            let cy = h1.1.min(h2.1) - at::HEAD_R.1 - 30.0;
            let w = TAU / 12.0 * t;
            let (a8, b8) = (24.0, 7.0);
            let (mine, theirs) = ((cx + a8 * w.sin(), cy + b8 * (2.0 * w).sin()), (cx + a8 * w.cos(), cy - b8 * (2.0 * w).sin()));
            let theirs_goal = if dancing && c.leaving.is_none() { Some((theirs.0 - PAIR_THEM, theirs.1)) } else { None };
            c.being.step(t, dt, theirs_goal, still);
            if dancing {
                my_goal = Some((mine.0 - glide, mine.1));
            }
        }
        fig.me.step(t, dt, my_goal, still);
        let glide = fig.me.x.pos;
        let head = fig.me.head_at(t);
        let hx = glide + head.0;
        let sat = fig.me.sat(t);
        if fig.me.moving(t) || fig.pair.is_some() {
            self.ui.wants_frame = true;
        }

        // ---- the companion, behind mine
        if let Some(c) = fig.pair.take() {
            let gather = match c.leaving {
                Some(l) => 1.0 - ((t - l) / 0.6).clamp(0.0, 1.0),
                None => anim::ease_out_cubic(((t - c.born) / 0.8).clamp(0.0, 1.0)),
            };
            let presence = self.store.user(c.user).presence;
            let amp = self.voice.participants.iter().find(|p| p.user == c.user).map_or(0.0, |p| (p.amp * 3.0).min(1.0));
            let oc = (o.0 + PAIR_THEM * k, o.1);
            let look = Look {
                alpha: 1.0,
                gather,
                level: amp,
                dim: if presence == Presence::Idle { 0.72 } else { 0.9 },
                hum: 0.0,
                turn: (0.0, 0.0),
                form: None,
                hollow: 0.0,
                evap: 0.0,
                sink: 0.0,
                stray: 0.03,
                cover: 0.0,
                mirror: true,
                texture: 0,
            };
            self.draw_body(&c.being, oc, k, &look);
            // their star, its tether, and their status dots behind their head
            let ch = c.being.head_at(t);
            let cs = c.being.star();
            let (hx2, hy2) = (oc.0 - ch.0 * k, oc.1 + ch.1 * k);
            let (sx2, sy2) = (oc.0 + cs.0 * k, oc.1 + cs.1 * k);
            self.thread((hx2, hy2 - at::HEAD_R.1 * k), (sx2, sy2 + 7.0 * k), 0.0, 0.0, 8, 0.24 * gather, amp);
            self.star_glyph(sx2, sy2, k, 0.0, ui::with_alpha(self.ui.pal.soft, 0.8 * gather));
            let (bx, by) = (hx2 - BOX.0 * k, hy2 + BOX.1 * k);
            self.thread((hx2 - 10.0 * k, hy2 - 2.0 * k), (bx + 7.0, by + 1.5 * BOX.2 * k), 3.0 * k, 0.0, 0, 0.22 * gather, 0.0);
            for (i, p) in STATUSES.iter().enumerate() {
                let sel = *p == presence;
                let col = ui::with_alpha(if sel { self.ui.pal.ink } else { self.ui.pal.soft }, gather * if sel { 0.9 } else { 0.4 });
                self.status_glyph(*p, bx, by + i as f32 * BOX.2 * k, if sel { 2.8 } else { 2.0 } * k.max(0.9), col);
            }
            // the thread between the two stars
            let ms = fig.me.star();
            let (sx1, sy1) = (o.0 + (ms.0 + glide) * k, o.1 + ms.1 * k);
            self.thread((sx1, sy1), (sx2, sy2), 4.0 * k, 0.0, 0, 0.34 * gather * arrived as u8 as f32, 0.0);
            fig.pair = Some(c);
        }

        // ---- dust left behind while gliding over
        if !still && fig.me.x.vel.abs() > 6.0 {
            for _ in 0..2 {
                let (rx, ry) = (fig.rng.range(-14.0, 14.0), fig.rng.range(0.0, 8.0));
                fig.trail.push((o.0 + (glide + rx) * k, o.1 - ry * k, t));
            }
        }
        fig.trail.retain(|p| t - p.2 < 0.9);
        let pal = self.ui.pal;
        for &(x, y, b) in fig.trail.iter() {
            let q = (t - b) / 0.9;
            self.ui.circle(x, y + 6.0 * q, 0.6, ui::with_alpha(pal.particle, 0.5 * (1.0 - q)));
        }

        // ---- the ring: the audio connection while in a call; do not disturb draws it
        // in tight and restless
        let tight = fig.tight.pos.clamp(0.0, 1.25);
        let ring_on = fig.ring_on.pos.clamp(0.0, 1.0);
        let chest = at::CHEST_S + (at::CHEST_M - at::CHEST_S) * sat;
        let (rx0, ry0) = (30.0 + 28.0 * sat, 7.5 + 4.5 * sat);
        let mut ring_dots = if ring_on > 0.01 && !fallen && tight < 0.98 { self.ring_dots(&fig, hx - head.0, chest + 4.0, rx0, ry0, me == Presence::Offline) } else { Vec::new() };
        // do not disturb: instead, a bubble of jagged white noise around the whole
        // figure, drawn in tight around it as it comes on
        if tight > 0.02 && !fallen {
            let top = head.1 - at::HEAD_R.1 - 10.0;
            let (bcy, bry) = ((top + 4.0) * 0.5, (4.0 - top) * 0.5 + 6.0);
            let brx = 34.0 + 34.0 * sat;
            let grow = 1.0 + 0.7 * (1.0 - tight.min(1.0));
            for d in self.bubble_dots(hx - head.0, bcy, brx * grow, bry * grow) {
                ring_dots.push((d.0, d.1, d.2, d.3 * tight.min(1.0), true));
            }
            for d in ring_dots.iter_mut() {
                if !d.4 {
                    d.3 *= 1.0 - tight.min(1.0);
                }
            }
        }
        let ring_a = ring_on.max(tight.min(1.0)) * fig.dim.pos.max(0.6);
        for &(x, y, r, a, front) in ring_dots.iter() {
            if !front {
                self.ui.circle(o.0 + x * k, o.1 + y * k, r * k.max(0.9), ui::with_alpha(pal.particle, a * ring_a));
            }
        }

        // ---- my figure
        let ds = t - fig.deaf_at;
        let ud = t - fig.undeaf_at;
        let cover = if fig.deaf { anim::smoothstep(0.3, 0.65, ds) } else { 1.0 - (ud / 0.2).clamp(0.0, 1.0) };
        // carried off over the tree, what stays behind is only a faint trace
        let lifted = self.corner.carry.map(|c| anim::smoothstep(0.0, 0.25, t - c)).unwrap_or(0.0);
        // a mention: the head turns toward the branch for a moment, then back
        let turn_goal = match fig.glance {
            _ if rite.slump > 0.0 => (-1.6 * rite.slump, 3.4 * rite.slump),
            Some((p, until)) if t < until && !fallen => {
                let (hx0, hy0) = (o.0 + (glide + head.0) * k, o.1 + head.1 * k);
                let (dx, dy) = (p.0 - hx0, p.1 - hy0);
                let d = dx.hypot(dy).max(1.0);
                (dx / d * 2.6, dy / d * 2.0)
            }
            _ => {
                fig.glance = None;
                (0.0, 0.0)
            }
        };
        for (s, g) in fig.turn.iter_mut().zip([turn_goal.0, turn_goal.1]) {
            s.set(g);
            if still {
                s.snap(g);
            } else {
                s.update(dt);
            }
        }
        if fig.glance.is_some() {
            self.ui.wants_frame = true;
        }
        let look = Look {
            alpha: 1.0 - 0.7 * lifted,
            gather: 1.0,
            level,
            dim: fig.dim.pos,
            hum: if me == Presence::Online && !deaf { 1.0 - sat } else { 0.0 },
            turn: (fig.turn[0].pos, fig.turn[1].pos),
            form: rite.form,
            hollow: rite.hollow,
            evap: rite.evap,
            sink: rite.sink,
            stray: fig.stray.pos,
            cover,
            mirror: false,
            texture: self.store.settings.familiar_texture,
        };
        let me_being = std::mem::replace(&mut fig.me, Being::empty());
        self.draw_body(&me_being, o, k, &look);
        fig.me = me_being;

        // ---- the tall grass in front of the feet, where it stands at home: lower when
        // seated, still when deafened, gone with the meadow when diving into a crown
        let home = 1.0 - (glide.abs() / 40.0).min(1.0);
        // seated (or fallen) there are no feet to hide: the tuft settles down and fades,
        // and the pool lies on the meadow itself
        let grass_a = (1.0 - self.dive()) * (1.0 - 0.95 * sat * home);
        if grass_a > 0.01 {
            let hk = 1.0 - 0.5 * sat * home;
            let calm = 1.0 - fig.hush();
            let mut tap = 0.0;
            if !still && sat < 0.1 && t > fig.tap_at {
                let k2 = t - fig.tap_at;
                if k2 < 0.9 {
                    tap = (k2 / 0.45 * PI).sin().max(0.0) * (1.0 - k2 / 0.9);
                } else {
                    fig.tap_at = t + 15.0 + anim::hash01(t.to_bits() as u64 ^ 7) * 20.0;
                }
            }
            let gy = place.y + place.drop;
            for bl in self.corner.grass.iter() {
                let mut sway = if still { 0.0 } else { ((t * 0.83 * bl.fq + bl.ph).sin() * 0.6 + (t * 1.57 * bl.fq + bl.ph * 1.4).sin() * 0.4) * (0.7 + (bl.h - GRASS_ROOT) * 0.03) };
                sway += self.breeze_at(o.0 + bl.x * k) * 3.0;
                if (-26.0..10.0).contains(&bl.x) {
                    sway += tap * 2.4 * bl.ph.sin();
                }
                sway *= calm;
                let h = GRASS_ROOT + (bl.h - GRASS_ROOT) * hk;
                for &(q, off, r) in bl.pts.iter() {
                    let (sx, sy) = (o.0 + (bl.x + (bl.bend * hk + sway) * q * q + off) * k, gy + (GRASS_ROOT - h * q) * k);
                    self.ui.circle(sx, sy, r * k.max(0.9), ui::with_alpha(pal.particle, bl.b * grass_a));
                }
            }
        }

        // ---- speaking: light in the hollow of the face
        let hy = head.1;
        let face = (hx + at::FACE.0, hy + at::FACE.1);
        for p in fig.sparks.iter_mut() {
            p.age += dt;
            p.x += p.vx * dt;
            p.y += p.vy * dt;
        }
        fig.sparks.retain(|p| p.age < p.life);
        if level > 0.05 && !still && !fallen {
            fig.spark_acc += dt * 70.0 * level;
            while fig.spark_acc >= 1.0 {
                fig.spark_acc -= 1.0;
                if fig.sparks.len() < 60 {
                    let r = &mut fig.rng;
                    let (a, d) = (r.range(0.0, TAU), r.f().sqrt());
                    let (x, y) = (a.cos() * d * at::FACE.2 * 0.8, a.sin() * d * at::FACE.3 * 0.8);
                    let (vx, vy, life) = (r.range(-10.0, 10.0), r.range(-10.0, 10.0), r.range(0.18, 0.36));
                    fig.sparks.push(Spark { x, y, vx, vy, age: 0.0, life });
                }
            }
        }
        for p in fig.sparks.iter() {
            let q = p.age / p.life;
            self.ui.circle(o.0 + (face.0 + p.x) * k, o.1 + (face.1 + p.y) * k, (0.75 - 0.35 * q) * k.max(0.9), ui::with_alpha(pal.ink, (1.0 - q) * (1.0 - cover)));
        }

        // ---- muted: grey dots rush in out of the air and snap across the face like a
        // vine; unmuted, it lets go and falls away as dust
        let ms = t - fig.mute_at;
        let um = t - fig.unmute_at;
        if !fallen && (fig.muted || (um < 0.8 && !still)) {
            // moss: it grows up from the shoulders along the jaw and snaps shut across
            // the mouth with an elastic bounce, leaving a mossy band along the way
            for s in fig.me.body.vine.iter() {
                let tgt = (hx + s.a, hy + s.b);
                let side = if s.a < at::MOUTH.0 { -1.0 } else { 1.0 };
                let spread = ((s.from.1 - 26.0) / 14.0).clamp(0.0, 1.0);
                let src = (hx + side * (8.0 + 7.0 * spread), hy + at::SHOULDERS + 1.0 + s.j.1);
                let ctrl = (hx + side * (9.0 + 2.0 * spread) + at::MOUTH.0 * 0.4, hy + 10.0);
                let bez = |u: f32| {
                    let v = 1.0 - u;
                    (v * v * src.0 + 2.0 * v * u * ctrl.0 + u * u * tgt.0, v * v * src.1 + 2.0 * v * u * ctrl.1 + u * u * tgt.1)
                };
                let col = ui::mix(pal.particle, pal.soft, 0.35);
                let fade = 1.0 - 0.85 * cover;
                if fig.muted {
                    let p = if still { 1.0 } else { anim::spring_step(ms - s.delay, 20.0, 0.32) };
                    let q = p.clamp(0.0, 1.0);
                    let (mut x, mut y) = bez(q);
                    // past the mouth on the bounce, it overshoots along its way in
                    x += (p - q) * (tgt.0 - ctrl.0) * 0.8;
                    y += (p - q) * (tgt.1 - ctrl.1) * 0.8;
                    let a = s.bright * if still { 1.0 } else { anim::smoothstep(0.0, 0.05, ms - s.delay) };
                    self.ui.circle(o.0 + x * k, o.1 + y * k, s.r * k.max(0.9), ui::with_alpha(col, a * fade));
                    // the moss it leaves on the way up
                    let (mx2, my2) = bez(q * (0.25 + 0.5 * spread));
                    self.ui.circle(o.0 + (mx2 + s.j.0 * 0.8) * k, o.1 + (my2 + s.j.1 * 0.6) * k, s.r * 0.9 * k.max(0.9), ui::with_alpha(col, a * 0.55 * fade));
                } else {
                    let q = (um / 0.8).clamp(0.0, 1.0);
                    let (x, y) = (tgt.0 + s.j.0 * 6.0 * q, tgt.1 + 22.0 * q * q + 3.0 * s.j.1.abs() * q);
                    self.ui.circle(o.0 + x * k, o.1 + y * k, s.r * k.max(0.9), ui::with_alpha(col, s.bright * (1.0 - q * q) * fade));
                }
            }
        }

        // ---- deafened: the shoulder line rises into a dome over the head and the
        // star; undeafened, it shatters and falls back down
        let (dcx, dcy, drx, dry) = (hx, hy - 12.0, 19.0, 34.0);
        if !fallen && (fig.deaf || (ud < 0.55 && !still)) {
            for s in fig.me.body.dome.iter() {
                let dpos = (dcx + drx * s.b * s.a.cos(), dcy + dry * s.b * s.a.sin());
                let src = (hx + s.from.0, hy + at::SHOULDERS + s.from.1);
                let (x, y, a, white) = if fig.deaf {
                    let p = if still { 1.0 } else { anim::spring_step(ds - s.delay, 13.0, 0.45) };
                    let q = p.clamp(0.0, 1.0);
                    let lift = (q * PI).sin() * 8.0;
                    let a = s.bright * if still { 1.0 } else { anim::smoothstep(0.0, 0.06, ds - s.delay) };
                    (src.0 + (dpos.0 - src.0) * p, src.1 + (dpos.1 - src.1) * p - lift, a, 0.0)
                } else {
                    let (dx, dy) = (dpos.0 - dcx, dpos.1 - dcy);
                    let l = dx.hypot(dy).max(0.5);
                    let v = 150.0 + 110.0 * s.j.0.abs();
                    if ud < 0.12 {
                        (dpos.0 + dx / l * v * ud, dpos.1 + dy / l * v * ud, 1.0, 0.8)
                    } else {
                        let b = (dpos.0 + dx / l * v * 0.12, dpos.1 + dy / l * v * 0.12);
                        let u = ((ud - 0.12) / 0.43).clamp(0.0, 1.0);
                        let e = u * u * u;
                        (b.0 + (src.0 - b.0) * e, b.1 + (src.1 - b.1) * e, 1.0 - 0.85 * u, 0.8 * (1.0 - u))
                    }
                };
                let col = ui::mix(pal.particle, pal.ink, white);
                self.ui.circle(o.0 + x * k, o.1 + y * k, s.r * k.max(0.9), ui::with_alpha(col, a * 0.92));
            }
            if fig.deaf {
                self.ui.wants_frame |= ds < 1.2;
            } else {
                self.ui.wants_frame = true;
            }
        }
        if (t - fig.mute_at < 0.9) || (t - fig.unmute_at < 0.9) || !fig.sparks.is_empty() {
            self.ui.wants_frame = true;
        }

        // ---- the near half of the ring
        for &(x, y, r, a, front) in ring_dots.iter() {
            if front {
                self.ui.circle(o.0 + x * k, o.1 + y * k, r * k.max(0.9), ui::with_alpha(pal.particle, a * ring_a));
            }
        }

        // ---- the parts you can use (registered before the glyphs; hover is last frame's)
        let to = |x: f32, y: f32| (o.0 + x * k, o.1 + y * k);
        let rect_of = |x0: f32, y0: f32, x1: f32, y1: f32| {
            let (a0, b0) = to(x0, y0);
            let (a1, b1) = to(x1, y1);
            Rect::new(a0, b0, a1 - a0, b1 - b0)
        };
        let star = fig.me.star();
        let (sx, sy) = to(star.0 + glide, star.1);
        let none = ui::Resp::default();
        let body_r = if fallen {
            rect_of(glide - 48.0, -8.0, glide + 48.0, 3.0)
        } else {
            let half = 20.0 + 30.0 * sat;
            rect_of(hx - half, hy + 14.0, hx + half, -2.0)
        };
        let body = if ritual { none } else { self.ui.interact(ui::id("corner-body"), body_r, CursorIcon::Hand) };
        self.corner.body_r = (!ritual && !fallen).then_some(body_r);
        // picked up and carried (put it down in a grove on the tree to join that room)
        if body.down && self.corner.carry.is_none() && !fallen && self.tree_ready() {
            let (dx, dy) = self.ui.drag_delta;
            if dx.hypot(dy) > 14.0 {
                self.corner.carry = Some(t);
            }
        }
        let (mouth, ears) = if fallen || ritual {
            (none, none)
        } else {
            (
                self.ui.interact(ui::id("corner-mouth"), rect_of(hx - 11.0, hy - 6.0, hx + 1.5, hy + 11.5), CursorIcon::Hand),
                self.ui.interact(ui::id("corner-ears"), rect_of(hx + 3.5, hy - 10.0, hx + 13.5, hy + 10.0), CursorIcon::Hand),
            )
        };
        let cog = if ritual { none } else { self.ui.interact(ui::id("corner-cog"), Rect::new(sx - 11.0 * k, sy - 11.0 * k, 22.0 * k, 22.0 * k), CursorIcon::Hand) };
        // the star coming down on its thread (the opening)
        let sy = match rite.star_drop {
            Some(d) if d < 1.0 => -10.0 + (sy + 10.0) * anim::ease_out_cubic(d),
            _ => sy,
        };

        // ---- the star, on its tether over the head: dull when muted, wrapped in the
        // dome when deafened; the tether pulses with the voice
        let star_cover = 1.0 - 0.55 * cover;
        if !fallen {
            let (tx, ty) = to(hx, hy - at::HEAD_R.1);
            self.thread((tx, ty), (sx, sy + 7.0 * k), 0.0, 0.0, 8, 0.24 * star_cover * fig.dim.pos.max(0.5), level);
            // a slow stream of light runs up the tether to the star (faster while you
            // speak); muted or deafened, it stops at once
            if !fig.muted && !deaf && !still && !ritual {
                let speed = 0.55 + 1.6 * level;
                for j in 0..3 {
                    let u = (t * speed + j as f32 / 3.0).fract();
                    let (x, y) = (tx + (sx - tx) * u, ty + (sy + 7.0 * k - ty) * u);
                    self.ui.circle(x, y, 0.65 * k.max(0.9), ui::with_alpha(pal.ink, 0.55 * (u * PI).sin() * fig.dim.pos.max(0.5)));
                }
            }
        }
        let bob = if still { 0.0 } else { (t * 1.85 + self.corner.phase).sin() * 0.7 * k };
        self.corner.gear.update(dt);
        let spin = self.corner.gear.pos + 0.25 * cog.hover_t;
        let dull = if fig.muted { 0.6 } else { 0.0 };
        let gcol = ui::mix(ui::mix(pal.soft, pal.ink, cog.hover_t), pal.dim, dull * (1.0 - cog.hover_t));
        // a mention: the star flashes
        let fl = t - fig.flash_at;
        let flash = if fl < 1.0 && !still { (1.0 - fl).powi(2) } else { 0.0 };
        // in a call, it beats with the hearts of the others in it; listening to music
        // it keeps the rhythm
        let heart = if self.voice.channel.is_some() && !still {
            let me_id = self.store.me;
            self.voice
                .participants
                .iter()
                .filter(|p| p.user != me_id && !p.leaving)
                .map(|p| heartbeat(t * (0.95 + 0.2 * anim::hash01(p.user ^ 7)) + anim::hash01(p.user)) * (0.6 + 0.4 * p.amp.min(1.0)))
                .fold(0.0f32, f32::max)
        } else {
            0.0
        };
        let activity = self.my_activity();
        let rhythm = match activity {
            Some((1, _)) if !still => heartbeat(t * 1.9) * 0.8,
            _ => 0.0,
        };
        let beat = heart.max(rhythm);
        if beat > 0.0 || flash > 0.0 {
            self.ui.glow(sx, sy + bob, (10.0 + 10.0 * beat + 22.0 * flash) * k, ui::with_alpha(pal.ink, (0.1 * beat + 0.35 * flash) * star_cover));
            self.ui.wants_frame = true;
        }
        // held down, a ring fills around the star: held long enough, you sign out
        let hold = match self.corner.star_hold {
            Some(since) if cog.down => self.star_held(t - since),
            _ => 0.0,
        };
        let star_held_for = self.corner.star_hold.map(|s| t - s).unwrap_or(0.0);
        if cog.pressed {
            self.corner.star_hold = Some(t);
        }
        if !cog.down {
            self.corner.star_hold = None;
        }
        if hold > 0.25 {
            let p = (hold - 0.25) / 0.75;
            let n = (28.0 * p) as usize;
            for j in 0..n {
                let a = -std::f32::consts::FRAC_PI_2 + j as f32 / 28.0 * TAU;
                self.ui.circle(sx + a.cos() * 14.0 * k, sy + bob + a.sin() * 14.0 * k, 0.8 * k.max(0.9), ui::with_alpha(pal.ink, 0.8));
            }
            self.ui.wants_frame = true;
        }
        let star_scale = cog.scale() * k * (1.0 + 0.16 * beat + 0.45 * flash) * (1.0 + 0.12 * hold);
        // a husk (asleep): dull grey and still; flickering out like a dying bulb;
        // crumbled away at the very end
        let flick = if rite.flicker > 0.0 && !still {
            if anim::hash01((t * 23.0) as u64) < 0.35 * rite.flicker {
                0.15
            } else {
                1.0
            }
        } else {
            1.0
        };
        let husk_col = ui::mix(gcol, ui::mix(pal.bg, pal.dim, 0.55), rite.husk);
        let star_col = ui::with_alpha(ui::mix(husk_col, pal.ink, flash.max(beat * 0.5) * (1.0 - rite.husk)), star_cover * if fallen { 0.7 } else { 1.0 } * flick * (1.0 - rite.crumble));
        match activity {
            // in a game, the star takes the shape of a little controller
            Some((2, _)) => self.controller_glyph(sx, sy + bob, star_scale, star_col),
            _ => self.my_star(sx, sy + bob, star_scale, spin, star_col, t),
        }
        // what you're up to, as a faint inscription circling the star
        if !fallen && cover < 0.5 && !ritual {
            let line = match &activity {
                Some((_, what)) if !what.is_empty() => what.clone(),
                _ => self.store.me().status.clone(),
            };
            if !line.is_empty() {
                self.star_inscription(&line, sx, sy + bob, k, 0.42 * fig.dim.pos.max(0.5) * star_cover);
            }
        }
        if !self.corner.gear.settled() {
            self.ui.wants_frame = true;
        }

        // ---- the status dots, floating behind the head on a thread: taut online,
        // drooping idle, zig-zag for do not disturb, limp when deafened
        let box_goal = if fallen { (glide + BOX.0, at::HEAD_M.1 + BOX.1) } else { (hx + BOX.0, hy + BOX.1) };
        fig.box_x.set(box_goal.0);
        fig.box_y.set(box_goal.1);
        for s in [&mut fig.box_x, &mut fig.box_y] {
            if still {
                s.snap(s.target);
            } else {
                s.update(dt);
            }
        }
        let (bx, by) = to(fig.box_x.pos, fig.box_y.pos);
        let (w, _) = self.logical();
        let open_k = self.corner.status_open.pos.clamp(0.0, 1.0);
        let step = (BOX.2 + 9.0 * open_k) * k;
        // names to the right when there is room, else to the left
        let left = bx + 130.0 > w - 8.0;
        let reach = 100.0 * open_k;
        let dots_r = Rect::new(if left { bx - 10.0 - reach } else { bx - 10.0 }, by - 10.0, 20.0 + reach, step * 3.0 + 20.0);
        let dots_hover = self.ui.hovering(dots_r) && !ritual;
        if !ritual {
            self.ui.block(dots_r);
        }
        // during a ritual, the thread draws itself (or is gone) and the dots with it
        let tether = if ritual { rite.tether } else { 1.0 };
        if !fallen && tether > 0.0 {
            // tethered to the star by a fine thread of light that sways as the figure
            // breathes
            let (tx, ty) = (sx + 4.5 * k, sy + bob + 2.0 * k);
            let end = (bx - 7.0, by + 1.5 * step);
            let breath = if still { 0.0 } else { (t / 4.1 * TAU + fig.me.phase).sin() };
            let (sag, zig) = if deaf {
                (20.0 * k, 0.0)
            } else {
                match me {
                    Presence::Idle => (9.0 * k, 0.0),
                    Presence::Dnd => (0.0, 3.4 * k),
                    _ => (0.0, 0.0),
                }
            };
            let sway = if zig > 0.0 || deaf { 0.0 } else { breath * 2.2 * k };
            // drawing itself: it snaps taut first, then relaxes into its curve
            let (end, sag) = if tether < 1.0 {
                let u = anim::ease_out_cubic(tether);
                ((tx + (end.0 - tx) * u, ty + (end.1 - ty) * u), sag * tether)
            } else {
                (end, sag + sway)
            };
            self.thread((tx, ty), end, sag, zig, 0, 0.3 * fig.dim.pos.max(0.5), 0.0);
        }
        self.corner.status_open.set(if dots_hover { 1.0 } else { 0.0 });
        self.corner.status_open.update(dt);
        let open = self.corner.status_open.pos.clamp(0.0, 1.0);
        if open > 0.01 {
            let pr =
                if left { Rect::new(bx - 12.0 - 100.0 * open, by - 13.0, 24.0 + 100.0 * open, step * 3.0 + 26.0) } else { Rect::new(bx - 12.0, by - 13.0, 24.0 + 100.0 * open, step * 3.0 + 26.0) };
            self.ui.backdrop();
            self.ui.glass(pr, 13.0, pal.bg, 0.55, 0.03, open);
            self.ui.wants_frame = true;
        }
        let ts = self.ts();
        let mut picked = None;
        for (i, p) in STATUSES.iter().enumerate().filter(|_| tether >= 0.99) {
            let y = by + i as f32 * step;
            let row = if left { Rect::new(bx - 11.0 - 100.0 * open, y - step * 0.5, 22.0 + 100.0 * open, step) } else { Rect::new(bx - 10.0, y - step * 0.5, 22.0 + 100.0 * open, step) };
            let resp = self.ui.interact(ui::id2(ui::id("corner-status"), i as u64), row, CursorIcon::Hand);
            let sel = *p == me;
            let bloom = {
                let a = self.ui.anim(ui::id2(ui::id("corner-status-sel"), i as u64));
                (a.hover.omega, a.hover.zeta) = anim::PLAYFUL;
                a.hover.set(if sel { 1.0 } else { 0.0 });
                a.hover.update(dt);
                a.hover.pos
            };
            let r = (2.3 + 1.2 * bloom + 0.4 * resp.hover_t) * k.max(0.9);
            // do not disturb, chosen, is the darker, denser one
            let base = if *p == Presence::Dnd && sel { pal.soft } else { pal.ink };
            let col = ui::with_alpha(ui::mix(pal.soft, base, bloom.max(resp.hover_t)), 0.55 + 0.45 * bloom.clamp(0.0, 1.0));
            self.status_glyph(*p, bx, y, r, col);
            if open > 0.02 {
                let st = Style::new(Font::Regular, 12.5 * ts, ui::with_alpha(ui::mix(pal.text, pal.ink, resp.hover_t.max(if sel { 1.0 } else { 0.0 })), open));
                let name = if *p == Presence::Offline { "invisible" } else { p.label() };
                let tw = self.ui.measure(name, st);
                let lx = if left { bx - 14.0 - tw + (1.0 - open) * 6.0 } else { bx + 14.0 - (1.0 - open) * 6.0 };
                self.ui.label(name, lx, y - 8.0 * ts, st, TextFx::None);
            }
            if resp.clicked {
                picked = Some(*p);
            }
        }

        // ---- the volume of everything, a stalk in the grass beside the status dots
        if !fallen {
            let va = if ritual { 0.0 } else { tether.min(1.0) * fig.dim.pos.max(0.5) };
            self.volume_stalk(bx, by, left, va);
        }

        // ---- hovering the face or the side of the head shows what it does
        let mouth_bind = self.bind_of(0);
        let ears_bind = self.bind_of(1);
        if mouth.hover_t > 0.01 && !ritual {
            let (mx, my) = to(hx + at::MOUTH.0, hy + at::MOUTH.1);
            self.ui.circle(mx, my, 10.0 * k, ui::with_alpha(pal.ink, 0.05 * mouth.hover_t));
            self.ui.icon(bind_icon(mouth_bind, muted, deaf), mx - 18.0 * k, my, 11.0 * mouth.scale(), ui::with_alpha(pal.ink, mouth.hover_t));
        }
        if ears.hover_t > 0.01 {
            let (ex, ey) = to(hx + at::CUP.0, hy + at::CUP.1);
            self.ui.circle(ex, ey, 10.0 * k, ui::with_alpha(pal.ink, 0.05 * ears.hover_t));
            self.ui.icon(bind_icon(ears_bind, muted, deaf), ex + 6.0 * k, ey + 18.0 * k, 11.0 * ears.scale(), ui::with_alpha(pal.ink, ears.hover_t));
        }

        self.corner.fig = fig;

        // ---- using it
        for (part, resp, bind) in [(0u8, mouth, mouth_bind), (1u8, ears, ears_bind)] {
            if bind == Bind::PushToTalk {
                // hold the part to talk
                if resp.down && self.corner.held.is_none() {
                    self.corner.held = Some(part);
                    self.voice.ptt_down = true;
                }
                if self.corner.held == Some(part) && !resp.down {
                    self.corner.held = None;
                    self.voice.ptt_down = false;
                }
            } else if resp.clicked {
                self.use_bind(bind);
            }
            if resp.right_clicked {
                let (mx2, my2) = self.ui.mouse();
                self.overlay = Overlay::Bind(BindMenu { part, at: (mx2, my2), born: t, closing: None, sel_y: Spring::new(0.0, anim::BLOOM), sel_on: Spring::new(0.0, anim::HOVER) });
            }
        }
        // a click (not a hold) opens settings
        if cog.clicked && star_held_for < 0.35 {
            self.corner.gear.set(self.corner.gear.target + std::f32::consts::FRAC_PI_2);
            self.toggle_settings();
        }
        if (body.clicked && self.corner.carry.is_none()) || body.right_clicked {
            let (bx2, by2) = to(hx - 20.0, hy);
            self.overlay = Overlay::profile(self.store.me, (bx2 - 260.0, by2), t);
        }
        if let Some(p) = picked {
            self.set_presence(p);
        }
        if !still {
            self.ui.wants_frame |= (mouth.hover_t > 0.01 && mouth.hover_t < 0.99) || (ears.hover_t > 0.01 && ears.hover_t < 0.99);
        }
    }

    /// Draws a figure's dots with its small life: breath, a low hum online, a few dots
    /// rising along the body standing, the pool moving like water seated, the voice as a
    /// band of light climbing from the chest into the face.
    fn draw_body(&mut self, b: &Being, o: (f32, f32), k: f32, l: &Look) {
        let pal = self.ui.pal;
        let t = self.time;
        let still = self.still();
        let sat = b.sat(t);
        let stand = 1.0 - sat;
        let chest = at::CHEST_S + (at::CHEST_M - at::CHEST_S) * sat;
        let breath = if still { 0.0 } else { (t / 4.1 * TAU + b.phase).sin() };
        let hum = if still { 0.0 } else { l.hum * 0.3 * (t * 2.4 * TAU + b.phase).sin() };
        let head = b.head_at(t);
        let mx = if l.mirror { -1.0 } else { 1.0 };
        let glide = b.x.pos;
        // the voice: a band of light climbing from the chest into the face, again and again
        let wave_y = chest + (head.1 - 4.0 - chest) * (t * 2.2).fract();
        let pulse = (t * 9.0).sin();
        let spread = (1.0 - l.gather).max(0.0).powi(2);
        let gather_a = l.gather.clamp(0.0, 1.0);
        // now and then, standing, a look up toward the tree
        for (i, d) in b.body.dots.iter().enumerate() {
            let (mut x, mut y) = b.at(i, t);
            let mut a = d.b;
            let mut lit = 0.0f32;
            match d.class {
                Class::Torso | Class::Arm => {
                    let s = 1.0 + 0.012 * breath + 0.03 * l.level * pulse;
                    y = chest + (y - chest) * s;
                    x *= 1.0 + 0.02 * l.level * pulse;
                }
                c if c.is_head() => {
                    y -= 0.7 * (0.5 + 0.5 * breath) * stand;
                    // turning toward something: the face goes furthest, the head follows
                    let f = if c == Class::Face { 1.0 } else { 0.35 };
                    x += l.turn.0 * f;
                    y += l.turn.1 * f;
                }
                _ => {}
            }
            if l.level > 0.0 && !matches!(d.class, Class::Leg | Class::Arm) {
                let band = (-((y - wave_y) / 9.0).powi(2)).exp();
                lit += l.level * 0.8 * band;
                if d.class == Class::Face {
                    // the hollow of the face trembles with the voice
                    lit += l.level * 0.5;
                    x += l.level * 1.1 * (t * 47.0 + d.ph).sin();
                    y += l.level * 1.1 * (t * 53.0 + d.ph * 1.3).cos();
                }
            }
            if !still {
                x += 0.3 * (t * d.fq + d.ph).sin() + hum;
                y += 0.3 * (t * d.fq * 1.27 + d.ph * 1.9).cos();
                if d.class == Class::Leg && sat > 0.0 {
                    // seated, the pool moves like water
                    x += (t * 0.7 * d.fq + d.ph).sin() * 1.1 * sat;
                }
                if stand > 0.0 && d.drift > 0.93 && matches!(d.class, Class::Torso | Class::Leg | Class::Arm) {
                    // standing, a few dots rise along the body
                    let u = (t / (3.0 + 2.0 * d.fq) + d.ph / TAU).fract();
                    y -= 16.0 * u * stand;
                    a *= 1.0 - stand * (1.0 - (1.0 - u) * anim::smoothstep(0.0, 0.1, u));
                }
                let wv = anim::smoothstep(1.0 - l.stray - 0.02, 1.0 - l.stray + 0.02, d.drift);
                if wv > 0.0 && !d.class.is_head() {
                    // a few wander off lazily and come back as new
                    let u = (t / (6.0 + 4.0 * d.fq) + d.ph / TAU).fract();
                    x += d.j.0 * 12.0 * u * wv;
                    y += (d.j.1 * 6.0 - 5.0) * u * wv;
                    a *= 1.0 - wv * (1.0 - (1.0 - u) * anim::smoothstep(0.0, 0.1, u));
                }
            }
            // standing, the legs go into the grass (or into the dark without it)
            if d.class == Class::Leg {
                a *= anim::smoothstep(-2.0, -24.0, y).max(sat);
            }
            if d.class.is_head() {
                a *= 1.0 - 0.72 * l.cover;
            }
            x += d.j.0 * 40.0 * spread;
            y += d.j.1 * 30.0 * spread;
            let hn = (-y / 175.0).clamp(0.0, 1.0);
            // gathering out of a small galaxy of dust, from the feet up, the head last
            if let Some(fa) = l.form {
                let h1 = anim::hash01(i as u64 ^ 0xf0a);
                let arrive = 0.1 + hn * 0.55 + h1 * 0.08;
                let u = ((fa - arrive) / 0.32).clamp(0.0, 1.0);
                if u < 1.0 {
                    let h2 = anim::hash01(i as u64 ^ 0xf0b);
                    let th = fa * (5.0 + 3.0 * h2) + h1 * TAU;
                    let rr = (70.0 - 40.0 * (fa / arrive).clamp(0.0, 1.0)) * (0.55 + 0.45 * h2);
                    let (vx, vy) = (th.cos() * rr, -95.0 + th.sin() * rr * 0.22 + (h2 - 0.5) * 28.0);
                    let e = anim::ease_out_cubic(u);
                    let shiver = (1.0 - u) * 1.5;
                    x = vx + (x - vx) * e + (t * 61.0 + i as f32).sin() * shiver;
                    y = vy + (y - vy) * e + (t * 53.0 + i as f32).cos() * shiver;
                    a *= 0.55 + 0.45 * e;
                }
                self.ui.wants_frame = true;
            }
            // a hollow ghost: a thin scatter of its dots, see-through, still
            if l.hollow > 0.0 {
                let keep = anim::hash01(i as u64 ^ 0x6057) < 0.26 || matches!(d.class, Class::Face);
                a *= if keep { 1.0 - 0.62 * l.hollow } else { 1.0 - l.hollow };
            }
            // evaporating from the feet up into a grey mist that settles in the grass
            if l.evap > 0.0 {
                let thr = hn * 0.75 + anim::hash01(i as u64 ^ 0xe7a) * 0.25;
                let u = ((l.evap - thr) / 0.25).clamp(0.0, 1.0);
                if u > 0.0 {
                    x += d.j.0 * 10.0 * u;
                    y += u * u * (30.0 + 40.0 * (1.0 - hn));
                    a *= 1.0 - u;
                }
            }
            // sinking: every dot drops straight down into the grass, one a moment
            // after another, and is gone into the earth
            if l.sink > 0.0 {
                let wait = anim::hash01(i as u64 ^ 0x51c) * 0.3;
                let u = ((l.sink - wait) / 0.7).clamp(0.0, 1.0);
                y += u * u * 110.0;
                a *= 1.0 - anim::smoothstep(0.5, 1.0, u);
            }
            let sx = o.0 + (x * mx + glide) * k;
            let sy = o.1 + y * k;
            let col = if lit > 0.01 { ui::mix(pal.particle, pal.ink, lit.min(1.0)) } else { pal.particle };
            let col = if l.evap > 0.0 { ui::mix(col, pal.dim, (l.evap * 1.5).min(1.0)) } else { col };
            let col = if l.sink > 0.0 { ui::mix(col, pal.dim, (l.sink * 2.0).min(1.0)) } else { col };
            let alpha = (a * l.dim + lit * 0.3).min(1.0) * l.alpha * gather_a;
            if alpha > 0.004 {
                match l.texture {
                    1 => {
                        // grey shards: larger, jagged, each turned its own way (fewer of
                        // them, so it reads as armour rather than fog)
                        if i % 3 == 0 {
                            let h = anim::hash01(i as u64 ^ 0x5a4d);
                            let ang = h * TAU + if still { 0.0 } else { t * 0.05 * (h - 0.5) };
                            let r = d.r * k.max(0.9) * (2.0 + 1.6 * h);
                            let p = |q: f32, rr: f32| (sx + (ang + q).cos() * rr, sy + (ang + q).sin() * rr);
                            let shard = ui::with_alpha(ui::mix(col, pal.dim, 0.35 + 0.3 * h), (alpha * 1.1).min(1.0));
                            self.ui.tri(p(0.0, r * 1.4), p(2.3, r * 0.7), p(4.1, r * 0.9), shard);
                        }
                    }
                    2 => {
                        // a nebula: the dust a little dimmer, a slow glowing cloud inside
                        self.ui.circle(sx, sy, d.r * k.max(0.9), ui::with_alpha(col, alpha * 0.7));
                        if i % 11 == 0 && !matches!(d.class, Class::Leg) {
                            let h = anim::hash01(i as u64 ^ 0x4e8b);
                            let drift = if still { (0.0, 0.0) } else { ((t * 0.21 + h * 9.0).sin() * 5.0 * k, (t * 0.17 + h * 5.0).cos() * 4.0 * k) };
                            let tint = ui::mix(pal.soft, pal.ink, 0.5 + 0.5 * (t * 0.3 + h * 6.0).sin().abs());
                            self.ui.glow(sx + drift.0, sy + drift.1, (6.0 + 6.0 * h) * k.max(0.6), ui::with_alpha(tint, alpha * 0.09));
                        }
                    }
                    _ => self.ui.circle(sx, sy, d.r * k.max(0.9), ui::with_alpha(col, alpha)),
                }
            }
        }
    }

    /// The ring of leaves and vines around the figure (own units): (x, y, r, alpha, in
    /// front of the figure).
    fn ring_dots(&self, fig: &Figure, cx: f32, cy: f32, rx: f32, ry: f32, invisible: bool) -> Vec<(f32, f32, f32, f32, bool)> {
        let t = self.time;
        let still = self.still();
        let tilt: f32 = 0.08;
        let (tc, tsn) = (tilt.cos(), tilt.sin());
        let ring = |th: f32, r: f32| -> (f32, f32, f32) {
            let (c, s) = (th.cos(), th.sin());
            let (x, y) = (rx * r * c, ry * r * s);
            (cx + x * tc - y * tsn, cy + x * tsn + y * tc, s)
        };
        let mut out = Vec::with_capacity(320);
        for j in 0..RING_N {
            if !fig.strand[j] || (invisible && j % 2 == 1) {
                continue;
            }
            let a0 = j as f32 / RING_N as f32 * TAU;
            let wob = 1.0 + 0.05 * (a0 * 4.0 + if still { 0.0 } else { t * 0.6 }).sin();
            let (x, y, d) = ring(a0 + fig.orbit, wob);
            let front = d > 0.0;
            out.push((x, y, if front { 0.55 } else { 0.45 }, if front { 0.6 } else { 0.24 }, front));
        }
        for &(ang, len, wid, turn) in fig.leaves.iter() {
            let th = ang + fig.orbit;
            let (lx, ly, d) = ring(th, 1.0);
            let dir = (ry * th.cos()).atan2(-rx * th.sin()) + tilt + turn;
            let s = 0.78 + 0.22 * d;
            let (dc, dsn) = (dir.cos(), dir.sin());
            let front = d > 0.0;
            let a = if front { 0.72 } else { 0.3 };
            for i in 0..7 {
                let u = i as f32 / 6.0;
                let along = (u - 0.5) * len * s;
                let half = (u * PI).sin() * wid * 0.5 * s;
                for off in [-half, half] {
                    out.push((lx + dc * along - dsn * off, ly + dsn * along + dc * off, 0.5, a, front));
                }
                if (1..6).contains(&i) {
                    out.push((lx + dc * along, ly + dsn * along, 0.42, a * 0.8, front));
                }
            }
        }
        out
    }

    /// Do not disturb: a closed bubble of jagged white noise around the figure (own
    /// units), several strands thick, its noise changing many times a second.
    fn bubble_dots(&self, cx: f32, cy: f32, rx: f32, ry: f32) -> Vec<(f32, f32, f32, f32)> {
        let t = self.time;
        let tick = if self.still() { 0 } else { (t * 14.0).floor() as u64 };
        let n = 200;
        let mut out = Vec::with_capacity(n * 4);
        for pass in 0..4u64 {
            let off = pass as f32 * 0.31;
            for j in 0..n {
                let a = (j as f32 + off) / n as f32 * TAU + t * 0.05 * (pass as f32 - 1.5);
                let h = anim::hash01(j as u64 * 977 + tick * 31 + pass * 7919);
                let r = 1.0 + (h - 0.5) * 0.09 + (pass as f32 - 1.5) * 0.025;
                let (x, y) = (cx + rx * r * a.cos(), cy + ry * r * a.sin());
                // fading out where it meets the ground
                let a_ground = anim::smoothstep(2.0, -6.0, y);
                out.push((x, y, 0.5, (0.42 + 0.3 * h) * a_ground));
            }
        }
        out
    }

    /// A thread of dots between two points (screen): `sag` hangs it, `zig` makes it a
    /// rigid zig-zag; `count` fixes the number of dots (a tether that stretches and
    /// gathers like a soft band) or, when 0, spaces them evenly. `pulse` lights it.
    fn thread(&mut self, p0: (f32, f32), p1: (f32, f32), sag: f32, zig: f32, count: usize, alpha: f32, pulse: f32) {
        if alpha <= 0.01 {
            return;
        }
        let pal = self.ui.pal;
        let t = self.time;
        let still = self.still();
        let len = (p1.0 - p0.0).hypot(p1.1 - p0.1);
        if len < 1.0 {
            return;
        }
        let n = if count > 0 { count } else { ((len / 2.4) as usize).max(3) };
        let (nx, ny) = (-(p1.1 - p0.1) / len, (p1.0 - p0.0) / len);
        let (cx, cy) = ((p0.0 + p1.0) * 0.5, (p0.1 + p1.1) * 0.5 + sag * 2.0);
        for i in 0..=n {
            let u = i as f32 / n as f32;
            let v = 1.0 - u;
            let mut x = v * v * p0.0 + 2.0 * v * u * cx + u * u * p1.0;
            let mut y = v * v * p0.1 + 2.0 * v * u * cy + u * u * p1.1;
            let pin = (u * PI).sin();
            if zig > 0.0 {
                // sharp corners, held stiff
                let z = ((u * 4.0).fract() - 0.5).abs() * 4.0 - 1.0;
                x += nx * z * zig * pin.min(1.0).sqrt();
                y += ny * z * zig * pin.min(1.0).sqrt();
            } else if !still {
                let wv = 0.6 * (TAU * (u * 2.0 - t * 0.4)).sin() * pin;
                x += nx * wv;
                y += ny * wv;
            }
            let glow = if pulse > 0.0 { pulse * (0.5 + 0.5 * (t * 14.0 - u * 6.0).sin()) } else { 0.0 };
            self.ui.circle(x, y, 0.5 + 0.3 * glow, ui::with_alpha(ui::mix(pal.particle, pal.ink, glow), (alpha + 0.55 * glow).min(1.0)));
        }
    }

    /// In a game, the star becomes a tiny stippled controller.
    fn controller_glyph(&mut self, x: f32, y: f32, s: f32, col: ui::Color) {
        let n = 26;
        for i in 0..n {
            // a rounded body with two grips
            let a = i as f32 / n as f32 * TAU;
            let (cx, cy) = (a.cos() * 5.4, a.sin() * 2.6 + if a.sin() > 0.3 { a.cos().abs() * 1.6 } else { 0.0 });
            self.ui.circle(x + cx * s, y + cy * s, 0.55 * s.max(0.9), col);
        }
        // the cross on the left, two buttons on the right
        for (dx, dy) in [(-2.6f32, 0.0f32), (-3.6, 0.0), (-1.6, 0.0), (-2.6, -1.0), (-2.6, 1.0)] {
            self.ui.circle(x + dx * s, y + dy * s, 0.45 * s.max(0.9), col);
        }
        for (dx, dy) in [(2.2f32, -0.6f32), (3.3, 0.4)] {
            self.ui.circle(x + dx * s, y + dy * s, 0.6 * s.max(0.9), col);
        }
    }

    /// A line of text circling the star on a tilted ring, faint, the far side fainter.
    fn star_inscription(&mut self, line: &str, x: f32, y: f32, k: f32, alpha: f32) {
        let ts = self.ts();
        let st = crate::text::Style::new(crate::font::Font::Regular, 11.5 * ts, self.ui.pal.soft);
        let text: String = line.chars().take(48).collect();
        let l = crate::text::layout_plain(&mut self.ui.fonts, &text, st, f32::INFINITY, 14.0 * ts);
        let t = self.time;
        let still = self.still();
        let (rx, ry) = (34.0 * k.max(0.8), 9.0 * k.max(0.8));
        let span = l.w.max(1.0);
        // the ring as long as the text needs, turning slowly
        let turn = if still { 0.0 } else { t * 0.18 };
        let per = TAU * ((rx + ry) * 0.5);
        let stretch = (span / per).max(1.0);
        self.ui.text_ex(&l, 0.0, 0.0, alpha, TextFx::None, |g| {
            let mid = g.x + g.adv * 0.5;
            let a = turn + mid / span * TAU / stretch * (span / per).min(1.0) * stretch;
            let (px, py) = (x + rx * a.cos(), y + 2.0 + ry * a.sin());
            let front = 0.35 + 0.65 * (0.5 + 0.5 * a.sin());
            Some((px - mid, py - (g.y - g.size * 0.35), 1.0, front))
        });
        if !still {
            self.ui.wants_frame = true;
        }
    }

    /// The star (the settings wheel): two rings and eight short rays.
    /// Your own star, in the shape you chose: a star, a crescent moon, a jagged
    /// crystal or a flower that opens and closes slowly.
    fn my_star(&mut self, x: f32, y: f32, s: f32, spin: f32, col: ui::Color, t: f32) {
        match self.store.settings.star_shape {
            1 => {
                // a crescent: an arc of dots, thick in the middle, horns thinning out
                for i in 0..34 {
                    let u = i as f32 / 33.0;
                    let a = 2.3 + u * 3.9 + spin * 0.15;
                    let thick = (u * PI).sin();
                    for q in 0..3 {
                        let r = (5.5 - q as f32 * 1.1 * thick) * s;
                        self.ui.circle(x + a.cos() * r, y + a.sin() * r, 0.55 * s.max(0.9), col);
                    }
                }
            }
            2 => {
                // a crystal: a long jagged shard with two smaller ones at its foot
                for (dx, len, tilt) in [(0.0f32, 8.0f32, 0.0f32), (-2.6, 4.6, -0.5), (2.4, 5.2, 0.45)] {
                    let (ca, sa) = ((tilt + spin * 0.05).cos(), (tilt + spin * 0.05).sin());
                    let pts = [(0.0, -len), (1.6, -len * 0.35), (0.9, len * 0.45), (-1.1, len * 0.4), (-1.5, -len * 0.4)];
                    for k in 0..pts.len() {
                        let (a, b) = (pts[k], pts[(k + 1) % pts.len()]);
                        for j in 0..5 {
                            let u = j as f32 / 5.0;
                            let (px, py) = (a.0 + (b.0 - a.0) * u, a.1 + (b.1 - a.1) * u);
                            let (rx, ry) = (px * ca - py * sa, px * sa + py * ca);
                            self.ui.circle(x + (dx + rx) * s, y + ry * s, 0.5 * s.max(0.9), col);
                        }
                    }
                }
            }
            3 => {
                // a flower: petals that open and close, slowly
                let open = 0.75 + 0.25 * (t * 0.6).sin();
                for p in 0..6 {
                    let a = spin * 0.3 + p as f32 / 6.0 * TAU;
                    for j in 0..7 {
                        let u = j as f32 / 6.0;
                        let w = (u * PI).sin() * 1.6;
                        for side in [-1.0f32, 1.0] {
                            let r = (1.5 + 4.5 * u * open) * s;
                            let b = a + side * w * 0.12;
                            self.ui.circle(x + b.cos() * r, y + b.sin() * r, 0.5 * s.max(0.9), col);
                        }
                    }
                }
                self.ui.circle(x, y, 1.3 * s, col);
            }
            _ => self.star_glyph(x, y, s, spin, col),
        }
    }

    fn star_glyph(&mut self, x: f32, y: f32, s: f32, spin: f32, col: ui::Color) {
        self.ui.ring(x, y, 4.0 * s, 1.25, col);
        self.ui.ring(x, y, 1.5 * s, 1.0, col);
        for i in 0..8 {
            let a = spin + i as f32 / 8.0 * TAU;
            self.ui.line(x + a.cos() * 4.6 * s, y + a.sin() * 4.6 * s, x + a.cos() * 6.6 * s, y + a.sin() * 6.6 * s, 1.25, col);
        }
    }

    /// The same figure, larger, somewhere else (the profile page in settings): the same
    /// dots in the same pose, its star above it. Returns where its chest is (screen).
    pub(in crate::app) fn figure_portrait(&mut self, o: (f32, f32), k: f32, alpha: f32) -> (f32, f32) {
        let t = self.time;
        let me = self.store.me().presence;
        let fig = std::mem::replace(&mut self.corner.fig, Figure::placeholder());
        let look = Look {
            alpha,
            gather: 1.0,
            level: self.figure_level(),
            dim: fig.dim.pos,
            hum: if me == Presence::Online { 1.0 - fig.me.sat(t) } else { 0.0 },
            turn: (0.0, 0.0),
            form: None,
            hollow: 0.0,
            evap: 0.0,
            sink: 0.0,
            stray: fig.stray.pos,
            cover: 0.0,
            mirror: false,
            texture: self.store.settings.familiar_texture,
        };
        // drawn where it stands, without the glide over to a companion
        let glide = fig.me.x.pos;
        let o2 = (o.0 - glide * k, o.1);
        self.draw_body(&fig.me, o2, k, &look);
        let head = fig.me.head_at(t);
        let star = fig.me.star();
        let pal = self.ui.pal;
        if fig.me.pose() != Pose::Fallen {
            self.thread((o.0 + head.0 * k, o.1 + (head.1 - at::HEAD_R.1) * k), (o.0 + star.0 * k, o.1 + (star.1 + 7.0) * k), 0.0, 0.0, 8, 0.24 * alpha, 0.0);
        }
        self.my_star(o.0 + star.0 * k, o.1 + star.1 * k, k, self.corner.gear.pos, ui::with_alpha(pal.soft, alpha), t);
        let sat = fig.me.sat(t);
        let chest = at::CHEST_S + (at::CHEST_M - at::CHEST_S) * sat;
        self.corner.fig = fig;
        (o.0, o.1 + chest * k)
    }

    /// Someone else's figure, simply: seated or standing, still but for a little breath,
    /// its star above. Small ones draw every few dots. `solid` (0..1) is how settled they
    /// are in the place: a new member is sparse and see-through, a moderator dense, its
    /// star brighter and larger. `mist` (0..1) is a grey haze muffling them, `melt`
    /// (0..1) their dots sinking into the grass, `level` their voice.
    #[allow(clippy::too_many_arguments)]
    pub(in crate::app) fn other_figure(&mut self, user: Id, o: (f32, f32), k: f32, alpha: f32, seated: bool, solid: f32, mist: f32, melt: f32, level: f32) {
        if alpha <= 0.01 {
            return;
        }
        let pal = self.ui.pal;
        let t = self.time;
        let still = self.still();
        if !self.corner.bodies.contains_key(&user) {
            self.corner.bodies.insert(user, figure::build(anim::hash64(user ^ 0xf16e)));
        }
        let Some(body) = self.corner.bodies.get(&user) else { return };
        let stride = if k < 0.2 {
            4
        } else if k < 0.45 {
            2
        } else {
            1
        };
        let keep = 0.38 + 0.62 * solid.clamp(0.0, 1.0);
        let a_body = alpha * (0.5 + 0.5 * solid.clamp(0.0, 1.0)) * (1.0 - 0.45 * mist);
        let phase = anim::hash01(user) * TAU;
        let breath = if still { 0.0 } else { (t / 4.1 * TAU + phase).sin() };
        let mut dots: Vec<(f32, f32, f32, f32)> = Vec::with_capacity(body.dots.len() / stride + 1);
        for (i, d) in body.dots.iter().enumerate() {
            if i % stride != 0 || anim::hash01(i as u64 ^ user) > keep {
                continue;
            }
            let (mut x, mut y) = if seated { d.m } else { d.s };
            if d.class == Class::Leg && !seated {
                // standing among the leaves, the legs fade into them
                if y > -30.0 {
                    continue;
                }
            }
            y += breath * 0.5 * if d.class.is_head() { 1.0 } else { 0.4 };
            if level > 0.05 && d.class == Class::Face {
                x += level * 0.8 * (t * 47.0 + d.ph).sin();
            }
            // melting: the dots sink into the ground, the lower ones first
            let mut a = d.b * a_body;
            if melt > 0.0 {
                let u = (melt * 1.6 - (1.0 - (-y / 170.0).clamp(0.0, 1.0)) * 0.6).clamp(0.0, 1.0);
                y += u * u * 60.0;
                x += d.j.0 * 8.0 * u;
                a *= 1.0 - u;
            }
            if !still {
                x += 0.25 * (t * d.fq + d.ph).sin();
            }
            dots.push((o.0 + x * k, o.1 + y * k, d.r * k.max(0.8) * if stride > 1 { 1.25 } else { 1.0 }, a));
        }
        let r_min = 0.55;
        // small ones (among the leaves) a little brighter, so they read against them
        let col = if k < 0.3 { ui::mix(pal.particle, pal.ink, 0.45) } else { pal.particle };
        for (x, y, r, a) in dots {
            if a > 0.01 {
                self.ui.circle(x, y, r.max(r_min), ui::with_alpha(col, a));
            }
        }
        // its star, over the head: a moderator's is larger and brighter
        let head = if seated { at::HEAD_M } else { at::HEAD_S };
        let star = (head.0, head.1 - at::HEAD_R.1 - at::STAR_GAP);
        let sk = k * (0.8 + 0.45 * (solid - 0.6).max(0.0) / 0.4);
        let sa = alpha * (0.45 + 0.55 * solid.clamp(0.0, 1.0)) * (1.0 - melt) * (1.0 - 0.5 * mist);
        if sa > 0.01 && k > 0.12 {
            self.thread((o.0 + head.0 * k, o.1 + (head.1 - at::HEAD_R.1) * k), (o.0 + star.0 * k, o.1 + (star.1 + 7.0) * k), 0.0, 0.0, 6, 0.2 * sa, level);
            let spin = t * 0.2 + phase;
            self.star_glyph(o.0 + star.0 * k, o.1 + star.1 * k, sk, spin, ui::with_alpha(ui::mix(pal.soft, pal.ink, (solid - 0.6).max(0.0) * 2.5), sa));
        } else if sa > 0.01 {
            self.ui.circle(o.0 + star.0 * k, o.1 + star.1 * k, (1.2 * sk / k.max(0.01)).clamp(0.8, 1.6), ui::with_alpha(pal.ink, sa));
        }
        // a grey mist settles around a disruptive one, muffling them
        if mist > 0.01 {
            let n = (90.0 * mist) as usize;
            for j in 0..n {
                let h = anim::hash64(user ^ (j as u64) << 7);
                let ang = (h % 6283) as f32 / 1000.0 + if still { 0.0 } else { t * 0.15 };
                let rad = 0.5 + 0.5 * ((h >> 16) % 1000) as f32 / 1000.0;
                let cy = if seated { -60.0 } else { -110.0 };
                let (x, y) = (ang.cos() * 46.0 * rad, cy + ang.sin() * 70.0 * rad);
                self.ui.circle(o.0 + x * k, o.1 + y * k, 1.1 * k.max(0.8), ui::with_alpha(pal.dim, 0.35 * mist * alpha));
            }
            self.ui.glow(o.0, o.1 - 60.0 * k, 70.0 * k, ui::with_alpha(pal.dim, 0.12 * mist * alpha));
        }
    }

    /// Someone mentioned you: the figure looks over at the branch it happened on, and
    /// the star over its head flashes.
    /// The figure turns its head to watch a point on screen (for a moment, renewed
    /// while it is called).
    pub(in crate::app) fn figure_watch(&mut self, at: (f32, f32)) {
        self.corner.fig.glance = Some((at, self.time + 0.4));
    }

    pub(in crate::app) fn figure_alert(&mut self, ch: Id) {
        let t = self.time;
        self.corner.fig.flash_at = t;
        let target = self.branch_of_channel(ch).and_then(|b| self.lobe_of(b)).and_then(|li| {
            let l = self.tree.lobes.get(li)?;
            let (ox, oy, z) = self.tree_xf();
            Some((l.center.0 * z + ox, l.center.1 * z + oy))
        });
        if let Some(p) = target {
            self.corner.fig.glance = Some((p, t + 2.6));
        }
        self.ui.wants_frame = true;
    }

    /// Where the figure's star rests on screen.
    pub(in crate::app) fn figure_star_rest(&self) -> (f32, f32) {
        let place = self.corner_place();
        let f = &self.corner.fig;
        let head = f.me.head_at(self.time);
        (place.x + (f.me.x.pos + head.0) * place.k, place.y + (head.1 - at::HEAD_R.1 - at::STAR_GAP) * place.k)
    }

    /// The star flashes.
    pub(in crate::app) fn figure_flash(&mut self) {
        self.corner.fig.flash_at = self.time;
    }

    /// The figure's head on screen: its middle and its two radii (for what it wears).
    pub(in crate::app) fn figure_head(&self) -> (f32, f32, f32, f32) {
        let place = self.corner_place();
        let f = &self.corner.fig;
        let head = f.me.head_at(self.time);
        (place.x + (f.me.x.pos + head.0) * place.k, place.y + head.1 * place.k, at::HEAD_R.0 * place.k, at::HEAD_R.1 * place.k)
    }

    /// Where the figure's chest is on screen (a seed leaves from there).
    pub(in crate::app) fn figure_chest(&self) -> (f32, f32) {
        let place = self.corner_place();
        let f = &self.corner.fig;
        let sat = f.me.sat(self.time);
        let chest = at::CHEST_S + (at::CHEST_M - at::CHEST_S) * sat;
        (place.x + f.me.x.pos * place.k, place.y + chest * place.k)
    }

    /// The top of the figure (its star), so notes can rise above it.
    pub(super) fn figure_top(&self, place: &Place) -> f32 {
        let s = self.corner.fig.me.star();
        place.y + (s.1 - 12.0) * place.k
    }

    /// The left end of the figure (or of the one seated beside it), for the call chip.
    pub(super) fn figure_left(&self, place: &Place) -> f32 {
        let f = &self.corner.fig;
        let sat = f.me.sat(self.time);
        let mine = f.me.x.pos - 22.0 - (at::POOL - 22.0) * sat;
        // and clear of the tall grass where it stands
        let edge = if f.pair.is_some() { mine.min(PAIR_THEM - at::POOL) } else { mine.min(-42.0) };
        place.x + edge * place.k
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sitting_down_and_standing_up_travel() {
        let mut b = Being::new(3);
        let n = b.body.dots.len();
        // settled standing: every dot where it stands
        assert!((0..n).all(|i| b.at(i, 10.0) == b.body.dots[i].s));
        b.go(Pose::Sit, 10.0, false);
        // a moment in, the dots are on their way, not jumped
        let mid: Vec<(f32, f32)> = (0..n).map(|i| b.at(i, 10.2)).collect();
        let moved = (0..n).filter(|&i| mid[i] != b.body.dots[i].s && mid[i] != b.body.dots[i].m).count();
        assert!(moved > n * 9 / 10, "{moved} of {n} on their way");
        // the head keeps its shape on the way: all head dots move together
        let heads: Vec<usize> = (0..n).filter(|&i| b.body.dots[i].class.is_head()).collect();
        let d0 = (mid[heads[0]].1 - b.body.dots[heads[0]].s.1, 0.0);
        for &i in heads.iter() {
            let dy = mid[i].1 - b.body.dots[i].s.1;
            assert!((dy - d0.0).abs() < 2.5, "head dot moved {dy} not {}", d0.0);
        }
        // settled seated
        assert!((0..n).all(|i| b.at(i, 13.0) == b.body.dots[i].m));
        // standing up overshoots: the head goes higher than it rests, then settles
        b.go(Pose::Stand, 20.0, false);
        let peak = (0..60).map(|s| b.head_at(20.0 + s as f32 * 0.02).1).fold(f32::MAX, f32::min);
        assert!(peak < at::HEAD_S.1 - 8.0, "peak {peak}");
        assert!((b.head_at(23.0).1 - at::HEAD_S.1).abs() < 1e-3);
        // invisible: everything ends on the ground
        b.go(Pose::Fallen, 30.0, false);
        assert!((0..n).all(|i| b.at(i, 33.0).1 > -4.0));
    }
}
