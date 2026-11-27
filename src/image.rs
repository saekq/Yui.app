//! Image helpers: tiny BMP/PPM decoders (the OS codec handles everything else on
//! Windows), resizing, and the monochrome treatments used for stippled previews:
//! error diffusion, ordered (Bayer) dithering, and blue-noise-like stippling.

#![allow(dead_code)]

use crate::anim::Rng;
use crate::platform::RgbaImage;
use std::path::Path;

/// Largest image we decode ourselves: 16384 px on a side and 64 megapixels.
pub const MAX_SIDE: u32 = 16384;
pub const MAX_PIXELS: u64 = 64 << 20;

/// True when a decoded image of this size is safe to allocate and index.
pub fn sane_size(w: u32, h: u32) -> bool {
    w > 0 && h > 0 && w <= MAX_SIDE && h <= MAX_SIDE && (w as u64) * (h as u64) <= MAX_PIXELS
}

pub fn load_basic(path: &Path) -> Option<RgbaImage> {
    // Never pull a huge file into memory just to sniff it.
    if std::fs::metadata(path).ok()?.len() > 512 << 20 {
        return None;
    }
    let data = std::fs::read(path).ok()?;
    if data.starts_with(b"BM") {
        return decode_bmp(&data);
    }
    if data.starts_with(b"P6") || data.starts_with(b"P5") {
        return decode_pnm(&data);
    }
    if data.starts_with(b"GIF8") {
        // a moving picture shows its first frame wherever a still one is wanted
        return crate::gif::decode(&data).and_then(|f| f.into_iter().next()).map(|f| f.img);
    }
    None
}

fn decode_pnm(d: &[u8]) -> Option<RgbaImage> {
    let gray = d.starts_with(b"P5");
    let mut fields: Vec<u32> = Vec::new();
    let mut i = 2;
    while fields.len() < 3 && i < d.len() {
        while i < d.len() && (d[i] as char).is_whitespace() {
            i += 1;
        }
        if i < d.len() && d[i] == b'#' {
            while i < d.len() && d[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        let s = i;
        while i < d.len() && !(d[i] as char).is_whitespace() {
            i += 1;
        }
        if s == i {
            break;
        }
        fields.push(std::str::from_utf8(&d[s..i]).ok()?.parse::<u32>().ok()?);
    }
    if fields.len() != 3 || fields[2] != 255 || !sane_size(fields[0], fields[1]) {
        return None;
    }
    i += 1;
    let (w, h) = (fields[0], fields[1]);
    let ch = if gray { 1 } else { 3 };
    let need = (w as usize) * (h as usize) * ch;
    let src = d.get(i..i.checked_add(need)?)?;
    let mut px = Vec::with_capacity((w as usize) * (h as usize) * 4);
    for p in src.chunks_exact(ch) {
        if gray {
            px.extend_from_slice(&[p[0], p[0], p[0], 255]);
        } else {
            px.extend_from_slice(&[p[0], p[1], p[2], 255]);
        }
    }
    Some(RgbaImage { w, h, px })
}

fn decode_bmp(d: &[u8]) -> Option<RgbaImage> {
    let rd32 = |o: usize| -> Option<u32> { Some(u32::from_le_bytes(d.get(o..o + 4)?.try_into().ok()?)) };
    let rd16 = |o: usize| -> Option<u16> { Some(u16::from_le_bytes(d.get(o..o + 2)?.try_into().ok()?)) };
    let off = rd32(10)? as usize;
    let w = rd32(18)? as i32;
    let hraw = rd32(22)? as i32;
    let bpp = rd16(28)?;
    let comp = rd32(30)?;
    if comp != 0 && comp != 3 {
        return None;
    }
    if bpp != 24 && bpp != 32 {
        return None;
    }
    if w <= 0 || hraw == 0 || hraw == i32::MIN {
        return None;
    }
    let (h, flip) = if hraw < 0 { (-hraw, false) } else { (hraw, true) };
    if !sane_size(w as u32, h as u32) {
        return None;
    }
    let (w, h) = (w as usize, h as usize);
    let step = bpp as usize / 8;
    let bpr = (w * step + 3) & !3;
    // The pixel rows must all be inside the file.
    if off.checked_add(bpr.checked_mul(h)?)? > d.len() {
        return None;
    }
    let mut px = vec![0u8; w * h * 4];
    for y in 0..h {
        let sy = if flip { h - 1 - y } else { y };
        let row = off + sy * bpr;
        for x in 0..w {
            let s = row + x * step;
            let (b, g, r) = (d[s], d[s + 1], d[s + 2]);
            let a = if bpp == 32 { d[s + 3] } else { 255 };
            let o = (y * w + x) * 4;
            px[o..o + 4].copy_from_slice(&[r, g, b, if bpp == 32 && a == 0 { 255 } else { a }]);
        }
    }
    Some(RgbaImage { w: w as u32, h: h as u32, px })
}

/// Box-filtered downscale (or bilinear upscale) to w x h.
pub fn resize(img: &RgbaImage, w: u32, h: u32) -> RgbaImage {
    let (w, h) = (w.max(1), h.max(1));
    let mut px = vec![0u8; (w * h * 4) as usize];
    let sx = img.w as f32 / w as f32;
    let sy = img.h as f32 / h as f32;
    for y in 0..h {
        for x in 0..w {
            let x0 = (x as f32 * sx) as u32;
            let y0 = (y as f32 * sy) as u32;
            let x1 = (((x + 1) as f32 * sx) as u32).max(x0 + 1).min(img.w);
            let y1 = (((y + 1) as f32 * sy) as u32).max(y0 + 1).min(img.h);
            let mut acc = [0u32; 4];
            let mut n = 0u32;
            for yy in y0.min(img.h - 1)..y1 {
                for xx in x0.min(img.w - 1)..x1 {
                    let o = ((yy * img.w + xx) * 4) as usize;
                    for c in 0..4 {
                        acc[c] += img.px[o + c] as u32;
                    }
                    n += 1;
                }
            }
            let o = ((y * w + x) * 4) as usize;
            for c in 0..4 {
                px[o + c] = (acc[c] / n.max(1)) as u8;
            }
        }
    }
    RgbaImage { w, h, px }
}

fn luma(img: &RgbaImage) -> Vec<f32> {
    img.px.chunks(4).map(|p| (0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32) / 255.0 * (p[3] as f32 / 255.0)).collect()
}

/// Contrast-stretch luminance so previews keep their structure.
fn normalize(l: &mut [f32]) {
    let mut v: Vec<f32> = l.to_vec();
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    if v.is_empty() {
        return;
    }
    let lo = v[v.len() * 2 / 100];
    let hi = v[v.len() * 98 / 100].max(lo + 0.05);
    for x in l.iter_mut() {
        *x = ((*x - lo) / (hi - lo)).clamp(0.0, 1.0);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dither {
    ErrorDiffusion,
    Ordered,
    Stipple,
}

/// Pick a method from the image's size and character.
pub fn choose(img: &RgbaImage) -> Dither {
    let l = luma(img);
    let mean = l.iter().sum::<f32>() / l.len().max(1) as f32;
    let var = l.iter().map(|x| (x - mean).powi(2)).sum::<f32>() / l.len().max(1) as f32;
    if img.w * img.h < 40_000 {
        Dither::Ordered
    } else if var < 0.02 {
        Dither::Stipple
    } else {
        Dither::ErrorDiffusion
    }
}

/// Produce a monochrome mask (R channel = dot coverage) at exactly w x h pixels.
pub fn stipple(img: &RgbaImage, w: u32, h: u32, method: Dither, seed: u64) -> RgbaImage {
    let small = resize(img, w, h);
    let mut l = luma(&small);
    normalize(&mut l);
    // Slight gamma lift: on charcoal, light dots carry the image.
    for x in l.iter_mut() {
        *x = x.powf(0.9);
    }
    let (wu, hu) = (w as usize, h as usize);
    let mut out = vec![0u8; wu * hu];
    match method {
        Dither::ErrorDiffusion => {
            // Serpentine Floyd-Steinberg.
            let mut buf = l.clone();
            for y in 0..hu {
                let ltr = y % 2 == 0;
                for i in 0..wu {
                    let x = if ltr { i } else { wu - 1 - i };
                    let o = y * wu + x;
                    let v = buf[o];
                    let q = if v > 0.5 { 1.0 } else { 0.0 };
                    out[o] = (q * 255.0) as u8;
                    let e = v - q;
                    let dir: isize = if ltr { 1 } else { -1 };
                    let mut add = |xx: isize, yy: usize, k: f32| {
                        if xx >= 0 && (xx as usize) < wu && yy < hu {
                            buf[yy * wu + xx as usize] += e * k;
                        }
                    };
                    add(x as isize + dir, y, 7.0 / 16.0);
                    add(x as isize - dir, y + 1, 3.0 / 16.0);
                    add(x as isize, y + 1, 5.0 / 16.0);
                    add(x as isize + dir, y + 1, 1.0 / 16.0);
                }
            }
        }
        Dither::Ordered => {
            const B: [[f32; 4]; 4] = [[0.0, 8.0, 2.0, 10.0], [12.0, 4.0, 14.0, 6.0], [3.0, 11.0, 1.0, 9.0], [15.0, 7.0, 13.0, 5.0]];
            for y in 0..hu {
                for x in 0..wu {
                    let t = (B[y % 4][x % 4] + 0.5) / 16.0;
                    out[y * wu + x] = if l[y * wu + x] > t { 255 } else { 0 };
                }
            }
        }
        Dither::Stipple => {
            let mut rng = Rng::new(seed);
            for y in 0..hu {
                for x in 0..wu {
                    let v = l[y * wu + x];
                    out[y * wu + x] = if rng.f() < v * v * 1.1 { 255 } else { 0 };
                }
            }
        }
    }
    let mut px = Vec::with_capacity(wu * hu * 4);
    for v in out {
        px.extend_from_slice(&[v, v, v, 255]);
    }
    RgbaImage { w, h, px }
}

/// Square grayscale thumbnail (center crop) used as a profile picture.
pub fn avatar_thumb(img: &RgbaImage, side: u32) -> Vec<u8> {
    let s = img.w.min(img.h);
    if s == 0 || img.px.len() < (img.w * img.h * 4) as usize {
        return Vec::new();
    }
    let ox = (img.w - s) / 2;
    let oy = (img.h - s) / 2;
    let mut crop = RgbaImage { w: s, h: s, px: vec![0; (s * s * 4) as usize] };
    for y in 0..s {
        let src = (((y + oy) * img.w + ox) * 4) as usize;
        let dst = ((y * s) * 4) as usize;
        crop.px[dst..dst + (s * 4) as usize].copy_from_slice(&img.px[src..src + (s * 4) as usize]);
    }
    let small = resize(&crop, side, side);
    let l = luma(&small);
    // A light unsharp mask: halftone dots keep eyes and edges better.
    let n = side as usize;
    let at = |x: isize, y: isize| l[(y.clamp(0, n as isize - 1) as usize) * n + x.clamp(0, n as isize - 1) as usize];
    let mut out = Vec::with_capacity(n * n);
    for y in 0..n as isize {
        for x in 0..n as isize {
            let mut blur = 0.0;
            for dy in -1..=1 {
                for dx in -1..=1 {
                    blur += at(x + dx, y + dy);
                }
            }
            let v = at(x, y);
            let sharp = v + 0.9 * (v - blur / 9.0);
            out.push((sharp.clamp(0.0, 1.0) * 255.0).round() as u8);
        }
    }
    out
}

/// Halftone a profile picture into dots inside the unit disc: (x, y, radius), all in
/// units of the avatar radius. `grid` dots across; brighter areas get larger dots.
pub fn halftone_dots(luma8: &[u8], side: u32, grid: u32, seed: u64) -> Vec<(f32, f32, f32)> {
    let n = (side * side) as usize;
    if side == 0 || luma8.len() < n {
        return Vec::new();
    }
    let mut sorted: Vec<u8> = luma8[..n].to_vec();
    sorted.sort_unstable();
    let lo = sorted[n * 4 / 100] as f32;
    let hi = (sorted[n * 96 / 100] as f32).max(lo + 24.0);
    let sample = |x: f32, y: f32| -> f32 {
        // Bilinear lookup with x, y in -1..1.
        let fx = ((x * 0.5 + 0.5) * side as f32 - 0.5).clamp(0.0, side as f32 - 1.0);
        let fy = ((y * 0.5 + 0.5) * side as f32 - 0.5).clamp(0.0, side as f32 - 1.0);
        let (x0, y0) = (fx.floor() as u32, fy.floor() as u32);
        let (x1, y1) = ((x0 + 1).min(side - 1), (y0 + 1).min(side - 1));
        let (tx, ty) = (fx - x0 as f32, fy - y0 as f32);
        let at = |xx: u32, yy: u32| luma8[(yy * side + xx) as usize] as f32;
        let top = at(x0, y0) * (1.0 - tx) + at(x1, y0) * tx;
        let bot = at(x0, y1) * (1.0 - tx) + at(x1, y1) * tx;
        top * (1.0 - ty) + bot * ty
    };
    let grid = grid.max(4);
    let cell = 2.0 / grid as f32;
    let mut rng = Rng::new(seed);
    let mut out = Vec::new();
    for j in 0..grid {
        for i in 0..grid {
            let mut x = -1.0 + (i as f32 + 0.5) * cell;
            let mut y = -1.0 + (j as f32 + 0.5) * cell;
            if j % 2 == 1 {
                x += cell * 0.5;
            }
            x += rng.range(-0.16, 0.16) * cell;
            y += rng.range(-0.16, 0.16) * cell;
            if x * x + y * y > 0.9 {
                continue;
            }
            let t = ((sample(x, y) - lo) / (hi - lo)).clamp(0.0, 1.0).powf(0.85);
            if t < 0.07 {
                continue;
            }
            out.push((x, y, cell * 0.47 * t.sqrt()));
        }
    }
    out
}

/// Write a 24-bit BMP (top-down).
pub fn write_bmp(path: &Path, w: u32, h: u32, rgb: &[u8]) -> bool {
    let row = ((w * 3 + 3) & !3) as usize;
    let size = 54 + row * h as usize;
    let mut d = Vec::with_capacity(size);
    d.extend_from_slice(b"BM");
    d.extend_from_slice(&(size as u32).to_le_bytes());
    d.extend_from_slice(&[0, 0, 0, 0]);
    d.extend_from_slice(&54u32.to_le_bytes());
    d.extend_from_slice(&40u32.to_le_bytes());
    d.extend_from_slice(&(w as i32).to_le_bytes());
    d.extend_from_slice(&(-(h as i32)).to_le_bytes());
    d.extend_from_slice(&1u16.to_le_bytes());
    d.extend_from_slice(&24u16.to_le_bytes());
    d.extend_from_slice(&[0u8; 24]);
    for y in 0..h as usize {
        let mut r = Vec::with_capacity(row);
        for x in 0..w as usize {
            let o = (y * w as usize + x) * 3;
            r.extend_from_slice(&[rgb[o + 2], rgb[o + 1], rgb[o]]);
        }
        r.resize(row, 0);
        d.extend_from_slice(&r);
    }
    std::fs::write(path, d).is_ok()
}
