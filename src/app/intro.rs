//! First launch. The landscape starts almost empty: a few words about Yui, a name,
//! an optional picture, a few choices, and then the tree grows out of the ground.

use super::*;
use crate::image;
use crate::model::AVATAR_SIDE;
use crate::text;
use crate::textedit::TextEdit;
use crate::ui::Resp;

pub const STEP_HELLO: u8 = 0;
pub const STEP_NAME: u8 = 1;
pub const STEP_PICTURE: u8 = 2;
pub const STEP_CHOICES: u8 = 3;
pub const STEP_GROW: u8 = 4;

/// How long the tree takes to grow (seconds).
pub const GROW_SECONDS: f32 = 3.4;

pub struct Intro {
    pub step: u8,
    pub step_at: f32,
    /// Moving to another step: (target, start time).
    pub leaving: Option<(u8, f32)>,
    pub name: TextEdit,
    pub avatar: Vec<u8>,
    pub avatar_at: f32,
    pub pick_failed: bool,
    pub grow_at: f32,
}

impl Intro {
    pub fn new(store: &Store, time: f32) -> Intro {
        let mut name = TextEdit::default();
        name.set(&store.me().name);
        Intro { step: STEP_HELLO, step_at: time, leaving: None, name, avatar: store.me().avatar.clone(), avatar_at: -10.0, pick_failed: false, grow_at: 0.0 }
    }
}

/// A lowercase handle from a display name: letters, digits, '_' and '.'.
pub fn handle_from(name: &str) -> String {
    let mut out = String::new();
    for c in name.trim().to_lowercase().chars() {
        let folded = match c {
            'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' => "a",
            'æ' => "ae",
            'ç' | 'ć' | 'č' => "c",
            'ď' | 'đ' => "d",
            'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ė' | 'ę' | 'ě' => "e",
            'ì' | 'í' | 'î' | 'ï' | 'ī' | 'į' | 'ı' => "i",
            'ł' | 'ľ' | 'ĺ' => "l",
            'ñ' | 'ń' | 'ň' => "n",
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ő' | 'ø' | 'ō' => "o",
            'œ' => "oe",
            'ŕ' | 'ř' => "r",
            'ś' | 'š' | 'ş' | 'ș' => "s",
            'ß' => "ss",
            'ť' | 'ţ' | 'ț' => "t",
            'ù' | 'ú' | 'û' | 'ü' | 'ű' | 'ū' | 'ů' | 'ų' => "u",
            'ý' | 'ÿ' => "y",
            'ź' | 'ż' | 'ž' => "z",
            c if c.is_ascii_alphanumeric() || c == '_' || c == '.' => {
                out.push(c);
                continue;
            }
            c if c.is_whitespace() || c == '-' => "_",
            _ => "",
        };
        out.push_str(folded);
    }
    while out.contains("__") {
        out = out.replace("__", "_");
    }
    out.trim_matches(|c| c == '_' || c == '.').chars().take(24).collect()
}

impl App {
    /// Growth of the tree: 0 hides it, >= 1.1 is fully grown.
    pub(super) fn tree_grow(&self) -> f32 {
        match &self.intro {
            // after the intro: whole, unless it is growing into a new height
            None => self.regrow().unwrap_or(2.0),
            Some(i) if i.step < STEP_GROW => 0.0,
            Some(i) => {
                if self.motion() <= 0.01 {
                    return 2.0;
                }
                let t = ((self.time - i.grow_at) / GROW_SECONDS).clamp(0.0, 1.0);
                // Slow start, steady rise, gentle arrival.
                t * t * (3.0 - 2.0 * t) * 1.12
            }
        }
    }

    /// Camera push in while the tree grows (multiplies the zoom).
    pub(super) fn intro_zoom(&self) -> f32 {
        match &self.intro {
            Some(i) if i.step >= STEP_GROW && self.motion() > 0.01 => {
                let t = ((self.time - i.grow_at) / GROW_SECONDS).clamp(0.0, 1.0);
                let e = 1.0 - (1.0 - t) * (1.0 - t);
                0.9 + 0.1 * e
            }
            _ => 1.0,
        }
    }

    /// The introduction is still covering the app (before the tree grows).
    pub(super) fn intro_blocking(&self) -> bool {
        self.intro.as_ref().map(|i| i.step < STEP_GROW).unwrap_or(false)
    }

    /// True once the tree can be touched (always, outside the introduction).
    pub(super) fn tree_ready(&self) -> bool {
        // regrowing into a new height after the intro does not hide anything
        self.intro.is_none() || self.tree_grow() >= 1.1
    }

    pub(super) fn intro_ui(&mut self, host: &mut dyn Host) {
        let Some(mut it) = self.intro.take() else { return };
        let pal = self.ui.pal;
        let ts = self.ts();
        let (w, h) = self.logical();
        let motion = self.motion();
        let mut fade = 1.0f32;
        let mut lift = 0.0f32;
        if let Some((to, at)) = it.leaving {
            let p = if motion > 0.01 { ((self.time - at) / 0.26).clamp(0.0, 1.0) } else { 1.0 };
            fade = 1.0 - p;
            lift = -12.0 * p * p;
            self.ui.wants_frame = true;
            if p >= 1.0 {
                it.step = to;
                // Coming back to the first page should not replay its slow entrance.
                it.step_at = if to == STEP_HELLO { self.time - 0.9 } else { self.time };
                it.leaving = None;
                fade = 1.0;
                lift = 0.0;
                if to == STEP_GROW {
                    self.begin_growth(&mut it);
                    self.intro = Some(it);
                    return;
                }
            }
        }
        let interactive = it.leaving.is_none();
        let age = self.time - it.step_at;
        let x = (w * 0.5 - 240.0).max(56.0);
        let mut y = (h * 0.28).max(80.0) + lift;
        let mut go: Option<u8> = None;
        let enter = interactive && self.ui.input.take_key(Key::Enter);
        let back = interactive && it.step > STEP_HELLO && self.ui.input.take_key(Key::Escape);
        let heading = |t: f32| TextFx::Appear { t, stagger: 0.018, rise: 10.0 };
        match it.step {
            STEP_HELLO => {
                let st = Style::new(Font::Light, 78.0 * ts, ui::with_alpha(pal.ink, fade));
                self.ui.label("yui", x - 5.0, y, st, TextFx::Appear { t: age - 0.35, stagger: 0.13, rise: 26.0 });
                y += 112.0 * ts;
                let st = Style::new(Font::Regular, 17.0 * ts, ui::with_alpha(pal.text, fade));
                self.ui.label("a quiet place to talk with the people you like.", x, y, st, TextFx::Words { t: age - 0.8, stagger: 0.07 });
                y += 28.0 * ts;
                let st = Style::new(Font::Regular, 17.0 * ts, ui::with_alpha(pal.soft, fade));
                self.ui.label("every space you join grows into a living tree.", x, y, st, TextFx::Words { t: age - 1.3, stagger: 0.07 });
                y += 74.0 * ts;
                if self.pill_button("intro-start", "start on this computer", x, y, age - 1.45, fade, interactive) || (enter && age > 0.4) {
                    go = Some(STEP_NAME);
                }
            }
            STEP_NAME => {
                let st = Style::new(Font::Light, 32.0 * ts, ui::with_alpha(pal.ink, fade));
                self.ui.label("what should people call you?", x - 2.0, y, st, heading(age));
                y += 76.0 * ts;
                // The field: large letters that bounce in as they are typed.
                let fw = 420.0f32.min(w - x - 56.0);
                if interactive {
                    let mut keys = std::mem::take(&mut self.ui.input.keys);
                    let mut txt = std::mem::take(&mut self.ui.input.text);
                    txt.retain(|c| *c != '\n' && *c != '\r');
                    it.name.handle(&mut keys, &mut txt, host, self.time, false, None);
                    self.ui.input.keys = keys;
                    self.ui.input.text = txt;
                    if it.name.chars.len() > 40 {
                        let t: String = it.name.chars.iter().take(40).collect();
                        it.name.set(&t);
                    }
                }
                let fst = Style::new(Font::Light, 30.0 * ts, ui::with_alpha(pal.ink, fade));
                let text = it.name.text();
                let l = text::layout_plain(&mut self.ui.fonts, &text, fst, f32::INFINITY, 38.0 * ts);
                let born = it.name.born.clone();
                let time = self.time;
                let appear = age - 0.25;
                self.ui.text_ex(&l, x, y, 1.0, TextFx::None, |g| {
                    let a = time - born.get(g.idx as usize).copied().unwrap_or(-9.0);
                    let a = if a > 50.0 { appear - g.idx as f32 * 0.03 } else { a };
                    if a > 0.7 || motion <= 0.0 {
                        return None;
                    }
                    let k = anim::spring_step(a.max(0.0), 24.0, 0.4);
                    Some((0.0, (1.0 - k) * 12.0, 0.5 + 0.5 * k, (a * 12.0).clamp(0.0, 1.0)))
                });
                let cx = x + l.caret_x.get(it.name.cursor).copied().unwrap_or(0.0) + 1.0;
                let pulse = 0.55 + 0.45 * ((self.time - it.name.last_edit) * 5.4).cos();
                let ca = if self.time - it.name.last_edit < 0.5 { 1.0 } else { pulse };
                self.ui.line(cx, y + 6.0, cx, y + 36.0 * ts, 1.5, ui::with_alpha(pal.ink, ca * fade));
                let grow = if motion > 0.01 { anim::spring_step(age - 0.1, 12.0, 0.9).min(1.0) } else { 1.0 };
                let line_y = y + 48.0 * ts;
                self.ui.line(x, line_y, x + fw * grow, line_y, 1.0, ui::with_alpha(pal.soft, 0.75 * fade));
                let field = Rect::new(x - 6.0, y - 6.0, fw + 12.0, 60.0 * ts);
                self.ui.interact(ui::id("intro-name"), field, CursorIcon::Text);
                y += 66.0 * ts;
                let handle = handle_from(&text);
                if !handle.is_empty() {
                    let hst = Style::new(Font::Regular, 14.5 * ts, ui::with_alpha(pal.dim, fade));
                    self.ui.label(&format!("@{handle}"), x, y, hst, TextFx::Appear { t: age - 0.35, stagger: 0.01, rise: 5.0 });
                }
                y += 64.0 * ts;
                let ok = !text.trim().is_empty();
                if self.pill_button("intro-name-next", "next", x, y, age - 0.45, fade, interactive && ok) || (enter && ok) {
                    go = Some(STEP_PICTURE);
                }
                if interactive && self.text_button("intro-name-back", "back", x + 108.0, y + 10.0 * ts) {
                    go = Some(STEP_HELLO);
                }
                self.ui.wants_frame = true;
            }
            STEP_PICTURE => {
                let st = Style::new(Font::Light, 32.0 * ts, ui::with_alpha(pal.ink, fade));
                self.ui.label("add a picture, if you like", x - 2.0, y, st, heading(age));
                y += 84.0 * ts;
                // Dropping an image on the window works here too.
                let dropped = std::mem::take(&mut self.ui.input.dropped);
                let mut chosen: Option<std::path::PathBuf> = if interactive { dropped.into_iter().next() } else { None };
                let r = 52.0;
                let (ax, ay) = (x + r, y + r);
                let pk = if motion > 0.01 { anim::spring_step(age - 0.15, 15.0, 0.55) } else { 1.0 };
                if it.avatar.is_empty() {
                    self.ui.ring(ax, ay, r * pk.max(0.0), 1.0, ui::with_alpha(pal.soft, 0.8 * fade));
                    self.ui.circle(ax, ay, r * 0.12 * pk.max(0.0), ui::with_alpha(pal.particle, fade));
                } else {
                    let dots = image::halftone_dots(&it.avatar, AVATAR_SIDE, 34, 7);
                    let since = self.time - it.avatar_at;
                    for (dx, dy, dr) in dots {
                        // Dots bloom outward from the middle when a picture arrives.
                        let d = (dx * dx + dy * dy).sqrt();
                        let k = if motion > 0.01 { anim::spring_step(since - d * 0.35, 18.0, 0.5).clamp(0.0, 1.2) } else { 1.0 };
                        if k <= 0.0 {
                            continue;
                        }
                        self.ui.circle(ax + dx * r, ay + dy * r, (dr * r * k).max(0.5), ui::with_alpha(pal.particle, fade * k.min(1.0)));
                    }
                    if since < 1.5 {
                        self.ui.wants_frame = true;
                    }
                }
                let bx = x + r * 2.0 + 40.0;
                if interactive && self.text_button("intro-pick", "choose an image", bx, ay - 26.0) {
                    chosen = host.pick_files().into_iter().next();
                }
                if !it.avatar.is_empty() && interactive && self.text_button("intro-unpick", "remove", bx, ay + 4.0) {
                    it.avatar.clear();
                    it.pick_failed = false;
                }
                if let Some(p) = chosen {
                    match host.load_image(&p) {
                        Some(img) if img.w > 0 && img.h > 0 => {
                            it.avatar = image::avatar_thumb(&img, AVATAR_SIDE);
                            it.avatar_at = self.time;
                            it.pick_failed = false;
                        }
                        _ => it.pick_failed = true,
                    }
                }
                if it.pick_failed {
                    let est = Style::new(Font::Regular, 14.0 * ts, ui::with_alpha(pal.soft, fade));
                    self.ui.label("that file could not be opened as an image", bx, ay + 34.0, est, TextFx::None);
                }
                y += r * 2.0 + 58.0 * ts;
                let label = if it.avatar.is_empty() { "skip" } else { "next" };
                if self.pill_button("intro-pic-next", label, x, y, age - 0.35, fade, interactive) || enter {
                    go = Some(STEP_CHOICES);
                }
                if interactive && self.text_button("intro-pic-back", "back", x + 108.0, y + 10.0 * ts) {
                    go = Some(STEP_NAME);
                }
            }
            _ => {
                let st = Style::new(Font::Light, 32.0 * ts, ui::with_alpha(pal.ink, fade));
                self.ui.label("a few choices", x - 2.0, y, st, heading(age));
                y += 80.0 * ts;
                let right = x + 440.0f32.min(w - x - 56.0);
                let mut s = self.store.settings.clone();
                let mut anyone = s.dm_from == Privacy::Everyone;
                let mut changed = false;
                {
                    let row = |app: &mut App, n: usize, label: &str, key: &str, v: &mut bool, y: f32| -> bool {
                        let fx = TextFx::Appear { t: age - 0.12 - n as f32 * 0.05, stagger: 0.008, rise: 6.0 };
                        app.set_label(label, x, y, fx, fade);
                        if interactive {
                            app.set_toggle(key, v, right, y)
                        } else {
                            false
                        }
                    };
                    changed |= row(self, 0, "anyone can send you messages", "intro-dm", &mut anyone, y);
                    changed |= row(self, 1, "show when you are online", "intro-presence", &mut s.show_presence, y + 40.0 * ts);
                    changed |= row(self, 2, "accept friend requests", "intro-friends", &mut s.friend_requests, y + 80.0 * ts);
                    changed |= row(self, 3, "reduce motion", "intro-motion", &mut s.reduced_motion, y + 120.0 * ts);
                }
                if changed {
                    s.dm_from = if anyone { Privacy::Everyone } else { Privacy::Friends };
                    self.store.settings = s;
                    self.store.touch();
                }
                y += 226.0 * ts;
                if self.pill_button("intro-grow", "grow my tree", x, y, age - 0.4, fade, interactive) || enter {
                    go = Some(STEP_GROW);
                }
                if interactive && self.text_button("intro-choices-back", "back", x + 160.0, y + 10.0 * ts) {
                    go = Some(STEP_PICTURE);
                }
            }
        }
        if back && go.is_none() {
            go = Some(it.step - 1);
        }
        if let Some(to) = go {
            if it.leaving.is_none() {
                it.leaving = Some((to, self.time));
                self.ui.wants_frame = true;
            }
        }
        self.intro = Some(it);
    }

    /// Apply what was chosen and start growing the tree.
    fn begin_growth(&mut self, it: &mut Intro) {
        it.grow_at = self.time;
        let me = self.store.me;
        let name = it.name.text().trim().to_string();
        let old = self.store.me().username.clone();
        if !name.is_empty() {
            let mut handle = handle_from(&name);
            if handle.is_empty() {
                handle = old.clone();
            }
            let base = handle.clone();
            let mut k = 2;
            while self.store.users.iter().any(|u| u.id != me && u.username == handle) {
                handle = format!("{base}{k}");
                k += 1;
            }
            if let Some(u) = self.store.user_mut(me) {
                u.name = name;
                u.username = handle.clone();
            }
            if handle != old {
                self.store.rename_mentions(&old, &handle);
            }
        }
        if let Some(u) = self.store.user_mut(me) {
            u.avatar = it.avatar.clone();
        }
        self.pic_dots.retain(|k, _| k.0 != me);
        self.store.settings.onboarded = true;
        self.store.touch();
        self.saver.save(&self.store);
    }

    /// After the tree has grown: one line on what the tree is, until a branch is opened.
    pub(super) fn intro_guide(&mut self) {
        let Some(it) = self.intro.as_ref() else { return };
        if it.step < STEP_GROW || !matches!(self.overlay, Overlay::None) {
            return;
        }
        let pal = self.ui.pal;
        let ts = self.ts();
        let since = self.time - it.grow_at;
        let t = if self.motion() > 0.01 { since - GROW_SECONDS * 0.8 } else { 1.0 };
        if t < 0.0 {
            self.ui.wants_frame = true;
            return;
        }
        let st = Style::new(Font::Light, 30.0 * ts, pal.ink);
        self.ui.label("this is your tree", 44.0, 54.0, st, TextFx::Appear { t, stagger: 0.03, rise: 10.0 });
        let st = Style::new(Font::Regular, 16.0 * ts, pal.soft);
        self.ui.label("every branch is a place. open one.", 44.0, 54.0 + 46.0 * ts, st, TextFx::Appear { t: t - 0.35, stagger: 0.012, rise: 7.0 });
    }

    /// An outlined, rounded button that pops in and squashes when pressed.
    pub(super) fn pill_button(&mut self, key: &str, label: &str, x: f32, y: f32, age: f32, alpha: f32, enabled: bool) -> bool {
        let pal = self.ui.pal;
        let ts = self.ts();
        let size = 15.0 * ts;
        let st = Style::new(Font::Regular, size, pal.ink);
        let tw = self.ui.measure(label, st);
        let (bw, bh) = (tw + 46.0, 40.0 * ts);
        let r = Rect::new(x, y, bw, bh);
        let resp = if enabled && alpha > 0.6 && age > 0.0 { self.ui.interact(ui::id(key), r, CursorIcon::Hand) } else { Resp::default() };
        let pop = if self.motion() > 0.01 { anim::spring_step(age.max(0.0), 17.0, 0.5) } else { 1.0 };
        if age < 0.0 {
            self.ui.wants_frame = true;
            return false;
        }
        let a = alpha * (age * 5.0).clamp(0.0, 1.0) * if enabled { 1.0 } else { 0.4 };
        let sc = resp.scale() * (0.82 + 0.18 * pop);
        let rr = Rect::new(r.cx() - bw * sc * 0.5, r.cy() - bh * sc * 0.5, bw * sc, bh * sc);
        let col = ui::mix(pal.soft, pal.ink, resp.hover_t);
        if resp.hover_t > 0.01 {
            self.ui.rect(rr, ui::with_alpha(pal.ink, 0.07 * resp.hover_t * a), bh * sc * 0.5);
        }
        self.ui.rect_stroke(rr, ui::with_alpha(col, 0.85 * a), bh * sc * 0.5, 1.0);
        // the glyphs scale with the pill (no new sizes are rasterised while it springs)
        let lst = Style::new(Font::Regular, size, ui::with_alpha(ui::mix(pal.text, pal.ink, resp.hover_t), a));
        self.ui.label_scaled(label, rr.cx() - tw * 0.5, rr.cy() - size * 0.74, lst, TextFx::None, sc, rr.cx(), rr.cy());
        if pop < 0.999 {
            self.ui.wants_frame = true;
        }
        resp.clicked
    }
}
