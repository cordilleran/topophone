//! Station-winter shaping (spike S2): per voice and winter, the April 1 SWE (nearest survey within
//! a window), the winter's peak and the number of observed days.
//!
//! A winter is named by its spring year Y and runs from Oct 1 of Y-1 to Jul 31 of Y. A voice is
//! one place: usually one station, or a relocated station spliced from several ids (Trapping
//! Creek Upper, 2E04 then 2E04A). Gaps stay gaps: a winter with no survey near April 1 has no
//! April 1 value, and the score plays it as a rest.

use sg_core::cftime::{Calendar, CivilDate, civil, days_between, days_in_month};

/// The last day of a winter: Jul 31, or Jul 30 in a 360-day calendar.
fn winter_end(cal: Calendar, y: i32) -> Result<CivilDate, sg_core::cftime::CfError> {
    civil(cal, y, 7, days_in_month(cal, y as i64, 7))
}
use serde::Serialize;

/// One voice's daily series on the dataset's time axis (NaN where nothing was measured).
#[derive(Debug, Clone)]
pub struct Series<'a> {
    pub dates: &'a [CivilDate],
    pub values: Vec<f32>,
    /// Which source station supplied each value (index into the voice's station list).
    pub source: Vec<u8>,
}

/// Splices several stations into one series. Where more than one has a value on a day, the
/// later-listed station wins (a relocation's new site), and the overlap is counted.
pub fn splice<'a>(dates: &'a [CivilDate], stations: &[&[f32]]) -> (Series<'a>, usize) {
    let n = dates.len();
    let mut values = vec![f32::NAN; n];
    let mut source = vec![u8::MAX; n];
    let mut overlap = 0;
    for (k, s) in stations.iter().enumerate() {
        for i in 0..n.min(s.len()) {
            if s[i].is_finite() {
                if values[i].is_finite() {
                    overlap += 1;
                }
                values[i] = s[i];
                source[i] = k as u8;
            }
        }
    }
    (
        Series {
            dates,
            values,
            source,
        },
        overlap,
    )
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Winter {
    /// Spring year.
    pub year: i32,
    /// SWE (mm) of the observation nearest April 1 within the window; None if none.
    pub apr1_swe: Option<f32>,
    /// Signed days from April 1 to that observation (negative: before).
    pub apr1_offset_days: Option<i16>,
    /// Which spliced station supplied the April 1 value.
    pub apr1_source: Option<u8>,
    /// Largest SWE in the winter window.
    pub peak_swe: Option<f32>,
    pub peak_date: Option<CivilDate>,
    /// Days with an observation in the winter window (surveys, or pillow days).
    pub obs_days: u16,
    /// The plan's other survey days, in its order: nearest observation within the
    /// window, as for April 1. Not written in the spike's outputs.
    #[serde(skip)]
    pub days: Vec<Option<f32>>,
}

/// Shapes every winter from `first` to `last` (spring years, inclusive).
pub fn winters(
    cal: Calendar,
    s: &Series<'_>,
    first: i32,
    last: i32,
    window_days: i64,
    days: &[(u8, u8)],
) -> Vec<Winter> {
    // Day numbers relative to the first date, for a binary search of each window.
    let base = match s.dates.first() {
        Some(d) => *d,
        None => return Vec::new(),
    };
    let rel: Vec<i64> = s
        .dates
        .iter()
        .map(|d| days_between(cal, *d, base))
        .collect();
    let find = |d: CivilDate| -> i64 { days_between(cal, d, base) };
    let range = |a: i64, b: i64| -> std::ops::Range<usize> {
        let lo = rel.partition_point(|&x| x < a);
        let hi = rel.partition_point(|&x| x <= b);
        lo..hi
    };
    (first..=last)
        .map(|y| {
            let mut w = Winter {
                year: y,
                apr1_swe: None,
                apr1_offset_days: None,
                apr1_source: None,
                peak_swe: None,
                peak_date: None,
                obs_days: 0,
                days: vec![None; days.len()],
            };
            let (Ok(start), Ok(end), Ok(apr1)) = (
                civil(cal, y - 1, 10, 1),
                winter_end(cal, y),
                civil(cal, y, 4, 1),
            ) else {
                return w;
            };
            // Nearest wins; on a tie the earlier observation wins (|-k| before |+k|).
            let nearest = |a: i64| -> Option<(i64, usize)> {
                let mut best: Option<(i64, usize)> = None;
                for i in range(a - window_days, a + window_days) {
                    if s.values[i].is_finite() {
                        let off = rel[i] - a;
                        if best.is_none_or(|(bo, _)| off.abs() < bo.abs()) {
                            best = Some((off, i));
                        }
                    }
                }
                best
            };
            let best = nearest(find(apr1));
            // A survey day after July 31 belongs to the winter before (Oct to Dec: year - 1).
            for (k, (m, d)) in days.iter().enumerate() {
                let yy = if *m >= 10 { y - 1 } else { y };
                if let Ok(day) = civil(cal, yy, *m, *d) {
                    w.days[k] = nearest(find(day)).map(|(_, i)| s.values[i]);
                }
            }
            if let Some((off, i)) = best {
                w.apr1_swe = Some(s.values[i]);
                w.apr1_offset_days = Some(off as i16);
                w.apr1_source = (s.source[i] != u8::MAX).then_some(s.source[i]);
            }
            for i in range(find(start), find(end)) {
                let v = s.values[i];
                if v.is_finite() {
                    w.obs_days += 1;
                    if w.peak_swe.is_none_or(|p| v > p) {
                        w.peak_swe = Some(v);
                        w.peak_date = Some(s.dates[i]);
                    }
                }
            }
            w
        })
        .collect()
}

/// The daily curve of one winter (Oct 1 to Jul 31), NaN where unobserved: the pillow texture.
pub fn winter_curve(cal: Calendar, s: &Series<'_>, year: i32) -> Vec<f32> {
    let (Ok(start), Ok(end)) = (civil(cal, year - 1, 10, 1), winter_end(cal, year)) else {
        return Vec::new();
    };
    let Some(&base) = s.dates.first() else {
        return Vec::new();
    };
    // Look each calendar day up by date, so a gapped or sub-daily axis cannot shift the curve.
    let rel: Vec<i64> = s
        .dates
        .iter()
        .map(|d| days_between(cal, *d, base))
        .collect();
    let a = days_between(cal, start, base);
    let b = days_between(cal, end, base);
    (a..=b)
        .map(|k| {
            let i = rel.partition_point(|&x| x < k);
            match (rel.get(i), s.values.get(i)) {
                (Some(&r), Some(&v)) if r == k => v,
                _ => f32::NAN,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use sg_core::cftime::TimeAxis;

    fn axis(n: usize) -> Vec<CivilDate> {
        let t = TimeAxis::parse("days since 2000-01-01", "proleptic_gregorian").unwrap();
        (0..n).map(|i| t.decode(i as f64).unwrap()).collect()
    }

    #[test]
    fn nearest_april_first_and_ties() {
        let d = axis(1200);
        let cal = Calendar::ProlepticGregorian;
        let mut v = vec![f32::NAN; d.len()];
        let i = |y, m, dd| {
            d.iter()
                .position(|x| *x == civil(cal, y, m, dd).unwrap())
                .unwrap()
        };
        v[i(2001, 3, 27)] = 300.0; // 5 days before
        v[i(2001, 4, 6)] = 310.0; // 5 days after: the tie goes to the earlier one
        v[i(2001, 2, 1)] = 450.0; // the peak, outside the April window
        v[i(2002, 4, 20)] = 99.0; // 19 days after: outside a 15-day window
        let (s, _) = splice(&d, &[&v]);
        let w = winters(cal, &s, 2001, 2002, 15, &[(3, 1), (2, 1)]);
        assert_eq!(w[0].apr1_swe, Some(300.0));
        assert_eq!(w[0].apr1_offset_days, Some(-5));
        assert_eq!(w[0].peak_swe, Some(450.0));
        assert_eq!(w[0].obs_days, 3);
        // Other survey days use the same rule: March 1 is 26 days from the nearest survey, so
        // it rests; February 1 finds the survey on the day.
        assert_eq!(w[0].days, vec![None, Some(450.0)]);
        assert_eq!(w[1].apr1_swe, None); // a rest
        assert_eq!(w[1].obs_days, 1);
    }

    #[test]
    fn splice_prefers_later_station() {
        let d = axis(5);
        let a = [1.0, 2.0, f32::NAN, f32::NAN, f32::NAN];
        let b = [f32::NAN, 20.0, 30.0, f32::NAN, 50.0];
        let (s, overlap) = splice(&d, &[&a, &b]);
        assert_eq!(overlap, 1);
        assert_eq!(s.values[1], 20.0);
        assert_eq!(s.source, vec![0, 1, 1, u8::MAX, 1]);
        assert!(s.values[3].is_nan());
    }

    #[test]
    fn curve_length() {
        let d = axis(1200);
        let (s, _) = splice(&d, &[&vec![1.0; 1200]]);
        // Oct 1 2000 to Jul 31 2001: 304 days.
        assert_eq!(
            winter_curve(Calendar::ProlepticGregorian, &s, 2001).len(),
            304
        );
    }
}
