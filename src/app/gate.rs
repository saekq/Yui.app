//! The thorny gate: how old you are, asked once, when a new garden is sown.
//!
//! After the name and password, the seed asks where you live and when you were born.
//! Under 13 the seed does not grow: a dark thorny vine winds round it and stays (Yui
//! is for 13 and over). Under the age a country sets for agreeing to an
//! online service on your own (16 in Hungary, 13 to 16 across Europe), the vine winds
//! round it too, until a parent says yes: here, by typing their own year of birth.
//! Then the thorns shatter into dust and the garden grows as usual.
//!
//! What is kept, on the account: the birthday, the country and when a parent agreed.
//! A parent typing a year is only as good as their word; a real check (an email to the
//! parent, a card) needs a server, which Yui does not have yet.

use super::App;
use crate::anim;
use crate::ui;

/// Countries and the age (in years) from which someone can agree to an online service
/// on their own (GDPR article 8 as each country set it; the UK 13; elsewhere 13).
pub const COUNTRIES: &[(&str, &str, u32)] = &[
    ("AT", "austria", 14),
    ("BE", "belgium", 13),
    ("BG", "bulgaria", 14),
    ("HR", "croatia", 16),
    ("CY", "cyprus", 14),
    ("CZ", "czechia", 15),
    ("DK", "denmark", 13),
    ("EE", "estonia", 13),
    ("FI", "finland", 13),
    ("FR", "france", 15),
    ("DE", "germany", 16),
    ("GR", "greece", 15),
    ("HU", "hungary", 16),
    ("IE", "ireland", 16),
    ("IT", "italy", 14),
    ("LV", "latvia", 13),
    ("LT", "lithuania", 14),
    ("LU", "luxembourg", 16),
    ("MT", "malta", 13),
    ("NL", "netherlands", 16),
    ("PL", "poland", 16),
    ("PT", "portugal", 13),
    ("RO", "romania", 16),
    ("SK", "slovakia", 16),
    ("SI", "slovenia", 16),
    ("ES", "spain", 14),
    ("SE", "sweden", 13),
    ("GB", "the united kingdom", 13),
    ("US", "the united states", 13),
    ("", "somewhere else", 13),
];

/// Nobody younger than this, anywhere.
pub const MIN_AGE: u32 = 13;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// Old enough: the garden grows.
    Grow,
    /// Under the country's age: a parent says yes first.
    Parent,
    /// Under 13: the seed stays shut.
    TooYoung,
}

/// The index of a country by its two letter code (the last entry, "somewhere else",
/// when it isn't listed).
pub fn country_index(code: &str) -> usize {
    let code = code.trim().to_ascii_uppercase();
    COUNTRIES.iter().position(|c| !c.0.is_empty() && c.0 == code).unwrap_or(COUNTRIES.len() - 1)
}

/// Today as (year, month, day), from the clock (UTC is near enough for birthdays).
pub fn today() -> (i32, u32, u32) {
    civil(crate::model::now().div_euclid(86400))
}

/// Days since 1970-01-01 to a calendar date (Howard Hinnant's algorithm).
fn civil(z: i64) -> (i32, u32, u32) {
    let z = z + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    ((if m <= 2 { y + 1 } else { y }) as i32, m, d)
}

fn days_in(y: i32, m: u32) -> u32 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        _ if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 => 29,
        _ => 28,
    }
}

/// A birthday as typed: three numbers in any common order. The four digit one is the
/// year; year first reads year month day (as in Hungary and ISO), year last reads day
/// month year (month day year in the United States).
pub fn parse_birthday(s: &str, us: bool) -> Option<(i32, u32, u32)> {
    let nums: Vec<&str> = s.split(|c: char| !c.is_ascii_digit()).filter(|p| !p.is_empty()).collect();
    if nums.len() != 3 {
        return None;
    }
    let v: Vec<u32> = nums.iter().map(|p| p.parse().ok()).collect::<Option<Vec<u32>>>()?;
    let (y, m, d) = if nums[0].len() == 4 {
        (v[0] as i32, v[1], v[2])
    } else if nums[2].len() == 4 {
        if us {
            (v[2] as i32, v[0], v[1])
        } else {
            (v[2] as i32, v[1], v[0])
        }
    } else {
        return None;
    };
    let (ty, _, _) = today();
    if y < ty - 120 || y > ty || !(1..=12).contains(&m) || d == 0 || d > days_in(y, m) {
        return None;
    }
    Some((y, m, d))
}

/// Whole years from a birthday to today.
pub fn age_of((y, m, d): (i32, u32, u32)) -> u32 {
    let (ty, tm, td) = today();
    let mut a = ty - y;
    if (tm, td) < (m, d) {
        a -= 1;
    }
    a.max(0) as u32
}

pub fn verdict(age: u32, country: usize) -> Verdict {
    let own = COUNTRIES.get(country).map_or(MIN_AGE, |c| c.2);
    if age < MIN_AGE {
        Verdict::TooYoung
    } else if age < own {
        Verdict::Parent
    } else {
        Verdict::Grow
    }
}

pub fn month_name(m: u32) -> &'static str {
    ["january", "february", "march", "april", "may", "june", "july", "august", "september", "october", "november", "december"].get(m.saturating_sub(1) as usize).copied().unwrap_or("")
}

impl App {
    /// The thorny vine round the seed: it winds in over `grow` (0..1) and, when the gate
    /// opens, shatters (`shatter` seconds since).
    pub(super) fn draw_thorns(&mut self, cx: f32, cy: f32, grow: f32, shatter: Option<f32>) {
        let pal = self.ui.pal;
        let t = self.time;
        let still = self.motion() <= 0.0 || self.store.settings.reduced_motion;
        if let Some(s) = shatter {
            if s > 0.0 && s < 0.05 && !still {
                // the moment it breaks: every dot of the vine flies off as dust
                let mut rng = anim::Rng::new((t * 1000.0) as u64 ^ 0x7a0);
                for p in thorn_points(cx, cy, 1.0, t) {
                    let (dx, dy) = (p.0 - cx, p.1 - cy);
                    let d = dx.hypot(dy).max(1.0);
                    self.fx.push(super::Fx {
                        x: p.0,
                        y: p.1,
                        vx: dx / d * rng.range(40.0, 160.0),
                        vy: dy / d * rng.range(40.0, 140.0) - 30.0,
                        life: 0.0,
                        max: rng.range(0.6, 1.2),
                        size: 0.7,
                        bright: 0.5,
                        kind: super::FxKind::Burst,
                    });
                }
            }
            return;
        }
        let dark = ui::mix(pal.bg, pal.soft, 0.55);
        for (x, y, thorn) in thorn_points(cx, cy, grow, if still { 0.0 } else { t }) {
            self.ui.circle(x, y, if thorn { 0.55 } else { 0.85 }, ui::with_alpha(dark, if thorn { 0.8 } else { 0.95 }));
        }
        if grow < 1.0 && !still {
            self.ui.wants_frame = true;
        }
    }
}

/// The vine: two strands spiralling round the seed, tightening a little as they
/// breathe, with short thorns standing off them (x, y, is a thorn).
fn thorn_points(cx: f32, cy: f32, grow: f32, t: f32) -> Vec<(f32, f32, bool)> {
    let mut out = Vec::new();
    let breathe = 1.0 + 0.03 * (t * 1.3).sin();
    for strand in 0..2 {
        let off = strand as f32 * std::f32::consts::PI;
        let n = (220.0 * grow) as usize;
        for i in 0..n {
            let u = i as f32 / 220.0;
            let a = off + u * std::f32::consts::TAU * 2.2;
            let r = (21.0 + 5.0 * (a * 3.0 + off).sin()) * breathe;
            let (x, y) = (cx + a.cos() * r, cy + a.sin() * r * 0.82 + (u - 0.5) * 10.0);
            out.push((x, y, false));
            if i % 14 == 7 {
                // a thorn, pointing out and a little along the vine
                let (nx, ny) = (a.cos(), a.sin() * 0.82);
                for k in 1..4 {
                    let f = k as f32 * 1.6;
                    out.push((x + nx * f - ny * f * 0.4, y + ny * f + nx * f * 0.4, true));
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn birthdays_read_in_every_common_order() {
        assert_eq!(parse_birthday("2009-04-17", false), Some((2009, 4, 17)));
        assert_eq!(parse_birthday("2009. 04. 17.", false), Some((2009, 4, 17)));
        assert_eq!(parse_birthday("17.04.2009", false), Some((2009, 4, 17)));
        assert_eq!(parse_birthday("4/17/2009", true), Some((2009, 4, 17)));
        assert_eq!(parse_birthday("31 02 2009", false), None);
        assert_eq!(parse_birthday("2009 13 01", false), None);
        assert_eq!(parse_birthday("tomorrow", false), None);
    }

    #[test]
    fn the_gate_follows_the_country() {
        let hu = country_index("hu");
        let dk = country_index("DK");
        assert_eq!(verdict(12, dk), Verdict::TooYoung);
        assert_eq!(verdict(13, dk), Verdict::Grow);
        assert_eq!(verdict(13, hu), Verdict::Parent);
        assert_eq!(verdict(15, hu), Verdict::Parent);
        assert_eq!(verdict(16, hu), Verdict::Grow);
        assert_eq!(verdict(12, country_index("xx")), Verdict::TooYoung);
        assert_eq!(COUNTRIES[country_index("zz")].1, "somewhere else");
    }

    #[test]
    fn days_become_dates() {
        assert_eq!(civil(0), (1970, 1, 1));
        assert_eq!(civil(19723), (2024, 1, 1));
        assert_eq!(civil(20089), (2025, 1, 1));
    }
}
