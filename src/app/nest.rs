//! The Emoji Nest and its Media Loom (the emoji button, and a reaction's picker).
//!
//! The emoji button lowers a nest of glowing, stippled vines from the top of the
//! window. It settles low in the middle of the conversation and stays put, whatever
//! the pointer does, until you click outside it or press escape. Over its rim a
//! vortex of dust is the search: what you type forms in the dust, and what is in the
//! nest narrows at once to what is called that. Over the nest, what is in it floats
//! up toward the pointer; the one under it swells, with a thread of light to where
//! you are writing. Three glowing nodes on the rim weave it into emoji, stickers or
//! GIFs: the contents come apart into dust and gather again as the other kind.
//!
//! An emoji clicked snaps into what you are writing and the nest stays; a sticker or
//! a GIF flies out across the window, splats onto the input and is sent, as moving
//! dust. The GIFs are the ones already here (on your vine, in your conversations,
//! from links), or, with a GIPHY key in settings and GIF links allowed, GIPHY's: what
//! you type goes there a moment after you stop typing. (Tenor closed its API in 2026.)

use super::expr::{core_of, EMOJI, STICKERS};
use super::pool::Letters;
use super::vine::GifLink;
use super::{App, Fx, FxKind};
use crate::anim;
use crate::font::Font;
use crate::model::Id;
use crate::platform::{CursorIcon, Host, Key};
use crate::text::Style;
use crate::textedit::TextEdit;
use crate::ui::{self, Rect, TextFx};
use std::collections::HashMap;
use std::sync::mpsc::Receiver;

const TAU: f32 = std::f32::consts::TAU;
const PI: f32 = std::f32::consts::PI;
/// Going back up when it closes.
const LIFT: f32 = 0.4;
/// A typed search goes to GIPHY this long after the last key.
const ASK_AFTER: f32 = 0.6;
/// A sticker, a GIF or an emoji flying out to the input.
const FLY: f32 = 0.38;

pub enum SporeFor {
    /// Into the composer of this conversation.
    Composer(Id),
    /// A reaction on this message.
    React(Id, Id),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Tab {
    Emoji,
    Stickers,
    Gifs,
}

#[derive(Clone, Debug)]
enum Item {
    Emoji(u8, char),
    Own(String),
    /// Add the place's own emoji (keepers).
    Add,
    /// One of the stickers worn on the figure.
    Sticker(u8),
    /// A sticker on your Spore Vine.
    Art(usize),
    /// A moving picture already here: its sticker file and name.
    Gif(String, String),
    /// One found on GIPHY: its preview's link and title (fetched as it shows).
    Found(String, String),
}

type Found = Result<Vec<(String, String)>, String>;

pub struct Spore {
    pub target: SporeFor,
    pub born: f32,
    /// Where the input is (the threads and the flights go there).
    pub at: (f32, f32),
    pub closing: Option<f32>,
    /// Which place's own emoji it offers.
    pub place: Option<Id>,
    edit: TextEdit,
    letters: Letters,
    /// When the search last changed (the vortex spins up).
    typed_at: f32,
    tab: Tab,
    tab_at: f32,
    /// Rows scrolled past.
    first_row: usize,
    /// GIPHY: what came back for each search, and the one on its way.
    found: HashMap<String, Found>,
    asking: Option<(String, Receiver<Found>)>,
    /// Flying out to the input: what, from where, since when, landed yet.
    flying: Vec<(Item, (f32, f32), f32, bool)>,
}

impl Spore {
    pub fn new(target: SporeFor, at: (f32, f32), place: Option<Id>, time: f32) -> Spore {
        Spore {
            target,
            born: time,
            at,
            closing: None,
            place,
            edit: TextEdit::default(),
            letters: Letters::default(),
            typed_at: -9.0,
            tab: Tab::Emoji,
            tab_at: -9.0,
            first_row: 0,
            found: HashMap::new(),
            asking: None,
            flying: Vec::new(),
        }
    }
}

fn tab_name(t: Tab) -> &'static str {
    match t {
        Tab::Emoji => "emoji",
        Tab::Stickers => "stickers",
        Tab::Gifs => "gifs",
    }
}

impl App {
    /// What is in the nest for its tab and its search.
    fn nest_items(&mut self, s: &mut Spore) -> Vec<Item> {
        let q = s.edit.text().trim().to_lowercase();
        let named = |n: &str| q.is_empty() || n.to_lowercase().contains(&q);
        let mut v = Vec::new();
        match s.tab {
            Tab::Emoji => {
                for e in EMOJI {
                    if named(e.2) {
                        v.push(Item::Emoji(e.0, e.1));
                    }
                }
                if let Some(p) = s.place {
                    for (name, _) in self.store.place(p).emoji.iter().take(40) {
                        if named(name) {
                            v.push(Item::Own(name.clone()));
                        }
                    }
                    if q.is_empty() && matches!(s.target, SporeFor::Composer(_)) && self.keeps(self.store.me, p) {
                        v.push(Item::Add);
                    }
                }
            }
            Tab::Stickers => {
                for (i, st) in self.store.extra.stickers.iter().enumerate() {
                    if named(&st.name) {
                        v.push(Item::Art(i));
                    }
                }
                for k in 1..STICKERS.len() as u8 {
                    if named(STICKERS[k as usize]) {
                        v.push(Item::Sticker(k));
                    }
                }
            }
            Tab::Gifs => {
                let key = self.store.settings.giphy_key.clone();
                if !q.is_empty() && !key.is_empty() && self.store.settings.gif_links {
                    if let Some((aq, rx)) = &s.asking {
                        match rx.try_recv() {
                            Ok(r) => {
                                let aq = aq.clone();
                                s.found.insert(aq, r);
                                s.asking = None;
                            }
                            Err(std::sync::mpsc::TryRecvError::Disconnected) => s.asking = None,
                            Err(std::sync::mpsc::TryRecvError::Empty) => {}
                        }
                    }
                    // each search asked once, a moment after the last key
                    if s.asking.is_none() && !s.found.contains_key(&q) && self.time - s.typed_at > ASK_AFTER {
                        let (tx, rx) = std::sync::mpsc::channel();
                        let (k2, q2) = (key, q.clone());
                        std::thread::spawn(move || {
                            let _ = tx.send(super::vine::giphy_search(&k2, &q2));
                        });
                        s.asking = Some((q.clone(), rx));
                    }
                    if let Some(Ok(list)) = s.found.get(&q) {
                        for (url, title) in list {
                            v.push(Item::Found(url.clone(), title.clone()));
                        }
                    }
                    self.ui.wants_frame = true;
                } else {
                    for (file, name) in self.gifs_here() {
                        if named(&name) {
                            v.push(Item::Gif(file, name));
                        }
                    }
                }
            }
        }
        v
    }

    /// The file a GIPHY find is kept in once it has come (fetched the first time it shows).
    fn found_file(&mut self, url: &str) -> Option<String> {
        let (host, path) = crate::platform::https_parts(url)?;
        self.link_file(url, &GifLink::Direct(host, path))
    }

    /// One thing in the nest, drawn at a point and a size.
    fn nest_draw_item(&mut self, s: &Spore, it: &Item, p: (f32, f32), size: f32, on: bool, a: f32) {
        let pal = self.ui.pal;
        let t = self.time;
        let still = self.motion() <= 0.0 || self.store.settings.reduced_motion;
        match it {
            Item::Emoji(k, _) => self.ui.pictogram_alive(*k, p.0, p.1, size, ui::with_alpha(ui::mix(pal.soft, pal.ink, if on { 1.0 } else { 0.72 }), a), if still { 0.0 } else { t }, core_of(*k)),
            Item::Own(name) => {
                let idx = s.place.map(|pl| self.store.place(pl).emoji.iter().position(|(n, _)| n == name).unwrap_or(0)).unwrap_or(0);
                self.ui.pictogram(128 + idx as u8, p.0, p.1, size * 1.1, ui::with_alpha(pal.ink, a));
            }
            Item::Add => {
                for j in 0..10 {
                    let aa = j as f32 * 2.399;
                    let r = (j as f32 / 10.0).sqrt() * 4.0;
                    self.ui.circle(p.0 + aa.cos() * r, p.1 + aa.sin() * r, 0.7, ui::with_alpha(pal.ink, a));
                }
                self.ui.ring(p.0, p.1, 9.0, 0.8, ui::with_alpha(pal.soft, 0.6 * a));
            }
            Item::Sticker(k) => {
                for j in 0..14 {
                    let aa = j as f32 / 14.0 * TAU;
                    self.ui.circle(p.0 + aa.cos() * size * 0.3, p.1 + 3.0 + aa.sin() * size * 0.36, 0.45, ui::with_alpha(pal.soft, 0.4 * a));
                }
                self.draw_sticker(*k, p.0, p.1 + 3.0, size * 0.34, size * 0.4, a, 1.0);
            }
            Item::Art(idx) => {
                if let Some(st) = self.store.extra.stickers.get(*idx).cloned() {
                    let sz = size * 1.6;
                    self.draw_art(&st.file, Rect::new(p.0 - sz * 0.5, p.1 - sz * 0.5, sz, sz), ui::with_alpha(pal.ink, a));
                }
            }
            Item::Gif(file, _) => {
                let sz = size * 1.7;
                self.draw_art(file, Rect::new(p.0 - sz * 0.5, p.1 - sz * 0.5, sz, sz), ui::with_alpha(pal.ink, a));
            }
            Item::Found(url, _) => {
                let sz = size * 1.7;
                match self.found_file(url) {
                    Some(f) => self.draw_art(&f, Rect::new(p.0 - sz * 0.5, p.1 - sz * 0.5, sz, sz), ui::with_alpha(pal.ink, a)),
                    None => {
                        // on its way: a slow ring of dust
                        for j in 0..12 {
                            let aa = j as f32 / 12.0 * TAU + if still { 0.0 } else { t * 1.8 };
                            self.ui.circle(p.0 + aa.cos() * 9.0, p.1 + aa.sin() * 9.0, 0.6, ui::with_alpha(pal.soft, 0.55 * a));
                        }
                    }
                }
            }
        }
    }

    /// The Emoji Nest, for one frame.
    pub(super) fn spore_ui(&mut self, mut s: Spore, host: &mut dyn Host) -> Option<Spore> {
        let t = self.time;
        let pal = self.ui.pal;
        let (w, h) = self.logical();
        let ts = self.ts();
        let still = self.motion() <= 0.0 || self.store.settings.reduced_motion;
        let age = t - s.born;
        let closing = s.closing.map(|c| t - c);
        if let Some(c) = closing {
            if still || (c > LIFT && s.flying.iter().all(|f| t - f.2 > FLY)) {
                return None;
            }
        }
        let react = matches!(s.target, SporeFor::React(..));
        if react {
            s.tab = Tab::Emoji;
        }
        // ---- typing is the search (the letters go nowhere else while it is open)
        if s.closing.is_none() {
            let mut keys = std::mem::take(&mut self.ui.input.keys);
            let mut txt = std::mem::take(&mut self.ui.input.text);
            let before = s.edit.text();
            s.edit.handle(&mut keys, &mut txt, host, t, false, None);
            let now = s.edit.text();
            if now.chars().count() > 32 {
                s.edit.set(&now.chars().take(32).collect::<String>());
            }
            if s.edit.text() != before {
                s.typed_at = t;
                s.first_row = 0;
            }
            let mut esc = false;
            keys.retain(|(k, _, _)| {
                let e = *k == Key::Escape;
                esc |= e;
                !e
            });
            self.ui.input.keys = keys;
            if esc {
                s.closing = Some(t);
            }
        }
        let items = self.nest_items(&mut s);
        // ---- where it hangs: low in the middle of the conversation, over the input
        let (colx, colw) = self.column();
        let gifs = s.tab == Tab::Gifs;
        let nw = (if gifs { 590.0 } else { 520.0 } * ts).min(w - 40.0);
        let nh = if gifs { 250.0 } else { 220.0 } * ts;
        let hw = nw * 0.5;
        let cx = (colx + colw * 0.5).clamp(hw + 20.0, w - hw - 20.0);
        let rest = (h - 130.0 * ts - nh).max(110.0 * ts);
        // lowered from the top of the window, settling with a small bounce
        let from = -nh - 40.0;
        let k_in = if still { 1.0 } else { anim::ease_out_cubic((age / 0.45).min(1.0)) };
        let bounce = if still || !(0.45..0.75).contains(&age) { 0.0 } else { ((age - 0.45) / 0.3 * PI).sin() * 9.0 };
        let lift = closing.map_or(0.0, |c| anim::ease_in_out((c / LIFT).min(1.0)));
        let top0 = from + (rest - from) * k_in + bounce;
        let top = top0 + (from - top0) * lift;
        let vis = (1.0 - lift) * k_in.max(0.2);
        let rim = top + 18.0 * ts;
        let deep = nh - 18.0 * ts;
        let bowl = |x: f32| -> f32 {
            let u = ((x - cx) / hw).clamp(-1.0, 1.0);
            rim + deep * (1.0 - u * u).max(0.0).sqrt()
        };
        // the world steps back; a click outside the nest closes it
        self.ui.rect(Rect::new(0.0, 0.0, w, h), ui::with_alpha(pal.bg, 0.42 * vis), 0.0);
        let outside = self.ui.interact(ui::id("nest-out"), Rect::new(0.0, 0.0, w, h), CursorIcon::Arrow);
        let area = Rect::new(cx - hw - 12.0, top - 64.0 * ts, nw + 24.0, nh + 76.0 * ts);
        let (mx, my) = self.ui.mouse();
        let over = s.closing.is_none() && self.ui.input.mouse_in && area.contains(mx, my);
        // ---- the vines it hangs from, and the nest itself
        for side in [-0.42f32, 0.42] {
            let x = cx + hw * side;
            let mut y = 0.0;
            while y < rim {
                self.ui.circle(x + (y * 0.05 + side * 9.0).sin() * 1.5, y, 0.55, ui::with_alpha(pal.soft, 0.32 * vis));
                y += 5.0;
            }
        }
        self.ui.glow(cx, rim + deep * 0.45, hw * 1.05, ui::with_alpha(pal.bg, 0.62 * vis));
        self.ui.glow(cx, rim + deep * 0.5, hw * 0.8, ui::with_alpha(pal.ink, 0.045 * vis));
        let n = (nw / 3.2) as usize;
        for strand in 0..11u64 {
            let h1 = anim::hash01(strand ^ 0x9e3);
            let h2 = anim::hash01(strand ^ 0x47b);
            let dip = 0.22 + 0.78 * strand as f32 / 10.0;
            let lean = (h1 - 0.5) * 0.35;
            for i in 0..n {
                let u = i as f32 / (n - 1) as f32;
                let x = cx - hw + nw * u;
                let wob = (u * 9.0 + h2 * 6.0 + if still { 0.0 } else { t * 0.6 }).sin() * 2.0;
                let y = (rim + deep * dip * (u * PI).sin() * (1.0 + lean * (u - 0.5)) + wob).min(bowl(x));
                let lit = ((u * 13.0 + h1 * 7.0 + if still { 0.0 } else { t * 1.1 }).sin()).max(0.0);
                self.ui.circle(x, y, 0.7, ui::with_alpha(ui::mix(pal.dim, pal.ink, 0.25 + 0.6 * lit), (0.45 + 0.4 * lit) * vis));
            }
        }
        for i in 0..240 {
            let a = i as f32 / 240.0 * TAU;
            let near = a.sin() > 0.0;
            self.ui.circle(cx + a.cos() * hw, rim + a.sin() * 10.0 * ts, 0.8, ui::with_alpha(pal.ink, if near { 0.8 } else { 0.38 } * vis));
        }
        for i in 0..170 {
            let u = i as f32 / 169.0 * 2.0 - 1.0;
            let x = cx + u * hw;
            self.ui.circle(x, bowl(x), 0.85, ui::with_alpha(pal.ink, 0.62 * vis));
        }
        // ---- the search: a vortex of dust over the rim, the letters drawn out of it
        let (vx, vy) = (cx + if react { 0.0 } else { 70.0 * ts }, rim - 34.0 * ts);
        let swirl = 1.0 + 5.0 * (-(t - s.typed_at).max(0.0) * 4.0).exp();
        for j in 0..80u64 {
            let h1 = anim::hash01(j ^ 0x1f3);
            let h2 = anim::hash01(j ^ 0x8c5);
            let a = h1 * TAU + if still { 0.0 } else { t * (0.7 + h2) * swirl };
            let r = 10.0 + 80.0 * h2 * h2;
            self.ui.circle(vx + a.cos() * r * ts, vy + a.sin() * (4.0 + 12.0 * h2) * ts, 0.55, ui::with_alpha(pal.soft, (0.2 + 0.45 * (1.0 - h2)) * vis));
        }
        let q = s.edit.text();
        let st = Style::new(Font::Light, 20.0 * ts, pal.ink);
        let tw = self.ui.measure(&q, st);
        let mut lt = std::mem::take(&mut s.letters);
        self.dust_letters(&mut lt, &s.edit, vx - tw * 0.5, vy - 13.0 * ts, st, (vx, vy, 80.0 * ts, 14.0 * ts), vis, 0.8);
        s.letters = lt;
        // ---- the loom: three glowing nodes on the rim
        if !react {
            for (i, tab) in [Tab::Emoji, Tab::Stickers, Tab::Gifs].into_iter().enumerate() {
                let x = cx - hw + 30.0 * ts + i as f32 * 74.0 * ts;
                let y = rim - 30.0 * ts + if still { 0.0 } else { (t * 1.3 + i as f32 * 2.0).sin() * 2.0 };
                let on = s.tab == tab;
                let label = tab_name(tab);
                let lst = Style::new(Font::Regular, 11.5 * ts, ui::with_alpha(if on { pal.ink } else { pal.dim }, vis));
                let lw = self.ui.measure(label, lst);
                let r = Rect::new(x - 9.0, y - 10.0, lw + 24.0, 20.0);
                let resp = if s.closing.is_none() { self.ui.interact(ui::id2(ui::id("nest-tab"), i as u64), r, CursorIcon::Hand) } else { ui::Resp::default() };
                let lit = if on { 1.0 } else { 0.35 + 0.4 * resp.hover_t };
                self.ui.glow(x, y, 9.0 + 4.0 * lit, ui::with_alpha(pal.ink, 0.16 * lit * vis));
                self.ui.circle(x, y, 2.6 + lit, ui::with_alpha(pal.ink, (0.4 + 0.6 * lit) * vis));
                if on {
                    self.ui.ring(x, y, 6.5, 0.8, ui::with_alpha(pal.ink, 0.7 * vis));
                }
                self.ui.label(label, x + 11.0, y - 7.5 * ts, lst, TextFx::None);
                if resp.clicked && !on {
                    // the contents come apart into dust, and gather again as the other kind
                    if !still {
                        let mut rng = anim::Rng::new((t * 1000.0) as u64 ^ 0x100a);
                        for _ in 0..50 {
                            let (px, py) = (cx + rng.range(-hw * 0.7, hw * 0.7), rim + rng.range(20.0, deep * 0.8));
                            self.fx.push(Fx { x: px, y: py, vx: rng.range(-60.0, 60.0), vy: rng.range(-70.0, 10.0), life: 0.0, max: rng.range(0.3, 0.6), size: 0.6, bright: 0.6, kind: FxKind::Burst });
                        }
                    }
                    s.tab = tab;
                    s.tab_at = t;
                    s.first_row = 0;
                }
            }
        }
        // ---- what is in it: rows that follow the bowl's curve
        let cell = if gifs { 60.0 } else { 48.0 } * ts;
        let mut rows: Vec<(f32, usize)> = Vec::new();
        for r in 0..5 {
            let y = rim + 32.0 * ts + r as f32 * cell;
            let depth = (y - rim) / deep;
            if depth > 0.9 {
                break;
            }
            let half = (hw - 28.0 * ts) * (1.0 - depth * depth).max(0.0).sqrt();
            rows.push((y, ((half * 2.0) / cell).floor().max(1.0) as usize));
        }
        let row0 = rows.first().map_or(1, |r| r.1).max(1);
        let capacity: usize = rows.iter().map(|r| r.1).sum();
        // the wheel goes through more than fits
        let more_rows = (items.len().saturating_sub(capacity) + row0 - 1) / row0;
        if over && self.ui.input.wheel.1 != 0.0 {
            if self.ui.input.wheel.1 < 0.0 {
                s.first_row = (s.first_row + 1).min(more_rows);
            } else {
                s.first_row = s.first_row.saturating_sub(1);
            }
            self.ui.input.wheel = (0.0, 0.0);
        }
        let skip = (s.first_row * row0).min(items.len());
        // the slots, row by row; a row not filled sits in the middle
        let mut slots: Vec<(f32, f32)> = Vec::new();
        let mut left = items.len() - skip;
        for &(y, k) in &rows {
            let m = k.min(left);
            let span = m.saturating_sub(1) as f32 * cell;
            for i in 0..m {
                slots.push((cx - span * 0.5 + i as f32 * cell, y));
            }
            left -= m;
        }
        let form = if still { 1.0 } else { anim::smoothstep(0.0, 0.4, t - s.tab_at.max(s.born + 0.3)) };
        let mut pos: Vec<(f32, f32)> = Vec::new();
        for (j, slot) in slots.iter().enumerate().take(items.len() - skip) {
            let h1 = anim::hash01(j as u64 ^ 0x51e);
            let h2 = anim::hash01(j as u64 ^ 0x2a9);
            // gathering out of dust scattered through the bowl
            let start = (cx + (h1 - 0.5) * nw * 0.8, rim + h2 * deep * 0.8);
            let mut p = (start.0 + (slot.0 - start.0) * form, start.1 + (slot.1 - start.1) * form);
            if !still {
                p.1 += (t * 0.9 + j as f32 * 1.7).sin() * 1.5;
            }
            // over the nest, they float up toward the pointer
            if over {
                let (dx, dy) = (mx - p.0, my - p.1);
                let pull = (1.0 - dx.hypot(dy) / 150.0).max(0.0);
                p.0 += dx * 0.1 * pull;
                p.1 += dy * 0.1 * pull - 3.0 * pull;
            }
            p.1 += top - top0;
            pos.push(p);
        }
        let hover = if over { pos.iter().enumerate().map(|(i, p)| (i, (p.0 - mx).hypot(p.1 - my))).filter(|x| x.1 < cell * 0.5).min_by(|a, b| a.1.total_cmp(&b.1)).map(|x| x.0) } else { None };
        let base = if gifs { 24.0 } else { 17.0 } * ts;
        for (j, p) in pos.iter().copied().enumerate() {
            let it = items[skip + j].clone();
            let on = hover == Some(j);
            let size = base * if on { 1.4 } else { 1.0 };
            let a = vis * form;
            self.ui.glow(p.0, p.1, size * 0.95, ui::with_alpha(pal.ink, if on { 0.13 } else { 0.035 } * a));
            self.nest_draw_item(&s, &it, p, size, on, a);
            let id = ui::id2(ui::id("nest-item"), anim::hash_str(&format!("{:?}{:?}", s.tab, it)));
            let r = Rect::new(p.0 - cell * 0.45, p.1 - cell * 0.45, cell * 0.9, cell * 0.9);
            let resp = if s.closing.is_none() && form > 0.6 { self.ui.interact(id, r, CursorIcon::Hand) } else { ui::Resp::default() };
            if on {
                // a thread of light from it to where you are writing
                let (ax, ay) = s.at;
                let ctl = (p.0 + (ax - p.0) * 0.2, (p.1 + ay) * 0.5 + 30.0);
                let pulse = if still { -1.0 } else { (t * 1.4).fract() };
                for k in 0..44 {
                    let u = k as f32 / 43.0;
                    let x = (1.0 - u) * (1.0 - u) * p.0 + 2.0 * (1.0 - u) * u * ctl.0 + u * u * ax;
                    let y = (1.0 - u) * (1.0 - u) * p.1 + 2.0 * (1.0 - u) * u * ctl.1 + u * u * ay;
                    let glint = (1.0 - ((u - pulse).abs() / 0.08).min(1.0)) * 0.6;
                    self.ui.circle(x, y, 0.7 + glint, ui::with_alpha(pal.ink, (0.55 + glint) * vis));
                }
                self.ui.wants_frame = true;
            }
            if resp.clicked {
                let me = self.store.me;
                let mut sent = false;
                match (&s.target, &it) {
                    (SporeFor::Composer(_), Item::Emoji(_, c)) => {
                        self.composer.insert(&format!("{c} "), t);
                        s.flying.push((it.clone(), p, t, false));
                    }
                    (SporeFor::Composer(_), Item::Own(n)) => {
                        self.composer.insert(&format!(":{n}: "), t);
                        s.flying.push((it.clone(), p, t, false));
                    }
                    (SporeFor::Composer(_), Item::Add) => {
                        if let Some(pl) = s.place {
                            self.add_own_emoji(pl, host);
                        }
                    }
                    (SporeFor::Composer(ch), Item::Sticker(k)) => {
                        let ch = *ch;
                        self.send_sticker(ch, *k);
                        sent = true;
                    }
                    (SporeFor::Composer(ch), Item::Art(idx)) => {
                        let ch = *ch;
                        self.send_art(ch, *idx);
                        sent = true;
                    }
                    (SporeFor::Composer(ch), Item::Gif(file, name)) => {
                        let ch = *ch;
                        self.post_extra(ch, String::new(), format!("art:{file}|origin:{me}|aname:{name}"));
                        sent = true;
                    }
                    (SporeFor::Composer(ch), Item::Found(url, title)) => {
                        let ch = *ch;
                        // only once it has come (and been made into dust)
                        if let Some(file) = self.found_file(url) {
                            self.post_extra(ch, String::new(), format!("art:{file}|origin:{me}|aname:{title}"));
                            sent = true;
                        }
                    }
                    (SporeFor::React(ch, msg), Item::Emoji(k, _)) => {
                        let (ch, msg) = (*ch, *msg);
                        self.message_action(ch, super::chat::MsgAction::React(msg, *k), host);
                        s.closing = Some(t);
                    }
                    _ => {}
                }
                if sent {
                    s.flying.push((it.clone(), p, t, false));
                    s.closing = Some(t);
                }
            }
        }
        // what to say when it is empty
        let empty = if !items.is_empty() {
            None
        } else if gifs {
            let q = q.trim().to_lowercase();
            let searching = !q.is_empty() && !self.store.settings.giphy_key.is_empty() && self.store.settings.gif_links;
            if searching {
                match s.found.get(&q) {
                    Some(Err(e)) => Some(format!("giphy did not answer ({e})")),
                    Some(Ok(_)) => Some(format!("giphy has nothing called {q}")),
                    None => Some("asking giphy".to_string()),
                }
            } else if !q.is_empty() {
                Some(format!("no gifs here called {q}"))
            } else if self.store.settings.giphy_key.is_empty() {
                Some("no gifs here yet; a giphy key in settings, privacy, lets you search giphy".to_string())
            } else {
                Some("type to search giphy".to_string())
            }
        } else if !q.trim().is_empty() {
            Some(format!("nothing called {}", q.trim()))
        } else {
            None
        };
        if let Some(line) = empty {
            let st = Style::new(Font::Regular, 12.5 * ts, ui::with_alpha(pal.dim, vis * form.max(0.5)));
            let lw = self.ui.measure(&line, st);
            self.ui.label(&line, cx - lw * 0.5, rim + deep * 0.38, st, TextFx::None);
        }
        // ---- flying out to the input, and splatting there
        let (ax, ay) = s.at;
        let mut fl = std::mem::take(&mut s.flying);
        for f in fl.iter_mut() {
            let u = ((t - f.2) / FLY).min(1.0);
            if u < 1.0 {
                let e = u * u;
                let p = (f.1 .0 + (ax - f.1 .0) * e, f.1 .1 + (ay - f.1 .1) * e - (u * PI).sin() * 50.0);
                let it = f.0.clone();
                self.nest_draw_item(&s, &it, p, base * (1.0 - 0.45 * u), false, 1.0);
                self.ui.wants_frame = true;
            } else if !f.3 {
                f.3 = true;
                for j in 0..22 {
                    let a = j as f32 / 22.0 * TAU;
                    self.fx.push(Fx { x: ax, y: ay, vx: a.cos() * 90.0, vy: a.sin() * 40.0 - 20.0, life: 0.0, max: 0.4, size: 0.6, bright: 0.7, kind: FxKind::Burst });
                }
            }
        }
        fl.retain(|f| t - f.2 < FLY + 0.5);
        s.flying = fl;
        if s.closing.is_none() && outside.clicked && !area.contains(mx, my) {
            s.closing = Some(t);
        }
        self.ui.wants_frame = true;
        Some(s)
    }
}
