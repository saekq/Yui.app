//! The Spore Vine: stickers and moving pictures, kept as fruit.
//!
//! Rest the pointer on your figure and a small vine grows out of the ground beside it,
//! curling over and hanging with exactly 25 buds: one for each sticker or GIF you can
//! keep. Drop a picture on it (a PNG, a GIF, any picture) and a bud draws it in, turns
//! it into a stippled, monochrome sprite (a GIF stays moving dust) and swells. With all
//! 25 full the vine is in full bloom: a 26th bounces off and shatters into dust while a
//! grey pulse runs up the stem. To let one go, take hold of its bud and pull it away:
//! it withers and falls into the grass. Pulled onto the conversation instead, it is
//! sent there.
//!
//! Someone else's sticker in a conversation reaches toward the pointer with a fine
//! tendril; click it and it is plucked: it breaks into dust that streams across to the
//! vine and fills an empty bud. That copy is yours from then on (if they let theirs
//! go, yours stays). Your own can't be plucked: the origin thread knows them.
//!
//! Sizes: a picture is kept at 256 px at most and a moving one at 15 frames a second
//! at most, in no more than 2 MB; anything bigger (2 MB, 512 px and over) is made
//! smaller to fit, so no sticker ever slows the dust down.
//!
//! A Tenor or Giphy link in a conversation shows its GIF the same way, fetched from
//! that site when it comes into view (a privacy setting turns this off), and it can be
//! plucked like any sticker.

use super::{App, Fx, FxKind, View};
use crate::anim::{self, Spring};
use crate::font::Font;
use crate::model::{Id, Message, Sticker};
use crate::platform::{CursorIcon, Host, RgbaImage};
use crate::text::Style;
use crate::ui::{self, Rect, TextFx};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;

const TAU: f32 = std::f32::consts::TAU;
const PI: f32 = std::f32::consts::PI;
pub const VINE_BUDS: usize = 25;
/// What counts as too big: 2 MB, or 512 px on a side.
pub const BIG_BYTES: usize = 2 << 20;
pub const BIG_SIDE: u32 = 512;
/// What a sticker is kept at.
pub const KEEP_SIDE: u32 = 256;
const STEP: f32 = 1.0 / 15.0;
/// Never read more than this from a dropped file.
const READ_LIMIT: u64 = 64 << 20;
/// A GIF site's answer, at most.
const LINK_LIMIT: usize = 8 << 20;
/// A sticker's row in a conversation (logical px, times the text size).
pub const ART_ROW: f32 = 118.0;
/// How long your own sticker greys and sheds ash when you try to pluck it.
const ASH_LEN: f32 = 1.3;
/// Sticker sizes kept as textures before the ones not drawn lately are let go.
const FRAMES_KEPT: usize = 40;
/// GIF links fetched at once.
const LINKS_AT_ONCE: usize = 3;

pub fn stickers_dir() -> PathBuf {
    crate::persist::data_dir().join("stickers")
}

/// A sticker's file name as Yui makes them: letters, digits and dashes, ending .gif.
pub fn sticker_file_ok(f: &str) -> bool {
    f.len() < 80 && f.ends_with(".gif") && !f.starts_with('.') && !f.starts_with('-') && f.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.') && !f.contains("..")
}

fn fresh_file(prefix: &str) -> Option<String> {
    let mut b = [0u8; 8];
    if !crate::platform::os_random(&mut b) {
        return None;
    }
    Some(format!("{prefix}-{}.gif", b.iter().map(|x| format!("{x:02x}")).collect::<String>()))
}

/// A sticker's name: letters, digits, spaces and dashes, short (it travels in a tag).
fn clean_name(s: &str) -> String {
    let n: String = s.chars().map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' { c } else { ' ' }).take(24).collect();
    let n = n.split_whitespace().collect::<Vec<_>>().join(" ");
    if n.is_empty() {
        "sticker".into()
    } else {
        n.to_lowercase()
    }
}

/// Frames (a picture, how long it shows) made into a sticker file: at most 256 px, at
/// most 15 frames a second, at most 2 MB, in fifteen greys and clear. Also whether it
/// moves.
pub fn prepare(frames: &[(RgbaImage, f32)]) -> Option<(Vec<u8>, bool)> {
    let first = frames.first()?;
    let (w0, h0) = (first.0.w, first.0.h);
    if w0 == 0 || h0 == 0 {
        return None;
    }
    // at most 15 a second: a frame that comes too soon after the last one kept is
    // folded into it
    let mut kept: Vec<(usize, f32)> = Vec::new();
    for (i, f) in frames.iter().enumerate().take(400) {
        if f.0.w != w0 || f.0.h != h0 {
            continue;
        }
        let d = f.1.max(0.02);
        match kept.last_mut() {
            Some(last) if last.1 < STEP - 1e-4 => last.1 += d,
            _ => kept.push((i, d)),
        }
    }
    let fit = |side: u32| {
        let s = side as f32 / w0.max(h0) as f32;
        (((w0 as f32 * s).round() as u32).max(1), ((h0 as f32 * s).round() as u32).max(1))
    };
    // within 2 MB: fewer pixels first (not below 96 px), then fewer frames
    let mut side = KEEP_SIDE.min(w0.max(h0));
    let budget = |w: u32, h: u32| ((BIG_BYTES as f32 * 0.95) / (w as f32 * h as f32 * 0.7 + 64.0)).floor().max(1.0) as usize;
    let (mut w, mut h) = fit(side);
    while kept.len() > budget(w, h).min(64) && side > 96 {
        side = (side as f32 * 0.85) as u32;
        (w, h) = fit(side);
    }
    let room = budget(w, h).min(64);
    if kept.len() > room {
        let total: f32 = kept.iter().map(|k| k.1).sum();
        let picked: Vec<(usize, f32)> = (0..room).map(|j| (kept[j * kept.len() / room].0, total / room as f32)).collect();
        kept = picked;
    }
    let mut pal = [[0u8; 3]; 16];
    for (i, c) in pal.iter_mut().enumerate().skip(1) {
        let v = ((i - 1) as f32 / 14.0 * 255.0).round() as u8;
        *c = [v, v, v];
    }
    let mut out_frames = Vec::with_capacity(kept.len());
    for &(i, _) in &kept {
        let small = crate::image::resize(&frames[i].0, w, h);
        let idx: Vec<u8> = small
            .px
            .chunks_exact(4)
            .map(|p| {
                if p[3] < 110 {
                    0
                } else {
                    let l = (0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32) / 255.0;
                    1 + (l * 14.0).round().clamp(0.0, 14.0) as u8
                }
            })
            .collect();
        out_frames.push(idx);
    }
    let total: f32 = kept.iter().map(|k| k.1).sum();
    let delay = ((total / kept.len() as f32) * 100.0).round().max((STEP * 100.0).ceil()) as u16;
    let bytes = crate::gif::encode_t(w as u16, h as u16, &pal, &out_frames, delay, Some(0));
    (bytes.len() <= BIG_BYTES).then_some((bytes, kept.len() > 1))
}

/// A picture file's frames: a GIF's own (with how long each shows), anything else as
/// the system reads it.
fn read_frames(path: &Path, host: &mut dyn Host) -> Option<Vec<(RgbaImage, f32)>> {
    if std::fs::metadata(path).ok()?.len() > READ_LIMIT {
        return None;
    }
    let data = std::fs::read(path).ok()?;
    if data.starts_with(b"GIF8") {
        let f = crate::gif::decode(&data)?;
        return Some(f.into_iter().map(|f| (f.img, f.delay)).collect());
    }
    host.load_image(path).map(|img| vec![(img, 0.1)])
}

/// A GIF site's link in a message: where its GIF can be fetched (host, path), or a
/// Tenor page to read the GIF's address from.
#[derive(Clone, Debug, PartialEq)]
pub enum GifLink {
    Direct(String, String),
    TenorPage(String),
}

/// The first Tenor or Giphy link in a text (the link as written, and what it is).
pub fn gif_link(text: &str) -> Option<(String, GifLink)> {
    for word in text.split(|c: char| c.is_whitespace() || c == '<' || c == '>' || c == '(' || c == ')') {
        let w = word.trim_end_matches(|c: char| c == '.' || c == ',' || c == '!' || c == '?');
        let Some((host, path)) = crate::platform::https_parts(w) else { continue };
        if !crate::platform::gif_host(&host) {
            continue;
        }
        let plain = path.split(['?', '#']).next().unwrap_or("").to_string();
        let link = match host.as_str() {
            "tenor.com" | "www.tenor.com" if plain.starts_with("/view/") => GifLink::TenorPage(plain),
            "giphy.com" | "www.giphy.com" => {
                // giphy.com/gifs/some-words-ID or giphy.com/embed/ID
                let last = plain.trim_end_matches('/').rsplit('/').next().unwrap_or("");
                let id = last.rsplit('-').next().unwrap_or("");
                if id.len() < 4 || id.len() > 40 || !id.chars().all(|c| c.is_ascii_alphanumeric()) {
                    continue;
                }
                GifLink::Direct("media.giphy.com".into(), format!("/media/{id}/giphy.gif"))
            }
            _ if plain.ends_with(".gif") => GifLink::Direct(host.clone(), plain),
            _ => continue,
        };
        return Some((w.to_string(), link));
    }
    None
}

/// In a Tenor page, the first address of its GIF.
pub fn tenor_media(html: &str) -> Option<(String, String)> {
    let mut at = 0;
    while let Some(i) = html[at..].find("https://") {
        let start = at + i;
        let end = html[start..].find(|c: char| c == '"' || c == '\'' || c == ' ' || c == '<' || c == '\\').map_or(html.len(), |e| start + e);
        let url = &html[start..end];
        if let Some((h, p)) = crate::platform::https_parts(url) {
            if crate::platform::gif_host(&h) && h.contains("tenor") && p.ends_with(".gif") {
                return Some((h, p));
            }
        }
        at = end.max(start + 8);
    }
    None
}

/// Fetch a GIF site's link and keep it as a sticker file (blocking: a worker thread).
fn fetch_link(link: GifLink, file: String) -> Result<String, String> {
    let (host, path) = match link {
        GifLink::Direct(h, p) => (h, p),
        GifLink::TenorPage(p) => {
            let page = crate::platform::https_get("tenor.com", &p, 2 << 20)?;
            if page.starts_with(b"GIF8") {
                // (a test standing in for the site answers with the picture itself)
                return keep_gif(&page, &file);
            }
            tenor_media(&String::from_utf8_lossy(&page)).ok_or_else(|| "no picture there".to_string())?
        }
    };
    let data = crate::platform::https_get(&host, &path, LINK_LIMIT)?;
    keep_gif(&data, &file)
}

fn keep_gif(data: &[u8], file: &str) -> Result<String, String> {
    let frames = crate::gif::decode(data).ok_or_else(|| "not a picture".to_string())?;
    let frames: Vec<(RgbaImage, f32)> = frames.into_iter().map(|f| (f.img, f.delay)).collect();
    let (bytes, _) = prepare(&frames).ok_or_else(|| "too big to keep".to_string())?;
    let dir = stickers_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    std::fs::write(dir.join(file), bytes).map_err(|e| e.to_string())?;
    Ok(file.to_string())
}

/// A search as it goes into a link: letters and digits as they are, the rest
/// percent-encoded.
pub fn url_encode(q: &str) -> String {
    let mut out = String::new();
    for b in q.bytes() {
        if b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b'.' {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// GIPHY's search: up to 18 GIFs for a query, as (the small preview's link, a name).
/// Blocking: a worker thread.
pub fn giphy_search(key: &str, q: &str) -> Result<Vec<(String, String)>, String> {
    let key: String = key.chars().filter(|c| c.is_ascii_alphanumeric()).take(64).collect();
    if key.is_empty() {
        return Err("no key".into());
    }
    let q: String = q.trim().chars().take(50).collect();
    let path = format!("/v1/gifs/search?api_key={key}&q={}&limit=18&rating=g&lang=en", url_encode(&q));
    let body = crate::platform::https_get("api.giphy.com", &path, 2 << 20)?;
    giphy_results(&String::from_utf8_lossy(&body))
}

/// What GIPHY answered: each GIF's small preview (only from GIPHY's own hosts) and
/// its title as a sticker name.
pub fn giphy_results(json: &str) -> Result<Vec<(String, String)>, String> {
    let j = crate::json::parse(json)?;
    let mut out = Vec::new();
    for g in j.get("data").arr().iter().take(18) {
        let im = g.get("images");
        let mut url = im.get("fixed_width_small").get("url").str();
        if url.is_empty() {
            url = im.get("preview_gif").get("url").str();
        }
        let Some((host, _)) = crate::platform::https_parts(url) else { continue };
        if !crate::platform::gif_host(&host) || host == "api.giphy.com" {
            continue;
        }
        out.push((url.to_string(), clean_name(g.get("title").str())));
    }
    if out.is_empty() && !j.get("meta").get("msg").str().is_empty() && j.get("meta").get("status").i64() != 200 {
        return Err(j.get("meta").get("msg").str().chars().take(40).collect());
    }
    Ok(out)
}

enum LinkState {
    Loading(Receiver<Result<String, String>>, f32),
    Ready(String),
    Failed,
}

/// A bud being pulled: which, where it was taken from, torn off yet.
struct Hold {
    idx: usize,
    torn: bool,
}

/// Dust streaming into a bud (a picture dropped on it, or a sticker plucked).
struct Absorb {
    dots: Vec<(f32, f32)>,
    file: String,
    born: f32,
}

pub struct VineState {
    open: Spring,
    linger: f32,
    hold: Option<Hold>,
    /// Let go of: withering down into the grass (where from, since when, its picture).
    falling: Vec<((f32, f32), f32, String)>,
    /// A 26th bounced off: when (the grey pulse up the stem), and its dust.
    reject_at: f32,
    absorbs: Vec<Absorb>,
    /// Stickers that just arrived (a bud swells): by file, since when.
    swell: HashMap<String, f32>,
    /// Stippled frames by (file, size): (texture, how long it shows).
    frames: HashMap<(String, u32), (Vec<(u64, f32)>, f32)>,
    links: HashMap<String, LinkState>,
    /// Where the buds hung last frame (for a pluck's dust to find its way).
    buds_at: Vec<(f32, f32)>,
    /// Your own sticker in a conversation, clicked to pluck: it greys and sheds ash
    /// (which message, since when).
    ash: Option<(Id, f32)>,
    /// Whether a sticker file moves (more than one frame), once looked at.
    moving: HashMap<String, bool>,
}

impl Default for VineState {
    fn default() -> VineState {
        VineState {
            open: Spring::new(0.0, anim::apple(0.55, 0.8)),
            linger: -9.0,
            hold: None,
            falling: Vec::new(),
            reject_at: -9.0,
            absorbs: Vec::new(),
            swell: HashMap::new(),
            frames: HashMap::new(),
            links: HashMap::new(),
            buds_at: Vec::new(),
            ash: None,
            moving: HashMap::new(),
        }
    }
}

impl App {
    // ------------------------------------------------------------------ keeping stickers

    /// A picture dropped on the vine: made into a sticker on the next free bud.
    fn import_sticker(&mut self, path: &Path, host: &mut dyn Host) -> Result<(String, Vec<(f32, f32)>), &'static str> {
        if self.store.extra.stickers.len() >= VINE_BUDS {
            return Err("full");
        }
        let frames = read_frames(path, host).ok_or("that is not a picture Yui can read")?;
        let (bytes, animated) = prepare(&frames).ok_or("that picture could not be made small enough")?;
        let file = fresh_file("s").ok_or("no room to keep it")?;
        let dir = stickers_dir();
        std::fs::create_dir_all(&dir).map_err(|_| "no room to keep it")?;
        std::fs::write(dir.join(&file), bytes).map_err(|_| "no room to keep it")?;
        let name = clean_name(&path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default());
        self.store.extra.stickers.push(Sticker { name, origin: self.store.me, file: file.clone(), animated });
        self.store.touch();
        // the picture's own dust, for the bud to draw in
        let img = &frames[0].0;
        let mut dots = Vec::new();
        let n = 26u32;
        for j in 0..n {
            for i in 0..n {
                let (x, y) = (i * img.w / n, j * img.h / n);
                let p = ((y * img.w + x) * 4) as usize;
                if img.px.get(p + 3).copied().unwrap_or(0) > 110 && anim::hash01((j * n + i) as u64) < 0.6 {
                    dots.push((i as f32 / n as f32 - 0.5, j as f32 / n as f32 - 0.5));
                }
            }
        }
        Ok((file, dots))
    }

    /// Someone else's sticker, plucked: an independent copy on your vine.
    fn pluck_art(&mut self, file: &str, origin: Id, name: &str) -> Result<String, &'static str> {
        if origin == self.store.me || self.store.extra.stickers.iter().any(|s| s.file == file) {
            return Err("own");
        }
        if self.store.extra.stickers.len() >= VINE_BUDS {
            return Err("full");
        }
        if !sticker_file_ok(file) {
            return Err("gone");
        }
        let dir = stickers_dir();
        let data = std::fs::read(dir.join(file)).map_err(|_| "gone")?;
        let copy = fresh_file("p").ok_or("gone")?;
        std::fs::write(dir.join(&copy), &data).map_err(|_| "gone")?;
        let animated = crate::gif::decode(&data).map_or(false, |f| f.len() > 1);
        self.store.extra.stickers.push(Sticker { name: clean_name(name), origin, file: copy.clone(), animated });
        self.store.touch();
        Ok(copy)
    }

    /// Let a sticker go from the vine (its file too, unless a message still shows it).
    fn remove_sticker(&mut self, i: usize) {
        if i >= self.store.extra.stickers.len() {
            return;
        }
        let s = self.store.extra.stickers.remove(i);
        let tag = format!("art:{}", s.file);
        let shown = self.store.channels.iter().any(|c| c.messages.iter().any(|m| m.extra.split('|').any(|t| t == tag)));
        if !shown && sticker_file_ok(&s.file) {
            let _ = std::fs::remove_file(stickers_dir().join(&s.file));
        }
        self.store.touch();
    }

    /// Whether a sticker file moves (more than one frame); looked at once.
    fn file_moves(&mut self, file: &str) -> bool {
        if let Some(m) = self.vine.moving.get(file) {
            return *m;
        }
        let m = sticker_file_ok(file) && std::fs::read(stickers_dir().join(file)).ok().and_then(|d| crate::gif::decode(&d)).map_or(false, |f| f.len() > 1);
        self.vine.moving.insert(file.to_string(), m);
        m
    }

    /// The moving pictures already here (file, name): the ones on your vine, the ones
    /// in your conversations (newest first), and GIF links seen. Forty at most.
    pub(super) fn gifs_here(&mut self) -> Vec<(String, String)> {
        let mut out: Vec<(String, String)> = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for st in self.store.extra.stickers.iter().rev() {
            if st.animated && seen.insert(st.file.clone()) {
                out.push((st.file.clone(), st.name.clone()));
            }
        }
        let mut posted: Vec<(i64, String, String)> = Vec::new();
        for c in &self.store.channels {
            for m in c.messages.iter().rev().take(400) {
                if let Some(f) = m.tag("art") {
                    posted.push((m.ts, f.to_string(), m.tag("aname").unwrap_or("gif").to_string()));
                }
            }
        }
        posted.sort_by(|a, b| b.0.cmp(&a.0));
        let links: Vec<(String, String)> =
            self.vine.links.iter().filter_map(|(u, st)| if let LinkState::Ready(f) = st { Some((f.clone(), clean_name(u.rsplit('/').next().unwrap_or("gif")))) } else { None }).collect();
        for (f, n) in posted.into_iter().map(|p| (p.1, p.2)).chain(links) {
            if out.len() >= 40 {
                break;
            }
            if sticker_file_ok(&f) && !seen.contains(&f) && self.file_moves(&f) {
                seen.insert(f.clone());
                out.push((f, n));
            }
        }
        out
    }

    /// Send a sticker from the vine into a conversation.
    pub(super) fn send_art(&mut self, ch: Id, i: usize) {
        let Some(s) = self.store.extra.stickers.get(i).cloned() else { return };
        self.post_extra(ch, String::new(), format!("art:{}|origin:{}|aname:{}", s.file, s.origin, s.name));
    }

    // ------------------------------------------------------------------ drawing them

    /// A sticker's frames as stippled dots at a size (made once).
    fn art_frames(&mut self, file: &str, px: u32) -> Option<Vec<(u64, f32)>> {
        let key = (file.to_string(), px);
        let t = self.time;
        if let Some(f) = self.vine.frames.get_mut(&key) {
            f.1 = t;
            return if f.0.is_empty() { None } else { Some(f.0.clone()) };
        }
        // a long scroll through many stickers: what has not been drawn for a while
        // gives its textures back
        if self.vine.frames.len() >= FRAMES_KEPT {
            let old: Vec<(String, u32)> = self.vine.frames.iter().filter(|(_, v)| t - v.1 > 8.0).map(|(k, _)| k.clone()).collect();
            for k in old {
                if let Some((tex, _)) = self.vine.frames.remove(&k) {
                    for (id, _) in tex {
                        self.r.drop_image(id);
                    }
                }
            }
        }
        let mut out = Vec::new();
        let data = if sticker_file_ok(file) { std::fs::read(stickers_dir().join(file)).ok() } else { None };
        if let Some(frames) = data.and_then(|d| crate::gif::decode(&d)) {
            let n = frames.len();
            let keep = n.min(24);
            for j in 0..keep {
                let f = &frames[j * n / keep];
                let (w0, h0) = (f.img.w.max(1), f.img.h.max(1));
                let s = px as f32 / w0.max(h0) as f32;
                let (w, h) = (((w0 as f32 * s).round() as u32).max(1), ((h0 as f32 * s).round() as u32).max(1));
                let small = crate::image::resize(&f.img, w, h);
                let mut mask = crate::image::stipple(&f.img, w, h, crate::image::Dither::ErrorDiffusion, anim::hash_str(file) ^ j as u64);
                for (i, p) in mask.px.chunks_exact_mut(4).enumerate() {
                    if small.px.get(i * 4 + 3).copied().unwrap_or(0) < 110 {
                        p[0] = 0;
                    }
                }
                let k = anim::hash_str(&format!("art:{file}@{px}#{j}"));
                self.r.upload_image(k, &mask, true);
                out.push((k, f.delay * n as f32 / keep as f32));
            }
        }
        self.vine.frames.insert(key, (out.clone(), t));
        (!out.is_empty()).then_some(out)
    }

    /// A sticker drawn in a rect, as dust (a moving one shifts from frame to frame).
    pub(super) fn draw_art(&mut self, file: &str, r: Rect, color: ui::Color) {
        let px = if r.w.max(r.h) > 48.0 { 128 } else { 44 };
        let Some(frames) = self.art_frames(file, px) else { return };
        // keep its shape: fit inside the rect
        let side = r.w.min(r.h);
        let rr = Rect::new(r.cx() - side * 0.5, r.cy() - side * 0.5, side, side);
        let still = self.motion() <= 0.0 || self.store.settings.reduced_motion;
        if frames.len() == 1 || still {
            self.ui.image(frames[0].0, rr, [0.0, 0.0, 1.0, 1.0], 2, color);
            return;
        }
        let total: f32 = frames.iter().map(|f| f.1).sum::<f32>().max(0.05);
        let mut at = self.time % total;
        let mut i = 0;
        while i < frames.len() && at > frames[i].1 {
            at -= frames[i].1;
            i += 1;
        }
        let i = i.min(frames.len() - 1);
        let blend = anim::smoothstep(0.55, 1.0, at / frames[i].1.max(1e-3));
        self.ui.image(frames[i].0, rr, [0.0, 0.0, 1.0, 1.0], 2, ui::with_alpha(color, color[3] * (1.0 - 0.6 * blend)));
        if blend > 0.01 {
            let next = frames[(i + 1) % frames.len()].0;
            self.ui.image(next, rr, [0.0, 0.0, 1.0, 1.0], 2, ui::with_alpha(color, color[3] * blend));
        }
        self.ui.wants_frame = true;
    }

    /// The file a GIF site's link is kept in, fetching it the first time it is seen.
    pub(super) fn link_file(&mut self, url: &str, link: &GifLink) -> Option<String> {
        if let Some(st) = self.vine.links.get_mut(url) {
            match st {
                LinkState::Ready(f) => return Some(f.clone()),
                LinkState::Failed => return None,
                LinkState::Loading(rx, _) => {
                    match rx.try_recv() {
                        Ok(Ok(f)) => *st = LinkState::Ready(f.clone()),
                        Ok(Err(_)) | Err(std::sync::mpsc::TryRecvError::Disconnected) => *st = LinkState::Failed,
                        Err(std::sync::mpsc::TryRecvError::Empty) => {}
                    }
                    self.ui.wants_frame = true;
                    return match st {
                        LinkState::Ready(f) => Some(f.clone()),
                        _ => None,
                    };
                }
            }
        }
        // kept from before: no need to ask the site again
        let file = format!("l-{:016x}.gif", anim::hash_str(url));
        if stickers_dir().join(&file).exists() {
            self.vine.links.insert(url.to_string(), LinkState::Ready(file.clone()));
            return Some(file);
        }
        // a few at a time; the rest wait their turn (the ones loading keep frames coming)
        if self.vine.links.values().filter(|s| matches!(s, LinkState::Loading(..))).count() >= LINKS_AT_ONCE {
            return None;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let (l, f) = (link.clone(), file);
        std::thread::spawn(move || {
            let _ = tx.send(fetch_link(l, f));
        });
        self.vine.links.insert(url.to_string(), LinkState::Loading(rx, self.time));
        None
    }

    /// The row of a message that carries a sticker (or a GIF site's link): the sticker
    /// as dust, reaching for the pointer when it can be plucked.
    pub(super) fn draw_art_row(&mut self, ch: Id, m: &Message, x: f32, y: f32, alpha: f32) {
        let pal = self.ui.pal;
        let ts = self.ts();
        let t = self.time;
        let size = 96.0 * ts;
        let r = Rect::new(x, y + 8.0, size, size);
        let (file, origin, name) = if let Some(f) = m.tag("art") {
            (f.to_string(), m.tag("origin").and_then(|o| o.parse::<Id>().ok()).unwrap_or(m.author), m.tag("aname").unwrap_or("sticker").to_string())
        } else if let Some((url, link)) = self.store.settings.gif_links.then(|| gif_link(&m.text)).flatten() {
            match self.link_file(&url, &link) {
                Some(f) => (f, m.author, "gif".to_string()),
                None => {
                    // on its way: a slow ring of dust where it will be (nothing if it failed)
                    if matches!(self.vine.links.get(&url), Some(LinkState::Loading(..))) {
                        for j in 0..18 {
                            let a = j as f32 / 18.0 * TAU + t * 1.6;
                            self.ui.circle(r.cx() + a.cos() * 16.0, r.cy() + a.sin() * 16.0, 0.6, ui::with_alpha(pal.soft, 0.5 * alpha));
                        }
                    }
                    return;
                }
            }
        } else {
            return;
        };
        if !sticker_file_ok(&file) {
            return;
        }
        let id = ui::id2(ui::id("art"), m.id);
        // the sticker and its save button beside it, one place for the pointer to rest
        let save = Rect::new(r.right() + 10.0, r.y + 6.0, 48.0 * ts, 20.0 * ts);
        let resp = self.ui.interact(id, Rect::new(r.x, r.y, save.right() - r.x, r.h), CursorIcon::Hand);
        let mine = origin == self.store.me;
        let lift = resp.hover_t * 2.0;
        // the origin thread knows it: tried on your own, the button dissolves into grey ash
        let ash = self.vine.ash.filter(|a| a.0 == m.id).map(|a| t - a.1).filter(|a| *a < ASH_LEN);
        let shake = match ash {
            Some(a) if self.motion() > 0.0 => (a * 38.0).sin() * 2.2 * (1.0 - (a / 0.4).min(1.0)),
            _ => 0.0,
        };
        self.draw_art(&file, Rect::new(r.x + shake, r.y - lift, r.w, r.h), ui::with_alpha(pal.ink, 0.92 * alpha));
        if ash.is_none() && resp.hover_t > 0.01 {
            let a = resp.hover_t * alpha;
            self.ui.rect(save, ui::with_alpha(pal.line, 0.5 * a), save.h * 0.5);
            let st = Style::new(Font::Regular, 11.5 * ts, ui::with_alpha(pal.ink, a));
            let tw = self.ui.measure("save", st);
            self.ui.label("save", save.cx() - tw * 0.5, save.y + 3.0 * ts, st, TextFx::None);
        }
        if let Some(a) = ash {
            let still = self.motion() <= 0.0 || self.store.settings.reduced_motion;
            for j in 0..70u64 {
                let h1 = anim::hash01(j ^ 0xa5e1);
                let h2 = anim::hash01(j ^ 0x5a3);
                let h3 = anim::hash01(j ^ 0x1c7);
                let start = h3 * 0.35;
                let u = if still { 0.5 } else { ((a - start) / (ASH_LEN - start)).clamp(0.0, 1.0) };
                if u <= 0.0 {
                    continue;
                }
                // the button's dust, sifting down and a little aside
                let x0 = save.x + save.w * h1;
                let y0 = save.y + save.h * h2;
                let fall = u * u * (40.0 + 60.0 * h3);
                let drift = (u * 5.0 + h1 * 6.0).sin() * 4.0 * u;
                let col = ui::mix(pal.dim, pal.soft, 0.35 + 0.3 * h2);
                self.ui.circle(x0 + drift, y0 + fall, 0.55 + 0.35 * h1, ui::with_alpha(col, alpha * (1.0 - u) * 0.9));
            }
            self.ui.wants_frame = true;
        }
        // someone else's: a fine tendril reaches out of it toward the pointer
        if !mine && resp.hover_t > 0.02 {
            let (mx, my) = self.ui.mouse();
            let from = (r.right() - 10.0, r.y + 14.0);
            let (dx, dy) = (mx - from.0, my - from.1);
            let d = dx.hypot(dy).max(1.0);
            let reach = (d * 0.6).min(34.0) * resp.hover_t;
            let n = 16;
            for j in 0..=n {
                let u = j as f32 / n as f32;
                let curl = (u * PI).sin() * 6.0 * (1.0 - u * 0.5) + if self.motion() > 0.0 { (t * 3.0 + u * 6.0).sin() * 1.2 * u } else { 0.0 };
                let (px, py) = (from.0 + dx / d * reach * u - dy / d * curl, from.1 + dy / d * reach * u + dx / d * curl);
                self.ui.circle(px, py, 0.55 - 0.2 * u, ui::with_alpha(pal.ink, (0.75 - 0.3 * u) * alpha * resp.hover_t));
                if j == n {
                    // a tiny open hand of dots
                    for f in 0..4 {
                        let a = (dy.atan2(dx)) + (f as f32 - 1.5) * 0.45;
                        self.ui.circle(px + a.cos() * 3.0, py + a.sin() * 3.0, 0.45, ui::with_alpha(pal.ink, 0.7 * alpha * resp.hover_t));
                    }
                }
            }
            self.ui.wants_frame = true;
        }
        if resp.clicked {
            if mine {
                // grey ash, nothing taken
                self.vine.ash = Some((m.id, t));
                self.toast_note("you cannot pluck your own fruit");
            } else {
                match self.pluck_art(&file, origin, &name) {
                    Ok(copy) => {
                        // it breaks into dust that streams across to the vine
                        let mut rng = anim::Rng::new((t * 1000.0) as u64 ^ 0x9105);
                        let dots: Vec<(f32, f32)> = (0..90).map(|_| (rng.range(-0.5, 0.5), rng.range(-0.5, 0.5))).collect();
                        self.vine.absorbs.push(Absorb { dots: dots.iter().map(|d| (r.cx() + d.0 * size, r.cy() + d.1 * size)).collect(), file: copy, born: t });
                        self.vine.linger = t + 2.5;
                        self.burst(r.cx(), r.cy(), 16, 0.6);
                    }
                    Err("own") => self.toast_note("that one is already on your vine"),
                    Err("full") => self.toast_note("your vine is full: pull a sticker off it first"),
                    Err(_) => self.toast_note("that sticker is gone"),
                }
            }
        }
        let _ = ch;
    }

    // ------------------------------------------------------------------ the vine

    /// The stem's points (from the ground up and curling over), on screen.
    fn vine_stem(&self, base: (f32, f32), grow: f32, t: f32) -> Vec<(f32, f32)> {
        let still = self.motion() <= 0.0 || self.store.settings.reduced_motion;
        let n = 64;
        let total = 360.0 * grow;
        let mut p = base;
        let mut out = vec![p];
        for i in 1..=n {
            let u = i as f32 / n as f32;
            // up, then curling over to the left like a fern's frond
            let ang = PI * 0.5 + u * u * 2.1 + if still { 0.0 } else { (t * 0.7 + u * 3.0).sin() * 0.04 * u };
            let ds = total / n as f32;
            p = (p.0 + ang.cos() * ds, p.1 - ang.sin() * ds);
            out.push(p);
        }
        out
    }

    /// Drops onto the vine (or the figure) are taken before the conversation sees them.
    pub(super) fn vine_take_drops(&mut self, host: &mut dyn Host) {
        if self.ui.input.dropped.is_empty() {
            return;
        }
        let (mx, my) = self.ui.mouse();
        let near_fig = self.corner_body_rect().map_or(false, |r| r.grow(30.0).contains(mx, my));
        let near_vine = self.vine.open.pos > 0.3 && self.vine.buds_at.iter().any(|b| (b.0 - mx).hypot(b.1 - my) < 60.0);
        if !near_fig && !near_vine {
            return;
        }
        let files: Vec<PathBuf> = self.ui.input.dropped.drain(..).collect();
        let t = self.time;
        self.vine.linger = t + 2.5;
        for path in files.iter().take(VINE_BUDS) {
            match self.import_sticker(path, host) {
                Ok((file, dots)) => {
                    let size = 70.0;
                    self.vine.absorbs.push(Absorb { dots: dots.iter().map(|d| (mx + d.0 * size, my + d.1 * size)).collect(), file, born: t });
                }
                Err("full") => {
                    // the vine is in full bloom: it bounces off and shatters
                    self.vine.reject_at = t;
                    let mut rng = anim::Rng::new((t * 1000.0) as u64 ^ 0xf011);
                    for _ in 0..60 {
                        let a = rng.range(-PI, 0.0);
                        let sp = rng.range(60.0, 260.0);
                        self.fx.push(Fx { x: mx, y: my, vx: a.cos() * sp + 120.0, vy: a.sin() * sp, life: 0.0, max: rng.range(0.4, 0.9), size: 0.7, bright: 0.8, kind: FxKind::Burst });
                    }
                    self.toast_note("your vine is in full bloom: pull a sticker off to make room");
                    break;
                }
                Err(e) => self.toast_note(e),
            }
        }
    }

    pub(super) fn vine_ui(&mut self) {
        let Some(body) = self.corner_body_rect() else { return };
        let t = self.time;
        let dt = self.ui.dt.min(0.05);
        let pal = self.ui.pal;
        let ts = self.ts();
        let still = self.motion() <= 0.0 || self.store.settings.reduced_motion;
        let (mx, my) = self.ui.mouse();
        let (w, h) = self.logical();
        let base = (body.x - 34.0, h - 12.0);
        let vine_box = Rect::new(base.0 - 230.0, base.1 - 360.0, 270.0, 360.0);
        let hovered = self.ui.input.mouse_in && (body.contains(mx, my) || (self.vine.open.pos > 0.2 && vine_box.contains(mx, my)));
        if hovered || self.vine.hold.is_some() || !self.vine.absorbs.is_empty() {
            self.vine.linger = self.vine.linger.max(t + 1.0);
        }
        let want = t < self.vine.linger && matches!(self.overlay, super::Overlay::None);
        self.vine.open.set(if want { 1.0 } else { 0.0 });
        if still {
            let tg = self.vine.open.target;
            self.vine.open.snap(tg);
        } else {
            self.vine.open.update(dt);
        }
        let grow = self.vine.open.pos.clamp(0.0, 1.0);
        if !self.vine.open.settled() || want {
            self.ui.wants_frame = true;
        }
        // the falling ones go on falling even with the vine away
        self.vine.falling.retain(|f| t - f.1 < 2.2);
        let falling = std::mem::take(&mut self.vine.falling);
        for (from, born, file) in &falling {
            let a = t - born;
            let y = (from.1 + 0.5 * 260.0 * a * a).min(h - 16.0);
            let x = from.0 + (a * 2.4).sin() * 10.0 * a;
            let wither = (1.0 - a / 2.2).max(0.0);
            self.draw_art(file, Rect::new(x - 11.0, y - 11.0, 22.0, 22.0), ui::with_alpha(ui::mix(pal.dim, pal.ink, wither * 0.5), wither));
        }
        self.vine.falling = falling;
        if grow <= 0.01 {
            self.vine.buds_at.clear();
            return;
        }
        let stem = self.vine_stem(base, grow, t);
        // the grey pulse up the stem when a 26th was refused
        let pulse = ((t - self.vine.reject_at) / 0.6).clamp(0.0, 1.0);
        for (i, p) in stem.iter().enumerate() {
            let u = i as f32 / stem.len() as f32;
            let th = 2.2 * (1.0 - u) + 0.8;
            let near = if pulse < 1.0 { (1.0 - ((u - pulse).abs() / 0.1).min(1.0)) * (1.0 - pulse) } else { 0.0 };
            let col = ui::mix(ui::mix(pal.dim, pal.soft, 0.4), pal.faint, near);
            self.ui.circle(p.0, p.1, th * 0.5 + near * 1.2, ui::with_alpha(col, 0.85 * grow));
            if i % 2 == 0 {
                self.ui.circle(p.0 + th * 0.4, p.1, 0.45, ui::with_alpha(pal.dim, 0.6 * grow));
            }
        }
        if pulse < 1.0 {
            self.ui.wants_frame = true;
        }
        // 25 buds hanging under the curl, alternately on short and long threads
        let stickers = self.store.extra.stickers.clone();
        let mut buds: Vec<((f32, f32), (f32, f32))> = Vec::with_capacity(VINE_BUDS);
        for b in 0..VINE_BUDS {
            let u = 0.42 + 0.58 * (b as f32 + 0.5) / VINE_BUDS as f32;
            let at = stem[((u * (stem.len() - 1) as f32) as usize).min(stem.len() - 1)];
            let len = if b % 2 == 0 { 12.0 } else { 34.0 };
            let sway = if still { 0.0 } else { (t * 1.1 + b as f32 * 0.9).sin() * 2.0 };
            let show = anim::smoothstep(u - 0.25, u, grow);
            buds.push((at, (at.0 + sway, at.1 + len * show)));
        }
        self.vine.buds_at = buds.iter().map(|b| b.1).collect();
        // which bud the pointer is on
        let over = if self.ui.input.mouse_in && self.vine.hold.is_none() {
            buds.iter().enumerate().map(|(i, b)| (i, (b.1 .0 - mx).hypot(b.1 .1 - my))).filter(|x| x.1 < 13.0).min_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal)).map(|x| x.0)
        } else {
            None
        };
        // the pull: hold a full bud and draw it away; past a stretch it tears off
        let down = self.ui.input.down[0];
        if self.vine.hold.is_none() && self.ui.input.pressed[0] {
            if let Some(i) = over.filter(|&i| i < stickers.len()) {
                self.vine.hold = Some(Hold { idx: i, torn: false });
            }
        }
        let mut released: Option<(usize, bool)> = None;
        if let Some(hd) = self.vine.hold.as_mut() {
            let anchor = buds.get(hd.idx).map(|b| b.0).unwrap_or(base);
            if (mx - anchor.0).hypot(my - anchor.1) > 80.0 {
                hd.torn = true;
            }
            if !down {
                released = Some((hd.idx, hd.torn));
            }
        }
        if let Some((i, torn)) = released {
            self.vine.hold = None;
            if torn {
                let col = self.column();
                let onto_chat = matches!(self.view, View::Channel(_)) && mx > col.0 - 10.0 && mx < col.0 + col.1 + 10.0;
                if let (true, View::Channel(ch)) = (onto_chat, self.view) {
                    self.send_art(ch, i);
                    self.burst(mx, my, 18, 0.7);
                } else if let Some(s) = stickers.get(i) {
                    // it withers and falls into the grass
                    self.vine.falling.push(((mx, my), t, s.file.clone()));
                    self.remove_sticker(i);
                }
            }
        }
        let stickers = self.store.extra.stickers.clone();
        for (i, (anchor, hang)) in buds.iter().enumerate() {
            let held = self.vine.hold.as_ref().filter(|hd| hd.idx == i);
            let pos = match held {
                Some(hd) if hd.torn => (mx, my),
                Some(_) => (hang.0 + (mx - hang.0) * 0.6, hang.1 + (my - hang.1) * 0.6),
                None => *hang,
            };
            // its thread (stretching while pulled)
            let tn = 6;
            for j in 0..tn {
                let u = j as f32 / tn as f32;
                if held.map_or(false, |hd| hd.torn) && u > 0.3 {
                    break;
                }
                self.ui.circle(anchor.0 + (pos.0 - anchor.0) * u, anchor.1 + (pos.1 - anchor.1) * u, 0.45, ui::with_alpha(pal.soft, 0.6 * grow));
            }
            let on = over == Some(i);
            match stickers.get(i) {
                Some(s) => {
                    let sw = self.vine.swell.get(&s.file).map_or(1.0, |at| if still { 1.0 } else { anim::spring_step(t - at, 13.0, 0.4) });
                    let r = 11.0 * sw * if on { 1.15 } else { 1.0 };
                    for j in 0..18 {
                        let a = j as f32 / 18.0 * TAU;
                        self.ui.circle(pos.0 + a.cos() * r, pos.1 + a.sin() * r * 1.1, 0.5, ui::with_alpha(pal.soft, 0.55 * grow));
                    }
                    self.draw_art(&s.file, Rect::new(pos.0 - r * 0.9, pos.1 - r * 0.9, r * 1.8, r * 1.8), ui::with_alpha(pal.ink, grow));
                    if on {
                        // a closer look, and its name
                        let big = 84.0;
                        let px = (pos.0 - big - 24.0).max(8.0);
                        let py = (pos.1 - big * 0.5).clamp(8.0, h - big - 30.0);
                        self.ui.glow(px + big * 0.5, py + big * 0.5, big * 0.7, ui::with_alpha(pal.bg, 0.7));
                        self.draw_art(&s.file, Rect::new(px, py, big, big), pal.ink);
                        let st = Style::new(Font::Regular, 12.0 * ts, ui::with_alpha(pal.soft, 1.0));
                        let nw = self.ui.measure(&s.name, st);
                        self.ui.label(&s.name, px + (big - nw) * 0.5, py + big + 4.0, st, TextFx::None);
                    }
                }
                None => {
                    // an empty bud, closed, glowing a little
                    let r = if on { 6.5 } else { 5.2 };
                    for j in 0..14 {
                        let a = j as f32 * 2.399;
                        let rr = (j as f32 / 14.0).sqrt();
                        self.ui.circle(
                            pos.0 + a.cos() * rr * r * 0.7,
                            pos.1 + a.sin() * rr * r - (1.0 - rr) * 1.8,
                            0.6,
                            ui::with_alpha(ui::mix(pal.dim, pal.soft, 0.5), (0.6 + if on { 0.35 } else { 0.0 }) * grow),
                        );
                    }
                    self.ui.glow(pos.0, pos.1, 7.0, ui::with_alpha(pal.ink, 0.07 * grow));
                }
            }
        }
        // a sticker arriving: its dust streams into its bud, which then swells
        let absorbs = std::mem::take(&mut self.vine.absorbs);
        let mut keep = Vec::new();
        for ab in absorbs {
            let a = if still { 9.0 } else { t - ab.born };
            let slot = stickers.iter().position(|s| s.file == ab.file);
            let to = slot.and_then(|i| buds.get(i)).map(|b| b.1).unwrap_or(base);
            if a >= 0.7 {
                self.vine.swell.insert(ab.file.clone(), t);
                continue;
            }
            for (j, d) in ab.dots.iter().enumerate() {
                let u = ((a - anim::hash01(j as u64 ^ 0xab50) * 0.25) / 0.45).clamp(0.0, 1.0);
                let e = u * u;
                let bow = (u * PI).sin() * 30.0 * (anim::hash01(j as u64) - 0.5);
                self.ui.circle(d.0 + (to.0 - d.0) * e + bow, d.1 + (to.1 - d.1) * e - (u * PI).sin() * 24.0, 0.6, ui::with_alpha(pal.ink, 0.85 * (1.0 - e * 0.5)));
            }
            self.ui.wants_frame = true;
            keep.push(ab);
        }
        self.vine.absorbs = keep;
        self.vine.swell.retain(|_, at| t - *at < 1.5);
        if let Some(i) = over {
            let id = ui::id2(ui::id("vine-bud"), i as u64);
            let _ = self.ui.interact(id, Rect::new(buds[i].1 .0 - 12.0, buds[i].1 .1 - 12.0, 24.0, 24.0), CursorIcon::Hand);
            if i >= stickers.len() {
                self.hints.extra.push((id, format!("an empty bud ({} of {VINE_BUDS} kept): drop a picture on the vine", stickers.len())));
            }
        }
        let _ = w;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(w: u32, h: u32, v: u8) -> RgbaImage {
        RgbaImage { w, h, px: (0..w * h).flat_map(|i| [v, (i % 251) as u8, v, 255]).collect() }
    }

    #[test]
    fn big_moving_pictures_are_made_to_fit() {
        // 600 px, 120 frames at 50 a second: too big every way
        let frames: Vec<(RgbaImage, f32)> = (0..120).map(|i| (frame(600, 400, (i * 2) as u8), 0.02)).collect();
        let (bytes, moving) = prepare(&frames).expect("it fits");
        assert!(moving);
        assert!(bytes.len() <= BIG_BYTES);
        let back = crate::gif::decode(&bytes).expect("reads back");
        assert!(back[0].img.w <= KEEP_SIDE && back[0].img.h <= KEEP_SIDE);
        assert!(back.iter().all(|f| f.delay >= STEP - 1e-3), "at most 15 a second");
        // a still picture stays still and keeps its shape
        let (b2, m2) = prepare(&[(frame(100, 50, 200), 0.1)]).unwrap();
        assert!(!m2);
        let one = crate::gif::decode(&b2).unwrap();
        assert_eq!((one[0].img.w, one[0].img.h), (100, 50));
        assert!(prepare(&[]).is_none());
    }

    #[test]
    fn giphy_answers_are_read_and_kept_to_its_hosts() {
        let json = r#"{"data":[{"title":"Happy Cat GIF","images":{"fixed_width_small":{"url":"https://media2.giphy.com/media/abc/100w.gif?cid=1&ct=g"}}},{"title":"x","images":{"fixed_width_small":{"url":"https://evil.example/x.gif"}}},{"title":"y","images":{"preview_gif":{"url":"https://i.giphy.com/media/q/giphy-preview.gif"}}}],"meta":{"status":200,"msg":"OK"}}"#;
        let r = giphy_results(json).unwrap();
        assert_eq!(r.len(), 2);
        assert_eq!(r[0].0, "https://media2.giphy.com/media/abc/100w.gif?cid=1&ct=g");
        assert_eq!(r[0].1, "happy cat gif");
        assert!(r[1].0.starts_with("https://i.giphy.com/"));
        assert!(giphy_results(r#"{"data":[],"meta":{"status":401,"msg":"Unauthorized"}}"#).is_err());
        assert_eq!(url_encode("cat & dog/?"), "cat%20%26%20dog%2F%3F");
        assert!(crate::platform::gif_host("api.giphy.com"));
    }

    #[test]
    fn only_gif_sites_links_are_taken() {
        assert_eq!(gif_link("look https://media.tenor.com/abc/x.gif !").map(|x| x.1), Some(GifLink::Direct("media.tenor.com".into(), "/abc/x.gif".into())));
        assert_eq!(gif_link("https://giphy.com/gifs/cat-happy-3o7TKSjRrfIPjeiVyM").map(|x| x.1), Some(GifLink::Direct("media.giphy.com".into(), "/media/3o7TKSjRrfIPjeiVyM/giphy.gif".into())));
        assert_eq!(gif_link("https://tenor.com/view/cat-dance-gif-123?x=1").map(|x| x.1), Some(GifLink::TenorPage("/view/cat-dance-gif-123".into())));
        assert!(gif_link("https://tenor.com.evil.example/x.gif").is_none());
        assert!(gif_link("https://eviltenor.com/x.gif").is_none());
        assert!(gif_link("http://media.tenor.com/x.gif").is_none());
        assert!(gif_link("https://giphy.com/gifs/../../etc").is_none());
        let page = r#"<meta content="https://media1.tenor.com/m/AbC/cat.gif" property="og:image"><a href="https://evil.example/x.gif">"#;
        assert_eq!(tenor_media(page), Some(("media1.tenor.com".into(), "/m/AbC/cat.gif".into())));
        assert_eq!(tenor_media("<html>nothing</html>"), None);
    }

    #[test]
    fn sticker_files_are_never_paths() {
        assert!(sticker_file_ok("s-00ff00ff00ff00ff.gif"));
        assert!(!sticker_file_ok("../s.gif"));
        assert!(!sticker_file_ok("s/../../x.gif"));
        assert!(!sticker_file_ok("s.png"));
        assert!(!sticker_file_ok(".gif"));
        assert_eq!(clean_name("My Cat|art:x"), "my cat art x");
    }
}
