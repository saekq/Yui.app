//! The procedural environment: the stippled tree (each lobe is a branch of the user's
//! world, each sub-cluster a channel or person), the vegetation along the bottom edge
//! (with voice-reactive participant slots), and the distant stars.

use crate::anim::{fbm, hash64, noise2, smoothstep, Rng};
use crate::render::Particle;

/// 25 communities at most, and the four branches of your own (updates, messages,
/// friends, saved).
pub const MAX_COMMUNITIES: usize = 25;
pub const MAX_LOBES: usize = MAX_COMMUNITIES + 4;
pub const MAX_SUBS: usize = 16;
/// Region ids go up to MAX_LOBES * MAX_SUBS (464); the trunk is the last of 512.
pub const REGIONS: usize = 512;
pub const TRUNK_REGION: f32 = (REGIONS - 1) as f32;

/// What the app wants a lobe to represent.
#[derive(Clone, Debug)]
pub struct BranchSpec {
    pub key: u64,
    /// 0..1, how prominent (members, activity).
    pub weight: f32,
    pub subs: usize,
    /// Not visited in weeks: it takes little room on the trunk and grows small (it is
    /// drawn curled up into a bud, and blooms to full size only while hovered).
    pub dormant: bool,
}

/// How much bigger a dormant branch is drawn when it blooms (it is grown at this
/// fraction of its size, so it doesn't crowd the branches around it).
pub const DORMANT_SCALE: f32 = 0.5;
/// The share of a full branch's height a dormant one takes on the trunk.
const DORMANT_SLOT: f32 = 0.34;

#[derive(Clone, Debug, Default)]
pub struct SubInfo {
    pub centroid: (f32, f32),
    /// Outermost point of the cluster on the left / right side, near the centroid's height.
    pub edge_l: (f32, f32),
    pub edge_r: (f32, f32),
    pub count: usize,
    /// The underside of the cluster below its centroid (lanterns hang from there).
    pub low: (f32, f32),
}

#[derive(Clone, Debug, Default)]
pub struct LobeInfo {
    pub key: u64,
    pub center: (f32, f32),
    pub radius: f32,
    /// -1 when the lobe leans left (labels go left), +1 when it leans right.
    pub side: f32,
    pub edge_l: (f32, f32),
    pub edge_r: (f32, f32),
    pub bounds: (f32, f32, f32, f32),
    pub subs: Vec<SubInfo>,
    /// Drawn curled up into a bud (see `BranchSpec::dormant`), and where the bud sits:
    /// on a short twig off the trunk, on the branch's side.
    pub dormant: bool,
    pub bud: (f32, f32),
}

pub struct HitGrid {
    x0: f32,
    y0: f32,
    cell: f32,
    cols: usize,
    rows: usize,
    cells: Vec<(u16, u16)>,
}

impl HitGrid {
    /// Region index (lobe*16+sub) under a world point.
    pub fn region_at(&self, x: f32, y: f32) -> Option<u16> {
        let cx = ((x - self.x0) / self.cell).floor() as i64;
        let cy = ((y - self.y0) / self.cell).floor() as i64;
        let mut best: Option<(u16, u16)> = None;
        for (dx, dy, w) in [(0i64, 0i64, 3u16), (-1, 0, 1), (1, 0, 1), (0, -1, 1), (0, 1, 1)] {
            let (x, y) = (cx + dx, cy + dy);
            if x < 0 || y < 0 || x >= self.cols as i64 || y >= self.rows as i64 {
                continue;
            }
            let (r, c) = self.cells[y as usize * self.cols + x as usize];
            if c == 0 || r as f32 == TRUNK_REGION {
                continue;
            }
            let score = c * w;
            if best.map_or(true, |b| score > b.1) {
                best = Some((r, score));
            }
        }
        best.filter(|b| b.1 >= 4).map(|b| b.0)
    }
}

pub struct TreeGeom {
    pub particles: Vec<Particle>,
    pub lobes: Vec<LobeInfo>,
    pub grid: HitGrid,
    pub top: f32,
    pub bottom: f32,
}

/// One foliage pad: an irregular cloud of leaves with a flatter, shaded underside.
/// Lobes are made of one main pad; small satellites taper the crown at both ends.
struct Pad {
    x: f32,
    y: f32,
    /// half width
    a: f32,
    /// half height above the centre (the underside is flatter)
    b: f32,
    lobe: usize,
    /// slow lumps around the outline: (amplitude, phase) for 2, 3 and 5 lumps
    lumps: [(f32, f32); 3],
}

/// How much flatter the underside of a pad is than its top.
const UNDERSIDE: f32 = 1.38;

impl Pad {
    fn rho(&self, th: f32) -> f32 {
        let f = [2.0f32, 3.0, 5.0];
        1.0 + self.lumps.iter().zip(f).map(|(&(amp, ph), f)| amp * (th * f + ph).sin()).sum::<f32>()
    }

    /// Normalised distance from the centre (below 1 is inside), the vertical position
    /// (-1 at the top, about +1 at the underside) and the angle around the centre.
    fn probe(&self, x: f32, y: f32) -> (f32, f32, f32) {
        let u = (x - self.x) / self.a;
        let mut v = (y - self.y) / self.b;
        if v > 0.0 {
            v *= UNDERSIDE;
        }
        let th = v.atan2(u);
        ((u * u + v * v).sqrt() / self.rho(th), v, th)
    }

    fn dist(&self, x: f32, y: f32) -> (f32, f32) {
        let (d, v, _) = self.probe(x, y);
        (d, v)
    }

    /// A point on the outline and the outward direction there.
    fn edge(&self, th: f32) -> ((f32, f32), (f32, f32)) {
        let r = self.rho(th);
        let (c, s) = (th.cos(), th.sin());
        let sy = if s > 0.0 { 1.0 / UNDERSIDE } else { 1.0 };
        let p = (self.x + c * r * self.a, self.y + s * r * self.b * sy);
        let n = (c / self.a, s / (self.b * sy));
        let l = (n.0 * n.0 + n.1 * n.1).sqrt().max(1e-6);
        (p, (n.0 / l, n.1 / l))
    }
}

/// Generate the tree. Coordinates: ground at y = 0, up is negative, ~900 units tall scene.
///
/// The crown is a column of layered foliage pads (after the reference): ragged, leafy
/// outlines, shaded undersides, dark gaps between the layers where the trunk and the
/// branches show through, and a crown that tapers at the top and thins out at the base.
pub fn build_tree(branches: &[BranchSpec], density: f32, seed: u64, communities: usize) -> TreeGeom {
    use std::f32::consts::{PI, TAU};
    let n = branches.len().clamp(1, MAX_LOBES);
    let mut rng = Rng::new(seed ^ 0x7a3e);
    let mut parts: Vec<Particle> = Vec::with_capacity(80_000);
    // The tree grows with the communities you are part of: a young tree with none, and
    // all the way up (and in full bloom) at the most an account can have, 25.
    let full = communities >= MAX_COMMUNITIES;
    let g = (communities.min(MAX_COMMUNITIES) as f32 / MAX_COMMUNITIES as f32).powf(0.7);
    let crown_bottom = -(124.0 + 46.0 * g);
    let span = 250.0 + 456.0 * g;
    let crown_top = crown_bottom - span;
    // dormant branches take a little room on the trunk, the living ones the rest
    let slot = |b: &BranchSpec| if b.dormant { DORMANT_SLOT } else { 1.0 };
    let total: f32 = branches.iter().take(n).map(slot).sum::<f32>().max(0.01);
    let mut slot_t = Vec::with_capacity(n);
    {
        let mut acc = 0.0;
        for b in branches.iter().take(n) {
            slot_t.push((acc + slot(b) * 0.5) / total);
            acc += slot(b);
        }
    }
    let spacing = span / total;
    let girth = 0.78 + 0.22 * g.powf(0.6);

    // Half width of the crown along its height: narrow tip, full middle, slimmer base.
    let envelope = |t: f32| -> f32 { (44.0 + 108.0 * (PI * t.clamp(0.0, 1.0).powf(0.82)).sin().max(0.0).powf(0.62)) * girth };

    let mut lobes: Vec<LobeInfo> = Vec::new();
    let mut pads: Vec<Pad> = Vec::new();
    let lumps =
        |lr: &mut Rng, k: f32| -> [(f32, f32); 3] { [(lr.range(0.04, 0.09) * k, lr.range(0.0, TAU)), (lr.range(0.03, 0.08) * k, lr.range(0.0, TAU)), (lr.range(0.02, 0.05) * k, lr.range(0.0, TAU))] };
    for (i, b) in branches.iter().take(n).enumerate() {
        let mut lr = Rng::new(hash64(b.key ^ seed));
        let t = if n == 1 { 0.5 } else { slot_t[i] };
        let e = envelope(t) * if b.dormant { DORMANT_SCALE } else { 1.0 };
        let side = if i % 2 == 0 { -1.0 } else { 1.0 };
        let weight = b.weight.clamp(0.0, 1.0);
        // The lobe: a big rounded mass on its own side, a smaller one tucked toward the
        // middle (so the column stays whole), and on the big lobes a little cluster
        // hanging off the outer edge. Different sizes break the stacked-ball rhythm.
        let (amin, amax) = if b.dormant { (14.0, 56.0) } else { (30.0, 112.0) };
        let a = (e * lr.range(0.6, 0.7) * (0.94 + 0.12 * weight)).clamp(amin, amax);
        let bh = (a * lr.range(0.74, 0.86)).min(spacing * slot(b) * 1.05);
        let cy = crown_top + span * t + lr.range(-5.0, 5.0);
        let cx = side * e * lr.range(0.26, 0.34) + lr.range(-4.0, 4.0);
        pads.push(Pad { x: cx, y: cy, a, b: bh, lobe: i, lumps: lumps(&mut lr, 1.0) });
        let ia = a * lr.range(0.58, 0.7);
        pads.push(Pad { x: -side * e * lr.range(0.08, 0.2), y: cy + bh * lr.range(0.25, 0.45), a: ia, b: ia * lr.range(0.72, 0.85), lobe: i, lumps: lumps(&mut lr, 1.2) });
        if e > 95.0 && lr.chance(0.75) {
            let oa = a * lr.range(0.34, 0.44);
            pads.push(Pad { x: cx + side * a * lr.range(0.55, 0.75), y: cy + bh * lr.range(0.35, 0.6), a: oa, b: oa * 0.8, lobe: i, lumps: lumps(&mut lr, 1.4) });
        }
        lobes.push(LobeInfo {
            key: b.key,
            center: (cx, cy),
            radius: a * 0.95,
            side,
            subs: (0..b.subs.clamp(1, MAX_SUBS)).map(|_| SubInfo::default()).collect(),
            dormant: b.dormant,
            ..Default::default()
        });
    }
    // The tip and the base: small pads that taper the silhouette.
    {
        let mut lr = Rng::new(seed ^ 0x51ee);
        let p0 = (pads[0].x, pads[0].y, pads[0].a, pads[0].b);
        pads.push(Pad { x: -p0.0 * 0.4 + lr.range(-6.0, 6.0), y: p0.1 - p0.3 * 0.62, a: p0.2 * 0.62, b: p0.3 * 0.62, lobe: 0, lumps: lumps(&mut lr, 1.4) });
        let last = n - 1;
        let pl = pads.iter().rev().find(|p| p.lobe == last).map(|p| (p.y, p.b)).unwrap_or((crown_bottom, 30.0));
        let base_y = pl.0 + pl.1 * 0.62;
        for k in 0..3 {
            let s = if k % 2 == 0 { -1.0 } else { 1.0 };
            pads.push(Pad {
                x: s * lr.range(14.0, 30.0),
                y: base_y + 14.0 + k as f32 * lr.range(16.0, 22.0),
                a: lr.range(16.0, 30.0) * (1.0 - k as f32 * 0.18),
                b: lr.range(9.0, 14.0),
                lobe: last,
                lumps: lumps(&mut lr, 1.6),
            });
        }
    }

    // Gaps: dark openings between the layers, mostly near the trunk so it shows through.
    let mut gaps: Vec<(f32, f32, f32, f32)> = Vec::new();
    {
        let mut lr = Rng::new(seed ^ 0x9a95);
        for i in 0..n.saturating_sub(1) {
            if !lr.chance(0.3) {
                continue;
            }
            let (ya, yb) = (lobes[i].center.1, lobes[i + 1].center.1);
            let e = envelope((ya - crown_top + (yb - ya) * 0.5) / span);
            let mut x = lr.range(-0.3, 0.3) * e;
            let mut y = ya + (yb - ya) * lr.range(0.5, 0.68);
            let dir = if lr.chance(0.5) { 1.0 } else { -1.0 };
            for _ in 0..(2 + lr.int(2)) {
                let rx = lr.range(4.0, 9.0);
                let ry = rx * lr.range(0.45, 0.8);
                gaps.push((x, y, rx, ry));
                x += dir * rx * lr.range(0.9, 1.5);
                y += lr.range(-3.0, 3.0);
            }
        }
        // a few small openings inside the bigger lobes
        for (i, l) in lobes.iter().enumerate() {
            if l.radius > 60.0 && lr.chance(0.35) {
                let p = &pads[pads.iter().position(|p| p.lobe == i).unwrap_or(0)];
                let x = p.x + lr.range(-0.45, 0.45) * p.a;
                let y = p.y + lr.range(-0.2, 0.35) * p.b;
                let rx = lr.range(4.0, 8.0);
                gaps.push((x, y, rx, rx * lr.range(0.5, 0.9)));
                gaps.push((x + rx * lr.range(0.8, 1.3), y + lr.range(-2.0, 2.0), rx * 0.7, rx * 0.45));
            }
        }
    }
    let in_gap = |x: f32, y: f32, jag: f32| -> bool {
        gaps.iter().any(|&(gx, gy, rx, ry)| {
            let (dx, dy) = ((x - gx) / rx, (y - gy) / ry);
            dx * dx + dy * dy < 1.0 + jag
        })
    };

    // Crevices: dark slits under the overhang of a layer, where the layer below does not
    // quite meet it. The trunk and the branches show through them.
    let mut crevices: Vec<Vec<(f32, f32, f32)>> = vec![Vec::new(); pads.len()];
    for (pi, p) in pads.iter().enumerate() {
        if p.a < 40.0 {
            continue;
        }
        let mut lr = Rng::new(hash64(seed ^ 0xc5e7 ^ ((pi as u64) << 8)));
        // one where the trunk passes under this layer, so the wood shows through it
        let k = (-p.x / p.a).clamp(-0.85, 0.85);
        if lr.chance(0.5) {
            crevices[pi].push((k.acos() + lr.range(-0.12, 0.12), lr.range(0.2, 0.32), lr.range(0.18, 0.3)));
        }
        if lr.chance(0.6) {
            crevices[pi].push((lr.range(0.2, 0.8) * PI, lr.range(0.14, 0.3), lr.range(0.08, 0.18)));
        }
    }
    // What is at a point: the pad that owns it (with distance and height inside it), how
    // much shadow the layer above casts there, and whether it is an opening.
    let dormant: Vec<bool> = branches.iter().take(n).map(|b| b.dormant).collect();
    let look_ex = |x: f32, y: f32, jag: f32, skip_dormant: bool| -> (Option<(usize, f32, f32)>, f32, bool) {
        let mut owner: Option<(usize, f32, f32)> = None;
        let mut shadow = 0.0f32;
        let mut open = false;
        for (pi, p) in pads.iter().enumerate() {
            if (y - p.y).abs() > p.b * 1.4 || (x - p.x).abs() > p.a * 1.3 {
                continue;
            }
            if skip_dormant && dormant.get(p.lobe).copied().unwrap_or(false) {
                continue;
            }
            let (d, v, th) = p.probe(x, y);
            let edge = 1.0 + jag;
            if d < edge && owner.map_or(true, |o| d < o.1) {
                owner = Some((pi, d, v));
            }
            if v > 0.2 && d >= edge {
                // just under a pad's underside: its shadow falls on the layer below
                if d < 1.32 {
                    shadow = shadow.max(1.0 - (d - 1.0) / 0.32);
                }
                for &(c, w, depth) in &crevices[pi] {
                    let dt = (th - c + PI).rem_euclid(TAU) - PI;
                    if dt.abs() < w && d < edge + depth * (1.0 - (dt / w).powi(2)) {
                        open = true;
                    }
                }
            }
        }
        (owner, shadow, open || in_gap(x, y, jag * 1.6))
    };
    let look = |x: f32, y: f32, jag: f32| look_ex(x, y, jag, false);

    // ---- sample the foliage
    let dens = 0.42 * density.clamp(0.3, 2.0);
    let (mut bx0, mut by0, mut bx1, mut by1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for p in &pads {
        bx0 = bx0.min(p.x - p.a * 1.25);
        bx1 = bx1.max(p.x + p.a * 1.25);
        by0 = by0.min(p.y - p.b * 1.25);
        by1 = by1.max(p.y + p.b * 1.0);
    }
    // (x, y, lobe, size, bright, breathing)
    let mut foliage: Vec<(f32, f32, usize, f32, f32, f32)> = Vec::with_capacity(80_000);
    let count = ((bx1 - bx0) * (by1 - by0) * dens) as usize;
    for _ in 0..count {
        let x = rng.range(bx0, bx1);
        let y = rng.range(by0, by1);
        // fine raggedness of every outline
        let jag = (fbm(x * 0.12, y * 0.12, seed ^ 0x1a6, 2) - 0.5) * 0.34;
        let (owner, shadow, open) = look(x, y, jag);
        let Some((pi, d, v)) = owner else { continue };
        let p = &pads[pi];
        if open {
            continue;
        }
        // the layer below sits in the shadow of the one above: sparser and darker there
        if shadow > 0.0 && rng.f() < shadow * 0.55 {
            continue;
        }
        // undersides thin out a little (light comes from above)
        let under = smoothstep(0.35, 1.05, v);
        if rng.f() < under * 0.28 {
            continue;
        }
        // clumps of leaves: soft density variation, and fine dark flecks all through
        let nz = fbm(x * 0.07, y * 0.07, seed, 2);
        if rng.f() < (0.38 - nz).max(0.0) * 0.9 {
            continue;
        }
        if noise2(x * 0.42, y * 0.42, seed ^ 0x5bec) < 0.17 {
            continue;
        }
        let lit = 1.0 - 0.24 * under - 0.2 * shadow + 0.04 * (1.0 - d).max(0.0);
        let bright = (rng.range(0.84, 1.0) * lit).clamp(0.5, 1.0);
        foliage.push((x, y, p.lobe, rng.range(0.6, 1.3), bright, rng.range(0.4, 1.0)));
    }
    // Leaves along every outline: small blades that stick out and break the edge.
    for p in &pads {
        let perim = PI * (1.5 * (p.a + p.b) - (p.a * p.b).sqrt());
        let k = (perim / 3.2) as usize;
        let mut lr = Rng::new(hash64(seed ^ (p.x.to_bits() as u64) << 21 ^ p.y.to_bits() as u64));
        for _ in 0..k {
            let th = lr.range(0.0, TAU);
            let ((ex, ey), (nx, ny)) = p.edge(th);
            // skip edges buried inside a neighbouring pad
            if pads.iter().any(|q| !std::ptr::eq(q, p) && q.dist(ex, ey).0 < 0.86) {
                continue;
            }
            let lower = th.sin() > 0.35;
            if lower && lr.f() < 0.6 {
                continue;
            }
            let len = lr.range(4.0, 10.5) * if lower { 0.8 } else { 1.0 };
            let wid = lr.range(1.5, 3.1);
            let mut ang = ny.atan2(nx) + lr.range(-0.75, 0.75);
            if lower {
                // leaves under a pad hang down a little
                ang = ang * 0.6 + PI * 0.5 * 0.4;
            }
            let out = len * lr.range(0.05, 0.5);
            let (cx, cy) = (ex + nx * out, ey + ny * out);
            if in_gap(cx, cy, 0.0) {
                continue;
            }
            let (ca, sa) = (ang.cos(), ang.sin());
            let count = (len * wid * dens * 2.4) as usize + 4;
            // in full bloom the whole outline catches the light
            let tone = if full {
                1.0
            } else if lower {
                0.82
            } else {
                1.0
            };
            for _ in 0..count {
                // a blade: wide near the base, pointed at the tip
                let u = lr.range(-1.0, 1.0);
                let taper = (1.0 - u * u).sqrt() * (0.75 + 0.25 * (-u));
                let vv = lr.range(-1.0, 1.0) * taper;
                let lx = u * len * 0.5;
                let ly = vv * wid * 0.5;
                let x = cx + lx * ca - ly * sa;
                let y = cy + lx * sa + ly * ca;
                let sz = if full { lr.range(0.6, 1.05) } else { lr.range(0.5, 0.95) };
                foliage.push((x, y, p.lobe, sz, if full { 1.0 } else { lr.range(0.82, 1.0) * tone }, lr.range(0.5, 1.0)));
            }
        }
    }

    // ---- sub clusters (channels, people) inside each lobe: farthest point seeding
    let mut seeds: Vec<Vec<(f32, f32)>> = Vec::with_capacity(lobes.len());
    for (li, l) in lobes.iter().enumerate() {
        let k = l.subs.len().max(1);
        let pts: Vec<(f32, f32)> = foliage.iter().filter(|f| f.2 == li).step_by(9).map(|f| (f.0, f.1)).collect();
        let mut s: Vec<(f32, f32)> = Vec::new();
        if let Some(first) = pts.iter().copied().max_by(|a, b| (a.0 * l.side).partial_cmp(&(b.0 * l.side)).unwrap_or(std::cmp::Ordering::Equal)) {
            s.push(first);
        } else {
            s.push(l.center);
        }
        while s.len() < k && s.len() < pts.len() {
            let mut best = ((0.0, 0.0), -1.0f32);
            for &q in &pts {
                let d = s.iter().map(|z| (z.0 - q.0).powi(2) + (z.1 - q.1).powi(2)).fold(f32::MAX, f32::min);
                if d > best.1 {
                    best = (q, d);
                }
            }
            s.push(best.0);
        }
        s.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
        seeds.push(s);
    }
    let mut sums: Vec<Vec<(f64, f64, usize)>> = lobes.iter().map(|l| vec![(0.0, 0.0, 0); l.subs.len()]).collect();
    for &(x, y, li, size, bright, breath) in &foliage {
        let s = &seeds[li];
        let mut best = (0usize, f32::MAX);
        for (si, z) in s.iter().enumerate() {
            let d = (z.0 - x).powi(2) + (z.1 - y).powi(2);
            if d < best.1 {
                best = (si, d);
            }
        }
        let sub = best.0.min(lobes[li].subs.len() - 1);
        parts.push(Particle { x, y, size, bright, a: (li * MAX_SUBS + sub) as f32, b: rng.f(), c: 0.0, d: breath });
        let acc = &mut sums[li][sub];
        acc.0 += x as f64;
        acc.1 += y as f64;
        acc.2 += 1;
    }

    // Wood is only drawn where no leaves cover it: in the gaps, between the layers and
    // under the crown. (Drawn over foliage it would read as a bright seam.)
    // (a dormant branch is drawn curled up small: the wood behind it shows)
    let covered = |x: f32, y: f32| -> bool {
        let jag = (fbm(x * 0.12, y * 0.12, seed ^ 0x1a6, 2) - 0.5) * 0.34;
        let (owner, _, open) = look_ex(x, y, jag, true);
        !open && owner.map_or(false, |o| o.1 < 0.97 + jag)
    };
    // Trunk: three layers woven together, so it reads as solid wood at any size: a
    // narrow, packed, bright core, and a wider, dimmer front and back that wind round
    // it the opposite ways, like the strands of a rope of bark. (`c` is wood, and how
    // far up the trunk: the sap reads it.)
    let trunk_top = crown_top + span * 0.12;
    let dens = density.clamp(0.4, 2.0);
    let mut y = 0.0f32;
    while y > trunk_top {
        let t = y / trunk_top; // 0 at ground .. 1 at top
        let half = (5.4 - 3.2 * t) * (0.7 + 0.3 * g);
        let xc = (y * 0.006).sin() * 1.6;
        let c = 1.0 + 0.999 * t;
        let low = y < crown_bottom + 60.0;
        let core = half * 0.42;
        for _ in 0..(core * 3.2 * dens) as usize + 3 {
            let x = xc + rng.range(-core, core);
            if low && covered(x, y) {
                continue;
            }
            parts.push(Particle { x, y: y + rng.range(-0.4, 0.4), size: rng.range(0.85, 1.25), bright: rng.range(0.9, 1.0), a: TRUNK_REGION, b: rng.f(), c, d: 0.15 });
        }
        for side in [-1.0f32, 1.0] {
            for _ in 0..(half * 1.5 * dens) as usize + 2 {
                let u = rng.range(-1.0, 1.0);
                let x = xc + u * half * 1.06;
                let edge = (u.abs() - 0.78).max(0.0) * 4.5;
                if rng.f() < edge * 0.6 || (low && covered(x, y)) {
                    continue;
                }
                // the strands: bright bands slanting round the trunk, one way in front
                // and the other behind
                let strand = 0.5 + 0.5 * (u * 3.4 + side * y * 0.42).sin();
                let bright = if side > 0.0 { 0.62 + 0.3 * strand } else { 0.5 + 0.22 * strand };
                parts.push(Particle { x, y: y + rng.range(-0.4, 0.4), size: rng.range(0.6, 1.0), bright, a: TRUNK_REGION, b: rng.f(), c, d: 0.15 });
            }
        }
        y -= 0.85;
    }
    // Branches: rising from the trunk into each pad, with a twig or two, seen in the gaps.
    let twig = |parts: &mut Vec<Particle>, rng: &mut Rng, (x0, y0): (f32, f32), (x1, y1): (f32, f32), w0: f32, region: f32, bow: f32| {
        let len = ((x1 - x0).powi(2) + (y1 - y0).powi(2)).sqrt();
        let steps = (len / 0.7) as usize;
        for k in 0..steps {
            let t = k as f32 / steps.max(1) as f32;
            let x = x0 + (x1 - x0) * t;
            let y = y0 + (y1 - y0) * t - (t * PI).sin() * bow;
            let w = w0 * (1.0 - t * 0.65);
            if covered(x, y) {
                continue;
            }
            for _ in 0..2 {
                // c = 1: wood (it stays where it is when its branch curls up)
                parts.push(Particle { x: x + rng.range(-w, w), y: y + rng.range(-0.8, 0.8), size: rng.range(0.55, 0.95), bright: rng.range(0.8, 0.95), a: region, b: rng.f(), c: 1.0, d: 0.3 });
            }
        }
    };
    // A dormant branch is a bud on a bare twig that pokes out of the crown on its side
    // (inside, the living branches around it would hide it).
    let dormant_lobe = |r: f32| r < TRUNK_REGION && lobes.get(r as usize / MAX_SUBS).map_or(false, |l| l.dormant);
    let edges: Vec<f32> = lobes
        .iter()
        .map(|l| {
            if !l.dormant {
                return 0.0;
            }
            let y = l.center.1 - 3.0;
            parts.iter().filter(|p| p.c < 0.5 && !dormant_lobe(p.a) && (p.y - y).abs() < 7.0 && p.x * l.side > 0.0).map(|p| p.x * l.side).fold(0.0f32, f32::max)
        })
        .collect();
    for (li, l) in lobes.iter_mut().enumerate() {
        if l.dormant {
            let t = (l.center.1 / trunk_top).clamp(0.0, 1.0);
            let half = (5.4 - 3.2 * t) * (0.7 + 0.3 * g);
            let out = edges[li].max(half) + 9.0;
            l.bud = (l.side * out, l.center.1 - 3.0);
        }
    }
    for (li, l) in lobes.iter().enumerate() {
        let region = (li * MAX_SUBS) as f32;
        if l.dormant {
            // a short bare twig out of the crown to the bud (inside the leaves it is hidden)
            let start = (l.bud.0 - l.side * 22.0, l.bud.1 + 6.0);
            twig(&mut parts, &mut rng, start, l.bud, 0.8, region, 2.5);
            continue;
        }
        let start = (0.0f32, (l.center.1 + 34.0).min(-20.0).max(trunk_top));
        let end = (l.center.0 * 0.8, l.center.1 - 4.0);
        twig(&mut parts, &mut rng, start, end, 1.4, region, 7.0);
        let mid = ((start.0 + end.0) * 0.5, (start.1 + end.1) * 0.5 - 3.0);
        let dir = if l.side < 0.0 { 1.0 } else { -1.0 };
        twig(&mut parts, &mut rng, mid, (mid.0 + dir * 18.0, mid.1 - 16.0), 0.9, region, 3.0);
    }

    // Region geometry (centroids, edges) for annotations.
    for (li, l) in lobes.iter_mut().enumerate() {
        let mut lx0 = f32::MAX;
        let mut lx1 = f32::MIN;
        let mut ly0 = f32::MAX;
        let mut ly1 = f32::MIN;
        for (si, s) in l.subs.iter_mut().enumerate() {
            let (sx, sy, c) = sums[li][si];
            if c > 0 {
                s.centroid = ((sx / c as f64) as f32, (sy / c as f64) as f32);
            } else {
                s.centroid = l.center;
            }
            s.count = c;
            s.edge_l = s.centroid;
            s.edge_r = s.centroid;
            s.low = s.centroid;
        }
        for p in &parts {
            if p.a == TRUNK_REGION {
                continue;
            }
            let r = p.a as usize;
            if r / MAX_SUBS != li {
                continue;
            }
            lx0 = lx0.min(p.x);
            lx1 = lx1.max(p.x);
            ly0 = ly0.min(p.y);
            ly1 = ly1.max(p.y);
            let s = &mut l.subs[r % MAX_SUBS];
            if (p.x - s.centroid.0).abs() < 6.0 && p.y > s.low.1 && p.c < 0.5 {
                s.low = (p.x, p.y);
            }
            if (p.y - s.centroid.1).abs() < 7.0 {
                if p.x < s.edge_l.0 {
                    s.edge_l = (p.x, p.y);
                }
                if p.x > s.edge_r.0 {
                    s.edge_r = (p.x, p.y);
                }
            }
        }
        l.bounds = (lx0, ly0, lx1, ly1);
        // Lobe edges at the lobe's centre height.
        let mut el = (l.center.0, l.center.1);
        let mut er = el;
        for p in &parts {
            if p.a != TRUNK_REGION && (p.a as usize) / MAX_SUBS == li && (p.y - l.center.1).abs() < 9.0 {
                if p.x < el.0 {
                    el = (p.x, p.y);
                }
                if p.x > er.0 {
                    er = (p.x, p.y);
                }
            }
        }
        l.edge_l = el;
        l.edge_r = er;
    }

    // Hit grid.
    let (mut gx0, mut gy0, mut gx1, mut gy1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for p in &parts {
        gx0 = gx0.min(p.x);
        gy0 = gy0.min(p.y);
        gx1 = gx1.max(p.x);
        gy1 = gy1.max(p.y);
    }
    let cell = 8.0;
    let cols = (((gx1 - gx0) / cell).ceil() as usize).max(1) + 1;
    let rows = (((gy1 - gy0) / cell).ceil() as usize).max(1) + 1;
    let mut counts: Vec<std::collections::HashMap<u16, u16>> = vec![Default::default(); cols * rows];
    for p in &parts {
        let cx = ((p.x - gx0) / cell) as usize;
        let cy = ((p.y - gy0) / cell) as usize;
        if cx < cols && cy < rows {
            *counts[cy * cols + cx].entry(p.a as u16).or_insert(0) += 1;
        }
    }
    let cells = counts.into_iter().map(|m| m.into_iter().max_by_key(|e| e.1).unwrap_or((TRUNK_REGION as u16, 0))).collect();
    let grid = HitGrid { x0: gx0, y0: gy0, cell, cols, rows, cells };
    TreeGeom { particles: parts, lobes, grid, top: crown_top, bottom: crown_bottom }
}

/// Vegetation along the bottom edge. x in logical px from the left, y in px above the
/// ground line (negative is up).
pub struct GrassGeom {
    pub particles: Vec<Particle>,
    pub slot_x: [f32; 16],
    pub width: f32,
}

/// `keep_right`: room at the right end that the participant flowers stay out of.
pub fn build_grass(width: f32, density: f32, seed: u64, keep_right: f32) -> GrassGeom {
    let mut rng = Rng::new(seed ^ 0x6a55);
    let mut out: Vec<Particle> = Vec::with_capacity(60_000);
    let dens = density.clamp(0.2, 2.0);
    let w = width.max(200.0);

    fn stem(out: &mut Vec<Particle>, rng: &mut Rng, x: f32, h: f32, bend: f32, thick: f32, slot: f32, phase: f32, step: f32) -> (f32, f32) {
        let steps = (h / step) as usize + 1;
        let mut tip = (x, 0.0);
        for k in 0..=steps {
            let t = k as f32 / steps as f32;
            let px = x + bend * t * t;
            let py = -h * t;
            let width = thick * (1.0 - t * 0.6);
            let n = if width > 1.1 { 2 } else { 1 };
            for _ in 0..n {
                out.push(Particle { x: px + rng.range(-width, width) * 0.5, y: py, size: rng.range(0.42, 0.72), bright: rng.range(0.74, 0.98), a: slot, b: phase, c: t, d: h * 0.13 });
            }
            tip = (px, py);
        }
        tip
    }

    fn head(out: &mut Vec<Particle>, rng: &mut Rng, kind: usize, cx: f32, cy: f32, h: f32, slot: f32, phase: f32, scale: f32) {
        let flex = h * 0.13;
        let dot = |out: &mut Vec<Particle>, x: f32, y: f32, s: f32, rng: &mut Rng| {
            let hf = (-y / h).clamp(0.0, 1.05);
            out.push(Particle { x, y, size: s, bright: rng.range(0.78, 1.0), a: slot, b: phase, c: hf, d: flex });
        };
        match kind {
            0 => {
                // Puff (dandelion clock)
                let r = rng.range(3.6, 6.2) * scale;
                let n = (r * r * 3.2) as usize + 20;
                for _ in 0..n {
                    let a = rng.range(0.0, std::f32::consts::TAU);
                    let d = rng.f().powf(0.35) * r;
                    dot(out, cx + a.cos() * d, cy + a.sin() * d, rng.range(0.38, 0.7), rng);
                }
            }
            1 => {
                // Small daisy
                let petals = 5 + rng.int(3);
                let r = rng.range(2.6, 4.2) * scale;
                for p in 0..petals {
                    let a = p as f32 / petals as f32 * std::f32::consts::TAU + rng.f();
                    for k in 0..7 {
                        let d = r * (0.3 + k as f32 / 7.0 * 0.7);
                        dot(out, cx + a.cos() * d + rng.range(-0.4, 0.4), cy + a.sin() * d + rng.range(-0.4, 0.4), rng.range(0.45, 0.75), rng);
                    }
                }
                for _ in 0..6 {
                    dot(out, cx + rng.range(-0.8, 0.8), cy + rng.range(-0.8, 0.8), 0.7, rng);
                }
            }
            2 => {
                // Lavender / spike
                let n = 5 + rng.int(5);
                for k in 0..n {
                    let yy = cy + k as f32 * 2.8 * scale;
                    let side = if k % 2 == 0 { -1.0 } else { 1.0 };
                    for _ in 0..9 {
                        dot(out, cx + side * 1.2 + rng.range(-1.4, 1.4), yy + rng.range(-1.4, 1.4), rng.range(0.42, 0.72), rng);
                    }
                }
            }
            3 => {
                // Bud / teardrop
                let r = rng.range(1.8, 3.0) * scale;
                for _ in 0..30 {
                    let a = rng.range(0.0, std::f32::consts::TAU);
                    let d = rng.f().sqrt() * r;
                    dot(out, cx + a.cos() * d * 0.75, cy + a.sin() * d * 1.25 - r * 0.4, rng.range(0.42, 0.72), rng);
                }
            }
            _ => {
                // Umbel: little rays with dots
                let rays = 5 + rng.int(4);
                for k in 0..rays {
                    let a = -std::f32::consts::PI * (0.15 + 0.7 * k as f32 / (rays - 1) as f32);
                    let l = rng.range(3.5, 6.0) * scale;
                    for j in 0..6 {
                        let d = l * j as f32 / 6.0;
                        dot(out, cx + a.cos() * d, cy + a.sin() * d, 0.42, rng);
                    }
                    for _ in 0..5 {
                        dot(out, cx + a.cos() * l + rng.range(-0.9, 0.9), cy + a.sin() * l + rng.range(-0.9, 0.9), 0.6, rng);
                    }
                }
            }
        }
    }

    fn leaf(out: &mut Vec<Particle>, rng: &mut Rng, x: f32, y: f32, ang: f32, len: f32, h: f32, slot: f32, phase: f32) {
        let n = (len * 3.0) as usize;
        for k in 0..n {
            let t = k as f32 / n as f32;
            let wdt = (t * std::f32::consts::PI).sin() * len * 0.22;
            let px = x + ang.cos() * len * t;
            let py = y + ang.sin() * len * t;
            for _ in 0..2 {
                let o = rng.range(-wdt, wdt);
                let qx = px - ang.sin() * o;
                let qy = py + ang.cos() * o;
                out.push(Particle { x: qx, y: qy, size: rng.range(0.4, 0.66), bright: rng.range(0.74, 0.95), a: slot, b: phase, c: (-qy / h).clamp(0.0, 1.0), d: h * 0.13 });
            }
        }
    }

    // Grass tufts with noise-driven gaps. Every blade has its own height and its own
    // stiffness (kept in its flex): mostly short thick grass that barely moves, some
    // medium blades, and now and then a tall thin weed that sways wildly.
    let mut x = -6.0f32;
    while x < w + 6.0 {
        let field = fbm(x * 0.0042, 3.7, seed, 3);
        let local = noise2(x * 0.03, 9.1, seed ^ 99);
        let presence = ((field - 0.3) * 2.6).clamp(0.0, 1.0);
        if rng.f() < presence * dens.min(1.3) {
            let blades = 1 + (rng.f() * 5.0 * (0.4 + presence)) as usize;
            for _ in 0..blades {
                let kind = rng.f();
                let (h, th, stiff) = if kind < 0.6 {
                    (rng.range(4.0, 12.0) * (0.75 + 0.5 * presence), rng.range(1.5, 2.2), rng.range(0.22, 0.55))
                } else if kind < 0.93 {
                    (rng.range(11.0, 28.0) * (0.6 + 0.6 * presence) * (0.7 + 0.6 * local), rng.range(1.0, 1.6), rng.range(0.7, 1.25))
                } else {
                    (rng.range(32.0, 66.0), rng.range(0.65, 0.9), rng.range(1.7, 2.7))
                };
                let bend = rng.range(-0.45, 0.45) * h * if kind >= 0.93 { 0.6 } else { 1.0 };
                let phase = rng.range(0.0, 6.28);
                let bx = x + rng.range(-2.5, 2.5);
                let from = out.len();
                stem(&mut out, &mut rng, bx, h, bend, th, 0.0, phase, 0.62);
                for p in &mut out[from..] {
                    p.d *= stiff;
                }
            }
        }
        x += rng.range(2.8, 7.5) / dens.max(0.4);
    }

    // Tiny flowers low in the grass: a short stem and a head of a few dots that nods
    // on its own (its flex is kept negative to say so).
    let mut x = rng.range(4.0, 30.0);
    while x < w - 4.0 {
        let h = rng.range(7.0, 20.0);
        let phase = rng.range(0.0, 6.28);
        let bend = rng.range(-0.25, 0.25) * h;
        let tip = stem(&mut out, &mut rng, x, h, bend, 0.7, 0.0, phase, 0.6);
        let petals = 4 + rng.int(3);
        let r = rng.range(1.2, 2.2);
        let flex = -(h * 0.13 * rng.range(0.8, 1.3));
        for k in 0..petals {
            let a = k as f32 / petals as f32 * std::f32::consts::TAU + rng.f();
            out.push(Particle { x: tip.0 + a.cos() * r, y: tip.1 + a.sin() * r, size: rng.range(0.5, 0.75), bright: rng.range(0.85, 1.0), a: 0.0, b: phase, c: 1.0, d: flex });
        }
        out.push(Particle { x: tip.0, y: tip.1, size: 0.7, bright: 1.0, a: 0.0, b: phase, c: 1.0, d: flex });
        x += rng.range(22.0, 75.0) / dens.max(0.4);
    }

    // Wildflowers.
    let mut x = rng.range(10.0, 60.0);
    while x < w - 4.0 {
        let field = fbm(x * 0.0042, 3.7, seed, 3);
        if field > 0.36 {
            let h = rng.range(26.0, 96.0) * (0.6 + field * 0.7);
            let phase = rng.range(0.0, 6.28);
            let bend = rng.range(-0.22, 0.22) * h;
            let tip = stem(&mut out, &mut rng, x, h, bend, 0.9, 0.0, phase, 0.55);
            if rng.chance(0.6) {
                let ly = -h * rng.range(0.2, 0.5);
                let side = if rng.chance(0.5) { -1.0 } else { 1.0 };
                let ll = rng.range(5.0, 9.0);
                leaf(&mut out, &mut rng, x + bend * 0.1, ly, if side < 0.0 { -2.5 } else { -0.6 }, ll, h, 0.0, phase);
            }
            let kind = rng.int(5);
            head(&mut out, &mut rng, kind, tip.0, tip.1, h, 0.0, phase, 1.0);
        }
        x += rng.range(38.0, 120.0) / dens.max(0.4);
    }

    // Participant slots: taller flower clusters that grow when someone joins voice.
    // The right half is drawn in so they stay clear of whoever stands in the corner.
    let (mid, x1) = (w * 0.5, w * 0.93);
    let end = (w - keep_right).max(w * 0.6).min(x1);
    let mut slot_x = [0.0f32; 16];
    for i in 0..16 {
        // Interleave so the first few participants spread across the width.
        let order = [8usize, 3, 13, 5, 11, 1, 15, 7, 10, 2, 14, 4, 12, 0, 9, 6][i];
        let sx = w * (0.07 + 0.86 * (order as f32 + 0.5) / 16.0);
        let sx = if sx > mid { mid + (sx - mid) * (end - mid) / (x1 - mid) } else { sx };
        let sx = sx + rng.range(-12.0, 12.0);
        slot_x[i] = sx;
        let slot = (i + 1) as f32;
        for f in 0..3 {
            let h = rng.range(62.0, 118.0) * if f == 0 { 1.0 } else { 0.78 };
            let px = sx + (f as f32 - 1.0) * rng.range(6.0, 11.0);
            let phase = rng.range(0.0, 6.28);
            let bend = rng.range(-0.18, 0.18) * h;
            let tip = stem(&mut out, &mut rng, px, h, bend, 1.0, slot, phase, 0.55);
            let ll = rng.range(6.0, 10.0);
            leaf(&mut out, &mut rng, px + bend * 0.12, -h * 0.35, if f % 2 == 0 { -2.4 } else { -0.7 }, ll, h, slot, phase);
            let kind = [0usize, 1, 2, 4, 3][(i + f) % 5];
            head(&mut out, &mut rng, kind, tip.0, tip.1, h, slot, phase, 1.15);
        }
    }
    GrassGeom { particles: out, slot_x, width: w }
}

/// Sparse, faint stars in normalized screen coordinates.
pub fn build_stars(w: f32, h: f32, seed: u64) -> Vec<Particle> {
    let mut rng = Rng::new(seed ^ 0x57a5);
    let n = ((w * h) * 0.000085) as usize + 20;
    (0..n).map(|_| Particle { x: rng.f(), y: rng.f() * 0.92, size: rng.range(0.32, 0.7), bright: rng.range(0.18, 0.5), a: rng.f(), b: rng.range(0.0, 0.28), c: 0.0, d: 0.0 }).collect()
}
