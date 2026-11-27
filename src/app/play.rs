//! Play: dice for roleplay and games, and personas.
//!
//! `/roll` (or `/roll 2d6+1`, `/roll d100`) throws dice into the conversation: a small
//! stippled die materializes, tumbles and bounces along the line, lands, and its
//! result rises out of it in large figures. The numbers come from the operating
//! system's random source, the same for everyone who sees the message.
//!
//! Personas: speak as a character. `/as Name` makes (or picks) a persona and speaks
//! as it until `/as` alone brings you back; `/as Name tall`, `small` or `winged` picks
//! its silhouette. While you speak as one, your figure wears its shape (a tall
//! cloaked figure, a small round one, a winged one), settling round you in dust, and
//! your messages carry its name.

use super::App;
use crate::anim;
use crate::font::Font;
use crate::model::{now, Id, Message, Persona};
use crate::text::Style;
use crate::ui::{self, TextFx};

const TAU: f32 = std::f32::consts::TAU;

/// "2d6+1" to (how many, sides, plus); nothing is one twenty sided die.
pub fn parse_roll(s: &str) -> Option<(u32, u32, i32)> {
    let s = s.trim().to_lowercase().replace(' ', "");
    if s.is_empty() {
        return Some((1, 20, 0));
    }
    let (dice, plus) = match s.find(|c| c == '+' || c == '-') {
        Some(i) => {
            let v: i32 = s[i + 1..].parse().ok()?;
            (&s[..i], if &s[i..i + 1] == "-" { -v } else { v })
        }
        None => (s.as_str(), 0),
    };
    let (n, sides) = match dice.split_once('d') {
        Some((a, b)) => (if a.is_empty() { 1 } else { a.parse().ok()? }, b.parse().ok()?),
        None => return None,
    };
    if !(1..=20).contains(&n) || !(2..=1000).contains(&sides) || plus.abs() > 1000 {
        return None;
    }
    Some((n, sides, plus))
}

/// A fair throw of one die from the system's random source.
fn throw(sides: u32) -> u32 {
    let mut b = [0u8; 8];
    if !crate::platform::os_random(&mut b) {
        b = (anim::hash64(now() as u64 ^ sides as u64)).to_le_bytes();
    }
    // reject the uneven top so every face is equally likely
    let v = u64::from_le_bytes(b);
    let zone = u64::MAX - (u64::MAX % sides as u64);
    if v >= zone {
        return throw(sides);
    }
    (v % sides as u64) as u32 + 1
}

impl App {
    /// Slash commands typed into the composer. True when one was handled.
    pub(super) fn slash(&mut self, ch: Id, text: &str) -> bool {
        let Some(rest) = text.strip_prefix('/') else { return false };
        let (cmd, args) = rest.split_once(' ').unwrap_or((rest, ""));
        match cmd {
            "roll" | "r" => {
                match parse_roll(args) {
                    Some((n, sides, plus)) => {
                        let faces: Vec<u32> = (0..n).map(|_| throw(sides)).collect();
                        let total = faces.iter().sum::<u32>() as i32 + plus;
                        let spec = format!(
                            "{n}d{sides}{}",
                            if plus > 0 {
                                format!("+{plus}")
                            } else if plus < 0 {
                                format!("{plus}")
                            } else {
                                String::new()
                            }
                        );
                        let faces_s: Vec<String> = faces.iter().map(|f| f.to_string()).collect();
                        let extra = format!("roll:{spec}:{total}:{}", faces_s.join(","));
                        self.post_extra(ch, format!("rolled {spec}"), extra);
                    }
                    None => self.toast_note("a roll is like 1d20, 2d6+1 or d100"),
                }
                true
            }
            "as" => {
                let args = args.trim();
                if args.is_empty() {
                    self.store.extra.persona = None;
                    self.persona_at = self.time;
                    self.toast_note("speaking as yourself");
                } else {
                    let mut words: Vec<&str> = args.split_whitespace().collect();
                    let shape = match words.last().copied() {
                        Some("tall") | Some("cloaked") => Some(0),
                        Some("small") | Some("round") => Some(1),
                        Some("winged") => Some(2),
                        _ => None,
                    };
                    if shape.is_some() && words.len() > 1 {
                        words.pop();
                    }
                    let name: String = words.join(" ").chars().take(32).collect();
                    let i = match self.store.extra.personas.iter().position(|p| p.name.eq_ignore_ascii_case(&name)) {
                        Some(i) => {
                            if let Some(sh) = shape {
                                self.store.extra.personas[i].shape = sh;
                            }
                            i
                        }
                        None => {
                            self.store.extra.personas.push(Persona { name: name.clone(), shape: shape.unwrap_or(0) });
                            self.store.extra.personas.len() - 1
                        }
                    };
                    self.store.extra.persona = Some(i);
                    self.persona_at = self.time;
                    self.toast_note(&format!("speaking as {name}"));
                }
                self.store.touch();
                true
            }
            "sticker" => {
                let want = args.trim().to_lowercase();
                match super::expr::STICKERS.iter().position(|s| !s.is_empty() && (s.replace(' ', "") == want.replace(' ', "") || s.starts_with(&want))) {
                    Some(k) => self.send_sticker(ch, k as u8),
                    None => self.toast_note("stickers: wizard hat, cat ears, crown, halo, horns, bow"),
                }
                true
            }
            "tether" => {
                if args.trim() == "stop" || self.tether.as_ref().map_or(false, |t| t.ch == ch) {
                    self.stop_tether();
                } else {
                    self.stop_tether();
                    self.start_tether(ch);
                }
                true
            }
            _ => self.moderation_slash(ch, cmd, args),
        }
    }

    /// Post a message with an extra tag (and the persona, if you speak as one).
    pub(super) fn post_extra(&mut self, ch: Id, text: String, extra: String) {
        let me = self.store.me;
        let id = self.store.post_ex(ch, me, text, None, None, None, Vec::new(), now());
        let tag = match self.persona_tag() {
            Some(p) if extra.is_empty() => p,
            Some(p) => format!("{extra}|{p}"),
            None => extra,
        };
        if let Some(m) = self.store.channel_mut(ch).and_then(|c| c.messages.iter_mut().find(|m| m.id == id)) {
            m.extra = tag;
        }
        self.store.touch();
        let time = self.time;
        if let Some(st) = self.chats.get_mut(&ch) {
            st.arrived(id, time);
            st.scroll.scroll_to(0.0);
            st.new_below = 0;
        }
        self.figure_active();
    }

    /// The tag a message gets when you speak as a persona ("as:Name").
    pub(super) fn persona_tag(&self) -> Option<String> {
        let p = self.store.extra.persona.and_then(|i| self.store.extra.personas.get(i))?;
        Some(format!("as:{}", p.name.replace('|', " ")))
    }

    /// A dice roll in the conversation: the die tumbles in and bounces along the line,
    /// lands, and its result rises out of it.
    pub(super) fn draw_roll_row(&mut self, m: &Message, x: f32, y: f32, alpha: f32) {
        let Some(tag) = m.tag("roll") else { return };
        let parts: Vec<&str> = tag.split(':').collect();
        let (spec, total, faces) = (parts.first().copied().unwrap_or(""), parts.get(1).copied().unwrap_or("?"), parts.get(2).copied().unwrap_or(""));
        let sides: u32 = spec.split('d').nth(1).and_then(|s| s.split(|c| c == '+' || c == '-').next()).and_then(|s| s.parse().ok()).unwrap_or(20);
        let pal = self.ui.pal;
        let ts = self.ts();
        let t = self.time;
        let still = self.motion() <= 0.0 || self.store.settings.reduced_motion;
        let ch = self.current_channel().unwrap_or(0);
        let since = self.chats.get(&ch).and_then(|st| st.appear.get(&m.id)).map_or(9.0, |a| t - a);
        let land = 0.9;
        let ground = y + 46.0 * ts;
        // the tumble: across from the left, bouncing lower each time, spinning
        let (dx, dy, spin) = if since < land && !still {
            let u = since / land;
            let bounce = ((u * 3.0 * std::f32::consts::PI).sin()).abs() * 26.0 * (1.0 - u) * (1.0 - u);
            ((1.0 - anim::ease_out_cubic(u)) * -140.0, -bounce, (1.0 - u) * 9.0)
        } else {
            (0.0, 0.0, 0.0)
        };
        let (cx, cy) = (x + 30.0 + dx, ground - 16.0 + dy);
        let r = 13.0;
        // the die: a real solid turning in the air (a d20 an icosahedron, a d6 a cube,
        // a d8 an octahedron, a d4 a tetrahedron), its edges in stippled light, the far
        // ones fainter
        let verts = solid(sides);
        let edges = solid_edges(&verts);
        let (rx, ry) = (0.55 + spin * 1.3, 0.35 + spin * 0.9);
        let (sx, cx_) = (rx.sin(), rx.cos());
        let (sy, cy_) = (ry.sin(), ry.cos());
        let proj: Vec<(f32, f32, f32)> = verts
            .iter()
            .map(|v| {
                // turn about x, then about y
                let (y1, z1) = (v[1] * cx_ - v[2] * sx, v[1] * sx + v[2] * cx_);
                let (x2, z2) = (v[0] * cy_ + z1 * sy, -v[0] * sy + z1 * cy_);
                (cx + x2 * r, cy + y1 * r, z2)
            })
            .collect();
        for (i, j) in edges {
            let (a, b) = (proj[i], proj[j]);
            let depth = ((a.2 + b.2) * 0.5 + 1.0) * 0.5;
            let col = ui::with_alpha(ui::mix(pal.dim, pal.ink, 0.35 + 0.65 * depth), alpha * (0.35 + 0.65 * depth));
            let n = (((b.0 - a.0).hypot(b.1 - a.1)) / 2.2).max(3.0) as usize;
            for k in 0..=n {
                let u = k as f32 / n as f32;
                self.ui.circle(a.0 + (b.0 - a.0) * u, a.1 + (b.1 - a.1) * u, 0.55 + 0.2 * depth, col);
            }
        }
        // its shadow on the line
        self.ui.glow(cx, ground + 2.0, 14.0 * (1.0 + dy / 60.0), ui::with_alpha(pal.bg, 0.5 * alpha));
        if since < land + 0.1 && !still {
            self.ui.wants_frame = true;
        }
        // landed: the result rises out of it
        let k = if still { 1.0 } else { anim::spring_step(since - land, 14.0, 0.5).clamp(0.0, 1.2) };
        if k > 0.0 {
            let big = Style::new(Font::Light, 24.0 * ts, ui::with_alpha(pal.ink, alpha * k.min(1.0)));
            let tw = self.ui.measure(total, big);
            self.ui.label(total, cx - tw * 0.5 + 40.0 + 14.0 * (1.0 - k.min(1.0)), cy - 15.0 * ts, big, TextFx::None);
            let small = Style::new(Font::Regular, 11.5 * ts, ui::with_alpha(pal.dim, alpha * k.min(1.0)));
            let detail = if faces.contains(',') { format!("{spec}   {faces}") } else { spec.to_string() };
            self.ui.label(&detail, cx + 40.0 + tw * 0.5 + 12.0, cy - 6.0 * ts, small, TextFx::None);
            if k < 1.0 && !still {
                self.ui.wants_frame = true;
            }
        }
    }

    /// While you speak as a persona, your figure wears its shape: a tall hooded cloak,
    /// a small round body, or wings, settling round you in dust.
    pub(super) fn persona_ui(&mut self) {
        let Some(p) = self.store.extra.persona.and_then(|i| self.store.extra.personas.get(i)).cloned() else { return };
        if !self.awake() || self.fell_dead() {
            return;
        }
        let pal = self.ui.pal;
        let t = self.time;
        let still = self.motion() <= 0.0 || self.store.settings.reduced_motion;
        let (hx, hy, rx, ry) = self.figure_head();
        let chest = self.figure_chest();
        let settle = if still { 1.0 } else { anim::smoothstep(0.0, 0.9, t - self.persona_at) };
        let col = ui::with_alpha(ui::mix(pal.bg, pal.soft, 0.75), 0.85);
        let mut n = 0u64;
        let mut dot = |app: &mut App, x: f32, y: f32| {
            n += 1;
            // each dot falls in from above to its place on the shape
            let h = anim::hash01(n ^ 0x9e57);
            let fall = (1.0 - anim::smoothstep(h * 0.4, h * 0.4 + 0.6, settle)) * 60.0;
            app.ui.circle(x, y - fall, 0.65, col);
        };
        match p.shape {
            0 => {
                // a tall hooded cloak: a peaked hood over the head, falling wide to the grass
                let ground = self.ground_y();
                for i in 0..24 {
                    let a = std::f32::consts::PI * (1.0 + i as f32 / 23.0);
                    let peak = (1.0 - (i as f32 / 23.0 - 0.5).abs() * 2.0).powi(2) * ry * 0.9;
                    dot(self, hx + a.cos() * rx * 1.45, hy + a.sin() * ry * 1.4 - peak);
                }
                let steps = ((ground - hy) / 4.0).max(4.0) as usize;
                for j in 0..steps {
                    let u = j as f32 / steps as f32;
                    let half = rx * (1.4 + 1.6 * u);
                    let y = hy + u * (ground - hy);
                    dot(self, hx - half, y);
                    dot(self, hx + half, y);
                }
            }
            1 => {
                // a small round being: a ring of dust round the body
                for i in 0..34 {
                    let a = i as f32 / 34.0 * TAU;
                    dot(self, chest.0 + a.cos() * rx * 2.4, chest.1 + 6.0 + a.sin() * ry * 2.2);
                }
            }
            _ => {
                // wings from the shoulders
                for s in [-1.0f32, 1.0] {
                    for i in 0..16 {
                        let u = i as f32 / 15.0;
                        let a = 0.3 + 1.1 * u;
                        let sweep = if still { 0.0 } else { (t * 1.6).sin() * 0.08 };
                        dot(self, chest.0 + s * (rx * 1.2 + a.cos() * rx * 3.2), chest.1 - 4.0 - (a + sweep).sin() * ry * 2.2 * u);
                        if i % 3 == 0 {
                            dot(self, chest.0 + s * (rx * 1.2 + a.cos() * rx * 2.4), chest.1 + 2.0 - a.sin() * ry * 1.4 * u);
                        }
                    }
                }
            }
        }
        // its name, faint, over the star
        let st = Style::new(Font::Italic, 11.0 * self.ts(), ui::with_alpha(pal.dim, 0.8 * settle));
        let tw = self.ui.measure(&p.name, st);
        self.ui.label(&p.name, hx - tw * 0.5, hy - ry * 3.4, st, TextFx::None);
        if settle < 1.0 && !still {
            self.ui.wants_frame = true;
        }
    }
}

impl App {
    /// A persona's small silhouette where an avatar would be.
    pub(super) fn persona_avatar(&mut self, shape: u8, cx: f32, cy: f32, r: f32, alpha: f32) {
        let pal = self.ui.pal;
        let col = ui::with_alpha(ui::mix(pal.soft, pal.ink, 0.7), alpha);
        match shape {
            0 => {
                // a hooded cloak: a peak, the hood's opening, the cloak widening down
                for i in 0..20 {
                    let u = i as f32 / 19.0;
                    let a = std::f32::consts::PI * (1.0 + u);
                    let peak = (1.0 - (u - 0.5).abs() * 2.0).powi(2) * r * 0.35;
                    self.ui.circle(cx + a.cos() * r * 0.55, cy - r * 0.2 + a.sin() * r * 0.55 - peak, 0.55, col);
                }
                for j in 0..7 {
                    let u = j as f32 / 6.0;
                    let half = r * (0.55 + 0.4 * u);
                    let y = cy - r * 0.2 + u * r * 1.1;
                    self.ui.circle(cx - half, y, 0.55, col);
                    self.ui.circle(cx + half, y, 0.55, col);
                }
                self.ui.circle(cx, cy - r * 0.15, 1.3, ui::with_alpha(pal.bg, alpha));
            }
            1 => {
                for i in 0..18 {
                    let a = i as f32 / 18.0 * TAU;
                    self.ui.circle(cx + a.cos() * r * 0.7, cy + a.sin() * r * 0.7, 0.6, col);
                }
                self.ui.circle(cx - r * 0.22, cy - r * 0.1, 0.9, col);
                self.ui.circle(cx + r * 0.22, cy - r * 0.1, 0.9, col);
            }
            _ => {
                for s in [-1.0f32, 1.0] {
                    for i in 0..9 {
                        let u = i as f32 / 8.0;
                        let a = 0.3 + 1.1 * u;
                        self.ui.circle(cx + s * (r * 0.2 + a.cos() * r * 0.8), cy - a.sin() * r * 0.75 * u + r * 0.2, 0.55, col);
                    }
                }
                self.ui.circle(cx, cy - r * 0.35, 1.6, col);
            }
        }
    }
}

/// The corners of a die's solid (unit size).
fn solid(sides: u32) -> Vec<[f32; 3]> {
    let k = 0.62;
    match sides {
        4 => vec![[1.0, 1.0, 1.0], [1.0, -1.0, -1.0], [-1.0, 1.0, -1.0], [-1.0, -1.0, 1.0]].into_iter().map(|v: [f32; 3]| [v[0] * k, v[1] * k, v[2] * k]).collect(),
        6 => {
            let mut v = Vec::new();
            for x in [-1.0f32, 1.0] {
                for y in [-1.0f32, 1.0] {
                    for z in [-1.0f32, 1.0] {
                        v.push([x * k, y * k, z * k]);
                    }
                }
            }
            v
        }
        8 => vec![[1.0, 0.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, -1.0, 0.0], [0.0, 0.0, 1.0], [0.0, 0.0, -1.0]],
        _ => {
            let p = (1.0 + 5f32.sqrt()) * 0.5;
            let n = 1.0 / (1.0 + p * p).sqrt();
            let mut v = Vec::new();
            for a in [-1.0f32, 1.0] {
                for b in [-1.0f32, 1.0] {
                    v.push([0.0, a * n, b * p * n]);
                    v.push([a * n, b * p * n, 0.0]);
                    v.push([b * p * n, 0.0, a * n]);
                }
            }
            v
        }
    }
}

/// A solid's edges: the pairs of corners closest together.
fn solid_edges(v: &[[f32; 3]]) -> Vec<(usize, usize)> {
    let d2 = |a: &[f32; 3], b: &[f32; 3]| (a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2);
    let mut min = f32::MAX;
    for i in 0..v.len() {
        for j in i + 1..v.len() {
            min = min.min(d2(&v[i], &v[j]));
        }
    }
    let mut out = Vec::new();
    for i in 0..v.len() {
        for j in i + 1..v.len() {
            if d2(&v[i], &v[j]) <= min * 1.01 {
                out.push((i, j));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rolls_read_and_wild_ones_are_refused() {
        assert_eq!(parse_roll(""), Some((1, 20, 0)));
        assert_eq!(parse_roll("2d6+1"), Some((2, 6, 1)));
        assert_eq!(parse_roll("d100"), Some((1, 100, 0)));
        assert_eq!(parse_roll("3D8 - 2"), Some((3, 8, -2)));
        assert_eq!(parse_roll("0d6"), None);
        assert_eq!(parse_roll("999d6"), None);
        assert_eq!(parse_roll("1d1"), None);
        assert_eq!(parse_roll("hello"), None);
        assert_eq!(parse_roll("1d6+99999"), None);
    }

    #[test]
    fn every_die_is_a_closed_solid() {
        for (sides, edges) in [(4, 6), (6, 12), (8, 12), (20, 30)] {
            assert_eq!(solid_edges(&solid(sides)).len(), edges, "d{sides}");
        }
    }
}
