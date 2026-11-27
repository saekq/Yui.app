//! Motion primitives: springs, analytic spring responses for staggered "bouncy"
//! entrances, easing curves, and the smooth scroller used by every scrolling surface.

#![allow(dead_code)]

/// A damped spring integrated with fixed sub-steps (frame-rate independent).
#[derive(Clone, Copy, Debug)]
pub struct Spring {
    pub pos: f32,
    pub vel: f32,
    pub target: f32,
    /// Angular frequency (rad/s): how fast it moves.
    pub omega: f32,
    /// Damping ratio: < 1 overshoots (bouncy), 1 is critically damped.
    pub zeta: f32,
}

pub const BOUNCY: (f32, f32) = (20.0, 0.42);

/// Springs in Apple's terms: `response` is the period in seconds, `damping` the ratio.
pub const fn apple(response: f32, damping: f32) -> (f32, f32) {
    (std::f32::consts::TAU / response, damping)
}
/// Things that just arrived or were touched, with a small playful settle.
pub const PLAYFUL: (f32, f32) = apple(0.30, 0.62);
/// The same, nearly without overshoot.
pub const SUBTLE: (f32, f32) = apple(0.28, 0.86);
/// Floating layers blooming from where they were opened.
pub const BLOOM: (f32, f32) = apple(0.28, 0.80);
/// Pressing in: fast, no overshoot (about 90 ms).
pub const PRESS_IN: (f32, f32) = (34.0, 1.0);
/// Letting go: back out with a tiny overshoot.
pub const RELEASE: (f32, f32) = apple(0.30, 0.45);
/// Hover fades (about 120 ms, no bounce).
pub const HOVER: (f32, f32) = (30.0, 1.0);
pub const SNAPPY: (f32, f32) = (26.0, 0.72);
pub const SMOOTH: (f32, f32) = (16.0, 1.0);
pub const GENTLE: (f32, f32) = (7.0, 1.0);
pub const SOFT: (f32, f32) = (10.0, 0.85);

/// Reduced motion: every spring is calmed (no overshoot, a little slower), so what
/// moved with a bounce now moves smoothly and plainly.
static CALM: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn set_calm(on: bool) {
    CALM.store(on, std::sync::atomic::Ordering::Relaxed);
}

fn calmed(omega: f32, zeta: f32) -> (f32, f32) {
    if CALM.load(std::sync::atomic::Ordering::Relaxed) {
        (omega * 0.8, zeta.max(1.0))
    } else {
        (omega, zeta)
    }
}

impl Spring {
    pub const fn new(v: f32, (omega, zeta): (f32, f32)) -> Spring {
        Spring { pos: v, vel: 0.0, target: v, omega, zeta }
    }

    pub fn set(&mut self, target: f32) {
        self.target = target;
    }

    pub fn snap(&mut self, v: f32) {
        self.pos = v;
        self.target = v;
        self.vel = 0.0;
    }

    pub fn kick(&mut self, impulse: f32) {
        self.vel += impulse;
    }

    pub fn update(&mut self, dt: f32) -> f32 {
        if self.settled() {
            self.pos = self.target;
            self.vel = 0.0;
            return self.pos;
        }
        let steps = ((dt / (1.0 / 240.0)).ceil() as usize).clamp(1, 32);
        let h = dt / steps as f32;
        let (omega, zeta) = calmed(self.omega, self.zeta);
        let w2 = omega * omega;
        let c = 2.0 * zeta * omega;
        for _ in 0..steps {
            let a = -w2 * (self.pos - self.target) - c * self.vel;
            self.vel += a * h;
            self.pos += self.vel * h;
        }
        self.pos
    }

    pub fn settled(&self) -> bool {
        (self.pos - self.target).abs() < 0.0005 && self.vel.abs() < 0.002
    }

    pub fn value(&self) -> f32 {
        self.pos
    }
}

/// 2D spring (camera positions etc.).
#[derive(Clone, Copy, Debug)]
pub struct Spring2 {
    pub x: Spring,
    pub y: Spring,
}

impl Spring2 {
    pub const fn new(x: f32, y: f32, p: (f32, f32)) -> Spring2 {
        Spring2 { x: Spring::new(x, p), y: Spring::new(y, p) }
    }
    pub fn set(&mut self, x: f32, y: f32) {
        self.x.set(x);
        self.y.set(y);
    }
    pub fn snap(&mut self, x: f32, y: f32) {
        self.x.snap(x);
        self.y.snap(y);
    }
    pub fn update(&mut self, dt: f32) {
        self.x.update(dt);
        self.y.update(dt);
    }
    pub fn settled(&self) -> bool {
        self.x.settled() && self.y.settled()
    }
}

/// Unit step response of a damped spring: 0 at t<=0, overshoots and settles at 1.
pub fn spring_step(t: f32, omega: f32, zeta: f32) -> f32 {
    if t <= 0.0 {
        return 0.0;
    }
    let (omega, zeta) = calmed(omega, zeta);
    if zeta >= 1.0 {
        let e = (-omega * t).exp();
        return 1.0 - e * (1.0 + omega * t);
    }
    let wd = omega * (1.0 - zeta * zeta).sqrt();
    let e = (-zeta * omega * t).exp();
    1.0 - e * ((wd * t).cos() + (zeta * omega / wd) * (wd * t).sin())
}

/// Time for a step response to settle (approximate).
pub fn spring_settle_time(omega: f32, zeta: f32) -> f32 {
    4.6 / (zeta.max(0.2) * omega)
}

/// A single pop: 1 at t = 0, rising to 1 + amount about 60 ms in, back to 1 by
/// about 250 ms. For badges, reactions and anything that just changed.
pub fn pop(t: f32, amount: f32) -> f32 {
    if !(0.0..0.6).contains(&t) {
        return 1.0;
    }
    let w = 16.0;
    1.0 + amount * (t * w) * (1.0 - t * w).exp()
}

pub fn ease_out_cubic(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

/// Out past the end a little, then back: a snap that overshoots.
pub fn ease_out_back(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0) - 1.0;
    let c = 1.9;
    1.0 + t * t * ((c + 1.0) * t + c)
}

pub fn ease_in_out(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

pub fn ease_out_expo(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    if t >= 1.0 {
        1.0
    } else {
        1.0 - 2f32.powf(-10.0 * t)
    }
}

pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

pub fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Exponential approach factor for frame-rate independent smoothing.
pub fn approach(rate: f32, dt: f32) -> f32 {
    1.0 - (-rate * dt).exp()
}

/// Smooth scrolling with momentum, rubber-band edges and spring settling.
///
/// `pos` is the distance scrolled *away from the anchor* (for chats, the bottom).
/// Range is `[0, max]`.
#[derive(Clone, Debug)]
pub struct Scroller {
    pub pos: f32,
    vel: f32,
    target: f32,
    pub max: f32,
    pub dragging: bool,
    drag_origin: f32,
    drag_start_pos: f32,
    drag_vel: f32,
    since_input: f32,
    /// Spring parameters while following input.
    follow: (f32, f32),
    mode: ScrollMode,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum ScrollMode {
    Follow,
    Fling,
    Edge,
}

const OVERSCROLL_MAX: f32 = 140.0;

fn rubber(over: f32, dim: f32) -> f32 {
    // iOS-style rubber banding: approaches dim asymptotically.
    let c = 0.55;
    (1.0 - 1.0 / (over * c / dim + 1.0)) * dim
}

impl Default for Scroller {
    fn default() -> Self {
        Scroller::new()
    }
}

impl Scroller {
    pub fn new() -> Scroller {
        Scroller { pos: 0.0, vel: 0.0, target: 0.0, max: 0.0, dragging: false, drag_origin: 0.0, drag_start_pos: 0.0, drag_vel: 0.0, since_input: 10.0, follow: (19.0, 1.0), mode: ScrollMode::Follow }
    }

    pub fn target(&self) -> f32 {
        self.target
    }

    /// Wheel / keyboard input in pixels (positive = away from anchor).
    pub fn scroll_by(&mut self, delta: f32) {
        self.mode = ScrollMode::Follow;
        self.since_input = 0.0;
        let mut t = self.target + delta;
        // Resist beyond the edges.
        if t > self.max {
            let over = t - self.max;
            let prev_over = (self.target - self.max).max(0.0);
            let add = (over - prev_over).max(0.0);
            t = self.max + (prev_over + add * 0.35).min(OVERSCROLL_MAX);
        } else if t < 0.0 {
            let over = -t;
            let prev_over = (-self.target).max(0.0);
            let add = (over - prev_over).max(0.0);
            t = -(prev_over + add * 0.35).min(OVERSCROLL_MAX);
        }
        self.target = t;
    }

    pub fn scroll_to(&mut self, p: f32) {
        self.mode = ScrollMode::Follow;
        self.since_input = 0.0;
        self.target = p.clamp(0.0, self.max);
    }

    /// Jump without animation (e.g. when content is inserted above the viewport).
    pub fn shift(&mut self, d: f32) {
        self.pos += d;
        self.target += d;
    }

    pub fn jump(&mut self, p: f32) {
        self.pos = p;
        self.target = p;
        self.vel = 0.0;
    }

    pub fn begin_drag(&mut self, pointer: f32) {
        self.dragging = true;
        self.drag_origin = pointer;
        self.drag_start_pos = self.pos;
        self.drag_vel = 0.0;
        self.vel = 0.0;
    }

    pub fn drag(&mut self, pointer: f32, dt: f32) {
        if !self.dragging {
            return;
        }
        let raw = self.drag_start_pos + (pointer - self.drag_origin);
        let p = if raw > self.max {
            self.max + rubber(raw - self.max, 400.0)
        } else if raw < 0.0 {
            -rubber(-raw, 400.0)
        } else {
            raw
        };
        if dt > 0.0 {
            let v = (p - self.pos) / dt;
            self.drag_vel = self.drag_vel * 0.6 + v * 0.4;
        }
        self.pos = p;
        self.target = p;
    }

    pub fn end_drag(&mut self) {
        if !self.dragging {
            return;
        }
        self.dragging = false;
        self.vel = self.drag_vel;
        self.mode = ScrollMode::Fling;
        self.since_input = 0.0;
    }

    pub fn is_moving(&self) -> bool {
        self.dragging || (self.pos - self.target).abs() > 0.05 || self.vel.abs() > 1.0 || self.target < 0.0 || self.target > self.max
    }

    pub fn update(&mut self, dt: f32) {
        if self.dragging {
            return;
        }
        self.since_input += dt;
        let steps = ((dt / (1.0 / 240.0)).ceil() as usize).clamp(1, 32);
        let h = dt / steps as f32;
        for _ in 0..steps {
            match self.mode {
                ScrollMode::Fling => {
                    // Exponential deceleration; hand over to a bouncy edge spring when out of range.
                    self.vel *= (-4.2 * h).exp();
                    self.pos += self.vel * h;
                    if self.pos > self.max || self.pos < 0.0 {
                        let over = if self.pos > self.max { self.pos - self.max } else { -self.pos };
                        // Strong braking while outside.
                        self.vel *= (-18.0 * h).exp();
                        if over > OVERSCROLL_MAX {
                            self.vel = 0.0;
                        }
                        if self.vel.abs() < 60.0 {
                            self.mode = ScrollMode::Edge;
                            self.target = self.pos.clamp(0.0, self.max);
                        }
                    } else if self.vel.abs() < 8.0 {
                        self.vel = 0.0;
                        self.target = self.pos;
                        self.mode = ScrollMode::Follow;
                    }
                    self.target = if self.mode == ScrollMode::Fling { self.pos } else { self.target };
                }
                ScrollMode::Follow | ScrollMode::Edge => {
                    // Release overscroll after a short pause in input.
                    if self.mode == ScrollMode::Follow && self.since_input > 0.09 && (self.target > self.max || self.target < 0.0) {
                        self.target = self.target.clamp(0.0, self.max);
                        self.mode = ScrollMode::Edge;
                    }
                    let (w, z) = if self.mode == ScrollMode::Edge { (15.0, 0.62) } else { self.follow };
                    let a = -w * w * (self.pos - self.target) - 2.0 * z * w * self.vel;
                    self.vel += a * h;
                    self.pos += self.vel * h;
                }
            }
        }
        if self.mode != ScrollMode::Fling && (self.pos - self.target).abs() < 0.02 && self.vel.abs() < 0.5 {
            self.pos = self.target;
            self.vel = 0.0;
            if self.mode == ScrollMode::Edge {
                self.mode = ScrollMode::Follow;
            }
        }
    }

    /// Clamp target after content height changes.
    pub fn set_max(&mut self, max: f32) {
        self.max = max.max(0.0);
        if !self.dragging && self.mode != ScrollMode::Fling && self.since_input > 0.2 {
            if self.target > self.max {
                self.target = self.max;
            }
        }
    }
}

/// Small deterministic RNG (xorshift*).
#[derive(Clone, Debug)]
pub struct Rng(pub u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0xD1B5_4A32_D192_ED03 | 1)
    }
    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    /// Uniform in [0, 1).
    pub fn f(&mut self) -> f32 {
        (self.next_u64() >> 40) as f32 / (1u64 << 24) as f32
    }
    pub fn range(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.f()
    }
    pub fn int(&mut self, n: usize) -> usize {
        if n == 0 {
            0
        } else {
            (self.next_u64() % n as u64) as usize
        }
    }
    pub fn chance(&mut self, p: f32) -> bool {
        self.f() < p
    }
    /// Approximately normal (sum of uniforms).
    pub fn normal(&mut self) -> f32 {
        (self.f() + self.f() + self.f() + self.f() - 2.0) * 1.732
    }
    pub fn pick<'a, T>(&mut self, v: &'a [T]) -> &'a T {
        &v[self.int(v.len())]
    }
}

/// Hash helpers for stable per-item randomness.
/// A hash of `x` as a number in 0..1.
pub fn hash01(x: u64) -> f32 {
    (hash64(x) >> 40) as f32 / (1u64 << 24) as f32
}

pub fn hash64(mut x: u64) -> u64 {
    x ^= x >> 33;
    x = x.wrapping_mul(0xff51afd7ed558ccd);
    x ^= x >> 33;
    x = x.wrapping_mul(0xc4ceb9fe1a85ec53);
    x ^= x >> 33;
    x
}

pub fn hash_str(s: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    hash64(h)
}

/// 2D value noise in [0,1].
pub fn noise2(x: f32, y: f32, seed: u64) -> f32 {
    let xi = x.floor();
    let yi = y.floor();
    let xf = x - xi;
    let yf = y - yi;
    let h = |a: f32, b: f32| -> f32 {
        let k = hash64((a as i64 as u64).wrapping_mul(0x9E3779B97F4A7C15) ^ (b as i64 as u64).wrapping_mul(0xC2B2AE3D27D4EB4F) ^ seed);
        (k >> 40) as f32 / (1u64 << 24) as f32
    };
    let u = xf * xf * (3.0 - 2.0 * xf);
    let v = yf * yf * (3.0 - 2.0 * yf);
    let a = h(xi, yi);
    let b = h(xi + 1.0, yi);
    let c = h(xi, yi + 1.0);
    let d = h(xi + 1.0, yi + 1.0);
    lerp(lerp(a, b, u), lerp(c, d, u), v)
}

pub fn fbm(x: f32, y: f32, seed: u64, octaves: u32) -> f32 {
    let mut amp = 0.5;
    let mut freq = 1.0;
    let mut sum = 0.0;
    let mut norm = 0.0;
    for i in 0..octaves {
        sum += amp * noise2(x * freq, y * freq, seed.wrapping_add(i as u64 * 1013));
        norm += amp;
        amp *= 0.5;
        freq *= 2.03;
    }
    sum / norm
}
