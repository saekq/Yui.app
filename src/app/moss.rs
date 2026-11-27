//! Living moss round a picture (a shared screen, an opened picture): no stamped
//! texture but grown every frame from noise along the picture's edge, so it is never
//! the same twice and never repeats.
//!
//! - Its thickness wanders along the edge (1D simplex noise): bare in places, thick
//!   clumps in others, heaviest at the corners. It creeps a little onto the picture
//!   too, so the two blend (the picture's own edge dissolves into it).
//! - Strands of it reach out (and now and then in, like frost), each swaying and
//!   trembling at its own pace; small ferns uncurl here and there.
//! - Now and then a hair lets go and floats away.
//! - Its corners hold on: when the picture changes shape (16:9 to 4:3, a resize) the
//!   corners crawl to their new places on springs and snap in, and the moss along the
//!   edges is grown for the new length rather than stretched (the noise is measured
//!   from the nearest corner, in pixels).

use super::{App, Fx, FxKind};
use crate::anim::{self, Spring};
use crate::ui::{self, Rect};
use std::collections::HashMap;

const TAU: f32 = std::f32::consts::TAU;

/// 1D simplex (gradient) noise, about -1..1.
pub fn simplex1(x: f32, seed: u64) -> f32 {
    let i0 = x.floor();
    let x0 = x - i0;
    let x1 = x0 - 1.0;
    let g = |i: f32| -> f32 { anim::hash01((i as i64 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ seed) * 2.0 - 1.0 };
    let t0 = (1.0 - x0 * x0).powi(2);
    let t1 = (1.0 - x1 * x1).powi(2);
    3.2 * (t0 * t0 * g(i0) * x0 + t1 * t1 * g(i0 + 1.0) * x1)
}

/// Two octaves of it.
fn fbm1(x: f32, seed: u64) -> f32 {
    simplex1(x, seed) * 0.68 + simplex1(x * 2.3 + 11.7, seed ^ 0x5bd1) * 0.32
}

/// The moss round one picture: its corners on springs.
pub struct MossState {
    corners: [[Spring; 2]; 4],
    seen: f32,
}

impl MossState {
    fn new(r: Rect, t: f32) -> MossState {
        let pts = [(r.x, r.y), (r.right(), r.y), (r.right(), r.bottom()), (r.x, r.bottom())];
        // each corner its own pace, so they arrive one after another (a crawl, not a
        // stretch)
        let pace = [(17.0, 0.5), (19.5, 0.46), (15.5, 0.52), (21.0, 0.44)];
        let mk = |v: f32, p: (f32, f32)| Spring::new(v, p);
        MossState { corners: [0, 1, 2, 3].map(|i| [mk(pts[i].0, pace[i]), mk(pts[i].1, pace[i])]), seen: t }
    }
}

pub type Mosses = HashMap<u64, MossState>;

impl App {
    /// Moss round `r` (`key` says which picture it is, so its corners can follow it).
    pub(super) fn moss_fringe(&mut self, key: u64, r: Rect, a: f32, still: bool) {
        if a <= 0.01 {
            return;
        }
        let t = self.time;
        let dt = self.ui.dt.min(0.05);
        let pal = self.ui.pal;
        // the corners crawl after the picture's
        let fresh = self.moss.get(&key).map_or(true, |m| t - m.seen > 0.5);
        if fresh {
            self.moss.insert(key, MossState::new(r, t));
        }
        let Some(m) = self.moss.get_mut(&key) else { return };
        m.seen = t;
        let target = [(r.x, r.y), (r.right(), r.y), (r.right(), r.bottom()), (r.x, r.bottom())];
        let mut c = [(0.0f32, 0.0f32); 4];
        let mut moving = false;
        for i in 0..4 {
            for (k, v) in [target[i].0, target[i].1].into_iter().enumerate() {
                let s = &mut m.corners[i][k];
                s.set(v);
                if still {
                    s.snap(v);
                } else {
                    s.update(dt);
                }
                moving |= !s.settled();
            }
            c[i] = (m.corners[i][0].pos, m.corners[i][1].pos);
        }
        if moving {
            self.ui.wants_frame = true;
        }
        let tt = if still { 0.0 } else { t };
        let mut rng_drop = anim::Rng::new((t * 977.0) as u64 ^ key);
        let mut perimeter = 0.0;
        for side in 0..4 {
            let (ax, ay) = c[side];
            let (bx, by) = c[(side + 1) % 4];
            let len = (bx - ax).hypot(by - ay).max(1.0);
            perimeter += len;
            let (dx, dy) = ((bx - ax) / len, (by - ay) / len);
            // outward (the corners go clockwise on screen)
            let (nx, ny) = (dy, -dx);
            let seed_a = key ^ (side as u64 * 0x2545_F491) ^ 0xA11;
            let seed_b = key ^ (((side + 1) % 4) as u64 * 0x2545_F491) ^ 0xB22;
            let step = 2.4;
            let n = (len / step) as usize + 1;
            for i in 0..=n {
                let s = (i as f32 * step).min(len);
                // measured from the nearer corner, so the moss is grown, not stretched
                let wa = 1.0 - anim::smoothstep(len * 0.3, len * 0.7, s);
                let na = fbm1(s * 0.035, seed_a);
                let nb = fbm1((len - s) * 0.035, seed_b);
                let nse = na * wa + nb * (1.0 - wa);
                let corner = (-(s.min(len - s)) / 26.0).exp();
                let v = (nse * 0.5 + 0.5).clamp(0.0, 1.0);
                let thick = 2.0 + 17.0 * v.powf(2.4) + 9.0 * corner;
                let (x, y) = (ax + dx * s, ay + dy * s);
                let id = (side as u64) << 32 ^ (if s < len * 0.5 { (s / step) as u64 } else { 0xFFFF - ((len - s) / step) as u64 });
                let h = anim::hash01(id ^ key ^ 0x6d05);
                let h2 = anim::hash01(id ^ key ^ 0x2f1);
                // the moss: dots crowding the edge, more outside than in, thinning out
                let dots = (thick / 1.4) as usize + 1;
                for j in 0..dots {
                    let hj = anim::hash01(id.wrapping_mul(31) ^ j as u64 ^ key);
                    let hk = anim::hash01(id.wrapping_mul(57) ^ (j as u64) << 7 ^ key);
                    let out = hk < 0.6;
                    let depth = hj.powf(1.35) * thick * if out { 1.0 } else { 0.85 };
                    // the moss's own edge wanders a little off the picture's
                    let wander = simplex1(s * 0.09 + side as f32 * 7.0, key ^ 0x77) * 2.6;
                    let off = wander + if out { depth } else { -depth };
                    let breathe = if out { (tt * 1.3 + s * 0.05 + h * 6.0).sin() * 0.5 * (depth / thick.max(1.0)) } else { 0.0 };
                    let along = (hj - 0.5) * 2.2;
                    let br = (0.35 + 0.5 * (1.0 - hj)) * (0.5 + 0.5 * hk);
                    let col = ui::mix(pal.dim, pal.particle, 0.35 + 0.55 * br);
                    self.ui.circle(x + nx * (off + breathe) + dx * along, y + ny * (off + breathe) + dy * along, 0.5 + 0.3 * (1.0 - hj), ui::with_alpha(col, a * (0.3 + 0.55 * br)));
                }
                // a strand reaching out (now and then in, like frost), swaying and
                // trembling at its own pace
                if i % 4 == 0 && v + corner * 0.3 > 0.52 {
                    let inward = h2 < 0.14;
                    let sl = (5.0 + 12.0 * h + 6.0 * corner) * if inward { 0.6 } else { 1.0 };
                    let curl = (h2 - 0.5) * 1.6;
                    let ph = h * TAU;
                    let swing = (tt * (1.1 + 0.9 * h) + ph).sin() * 0.28 + (tt * (13.0 + 6.0 * h2) + ph).sin() * 0.035;
                    let k = 7;
                    let (mut px, mut py) = (x, y);
                    let base = if inward { (-nx, -ny) } else { (nx, ny) };
                    for q in 1..=k {
                        let u = q as f32 / k as f32;
                        let ang = (curl + swing) * u;
                        let (cs, sn) = (ang.cos(), ang.sin());
                        let (vx, vy) = (base.0 * cs - base.1 * sn, base.0 * sn + base.1 * cs);
                        px += vx * sl / k as f32;
                        py += vy * sl / k as f32;
                        self.ui.circle(px, py, 0.55 * (1.0 - u * 0.4), ui::with_alpha(ui::mix(pal.particle, pal.ink, 0.4), a * (0.85 - 0.5 * u)));
                    }
                }
                // a small fern uncurling, where the moss is thickest
                if i % 23 == 11 && v > 0.68 {
                    let flen = 11.0 + 9.0 * h;
                    let curl = 0.9 + 0.5 * h2 + if still { 0.0 } else { (tt * 0.9 + h * 6.0).sin() * 0.12 };
                    let fk = 8;
                    let (mut px, mut py) = (x, y);
                    let (mut vx, mut vy) = (nx, ny);
                    for q in 0..fk {
                        let u = q as f32 / (fk - 1) as f32;
                        let turn = curl * u * 0.35;
                        let (cs, sn) = (turn.cos(), turn.sin());
                        (vx, vy) = (vx * cs - vy * sn, vx * sn + vy * cs);
                        px += vx * flen / fk as f32;
                        py += vy * flen / fk as f32;
                        self.ui.circle(px, py, 0.55, ui::with_alpha(pal.ink, a * 0.65));
                        if q > 0 && q < fk - 1 {
                            let leaf = (1.0 - u) * 3.6 + 0.8;
                            for sg in [-1.0f32, 1.0] {
                                self.ui.circle(px - vy * sg * leaf + vx * 0.8, py + vx * sg * leaf + vy * 0.8, 0.45, ui::with_alpha(ui::mix(pal.particle, pal.ink, 0.5), a * 0.6));
                            }
                        }
                    }
                }
            }
        }
        // now and then a hair lets go and drifts off on the air
        if !still && rng_drop.f() < (perimeter / 900.0) * dt * 2.2 {
            let mut s = rng_drop.f() * perimeter;
            for side in 0..4 {
                let (ax, ay) = c[side];
                let (bx, by) = c[(side + 1) % 4];
                let len = (bx - ax).hypot(by - ay).max(1.0);
                if s <= len {
                    let (dx, dy) = ((bx - ax) / len, (by - ay) / len);
                    let (nx, ny) = (dy, -dx);
                    let (x, y) = (ax + dx * s + nx * 4.0, ay + dy * s + ny * 4.0);
                    self.fx.push(Fx {
                        x,
                        y,
                        vx: nx * 14.0 + rng_drop.range(-5.0, 5.0),
                        vy: ny * 14.0 - 8.0,
                        life: 0.0,
                        max: rng_drop.range(2.2, 3.6),
                        size: 0.55,
                        bright: 0.55,
                        kind: FxKind::Drift(rng_drop.range(0.0, TAU)),
                    });
                    break;
                }
                s -= len;
            }
        }
        if !still {
            self.ui.wants_frame = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::simplex1;

    #[test]
    fn noise_stays_in_range_and_is_smooth() {
        let mut prev = simplex1(0.0, 7);
        for i in 1..4000 {
            let v = simplex1(i as f32 * 0.01, 7);
            assert!((-1.2..=1.2).contains(&v), "{v}");
            assert!((v - prev).abs() < 0.08, "a jump at {i}");
            prev = v;
        }
    }
}
