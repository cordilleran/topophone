//! Statistics over a period's values, robust and rank-based beside the usual ones, so no
//! assumption about the data's shape is built in. Values are summed in the order given, so the result does not
//! depend on threads.

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Stat {
    Mean,
    Median,
    Sum,
    Lowest,
    Highest,
    Last,
    Count,
    /// A quantile by linear interpolation between order statistics (Hyndman and Fan type 7, as
    /// numpy's default), 1 to 99.
    Pct(u8),
    /// The mean after dropping this percent of values from each end, 1 to 49.
    Trim(u8),
    /// The median absolute deviation from the median, unscaled.
    Mad,
    /// The interquartile range (75th less 25th percentile, type 7).
    Iqr,
}

impl Stat {
    pub fn parse(s: &str) -> Result<Self, String> {
        let num = |p: &str, lo: u8, hi: u8| {
            p.parse::<u8>()
                .ok()
                .filter(|x| (lo..=hi).contains(x))
                .ok_or_else(|| format!("{s:?}: {lo} to {hi} after the letters"))
        };
        Ok(match s {
            "mean" => Stat::Mean,
            "median" => Stat::Median,
            "sum" => Stat::Sum,
            "lowest" => Stat::Lowest,
            "highest" => Stat::Highest,
            "last" => Stat::Last,
            "count" => Stat::Count,
            "mad" => Stat::Mad,
            "iqr" => Stat::Iqr,
            _ if s.starts_with("trim") => Stat::Trim(num(&s[4..], 1, 49)?),
            _ if s.starts_with('p') => Stat::Pct(num(&s[1..], 1, 99)?),
            _ => {
                return Err(format!(
                    "{s:?} is not a statistic: mean, median, sum, lowest, highest, last, count, p1 to p99, trim1 to trim49, mad or iqr"
                ));
            }
        })
    }

    /// The short name, used in a variable's name.
    pub fn name(self) -> String {
        match self {
            Stat::Mean => "mean".into(),
            Stat::Median => "median".into(),
            Stat::Sum => "sum".into(),
            Stat::Lowest => "lowest".into(),
            Stat::Highest => "highest".into(),
            Stat::Last => "last".into(),
            Stat::Count => "count".into(),
            Stat::Pct(p) => format!("p{p}"),
            Stat::Trim(p) => format!("trim{p}"),
            Stat::Mad => "mad".into(),
            Stat::Iqr => "iqr".into(),
        }
    }

    /// In words, for a made field's method.
    pub fn words(self) -> String {
        match self {
            Stat::Mean => "mean".into(),
            Stat::Median => "median".into(),
            Stat::Sum => "total".into(),
            Stat::Lowest => "lowest".into(),
            Stat::Highest => "highest".into(),
            Stat::Last => "last value".into(),
            Stat::Count => "count of values".into(),
            Stat::Pct(p) => format!("{p}th percentile"),
            Stat::Trim(p) => format!("mean with the top and bottom {p}% dropped"),
            Stat::Mad => "median absolute deviation".into(),
            Stat::Iqr => "interquartile range".into(),
        }
    }

    /// The agreed `statistic` attribute the studio reads, where one fits.
    pub fn agreed(self) -> Option<&'static str> {
        match self {
            Stat::Mean => Some("mean"),
            Stat::Median => Some("median"),
            Stat::Sum => Some("sum"),
            Stat::Lowest => Some("minimum"),
            Stat::Highest => Some("maximum"),
            Stat::Count => Some("count"),
            _ => None,
        }
    }

    /// Over finite values in their order; None for none.
    pub fn of(self, v: &[f64]) -> Option<f64> {
        if v.is_empty() {
            return if self == Stat::Count { Some(0.0) } else { None };
        }
        let sorted = || {
            let mut s = v.to_vec();
            s.sort_by(f64::total_cmp);
            s
        };
        Some(match self {
            Stat::Mean => v.iter().sum::<f64>() / v.len() as f64,
            Stat::Sum => v.iter().sum(),
            Stat::Lowest => v.iter().copied().fold(f64::INFINITY, f64::min),
            Stat::Highest => v.iter().copied().fold(f64::NEG_INFINITY, f64::max),
            Stat::Last => v[v.len() - 1],
            Stat::Count => v.len() as f64,
            Stat::Median => quantile(&sorted(), 0.5),
            Stat::Pct(p) => quantile(&sorted(), f64::from(p) / 100.0),
            Stat::Iqr => {
                let s = sorted();
                quantile(&s, 0.75) - quantile(&s, 0.25)
            }
            Stat::Trim(p) => {
                let s = sorted();
                let k = s.len() * usize::from(p) / 100;
                let kept = &s[k..s.len() - k];
                if kept.is_empty() {
                    quantile(&s, 0.5)
                } else {
                    kept.iter().sum::<f64>() / kept.len() as f64
                }
            }
            Stat::Mad => {
                let s = sorted();
                let m = quantile(&s, 0.5);
                let mut d: Vec<f64> = s.iter().map(|x| (x - m).abs()).collect();
                d.sort_by(f64::total_cmp);
                quantile(&d, 0.5)
            }
        })
    }
}

/// Type 7: h = (n - 1) q, between the floor and ceiling order statistics. `s` is sorted.
pub fn quantile(s: &[f64], q: f64) -> f64 {
    let h = (s.len() - 1) as f64 * q;
    let (lo, hi) = (h.floor() as usize, h.ceil() as usize);
    s[lo] + (h - lo as f64) * (s[hi] - s[lo])
}

/// Nine significant digits: a fitted or summed value written the same on any machine, whatever
/// its last bits.
pub fn round_sig(x: f64) -> f64 {
    if x == 0.0 || !x.is_finite() {
        return if x == 0.0 { 0.0 } else { x };
    }
    format!("{x:.8e}").parse().unwrap_or(x)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn robust_and_rank_statistics_match_numpy() {
        let v = [3.0, 1.0, 4.0, 1.0, 5.0, 9.0, 2.0, 6.0];
        let s = |x: &str| Stat::parse(x).unwrap().of(&v).unwrap();
        // numpy: median 3.5; percentile 10 (type 7) 1.0; 90 6.9; IQR 5.25 - 1.75 = 3.5.
        assert_eq!(s("median"), 3.5);
        assert_eq!(s("p10"), 1.0);
        assert!((s("p90") - 6.9).abs() < 1e-12);
        assert!((s("iqr") - 3.5).abs() < 1e-12);
        // trim25 drops 2 of 8 from each end: 2 3 4 5 -> 3.5.
        assert_eq!(s("trim25"), 3.5);
        // |v - 3.5| = .5 2.5 .5 2.5 1.5 5.5 1.5 2.5 -> median 2.0.
        assert_eq!(s("mad"), 2.0);
        assert_eq!(s("mean"), 31.0 / 8.0);
        assert_eq!(Stat::Count.of(&[]), Some(0.0));
        assert_eq!(Stat::Median.of(&[]), None);
        assert!(
            Stat::parse("p100").is_err()
                && Stat::parse("trim50").is_err()
                && Stat::parse("mode").is_err()
        );
        assert_eq!(round_sig(0.1 + 0.2), 0.3);
        assert_eq!(round_sig(-0.0), 0.0);
    }
}
