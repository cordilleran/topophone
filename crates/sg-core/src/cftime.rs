//! CF time decoding (spike Q2): the piece terrio leaves to the caller ("CF masking, unpacking and
//! date decoding are left to the caller", terrio docs/multidim.md).
//!
//! Handles `<unit> since <date>[ <time>][ <zone>]` with units of days, hours, minutes and seconds
//! (and their CF aliases), and the CF calendars: standard/gregorian (Julian before 1582-10-15),
//! proleptic_gregorian, julian, noleap/365_day, all_leap/366_day and 360_day.
//! Months and years as units are refused: CF calls them ambiguous.

use serde::Serialize;
use std::fmt;

/// A decoded civil date and time of day, in the dataset's calendar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct CivilDate {
    pub year: i32,
    pub month: u8,
    pub day: u8,
    /// Seconds after midnight.
    pub seconds: u32,
}

impl fmt::Display for CivilDate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04}-{:02}-{:02}", self.year, self.month, self.day)?;
        if self.seconds != 0 {
            let s = self.seconds;
            write!(f, "T{:02}:{:02}:{:02}", s / 3600, (s / 60) % 60, s % 60)?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Calendar {
    Standard,
    ProlepticGregorian,
    Julian,
    NoLeap,
    AllLeap,
    Day360,
}

impl Calendar {
    pub fn parse(s: &str) -> Result<Self, CfError> {
        Ok(match s.trim().to_ascii_lowercase().as_str() {
            "" | "standard" | "gregorian" => Calendar::Standard,
            "proleptic_gregorian" => Calendar::ProlepticGregorian,
            "julian" => Calendar::Julian,
            "noleap" | "365_day" => Calendar::NoLeap,
            "all_leap" | "366_day" => Calendar::AllLeap,
            "360_day" => Calendar::Day360,
            other => return Err(CfError(format!("unknown calendar '{other}'"))),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CfError(pub String);
impl fmt::Display for CfError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for CfError {}

/// A parsed `units` attribute and calendar, ready to decode offsets.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct TimeAxis {
    /// Seconds per unit.
    pub unit_seconds: f64,
    pub calendar: Calendar,
    /// The reference date as a day number in the calendar, plus seconds into that day.
    epoch_day: i64,
    epoch_seconds: f64,
}

impl TimeAxis {
    /// Parses CF `units` (e.g. `days since 1928-01-01 00:00:00`) and `calendar` attributes.
    pub fn parse(units: &str, calendar: &str) -> Result<Self, CfError> {
        let calendar = Calendar::parse(calendar)?;
        let lower = units.trim().to_ascii_lowercase();
        let (unit, rest) = lower
            .split_once(" since ")
            .ok_or_else(|| CfError(format!("units '{units}' has no 'since'")))?;
        let unit_seconds = match unit.trim() {
            "days" | "day" | "d" => 86_400.0,
            "hours" | "hour" | "hr" | "h" => 3600.0,
            "minutes" | "minute" | "min" => 60.0,
            "seconds" | "second" | "sec" | "s" => 1.0,
            "months" | "month" | "years" | "year" => {
                return Err(CfError(format!(
                    "'{unit}' is not a fixed length in CF; refusing to guess"
                )));
            }
            other => return Err(CfError(format!("unknown time unit '{other}'"))),
        };
        let mut parts = rest.split_whitespace();
        let date = parts
            .next()
            .ok_or_else(|| CfError("missing reference date".into()))?;
        // ISO "T" separator, or a separate time token.
        let (date, mut time) = match date.split_once('t') {
            Some((d, t)) => (d, Some(t.to_string())),
            None => (date, None),
        };
        let mut zone_tok: Option<String> = None;
        if time.is_none() {
            match parts.next() {
                // "days since 2000-01-01 UTC": the second token is a zone, not a time.
                Some(t) if t.starts_with("utc") || t == "z" => zone_tok = Some(t.to_string()),
                other => time = other.map(str::to_string),
            }
        }
        if zone_tok.is_none() {
            zone_tok = parts.next().map(str::to_string);
        }
        if let Some(extra) = parts.next() {
            return Err(CfError(format!(
                "unexpected '{extra}' after the reference date"
            )));
        }
        if let Some(zone) = zone_tok.as_deref() {
            let z = zone.trim_start_matches("utc").trim_start_matches('+');
            if !(z.is_empty() || z == "0" || z == "00:00" || z == "0:00" || z == "z") {
                return Err(CfError(format!("time zone '{zone}' not supported")));
            }
        }
        let ymd: Vec<&str> = date.split('-').collect();
        // A leading '-' would mean a negative year; CF data for this spike never has one.
        if ymd.len() != 3 {
            return Err(CfError(format!("reference date '{date}' is not Y-M-D")));
        }
        let p = |s: &str| {
            s.parse::<i64>()
                .map_err(|_| CfError(format!("bad number '{s}' in '{date}'")))
        };
        let (y, m, d) = (p(ymd[0])?, p(ymd[1])?, p(ymd[2])?);
        if !(1..=12).contains(&m)
            || d < 1
            || d > days_in_month(calendar, y, m as u8) as i64
            || in_gregorian_gap(calendar, y, m as u8, d as u8)
        {
            return Err(CfError(format!(
                "reference date '{date}' does not exist in the {calendar:?} calendar"
            )));
        }
        let mut secs = 0.0;
        if let Some(t) = time {
            let t = t.trim_end_matches('z');
            let hms: Vec<&str> = t.split(':').collect();
            let f = |s: &str| {
                s.parse::<f64>()
                    .map_err(|_| CfError(format!("bad time '{t}'")))
            };
            if hms.len() > 3 {
                return Err(CfError(format!("bad time '{t}'")));
            }
            let h = f(hms[0])?;
            let mi = hms.get(1).map(|s| f(s)).transpose()?.unwrap_or(0.0);
            let se = hms.get(2).map(|s| f(s)).transpose()?.unwrap_or(0.0);
            if !((0.0..24.0).contains(&h) && (0.0..60.0).contains(&mi) && (0.0..61.0).contains(&se))
            {
                return Err(CfError(format!("time '{t}' out of range")));
            }
            secs = h * 3600.0 + mi * 60.0 + se;
        }
        Ok(TimeAxis {
            unit_seconds,
            calendar,
            epoch_day: day_number(calendar, y, m as u8, d as u8),
            epoch_seconds: secs,
        })
    }

    /// Decodes one offset. NaN and infinite offsets give None (CF fill handling is the caller's).
    pub fn decode(&self, offset: f64) -> Option<CivilDate> {
        if !offset.is_finite() {
            return None;
        }
        let total = self.epoch_seconds + offset * self.unit_seconds;
        let whole_days = (total / 86_400.0).floor();
        // Beyond about 2.7 million years either way the result is not a date anyone means.
        if !total.is_finite() || whole_days.abs() > 1.0e9 {
            return None;
        }
        let mut secs = (total - whole_days * 86_400.0).round();
        let mut day = self.epoch_day + whole_days as i64;
        if secs >= 86_400.0 {
            secs -= 86_400.0;
            day += 1;
        }
        let (year, month, d) = civil_from_day(self.calendar, day);
        Some(CivilDate {
            year,
            month,
            day: d,
            seconds: secs as u32,
        })
    }
}

fn is_leap(cal: Calendar, y: i64) -> bool {
    match cal {
        Calendar::ProlepticGregorian => greg_leap(y),
        Calendar::Julian => y.rem_euclid(4) == 0,
        Calendar::Standard => {
            if y < 1582 {
                y.rem_euclid(4) == 0
            } else {
                greg_leap(y)
            }
        }
        Calendar::NoLeap | Calendar::Day360 => false,
        Calendar::AllLeap => true,
    }
}
fn greg_leap(y: i64) -> bool {
    y.rem_euclid(4) == 0 && (y.rem_euclid(100) != 0 || y.rem_euclid(400) == 0)
}

pub fn days_in_month(cal: Calendar, y: i64, m: u8) -> u8 {
    if cal == Calendar::Day360 {
        return 30;
    }
    if cal == Calendar::Standard && y == 1582 && m == 10 {
        return 31; // the 10 skipped days are handled in day_number; 1582-10-05..14 don't exist
    }
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        _ => 28 + is_leap(cal, y) as u8,
    }
}

/// Proleptic Gregorian day number with day 0 = 1970-01-01 (Hinnant's days_from_civil).
fn greg_days(y: i64, m: i64, d: i64) -> i64 {
    let yy = if m <= 2 { y - 1 } else { y };
    let era = yy.div_euclid(400);
    let yoe = yy - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}
fn greg_civil(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + (m <= 2) as i64, m, d)
}
/// Julian-calendar day number on the same day-0 scale as greg_days (so both name the same instant).
fn julian_days(y: i64, m: i64, d: i64) -> i64 {
    let yy = if m <= 2 { y - 1 } else { y };
    let era = yy.div_euclid(4);
    let yoe = yy - era * 4;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    // 1970-01-01 Gregorian is 1969-12-19 Julian; the constant aligns the two scales.
    era * 1461 + yoe * 365 + doy - 719_470
}
fn julian_civil(z: i64) -> (i64, i64, i64) {
    let z = z + 719_470;
    let era = z.div_euclid(1461);
    let doe = z - era * 1461;
    let yoe = (doe - doe / 1460) / 365;
    let doy = doe - 365 * yoe;
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 4 + (m <= 2) as i64, m, d)
}
const GREGORIAN_START: i64 = -141_427; // 1582-10-15 (Gregorian) as greg_days

fn day_number(cal: Calendar, y: i64, m: u8, d: u8) -> i64 {
    let (m, d) = (m as i64, d as i64);
    match cal {
        Calendar::ProlepticGregorian => greg_days(y, m, d),
        Calendar::Julian => julian_days(y, m, d),
        Calendar::Standard => {
            let g = greg_days(y, m, d);
            if g >= GREGORIAN_START {
                g
            } else {
                julian_days(y, m, d)
            }
        }
        Calendar::NoLeap | Calendar::AllLeap => {
            let len: i64 = if cal == Calendar::NoLeap { 365 } else { 366 };
            let before: i64 = (1..m)
                .map(|mm| days_in_month(cal, y, mm as u8) as i64)
                .sum();
            y * len + before + d - 1
        }
        Calendar::Day360 => y * 360 + (m - 1) * 30 + d - 1,
    }
}

fn civil_from_day(cal: Calendar, z: i64) -> (i32, u8, u8) {
    let (y, m, d) = match cal {
        Calendar::ProlepticGregorian => greg_civil(z),
        Calendar::Julian => julian_civil(z),
        Calendar::Standard => {
            if z >= GREGORIAN_START {
                greg_civil(z)
            } else {
                julian_civil(z)
            }
        }
        Calendar::NoLeap | Calendar::AllLeap => {
            let len: i64 = if cal == Calendar::NoLeap { 365 } else { 366 };
            let y = z.div_euclid(len);
            let mut doy = z.rem_euclid(len);
            let mut m = 1u8;
            loop {
                let dim = days_in_month(cal, y, m) as i64;
                if doy < dim {
                    break;
                }
                doy -= dim;
                m += 1;
            }
            (y, m as i64, doy + 1)
        }
        Calendar::Day360 => (
            z.div_euclid(360),
            z.rem_euclid(360) / 30 + 1,
            z.rem_euclid(30) + 1,
        ),
    };
    (y as i32, m as u8, d as u8)
}

/// Day of year (1-based) of a civil date in its calendar.
pub fn day_of_year(cal: Calendar, c: CivilDate) -> u16 {
    (day_number(cal, c.year as i64, c.month, c.day) - day_number(cal, c.year as i64, 1, 1) + 1)
        as u16
}

/// Signed days from `b` to `a` within one calendar.
pub fn days_between(cal: Calendar, a: CivilDate, b: CivilDate) -> i64 {
    day_number(cal, a.year as i64, a.month, a.day) - day_number(cal, b.year as i64, b.month, b.day)
}

/// 1582-10-05 to 1582-10-14 do not exist in the standard (mixed Julian/Gregorian) calendar.
fn in_gregorian_gap(cal: Calendar, y: i64, m: u8, d: u8) -> bool {
    cal == Calendar::Standard && y == 1582 && m == 10 && (5..=14).contains(&d)
}

pub fn civil(cal: Calendar, y: i32, m: u8, d: u8) -> Result<CivilDate, CfError> {
    if !(1..=12).contains(&m)
        || d < 1
        || d > days_in_month(cal, y as i64, m)
        || in_gregorian_gap(cal, y as i64, m, d)
    {
        return Err(CfError(format!("{y}-{m}-{d} does not exist in {cal:?}")));
    }
    Ok(CivilDate {
        year: y,
        month: m,
        day: d,
        seconds: 0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn d(y: i32, m: u8, dd: u8) -> CivilDate {
        CivilDate {
            year: y,
            month: m,
            day: dd,
            seconds: 0,
        }
    }

    #[test]
    fn canswe_axis() {
        let t = TimeAxis::parse("days since 1928-01-01 00:00:00", "proleptic_gregorian").unwrap();
        assert_eq!(t.decode(0.0), Some(d(1928, 1, 1)));
        // CanSWE's last index, 35641, is 2025-07-31 (the dataset says it ends there).
        assert_eq!(t.decode(35_641.0), Some(d(2025, 7, 31)));
        assert_eq!(t.decode(59.0), Some(d(1928, 2, 29))); // 1928 is a leap year
        assert_eq!(t.decode(f64::NAN), None);
    }

    #[test]
    fn hours_and_fractions() {
        let t = TimeAxis::parse("hours since 2000-01-01T06:00:00Z", "standard").unwrap();
        assert_eq!(t.decode(18.0), Some(d(2000, 1, 2)));
        let x = t.decode(19.5).unwrap();
        assert_eq!((x.day, x.seconds), (2, 5400));
        assert_eq!(
            t.decode(-7.0),
            Some(CivilDate {
                year: 1999,
                month: 12,
                day: 31,
                seconds: 23 * 3600
            })
        );
    }

    #[test]
    fn calendars() {
        let nl = TimeAxis::parse("days since 2000-01-01", "noleap").unwrap();
        assert_eq!(nl.decode(59.0), Some(d(2000, 3, 1))); // no Feb 29 in noleap
        let al = TimeAxis::parse("days since 2001-01-01", "all_leap").unwrap();
        assert_eq!(al.decode(59.0), Some(d(2001, 2, 29)));
        let c360 = TimeAxis::parse("days since 2000-01-01", "360_day").unwrap();
        assert_eq!(c360.decode(59.0), Some(d(2000, 2, 30)));
        assert_eq!(c360.decode(360.0), Some(d(2001, 1, 1)));
        // The standard calendar jumps from Julian 1582-10-04 to Gregorian 1582-10-15.
        let st = TimeAxis::parse("days since 1582-10-04", "standard").unwrap();
        assert_eq!(st.decode(1.0), Some(d(1582, 10, 15)));
        let pg = TimeAxis::parse("days since 1582-10-04", "proleptic_gregorian").unwrap();
        assert_eq!(pg.decode(1.0), Some(d(1582, 10, 5)));
        let ju = TimeAxis::parse("days since 1900-02-28", "julian").unwrap();
        assert_eq!(ju.decode(1.0), Some(d(1900, 2, 29))); // 1900 is leap in Julian only
    }

    #[test]
    fn refusals() {
        assert!(TimeAxis::parse("months since 2000-01-01", "standard").is_err());
        assert!(TimeAxis::parse("days after 2000-01-01", "standard").is_err());
        assert!(TimeAxis::parse("days since 2001-02-29", "standard").is_err());
        assert!(TimeAxis::parse("days since 2000-01-01", "martian").is_err());
        assert!(TimeAxis::parse("days since 2000-01-01 00:00 +05:00", "standard").is_err());
    }

    #[test]
    fn julian_greg_scale_agree() {
        // 1970-01-01 Gregorian = 1969-12-19 Julian.
        assert_eq!(greg_days(1970, 1, 1), 0);
        assert_eq!(julian_days(1969, 12, 19), 0);
        assert_eq!(greg_days(1582, 10, 15), GREGORIAN_START);
        assert_eq!(julian_days(1582, 10, 4), GREGORIAN_START - 1);
        for z in [-200_000, -141_428, 0, 20_000] {
            let (y, m, dd) = julian_civil(z);
            assert_eq!(julian_days(y, m, dd), z);
            let (y, m, dd) = greg_civil(z);
            assert_eq!(greg_days(y, m, dd), z);
        }
    }

    #[test]
    fn doy() {
        assert_eq!(day_of_year(Calendar::ProlepticGregorian, d(2024, 4, 1)), 92);
        assert_eq!(day_of_year(Calendar::ProlepticGregorian, d(2023, 4, 1)), 91);
        assert_eq!(
            days_between(Calendar::ProlepticGregorian, d(2024, 4, 1), d(2024, 3, 15)),
            17
        );
    }

    #[test]
    fn neon_review_edges() {
        // The ten skipped days of 1582 are refused, not aliased.
        assert!(TimeAxis::parse("days since 1582-10-05", "standard").is_err());
        assert!(civil(Calendar::Standard, 1582, 10, 10).is_err());
        assert!(civil(Calendar::ProlepticGregorian, 1582, 10, 10).is_ok());
        // A zone without a time, and junk after it.
        let t = TimeAxis::parse("days since 2000-01-01 UTC", "standard").unwrap();
        assert_eq!(t.decode(1.0).unwrap().day, 2);
        assert!(TimeAxis::parse("days since 2000-01-01 00:00 utc +05:00", "standard").is_err());
        assert!(TimeAxis::parse("days since 2000-01-01 25:00", "standard").is_err());
        assert!(TimeAxis::parse("days since 2000-01-01 nan", "standard").is_err());
        // Huge offsets give None, not a panic.
        assert!(t.decode(1e300).is_none());
        assert!(t.decode(-1e300).is_none());
    }
}
