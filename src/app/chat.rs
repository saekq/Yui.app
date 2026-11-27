//! Conversations: message layout (no bubbles), markdown, reactions, replies, images,
//! hover controls, smooth spring scrolling with rubber-band edges, and the composer.

use super::{App, View};
use crate::anim::{self, Scroller};
use crate::font::Font;
use crate::markdown::{self, Block, Inline};
use crate::model::*;
use crate::platform::{CursorIcon, Host, Key};
use crate::text::{self, Layout, Span, SpanKind, Style};
use crate::ui::{self, Icon, Rect, TextFx};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ComposerMode {
    Normal,
    Reply(Id),
    Edit(Id),
    /// The next message embeds this one: (channel, message).
    Quote(Id, Id),
}

pub struct PreviewTex {
    pub key: u64,
    pub w_px: u32,
    pub h_px: u32,
    pub lw: f32,
    pub lh: f32,
}

#[derive(Default)]
pub struct ImageCache {
    pub previews: HashMap<String, PreviewTex>,
    pub failed: HashSet<String>,
    pub full: HashMap<String, (u64, u32, u32)>,
}

pub struct BlockL {
    pub kind: u8,
    pub num: u32,
    pub x: f32,
    pub y: f32,
    pub layout: Layout,
    pub links: Vec<String>,
    pub mentions: Vec<String>,
}

pub struct MsgLayout {
    pub key: u64,
    pub blocks: Vec<BlockL>,
    pub h: f32,
    pub last_line_w: f32,
}

#[derive(Default)]
pub struct ChatState {
    pub scroll: Scroller,
    pub cache: HashMap<Id, MsgLayout>,
    pub entered: f32,
    pub appear: HashMap<Id, f32>,
    pub reacted: HashMap<Id, f32>,
    pub unread_marker: Option<Id>,
    pub pending_jump: Option<Id>,
    pub highlight: Option<(Id, f32)>,
    pub new_below: usize,
    pub revealed: HashSet<(Id, u16)>,
    pub last_total: f32,
    pub last_ids: (Id, usize),
    pub bar_seen: f32,
    pub bar_drag: Option<(f32, f32)>,
    /// Reaction counts as last drawn: (message, kind) -> (count, changed at, previous).
    pub counts: HashMap<(Id, u8), (usize, f32, usize)>,
    /// When the unread divider first showed (it glides in).
    pub divider_at: Option<(Id, f32)>,
    /// Which mention the navigator jumped to last (counted from the newest).
    pub mention_cursor: usize,
}

/// The room a closed picture bud takes in a message.
const BUD_H: f32 = 46.0;

impl ChatState {
    pub fn arrived(&mut self, id: Id, time: f32) {
        self.appear.insert(id, time);
    }
}

const INDENT: f32 = 30.0;

struct Item {
    id: Id,
    idx: usize,
    header: bool,
    day: Option<String>,
    unread_line: bool,
    h: f32,
    reply: bool,
}

fn keyword(w: &str) -> bool {
    matches!(
        w,
        "fn" | "let"
            | "mut"
            | "if"
            | "else"
            | "match"
            | "for"
            | "while"
            | "loop"
            | "return"
            | "pub"
            | "struct"
            | "enum"
            | "impl"
            | "use"
            | "mod"
            | "trait"
            | "where"
            | "const"
            | "static"
            | "async"
            | "await"
            | "move"
            | "ref"
            | "self"
            | "Self"
            | "true"
            | "false"
            | "None"
            | "Some"
            | "Ok"
            | "Err"
            | "function"
            | "var"
            | "def"
            | "class"
            | "import"
            | "from"
            | "in"
            | "of"
            | "new"
            | "this"
            | "null"
            | "undefined"
            | "int"
            | "void"
            | "char"
            | "float"
            | "unsafe"
            | "dyn"
            | "type"
            | "as"
            | "break"
            | "continue"
    )
}

/// When a dissolving message starts closing its gap, and for how long (seconds).
const DISSOLVE_COLLAPSE: (f32, f32) = (0.32, 0.26);

/// Room kept at each end of the scroll rail for the jump buttons.
const RAIL_INSET: f32 = 34.0;

/// Monochrome syntax highlighting: brightness carries meaning.
fn code_spans(code: &str, size: f32, pal: &ui::Palette) -> Vec<Span> {
    let base = Style::new(Font::Regular, size, ui::with_alpha(pal.text, 0.92)).mono();
    let kw = Style::new(Font::Medium, size, pal.ink).mono();
    let st = Style::new(Font::Regular, size, pal.soft).mono();
    let cm = Style::new(Font::Italic, size, pal.dim).mono();
    let mut out = Vec::new();
    for (li, line) in code.split('\n').enumerate() {
        if li > 0 {
            out.push(Span::new("\n", base));
        }
        let c: Vec<char> = line.chars().collect();
        let mut i = 0;
        while i < c.len() {
            let ch = c[i];
            if (ch == '/' && i + 1 < c.len() && c[i + 1] == '/') || (ch == '#' && (i == 0 || c[i - 1] == ' ')) {
                out.push(Span::new(c[i..].iter().collect::<String>(), cm));
                break;
            }
            if ch == '"' || ch == '\'' {
                let mut j = i + 1;
                while j < c.len() && c[j] != ch {
                    if c[j] == '\\' {
                        j += 1;
                    }
                    j += 1;
                }
                let end = (j + 1).min(c.len());
                out.push(Span::new(c[i..end].iter().collect::<String>(), st));
                i = end;
                continue;
            }
            if ch.is_alphanumeric() || ch == '_' {
                let mut j = i;
                while j < c.len() && (c[j].is_alphanumeric() || c[j] == '_') {
                    j += 1;
                }
                let w: String = c[i..j].iter().collect();
                let style = if keyword(&w) { kw } else { base };
                out.push(Span::new(w, style));
                i = j;
                continue;
            }
            let mut j = i;
            while j < c.len() && !(c[j].is_alphanumeric() || c[j] == '_' || c[j] == '"' || c[j] == '\'' || (c[j] == '/' && j + 1 < c.len() && c[j + 1] == '/')) {
                j += 1;
            }
            if j == i {
                j = i + 1;
            }
            out.push(Span::new(c[i..j].iter().collect::<String>(), base));
            i = j;
        }
    }
    out
}

fn inline_spans(v: &[Inline], size: f32, color: ui::Color, pal: &ui::Palette, me: &str, links: &mut Vec<String>, mentions: &mut Vec<String>) -> Vec<Span> {
    v.iter()
        .map(|s| {
            let font = if s.bold {
                Font::Bold
            } else if s.italic {
                Font::Italic
            } else {
                Font::Regular
            };
            let mut st = Style::new(font, size, color);
            let mut kind = SpanKind::Plain;
            if s.code {
                st = Style::new(Font::Regular, size * 0.93, pal.soft).mono();
                kind = SpanKind::Code;
            }
            if let Some(l) = &s.link {
                links.push(l.clone());
                kind = SpanKind::Link((links.len() - 1) as u16);
                st.color = pal.ink;
            }
            if let Some(m) = &s.mention {
                mentions.push(m.clone());
                st.font = Font::Medium;
                st.color = pal.ink;
                kind = SpanKind::Mention((mentions.len() - 1) as u64);
                if m == me {
                    st.font = Font::Bold;
                }
            }
            if let Some(id) = s.spoiler {
                kind = SpanKind::Spoiler(id);
            }
            if s.strike {
                kind = SpanKind::Strike;
                st.color = ui::with_alpha(st.color, 0.6);
            }
            Span { text: s.text.clone(), style: st, kind }
        })
        .collect()
}

impl App {
    fn layout_message(&mut self, m: &Message, width: f32, own: bool) -> MsgLayout {
        let ts = self.ts();
        let pal = self.ui.pal;
        let size = 14.5 * ts;
        let lh = 22.0 * ts;
        let color = if own { ui::mix(pal.text, pal.ink, 0.55) } else { pal.text };
        let me = self.store.me().username.to_lowercase();
        let mut blocks = Vec::new();
        let mut y = 0.0;
        let mut last_w = 0.0;
        let text = self.with_sprites(self.expr.layout_place, &m.text);
        for (bi, b) in markdown::parse(&text).into_iter().enumerate() {
            if bi > 0 {
                y += 6.0 * ts;
            }
            let mut links = Vec::new();
            let mut mentions = Vec::new();
            let (kind, num, x, layout) = match b {
                Block::Para(v) => {
                    let spans = inline_spans(&v, size, color, &pal, &me, &mut links, &mut mentions);
                    (0u8, 0u32, 0.0f32, text::layout(&mut self.ui.fonts, &spans, width, lh))
                }
                Block::Quote(v) => {
                    let spans = inline_spans(&v, size, pal.soft, &pal, &me, &mut links, &mut mentions);
                    (1, 0, 14.0, text::layout(&mut self.ui.fonts, &spans, width - 14.0, lh))
                }
                Block::Bullet(v) => {
                    let spans = inline_spans(&v, size, color, &pal, &me, &mut links, &mut mentions);
                    (2, 0, 16.0, text::layout(&mut self.ui.fonts, &spans, width - 16.0, lh))
                }
                Block::Numbered(n, v) => {
                    let spans = inline_spans(&v, size, color, &pal, &me, &mut links, &mut mentions);
                    (3, n, 20.0, text::layout(&mut self.ui.fonts, &spans, width - 20.0, lh))
                }
                Block::Code { text: code, .. } => {
                    let spans = code_spans(&code, 13.0 * ts, &pal);
                    y += 4.0 * ts;
                    let l = text::layout(&mut self.ui.fonts, &spans, width - 16.0, 19.0 * ts);
                    (4, 0, 14.0, l)
                }
            };
            let h = layout.h;
            last_w = x + layout.lines.last().map(|l| l.width).unwrap_or(0.0);
            blocks.push(BlockL { kind, num, x, y, layout, links, mentions });
            y += h;
            if kind == 4 {
                y += 4.0 * ts;
            }
        }
        MsgLayout { key: 0, blocks, h: y, last_line_w: last_w }
    }

    fn preview_size(&self, a: &Attachment) -> (f32, f32) {
        let (maxw, maxh) = (340.0, 230.0);
        let (w, h) = (a.w.max(1) as f32, a.h.max(1) as f32);
        let k = (maxw / w).min(maxh / h).min(1.0);
        ((w * k).round(), (h * k).round())
    }

    /// Load + stipple an image preview (at most one per frame).
    fn ensure_preview(&mut self, a: &Attachment, host: &mut dyn Host, budget: &mut usize) -> Option<(u64, f32, f32, u32, u32)> {
        let (lw, lh) = self.preview_size(a);
        let key = format!("{}@{}", a.path, (lw * self.scale) as u32);
        if let Some(p) = self.images.previews.get(&key) {
            return Some((p.key, p.lw, p.lh, p.w_px, p.h_px));
        }
        if self.images.failed.contains(&key) || *budget == 0 {
            return None;
        }
        *budget -= 1;
        let Some(img) = host.load_image(std::path::Path::new(&a.path)) else {
            self.images.failed.insert(key);
            return None;
        };
        let wpx = (lw * self.scale).round().max(1.0) as u32;
        let hpx = (lh * self.scale).round().max(1.0) as u32;
        // in its own colours (prismatic infusion): the world stays grey, what people
        // share keeps its colour
        let small = crate::image::resize(&img, wpx, hpx);
        let tk = anim::hash_str(&key);
        self.r.upload_image(tk, &small, false);
        self.images.previews.insert(key, PreviewTex { key: tk, w_px: wpx, h_px: hpx, lw, lh });
        // Remember the true size for the viewer.
        Some((tk, lw, lh, wpx, hpx))
    }

    pub(super) fn quote_height(&self, m: &Message) -> f32 {
        if m.quote.is_some() {
            50.0 * self.ts()
        } else {
            0.0
        }
    }

    fn thread_row_height(&self, ch: Id, m: &Message) -> f32 {
        if self.store.thread_len(ch, m.id) > 0 {
            28.0 * self.ts()
        } else {
            0.0
        }
    }

    /// A quoted message inside another one: a bar, who said it, and one line of what
    /// they said. Click to go to the original.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn draw_quote(&mut self, owner: Id, qc: Id, qm: Id, x: f32, y: f32, w: f32, alpha: f32, actions: &mut Vec<MsgAction>) {
        let pal = self.ui.pal;
        let ts = self.ts();
        let h = 42.0 * ts;
        let orig = self.store.message(qc, qm).filter(|_| !self.store.hidden.contains(&(qc, qm))).cloned();
        let qid = ui::id2(ui::id2(ui::id("quote"), owner), qm);
        let r = Rect::new(x, y, w.min(520.0), h);
        let res = self.ui.interact(qid, r, if orig.is_some() { CursorIcon::Hand } else { CursorIcon::Arrow });
        self.ui.rect(r, ui::with_alpha(pal.ink, (0.035 + 0.03 * res.hover_t) * alpha), 6.0);
        self.ui.rect(Rect::new(x, y + 3.0, 2.0, h - 6.0), ui::with_alpha(ui::mix(pal.soft, pal.ink, res.hover_t), alpha), 1.0);
        self.ui.icon(Icon::Quote, x + 15.0, y + 11.0 * ts, 10.0, ui::with_alpha(pal.dim, alpha));
        match orig {
            Some(o) => {
                let name = self.store.user(o.author).name.clone();
                let mut place = String::new();
                if Some(qc) != self.current_channel() {
                    place = format!("   in {}", self.store.channel_title(qc));
                }
                let ns = Style::new(Font::Medium, 11.5 * ts, ui::with_alpha(pal.text, alpha));
                self.ui.label(&format!("{name}{place}"), x + 26.0, y + 4.0 * ts, ns, TextFx::None);
                let mut sn = crate::markdown::plain(&o.text);
                if sn.is_empty() && !o.attachments.is_empty() {
                    sn = o.attachments[0].name.clone();
                }
                let ss = Style::new(Font::Regular, 12.5 * ts, ui::with_alpha(ui::mix(pal.soft, pal.text, res.hover_t), alpha));
                let maxw = r.w - 40.0;
                let mut cut = false;
                while self.ui.measure(&sn, ss) > maxw && sn.chars().count() > 3 {
                    sn.pop();
                    cut = true;
                }
                if cut {
                    sn.push_str("...");
                }
                self.ui.label(&sn, x + 12.0, y + 21.0 * ts, ss, TextFx::None);
                if res.clicked {
                    actions.push(MsgAction::JumpTo(qc, qm));
                }
            }
            None => {
                let ss = Style::new(Font::Italic, 12.0 * ts, ui::with_alpha(pal.dim, alpha));
                self.ui.label("the original message is gone", x + 26.0, y + 12.0 * ts, ss, TextFx::None);
            }
        }
    }

    fn attachments_height(&self, m: &Message) -> f32 {
        let ts = self.ts();
        self.extra_height(m)
            + m.attachments
                .iter()
                .enumerate()
                .map(|(idx, a)| {
                    if a.image {
                        let full = self.preview_size(a).1 + 30.0 * ts;
                        let (k, _) = self.unfurl(m, idx);
                        BUD_H + (full - BUD_H) * k
                    } else {
                        30.0 * ts
                    }
                })
                .sum::<f32>()
    }

    /// How far a picture has unfurled: (its room, the reveal), each 0 for a closed bud
    /// and 1 open. A picture someone sends you arrives as a bud and stays one (across
    /// sessions too) until it has been opened once: by resting the pointer on it, or
    /// at once in a Lucid conversation. After that it is simply open.
    pub(super) fn unfurl(&self, m: &Message, idx: usize) -> (f32, f32) {
        match self.blooms.get(&(m.id, idx)) {
            Some(&at) => {
                if self.motion() <= 0.0 || self.store.settings.reduced_motion {
                    return (1.0, 1.0);
                }
                let tt = self.time - at;
                // the room opens first, then the colour spreads, slowly
                (anim::spring_step(tt, 8.0, 0.84).min(1.0), anim::smoothstep(0.12, 1.6, tt))
            }
            None if m.attachments.get(idx).map_or(false, |a| !a.opened) => (0.0, 0.0),
            None => (1.0, 1.0),
        }
    }

    /// Lucid in a conversation: its pictures bloom open at once.
    pub(super) fn toggle_channel_lucid(&mut self, ch: Id) {
        let l = &mut self.store.settings.lucid_channels;
        if let Some(i) = l.iter().position(|c| *c == ch) {
            l.remove(i);
        } else {
            l.push(ch);
        }
        self.store.touch();
    }

    /// The lucid key: for a shared screen on view its moss, otherwise the pictures of
    /// the conversation you are in.
    pub(super) fn toggle_lucid(&mut self) {
        if self.share.is_some() {
            self.toggle_share_lucid();
        } else if let Some(ch) = self.current_channel() {
            self.toggle_channel_lucid(ch);
        }
    }

    /// A picture has been opened: remember it, so it is never a bud again.
    fn mark_opened(&mut self, ch: Id, mid: Id, idx: usize) {
        let time = self.time;
        self.blooms.insert((mid, idx), time);
        if let Some(c) = self.store.channel_mut(ch) {
            if let Some(a) = c.messages.iter_mut().find(|x| x.id == mid).and_then(|m| m.attachments.get_mut(idx)) {
                a.opened = true;
            }
        }
        self.store.touch();
    }

    /// A thread's bud on its message: a small closed teardrop of dots leaning out, and
    /// once its thread is open a tiny bloom with five short petals and a bright heart.
    fn thread_bud(&mut self, cx: f32, cy: f32, open: f32, lift: f32, alpha: f32, seed: u64) {
        let pal = self.ui.pal;
        let o = open.clamp(0.0, 1.0);
        let col = ui::mix(pal.particle, pal.ink, 0.35 + 0.65 * lift.max(o));
        for p in 0..5 {
            // closed: leaning right, folded together; open: fanned round the heart
            let closed = -0.35 + (p as f32 - 2.0) * 0.16;
            let fan = -std::f32::consts::FRAC_PI_2 + p as f32 * std::f32::consts::TAU / 5.0;
            let th = closed + (fan - closed) * o;
            let (len, wid) = (6.5 + 1.5 * o + lift * 0.8, 1.8 + 1.2 * o);
            let (dx, dy) = (th.cos(), th.sin());
            for k in 0..7u64 {
                let h1 = anim::hash01(seed ^ (p as u64 * 31 + k * 7));
                let h2 = anim::hash01(seed ^ (p as u64 * 57 + k * 11 + 3));
                let u = 0.15 + 0.85 * h1.sqrt();
                let v = (h2 * 2.0 - 1.0) * (u * std::f32::consts::PI).sin() * (1.0 - 0.4 * u);
                self.ui.circle(cx + dx * len * u - dy * wid * v, cy + dy * len * u + dx * wid * v, 0.55, ui::with_alpha(col, alpha * (0.6 + 0.4 * (1.0 - u))));
            }
        }
        if o > 0.5 || lift > 0.3 {
            self.ui.circle(cx, cy, 1.4, ui::with_alpha(pal.ink, alpha * o.max(lift)));
        }
    }

    /// A closed bud of dots (a picture not yet opened), or its petals peeling back and
    /// scattering as it unfurls (`open` 0..1). `lift` swells it under the pointer.
    fn picture_bud(&mut self, cx: f32, cy: f32, open: f32, lift: f32, alpha: f32, seed: u64) {
        let pal = self.ui.pal;
        let t = self.time;
        let still = self.motion() <= 0.0 || self.store.settings.reduced_motion;
        let sway = if still { 0.0 } else { (t * 1.3 + seed as f32 * 0.37).sin() * 0.05 };
        let n = 6;
        let o = anim::ease_out_cubic(open.clamp(0.0, 1.0));
        let loosen = 0.1 * lift;
        // the stem and two sepals, folded under the bud (they fade as it opens)
        let base = 1.0 - anim::smoothstep(0.2, 0.7, open);
        if base > 0.01 {
            for i in 0..8 {
                let u = i as f32 / 7.0;
                self.ui.circle(cx + sway * 30.0 * u * u, cy + 6.0 + 11.0 * u, 0.55, ui::with_alpha(pal.particle, alpha * base * 0.7));
            }
            for s in [-1.0f32, 1.0] {
                for i in 0..5 {
                    let u = i as f32 / 4.0;
                    self.ui.circle(cx + s * (2.0 + 5.0 * u), cy + 5.0 - 3.0 * u * u, 0.5, ui::with_alpha(pal.particle, alpha * base * 0.8));
                }
            }
        }
        for p in 0..n {
            let fi = p as f32 - (n - 1) as f32 * 0.5;
            // closed: all pointing up, overlapping into a bud; open: fanned all round
            let closed = -std::f32::consts::FRAC_PI_2 + fi * (0.16 + loosen) + sway;
            let fan = -std::f32::consts::FRAC_PI_2 + p as f32 * std::f32::consts::TAU / n as f32 + 0.3;
            let th = closed + (fan - closed) * o;
            let (len, wid) = (12.0 + 26.0 * o, 3.4 + 5.0 * o + lift * 0.6);
            let (dx, dy) = (th.cos(), th.sin());
            let scatter = anim::smoothstep(0.45, 1.0, open);
            for k in 0..16u64 {
                let h1 = anim::hash01(seed ^ (p as u64 * 131 + k * 7));
                let h2 = anim::hash01(seed ^ (p as u64 * 977 + k * 13 + 5));
                // inside a teardrop: wide near the base, coming to a point
                let u = h1.sqrt() * 0.95 + 0.05;
                let v = (h2 * 2.0 - 1.0) * (u * std::f32::consts::PI).sin().powf(0.7) * (1.0 - 0.4 * u);
                let (mut x, mut y) = (cx + dx * len * u - dy * wid * v, cy + dy * len * u + dx * wid * v);
                // past halfway the petals come apart into drifting dust
                let fly = scatter * (10.0 + 30.0 * h1);
                x += dx * fly + (h2 - 0.5) * 8.0 * scatter;
                y += dy * fly + 14.0 * scatter * scatter;
                let br = 0.55 + 0.45 * (1.0 - u) + 0.3 * lift;
                let a = alpha * br.min(1.0) * (1.0 - scatter);
                if a > 0.01 {
                    self.ui.circle(x, y, 0.62, ui::with_alpha(ui::mix(pal.particle, pal.ink, 0.3 + 0.5 * lift), a));
                }
            }
        }
        // the bright heart of the bud
        if open < 0.6 {
            self.ui.glow(cx, cy + 2.0, 7.0 + 3.0 * lift, ui::with_alpha(pal.ink, alpha * (0.08 + 0.1 * lift) * (1.0 - open)));
        }
    }

    pub fn chat_view(&mut self, ch: Id, host: &mut dyn Host) {
        self.tend.msg_rects.clear();
        let pal = self.ui.pal;
        let ts = self.ts();
        let (lw, lh) = self.logical();
        let (x, w) = self.column();
        let age = self.time - self.view_changed_at;
        let Some(channel) = self.store.channel(ch).cloned() else { return };
        let me = self.store.me;
        // the place's own emoji, ready to draw in what is said here
        self.expr.layout_place = channel.community;
        self.place_sprites(channel.community, host);

        // ---- header
        let title = self.store.channel_title(ch);
        let head_y = 50.0;
        let title_style = Style::new(Font::Light, 28.0 * ts, pal.ink);
        self.ui.label(&title, x, head_y, title_style, TextFx::Appear { t: age - 0.08, stagger: 0.02, rise: 8.0 });
        let tw = self.ui.measure(&title, title_style);
        let topic = if channel.kind.is_dm() {
            let others: Vec<String> = channel.members.iter().filter(|&&m| m != me).map(|&m| self.store.user(m).presence.label().to_string()).collect();
            if others.len() == 1 {
                others[0].clone()
            } else {
                format!("{} people", channel.members.len())
            }
        } else {
            channel.topic.clone()
        };
        if !topic.is_empty() {
            self.ui.label(&topic, x + tw + 14.0, head_y + 13.0 * ts, Style::new(Font::Regular, 12.5 * ts, pal.dim), TextFx::Words { t: age - 0.22, stagger: 0.045 });
        }
        // Disappearing messages, for conversations with people (top right of the column).
        let mut head_right = x + w;
        if channel.kind.is_dm() {
            let secs = channel.disappear;
            let label = if secs == 0 { String::new() } else { disappear_label(secs).to_string() };
            let ls = Style::new(Font::Regular, 12.0 * ts, ui::with_alpha(pal.ink, 0.9));
            let lw = if label.is_empty() { 0.0 } else { self.ui.measure(&label, ls) + 8.0 };
            let bx = x + w - 14.0;
            let by = head_y + 16.0 * ts;
            let tid = ui::id2(ui::id("timer-btn"), ch);
            let tres = self.ui.interact(tid, Rect::new(bx - 14.0 - lw, by - 13.0, 28.0 + lw, 26.0), CursorIcon::Hand);
            let col = if secs > 0 { pal.ink } else { ui::mix(pal.dim, pal.ink, tres.hover_t) };
            self.ui.icon(Icon::Timer, bx, by, 13.0 * tres.scale(), col);
            if !label.is_empty() {
                // the label reveals again whenever the timer changes
                let la = self.ui.age(ui::id2(tid, secs as u64)).min(age - 0.3);
                self.ui.label(&label, bx - 12.0 - lw + 4.0, by - 8.0 * ts, ls, TextFx::Words { t: la, stagger: 0.04 });
                if la < 0.8 {
                    self.ui.wants_frame = true;
                }
            }
            head_right = bx - 20.0 - lw;
            if tres.clicked {
                self.overlay = super::Overlay::timer(ch, (bx - 230.0, by + 16.0), self.time);
            }
        }

        // Lucid: pictures here bloom open at once (a quiet pill at the top right)
        {
            let on = self.store.settings.lucid_channels.contains(&ch);
            let ls = Style::new(Font::Regular, 12.0 * ts, pal.dim);
            let lw = self.ui.measure("lucid", ls);
            let by = head_y + 16.0 * ts;
            let r = Rect::new(head_right - lw - 30.0, by - 12.0, lw + 24.0, 24.0);
            let lres = self.ui.interact(ui::id2(ui::id("lucid-pill"), ch), r, CursorIcon::Hand);
            let k = if on { 1.0 } else { 0.5 * lres.hover_t };
            self.ui.rect(r, ui::with_alpha(pal.ink, 0.08 * k), r.h * 0.5);
            self.ui.circle(r.x + 10.0, by, 2.2, ui::with_alpha(pal.ink, 0.25 + 0.75 * k));
            self.ui.label("lucid", r.x + 17.0, by - 8.0 * ts, Style::new(Font::Regular, 12.0 * ts, ui::mix(pal.dim, pal.ink, k)), TextFx::None);
            if lres.clicked {
                self.toggle_channel_lucid(ch);
            }
            head_right = r.x - 8.0;
        }

        // ---- composer geometry first (it pushes the conversation up as it grows)
        let line_y = lh - 112.0;
        let comp_h = self.composer_height(w);
        let view_top = 104.0 * ts.max(1.0);
        let view_bottom = line_y - comp_h - 18.0;
        let view_h = (view_bottom - view_top).max(80.0);

        // ---- items (thread replies live in their thread; "delete for me" hides)
        let msgs: Vec<Message> = channel.messages.iter().filter(|m| self.store.in_timeline(ch, m)).cloned().collect();
        let body_w = w - INDENT - 8.0;
        let marker = self.chats.get(&ch).and_then(|s| s.unread_marker);
        let first_unread = marker.and_then(|mk| msgs.iter().position(|m| m.id > mk && m.author != me));
        let mut items: Vec<Item> = Vec::with_capacity(msgs.len());
        let mut total = 0.0f32;
        for (i, m) in msgs.iter().enumerate() {
            let prev = if i > 0 { Some(&msgs[i - 1]) } else { None };
            let day = crate::timefmt::local_day(m.ts);
            let new_day = prev.map(|p| crate::timefmt::local_day(p.ts) != day).unwrap_or(true);
            let unread_line = first_unread == Some(i);
            let header = new_day || unread_line || m.reply_to.is_some() || prev.map(|p| p.author != m.author || m.ts - p.ts > 420 || p.tag("as") != m.tag("as")).unwrap_or(true);
            // layout (cached)
            let key = anim::hash_str(&m.text) ^ (body_w as u64) << 32 ^ ((ts * 100.0) as u64) << 52 ^ ((self.store.settings.contrast + 1.0) * 10.0) as u64;
            let need = self.chats.get(&ch).and_then(|s| s.cache.get(&m.id)).map(|c| c.key != key).unwrap_or(true);
            if need {
                let mut l = self.layout_message(m, body_w, m.author == me);
                l.key = key;
                self.chats.entry(ch).or_default().cache.insert(m.id, l);
            }
            let body_h = self.chats.get(&ch).and_then(|s| s.cache.get(&m.id)).map(|c| c.h).unwrap_or(0.0);
            let mut h = body_h;
            if header {
                h += 24.0 * ts + 14.0;
                if m.reply_to.is_some() {
                    h += 20.0 * ts;
                }
            } else {
                h += 4.0;
            }
            if new_day {
                h += 40.0 * ts;
            }
            if unread_line {
                h += 26.0 * ts;
            }
            h += self.attachments_height(m);
            if !m.reactions.is_empty() {
                h += 28.0 * ts;
            }
            h += self.quote_height(m) + self.thread_row_height(ch, m);
            // a dissolving message closes its gap once the dust has mostly gone (a
            // pruned one once its dust has gone into the cut)
            if let Some(t) = self.dissolve_t(ch, m.id) {
                let t = if self.pruning(ch, m.id) { t - 0.48 } else { t };
                let keep = if new_day { 40.0 * ts } else { 0.0 };
                let c = 1.0 - anim::ease_in_out(((t - DISSOLVE_COLLAPSE.0) / DISSOLVE_COLLAPSE.1).clamp(0.0, 1.0));
                h = keep + (h - keep) * c;
            }
            total += h;
            items.push(Item { id: m.id, idx: i, header, day: if new_day { Some(crate::timefmt::day_label(m.ts)) } else { None }, unread_line, h, reply: m.reply_to.is_some() });
        }
        total += 12.0;

        // ---- scrolling
        let time = self.time;
        let motion = self.motion();
        let wheel = self.ui.input.wheel.1;
        let over_msgs = self.ui.hovering(Rect::new(x - 40.0, view_top, w + 80.0, view_h)) && matches!(self.overlay, super::Overlay::None);
        let last_id = msgs.last().map(|m| m.id).unwrap_or(0);
        let st = self.chats.entry(ch).or_default();
        // New content at the bottom: keep the reader's place unless they're at the bottom.
        if st.last_ids.1 != 0 && (last_id, msgs.len()) != st.last_ids {
            let added = total - st.last_total;
            let appended = last_id != st.last_ids.0;
            if appended && st.scroll.target() > 6.0 && added > 0.0 {
                st.scroll.shift(added);
                st.new_below += msgs.len().saturating_sub(st.last_ids.1);
            }
        }
        st.last_ids = (last_id, msgs.len());
        st.last_total = total;
        st.scroll.set_max(total - view_h);
        if over_msgs && wheel != 0.0 {
            st.scroll.scroll_by(wheel * 104.0);
            st.bar_seen = time;
        }
        // middle-drag scrolling with momentum
        if over_msgs && self.ui.input.pressed[2] {
            st.scroll.begin_drag(self.ui.input.mouse.1);
        }
        if st.scroll.dragging {
            if self.ui.input.down[2] {
                st.scroll.drag(self.ui.input.mouse.1, self.ui.dt);
                st.bar_seen = time;
            } else {
                st.scroll.end_drag();
            }
        }
        // keyboard
        let inp = &mut self.ui.input;
        if inp.take_key(Key::PageUp) {
            st.scroll.scroll_by(view_h * 0.85);
            st.bar_seen = time;
        }
        if inp.take_key(Key::PageDown) {
            st.scroll.scroll_by(-view_h * 0.85);
            st.bar_seen = time;
        }
        if inp.take_key_mods(Key::Home, true, false) {
            let m = st.scroll.max;
            st.scroll.scroll_to(m);
        }
        if inp.take_key_mods(Key::End, true, false) {
            st.scroll.scroll_to(0.0);
            st.new_below = 0;
        }
        // jump to a specific message
        if let Some(target) = st.pending_jump.take() {
            let mut acc = 0.0;
            let mut found = None;
            for it in items.iter().rev() {
                acc += it.h;
                if it.id == target {
                    found = Some(acc);
                    break;
                }
            }
            if let Some(from_bottom) = found {
                let p = (from_bottom - view_h * 0.5).clamp(0.0, (total - view_h).max(0.0));
                if motion > 0.01 && (st.scroll.pos - p).abs() < view_h * 3.0 {
                    st.scroll.scroll_to(p);
                } else {
                    st.scroll.jump(p);
                }
                st.highlight = Some((target, time));
            }
        }
        st.scroll.update(self.ui.dt);
        if motion <= 0.01 {
            let t = st.scroll.target().clamp(0.0, st.scroll.max);
            st.scroll.jump(t);
        }
        if st.scroll.is_moving() {
            self.ui.wants_frame = true;
        }
        let scroll = (st.scroll.pos * self.scale).round() / self.scale;
        let at_bottom = st.scroll.pos < 3.0 && st.scroll.target() < 3.0;
        if at_bottom {
            st.new_below = 0;
        }
        let new_below = st.new_below;
        let bar_seen = st.bar_seen;
        let scroll_max = st.scroll.max;
        if at_bottom && self.focused && self.store.unread(ch) > 0 && age > 0.4 {
            self.store.mark_read(ch);
        }

        // ---- draw messages (bottom-up, only what's visible)
        // Switching conversations: the new one lifts in 6 px and fades up (no blur, ever,
        // on text that is meant to be read).
        let enter = if motion > 0.0 { anim::ease_out_cubic(age / 0.24) } else { 1.0 };
        if enter < 1.0 {
            self.ui.wants_frame = true;
        }
        let enter_dy = (1.0 - enter) * 6.0;
        let clip = Rect::new(x - 60.0, view_top - 6.0, w + 120.0, view_h + 12.0);
        self.ui.push_clip(clip);
        let mut y_bottom = view_bottom + scroll + enter_dy;
        let mut hovered_msg = None;
        let mut budget = 1usize;
        let mut actions: Vec<MsgAction> = Vec::new();
        for it in items.iter().rev() {
            let top = y_bottom - it.h;
            y_bottom = top;
            if top > view_bottom + 40.0 {
                continue;
            }
            if top + it.h < view_top - 40.0 {
                break;
            }
            let m = &msgs[it.idx];
            // Messages crossing either edge stay visible; soft gradients take the edges,
            // so a tall message never vanishes while half of it is still in view.
            let alpha = enter;
            let a = self.draw_message(ch, m, it, x, top, w, alpha, &mut hovered_msg, &mut budget, host, &mut actions);
            let _ = a;
            // where it is, for the fox and the shears
            self.tend.msg_rects.push((ch, m.id, Rect::new(x, top, w, it.h)));
        }
        // soft edges: under the header and where the conversation meets the composer
        self.ui.vgrad(Rect::new(x - 60.0, view_top - 7.0, w + 120.0, 34.0), 1.0, 0.0, pal.bg);
        self.ui.vgrad(Rect::new(x - 60.0, view_bottom - 20.0, w + 120.0, 27.0), 0.0, 1.0, pal.bg);
        self.ui.pop_clip();

        // ---- scrollbar (a hairline that shows while moving or hovered)
        if scroll_max > 1.0 {
            // the rail runs between the two jump buttons
            let bx = x + w + 30.0;
            let rail_top = view_top + RAIL_INSET;
            let rail_h = (view_h - RAIL_INSET * 2.0).max(40.0);
            let track = Rect::new(bx - 6.0, rail_top, 12.0, rail_h);
            let hover_bar = self.ui.hovering(track);
            let since = time - bar_seen;
            let vis = (1.0 - ((since - 0.9) / 0.5).clamp(0.0, 1.0)).max(if hover_bar { 1.0 } else { 0.0 });
            if vis > 0.01 {
                let frac = rail_h / (total.max(view_h));
                let th = (rail_h * frac).max(24.0);
                let pos = self.chats.get(&ch).map(|s| s.scroll.pos).unwrap_or(0.0).clamp(0.0, scroll_max);
                let ty = rail_top + (rail_h - th) * (1.0 - pos / scroll_max);
                self.ui.line(bx, rail_top, bx, rail_top + rail_h, 0.6, ui::with_alpha(pal.faint, 0.5 * vis));
                let resp = self.ui.interact(ui::id2(ui::id("chat-bar"), ch), Rect::new(bx - 7.0, ty, 14.0, th), CursorIcon::Arrow);
                self.ui.line(bx, ty, bx, ty + th, 1.8 + resp.hover_t, ui::with_alpha(pal.soft, vis));
                if resp.hovered || resp.down {
                    self.ui.wants_frame = true;
                }
                if resp.pressed {
                    if let Some(s) = self.chats.get_mut(&ch) {
                        s.bar_drag = Some((self.ui.input.mouse.1, pos));
                    }
                }
            }
            let mouse_y = self.ui.input.mouse.1;
            let down = self.ui.input.down[0];
            if let Some(s) = self.chats.get_mut(&ch) {
                if let Some((y0, p0)) = s.bar_drag {
                    if down {
                        let rail_h = (view_h - RAIL_INSET * 2.0).max(40.0);
                        let frac = rail_h / total.max(view_h);
                        let th = (rail_h * frac).max(24.0);
                        let per_px = scroll_max / (rail_h - th).max(1.0);
                        let p = (p0 - (mouse_y - y0) * per_px).clamp(0.0, scroll_max);
                        s.scroll.scroll_to(p);
                        s.bar_seen = time;
                    } else {
                        s.bar_drag = None;
                    }
                }
            }
        }

        // ---- jump to the top or back to the latest, and the mention navigator
        if scroll_max > 60.0 && matches!(self.overlay, super::Overlay::None) {
            let pos = self.chats.get(&ch).map(|s| s.scroll.target()).unwrap_or(0.0);
            let bx = x + w + 30.0;
            let near = self.ui.hovering(Rect::new(x - 40.0, view_top, w + 110.0, view_h)) || time - bar_seen < 1.2;
            let show_top = near && pos < scroll_max - 60.0;
            let show_bottom = pos > 60.0 && new_below == 0;
            for (i, (show, icon, y)) in [(show_top, Icon::ToTop, view_top + 16.0), (show_bottom, Icon::ToBottom, view_bottom - 16.0)].into_iter().enumerate() {
                let id = ui::id2(ui::id(if i == 0 { "jump-top" } else { "jump-bottom" }), ch);
                // fade and pop in when it becomes useful, fold away when it is not
                let k = {
                    let dt = self.ui.dt;
                    let a = self.ui.anim(id ^ 0x1717);
                    (a.hover.omega, a.hover.zeta) = anim::PLAYFUL;
                    a.hover.set(if show { 1.0 } else { 0.0 });
                    a.hover.update(dt);
                    if motion <= 0.0 {
                        a.hover.snap(if show { 1.0 } else { 0.0 });
                    }
                    a.hover.pos
                };
                if (k - if show { 1.0 } else { 0.0 }).abs() > 0.002 {
                    self.ui.wants_frame = true;
                }
                if k < 0.02 {
                    continue;
                }
                let resp = if show { self.ui.interact(id, Rect::new(bx - 14.0, y - 14.0, 28.0, 28.0), CursorIcon::Hand) } else { ui::Resp::default() };
                let mut r2 = resp;
                r2.press_t = resp.press_t + (1.0 - k.min(1.0)) * 6.0;
                self.round_button(icon, bx, y, &r2, k.clamp(0.0, 1.0));
                if resp.clicked {
                    if let Some(s) = self.chats.get_mut(&ch) {
                        if i == 0 {
                            let m = s.scroll.max;
                            s.scroll.scroll_to(m);
                        } else {
                            s.scroll.scroll_to(0.0);
                            s.new_below = 0;
                        }
                    }
                }
            }
        }
        let mentions = self.store.mentions_in(ch);
        if !mentions.is_empty() && matches!(self.overlay, super::Overlay::None) {
            let last_read = self.store.channel(ch).map(|c| c.last_read).unwrap_or(0);
            let unread_m = mentions.iter().filter(|id| **id > last_read).count();
            let id = ui::id2(ui::id("mention-nav"), ch);
            let age2 = self.ui.age(id);
            let k = if motion > 0.0 { anim::spring_step(age2 - 0.3, anim::PLAYFUL.0, anim::PLAYFUL.1) } else { 1.0 };
            let label = if unread_m > 0 { format!("{unread_m}") } else { format!("{}", mentions.len()) };
            let ls = Style::new(Font::Medium, 11.5 * ts, pal.ink);
            let lw = self.ui.measure(&label, ls);
            let pw = 34.0 + lw;
            let px = head_right - pw;
            let py = head_y + 16.0 * ts - 11.0;
            let resp = self.ui.interact(id, Rect::new(px, py, pw, 22.0), CursorIcon::Hand);
            let sc = resp.scale() * (0.9 + 0.1 * k.clamp(0.0, 1.1));
            let r = Rect::new(px + pw * 0.5 * (1.0 - sc), py + 11.0 * (1.0 - sc) + resp.lift(), pw * sc, 22.0 * sc);
            let a = k.clamp(0.0, 1.0);
            self.ui.rect(r, ui::with_alpha(pal.ink, (if unread_m > 0 { 0.12 } else { 0.05 } + 0.05 * resp.hover_t) * a), 11.0 * sc);
            self.ui.rect_stroke(r, ui::with_alpha(ui::mix(pal.faint, pal.soft, resp.hover_t), a), 11.0 * sc, 1.0);
            self.ui.icon(Icon::At, r.x + 12.0 * sc, r.cy(), 10.0 * sc, ui::with_alpha(pal.ink, a));
            self.ui.label_scaled(&label, r.x + 22.0 * sc, r.cy() - 7.5 * ts, Style::new(Font::Medium, 11.5 * ts, ui::with_alpha(pal.ink, a)), TextFx::None, sc, r.cx(), r.cy());
            if age2 < 1.0 {
                self.ui.wants_frame = true;
            }
            if resp.clicked {
                // newest first, then each older mention in turn
                let st = self.chats.entry(ch).or_default();
                let n = mentions.len();
                st.mention_cursor = (st.mention_cursor + 1) % n;
                let target = mentions[n - 1 - (st.mention_cursor % n)];
                st.pending_jump = Some(target);
            }
        }

        // ---- "new messages" indicator
        if new_below > 0 && !at_bottom {
            let id = ui::id2(ui::id("new-below"), ch);
            let age2 = self.ui.age(id);
            let k = if motion > 0.0 { anim::spring_step(age2, anim::PLAYFUL.0, anim::PLAYFUL.1) } else { 1.0 };
            let label = if new_below == 1 { "1 new message".to_string() } else { format!("{new_below} new messages") };
            let stl = Style::new(Font::Regular, 12.0 * ts, pal.ink);
            let tw = self.ui.measure(&label, stl);
            let pw = tw + 40.0;
            let cx = x + w * 0.5;
            let py = view_bottom - 36.0 + (1.0 - k) * 16.0;
            let r = Rect::new(cx - pw * 0.5, py, pw, 26.0);
            let resp = self.ui.interact(id, r, CursorIcon::Hand);
            let sc = resp.scale() * (0.96 + 0.04 * k.min(1.0));
            let rr = Rect::new(cx - pw * 0.5 * sc, py + 13.0 - 13.0 * sc + resp.lift(), pw * sc, 26.0 * sc);
            let a = k.clamp(0.0, 1.0);
            self.ui.backdrop();
            self.ui.glass(rr, 13.0 * sc, pal.bg, 0.45, 0.025 + 0.02 * resp.hover_t, a);
            let bl = resp.bloom();
            if bl > 0.0 {
                self.ui.glow(rr.cx(), rr.cy(), pw * 0.7, ui::with_alpha(pal.ink, 0.10 * bl));
            }
            self.ui.icon(Icon::ArrowDown, rr.x + 16.0 * sc, rr.cy() + (1.0 - k.min(1.0)) * 3.0, 10.0 * sc, ui::with_alpha(pal.ink, a));
            self.ui.label_scaled(&label, rr.x + 28.0 * sc, rr.cy() - 7.5 * ts, Style::new(Font::Regular, 12.0 * ts, ui::with_alpha(pal.ink, a)), TextFx::None, sc, rr.cx(), rr.cy());
            if resp.clicked {
                if let Some(s) = self.chats.get_mut(&ch) {
                    s.scroll.scroll_to(0.0);
                    s.new_below = 0;
                }
            }
        } else {
            self.ui.reset_age(ui::id2(ui::id("new-below"), ch));
        }

        // ---- actions requested by messages
        for a in actions {
            self.message_action(ch, a, host);
        }

        // ---- composer + typing indicator
        self.composer_ui(ch, x, w, line_y, host);
        self.thread_ui(ch, host);
        let typers = self.sim.typing_in(ch, self.time);
        if !typers.is_empty() {
            let names: Vec<String> = typers.iter().map(|&u| self.store.user(u).name.clone()).collect();
            let t = match names.len() {
                1 => format!("{} is writing", names[0]),
                2 => format!("{} and {} are writing", names[0], names[1]),
                _ => "several people are writing".into(),
            };
            let id = ui::id(&format!("typing{t}"));
            let age2 = self.ui.age(id);
            let st = Style::new(Font::Regular, 11.5 * ts, pal.dim);
            let ty = line_y + 9.0;
            self.ui.label(&t, x, ty, st, TextFx::Words { t: age2, stagger: 0.05 });
            let tw = self.ui.measure(&t, st);
            let fade = anim::smoothstep(0.1, 0.35, age2);
            for d in 0..3 {
                // A staggered hop every 1.1 s: up quickly, down with a soft landing.
                let ph = ((self.time - d as f32 * 0.14) / 1.1).fract();
                let hop = if motion > 0.0 && ph < 0.36 { (ph / 0.36 * std::f32::consts::PI).sin().powf(1.3) * 2.6 } else { 0.0 };
                let lit = 0.5 + 0.5 * hop / 2.6;
                self.ui.circle(x + tw + 9.0 + d as f32 * 6.0, ty + 9.5 * ts - hop, 1.35, ui::with_alpha(ui::mix(pal.faint, pal.soft, lit), fade));
            }
            self.ui.wants_frame = true;
        }
        let _ = lw;
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_message(
        &mut self,
        ch: Id,
        m: &Message,
        it: &Item,
        x: f32,
        top: f32,
        w: f32,
        alpha: f32,
        hovered_msg: &mut Option<Id>,
        budget: &mut usize,
        host: &mut dyn Host,
        actions: &mut Vec<MsgAction>,
    ) -> f32 {
        let pal = self.ui.pal;
        let ts = self.ts();
        let me = self.store.me;
        let own = m.author == me;
        let time = self.time;
        let motion = self.motion();
        let mut y = top;
        if let Some(day) = &it.day {
            let st = Style::new(Font::Regular, 11.0 * ts, ui::with_alpha(pal.dim, alpha));
            let tw = self.ui.measure(day, st);
            let cy = y + 20.0 * ts;
            let cx = x + w * 0.5;
            self.ui.line(cx - tw * 0.5 - 70.0, cy, cx - tw * 0.5 - 12.0, cy, 0.7, ui::with_alpha(pal.faint, alpha));
            self.ui.line(cx + tw * 0.5 + 12.0, cy, cx + tw * 0.5 + 70.0, cy, 0.7, ui::with_alpha(pal.faint, alpha));
            self.ui.label(day, cx - tw * 0.5, cy - 7.5 * ts, st, TextFx::None);
            y += 40.0 * ts;
        }
        if it.unread_line {
            // The divider draws itself in from the right on a spring, then its label pops once.
            let shown = {
                let st = self.chats.entry(ch).or_default();
                match st.divider_at {
                    Some((id, t)) if id == m.id => time - t,
                    _ => {
                        st.divider_at = Some((m.id, time));
                        0.0
                    }
                }
            };
            let k = if motion > 0.0 { anim::spring_step(shown - 0.15, anim::SUBTLE.0, anim::SUBTLE.1) } else { 1.0 };
            let cy = y + 13.0 * ts;
            let st = Style::new(Font::Medium, 10.5 * ts, ui::with_alpha(pal.ink, alpha * k.clamp(0.0, 1.0)));
            let tw = self.ui.measure("new", st);
            let x1 = x + w - tw - 12.0;
            let len = (x1 - x) * k.clamp(0.0, 1.05);
            self.ui.line(x1 - len, cy, x1, cy, 0.8, ui::with_alpha(pal.soft, alpha * 0.8));
            let sc = if motion > 0.0 { anim::pop(shown - 0.3, 0.15) } else { 1.0 };
            self.ui.label_scaled("new", x + w - tw, cy - 7.0 * ts, st, TextFx::None, sc, x + w - tw * 0.5, cy);
            if shown < 0.9 {
                self.ui.wants_frame = true;
            }
            y += 26.0 * ts;
        }
        // Appearance animation for messages that arrive while watching.
        let chat = self.chats.get(&ch);
        let appear_t = chat.and_then(|s| s.appear.get(&m.id)).map(|&t| time - t);
        let highlight = chat.and_then(|s| s.highlight).filter(|h| h.0 == m.id).map(|h| time - h.1);
        // New messages: other people's fade in and lift 4 px (text that is meant to be
        // read never bounces); your own lifts 2 px with a whisper of a pop.
        let (block_dy, appear_alpha, pop_sc) = match appear_t {
            Some(t) if t < 0.5 && motion > 0.0 => {
                self.ui.wants_frame = true;
                if own {
                    let k = anim::spring_step(t, anim::PLAYFUL.0, anim::PLAYFUL.1);
                    ((1.0 - k) * 6.0 * motion, anim::smoothstep(0.0, 0.09, t), anim::pop(t, 0.02))
                } else {
                    let e = anim::ease_out_cubic(t / 0.18);
                    ((1.0 - e) * 4.0 * motion, e, 0.99 + 0.01 * e)
                }
            }
            _ => (0.0, 1.0, 1.0),
        };
        let fx = TextFx::None;
        let alpha = alpha * appear_alpha;
        // Breaking up: the header fades first, the letters scatter upward like dust.
        let dissolve = self.dissolve_t(ch, m.id);
        let body_alpha = alpha;
        let alpha = match dissolve {
            Some(t) => {
                self.ui.wants_frame = true;
                alpha * (1.0 - anim::smoothstep(0.03, 0.3, t))
            }
            None => alpha,
        };
        let msg_top = y;
        if let Some(t) = self.thread.as_mut() {
            if t.ch == ch && t.root == m.id {
                // until its bud is drawn (a thread with no replies yet has none), the
                // living thread starts at the message itself
                t.anchor = Some((x - 6.0, msg_top + 10.0 + block_dy));
            }
        }
        let body_x = x + INDENT;
        let line_h = 22.0 * ts;
        // hover detection over the whole message
        let msg_rect = Rect::new(x - 16.0, msg_top - 2.0, w + 32.0, it.h - (msg_top - top) + 2.0);
        let hover_id = ui::id2(ui::id("msg"), m.id);
        let resp = self.ui.interact(hover_id, msg_rect, CursorIcon::Arrow);
        if resp.hovered {
            *hovered_msg = Some(m.id);
        }
        if resp.right_clicked {
            actions.push(MsgAction::Menu(m.id, self.ui.mouse()));
        }
        if resp.double_clicked && own {
            actions.push(MsgAction::Edit(m.id));
        }
        // highlight flash (search jumps, reply jumps)
        if let Some(ht) = highlight {
            if ht < 2.2 {
                let k = (1.0 - ht / 2.2).powf(1.4);
                self.ui.rect(Rect::new(x - 14.0, msg_top - 4.0, 2.0, it.h - (msg_top - top)), ui::with_alpha(pal.ink, k * alpha), 1.0);
                self.ui.vgrad(Rect::new(x - 12.0, msg_top - 4.0, w + 24.0, it.h - (msg_top - top)), 0.07 * k, 0.07 * k, pal.ink);
                self.ui.wants_frame = true;
            }
        }
        let mentioned = self.store.is_mention(m);
        if mentioned {
            self.ui.line(x - 14.0, msg_top + 2.0, x - 14.0, top + it.h - 10.0, 1.2, ui::with_alpha(pal.ink, 0.7 * alpha));
        }
        let hover_k = resp.hover_t;
        let text_alpha = alpha * (0.94 + 0.06 * hover_k);
        if it.header {
            if it.reply {
                if let Some(orig) = m.reply_to.and_then(|r| self.store.message(ch, r)).cloned() {
                    let ry = y + 4.0 * ts;
                    // curved connector from the reply up to the referenced message
                    self.ui.arc(x + 14.0, ry + 12.0 * ts, 7.0, 0.9, std::f32::consts::PI, std::f32::consts::PI * 1.5, ui::with_alpha(pal.faint, alpha));
                    self.ui.line(x + 14.0, ry + 5.0 * ts, x + 26.0, ry + 5.0 * ts, 0.9, ui::with_alpha(pal.faint, alpha));
                    let name = self.store.user(orig.author).name.clone();
                    let ns = Style::new(Font::Medium, 11.5 * ts, ui::with_alpha(pal.soft, alpha));
                    let nw = self.ui.measure(&name, ns);
                    let rid = ui::id2(ui::id("replyref"), m.id);
                    let snippet_w = w - INDENT - nw - 24.0;
                    let rres = self.ui.interact(rid, Rect::new(body_x, ry - 2.0, nw + snippet_w.min(400.0), 18.0 * ts), CursorIcon::Hand);
                    self.ui.label(&name, body_x, ry - 2.0, ns, TextFx::None);
                    let mut sn = markdown::plain(&orig.text);
                    let ss = Style::new(Font::Regular, 11.5 * ts, ui::with_alpha(ui::mix(pal.dim, pal.text, rres.hover_t), alpha));
                    let mut cut = false;
                    while self.ui.measure(&sn, ss) > snippet_w.min(400.0) && sn.chars().count() > 3 {
                        sn.pop();
                        cut = true;
                    }
                    if cut {
                        sn.push_str("...");
                    }
                    self.ui.label(&sn, body_x + nw + 7.0, ry - 2.0, ss, TextFx::None);
                    if rres.clicked {
                        actions.push(MsgAction::Jump(orig.id));
                    }
                }
                y += 20.0 * ts;
            }
            y += 10.0;
            let hy = y + block_dy;
            // said as a persona: its silhouette and name, with whose it is beside the time
            let persona = m.tag("as").map(|s| s.to_string());
            match &persona {
                Some(p) => {
                    let shape = self.store.extra.personas.iter().find(|x| x.name == *p).map_or(0, |x| x.shape);
                    self.persona_avatar(shape, x + 10.0, hy + 9.0 * ts, 9.0, alpha * 0.95);
                }
                None => {
                    self.avatar(m.author, x + 10.0, hy + 9.0 * ts, 9.0, alpha * 0.95, own);
                    self.worn_on_avatar(ch, m.author, x + 10.0, hy + 9.0 * ts, 9.0, alpha);
                }
            }
            let (mist, _) = self.moderation_look(m.author, ch);
            if mist > 0.01 {
                // quieted here: a grey mist settles round them
                for j in 0..22u64 {
                    let h1 = anim::hash01(j ^ m.author ^ 0x4d15);
                    let h2 = anim::hash01(j.wrapping_mul(7) ^ m.author);
                    let ang = h1 * std::f32::consts::TAU + if motion > 0.0 { time * (0.2 + 0.2 * h2) } else { 0.0 };
                    let rr = 9.0 + 5.0 * h2;
                    self.ui.circle(x + 10.0 + ang.cos() * rr, hy + 9.0 * ts + ang.sin() * rr * 0.8, 0.7, ui::with_alpha(ui::mix(pal.dim, pal.soft, 0.3), 0.45 * mist * alpha));
                }
                self.ui.wants_frame = true;
            }
            let real = self.store.user(m.author).name.clone();
            let author = persona.clone().unwrap_or_else(|| real.clone());
            let name_col = if own { pal.text } else { pal.ink };
            let face = if persona.is_some() { Font::Italic } else { Font::Medium };
            let ns = Style::new(face, 13.5 * ts, ui::with_alpha(name_col, alpha));
            let nw = self.ui.measure(&author, ns);
            let nid = ui::id2(ui::id("author"), m.id);
            let nres = self.ui.interact(nid, Rect::new(x - 2.0, hy - 2.0, INDENT + nw + 4.0, 20.0 * ts), CursorIcon::Hand);
            let nsc = nres.scale_quiet() * pop_sc;
            self.ui.label_scaled(&author, body_x, hy, Style::new(face, 13.5 * ts, ui::with_alpha(ui::mix(name_col, pal.ink, nres.hover_t), alpha)), fx, nsc, body_x, hy + 8.0 * ts);
            if nres.clicked {
                actions.push(MsgAction::Profile(m.author, (body_x, hy + 20.0)));
            }
            if persona.is_some() && nres.hover_t > 0.5 {
                self.hints.extra.push((nid, format!("{real}, speaking as a persona")));
            }
            let mut stamp = crate::timefmt::stamp(m.ts);
            if persona.is_some() {
                stamp = format!("{real}   {stamp}");
            }
            if m.edited {
                stamp.push_str("   edited");
            }
            if m.pinned {
                stamp.push_str("   pinned");
            }
            let sst = Style::new(Font::Regular, 11.0 * ts, ui::with_alpha(pal.dim, alpha));
            self.ui.label(&stamp, body_x + nw + 10.0, hy + 2.0 * ts, sst, TextFx::None);
            if m.expires_at > 0 {
                let left = (m.expires_at - now()).max(0);
                // rounded up, so a fresh five minute message says 5m
                let up = |unit: i64| (left + unit - 1) / unit;
                let txt = if left > 86400 {
                    format!("{}d", up(86400))
                } else if left > 3600 {
                    format!("{}h", up(3600))
                } else if left > 60 {
                    format!("{}m", up(60))
                } else {
                    format!("{left}s")
                };
                let sw = self.ui.measure(&stamp, sst);
                let ix = body_x + nw + 22.0 + sw;
                self.ui.icon(Icon::Timer, ix, hy + 8.5 * ts, 10.0, ui::with_alpha(pal.dim, alpha));
                self.ui.label(&txt, ix + 9.0, hy + 2.0 * ts, sst, TextFx::None);
                if left < 60 {
                    self.ui.wants_frame = true;
                }
            }
            y += 24.0 * ts;
        } else {
            y += 4.0;
            // time on hover for grouped lines
            if hover_k > 0.05 {
                let t = crate::timefmt::clock(m.ts);
                self.ui.label(&t, x - 22.0, y + block_dy + 2.0 * ts, Style::new(Font::Regular, 10.0 * ts, ui::with_alpha(pal.faint, alpha * hover_k)), TextFx::None);
            }
        }
        // ---- quoted message, embedded above the text
        if let Some((qc, qm)) = m.quote {
            let qh = self.quote_height(m);
            self.draw_quote(m.id, qc, qm, body_x, y + 4.0 + block_dy, w - INDENT - 8.0, alpha, actions);
            y += qh;
        }
        // ---- body
        let revealed: HashSet<u16> = self.chats.get(&ch).map(|s| s.revealed.iter().filter(|r| r.0 == m.id).map(|r| r.1).collect()).unwrap_or_default();
        let blocks_count = self.chats.get(&ch).and_then(|s| s.cache.get(&m.id)).map(|l| l.blocks.len()).unwrap_or(0);
        let mut body_h: f32 = 0.0;
        for bi in 0..blocks_count {
            let Some(b) = self.chats.get(&ch).and_then(|s| s.cache.get(&m.id)).and_then(|l| l.blocks.get(bi)) else { continue };
            let bx = body_x + b.x;
            let by = y + b.y + block_dy;
            let layout = b.layout.clone();
            let kind = b.kind;
            let num = b.num;
            let links = b.links.clone();
            let mentions = b.mentions.clone();
            let kinds = layout.kinds.clone();
            body_h = body_h.max(b.y + layout.h);
            match kind {
                1 => self.ui.line(body_x + 3.0, by + 3.0, body_x + 3.0, by + layout.h - 3.0, 1.2, ui::with_alpha(pal.dim, alpha)),
                2 => self.ui.circle(body_x + 5.0, by + line_h * 0.5, 2.0, ui::with_alpha(pal.soft, alpha)),
                3 => {
                    let n = format!("{num}.");
                    self.ui.label(&n, body_x, by + 2.0 * ts, Style::new(Font::Regular, 13.5 * ts, ui::with_alpha(pal.dim, alpha)), TextFx::None);
                }
                4 => self.ui.line(body_x + 3.0, by + 2.0, body_x + 3.0, by + layout.h - 2.0, 0.9, ui::with_alpha(pal.faint, alpha)),
                _ => {}
            }
            // glyphs: hide unrevealed spoilers
            let hidden: Vec<u16> = kinds
                .iter()
                .enumerate()
                .filter_map(|(si, k)| {
                    if let SpanKind::Spoiler(id) = k {
                        if revealed.contains(id) {
                            None
                        } else {
                            Some(si as u16)
                        }
                    } else {
                        None
                    }
                })
                .collect();
            let seed = m.id;
            let dis = dissolve;
            let pruned = self.pruning(ch, m.id);
            // While dissolving, each letter carries its own fade (from the undimmed alpha).
            let glyph_alpha = body_alpha * (0.94 + 0.06 * hover_k);
            self.ui.text_ex(&layout, bx, by, if dis.is_some() { 1.0 } else { text_alpha }, fx, |g| {
                if hidden.contains(&g.span) {
                    return Some((0.0, 0.0, 1.0, 0.0));
                }
                let t = dis?;
                if pruned {
                    // pruned: the letters give way to their own dust at once
                    return Some((0.0, 0.0, 1.0, (1.0 - anim::smoothstep(0.0, 0.08, t)) * glyph_alpha));
                }
                let h = anim::hash64(seed ^ ((g.idx as u64) << 24));
                let d1 = (h & 0xffff) as f32 / 65535.0;
                let d2 = ((h >> 16) & 0xffff) as f32 / 65535.0;
                let d3 = ((h >> 32) & 0xffff) as f32 / 65535.0;
                let start = d1 * 0.2;
                let k = anim::smoothstep(start, start + 0.3, t);
                Some(((d3 - 0.5) * 14.0 * k, -k * (5.0 + 12.0 * d2), 1.0 - 0.45 * k, (1.0 - k) * glyph_alpha))
            });
            // pruned: the letters as dust, taken once where they stand
            if pruned && self.prunes.wants_dots(ch, m.id, self.time) {
                let dots = self.ui.layout_dots(&layout, bx, by, 1.5);
                self.prunes.add_dots(ch, m.id, self.time, dots);
            }
            // decorations + span interactions
            for (bi2, sb) in layout.boxes.iter().enumerate() {
                let k = kinds.get(sb.span as usize).copied().unwrap_or(SpanKind::Plain);
                let r = Rect::new(bx + sb.x, by + sb.y, sb.w, sb.h);
                match k {
                    SpanKind::Spoiler(id) if !revealed.contains(&id) => {
                        // stippled veil
                        let mut yy = r.y + 6.0;
                        let mut row = 0;
                        while yy < r.bottom() - 4.0 {
                            let mut xx = r.x + 2.0 + if row % 2 == 0 { 0.0 } else { 2.0 };
                            while xx < r.right() - 1.0 {
                                let n = anim::noise2(xx * 0.3, yy * 0.3 + time * 0.8, 9);
                                self.ui.circle(xx, yy, 0.75, ui::with_alpha(pal.soft, alpha * (0.4 + 0.6 * n)));
                                xx += 4.0;
                            }
                            yy += 3.5;
                            row += 1;
                        }
                        let sid = ui::id2(ui::id2(ui::id("spoiler"), m.id), (id as u64) << 8 | bi2 as u64);
                        let sres = self.ui.interact(sid, r, CursorIcon::Hand);
                        if sres.clicked {
                            actions.push(MsgAction::Reveal(m.id, id));
                        }
                        self.ui.wants_frame = true;
                    }
                    SpanKind::Link(li) => {
                        let lid = ui::id2(ui::id2(ui::id("link"), m.id), (li as u64) << 8 | bi2 as u64);
                        let lres = self.ui.interact(lid, r, CursorIcon::Hand);
                        let uy = r.y + 18.5 * ts;
                        if lres.hover_t > 0.05 {
                            self.ui.line(r.x, uy, r.x + r.w * lres.hover_t, uy, 0.9, ui::with_alpha(pal.ink, alpha));
                        } else {
                            self.ui.dotted(r.x, uy, r.right(), uy, 1.0, 3.0, ui::with_alpha(pal.soft, alpha * 0.8));
                        }
                        if lres.clicked {
                            if let Some(url) = links.get(li as usize) {
                                actions.push(MsgAction::Open(url.clone()));
                            }
                        }
                    }
                    SpanKind::Mention(mi) => {
                        let mid = ui::id2(ui::id2(ui::id("mention"), m.id), (mi << 8) | bi2 as u64);
                        let mres = self.ui.interact(mid, r, CursorIcon::Hand);
                        if mres.clicked {
                            if let Some(name) = mentions.get(mi as usize) {
                                if let Some(u) = self.store.user_by_name(name) {
                                    actions.push(MsgAction::Profile(u.id, (r.x, r.bottom())));
                                }
                            }
                        }
                    }
                    SpanKind::Strike => {
                        let my = r.y + 12.5 * ts;
                        self.ui.line(r.x, my, r.right(), my, 1.0, ui::with_alpha(pal.soft, alpha));
                    }
                    _ => {}
                }
            }
        }
        y += body_h;
        // ---- a sticker, a dice roll
        if m.tag("sticker").is_some() {
            self.draw_sticker_row(m, body_x, y + block_dy, alpha);
            y += 70.0 * ts;
        }
        if m.tag("roll").is_some() {
            self.draw_roll_row(m, body_x, y + block_dy, alpha);
            y += 64.0 * ts;
        }
        if self.has_art_row(m) {
            self.draw_art_row(ch, m, body_x, y + block_dy, alpha);
            y += super::vine::ART_ROW * ts;
        }
        // ---- attachments
        for (idx, a) in m.attachments.iter().enumerate() {
            if a.image {
                let (pw, ph) = self.preview_size(a);
                let iy = y + 8.0 + block_dy;
                let (room, reveal) = self.unfurl(m, idx);
                let aid = ui::id2(ui::id2(ui::id("img"), m.id), idx as u64);
                // a picture someone sends arrives as a closed bud of dots; resting the
                // pointer on it (or at once, in a Lucid conversation) it slowly opens
                // like a flower and the picture's own colours spread out of it like ink,
                // pushing the grey dust aside
                let (bx, by) = (body_x + 16.0, iy + 16.0);
                if reveal < 1.0 {
                    let hit = if room <= 0.0 { Rect::new(body_x - 4.0, iy - 6.0, 44.0, BUD_H) } else { Rect::new(body_x, iy, pw, ph) };
                    let bres = self.ui.interact(aid, hit, CursorIcon::Hand);
                    let visible = iy + ph > -50.0 && iy < self.logical().1 + 50.0;
                    let lucid = self.store.settings.lucid_channels.contains(&ch);
                    if room <= 0.0 && !self.blooms.contains_key(&(m.id, idx)) && (bres.hovered || bres.clicked || (lucid && visible)) {
                        self.mark_opened(ch, m.id, idx);
                    }
                    if reveal > 0.0 {
                        if let Some((key, _, _, wpx, hpx)) = if visible { self.ensure_preview(a, host, budget) } else { None } {
                            let far = pw.hypot(ph) + 20.0;
                            self.ui.image_prism(key, body_x, iy, wpx as f32, hpx as f32, 16.0 / pw, 16.0 / ph, far * reveal, ui::with_alpha(pal.particle, alpha * 0.92));
                        }
                    }
                    self.picture_bud(bx, by, reveal.max(room * 0.3), bres.hover_t, alpha, m.id ^ idx as u64);
                    self.ui.wants_frame |= reveal > 0.0;
                    if room > 0.5 {
                        let cap = format!("{}   {} x {}", a.name, a.w, a.h);
                        self.ui.label(&cap, body_x, iy + ph + 4.0, Style::new(Font::Regular, 11.0 * ts, ui::with_alpha(pal.dim, alpha * anim::smoothstep(0.5, 1.0, room))), TextFx::None);
                    }
                    y += BUD_H + (ph + 30.0 * ts - BUD_H) * room;
                    continue;
                }
                let r = Rect::new(body_x, iy, pw, ph);
                let ares = self.ui.interact(aid, r, CursorIcon::Hand);
                let visible = iy + ph > -50.0 && iy < self.logical().1 + 50.0;
                match if visible { self.ensure_preview(a, host, budget) } else { None } {
                    Some((key, _, _, wpx, hpx)) => {
                        // open: the picture as it is, in its own colours (a GIF moves)
                        let lift = 1.0 + ares.hover_t * 0.06;
                        match if a.path.to_lowercase().ends_with(".gif") { self.gif_frames(&a.path, wpx, hpx, "chat") } else { None } {
                            Some(frames) => self.draw_gif(&frames, r, alpha, 4.0),
                            None => self.ui.image_rounded(key, r, [0.0, 0.0, 1.0, 1.0], 0, [lift, lift, lift, alpha], 4.0),
                        }
                    }
                    None => {
                        // placeholder: a faint stipple frame while loading / on failure
                        self.ui.rect_stroke(r, ui::with_alpha(pal.faint, alpha * 0.6), 2.0, 0.8);
                        self.ui.icon(Icon::Image, r.cx(), r.cy(), 18.0, ui::with_alpha(pal.dim, alpha));
                        self.ui.wants_frame = true;
                    }
                }
                let cap = format!("{}   {} x {}", a.name, a.w, a.h);
                self.ui.label(&cap, body_x, iy + ph + 4.0, Style::new(Font::Regular, 11.0 * ts, ui::with_alpha(pal.dim, alpha)), TextFx::None);
                if ares.clicked {
                    actions.push(MsgAction::View(m.id, idx, r));
                }
                y += ph + 30.0 * ts;
            } else {
                let fy = y + 6.0 + block_dy;
                let fid = ui::id2(ui::id2(ui::id("file"), m.id), idx as u64);
                let label = format!("{}   {}", a.name, human_size(a.size));
                let st = Style::new(Font::Regular, 13.0 * ts, ui::with_alpha(pal.text, alpha));
                let tw = self.ui.measure(&label, st);
                let fres = self.ui.interact(fid, Rect::new(body_x - 2.0, fy - 2.0, tw + 26.0, 20.0), CursorIcon::Hand);
                self.ui.icon(Icon::Paperclip, body_x + 6.0, fy + 8.0, 12.0, ui::with_alpha(pal.soft, alpha));
                self.ui.label(&label, body_x + 18.0, fy, Style::new(Font::Regular, 13.0 * ts, ui::with_alpha(ui::mix(pal.text, pal.ink, fres.hover_t), alpha)), TextFx::None);
                if fres.clicked {
                    actions.push(MsgAction::OpenFile(a.path.clone()));
                }
                y += 30.0 * ts;
            }
        }
        // ---- reactions: small living objects beside the message (see expr.rs)
        if !m.reactions.is_empty() {
            let ry = y + 6.0 + block_dy;
            let mut rx = body_x;
            let entered = self.chats.get(&ch).map_or(time, |st| st.entered);
            for r in m.reactions.iter() {
                let mine = r.users.contains(&me);
                let rid = ui::id2(ui::id2(ui::id("react"), m.id), r.kind as u64);
                let count = r.users.len();
                // a new one (or one more of the same) drops in from above
                let since = {
                    let fresh = time - entered > 1.0;
                    let st = self.chats.entry(ch).or_default();
                    let e = st.counts.entry((m.id, r.kind)).or_insert((count, if fresh { time } else { -10.0 }, 0));
                    if e.0 != count {
                        let grew = count > e.0;
                        *e = (count, if grew { time } else { -10.0 }, e.0);
                    }
                    time - e.1
                };
                // after a while, reactions thin away to a faint trace (the message's
                // hover brings them back)
                let aged = (now() - m.ts).max(0) as f32 / 3600.0;
                let rw_guess = 13.0 * (1.0 + 0.32 * (count.max(1) as f32).ln()) + 8.0;
                let rres = self.ui.interact(rid, Rect::new(rx - 2.0, ry - 5.0, rw_guess, 26.0), CursorIcon::Hand);
                let fade = 1.0 - 0.82 * anim::smoothstep(6.0, 24.0, aged) * (1.0 - hover_k.max(rres.hover_t));
                let a = alpha * fade;
                let rw = self.reaction_object(r.kind, count, rx + rw_guess * 0.5 - 4.0, ry + 9.0, a, since, m.id ^ r.kind as u64, rres.hover_t);
                if mine {
                    self.ui.line(rx + 2.0, ry + 22.0, rx + rw - 10.0, ry + 22.0, 1.0, ui::with_alpha(pal.ink, a * 0.7));
                }
                if rres.hover_t > 0.02 {
                    let users = r.users.clone();
                    self.reaction_threads(&users, rx + rw_guess * 0.5 - 4.0, ry + 4.0, rres.hover_t * alpha);
                    let names: Vec<String> = users.iter().take(3).map(|u| self.store.user(*u).name.clone()).collect();
                    let more = users.len().saturating_sub(3);
                    let who = if more > 0 { format!("{} and {more} more", names.join(", ")) } else { names.join(", ") };
                    let what = super::expr::EMOJI.iter().find(|e| e.0 == r.kind).map_or("", |e| e.2);
                    self.hints.extra.push((rid, format!("{what}: {who}")));
                }
                if rres.clicked {
                    actions.push(MsgAction::React(m.id, r.kind));
                }
                rx += rw + 6.0;
            }
            // add-reaction affordance appears on hover
            if hover_k > 0.05 {
                let aid = ui::id2(ui::id("react-add"), m.id);
                let ares = self.ui.interact(aid, Rect::new(rx - 3.0, ry - 2.0, 20.0, 22.0), CursorIcon::Hand);
                self.ui.icon(Icon::Plus, rx + 6.0, ry + 9.0, 10.0 * ares.scale(), ui::with_alpha(pal.dim, alpha * hover_k));
                if ares.clicked {
                    actions.push(MsgAction::Picker(m.id, (rx, ry)));
                }
            }
        }
        // ---- thread: "n replies", who answered, and whether something is new
        let thread_n = self.store.thread_len(ch, m.id);
        if thread_n > 0 {
            if !m.reactions.is_empty() {
                y += 28.0 * ts;
            }
            let ty = y + 4.0 + block_dy;
            let unread = self.store.thread_unread(ch, m.id);
            let label = if thread_n == 1 { "1 reply".to_string() } else { format!("{thread_n} replies") };
            let st = Style::new(Font::Medium, 12.0 * ts, ui::with_alpha(pal.text, alpha));
            let tw = self.ui.measure(&label, st);
            let mut who: Vec<Id> = Vec::new();
            for r in self.store.thread(ch, m.id).iter().rev() {
                if !who.contains(&r.author) {
                    who.push(r.author);
                }
                if who.len() == 3 {
                    break;
                }
            }
            let rw = 26.0 + tw + 12.0 + who.len() as f32 * 13.0 + if unread > 0 { 34.0 } else { 0.0 };
            let tid = ui::id2(ui::id("thread-row"), m.id);
            let tres = self.ui.interact(tid, Rect::new(body_x - 4.0, ty - 3.0, rw + 8.0, 22.0 * ts), CursorIcon::Hand);
            let col = ui::mix(pal.soft, pal.ink, tres.hover_t);
            // a small stippled bud grows off the side of the message on a curling twig;
            // while its thread is open it has bloomed, and the living thread leaves it
            let open_here = self.thread.as_ref().map_or(false, |t| t.ch == ch && t.root == m.id && t.closing.is_none());
            let (bx, by) = (body_x + 7.0, ty + 8.0 * ts);
            for j in 0..9 {
                let u = j as f32 / 8.0;
                let (cx0, cy0) = (x + 14.0, ty - 6.0);
                let px_ = cx0 + (bx - 5.0 - cx0) * u * u;
                let py_ = cy0 + (by - cy0) * (1.0 - (1.0 - u) * (1.0 - u));
                self.ui.circle(px_, py_, 0.55, ui::with_alpha(pal.particle, alpha * 0.7));
            }
            let pulse = if unread > 0 && motion > 0.0 { 0.5 + 0.5 * (time * 3.2).sin() } else { 0.0 };
            self.thread_bud(bx, by, if open_here { 1.0 } else { 0.12 * tres.hover_t }, tres.hover_t.max(pulse * 0.6), alpha, m.id);
            if open_here {
                if let Some(t) = self.thread.as_mut() {
                    t.anchor = Some((bx + 4.0, by));
                }
            }
            self.ui.label(&label, body_x + 20.0, ty, Style::new(Font::Medium, 12.0 * ts, ui::with_alpha(col, alpha)), TextFx::None);
            let mut ax = body_x + 20.0 + tw + 14.0;
            for u in who.iter().rev() {
                self.avatar(*u, ax, ty + 8.0 * ts, 5.5, alpha * 0.9, *u == me);
                ax += 13.0;
            }
            if unread > 0 {
                let ns = Style::new(Font::Medium, 10.5 * ts, ui::with_alpha(pal.ink, alpha));
                self.ui.circle(ax + 6.0, ty + 8.0 * ts, 2.4, ui::with_alpha(pal.ink, alpha));
                self.ui.label(&format!("{unread} new"), ax + 13.0, ty + 1.0, ns, TextFx::None);
            }
            if tres.clicked {
                actions.push(MsgAction::Thread(m.id));
            }
            if !m.reactions.is_empty() {
                y -= 28.0 * ts;
            }
        }
        // ---- hover controls: a short row of icons that bounce in
        if hover_k > 0.02 && matches!(self.overlay, super::Overlay::None) {
            let mut icons: Vec<(Icon, &str)> = vec![(Icon::React, "react"), (Icon::Reply, "reply"), (Icon::Thread, "thread")];
            let saved = self.store.is_saved(ch, m.id);
            icons.push((if saved { Icon::BookmarkFilled } else { Icon::Bookmark }, "save"));
            if own {
                icons.push((Icon::Pencil, "edit"));
            }
            icons.push((Icon::Dots, "more"));
            let cy = msg_top + if it.header { 10.0 + 9.0 * ts + if it.reply { 20.0 * ts } else { 0.0 } } else { 4.0 + 11.0 * ts } + block_dy;
            let n = icons.len();
            let since = self.ui.age(ui::id2(ui::id("hoverrow"), m.id));
            for (k, (icon, name)) in icons.into_iter().enumerate() {
                let ix = x + w - (n - k) as f32 * 26.0 + 8.0;
                let iid = ui::id2(ui::id2(ui::id("mctl"), m.id), k as u64);
                let ires = self.ui.interact(iid, Rect::new(ix - 12.0, cy - 12.0, 24.0, 24.0), CursorIcon::Hand);
                let appear = if motion > 0.0 { anim::ease_out_cubic((since - k as f32 * 0.025) / 0.14) } else { 1.0 };
                let sc = ires.scale_quiet();
                let col = ui::with_alpha(ui::mix(pal.dim, pal.ink, ires.hover_t), alpha * hover_k * appear);
                self.ui.icon(icon, ix, cy + (1.0 - appear) * 2.0, 13.0 * sc, col);
                if ires.clicked {
                    actions.push(match name {
                        "react" => MsgAction::Picker(m.id, (ix - 140.0, cy + 12.0)),
                        "reply" => MsgAction::Reply(m.id),
                        "thread" => MsgAction::Thread(m.id),
                        "save" => MsgAction::Save(m.id),
                        "edit" => MsgAction::Edit(m.id),
                        _ => MsgAction::Menu(m.id, (ix - 150.0, cy + 12.0)),
                    });
                }
            }
            if since < 0.5 {
                self.ui.wants_frame = true;
            }
        } else {
            self.ui.reset_age(ui::id2(ui::id("hoverrow"), m.id));
        }
        y - top
    }

    pub fn message_action(&mut self, ch: Id, a: MsgAction, host: &mut dyn Host) {
        let me = self.store.me;
        match a {
            MsgAction::Reply(id) => {
                self.composer_mode = ComposerMode::Reply(id);
            }
            MsgAction::Edit(id) => {
                if let Some(m) = self.store.message(ch, id) {
                    if m.author == me {
                        let t = m.text.clone();
                        if self.composer_mode == ComposerMode::Normal {
                            let draft = self.composer.text();
                            self.store.set_draft(ch, &draft);
                        }
                        self.composer.set(&t);
                        self.composer_mode = ComposerMode::Edit(id);
                    }
                }
            }
            MsgAction::Save(id) => {
                self.store.toggle_saved(ch, id);
            }
            MsgAction::React(id, kind) => {
                let had = self.store.message(ch, id).map(|m| m.reactions.iter().any(|r| r.kind == kind && r.users.contains(&me))).unwrap_or(false);
                self.store.toggle_reaction(ch, id, kind, me);
                if !had {
                    // a few of your own dots leave the figure for the message
                    let from = self.figure_chest();
                    self.reaction_flights.retain(|f| self.time - f.2 < 1.0);
                    self.reaction_flights.push((id, kind, self.time, from));
                }
                if let Some(st) = self.chats.get_mut(&ch) {
                    st.reacted.insert(id, self.time);
                }
            }
            MsgAction::Picker(id, at) => self.overlay = super::Overlay::picker(ch, id, at, self.community_of(ch), self.time),
            MsgAction::Menu(id, at) => self.overlay = super::Overlay::menu(ch, id, at, self.time),
            MsgAction::Profile(u, at) => self.overlay = super::Overlay::profile(u, at, self.time),
            MsgAction::Jump(id) => {
                if let Some(st) = self.chats.get_mut(&ch) {
                    st.pending_jump = Some(id);
                }
            }
            MsgAction::Reveal(id, sp) => {
                if let Some(st) = self.chats.get_mut(&ch) {
                    st.revealed.insert((id, sp));
                }
            }
            MsgAction::Open(url) => host.open_url(&url),
            MsgAction::OpenFile(p) => host.open_path(std::path::Path::new(&p)),
            MsgAction::View(id, idx, from) => {
                if let Some(m) = self.store.message(ch, id) {
                    if let Some(att) = m.attachments.get(idx).cloned() {
                        self.overlay = super::Overlay::viewer(ch, id, att, from, self.time);
                    }
                }
            }
            MsgAction::Delete(id) => {
                let author = self.store.message(ch, id).map(|m| m.author);
                match (author, self.community_of(ch)) {
                    (Some(a), Some(cid)) if a != self.store.me => {
                        // a keeper's cut
                        self.prune_message(ch, id);
                        let who = self.store.user(a).name.clone();
                        self.audit(cid, self.store.me, a, &format!("pruned a message from {who}"));
                    }
                    _ => {
                        self.store.delete(ch, id);
                        self.burst_at_message();
                    }
                }
            }
            MsgAction::Thread(root) => self.open_thread(ch, root),
            MsgAction::Quote(id) => {
                self.composer_mode = ComposerMode::Quote(ch, id);
            }
            MsgAction::JumpTo(c, id) => self.jump_to(c, id),
            MsgAction::Hide(id) => {
                self.dissolve_message(ch, id, true);
            }
        }
    }

    fn burst_at_message(&mut self) {
        let (x, w) = self.column();
        let (_, h) = self.logical();
        self.burst(x + w * 0.3, h - 200.0, 30, 1.5);
    }

    // ------------------------------------------------------------------ composer

    fn composer_layout(&mut self, w: f32) -> Layout {
        let ts = self.ts();
        let pal = self.ui.pal;
        let text = self.composer.text();
        let st = Style::new(Font::Regular, 14.5 * ts, pal.ink);
        text::layout_plain(&mut self.ui.fonts, &text, st, w - 72.0, 22.0 * ts)
    }

    fn composer_height(&mut self, w: f32) -> f32 {
        let ts = self.ts();
        let l = self.composer_layout(w);
        let lines = l.lines.len().clamp(1, 10) as f32;
        let mut h = lines * 22.0 * ts + 6.0;
        if self.composer_mode != ComposerMode::Normal {
            h += 22.0 * ts;
        }
        if !self.pending_attachments.is_empty() {
            h += 26.0 * ts;
        }
        h
    }

    fn composer_ui(&mut self, ch: Id, x: f32, w: f32, line_y: f32, host: &mut dyn Host) {
        let pal = self.ui.pal;
        let ts = self.ts();
        let time = self.time;
        let motion = self.motion();
        // Typing goes to the thread drawer while its composer has focus.
        let thread_focus = (self.ui.focus == Some(ui::id("thread-composer")) && self.thread_open_for(ch)) || self.ui.focus == Some(ui::id("dock-composer"));
        let overlay_open = !matches!(self.overlay, super::Overlay::None) || thread_focus;
        // ---- input handling (only when nothing else has focus)
        if !overlay_open {
            // dropped files become attachments
            let dropped: Vec<std::path::PathBuf> = self.ui.input.dropped.drain(..).collect();
            for p in dropped {
                self.attach_path(&p, host);
            }
            // paste an image from the clipboard
            if self.ui.input.key_mods(Key::Char('v'), true, false) {
                if let Some(img) = host.clipboard_image() {
                    self.ui.input.take_key_mods(Key::Char('v'), true, false);
                    self.attach_image(img);
                }
            }
            let layout = self.composer_layout(w);
            let mut keys = std::mem::take(&mut self.ui.input.keys);
            let mut txt = std::mem::take(&mut self.ui.input.text);
            let r = self.composer.handle(&mut keys, &mut txt, host, time, true, Some(&layout));
            self.ui.input.keys = keys;
            self.ui.input.text = txt;
            if r.escape && self.composer_mode != ComposerMode::Normal {
                self.ui.input.take_key(Key::Escape);
                if let ComposerMode::Edit(_) = self.composer_mode {
                    let d = self.store.draft(ch);
                    self.composer.set(&d);
                }
                self.composer_mode = ComposerMode::Normal;
            }
            if r.up_at_start && self.composer.is_empty() {
                let me = self.store.me;
                if let Some(last) = self.store.channel(ch).and_then(|c| c.messages.iter().rev().find(|m| m.author == me)).map(|m| m.id) {
                    self.message_action(ch, MsgAction::Edit(last), host);
                }
            }
            if r.submit {
                self.send(ch, host);
            }
            if r.changed && self.composer_mode == ComposerMode::Normal {
                let t = self.composer.text();
                self.store.set_draft(ch, &t);
            }
        }

        // ---- drawing
        let layout = self.composer_layout(w);
        let lines = layout.lines.len().clamp(1, 10);
        let lh = 22.0 * ts;
        let text_top = line_y - 6.0 - lines as f32 * lh;
        let mut y_cursor = text_top;
        let typing_recent = time - self.composer.last_edit < 0.6;
        let focus_id = ui::id("composer-line");
        let focus_k = {
            let dt = self.ui.dt;
            let on = typing_recent || !self.composer.is_empty();
            let a = self.ui.anim(focus_id);
            a.hover.set(if on { 1.0 } else { 0.0 });
            a.hover.update(dt);
            a.hover.pos
        };
        // mode annotation (reply / edit)
        if self.composer_mode != ComposerMode::Normal {
            let (label, who) = match self.composer_mode {
                ComposerMode::Reply(id) => {
                    let n = self.store.message(ch, id).map(|m| self.store.user(m.author).name.clone()).unwrap_or_default();
                    (format!("replying to {n}"), Some(id))
                }
                ComposerMode::Edit(_) => ("editing".to_string(), None),
                ComposerMode::Quote(qc, id) => {
                    let n = self.store.message(qc, id).map(|m| self.store.user(m.author).name.clone()).unwrap_or_default();
                    (format!("quoting {n}"), Some(id))
                }
                ComposerMode::Normal => (String::new(), None),
            };
            let ay = text_top - 22.0 * ts - if self.pending_attachments.is_empty() { 0.0 } else { 26.0 * ts };
            let id = ui::id(&format!("cmode{label}"));
            let age = self.ui.age(id);
            let st = Style::new(Font::Regular, 12.0 * ts, pal.soft);
            self.ui.line(x, ay + 9.0 * ts, x + 10.0, ay + 9.0 * ts, 0.9, pal.soft);
            self.ui.label(&label, x + 16.0, ay, st, TextFx::Words { t: age, stagger: 0.05 });
            let lw = self.ui.measure(&label, st);
            let cid = ui::id("cmode-close");
            let cres = self.ui.interact(cid, Rect::new(x + 22.0 + lw, ay - 3.0, 20.0, 20.0), CursorIcon::Hand);
            self.ui.icon(Icon::Close, x + 32.0 + lw, ay + 8.0 * ts, 9.0 * cres.scale(), ui::mix(pal.dim, pal.ink, cres.hover_t));
            if cres.clicked {
                if let ComposerMode::Edit(_) = self.composer_mode {
                    let d = self.store.draft(ch);
                    self.composer.set(&d);
                }
                self.composer_mode = ComposerMode::Normal;
            }
            let _ = who;
        }
        // pending attachments
        if !self.pending_attachments.is_empty() {
            let ay = text_top - 26.0 * ts;
            let mut ax = x;
            let mut remove = None;
            for (i, a) in self.pending_attachments.clone().iter().enumerate() {
                let st = Style::new(Font::Regular, 12.0 * ts, pal.text);
                let tw = self.ui.measure(&a.name, st);
                self.ui.icon(if a.image { Icon::Image } else { Icon::Paperclip }, ax + 7.0, ay + 8.0 * ts, 12.0, pal.soft);
                let aage = self.ui.age(ui::id(&format!("att{}", a.path)));
                self.ui.label(&a.name, ax + 18.0, ay, st, TextFx::Appear { t: aage, stagger: 0.01, rise: 4.0 });
                let rid = ui::id(&format!("att-rm{i}{}", a.path));
                let rres = self.ui.interact(rid, Rect::new(ax + 22.0 + tw, ay - 3.0, 18.0, 18.0), CursorIcon::Hand);
                self.ui.icon(Icon::Close, ax + 31.0 + tw, ay + 7.0 * ts, 8.0, ui::mix(pal.dim, pal.ink, rres.hover_t));
                if rres.clicked {
                    remove = Some(i);
                }
                ax += tw + 52.0;
            }
            if let Some(i) = remove {
                self.pending_attachments.remove(i);
            }
        }
        // selection highlight
        if let Some((a, b)) = self.composer.selection() {
            for line in &layout.lines {
                let s = (line.c0 as usize).max(a);
                let e = (line.c1 as usize).min(b);
                if s >= e && !(a <= line.c0 as usize && b >= line.c1 as usize && line.c1 == line.c0) {
                    continue;
                }
                let x0 = layout.caret_x[s.min(layout.caret_x.len() - 1)];
                let x1 = if e >= line.c1 as usize { line.width + 4.0 } else { layout.caret_x[e.min(layout.caret_x.len() - 1)] };
                self.ui.rect(Rect::new(x + x0, text_top + line.top + 2.0, (x1 - x0).max(3.0), lh - 3.0), ui::with_alpha(pal.soft, 0.28), 2.0);
            }
        }
        // text with bouncy letters
        if self.composer.is_empty() {
            let ph = match self.composer_mode {
                ComposerMode::Reply(_) => "reply to this conversation".to_string(),
                ComposerMode::Edit(_) => "edit message".to_string(),
                ComposerMode::Quote(..) => "add your words to the quote".to_string(),
                ComposerMode::Normal => match self.store.channel(ch) {
                    Some(c) if c.kind.is_dm() => format!("message {}", self.store.dm_title(c)),
                    Some(c) if c.kind == ChannelKind::Announcement => "say something to everyone".to_string(),
                    Some(c) => format!("write something in {}", c.name),
                    None => "write something".to_string(),
                },
            };
            let since = time - self.view_changed_at.max(self.sent_at);
            self.ui.label(&ph, x + 14.0, text_top + 1.0, Style::new(Font::Italic, 14.0 * ts, pal.faint), TextFx::Arrive { t: since - 0.25 });
        }
        let born = self.composer.born.clone();
        let anim_on = motion > 0.0;
        self.ui.text_ex(&layout, x, y_cursor, 1.0, TextFx::None, |g| {
            if !anim_on {
                return None;
            }
            let b = born.get(g.idx as usize).copied().unwrap_or(-100.0);
            let age = time - b;
            if age > 0.7 {
                return None;
            }
            let k = anim::spring_step(age, 24.0, 0.42);
            Some((0.0, (1.0 - k) * 7.0, 0.6 + 0.4 * k, (age * 16.0).clamp(0.0, 1.0)))
        });
        if born.iter().any(|&b| time - b < 0.7) {
            self.ui.wants_frame = true;
        }
        // caret: a calm rhythmic pulse, solid while typing
        if !overlay_open {
            let c = self.composer.cursor.min(layout.caret_x.len().saturating_sub(1));
            let cx = x + layout.caret_x.get(c).copied().unwrap_or(0.0);
            let line = layout.caret_line.get(c).copied().unwrap_or(0) as usize;
            let cy = y_cursor + layout.lines.get(line).map(|l| l.top).unwrap_or(0.0);
            let since = time - self.composer.last_edit;
            let pulse = if since < 0.5 || motion <= 0.0 { 1.0 } else { 0.55 + 0.45 * ((since - 0.5) * std::f32::consts::TAU / 1.15).cos() };
            let cx = if self.composer.is_empty() { x + 2.0 } else { cx + 1.0 };
            self.ui.line(cx, cy + 4.0 * ts, cx, cy + lh - 3.0 * ts, 1.3, ui::with_alpha(pal.ink, pulse));
            self.ui.wants_frame = true;
        }
        y_cursor += lines as f32 * lh;
        // the thin line the text rests on
        let lw = w * (0.45 + 0.55 * focus_k);
        self.ui.line(x, line_y, x + w, line_y, 0.8, ui::with_alpha(pal.faint, 0.9));
        self.ui.line(x, line_y, x + lw, line_y, 1.0, ui::with_alpha(pal.soft, 0.25 + 0.5 * focus_k));
        // attach + send: with something to send, the clip steps aside and a send arrow
        // pops in where it was.
        let can_send = !self.composer.is_empty() || !self.pending_attachments.is_empty();
        let send_k = {
            let dt = self.ui.dt;
            let a = self.ui.anim(ui::id("composer-send-vis"));
            (a.hover.omega, a.hover.zeta) = anim::PLAYFUL;
            a.hover.set(if can_send { 1.0 } else { 0.0 });
            a.hover.update(dt);
            if motion <= 0.0 {
                a.hover.snap(if can_send { 1.0 } else { 0.0 });
            }
            a.hover.pos
        };
        if (send_k - if can_send { 1.0 } else { 0.0 }).abs() > 0.001 {
            self.ui.wants_frame = true;
        }
        let clip_x = x + w - 15.0 - 28.0 * send_k.clamp(0.0, 1.1);
        let aid = ui::id("composer-attach");
        let ares = self.ui.interact(aid, Rect::new(clip_x - 13.0, line_y - 30.0, 26.0, 26.0), CursorIcon::Hand);
        self.ui.icon(Icon::Paperclip, clip_x, line_y - 16.0, 13.0 * ares.scale_quiet(), ui::mix(pal.dim, pal.ink, ares.hover_t));
        if ares.clicked {
            for p in host.pick_files() {
                self.attach_path(&p, host);
            }
        }
        // the emoji: a small seed pod; clicked, it drops and bursts into the spore bloom
        let ex = clip_x - 26.0;
        let eid = ui::id("composer-emoji");
        let eres = self.ui.interact(eid, Rect::new(ex - 12.0, line_y - 30.0, 24.0, 26.0), CursorIcon::Hand);
        {
            let sc = eres.scale_quiet();
            let col = ui::mix(pal.dim, pal.ink, eres.hover_t);
            let (px, py) = (ex, line_y - 16.0);
            if eres.hover_t > 0.01 {
                self.ui.glow(px, py, 14.0, ui::with_alpha(pal.ink, 0.08 * eres.hover_t));
            }
            for j in 0..26 {
                let a = j as f32 * 2.399 + if motion > 0.0 { time * 0.6 * eres.hover_t } else { 0.0 };
                let r = (j as f32 / 26.0).sqrt();
                self.ui.circle(px + a.cos() * r * 4.6 * sc, py + a.sin() * r * 6.0 * sc, 0.62, ui::with_alpha(col, 0.55 + 0.45 * (1.0 - r)));
            }
            // its stem
            for j in 0..4 {
                self.ui.circle(px + j as f32 * 0.5, py - 6.5 * sc - j as f32 * 1.1, 0.5, ui::with_alpha(col, 0.7));
            }
        }
        if eres.clicked {
            self.overlay = super::Overlay::Spore(Box::new(super::expr::Spore::new(super::expr::SporeFor::Composer(ch), (ex, line_y), self.community_of(ch), time)));
        }
        let sx = x + w - 15.0;
        let sy = line_y - 16.0;
        if send_k > 0.01 {
            let sid = ui::id("composer-send");
            let sres = self.ui.interact(sid, Rect::new(sx - 13.0, sy - 14.0, 26.0, 28.0), CursorIcon::Hand);
            let sc = sres.scale() * send_k.max(0.0);
            let bl = sres.bloom();
            if bl > 0.0 {
                self.ui.glow(sx, sy, 22.0, ui::with_alpha(pal.ink, 0.12 * bl));
            }
            self.ui.ring(sx, sy, 10.5 * sc, 1.0, ui::with_alpha(ui::mix(pal.soft, pal.ink, sres.hover_t), send_k.min(1.0) * (0.35 + 0.4 * sres.hover_t)));
            self.ui.icon(Icon::ArrowUp, sx, sy + sres.lift() * 0.0, 11.0 * sc, ui::with_alpha(pal.ink, send_k.min(1.0)));
            if sres.clicked && can_send {
                self.send(ch, host);
            }
        }
        // a single impulse ring when something is sent
        let since_send = time - self.sent_at;
        if motion > 0.0 && since_send < 0.42 {
            let e = anim::ease_out_cubic(since_send / 0.42);
            self.ui.ring(sx, sy, 10.0 + 16.0 * e, 1.0, ui::with_alpha(pal.ink, 0.45 * (1.0 - e)));
            self.ui.wants_frame = true;
        }
        // click in the composer moves the caret
        let crect = Rect::new(x, text_top - 4.0, w - 62.0 - 28.0 * send_k.clamp(0.0, 1.0), line_y - text_top + 6.0);
        let cres = self.ui.interact(ui::id("composer-area"), crect, CursorIcon::Text);
        if cres.pressed {
            self.ui.focus = None;
            let (mx, my) = self.ui.mouse();
            let i = layout.hit(mx - x, my - text_top);
            self.composer.cursor = i;
            if !self.ui.input.mods.shift {
                self.composer.anchor = i;
            }
        } else if cres.down {
            let (mx, my) = self.ui.mouse();
            let i = layout.hit(mx - x, my - text_top);
            self.composer.cursor = i;
        }
        let _ = y_cursor;
    }

    fn attach_path(&mut self, p: &std::path::Path, host: &mut dyn Host) {
        let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let size = std::fs::metadata(p).map(|m| m.len()).unwrap_or(0);
        let ext = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        let is_img = matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "gif" | "bmp" | "webp" | "tif" | "tiff" | "ppm");
        let (mut w, mut h) = (0, 0);
        let mut image = false;
        if is_img {
            if let Some(img) = host.load_image(p) {
                w = img.w;
                h = img.h;
                image = true;
            }
        }
        self.pending_attachments.push(Attachment { name, path: p.to_string_lossy().into_owned(), size, w, h, image, opened: true });
    }

    fn attach_image(&mut self, img: crate::platform::RgbaImage) {
        let _ = std::fs::create_dir_all(&self.media_dir);
        let name = format!("pasted-{}.bmp", now());
        let path = self.media_dir.join(&name);
        let mut rgb = Vec::with_capacity((img.w * img.h * 3) as usize);
        for p in img.px.chunks(4) {
            rgb.extend_from_slice(&p[..3]);
        }
        if crate::image::write_bmp(&path, img.w, img.h, &rgb) {
            let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
            self.pending_attachments.push(Attachment { name, path: path.to_string_lossy().into_owned(), size, w: img.w, h: img.h, image: true, opened: true });
        }
    }

    fn send(&mut self, ch: Id, _host: &mut dyn Host) {
        let text = self.composer.text().trim().to_string();
        let me = self.store.me;
        if let ComposerMode::Edit(id) = self.composer_mode {
            if !text.is_empty() {
                self.store.edit(ch, id, text);
            }
            let d = self.store.draft(ch);
            self.composer.set(&d);
            self.composer_mode = ComposerMode::Normal;
            if let Some(st) = self.chats.get_mut(&ch) {
                st.highlight = Some((id, self.time));
            }
            return;
        }
        if text.is_empty() && self.pending_attachments.is_empty() {
            return;
        }
        // slash commands: /roll, /as, /sticker, and the keepers' own
        if text.starts_with('/') && self.pending_attachments.is_empty() && self.slash(ch, &text) {
            self.composer.clear();
            self.composer_mode = ComposerMode::Normal;
            self.store.set_draft(ch, "");
            self.sent_at = self.time;
            return;
        }
        let reply = if let ComposerMode::Reply(id) = self.composer_mode { Some(id) } else { None };
        let quote = if let ComposerMode::Quote(qc, qm) = self.composer_mode { Some((qc, qm)) } else { None };
        let atts = std::mem::take(&mut self.pending_attachments);
        // the emoji in it fly out of your figure and splat onto the conversation
        let mut flying = super::expr::pictograms_in(&text);
        if let Some(p) = self.community_of(ch) {
            for (i, (name, _)) in self.store.place(p).emoji.iter().enumerate().take(128) {
                if text.contains(&format!(":{name}:")) {
                    flying.push(128 + i as u8);
                }
            }
        }
        let id = self.store.post_ex(ch, me, text, reply, quote, None, atts, now());
        if let Some(tag) = self.persona_tag() {
            if let Some(m) = self.store.channel_mut(ch).and_then(|c| c.messages.iter_mut().find(|m| m.id == id)) {
                m.extra = tag;
            }
        }
        if !flying.is_empty() {
            let (x, w) = self.column();
            let (_, h) = self.logical();
            self.splat(&flying, (x + w * 0.22, h - 175.0));
        }
        self.sent_at = self.time;
        // the figure in the corner gets up for a moment, and a seed of light leaves its
        // chest for this conversation's branch
        self.figure_active();
        self.launch_seed(ch);
        self.composer.clear();
        self.composer_mode = ComposerMode::Normal;
        self.store.set_draft(ch, "");
        let time = self.time;
        if let Some(st) = self.chats.get_mut(&ch) {
            st.arrived(id, time);
            st.scroll.scroll_to(0.0);
            st.new_below = 0;
        }
        self.sim.on_user_post(&self.store, ch, id, time);
        self.fox_watch(ch, id);
        self.weave_on_message(ch, id);
        let (x, w) = self.column();
        let (_, h) = self.logical();
        self.burst(x + w * 0.15, h - 150.0, 26, 1.2);
        let _ = View::Home;
    }
}

pub enum MsgAction {
    Reply(Id),
    Edit(Id),
    Save(Id),
    React(Id, u8),
    Picker(Id, (f32, f32)),
    Menu(Id, (f32, f32)),
    Profile(Id, (f32, f32)),
    Jump(Id),
    Reveal(Id, u16),
    Open(String),
    OpenFile(String),
    View(Id, usize, Rect),
    Delete(Id),
    /// Open the thread under this message.
    Thread(Id),
    /// Quote this message in the next one.
    Quote(Id),
    /// Go to a message in any conversation (a quote that points elsewhere).
    JumpTo(Id, Id),
    /// Delete for me only.
    Hide(Id),
}

pub fn human_size(b: u64) -> String {
    if b < 1024 {
        format!("{b} B")
    } else if b < 1024 * 1024 {
        format!("{:.0} KB", b as f32 / 1024.0)
    } else {
        format!("{:.1} MB", b as f32 / 1048576.0)
    }
}
