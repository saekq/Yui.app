//! X11 + GLX backend for Linux. Xlib and libGL are loaded at runtime with `dlopen`,
//! so building needs no system development packages.

#![allow(non_snake_case, non_upper_case_globals, clippy::missing_safety_doc)]

use super::*;
use std::ffi::{c_char, c_int, c_long, c_uint, c_ulong, CString};
use std::time::{Duration, Instant};

type Display = c_void;
type Window = c_ulong;
type Atom = c_ulong;
type KeySym = c_ulong;
type GlxContext = *mut c_void;

#[repr(C)]
struct XVisualInfo {
    visual: *mut c_void,
    visualid: c_ulong,
    screen: c_int,
    depth: c_int,
    class: c_int,
    red_mask: c_ulong,
    green_mask: c_ulong,
    blue_mask: c_ulong,
    colormap_size: c_int,
    bits_per_rgb: c_int,
}

#[repr(C)]
struct XSetWindowAttributes {
    background_pixmap: c_ulong,
    background_pixel: c_ulong,
    border_pixmap: c_ulong,
    border_pixel: c_ulong,
    bit_gravity: c_int,
    win_gravity: c_int,
    backing_store: c_int,
    backing_planes: c_ulong,
    backing_pixel: c_ulong,
    save_under: c_int,
    event_mask: c_long,
    do_not_propagate_mask: c_long,
    override_redirect: c_int,
    colormap: c_ulong,
    cursor: c_ulong,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct XEvent {
    data: [c_long; 24],
}

#[repr(C)]
struct XKeyEvent {
    type_: c_int,
    serial: c_ulong,
    send_event: c_int,
    display: *mut Display,
    window: Window,
    root: Window,
    subwindow: Window,
    time: c_ulong,
    x: c_int,
    y: c_int,
    x_root: c_int,
    y_root: c_int,
    state: c_uint,
    keycode: c_uint,
    same_screen: c_int,
}

#[repr(C)]
struct XButtonEvent {
    type_: c_int,
    serial: c_ulong,
    send_event: c_int,
    display: *mut Display,
    window: Window,
    root: Window,
    subwindow: Window,
    time: c_ulong,
    x: c_int,
    y: c_int,
    x_root: c_int,
    y_root: c_int,
    state: c_uint,
    button: c_uint,
    same_screen: c_int,
}

#[repr(C)]
struct XMotionEvent {
    type_: c_int,
    serial: c_ulong,
    send_event: c_int,
    display: *mut Display,
    window: Window,
    root: Window,
    subwindow: Window,
    time: c_ulong,
    x: c_int,
    y: c_int,
    x_root: c_int,
    y_root: c_int,
    state: c_uint,
    is_hint: c_char,
    same_screen: c_int,
}

#[repr(C)]
struct XConfigureEvent {
    type_: c_int,
    serial: c_ulong,
    send_event: c_int,
    display: *mut Display,
    event: Window,
    window: Window,
    x: c_int,
    y: c_int,
    width: c_int,
    height: c_int,
    border_width: c_int,
    above: Window,
    override_redirect: c_int,
}

#[repr(C)]
struct XClientMessageEvent {
    type_: c_int,
    serial: c_ulong,
    send_event: c_int,
    display: *mut Display,
    window: Window,
    message_type: Atom,
    format: c_int,
    data: [c_long; 5],
}

#[repr(C)]
struct PollFd {
    fd: c_int,
    events: i16,
    revents: i16,
}

extern "C" {
    fn dlopen(filename: *const c_char, flag: c_int) -> *mut c_void;
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
    fn poll(fds: *mut PollFd, nfds: c_ulong, timeout: c_int) -> c_int;
}

const RTLD_NOW: c_int = 2;

// Event types and masks.
const KeyPress: c_int = 2;
const KeyRelease: c_int = 3;
const ButtonPress: c_int = 4;
const ButtonRelease: c_int = 5;
const MotionNotify: c_int = 6;
const LeaveNotify: c_int = 8;
const FocusIn: c_int = 9;
const FocusOut: c_int = 10;
const ConfigureNotify: c_int = 22;
const ClientMessage: c_int = 33;
const MapNotify: c_int = 19;
const UnmapNotify: c_int = 18;

const KEY_MASKS: c_long = (1 << 0) | (1 << 1) | (1 << 2) | (1 << 3) | (1 << 5) | (1 << 6) | (1 << 15) | (1 << 17) | (1 << 21);

macro_rules! dl_table {
    ($name:ident { $( $f:ident : fn($($a:ty),*) $(-> $r:ty)? ;)* }) => {
        struct $name { $( $f: unsafe extern "C" fn($($a),*) $(-> $r)?, )* }
        impl $name {
            unsafe fn load(lib: *mut c_void) -> Result<Self, String> {
                Ok($name { $( $f: {
                    let n = CString::new(stringify!($f)).unwrap();
                    let p = dlsym(lib, n.as_ptr());
                    if p.is_null() { return Err(format!("missing symbol {}", stringify!($f))); }
                    std::mem::transmute::<*mut c_void, unsafe extern "C" fn($($a),*) $(-> $r)?>(p)
                }, )* })
            }
        }
    };
}

dl_table!(Xlib {
    XOpenDisplay: fn(*const c_char) -> *mut Display;
    XDefaultScreen: fn(*mut Display) -> c_int;
    XRootWindow: fn(*mut Display, c_int) -> Window;
    XCreateColormap: fn(*mut Display, Window, *mut c_void, c_int) -> c_ulong;
    XCreateWindow: fn(*mut Display, Window, c_int, c_int, c_uint, c_uint, c_uint, c_int, c_uint, *mut c_void, c_ulong, *mut XSetWindowAttributes) -> Window;
    XMapWindow: fn(*mut Display, Window) -> c_int;
    XStoreName: fn(*mut Display, Window, *const c_char) -> c_int;
    XInternAtom: fn(*mut Display, *const c_char, c_int) -> Atom;
    XSetWMProtocols: fn(*mut Display, Window, *mut Atom, c_int) -> c_int;
    XPending: fn(*mut Display) -> c_int;
    XNextEvent: fn(*mut Display, *mut XEvent) -> c_int;
    XLookupString: fn(*mut XKeyEvent, *mut c_char, c_int, *mut KeySym, *mut c_void) -> c_int;
    XConnectionNumber: fn(*mut Display) -> c_int;
    XFlush: fn(*mut Display) -> c_int;
    XCreateFontCursor: fn(*mut Display, c_uint) -> c_ulong;
    XDefineCursor: fn(*mut Display, Window, c_ulong) -> c_int;
    XDestroyWindow: fn(*mut Display, Window) -> c_int;
    XCloseDisplay: fn(*mut Display) -> c_int;
    XkbSetDetectableAutoRepeat: fn(*mut Display, c_int, *mut c_int) -> c_int;
});

dl_table!(Glx {
    glXChooseVisual: fn(*mut Display, c_int, *mut c_int) -> *mut XVisualInfo;
    glXCreateContext: fn(*mut Display, *mut XVisualInfo, GlxContext, c_int) -> GlxContext;
    glXMakeCurrent: fn(*mut Display, Window, GlxContext) -> c_int;
    glXSwapBuffers: fn(*mut Display, Window);
    glXGetProcAddressARB: fn(*const u8) -> *const c_void;
    glXDestroyContext: fn(*mut Display, GlxContext);
});

struct X11Host {
    x: *const Xlib,
    dpy: *mut Display,
    win: Window,
    clipboard: String,
    cursor: CursorIcon,
    cursors: [c_ulong; 5],
    quit: bool,
    title: String,
    /// This backend is for tests: sharing shows a moving test card, not the display.
    share: Option<super::capture::Capture>,
    /// With YUI_TEST_MIC set, a microphone that "speaks": short syllables and pauses.
    mic: Option<TestMic>,
    /// Pretend displays for scripted runs (a wide one and a laptop): which holds us.
    screen: usize,
}

/// A stand-in voice for scripted runs: a hum shaped into syllables.
struct TestMic {
    born: std::time::Instant,
    on: bool,
    phase: f32,
    level: f32,
}

impl TestMic {
    fn block(&mut self) -> Vec<i16> {
        let t = self.born.elapsed().as_secs_f32();
        // about four syllables a second, a breath every couple of seconds
        let syl = (t * 4.1 * std::f32::consts::TAU).sin().max(0.0).powf(0.6);
        let phrase = if (t * 0.45 * std::f32::consts::TAU).sin() > -0.55 { 1.0 } else { 0.0 };
        let amp = 0.32 * syl * phrase;
        let n = 441;
        let mut out = Vec::with_capacity(n);
        let mut sum = 0.0f32;
        for _ in 0..n {
            self.phase += 170.0 / 22050.0 * std::f32::consts::TAU;
            let v = (self.phase.sin() * 0.7 + (self.phase * 2.0).sin() * 0.3) * amp;
            sum += v * v;
            out.push((v * 32767.0) as i16);
        }
        self.phase %= std::f32::consts::TAU;
        self.level = (sum / n as f32).sqrt();
        out
    }
}

impl Host for X11Host {
    fn custom_frame(&self) -> bool {
        cfg!(feature = "autotest")
    }
    fn share_sources(&mut self) -> Vec<ShareSource> {
        vec![ShareSource::Screen, ShareSource::Window { id: 1, title: "test card".into() }]
    }
    fn start_share(&mut self, _src: &ShareSource) -> bool {
        self.share = Some(super::capture::Capture::start(|| Some(super::capture::TestCard::new())));
        true
    }
    fn stop_share(&mut self) {
        self.share = None;
    }
    fn set_mic_capture(&mut self, on: bool) -> bool {
        match self.mic.as_mut() {
            Some(m) => {
                m.on = on;
                true
            }
            None => false,
        }
    }
    fn mic_available(&self) -> bool {
        self.mic.is_some()
    }
    fn monitors(&mut self) -> Vec<crate::platform::Monitor> {
        [(0, 0, 2560, 1080, true), (2560, 200, 1440, 900, false)]
            .iter()
            .enumerate()
            .map(|(i, &(x, y, w, h, primary))| crate::platform::Monitor { x, y, w, h, primary, current: i == self.screen })
            .collect()
    }
    fn move_to_monitor(&mut self, i: usize) -> bool {
        if i < 2 {
            self.screen = i;
        }
        i < 2
    }
    fn audio_devices(&mut self, input: bool) -> Vec<String> {
        let names: &[&str] = if input { &["studio microphone", "headset microphone", "webcam microphone"] } else { &["speakers", "studio headphones", "headset"] };
        names.iter().map(|s| s.to_string()).collect()
    }
    fn mic_level(&mut self) -> f32 {
        match self.mic.as_mut() {
            Some(m) if m.on => {
                m.block();
                m.level
            }
            _ => 0.0,
        }
    }
    fn mic_blocks(&mut self, f: &mut dyn FnMut(&[i16])) -> f32 {
        match self.mic.as_mut() {
            Some(m) if m.on => {
                let b = m.block();
                f(&b);
                m.level
            }
            _ => 0.0,
        }
    }
    fn share_alive(&self) -> bool {
        self.share.as_ref().map_or(false, |c| c.alive())
    }
    fn share_frame(&mut self, seen: u64, f: &mut dyn FnMut(&ShareFrame)) -> u64 {
        self.share.as_ref().map_or(seen, |c| c.latest(seen, f))
    }
    fn set_cursor(&mut self, icon: CursorIcon) {
        if icon == self.cursor {
            return;
        }
        self.cursor = icon;
        let idx = match icon {
            CursorIcon::Arrow => 0,
            CursorIcon::Hand => 1,
            CursorIcon::Text => 2,
            CursorIcon::Move => 3,
            CursorIcon::Crosshair => 4,
        };
        unsafe {
            let x = &*self.x;
            if self.cursors[idx] == 0 {
                let shape = [68u32, 60, 152, 52, 34][idx];
                self.cursors[idx] = (x.XCreateFontCursor)(self.dpy, shape);
            }
            (x.XDefineCursor)(self.dpy, self.win, self.cursors[idx]);
        }
    }
    fn clipboard_text(&mut self) -> Option<String> {
        if self.clipboard.is_empty() {
            None
        } else {
            Some(self.clipboard.clone())
        }
    }
    fn set_clipboard_text(&mut self, text: &str) {
        self.clipboard = text.to_string();
    }
    /// No native file dialog here; test builds can name files with YUI_PICK (';' separated).
    fn pick_files(&mut self) -> Vec<PathBuf> {
        if !cfg!(feature = "autotest") {
            return Vec::new();
        }
        std::env::var("YUI_PICK").map(|v| v.split(';').filter(|s| !s.is_empty()).map(PathBuf::from).collect()).unwrap_or_default()
    }
    fn set_title(&mut self, title: &str) {
        if title == self.title {
            return;
        }
        self.title = title.to_string();
        if let Ok(c) = CString::new(title) {
            unsafe { ((*self.x).XStoreName)(self.dpy, self.win, c.as_ptr()) };
        }
    }
    fn request_quit(&mut self) {
        self.quit = true;
    }
}

fn keysym_to_key(ks: KeySym) -> Key {
    match ks {
        0xff1b => Key::Escape,
        0xff0d | 0xff8d => Key::Enter,
        0xff09 | 0xfe20 => Key::Tab,
        0xff08 => Key::Backspace,
        0xffff => Key::Delete,
        0xff51 => Key::Left,
        0xff52 => Key::Up,
        0xff53 => Key::Right,
        0xff54 => Key::Down,
        0xff50 => Key::Home,
        0xff57 => Key::End,
        0xff55 => Key::PageUp,
        0xff56 => Key::PageDown,
        0xff63 => Key::Insert,
        0x20 => Key::Space,
        0xffbe..=0xffd5 => Key::F((ks - 0xffbe + 1) as u8),
        0x21..=0x7e => Key::Char((ks as u8 as char).to_ascii_lowercase()),
        _ => Key::Other(ks as u32),
    }
}

/// Unicode for keysyms beyond Latin-1 that matter for typing (Latin-2 + Unicode keysyms).
fn keysym_unicode(ks: KeySym) -> Option<char> {
    if ks & 0xff00_0000 == 0x0100_0000 {
        return char::from_u32((ks & 0x00ff_ffff) as u32);
    }
    let c = match ks {
        0x1f5 => 0x151,
        0x1d5 => 0x150,
        0x1fb => 0x171,
        0x1db => 0x170,
        0x20ac => 0x20ac,
        _ => return None,
    };
    char::from_u32(c)
}

fn mods_from_state(state: c_uint) -> Mods {
    Mods { shift: state & 1 != 0, ctrl: state & 4 != 0, alt: state & 8 != 0, meta: state & 64 != 0 }
}

pub fn run(title: &str, make_app: impl FnOnce(GlLoader, &mut dyn Host, u32, u32, f32) -> Box<dyn App>) {
    unsafe {
        let libx = dlopen(c"libX11.so.6".as_ptr(), RTLD_NOW);
        let libgl = dlopen(c"libGL.so.1".as_ptr(), RTLD_NOW);
        if libx.is_null() || libgl.is_null() {
            eprintln!("yui: could not load libX11.so.6 / libGL.so.1");
            std::process::exit(1);
        }
        let x = match Xlib::load(libx) {
            Ok(x) => Box::new(x),
            Err(e) => {
                eprintln!("yui: {e}");
                std::process::exit(1)
            }
        };
        let glx = match Glx::load(libgl) {
            Ok(g) => g,
            Err(e) => {
                eprintln!("yui: {e}");
                std::process::exit(1)
            }
        };
        let dpy = (x.XOpenDisplay)(std::ptr::null());
        if dpy.is_null() {
            eprintln!("yui: cannot open X display");
            std::process::exit(1);
        }
        let screen = (x.XDefaultScreen)(dpy);
        let root = (x.XRootWindow)(dpy, screen);
        // GLX_RGBA, GLX_DOUBLEBUFFER, GLX_RED/GREEN/BLUE_SIZE 8, GLX_ALPHA_SIZE 8, None
        let mut attribs: [c_int; 11] = [4, 5, 8, 8, 9, 8, 10, 8, 11, 8, 0];
        let mut vi = (glx.glXChooseVisual)(dpy, screen, attribs.as_mut_ptr());
        if vi.is_null() {
            let mut fallback: [c_int; 3] = [4, 5, 0];
            vi = (glx.glXChooseVisual)(dpy, screen, fallback.as_mut_ptr());
        }
        if vi.is_null() {
            eprintln!("yui: no suitable GLX visual");
            std::process::exit(1);
        }
        let (w, h) = std::env::var("YUI_SIZE")
            .ok()
            .and_then(|s| {
                let mut it = s.split('x');
                Some((it.next()?.parse().ok()?, it.next()?.parse().ok()?))
            })
            .unwrap_or((1440u32, 860u32));
        let scale: f32 = std::env::var("YUI_SCALE").ok().and_then(|s| s.parse().ok()).unwrap_or(1.0);
        let cmap = (x.XCreateColormap)(dpy, root, (*vi).visual, 0);
        let mut swa: XSetWindowAttributes = std::mem::zeroed();
        swa.colormap = cmap;
        swa.event_mask = KEY_MASKS;
        swa.background_pixel = 0x2a282c;
        let win = (x.XCreateWindow)(
            dpy,
            root,
            0,
            0,
            w,
            h,
            0,
            (*vi).depth,
            1, // InputOutput
            (*vi).visual,
            (1 << 13) | (1 << 11) | (1 << 1), // CWColormap | CWEventMask | CWBackPixel
            &mut swa,
        );
        let ctitle = CString::new(title).unwrap_or_default();
        (x.XStoreName)(dpy, win, ctitle.as_ptr());
        let mut wm_delete = (x.XInternAtom)(dpy, c"WM_DELETE_WINDOW".as_ptr(), 0);
        (x.XSetWMProtocols)(dpy, win, &mut wm_delete, 1);
        let mut supported = 0;
        (x.XkbSetDetectableAutoRepeat)(dpy, 1, &mut supported);
        (x.XMapWindow)(dpy, win);
        let ctx = (glx.glXCreateContext)(dpy, vi, std::ptr::null_mut(), 1);
        if ctx.is_null() {
            eprintln!("yui: glXCreateContext failed");
            std::process::exit(1);
        }
        (glx.glXMakeCurrent)(dpy, win, ctx);
        let gpa = glx.glXGetProcAddressARB;
        let loader = move |name: &str| -> *const c_void {
            let c = CString::new(name).unwrap();
            gpa(c.as_ptr() as *const u8)
        };
        // Try to enable vsync (GLX_MESA_swap_control); harmless when absent.
        let autotest = cfg!(feature = "autotest") && std::env::var("YUI_AUTOTEST").is_ok();
        let swap_mesa = loader("glXSwapIntervalMESA");
        let mut vsync = false;
        if !swap_mesa.is_null() && !autotest {
            let f: unsafe extern "C" fn(c_uint) -> c_int = std::mem::transmute(swap_mesa);
            vsync = f(1) == 0;
        }

        let xptr: *const Xlib = &*x;
        let mut host = X11Host {
            x: xptr,
            dpy,
            win,
            // the test harness can start with something on the clipboard
            clipboard: std::env::var("YUI_CLIPBOARD").unwrap_or_default(),
            cursor: CursorIcon::Arrow,
            cursors: [0; 5],
            quit: false,
            title: title.to_string(),
            share: None,
            mic: std::env::var_os("YUI_TEST_MIC").map(|_| TestMic { born: std::time::Instant::now(), on: false, phase: 0.0, level: 0.0 }),
            screen: 0,
        };
        let mut app = make_app(&loader, &mut host, w, h, scale);
        app.event(Event::Resized { w, h, scale }, &mut host);

        let fd = (x.XConnectionNumber)(dpy);
        let mut last = Instant::now();
        let mut cur_w = w;
        let mut cur_h = h;
        let mut held: std::collections::HashSet<c_uint> = Default::default();
        let mut pace = Pace::Animate;
        let frame_target = Duration::from_micros(16_667);
        'main: loop {
            // Wait for input or the next frame deadline.
            let timeout_ms: c_int = match pace {
                Pace::Animate => 0,
                Pace::Ambient(s) | Pace::Idle(s) => (s * 1000.0) as c_int,
            };
            if (x.XPending)(dpy) == 0 && timeout_ms > 0 {
                let mut pfd = PollFd { fd, events: 1, revents: 0 };
                poll(&mut pfd, 1, timeout_ms);
            }
            while (x.XPending)(dpy) > 0 {
                let mut ev = XEvent { data: [0; 24] };
                (x.XNextEvent)(dpy, &mut ev);
                let ty = ev.data[0] as c_int;
                let evp = &mut ev as *mut XEvent;
                match ty {
                    ConfigureNotify => {
                        let ce = &*(evp as *const XConfigureEvent);
                        let (nw, nh) = (ce.width.max(1) as u32, ce.height.max(1) as u32);
                        if nw != cur_w || nh != cur_h {
                            cur_w = nw;
                            cur_h = nh;
                            app.event(Event::Resized { w: nw, h: nh, scale }, &mut host);
                        }
                    }
                    MotionNotify => {
                        let me = &*(evp as *const XMotionEvent);
                        app.event(Event::MouseMove { x: me.x as f32, y: me.y as f32 }, &mut host);
                    }
                    ButtonPress | ButtonRelease => {
                        let be = &*(evp as *const XButtonEvent);
                        let (bx, by) = (be.x as f32, be.y as f32);
                        match be.button {
                            4 | 5 | 6 | 7 => {
                                if ty == ButtonPress {
                                    let (dx, dy) = match be.button {
                                        4 => (0.0, 1.0),
                                        5 => (0.0, -1.0),
                                        6 => (1.0, 0.0),
                                        _ => (-1.0, 0.0),
                                    };
                                    app.event(Event::Wheel { dx, dy }, &mut host);
                                }
                            }
                            8 | 9 => {
                                // side buttons bind like keys: 4 back, 5 forward
                                let key = Key::Mouse(if be.button == 8 { 4 } else { 5 });
                                let mods = mods_from_state(be.state);
                                let e = if ty == ButtonPress { Event::KeyDown { key, mods, repeat: false } } else { Event::KeyUp { key, mods } };
                                app.event(e, &mut host);
                            }
                            b => {
                                let button = match b {
                                    1 => MouseButton::Left,
                                    2 => MouseButton::Middle,
                                    _ => MouseButton::Right,
                                };
                                let e = if ty == ButtonPress { Event::MouseDown { button, x: bx, y: by } } else { Event::MouseUp { button, x: bx, y: by } };
                                app.event(e, &mut host);
                            }
                        }
                    }
                    KeyPress | KeyRelease => {
                        let ke = &mut *(evp as *mut XKeyEvent);
                        let mut buf = [0 as c_char; 32];
                        let mut ks: KeySym = 0;
                        let n = (x.XLookupString)(ke, buf.as_mut_ptr(), 32, &mut ks, std::ptr::null_mut());
                        let mods = mods_from_state(ke.state);
                        let key = keysym_to_key(ks);
                        if ty == KeyPress {
                            let repeat = !held.insert(ke.keycode);
                            app.event(Event::KeyDown { key, mods, repeat }, &mut host);
                            if !mods.ctrl && !mods.alt {
                                if let Some(c) = keysym_unicode(ks) {
                                    app.event(Event::Text(c), &mut host);
                                } else if n > 0 {
                                    let b = buf[0] as u8;
                                    if b >= 0x20 && b != 0x7f {
                                        app.event(Event::Text(b as char), &mut host);
                                    }
                                }
                            }
                        } else {
                            held.remove(&ke.keycode);
                            app.event(Event::KeyUp { key, mods }, &mut host);
                        }
                    }
                    LeaveNotify => app.event(Event::MouseLeave, &mut host),
                    FocusIn => app.event(Event::Focus(true), &mut host),
                    FocusOut => {
                        held.clear();
                        app.event(Event::Focus(false), &mut host)
                    }
                    MapNotify => app.event(Event::Minimized(false), &mut host),
                    UnmapNotify => app.event(Event::Minimized(true), &mut host),
                    ClientMessage => {
                        let cm = &*(evp as *const XClientMessageEvent);
                        if cm.data[0] as Atom == wm_delete {
                            app.event(Event::CloseRequested, &mut host);
                        }
                    }
                    _ => {}
                }
            }
            if host.quit {
                break 'main;
            }
            let now = Instant::now();
            let dt = (now - last).as_secs_f32();
            last = now;
            pace = app.frame(&mut host, dt);
            (glx.glXSwapBuffers)(dpy, win);
            if host.quit {
                break 'main;
            }
            if !vsync && !autotest {
                let spent = Instant::now() - now;
                if spent < frame_target {
                    std::thread::sleep(frame_target - spent);
                }
            }
        }
        app.shutdown();
        (glx.glXMakeCurrent)(dpy, 0, std::ptr::null_mut());
        (glx.glXDestroyContext)(dpy, ctx);
        (x.XDestroyWindow)(dpy, win);
        (x.XFlush)(dpy);
        (x.XCloseDisplay)(dpy);
    }
}
