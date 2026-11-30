//! Descriptive trend statistics: median, Theil-Sen slope and the Mann-Kendall test.
//! Description only: the spike makes no attribution claim from 8 stations (spec, Known limits).

use serde::Serialize;

/// Median of the finite values; None when there are none.
pub fn median(values: &[f64]) -> Option<f64> {
    let mut v: Vec<f64> = values.iter().copied().filter(|x| x.is_finite()).collect();
    if v.is_empty() {
        return None;
    }
    v.sort_by(|a, b| a.total_cmp(b));
    let n = v.len();
    Some(if n % 2 == 1 {
        v[n / 2]
    } else {
        (v[n / 2 - 1] + v[n / 2]) / 2.0
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Trend {
    /// Points used.
    pub n: usize,
    /// Theil-Sen slope, units of y per unit of x.
    pub slope: f64,
    /// Theil-Sen intercept (median of y - slope * x).
    pub intercept: f64,
    /// Mann-Kendall S.
    pub s: i64,
    /// Normal-approximation Z with continuity correction and tie-corrected variance.
    pub z: f64,
    /// Two-sided p-value of Z.
    pub p: f64,
}

/// Theil-Sen and Mann-Kendall over (x, y) pairs; non-finite pairs are dropped. Needs 4 points.
pub fn trend(x: &[f64], y: &[f64]) -> Option<Trend> {
    let pts: Vec<(f64, f64)> = x
        .iter()
        .zip(y)
        .map(|(a, b)| (*a, *b))
        .filter(|(a, b)| a.is_finite() && b.is_finite())
        .collect();
    let n = pts.len();
    if n < 4 {
        return None;
    }
    // The tie correction covers ties in y only, so x (the years) must not repeat.
    let mut xs: Vec<f64> = pts.iter().map(|p| p.0).collect();
    xs.sort_by(f64::total_cmp);
    if xs.windows(2).any(|w| w[0] == w[1]) {
        return None;
    }
    let mut slopes = Vec::with_capacity(n * (n - 1) / 2);
    let mut s: i64 = 0;
    for i in 0..n {
        for j in i + 1..n {
            let (dx, dy) = (pts[j].0 - pts[i].0, pts[j].1 - pts[i].1);
            if dx != 0.0 {
                slopes.push(dy / dx);
            }
            // S compares in x order: sign of dy times sign of dx.
            s += (dy.partial_cmp(&0.0).map_or(0, |o| o as i64))
                * (dx.partial_cmp(&0.0).map_or(0, |o| o as i64));
        }
    }
    let slope = median(&slopes)?;
    let intercept = median(&pts.iter().map(|(a, b)| b - slope * a).collect::<Vec<_>>())?;
    // Tie-corrected variance: groups of equal y.
    let mut ys: Vec<f64> = pts.iter().map(|p| p.1).collect();
    ys.sort_by(|a, b| a.total_cmp(b));
    let mut ties = 0.0;
    let mut i = 0;
    while i < n {
        let mut j = i;
        while j + 1 < n && ys[j + 1] == ys[i] {
            j += 1;
        }
        let t = (j - i + 1) as f64;
        if t > 1.0 {
            ties += t * (t - 1.0) * (2.0 * t + 5.0);
        }
        i = j + 1;
    }
    let nf = n as f64;
    let var = (nf * (nf - 1.0) * (2.0 * nf + 5.0) - ties) / 18.0;
    let z = if var <= 0.0 {
        0.0
    } else if s > 0 {
        (s as f64 - 1.0) / var.sqrt()
    } else if s < 0 {
        (s as f64 + 1.0) / var.sqrt()
    } else {
        0.0
    };
    Some(Trend {
        n,
        slope,
        intercept,
        s,
        z,
        // Normal approximation; read p with care below about 10 points.
        p: erfc(z.abs() / std::f64::consts::SQRT_2).clamp(0.0, 1.0),
    })
}

/// Complementary error function, from its Maclaurin series below 2.5 and its Laplace continued
/// fraction above (Abramowitz and Stegun 7.1.6 and 7.1.14). Absolute error under 1e-14.
pub fn erfc(x: f64) -> f64 {
    let z = x.abs();
    let root_pi = std::f64::consts::PI.sqrt();
    let r = if z < 2.5 {
        let (mut term, mut sum, mut n) = (z, z, 0);
        while n < 200 && term > 1e-17 * sum {
            n += 1;
            term *= 2.0 * z * z / f64::from(2 * n + 1);
            sum += term;
        }
        1.0 - 2.0 / root_pi * (-z * z).exp() * sum
    } else if z > 26.0 {
        0.0
    } else {
        let mut f = z;
        for k in (1..=120).rev() {
            f = z + f64::from(k) / 2.0 / f;
        }
        (-z * z).exp() / (f * root_pi)
    };
    if x >= 0.0 { r } else { 2.0 - r }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn medians() {
        assert_eq!(median(&[3.0, 1.0, 2.0]), Some(2.0));
        assert_eq!(median(&[4.0, 1.0, f64::NAN, 2.0, 3.0]), Some(2.5));
        assert_eq!(median(&[f64::NAN]), None);
    }
    #[test]
    fn theil_sen_exact_line_and_outlier() {
        let x: Vec<f64> = (0..10).map(f64::from).collect();
        let mut y: Vec<f64> = x.iter().map(|v| 2.0 * v + 1.0).collect();
        y[9] = 100.0; // one outlier does not move the median slope
        let t = trend(&x, &y).unwrap();
        assert_eq!(t.slope, 2.0);
        assert_eq!(t.intercept, 1.0);
        assert_eq!(t.s, 45); // strictly increasing: all 45 pairs concordant
        assert!(t.p < 0.001);
    }
    #[test]
    fn mann_kendall_reference() {
        // Hand-checked: y = [1,3,2,4,3] has 7 concordant pairs, 2 discordant and 1 tie (the two 3s),
        // so S = 5; the tie-corrected variance is (5*4*15 - 2*1*9)/18 = 15.667 and Z = (S-1)/sqrt(var).
        let t = trend(&[1.0, 2.0, 3.0, 4.0, 5.0], &[1.0, 3.0, 2.0, 4.0, 3.0]).unwrap();
        assert_eq!(t.s, 5);
        assert!((t.z - 4.0 / (282.0f64 / 18.0).sqrt()).abs() < 1e-12);
        // Reference values from tables (both branches, both signs, and the join at 2.5).
        for (x, want) in [
            (0.0, 1.0),
            (0.5, 0.479_500_122_186_953_5),
            (1.0, 0.157_299_207_050_285_13),
            (2.0, 0.004_677_734_981_047_266),
            (2.5, 4.069_520_174_449_589e-4),
            (3.0, 2.209_049_699_858_544e-5),
            (5.0, 1.537_459_794_428_035e-12),
            (-1.0, 1.842_700_792_949_715),
        ] {
            assert!((erfc(x) - want).abs() < 1e-14, "erfc({x}) = {}", erfc(x));
        }
        assert!((erfc(2.5 - 1e-9) - erfc(2.5)).abs() < 1e-10);
    }
    #[test]
    fn too_few() {
        assert!(trend(&[1.0, 2.0, 3.0], &[1.0, 2.0, 3.0]).is_none());
    }
}

/// Pearson correlation over pairs where both are finite; None under 3 pairs or no spread.
pub fn pearson(x: &[f64], y: &[f64]) -> Option<f64> {
    let p: Vec<(f64, f64)> = x
        .iter()
        .zip(y)
        .filter(|(a, b)| a.is_finite() && b.is_finite())
        .map(|(a, b)| (*a, *b))
        .collect();
    if p.len() < 3 {
        return None;
    }
    let n = p.len() as f64;
    let (mx, my) = (
        p.iter().map(|q| q.0).sum::<f64>() / n,
        p.iter().map(|q| q.1).sum::<f64>() / n,
    );
    let (mut sxy, mut sxx, mut syy) = (0.0, 0.0, 0.0);
    for (a, b) in &p {
        sxy += (a - mx) * (b - my);
        sxx += (a - mx) * (a - mx);
        syy += (b - my) * (b - my);
    }
    (sxx > 0.0 && syy > 0.0).then(|| sxy / (sxx * syy).sqrt())
}

/// Runs of equal value as `(start index, value)`: the cast changes in a coverage series.
pub fn runs<T: PartialEq + Copy>(v: &[T]) -> Vec<(usize, T)> {
    let mut out: Vec<(usize, T)> = Vec::new();
    for (i, x) in v.iter().enumerate() {
        if out.last().is_none_or(|(_, y)| y != x) {
            out.push((i, *x));
        }
    }
    out
}

#[cfg(test)]
mod more_tests {
    use super::*;
    #[test]
    fn pearson_and_runs() {
        assert!((pearson(&[1.0, 2.0, 3.0], &[2.0, 4.0, 6.0]).unwrap() - 1.0).abs() < 1e-12);
        assert_eq!(pearson(&[1.0, 1.0, 1.0], &[1.0, 2.0, 3.0]), None);
        assert_eq!(pearson(&[1.0, f64::NAN], &[1.0, 2.0]), None);
        assert_eq!(runs(&[1, 1, 6, 6, 3]), vec![(0, 1), (2, 6), (4, 3)]);
    }
}

/// Quantiles of the finite values at the given probabilities (0 to 1), by linear interpolation
/// between order statistics (Hyndman and Fan type 7, the R and NumPy default). Arithmetic only.
pub fn quantiles(values: &[f64], probs: &[f64]) -> Option<Vec<f64>> {
    let mut v: Vec<f64> = values.iter().copied().filter(|x| x.is_finite()).collect();
    if v.is_empty() || probs.iter().any(|p| !(0.0..=1.0).contains(p)) {
        return None;
    }
    v.sort_by(|a, b| a.total_cmp(b));
    let n = v.len();
    Some(
        probs
            .iter()
            .map(|p| {
                let h = (n - 1) as f64 * p;
                let lo = h.floor() as usize;
                let hi = (lo + 1).min(n - 1);
                // Weighted, not differenced: v[hi] - v[lo] overflows at the f64 extremes.
                let f = h - lo as f64;
                if f == 0.0 {
                    v[lo]
                } else {
                    (1.0 - f) * v[lo] + f * v[hi]
                }
            })
            .collect(),
    )
}

#[cfg(test)]
mod quantile_tests {
    use super::quantiles;
    #[test]
    fn type7_matches_numpy() {
        // numpy.quantile([1, 2, 3, 4, 10], [0, 0.25, 0.5, 0.9, 1]) = [1, 2, 3, 7.6, 10]
        let q = quantiles(
            &[4.0, 1.0, 10.0, 3.0, 2.0, f64::NAN],
            &[0.0, 0.25, 0.5, 0.9, 1.0],
        )
        .unwrap();
        let want = [1.0, 2.0, 3.0, 7.6, 10.0];
        assert!(
            q.iter().zip(want).all(|(a, b)| (a - b).abs() < 1e-12),
            "{q:?}"
        );
        assert!(quantiles(&[], &[0.5]).is_none());
    }
}
