//! Calendar periods as the engine counts them: days, weeks from Monday, months and years. A
//! period is named by its first day. Tested against the engine's own buckets (`tests.rs`).
use sg_core::cftime::CivilDate;

/// Days since 1970-01-01 in the proleptic Gregorian calendar.
pub fn day_number(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

pub fn day_of(c: &CivilDate) -> i64 {
    day_number(i64::from(c.year), i64::from(c.month), i64::from(c.day))
}

/// The civil date of a day number.
pub fn civil(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

pub fn ymd(z: i64) -> String {
    let (y, m, d) = civil(z);
    format!("{y:04}-{m:02}-{d:02}")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum By {
    Day,
    Week,
    Month,
    Year,
}

impl By {
    pub fn parse(s: &str) -> Result<Self, String> {
        Ok(match s {
            "day" => By::Day,
            "week" => By::Week,
            "month" => By::Month,
            "year" => By::Year,
            _ => return Err(format!("by is day, week, month or year, not {s:?}")),
        })
    }
    pub fn word(self) -> &'static str {
        match self {
            By::Day => "daily",
            By::Week => "weekly",
            By::Month => "monthly",
            By::Year => "yearly",
        }
    }
    /// The first day of the period that holds day `z`.
    pub fn start(self, z: i64) -> i64 {
        match self {
            By::Day => z,
            // 1970-01-01 was a Thursday: back to Monday.
            By::Week => z - (z + 3).rem_euclid(7),
            By::Month => {
                let (y, m, _) = civil(z);
                day_number(y, m, 1)
            }
            By::Year => {
                let (y, _, _) = civil(z);
                day_number(y, 1, 1)
            }
        }
    }
    /// The first day of the period after the one starting at `s`.
    pub fn next(self, s: i64) -> i64 {
        match self {
            By::Day => s + 1,
            By::Week => s + 7,
            By::Month => {
                let (y, m, _) = civil(s);
                if m == 12 {
                    day_number(y + 1, 1, 1)
                } else {
                    day_number(y, m + 1, 1)
                }
            }
            By::Year => {
                let (y, _, _) = civil(s);
                day_number(y + 1, 1, 1)
            }
        }
    }
}

/// A YYYY-MM-DD date to its day number.
pub fn parse_date(s: &str) -> Result<i64, String> {
    let b = s.as_bytes();
    let bad = || format!("{s:?} is not a date like 2026-10-16");
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return Err(bad());
    }
    let n = |r: std::ops::Range<usize>| s[r].parse::<i64>().map_err(|_| bad());
    let (y, m, d) = (n(0..4)?, n(5..7)?, n(8..10)?);
    let z = day_number(y, m, d);
    if civil(z) != (y, m, d) {
        return Err(bad());
    }
    Ok(z)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn periods_start_where_the_engine_starts_them() {
        assert_eq!(ymd(day_number(2026, 12, 2)), "2026-12-02");
        // 2026-12-02 is a Wednesday: its week starts Monday 2026-11-30.
        assert_eq!(ymd(By::Week.start(day_number(2026, 12, 2))), "2026-11-30");
        assert_eq!(ymd(By::Month.start(day_number(2024, 2, 29))), "2024-02-01");
        assert_eq!(ymd(By::Month.next(day_number(2024, 12, 1))), "2025-01-01");
        assert_eq!(ymd(By::Year.next(day_number(1969, 1, 1))), "1970-01-01");
        assert!(parse_date("2023-02-29").is_err());
        assert_eq!(parse_date("2024-02-29").map(ymd).unwrap(), "2024-02-29");
    }
}
