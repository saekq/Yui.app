//! TrueType font engine: parses cmap/glyf/hmtx/GPOS, rasterizes outlines with exact
//! area coverage (anti-aliased), and packs glyph bitmaps into a single atlas texture.
//!
//! Yui ships the Supreme family (assets/fonts). Only glyf-outline fonts are supported.

use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Font {
    Regular = 0,
    Medium = 1,
    Bold = 2,
    Italic = 3,
    Light = 4,
}

pub const FONT_COUNT: usize = 5;

/// The regular face's file (the web tether serves it to the phone page, so it reads in
/// the same type).
pub fn regular_file() -> &'static [u8] {
    FONT_FILES[0]
}

static FONT_FILES: [&[u8]; FONT_COUNT] = [
    include_bytes!("../assets/fonts/Supreme-Regular.ttf"),
    include_bytes!("../assets/fonts/Supreme-Medium.ttf"),
    include_bytes!("../assets/fonts/Supreme-Bold.ttf"),
    include_bytes!("../assets/fonts/Supreme-Italic.ttf"),
    include_bytes!("../assets/fonts/Supreme-Light.ttf"),
];

// ---------------------------------------------------------------------------------
// Binary reading helpers
// ---------------------------------------------------------------------------------

#[inline]
fn u16be(d: &[u8], o: usize) -> u16 {
    if o + 2 > d.len() {
        return 0;
    }
    u16::from_be_bytes([d[o], d[o + 1]])
}
#[inline]
fn i16be(d: &[u8], o: usize) -> i16 {
    u16be(d, o) as i16
}
#[inline]
fn u32be(d: &[u8], o: usize) -> u32 {
    if o + 4 > d.len() {
        return 0;
    }
    u32::from_be_bytes([d[o], d[o + 1], d[o + 2], d[o + 3]])
}

#[derive(Clone, Copy, Debug)]
pub struct Pt {
    pub x: f32,
    pub y: f32,
}

#[derive(Clone, Copy, Debug)]
pub enum Seg {
    Line(Pt, Pt),
    Quad(Pt, Pt, Pt),
}

#[derive(Clone, Copy, Default, Debug)]
struct PairSub {
    format: u16,
    offset: usize,
    coverage: usize,
    vf1: u16,
    vf2: u16,
    // format 2
    classdef1: usize,
    classdef2: usize,
    class2_count: u16,
}

pub struct Face {
    data: &'static [u8],
    pub upem: f32,
    pub ascent: f32,
    pub descent: f32,
    pub line_gap: f32,
    pub cap_height: f32,
    pub x_height: f32,
    num_glyphs: u16,
    loca: usize,
    loca_long: bool,
    glyf: usize,
    hmtx: usize,
    num_hmetrics: u16,
    cmap_sub: usize,
    cmap_format: u16,
    pair_subs: Vec<PairSub>,
    kern_cache: HashMap<u32, i16>,
    cmap_cache: HashMap<char, u16>,
}

impl Face {
    pub fn parse(data: &'static [u8]) -> Option<Face> {
        let num_tables = u16be(data, 4) as usize;
        let mut tables: HashMap<[u8; 4], usize> = HashMap::new();
        for i in 0..num_tables {
            let r = 12 + 16 * i;
            let mut tag = [0u8; 4];
            tag.copy_from_slice(data.get(r..r + 4)?);
            tables.insert(tag, u32be(data, r + 8) as usize);
        }
        let head = *tables.get(b"head")?;
        let hhea = *tables.get(b"hhea")?;
        let maxp = *tables.get(b"maxp")?;
        let cmap = *tables.get(b"cmap")?;
        let loca = *tables.get(b"loca")?;
        let glyf = *tables.get(b"glyf")?;
        let hmtx = *tables.get(b"hmtx")?;
        let upem = u16be(data, head + 18) as f32;
        let loca_long = i16be(data, head + 50) != 0;
        let mut ascent = i16be(data, hhea + 4) as f32;
        let mut descent = i16be(data, hhea + 6) as f32;
        let mut line_gap = i16be(data, hhea + 8) as f32;
        let num_hmetrics = u16be(data, hhea + 34);
        let num_glyphs = u16be(data, maxp + 4);
        let (mut cap_height, mut x_height) = (upem * 0.7, upem * 0.5);
        if let Some(&os2) = tables.get(b"OS/2") {
            let version = u16be(data, os2);
            let ta = i16be(data, os2 + 68) as f32;
            let td = i16be(data, os2 + 70) as f32;
            let tg = i16be(data, os2 + 72) as f32;
            if ta > 0.0 && (u16be(data, os2 + 62) & (1 << 7)) != 0 {
                ascent = ta;
                descent = td;
                line_gap = tg;
            }
            if version >= 2 {
                x_height = i16be(data, os2 + 86) as f32;
                cap_height = i16be(data, os2 + 88) as f32;
            }
        }
        // Pick the best Unicode cmap subtable: (3,10) fmt 12 > (0,*) fmt 12 > (3,1) fmt 4 > (0,*) fmt 4.
        let n = u16be(data, cmap + 2) as usize;
        let mut best: Option<(u32, usize, u16)> = None;
        for i in 0..n {
            let r = cmap + 4 + 8 * i;
            let pid = u16be(data, r);
            let eid = u16be(data, r + 2);
            let off = cmap + u32be(data, r + 4) as usize;
            let fmt = u16be(data, off);
            let score = match (pid, eid, fmt) {
                (3, 10, 12) => 4,
                (0, _, 12) => 3,
                (3, 1, 4) => 2,
                (0, _, 4) => 1,
                _ => 0,
            };
            if score > 0 && best.map_or(true, |b| score > b.0) {
                best = Some((score, off, fmt));
            }
        }
        let (_, cmap_sub, cmap_format) = best?;
        let mut face = Face {
            data,
            upem,
            ascent,
            descent,
            line_gap,
            cap_height,
            x_height,
            num_glyphs,
            loca,
            loca_long,
            glyf,
            hmtx,
            num_hmetrics,
            cmap_sub,
            cmap_format,
            pair_subs: Vec::new(),
            kern_cache: HashMap::new(),
            cmap_cache: HashMap::new(),
        };
        if let Some(&gpos) = tables.get(b"GPOS") {
            face.parse_gpos_kern(gpos);
        }
        Some(face)
    }

    fn parse_gpos_kern(&mut self, gpos: usize) {
        let d = self.data;
        let feature_list = gpos + u16be(d, gpos + 6) as usize;
        let lookup_list = gpos + u16be(d, gpos + 8) as usize;
        let mut lookups: Vec<u16> = Vec::new();
        let fcount = u16be(d, feature_list) as usize;
        for i in 0..fcount {
            let r = feature_list + 2 + 6 * i;
            if &d[r..r + 4] == b"kern" {
                let feat = feature_list + u16be(d, r + 4) as usize;
                let lc = u16be(d, feat + 2) as usize;
                for j in 0..lc {
                    let li = u16be(d, feat + 4 + 2 * j);
                    if !lookups.contains(&li) {
                        lookups.push(li);
                    }
                }
            }
        }
        lookups.sort_unstable();
        let lcount = u16be(d, lookup_list);
        for li in lookups {
            if li >= lcount {
                continue;
            }
            let lookup = lookup_list + u16be(d, lookup_list + 2 + 2 * li as usize) as usize;
            let ltype = u16be(d, lookup);
            let sub_count = u16be(d, lookup + 4) as usize;
            for s in 0..sub_count {
                let mut sub = lookup + u16be(d, lookup + 6 + 2 * s) as usize;
                let mut ty = ltype;
                if ty == 9 {
                    ty = u16be(d, sub + 2);
                    sub += u32be(d, sub + 4) as usize;
                }
                if ty != 2 {
                    continue;
                }
                let format = u16be(d, sub);
                let mut ps = PairSub { format, offset: sub, coverage: sub + u16be(d, sub + 2) as usize, vf1: u16be(d, sub + 4), vf2: u16be(d, sub + 6), ..Default::default() };
                if format == 2 {
                    ps.classdef1 = sub + u16be(d, sub + 8) as usize;
                    ps.classdef2 = sub + u16be(d, sub + 10) as usize;
                    ps.class2_count = u16be(d, sub + 14);
                } else if format != 1 {
                    continue;
                }
                self.pair_subs.push(ps);
            }
        }
    }

    fn coverage_index(&self, cov: usize, g: u16) -> Option<usize> {
        let d = self.data;
        match u16be(d, cov) {
            1 => {
                let n = u16be(d, cov + 2) as usize;
                let (mut lo, mut hi) = (0usize, n);
                while lo < hi {
                    let mid = (lo + hi) / 2;
                    let v = u16be(d, cov + 4 + 2 * mid);
                    if v == g {
                        return Some(mid);
                    } else if v < g {
                        lo = mid + 1;
                    } else {
                        hi = mid;
                    }
                }
                None
            }
            2 => {
                let n = u16be(d, cov + 2) as usize;
                let (mut lo, mut hi) = (0usize, n);
                while lo < hi {
                    let mid = (lo + hi) / 2;
                    let r = cov + 4 + 6 * mid;
                    let (s, e) = (u16be(d, r), u16be(d, r + 2));
                    if g < s {
                        hi = mid;
                    } else if g > e {
                        lo = mid + 1;
                    } else {
                        return Some(u16be(d, r + 4) as usize + (g - s) as usize);
                    }
                }
                None
            }
            _ => None,
        }
    }

    fn class_of(&self, cd: usize, g: u16) -> u16 {
        let d = self.data;
        match u16be(d, cd) {
            1 => {
                let start = u16be(d, cd + 2);
                let n = u16be(d, cd + 4);
                if g >= start && g < start + n {
                    u16be(d, cd + 6 + 2 * (g - start) as usize)
                } else {
                    0
                }
            }
            2 => {
                let n = u16be(d, cd + 2) as usize;
                let (mut lo, mut hi) = (0usize, n);
                while lo < hi {
                    let mid = (lo + hi) / 2;
                    let r = cd + 4 + 6 * mid;
                    let (s, e) = (u16be(d, r), u16be(d, r + 2));
                    if g < s {
                        hi = mid;
                    } else if g > e {
                        lo = mid + 1;
                    } else {
                        return u16be(d, r + 4);
                    }
                }
                0
            }
            _ => 0,
        }
    }

    fn value_size(vf: u16) -> usize {
        2 * vf.count_ones() as usize
    }

    /// X advance stored in a value record, if the record has one.
    fn x_advance(&self, rec: usize, vf: u16) -> i16 {
        if vf & 0x4 == 0 {
            return 0;
        }
        let skip = (vf & 0x3).count_ones() as usize * 2;
        i16be(self.data, rec + skip)
    }

    /// Pair kerning in font units (GPOS PairPos).
    pub fn kern(&mut self, a: u16, b: u16) -> i16 {
        if self.pair_subs.is_empty() {
            return 0;
        }
        let key = ((a as u32) << 16) | b as u32;
        if let Some(&v) = self.kern_cache.get(&key) {
            return v;
        }
        let d = self.data;
        let mut result = 0i16;
        for ps in &self.pair_subs {
            let Some(ci) = self.coverage_index(ps.coverage, a) else { continue };
            let s1 = Self::value_size(ps.vf1);
            let s2 = Self::value_size(ps.vf2);
            if ps.format == 1 {
                let set = ps.offset + u16be(d, ps.offset + 10 + 2 * ci) as usize;
                let n = u16be(d, set) as usize;
                let rec = 2 + s1 + s2;
                let (mut lo, mut hi) = (0usize, n);
                let mut found = None;
                while lo < hi {
                    let mid = (lo + hi) / 2;
                    let r = set + 2 + rec * mid;
                    let g = u16be(d, r);
                    if g == b {
                        found = Some(r + 2);
                        break;
                    } else if g < b {
                        lo = mid + 1;
                    } else {
                        hi = mid;
                    }
                }
                if let Some(r) = found {
                    result = self.x_advance(r, ps.vf1);
                    break;
                }
            } else {
                let c1 = self.class_of(ps.classdef1, a) as usize;
                let c2 = self.class_of(ps.classdef2, b) as usize;
                let rec = s1 + s2;
                let r = ps.offset + 16 + (c1 * ps.class2_count as usize + c2) * rec;
                result = self.x_advance(r, ps.vf1);
                break;
            }
        }
        self.kern_cache.insert(key, result);
        result
    }

    pub fn glyph_index(&mut self, c: char) -> u16 {
        if let Some(&g) = self.cmap_cache.get(&c) {
            return g;
        }
        let g = self.lookup_cmap(c as u32);
        self.cmap_cache.insert(c, g);
        g
    }

    fn lookup_cmap(&self, cp: u32) -> u16 {
        let d = self.data;
        let t = self.cmap_sub;
        match self.cmap_format {
            4 => {
                if cp > 0xffff {
                    return 0;
                }
                let cp = cp as u16;
                let seg_x2 = u16be(d, t + 6) as usize;
                let segs = seg_x2 / 2;
                let ends = t + 14;
                let starts = ends + seg_x2 + 2;
                let deltas = starts + seg_x2;
                let ranges = deltas + seg_x2;
                let (mut lo, mut hi) = (0usize, segs);
                while lo < hi {
                    let mid = (lo + hi) / 2;
                    if u16be(d, ends + 2 * mid) < cp {
                        lo = mid + 1;
                    } else {
                        hi = mid;
                    }
                }
                if lo >= segs {
                    return 0;
                }
                let start = u16be(d, starts + 2 * lo);
                if cp < start {
                    return 0;
                }
                let delta = u16be(d, deltas + 2 * lo);
                let ro = u16be(d, ranges + 2 * lo);
                if ro == 0 {
                    cp.wrapping_add(delta)
                } else {
                    let addr = ranges + 2 * lo + ro as usize + 2 * (cp - start) as usize;
                    let g = u16be(d, addr);
                    if g == 0 {
                        0
                    } else {
                        g.wrapping_add(delta)
                    }
                }
            }
            12 => {
                let n = u32be(d, t + 12) as usize;
                let (mut lo, mut hi) = (0usize, n);
                while lo < hi {
                    let mid = (lo + hi) / 2;
                    let r = t + 16 + 12 * mid;
                    let (s, e) = (u32be(d, r), u32be(d, r + 4));
                    if cp < s {
                        hi = mid;
                    } else if cp > e {
                        lo = mid + 1;
                    } else {
                        return (u32be(d, r + 8) + (cp - s)) as u16;
                    }
                }
                0
            }
            _ => 0,
        }
    }

    pub fn advance(&self, g: u16) -> f32 {
        let i = if g < self.num_hmetrics { g } else { self.num_hmetrics.saturating_sub(1) };
        u16be(self.data, self.hmtx + 4 * i as usize) as f32
    }

    fn glyph_range(&self, g: u16) -> Option<(usize, usize)> {
        if g >= self.num_glyphs {
            return None;
        }
        let (a, b) = if self.loca_long {
            (u32be(self.data, self.loca + 4 * g as usize) as usize, u32be(self.data, self.loca + 4 * g as usize + 4) as usize)
        } else {
            (u16be(self.data, self.loca + 2 * g as usize) as usize * 2, u16be(self.data, self.loca + 2 * g as usize + 2) as usize * 2)
        };
        if b <= a {
            None
        } else {
            Some((self.glyf + a, self.glyf + b))
        }
    }

    /// Glyph bounding box in font units (xmin, ymin, xmax, ymax).
    pub fn bbox(&self, g: u16) -> Option<(f32, f32, f32, f32)> {
        let (o, _) = self.glyph_range(g)?;
        let d = self.data;
        Some((i16be(d, o + 2) as f32, i16be(d, o + 4) as f32, i16be(d, o + 6) as f32, i16be(d, o + 8) as f32))
    }

    /// Outline segments in font units (y up).
    pub fn outline(&self, g: u16, out: &mut Vec<Seg>) {
        self.outline_rec(g, [1.0, 0.0, 0.0, 1.0, 0.0, 0.0], out, 0);
    }

    fn outline_rec(&self, g: u16, m: [f32; 6], out: &mut Vec<Seg>, depth: u32) {
        if depth > 8 {
            return;
        }
        let Some((o, end)) = self.glyph_range(g) else { return };
        let d = self.data;
        let nc = i16be(d, o);
        let tf = |x: f32, y: f32| Pt { x: m[0] * x + m[2] * y + m[4], y: m[1] * x + m[3] * y + m[5] };
        if nc >= 0 {
            let nc = nc as usize;
            let mut ends = Vec::with_capacity(nc);
            for i in 0..nc {
                ends.push(u16be(d, o + 10 + 2 * i) as usize);
            }
            let npts = ends.last().map_or(0, |e| e + 1);
            let ins_len = u16be(d, o + 10 + 2 * nc) as usize;
            let mut p = o + 12 + 2 * nc + ins_len;
            let mut flags = Vec::with_capacity(npts);
            while flags.len() < npts && p < end {
                let f = d[p];
                p += 1;
                flags.push(f);
                if f & 8 != 0 && p < end {
                    let r = d[p];
                    p += 1;
                    for _ in 0..r {
                        flags.push(f);
                    }
                }
            }
            flags.truncate(npts);
            let mut xs = Vec::with_capacity(npts);
            let mut v = 0i32;
            for &f in &flags {
                if f & 2 != 0 {
                    let dx = d.get(p).copied().unwrap_or(0) as i32;
                    p += 1;
                    v += if f & 16 != 0 { dx } else { -dx };
                } else if f & 16 == 0 {
                    v += i16be(d, p) as i32;
                    p += 2;
                }
                xs.push(v);
            }
            let mut ys = Vec::with_capacity(npts);
            v = 0;
            for &f in &flags {
                if f & 4 != 0 {
                    let dy = d.get(p).copied().unwrap_or(0) as i32;
                    p += 1;
                    v += if f & 32 != 0 { dy } else { -dy };
                } else if f & 32 == 0 {
                    v += i16be(d, p) as i32;
                    p += 2;
                }
                ys.push(v);
            }
            let mut start = 0usize;
            for &e in &ends {
                if e >= npts || e < start {
                    break;
                }
                let pts: Vec<(Pt, bool)> = (start..=e).map(|i| (tf(xs[i] as f32, ys[i] as f32), flags[i] & 1 != 0)).collect();
                start = e + 1;
                Self::emit_contour(&pts, out);
            }
        } else {
            // Composite glyph.
            let mut p = o + 10;
            loop {
                let flags = u16be(d, p);
                let gi = u16be(d, p + 2);
                p += 4;
                let (dx, dy);
                if flags & 1 != 0 {
                    dx = i16be(d, p) as f32;
                    dy = i16be(d, p + 2) as f32;
                    p += 4;
                } else {
                    dx = d[p] as i8 as f32;
                    dy = d[p + 1] as i8 as f32;
                    p += 2;
                }
                let f2 = |o: usize| i16be(d, o) as f32 / 16384.0;
                let (mut a, mut b, mut c, mut e) = (1.0, 0.0, 0.0, 1.0);
                if flags & 8 != 0 {
                    a = f2(p);
                    e = a;
                    p += 2;
                } else if flags & 0x40 != 0 {
                    a = f2(p);
                    e = f2(p + 2);
                    p += 4;
                } else if flags & 0x80 != 0 {
                    a = f2(p);
                    b = f2(p + 2);
                    c = f2(p + 4);
                    e = f2(p + 6);
                    p += 8;
                }
                let (tx, ty) = if flags & 2 != 0 { (dx, dy) } else { (0.0, 0.0) };
                // child matrix then parent matrix
                let cm = [a, b, c, e, tx, ty];
                let mm = [
                    m[0] * cm[0] + m[2] * cm[1],
                    m[1] * cm[0] + m[3] * cm[1],
                    m[0] * cm[2] + m[2] * cm[3],
                    m[1] * cm[2] + m[3] * cm[3],
                    m[0] * cm[4] + m[2] * cm[5] + m[4],
                    m[1] * cm[4] + m[3] * cm[5] + m[5],
                ];
                self.outline_rec(gi, mm, out, depth + 1);
                if flags & 0x20 == 0 {
                    break;
                }
            }
        }
    }

    fn emit_contour(pts: &[(Pt, bool)], out: &mut Vec<Seg>) {
        let n = pts.len();
        if n < 2 {
            return;
        }
        let mid = |a: Pt, b: Pt| Pt { x: (a.x + b.x) * 0.5, y: (a.y + b.y) * 0.5 };
        // Find a starting on-curve point (or synthesize one).
        let first_on = pts.iter().position(|p| p.1);
        let (start, start_idx) = match first_on {
            Some(i) => (pts[i].0, i),
            None => (mid(pts[0].0, pts[1].0), 0),
        };
        let mut cur = start;
        let mut ctrl: Option<Pt> = None;
        for k in 1..=n {
            let (p, on) = pts[(start_idx + k) % n];
            if first_on.is_none() && k == n {
                // close back to synthesized start
                if let Some(c) = ctrl {
                    out.push(Seg::Quad(cur, c, start));
                } else {
                    out.push(Seg::Line(cur, start));
                }
                return;
            }
            if on {
                match ctrl.take() {
                    Some(c) => out.push(Seg::Quad(cur, c, p)),
                    None => out.push(Seg::Line(cur, p)),
                }
                cur = p;
            } else {
                if let Some(c) = ctrl {
                    let m = mid(c, p);
                    out.push(Seg::Quad(cur, c, m));
                    cur = m;
                }
                ctrl = Some(p);
            }
        }
        if let Some(c) = ctrl {
            out.push(Seg::Quad(cur, c, start));
        } else if (cur.x - start.x).abs() > 1e-4 || (cur.y - start.y).abs() > 1e-4 {
            out.push(Seg::Line(cur, start));
        }
    }
}

// ---------------------------------------------------------------------------------
// Rasterizer (signed-area accumulation, exact coverage)
// ---------------------------------------------------------------------------------

pub struct Raster {
    w: usize,
    h: usize,
    stride: usize,
    acc: Vec<f32>,
}

impl Raster {
    pub fn new(w: usize, h: usize) -> Raster {
        let stride = w + 2;
        Raster { w, h, stride, acc: vec![0.0; stride * h + 4] }
    }

    pub fn line(&mut self, p0: Pt, p1: Pt) {
        if (p0.y - p1.y).abs() < 1e-6 {
            return;
        }
        let (dir, p0, p1) = if p0.y < p1.y { (1.0f32, p0, p1) } else { (-1.0f32, p1, p0) };
        let dxdy = (p1.x - p0.x) / (p1.y - p0.y);
        let mut x = p0.x;
        let y0 = p0.y.max(0.0) as usize;
        if p0.y < 0.0 {
            x -= p0.y * dxdy;
        }
        let ymax = (p1.y.ceil() as usize).min(self.h);
        for y in y0..ymax {
            let ls = y * self.stride;
            let dy = ((y + 1) as f32).min(p1.y) - (y as f32).max(p0.y);
            let xnext = x + dxdy * dy;
            let d = dy * dir;
            let (x0, x1) = if x < xnext { (x, xnext) } else { (xnext, x) };
            let x0 = x0.max(0.0);
            let x1 = x1.max(0.0).min(self.w as f32);
            let x0floor = x0.floor();
            let x0i = x0floor as usize;
            let x1ceil = x1.ceil();
            let x1i = x1ceil as usize;
            if x1i <= x0i + 1 {
                // where the segment crosses this pixel, as a fraction of it (the
                // midpoint, not the sum, is what gets clamped into the bitmap)
                let xmf = ((0.5 * (x + xnext)).clamp(0.0, self.w as f32) - x0floor).clamp(0.0, 1.0);
                self.acc[ls + x0i] += d - d * xmf;
                self.acc[ls + x0i + 1] += d * xmf;
            } else {
                let s = (x1 - x0).recip();
                let x0f = x0 - x0floor;
                let a0 = 0.5 * s * (1.0 - x0f) * (1.0 - x0f);
                let x1f = x1 - x1ceil + 1.0;
                let am = 0.5 * s * x1f * x1f;
                self.acc[ls + x0i] += d * a0;
                if x1i == x0i + 2 {
                    self.acc[ls + x0i + 1] += d * (1.0 - a0 - am);
                } else {
                    let a1 = s * (1.5 - x0f);
                    self.acc[ls + x0i + 1] += d * (a1 - a0);
                    for xi in x0i + 2..x1i - 1 {
                        self.acc[ls + xi] += d * s;
                    }
                    let a2 = a1 + (x1i - x0i - 3) as f32 * s;
                    self.acc[ls + x1i - 1] += d * (1.0 - a2 - am);
                }
                self.acc[ls + x1i] += d * am;
            }
            x = xnext;
        }
    }

    pub fn quad(&mut self, p0: Pt, p1: Pt, p2: Pt) {
        let ddx = p0.x - 2.0 * p1.x + p2.x;
        let ddy = p0.y - 2.0 * p1.y + p2.y;
        let dd = (ddx * ddx + ddy * ddy).sqrt();
        let n = (1 + (dd * 3.0).sqrt() as usize).min(24);
        let mut prev = p0;
        for i in 1..=n {
            let t = i as f32 / n as f32;
            let mt = 1.0 - t;
            let p = Pt { x: mt * mt * p0.x + 2.0 * mt * t * p1.x + t * t * p2.x, y: mt * mt * p0.y + 2.0 * mt * t * p1.y + t * t * p2.y };
            self.line(prev, p);
            prev = p;
        }
    }

    /// Resolve coverage into an 8-bit alpha bitmap (w*h).
    pub fn finish(&self) -> Vec<u8> {
        let mut out = vec![0u8; self.w * self.h];
        let mut acc = 0.0f32;
        for y in 0..self.h {
            for x in 0..self.stride {
                acc += self.acc[y * self.stride + x];
                if x < self.w {
                    let a = acc.abs().min(1.0);
                    out[y * self.w + x] = (a * 255.0 + 0.5) as u8;
                }
            }
        }
        out
    }
}

// ---------------------------------------------------------------------------------
// Atlas + glyph cache
// ---------------------------------------------------------------------------------

pub const ATLAS_SIZE: u32 = 2048;

pub struct Atlas {
    pub size: u32,
    pub data: Vec<u8>,
    x: u32,
    y: u32,
    row_h: u32,
    /// Dirty row range [y0, y1) that needs uploading.
    pub dirty: Option<(u32, u32)>,
    pub generation: u32,
}

impl Atlas {
    fn new(size: u32) -> Atlas {
        Atlas { size, data: vec![0; (size * size) as usize], x: 1, y: 1, row_h: 0, dirty: None, generation: 0 }
    }

    fn alloc(&mut self, w: u32, h: u32) -> Option<(u32, u32)> {
        if w + 2 > self.size {
            return None;
        }
        if self.x + w + 1 > self.size {
            self.x = 1;
            self.y += self.row_h + 1;
            self.row_h = 0;
        }
        if self.y + h + 1 > self.size {
            return None;
        }
        let p = (self.x, self.y);
        self.x += w + 1;
        self.row_h = self.row_h.max(h);
        Some(p)
    }

    fn clear(&mut self) {
        self.data.iter_mut().for_each(|b| *b = 0);
        self.x = 1;
        self.y = 1;
        self.row_h = 0;
        self.dirty = Some((0, self.size));
        self.generation += 1;
    }

    fn blit(&mut self, x: u32, y: u32, w: u32, h: u32, src: &[u8]) {
        for row in 0..h {
            let d = ((y + row) * self.size + x) as usize;
            let s = (row * w) as usize;
            self.data[d..d + w as usize].copy_from_slice(&src[s..s + w as usize]);
        }
        let (a, b) = self.dirty.unwrap_or((y, y + h));
        self.dirty = Some((a.min(y), b.max(y + h)));
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct GlyphKey {
    face: u8,
    gid: u16,
    size_q: u16,
    sub: u8,
}

/// A rasterized glyph in the atlas. Offsets are in physical pixels relative to the pen
/// position on the baseline.
#[derive(Clone, Copy, Debug, Default)]
pub struct GlyphSlot {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
    pub left: i32,
    pub top: i32,
}

pub const SUBPIXEL_STEPS: f32 = 3.0;

pub struct Fonts {
    pub faces: Vec<Face>,
    cache: HashMap<GlyphKey, GlyphSlot>,
    pub atlas: Atlas,
    segs: Vec<Seg>,
    atlas_full: bool,
}

impl Fonts {
    pub fn new() -> Fonts {
        let faces = FONT_FILES.iter().map(|d| Face::parse(d).expect("bundled font is a valid TrueType file")).collect();
        Fonts { faces, cache: HashMap::new(), atlas: Atlas::new(ATLAS_SIZE), segs: Vec::new(), atlas_full: false }
    }

    #[inline]
    pub fn face(&self, f: Font) -> &Face {
        &self.faces[f as usize]
    }

    pub fn gid(&mut self, f: Font, c: char) -> u16 {
        self.faces[f as usize].glyph_index(c)
    }

    /// Advance in pixels for a glyph at `size` px (em size).
    pub fn advance(&self, f: Font, gid: u16, size: f32) -> f32 {
        let face = &self.faces[f as usize];
        face.advance(gid) * size / face.upem
    }

    pub fn kern(&mut self, f: Font, a: u16, b: u16, size: f32) -> f32 {
        let face = &mut self.faces[f as usize];
        face.kern(a, b) as f32 * size / face.upem
    }

    /// (ascent, descent (positive), line gap) in px for `size`.
    pub fn metrics(&self, f: Font, size: f32) -> (f32, f32, f32) {
        let face = &self.faces[f as usize];
        let s = size / face.upem;
        (face.ascent * s, -face.descent * s, face.line_gap * s)
    }

    pub fn cap_height(&self, f: Font, size: f32) -> f32 {
        let face = &self.faces[f as usize];
        face.cap_height * size / face.upem
    }

    pub fn x_height(&self, f: Font, size: f32) -> f32 {
        let face = &self.faces[f as usize];
        face.x_height * size / face.upem
    }

    /// Get (rasterizing on first use) the atlas slot for a glyph at a physical pixel size.
    pub fn glyph(&mut self, f: Font, gid: u16, size_px: f32, sub: u8) -> Option<GlyphSlot> {
        let size_q = (size_px * 4.0).round().clamp(4.0, 4000.0) as u16;
        let key = GlyphKey { face: f as u8, gid, size_q, sub };
        if let Some(s) = self.cache.get(&key) {
            return if s.w == 0 { None } else { Some(*s) };
        }
        let slot = self.rasterize(f, gid, size_q as f32 / 4.0, sub as f32 / SUBPIXEL_STEPS);
        match slot {
            Some(s) => {
                self.cache.insert(key, s);
                Some(s)
            }
            None => {
                // Either an empty glyph (space) or the atlas is full.
                if self.atlas_full {
                    self.atlas_full = false;
                    self.cache.clear();
                    self.atlas.clear();
                    let s = self.rasterize(f, gid, size_q as f32 / 4.0, sub as f32 / SUBPIXEL_STEPS);
                    if let Some(s) = s {
                        self.cache.insert(key, s);
                    }
                    return s;
                }
                self.cache.insert(key, GlyphSlot::default());
                None
            }
        }
    }

    fn rasterize(&mut self, f: Font, gid: u16, size: f32, xoff: f32) -> Option<GlyphSlot> {
        let face = &self.faces[f as usize];
        let (xmin, ymin, xmax, ymax) = face.bbox(gid)?;
        let s = size / face.upem;
        let x0 = (xmin * s + xoff).floor() as i32 - 1;
        let x1 = (xmax * s + xoff).ceil() as i32 + 1;
        let y0 = (-ymax * s).floor() as i32 - 1;
        let y1 = (-ymin * s).ceil() as i32 + 1;
        let w = (x1 - x0).max(1) as usize;
        let h = (y1 - y0).max(1) as usize;
        if w > 600 || h > 600 {
            return None;
        }
        self.segs.clear();
        face.outline(gid, &mut self.segs);
        let mut r = Raster::new(w, h);
        let tx = |p: Pt| Pt { x: p.x * s + xoff - x0 as f32, y: -p.y * s - y0 as f32 };
        for seg in &self.segs {
            match *seg {
                Seg::Line(a, b) => r.line(tx(a), tx(b)),
                Seg::Quad(a, b, c) => r.quad(tx(a), tx(b), tx(c)),
            }
        }
        let bmp = r.finish();
        let Some((ax, ay)) = self.atlas.alloc(w as u32, h as u32) else {
            self.atlas_full = true;
            return None;
        };
        self.atlas.blit(ax, ay, w as u32, h as u32, &bmp);
        Some(GlyphSlot { x: ax, y: ay, w: w as u32, h: h as u32, left: x0, top: y0 })
    }
}
