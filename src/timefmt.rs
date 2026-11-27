//! Local time formatting without external crates.

use std::sync::OnceLock;

static OFFSET: OnceLock<i64> = OnceLock::new();

/// Seconds east of UTC for the local zone (current rules).
pub fn local_offset() -> i64 {
    *OFFSET.get_or_init(query_offset)
}

#[cfg(windows)]
fn query_offset() -> i64 {
    #[repr(C)]
    struct SystemTime {
        w: [u16; 8],
    }
    #[repr(C)]
    struct Tzi {
        bias: i32,
        standard_name: [u16; 32],
        standard_date: SystemTime,
        standard_bias: i32,
        daylight_name: [u16; 32],
        daylight_date: SystemTime,
        daylight_bias: i32,
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GetTimeZoneInformation(tzi: *mut Tzi) -> u32;
    }
    unsafe {
        let mut t: Tzi = std::mem::zeroed();
        let r = GetTimeZoneInformation(&mut t);
        let bias = match r {
            1 => t.bias + t.standard_bias,
            2 => t.bias + t.daylight_bias,
            _ => t.bias,
        };
        -(bias as i64) * 60
    }
}

#[cfg(not(windows))]
fn query_offset() -> i64 {
    #[repr(C)]
    struct Tm {
        tm_sec: i32,
        tm_min: i32,
        tm_hour: i32,
        tm_mday: i32,
        tm_mon: i32,
        tm_year: i32,
        tm_wday: i32,
        tm_yday: i32,
        tm_isdst: i32,
        tm_gmtoff: std::ffi::c_long,
        tm_zone: *const std::ffi::c_char,
    }
    extern "C" {
        fn localtime_r(t: *const i64, out: *mut Tm) -> *mut Tm;
    }
    let now = crate::model::now();
    unsafe {
        let mut tm: Tm = std::mem::zeroed();
        if localtime_r(&now, &mut tm).is_null() {
            0
        } else {
            tm.tm_gmtoff as i64
        }
    }
}

/// (year, month 1-12, day, weekday 0=monday) from days since 1970-01-01.
fn civil(days: i64) -> (i64, u32, u32, u32) {
    let z = days + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let wd = ((days % 7 + 7 + 3) % 7) as u32; // 1970-01-01 was a thursday
    (if m <= 2 { y + 1 } else { y }, m, d, wd)
}

const MONTHS: [&str; 12] = ["january", "february", "march", "april", "may", "june", "july", "august", "september", "october", "november", "december"];
const DAYS: [&str; 7] = ["monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday"];

pub fn local_day(ts: i64) -> i64 {
    (ts + local_offset()).div_euclid(86400)
}

pub fn clock(ts: i64) -> String {
    let t = (ts + local_offset()).rem_euclid(86400);
    format!("{:02}:{:02}", t / 3600, (t / 60) % 60)
}

pub fn day_label(ts: i64) -> String {
    let today = local_day(crate::model::now());
    let d = local_day(ts);
    let (y, m, day, wd) = civil(d);
    let (ty, _, _, _) = civil(today);
    match today - d {
        0 => "today".into(),
        1 => "yesterday".into(),
        2..=6 => DAYS[wd as usize].into(),
        _ if y == ty => format!("{} {}", MONTHS[(m - 1) as usize], day),
        _ => format!("{} {}, {}", MONTHS[(m - 1) as usize], day, y),
    }
}

/// Timestamp for a message header: "20:41", "yesterday 18:02", "november 12".
pub fn stamp(ts: i64) -> String {
    let today = local_day(crate::model::now());
    let d = local_day(ts);
    match today - d {
        0 => clock(ts),
        1 => format!("yesterday {}", clock(ts)),
        _ => format!("{} {}", day_label(ts), clock(ts)),
    }
}

pub fn ago(ts: i64) -> String {
    let d = (crate::model::now() - ts).max(0);
    if d < 60 {
        "just now".into()
    } else if d < 3600 {
        format!("{} min ago", d / 60)
    } else if d < 86400 {
        format!("{} h ago", d / 3600)
    } else {
        format!("{} d ago", d / 86400)
    }
}
