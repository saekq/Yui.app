//! Screen sharing capture.
//!
//! One thread per share. Every frame is scaled to fit inside 1920x1080 and frames are
//! paced to 30 per second. Both limits are fixed here and nothing in the app can raise
//! them: a frame larger than 1920x1080 is never published, and the thread never runs
//! faster than its 30 Hz schedule (when it falls behind it drops frames, it never
//! bursts to catch up).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

pub const MAX_W: u32 = 1920;
pub const MAX_H: u32 = 1080;
pub const FPS: u32 = 30;

/// What to share.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ShareSource {
    /// The whole primary display.
    Screen,
    /// One application window: an OS handle and the title it had when listed.
    Window { id: u64, title: String },
}

impl ShareSource {
    pub fn label(&self) -> &str {
        match self {
            ShareSource::Screen => "entire screen",
            ShareSource::Window { title, .. } => title,
        }
    }
}

/// The newest captured frame. Pixels are BGRA rows, top to bottom; alpha is ignored.
#[derive(Default)]
pub struct ShareFrame {
    pub w: u32,
    pub h: u32,
    /// Grows by one with every new frame (0: nothing captured yet).
    pub seq: u64,
    pub px: Vec<u8>,
}

/// The size a `w` x `h` source is captured at: the whole picture, scaled down to fit
/// 1920x1080 with its aspect kept (never scaled up).
pub fn fit(w: u32, h: u32) -> (u32, u32) {
    if w == 0 || h == 0 {
        return (0, 0);
    }
    let s = (MAX_W as f64 / w as f64).min(MAX_H as f64 / h as f64).min(1.0);
    let tw = ((w as f64 * s).round() as u32).clamp(1, MAX_W);
    let th = ((h as f64 * s).round() as u32).clamp(1, MAX_H);
    (tw, th)
}

pub enum Grab {
    /// A new frame of this size is in the buffer.
    Frame(u32, u32),
    /// Nothing new this time (a minimised window, say), but the source is still there.
    Same,
    /// The source is gone (the window closed) or capture keeps failing.
    Gone,
}

/// Produces frames. Created on, and only used from, the capture thread.
pub trait Grabber {
    /// Capture one frame into `out` as tightly packed BGRA, at most 1920x1080.
    fn grab(&mut self, out: &mut Vec<u8>) -> Grab;
}

pub struct Capture {
    stop: Arc<AtomicBool>,
    alive: Arc<AtomicBool>,
    frame: Arc<Mutex<ShareFrame>>,
    thread: Option<JoinHandle<()>>,
}

impl Capture {
    /// Start capturing. `make` runs on the capture thread (OS capture objects belong to
    /// the thread that made them); when it returns None the share ends at once.
    pub fn start<G: Grabber + 'static>(make: impl FnOnce() -> Option<G> + Send + 'static) -> Capture {
        let stop = Arc::new(AtomicBool::new(false));
        let alive = Arc::new(AtomicBool::new(true));
        let frame = Arc::new(Mutex::new(ShareFrame::default()));
        let (stop2, alive2, frame2) = (stop.clone(), alive.clone(), frame.clone());
        let thread = std::thread::Builder::new()
            .name("yui-share".into())
            .spawn(move || {
                let Some(mut g) = make() else {
                    alive2.store(false, Ordering::Relaxed);
                    return;
                };
                let period = Duration::from_nanos(1_000_000_000 / FPS as u64);
                let mut next = Instant::now();
                let mut buf: Vec<u8> = Vec::new();
                let mut seq = 0u64;
                let mut failures = 0u32;
                while !stop2.load(Ordering::Relaxed) {
                    match g.grab(&mut buf) {
                        Grab::Frame(w, h) if w > 0 && h > 0 && w <= MAX_W && h <= MAX_H && buf.len() >= (w * h * 4) as usize => {
                            failures = 0;
                            seq += 1;
                            if let Ok(mut f) = frame2.lock() {
                                std::mem::swap(&mut f.px, &mut buf);
                                f.w = w;
                                f.h = h;
                                f.seq = seq;
                            }
                        }
                        Grab::Same => failures = 0,
                        _ => {
                            failures += 1;
                            if failures > FPS * 2 {
                                break;
                            }
                        }
                    }
                    next += period;
                    let now = Instant::now();
                    if next > now {
                        std::thread::sleep(next - now);
                    } else if now - next > period {
                        // fell behind (a slow grab): skip ahead, never burst
                        next = now;
                    }
                }
                alive2.store(false, Ordering::Relaxed);
            })
            .ok();
        if thread.is_none() {
            alive.store(false, Ordering::Relaxed);
        }
        Capture { stop, alive, frame, thread }
    }

    /// False once the source is gone or capture could not start.
    pub fn alive(&self) -> bool {
        self.alive.load(Ordering::Relaxed)
    }

    /// Hand the newest frame to `f` when it is newer than `seen`. Returns its number.
    pub fn latest(&self, seen: u64, f: &mut dyn FnMut(&ShareFrame)) -> u64 {
        let Ok(fr) = self.frame.lock() else { return seen };
        if fr.seq > 0 && fr.seq != seen {
            f(&fr);
        }
        fr.seq
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        // The thread notices within one frame and cleans up after itself. It is not
        // joined: a capture call stuck on a hung window must never freeze the app.
        self.stop.store(true, Ordering::Relaxed);
        drop(self.thread.take());
    }
}

/// A stand-in source for the test backend: a quiet, moving "desktop" (windows drifting
/// over a dark gradient and a pointer), so the whole sharing path can be exercised
/// without a real display to capture.
pub struct TestCard {
    t: f32,
}

impl TestCard {
    pub fn new() -> TestCard {
        TestCard { t: 0.0 }
    }
}

impl Grabber for TestCard {
    fn grab(&mut self, out: &mut Vec<u8>) -> Grab {
        let (w, h) = fit(1920, 1080);
        self.t += 1.0 / FPS as f32;
        let n = (w * h * 4) as usize;
        out.resize(n, 0);
        // a small game scene: a dusk sky, a low sun, hills in layers, drifting clouds and
        // a figure hopping along (colour everywhere, no flat blocks or boxes)
        let t = self.t;
        let sun = (w as f32 * 0.68, h as f32 * 0.58);
        for y in 0..h {
            let v = y as f32 / h as f32;
            for x in 0..w {
                let u = x as f32 / w as f32;
                let i = ((y * w + x) * 4) as usize;
                // the sky: deep blue overhead to warm orange at the horizon
                let k = (v / 0.62).min(1.0);
                let mut c = [0.08 + 0.92 * k * k * 0.95, 0.1 + 0.45 * k * k, 0.32 + 0.1 * (1.0 - k)];
                let ds = ((x as f32 - sun.0).powi(2) + (y as f32 - sun.1).powi(2)).sqrt() / h as f32;
                if ds < 0.09 {
                    c = [1.0, 0.86, 0.55];
                } else {
                    let g = (0.35 - ds).max(0.0) * 1.2;
                    c = [c[0] + g, c[1] + g * 0.6, c[2] + g * 0.2];
                }
                // clouds drifting across
                let cl = ((u * 7.0 + t * 0.05).sin() * (v * 23.0).sin() + (u * 13.0 - t * 0.08).sin() * 0.5).max(0.0);
                if v < 0.45 && cl > 0.75 {
                    let m = (cl - 0.75) * 2.5;
                    c = [c[0] + (0.95 - c[0]) * m, c[1] + (0.7 - c[1]) * m, c[2] + (0.75 - c[2]) * m];
                }
                // three ranges of hills, nearer ones darker and greener
                for (j, (hy, amp, freq, col)) in [(0.6, 0.05, 5.0, [0.35, 0.3, 0.5]), (0.7, 0.06, 8.0, [0.18, 0.42, 0.36]), (0.82, 0.05, 11.0, [0.1, 0.3, 0.16])].iter().enumerate() {
                    let top = hy - amp * ((u * freq + j as f32 * 1.7).sin() * 0.6 + (u * freq * 2.3).sin() * 0.4);
                    if v > top {
                        c = *col;
                        c[1] += (v - top) * 0.2;
                    }
                }
                // a little lake catching the sun
                if v > 0.86 && (u - 0.66).abs() < 0.18 - (v - 0.86) * 0.4 {
                    let s2 = 0.5 + 0.5 * (v * 140.0 + t * 2.0).sin();
                    c = [0.3 + 0.5 * s2, 0.32 + 0.3 * s2, 0.45 + 0.1 * s2];
                }
                out[i] = (c[2].clamp(0.0, 1.0) * 255.0) as u8;
                out[i + 1] = (c[1].clamp(0.0, 1.0) * 255.0) as u8;
                out[i + 2] = (c[0].clamp(0.0, 1.0) * 255.0) as u8;
                out[i + 3] = 255;
            }
        }
        // the figure, hopping along the near hill
        let fx = (w as f32 * (0.2 + 0.6 * (t * 0.07).fract())) as i32;
        let fy = (h as f32 * 0.78 - ((t * 4.0).sin().abs() * h as f32 * 0.06)) as i32;
        for y in (fy - 26).max(0)..(fy).min(h as i32) {
            for x in (fx - 9).max(0)..(fx + 9).min(w as i32) {
                let i = ((y as u32 * w + x as u32) * 4) as usize;
                let head = ((x - fx).pow(2) + (y - fy + 20).pow(2)) < 40;
                if head || (x - fx).abs() < 5 && y > fy - 16 {
                    out[i] = 60;
                    out[i + 1] = 200;
                    out[i + 2] = 255;
                }
            }
        }
        Grab::Frame(w, h)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_never_exceed_1080p() {
        assert_eq!(fit(3840, 2160), (1920, 1080));
        assert_eq!(fit(2560, 1440), (1920, 1080));
        assert_eq!(fit(1920, 1080), (1920, 1080));
        assert_eq!(fit(1920, 1200), (1728, 1080));
        assert_eq!(fit(3440, 1440), (1920, 804));
        assert_eq!(fit(800, 600), (800, 600));
        assert_eq!(fit(1080, 1920), (608, 1080));
        assert_eq!(fit(0, 10), (0, 0));
    }

    #[test]
    fn capture_is_paced_to_30_per_second() {
        struct Fast;
        impl Grabber for Fast {
            fn grab(&mut self, out: &mut Vec<u8>) -> Grab {
                out.resize(4 * 4 * 4, 7);
                Grab::Frame(4, 4)
            }
        }
        let c = Capture::start(|| Some(Fast));
        std::thread::sleep(Duration::from_millis(1000));
        let n = c.latest(0, &mut |_| {});
        drop(c);
        assert!((24..=32).contains(&n), "{n} frames in one second");
    }

    #[test]
    fn oversized_frames_are_never_published() {
        struct Huge;
        impl Grabber for Huge {
            fn grab(&mut self, out: &mut Vec<u8>) -> Grab {
                out.resize(2560 * 1440 * 4, 0);
                Grab::Frame(2560, 1440)
            }
        }
        let c = Capture::start(|| Some(Huge));
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(c.latest(0, &mut |_| panic!("a 1440p frame got through")), 0);
    }
}
