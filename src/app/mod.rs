//! The Yui application: world, navigation and views.
//!
//! Layout of the module:
//! - `mod.rs`      app state, frame loop, the living tree, navigation, annotations,
//!                 breadcrumb, lower-right control region, toasts
//! - `chat.rs`     conversations: messages, smooth scrolling, composer
//! - `overlays.rs` message search, profiles, menus, image viewer
//! - `garden.rs`   settings as a garden: a stalk, buds for the categories, branches
//! - `sphere.rs`   go anywhere (ctrl + k) as a sphere of dots with results around it
//! - `voice.rs`    voice rooms and the audio-responsive landscape
//! - `lists.rs`    saved library and updates (activity center)
//! - `intro.rs`    the first launch: a few words, a name, a picture, the tree grows

mod ceremony;
mod chat;
mod chorus;
mod community;
mod corner;
mod echo;
mod expr;
mod fell;
mod fossil;
pub use fossil::fossil_file_ok;
pub use vine::{prepare as prepare_sticker, sticker_file_ok, stickers_dir, VINE_BUDS};
mod garden;
mod gate;
mod grove;
mod hints;
mod hud;
mod intro;
mod keys;
mod lists;
mod living;
mod lock;
mod moss;
mod nest;
mod overlays;
mod play;
mod pool;
mod power;
mod prune;
mod pulse;
mod share;
mod sphere;
mod tend;
mod tether_ui;
mod thread;
mod titlebar;
mod vine;
mod voice;
mod weaver;

use crate::anim::{self, Spring};
use crate::autotest::AutoTest;
use crate::demo::{self, Sim, SimEvent};
use crate::font::Font;
use crate::model::*;
use crate::persist::{self, Saver};
use crate::platform::{App as PlatformApp, CursorIcon, Event, Host, Key, MouseButton, Pace};
use crate::render::{BgParams, FrameData, GrassParams, Particle, Renderer, TreeParams};
use crate::text::Style;
use crate::ui::{self, Color, Icon, Rect, TextFx, Ui};
use crate::world::{self, BranchSpec, GrassGeom, TreeGeom, MAX_SUBS};
use std::collections::HashMap;

pub use chat::ChatState;
pub use overlays::Overlay;
pub use voice::Voice;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Branch {
    Community(Id),
    Messages,
    Friends,
    Saved,
    Updates,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    Home,
    Branch(Branch),
    Channel(Id),
    Voice(Id),
    Saved,
    Updates,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SubTarget {
    Channel(Id),
    User(Id),
    None,
}

pub struct Cam {
    pub ax: Spring,
    pub ay: Spring,
    pub cx: Spring,
    pub cy: Spring,
    pub zoom: Spring,
    /// 0 down at the meadow, 1 up in a crown. Moves with the same spring as the rest
    /// of the camera, so it reads as how far along the dive is.
    pub dive: Spring,
}

/// A camera target zoomed in past this (log scale) is looking into a crown.
const CROWN_ZOOM: f32 = 0.1;

impl Cam {
    fn new() -> Cam {
        let p = (6.5, 0.92);
        Cam { ax: Spring::new(0.4, p), ay: Spring::new(1.0, p), cx: Spring::new(0.0, p), cy: Spring::new(0.0, p), zoom: Spring::new(0.0, p), dive: Spring::new(0.0, p) }
    }
    fn set(&mut self, t: (f32, f32, f32, f32, f32)) {
        self.ax.set(t.0);
        self.ay.set(t.1);
        self.cx.set(t.2);
        self.cy.set(t.3);
        self.zoom.set(t.4);
        self.dive.set(if t.4 > CROWN_ZOOM { 1.0 } else { 0.0 });
    }
    fn snap(&mut self, t: (f32, f32, f32, f32, f32)) {
        self.ax.snap(t.0);
        self.ay.snap(t.1);
        self.cx.snap(t.2);
        self.cy.snap(t.3);
        self.zoom.snap(t.4);
        self.dive.snap(if t.4 > CROWN_ZOOM { 1.0 } else { 0.0 });
    }
    fn update(&mut self, dt: f32) {
        self.ax.update(dt);
        self.ay.update(dt);
        self.cx.update(dt);
        self.cy.update(dt);
        self.zoom.update(dt);
        self.dive.update(dt);
    }
    fn settled(&self) -> bool {
        self.ax.settled() && self.ay.settled() && self.cx.settled() && self.cy.settled() && self.zoom.settled() && self.dive.settled()
    }
}

pub struct Toast {
    pub id: u64,
    pub born: f32,
    pub title: String,
    pub body: String,
    pub channel: Id,
    pub message: Id,
    pub count: usize,
}

pub struct Fx {
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
    pub life: f32,
    pub max: f32,
    pub size: f32,
    pub bright: f32,
    pub kind: FxKind,
}

/// How an effect particle moves.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FxKind {
    /// Out from a point, slowing.
    Burst,
    /// Drifts out, then down, swaying (its phase).
    Petal(f32),
    /// Drawn in toward a point (dots gathering onto what the pointer rests on).
    Seek(f32, f32),
    /// Straight down like a waterfall of dust, gone before it reaches this y.
    Fall(f32),
    /// A leaf shaken loose: tossed off, then down through the air swaying, to rest a
    /// moment on the grass at this y (and its phase).
    Shed(f32, f32),
    /// Sifting down like snow: it holds where it is for a moment, then drifts down at
    /// its own slow speed, swaying a little, gone before it reaches the ground
    /// (ground y, speed, hold).
    Sift(f32, f32, f32),
    /// A leaf particle let go of by the tree: up and away on the air (its phase).
    Drift(f32),
}

/// A name on the tree as it was drawn: where its text starts, its middle y and width,
/// its connector (from by the name to the tree), the text, where its top is drawn and
/// its size, and its id.
#[derive(Clone, Debug)]
pub struct LabelSnap {
    pub tx: f32,
    pub y: f32,
    pub tw: f32,
    pub line: (f32, f32, f32, f32),
    pub text: String,
    pub ty: f32,
    pub size: f32,
    pub id: u64,
}

/// One annotation (label + connector line to a tree region).
#[derive(Clone, Debug)]
pub struct Label {
    pub text: String,
    pub anchor: (f32, f32),
    pub side: f32,
    pub region: Option<(usize, Option<usize>)>,
    pub target: LabelTarget,
    pub emphasis: f32,
    pub dot: bool,
    pub count: usize,
    pub voice: usize,
    pub icon: Option<Icon>,
    /// The line must reach past this x (the silhouette's outer edge on this side).
    pub edge_x: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LabelTarget {
    Branch(Branch),
    Channel(Id),
    User(Id),
}

pub struct App {
    pub r: Renderer,
    pub ui: Ui,
    /// The text size as shown: it eases to the setting instead of jumping.
    ts_now: Spring,
    /// The world's size (device px): the window less Yui's own title bar.
    fb_w: u32,
    fb_h: u32,
    /// The whole window's height, and the title bar's (0: the system draws a frame).
    win_h: u32,
    bar_px: u32,
    custom_frame: bool,
    scale: f32,
    pub time: f32,
    // world
    tree: TreeGeom,
    tree_key: u64,
    lobes: Vec<Branch>,
    subs: Vec<Vec<SubTarget>>,
    grass: GrassGeom,
    grass_key: (u32, u32),
    stars_key: (u32, u32),
    cam: Cam,
    region_hl: Vec<[f32; 4]>,
    hover_region: Option<(usize, Option<usize>)>,
    label_hover: Option<(usize, Option<usize>)>,
    tree_focus: Option<usize>,
    // data
    pub store: Store,
    saver: Saver,
    sim: Sim,
    // navigation
    pub view: View,
    history: Vec<View>,
    view_changed_at: f32,
    // views
    chats: HashMap<Id, ChatState>,
    pub composer: crate::textedit::TextEdit,
    composer_mode: chat::ComposerMode,
    composer_for: Option<Id>,
    pending_attachments: Vec<Attachment>,
    /// When the last message was sent (the send button's impulse ring).
    sent_at: f32,
    pub overlay: Overlay,
    pub voice: Voice,
    toasts: Vec<Toast>,
    fx: Vec<Fx>,
    avatars: HashMap<Id, Vec<(f32, f32, f32)>>,
    /// Halftoned profile pictures, per (user, dots across).
    pic_dots: HashMap<(Id, u32), Vec<(f32, f32, f32)>>,
    intro: Option<intro::Intro>,
    /// The open thread drawer, if any.
    thread: Option<thread::ThreadView>,
    /// Toast positions (they drop in and the stack slides to make room).
    toast_y: HashMap<u64, Spring>,
    /// When a grouped toast's count last changed (its badge pops).
    toast_bump: HashMap<u64, f32>,
    /// Screen sharing (the stage in the voice room) and what the UI asked of it.
    share: Option<share::Share>,
    share_req: Option<share::ShareReq>,
    share_origin: Rect,
    /// Where each person in the call is drawn (x, y, radius), springing between layouts.
    voice_spots: HashMap<Id, [Spring; 3]>,
    voice_ctl_y: Spring,
    /// The system wide shortcuts as last claimed, and which are live.
    globals: keys::Globals,
    /// Binds held down right now (push to talk): the action and its key.
    held_binds: Vec<(crate::binds::Action, Key)>,
    /// The last voice room joined (a bind goes back to it).
    last_voice: Option<Id>,
    /// Low contrast: where the scattered dots gather back (the hovered thing), springing
    /// from one to the next.
    gather: [Spring; 4],
    gather_k: Spring,
    gather_for: Option<ui::Id>,
    /// Each branch's curl, size and lean (see living.rs).
    lobe_fx: Vec<living::LobeFx>,
    /// The pointer's smoothed velocity (logical px/s) and where it was last frame.
    wake: [f32; 2],
    wake_prev: (f32, f32),
    /// Leaves owed to a fast pointer through the crown (shaken loose one by one).
    shed_owed: f32,
    /// The branch (regions first..last, and how much it leans) reaching for the
    /// pointer, and the one it has just left settling back.
    reach: [(Option<(f32, f32)>, Spring, f32); 2],
    /// When the tree next lets a leaf go.
    leaf_at: f32,
    /// A seed landed: where (world) and when.
    ripple: Option<(f32, f32, f32)>,
    /// A branch broken off and floating to the middle.
    breakaway: Option<living::Breakaway>,
    /// People in voice rooms hanging as lanterns on the tree, by (room, person).
    lanterns: HashMap<(Id, Id), living::Lantern>,
    /// After the first frame, a new lantern drops in (before it, they're just there).
    lanterns_seen: bool,
    /// Reactions on their way from the figure to a message: (message, kind, since, from).
    reaction_flights: Vec<(Id, u8, f32, (f32, f32))>,
    /// Sent messages flying to their branches, and the flowers where they landed.
    seeds: Vec<living::Seed>,
    flowers: Vec<living::Flower>,
    /// Pictures that arrived while Yui was open come as closed buds; these were opened:
    /// (message, attachment) and when.
    blooms: HashMap<(Id, usize), f32>,
    /// When this session began (unix seconds): pictures from before it are open.
    session_ts: i64,
    /// The window going to another display: (which, since when), and whether it has
    /// moved yet (it dissolves, moves, and gathers again).
    migrate: Option<(usize, f32)>,
    migrate_moved: bool,
    /// The devices from settings are in use (applied once the host is at hand).
    devices_set: bool,
    /// Where the names on the tree were put this frame: (what, text x, y, width, side).
    label_spots: Vec<(LabelTarget, f32, f32, f32, f32)>,
    /// The watch wisp: a loop round the pointer after a click (when, where), and the
    /// last catch it flared for.
    wisp_loop: Option<(f32, (f32, f32))>,
    wisp_cycle: u64,
    /// Voice groves whose firefly is resting (the music paused).
    firefly_paused: std::collections::HashSet<Id>,
    /// A place's rules, shown as a constellation before its branch opens.
    rules: Option<community::Rules>,
    /// Felling the tree (quitting): the pickaxe and everything after; the hold at the
    /// foot of the trunk that brings it, the glow there, and where the strike blew the
    /// grass flat (x, when).
    fell: Option<fell::Fell>,
    /// A press low by the foot: when, and whether on the foot itself (a click there
    /// opens the roots).
    fell_press: Option<(f32, bool)>,
    /// The pickaxe in the hand before any felling: grip, angle, the angle's speed.
    fell_axe: [f32; 4],
    fell_glow: Spring,
    breeze_at_strike: Option<(f32, f32)>,
    /// The rituals: opening, asleep (signed out), waking, sleeping (see ceremony.rs).
    rite: ceremony::Stage,
    accounts: crate::accounts::Accounts,
    /// Signed in with the test account (it keeps every place).
    admin: bool,
    sow_struck: bool,
    sow_lit: bool,
    wake_lit: bool,
    ash_fell: bool,
    star_crumbled: bool,
    /// The names on the tree last frame (where, their text and their line), so they
    /// can fall as ash or come apart when the tree is felled.
    last_labels: Vec<LabelSnap>,
    /// Mentions as light: rings running up the trunk and the stars they leave.
    pulse: pulse::PulseState,
    /// Hanging groves: how far the leaves have parted under each voice room.
    arch_open: HashMap<Id, Spring>,
    /// Labels that fall into place on hover, the ghost pickaxe, the star's breath.
    hints: hints::Hints,
    /// Photosynthesis (holding still) and dormant vector mode (lines for dust).
    power: power::Power,
    /// The stippled lock in the grass during a call.
    lock: lock::LockState,
    /// Reactions, a place's own emoji, stickers, fruit, moving pictures.
    expr: expr::ExprState,
    /// When you last took on (or put down) a persona.
    persona_at: f32,
    /// Voice rooms big enough to be a Chorus Node.
    choruses: std::collections::HashMap<Id, chorus::Chorus>,
    /// The moss round pictures (its corners follow them on springs).
    moss: moss::Mosses,
    /// The keepers' tools: the fox, the shears, the root system.
    tend: tend::Tend,
    /// The Weaver's loom, when open.
    weaver: Option<weaver::Loom>,
    /// Music in the voice rooms (the Echo Chamber).
    echo: echo::Echo,
    /// Places left, as fossils in the grass.
    fossils: fossil::Fossils,
    /// A conversation tethered to phones on the local network.
    tether: Option<tether_ui::TetherState>,
    /// A parent's yes, asked for on their phone (the thorny gate).
    consent_tether: Option<crate::tether::Tether>,
    /// The Ghost HUD over a game.
    hud: hud::HudState,
    /// The last frame that drew the world, how long a resting window waits between
    /// such frames (0 while it is awake), and whether anything arrived since.
    full_at: f32,
    rest_for: f32,
    stirred: bool,
    /// What you seem to be doing (music, a game), looked at every few seconds.
    activity_now: Option<(u8, String)>,
    activity_at: f32,
    /// Quiet moderation: (community, person) quieted or removed, and since when.
    quieted: HashMap<(Id, Id), f32>,
    removed: HashMap<(Id, Id), f32>,
    /// The last little breeze through the grass (x, when, strength).
    breeze: [f32; 3],
    /// Unread counts on the tree's labels, and when each last went up (for the pop).
    badge_seen: HashMap<u64, (usize, f32)>,
    /// You, in the bottom right corner.
    corner: corner::Corner,
    /// The last conversation that was open (the share's chat dock shows it).
    last_text: Option<Id>,
    /// How many communities the tree was grown for, when it last regrew, and when it
    /// reached full bloom (25).
    tree_communities: usize,
    tree_regrow: f32,
    regrow_from: f32,
    bloom_at: f32,
    /// Messages breaking up into particles: (channel, message, since, hide only).
    dissolving: Vec<(Id, Id, f32, bool)>,
    /// Messages a keeper is pruning: their dust, the shears, the cut.
    prunes: prune::Prunes,
    /// The Echo Pool is open (the tree steps aside for it at home).
    pool_open: bool,
    /// The Spore Vine by the figure: stickers kept as fruit.
    vine: vine::VineState,
    /// Last time expired messages were looked for.
    expiry_check: f32,
    /// The audio settings meter asked for the microphone this frame.
    mic_meter: bool,
    /// What the microphone actually is right now.
    mic_host_on: bool,
    images: chat::ImageCache,
    lists: HashMap<Id, lists::ListState>,
    autotest: Option<AutoTest>,
    minimized: bool,
    focused: bool,
    last_input: f32,
    fps: (f32, f32, u32),
    frame_ms: f32,
    quit: bool,
    pub media_dir: std::path::PathBuf,
}

impl App {
    /// Moving to another display: the window dissolves into dust that blows toward
    /// the other screen, moves there, and the dust gathers back in as it reappears.
    fn tend_migration(&mut self, host: &mut dyn Host) {
        let Some((i, at)) = self.migrate else { return };
        let still = self.motion() <= 0.0 || self.store.settings.reduced_motion;
        if still {
            host.move_to_monitor(i);
            self.migrate = None;
            return;
        }
        let tt = self.time - at;
        let (w, h) = self.logical();
        let mut rng = anim::Rng::new((self.time * 1000.0) as u64 ^ 0x6d16);
        // which way the other screen is
        let mons = host.monitors();
        let dir = match (mons.iter().find(|m| m.current), mons.get(i)) {
            (Some(a), Some(b)) => {
                if b.x + b.w / 2 >= a.x + a.w / 2 {
                    1.0
                } else {
                    -1.0
                }
            }
            _ => 1.0,
        };
        if tt < 0.3 {
            if self.fx.len() < 900 && tt < self.ui.dt * 1.5 {
                for _ in 0..260 {
                    let (x, y) = (rng.range(0.0, w), rng.range(0.0, h));
                    self.fx.push(Fx {
                        x,
                        y,
                        vx: dir * rng.range(260.0, 620.0),
                        vy: rng.range(-40.0, 40.0),
                        life: 0.0,
                        max: rng.range(0.3, 0.5),
                        size: rng.range(0.5, 0.9),
                        bright: 0.8,
                        kind: FxKind::Burst,
                    });
                }
            }
            host.set_opacity(1.0 - anim::ease_in_out(tt / 0.3));
        } else if !self.migrate_moved {
            host.set_opacity(0.0);
            host.move_to_monitor(i);
            self.migrate_moved = true;
            // the dust comes in from the side it left by and gathers
            for _ in 0..220 {
                let (tx, ty) = (rng.range(w * 0.1, w * 0.9), rng.range(h * 0.1, h * 0.9));
                let x = if dir > 0.0 { rng.range(-80.0, 0.0) } else { rng.range(w, w + 80.0) };
                self.fx.push(Fx { x, y: ty + rng.range(-60.0, 60.0), vx: 0.0, vy: 0.0, life: 0.0, max: rng.range(0.4, 0.6), size: rng.range(0.5, 0.9), bright: 0.8, kind: FxKind::Seek(tx, ty) });
            }
        } else if tt < 0.72 {
            let k = (tt - 0.3) / 0.42;
            host.set_opacity(anim::ease_out_cubic(k));
        } else {
            host.set_opacity(1.0);
            self.migrate = None;
            self.migrate_moved = false;
        }
        self.ui.wants_frame = true;
    }
    pub fn new(mut r: Renderer, host: &mut dyn Host, w: u32, h: u32, scale: f32) -> App {
        let custom_frame = host.custom_frame();
        let bar_px = if custom_frame { (titlebar::BAR * scale).round() as u32 } else { 0 };
        let win_h = h;
        let h = h.saturating_sub(bar_px).max(1);
        r.resize(w, h);
        let media_dir = persist::data_dir().join("media");
        // Who is here: someone who stayed signed in opens their world; otherwise the
        // garden sleeps (a world of nobody's, not saved) until someone signs in.
        let mut accounts = crate::accounts::Accounts::load();
        let scripted_run = cfg!(feature = "autotest") && std::env::var("YUI_AUTOTEST").is_ok();
        if scripted_run && std::env::var("YUI_LOGIN").is_err() && accounts.signed_in.is_none() {
            // scripted test runs are signed in as the test account unless they test signing in
            accounts.signed_in = crate::accounts::ADMIN.map(|a| a.0.to_string());
        }
        let stayed = accounts.stayed();
        let world_file = stayed.as_ref().map(|s| s.0.clone()).unwrap_or_default();
        let admin = stayed.as_ref().map(|s| s.1).unwrap_or(false);
        let loaded = if world_file.is_empty() { None } else { persist::load_world(&world_file) };
        let fresh = loaded.is_none();
        let mut store = loaded.unwrap_or_else(|| demo::build(&media_dir));
        // a garden from before this round gets its newer parts (only what is missing)
        demo::seed_round(&mut store, &media_dir);
        if admin && fresh {
            let me = store.me;
            if let Some(u) = store.user_mut(me) {
                u.name = "admin".into();
            }
        }
        if fresh {
            // The opening and the sign in welcome a new world now; the old introduction
            // only plays when a scripted test asks for it.
            let scripted = cfg!(feature = "autotest") && std::env::var("YUI_AUTOTEST").is_ok() && std::env::var("YUI_INTRO").is_err();
            store.settings.onboarded = !(scripted_run && std::env::var("YUI_INTRO").is_ok());
            // Scripted runs can start with a grove of a given size (tests of the 25 cap).
            if scripted {
                if let Some(n) = std::env::var("YUI_GROVE").ok().and_then(|v| v.parse::<usize>().ok()) {
                    let mut i = store.communities.len();
                    while i < n.min(world::MAX_COMMUNITIES) {
                        store.create_community(&format!("grove {i}"));
                        i += 1;
                    }
                }
            }
        }
        let intro = if store.settings.onboarded { None } else { Some(intro::Intro::new(&store, 0.0)) };
        let sim = Sim::new(&store);
        let lw = w as f32 / scale;
        let mut ui = Ui::new(r.atlas_size());
        ui.scale = scale;
        let grass = world::build_grass(lw, store.settings.grass_density, 11, corner::MEADOW_KEEP);
        let store_text_scale = store.settings.text_scale.clamp(0.8, 1.5);
        let mut app = App {
            r,
            ui,
            fb_w: w,
            fb_h: h,
            win_h,
            bar_px,
            custom_frame,
            scale,
            time: 0.0,
            tree: world::build_tree(&[BranchSpec { key: 1, weight: 0.5, subs: 1, dormant: false }], 1.0, 7, 0),
            tree_key: 0,
            lobes: Vec::new(),
            subs: Vec::new(),
            grass,
            grass_key: (0, 0),
            stars_key: (0, 0),
            cam: Cam::new(),
            region_hl: vec![[0.0; 4]; world::REGIONS],
            hover_region: None,
            label_hover: None,
            tree_focus: None,
            store,
            saver: Saver::new(&world_file),
            sim,
            view: View::Home,
            history: Vec::new(),
            view_changed_at: 0.0,
            chats: HashMap::new(),
            composer: Default::default(),
            composer_mode: chat::ComposerMode::Normal,
            composer_for: None,
            pending_attachments: Vec::new(),
            sent_at: -10.0,
            overlay: Overlay::None,
            voice: Voice::new(),
            toasts: Vec::new(),
            fx: Vec::new(),
            avatars: HashMap::new(),
            pic_dots: HashMap::new(),
            intro,
            thread: None,
            dissolving: Vec::new(),
            prunes: Default::default(),
            pool_open: false,
            vine: Default::default(),
            expiry_check: 0.0,
            toast_y: HashMap::new(),
            toast_bump: HashMap::new(),
            share: None,
            share_req: None,
            share_origin: Rect::new(0.0, 0.0, 1.0, 1.0),
            voice_spots: HashMap::new(),
            voice_ctl_y: Spring::new(0.0, anim::BLOOM),
            globals: keys::Globals::default(),
            held_binds: Vec::new(),
            last_voice: None,
            gather: std::array::from_fn(|_| Spring::new(0.0, (16.0, 0.85))),
            gather_k: Spring::new(0.0, (12.0, 0.9)),
            gather_for: None,
            lobe_fx: Vec::new(),
            wake: [0.0; 2],
            wake_prev: (0.0, 0.0),
            shed_owed: 0.0,
            reach: [(None, Spring::new(0.0, anim::HOVER), 1.0), (None, Spring::new(0.0, anim::HOVER), 1.0)],
            leaf_at: 3.0,
            ripple: None,
            breakaway: None,
            lanterns: HashMap::new(),
            lanterns_seen: false,
            reaction_flights: Vec::new(),
            seeds: Vec::new(),
            flowers: Vec::new(),
            blooms: HashMap::new(),
            session_ts: crate::model::now(),
            migrate: None,
            migrate_moved: false,
            devices_set: false,
            label_spots: Vec::new(),
            wisp_loop: None,
            wisp_cycle: 0,
            firefly_paused: std::collections::HashSet::new(),
            rules: None,
            fell: None,
            fell_press: None,
            fell_axe: [0.0, 0.0, -0.45, 0.0],
            fell_glow: Spring::new(0.0, (12.0, 0.8)),
            breeze_at_strike: None,
            rite: ceremony::Stage::Awake,
            accounts: crate::accounts::Accounts::default(),
            admin: false,
            sow_struck: false,
            sow_lit: false,
            wake_lit: false,
            ash_fell: false,
            star_crumbled: false,
            last_labels: Vec::new(),
            pulse: Default::default(),
            arch_open: HashMap::new(),
            hints: Default::default(),
            power: Default::default(),
            lock: Default::default(),
            expr: Default::default(),
            persona_at: -10.0,
            choruses: std::collections::HashMap::new(),
            moss: Default::default(),
            tend: Default::default(),
            weaver: None,
            echo: Default::default(),
            fossils: Default::default(),
            tether: None,
            consent_tether: None,
            hud: Default::default(),
            full_at: 0.0,
            rest_for: 0.0,
            stirred: false,
            activity_now: None,
            activity_at: 1.0,
            quieted: HashMap::new(),
            removed: HashMap::new(),
            breeze: [0.0, -100.0, 0.0],
            badge_seen: HashMap::new(),
            corner: corner::Corner::new(0x5eed_c0e2),
            last_text: None,
            tree_communities: 0,
            tree_regrow: -100.0,
            regrow_from: 0.45,
            bloom_at: -100.0,
            mic_meter: false,
            ts_now: Spring::new(store_text_scale, anim::SUBTLE),
            mic_host_on: false,
            images: chat::ImageCache::default(),
            lists: HashMap::new(),
            autotest: AutoTest::from_env(),
            minimized: false,
            focused: true,
            last_input: 0.0,
            fps: (0.0, 0.0, 0),
            frame_ms: 0.0,
            quit: false,
            media_dir,
        };
        app.r.resize(w, h);
        app.sync_tree();
        let t = app.cam_target();
        app.cam.snap(t);
        // Start a touch zoomed out so the first frame eases in.
        if app.motion() > 0.01 {
            app.cam.zoom.snap(t.4 - 0.08);
            app.cam.zoom.set(t.4);
        }
        app.saver.save(&app.store);
        app.admin = admin;
        let signed_in = stayed.is_some();
        app.accounts = accounts;
        // every opening sows the garden again (scripted runs skip it unless they ask)
        if !scripted_run || std::env::var("YUI_SOW").is_ok() || !signed_in {
            app.begin_rites(signed_in);
        }
        host.set_title("Yui");
        app
    }

    pub fn logical(&self) -> (f32, f32) {
        (self.fb_w as f32 / self.scale, self.fb_h as f32 / self.scale)
    }

    /// How much things move. Reduced motion keeps the plain transitions (calmed: no
    /// bounce, a little slower) and stills everything that only moves to be alive.
    pub fn motion(&self) -> f32 {
        let m = self.store.settings.motion.clamp(0.0, 1.5);
        if self.store.settings.reduced_motion {
            m * 0.6
        } else {
            m
        }
    }

    pub fn ts(&self) -> f32 {
        self.ts_now.pos.clamp(0.8, 1.5)
    }

    // ------------------------------------------------------------------ tree mapping

    fn branch_order(&self) -> Vec<Branch> {
        let specials = [Branch::Updates, Branch::Messages, Branch::Friends, Branch::Saved];
        let coms: Vec<Branch> = self.store.communities.iter().map(|c| Branch::Community(c.id)).collect();
        let mut out = Vec::new();
        let n = specials.len().max(coms.len());
        for i in 0..n {
            if i < specials.len() {
                out.push(specials[i]);
            }
            if i < coms.len() {
                out.push(coms[i]);
            }
        }
        out.truncate(world::MAX_LOBES);
        out
    }

    fn subs_for(&self, b: Branch) -> Vec<SubTarget> {
        let mut v: Vec<SubTarget> = match b {
            Branch::Community(c) => self.store.community_channels(c).into_iter().map(SubTarget::Channel).collect(),
            Branch::Messages => self.store.dms().into_iter().map(SubTarget::Channel).collect(),
            Branch::Friends => self.store.friends().into_iter().map(SubTarget::User).collect(),
            _ => vec![SubTarget::None],
        };
        if v.is_empty() {
            v.push(SubTarget::None);
        }
        v.truncate(MAX_SUBS);
        v
    }

    pub fn branch_name(&self, b: Branch) -> String {
        match b {
            Branch::Community(c) => self.store.community(c).map(|c| c.name.clone()).unwrap_or_default(),
            Branch::Messages => "messages".into(),
            Branch::Friends => "friends".into(),
            Branch::Saved => "saved".into(),
            Branch::Updates => "updates".into(),
        }
    }

    fn branch_weight(&self, b: Branch) -> f32 {
        match b {
            Branch::Community(c) => self.store.community(c).map(|c| (c.members.len() as f32 / 9.0).min(1.0)).unwrap_or(0.5),
            Branch::Messages => 0.6,
            Branch::Friends => 0.5,
            Branch::Saved => 0.15,
            Branch::Updates => 0.2,
        }
    }

    /// Rebuild the tree geometry when the shape of the user's world changes.
    fn sync_tree(&mut self) {
        let lobes = self.branch_order();
        let subs: Vec<Vec<SubTarget>> = lobes.iter().map(|&b| self.subs_for(b)).collect();
        let density = self.store.settings.particle_density;
        let mut key = anim::hash64((density * 100.0) as u64);
        for (b, s) in lobes.iter().zip(subs.iter()) {
            let k = match b {
                Branch::Community(c) => *c,
                Branch::Messages => 1,
                Branch::Friends => 2,
                Branch::Saved => 3,
                Branch::Updates => 4,
            };
            key = anim::hash64(key ^ k.wrapping_mul(31) ^ (s.len() as u64) << 40 ^ (self.dormant(*b) as u64) << 52);
        }
        self.lobes = lobes;
        self.subs = subs;
        if key != self.tree_key {
            let specs: Vec<BranchSpec> = self
                .lobes
                .iter()
                .zip(self.subs.iter())
                .map(|(&b, s)| BranchSpec { key: anim::hash_str(&format!("{:?}", b)), weight: self.branch_weight(b), subs: s.len(), dormant: self.dormant(b) })
                .collect();
            let communities = self.store.communities.len();
            let old_top = self.tree.top;
            let was_dormant: std::collections::HashSet<u64> = self.tree.lobes.iter().filter(|l| l.dormant).map(|l| l.key).collect();
            let first = self.tree_key == 0;
            self.tree = world::build_tree(&specs, density, 7, communities);
            self.r.set_tree(&self.tree.particles);
            self.reset_lobes(&was_dormant, first);
            // a change in how many communities you are part of: the tree grows into
            // its new height instead of jumping to it
            if self.tree_key != 0 && communities != self.tree_communities {
                self.tree_regrow = self.time;
                // what was already there stays; the new height grows in above it
                self.regrow_from = (0.78 * (-old_top.min(self.tree.top) / 760.0)).clamp(0.3, 1.0) - 0.08;
                if communities >= world::MAX_COMMUNITIES && self.tree_communities < world::MAX_COMMUNITIES {
                    // the petals fall once the crown has grown in
                    self.bloom_at = self.time + 1.4;
                }
            }
            self.tree_communities = communities;
            self.tree_key = key;
        }
    }

    pub fn lobe_of(&self, b: Branch) -> Option<usize> {
        self.lobes.iter().position(|&x| x == b)
    }

    pub fn branch_of_channel(&self, ch: Id) -> Option<Branch> {
        let c = self.store.channel(ch)?;
        if c.kind.is_dm() {
            Some(Branch::Messages)
        } else {
            c.community.map(Branch::Community)
        }
    }

    fn sub_of_channel(&self, ch: Id) -> Option<(usize, usize)> {
        let b = self.branch_of_channel(ch)?;
        let li = self.lobe_of(b)?;
        let si = self.subs.get(li)?.iter().position(|s| *s == SubTarget::Channel(ch))?;
        Some((li, si))
    }

    // ------------------------------------------------------------------ camera

    fn base(&self) -> f32 {
        let (_, h) = self.logical();
        h / 907.0
    }

    /// Point the camera where the current view (and the roots) want it.
    pub(super) fn aim_camera(&mut self) {
        let t = self.cam_target();
        if self.motion() > 0.01 {
            self.cam.set(t);
        } else {
            self.cam.snap(t);
        }
    }

    fn cam_target(&self) -> (f32, f32, f32, f32, f32) {
        let (w, h) = self.logical();
        let base = self.base();
        let side = |w: f32| ((150.0 / w).max(0.115)).min(0.2);
        match self.view {
            View::Home if self.tend.roots.is_some() => (0.40, 0.64, 0.0, 0.0, 0.0),
            View::Home if self.pool_open => (0.27, 1.0, 0.0, 0.0, 0.0),
            View::Home => (0.40, 1.0, 0.0, 0.0, 0.0),
            View::Branch(b) => {
                if let Some(l) = self.lobe_of(b).and_then(|i| self.tree.lobes.get(i)) {
                    let z = (0.17 * h / (l.radius * base)).clamp(1.25, 2.6);
                    // looking into a crown, the ground stays below the window: a branch low
                    // on the trunk sits a little lower instead of showing where it ends
                    let ay = ((h + 40.0 - 4.0 + l.center.1 * z * base) / (h - 4.0)).max(0.5);
                    (0.42, ay, l.center.0, l.center.1, z.ln())
                } else {
                    (0.40, 1.0, 0.0, 0.0, 0.0)
                }
            }
            View::Channel(_) | View::Voice(_) | View::Saved | View::Updates => (side(w), 1.0, 0.0, 0.0, 0.56f32.ln()),
        }
    }

    /// Where the meadow meets the ground on screen (logical px): the bottom of the
    /// window at home and beside conversations, below it when zoomed into a branch.
    pub fn ground_y(&self) -> f32 {
        let (_, oy, _) = self.tree_xf();
        oy + 4.0
    }

    /// How far the camera has gone up into the crown: 0 at home and beside
    /// conversations, 1 looking into a branch. The meadow (and whoever stands in it)
    /// sinks with the ground and fades out with this.
    pub fn dive(&self) -> f32 {
        anim::smoothstep(0.0, 0.6, self.cam.dive.pos)
    }

    /// world -> logical px: (offset x, offset y, scale)
    pub fn tree_xf(&self) -> (f32, f32, f32) {
        let (w, h) = self.logical();
        let z = self.cam.zoom.pos.exp() * self.base() * self.intro_zoom();
        let ax = self.cam.ax.pos * w;
        let ay = self.cam.ay.pos * h - 4.0 * self.cam.ay.pos.clamp(0.0, 1.0);
        (ax - self.cam.cx.pos * z, ay - self.cam.cy.pos * z, z)
    }

    // ------------------------------------------------------------------ navigation

    pub fn go(&mut self, v: View) {
        if v == self.view {
            return;
        }
        self.leave_view();
        self.history.push(self.view);
        if self.history.len() > 50 {
            self.history.remove(0);
        }
        self.view = v;
        self.view_changed_at = self.time;
        self.enter_view();
    }

    fn set_view(&mut self, v: View) {
        self.leave_view();
        self.view = v;
        self.view_changed_at = self.time;
        self.enter_view();
    }

    pub fn back(&mut self) {
        let parent = match self.view {
            View::Home => return,
            View::Branch(_) => View::Home,
            View::Channel(ch) | View::Voice(ch) => self.branch_of_channel(ch).map(View::Branch).unwrap_or(View::Home),
            View::Saved | View::Updates => View::Home,
        };
        self.set_view(parent);
    }

    fn leave_view(&mut self) {
        if let View::Channel(ch) = self.view {
            let text = self.composer.text();
            if self.composer_mode == chat::ComposerMode::Normal {
                self.store.set_draft(ch, &text);
            }
        }
        self.overlay = Overlay::None;
    }

    fn enter_view(&mut self) {
        if let Some(b) = self.current_branch() {
            self.visit(b);
        }
        if let View::Channel(ch) = self.view {
            self.last_text = Some(ch);
            if self.composer_for != Some(ch) {
                let d = self.store.draft(ch);
                self.composer.set(&d);
                self.composer_for = Some(ch);
                self.composer_mode = chat::ComposerMode::Normal;
                self.pending_attachments.clear();
            }
            let unread_from = self.store.channel(ch).map(|c| c.last_read).unwrap_or(0);
            let has_unread = self.store.unread(ch) > 0;
            let time = self.time;
            let st = self.chats.entry(ch).or_default();
            st.entered = time;
            st.unread_marker = if has_unread { Some(unread_from) } else { None };
            st.scroll.jump(0.0);
            st.pending_jump = None;
            st.new_below = 0;
        }
        if self.intro.as_ref().map(|i| i.step >= intro::STEP_GROW).unwrap_or(false) {
            self.intro = None;
        }
        let t = self.cam_target();
        if self.motion() > 0.01 {
            self.cam.set(t);
        } else {
            // Reduced motion: the view changes in place instead of flying there.
            self.cam.snap(t);
        }
        self.ui.focus = None;
        self.tree_focus = None;
    }

    pub fn open_channel(&mut self, ch: Id) {
        let Some(c) = self.store.channel(ch) else { return };
        // a place whose rules aren't agreed to yet opens on its rules first
        if let Some(cid) = c.community {
            if self.store.community(cid).map_or(false, |x| !x.agreed && !x.rules.is_empty()) {
                self.open_branch(Branch::Community(cid));
                return;
            }
        }
        let Some(c) = self.store.channel(ch) else { return };
        if c.kind == ChannelKind::Voice {
            self.join_voice(ch);
            self.go(View::Voice(ch));
        } else {
            self.go(View::Channel(ch));
        }
    }

    pub fn open_branch(&mut self, b: Branch) {
        match b {
            Branch::Saved => self.go(View::Saved),
            Branch::Updates => self.go(View::Updates),
            _ => self.go(View::Branch(b)),
        }
        if let Branch::Community(cid) = b {
            if self.store.community(cid).map_or(false, |c| !c.agreed && !c.rules.is_empty()) && self.rules.as_ref().map_or(true, |r| r.cid != cid) {
                self.rules = Some(community::Rules::new(cid, self.time));
            }
        }
    }

    /// The conversation on screen, if any.
    pub fn current_channel(&self) -> Option<Id> {
        match self.view {
            View::Channel(c) => Some(c),
            _ => None,
        }
    }

    pub fn jump_to(&mut self, ch: Id, msg: Id) {
        if self.view != View::Channel(ch) {
            self.go(View::Channel(ch));
        }
        // A reply inside a thread: open its thread and light it up there.
        if let Some(root) = self.store.message(ch, msg).and_then(|m| m.thread_root) {
            self.open_thread(ch, root);
            if let Some(t) = self.thread.as_mut() {
                t.highlight = Some((msg, self.time));
            }
            self.chats.entry(ch).or_default().pending_jump = Some(root);
            return;
        }
        self.chats.entry(ch).or_default().pending_jump = Some(msg);
    }

    pub fn current_branch(&self) -> Option<Branch> {
        match self.view {
            View::Branch(b) => Some(b),
            View::Channel(ch) | View::Voice(ch) => self.branch_of_channel(ch),
            View::Saved => Some(Branch::Saved),
            View::Updates => Some(Branch::Updates),
            View::Home => None,
        }
    }

    // ------------------------------------------------------------------ input

    fn handle(&mut self, e: Event, host: &mut dyn Host) {
        let s = self.scale;
        // the pointer in the world's terms: the title bar is above it
        let bar = self.bar_px as f32;
        self.last_input = self.time;
        let inp = &mut self.ui.input;
        match e {
            Event::Resized { w, h, scale } => {
                self.bar_px = if self.custom_frame { (titlebar::BAR * scale).round() as u32 } else { 0 };
                self.win_h = h.max(1);
                self.fb_w = w.max(1);
                self.fb_h = h.saturating_sub(self.bar_px).max(1);
                self.scale = scale;
                self.r.resize(self.fb_w, self.fb_h);
                let t = self.cam_target();
                self.cam.snap(t);
            }
            Event::MouseMove { x, y } => {
                inp.mouse = (x / s, (y - bar) / s);
                inp.mouse_in = true;
                inp.moved = true;
            }
            Event::MouseDown { button, x, y } => {
                inp.mouse = (x / s, (y - bar) / s);
                inp.mouse_in = true;
                let i = button_index(button);
                inp.down[i] = true;
                inp.pressed[i] = true;
                // the middle button can be bound like a key
                if button == MouseButton::Middle {
                    let m = inp.mods;
                    inp.keys.push((Key::Mouse(3), m, false));
                }
            }
            Event::MouseUp { button, x, y } => {
                inp.mouse = (x / s, (y - bar) / s);
                let i = button_index(button);
                inp.down[i] = false;
                inp.released[i] = true;
                if button == MouseButton::Middle {
                    inp.keys_up.push(Key::Mouse(3));
                }
            }
            Event::MouseLeave => inp.mouse_in = false,
            Event::Wheel { dx, dy } => {
                inp.wheel.0 += dx;
                inp.wheel.1 += dy;
            }
            Event::KeyDown { key, mods, repeat } => {
                inp.mods = mods;
                inp.keys.push((key, mods, repeat));
            }
            Event::KeyUp { key, mods } => {
                inp.mods = mods;
                inp.keys_up.push(key);
            }
            Event::Text(c) => inp.text.push(c),
            Event::Minimized(m) => self.minimized = m,
            Event::Focus(f) => {
                self.focused = f;
                if !f {
                    self.release_held();
                }
            }
            Event::DroppedFiles(f) => inp.dropped.extend(f),
            Event::CloseRequested => {
                self.quit = true;
                host.request_quit();
            }
            Event::Global { id, down } => self.global_event(id, down),
            Event::Test(cmd) => self.test_world(&cmd),
        }
    }

    /// The harness making something happen (see `Event::Test`): `mention` (someone in
    /// the first community mentions you), `join` (someone joins its voice room), `leave`.
    fn test_world(&mut self, cmd: &str) {
        let mut words = cmd.split_whitespace();
        let what = words.next().unwrap_or("");
        let com = self.store.communities.first().map(|c| c.id);
        let Some(com) = com else { return };
        let chans = self.store.community_channels(com);
        let me = self.store.me;
        let someone = self.store.communities.first().and_then(|c| c.members.iter().copied().find(|u| *u != me));
        let Some(who) = someone else { return };
        match what {
            "mention" => {
                let n: usize = words.next().and_then(|w| w.parse().ok()).unwrap_or(0);
                let texts: Vec<Id> = chans.iter().copied().filter(|c| self.store.channel(*c).map_or(false, |x| x.kind == ChannelKind::Text)).collect();
                if let Some(&ch) = texts.get(n.min(texts.len().saturating_sub(1))) {
                    let name = self.store.me().username.clone();
                    let mid = self.store.post(ch, who, format!("@{name} are you around tonight?"), None, Vec::new(), crate::model::now());
                    self.notify(ch, mid);
                }
            }
            "open" => {
                let n: usize = words.next().and_then(|w| w.parse().ok()).unwrap_or(0);
                let texts: Vec<Id> = chans.iter().copied().filter(|c| self.store.channel(*c).map_or(false, |x| x.kind == ChannelKind::Text)).collect();
                if let Some(&ch) = texts.get(n.min(texts.len().saturating_sub(1))) {
                    self.go(View::Channel(ch));
                }
            }
            "picture" => {
                // someone sends a picture (it arrives as a bud)
                let ch = self.current_channel().or_else(|| chans.iter().copied().find(|c| self.store.channel(*c).map_or(false, |x| x.kind == ChannelKind::Text)));
                let pic = self.store.channels.iter().flat_map(|c| c.messages.iter()).flat_map(|m| m.attachments.iter()).find(|a| a.image).cloned();
                if let (Some(ch), Some(mut a)) = (ch, pic) {
                    a.opened = false;
                    let mid = self.store.post(ch, who, "look at this".into(), None, vec![a], crate::model::now());
                    if let Some(st) = self.chats.get_mut(&ch) {
                        st.arrived(mid, self.time);
                    }
                }
            }
            "lucid" => self.toggle_lucid(),
            "goto" => {
                // goto <place> / <channel> (names may have spaces)
                let rest: Vec<&str> = words.collect();
                let rest = rest.join(" ");
                let (place, chan) = rest.split_once(" / ").unwrap_or((rest.as_str(), "general"));
                let found = self
                    .store
                    .communities
                    .iter()
                    .find(|c| c.name == place)
                    .and_then(|c| self.store.community_channels(c.id).into_iter().find(|id| self.store.channel(*id).map_or(false, |x| x.name == chan)));
                if let Some(ch) = found {
                    if let Some(c) = self.community_of(ch).and_then(|c| self.store.community_mut(c)) {
                        c.agreed = true;
                    }
                    let voice = self.store.channel(ch).map_or(false, |x| x.kind == ChannelKind::Voice);
                    self.go(if voice { View::Voice(ch) } else { View::Channel(ch) });
                }
            }
            "view" => {
                // open the newest picture in this conversation
                if let Some(ch) = self.current_channel() {
                    let found = self.store.channel(ch).and_then(|c| c.messages.iter().rev().find_map(|m| m.attachments.iter().find(|a| a.image).map(|a| (m.id, a.clone()))));
                    if let Some((msg, a)) = found {
                        self.overlay = Overlay::viewer(ch, msg, a, ui::Rect::new(500.0, 400.0, 96.0, 96.0), self.time);
                    }
                }
            }
            "spam" => {
                // the spammer tries now
                self.sim.spam_at = 0.0;
            }
            "texture" => {
                self.store.settings.familiar_texture = words.next().and_then(|w| w.parse().ok()).unwrap_or(1);
            }
            "star" => {
                self.store.settings.star_shape = words.next().and_then(|w| w.parse().ok()).unwrap_or(1);
            }
            "fossil" => {
                let rest: Vec<&str> = words.collect();
                let name = rest.join(" ");
                if let Some(c) = self.store.communities.iter().find(|c| c.name == name).map(|c| c.id) {
                    self.make_fossil(c);
                    self.pour_branch(Branch::Community(c));
                    self.store.leave_community(c);
                }
            }
            "prune" => {
                if let Some(ch) = self.current_channel() {
                    if let Some((m, a)) = self.store.channel(ch).and_then(|c| c.messages.iter().rev().filter(|m| m.thread_root.is_none()).nth(1)).map(|m| (m.id, m.author)) {
                        self.prune_message(ch, m);
                        if let Some(cid) = self.community_of(ch) {
                            let who = self.store.user(a).name.clone();
                            self.audit(cid, self.store.me, a, &format!("pruned a message from {who}"));
                        }
                    }
                }
            }
            "audit" => {
                // a keeper somewhere does something
                let name = self.store.user(who).name.clone();
                self.audit(com, self.store.me, who, &format!("quieted {name}"));
            }
            "ring" => {
                for c in self.choruses.values_mut() {
                    c.open.set(1.0);
                }
            }
            "giphy" => self.store.settings.giphy_key = "testkey".into(),
            "spore" => {
                if let Some(ch) = self.current_channel() {
                    let (x, w) = self.column();
                    let (_, h) = self.logical();
                    self.overlay = Overlay::Spore(Box::new(expr::Spore::new(expr::SporeFor::Composer(ch), (x + w - 70.0, h - 40.0), self.community_of(ch), self.time)));
                }
            }
            "tamper" => {
                if let Some(c) = self.voice.crypto.as_mut() {
                    c.rejected += 1;
                }
            }
            "lock" => self.lock.open_at = Some(self.time),
            "asleep" => self.rite = ceremony::Stage::Asleep { at: self.time - 5.0, quiet: false, orb: Some(ceremony::Orb::new(self.time)) },
            "share" => {
                if let Some(&ch) = chans.iter().find(|c| self.store.channel(**c).map_or(false, |x| x.kind == ChannelKind::Voice)) {
                    self.join_voice(ch);
                    self.go(View::Voice(ch));
                    self.share_req = Some(share::ShareReq::Start(crate::platform::ShareSource::Screen));
                }
            }
            "join" | "leave" => {
                if let Some(&ch) = chans.iter().find(|c| self.store.channel(**c).map_or(false, |x| x.kind == ChannelKind::Voice)) {
                    self.sim.test_voice(ch, who, what == "join");
                }
            }
            _ => {}
        }
    }

    pub fn toggle_settings(&mut self) {
        self.overlay = if matches!(self.overlay, Overlay::Settings(_)) { Overlay::None } else { Overlay::settings(self.time) };
    }

    fn step_channel(&mut self, d: i32) {
        let Some(b) = self.current_branch() else { return };
        let Some(li) = self.lobe_of(b) else { return };
        let list: Vec<Id> = self.subs[li]
            .iter()
            .filter_map(|s| if let SubTarget::Channel(c) = s { Some(*c) } else { None })
            .filter(|&c| self.store.channel(c).map(|x| x.kind != ChannelKind::Voice).unwrap_or(false))
            .collect();
        if list.is_empty() {
            return;
        }
        let cur = match self.view {
            View::Channel(c) => list.iter().position(|&x| x == c),
            _ => None,
        };
        let next = match cur {
            Some(i) => (i as i32 + d).rem_euclid(list.len() as i32) as usize,
            None => 0,
        };
        let ch = list[next];
        if let View::Channel(_) = self.view {
            self.set_view(View::Channel(ch));
        } else {
            self.go(View::Channel(ch));
        }
    }

    // ------------------------------------------------------------------ world state

    fn update_regions(&mut self, dt: f32) {
        let mut target = vec![[0.0f32; 4]; world::REGIONS];
        let cur_branch = self.current_branch().and_then(|b| self.lobe_of(b));
        let cur_sub = match self.view {
            View::Channel(ch) | View::Voice(ch) => self.sub_of_channel(ch),
            _ => None,
        };
        let focus_view = !matches!(self.view, View::Home);
        let voice_ch = self.voice.channel;
        let hovered = self.hover_region.or(self.label_hover);
        for (li, subs) in self.subs.iter().enumerate() {
            let lobe_branch = self.lobes[li];
            for (si, s) in subs.iter().enumerate() {
                let idx = li * MAX_SUBS + si;
                if idx >= world::REGIONS - 1 {
                    continue;
                }
                let t = &mut target[idx];
                if focus_view {
                    if Some(li) != cur_branch {
                        t[1] = 0.72;
                    } else if let Some((_, csi)) = cur_sub {
                        if csi != si {
                            t[1] = 0.3;
                        }
                    }
                }
                if let Some((hl, hs)) = hovered {
                    if hl == li {
                        t[0] = t[0].max(if hs.is_none() || hs == Some(si) { 0.85 } else { 0.3 });
                        t[1] *= 0.4;
                    }
                }
                if cur_sub == Some((li, si)) {
                    t[0] = t[0].max(0.5);
                    t[1] = 0.0;
                }
                match *s {
                    SubTarget::Channel(ch) => {
                        let muted = self.store.channel(ch).map(|c| c.muted).unwrap_or(false);
                        if self.store.unread_mentions(ch) > 0 || (self.store.unread(ch) > 0 && !muted) {
                            t[2] = 0.45;
                        }
                        if !self.sim.voice_users(ch).is_empty() || voice_ch == Some(ch) {
                            t[3] = 0.85;
                        }
                        if !self.sim.typing_in(ch, self.time).is_empty() {
                            t[3] = t[3].max(0.5);
                        }
                    }
                    SubTarget::User(u) => {
                        let user = self.store.user(u);
                        if user.presence == Presence::Online {
                            t[3] = 0.25;
                        }
                        if user.presence == Presence::Offline {
                            t[1] = t[1].max(0.35);
                        }
                    }
                    SubTarget::None => {
                        if lobe_branch == Branch::Updates && self.store.unread_activity() > 0 {
                            t[2] = 0.8;
                        }
                    }
                }
            }
        }
        if focus_view {
            // the trunk steps back with the other branches
            target[world::REGIONS - 1][1] = 0.65;
        }
        // asleep, the whole tree is a dark silhouette: nothing glows, nothing stirs
        let sleep = self.sleep();
        if sleep > 0.0 {
            for t in target.iter_mut() {
                t[0] *= 1.0 - sleep;
                t[1] = t[1].max(0.68 * sleep);
                t[2] *= 1.0 - sleep;
                t[3] *= 1.0 - sleep;
            }
        }
        let k = if self.motion() <= 0.01 { 1.0 } else { anim::approach(if sleep > 0.0 && sleep < 1.0 { 4.0 } else { 9.0 }, dt) };
        let mut moving = false;
        for (cur, tg) in self.region_hl.iter_mut().zip(target.iter()) {
            for c in 0..4 {
                let d = tg[c] - cur[c];
                if d.abs() > 0.002 {
                    moving = true;
                }
                cur[c] += d * k;
            }
        }
        if moving {
            self.ui.wants_frame = true;
        }
    }

    // ------------------------------------------------------------------ annotations

    /// Place labels on each side without overlap and draw them with their connector
    /// twigs. Returns the clicked target, if any.
    fn draw_labels(&mut self, labels: Vec<Label>, size: f32, line_len: f32) -> Option<LabelTarget> {
        let (_, h) = self.logical();
        let pal = self.ui.pal;
        let ts = self.ts();
        let mut clicked = None;
        let gap = 22.0 * ts * (size / 13.0);
        let mut hover = None;
        let focus_region = self.label_hover;
        // the names wiring themselves out (the opening, waking): lines shoot out with a
        // pulse of light at the tip, the names form out of dust
        let wiring = self.wiring_age();
        let mut order = 0usize;
        self.last_labels.clear();
        self.label_spots.clear();
        for side in [-1.0f32, 1.0] {
            let mut idx: Vec<usize> = (0..labels.len()).filter(|&i| labels[i].side == side).collect();
            idx.sort_by(|&a, &b| labels[a].anchor.1.partial_cmp(&labels[b].anchor.1).unwrap());
            let mut ys: Vec<f32> = idx.iter().map(|&i| labels[i].anchor.1).collect();
            for k in 1..ys.len() {
                if ys[k] < ys[k - 1] + gap {
                    ys[k] = ys[k - 1] + gap;
                }
            }
            let limit = h - 140.0;
            if let Some(&last) = ys.last() {
                if last > limit {
                    let d = last - limit;
                    for y in ys.iter_mut() {
                        *y -= d;
                    }
                }
            }
            for (n, &i) in idx.iter().enumerate() {
                let l = labels[i].clone();
                let y = ys[n].max(44.0);
                let (ax, ay) = l.anchor;
                let lid = ui::id(&format!("label:{}:{:?}", l.text, l.target));
                // felled: once the shock from the strike has reached a name, it is dust
                if self.fell_broke(lid) {
                    continue;
                }
                let style = Style::new(Font::Regular, size * ts, pal.text);
                let tw = self.ui.measure(&l.text, style);
                let icon_w = if l.icon.is_some() { 17.0 } else { 0.0 };
                let extra = if l.voice > 0 { 8.0 + l.voice as f32 * 5.0 } else { 0.0 } + if l.dot || l.count > 0 { 14.0 } else { 0.0 } + icon_w;
                let lx_end = if side < 0.0 { (ax - line_len).min(l.edge_x - 26.0) } else { (ax + line_len).max(l.edge_x + 26.0) };
                let (tx, rect) = if side < 0.0 {
                    let x = lx_end - 9.0 - tw;
                    let x0 = x - 8.0 - extra;
                    (x, Rect::new(x0, y - 12.0, (lx_end + 14.0) - x0, 24.0))
                } else {
                    let x = lx_end + 9.0 + icon_w;
                    let x0 = lx_end - 14.0;
                    (x, Rect::new(x0, y - 12.0, (x + tw + 12.0 + extra) - x0, 24.0))
                };
                let resp = self.ui.interact(lid, rect, CursorIcon::Hand);
                if resp.hovered {
                    hover = l.region;
                }
                if resp.clicked {
                    clicked = Some(l.target);
                }
                let focused = focus_region.is_some() && focus_region == l.region && !resp.hovered && hover.is_none();
                let hot = resp.hover_t.max(if focused { 1.0 } else { 0.0 }).max(l.emphasis);
                let wire_age = wiring.map(|w| w - order as f32 * 0.07);
                order += 1;
                let age = wire_age.unwrap_or_else(|| self.ui.age(lid) - n as f32 * 0.045);
                let grow = if self.motion() > 0.01 { anim::spring_step(age, 15.0, 0.62).clamp(0.0, 1.15) } else { 1.0 };
                let col = ui::mix(ui::with_alpha(pal.text, 0.74), pal.ink, hot);
                // Connector from the label to the tree, ending in a small forked twig.
                let x1 = ax - side * 2.0;
                let xs = lx_end + (x1 - lx_end) * (1.0 - grow.min(1.0));
                let ys0 = y + (ay - y) * (1.0 - grow.min(1.0));
                self.ui.line(xs, ys0, x1, ay, 0.9, ui::with_alpha(col, 0.85));
                if wire_age.is_some() && grow < 0.98 && grow > 0.0 {
                    // the telegraph pulse at the tip of the line
                    self.ui.glow(xs, ys0, 7.0, ui::with_alpha(pal.ink, 0.6));
                    self.ui.circle(xs, ys0, 1.4, pal.ink);
                    self.ui.wants_frame = true;
                }
                self.last_labels.push(LabelSnap { tx, y, tw, line: (lx_end, y, x1, ay), text: l.text.clone(), ty: y - size * ts * 0.74, size: size * ts, id: lid });
                self.label_spots.push((l.target, tx, y, tw, side));
                if grow > 0.55 {
                    let (dx, dy) = (ax - lx_end, ay - y);
                    let len = (dx * dx + dy * dy).sqrt().max(1.0);
                    let (ux, uy) = (dx / len, dy / len);
                    let fx = ax - ux * 9.0;
                    let fy = ay - uy * 9.0;
                    self.ui.line(fx, fy, ax - ux * 1.5 - uy * 3.2, ay - uy * 1.5 + ux * 3.2, 0.85, col);
                    self.ui.line(fx, fy, ax - ux * 1.5 + uy * 3.2, ay - uy * 1.5 - ux * 3.2, 0.85, col);
                }
                // hover is quiet on the labels: no scale, the color does the work
                let st = Style::new(Font::Regular, size * ts, col);
                let fx = match wire_age {
                    Some(a) => TextFx::Swarm { t: a - 0.18 },
                    None => TextFx::Appear { t: age, stagger: 0.022, rise: 6.0 },
                };
                let ty = y - size * ts * 0.74;
                self.ui.label(&l.text, tx, ty, st, fx);
                if let Some(ic) = l.icon {
                    let ix = if side < 0.0 { tx - 12.0 } else { tx - 12.0 };
                    self.ui.icon(ic, ix, y, 11.0, ui::with_alpha(col, 0.85));
                }
                let mut cx = if side < 0.0 { tx - 10.0 - icon_w } else { tx + tw + 10.0 };
                if l.count > 0 {
                    let cs = Style::new(Font::Medium, 10.5 * ts, pal.ink);
                    let t = format!("{}", l.count);
                    let cw = self.ui.measure(&t, cs);
                    let x = if side < 0.0 { cx - cw } else { cx };
                    // a new unread pops the count once: 1, 1.15, 1
                    let key = anim::hash_str(&l.text);
                    let time = self.time;
                    let changed = {
                        let e = self.badge_seen.entry(key).or_insert((l.count, -9.0));
                        if e.0 != l.count {
                            if l.count > e.0 {
                                e.1 = time;
                            }
                            e.0 = l.count;
                        }
                        e.1
                    };
                    let pop = if self.motion() > 0.0 { anim::pop(time - changed, 0.15) } else { 1.0 };
                    if time - changed < 0.5 {
                        self.ui.wants_frame = true;
                    }
                    self.ui.label_scaled(&t, x, y - 8.0 * ts, cs, TextFx::Appear { t: age - 0.2, stagger: 0.0, rise: 4.0 }, pop, x + cw * 0.5, y);
                    cx += side * (cw + 7.0);
                } else if l.dot {
                    self.ui.circle(cx, y, 2.1, pal.ink);
                    cx += side * 9.0;
                }
                for v in 0..l.voice.min(8) {
                    let k = (self.time * 3.0 + v as f32 * 1.3).sin() * 0.5 + 0.5;
                    self.ui.circle(cx + side * v as f32 * 5.0, y + (k - 0.5) * 1.6, 1.5, ui::with_alpha(pal.ink, 0.55 + 0.45 * k));
                }
                if l.voice > 0 {
                    self.ui.wants_frame = true;
                }
            }
        }
        if hover.is_some() {
            self.label_hover = hover;
        } else if self.tree_focus.is_none() {
            self.label_hover = None;
        }
        clicked
    }

    fn lobe_anchor(&self, li: usize, side: f32) -> (f32, f32) {
        let (ox, oy, z) = self.tree_xf();
        let l = &self.tree.lobes[li];
        let mut e = if side < 0.0 { l.edge_l } else { l.edge_r };
        // a branch drawn bigger (a dormant one in bloom) reaches further out
        let sc = self.lobe_fx.get(li).map(|f| f.scale.pos).unwrap_or(1.0);
        e = (l.center.0 + (e.0 - l.center.0) * sc, l.center.1 + (e.1 - l.center.1) * sc);
        (e.0 * z + ox, e.1 * z + oy)
    }

    fn sub_anchor(&self, li: usize, si: usize, side: f32) -> (f32, f32) {
        let (ox, oy, z) = self.tree_xf();
        let lobe = &self.tree.lobes[li];
        let s = &lobe.subs[si.min(lobe.subs.len() - 1)];
        let e = if side < 0.0 { s.edge_l } else { s.edge_r };
        (e.0 * z + ox, e.1 * z + oy)
    }

    fn home_labels(&mut self) -> Vec<Label> {
        let mut out = Vec::new();
        for (li, &b) in self.lobes.clone().iter().enumerate() {
            let Some(l) = self.tree.lobes.get(li) else { continue };
            let side = l.side;
            // a dormant bud has no name until it blooms
            if l.dormant && !self.lobe_fx.get(li).map(|f| f.blooming && f.scale.pos > 1.25).unwrap_or(false) {
                continue;
            }
            let mut unread = 0;
            let mut mentions = 0;
            for s in &self.subs[li] {
                if let SubTarget::Channel(c) = s {
                    unread += self.store.unread(*c);
                    mentions += self.store.unread_mentions(*c);
                }
            }
            let count = match b {
                Branch::Updates => self.store.unread_activity(),
                _ => mentions,
            };
            let anchor = self.lobe_anchor(li, side);
            out.push(Label {
                text: self.branch_name(b),
                anchor,
                side,
                region: Some((li, None)),
                target: LabelTarget::Branch(b),
                emphasis: 0.0,
                dot: unread > 0,
                count,
                voice: 0,
                icon: None,
                edge_x: anchor.0,
            });
        }
        out
    }

    fn branch_labels(&mut self, b: Branch) -> Vec<Label> {
        let Some(li) = self.lobe_of(b) else { return Vec::new() };
        let Some(lobe) = self.tree.lobes.get(li).cloned() else { return Vec::new() };
        let (ox, _, z) = self.tree_xf();
        let edge_l = lobe.bounds.0 * z + ox;
        let edge_r = lobe.bounds.2 * z + ox;
        let mut out = Vec::new();
        let many = self.subs[li].len() > 9;
        for (si, s) in self.subs[li].clone().iter().enumerate() {
            let sub = &lobe.subs[si.min(lobe.subs.len() - 1)];
            // Labels live in the open space on the lobe's outer side; split only when crowded.
            let side = if many {
                if sub.centroid.0 < lobe.center.0 {
                    -1.0
                } else {
                    1.0
                }
            } else {
                lobe.side
            };
            let (text, target, dot, count, voice, icon, emphasis) = match *s {
                SubTarget::Channel(c) => {
                    let kind = self.store.channel(c).map(|x| x.kind).unwrap_or(ChannelKind::Text);
                    let voice = self.sim.voice_users(c).len() + if self.voice.channel == Some(c) { 1 } else { 0 };
                    let icon = match kind {
                        ChannelKind::Voice => Some(Icon::Voice),
                        ChannelKind::Announcement => Some(Icon::Megaphone),
                        ChannelKind::Media => Some(Icon::Image),
                        _ => None,
                    };
                    (self.store.channel_title(c), LabelTarget::Channel(c), self.store.unread(c) > 0, self.store.unread_mentions(c), voice, icon, 0.0)
                }
                SubTarget::User(u) => {
                    let user = self.store.user(u);
                    let em = if user.presence == Presence::Online { 0.25 } else { 0.0 };
                    (user.name.clone(), LabelTarget::User(u), false, 0, 0, None, em)
                }
                SubTarget::None => continue,
            };
            let edge_x = if side < 0.0 { edge_l } else { edge_r };
            out.push(Label { text, anchor: self.sub_anchor(li, si, side), side, region: Some((li, Some(si))), target, emphasis, dot, count, voice, icon, edge_x });
        }
        out
    }

    /// Hover and click directly on the tree's particles.
    fn tree_pointer(&mut self) -> Option<LabelTarget> {
        let (mx, my) = self.ui.mouse();
        let (ox, oy, z) = self.tree_xf();
        let (wx, wy) = ((mx - ox) / z, (my - oy) / z);
        let col_x = self.column().0;
        let in_conversation = matches!(self.view, View::Channel(_) | View::Voice(_) | View::Saved | View::Updates);
        let blocked = !matches!(self.overlay, Overlay::None) || !self.ui.input.mouse_in || (in_conversation && mx > col_x - 30.0) || self.share_focused();
        let region = if blocked { None } else { self.tree.grid.region_at(wx, wy) };
        // dormant branches are only buds: found by their bud (or whole while in bloom)
        let bud = if blocked { None } else { self.bud_hit(mx, my) };
        let hit = match bud {
            Some(li) => Some((li, 0)),
            None => region.map(|r| (r as usize / MAX_SUBS, r as usize % MAX_SUBS)).filter(|(l, _)| *l < self.lobes.len() && self.lobe_open(*l)),
        };
        let zoomed = matches!(self.view, View::Branch(_));
        let cur = self.current_branch();
        self.hover_region = hit.map(|(l, s)| if zoomed || (in_conversation && cur == Some(self.lobes[l])) { (l, Some(s)) } else { (l, None) });
        let (li, si) = hit?;
        // Generous, so a click while the pointer is still moving lands; widgets drawn
        // later (labels, panels) still win where they overlap.
        let r = Rect::new(mx - 24.0, my - 24.0, 48.0, 48.0);
        let resp = self.ui.interact(ui::id("tree-pointer"), r, CursorIcon::Hand);
        if !resp.clicked {
            return None;
        }
        let b = self.lobes[li];
        if zoomed && Some(b) != cur {
            return Some(LabelTarget::Branch(b));
        }
        if zoomed || (in_conversation && cur == Some(b)) {
            match self.subs[li].get(si).copied().unwrap_or(SubTarget::None) {
                SubTarget::Channel(c) => Some(LabelTarget::Channel(c)),
                SubTarget::User(u) => Some(LabelTarget::User(u)),
                SubTarget::None => Some(LabelTarget::Branch(b)),
            }
        } else {
            Some(LabelTarget::Branch(b))
        }
    }

    fn activate(&mut self, t: LabelTarget) {
        match t {
            LabelTarget::Branch(b) => {
                if self.view == View::Branch(b) {
                    self.back();
                } else {
                    self.open_branch(b)
                }
            }
            LabelTarget::Channel(c) => {
                if self.view != View::Channel(c) && self.view != View::Voice(c) {
                    // from the branch up close, its little branch breaks off and floats in
                    if matches!(self.view, View::Branch(_)) && self.store.channel(c).map(|x| x.kind != ChannelKind::Voice).unwrap_or(false) {
                        self.break_away(c);
                    }
                    self.open_channel(c)
                }
            }
            LabelTarget::User(u) => {
                let (mx, my) = self.ui.mouse();
                self.overlay = Overlay::profile(u, (mx, my), self.time);
            }
        }
    }

    // ------------------------------------------------------------------ chrome

    fn breadcrumb(&mut self, x: f32, y: f32) {
        let pal = self.ui.pal;
        let ts = self.ts();
        let mut crumbs: Vec<(String, Option<View>)> = vec![("yui".into(), Some(View::Home))];
        if let Some(b) = self.current_branch() {
            if !matches!(b, Branch::Saved | Branch::Updates) {
                crumbs.push((self.branch_name(b), Some(View::Branch(b))));
            }
        }
        match self.view {
            View::Channel(c) | View::Voice(c) => crumbs.push((self.store.channel_title(c), None)),
            View::Saved => crumbs.push(("saved".into(), None)),
            View::Updates => crumbs.push(("updates".into(), None)),
            _ => {}
        }
        if let Some(last) = crumbs.last_mut() {
            last.1 = None;
        }
        let mut cx = x;
        let n = crumbs.len();
        let mut go = None;
        for (i, (name, target)) in crumbs.into_iter().enumerate() {
            let base = if i + 1 == n { pal.soft } else { pal.dim };
            let st = Style::new(Font::Regular, 12.0 * ts, base);
            let w = self.ui.measure(&name, st);
            let rid = ui::id(&format!("crumb{i}:{name}"));
            let r = Rect::new(cx - 5.0, y - 5.0, w + 10.0, 22.0 * ts);
            let resp = if target.is_some() { self.ui.interact(rid, r, CursorIcon::Hand) } else { Default::default() };
            let col = ui::mix(base, pal.ink, resp.hover_t);
            self.ui.label(&name, cx, y, Style::new(Font::Regular, 12.0 * ts, col), TextFx::None);
            if resp.clicked {
                go = target;
            }
            cx += w;
            if i + 1 < n {
                let ly = y + 8.0 * ts;
                self.ui.line(cx + 8.0, ly, cx + 20.0, ly, 0.8, pal.faint);
                cx += 28.0;
            }
        }
        if let Some(v) = go {
            self.set_view(v);
        }
    }

    fn toasts(&mut self) {
        let (w, _) = self.logical();
        let pal = self.ui.pal;
        let ts = self.ts();
        let time = self.time;
        let motion = self.motion();
        let mut open = None;
        let mut dismiss = Vec::new();
        // Clear of the thread drawer when it is open.
        let right = match self.current_channel() {
            Some(ch) if self.thread_open_for(ch) => w - thread::drawer_width(w) - 30.0,
            _ => w - 22.0,
        };
        let tw = 300.0;
        let th = 54.0 * ts;
        let toasts: Vec<(u64, f32, String, String, Id, Id, usize)> = self.toasts.iter().map(|t| (t.id, t.born, t.title.clone(), t.body.clone(), t.channel, t.message, t.count)).collect();
        let mut slot = 0usize;
        let mut note_slot = 0usize;
        let mut drew_glass = false;
        for (id, born, title, body, channel, message, count) in toasts {
            let age = time - born;
            if channel == 0 {
                // A note about something I just did: a compact pill that rises out of the
                // control region, stays a moment, and lifts away.
                const LIFE: f32 = 3.4;
                let out = anim::smoothstep(LIFE, LIFE + 0.24, age);
                if age > LIFE + 0.24 {
                    dismiss.push(id);
                    continue;
                }
                let nh = 34.0 * ts;
                let ns = Style::new(Font::Regular, 12.5 * ts, pal.ink);
                let nw = self.ui.measure(&title, ns) + 40.0;
                let base = self.corner_top() - 12.0 - nh;
                let target = base - note_slot as f32 * (nh + 8.0);
                let sp = self.toast_y.entry(id).or_insert_with(|| {
                    let mut s = Spring::new(base + 14.0, anim::BLOOM);
                    s.set(target);
                    s
                });
                sp.set(target);
                sp.update(self.ui.dt);
                if motion <= 0.0 {
                    sp.snap(target);
                }
                let y = sp.pos - out * 6.0;
                let a = (1.0 - out) * if motion > 0.0 { anim::smoothstep(0.0, 0.14, age) } else { 1.0 };
                let grow = if motion > 0.0 { 0.96 + 0.04 * anim::ease_out_cubic(age / 0.2) } else { 1.0 };
                let right_edge = w - 26.0;
                let r = Rect::new(right_edge - nw * 0.5 - nw * 0.5 * grow, y + nh * 0.5 * (1.0 - grow), nw * grow, nh * grow);
                if !drew_glass {
                    self.ui.backdrop();
                    drew_glass = true;
                }
                let resp = self.ui.interact(ui::id2(ui::id("note"), id), r, CursorIcon::Hand);
                self.ui.glass(r, nh * 0.5 * grow, pal.bg, 0.5, 0.03 + 0.02 * resp.hover_t, a);
                self.ui.label(&title, r.x + 20.0, r.cy() - 8.0 * ts, Style::new(Font::Regular, 12.5 * ts, ui::with_alpha(pal.ink, a)), TextFx::Words { t: age - 0.04, stagger: 0.035 });
                if resp.clicked {
                    dismiss.push(id);
                }
                note_slot += 1;
                continue;
            }
            // leaving: fades and lifts 4 px
            let out = anim::smoothstep(7.0, 7.3, age);
            if age > 7.3 {
                dismiss.push(id);
                continue;
            }
            // Drops in from above, overshoots a touch, settles; the stack slides to make room.
            let target = 22.0 + slot as f32 * (th + 10.0);
            let sp = self.toast_y.entry(id).or_insert_with(|| {
                let mut s = Spring::new(-th - 10.0, anim::BLOOM);
                s.set(target);
                s
            });
            sp.set(target);
            sp.update(self.ui.dt);
            if motion <= 0.0 {
                sp.snap(target);
            }
            let y = sp.pos - out * 4.0;
            let alpha = (1.0 - out) * if motion > 0.0 { anim::smoothstep(0.0, 0.12, age) } else { 1.0 };
            let r = Rect::new(right - tw, y, tw, th);
            if !drew_glass {
                self.ui.backdrop();
                drew_glass = true;
            }
            let resp = self.ui.interact(ui::id2(ui::id("toast"), id), r, CursorIcon::Hand);
            let sc = resp.scale_quiet();
            let rr = Rect::new(r.cx() - r.w * 0.5 * sc, r.cy() - r.h * 0.5 * sc + resp.lift(), r.w * sc, r.h * sc);
            let author = self.store.message(channel, message).map(|m| m.author);
            let mention = self.store.message(channel, message).map(|m| self.store.is_mention(m)).unwrap_or(false);
            if mention && motion > 0.0 && age < 0.9 {
                // one soft pulse of light behind a mention
                let p = (age / 0.9).clamp(0.0, 1.0);
                self.ui.glow(rr.cx(), rr.cy(), tw * 0.65, ui::with_alpha(pal.ink, 0.12 * (1.0 - p) * (p * 6.0).min(1.0)));
            }
            self.ui.glass(rr, 16.0 * sc, pal.bg, 0.5, 0.03 + 0.02 * resp.hover_t, alpha);
            let ax = rr.x + 22.0;
            if let Some(a) = author {
                self.avatar(a, ax, rr.y + 18.0 * ts, 8.0, alpha, a == self.store.me);
            }
            let tx = rr.x + 40.0;
            let st = Style::new(Font::Medium, 12.5 * ts, ui::with_alpha(ui::mix(pal.text, pal.ink, resp.hover_t), alpha));
            self.ui.label(&title, tx, rr.y + 9.0 * ts, st, TextFx::Words { t: age - 0.05, stagger: 0.04 });
            if count > 1 {
                let tw2 = self.ui.measure(&title, st);
                let cs = Style::new(Font::Medium, 11.0 * ts, ui::with_alpha(pal.ink, alpha));
                let label = format!("{count} new");
                let cw = self.ui.measure(&label, cs);
                let since = self.toast_bump.get(&id).map(|&t| time - t).unwrap_or(9.0);
                let bump = if motion > 0.0 { anim::pop(since, 0.15) } else { 1.0 };
                let bx = tx + tw2 + 10.0;
                let br = Rect::new(bx - 6.0, rr.y + 8.0 * ts, cw + 12.0, 17.0 * ts);
                let br = Rect::new(br.cx() - br.w * 0.5 * bump, br.cy() - br.h * 0.5 * bump, br.w * bump, br.h * bump);
                self.ui.rect(br, ui::with_alpha(pal.ink, 0.1 * alpha), br.h * 0.5);
                self.ui.label_scaled(&label, bx, rr.y + 9.0 * ts, cs, TextFx::None, bump, br.cx(), br.cy());
            }
            let bs = Style::new(Font::Regular, 12.0 * ts, ui::with_alpha(pal.soft, alpha));
            let mut b = body.clone();
            let mut cut = false;
            while self.ui.measure(&b, bs) > tw - 60.0 && b.chars().count() > 4 {
                b.pop();
                cut = true;
            }
            if cut {
                b.push_str("...");
            }
            self.ui.label(&b, tx, rr.y + 28.0 * ts, bs, TextFx::Arrive { t: age - 0.12 });
            if resp.clicked {
                open = Some((channel, message));
                dismiss.push(id);
            }
            slot += 1;
        }
        self.toasts.retain(|t| !dismiss.contains(&t.id));
        let alive: Vec<u64> = self.toasts.iter().map(|t| t.id).collect();
        self.toast_y.retain(|k, _| alive.contains(k));
        self.toast_bump.retain(|k, _| alive.contains(k));
        if !self.toasts.is_empty() {
            self.ui.wants_frame = true;
        }
        if let Some((c, m)) = open {
            self.jump_to(c, m);
        }
    }

    pub fn notify(&mut self, ch: Id, msg: Id) {
        if self.intro.is_some() {
            return;
        }
        let Some(m) = self.store.message(ch, msg).cloned() else { return };
        if m.author == self.store.me {
            return;
        }
        // a mention: the figure looks over at the branch and its star flashes
        let calls_me = self.store.is_mention(&m) || self.store.channel(ch).map(|c| c.kind.is_dm() && !c.muted).unwrap_or(false);
        if calls_me && self.store.me().presence != Presence::Dnd {
            self.figure_alert(ch);
            self.mention_pulse(ch);
        }
        let in_view = matches!(self.view, View::Channel(v) if v == ch) && self.focused;
        if !calls_me && !in_view && self.store.channel(ch).map_or(false, |c| !c.muted) {
            self.message_pulse(ch);
        }
        let Some(c) = self.store.channel(ch) else { return };
        if in_view || c.muted {
            return;
        }
        let mention = self.store.is_mention(&m) || c.kind.is_dm();
        let wants = match self.store.settings.notify {
            Notify::All => true,
            Notify::Mentions => mention,
            Notify::Nothing => false,
        };
        if !wants || self.store.me().presence == Presence::Dnd {
            return;
        }
        let title = if c.kind.is_dm() { self.store.dm_title(c) } else { format!("{} in {}", self.store.user(m.author).name, c.name) };
        let body = crate::markdown::plain(&m.text);
        // Group bursts from one channel into a single toast.
        if let Some(t) = self.toasts.iter_mut().find(|t| t.channel == ch) {
            self.toast_bump.insert(t.id, self.time);
            t.count += 1;
            t.body = body;
            t.message = msg;
            t.born = self.time.min(t.born + 1.5);
            return;
        }
        let id = anim::hash64(msg ^ 0x70a57);
        self.toasts.push(Toast { id, born: self.time, title, body, channel: ch, message: msg, count: 1 });
        if self.toasts.len() > 4 {
            self.toasts.remove(0);
        }
    }

    // ------------------------------------------------------------------ helpers

    /// Stippled avatar marker for a user.
    pub fn avatar(&mut self, user: Id, cx: f32, cy: f32, r: f32, alpha: f32, ring: bool) {
        let pal = self.ui.pal;
        if self.store.user(user).avatar.len() == (AVATAR_SIDE * AVATAR_SIDE) as usize {
            let grid = (r * 0.95).round().clamp(7.0, 30.0) as u32;
            let key = (user, grid);
            if !self.pic_dots.contains_key(&key) {
                let dots = crate::image::halftone_dots(&self.store.user(user).avatar, AVATAR_SIDE, grid, user ^ 0x9e37);
                self.pic_dots.insert(key, dots);
            }
            if let Some(dots) = self.pic_dots.get(&key) {
                for &(x, y, s) in dots {
                    self.ui.circle(cx + x * r, cy + y * r, (s * r).max(0.5), ui::with_alpha(pal.particle, alpha));
                }
            }
            return;
        }
        if ring {
            self.ui.ring(cx, cy, r, 1.0, ui::with_alpha(pal.particle, alpha));
            self.ui.circle(cx, cy, r * 0.28, ui::with_alpha(pal.particle, alpha));
            return;
        }
        let dots = self
            .avatars
            .entry(user)
            .or_insert_with(|| {
                let mut rng = anim::Rng::new(anim::hash64(user.wrapping_mul(0x51ED) ^ 0xA7A7));
                let pattern = rng.int(4);
                let mut v = Vec::new();
                let n = 26 + rng.int(14);
                let mut tries = 0;
                while v.len() < n && tries < 800 {
                    tries += 1;
                    let a = rng.range(0.0, std::f32::consts::TAU);
                    let d = rng.f().sqrt();
                    let (x, y) = (a.cos() * d, a.sin() * d);
                    let keep = match pattern {
                        0 => d < 0.95,
                        1 => !(d > 0.35 && d < 0.6),
                        2 => (x + y * 0.5).abs() > 0.15 || d > 0.7,
                        _ => d > 0.45 || d < 0.2,
                    };
                    if keep && v.iter().all(|&(px, py, _): &(f32, f32, f32)| (px - x).powi(2) + (py - y).powi(2) > 0.035) {
                        v.push((x, y, rng.range(0.07, 0.12)));
                    }
                }
                v
            })
            .clone();
        for (x, y, s) in dots {
            self.ui.circle(cx + x * r, cy + y * r, (s * r).max(0.5), ui::with_alpha(pal.particle, alpha));
        }
    }

    /// Fresh demo world, keeping the person: their profile and their settings.
    pub(super) fn start_over(&mut self) {
        self.leave_voice();
        let me = self.store.me().clone();
        let settings = self.store.settings.clone();
        let mut fresh = demo::build(&self.media_dir);
        let fresh_me = fresh.me;
        let old_handle = fresh.me().username.clone();
        if let Some(u) = fresh.user_mut(fresh_me) {
            u.name = me.name;
            u.username = me.username.clone();
            u.pronouns = me.pronouns;
            u.bio = me.bio;
            u.status = me.status;
            u.presence = me.presence;
            u.avatar = me.avatar;
        }
        if old_handle != me.username {
            fresh.rename_mentions(&old_handle, &me.username);
        }
        fresh.settings = settings;
        self.store = fresh;
        self.sim = Sim::new(&self.store);
        self.chats.clear();
        self.lists.clear();
        self.avatars.clear();
        self.pic_dots.clear();
        self.toasts.clear();
        self.history.clear();
        self.tree_key = 0;
        self.store.touch();
        self.set_view(View::Home);
    }

    /// Make a message break up into particles where it stands, then go: hidden for me
    /// (`hide`) or removed (its time ran out). Off screen or with motion off it goes at once.
    pub(super) fn dissolve_message(&mut self, ch: Id, msg: Id, hide: bool) {
        let visible = self.current_channel() == Some(ch) || self.thread.as_ref().map(|t| t.ch == ch).unwrap_or(false);
        if self.motion() <= 0.01 || !visible {
            self.finish_dissolve(ch, msg, hide);
            return;
        }
        if !self.dissolving.iter().any(|d| d.0 == ch && d.1 == msg) {
            self.dissolving.push((ch, msg, self.time, hide));
        }
    }

    fn finish_dissolve(&mut self, ch: Id, msg: Id, hide: bool) {
        if hide {
            self.store.hide(ch, msg);
        } else {
            self.store.remove_message(ch, msg);
        }
        if let Some(t) = &self.thread {
            if t.ch == ch && t.root == msg {
                self.thread = None;
            }
        }
    }

    /// Dissolve progress for a message being drawn (seconds since it started).
    pub(super) fn dissolve_t(&self, ch: Id, msg: Id) -> Option<f32> {
        self.dissolving.iter().find(|d| d.0 == ch && d.1 == msg).map(|d| self.time - d.2)
    }

    /// Finish dissolves that are done and start the ones whose time ran out.
    fn tend_dissolves(&mut self) {
        let len = |app: &App, ch: Id, msg: Id| if app.pruning(ch, msg) { prune::PRUNE_LEN } else { 0.6 };
        let done: Vec<(Id, Id, bool)> = self.dissolving.iter().filter(|d| self.time - d.2 > len(self, d.0, d.1)).map(|d| (d.0, d.1, d.3)).collect();
        if !done.is_empty() {
            self.dissolving.retain(|d| !done.iter().any(|x| x.0 == d.0 && x.1 == d.1));
            for (c, m, h) in done {
                self.finish_dissolve(c, m, h);
            }
        }
        if self.time - self.expiry_check > 0.5 {
            self.expiry_check = self.time;
            for (c, m) in self.store.expired(now()) {
                if !self.dissolving.iter().any(|d| d.0 == c && d.1 == m) {
                    self.dissolve_message(c, m, false);
                }
            }
        }
        if !self.dissolving.is_empty() {
            self.ui.wants_frame = true;
        }
    }

    pub fn burst(&mut self, x: f32, y: f32, n: usize, spread: f32) {
        if self.motion() <= 0.01 {
            return;
        }
        let mut rng = anim::Rng::new((self.time * 1000.0) as u64 ^ ((x as u64) << 20));
        for _ in 0..n {
            let a = rng.range(0.0, std::f32::consts::TAU);
            let s = rng.range(10.0, 60.0) * spread;
            self.fx.push(Fx {
                x: x + rng.range(-spread * 20.0, spread * 20.0),
                y: y + rng.range(-3.0, 3.0),
                vx: a.cos() * s,
                vy: a.sin() * s * 0.5 - 12.0,
                life: 0.0,
                max: rng.range(0.4, 0.9),
                size: rng.range(0.5, 0.95),
                bright: 0.9,
                kind: FxKind::Burst,
            });
        }
    }

    fn update_fx(&mut self, dt: f32) -> Vec<Particle> {
        let mut out = Vec::new();
        for f in self.fx.iter_mut() {
            f.life += dt;
            if f.life < 0.0 {
                // not yet: it waits, unseen, where it will begin
                continue;
            }
            let u = (f.life / f.max).clamp(0.0, 1.0);
            let mut k = 1.0 - u;
            match f.kind {
                FxKind::Petal(ph) => {
                    // a petal: drifts out, settles into a slow fall, sways as it goes
                    f.vx *= (-1.2 * dt).exp();
                    f.vy += (22.0 - f.vy) * (1.0 - (-1.5 * dt).exp());
                    f.x += (f.vx + (f.life * 2.3 + ph).sin() * 9.0) * dt;
                    f.y += f.vy * dt;
                }
                FxKind::Seek(tx, ty) => {
                    let e = 1.0 - (-7.5 * dt).exp();
                    f.x += (tx - f.x) * e + f.vx * dt;
                    f.y += (ty - f.y) * e + f.vy * dt;
                    f.vx *= (-6.0 * dt).exp();
                    f.vy *= (-6.0 * dt).exp();
                    // in, and gone once it has arrived
                    k = anim::smoothstep(0.0, 0.2, u) * (1.0 - anim::smoothstep(0.6, 1.0, u));
                }
                FxKind::Fall(ground) => {
                    f.vy += 700.0 * dt;
                    f.vx *= (-2.0 * dt).exp();
                    f.x += f.vx * dt;
                    f.y += f.vy * dt;
                    // into the dark before it reaches the ground
                    k = (1.0 - anim::smoothstep(ground - 140.0, ground - 20.0, f.y)) * (1.0 - anim::smoothstep(0.85, 1.0, u));
                }
                FxKind::Shed(ground, ph) => {
                    if f.y < ground - 0.5 {
                        f.vx *= (-2.2 * dt).exp();
                        f.vy += (46.0 - f.vy) * (1.0 - (-1.6 * dt).exp());
                        f.x += (f.vx + (f.life * 3.1 + ph).sin() * 10.0) * dt;
                        f.y = (f.y + f.vy * dt).min(ground);
                        if f.y >= ground - 0.5 {
                            f.max = f.max.min(f.life + 0.7);
                        }
                        // it glints as it turns in the air
                        k = anim::smoothstep(0.0, 0.06, u) * (0.7 + 0.3 * (f.life * 8.0 + ph).sin().abs());
                    } else {
                        k = ((f.max - f.life) / 0.7).clamp(0.0, 1.0) * 0.75;
                    }
                }
                FxKind::Sift(ground, term, hold) => {
                    if f.life > hold {
                        f.vy += (term - f.vy) * (1.0 - (-2.4 * dt).exp());
                        f.vx *= (-1.5 * dt).exp();
                        f.x += (f.vx + ((f.life - hold) * 1.9 + term).sin() * 5.0) * dt;
                        f.y += f.vy * dt;
                    }
                    k = (1.0 - anim::smoothstep(ground - 70.0, ground + 2.0, f.y)) * (1.0 - anim::smoothstep(0.88, 1.0, u));
                }
                FxKind::Drift(ph) => {
                    f.vx += (f.life * 1.3 + ph).sin() * 6.0 * dt;
                    f.vy -= 3.0 * dt;
                    f.x += f.vx * dt;
                    f.y += f.vy * dt;
                    k = anim::smoothstep(0.0, 0.15, u) * (1.0 - u);
                }
                FxKind::Burst => {
                    f.vx *= (-3.0 * dt).exp();
                    f.vy = f.vy * (-3.0 * dt).exp() + 8.0 * dt;
                    f.x += f.vx * dt;
                    f.y += f.vy * dt;
                }
            }
            out.push(Particle { x: f.x, y: f.y, size: f.size, bright: k * f.bright, ..Default::default() });
        }
        self.fx.retain(|f| f.life < f.max);
        if !self.fx.is_empty() {
            self.ui.wants_frame = true;
        }
        out
    }

    // ------------------------------------------------------------------ frame

    fn simulate(&mut self, dt: f32, host: &mut dyn Host) {
        if self.intro_blocking() {
            self.save_if_dirty();
            return;
        }
        self.tend_dissolves();
        let focus = match self.view {
            View::Channel(c) => Some(c),
            _ => None,
        };
        let events = self.sim.update(&mut self.store, self.time, focus);
        for e in events {
            match e {
                SimEvent::Posted { channel, message } => {
                    if let Some(st) = self.chats.get_mut(&channel) {
                        st.arrived(message, self.time);
                    }
                    self.notify(channel, message);
                    self.fox_watch(channel, message);
                    self.weave_on_message(channel, message);
                }
                SimEvent::Reacted { channel, message } => {
                    if let Some(st) = self.chats.get_mut(&channel) {
                        st.reacted.insert(message, self.time);
                    }
                    self.weave_on_react(channel, message);
                }
            }
        }
        self.voice.update(&self.sim, &self.store, self.time, dt, host);
        self.save_if_dirty();
    }

    fn save_if_dirty(&mut self) {
        if self.store.dirty {
            match self.saver.pending_since {
                None => self.saver.pending_since = Some(self.time),
                Some(t) if self.time - t > 1.5 => {
                    self.saver.save(&self.store);
                    self.store.dirty = false;
                }
                _ => {}
            }
        }
    }

    fn build_ui(&mut self, host: &mut dyn Host) {
        let (w, _h) = self.logical();
        if self.intro_blocking() {
            self.hover_region = None;
            self.label_hover = None;
            self.intro_ui(host);
            return;
        }
        if !self.awake() {
            // a ritual (opening, asleep, waking, sleeping): the world and the figure, the
            // names only once they wire themselves out, nothing to touch but the ritual
            self.hover_region = None;
            self.label_hover = None;
            if self.ui_shown() > 0.5 && matches!(self.view, View::Home) {
                let labels = self.home_labels();
                if !labels.is_empty() {
                    let _ = self.draw_labels(labels, 13.0, 58.0);
                }
            }
            self.corner();
            self.rite_ui(host);
            return;
        }
        if self.fell_dead() {
            self.hover_region = None;
            self.label_hover = None;
            self.corner();
            self.fell_ui(host);
            return;
        }
        let ready = self.tree_ready();
        if !self.fell_busy() {
            self.bound_keys();
        }
        self.vector_world();
        let overlay_open = !matches!(self.overlay, Overlay::None);
        // a picture dropped by the figure goes onto the Spore Vine, not into a message
        self.vine_take_drops(host);
        // Tree interaction + annotations.
        let mut target = None;
        if !overlay_open && ready {
            target = self.tree_pointer();
        } else {
            self.hover_region = None;
        }
        // Settings unfold over the tree: its annotations step aside meanwhile.
        let settings_open = matches!(self.overlay, Overlay::Settings(_));
        let labels = match self.view {
            // the pool's threads find the branches by themselves: the names step aside
            _ if !ready || settings_open || self.pool_open => Vec::new(),
            View::Home => self.home_labels(),
            View::Branch(b) => self.branch_labels(b),
            _ => Vec::new(),
        };
        let line_len = if matches!(self.view, View::Branch(_)) { 46.0 } else { 58.0 };
        if !labels.is_empty() {
            if let Some(t) = self.draw_labels(labels, 13.0, line_len) {
                target = Some(t);
            }
        } else {
            self.label_hover = None;
            self.hover_name();
        }
        if let Some(t) = target {
            self.activate(t);
        }

        match self.view {
            View::Home => {}
            View::Branch(b) => self.branch_view(b),
            View::Channel(ch) => self.chat_view(ch, host),
            View::Voice(ch) => self.voice_view(ch),
            View::Saved => self.saved_view(),
            View::Updates => self.updates_view(),
        }
        if !matches!(self.view, View::Home) {
            let x = if matches!(self.view, View::Branch(_)) { 44.0 } else { self.column().0 };
            self.breadcrumb(x, 24.0);
        }
        self.voice_landscape_labels();
        self.groves();
        self.mention_stars();
        self.fruits_ui();
        self.lock_ui();
        self.fox_ui();
        self.roots_ui();
        self.echo_ui();
        self.tether_ui();
        self.fossils_ui();
        self.let_leaves_go();
        self.draw_breakaway();
        self.seeds_and_flowers();
        self.rules_ui();
        // a share in progress stays in view: beside the chat, or as a tile
        self.share_in_conversation();
        if ready {
            self.plant_button();
            self.corner();
            self.vine_ui();
            self.worn_ui();
            self.persona_ui();
            self.role_glyphs_ui();
        }
        self.splats_ui();
        self.prune_ui();
        self.shears_ui();
        self.petal_burst();
        if self.regrow().is_some() {
            self.ui.wants_frame = true;
        }
        self.stage_focus_layer(host);
        self.hints_ui();
        self.intro_guide();
        self.toasts();
        if self.weaver.is_some() {
            self.weaver_ui(host);
        } else if !matches!(self.overlay, Overlay::None) {
            self.draw_overlay(host);
        } else {
            if matches!(self.view, View::Home | View::Branch(_)) && ready {
                self.tree_keys();
            }
            if self.ui.input.take_key(Key::Escape) {
                self.back();
            }
        }
        self.fell_ui(host);
        if self.store.settings.show_fps {
            let pal = self.ui.pal;
            let t = format!("{:.0} fps  {:.1} ms", self.fps.1, self.frame_ms);
            self.ui.label(&t, w - 130.0, 14.0, Style::new(Font::Regular, 11.0, pal.dim), TextFx::None);
        }
    }

    /// In conversation views, hovering the small tree names what is under the pointer.
    fn hover_name(&mut self) {
        let Some((li, si)) = self.hover_region else { return };
        if li >= self.lobes.len() {
            return;
        }
        let b = self.lobes[li];
        let same = self.current_branch() == Some(b);
        let (text, anchor) = match si {
            Some(s) if same => {
                let t = match self.subs[li].get(s).copied().unwrap_or(SubTarget::None) {
                    SubTarget::Channel(c) => self.store.channel_title(c),
                    SubTarget::User(u) => self.store.user(u).name.clone(),
                    SubTarget::None => self.branch_name(b),
                };
                (t, self.sub_anchor(li, s, 1.0))
            }
            _ => (self.branch_name(b), self.lobe_anchor(li, 1.0)),
        };
        let pal = self.ui.pal;
        let st = Style::new(Font::Regular, 12.0 * self.ts(), pal.ink);
        let age = self.ui.age(ui::id(&format!("hovername{text}")));
        let grow = anim::spring_step(age, 16.0, 0.6).min(1.0);
        self.ui.line(anchor.0 + 3.0, anchor.1, anchor.0 + 3.0 + 26.0 * grow, anchor.1, 0.9, ui::with_alpha(pal.ink, 0.8));
        self.ui.label(&text, anchor.0 + 35.0, anchor.1 - 8.5, st, TextFx::Appear { t: age, stagger: 0.02, rise: 5.0 });
    }

    fn tree_keys(&mut self) {
        let n = match self.view {
            View::Home => self.lobes.len(),
            View::Branch(b) => self.lobe_of(b).map(|li| self.subs[li].len()).unwrap_or(0),
            _ => 0,
        };
        if n == 0 {
            return;
        }
        let inp = &mut self.ui.input;
        let mut step = 0i32;
        let tab = inp.keys.iter().find(|(k, _, _)| *k == Key::Tab).map(|(_, m, _)| m.shift);
        if inp.take_key(Key::Down) || tab == Some(false) {
            step = 1;
        }
        if inp.take_key(Key::Up) || tab == Some(true) {
            step = -1;
        }
        inp.keys.retain(|(k, _, _)| *k != Key::Tab);
        let enter = inp.take_key(Key::Enter);
        // Typing on the tree opens the command palette with that text.
        if !inp.text.is_empty() && !inp.mods.ctrl {
            let t: String = inp.text.drain(..).collect();
            if !t.trim().is_empty() {
                self.overlay = Overlay::palette_with(self.time, &t);
                return;
            }
        }
        if step != 0 {
            let cur = self.tree_focus.map(|x| x as i32).unwrap_or(if step > 0 { -1 } else { 0 });
            self.tree_focus = Some(((cur + step).rem_euclid(n as i32)) as usize);
        }
        if let Some(i) = self.tree_focus {
            match self.view {
                View::Home if i < self.lobes.len() => self.label_hover = Some((i, None)),
                View::Branch(b) => {
                    if let Some(li) = self.lobe_of(b) {
                        self.label_hover = Some((li, Some(i)));
                    }
                }
                _ => {}
            }
        }
        if enter {
            if let Some(i) = self.tree_focus {
                match self.view {
                    View::Home => {
                        let b = self.lobes[i];
                        self.open_branch(b);
                    }
                    View::Branch(b) => {
                        if let Some(li) = self.lobe_of(b) {
                            match self.subs[li].get(i).copied() {
                                Some(SubTarget::Channel(c)) => self.open_channel(c),
                                Some(SubTarget::User(u)) => self.overlay = Overlay::profile(u, (self.logical().0 * 0.6, 200.0), self.time),
                                _ => {}
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    fn branch_view(&mut self, b: Branch) {
        let pal = self.ui.pal;
        let ts = self.ts();
        let age = self.time - self.view_changed_at;
        let (title, desc) = match b {
            Branch::Community(c) => self.store.community(c).map(|c| (c.name.clone(), c.description.clone())).unwrap_or_default(),
            _ => (self.branch_name(b), String::new()),
        };
        let x = 44.0;
        let y = 58.0;
        self.ui.label(&title, x, y, Style::new(Font::Light, 30.0 * ts, pal.ink), TextFx::Appear { t: age - 0.1, stagger: 0.02, rise: 8.0 });
        let mut yy = y + 46.0 * ts;
        if !desc.is_empty() {
            self.ui.label(&desc, x, yy, Style::new(Font::Regular, 13.0 * ts, pal.dim), TextFx::Appear { t: age - 0.25, stagger: 0.008, rise: 4.0 });
            yy += 20.0 * ts;
        }
        if let Branch::Community(c) = b {
            let (n, online) = self.store.community(c).map(|c| (c.members.len(), c.members.iter().filter(|&&m| self.store.user(m).presence == Presence::Online).count())).unwrap_or((0, 0));
            let t = format!("{n} {}, {online} here now", if n == 1 { "member" } else { "members" });
            self.ui.label(&t, x, yy, Style::new(Font::Regular, 12.0 * ts, pal.faint), TextFx::Appear { t: age - 0.35, stagger: 0.008, rise: 4.0 });
        }
        if b == Branch::Friends {
            let req: Vec<Id> = self.store.users.iter().filter(|u| u.request_in).map(|u| u.id).collect();
            let mut yy = y + 56.0 * ts;
            for u in req {
                let name = self.store.user(u).name.clone();
                self.ui.label(&format!("{name} wants to be friends"), x, yy, Style::new(Font::Regular, 13.0 * ts, pal.text), TextFx::Appear { t: age - 0.3, stagger: 0.01, rise: 4.0 });
                let by = yy + 21.0 * ts;
                let mut rx = x;
                for (label, accept) in [("accept", true), ("decline", false)] {
                    if self.text_button(&format!("req{u}{label}"), label, rx, by) {
                        if let Some(user) = self.store.user_mut(u) {
                            user.request_in = false;
                            user.friend = accept;
                        }
                        self.store.touch();
                    }
                    rx += 70.0;
                }
                yy += 54.0 * ts;
            }
        }
    }

    /// A small underlined text button with a bouncy press. Returns true when clicked.
    pub fn text_button(&mut self, key: &str, label: &str, x: f32, y: f32) -> bool {
        let pal = self.ui.pal;
        let ts = self.ts();
        let st = Style::new(Font::Regular, 12.5 * ts, pal.soft);
        let tw = self.ui.measure(label, st);
        let r = Rect::new(x - 5.0, y - 3.0, tw + 10.0, 21.0 * ts);
        let resp = self.ui.interact(ui::id(key), r, CursorIcon::Hand);
        let sc = resp.scale();
        let col = ui::mix(pal.soft, pal.ink, resp.hover_t);
        self.ui.label_scaled(label, x, y, Style::new(Font::Regular, 12.5 * ts, col), TextFx::None, sc, x + tw * 0.5, y + 9.0 * ts);
        let uw = tw * (0.35 + 0.65 * resp.hover_t);
        self.ui.line(x + (tw - uw) * 0.5, y + 18.0 * ts, x + (tw + uw) * 0.5, y + 18.0 * ts, 0.8, ui::with_alpha(col, 0.6));
        resp.clicked
    }

    /// Conversation column (x, width) in logical px.
    pub fn column(&self) -> (f32, f32) {
        let (w, _) = self.logical();
        if let Some(split) = self.share_side() {
            let x0 = split + 26.0;
            let keep = w - self.corner_room();
            let right = if keep - x0 >= 360.0 { keep } else { w - 40.0 };
            return (x0, (right - x0).clamp(300.0, 780.0));
        }
        let x0 = (w * 0.27).max(330.0);
        let mut right = w - (w * 0.07).max(60.0);
        // An open thread drawer takes the right side; the conversation makes room once.
        if let View::Channel(ch) = self.view {
            if self.thread_open_for(ch) {
                right = right.min(w - thread::drawer_width(w) - 70.0);
            }
        }
        // leave the bottom right to the person when the window has room for both
        let keep = w - self.corner_room();
        if keep - x0 >= 520.0 {
            right = right.min(keep);
        }
        let width = (right - x0).clamp(320.0, 780.0);
        (x0, width)
    }

    fn render_world(&mut self, dt: f32) -> FrameData {
        let (lw, lh) = self.logical();
        let s = self.scale;
        let gk = ((lw * 10.0) as u32, (self.store.settings.grass_density * 100.0) as u32);
        if gk != self.grass_key {
            self.grass = world::build_grass(lw, self.store.settings.grass_density, 11, corner::MEADOW_KEEP);
            self.r.set_grass(&self.grass.particles);
            self.grass_key = gk;
        }
        let sk = (self.fb_w, self.fb_h);
        if sk != self.stars_key {
            let stars = world::build_stars(lw, lh, 3);
            self.r.set_stars(&stars);
            self.stars_key = sk;
        }
        let st = self.store.settings.clone();
        let pal = self.ui.pal;
        // reduced motion: the world (tree, grass, the dots of the fx) holds still
        let motion = if st.reduced_motion { 0.0 } else { self.motion() };
        let mut regions = vec![[0u8; 4]; world::REGIONS];
        for (i, v) in self.region_hl.iter().enumerate().take(world::REGIONS) {
            for c in 0..4 {
                regions[i][c] = (v[c].clamp(0.0, 1.0) * 255.0) as u8;
            }
        }
        let (ox, oy, z) = self.tree_xf();
        let pc = [pal.particle[0], pal.particle[1], pal.particle[2]];
        let (amp, grow) = self.voice.landscape();
        let (vk, vring) = self.vector_k();
        let tree_alpha = if vk >= 1.0 { 0.0 } else { self.tree_alpha() * self.fell_tree_alpha() };
        let still_k = self.stillness();
        let fx = self.update_fx(dt);
        let (lobe_a, lobe_b) = self.update_lobes(dt);
        let arches = self.arches(dt);
        let reach = self.reach_params(dt);
        let (mx, my) = self.ui.mouse();
        let pointer = self.ui.input.mouse_in && matches!(self.overlay, Overlay::None);
        let wake_k = if pointer { 1.0 } else { 0.0 };
        let tree_wake = [(mx - ox) / z.max(0.01), (my - oy) / z.max(0.01), self.wake[0] / z.max(0.01) * wake_k, self.wake[1] / z.max(0.01) * wake_k];
        // near the meadow, the pointer's wake reaches the grass
        let near_grass = wake_k * (1.0 - anim::smoothstep(40.0, 240.0, self.ground_y() - my));
        let ripple = match self.ripple {
            Some((rx, ry, at)) if self.time - at < 2.5 => [rx, ry, self.time - at],
            _ => [0.0, 0.0, -1.0],
        };
        if ripple[2] >= 0.0 {
            self.ui.wants_frame = true;
        }
        FrameData {
            // holding still, the stars and leaves keep the moment they stopped at
            time: if still_k >= 0.999 { self.power.frozen } else { self.time },
            bg: BgParams {
                color: [pal.bg[0], pal.bg[1], pal.bg[2]],
                frame_color: [pal.frame[0], pal.frame[1], pal.frame[2]],
                frame_px: if st.frame { 8.0 * s } else { 0.0 },
                grain: if st.texture { 1.0 } else { 0.0 },
            },
            stars_alpha: if st.stars { 1.0 } else { 0.0 },
            tree: (tree_alpha > 0.0).then(|| TreeParams {
                offset: [ox * s, oy * s],
                scale: z * s,
                size_scale: z.powf(0.42) * s,
                // holding still (photosynthesis), the tree is a charcoal etching
                color: [pc[0] * (1.0 - 0.12 * still_k), pc[1] * (1.0 - 0.12 * still_k), pc[2] * (1.0 - 0.12 * still_k)],
                alpha: tree_alpha,
                motion: motion * (1.0 - self.fell_still()) * self.wind() * (1.0 - still_k),
                grow: self.sow_tree_grow().unwrap_or_else(|| self.tree_grow()),
                lobe_a,
                lobe_b,
                wake: tree_wake,
                fell: self.fell_params(),
                ripple,
                rise: self.sow_rise(),
                arch_a: arches.0,
                arch_b: arches.1,
                snap: if vk > 0.0 && vk < 1.0 { [lw * 0.5 * s, lh * 0.5 * s, vring * s] } else { [0.0, 0.0, 0.0] },
                breath: self.breath(motion * (1.0 - self.fell_still()) * self.wind() * (1.0 - still_k)),
                reach,
            }),
            regions,
            // the meadow belongs to the world: it lines the bottom at home and beside
            // conversations, and falls away below when the camera dives into the crown
            grass: (self.ground_y() - 140.0 < lh && self.dive() < 0.99).then(|| GrassParams {
                ground_px: (self.ground_y() + 3.0) * s,
                scale: s,
                // very little wind of its own; voices in a call stir it a bit more
                wind: 0.22 + 0.45 * self.voice.activity(),
                color: pc,
                alpha: (1.0 - self.dive()) * self.fell_grass() * if vk > 0.0 && vring > ((lh * 0.5 - self.ground_y()).abs()) { 0.0 } else { 1.0 },
                // deafened, the grass stops moving (and asleep, the wind has died)
                motion: motion * (1.0 - self.grass_hush()) * self.wind() * (1.0 - still_k),
                amp,
                slot_x: self.grass.slot_x,
                grow,
                slot_r: 64.0,
                breeze: self.breeze,
                wake: match self.breeze_at_strike {
                    // the strike blows the grass flat, outward from where it hit
                    Some((x, at)) if self.time - at < 1.1 => [x, 0.0, 2.4 * (-3.5 * (self.time - at)).exp()],
                    _ => [mx, self.wake[0], near_grass],
                },
                sow: self.sow_grass(),
            }),
            ui: std::mem::take(&mut self.ui.inst),
            batches: std::mem::take(&mut self.ui.batches),
            fx,
            fx_color: pc,
            text_gamma: 0.82,
            ui_sparse: ui::Palette::sparse(st.contrast),
            ui_focus: [self.gather[0].pos * s, self.gather[1].pos * s, self.gather[2].pos * s, self.gather[3].pos * s],
            ui_focus_k: self.gather_k.pos.clamp(0.0, 1.0),
            ui_pointer: {
                let (mx, my) = self.ui.mouse();
                [mx * s, my * s, if self.ui.input.mouse_in { 64.0 * s } else { 0.0 }]
            },
            shake: {
                let (sx, sy) = self.fell_shake();
                [sx * s, sy * s]
            },
        }
    }

    /// Low contrast: the hovered thing draws the scattered dots back into it, and a few
    /// loose ones fly in from around it.
    fn update_gather(&mut self, dt: f32) {
        let (w, h) = self.logical();
        let sparse = ui::Palette::sparse(self.store.settings.contrast);
        let target = self.ui.hot_rect.filter(|r| r.w * r.h < w * h * 0.12 && r.w < w * 0.7);
        match target {
            Some(r) => {
                let first = self.gather_k.pos < 0.02;
                for (sp, v) in self.gather.iter_mut().zip([r.x, r.y, r.right(), r.bottom()]) {
                    sp.set(v);
                    if first {
                        sp.snap(v);
                    }
                }
                self.gather_k.set(1.0);
                if self.gather_for != self.ui.hot && sparse > 0.05 && self.motion() > 0.0 {
                    let mut rng = anim::Rng::new(self.ui.hot.unwrap_or(0) ^ (self.time * 977.0) as u64);
                    for _ in 0..(10.0 + 14.0 * sparse) as usize {
                        let (tx, ty) = (rng.range(r.x, r.right()), rng.range(r.y, r.bottom()));
                        let a = rng.range(0.0, std::f32::consts::TAU);
                        let d = rng.range(26.0, 70.0);
                        self.fx.push(Fx {
                            x: tx + a.cos() * d,
                            y: ty + a.sin() * d * 0.6,
                            vx: 0.0,
                            vy: 0.0,
                            life: 0.0,
                            max: rng.range(0.35, 0.6),
                            size: rng.range(0.45, 0.8),
                            bright: 0.8,
                            kind: FxKind::Seek(tx, ty),
                        });
                    }
                }
            }
            None => self.gather_k.set(0.0),
        }
        self.gather_for = target.and(self.ui.hot);
        for sp in self.gather.iter_mut() {
            sp.update(dt);
        }
        self.gather_k.update(dt);
        if !self.gather_k.settled() {
            self.ui.wants_frame = true;
        }
    }

    fn render_frame(&mut self, host: &mut dyn Host, dt: f32) -> Pace {
        let t0 = std::time::Instant::now();
        let (lw, lh) = self.logical();
        self.ui.pal = ui::Palette::new(self.store.settings.contrast);
        anim::set_calm(self.store.settings.reduced_motion);
        self.ui.motion = self.motion();
        // the text size eases to its setting; its letters tremble while it changes
        self.ts_now.set(self.store.settings.text_scale.clamp(0.8, 1.5));
        self.ts_now.update(dt);
        self.ui.text_jitter = if self.store.settings.reduced_motion { 0.0 } else { (self.ts_now.vel.abs() * 2.6).min(1.3) };
        if !self.ts_now.settled() {
            self.ui.wants_frame = true;
        }
        self.ui.begin(dt, lw, lh, self.scale);
        self.rite_tick();
        self.track_wake(dt);
        self.sync_tree();
        self.cam.update(dt);
        self.simulate(dt, host);
        self.mic_meter = false;
        self.build_ui(host);
        self.tend_mic(host);
        self.tend_share(host);
        self.tend_echo(host);
        self.tend_tether(host);
        self.tend_hud(host, dt);
        self.tend_migration(host);
        if !self.devices_set {
            self.devices_set = true;
            let st = &self.store.settings;
            if !st.input_device.is_empty() {
                host.set_audio_device(true, Some(st.input_device.as_str()));
            }
            if !st.output_device.is_empty() {
                host.set_audio_device(false, Some(st.output_device.as_str()));
            }
        }
        self.sync_globals(host);
        if self.time > self.activity_at {
            self.activity_at = self.time + 5.0;
            self.activity_now = if self.store.settings.show_activity { host.activity() } else { None };
        }
        self.update_regions(dt);
        self.update_gather(dt);
        self.tend_power(host, dt);
        self.title_bar(host);
        let cursor = self.ui.end();
        host.set_cursor(cursor);
        self.r.sync_atlas(&mut self.ui.fonts.atlas);
        let frame = self.render_world(dt);
        self.r.render(&frame);
        self.r.render_strip(&frame, self.win_h, self.bar_px);
        self.ui.inst = frame.ui;
        self.ui.batches = frame.batches;
        self.frame_ms = self.frame_ms * 0.9 + t0.elapsed().as_secs_f32() * 1000.0 * 0.1;
        self.fps.0 += dt;
        self.fps.2 += 1;
        if self.fps.0 > 0.5 {
            self.fps.1 = self.fps.2 as f32 / self.fps.0;
            self.fps = (0.0, self.fps.1, 0);
        }
        let animating = self.ui.wants_frame || !self.cam.settled() || self.voice.channel.is_some() || !self.toasts.is_empty() || !self.fx.is_empty() || self.time - self.last_input < 0.6;
        self.watch_frame_rate(animating);
        let resting = self.stillness() >= 0.999 && self.time - self.last_input > 0.6 && self.fx.is_empty();
        self.rest_for = if self.minimized {
            0.25
        } else if resting {
            1.0
        } else {
            0.0
        };
        let pace = if self.minimized {
            Pace::Idle(0.25)
        } else if resting {
            // photosynthesis: about one frame a second until something happens
            Pace::Idle(1.0)
        } else if animating {
            Pace::Animate
        } else if self.store.settings.low_power || self.motion() <= 0.01 || self.vector_k().0 >= 1.0 {
            Pace::Idle(0.5)
        } else {
            Pace::Ambient(1.0 / 30.0)
        };
        // the ghost hud keeps its thirty frames a second while it shows
        match pace {
            Pace::Idle(s) | Pace::Ambient(s) if self.hud.live() && s > 1.0 / 30.0 => Pace::Ambient(1.0 / 30.0),
            p => p,
        }
    }

    /// One place decides whether the microphone is open: a call that is transmitting
    /// (or waiting on push to talk) or the input meter on screen. Nothing else.
    fn tend_mic(&mut self, host: &mut dyn Host) {
        let want = self.voice.want_mic || self.mic_meter;
        if want != self.mic_host_on {
            let ok = host.set_mic_capture(want);
            if want {
                self.voice.mic_ok = ok;
            }
            self.mic_host_on = want;
        }
    }
}

fn button_index(b: MouseButton) -> usize {
    match b {
        MouseButton::Left => 0,
        MouseButton::Right => 1,
        MouseButton::Middle => 2,
    }
}

#[allow(dead_code)]
pub fn color_a(c: Color, a: f32) -> Color {
    ui::with_alpha(c, a)
}

impl PlatformApp for App {
    fn event(&mut self, e: Event, host: &mut dyn Host) {
        self.stirred = true;
        self.handle(e, host);
    }

    fn frame(&mut self, host: &mut dyn Host, dt: f32) -> Pace {
        let dt = if self.autotest.is_some() { 1.0 / 60.0 } else { dt.clamp(0.0, 0.05) };
        self.time += dt;
        if let Some(at) = self.autotest.as_mut() {
            let evs = at.tick(dt);
            for e in evs {
                self.handle(e, host);
            }
        }
        // The ghost hud over a game: while Yui rests behind it (or is minimized) the
        // world is drawn as seldom as ever, and in between only the call and the hud
        // move, with nothing drawn in the window.
        if self.autotest.is_none() && self.hud.live() && self.rest_for > 0.0 && !std::mem::take(&mut self.stirred) && self.time - self.full_at < self.rest_for && host.skip_present() {
            self.voice.update(&self.sim, &self.store, self.time, dt, host);
            self.tend_mic(host);
            self.tend_hud(host, dt);
            return Pace::Ambient(1.0 / 30.0);
        }
        self.stirred = false;
        self.full_at = self.time;
        let pace = self.render_frame(host, dt);
        if let Some(at) = self.autotest.as_mut() {
            if let Some(name) = at.pending_shot.take() {
                let px = self.r.read_pixels(self.win_h);
                at.save_ppm(&name, self.fb_w, self.win_h, &px);
            }
            if at.done {
                host.request_quit();
            }
            return Pace::Animate;
        }
        if self.quit {
            host.request_quit();
        }
        pace
    }

    fn shutdown(&mut self) {
        if let View::Channel(ch) = self.view {
            let t = self.composer.text();
            self.store.set_draft(ch, &t);
        }
        self.saver.flush(&self.store);
    }
}
