//! Quitting by felling the tree. There is no quit button inside the world: a small
//! dark notch is cut into the foot of the trunk, where it meets the grass. Bring the
//! pointer down near it (the bottom of the window, by the trunk) and the wind dies
//! down while a cloud of grey dust gathers at the pointer and forms a heavy pickaxe:
//! a handle of dark grey dots and a dense, glowing white crescent for a head, with
//! "hold to fell the tree" trembling beside it. Press and hold and it draws back with
//! a spring's tension; let go (or keep holding for a second) and it swings forward
//! into the notch. A quick click at the foot opens the roots instead.
//!
//! The strike shakes the screen; a ring of white dust blows out over the grass, a deep
//! crack and a metallic ring sound, and a glowing fissure runs up the trunk like
//! lightning. The tree leans to the right, slowly at first, then falls; its roots tear
//! loose and snap, flinging dirt, the threads to the figure snap, and the falling
//! crown's shadow sweeps over the figure. When it hits the ground it shatters into
//! dots, the break racing back up the trunk, and every name and line on the screen
//! comes apart into falling ash. The figure bows its head, its star flickers out, and
//! it sinks down into the grass.
//!
//! A moment of silence while the dust snows down; then a wind sweeps it all off to the
//! right, leaving the dark and the stars. The pickaxe is the last thing: it drops,
//! comes apart, and the window fades out and closes.
//!
//! Escape while it is drawn back lets it go slack. The fell bind plays the whole thing
//! by itself: the pickaxe drops out of the dark, is carried to the root and swings.
//!
//! The strike sends a shock up the trunk. As it passes each name on the screen the
//! name loses hold: its letters break into their own dots and sift straight down, and
//! the line to the tree snaps in two, both ends whipping back before they turn to
//! dust. By the time the crown reaches the ground everything is already falling.

use super::{App, Fx, FxKind, LabelSnap, Overlay, View};
use crate::anim;
use crate::font::Font;
use crate::platform::{CursorIcon, Host, Key};
use crate::text::Style;
use crate::ui::{self, Rect};
use std::sync::OnceLock;

const PI: f32 = std::f32::consts::PI;
const TAU: f32 = std::f32::consts::TAU;

/// Shorter than this, a press at the foot is a click (the roots), never a swing.
const QUICK: f32 = 0.3;
/// Held this long, the drawn pickaxe swings by itself.
const PULL: f32 = 1.0;
/// The pickaxe at rest in the hand, and the swing from drawn back into the notch.
const REST_ANG: f32 = -0.45;
const SWING_DRAWN: f32 = 0.24;
const SUMMON_G: f32 = 2600.0;
/// The swing: winding up overhead, then down.
const SWING: (f32, f32) = (0.42, 0.15);
const STRUCK: f32 = 0.6;
const FALL: f32 = 2.1;
const SHATTER: f32 = 1.2;
const HUSH: f32 = 1.0;
const SWEEP: f32 = 1.2;
/// The pickaxe coming apart, then the window fading.
const FADE: (f32, f32) = (0.7, 0.5);
const CANCEL: f32 = 0.7;
const LEAN_END: f32 = PI * 0.5 - 0.05;
const WIND_UP: f32 = -1.35;
const HIT_ANGLE: f32 = 1.15;
/// The pickaxe, in its own units: the grip at the origin, the handle up along -y.
const HANDLE: f32 = 66.0;
/// The point of the head that strikes (its right end).
const TIP: (f32, f32) = (34.0, -HANDLE - 4.0 + 9.0);
/// It bites into the trunk this far above the grass, so the head stays in sight.
const STRIKE_UP: f32 = 27.0;
/// How fast the shock from the strike climbs (px a second), and how long the halves
/// of a snapped line whip back before they turn to dust.
const SHOCK_V: f32 = 1350.0;
const RECOIL: f32 = 0.34;

#[derive(Clone, Copy, PartialEq, PartialOrd, Debug)]
pub enum Stage {
    /// Dropping out of the dark into the hand.
    Summon,
    /// In the hand.
    Held,
    /// Winding up and coming down.
    Swing,
    /// Struck: the crack runs up the trunk.
    Struck,
    /// Leaning, then falling.
    Fall,
    /// Down: everything breaks into dots.
    Shatter,
    /// Silence, the dust snowing down.
    Hush,
    /// A wind sweeps it all away.
    Sweep,
    /// The pickaxe comes apart and the window fades out.
    Fade,
    /// Put down before the swing: it drops and crumbles.
    Cancel,
}

/// A name the shock will reach: when, and how far it has come apart.
struct Break {
    snap: LabelSnap,
    at: f32,
    /// Where along its line it snaps (0 at the name, 1 at the tree).
    cut: f32,
    letters_gone: bool,
    line_gone: bool,
}

struct Root {
    /// Where it grips the soil (screen), where it leaves the trunk (screen, upright),
    /// and when it snapped (from where).
    anchor: (f32, f32),
    attach: (f32, f32),
    snapped: Option<(f32, (f32, f32))>,
}

pub struct Fell {
    stage: Stage,
    /// When this stage began.
    at: f32,
    grip: (f32, f32),
    ang: f32,
    from: ((f32, f32), f32),
    drop_y: f32,
    /// The foot of the trunk, on screen.
    base: (f32, f32),
    /// The crack up the trunk (offsets from the foot, upright).
    crack: Vec<(f32, f32)>,
    roots: Vec<Root>,
    /// Played by itself (the fell bind).
    auto: bool,
    hummed: bool,
    /// The names coming apart after the strike.
    breaks: Vec<Break>,
    /// How near the head is to the foot while carried (0..1, smoothed).
    near: f32,
    was_near: bool,
    /// When the pickaxe bit (the shock climbs from there).
    struck_at: Option<f32>,
    /// Already drawn back in the hand: the swing goes straight for the notch.
    drawn: bool,
}

/// How far the tree leans at time `t` (radians, to the right).
fn lean_at(f: &Fell, t: f32) -> f32 {
    let age = t - f.at;
    match f.stage {
        Stage::Fall => {
            let u = (age / FALL).clamp(0.0, 1.0);
            // fighting gravity at first, then nothing stops it
            let wobble = if age < 0.7 { 0.025 * (age * 11.0).sin() * (1.0 - age / 0.7) } else { 0.0 };
            LEAN_END * u * u * u + wobble.max(-0.01)
        }
        s if s >= Stage::Shatter && s != Stage::Cancel => LEAN_END,
        _ => 0.0,
    }
}

fn rot((x, y): (f32, f32), a: f32) -> (f32, f32) {
    let (c, s) = (a.cos(), a.sin());
    (x * c - y * s, x * s + y * c)
}

/// The pickaxe as dots (x, y, how much light catches it).
fn axe_shape() -> &'static [(f32, f32, f32, bool)] {
    static S: OnceLock<Vec<(f32, f32, f32, bool)>> = OnceLock::new();
    S.get_or_init(|| {
        let mut rng = anim::Rng::new(0xa7e5);
        let mut v = Vec::with_capacity(600);
        // the handle: a shaft tapering a little toward the head, wrapped near the grip
        let mut y = 4.0;
        while y > -HANDLE - 2.0 {
            let up = (-y / HANDLE).clamp(0.0, 1.0);
            let wdt = 3.0 - 0.8 * up;
            let wrap = y > -16.0 && ((y * 0.9).sin() > 0.3);
            for k in 0..3 {
                let x = (k as f32 - 1.0) * wdt * 0.55 + rng.range(-0.25, 0.25);
                v.push((
                    x,
                    y + rng.range(-0.35, 0.35),
                    if k == 0 {
                        0.55
                    } else if wrap {
                        0.35
                    } else {
                        0.08
                    },
                    false,
                ));
            }
            y -= 1.5;
        }
        // the head: a crescent across the top, thick in the middle, drawn out to two
        // points that curve down
        for i in 0..110 {
            let u = i as f32 / 109.0 * 2.0 - 1.0;
            let x = u * 34.0;
            let yc = -HANDLE - 4.0 + 9.0 * u * u;
            let thick = 7.5 * (1.0 - u.abs()).powf(0.65) + 0.7;
            let n = (thick / 1.15) as usize + 1;
            for k in 0..n {
                let o = (k as f32 / n as f32 - 0.5) * thick;
                v.push((
                    x + rng.range(-0.25, 0.25),
                    yc + o,
                    if k == 0 {
                        0.9
                    } else if k + 1 == n {
                        0.25
                    } else {
                        0.06
                    },
                    true,
                ));
            }
        }
        v
    })
}

impl App {
    /// The fell bind: the whole felling plays by itself, then Yui closes.
    pub(super) fn fell_by_key(&mut self) {
        if self.fell.is_none() && self.awake() {
            self.go(View::Home);
            self.fell_start(true);
        }
    }

    fn fell_start(&mut self, auto: bool) {
        let t = self.time;
        let (ox, oy, z) = self.tree_xf();
        let base = (ox, oy);
        let (mx, my) = if auto { (base.0 - 150.0, base.1 - 150.0) } else { self.ui.mouse() };
        self.overlay = Overlay::None;
        // the roots: a few on each side, gripping the soil near the foot
        let mut roots = Vec::new();
        for i in 0..8 {
            let side = if i % 2 == 0 { -1.0 } else { 1.0 };
            let reach = 16.0 + 7.0 * i as f32;
            roots.push(Root { anchor: (base.0 + side * reach, base.1 + 1.0 + (i % 3) as f32), attach: (side * (2.0 + 0.5 * i as f32), -3.0 - 1.4 * i as f32), snapped: None });
        }
        // the crack climbs the trunk, zigzagging, up to where the crown begins
        let top = self.tree.particles.iter().filter(|p| p.c > 0.5).map(|p| p.y).fold(0.0f32, f32::min) * z;
        let height = (-top * 0.75).clamp(60.0, 420.0);
        let mut rng = anim::Rng::new((t * 1000.0) as u64 ^ 0xc4ac);
        let mut crack = vec![(0.0, -STRIKE_UP + 2.0)];
        let mut y = -STRIKE_UP + 2.0;
        let mut side = 1.0;
        while y > -height {
            y -= rng.range(7.0, 14.0);
            side = -side;
            crack.push((side * rng.range(1.0, 4.0), y));
        }
        self.fell = Some(Fell {
            stage: Stage::Summon,
            at: t,
            grip: (mx, my),
            ang: -0.45,
            from: ((mx, my), -0.45),
            drop_y: my - 200.0,
            base,
            crack,
            roots,
            auto,
            hummed: false,
            breaks: Vec::new(),
            near: 0.0,
            was_near: false,
            struck_at: None,
            drawn: false,
        });
        self.fell_press = None;
    }

    /// The shock from the strike has reached this name: it is not drawn any more.
    pub(super) fn fell_broke(&self, id: u64) -> bool {
        self.fell.as_ref().map_or(false, |f| f.breaks.iter().any(|b| b.snap.id == id && self.time >= b.at))
    }

    /// Past the swing (or before it, in hand): the world is busy being felled.
    pub(super) fn fell_busy(&self) -> bool {
        self.fell.as_ref().map_or(false, |f| f.stage >= Stage::Swing && f.stage != Stage::Cancel)
    }

    /// The tree has shattered: only the figure (and the dust) is left.
    pub(super) fn fell_dead(&self) -> bool {
        self.fell.as_ref().map_or(false, |f| f.stage >= Stage::Shatter && f.stage != Stage::Cancel)
    }

    fn fell_age(&self) -> f32 {
        self.fell.as_ref().map_or(0.0, |f| self.time - f.at)
    }

    /// How far the tree leans (radians, to the right).
    fn fell_lean(&self) -> f32 {
        self.fell.as_ref().map_or(0.0, |f| lean_at(f, self.time))
    }

    /// How far the tree has gone over while it falls (0 upright, 1 down), 0 otherwise.
    pub(super) fn fell_progress(&self) -> f32 {
        match self.fell.as_ref() {
            Some(f) if f.stage == Stage::Fall => (lean_at(f, self.time) / LEAN_END).clamp(0.0, 1.0),
            _ => 0.0,
        }
    }

    /// A point on the tree (on screen, as it stands) while the tree falls: where it is
    /// now, and how fast it is speeding up (px/s², for what hangs from it).
    pub(super) fn fell_hang(&self, x: f32, y: f32) -> ((f32, f32), (f32, f32)) {
        let Some(f) = self.fell.as_ref().filter(|f| f.stage == Stage::Fall) else { return ((x, y), (0.0, 0.0)) };
        let age = self.time - f.at;
        let u = (age / FALL).clamp(0.0, 1.0);
        let lean = lean_at(f, self.time);
        let (v, a) = if age < FALL { (3.0 * LEAN_END * u * u / FALL, 6.0 * LEAN_END * u / (FALL * FALL)) } else { (0.0, 0.0) };
        let p = f.base;
        let r = rot((x - p.0, y - p.1), lean);
        // turning about the foot: a = lean'' * perp(r) - lean'^2 * r
        let acc = (a * -r.1 - v * v * r.0, a * r.0 - v * v * r.1);
        ((p.0 + r.0, p.1 + r.1), acc)
    }

    /// When the shock from the strike reaches a point on the screen (None before the
    /// strike): lanterns and stars on the tree come apart then, like the names.
    pub(super) fn fell_shock_at(&self, x: f32, y: f32) -> Option<f32> {
        let f = self.fell.as_ref()?;
        let at = f.struck_at?;
        let origin = (f.base.0, f.base.1 - STRIKE_UP);
        Some(at + 0.06 + (origin.1 - y).max(0.0) / SHOCK_V + (x - origin.0).abs() / (SHOCK_V * 2.4))
    }

    /// How visible the tree is while it is being felled (0 once it has shattered).
    pub(super) fn fell_tree_alpha(&self) -> f32 {
        match self.fell.as_ref().map(|f| f.stage) {
            Some(Stage::Shatter) => 1.0 - anim::smoothstep(0.0, 0.18, self.fell_age()),
            Some(s) if s > Stage::Shatter && s != Stage::Cancel => 0.0,
            _ => 1.0,
        }
    }

    /// The grass is swept away with the dust.
    pub(super) fn fell_grass(&self) -> f32 {
        match self.fell.as_ref().map(|f| f.stage) {
            Some(Stage::Sweep) => 1.0 - anim::smoothstep(0.1, SWEEP, self.fell_age()),
            Some(Stage::Fade) => 0.0,
            _ => 1.0,
        }
    }

    /// The tree holds its breath while the pickaxe is near (0..1).
    pub(super) fn fell_still(&self) -> f32 {
        // (before any felling: the wind dies down while the pickaxe gathers in the hand)
        let Some(f) = self.fell.as_ref() else { return self.fell_glow.pos.clamp(0.0, 1.0) * 0.9 };
        match f.stage {
            Stage::Summon | Stage::Cancel => 0.0,
            Stage::Held => anim::smoothstep(0.0, 0.6, self.time - f.at),
            _ => 1.0,
        }
    }

    /// For the tree shader: lean angle, pivot (world), how far the leaves pull in.
    pub(super) fn fell_params(&self) -> [f32; 4] {
        let pull = match self.fell.as_ref().map(|f| f.stage) {
            Some(Stage::Held) => anim::smoothstep(0.0, 0.8, self.fell_age()),
            Some(Stage::Summon) | Some(Stage::Cancel) | None => 0.0,
            _ => 1.0,
        };
        [self.fell_lean(), 0.0, 0.0, pull]
    }

    /// The screen shaking from the strike (and the landing), in logical px.
    pub(super) fn fell_shake(&self) -> (f32, f32) {
        let Some(f) = self.fell.as_ref() else { return (0.0, 0.0) };
        if self.motion() <= 0.0 || self.store.settings.reduced_motion {
            return (0.0, 0.0);
        }
        let age = self.time - f.at;
        let amp = match f.stage {
            Stage::Struck => 15.0 * (-7.0 * age).exp(),
            Stage::Shatter => 9.0 * (-8.0 * age).exp(),
            _ => 0.0,
        };
        if amp < 0.2 {
            return (0.0, 0.0);
        }
        let k = (self.time * 60.0) as u64;
        ((anim::hash01(k ^ 0x5a) - 0.5) * 2.0 * amp, (anim::hash01(k ^ 0x3c7) - 0.5) * 2.0 * amp)
    }

    /// The figure's part: it turns to watch, its threads snap when the tree goes, and
    /// when it shatters it bows, its star flickers out and it sinks into the grass.
    pub(super) fn fell_rite(&self) -> Option<super::ceremony::FigRite> {
        let f = self.fell.as_ref()?;
        let age = self.time - f.at;
        match f.stage {
            Stage::Fall => Some(super::ceremony::FigRite { tether: 0.0, ..Default::default() }),
            Stage::Shatter => Some(super::ceremony::FigRite {
                tether: 0.0,
                slump: anim::smoothstep(0.0, 0.45, age),
                flicker: if age < 0.55 { 1.0 - age / 0.55 } else { 0.0 },
                husk: anim::smoothstep(0.2, 0.6, age),
                crumble: anim::smoothstep(0.45, 0.9, age),
                sink: anim::smoothstep(0.35, 1.2, age),
                ..Default::default()
            }),
            s if s > Stage::Shatter && s != Stage::Cancel => Some(super::ceremony::FigRite { absent: true, ..Default::default() }),
            _ => None,
        }
    }

    /// Every frame, last: the glow at the foot, the pickaxe, and the felling itself.
    pub(super) fn fell_ui(&mut self, host: &mut dyn Host) {
        let t = self.time;
        let dt = self.ui.dt.min(0.05);
        let still = self.motion() <= 0.0 || self.store.settings.reduced_motion;
        let pal = self.ui.pal;
        let (w, h) = self.logical();
        let Some(mut f) = self.fell.take() else {
            self.fell_before(host);
            return;
        };
        let age = t - f.at;
        let (mx, my) = self.ui.mouse();
        let base = f.base;
        let hit_grip = {
            let tip = rot(TIP, HIT_ANGLE);
            (base.0 - tip.0, base.1 - STRIKE_UP - tip.1)
        };
        let mut next: Option<Stage> = None;
        let mut apart = 0.0f32;
        let mut axe_alpha = 1.0f32;
        match f.stage {
            Stage::Summon => {
                if !f.auto {
                    f.grip.0 += (mx - f.grip.0) * (1.0 - (-20.0 * dt).exp());
                }
                let target = if f.auto { f.grip.1 } else { my };
                let y = f.drop_y + 0.5 * SUMMON_G * age * age;
                f.ang = -0.45 + 0.08 * (age * 9.0).sin();
                if y >= target || still {
                    f.grip.1 = target;
                    next = Some(Stage::Held);
                    // it lands in the hand: a heavy thud and a puff of dust
                    for j in 0..18 {
                        let a = j as f32 / 18.0 * TAU;
                        self.fx.push(Fx { x: f.grip.0, y: f.grip.1 - 30.0, vx: a.cos() * 60.0, vy: a.sin() * 30.0, life: 0.0, max: 0.45, size: 0.6, bright: 0.6, kind: FxKind::Burst });
                    }
                } else {
                    f.grip.1 = y;
                }
            }
            Stage::Held => {
                if !f.hummed {
                    f.hummed = true;
                }
                let (gx, gy) = if f.auto {
                    // carried to the root by itself
                    let u = anim::ease_in_out((age / 0.8).min(1.0));
                    (f.from.0 .0 + (hit_grip.0 - 40.0 - f.from.0 .0) * u, f.from.0 .1 + (hit_grip.1 - 30.0 - f.from.0 .1) * u)
                } else {
                    (mx, my)
                };
                let k = 1.0 - (-16.0 * dt).exp();
                let vx = (gx - f.grip.0) * k / dt.max(1e-3);
                f.grip.0 += (gx - f.grip.0) * k;
                f.grip.1 += (gy - f.grip.1) * k;
                // heavy: it leans with the motion and settles back
                let lean = (-0.45 + (vx * 0.0006).clamp(-0.5, 0.5)).clamp(-1.1, 0.3);
                f.ang += (lean - f.ang) * (1.0 - (-8.0 * dt).exp());
                // the figure turns to watch
                self.figure_watch((base.0, base.1 - 40.0));
                // close enough to swing from? (the head near the foot, or the hand)
                let head = rot(TIP, f.ang);
                let (hx, hy) = (f.grip.0 + head.0, f.grip.1 + head.1);
                let dh = (hx - base.0).hypot(hy - base.1);
                let dg = (f.grip.0 - base.0).hypot(f.grip.1 - base.1);
                let near = dh < 150.0 || dg < 190.0;
                let warm = (1.0 - ((dh - 150.0) / 260.0).clamp(0.0, 1.0)).max(1.0 - ((dg - 190.0) / 300.0).clamp(0.0, 1.0));
                f.near += ((if near { 1.0 } else { warm * 0.6 }) - f.near) * (1.0 - (-10.0 * dt).exp());
                if near && !f.was_near && !still {
                    // it glints: close enough
                    self.ui.glow(hx, hy, 14.0, ui::with_alpha(pal.ink, 0.5));
                }
                f.was_near = near;
                let released = if f.auto { age > 0.85 } else { !self.ui.input.down[0] };
                if released {
                    next = Some(if near || f.auto { Stage::Swing } else { Stage::Cancel });
                }
                if self.ui.input.take_key(Key::Escape) {
                    next = Some(Stage::Cancel);
                }
            }
            Stage::Swing => {
                self.figure_watch((base.0, base.1 - 40.0));
                let (g0, a0) = f.from;
                // raised overhead, the head up and back over the shoulder
                let raised = (base.0 - 125.0, base.1 - 150.0);
                let wind = if f.drawn { 0.0 } else { SWING.0 };
                if age < wind && !still {
                    // up and back, slow and deliberate
                    let k = anim::ease_in_out(age / SWING.0);
                    f.grip = (g0.0 + (raised.0 - g0.0) * k, g0.1 + (raised.1 - g0.1) * k);
                    f.ang = a0 + (WIND_UP - a0) * k;
                } else {
                    // and over and down onto the root, faster and faster
                    let (start, a_start, dur) = if f.drawn { (g0, a0, SWING_DRAWN) } else { (raised, WIND_UP, SWING.1) };
                    let u = if still { 1.0 } else { ((age - wind) / dur).min(1.0) };
                    let e = u * u;
                    f.grip = (start.0 + (hit_grip.0 - start.0) * e, start.1 + (hit_grip.1 - start.1) * e);
                    f.ang = a_start + (HIT_ANGLE - a_start) * e;
                    if u >= 1.0 {
                        next = Some(Stage::Struck);
                        self.fell_strike((base.0, base.1 - STRIKE_UP + 4.0));
                        f.struck_at = Some(t);
                        // the shock will reach every name in turn, the nearest first
                        let origin = (base.0, base.1 - STRIKE_UP);
                        let mut rng = anim::Rng::new((t * 1000.0) as u64 ^ 0x5b0c);
                        f.breaks = self
                            .last_labels
                            .iter()
                            .map(|snap| {
                                let (_, _, x1, ay) = snap.line;
                                let up = (origin.1 - ay).max(0.0);
                                let side = (x1 - origin.0).abs();
                                let delay = if still { 0.0 } else { 0.06 + up / SHOCK_V + side / (SHOCK_V * 2.4) };
                                Break { snap: snap.clone(), at: t + delay, cut: rng.range(0.45, 0.75), letters_gone: false, line_gone: false }
                            })
                            .collect();
                    }
                }
            }
            Stage::Struck => {
                f.grip = hit_grip;
                f.ang = HIT_ANGLE;
                if age >= STRUCK || still {
                    next = Some(Stage::Fall);
                    // the roots tear: dirt flung up
                    let mut rng = anim::Rng::new((t * 1000.0) as u64 ^ 0xd127);
                    for _ in 0..50 {
                        self.fx.push(Fx {
                            x: base.0 + rng.range(-40.0, 40.0),
                            y: base.1,
                            vx: rng.range(-80.0, 160.0),
                            vy: rng.range(-160.0, -40.0),
                            life: 0.0,
                            max: rng.range(0.5, 0.9),
                            size: rng.range(0.5, 0.9),
                            bright: 0.45,
                            kind: FxKind::Burst,
                        });
                    }
                }
            }
            Stage::Fall => {
                if age >= FALL || still {
                    next = Some(Stage::Shatter);
                    self.fell_shatter();
                }
            }
            Stage::Shatter => {
                if age >= SHATTER || still {
                    next = Some(Stage::Hush);
                }
            }
            Stage::Hush => {
                if age >= HUSH || still {
                    next = Some(Stage::Sweep);
                }
            }
            Stage::Sweep => {
                // a wind from the left catches the dust and blows it off to the right
                let front = -60.0 + (w + 160.0) * (age / (SWEEP * 0.6)).min(1.0);
                for p in self.fx.iter_mut() {
                    if p.x < front {
                        p.vx += 2400.0 * dt;
                        p.vy -= 30.0 * dt;
                    }
                }
                if age >= SWEEP || still {
                    next = Some(Stage::Fade);
                }
            }
            Stage::Fade => {
                // the last thing: the pickaxe drops, comes apart; then the window goes
                let u = (age / FADE.0).min(1.0);
                f.grip.1 = hit_grip.1 + 0.5 * 900.0 * (age.min(0.25)).powi(2);
                f.ang = HIT_ANGLE + 0.5 * (age.min(0.25) / 0.25);
                apart = anim::smoothstep(0.2, 1.0, u);
                let k = ((age - FADE.0) / FADE.1).clamp(0.0, 1.0);
                host.set_opacity(1.0 - k);
                if k >= 1.0 || still {
                    self.fx.clear();
                    self.quit = true;
                }
            }
            Stage::Cancel => {
                // put down: it drops and crumbles, and the world breathes again
                f.grip.1 += 0.5 * 2000.0 * dt * age.max(0.05);
                apart = anim::smoothstep(0.15, CANCEL, age);
                axe_alpha = 1.0 - anim::smoothstep(0.4, CANCEL, age);
                if age >= CANCEL || still {
                    self.ui.wants_frame = true;
                    return;
                }
            }
        }
        if let Some(s) = next {
            f.stage = s;
            f.at = t;
            f.from = (f.grip, f.ang);
        }
        let age = t - f.at;
        // (self.fell is taken while this runs: the lean comes from f itself)
        let lean = lean_at(&f, t);
        let pivot = (base.0, base.1);
        // ---- the crack, glowing up the trunk (it leans with the tree)
        if matches!(f.stage, Stage::Struck | Stage::Fall) {
            let climb = if f.stage == Stage::Struck { anim::smoothstep(0.0, 0.3, age) } else { 1.0 };
            let n = ((f.crack.len() as f32) * climb).ceil() as usize;
            let glow_a = if f.stage == Stage::Fall { 1.0 - 0.5 * (age / FALL) } else { 1.0 };
            for i in 1..n.min(f.crack.len()) {
                let (a, b) = (rot(f.crack[i - 1], lean), rot(f.crack[i], lean));
                let (ax, ay, bx, by) = (pivot.0 + a.0, pivot.1 + a.1, pivot.0 + b.0, pivot.1 + b.1);
                self.ui.line(ax, ay, bx, by, 1.4, ui::with_alpha(pal.ink, 0.95 * glow_a));
                self.ui.glow(bx, by, 10.0, ui::with_alpha(pal.ink, 0.12 * glow_a));
            }
        }
        // ---- the roots: stretched as it leans, snapping one by one, flicking back
        if matches!(f.stage, Stage::Struck | Stage::Fall) {
            let mut rng = anim::Rng::new((t * 1000.0) as u64 ^ 0x7007);
            for r in f.roots.iter_mut() {
                let at = rot(r.attach, lean);
                let tree_end = (pivot.0 + at.0, pivot.1 + at.1);
                match r.snapped {
                    None => {
                        let rest = (r.attach.0 + pivot.0 - r.anchor.0).hypot(r.attach.1 + pivot.1 - r.anchor.1).max(1.0);
                        let len = (tree_end.0 - r.anchor.0).hypot(tree_end.1 - r.anchor.1);
                        if len > rest * 1.9 + 6.0 {
                            r.snapped = Some((t, tree_end));
                            for _ in 0..6 {
                                self.fx.push(Fx {
                                    x: r.anchor.0,
                                    y: r.anchor.1,
                                    vx: rng.range(-70.0, 70.0),
                                    vy: rng.range(-140.0, -50.0),
                                    life: 0.0,
                                    max: 0.6,
                                    size: 0.6,
                                    bright: 0.45,
                                    kind: FxKind::Burst,
                                });
                            }
                        }
                        let stretch = (len / rest - 1.0).clamp(0.0, 1.0);
                        let steps = (len / 2.4) as usize + 2;
                        for j in 0..=steps {
                            let u = j as f32 / steps as f32;
                            let sag = (u * PI).sin() * 3.0 * (1.0 - stretch);
                            let (x, y) = (r.anchor.0 + (tree_end.0 - r.anchor.0) * u, r.anchor.1 + (tree_end.1 - r.anchor.1) * u + sag);
                            self.ui.circle(x, y, 0.65, ui::with_alpha(ui::mix(pal.particle, pal.ink, stretch), 0.8 - 0.3 * stretch));
                        }
                    }
                    Some((st, from)) => {
                        // flicking back to where it holds the soil, gone in a moment
                        let u = ((t - st) / 0.18).min(1.0);
                        if u < 1.0 {
                            let e = anim::ease_out_cubic(u);
                            let end = (from.0 + (r.anchor.0 - from.0) * e, from.1 + (r.anchor.1 - from.1) * e);
                            let steps = 8;
                            for j in 0..=steps {
                                let v = j as f32 / steps as f32;
                                self.ui.circle(r.anchor.0 + (end.0 - r.anchor.0) * v, r.anchor.1 + (end.1 - r.anchor.1) * v, 0.6, ui::with_alpha(pal.particle, 0.8 * (1.0 - u)));
                            }
                        }
                    }
                }
            }
        }
        // ---- where to let go: a ring of dust at the foot, tighter and brighter as the
        // head comes near (and a flash there when it was let go too far away)
        let ring = match f.stage {
            Stage::Held if !f.auto => f.near.max(0.0) * 0.55 + 0.22 * anim::smoothstep(0.0, 0.3, age),
            Stage::Cancel => 0.8 * (1.0 - anim::smoothstep(0.0, 0.6, age)),
            _ => 0.0,
        };
        if ring > 0.01 {
            // a band of dust round the trunk where the head will bite, above the grass
            let tight = if f.stage == Stage::Cancel { 0.0 } else { f.near.clamp(0.0, 1.0) };
            let (rx, ry) = (30.0 - 10.0 * tight, 8.0 - 2.5 * tight);
            let cy = base.1 - STRIKE_UP - 4.0;
            let spin = if still { 0.0 } else { t * (0.6 + 1.4 * tight) };
            self.ui.glow(base.0, cy, 44.0, ui::with_alpha(pal.bg, 0.6 * ring.min(1.0)));
            for j in 0..48 {
                let a = j as f32 / 48.0 * TAU + spin;
                let (x, y) = (base.0 + a.cos() * rx, cy + a.sin() * ry);
                // the near side of the ring is in front of the trunk, the far side dimmer
                let front = 0.5 + 0.5 * a.sin().max(0.0);
                self.ui.circle(x, y, 0.95, ui::with_alpha(pal.ink, ring * front));
            }
            self.ui.glow(base.0, cy, 18.0, ui::with_alpha(pal.ink, 0.1 * ring));
        }
        // ---- the shock climbing the trunk from the strike: a ring of light widening
        // as it rises
        if f.stage == Stage::Struck && !still {
            let up = age * SHOCK_V;
            let k = 1.0 - (up / 900.0).min(1.0);
            if k > 0.0 {
                let (sx, sy) = (base.0, base.1 - STRIKE_UP - up);
                let rx = 10.0 + up * 0.22;
                for j in 0..40 {
                    let a = j as f32 / 40.0 * TAU;
                    self.ui.circle(sx + a.cos() * rx, sy + a.sin() * rx * 0.18, 0.8, ui::with_alpha(pal.ink, 0.55 * k));
                }
                self.ui.glow(sx, sy, 18.0, ui::with_alpha(pal.ink, 0.25 * k));
            }
        }
        // ---- the names coming apart as the shock reaches them
        if !f.breaks.is_empty() {
            let ground = self.ground_y();
            let mut breaks = std::mem::take(&mut f.breaks);
            for b in breaks.iter_mut() {
                if t < b.at {
                    continue;
                }
                let (x0, y0, x1, y1) = b.snap.line;
                if !b.letters_gone {
                    b.letters_gone = true;
                    if !still {
                        let st = Style::new(Font::Regular, b.snap.size, pal.text);
                        let dots = self.ui.text_dots(&b.snap.text, b.snap.tx, b.snap.ty, st, 1.5);
                        let mut rng = anim::Rng::new(b.snap.id ^ 0xd057);
                        for (x, y, c) in dots {
                            // the break runs on through the name from the end nearest the tree
                            let hold = (x - x1).abs() / 700.0 + rng.range(0.0, 0.06);
                            self.fx.push(Fx {
                                x,
                                y,
                                vx: rng.range(-5.0, 5.0),
                                vy: 0.0,
                                life: 0.0,
                                max: rng.range(3.4, 4.6),
                                size: 0.5 + 0.12 * c,
                                bright: 0.62 + 0.3 * c,
                                kind: FxKind::Sift(ground, rng.range(95.0, 210.0), hold),
                            });
                        }
                        // a spark where the line gives
                        let (cx, cy) = (x0 + (x1 - x0) * b.cut, y0 + (y1 - y0) * b.cut);
                        self.ui.glow(cx, cy, 9.0, ui::with_alpha(pal.ink, 0.6));
                    }
                }
                let age_b = t - b.at;
                if !b.line_gone {
                    let (cx, cy) = (x0 + (x1 - x0) * b.cut, y0 + (y1 - y0) * b.cut);
                    // both halves whip back toward their ends, overshooting a little
                    let u = (age_b / RECOIL).clamp(0.0, 1.0);
                    let e = 0.62 * anim::ease_out_back(u);
                    let (ax, ay) = (cx + (x0 - cx) * e, cy + (y0 - cy) * e);
                    let (bx, by) = (cx + (x1 - cx) * e, cy + (y1 - cy) * e);
                    let (dx, dy) = (x1 - x0, y1 - y0);
                    let len = dx.hypot(dy).max(1.0);
                    let (nx, ny) = (-dy / len, dx / len);
                    let whip = (1.0 - u) * 5.0;
                    let alpha = 0.75 * (1.0 - 0.4 * u);
                    for (sx, sy, ex, ey, dir) in [(x0, y0, ax, ay, 1.0f32), (x1, y1, bx, by, -1.0)] {
                        let l = (ex - sx).hypot(ey - sy);
                        let n = (l / 2.2) as usize + 1;
                        for j in 0..=n {
                            let v = j as f32 / n as f32;
                            let off = (v * PI).sin() * whip * dir * (age_b * 40.0).sin();
                            self.ui.circle(sx + (ex - sx) * v + nx * off, sy + (ey - sy) * v + ny * off, 0.6, ui::with_alpha(pal.soft, alpha));
                        }
                    }
                    if u >= 1.0 || still {
                        b.line_gone = true;
                        if !still {
                            // and what is left of it turns to dust
                            let mut rng = anim::Rng::new(b.snap.id ^ 0x11e);
                            for (sx, sy, ex, ey) in [(x0, y0, ax, ay), (x1, y1, bx, by)] {
                                let l = (ex - sx).hypot(ey - sy);
                                let n = (l / 3.0) as usize + 1;
                                for j in 0..=n {
                                    let v = j as f32 / n as f32;
                                    self.fx.push(Fx {
                                        x: sx + (ex - sx) * v,
                                        y: sy + (ey - sy) * v,
                                        vx: rng.range(-4.0, 4.0),
                                        vy: 0.0,
                                        life: 0.0,
                                        max: rng.range(3.0, 4.0),
                                        size: 0.5,
                                        bright: 0.55,
                                        kind: FxKind::Sift(ground, rng.range(90.0, 180.0), rng.range(0.0, 0.08)),
                                    });
                                }
                            }
                        }
                    }
                }
            }
            f.breaks = breaks;
        }
        // ---- the shadow of the falling crown, sweeping over the figure on the right
        if f.stage == Stage::Fall {
            let k = (lean / LEAN_END).clamp(0.0, 1.0);
            let shade = ui::rgb(0, 0, 0);
            self.ui.glow(base.0 + 180.0 + w * 0.35 * k, base.1 - 120.0 + 60.0 * k, 240.0 + w * 0.35 * k, ui::with_alpha(shade, 0.55 * k * k));
            self.ui.glow(w - 160.0, h - 160.0, 260.0, ui::with_alpha(shade, 0.5 * k * k * k));
        }
        // ---- the pickaxe
        if axe_alpha > 0.01 {
            let floating = matches!(f.stage, Stage::Fall | Stage::Shatter | Stage::Hush | Stage::Sweep);
            let bob = if floating && !still { (t * 1.4).sin() * 2.0 } else { 0.0 };
            self.draw_axe((f.grip.0, f.grip.1 + bob), f.ang, axe_alpha, apart);
        }
        // nothing else to touch while it happens
        if f.stage >= Stage::Swing && f.stage != Stage::Cancel {
            self.ui.interact(ui::id("fell-veil"), Rect::new(0.0, 0.0, w, h), CursorIcon::Arrow);
        }
        self.ui.wants_frame = true;
        self.fell = Some(f);
    }

    /// Before any felling: the notch in the foot of the trunk, and near it the pickaxe
    /// gathering out of dust in the hand; held, it draws back, and let go it swings.
    fn fell_before(&mut self, host: &mut dyn Host) {
        let _ = host;
        let t = self.time;
        let dt = self.ui.dt.min(0.05);
        let still = self.motion() <= 0.0 || self.store.settings.reduced_motion;
        let pal = self.ui.pal;
        let (_, h) = self.logical();
        let ok = matches!(self.view, View::Home) && matches!(self.overlay, Overlay::None) && self.tree_ready() && self.awake() && !self.pool_open;
        let (ox, oy, z) = self.tree_xf();
        let base = (ox, oy);
        let (mx, my) = self.ui.mouse();
        if ok {
            self.draw_notch(base, z, self.fell_glow.pos.clamp(0.0, 1.0));
        }
        // the hand low by the foot: a band a seventh of the window tall above it (the
        // bottom of the window, unless the roots have lifted the tree), near the trunk
        let zone = Rect::new(base.0 - 170.0, base.1 + 14.0 - h * 0.15, 340.0, h * 0.15 + 2.0);
        let mut want = 0.0;
        if ok && self.ui.input.mouse_in {
            let resp = self.ui.interact(ui::id("fell-zone"), zone, CursorIcon::Hand);
            if resp.hovered {
                want = 1.0;
            }
            if resp.pressed {
                let foot = Rect::new(base.0 - 32.0, base.1 - 26.0, 64.0, 34.0).contains(mx, my);
                self.fell_press = Some((t, foot));
            }
        }
        let mut tension = 0.0f32;
        if let Some((p0, foot)) = self.fell_press {
            let held = t - p0;
            if !ok || self.ui.input.take_key(Key::Escape) {
                self.fell_press = None;
            } else if !self.ui.input.down[0] {
                self.fell_press = None;
                if held < QUICK {
                    // a click, not a hold: the roots under the tree
                    if foot {
                        self.toggle_roots();
                    }
                } else {
                    let a = self.fell_axe;
                    self.fell_swing_from((a[0], a[1]), a[2]);
                    return;
                }
            } else {
                want = 1.0;
                tension = anim::smoothstep(0.0, PULL, held);
                if held >= PULL {
                    self.fell_press = None;
                    let a = self.fell_axe;
                    self.fell_swing_from((a[0], a[1]), a[2]);
                    return;
                }
            }
        }
        let g = &mut self.fell_glow;
        g.set(want);
        g.update(dt);
        if still {
            g.snap(want);
        }
        let form = self.fell_glow.pos.clamp(0.0, 1.0);
        // the grip follows the hand; drawn back, the head goes up and over the shoulder
        // on a spring, trembling with the tension
        let a = &mut self.fell_axe;
        if form < 0.02 {
            *a = [mx, my, REST_ANG, 0.0];
        } else {
            let k = 1.0 - (-18.0 * dt).exp();
            a[0] += (mx - a[0]) * k;
            a[1] += (my - a[1]) * k;
        }
        let target = REST_ANG + (WIND_UP * 0.8 - REST_ANG) * anim::ease_out_cubic(tension);
        if still {
            a[2] = target;
            a[3] = 0.0;
        } else {
            a[3] += ((target - a[2]) * 170.0 - a[3] * 13.0) * dt;
            a[2] += a[3] * dt;
        }
        let grip = (a[0] - 10.0 * tension, a[1] - 6.0 * tension);
        let ang = a[2] + if still { 0.0 } else { (t * 57.0).sin() * 0.03 * tension };
        if form <= 0.01 {
            return;
        }
        // a cloud of dense grey dust, drawn in round the hand as the pickaxe forms
        if !still && form < 0.98 {
            for j in 0..44u64 {
                let h1 = anim::hash01(j ^ 0x6d1);
                let h2 = anim::hash01(j ^ 0x2b7);
                let ang0 = h1 * TAU + t * (1.2 + h2);
                let r = (16.0 + 34.0 * h2) * (1.0 - 0.8 * form);
                let (px, py) = (grip.0 + ang0.cos() * r, grip.1 - 34.0 + ang0.sin() * r * 0.8);
                self.ui.circle(px, py, 0.7, ui::with_alpha(ui::mix(pal.dim, pal.soft, h2), 0.7 * (1.0 - form) * anim::smoothstep(0.0, 0.25, form)));
            }
        }
        self.draw_axe(grip, ang, form, -(1.0 - form));
        // what it does, trembling beside it (gone while it is drawn back)
        let la = anim::smoothstep(0.55, 1.0, form) * (1.0 - anim::smoothstep(0.0, 0.25, tension));
        if la > 0.01 {
            let ts = self.ts();
            let st = Style::new(Font::Regular, 10.5 * ts.max(1.0), ui::with_alpha(pal.text, 0.9));
            let l = crate::text::layout_plain(&mut self.ui.fonts, "hold to fell the tree", st, f32::INFINITY, 0.0);
            let (jx, jy) = if still { (0.0, 0.0) } else { ((t * 47.0).sin() * 0.55, (t * 39.0).cos() * 0.45) };
            // on the side away from the trunk, so it never sits over the wood
            let x = if mx < base.0 { (mx - 22.0 - l.w).max(10.0) } else { (mx + 22.0).min(self.logical().0 - l.w - 10.0) };
            let (x, y) = (x + jx, (my + 8.0 + jy).min(h - 18.0));
            let pill = Rect::new(x - 7.0, y - 3.0, l.w + 14.0, 17.0 * ts.max(1.0));
            self.ui.rect(pill, ui::with_alpha(pal.bg, 0.82 * la), pill.h * 0.5);
            self.ui.text_ex(&l, x, y, la, ui::TextFx::None, |_| None);
        }
        self.ui.wants_frame = true;
    }

    /// Let go after drawing it back: the felling begins with the swing itself.
    fn fell_swing_from(&mut self, grip: (f32, f32), ang: f32) {
        self.fell_start(false);
        let t = self.time;
        if let Some(f) = self.fell.as_mut() {
            f.stage = Stage::Swing;
            f.at = t;
            f.grip = grip;
            f.ang = ang;
            f.from = (grip, ang);
            f.drawn = true;
        }
    }

    /// The notch: a small dark cut in the foot of the trunk on the side the pickaxe
    /// comes from, where it bites. The fresh wood in it catches a little light while
    /// the pickaxe is near.
    fn draw_notch(&mut self, base: (f32, f32), z: f32, near: f32) {
        let pal = self.ui.pal;
        let z = z.clamp(0.5, 3.0);
        let edge = base.0 - 5.6 * z;
        let cy = base.1 - STRIKE_UP + 4.0;
        let depth = 6.6 * z;
        let tall = 5.6 * z;
        for j in 0..56u64 {
            let u = anim::hash01(j ^ 0x2c1);
            let v = anim::hash01(j ^ 0x7d3) - 0.5;
            let x = edge + u * depth;
            let y = cy + v * 2.0 * (1.0 - u) * tall;
            self.ui.circle(x, y, 0.7 * z.min(1.5), ui::with_alpha(pal.frame, 0.8));
        }
        self.ui.line(edge + depth * 0.08, cy + tall * 0.9, edge + depth, cy, 0.7, ui::with_alpha(pal.soft, 0.22 + 0.4 * near));
    }

    /// The strike: a ring of white dust blown out over the grass, the crack of it.
    fn fell_strike(&mut self, at: (f32, f32)) {
        if self.motion() <= 0.0 || self.store.settings.reduced_motion {
            return;
        }
        let mut rng = anim::Rng::new((self.time * 1000.0) as u64 ^ 0x5c0c);
        for j in 0..260 {
            let a = j as f32 / 260.0 * TAU + rng.range(-0.02, 0.02);
            let sp = rng.range(220.0, 720.0);
            // flattened: it runs out along the ground more than up
            self.fx.push(Fx {
                x: at.0,
                y: at.1 - 4.0,
                vx: a.cos() * sp,
                vy: a.sin() * sp * 0.32 - 20.0,
                life: 0.0,
                max: rng.range(0.4, 0.8),
                size: rng.range(0.55, 1.0),
                bright: 1.0,
                kind: FxKind::Burst,
            });
        }
        // the grass blown flat outward from the strike
        self.breeze_at_strike = Some((at.0, self.time));
    }

    /// The tree is down: it breaks into dots, the break racing back up from the crown
    /// to the foot; every name on the screen comes apart into falling ash.
    fn fell_shatter(&mut self) {
        if self.motion() <= 0.0 || self.store.settings.reduced_motion {
            return;
        }
        let (ox, oy, z) = self.tree_xf();
        let lean = LEAN_END;
        let n = self.tree.particles.len();
        let step = (n / 4200).max(1);
        let size_k = z.powf(0.42);
        let mut rng = anim::Rng::new((self.time * 1000.0) as u64 ^ 0x54a7);
        let far = self.tree.particles.iter().map(|p| p.x.hypot(p.y)).fold(1.0f32, f32::max);
        for i in (0..n).step_by(step) {
            let p = self.tree.particles[i];
            let (x, y) = rot((p.x, p.y), lean);
            // from the crown (down first) back toward the foot
            let delay = (1.0 - p.x.hypot(p.y) / far) * 0.2;
            self.fx.push(Fx {
                x: ox + x * z,
                y: oy + y * z,
                vx: rng.range(-30.0, 30.0),
                vy: rng.range(-50.0, 10.0),
                life: -delay,
                max: rng.range(4.6, 5.6),
                size: p.size * size_k * 0.9,
                bright: 0.9,
                kind: FxKind::Petal(rng.range(0.0, TAU)),
            });
        }
        // the names and their lines: ash
        let names = std::mem::take(&mut self.last_labels);
        for snap in names {
            let (tx, y, tw) = (snap.tx, snap.y, snap.tw);
            let (lx, ly, x1, ay) = snap.line;
            let mut x = tx;
            while x < tx + tw {
                for dy in [-3.0f32, 2.0] {
                    self.fx.push(Fx {
                        x: x + rng.range(-1.0, 1.0),
                        y: y + dy,
                        vx: rng.range(-10.0, 10.0),
                        vy: rng.range(10.0, 50.0),
                        life: -rng.range(0.0, 0.15),
                        max: rng.range(3.6, 4.6),
                        size: 0.6,
                        bright: 0.8,
                        kind: FxKind::Petal(rng.range(0.0, TAU)),
                    });
                }
                x += 2.6;
            }
            let len = (x1 - lx).hypot(ay - ly);
            let steps = (len / 4.0) as usize;
            for j in 0..steps {
                let u = j as f32 / steps.max(1) as f32;
                self.fx.push(Fx {
                    x: lx + (x1 - lx) * u,
                    y: ly + (ay - ly) * u,
                    vx: 0.0,
                    vy: rng.range(20.0, 60.0),
                    life: 0.0,
                    max: rng.range(3.2, 4.2),
                    size: 0.5,
                    bright: 0.6,
                    kind: FxKind::Petal(rng.range(0.0, TAU)),
                });
            }
        }
        self.tree_key = 0;
        // what hung from the tree bursts as it lands
        self.shatter_hanging();
    }

    /// The pickaxe: a handle of dark grey dots, and a dense, glowing white crescent for a
    /// head. `apart` above 0 lets it fall to pieces; below 0, it is still gathering in
    /// out of a cloud round it.
    pub(super) fn draw_axe(&mut self, grip: (f32, f32), ang: f32, alpha: f32, apart: f32) {
        let pal = self.ui.pal;
        let dark = ui::mix(pal.bg, pal.soft, 0.35);
        let lit = ui::mix(pal.soft, pal.ink, 0.35);
        let whole = 1.0 - apart.abs();
        // a hush of dark behind the handle, so it reads over the leaves, and a light
        // round the head
        let mid = rot((0.0, -HANDLE * 0.6), ang);
        self.ui.glow(grip.0 + mid.0, grip.1 + mid.1, 50.0, ui::with_alpha(pal.bg, 0.3 * alpha * whole));
        let head = rot((0.0, -HANDLE - 2.0), ang);
        self.ui.glow(grip.0 + head.0, grip.1 + head.1, 30.0, ui::with_alpha(pal.ink, 0.16 * alpha * whole));
        for (i, &(x, y, edge, is_head)) in axe_shape().iter().enumerate() {
            let (rx, ry) = rot((x, y), ang);
            let (mut px, mut py) = (grip.0 + rx, grip.1 + ry);
            let h1 = anim::hash01(i as u64 ^ 0xa9);
            let h2 = anim::hash01(i as u64 ^ 0x4e1);
            if apart > 0.0 {
                px += (h1 - 0.5) * 40.0 * apart;
                py += apart * apart * (20.0 + 50.0 * h2);
            } else if apart < 0.0 {
                let a = h1 * TAU;
                let r = -apart * (24.0 + 46.0 * h2);
                px += a.cos() * r;
                py += a.sin() * r * 0.8;
            }
            let (col, k) = if is_head { (ui::mix(lit, pal.ink, 0.6 + 0.4 * edge), 0.95) } else { (ui::mix(dark, lit, edge * 0.6), 0.8 + 0.2 * edge) };
            self.ui.circle(px, py, if is_head { 0.95 } else { 0.85 }, ui::with_alpha(col, alpha * whole.max(if apart < 0.0 { 0.25 } else { 0.0 }) * k));
        }
    }
}
