//! GIF pictures, decoded by hand with strict limits (like the other formats Yui reads
//! itself): every frame of an animated GIF, composed onto its canvas the way the file
//! asks (kept, cleared, or put back), with how long each one shows. A file that lies
//! about itself is refused rather than trusted.
//!
//! There is also a tiny encoder (no compression to speak of) for the demo world's own
//! animated picture and for the tests.

use crate::platform::RgbaImage;

/// The most frames read from one file, and the most pixels across all of them.
pub const MAX_FRAMES: usize = 96;
pub const MAX_TOTAL_PIXELS: u64 = 48 << 20;

pub struct Frame {
    pub img: RgbaImage,
    /// How long it shows, in seconds (a delay of 0 or 1 hundredths reads as 0.1 s,
    /// as browsers do).
    pub delay: f32,
}

struct Reader<'a> {
    d: &'a [u8],
    i: usize,
}

impl<'a> Reader<'a> {
    fn u8(&mut self) -> Option<u8> {
        let v = *self.d.get(self.i)?;
        self.i += 1;
        Some(v)
    }
    fn u16(&mut self) -> Option<u16> {
        Some(self.u8()? as u16 | (self.u8()? as u16) << 8)
    }
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let s = self.d.get(self.i..self.i.checked_add(n)?)?;
        self.i += n;
        Some(s)
    }
    /// A run of data sub-blocks, joined (the image data and extensions).
    fn blocks(&mut self, out: &mut Vec<u8>, cap: usize) -> Option<()> {
        loop {
            let n = self.u8()? as usize;
            if n == 0 {
                return Some(());
            }
            let b = self.take(n)?;
            if out.len() + n <= cap {
                out.extend_from_slice(b);
            }
        }
    }
    fn skip_blocks(&mut self) -> Option<()> {
        loop {
            let n = self.u8()? as usize;
            if n == 0 {
                return Some(());
            }
            self.take(n)?;
        }
    }
}

fn table(r: &mut Reader, packed: u8) -> Option<Vec<[u8; 3]>> {
    let n = 2usize << (packed & 7);
    let raw = r.take(n * 3)?;
    Some(raw.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect())
}

/// LZW: the codes of one frame into `n` colour indices (fewer if the data runs out).
fn lzw(data: &[u8], min: u8, n: usize) -> Option<Vec<u8>> {
    if !(2..=11).contains(&min) {
        return None;
    }
    let clear = 1u16 << min;
    let end = clear + 1;
    let mut prefix = vec![0u16; 4096];
    let mut suffix = vec![0u8; 4096];
    for c in 0..clear {
        suffix[c as usize] = c as u8;
    }
    let mut out = Vec::with_capacity(n);
    let mut size = min as u32 + 1;
    let mut next = end + 1;
    let mut prev: Option<u16> = None;
    let (mut acc, mut bits) = (0u32, 0u32);
    let mut stack = Vec::with_capacity(4096);
    for &byte in data {
        acc |= (byte as u32) << bits;
        bits += 8;
        while bits >= size {
            let code = (acc & ((1 << size) - 1)) as u16;
            acc >>= size;
            bits -= size;
            if code == clear {
                size = min as u32 + 1;
                next = end + 1;
                prev = None;
                continue;
            }
            if code == end {
                return Some(out);
            }
            match prev {
                None => {
                    if code >= clear {
                        return None;
                    }
                    out.push(code as u8);
                }
                Some(p) => {
                    // the string for this code (or for the one about to be made)
                    let known = code < next;
                    if !known && code != next {
                        return None;
                    }
                    let mut c = if known { code } else { p };
                    stack.clear();
                    while c >= clear {
                        stack.push(suffix[c as usize]);
                        c = prefix[c as usize];
                        if stack.len() > 4096 {
                            return None;
                        }
                    }
                    stack.push(c as u8);
                    let first = c as u8;
                    out.extend(stack.iter().rev());
                    if !known {
                        out.push(first);
                    }
                    if next < 4096 {
                        prefix[next as usize] = p;
                        suffix[next as usize] = first;
                        next += 1;
                        if next == (1 << size) && size < 12 {
                            size += 1;
                        }
                    }
                }
            }
            prev = Some(code);
            if out.len() >= n {
                out.truncate(n);
                return Some(out);
            }
        }
    }
    Some(out)
}

/// Every frame of a GIF, or None for something that isn't one (or lies about itself).
pub fn decode(d: &[u8]) -> Option<Vec<Frame>> {
    let mut r = Reader { d, i: 0 };
    let sig = r.take(6)?;
    if sig != b"GIF87a" && sig != b"GIF89a" {
        return None;
    }
    let (w, h) = (r.u16()? as u32, r.u16()? as u32);
    if !crate::image::sane_size(w, h) {
        return None;
    }
    let packed = r.u8()?;
    let bg = r.u8()?;
    let _aspect = r.u8()?;
    let global = if packed & 0x80 != 0 { Some(table(&mut r, packed)?) } else { None };
    let mut canvas = vec![0u8; (w * h * 4) as usize];
    let mut frames: Vec<Frame> = Vec::new();
    let mut total = 0u64;
    // the graphic control of the next frame: disposal, delay, transparent index
    let mut gc: (u8, u16, Option<u8>) = (0, 0, None);
    loop {
        match r.u8()? {
            0x21 => {
                let label = r.u8()?;
                if label == 0xF9 {
                    let mut b = Vec::new();
                    r.blocks(&mut b, 16)?;
                    if b.len() >= 4 {
                        gc = ((b[0] >> 2) & 7, b[1] as u16 | (b[2] as u16) << 8, if b[0] & 1 != 0 { Some(b[3]) } else { None });
                    }
                } else {
                    r.skip_blocks()?;
                }
            }
            0x2C => {
                let (fx, fy, fw, fh) = (r.u16()? as u32, r.u16()? as u32, r.u16()? as u32, r.u16()? as u32);
                let p = r.u8()?;
                let local = if p & 0x80 != 0 { Some(table(&mut r, p)?) } else { None };
                let interlaced = p & 0x40 != 0;
                let min = r.u8()?;
                let n = (fw as usize).checked_mul(fh as usize)?;
                if n > 64 << 20 {
                    return None;
                }
                let mut data = Vec::new();
                r.blocks(&mut data, n * 2 + 4096)?;
                let colors = local.as_ref().or(global.as_ref())?;
                let idx = lzw(&data, min, n)?;
                let before = if gc.0 == 3 { Some(canvas.clone()) } else { None };
                // draw it onto the canvas (rows in their interlaced order if need be)
                let rows: Vec<u32> = if interlaced {
                    let mut v = Vec::with_capacity(fh as usize);
                    for (start, step) in [(0u32, 8u32), (4, 8), (2, 4), (1, 2)] {
                        let mut y = start;
                        while y < fh {
                            v.push(y);
                            y += step;
                        }
                    }
                    v
                } else {
                    (0..fh).collect()
                };
                for (k, &row) in rows.iter().enumerate() {
                    for col in 0..fw {
                        let Some(&ci) = idx.get(k * fw as usize + col as usize) else { break };
                        if Some(ci) == gc.2 {
                            continue;
                        }
                        let (x, y) = (fx + col, fy + row);
                        if x >= w || y >= h {
                            continue;
                        }
                        let Some(c) = colors.get(ci as usize) else { continue };
                        let o = ((y * w + x) * 4) as usize;
                        canvas[o..o + 4].copy_from_slice(&[c[0], c[1], c[2], 255]);
                    }
                }
                total += (w * h) as u64;
                if total > MAX_TOTAL_PIXELS || frames.len() >= MAX_FRAMES {
                    break;
                }
                let delay = if gc.1 <= 1 { 0.1 } else { gc.1 as f32 / 100.0 };
                frames.push(Frame { img: RgbaImage { w, h, px: canvas.clone() }, delay });
                // what happens to it before the next one
                match gc.0 {
                    2 => {
                        let clear_to = global.as_ref().and_then(|g| g.get(bg as usize)).filter(|_| gc.2.is_none());
                        for y in fy..(fy + fh).min(h) {
                            for x in fx..(fx + fw).min(w) {
                                let o = ((y * w + x) * 4) as usize;
                                let v = clear_to.map_or([0, 0, 0, 0], |c| [c[0], c[1], c[2], 255]);
                                canvas[o..o + 4].copy_from_slice(&v);
                            }
                        }
                    }
                    3 => {
                        if let Some(b) = before {
                            canvas = b;
                        }
                    }
                    _ => {}
                }
                gc = (0, 0, None);
            }
            0x3B => break,
            _ => return if frames.is_empty() { None } else { Some(frames) },
        }
    }
    if frames.is_empty() {
        None
    } else {
        Some(frames)
    }
}

/// A plain animated GIF from frames that use at most 16 colours each (indices into
/// `palette`), every code written literally with a clear code before the table
/// would grow: simple and always valid. `delay` in hundredths of a second.
pub fn encode(w: u16, h: u16, palette: &[[u8; 3]; 16], frames: &[Vec<u8>], delay: u16) -> Vec<u8> {
    encode_t(w, h, palette, frames, delay, None)
}

/// As `encode`, with one palette index drawn as transparent (each frame then clears
/// back to nothing before the next).
pub fn encode_t(w: u16, h: u16, palette: &[[u8; 3]; 16], frames: &[Vec<u8>], delay: u16, transparent: Option<u8>) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(b"GIF89a");
    out.extend_from_slice(&w.to_le_bytes());
    out.extend_from_slice(&h.to_le_bytes());
    out.extend_from_slice(&[0xF3, 0, 0]); // a global table of 16
    for c in palette {
        out.extend_from_slice(c);
    }
    // loop forever
    out.extend_from_slice(&[0x21, 0xFF, 11]);
    out.extend_from_slice(b"NETSCAPE2.0");
    out.extend_from_slice(&[3, 1, 0, 0, 0]);
    let min = 4u8;
    let clear = 1u32 << min;
    let size = min as u32 + 1;
    for f in frames {
        let flags = match transparent {
            Some(_) => (2 << 2) | 1,
            None => 1 << 2,
        };
        out.extend_from_slice(&[0x21, 0xF9, 4, flags, (delay & 0xff) as u8, (delay >> 8) as u8, transparent.unwrap_or(0) & 15, 0]);
        out.push(0x2C);
        out.extend_from_slice(&[0, 0, 0, 0]);
        out.extend_from_slice(&w.to_le_bytes());
        out.extend_from_slice(&h.to_le_bytes());
        out.push(0);
        out.push(min);
        let mut bits: Vec<u8> = Vec::new();
        let (mut acc, mut n) = (0u32, 0u32);
        let put = |code: u32, bits: &mut Vec<u8>, acc: &mut u32, n: &mut u32| {
            *acc |= code << *n;
            *n += size;
            while *n >= 8 {
                bits.push((*acc & 0xff) as u8);
                *acc >>= 8;
                *n -= 8;
            }
        };
        // after a clear, 14 literals fit before the table would need 6 bit codes
        for (i, &p) in f.iter().enumerate() {
            if i % 14 == 0 {
                put(clear, &mut bits, &mut acc, &mut n);
            }
            put((p & 15) as u32, &mut bits, &mut acc, &mut n);
        }
        put(clear + 1, &mut bits, &mut acc, &mut n);
        if n > 0 {
            bits.push((acc & 0xff) as u8);
        }
        for chunk in bits.chunks(255) {
            out.push(chunk.len() as u8);
            out.extend_from_slice(chunk);
        }
        out.push(0);
    }
    out.push(0x3B);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_smallest_gif_reads() {
        let d = b"GIF89a\x01\x00\x01\x00\x80\x00\x00\xff\xff\xff\x00\x00\x00!\xf9\x04\x01\x00\x00\x00\x00,\x00\x00\x00\x00\x01\x00\x01\x00\x00\x02\x02D\x01\x00;";
        let f = decode(d).expect("a valid gif");
        assert_eq!(f.len(), 1);
        assert_eq!((f[0].img.w, f[0].img.h), (1, 1));
        // its one pixel is transparent
        assert_eq!(f[0].img.px[3], 0);
    }

    #[test]
    fn frames_round_trip_and_hostile_files_are_refused() {
        let mut pal = [[0u8; 3]; 16];
        for (i, c) in pal.iter_mut().enumerate() {
            *c = [i as u8 * 16, 255 - i as u8 * 16, 40];
        }
        let frames: Vec<Vec<u8>> = (0..3).map(|k| (0..(37 * 23)).map(|i| ((i + k * 5) % 16) as u8).collect()).collect();
        let g = encode(37, 23, &pal, &frames, 7);
        let f = decode(&g).expect("our own gif reads back");
        assert_eq!(f.len(), 3);
        for (k, fr) in f.iter().enumerate() {
            assert_eq!((fr.img.w, fr.img.h), (37, 23));
            assert!((fr.delay - 0.07).abs() < 1e-6);
            for i in 0..(37 * 23) {
                let c = pal[(i + k * 5) % 16];
                assert_eq!(&fr.img.px[i * 4..i * 4 + 3], &c);
            }
        }
        // cut short, lying sizes, garbage: refused or partial, never a panic
        for n in [0, 5, 13, 40, g.len() / 2, g.len() - 1] {
            let _ = decode(&g[..n]);
        }
        let mut huge = g.clone();
        huge[6] = 0xff;
        huge[7] = 0xff;
        huge[8] = 0xff;
        huge[9] = 0xff;
        assert!(decode(&huge).is_none());
        assert!(decode(b"not a gif at all").is_none());
    }
}
