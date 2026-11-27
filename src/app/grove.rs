//! The grove: the tree grows with the communities you are part of, up to 25 per
//! account. Planting one, leaving one, the gentle sheet when the grove is full, and
//! the one time petal burst when the tree reaches full bloom.

use super::overlays::Overlay;
use super::{App, Branch, View};
use crate::anim::{self};
use crate::font::Font;
use crate::model::Id;
use crate::platform::{CursorIcon, Host, Key};
use crate::text::Style;
use crate::textedit::TextEdit;
use crate::ui::{self, Rect, TextFx};
use crate::world::MAX_COMMUNITIES;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SheetKind {
    /// Name a new community.
    Plant,
    /// 25 already: leave one first.
    Full,
    /// Leave this community (asks first: it removes its conversations here).
    Leave(Id),
}

pub struct Sheet {
    pub kind: SheetKind,
    pub born: f32,
    pub closing: Option<f32>,
    pub edit: TextEdit,
}

impl Sheet {
    pub fn new(kind: SheetKind, time: f32) -> Sheet {
        Sheet { kind, born: time, closing: None, edit: TextEdit::default() }
    }
}

impl App {
    /// Open the right sheet for planting: the name field, or the full grove.
    pub(super) fn plant(&mut self) {
        let kind = if self.store.communities.len() >= MAX_COMMUNITIES { SheetKind::Full } else { SheetKind::Plant };
        self.overlay = Overlay::Sheet(Sheet::new(kind, self.time));
    }

    /// The community you are in right now, if any.
    pub(super) fn current_community(&self) -> Option<Id> {
        match self.current_branch() {
            Some(Branch::Community(c)) => Some(c),
            _ => None,
        }
    }

    /// While the tree grows into a new height (planting, leaving), how far it is.
    pub(super) fn regrow(&self) -> Option<f32> {
        let since = self.time - self.tree_regrow;
        if since < 0.0 || since > 1.6 || self.motion() <= 0.01 {
            return None;
        }
        let t = since / 1.6;
        let from = self.regrow_from;
        Some(from + (1.35 - from) * t * t * (3.0 - 2.0 * t))
    }

    /// Full bloom: once, petals drift off the crown.
    pub(super) fn petal_burst(&mut self) {
        if self.bloom_at < 0.0 || self.time < self.bloom_at {
            return;
        }
        self.bloom_at = -100.0;
        if self.motion() <= 0.01 {
            return;
        }
        let (ox, oy, z) = self.tree_xf();
        let mut rng = anim::Rng::new((self.time * 1000.0) as u64 ^ 0xb100);
        // from the outer edge of every branch, out into the air and slowly down
        let edges: Vec<((f32, f32), f32)> = self.tree.lobes.iter().map(|l| (if l.side < 0.0 { l.edge_l } else { l.edge_r }, l.side)).collect();
        for ((ex, ey), side) in edges.iter().cycle().take(240) {
            let wx = ex + rng.range(-10.0, 4.0) * side;
            let wy = ey + rng.range(-16.0, 16.0);
            let s = rng.range(18.0, 60.0);
            self.fx.push(super::Fx {
                x: ox + wx * z,
                y: oy + wy * z,
                vx: side * s,
                vy: rng.range(-28.0, 4.0),
                life: 0.0,
                max: rng.range(2.4, 4.2),
                size: rng.range(0.7, 1.25),
                bright: 0.9,
                kind: super::FxKind::Petal(rng.range(0.5, 6.8)),
            });
        }
    }

    /// In the home view: a quiet way to plant a new community.
    pub(super) fn plant_button(&mut self) {
        if !matches!(self.view, View::Home) || !matches!(self.overlay, Overlay::None) {
            return;
        }
        let n = self.store.communities.len();
        let label = if n >= MAX_COMMUNITIES { "the grove is full".to_string() } else { "plant a community".to_string() };
        // top left, clear of the meadow and the labels
        if self.text_button("grove-plant", &label, 44.0, 34.0) {
            self.plant();
        }
    }

    pub(super) fn sheet_ui(&mut self, mut s: Sheet, host: &mut dyn Host) -> Option<Sheet> {
        let pal = self.ui.pal;
        let ts = self.ts();
        let (w, h) = self.logical();
        let age = self.time - s.born;
        let (k, done) = self.presence(s.born, s.closing);
        if done {
            return None;
        }
        let open = s.closing.is_none();
        // a modal: the room softens behind frosted glass, the card settles from 96%
        let full = Rect::new(0.0, 0.0, w, h);
        self.ui.backdrop();
        self.ui.glass(full, 0.0, pal.bg, 0.6, 0.0, k.clamp(0.0, 1.0) * 0.9);
        let outside = if open { self.ui.interact(ui::id("sheet-out"), full, CursorIcon::Arrow) } else { ui::Resp::default() };
        let (cw, ch) = (380.0, 196.0 * ts.max(1.0));
        let sc = 0.96 + 0.04 * k;
        let r = Rect::new(w * 0.5 - cw * 0.5 * sc, h * 0.42 - ch * 0.5 * sc, cw * sc, ch * sc);
        let a = (k * 1.4).clamp(0.0, 1.0);
        self.ui.glass(r, 18.0 * sc, pal.bg, 0.5, 0.04, a);
        self.ui.block(r);
        let x = r.x + 26.0;
        let title_st = Style::new(Font::Light, 22.0 * ts, ui::with_alpha(pal.ink, a));
        let body_st = Style::new(Font::Regular, 13.5 * ts, ui::with_alpha(pal.soft, a));
        let (title, body): (String, String) = match s.kind {
            SheetKind::Plant => ("plant a community".into(), format!("{} of {} spaces in your grove", self.store.communities.len(), MAX_COMMUNITIES)),
            SheetKind::Full => ("your grove is full".into(), "leave a space to plant another".into()),
            SheetKind::Leave(c) => (format!("leave {}?", self.store.community(c).map(|c| c.name.clone()).unwrap_or_default()), "its conversations go from this computer too".into()),
        };
        self.ui.label(&title, x, r.y + 22.0 * ts, title_st, TextFx::Appear { t: age, stagger: 0.02, rise: 6.0 });
        self.ui.label(&body, x, r.y + 60.0 * ts, body_st, TextFx::Words { t: age - 0.08, stagger: 0.035 });
        let mut submit = false;
        if s.kind == SheetKind::Plant {
            // the name field (focused from the start)
            let fr = Rect::new(x, r.y + 92.0 * ts, r.w - 52.0, 34.0 * ts.max(1.0));
            self.ui.rect(fr, ui::with_alpha(pal.ink, 0.05 * a), 10.0);
            self.ui.rect_stroke(fr, ui::with_alpha(pal.soft, 0.6 * a), 10.0, 1.0);
            if open {
                let mut keys = std::mem::take(&mut self.ui.input.keys);
                let mut txt = std::mem::take(&mut self.ui.input.text);
                let res = s.edit.handle(&mut keys, &mut txt, host, self.time, false, None);
                self.ui.input.keys = keys;
                self.ui.input.text = txt;
                submit = res.submit;
                if res.escape {
                    s.closing = Some(self.time);
                }
            }
            let t = s.edit.text();
            let fst = Style::new(Font::Regular, 14.0 * ts, ui::with_alpha(pal.ink, a));
            if t.is_empty() {
                self.ui.label("a name for it", fr.x + 12.0, fr.cy() - 9.0 * ts, Style::new(Font::Italic, 14.0 * ts, ui::with_alpha(pal.faint, a)), TextFx::None);
            }
            let mut shown = t.clone();
            while self.ui.measure(&shown, fst) > fr.w - 30.0 && !shown.is_empty() {
                shown.remove(0);
            }
            self.ui.label(&shown, fr.x + 12.0, fr.cy() - 9.0 * ts, fst, TextFx::None);
            let cx = fr.x + 12.0 + self.ui.measure(&shown, fst) + 1.0;
            let since = self.time - s.edit.last_edit;
            let pulse = if since < 0.5 { 1.0 } else { 0.55 + 0.45 * ((since - 0.5) * std::f32::consts::TAU / 1.15).cos() };
            self.ui.line(cx, fr.cy() - 8.0, cx, fr.cy() + 8.0, 1.3, ui::with_alpha(pal.ink, pulse * a));
        } else if open && self.ui.input.take_key(Key::Escape) {
            s.closing = Some(self.time);
        }
        // the buttons, right aligned at the bottom
        let by = r.bottom() - 40.0 * ts;
        let (yes, no): (&str, Option<&str>) = match s.kind {
            SheetKind::Plant => ("plant", Some("not now")),
            SheetKind::Full => ("all right", None),
            SheetKind::Leave(_) => ("leave", Some("stay")),
        };
        let bst = Style::new(Font::Regular, 13.5 * ts, pal.ink);
        let yw = self.ui.measure(yes, bst) + 30.0;
        let yr = Rect::new(r.right() - 26.0 - yw, by, yw, 30.0 * ts.max(1.0));
        let yres = if open { self.ui.interact(ui::id("sheet-yes"), yr, CursorIcon::Hand) } else { ui::Resp::default() };
        let sc2 = yres.scale();
        let yr2 = Rect::new(yr.cx() - yr.w * 0.5 * sc2, yr.cy() - yr.h * 0.5 * sc2 + yres.lift(), yr.w * sc2, yr.h * sc2);
        self.ui.rect(yr2, ui::with_alpha(pal.ink, (0.88 + 0.12 * yres.hover_t) * a), yr2.h * 0.5);
        self.ui.label(yes, yr2.x + 15.0, yr2.cy() - 9.0 * ts, Style::new(Font::Medium, 13.5 * ts, ui::with_alpha(pal.bg, a)), TextFx::None);
        let mut cancel = false;
        if let Some(no) = no {
            let nw = self.ui.measure(no, bst) + 26.0;
            let nr = Rect::new(yr.x - 10.0 - nw, by, nw, yr.h);
            let nres = if open { self.ui.interact(ui::id("sheet-no"), nr, CursorIcon::Hand) } else { ui::Resp::default() };
            self.ui.rect_stroke(nr, ui::with_alpha(ui::mix(pal.faint, pal.soft, nres.hover_t), a), nr.h * 0.5, 1.0);
            self.ui.label(no, nr.x + 13.0, nr.cy() - 9.0 * ts, Style::new(Font::Regular, 13.5 * ts, ui::with_alpha(pal.text, a)), TextFx::None);
            cancel = nres.clicked;
        }
        self.ui.wants_frame = true;
        if !open {
            return Some(s);
        }
        if cancel || (outside.clicked && !r.contains(self.ui.mouse().0, self.ui.mouse().1)) {
            s.closing = Some(self.time);
            return Some(s);
        }
        if yres.clicked || submit {
            match s.kind {
                SheetKind::Plant => {
                    let name = s.edit.text();
                    if name.trim().is_empty() {
                        return Some(s);
                    }
                    match self.store.create_community(&name) {
                        Some(cid) => {
                            s.closing = Some(self.time);
                            self.toast_note(&format!("{} is planted", name.trim()));
                            let _ = cid;
                        }
                        None => {
                            s = Sheet::new(SheetKind::Full, self.time);
                        }
                    }
                }
                SheetKind::Full => s.closing = Some(self.time),
                SheetKind::Leave(c) => {
                    if self.current_community() == Some(c) {
                        self.go(View::Home);
                    }
                    if self.voice.channel.map_or(false, |v| self.store.channel(v).and_then(|ch| ch.community) == Some(c)) {
                        self.leave_voice();
                    }
                    // the branch loses hold and pours down as dust, and a fossil of
                    // the place drops into the grass
                    self.make_fossil(c);
                    self.pour_branch(super::Branch::Community(c));
                    self.store.leave_community(c);
                    s.closing = Some(self.time);
                }
            }
        }
        Some(s)
    }
}
