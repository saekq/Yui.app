//! Text layout: rich spans, kerning, word wrapping, caret positions and span boxes.

use crate::font::{Font, Fonts};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Style {
    pub font: Font,
    pub size: f32,
    pub color: [f32; 4],
    /// Extra letter spacing in em.
    pub tracking: f32,
    /// Lay glyphs out in fixed-width cells (code).
    pub mono: bool,
}

impl Style {
    pub fn new(font: Font, size: f32, color: [f32; 4]) -> Style {
        Style { font, size, color, tracking: 0.0, mono: false }
    }
    pub fn tracked(mut self, t: f32) -> Style {
        self.tracking = t;
        self
    }
    pub fn mono(mut self) -> Style {
        self.mono = true;
        self
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpanKind {
    Plain,
    Link(u16),
    Mention(u64),
    Spoiler(u16),
    Code,
    Strike,
    Channel(u64),
}

#[derive(Clone, Debug)]
pub struct Span {
    pub text: String,
    pub style: Style,
    pub kind: SpanKind,
}

impl Span {
    pub fn new(text: impl Into<String>, style: Style) -> Span {
        Span { text: text.into(), style, kind: SpanKind::Plain }
    }
    pub fn kind(mut self, k: SpanKind) -> Span {
        self.kind = k;
        self
    }
}

#[derive(Clone, Copy, Debug)]
pub struct PGlyph {
    pub x: f32,
    pub y: f32,
    pub gid: u16,
    pub font: Font,
    pub size: f32,
    pub color: [f32; 4],
    /// Character index in the flattened text.
    pub idx: u32,
    pub span: u16,
    pub adv: f32,
    /// Non-zero when the character is drawn as a stippled pictogram instead of a glyph.
    pub pict: u8,
}

#[derive(Clone, Copy, Debug)]
pub struct Line {
    pub top: f32,
    pub baseline: f32,
    pub height: f32,
    pub width: f32,
    pub g0: usize,
    pub g1: usize,
    pub c0: u32,
    pub c1: u32,
}

#[derive(Clone, Copy, Debug)]
pub struct SpanBox {
    pub span: u16,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

#[derive(Clone, Debug, Default)]
pub struct Layout {
    pub glyphs: Vec<PGlyph>,
    pub lines: Vec<Line>,
    pub boxes: Vec<SpanBox>,
    pub w: f32,
    pub h: f32,
    /// Caret x for each char boundary (len = chars + 1) and its line.
    pub caret_x: Vec<f32>,
    pub caret_line: Vec<u32>,
    pub kinds: Vec<SpanKind>,
    pub line_height: f32,
}

#[derive(Clone, Copy)]
struct Atom {
    ch: char,
    span: u16,
    font: Font,
    size: f32,
    gid: u16,
    adv: f32,
    xoff: f32,
    space: bool,
    brk: bool,
    newline: bool,
    pict: u8,
    color: [f32; 4],
}

/// Map common emoji to Yui's stippled pictograms (drawn as particles, not font glyphs).
pub fn pictogram_for(c: char) -> u8 {
    match c {
        '\u{2764}' | '\u{2665}' | '\u{1F49C}' | '\u{1F5A4}' | '\u{1F90D}' => 1,                // heart
        '\u{2B50}' | '\u{2605}' | '\u{1F31F}' => 2,                                            // star
        '\u{1F642}' | '\u{1F60A}' | '\u{263A}' | '\u{1F600}' | '\u{1F604}' | '\u{1F60C}' => 3, // smile
        '\u{1F525}' => 4,                                                                      // flame
        '\u{2728}' => 5,                                                                       // sparkle
        '\u{1F440}' => 6,                                                                      // eyes
        '\u{1F44D}' => 7,                                                                      // plus one
        '\u{1F602}' | '\u{1F923}' | '\u{1F606}' => 8,                                          // laugh
        '\u{1F389}' | '\u{1F38A}' => 9,                                                        // party
        '\u{2705}' | '\u{2714}' | '\u{2713}' => 10,                                            // check
        '\u{1F33F}' | '\u{1F331}' | '\u{1F343}' | '\u{1F338}' | '\u{1F33C}' => 11,             // sprout
        '\u{1F319}' | '\u{263E}' => 12,                                                        // moon
        '\u{1F480}' | '\u{2620}' => 13,                                                        // skull
        // a place's own emoji, put in as private use characters (see app/expr.rs)
        '\u{E000}'..='\u{E07F}' => 128 + (c as u32 - 0xE000) as u8,
        _ => 0,
    }
}

pub fn measure(fonts: &mut Fonts, style: Style, text: &str) -> f32 {
    let mut w = 0.0;
    let mut prev: Option<u16> = None;
    let track = style.tracking * style.size;
    let cell = if style.mono { mono_cell(fonts, style) } else { 0.0 };
    for ch in text.chars() {
        if ch == '\n' {
            break;
        }
        let g = fonts.gid(style.font, ch);
        if style.mono {
            w += cell;
            continue;
        }
        if let Some(p) = prev {
            w += fonts.kern(style.font, p, g, style.size);
        }
        let adv = if g == 0 && pictogram_for(ch) != 0 { style.size * 1.15 } else { fonts.advance(style.font, g, style.size) };
        w += adv + track;
        prev = Some(g);
    }
    w
}

fn mono_cell(fonts: &mut Fonts, style: Style) -> f32 {
    let g = fonts.gid(style.font, '0');
    fonts.advance(style.font, g, style.size) * 1.02
}

pub fn layout(fonts: &mut Fonts, spans: &[Span], max_w: f32, line_height: f32) -> Layout {
    let mut atoms: Vec<Atom> = Vec::new();
    let mut base_size: f32 = 0.0;
    for (si, sp) in spans.iter().enumerate() {
        let st = sp.style;
        base_size = base_size.max(st.size);
        let track = st.tracking * st.size;
        let cell = if st.mono { mono_cell(fonts, st) } else { 0.0 };
        for ch in sp.text.chars() {
            let newline = ch == '\n';
            let space = ch == ' ' || ch == '\t';
            let ch2 = if ch == '\t' { ' ' } else { ch };
            let gid = if newline { 0 } else { fonts.gid(st.font, ch2) };
            let pict = if gid == 0 && !newline { pictogram_for(ch2) } else { 0 };
            let natural = if newline {
                0.0
            } else if pict != 0 {
                st.size * 1.15
            } else {
                fonts.advance(st.font, gid, st.size)
            };
            let (adv, xoff) = if st.mono && !newline { (cell, (cell - natural) * 0.5) } else { (natural + if newline { 0.0 } else { track }, 0.0) };
            let brk = space || matches!(ch, '-' | '/' | ',' | ';' | ':' | '?' | '!' | '.');
            atoms.push(Atom { ch, span: si as u16, font: st.font, size: st.size, gid, adv, xoff, space, brk, newline, pict, color: st.color });
        }
    }
    // Kerning between neighbours that share font and size.
    for i in 1..atoms.len() {
        let (a, b) = (atoms[i - 1], atoms[i]);
        if a.font == b.font && a.size == b.size && !a.newline && !b.newline && a.pict == 0 && b.pict == 0 {
            let st = &spans[a.span as usize].style;
            if !st.mono {
                atoms[i - 1].adv += fonts.kern(a.font, a.gid, b.gid, a.size);
            }
        }
    }
    if base_size <= 0.0 {
        base_size = 14.0;
    }
    let lh = if line_height > 0.0 { line_height } else { base_size * 1.45 };
    let (asc, desc, _) = fonts.metrics(Font::Regular, base_size);
    let baseline_off = ((lh - (asc + desc)) * 0.5 + asc).round();

    // Line breaking.
    let n = atoms.len();
    let mut ranges: Vec<(usize, usize, usize)> = Vec::new(); // (start, end_exclusive_visible, end_consumed)
    let mut ls = 0usize;
    let mut x = 0.0f32;
    let mut last_brk: Option<usize> = None;
    let mut i = 0usize;
    while i < n {
        let a = atoms[i];
        if a.newline {
            ranges.push((ls, i, i + 1));
            ls = i + 1;
            x = 0.0;
            last_brk = None;
            i += 1;
            continue;
        }
        if !a.space && x + a.adv > max_w && i > ls {
            if let Some(b) = last_brk.filter(|&b| b >= ls && b + 1 > ls && b < i) {
                // Break after `b`; trailing spaces are consumed but not counted.
                let mut vis_end = b + 1;
                while vis_end > ls && atoms[vis_end - 1].space {
                    vis_end -= 1;
                }
                ranges.push((ls, vis_end, b + 1));
                ls = b + 1;
            } else {
                ranges.push((ls, i, i));
                ls = i;
            }
            while ls < n && atoms[ls].space && ls < i {
                // Swallow leading spaces of the wrapped line.
                let (s, v, _) = ranges.pop().unwrap();
                ranges.push((s, v, ls + 1));
                ls += 1;
            }
            last_brk = None;
            x = atoms[ls..i].iter().map(|a| a.adv).sum();
            for (k, at) in atoms.iter().enumerate().take(i).skip(ls) {
                if at.brk {
                    last_brk = Some(k);
                }
            }
            continue;
        }
        x += a.adv;
        if a.brk {
            last_brk = Some(i);
        }
        i += 1;
    }
    ranges.push((ls, n, n));

    let mut out = Layout { line_height: lh, ..Default::default() };
    out.caret_x = vec![0.0; n + 1];
    out.caret_line = vec![0; n + 1];
    out.kinds = spans.iter().map(|s| s.kind).collect();
    let mut top = 0.0f32;
    for (li, &(s, e, consumed)) in ranges.iter().enumerate() {
        let baseline = top + baseline_off;
        let g0 = out.glyphs.len();
        let mut x = 0.0f32;
        let mut run: Option<(u16, f32)> = None;
        for k in s..consumed.max(e) {
            let a = atoms[k];
            out.caret_x[k] = x;
            out.caret_line[k] = li as u32;
            if k < e {
                if !a.space && !a.newline {
                    out.glyphs.push(PGlyph { x: x + a.xoff, y: baseline, gid: a.gid, font: a.font, size: a.size, color: a.color, idx: k as u32, span: a.span, adv: a.adv, pict: a.pict });
                }
                match run {
                    Some((sp, x0)) if sp != a.span => {
                        out.boxes.push(SpanBox { span: sp, x: x0, y: top, w: x - x0, h: lh });
                        run = Some((a.span, x));
                    }
                    None => run = Some((a.span, x)),
                    _ => {}
                }
                x += a.adv;
            }
        }
        if let Some((sp, x0)) = run {
            out.boxes.push(SpanBox { span: sp, x: x0, y: top, w: x - x0, h: lh });
        }
        let end_idx = consumed.max(e);
        if end_idx <= n {
            out.caret_x[end_idx.min(n)] = x;
            out.caret_line[end_idx.min(n)] = li as u32;
        }
        // Caret positions for consumed trailing spaces stay at line end.
        for k in e..consumed {
            out.caret_x[k] = x;
            out.caret_line[k] = li as u32;
        }
        out.lines.push(Line { top, baseline, height: lh, width: x, g0, g1: out.glyphs.len(), c0: s as u32, c1: consumed as u32 });
        out.w = out.w.max(x);
        top += lh;
        let _ = atoms.get(s).map(|a| a.ch);
    }
    // Final caret after the last char belongs to the last line.
    if let Some(last) = out.lines.last() {
        if n > 0 && atoms[n - 1].newline {
            out.caret_x[n] = 0.0;
            out.caret_line[n] = (out.lines.len() - 1) as u32;
        } else {
            out.caret_x[n] = last.width;
            out.caret_line[n] = (out.lines.len() - 1) as u32;
        }
    }
    out.h = top;
    out
}

pub fn layout_plain(fonts: &mut Fonts, text: &str, style: Style, max_w: f32, line_height: f32) -> Layout {
    layout(fonts, &[Span::new(text, style)], max_w, line_height)
}

impl Layout {
    /// Character index nearest to a point (layout-local coordinates).
    pub fn hit(&self, x: f32, y: f32) -> usize {
        if self.lines.is_empty() {
            return 0;
        }
        let li = ((y / self.line_height).floor().max(0.0) as usize).min(self.lines.len() - 1);
        let line = self.lines[li];
        let mut best = line.c0 as usize;
        let mut best_d = f32::MAX;
        let end = (line.c1 as usize).min(self.caret_x.len() - 1);
        for i in line.c0 as usize..=end {
            if self.caret_line[i] as usize != li {
                continue;
            }
            let d = (self.caret_x[i] - x).abs();
            if d < best_d {
                best_d = d;
                best = i;
            }
        }
        best
    }

    pub fn span_at(&self, x: f32, y: f32) -> Option<u16> {
        self.boxes.iter().find(|b| x >= b.x && x <= b.x + b.w && y >= b.y && y <= b.y + b.h).map(|b| b.span)
    }
}
