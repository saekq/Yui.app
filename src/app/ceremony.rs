//! The rituals around being here.
//!
//! Opening (sowing the seed): a single bright seed swells in the dark and falls, strikes
//! the ground and shatters into a ring of dust that runs along the meadow; roots fork
//! down into the soil, the grass springs up in a wave from where it struck (each blade
//! overshooting and snapping back), the trunk erupts and stretches thin before settling,
//! the branches knot and burst open from the bottom up, the figure gathers out of a
//! small galaxy of dust from the feet up, its star comes down on a thread and ignites,
//! and the names wire themselves out from the branches.
//!
//! Signed out, the garden sleeps: the tree a dark tight silhouette, the figure a hollow
//! ghost, the star a dull husk, no names. A small orb in the middle takes a name and a
//! password typed into the dark (the letters circle it). Waking (signing in): a thread
//! of light leaves the orb for the figure's chest, climbs to the star, which breaks its
//! shell and ignites; the light runs back down and the figure fills; a tether reaches
//! over to the trunk and the canopy springs open, the names wire out. Sleeping (signing
//! out, by holding the star): the star flickers out, the threads snap, the names fall as
//! ash, the tree darkens and pulls in, the figure evaporates from the feet up into a
//! grey mist, the star crumbles last, the wind dies. A seed waits in the middle.
//!
//! Everything here is the same world, drawn under a few shared values: how asleep the
//! garden is, how far the figure has formed, whether the names are wired in.

use super::*;
use crate::accounts::{Accounts, Check};
use crate::textedit::TextEdit;

pub enum Stage {
    Awake,
    /// The app opening. `full`: someone is signed in (the figure lights and the names
    /// wire out); otherwise it ends asleep, at the sign in.
    Sowing {
        at: f32,
        full: bool,
    },
    /// Nobody signed in. `quiet`: it went to sleep (the wind has died); `orb`: the sign
    /// in, once opened.
    Asleep {
        at: f32,
        quiet: bool,
        orb: Option<Orb>,
    },
    /// Signing in: from where the orb was.
    Awakening {
        at: f32,
        from: (f32, f32),
    },
    Slumber {
        at: f32,
    },
}

pub struct Orb {
    pub born: f32,
    pub name: TextEdit,
    pub pass: TextEdit,
    /// 0 the name, 1 the password, 2 a new garden to confirm; then the thorny gate
    /// (gate.rs): 3 where you live, 4 your birthday, 5 a parent says yes, 6 too young.
    pub step: u8,
    pub shake_at: f32,
    pub flash_at: f32,
    /// When each character arrived, for the orbit (names then password).
    pub born_chars: Vec<f32>,
    pub country: usize,
    pub birthday: TextEdit,
    pub parent: TextEdit,
    /// When the thorns began winding, and when they shattered (a parent said yes).
    pub thorns_at: Option<f32>,
    pub shatter_at: Option<f32>,
    /// Letters typed to find a country, and when the last one was.
    pub find: (String, f32),
}

impl Orb {
    pub fn new(t: f32) -> Orb {
        Orb {
            born: t,
            name: TextEdit::default(),
            pass: TextEdit::default(),
            step: 0,
            shake_at: -10.0,
            flash_at: -10.0,
            born_chars: Vec::new(),
            country: gate::COUNTRIES.len() - 1,
            birthday: TextEdit::default(),
            parent: TextEdit::default(),
            thorns_at: None,
            shatter_at: None,
            find: (String::new(), -10.0),
        }
    }
}

/// How the figure is drawn during a ritual.
#[derive(Clone, Copy, Default)]
pub struct FigRite {
    /// Not there at all yet.
    pub absent: bool,
    /// Gathering out of a swirl of dust: seconds since it began.
    pub form: Option<f32>,
    /// A hollow ghost of itself (1) or full (0).
    pub hollow: f32,
    /// Evaporating from the feet up into mist (0..1).
    pub evap: f32,
    /// Slumped forward (0..1).
    pub slump: f32,
    /// The star: a dull husk (1) or lit (0); flickering (0..1); gone (crumbled, 0..1).
    pub husk: f32,
    pub flicker: f32,
    pub crumble: f32,
    /// The star coming down on a thread from the top of the screen: progress (0..1).
    pub star_drop: Option<f32>,
    /// The thread to the status dots: how far it has drawn itself (0..1).
    pub tether: f32,
    /// Losing its glow and sinking straight down into the grass (0..1).
    pub sink: f32,
}

// the opening, in seconds
const SEED_SWELL: f32 = 0.2;
const GRASS_AFTER: f32 = 0.05;
const TREE_AT: f32 = 2.0;
const FIGURE_AT: f32 = 3.5;
const STAR_DROP: (f32, f32) = (3.9, 4.45);
const WIRE_AT: f32 = 4.5;
const SOW_END: f32 = 5.6;
const ASLEEP_END: f32 = 4.6;
// waking
const WAKE_FILL: (f32, f32) = (0.8, 1.4);
const WAKE_TETHER: (f32, f32) = (1.2, 1.8);
const WAKE_BLOOM: f32 = 1.6;
const WAKE_WIRE: f32 = 2.5;
const WAKE_END: f32 = 3.8;
// sleeping
const SLEEP_ASH: f32 = 0.5;
const SLEEP_END: f32 = 3.6;

impl App {
    pub(super) fn awake(&self) -> bool {
        matches!(self.rite, Stage::Awake)
    }

    fn rite_still(&self) -> bool {
        self.motion() <= 0.0 || self.store.settings.reduced_motion
    }

    /// Where the seed falls from and where it strikes (the foot of the tree).
    fn seed_points(&self) -> ((f32, f32), (f32, f32)) {
        let (w, h) = self.logical();
        let (ox, _, _) = self.tree_xf();
        let _ = w;
        ((ox, h * 0.42), (ox, self.ground_y()))
    }

    fn impact_at(&self) -> f32 {
        let ((_, y0), (_, y1)) = self.seed_points();
        SEED_SWELL + (2.0 * (y1 - y0).max(1.0) / 1500.0).sqrt()
    }

    /// Seconds into the opening.
    pub(super) fn sow_age(&self) -> Option<f32> {
        match self.rite {
            Stage::Sowing { at, .. } => Some(self.time - at),
            _ => None,
        }
    }

    /// How asleep the garden is (0 awake, 1 asleep): the tree pulls in and darkens.
    pub(super) fn sleep(&self) -> f32 {
        let t = self.time;
        match self.rite {
            Stage::Awake => 0.0,
            Stage::Sowing { full, .. } => {
                if full {
                    0.0
                } else {
                    1.0
                }
            }
            Stage::Asleep { .. } => 1.0,
            Stage::Awakening { at, .. } => 1.0 - anim::smoothstep(WAKE_BLOOM, WAKE_BLOOM + 0.5, t - at),
            Stage::Slumber { at } => anim::smoothstep(0.8, 2.2, t - at),
        }
    }

    /// The canopy waking springs open with a bounce; falling asleep it settles slowly.
    pub(super) fn sleep_feel(&self) -> (f32, f32) {
        match self.rite {
            Stage::Awakening { .. } => (9.0, 0.38),
            Stage::Slumber { .. } => (3.0, 1.0),
            _ => (8.0, 0.85),
        }
    }

    /// Whether the names and controls are there (0..1).
    pub(super) fn ui_shown(&self) -> f32 {
        let t = self.time;
        match self.rite {
            Stage::Awake => 1.0,
            Stage::Sowing { at, full } => {
                if full && t - at >= WIRE_AT {
                    1.0
                } else {
                    0.0
                }
            }
            Stage::Asleep { .. } => 0.0,
            Stage::Awakening { at, .. } => {
                if t - at >= WAKE_WIRE {
                    1.0
                } else {
                    0.0
                }
            }
            Stage::Slumber { at } => {
                if t - at < SLEEP_ASH {
                    1.0
                } else {
                    0.0
                }
            }
        }
    }

    /// The names wiring themselves out of the branches: seconds since it began.
    pub(super) fn wiring_age(&self) -> Option<f32> {
        let t = self.time;
        match self.rite {
            Stage::Sowing { at, full: true } if t - at >= WIRE_AT => Some(t - at - WIRE_AT),
            Stage::Awakening { at, .. } if t - at >= WAKE_WIRE => Some(t - at - WAKE_WIRE),
            _ => None,
        }
    }

    /// The wind over the meadow (0 still .. 1).
    pub(super) fn wind(&self) -> f32 {
        let t = self.time;
        match self.rite {
            Stage::Sowing { at, .. } => {
                let settle = self.impact_at() + GRASS_AFTER + 1.0;
                anim::smoothstep(settle - 0.2, settle + 0.8, t - at)
            }
            Stage::Asleep { quiet, .. } => {
                if quiet {
                    0.0
                } else {
                    1.0
                }
            }
            Stage::Slumber { at } => 1.0 - anim::smoothstep(2.4, 3.4, t - at),
            _ => 1.0,
        }
    }

    /// For the grass: where the seed struck, how long ago the grass began to grow, on.
    pub(super) fn sow_grass(&self) -> [f32; 3] {
        match self.sow_age() {
            Some(age) if !self.rite_still() => {
                let (_, (x, _)) = self.seed_points();
                [x, age - self.impact_at() - GRASS_AFTER, 1.0]
            }
            _ => [0.0, 0.0, 0.0],
        }
    }

    /// The tree's growth front during the opening (the shader hides what isn't grown).
    pub(super) fn sow_tree_grow(&self) -> Option<f32> {
        let age = self.sow_age()?;
        if self.rite_still() {
            return None;
        }
        Some(((age - TREE_AT) / 0.6).clamp(0.0, 1.0) * 1.12)
    }

    /// The trunk erupting: it overshoots its height, thin, and settles thick.
    pub(super) fn sow_rise(&self) -> [f32; 2] {
        match self.sow_age() {
            Some(age) if !self.rite_still() => {
                let y = anim::spring_step(age - TREE_AT, 7.5, 0.4).max(0.0);
                let x = if y > 0.01 { (1.0 / y.sqrt()).clamp(0.55, 1.6) } else { 1.0 };
                [y.max(0.001), x]
            }
            _ => [1.0, 1.0],
        }
    }

    /// A branch during the opening: knotted (1) until its turn, then bursting open.
    /// Branches open from the bottom up.
    pub(super) fn sow_lobe_curl(&self, li: usize) -> Option<f32> {
        let age = self.sow_age()?;
        if self.rite_still() {
            return None;
        }
        let y = self.tree.lobes.get(li)?.center.1;
        // rank from the bottom
        let rank = self.tree.lobes.iter().filter(|l| l.center.1 > y).count() as f32;
        let start = TREE_AT + 0.45 + rank * 0.09;
        Some((1.0 - anim::spring_step(age - start, 9.0, 0.55)).clamp(-0.15, 1.0))
    }

    /// How the figure is drawn right now.
    pub(super) fn fig_rite(&self) -> FigRite {
        if let Some(r) = self.fell_rite() {
            return r;
        }
        let t = self.time;
        let still = self.rite_still();
        match self.rite {
            Stage::Awake => FigRite::default(),
            Stage::Sowing { at, full } => {
                let age = t - at;
                if age < FIGURE_AT && !still {
                    return FigRite { absent: true, ..Default::default() };
                }
                let drop = if still { 1.0 } else { ((age - STAR_DROP.0) / (STAR_DROP.1 - STAR_DROP.0)).clamp(0.0, 1.0) };
                FigRite {
                    form: if still { None } else { Some(age - FIGURE_AT) },
                    hollow: if full { 0.0 } else { 1.0 },
                    husk: if full {
                        if age < STAR_DROP.1 {
                            0.6
                        } else {
                            0.0
                        }
                    } else {
                        1.0
                    },
                    star_drop: Some(drop),
                    tether: if full { anim::smoothstep(WIRE_AT + 0.7, WIRE_AT + 1.0, age) } else { 0.0 },
                    ..Default::default()
                }
            }
            Stage::Asleep { at, quiet, .. } => FigRite {
                // after falling asleep, the ghost comes back slowly
                hollow: 1.0,
                husk: 1.0,
                evap: if quiet { 1.0 - anim::smoothstep(0.0, 1.2, t - at) } else { 0.0 },
                ..Default::default()
            },
            Stage::Awakening { at, .. } => {
                let age = t - at;
                FigRite {
                    hollow: 1.0 - anim::smoothstep(WAKE_FILL.0, WAKE_FILL.1, age),
                    husk: if age < 0.8 { 1.0 } else { 0.0 },
                    tether: anim::smoothstep(WAKE_WIRE + 0.6, WAKE_WIRE + 1.0, age),
                    ..Default::default()
                }
            }
            Stage::Slumber { at } => {
                let age = t - at;
                FigRite {
                    husk: anim::smoothstep(0.15, 0.8, age),
                    flicker: if age < 0.7 { 1.0 - age / 0.7 } else { 0.0 },
                    slump: anim::smoothstep(0.3, 1.0, age),
                    evap: anim::smoothstep(1.4, 2.8, age),
                    crumble: anim::smoothstep(2.6, 3.3, age),
                    tether: 0.0,
                    ..Default::default()
                }
            }
        }
    }

    // ---------------------------------------------------------------- transitions

    /// Move the rituals along (called once a frame).
    pub(super) fn rite_tick(&mut self) {
        let t = self.time;
        let still = self.rite_still();
        let next = match &self.rite {
            Stage::Sowing { at, full } => {
                let end = if *full { SOW_END } else { ASLEEP_END };
                if still || t - at >= end {
                    Some(if *full { Stage::Awake } else { Stage::Asleep { at: t, quiet: false, orb: Some(Orb::new(t)) } })
                } else {
                    None
                }
            }
            Stage::Awakening { at, .. } if still || t - at >= WAKE_END => Some(Stage::Awake),
            Stage::Slumber { at } if still || t - at >= SLEEP_END => {
                // the person's world leaves memory once the garden is dark; what stays
                // on screen is a world of nobody's
                self.swap_to_nobody();
                Some(Stage::Asleep { at: t, quiet: true, orb: None })
            }
            _ => None,
        };
        if let Some(n) = next {
            self.rite = n;
        }
        if !self.awake() {
            self.ui.wants_frame = true;
        }
    }

    /// Show a world that belongs to nobody (asleep): the demo world, not saved.
    fn swap_to_nobody(&mut self) {
        let mut fresh = demo::build(&self.media_dir);
        fresh.settings = self.store.settings.clone();
        self.load_store(fresh);
    }

    /// Put a store in place of the current one, resetting what was drawn from it.
    pub(super) fn load_store(&mut self, store: Store) {
        self.leave_voice();
        self.store = store;
        self.sim = Sim::new(&self.store);
        self.chats.clear();
        self.lists.clear();
        self.avatars.clear();
        self.pic_dots.clear();
        self.toasts.clear();
        self.lanterns.clear();
        self.seeds.clear();
        self.flowers.clear();
        self.quieted.clear();
        self.removed.clear();
        self.overlay = Overlay::None;
        self.history.clear();
        self.view = View::Home;
        self.tree_key = 0;
    }

    /// Signing in went through: open their world and wake the garden.
    fn sign_in(&mut self, name: &str, file: String, admin: bool, new: bool, from: (f32, f32)) {
        let mut store = crate::persist::load_world(&file);
        if store.is_none() && new && !self.accounts.legacy_claimed && !admin {
            // the world saved before there were accounts goes to the first one made
            if let Some(old) = crate::persist::load() {
                let dir = crate::persist::data_dir();
                let _ = std::fs::rename(dir.join(crate::persist::LEGACY), dir.join(&file));
                self.accounts.legacy_claimed = true;
                store = Some(old);
            }
        }
        let mut store = store.unwrap_or_else(|| {
            let mut s = demo::build(&self.media_dir);
            let me = s.me;
            if let Some(u) = s.user_mut(me) {
                u.name = name.to_string();
                u.username = super::intro::handle_from(name);
            }
            let old = demo::build(&self.media_dir).me().username.clone();
            let handle = s.me().username.clone();
            if !handle.is_empty() && handle != old {
                s.rename_mentions(&old, &handle);
            }
            s.settings = self.store.settings.clone();
            s
        });
        store.settings.onboarded = true;
        self.load_store(store);
        self.reset_rite_marks();
        self.admin = admin;
        self.saver.file = file;
        self.saver.save(&self.store);
        self.accounts.signed_in = Some(crate::accounts::tidy(name));
        self.accounts.save();
        self.rite = Stage::Awakening { at: self.time, from };
    }

    /// Signing out: the garden goes to sleep (the world is saved first).
    pub(super) fn sign_out(&mut self) {
        if !self.awake() {
            return;
        }
        self.saver.flush(&self.store);
        self.saver.file = String::new();
        self.accounts.signed_in = None;
        self.accounts.save();
        self.admin = false;
        self.leave_voice();
        self.overlay = Overlay::None;
        if !matches!(self.view, View::Home) {
            self.go(View::Home);
        }
        // the names fall as ash: where they were, kept from the last frame
        self.reset_rite_marks();
        self.rite = Stage::Slumber { at: self.time };
    }

    // ---------------------------------------------------------------- drawing

    /// What the rituals draw over the world (the seed, the orb, the threads of light).
    pub(super) fn rite_ui(&mut self, host: &mut dyn Host) {
        let age = match self.rite {
            Stage::Sowing { at, .. } => Some(self.time - at),
            _ => None,
        };
        if let Some(age) = age {
            self.sowing_ui(age);
        }
        match self.rite {
            Stage::Asleep { .. } => self.asleep_ui(host),
            Stage::Awakening { at, from } => self.awakening_ui(self.time - at, from),
            Stage::Slumber { at } => self.slumber_ui(self.time - at),
            _ => {}
        }
    }

    fn sowing_ui(&mut self, age: f32) {
        if self.rite_still() {
            return;
        }
        let pal = self.ui.pal;
        let (w, _h) = self.logical();
        let ((sx, sy), (gx, gy)) = self.seed_points();
        let impact = self.impact_at();
        // three distant specks, there from the first moment
        for (x, y) in [(0.11, 0.09), (0.19, 0.16), (0.07, 0.23)] {
            self.ui.circle(w * x, self.logical().1 * y, 0.6, ui::with_alpha(pal.ink, 0.5));
        }
        if age < impact {
            // the seed: it swells like a drop, then gravity takes it
            let (x, y, r) = if age < SEED_SWELL {
                (sx, sy, 0.6 + 1.2 * anim::ease_out_cubic(age / SEED_SWELL))
            } else {
                let f = age - SEED_SWELL;
                (sx, sy + 0.5 * 1500.0 * f * f, 1.8)
            };
            self.ui.glow(x, y, 10.0, ui::with_alpha(pal.ink, 0.25));
            self.ui.circle(x, y, r, pal.ink);
            // a faint trail of static dust behind it
            let fallen = y - sy;
            let n = (fallen / 3.0) as usize;
            for j in 0..n {
                let yy = sy + j as f32 * 3.0;
                let jit = (anim::hash01(j as u64 ^ 0x5eed) - 0.5) * 1.2;
                let fade = (1.0 - (y - yy) / 260.0).max(0.0);
                self.ui.circle(sx + jit, yy, 0.5, ui::with_alpha(pal.soft, 0.4 * fade));
            }
        } else if !self.sow_struck {
            // it strikes: flattens, and shatters into a ring of dust along the ground
            self.sow_struck = true;
            let mut rng = anim::Rng::new(0x5ee0);
            for _ in 0..420 {
                let dir = if rng.chance(0.5) { -1.0 } else { 1.0 };
                let sp = rng.range(160.0, 900.0);
                self.fx.push(Fx {
                    x: gx + rng.range(-3.0, 3.0),
                    y: gy - rng.range(0.0, 4.0),
                    vx: dir * sp,
                    vy: -rng.range(0.0, 40.0),
                    life: 0.0,
                    max: rng.range(0.5, 1.1),
                    size: rng.range(0.4, 0.9),
                    bright: 0.9,
                    kind: FxKind::Burst,
                });
            }
        }
        let since = age - impact;
        if (0.0..0.18).contains(&since) {
            // flattened into an ellipse for a moment
            let k = 1.0 - since / 0.18;
            for j in 0..24 {
                let a = j as f32 / 24.0 * std::f32::consts::TAU;
                self.ui.circle(gx + a.cos() * 9.0 * (1.0 + since * 8.0), gy - 1.0 + a.sin() * 1.6, 0.8, ui::with_alpha(pal.ink, k));
            }
        }
        // roots: thin lines forking down into the soil like lightning
        if (0.0..1.4).contains(&since) {
            let grow = anim::ease_out_cubic((since / 0.45).clamp(0.0, 1.0));
            let fade = 1.0 - anim::smoothstep(0.8, 1.4, since);
            let (_, h) = self.logical();
            let depth = (h - gy).max(6.0) + 8.0;
            for root in 0..7 {
                let mut rng = anim::Rng::new(0x7007 + root);
                let (mut x, mut y) = (gx + rng.range(-4.0, 4.0), gy);
                let steps = (14.0 * grow) as usize;
                for _ in 0..steps {
                    let nx = x + rng.range(-5.0, 5.0) + (root as f32 - 3.0) * 1.6;
                    let ny = y + depth / 14.0;
                    let n = 4;
                    for k in 0..n {
                        let u = k as f32 / n as f32;
                        self.ui.circle(x + (nx - x) * u, y + (ny - y) * u, 0.5, ui::with_alpha(pal.soft, 0.7 * fade));
                    }
                    x = nx;
                    y = ny;
                }
            }
        }
        // a soft rain of loose dust from the new canopy
        let bloom = age - TREE_AT - 0.45;
        if (0.0..1.6).contains(&bloom) && !self.tree.particles.is_empty() {
            let (ox, oy, z) = self.tree_xf();
            let ground = self.ground_y();
            let mut rng = anim::Rng::new((self.time * 991.0) as u64);
            for _ in 0..3 {
                let p = self.tree.particles[rng.int(self.tree.particles.len())];
                if p.c > 0.5 {
                    continue;
                }
                self.fx.push(Fx {
                    x: p.x * z + ox,
                    y: p.y * z + oy,
                    vx: rng.range(-4.0, 4.0),
                    vy: rng.range(0.0, 10.0),
                    life: 0.0,
                    max: rng.range(1.2, 2.0),
                    size: 0.6,
                    bright: 0.7,
                    kind: FxKind::Fall(ground),
                });
            }
        }
        // the star coming down on its thread from the top of the screen
        let fig = self.fig_rite();
        if let Some(d) = fig.star_drop {
            if d < 1.0 && age >= STAR_DROP.0 {
                let star = self.figure_star_rest();
                let y = star.1 * anim::ease_out_cubic(d) + (1.0 - anim::ease_out_cubic(d)) * -10.0;
                let n = ((y + 10.0) / 4.0).max(0.0) as usize;
                for j in 0..n {
                    self.ui.circle(star.0, j as f32 * 4.0, 0.5, ui::with_alpha(pal.soft, 0.35));
                }
            }
        }
        if age >= STAR_DROP.1 && !self.sow_lit && matches!(self.rite, Stage::Sowing { full: true, .. }) {
            // it ignites: a sudden pulse that lights the dust around it
            self.sow_lit = true;
            self.figure_flash();
            let p = self.figure_star_rest();
            self.burst(p.0, p.1, 22, 0.8);
        }
        self.ui.wants_frame = true;
    }

    /// The sleeping garden: a seed pulsing in the middle, or the orb taking a name and
    /// a password typed into the dark.
    fn asleep_ui(&mut self, host: &mut dyn Host) {
        let pal = self.ui.pal;
        let ts = self.ts();
        let t = self.time;
        let still = self.rite_still();
        let (w, h) = self.logical();
        // in the open dark beside the tree
        let (cx, cy) = (w * 0.63, h * 0.4);
        let Stage::Asleep { at, orb, .. } = &mut self.rite else { return };
        let at = *at;
        if orb.is_none() {
            // the seed of light, and a line under it
            let pulse = if still { 1.0 } else { 0.75 + 0.25 * (t * 2.4).sin() };
            self.ui.glow(cx, cy, 16.0 * pulse, ui::with_alpha(pal.ink, 0.22 * pulse));
            self.ui.circle(cx, cy, 2.0 * pulse, pal.ink);
            let a = anim::smoothstep(0.4, 1.2, t - at);
            let st = Style::new(Font::Regular, 13.0 * ts, ui::with_alpha(pal.soft, 0.8 * a));
            let line = "Return to awaken the garden.";
            let lw = self.ui.measure(line, st);
            self.ui.label(line, cx - lw * 0.5, cy + 22.0, st, TextFx::Appear { t: t - at - 0.4, stagger: 0.015, rise: 3.0 });
            let hit = self.ui.interact(ui::id("rite-seed"), Rect::new(cx - 40.0, cy - 30.0, 80.0, 70.0), CursorIcon::Hand);
            let typed = !self.ui.input.text.is_empty() || self.ui.input.take_key(Key::Enter);
            if hit.clicked || typed {
                if let Stage::Asleep { orb, .. } = &mut self.rite {
                    *orb = Some(Orb::new(t));
                }
            }
            return;
        }
        let mut o = orb.take().unwrap();
        // ---- typing into the dark
        let mut keys = std::mem::take(&mut self.ui.input.keys);
        let mut txt = std::mem::take(&mut self.ui.input.text);
        let mut submit = false;
        let mut back = false;
        if o.step == 3 && o.find.1 < 0.0 {
            // where you live: from the computer's own region, to begin with
            o.country = gate::country_index(&host.region());
            o.find.1 = 0.0;
        }
        // a parent somewhere else in the house: tab sends a link to their phone (on the
        // same Wi-Fi) where they can say yes
        if o.step == 5 && o.shatter_at.is_none() && keys.iter().any(|k| k.0 == Key::Tab) {
            keys.retain(|k| k.0 != Key::Tab);
            if self.consent_tether.is_none() {
                let who = o.name.text();
                self.consent_tether = crate::tether::Tether::start(&who, crate::tether::Mode::Consent(who.chars().take(24).collect()));
                if let Some(ct) = self.consent_tether.as_ref() {
                    host.set_clipboard_text(&ct.url);
                }
            }
        }
        if o.step == 5 && o.shatter_at.is_none() {
            let yes = self.consent_tether.as_ref().map_or(false, |c| c.shared.lock().map_or(false, |s| s.consent));
            if yes {
                o.shatter_at = Some(t);
                o.flash_at = t;
                self.consent_tether = None;
            }
        } else if o.step != 5 && self.consent_tether.is_some() {
            self.consent_tether = None;
        }
        {
            let edit = match o.step {
                0 => Some(&mut o.name),
                1 => Some(&mut o.pass),
                4 => Some(&mut o.birthday),
                5 => Some(&mut o.parent),
                _ => None,
            };
            if let Some(edit) = edit {
                let before = edit.text().chars().count();
                let r = edit.handle(&mut keys, &mut txt, host, t, false, None);
                let after = edit.text().chars().count();
                if o.step < 2 {
                    for _ in before..after {
                        o.born_chars.push(t);
                    }
                }
                submit |= r.submit;
                back |= r.escape;
            }
        }
        if o.step == 3 {
            // a few letters find a country by name
            for c in txt.drain(..) {
                if c.is_alphabetic() || c == ' ' {
                    if t - o.find.1 > 1.2 {
                        o.find.0.clear();
                    }
                    o.find.0.extend(c.to_lowercase());
                    o.find.1 = t;
                    let pre = o.find.0.clone();
                    if let Some(i) = gate::COUNTRIES.iter().position(|c| c.1.starts_with(&pre) || c.1.trim_start_matches("the ").starts_with(&pre)) {
                        o.country = i;
                    }
                }
            }
        }
        let n_c = gate::COUNTRIES.len();
        for (k, _, _) in keys.iter() {
            match k {
                Key::Enter if matches!(o.step, 2 | 3) => submit = true,
                Key::Escape if matches!(o.step, 2 | 3 | 6) => back = true,
                Key::Tab if o.step == 0 => submit = true,
                Key::Left | Key::Up if o.step == 3 => o.country = (o.country + n_c - 1) % n_c,
                Key::Right | Key::Down if o.step == 3 => o.country = (o.country + 1) % n_c,
                _ => {}
            }
        }
        self.ui.input.keys = keys;
        self.ui.input.text = txt;
        // the orb: a small dense ball of shivering dust; the pointer pulls its dust
        let (mx, my) = self.ui.mouse();
        let shake = if t - o.shake_at < 0.5 { (t - o.shake_at) * 60.0 } else { 0.0 };
        let sx = if shake > 0.0 { shake.sin() * 7.0 * (1.0 - (t - o.shake_at) / 0.5) } else { 0.0 };
        let ocx = cx + sx;
        let appear = if still { 1.0 } else { anim::spring_step(t - o.born, 9.0, 0.5) };
        let orb_hit = self.ui.interact(ui::id("rite-orb"), Rect::new(cx - 34.0, cy - 34.0, 68.0, 68.0), CursorIcon::Hand);
        if orb_hit.clicked {
            submit = true;
        }
        let pull = if self.ui.input.mouse_in { (1.0 - ((mx - cx).hypot(my - cy) / 220.0)).clamp(0.0, 1.0) } else { 0.0 };
        let r0 = 16.0 * appear;
        for j in 0..150 {
            let h1 = anim::hash01(j ^ 0x0b1);
            let h2 = anim::hash01(j ^ 0x0b2);
            let h3 = anim::hash01(j ^ 0x0b3);
            let a = h1 * std::f32::consts::TAU + if still { 0.0 } else { t * (0.6 + h2) };
            let rr = r0 * h3.sqrt();
            let mut x = ocx + a.cos() * rr;
            let mut y = cy + a.sin() * rr;
            if !still {
                x += (t * 47.0 + j as f32).sin() * 0.7;
                y += (t * 41.0 + j as f32 * 1.3).cos() * 0.7;
            }
            // magnetic: drawn toward the pointer
            x += (mx - x) * 0.18 * pull * h2;
            y += (my - y) * 0.18 * pull * h2;
            self.ui.circle(x, y, 0.55 + 0.4 * (1.0 - h3), ui::with_alpha(pal.ink, (0.45 + 0.55 * (1.0 - h3)) * appear));
        }
        let flash = (1.0 - (t - o.flash_at) / 0.35).clamp(0.0, 1.0);
        self.ui.glow(ocx, cy, 30.0 + 50.0 * flash, ui::with_alpha(pal.ink, 0.12 + 0.6 * flash));
        // the thorny gate: a dark vine winds round the seed (and shatters for a yes)
        if let Some(th) = o.thorns_at {
            let grow = if still { 1.0 } else { anim::smoothstep(0.0, 1.1, t - th) };
            self.draw_thorns(ocx, cy, grow, o.shatter_at.map(|s| t - s));
        }
        // what was typed circles the orb: the name as letters, the password as dots
        let name = o.name.text();
        let pass_n = o.pass.text().chars().count();
        let st = Style::new(Font::Regular, 15.0 * ts, pal.ink);
        if !name.is_empty() {
            let l = crate::text::layout_plain(&mut self.ui.fonts, &name, st, f32::INFINITY, 18.0 * ts);
            let rt = 40.0 + if o.step > 0 { 10.0 } else { 0.0 };
            let span = (l.w / rt).min(std::f32::consts::TAU * 0.9);
            let a0 = -std::f32::consts::FRAC_PI_2 - span * 0.5 + if still || o.step == 0 { 0.0 } else { t * 0.15 };
            let born = o.born_chars.clone();
            self.ui.text_ex(&l, 0.0, 0.0, if o.step == 0 { 1.0 } else { 0.55 }, TextFx::None, |g| {
                let mid = g.x + g.adv * 0.5;
                let a = a0 + mid / rt;
                let fresh = born.get(g.idx as usize).map_or(9.0, |b| t - b);
                let drop = if still || fresh > 0.4 { 0.0 } else { (1.0 - anim::spring_step(fresh, 20.0, 0.45)) * 14.0 };
                let (px, py) = (ocx + (rt + drop) * a.cos(), cy + (rt + drop) * a.sin() * 0.8);
                Some((px - mid, py - (g.y - g.size * 0.35), 1.0, 1.0))
            });
        }
        for j in 0..pass_n {
            let a = j as f32 / pass_n.max(1) as f32 * std::f32::consts::TAU + if still { 0.0 } else { t * 0.9 };
            let rt = 30.0;
            self.ui.glow(ocx + a.cos() * rt, cy + a.sin() * rt * 0.8, 4.0, ui::with_alpha(pal.ink, 0.3));
            self.ui.circle(ocx + a.cos() * rt, cy + a.sin() * rt * 0.8, 1.6, pal.ink);
        }
        // one quiet line under it, saying what it waits for
        let us = gate::COUNTRIES.get(o.country).map_or(false, |c| c.0 == "US");
        let ask = match o.step {
            0 => "your name".to_string(),
            1 => "your password".to_string(),
            2 => format!("a new garden for {}. enter to sow it", crate::accounts::tidy(&name)),
            3 => format!("where you live:  <  {}  >", gate::COUNTRIES.get(o.country).map_or("", |c| c.1)),
            4 => {
                let typed = o.birthday.text();
                let order = if us {
                    "mm dd yyyy"
                } else if o.country == gate::country_index("HU") {
                    "yyyy mm dd"
                } else {
                    "dd mm yyyy"
                };
                match gate::parse_birthday(&typed, us) {
                    Some((y, m, d)) => format!("your birthday:  {d} {} {y}", gate::month_name(m)),
                    None if typed.is_empty() => format!("your birthday ({order})"),
                    None => format!("your birthday:  {typed}"),
                }
            }
            5 => {
                let own = gate::COUNTRIES.get(o.country).map_or(gate::MIN_AGE, |c| c.2);
                if o.shatter_at.is_some() {
                    "thank you. the garden can grow".to_string()
                } else {
                    let y = o.parent.text();
                    match self.consent_tether.as_ref() {
                        Some(ct) => format!("under {own} here, a parent says yes first: they can open {} on a phone on this wi-fi (copied)", ct.url),
                        None => format!("under {own} here, a parent says yes first. a parent: your year of birth{}{}   (or tab: a link for their phone)", if y.is_empty() { "" } else { "  " }, y),
                    }
                }
            }
            _ => format!("yui is for people {} and over", gate::MIN_AGE),
        };
        let ast = Style::new(Font::Regular, 13.0 * ts, ui::with_alpha(pal.dim, 0.9 * appear));
        let aw = self.ui.measure(&ask, ast);
        self.ui.label(&ask, cx - aw * 0.5, cy + 74.0, ast, TextFx::None);
        if back {
            match o.step {
                0 => {
                    if let Stage::Asleep { orb, .. } = &mut self.rite {
                        *orb = None;
                    }
                    return;
                }
                5 | 6 => {
                    // back to the birthday (the thorns let go)
                    o.step = 4;
                    o.thorns_at = None;
                    o.parent.clear();
                }
                _ => o.step -= 1,
            }
        }
        // a parent said yes: the thorns shatter, then the garden is sown
        if let Some(sh) = o.shatter_at {
            if t - sh > 0.7 || still {
                let pass = o.pass.text();
                let born = gate::parse_birthday(&o.birthday.text(), us).map_or(0, |(y, m, d)| y as u32 * 10000 + m * 100 + d);
                let code = gate::COUNTRIES.get(o.country).map_or("", |c| c.0).to_string();
                match self.accounts.create(&name, &pass) {
                    Some(file) => {
                        self.accounts.set_gate(&name, born, &code, crate::model::now());
                        self.accounts.save();
                        self.sign_in(&name, file, false, true, (cx, cy));
                        return;
                    }
                    None => {
                        o.shake_at = t;
                        o.step = 0;
                        o.thorns_at = None;
                        o.shatter_at = None;
                    }
                }
            }
            submit = false;
        }
        if submit {
            o.flash_at = t;
            match o.step {
                0 => {
                    if !crate::accounts::tidy(&name).is_empty() {
                        o.step = 1;
                    } else {
                        o.shake_at = t;
                    }
                }
                1 => {
                    let pass = o.pass.text();
                    match self.accounts.check(&name, &pass) {
                        Check::Ok { file, admin } => {
                            self.sign_in(&name, file, admin, false, (cx, cy));
                            return;
                        }
                        Check::Wrong => {
                            o.shake_at = t;
                            o.pass.clear();
                        }
                        Check::Unknown => {
                            if pass.chars().count() >= 4 {
                                o.step = 2;
                            } else {
                                o.shake_at = t;
                            }
                        }
                    }
                }
                2 => o.step = 3,
                3 => o.step = 4,
                4 => match gate::parse_birthday(&o.birthday.text(), us) {
                    Some(bd) => match gate::verdict(gate::age_of(bd), o.country) {
                        gate::Verdict::Grow => {
                            let pass = o.pass.text();
                            let born = bd.0 as u32 * 10000 + bd.1 * 100 + bd.2;
                            let code = gate::COUNTRIES.get(o.country).map_or("", |c| c.0).to_string();
                            match self.accounts.create(&name, &pass) {
                                Some(file) => {
                                    self.accounts.set_gate(&name, born, &code, 0);
                                    self.accounts.save();
                                    self.sign_in(&name, file, false, true, (cx, cy));
                                    return;
                                }
                                None => {
                                    o.shake_at = t;
                                    o.step = 0;
                                }
                            }
                        }
                        gate::Verdict::Parent => {
                            o.step = 5;
                            o.thorns_at = Some(t);
                        }
                        gate::Verdict::TooYoung => {
                            o.step = 6;
                            o.thorns_at = Some(t);
                        }
                    },
                    None => o.shake_at = t,
                },
                5 => {
                    // a parent: a grown up's year of birth
                    let (ty, _, _) = gate::today();
                    let ok = o.parent.text().trim().parse::<i32>().map_or(false, |y| ty - y >= 18 && ty - y <= 110);
                    if ok {
                        o.shatter_at = Some(t);
                        o.flash_at = t;
                    } else {
                        o.shake_at = t;
                        o.parent.clear();
                    }
                }
                _ => {}
            }
        }
        if let Stage::Asleep { orb, .. } = &mut self.rite {
            *orb = Some(o);
        }
        self.ui.wants_frame = true;
    }

    /// Waking: a thread of light from the orb into the figure's chest, up to the star,
    /// back down; then a tether over to the trunk.
    fn awakening_ui(&mut self, age: f32, from: (f32, f32)) {
        if self.rite_still() {
            return;
        }
        let pal = self.ui.pal;
        let chest = self.figure_chest();
        let star = self.figure_star_rest();
        let feet = (chest.0, self.corner_place().y);
        let seg = |s: &mut App, a: (f32, f32), b: (f32, f32), u: f32, width: f32| {
            // a blinding head of light with a trail
            let n = 40;
            for j in 0..n {
                let v = j as f32 / n as f32 * u;
                let fade = 1.0 - (u - v) / u.max(0.001);
                let (x, y) = (a.0 + (b.0 - a.0) * v, a.1 + (b.1 - a.1) * v);
                s.ui.circle(x, y, width, ui::with_alpha(pal.ink, 0.25 + 0.75 * fade));
            }
            let (x, y) = (a.0 + (b.0 - a.0) * u, a.1 + (b.1 - a.1) * u);
            s.ui.glow(x, y, 16.0, ui::with_alpha(pal.ink, 0.6));
        };
        if age < 0.4 {
            seg(self, from, chest, anim::ease_in_out(age / 0.4), 1.2);
        } else if age < 0.8 {
            seg(self, chest, star, anim::ease_in_out((age - 0.4) / 0.4), 1.0);
        } else if age < 1.2 {
            if !self.wake_lit {
                // the husk breaks open and the star ignites
                self.wake_lit = true;
                self.figure_flash();
                self.burst(star.0, star.1, 26, 0.9);
                for j in 0..14 {
                    let a = j as f32 / 14.0 * std::f32::consts::TAU;
                    self.fx.push(Fx { x: star.0, y: star.1, vx: a.cos() * 60.0, vy: a.sin() * 60.0 - 10.0, life: 0.0, max: 0.8, size: 0.8, bright: 0.5, kind: FxKind::Fall(self.ground_y()) });
                }
            }
            seg(self, star, feet, anim::ease_in_out((age - 0.8) / 0.4), 0.9);
        }
        // the tether over to the trunk, wrapping round it, then gone
        let (t0, t1) = WAKE_TETHER;
        if age > t0 && age < WAKE_END - 0.6 {
            let (ox, oy, z) = self.tree_xf();
            let trunk = (ox, oy - 120.0 * z);
            let u = anim::ease_out_cubic(((age - t0) / (t1 - t0)).clamp(0.0, 1.0));
            let fade = 1.0 - anim::smoothstep(WAKE_END - 1.4, WAKE_END - 0.6, age);
            let n = 90;
            let mid = ((chest.0 + trunk.0) * 0.5, chest.1.min(trunk.1) - 90.0);
            for j in 0..(n as f32 * u) as usize {
                let v = j as f32 / n as f32;
                let q = 1.0 - v;
                let (x, y) = (q * q * chest.0 + 2.0 * q * v * mid.0 + v * v * trunk.0, q * q * chest.1 + 2.0 * q * v * mid.1 + v * v * trunk.1);
                let wave = (v * 18.0 - self.time * 6.0).sin() * 2.2;
                self.ui.circle(x, y + wave, 0.7, ui::with_alpha(pal.ink, 0.65 * fade));
            }
            if u >= 1.0 {
                // wound around the trunk
                for j in 0..40 {
                    let v = j as f32 / 40.0;
                    let a = v * 14.0;
                    self.ui.circle(trunk.0 + a.cos() * 7.0 * z.max(0.6), trunk.1 + v * 60.0 * z + a.sin() * 2.0, 0.7, ui::with_alpha(pal.ink, 0.6 * fade));
                }
            }
        }
        // the canopy bursts open: a shower of loose leaves
        let b = age - WAKE_BLOOM;
        if (0.0..1.0).contains(&b) && !self.tree.particles.is_empty() {
            let (ox, oy, z) = self.tree_xf();
            let ground = self.ground_y();
            let mut rng = anim::Rng::new((self.time * 733.0) as u64);
            for _ in 0..6 {
                let p = self.tree.particles[rng.int(self.tree.particles.len())];
                if p.c > 0.5 {
                    continue;
                }
                self.fx.push(Fx {
                    x: p.x * z + ox,
                    y: p.y * z + oy,
                    vx: rng.range(-12.0, 12.0),
                    vy: rng.range(-20.0, 5.0),
                    life: 0.0,
                    max: rng.range(1.2, 2.2),
                    size: 0.6,
                    bright: 0.8,
                    kind: FxKind::Fall(ground),
                });
            }
        }
        self.ui.wants_frame = true;
    }

    /// Sleeping: the names fall as ash, the star crumbles at the end.
    fn slumber_ui(&mut self, age: f32) {
        let still = self.rite_still();
        if age >= SLEEP_ASH && !self.ash_fell {
            self.ash_fell = true;
            if !still {
                let ground = self.ground_y();
                let names = std::mem::take(&mut self.last_labels);
                let mut rng = anim::Rng::new(0xa54);
                for snap in names {
                    let (x, y, w) = (snap.tx, snap.y, snap.tw);
                    let (lx0, ly0, lx1, ly1) = snap.line;
                    // the letters lose hold and drift off as dust
                    let n = (w / 2.5) as usize;
                    for _ in 0..n {
                        self.fx.push(Fx {
                            x: x + rng.range(0.0, w),
                            y: y + rng.range(-5.0, 5.0),
                            vx: rng.range(-14.0, 14.0),
                            vy: rng.range(-10.0, 4.0),
                            life: -rng.range(0.0, 0.3),
                            max: rng.range(1.0, 1.8),
                            size: 0.55,
                            bright: 0.75,
                            kind: FxKind::Drift(rng.range(0.0, 6.0)),
                        });
                    }
                    // the lines break apart and rain down
                    let len = (lx1 - lx0).hypot(ly1 - ly0);
                    for k in 0..(len / 4.0) as usize {
                        let u = k as f32 * 4.0 / len.max(1.0);
                        self.fx.push(Fx {
                            x: lx0 + (lx1 - lx0) * u,
                            y: ly0 + (ly1 - ly0) * u,
                            vx: 0.0,
                            vy: rng.range(0.0, 20.0),
                            life: -rng.range(0.0, 0.25),
                            max: 1.6,
                            size: 0.5,
                            bright: 0.6,
                            kind: FxKind::Fall(ground),
                        });
                    }
                }
            }
        }
        let fig = self.fig_rite();
        if fig.crumble > 0.0 && !self.star_crumbled {
            self.star_crumbled = true;
            if !still {
                let p = self.figure_star_rest();
                let ground = self.ground_y();
                let mut rng = anim::Rng::new(0xa55);
                for _ in 0..26 {
                    self.fx.push(Fx {
                        x: p.0 + rng.range(-5.0, 5.0),
                        y: p.1 + rng.range(-5.0, 5.0),
                        vx: rng.range(-8.0, 8.0),
                        vy: rng.range(0.0, 15.0),
                        life: 0.0,
                        max: 1.4,
                        size: 0.6,
                        bright: 0.45,
                        kind: FxKind::Fall(ground),
                    });
                }
            }
        }
        self.ui.wants_frame = true;
    }

    /// Start the right ritual for how the app opened.
    pub(super) fn begin_rites(&mut self, signed_in: bool) {
        self.rite = Stage::Sowing { at: self.time, full: signed_in };
        self.sow_struck = false;
        self.sow_lit = false;
    }

    /// A hold on the star signs out (a click opens settings).
    pub(super) fn star_held(&mut self, held_for: f32) -> f32 {
        let p = (held_for / 0.9).clamp(0.0, 1.0);
        if p >= 1.0 {
            self.sign_out();
        }
        p
    }

    pub(super) fn reset_rite_marks(&mut self) {
        self.wake_lit = false;
        self.ash_fell = false;
        self.star_crumbled = false;
    }

    /// Whether the signed in person is the test account.
    pub(super) fn is_admin(&self) -> bool {
        self.admin
    }

    pub(super) fn accounts_load() -> Accounts {
        Accounts::load()
    }
}
