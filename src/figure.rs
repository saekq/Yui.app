//! The figure in the corner, as stipple: one body of dots, each with a place in every
//! pose (standing, seated, fallen), so the figure can move between them dot by dot
//! instead of turning into something else.
//!
//! Standing it is tall and slender: a head with headphones, turned a little toward the
//! tree, a darker hollow where the face would be, arms hanging loose at the sides, legs
//! down into the grass. Seated it is the same creature meditating: the same head,
//! lowered; the torso settled; the arms bent out onto the knees like small wings; the
//! legs and the hem pooled around it like moss. Fallen (invisible), everything lies in a
//! flat smudge on the ground.
//!
//! Space: x to the right (0 is the body's axis), y up negative, 0 on the ground.

use crate::anim::{fbm, Rng};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    Head,
    /// The darker hollow of the face (and the mouth in it).
    Face,
    /// The band and the cup of the headphones.
    Phones,
    Neck,
    Torso,
    Arm,
    Leg,
}

impl Class {
    /// Head, face, headphones and neck move together, so the head keeps its shape.
    pub fn is_head(self) -> bool {
        matches!(self, Class::Head | Class::Face | Class::Phones | Class::Neck)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Dot {
    pub class: Class,
    /// Its place standing, seated and fallen.
    pub s: (f32, f32),
    pub m: (f32, f32),
    pub c: (f32, f32),
    pub r: f32,
    pub b: f32,
    pub ph: f32,
    pub fq: f32,
    /// A small lag of its own when the pose changes.
    pub delay: f32,
    /// A random direction (dust, splashes).
    pub j: (f32, f32),
    /// 0..1: how readily it drifts off (rises while standing, wanders when idle).
    pub drift: f32,
}

/// A dot that travels between somewhere else and a shape: the vine that seals the
/// mouth (out of the air around the head) and the dome over the head (up from the
/// shoulder line).
#[derive(Clone, Copy, Debug)]
pub struct Seed {
    /// Vine: where it rests, relative to the head's centre. Dome: angle and depth.
    pub a: f32,
    pub b: f32,
    pub r: f32,
    pub bright: f32,
    pub delay: f32,
    /// Vine: angle and distance around the head. Dome: place along the shoulders.
    pub from: (f32, f32),
    pub j: (f32, f32),
}

#[derive(Default)]
pub struct Body {
    pub dots: Vec<Dot>,
    pub vine: Vec<Seed>,
    pub dome: Vec<Seed>,
}

/// Where things are on the figure (its own space).
pub mod at {
    /// The head's centre, standing and seated (the head itself is the same shape).
    pub const HEAD_S: (f32, f32) = (0.0, -163.0);
    pub const HEAD_M: (f32, f32) = (0.0, -74.0);
    pub const HEAD_R: (f32, f32) = (10.5, 12.5);
    /// Relative to the head's centre: the face (a darker hollow, turned toward the
    /// tree) and the mouth in it, and the cup of the headphones on the far side.
    pub const FACE: (f32, f32, f32, f32) = (-3.8, 1.5, 5.6, 7.2);
    pub const MOUTH: (f32, f32) = (-4.6, 7.0);
    pub const CUP: (f32, f32) = (8.6, 1.0);
    /// The shoulder line, below the head's centre.
    pub const SHOULDERS: f32 = 19.0;
    /// How far above the top of the head the star floats.
    pub const STAR_GAP: f32 = 22.0;
    /// The chest (breathing and the voice start here), standing and seated.
    pub const CHEST_S: f32 = -126.0;
    pub const CHEST_M: f32 = -42.0;
    /// The seated pool's half width (for neighbours and the chip).
    pub const POOL: f32 = 52.0;
}

fn ell(x: f32, y: f32, cx: f32, cy: f32, rx: f32, ry: f32) -> f32 {
    let (dx, dy) = ((x - cx) / rx, (y - cy) / ry);
    dx * dx + dy * dy
}

fn smooth(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// A point along a three point line, and the unit normal there.
fn along(p: [(f32, f32); 3], u: f32) -> ((f32, f32), (f32, f32)) {
    let (a, b, c) = (p[0], p[1], p[2]);
    let (p0, p1, q) = if u < 0.5 { (a, b, u * 2.0) } else { (b, c, (u - 0.5) * 2.0) };
    let (dx, dy) = (p1.0 - p0.0, p1.1 - p0.1);
    let l = dx.hypot(dy).max(1e-3);
    ((p0.0 + dx * q, p0.1 + dy * q), (-dy / l, dx / l))
}

/// The standing torso's half width at a height.
fn torso_half(y: f32) -> f32 {
    if y < -137.0 {
        // sloping shoulders
        6.0 + 9.2 * smooth(-146.0, -137.0, y)
    } else {
        15.2 - 3.1 * smooth(-137.0, -117.0, y) + 1.5 * smooth(-117.0, -98.0, y)
    }
}

/// Toward the outline the dots thin out and loosen, so the edge is soft, like the
/// edge of a cloud and not a cut out shape. `v` is -1..1 across a part.
fn soft_edge(rng: &mut Rng, v: f32) -> Option<f32> {
    let e = (v.abs() - 0.78).max(0.0) / 0.22;
    if rng.f() < e * 0.45 {
        return None;
    }
    Some(v.signum() * e * rng.range(0.0, 1.6))
}

pub fn build(seed: u64) -> Body {
    let mut rng = Rng::new(seed ^ 0x5eed_ca7e);
    let mut dots: Vec<Dot> = Vec::with_capacity(2600);
    let mut add = |rng: &mut Rng, class: Class, s: (f32, f32), m: (f32, f32), c: (f32, f32), b: f32, delay: f32| {
        let a = rng.range(0.0, std::f32::consts::TAU);
        dots.push(Dot {
            class,
            s,
            m,
            c,
            r: rng.range(0.45, 0.78),
            b: b * rng.range(0.86, 1.0),
            ph: rng.range(0.0, std::f32::consts::TAU),
            fq: rng.range(0.7, 1.5),
            delay,
            j: (a.cos(), a.sin()),
            drift: rng.f(),
        });
    };
    // the same fine grain as the tree: a few holes where the noise is low
    let grain = |rng: &mut Rng, x: f32, y: f32| rng.f() < (0.3 - fbm(x * 0.13, y * 0.13, seed, 2)).max(0.0) * 0.7;
    let smudge = |rng: &mut Rng, x: f32| (x + rng.range(-2.0, 2.0), -rng.range(0.0, 3.5));
    let (hs, hm) = (at::HEAD_S, at::HEAD_M);

    // ---- the head, the face, the headphones' cup and the neck (one rigid piece)
    let (hrx, hry) = at::HEAD_R;
    for _ in 0..((hrx * 2.0 * hry * 2.0) * 1.15) as usize {
        let (x, y) = (rng.range(-hrx, hrx), rng.range(-hry, hry));
        let jaw = (y / hry).max(0.0);
        if ell(x, y, 0.0, 0.0, hrx * (1.0 - 0.18 * jaw * jaw), hry) > 1.0 {
            continue;
        }
        if ell(x, y, at::MOUTH.0, at::MOUTH.1, 2.6, 1.0) <= 1.0 {
            continue;
        }
        let (class, keep, b) = if ell(x, y, at::CUP.0, at::CUP.1, 3.4, 5.0) <= 1.0 {
            (Class::Phones, 1.0, 1.0)
        } else if ell(x, y, at::FACE.0, at::FACE.1, at::FACE.2, at::FACE.3) <= 1.0 {
            (Class::Face, 0.36, 0.55)
        } else {
            (Class::Head, 1.0, 0.95)
        };
        if rng.f() > keep || (class == Class::Head && grain(&mut rng, x, y)) {
            continue;
        }
        // no lag of its own: the head moves as one piece and keeps its shape
        let c = smudge(&mut rng, x * 2.6);
        add(&mut rng, class, (hs.0 + x, hs.1 + y), (hm.0 + x, hm.1 + y), c, b, 0.0);
    }
    // the band over the top, toward the back of the head
    for i in 0..46 {
        let th = 0.35 + 2.45 * i as f32 / 45.0;
        for o in [-0.55f32, 0.55] {
            let (x, y) = (1.4 + (hrx + 1.4 + o) * th.cos(), -(hry + 1.4 + o) * th.sin());
            let c = smudge(&mut rng, x * 2.6);
            add(&mut rng, Class::Phones, (hs.0 + x, hs.1 + y), (hm.0 + x, hm.1 + y), c, 0.9, 0.0);
        }
    }
    for _ in 0..40 {
        let (x, y) = (rng.range(-3.8, 3.8), rng.range(10.5, 17.5));
        let c = smudge(&mut rng, x * 2.6);
        add(&mut rng, Class::Neck, (hs.0 + x, hs.1 + y), (hm.0 + x, hm.1 + y), c, 0.82, 0.0);
    }

    // ---- the torso: slender standing; settled and a little wider seated
    let (ty0, ty1) = (-146.0f32, -98.0f32);
    for _ in 0..((32.0 * (ty1 - ty0)) * 0.8) as usize {
        let (x, y) = (rng.range(-16.0, 16.0), rng.range(ty0, ty1));
        let hw = torso_half(y);
        if x.abs() > hw || grain(&mut rng, x, y) {
            continue;
        }
        let u = (y - ty0) / (ty1 - ty0);
        let v = x / hw;
        let Some(loose) = soft_edge(&mut rng, v) else { continue };
        let m = (v * hw * (1.0 + 0.28 * u) + loose, -55.0 + u * 31.0);
        let c = smudge(&mut rng, v * hw * 2.3);
        let d = rng.range(0.0, 0.02);
        add(&mut rng, Class::Torso, (x + loose, y), m, c, 0.9 - 0.12 * v.abs(), d);
    }

    // ---- the arms: hanging loose (a finger's width from the body) standing; bent
    // out at the elbows onto the knees seated, like small wings
    for side in [-1.0f32, 1.0] {
        // seated: the elbows go out and the hands come to rest far out on the knees
        let sp = [(side * 16.2, -138.5), (side * 19.6, -118.0), (side * 19.0, -94.0)];
        let mp = [(side * 16.2, -50.5), (side * 31.0, -35.0), (side * 41.0, -16.0)];
        for _ in 0..300 {
            let (u, v) = (rng.f(), rng.range(-1.0, 1.0));
            let r = 4.2 - 1.1 * u;
            let ((sx, sy), (snx, sny)) = along(sp, u);
            let ((mx, my), (mnx, mny)) = along(mp, u);
            if grain(&mut rng, sx, sy) {
                continue;
            }
            let Some(loose) = soft_edge(&mut rng, v) else { continue };
            let v = v + loose / r;
            let c = smudge(&mut rng, side * (18.0 + 22.0 * u));
            let d = rng.range(0.02, 0.05);
            add(&mut rng, Class::Arm, (sx + snx * v * r, sy + sny * v * r), (mx + mnx * v * r, my + mny * v * r), c, 0.88, d);
        }
    }

    // ---- the legs: down into the grass standing; seated, they and the hem pool out
    // around the figure, low and wide, like moss
    for side in [-1.0f32, 1.0] {
        let sp = [(side * 6.6, -98.0), (side * 6.9, -52.0), (side * 6.4, -2.0)];
        for _ in 0..420 {
            let (u, v) = (rng.f(), rng.range(-1.0, 1.0));
            let r = 5.6 - 1.4 * u;
            let ((sx, sy), (nx, ny)) = along(sp, u);
            if grain(&mut rng, sx, sy) {
                continue;
            }
            let Some(loose) = soft_edge(&mut rng, v) else { continue };
            let v = v + loose / r;
            let px = side * (2.5 + (at::POOL - 5.0) * u.powf(0.9)) + v * 2.6 * (1.0 - 0.5 * u);
            let cap = 3.0 + 20.0 * (1.0 - (px / at::POOL).powi(2)).max(0.0).powf(0.75);
            let py = -cap * rng.f().powf(1.35);
            let c = smudge(&mut rng, side * (6.0 + 38.0 * u) + v * 3.0);
            let d = rng.range(0.0, 0.06);
            // the rim of the pool a little brighter, like light caught at an edge
            let b = 0.84 + 0.12 * u;
            add(&mut rng, Class::Leg, (sx + nx * v * r, sy + ny * v * r), (px, py), c, b, d);
        }
    }

    // ---- the vine that seals the mouth: three thin rows across it and a small leaf at
    // each end; every dot comes in out of the air around the head
    let mut vine = Vec::new();
    let seed_at = |rng: &mut Rng, a: f32, b: f32, bright: f32, delay: f32, from: (f32, f32)| {
        let r = rng.range(0.5, 0.75);
        let ang = rng.range(0.0, std::f32::consts::TAU);
        Seed { a, b, r, bright, delay, from, j: (ang.cos(), ang.sin()) }
    };
    for row in 0..3 {
        for i in 0..12 {
            let x = at::MOUTH.0 - 5.6 + 11.2 * i as f32 / 11.0 + rng.range(-0.2, 0.2);
            let y = at::MOUTH.1 + 0.7 * (x * 0.9 + row as f32 * 1.5).sin() + (row as f32 - 1.0) * 0.65;
            let from = (rng.range(0.0, std::f32::consts::TAU), rng.range(26.0, 40.0));
            let (bright, delay) = (rng.range(0.82, 0.96), rng.range(0.0, 0.05));
            vine.push(seed_at(&mut rng, x, y, bright, delay, from));
        }
    }
    for (lx, ly, ang) in [(at::MOUTH.0 - 6.2, at::MOUTH.1 - 0.5, -2.5f32), (at::MOUTH.0 + 6.2, at::MOUTH.1 + 0.5, 0.45)] {
        for j in 0..6 {
            let u = j as f32 / 5.0;
            let half = (u * std::f32::consts::PI).sin() * 1.0;
            let (ax, ay) = (lx + ang.cos() * 3.8 * u, ly + ang.sin() * 3.8 * u);
            for side in [-1.0f32, 1.0] {
                let from = (rng.range(0.0, std::f32::consts::TAU), rng.range(26.0, 40.0));
                let (bright, delay) = (rng.range(0.78, 0.92), rng.range(0.03, 0.08));
                vine.push(seed_at(&mut rng, ax - ang.sin() * half * side, ay + ang.cos() * half * side, bright, delay, from));
            }
        }
    }

    // ---- the dome: a thick canopy over the head and the star, risen from the
    // shoulder line. Each dot is an angle on the dome and a depth (1 at the rim).
    let mut dome = Vec::new();
    for _ in 0..330 {
        let a = rng.range(0.9, 2.1) * std::f32::consts::PI;
        let shell = rng.f() < 0.72;
        let b = if shell { rng.range(0.84, 1.0) } else { rng.range(0.35, 0.84) };
        let from = (rng.range(-15.5, 15.5), rng.range(-1.5, 1.5));
        let bright = if shell { rng.range(0.82, 0.98) } else { rng.range(0.6, 0.8) };
        let delay = rng.range(0.0, 0.08) + 0.06 * (1.0 - (from.0 / 15.5).abs());
        dome.push(seed_at(&mut rng, a, b, bright, delay, from));
    }
    Body { dots, vine, dome }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_body_in_every_pose() {
        let b = build(7);
        let n = b.dots.len();
        // enough dots to read as a figure, few enough to move each frame
        assert!((1500..3200).contains(&n), "{n} dots");
        // the head is the same shape standing and seated: every head dot moves by the
        // same amount
        let shift = (at::HEAD_M.0 - at::HEAD_S.0, at::HEAD_M.1 - at::HEAD_S.1);
        for d in b.dots.iter().filter(|d| d.class.is_head()) {
            assert!((d.m.0 - d.s.0 - shift.0).abs() < 1e-3 && (d.m.1 - d.s.1 - shift.1).abs() < 1e-3);
        }
        // seated it is low and wide, standing tall and slender
        let span = |f: &dyn Fn(&Dot) -> (f32, f32)| {
            let xs = b.dots.iter().map(|d| f(d).0);
            let ys = b.dots.iter().map(|d| f(d).1);
            let w = xs.clone().fold(f32::MIN, f32::max) - xs.fold(f32::MAX, f32::min);
            let h = -ys.fold(f32::MAX, f32::min);
            (w, h)
        };
        let (sw, sh) = span(&|d| d.s);
        let (mw, mh) = span(&|d| d.m);
        assert!(sh > 170.0 && sw < 50.0, "standing {sw} x {sh}");
        assert!(mh < 92.0 && mw > 90.0, "seated {mw} x {mh}");
        // fallen, nothing stands above a thin smudge
        assert!(b.dots.iter().all(|d| d.c.1 <= 0.0 && d.c.1 > -4.0));
        // the face is a hollow: fewer dots than the rest of the head, and none in the mouth
        let face = b.dots.iter().filter(|d| d.class == Class::Face).count() as f32;
        let head = b.dots.iter().filter(|d| d.class == Class::Head).count() as f32;
        let face_area = std::f32::consts::PI * at::FACE.2 * at::FACE.3;
        let head_area = std::f32::consts::PI * at::HEAD_R.0 * at::HEAD_R.1 - face_area;
        assert!(face / face_area < head / head_area * 0.6);
        assert!(!b.dots.iter().any(|d| ell(d.s.0 - at::HEAD_S.0, d.s.1 - at::HEAD_S.1, at::MOUTH.0, at::MOUTH.1, 2.6, 1.0) < 0.9));
        assert!(b.vine.len() > 40 && b.dome.len() > 250);
    }
}
