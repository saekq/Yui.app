//! Platform abstraction: windowing, input, GL context, clipboard and OS services.
//!
//! Each backend owns the main loop and calls into an [`App`]. Everything above this
//! module is platform independent.

use std::ffi::c_void;
use std::path::PathBuf;

pub mod capture;
#[cfg(any(windows, feature = "win32-typecheck"))]
pub mod win32;

pub use capture::{ShareFrame, ShareSource};
#[cfg(not(windows))]
pub mod x11;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Key {
    Escape,
    Enter,
    Tab,
    Backspace,
    Delete,
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    PageUp,
    PageDown,
    Space,
    Insert,
    F(u8),
    /// A printable key, lower-case (letters, digits, punctuation).
    Char(char),
    /// A mouse button that can be bound: 3 middle, 4 back, 5 forward.
    Mouse(u8),
    Other(u32),
}

impl Key {
    /// Shift, ctrl, alt, the system key or caps lock on its own (Windows virtual keys
    /// and X keysyms): never a binding by itself.
    pub fn lone_modifier(self) -> bool {
        matches!(self, Key::Other(0x10 | 0x11 | 0x12 | 0x14 | 0x5B | 0x5C | 0xA0..=0xA5 | 0xffe1..=0xffee))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mods {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub meta: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MouseButton {
    Left,
    Right,
    Middle,
}

/// A system wide shortcut to claim: the action's number (see `binds::ACTIONS`), the
/// combination, and whether it is held (push to talk) so letting go is reported too.
/// Nothing listens on the network for these: they go through the operating system.
/// A display, in desktop pixels.
#[derive(Clone, Debug, PartialEq)]
pub struct Monitor {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub primary: bool,
    /// The window is on this one.
    pub current: bool,
}

pub type GlobalBind = (u32, crate::binds::Chord, bool);

#[derive(Clone, Debug)]
pub enum Event {
    /// Physical framebuffer size and DPI scale (1.0 = 96 dpi).
    Resized {
        w: u32,
        h: u32,
        scale: f32,
    },
    /// Pointer position in physical pixels.
    MouseMove {
        x: f32,
        y: f32,
    },
    MouseDown {
        button: MouseButton,
        x: f32,
        y: f32,
    },
    MouseUp {
        button: MouseButton,
        x: f32,
        y: f32,
    },
    MouseLeave,
    /// Wheel movement in notches (1.0 = one classic wheel detent). Precision
    /// touchpads produce fractional values.
    Wheel {
        dx: f32,
        dy: f32,
    },
    KeyDown {
        key: Key,
        mods: Mods,
        repeat: bool,
    },
    KeyUp {
        key: Key,
        mods: Mods,
    },
    /// Committed text input.
    Text(char),
    Focus(bool),
    Minimized(bool),
    DroppedFiles(Vec<PathBuf>),
    CloseRequested,
    /// A system wide shortcut, pressed (`down`) or let go (held ones only). `id` is the
    /// number it was registered with.
    Global {
        id: u32,
        down: bool,
    },
    /// The test harness asking for something to happen in the world (a mention
    /// arriving, someone joining voice). Only the autotest build sends these.
    Test(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CursorIcon {
    Arrow,
    Hand,
    Text,
    Move,
    /// A fine cross (the pruning shears).
    Crosshair,
}

/// How the app wants to be paced after a frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pace {
    /// Something is moving: render the next frame at display rate.
    Animate,
    /// Only ambient motion: render again within this many seconds.
    Ambient(f32),
    /// Nothing changes until input arrives (or the given timeout passes).
    Idle(f32),
}

/// A decoded RGBA8 image.
#[derive(Clone)]
pub struct RgbaImage {
    pub w: u32,
    pub h: u32,
    pub px: Vec<u8>,
}

/// OS services available to the app during a frame.
pub trait Host {
    fn set_cursor(&mut self, icon: CursorIcon);
    fn clipboard_text(&mut self) -> Option<String>;
    fn set_clipboard_text(&mut self, text: &str);
    fn clipboard_image(&mut self) -> Option<RgbaImage> {
        None
    }
    /// Decode an image file with the OS codec when one exists.
    fn load_image(&mut self, path: &std::path::Path) -> Option<RgbaImage> {
        crate::image::load_basic(path)
    }
    fn open_url(&mut self, _url: &str) {}
    fn open_path(&mut self, _path: &std::path::Path) {}
    fn pick_files(&mut self) -> Vec<PathBuf> {
        Vec::new()
    }
    /// Start/stop microphone capture. Returns false if capture isn't available.
    fn set_mic_capture(&mut self, _on: bool) -> bool {
        false
    }
    /// Current microphone level (RMS, 0..1) while capturing.
    fn mic_level(&mut self) -> f32 {
        0.0
    }
    fn mic_available(&self) -> bool {
        false
    }
    /// Like `mic_level`, and hands every newly captured block of samples to `f`.
    fn mic_blocks(&mut self, f: &mut dyn FnMut(&[i16])) -> f32 {
        let _ = f;
        self.mic_level()
    }
    /// Music (the Echo Chamber): queue interleaved stereo 44.1 kHz samples. False when
    /// the queue is full for now (or there is no way to play it).
    fn music_push(&mut self, _samples: &[i16]) -> bool {
        false
    }
    /// How many frames of music are still waiting to be heard (None: no music out).
    fn music_queued(&mut self) -> Option<usize> {
        None
    }
    fn music_stop(&mut self) {}
    /// The Ghost HUD: a small see-through window over everything (a game). `Some` shows
    /// (or updates) it with a picture (premultiplied BGRA, top-down rows); `None` hides it.
    fn hud(&mut self, _frame: Option<(u32, u32, &[u8])>) {}
    /// Presses and moves on the HUD since last asked: (0 down, 1 move, 2 up, 3 left it;
    /// x, y in its pixels).
    fn hud_events(&mut self) -> Vec<(u8, i32, i32)> {
        Vec::new()
    }
    fn hud_supported(&self) -> bool {
        false
    }
    /// This frame drew nothing in the window (only the HUD moved): show the last
    /// picture as it is. True when the host will honour that.
    fn skip_present(&mut self) -> bool {
        false
    }
    fn set_title(&mut self, _title: &str) {}
    /// Claim exactly these system wide shortcuts (an empty list drops them all). Returns,
    /// in the same order, which are live: another program may own a combination.
    fn set_global_binds(&mut self, _binds: &[GlobalBind]) -> Vec<bool> {
        Vec::new()
    }
    /// False where there are no system wide shortcuts at all (the test host).
    fn global_binds_supported(&self) -> bool {
        false
    }
    /// What the person seems to be doing, looked at now and then: (1, "artist - song")
    /// listening to music, (2, "a game's title") playing a game full screen. Only the
    /// title of a music player or of the full screen window in front is read.
    fn activity(&mut self) -> Option<(u8, String)> {
        None
    }
    /// The two letter code of the country the computer is set to (from its region or
    /// language, "HU" for hu-HU), or empty when it can't tell.
    fn region(&mut self) -> String {
        let v = std::env::var("LC_ALL").or_else(|_| std::env::var("LANG")).unwrap_or_default();
        region_of(&v)
    }
    /// Whether a window other than Yui fills a whole screen in front (a game, a film,
    /// a slideshow): Yui holds still meanwhile. Only the size of the window in front is
    /// looked at.
    fn fullscreen_in_front(&mut self) -> bool {
        false
    }
    /// Fade the whole window (1 opaque, 0 gone), for the last moment before quitting.
    fn set_opacity(&mut self, _a: f32) {}
    /// The displays connected to the computer, in desktop pixels (which one holds the
    /// window is marked).
    fn monitors(&mut self) -> Vec<Monitor> {
        Vec::new()
    }
    /// Move the window to the middle of display `i` (keeping its size if it fits).
    fn move_to_monitor(&mut self, _i: usize) -> bool {
        false
    }
    /// The names of the microphones (`input`) or speakers and headphones there are.
    fn audio_devices(&mut self, _input: bool) -> Vec<String> {
        Vec::new()
    }
    /// Use this microphone or speaker from now on (None: the system's default). An
    /// open microphone is reopened on the new device.
    fn set_audio_device(&mut self, _input: bool, _name: Option<&str>) {}
    /// Things that can be shared: the screen first, then open application windows.
    fn share_sources(&mut self) -> Vec<ShareSource> {
        Vec::new()
    }
    /// Start sharing (always at most 1280x720 and 30 frames per second). False when the
    /// source cannot be captured.
    fn start_share(&mut self, _src: &ShareSource) -> bool {
        false
    }
    fn stop_share(&mut self) {}
    /// False once the shared source is gone (its window closed).
    fn share_alive(&self) -> bool {
        false
    }
    /// Hand the newest shared frame to `f` when it is newer than `seen`; returns its number.
    fn share_frame(&mut self, seen: u64, _f: &mut dyn FnMut(&ShareFrame)) -> u64 {
        seen
    }
    /// Display refresh rate in Hz, if known.
    fn refresh_rate(&self) -> f32 {
        60.0
    }
    fn renderer_info(&self) -> String {
        String::new()
    }
    /// The window has no frame of its own: Yui draws its own title bar inside it.
    fn custom_frame(&self) -> bool {
        false
    }
    /// The title bar's height and the places in it that are buttons rather than for
    /// dragging the window (device px from the window's top left: x, y, w, h).
    fn set_caption(&mut self, _height: i32, _buttons: &[(i32, i32, i32, i32)]) {}
    /// Hide the window into the system tray; its icon there brings it back.
    fn minimize_to_tray(&mut self) {}
    /// Maximized down to a window, or a window up to maximized.
    fn toggle_maximize(&mut self) {}
    fn is_maximized(&self) -> bool {
        false
    }
    fn request_quit(&mut self) {}
}

/// The application driven by a platform backend.
pub trait App {
    fn event(&mut self, e: Event, host: &mut dyn Host);
    /// Render one frame into the current GL context. `dt` is in seconds.
    fn frame(&mut self, host: &mut dyn Host, dt: f32) -> Pace;
    /// Called once before the process exits.
    fn shutdown(&mut self) {}
}

pub type GlLoader<'a> = &'a dyn Fn(&str) -> *const c_void;

/// Fill `buf` from the operating system's secure random source. False when there is
/// none (nothing that needs secrecy may go ahead then).
pub fn os_random(buf: &mut [u8]) -> bool {
    #[cfg(windows)]
    {
        win32::os_random(buf)
    }
    #[cfg(not(windows))]
    {
        use std::io::Read;
        std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(buf)).is_ok()
    }
}

/// Read a sound file as 44.1 kHz stereo (WAV here; on Windows anything the system can
/// play, MP3 too). Slow: call it from a worker thread.
pub fn decode_audio(path: &std::path::Path) -> Option<Vec<i16>> {
    let len = std::fs::metadata(path).ok()?.len();
    if len > 256 << 20 {
        return None;
    }
    let head = {
        use std::io::Read;
        let mut f = std::fs::File::open(path).ok()?;
        let mut b = [0u8; 12];
        let n = f.read(&mut b).ok()?;
        b[..n].to_vec()
    };
    if head.starts_with(b"RIFF") {
        if let Some(p) = std::fs::read(path).ok().and_then(|d| crate::audio::decode_wav(&d)) {
            return Some(p);
        }
    }
    #[cfg(windows)]
    {
        win32::decode_media(path)
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// Run the platform main loop. `make_app` is called once the GL context is current.
pub fn run(title: &str, make_app: impl FnOnce(GlLoader, &mut dyn Host, u32, u32, f32) -> Box<dyn App>) {
    #[cfg(windows)]
    {
        win32::run(title, make_app);
    }
    #[cfg(not(windows))]
    {
        x11::run(title, make_app);
    }
}

/// Encode a str as a NUL-terminated UTF-16 buffer (works on every host).
#[allow(dead_code)]
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// A web link that is safe to hand to the system: http or https only, and every
/// character outside the plain URL set percent-encoded (quotes, spaces, control
/// characters, non-ASCII). Anything else (file:, javascript:, ...) is refused.
pub fn safe_web_url(url: &str) -> Option<String> {
    let t = url.trim();
    let lower = t.to_ascii_lowercase();
    let rest = if lower.starts_with("https://") {
        &t[8..]
    } else if lower.starts_with("http://") {
        &t[7..]
    } else {
        return None;
    };
    if rest.is_empty() || rest.starts_with('/') {
        return None;
    }
    let scheme = if lower.starts_with("https://") { "https://" } else { "http://" };
    let mut out = String::with_capacity(t.len() + 8);
    out.push_str(scheme);
    for b in rest.bytes() {
        let keep = b.is_ascii_alphanumeric() || b"-._~:/?#[]@!$&'()*+,;=%".contains(&b);
        if keep {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    if out.len() > 4096 {
        return None;
    }
    Some(out)
}

/// "hu_HU.UTF-8" or "hu-HU" to "HU" (empty when there is no country part).
pub fn region_of(locale: &str) -> String {
    let base = locale.split('.').next().unwrap_or("");
    let part = base.split(|c| c == '_' || c == '-').nth(1).unwrap_or("");
    if part.len() == 2 && part.chars().all(|c| c.is_ascii_alphabetic()) {
        part.to_ascii_uppercase()
    } else {
        String::new()
    }
}

/// What a fetch brought back: the thing itself, or where it has moved to.
pub enum Fetched {
    Body(Vec<u8>),
    Moved(String),
}

/// The only places Yui fetches anything from: the two GIF sites, for their links in a
/// conversation (and only while that setting is on).
pub fn gif_host(host: &str) -> bool {
    matches!(
        host.to_ascii_lowercase().as_str(),
        "tenor.com"
            | "www.tenor.com"
            | "media.tenor.com"
            | "media1.tenor.com"
            | "c.tenor.com"
            | "giphy.com"
            | "www.giphy.com"
            | "media.giphy.com"
            | "media0.giphy.com"
            | "media1.giphy.com"
            | "media2.giphy.com"
            | "media3.giphy.com"
            | "media4.giphy.com"
            | "i.giphy.com"
            | "api.giphy.com"
    )
}

/// An https address as its host and path (nothing else is taken).
/// In an .ico file, the image best for a size in pixels: the smallest that is at least
/// that big, else the biggest. (Its bytes are what CreateIconFromResourceEx takes.)
pub fn icon_entry(ico: &[u8], want: u32) -> Option<&[u8]> {
    if ico.len() < 6 || ico[2] != 1 || ico[3] != 0 {
        return None;
    }
    let n = u16::from_le_bytes([ico[4], ico[5]]) as usize;
    let mut best: Option<(u32, &[u8])> = None;
    for i in 0..n.min(32) {
        let d = ico.get(6 + i * 16..6 + i * 16 + 16)?;
        let w = if d[0] == 0 { 256 } else { d[0] as u32 };
        let len = u32::from_le_bytes([d[8], d[9], d[10], d[11]]) as usize;
        let off = u32::from_le_bytes([d[12], d[13], d[14], d[15]]) as usize;
        let Some(data) = ico.get(off..off.saturating_add(len)) else { continue };
        let better = match best {
            None => true,
            Some((bw, _)) => (w >= want && (bw < want || w < bw)) || (bw < want && w > bw),
        };
        if better {
            best = Some((w, data));
        }
    }
    best.map(|b| b.1)
}

pub fn https_parts(url: &str) -> Option<(String, String)> {
    let rest = url.trim().strip_prefix("https://")?;
    let (host, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    let ok = !host.is_empty() && host.len() < 100 && host.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-');
    (ok && path.len() < 2000 && !path.chars().any(|c| c.is_control() || c == ' ')).then(|| (host.to_ascii_lowercase(), path.to_string()))
}

/// GET https://{host}{path} from a GIF site, at most `limit` bytes, following at most
/// three redirects and only ones that stay on those sites. Blocking: call it from a
/// worker thread. Only Windows has a way out (WinHTTP); elsewhere a test can stand a
/// file in for the answer (YUI_HTTPS_FIXTURE).
pub fn https_get(host: &str, path: &str, limit: usize) -> Result<Vec<u8>, String> {
    #[allow(unused_mut)]
    let (mut host, mut path) = (host.to_string(), path.to_string());
    for _ in 0..4 {
        if !gif_host(&host) {
            return Err("not a place Yui fetches from".into());
        }
        // the test harness stands a file in for the site; a real build never reads it
        #[cfg(any(test, feature = "autotest"))]
        if let Ok(f) = std::env::var(if host == "api.giphy.com" { "YUI_HTTPS_FIXTURE_API" } else { "YUI_HTTPS_FIXTURE" }) {
            return std::fs::read(f).map_err(|e| e.to_string());
        }
        #[cfg(windows)]
        {
            match win32::https_get(&host, &path, limit)? {
                Fetched::Body(b) => return Ok(b),
                Fetched::Moved(url) => {
                    let (h, p) = if url.starts_with('/') { (host.clone(), url) } else { https_parts(&url).ok_or_else(|| "it moved somewhere Yui does not go".to_string())? };
                    host = h;
                    path = p;
                }
            }
        }
        #[cfg(not(windows))]
        {
            let _ = (&path, limit);
            return Err("there is no network here".into());
        }
    }
    Err("it moved too many times".into())
}
