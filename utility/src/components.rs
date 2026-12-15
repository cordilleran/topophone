//! Components of many series: `sgu reduce` with a `components` block. The utility prepares the
//! anomalies (transform, the fit step, a climatology over a named base period, a scale, area
//! weights), a fitter written in Python with numpy (`fit/sgu_fit.py`) finds the patterns and
//! writes their weights, and the utility applies them to every step and summarises each score by
//! the recipe's `by` and `stats`. A fitted weights file can be named instead, so a pattern found
//! once is applied to new data without changing.
//!
//! Nothing is filled. A step where a weighted series is missing has no score; a series under the
//! coverage floor over the base period is dropped and named; a fit with too few complete steps is
//! refused in words. Every made field says how it was made, its share and its sign.
use crate::cal::{By, civil, day_number, parse_date, ymd};
use crate::check;
use crate::reduce::{
    Recipe, Series, attr_f64, attr_str, f64s, norm_lon, read_source, window, write_checked,
};
use crate::stats::{Stat, round_sig};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use sg_core::cftime::TimeAxis;
use std::path::{Path, PathBuf};
use terrio::multidim;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Components {
    /// `sites`: the series of a source file's variable; `cells`: every cell of a grid in `region`.
    pub of: String,
    /// Sites: the series to use, by site id (default: every site of the variable).
    #[serde(default)]
    pub series: Vec<String>,
    /// `none` or `log` (natural log of each value before anything else; a value at or below zero
    /// is refused).
    #[serde(default = "none_s")]
    pub transform: String,
    /// The step the patterns are found at: day, week or month.
    #[serde(default = "day_s")]
    pub fit_step: String,
    /// How a week or a month is made from the values in it: mean or median.
    #[serde(default = "mean_s")]
    pub fit_stat: String,
    /// The fewest days with a value a fit step needs (default: day 1, week 4, month 20).
    #[serde(default)]
    pub fit_min_days: Option<usize>,
    pub anomaly: Anomaly,
    /// covariance, correlation, or seasonal-correlation (default: seasonal-correlation for
    /// sites, covariance for cells).
    #[serde(default)]
    pub scale: Option<String>,
    /// cos-latitude (the square root of the cosine applied to the data) or equal (default:
    /// cos-latitude for cells, equal for sites).
    #[serde(default)]
    pub area_weights: Option<String>,
    /// base (default) or all: the steps the patterns are found on. Either way, every step gets a
    /// score from the same weights, so adding a year never changes the past.
    #[serde(default = "base_s")]
    pub fit_on: String,
    /// pca or kmedoids (k-medoids takes no anchor or boot, and at most 2000 series).
    pub method: String,
    /// How many components (1 to 6) or groups (2 to 6).
    pub keep: usize,
    /// The sign rule: a series id, [lat, lon], or east, west, north or south.
    #[serde(default)]
    pub anchor: Option<Value>,
    /// A weights file (`sg-weights/1`) to apply instead of fitting.
    #[serde(default)]
    pub fitted: Option<String>,
    /// Bootstrap draws for the share intervals (default: the fitter's own).
    #[serde(default)]
    pub boot: Option<i64>,
    /// A series with values at fewer than this share of the base period's steps (counted from
    /// the calendar, not from the record) is dropped.
    #[serde(default = "cov09")]
    pub min_coverage: f64,
    /// The fit is refused when fewer than this share of the fit steps have every series.
    #[serde(default = "c07")]
    pub min_complete: f64,
    /// Cells: the box whose cell centres are used (default: the whole grid).
    #[serde(default)]
    pub region: Option<Region>,
    /// Keep the prepared anomalies beside the output (they are large for a grid).
    #[serde(default)]
    pub keep_anomalies: bool,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Anomaly {
    /// day-of-year (a fit step of a day), week-of-year (a week), or month (a month).
    pub against: String,
    /// For day-of-year: the width of the centred window the climatology is taken over, an odd
    /// number of days (the day itself and as many on each side).
    #[serde(default = "w31")]
    pub window_days: usize,
    /// The base period, two dates: at least 10 years, and every series kept must have values
    /// across at least 10 years of it.
    pub base: [String; 2],
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Region {
    pub south: f64,
    pub north: f64,
    pub west: f64,
    pub east: f64,
}

fn none_s() -> String {
    "none".into()
}
fn day_s() -> String {
    "day".into()
}
fn mean_s() -> String {
    "mean".into()
}
fn base_s() -> String {
    "base".into()
}
fn cov09() -> f64 {
    0.9
}
fn c07() -> f64 {
    0.7
}
fn w31() -> usize {
    31
}

fn order(b: By) -> u8 {
    match b {
        By::Day => 0,
        By::Week => 1,
        By::Month => 2,
        By::Year => 3,
    }
}

/// Values per series, gathered into periods of `by` as they arrive in time order, with a value at
/// each period from the first to the last (a period with too few days is a gap).
pub(crate) struct Bucketer {
    by: By,
    stat: Stat,
    min_days: usize,
    log: bool,
    names: Vec<String>,
    pub(crate) starts: Vec<i64>,
    cur: Option<i64>,
    vals: Vec<Vec<f64>>,
    last_day: Vec<i64>,
    days: Vec<usize>,
    pub(crate) out: Vec<Vec<f64>>,
}

impl Bucketer {
    pub(crate) fn new(by: By, stat: Stat, min_days: usize, log: bool, names: Vec<String>) -> Self {
        let n = names.len();
        Bucketer {
            by,
            stat,
            min_days,
            log,
            names,
            starts: Vec::new(),
            cur: None,
            vals: vec![Vec::new(); n],
            last_day: vec![i64::MIN; n],
            days: vec![0; n],
            out: vec![Vec::new(); n],
        }
    }
    fn close(&mut self) {
        let Some(s) = self.cur else { return };
        self.starts.push(s);
        for i in 0..self.vals.len() {
            let x = if self.days[i] >= self.min_days {
                self.stat.of(&self.vals[i])
            } else {
                None
            };
            self.out[i].push(x.unwrap_or(f64::NAN));
            self.vals[i].clear();
            self.days[i] = 0;
            self.last_day[i] = i64::MIN;
        }
    }
    /// One time step's values, one per series (NaN a gap); `day` never goes back.
    pub(crate) fn push(&mut self, day: i64, row: &[f64]) -> Result<(), String> {
        let s = self.by.start(day);
        match self.cur {
            Some(c) if c == s => {}
            Some(c) => {
                self.close();
                let mut next = self.by.next(c);
                while next < s {
                    self.cur = Some(next);
                    self.close();
                    next = self.by.next(next);
                }
                self.cur = Some(s);
            }
            None => self.cur = Some(s),
        }
        for (i, x) in row.iter().enumerate() {
            if !x.is_finite() {
                continue;
            }
            let v = if self.log {
                if *x <= 0.0 {
                    return Err(format!(
                        "{}: a value of {x} on {}: the log of a value at or below zero has no meaning (use transform none)",
                        self.names[i],
                        ymd(day)
                    ));
                }
                x.ln()
            } else {
                *x
            };
            self.vals[i].push(v);
            if self.last_day[i] != day {
                self.last_day[i] = day;
                self.days[i] += 1;
            }
        }
        Ok(())
    }
    pub(crate) fn finish(&mut self) {
        self.close();
        self.cur = None;
    }
}

/// The day of the year in a year of 365 days, 1 to 365: in a leap year, 29 February shares 28
/// February's day and every later day keeps its usual number, so 1 March is always day 60 and a
/// climatology compares the same dates in every year.
fn doy(z: i64) -> i64 {
    let (y, m, d) = civil(z);
    let leap = day_number(y, 3, 1) - day_number(y, 2, 28) == 2;
    let k = z - day_number(y, 1, 1) + 1;
    if leap && (m > 2 || (m == 2 && d == 29)) {
        k - 1
    } else {
        k
    }
}

/// The climatology key of a fit step.
fn key(against: &str, start: i64) -> usize {
    match against {
        "day-of-year" => doy(start) as usize - 1,
        "week-of-year" => (((doy(start) - 1) / 7).min(51)) as usize,
        _ => {
            let (_, m, _) = civil(start);
            (m - 1) as usize
        }
    }
}

/// Anomalies against a climatology over the base steps, then the scale. Returns the anomalies
/// and words for the method.
fn anomalies(
    c: &Components,
    starts: &[i64],
    x: &[Vec<f64>],
    in_base: &[bool],
    scale: &str,
) -> Vec<Vec<f64>> {
    let against = c.anomaly.against.as_str();
    let nk = match against {
        "day-of-year" => 365,
        "week-of-year" => 52,
        _ => 12,
    };
    let keys: Vec<usize> = starts.iter().map(|s| key(against, *s)).collect();
    let half = (c.anomaly.window_days / 2) as i64;
    let mut out = Vec::with_capacity(x.len());
    for row in x {
        // Sums are taken about the series' own base mean, so a large offset (a level of 1000 m
        // that moves by centimetres) does not cancel the spread away.
        let (mut r, mut rn) = (0.0, 0usize);
        for (t, v) in row.iter().enumerate() {
            if in_base[t] && v.is_finite() {
                r += v;
                rn += 1;
            }
        }
        let r = if rn > 0 { r / rn as f64 } else { 0.0 };
        let (mut s1, mut s2, mut n) = (vec![0.0; nk], vec![0.0; nk], vec![0usize; nk]);
        for (t, v) in row.iter().enumerate() {
            if in_base[t] && v.is_finite() {
                let u = v - r;
                s1[keys[t]] += u;
                s2[keys[t]] += u * u;
                n[keys[t]] += 1;
            }
        }
        // The window: for a day of the year, every day within `half` of it, around the year.
        let (mut m, mut sd) = (vec![f64::NAN; nk], vec![f64::NAN; nk]);
        for k in 0..nk {
            let (mut a, mut b, mut c2) = (0.0, 0.0, 0usize);
            if against == "day-of-year" {
                for d in -half..=half {
                    let j = (k as i64 + d).rem_euclid(365) as usize;
                    a += s1[j];
                    b += s2[j];
                    c2 += n[j];
                }
            } else {
                a = s1[k];
                b = s2[k];
                c2 = n[k];
            }
            if c2 > 0 {
                let mu = a / c2 as f64;
                m[k] = mu + r;
                sd[k] = (b / c2 as f64 - mu * mu).max(0.0).sqrt();
            }
        }
        let mut a: Vec<f64> = row
            .iter()
            .enumerate()
            .map(|(t, v)| v - m[keys[t]])
            .collect();
        match scale {
            "correlation" => {
                let (mut s, mut q, mut k) = (0.0, 0.0, 0usize);
                for (t, v) in a.iter().enumerate() {
                    if in_base[t] && v.is_finite() {
                        s += v;
                        q += v * v;
                        k += 1;
                    }
                }
                let mu = s / k.max(1) as f64;
                let d = (q / k.max(1) as f64 - mu * mu).max(0.0).sqrt();
                for v in &mut a {
                    *v = if d > 0.0 { *v / d } else { f64::NAN };
                }
            }
            "seasonal-correlation" => {
                for (t, v) in a.iter_mut().enumerate() {
                    let d = sd[keys[t]];
                    *v = if d > 0.0 { *v / d } else { f64::NAN };
                }
            }
            _ => {}
        }
        out.push(a);
    }
    out
}

/// Cells read into fit steps: the steps, a row per cell, the cells as series, units, attributes.
type Cells = (
    Vec<i64>,
    Vec<Vec<f64>>,
    Vec<Value>,
    String,
    Map<String, Value>,
);

struct Prepared {
    starts: Vec<i64>,
    /// Series by step, NaN a gap.
    x: Vec<Vec<f64>>,
    series: Vec<Value>,
    units: String,
    attrs: Map<String, Value>,
    var: String,
    dropped: Vec<String>,
    words: String,
    scale: String,
}

/// Every cell of a grid inside the region, gathered into fit steps as the grid is read in time
/// chunks (memory holds the fit steps, never the raw steps).
fn read_cells(
    r: &Recipe,
    base: &Path,
    c: &Components,
    fit: By,
    stat: Stat,
    min_days: usize,
) -> Result<Cells, String> {
    let path = base.join(&r.input.path);
    let p = path.to_string_lossy().to_string();
    let ds = multidim::open(&p).map_err(|e| format!("{p}: {e}"))?;
    let name = r
        .input
        .variable
        .as_deref()
        .ok_or("components of cells need input.variable")?;
    let one_d = |n: &str| -> Result<(Vec<f64>, Value), String> {
        let a = ds.array(n).map_err(|e| format!("{p}: {n}: {e}"))?;
        let attrs = serde_json::to_value(&a.info.attributes).unwrap_or(Value::Null);
        Ok((f64s(&a.read().map_err(|e| e.to_string())?)?, attrs))
    };
    let (t, tattrs) = one_d(&r.input.time)?;
    let units = attr_str(&tattrs, "units").ok_or("time has no units")?;
    let calendar = attr_str(&tattrs, "calendar").unwrap_or_else(|| "standard".into());
    let axis = TimeAxis::parse(&units, &calendar).map_err(|e| format!("time: {e:?}"))?;
    let days: Vec<i64> = t
        .iter()
        .map(|x| axis.decode(*x).map(|c| crate::cal::day_of(&c)))
        .collect::<Option<_>>()
        .ok_or("a time value could not be decoded")?;
    let from = r.from.as_deref().map(parse_date).transpose()?;
    let to = r.to.as_deref().map(parse_date).transpose()?;
    let (i0, i1) = window(&days, from, to)?;
    let (lats, _) = one_d(&r.input.lat)?;
    let (lons, _) = one_d(&r.input.lon)?;
    let lons: Vec<f64> = lons.iter().map(|x| norm_lon(*x)).collect();
    let var = ds.array(name).map_err(|e| format!("{p}: {name}: {e}"))?;
    let dims: Vec<String> = var.info.dimensions.iter().map(|d| d.name.clone()).collect();
    if dims.len() != 3 {
        return Err(format!(
            "{name} has dimensions {dims:?}: the utility reads [time, lat, lon] grids"
        ));
    }
    let pos = |n: &str| {
        dims.iter()
            .position(|d| d == n)
            .ok_or(format!("{name} has no dimension {n} (it has {dims:?})"))
    };
    let perm = [pos(&r.input.time)?, pos(&r.input.lat)?, pos(&r.input.lon)?];
    let va = serde_json::to_value(&var.info.attributes).unwrap_or(Value::Null);
    if attr_str(&va, "direction").as_deref() == Some("bearing") {
        return Err(format!("{name} is a compass bearing: it has no components"));
    }
    let fill = attr_f64(&va, "_FillValue").or_else(|| attr_f64(&va, "missing_value"));
    let (scale, offset) = (
        attr_f64(&va, "scale_factor").unwrap_or(1.0),
        attr_f64(&va, "add_offset").unwrap_or(0.0),
    );
    let vunits = attr_str(&va, "units").unwrap_or_default();
    let (nlat, nlon) = (lats.len(), lons.len());
    let mut cells = Vec::new();
    let mut series = Vec::new();
    for (i, y) in lats.iter().enumerate() {
        for (j, x) in lons.iter().enumerate() {
            let inside = c.region.as_ref().is_none_or(|g| {
                let (w, e) = (norm_lon(g.west), norm_lon(g.east));
                // A span of 360 degrees or more is every longitude (-180 and 180 are one meridian).
                let lon_in = if g.east - g.west >= 360.0 {
                    true
                } else if w <= e {
                    *x >= w && *x <= e
                } else {
                    *x >= w || *x <= e
                };
                *y >= g.south && *y <= g.north && lon_in
            });
            if inside {
                cells.push(i * nlon + j);
                series.push(json!({"id": format!("c{i}_{j}"), "name": format!("{y:.3}, {x:.3}"), "lat": y, "lon": x}));
            }
        }
    }
    if cells.len() < 2 {
        return Err("fewer than two grid cells in the region".into());
    }
    let names: Vec<String> = series
        .iter()
        .map(|s| s["id"].as_str().unwrap_or("").to_string())
        .collect();
    let mut b = Bucketer::new(fit, stat, min_days, c.transform == "log", names);
    let plane = nlat * nlon;
    let chunk = (8_000_000 / plane.max(1)).max(1);
    let view = var.view().transpose(&perm).map_err(|e| e.to_string())?;
    let mut row = vec![f64::NAN; cells.len()];
    let mut start = i0;
    while start < i1 {
        let n = chunk.min(i1 - start);
        let buf = view
            .slice_axis(0, start, n, 1)
            .and_then(|v| v.read())
            .map_err(|e| format!("{name} at step {start}: {e}"))?;
        let raw = f64s(&buf)?;
        for k in 0..n {
            let plane_vals = &raw[k * plane..(k + 1) * plane];
            for (ci, ix) in cells.iter().enumerate() {
                let x = plane_vals[*ix];
                row[ci] = if x.is_finite() && fill.is_none_or(|f| x != f) {
                    x * scale + offset
                } else {
                    f64::NAN
                };
            }
            b.push(days[start + k], &row)?;
        }
        start += n;
    }
    b.finish();
    let mut attrs = Map::new();
    if let Some(l) = attr_str(&va, "long_name") {
        attrs.insert("long_name".into(), json!(l));
    }
    Ok((b.starts, b.out, series, vunits, attrs))
}

fn prepare(r: &Recipe, base: &Path, c: &Components, fit: By) -> Result<Prepared, String> {
    let stat = match c.fit_stat.as_str() {
        "mean" => Stat::Mean,
        "median" => Stat::Median,
        s => return Err(format!("fit_stat is mean or median, not {s:?}")),
    };
    let min_days = c.fit_min_days.unwrap_or(match fit {
        By::Day => 1,
        By::Week => 4,
        _ => 20,
    });
    let (starts, x, series, units, attrs, var) = if c.of == "cells" {
        let (s, x, se, u, a) = read_cells(r, base, c, fit, stat, min_days)?;
        let v = r
            .output
            .name
            .clone()
            .unwrap_or_else(|| r.input.variable.clone().unwrap_or_default());
        (s, x, se, u, a, v)
    } else {
        let from = r.from.as_deref().map(parse_date).transpose()?;
        let to = r.to.as_deref().map(parse_date).transpose()?;
        let s: Series = read_source(r, base, from, to)?;
        if s.vars.len() != 1 {
            return Err(format!(
                "components of sites read one variable: name it in input.variables (the file has {})",
                s.vars
                    .iter()
                    .map(|v| v.0.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
        let (name, units, attrs, mut rows) = s.vars.into_iter().next().unwrap();
        let mut sites = s.sites;
        if !c.series.is_empty() {
            let ids: Vec<String> = sites
                .iter()
                .map(|v| v["id"].as_str().unwrap_or("").to_string())
                .collect();
            let mut pick = Vec::new();
            for want in &c.series {
                let i = ids.iter().position(|x| x == want).ok_or_else(|| {
                    format!(
                        "components.series: no site {want:?} in {name} (it has {})",
                        ids.join(", ")
                    )
                })?;
                if pick.contains(&i) {
                    return Err(format!("components.series: {want} twice"));
                }
                pick.push(i);
            }
            rows = pick.iter().map(|i| rows[*i].clone()).collect();
            sites = pick.iter().map(|i| sites[*i].clone()).collect();
        }
        if attrs.get("direction").and_then(Value::as_str) == Some("bearing") {
            return Err(format!(
                "{name} is a compass bearing: it has no components (359 and 1 are neighbours)"
            ));
        }
        if rows.len() < 2 {
            return Err(format!(
                "{name} has {} series: components need at least two",
                rows.len()
            ));
        }
        let names: Vec<String> = sites
            .iter()
            .map(|v| v["name"].as_str().unwrap_or("").to_string())
            .collect();
        let mut b = Bucketer::new(fit, stat, min_days, c.transform == "log", names);
        let mut row = vec![f64::NAN; rows.len()];
        for (t, d) in s.days.iter().enumerate() {
            for (i, rr) in rows.iter().enumerate() {
                row[i] = rr[t];
            }
            b.push(*d, &row)?;
        }
        b.finish();
        (b.starts, b.out, sites, units, attrs, name)
    };
    let (b0, b1) = (
        parse_date(&c.anomaly.base[0])?,
        parse_date(&c.anomaly.base[1])?,
    );
    let in_base: Vec<bool> = starts.iter().map(|s| *s >= b0 && *s <= b1).collect();
    if !in_base.iter().any(|b| *b) {
        return Err(format!(
            "no {} step falls in the base period {} to {}",
            fit.word(),
            ymd(b0),
            ymd(b1)
        ));
    }
    // The steps the base period holds by the calendar, not the steps the record happens to have:
    // a record that starts late is judged against the whole base period.
    let (mut nbase, mut first, mut last) = (0usize, None, None);
    let mut s = fit.start(b0);
    if s < b0 {
        s = fit.next(s);
    }
    while s <= b1 {
        nbase += 1;
        first.get_or_insert(s);
        last = Some(s);
        s = fit.next(s);
    }
    // The base period's own span in whole fit steps; 10 years unless the steps cannot hold them.
    // A series may miss one fit step at either end of the base and still count as covering it,
    // so a record that starts a day (or a week, or a month) late is not refused over that step.
    let need_days = match (first, last) {
        (Some(f), Some(l)) => (fit.next(l) - f).min(3652) - 2 * (fit.next(f) - f),
        _ => 3652,
    };
    // A series' first and last fit steps with a value inside the base period, and how many.
    let reach = |row: &[f64]| {
        let mut have = 0usize;
        let (mut lo, mut hi) = (None, None);
        for (t, v) in row.iter().enumerate() {
            if in_base[t] && v.is_finite() {
                have += 1;
                lo.get_or_insert(starts[t]);
                hi = Some(starts[t]);
            }
        }
        (have, lo, hi)
    };
    let span_words = |lo: Option<i64>, hi: Option<i64>| match (lo, hi) {
        (Some(a), Some(b)) => format!("values from {} to {}", ymd(a), ymd(fit.next(b) - 1)),
        _ => "no values".into(),
    };
    // Dropped: series with too little of the base period.
    let mut keep_ix = Vec::new();
    let mut dropped = Vec::new();
    for (i, row) in x.iter().enumerate() {
        let (have, lo, hi) = reach(row);
        if (have as f64) < c.min_coverage * nbase as f64 {
            dropped.push(format!(
                "{} ({:.0}% of the base period, {})",
                series[i]["name"].as_str().unwrap_or("?"),
                100.0 * have as f64 / nbase.max(1) as f64,
                span_words(lo, hi)
            ));
        } else {
            keep_ix.push(i);
        }
    }
    if keep_ix.len() < 2 {
        return Err(format!(
            "fewer than two series have {:.0}% of the base period {} to {}: {}. Choose a base period the records cover",
            c.min_coverage * 100.0,
            ymd(b0),
            ymd(b1),
            dropped.join("; ")
        ));
    }
    // The 10-year floor holds for the data, not only for the dates named: a kept series must
    // have values across at least 10 years of the base period.
    let short: Vec<String> = keep_ix
        .iter()
        .filter_map(|i| {
            let (_, lo, hi) = reach(&x[*i]);
            let (a, b) = (lo?, hi?);
            (fit.next(b) - a < need_days).then(|| {
                format!(
                    "{} ({})",
                    series[*i]["name"].as_str().unwrap_or("?"),
                    span_words(lo, hi)
                )
            })
        })
        .collect();
    if !short.is_empty() {
        return Err(format!(
            "under 10 years of the base period {} to {} have values, and a climatology needs at least 10: {}{}. Choose a base period these series cover for 10 years or more, or leave them out of the components",
            ymd(b0),
            ymd(b1),
            short.iter().take(3).cloned().collect::<Vec<_>>().join("; "),
            if short.len() > 3 {
                format!(" and {} more", short.len() - 3)
            } else {
                String::new()
            }
        ));
    }
    let x: Vec<Vec<f64>> = keep_ix.iter().map(|i| x[*i].clone()).collect();
    let series: Vec<Value> = keep_ix.iter().map(|i| series[*i].clone()).collect();
    let scale = c.scale.clone().unwrap_or_else(|| {
        if c.of == "cells" {
            "covariance".into()
        } else {
            "seasonal-correlation".into()
        }
    });
    let mut a = anomalies(c, &starts, &x, &in_base, &scale);
    let area = c.area_weights.clone().unwrap_or_else(|| {
        if c.of == "cells" {
            "cos-latitude".into()
        } else {
            "equal".into()
        }
    });
    if area == "cos-latitude" {
        for (row, s) in a.iter_mut().zip(&series) {
            let lat = s["lat"].as_f64().ok_or(
                "cos-latitude weights need every series to have a latitude (or use area_weights equal)",
            )?;
            let w = lat.to_radians().cos().max(0.0).sqrt();
            for v in row.iter_mut() {
                *v *= w;
            }
        }
    }
    let words = format!(
        "anomalies of {} {}s{} ({}{}, base {} to {}), {} scale, {} area weights",
        fit.word(),
        c.fit_stat.as_str(),
        if c.transform == "log" { " of logs" } else { "" },
        c.anomaly.against,
        if c.anomaly.against == "day-of-year" {
            format!(" climatology over a {}-day window", c.anomaly.window_days)
        } else {
            " climatology".into()
        },
        ymd(b0),
        ymd(b1),
        scale,
        area
    );
    Ok(Prepared {
        starts,
        x: a,
        series,
        units,
        attrs,
        var,
        dropped,
        words,
        scale,
    })
}

fn validate(c: &Components, fit: By, by: By) -> Result<(), String> {
    let one_of = |what: &str, v: &str, ok: &[&str]| {
        if ok.contains(&v) {
            Ok(())
        } else {
            Err(format!(
                "components.{what} is {}, not {v:?}",
                ok.join(" or ")
            ))
        }
    };
    one_of("of", &c.of, &["sites", "cells"])?;
    one_of("transform", &c.transform, &["none", "log"])?;
    one_of("method", &c.method, &["pca", "kmedoids"])?;
    one_of("fit_on", &c.fit_on, &["base", "all"])?;
    if let Some(s) = &c.scale {
        one_of(
            "scale",
            s,
            &["covariance", "correlation", "seasonal-correlation"],
        )?;
    }
    if let Some(s) = &c.area_weights {
        one_of("area_weights", s, &["cos-latitude", "equal"])?;
    }
    let want = match fit {
        By::Day => "day-of-year",
        By::Week => "week-of-year",
        By::Month => "month",
        By::Year => {
            return Err(
                "a yearly fit step has no annual cycle to take away: use day, week or month".into(),
            );
        }
    };
    if c.anomaly.against != want {
        return Err(format!(
            "a {} fit step takes anomalies against {want}, not {:?}",
            fit.word(),
            c.anomaly.against
        ));
    }
    if want == "day-of-year"
        && (c.anomaly.window_days == 0
            || c.anomaly.window_days > 181
            || c.anomaly.window_days.is_multiple_of(2))
    {
        return Err(format!(
            "anomaly.window_days is an odd number of days from 1 to 181, not {}: a centred window holds the day itself and as many days on each side (31 is the default)",
            c.anomaly.window_days
        ));
    }
    if order(fit) > order(by) {
        return Err(format!(
            "the fit step ({}) is coarser than the output step ({}): a summary cannot be finer than what it summarises",
            fit.word(),
            by.word()
        ));
    }
    if !(1..=6).contains(&c.keep) {
        return Err("keep is 1 to 6".into());
    }
    if c.method == "kmedoids" {
        if c.keep < 2 {
            return Err("k-medoids makes 2 to 6 groups: keep is 2 or more".into());
        }
        if c.anchor.is_some() {
            return Err("components.anchor sets the sign of a principal component; a k-medoids group has no sign to set (its score is the mean of its members), so leave the anchor out".into());
        }
        if c.boot.is_some() {
            return Err("components.boot sets the bootstrap draws of a principal component's share; k-medoids groups are not bootstrapped, so leave boot out".into());
        }
    }
    if !(0.0..=1.0).contains(&c.min_coverage) || !(0.0..=1.0).contains(&c.min_complete) {
        return Err("min_coverage and min_complete are 0 to 1".into());
    }
    let (b0, b1) = (
        parse_date(&c.anomaly.base[0])?,
        parse_date(&c.anomaly.base[1])?,
    );
    if b1 - b0 + 1 < 3652 {
        return Err(format!(
            "the base period {} to {} is under 10 years: a climatology needs at least 10",
            ymd(b0),
            ymd(b1)
        ));
    }
    Ok(())
}

/// The fitter's path: `SGU_FIT`; else `fit/sgu_fit.py` beside the `sgu` executable, as a copied
/// or installed utility has it; else the one beside the utility's sources, for a build run where
/// it was built.
fn fitter() -> PathBuf {
    if let Some(p) = std::env::var_os("SGU_FIT") {
        return PathBuf::from(p);
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        let p = dir.join("fit").join("sgu_fit.py");
        if p.is_file() {
            return p;
        }
    }
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("fit")
        .join("sgu_fit.py")
}

/// The most series k-medoids takes: it holds two full series-by-series matrices and tries every
/// swap, so a grid of many cells would take hours and gigabytes. The fitter has the same limit.
const KMEDOIDS_MAX: usize = 2000;

/// Files that must not outlive a refused run: removed when dropped, unless `keep` is set.
struct Scratch {
    paths: Vec<PathBuf>,
    keep: bool,
}

impl Drop for Scratch {
    fn drop(&mut self) {
        if !self.keep {
            for p in &self.paths {
                let _ = std::fs::remove_file(p);
            }
        }
    }
}

/// The licence, credit and address each made field carries: the output's, else the input's own.
/// Refused before any work when the licence or credit is missing.
fn carried(r: &Recipe, attrs: &Map<String, Value>) -> Result<Vec<(&'static str, String)>, String> {
    let mut out = Vec::new();
    for (k, v) in [
        ("licence", &r.output.licence),
        ("credit", &r.output.credit),
        ("address", &r.output.address),
    ] {
        if let Some(v) = v
            .clone()
            .or_else(|| attrs.get(k).and_then(Value::as_str).map(str::to_string))
        {
            out.push((k, trim(&v)));
        }
    }
    let has = |k: &str| out.iter().any(|(a, _)| *a == k);
    if !has("licence") || !has("credit") {
        return Err(
            "no licence or credit for the made fields: name them in output (a source file's own are carried when it has them; a grid's must be named)"
                .into(),
        );
    }
    Ok(out)
}

/// A weights file read and checked against this recipe before it is applied: its method, its
/// series, how its data were prepared, and each component's name and medoid.
fn check_weights(
    w: &Value,
    shown: &str,
    c: &Components,
    ids: &[&str],
    prepared: &str,
) -> Result<(), String> {
    if w["schema"] != "sg-weights/1" {
        return Err(format!("{shown}: expected schema sg-weights/1"));
    }
    let wm = w["method"].as_str().unwrap_or("none given");
    if wm != c.method {
        return Err(format!(
            "{shown}: its weights are from method {wm}, but the recipe asks for {}. Name the method the weights were fitted with, or fit them again",
            c.method
        ));
    }
    let wids: Vec<&str> = w["series"]
        .as_array()
        .map(|a| a.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    if ids != wids.as_slice() {
        return Err(format!(
            "{shown}: its weights are for other series ({} against {} here)",
            wids.len(),
            ids.len()
        ));
    }
    // A pattern applied to data prepared another way would mean something else.
    let wprep = w["prepared"].as_str().unwrap_or("");
    let same_prep =
        |a: &str, b: &str| a.split(", from fnv1a64:").next() == b.split(", from fnv1a64:").next();
    if !same_prep(wprep, prepared) {
        return Err(format!(
            "{shown}: fitted on data prepared as \"{wprep}\", but this recipe prepares \"{prepared}\""
        ));
    }
    let comps = w["components"]
        .as_array()
        .ok_or(format!("{shown}: no components"))?;
    if comps.len() != c.keep {
        return Err(format!(
            "{shown}: it holds {} components, but the recipe keeps {}. Set keep to match, or fit again",
            comps.len(),
            c.keep
        ));
    }
    let prefix = if c.method == "pca" { "pc" } else { "g" };
    let mut seen = Vec::new();
    for cp in comps {
        let name = cp["name"].as_str().unwrap_or("");
        let ok = name.strip_prefix(prefix).is_some_and(|d| {
            !d.is_empty() && d.len() <= 2 && d.bytes().all(|b| b.is_ascii_digit())
        });
        if !ok || seen.contains(&name) {
            return Err(format!(
                "{shown}: a component is named {name:?}; {} components are named {prefix}1, {prefix}2 and so on, each once",
                c.method
            ));
        }
        seen.push(name);
        if c.method == "kmedoids" {
            let med = cp["medoid"].as_str().unwrap_or("");
            if !ids.contains(&med) {
                return Err(format!(
                    "{shown}: group {name} is named after {med:?}, which is not one of its series"
                ));
            }
        }
    }
    Ok(())
}

fn anchor_arg(a: &Value) -> Result<String, String> {
    match a {
        Value::String(s) => Ok(s.clone()),
        Value::Array(v) if v.len() == 2 && v.iter().all(Value::is_number) => Ok(format!(
            "{},{}",
            v[0].as_f64().unwrap(),
            v[1].as_f64().unwrap()
        )),
        _ => Err(
            "components.anchor is a series id, [lat, lon], or east, west, north or south".into(),
        ),
    }
}

fn trim(s: &str) -> String {
    s.chars().take(300).collect()
}

/// Runs a recipe with a components block.
pub fn run(r: &Recipe, base: &Path) -> Result<(PathBuf, Value), String> {
    let c = r.components.as_ref().unwrap();
    let by = By::parse(&r.by)?;
    let fit = By::parse(&c.fit_step)?;
    validate(c, fit, by)?;
    let stats: Vec<Stat> = r
        .stats
        .iter()
        .map(|s| Stat::parse(s))
        .collect::<Result<_, _>>()?;
    if stats.is_empty() {
        return Err("name at least one statistic for the scores".into());
    }
    if stats.iter().any(|s| matches!(s, Stat::Sum | Stat::Count)) {
        return Err(
            "a score's sum or count has no meaning: use mean, median, a percentile, mad or iqr"
                .into(),
        );
    }
    // A grid carries no licence or credit of its own here: refuse before reading it.
    if c.of == "cells" && (r.output.licence.is_none() || r.output.credit.is_none()) {
        carried(r, &Map::new())?;
    }
    let input_path = base.join(&r.input.path);
    let input_hash =
        check::fnv64_file(&input_path).map_err(|e| format!("{}: {e}", input_path.display()))?;
    let p = prepare(r, base, c, fit)?;
    let carry = carried(r, &p.attrs)?;
    if c.method == "kmedoids" && c.fitted.is_none() && p.x.len() > KMEDOIDS_MAX {
        return Err(format!(
            "k-medoids takes at most {KMEDOIDS_MAX} series, and this recipe has {}: use pca for a large grid, or a smaller region",
            p.x.len()
        ));
    }
    let (b0, b1) = (
        parse_date(&c.anomaly.base[0])?,
        parse_date(&c.anomaly.base[1])?,
    );
    let fit_mask: Vec<bool> = p
        .starts
        .iter()
        .map(|s| c.fit_on == "all" || (*s >= b0 && *s <= b1))
        .collect();
    let nfit = fit_mask.iter().filter(|b| **b).count();
    let complete: Vec<bool> = (0..p.starts.len())
        .map(|t| fit_mask[t] && p.x.iter().all(|row| row[t].is_finite()))
        .collect();
    let ncomplete = complete.iter().filter(|b| **b).count();
    if (ncomplete as f64) < c.min_complete * nfit as f64 {
        let mut miss: Vec<(usize, String)> =
            p.x.iter()
                .zip(&p.series)
                .map(|(row, s)| {
                    (
                        (0..row.len())
                            .filter(|t| fit_mask[*t] && !row[*t].is_finite())
                            .count(),
                        s["name"].as_str().unwrap_or("?").to_string(),
                    )
                })
                .collect();
        miss.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        return Err(format!(
            "only {ncomplete} of {nfit} fit steps ({:.0}%) have every series, under the floor of {:.0}%. Most missing: {}. Drop them, shorten the period, or lower min_complete knowingly",
            100.0 * ncomplete as f64 / nfit.max(1) as f64,
            c.min_complete * 100.0,
            miss.iter()
                .take(3)
                .map(|(n, s)| format!("{s} ({n} steps)"))
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    let out = base.join(&r.output.path);
    let stem = out.with_extension("");
    let anom_head = PathBuf::from(format!("{}.anomalies.json", stem.display()));
    let anom_bin = PathBuf::from(format!("{}.anomalies.f64", stem.display()));
    let n = p.x.len();
    let t = p.starts.len();
    let prepared = format!(
        "{} of {}, {} series, from fnv1a64:{input_hash}",
        p.words, p.var, n
    );
    // The anomalies go to disk only for the fitter or when asked to keep them, and a refused run
    // takes them away again.
    let mut scratch = Scratch {
        paths: Vec::new(),
        keep: false,
    };
    if c.fitted.is_none() || c.keep_anomalies {
        scratch.paths = vec![anom_bin.clone(), anom_head.clone()];
        let mut bytes = Vec::with_capacity(n * t * 8);
        for row in &p.x {
            for v in row {
                bytes.extend_from_slice(&v.to_le_bytes());
            }
        }
        std::fs::write(&anom_bin, &bytes).map_err(|e| format!("{}: {e}", anom_bin.display()))?;
        drop(bytes);
        let values_hash = check::fnv64_file(&anom_bin).map_err(|e| e.to_string())?;
        let head = json!({"schema": "sg-anomalies/1", "prepared": prepared, "of": c.of, "shape": [n, t],
            "values_file": anom_bin.file_name().unwrap().to_string_lossy(), "values_fnv1a64": values_hash,
            "series": p.series, "steps": p.starts, "fit": fit_mask});
        std::fs::write(&anom_head, serde_json::to_string(&head).unwrap())
            .map_err(|e| format!("{}: {e}", anom_head.display()))?;
    }
    // The weights: a file named in the recipe, or the fitter's.
    let weights_path = match &c.fitted {
        Some(f) => base.join(f),
        None => {
            let w = PathBuf::from(format!("{}.weights.json", stem.display()));
            let mut cmd = std::process::Command::new(
                std::env::var_os("SGU_PYTHON").unwrap_or_else(|| "python3".into()),
            );
            cmd.arg("-I")
                .arg(fitter())
                .arg(&anom_head)
                .arg(&w)
                .args(["--method", &c.method, "--keep", &c.keep.to_string()])
                .env("OPENBLAS_NUM_THREADS", "1")
                .env("OMP_NUM_THREADS", "1")
                .env("MKL_NUM_THREADS", "1");
            if let Some(a) = &c.anchor {
                // One argument, so a place such as -33.9,151.2 is never read as an option.
                cmd.arg(format!("--anchor={}", anchor_arg(a)?));
            }
            if let Some(b) = c.boot {
                cmd.args(["--boot", &b.to_string()]);
            }
            let o = cmd
                .output()
                .map_err(|e| format!("the fitter could not start ({}): {e}", fitter().display()))?;
            if !o.status.success() {
                return Err(format!(
                    "the fitter refused: {}",
                    String::from_utf8_lossy(&o.stderr).trim()
                ));
            }
            w
        }
    };
    let wtext = std::fs::read_to_string(&weights_path)
        .map_err(|e| format!("{}: {e}", weights_path.display()))?;
    let w: Value =
        serde_json::from_str(&wtext).map_err(|e| format!("{}: {e}", weights_path.display()))?;
    let ids: Vec<&str> = p.series.iter().filter_map(|s| s["id"].as_str()).collect();
    check_weights(&w, &weights_path.display().to_string(), c, &ids, &prepared)?;
    let comps = w["components"].as_array().ok_or("weights: no components")?;
    // Scores at every step; a step where a weighted series is missing has none.
    let mut scores: Vec<Vec<f64>> = Vec::new();
    for cp in comps {
        let ws: Vec<f64> = cp["weights"]
            .as_array()
            .ok_or("weights: a component without weights")?
            .iter()
            .map(|v| v.as_f64().unwrap_or(f64::NAN))
            .collect();
        if ws.len() != n || ws.iter().any(|v| !v.is_finite()) {
            return Err("weights: a component's weights do not match the series".into());
        }
        let s: Vec<f64> = (0..t)
            .map(|k| {
                let mut acc = 0.0;
                for (i, wi) in ws.iter().enumerate() {
                    if *wi != 0.0 {
                        let v = p.x[i][k];
                        if !v.is_finite() {
                            return f64::NAN;
                        }
                        acc += wi * v;
                    }
                }
                acc
            })
            .collect();
        scores.push(s);
    }
    // Summaries by the output step.
    let first = by.start(p.starts[0]);
    let last = *p.starts.last().unwrap();
    let mut starts = vec![first];
    while by.next(*starts.last().unwrap()) <= last {
        starts.push(by.next(*starts.last().unwrap()));
    }
    let period = |d: i64| starts.partition_point(|s| *s <= d).checked_sub(1);
    let origin = starts[0];
    let mut variables = Map::new();
    let mut arrays = Map::new();
    variables.insert("time".into(), json!({"dims": ["time"], "dtype": "f64", "units": format!("days since {}", ymd(origin)), "attributes": {"calendar": "standard"}}));
    arrays.insert(
        "time".into(),
        json!(starts.iter().map(|z| z - origin).collect::<Vec<_>>()),
    );
    let wname = weights_path
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    let whash = check::fnv64_file(&weights_path).map_err(|e| e.to_string())?;
    let inputs = trim(&format!(
        "fnv1a64-bytes:{input_hash} {}; weights fnv1a64-bytes:{whash} {wname}",
        Path::new(&r.input.path)
            .file_name()
            .map(|s| s.to_string_lossy())
            .unwrap_or_default()
    ));
    // A score is in the prepared anomalies' units: none for a correlation scale, else the
    // input's (a difference of logs after the log transform).
    let units = if p.scale != "covariance" || p.units.is_empty() {
        "1".to_string()
    } else if c.transform == "log" {
        format!("log of {}", p.units)
    } else {
        p.units.clone()
    };
    // The fit the weights came from: this run's, or the named file's own record of it.
    let fitted_words = match &c.fitted {
        Some(_) => format!(
            "weights from {wname}{}",
            w["fit_steps"]
                .as_u64()
                .map(|k| format!(", fitted there on {k} complete steps"))
                .unwrap_or_default()
        ),
        None => format!(
            "fitted on {ncomplete} complete steps of {}",
            if c.fit_on == "all" {
                "every step"
            } else {
                "the base period"
            }
        ),
    };
    let names: Vec<&str> = p
        .series
        .iter()
        .map(|s| s["name"].as_str().unwrap_or("?"))
        .collect();
    let method_head = if c.method == "pca" {
        "principal component"
    } else {
        "k-medoids group mean"
    };
    for (cp, sc) in comps.iter().zip(&scores) {
        let cname = cp["name"].as_str().unwrap_or("c");
        // Names and medoids were checked when the weights were read.
        let label = if c.method == "pca" {
            format!("component {}", cname.trim_start_matches("pc"))
        } else {
            let med = cp["medoid"].as_str().unwrap_or("");
            let mi = ids
                .iter()
                .position(|i| *i == med)
                .ok_or("weights: a medoid")?;
            format!(
                "group {} (around {})",
                cname.trim_start_matches('g'),
                names[mi]
            )
        };
        for st in &stats {
            let vname = format!("{cname}_{}", st.name());
            let mut per: Vec<Vec<f64>> = vec![Vec::new(); starts.len()];
            for (k, d) in p.starts.iter().enumerate() {
                if let Some(q) = period(*d)
                    && sc[k].is_finite()
                {
                    per[q].push(sc[k]);
                }
            }
            let vals: Vec<Value> = per
                .iter()
                .map(|v| {
                    let x = if v.len() < r.min_count {
                        None
                    } else {
                        st.of(v)
                    };
                    x.map_or(Value::Null, |x| json!(round_sig(x)))
                })
                .collect();
            let mut a = Map::new();
            a.insert(
                "long_name".into(),
                json!(trim(&format!(
                    "{label}, {} {} of {} scores",
                    by.word(),
                    st.words(),
                    fit.word()
                ))),
            );
            if let Some(x) = st.agreed() {
                a.insert("statistic".into(), json!(x));
            }
            a.insert("stamp".into(), json!("start"));
            for (k, v) in &carry {
                a.insert((*k).into(), json!(v));
            }
            a.insert("made".into(), json!(r.id));
            a.insert(
                "method".into(),
                json!(trim(&format!(
                    "{method_head} of {}, {fitted_words}; scores summarised by {} {}",
                    p.words,
                    by.word(),
                    st.words()
                ))),
            );
            a.insert("inputs".into(), json!(inputs));
            a.insert(
                "fit".into(),
                json!(trim(cp["fit"].as_str().unwrap_or("no fit given"))),
            );
            a.insert(
                "sign".into(),
                json!(trim(cp["sign"].as_str().unwrap_or("not stated"))),
            );
            variables.insert(
                vname.clone(),
                json!({"dims": ["site", "time"], "dtype": "f64", "units": units, "attributes": a}),
            );
            arrays.insert(vname, Value::Array(vals));
        }
    }
    let mut about = r.output.about.clone().unwrap_or_else(|| {
        format!(
            "Made by the data utility, recipe {}: {} of {} series of {} ({}). A score is a pattern, not a measurement.",
            r.id,
            if c.method == "pca" {
                "principal components"
            } else {
                "k-medoids groups"
            },
            n,
            p.var,
            if p.units.is_empty() { "no units" } else { &p.units }
        )
    });
    about.push_str(&format!(" Prepared as {}.", p.words));
    if c.fitted.is_some() {
        about.push_str(&format!(" {}.", upper_first(&fitted_words)));
    } else {
        about.push_str(&format!(
            " Fitted on {ncomplete} of {nfit} steps that have every series."
        ));
    }
    if !p.dropped.is_empty() {
        about.push_str(&format!(
            " Dropped for too little of the base period: {}.",
            p.dropped.join("; ")
        ));
    }
    about.push_str(&format!(
        " Weights and loadings: {wname} and its .loadings.csv and .md."
    ));
    let site_id = "pattern";
    let file = json!({"schema": "sg-source-json/2", "about": about, "descriptor": {
        "id": r.output.id, "kind": "sg-source-json", "dims": {"site": 1, "time": starts.len()},
        "variables": variables, "site_dim": "site",
        "sites": [{"id": site_id, "name": trim(&format!("{} series as one pattern", n))}]}, "arrays": arrays});
    let res = write_checked(&file, out);
    scratch.keep = res.is_ok() && c.keep_anomalies;
    res
}

fn upper_first(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map(|f| f.to_uppercase().chain(c).collect())
        .unwrap_or_default()
}
