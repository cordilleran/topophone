//! Shapers: a source's arrays into a step table part. They reuse the pieces' own shaping (the
//! Snow Course winters and pillow, the river's days and usual), so a lifted take reads its data
//! exactly as the piece does.
use super::Part;
use crate::pieces::daily_series;
use crate::pieces::snow_course as sc;
use serde_json::json;
use sg_core::Error;
use sg_core::cftime::{Calendar, CivilDate, TimeAxis, civil, days_between};
use sg_core::daily_series::Usual;
use sg_core::score::{VoiceInfo, f32_dec};
use sg_core::snow_course::{MappingSpec, Plan as SnowPlan};
use sg_core::take::{
    Around, Bucket, BucketBy, BucketStat, Clock, DailyShaper, MAX_STEPS, SnowShaper, TimeShaper,
    offset_suffix,
};
use sg_timeseries::median;
use std::collections::BTreeMap;

/// The Snow Course plan a snow shaper reads through, and its step years: the record years and
/// the clock's playback years together, so a baseline over the record never moves with play.
/// An aligned shaper does not set the clock (its play labels are another shaper's days): it
/// spans its record years.
pub fn snow_plan(x: &SnowShaper, clock: &Clock) -> Result<(SnowPlan, i32, i32), Error> {
    let play = if x.align.is_some() {
        &None
    } else {
        &clock.play
    };
    let (pf, pl) = match play {
        Some([a, b]) => {
            let y = |s: &str, p: &str| {
                s.parse::<i32>().map_err(|_| {
                    Error::invalid(p, "a snow_course shaper steps by spring year: name years")
                })
            };
            (y(a, "take.clock.play[0]")?, y(b, "take.clock.play[1]")?)
        }
        None => (x.record_first_year, x.record_last_year),
    };
    let (lo, hi) = (pf.min(x.record_first_year), pl.max(x.record_last_year));
    let plan = SnowPlan {
        source: Some(x.source.clone()),
        variable: x.variable.clone(),
        time_variable: x.time_variable.clone(),
        voices: x.voices.clone(),
        texture_station: x.texture_station.clone(),
        window_days: x.window_days,
        record_first_year: x.record_first_year,
        record_last_year: x.record_last_year,
        survey_days: x.survey_days.clone(),
        spec: MappingSpec {
            first_year: lo,
            last_year: hi,
            ..Default::default()
        },
    };
    plan.validate()?;
    Ok((plan, lo, hi))
}

/// Fields: `apr1` (mm, as read), `apr1_shown` (the shortest decimal, for the words); step field
/// `pillow_apr1`; curve `pillow` (the texture station's winter, when the shaper names one).
pub fn snow_part(
    x: &SnowShaper,
    sh: sc::Shaped,
    years: (i32, i32),
    sources: BTreeMap<String, String>,
) -> Part {
    let ys: Vec<i32> = (years.0..=years.1).collect();
    let apr1: Vec<Vec<Option<f64>>> = sh
        .voices
        .iter()
        .map(|r| {
            ys.iter()
                .map(|y| {
                    r.winters
                        .iter()
                        .find(|w| w.year == *y)
                        .and_then(|w| w.apr1_swe.map(f64::from))
                })
                .collect()
        })
        .collect();
    let shown = sh
        .voices
        .iter()
        .map(|r| {
            ys.iter()
                .map(|y| {
                    r.winters
                        .iter()
                        .find(|w| w.year == *y)
                        .and_then(|w| w.apr1_swe.map(f32_dec))
                })
                .collect()
        })
        .collect();
    // Per voice and year, one value from each winter: its other survey days, and its peak.
    let per = |f: &dyn Fn(&sc::winters::Winter) -> Option<f32>| -> Vec<Vec<Option<f64>>> {
        sh.voices
            .iter()
            .map(|r| {
                ys.iter()
                    .map(|y| {
                        r.winters
                            .iter()
                            .find(|w| w.year == *y)
                            .and_then(f)
                            .map(f64::from)
                    })
                    .collect()
            })
            .collect()
    };
    let mut voice_fields = BTreeMap::from([
        ("apr1".to_string(), apr1),
        ("apr1_shown".to_string(), shown),
        ("peak".to_string(), per(&|w| w.peak_swe)),
    ]);
    for (k, d) in x.survey_days.iter().enumerate() {
        voice_fields.insert(d.id.clone(), per(&|w| w.days.get(k).copied().flatten()));
    }
    let mut step_fields = BTreeMap::new();
    let mut curves = BTreeMap::new();
    // Always present (empty without a texture station), as the piece's block always is.
    step_fields.insert(
        "pillow_apr1".to_string(),
        ys.iter()
            .map(|y| {
                sh.pillow_apr1
                    .iter()
                    .find(|(a, _)| a == y)
                    .and_then(|(_, v)| v.map(f32_dec))
            })
            .collect(),
    );
    if x.texture_station.is_some() {
        curves.insert(
            "pillow".to_string(),
            ys.iter()
                .map(|y| {
                    sh.texture
                        .iter()
                        .find(|(a, _)| a == y)
                        .map(|(_, c)| c.clone())
                })
                .collect(),
        );
    }
    let mut piece = serde_json::Map::new();
    piece.insert("first_year".into(), json!(years.0));
    piece.insert("last_year".into(), json!(years.1));
    Part {
        id: x.id.clone(),
        plan_kind: "snow_course/1",
        labels: ys.iter().map(|y| y.to_string()).collect(),
        voices: sh
            .infos
            .iter()
            .map(|v| VoiceInfo {
                id: v.id.clone(),
                name: v.name.clone(),
                lon: Some(v.lon),
                lat: Some(v.lat),
                elevation_m: Some(v.elevation_m),
            })
            .collect(),
        voice_fields,
        step_fields,
        curves,
        value_words: "April 1 snow water equivalent, millimetres".into(),
        summary_words: "the median course's share of its usual April 1 snow".into(),
        voice_noun: "course".into(),
        piece,
        sources,
    }
}

/// The daily-series plan a river shaper reads through (its spec is not used: sound is the
/// take's).
pub fn daily_plan(x: &DailyShaper) -> daily_series::DailyPlan {
    daily_series::DailyPlan {
        source: x.source.clone(),
        variable: x.variable.clone(),
        time_variable: x.time_variable.clone(),
        gauges: x.gauges.clone(),
        year: x.year,
        start_month: x.start_month,
        min_valid: x.min_valid,
        usual: x.usual,
        spec: Default::default(),
    }
}

/// Fields: `value` (a valid day's value, else empty) and `usual` (the day's usual, by the
/// shaper's rule, where the day has a value).
pub fn daily_part(
    x: &DailyShaper,
    inp: &daily_series::Input<'_>,
    sources: BTreeMap<String, String>,
) -> Result<Part, Error> {
    let plan = daily_plan(x);
    plan.validate()?;
    let d = daily_series::shape(inp, &plan)?;
    let ok = |v: f64| v.is_finite() && x.min_valid.is_none_or(|lo| v >= lo);
    let ng = x.gauges.len();
    let mut value = vec![Vec::with_capacity(d.days.len()); ng];
    for (_, slot) in &d.days {
        for (g, row) in value.iter_mut().enumerate() {
            row.push(slot.map(|i| inp.values[g][i]).filter(|v| ok(*v)));
        }
    }
    let year_median: Vec<Option<f64>> = value
        .iter()
        .map(|r| median(&r.iter().flatten().copied().collect::<Vec<_>>()))
        .collect();
    let usual: Vec<Vec<Option<f64>>> = (0..ng)
        .map(|g| {
            d.days
                .iter()
                .enumerate()
                .map(|(b, (day, _))| {
                    value[g][b]?;
                    match x.usual {
                        Usual::Year => year_median[g],
                        Usual::RecordDay => d.usual_day[g].get(&(day.month, day.day)).copied(),
                    }
                })
                .collect()
        })
        .collect();
    let mut piece = serde_json::Map::new();
    piece.insert("year".into(), json!(x.year));
    piece.insert("start_month".into(), json!(x.start_month));
    piece.insert("usual".into(), json!(x.usual));
    piece.insert(
        "usual_years".into(),
        json!((!d.complete.is_empty()).then(|| [d.complete[0], d.complete[d.complete.len() - 1]])),
    );
    piece.insert(
        "usual_n".into(),
        json!((!d.complete.is_empty()).then_some(d.complete.len())),
    );
    Ok(Part {
        id: x.id.clone(),
        plan_kind: "daily_series/1",
        labels: d
            .days
            .iter()
            .map(|(c, _)| c.to_string().chars().take(10).collect())
            .collect(),
        voices: inp
            .sites
            .iter()
            .map(|s| VoiceInfo {
                id: s.id.clone(),
                name: s.name.clone(),
                lon: s.lon,
                lat: s.lat,
                elevation_m: s.elevation_m,
            })
            .collect(),
        voice_fields: BTreeMap::from([("value".to_string(), value), ("usual".to_string(), usual)]),
        step_fields: BTreeMap::new(),
        curves: BTreeMap::new(),
        value_words: match inp.units {
            Some(u) if !u.is_empty() => format!("daily value, {u}"),
            _ => "daily value".into(),
        },
        summary_words: match x.usual {
            Usual::Year => "the median gauge's share of its usual flow this year".into(),
            Usual::RecordDay => "the median gauge's share of its usual flow for the day".into(),
        },
        voice_noun: "gauge".into(),
        piece,
        sources,
    })
}

/// One variable's values by site over the source's time axis, with its units.
pub type Column = (Vec<Vec<f64>>, Option<String>);

/// The unit every field of a shaper shares, if they share one. Fields in different units get
/// words with no unit rather than the first field's unit for all of them (0.3: "two units in one
/// take"); each field's own unit is in its source.
pub(crate) fn shared_unit(data: &[Column]) -> Option<&str> {
    let first = data.first()?.1.as_deref()?;
    data.iter()
        .all(|d| d.1.as_deref() == Some(first))
        .then_some(first)
}

/// A whole number of minutes, or none.
fn whole_minutes(seconds: f64) -> Option<i64> {
    let m = (seconds / 60.0).round();
    ((m * 60.0 - seconds).abs() < 1e-3).then_some(m as i64)
}

/// Fields: one per `fields` entry. Step fields: `hour` (the label's time of day) and
/// `elapsed_hours` (since the first step). Steps lie on a grid from the first source time in the
/// window; a stamp the source lacks is a step with no values, and a stamp off the grid is refused.
pub fn time_part(
    x: &TimeShaper,
    inp: &daily_series::Input<'_>,
    data: &[Column],
    sources: BTreeMap<String, String>,
) -> Result<Part, Error> {
    if let Some(b) = &x.bucket {
        return bucket_part(x, b, inp, data, sources);
    }
    let bad = |p: &str, m: String| Error::invalid(p, m);
    let axis = TimeAxis::parse(inp.time_units, inp.calendar).map_err(|e| bad("time", e.0))?;
    let suffix = offset_suffix(x.utc_offset_minutes);
    let shift = f64::from(x.utc_offset_minutes) * 60.0 / axis.unit_seconds;
    let civil = |t: f64| -> Result<CivilDate, Error> {
        axis.decode(t + shift)
            .ok_or_else(|| bad("time", "a time step is not a number".into()))
    };
    // Never `Display`: it drops the time at midnight.
    let label = |c: CivilDate| {
        let m = (c.seconds + 30) / 60;
        format!(
            "{:04}-{:02}-{:02}T{:02}:{:02}{suffix}",
            c.year,
            c.month,
            c.day,
            m / 60,
            m % 60
        )
    };
    let t = inp.time_offsets;
    if t.windows(2)
        .any(|w| !matches!(w[0].partial_cmp(&w[1]), Some(std::cmp::Ordering::Less)))
    {
        return Err(bad(
            "time",
            "the time axis is not strictly increasing".into(),
        ));
    }
    let mut kept: Vec<usize> = Vec::new();
    for (i, v) in t.iter().enumerate() {
        let c = civil(*v)?;
        if whole_minutes(f64::from(c.seconds)).is_none() {
            return Err(bad("time", "a time step is not on a whole minute".into()));
        }
        let l = label(c);
        if x.from.as_ref().is_none_or(|a| l >= *a) && x.to.as_ref().is_none_or(|b| l <= *b) {
            kept.push(i);
        }
    }
    let (Some(&i0), Some(&i1)) = (kept.first(), kept.last()) else {
        return Err(bad(
            "take.shapers.from",
            "no time steps fall between from and to".into(),
        ));
    };
    let minutes = |i: usize| whole_minutes((t[i] - t[i0]) * axis.unit_seconds);
    let step = i64::from(x.step_minutes);
    let span =
        minutes(i1).ok_or_else(|| bad("time", "a time step is not on a whole minute".into()))?;
    let n = span / step + 1;
    if n > MAX_STEPS {
        return Err(bad(
            "take.shapers",
            format!("{n} steps; the limit is {MAX_STEPS}: set from and to"),
        ));
    }
    let mut at = vec![None; n as usize];
    for &i in &kept {
        let m = minutes(i).filter(|m| m % step == 0).ok_or_else(|| {
            bad(
                "time",
                format!(
                    "the step at {} falls between grid steps of {step} minutes from {}; set step_minutes to the source's spacing",
                    civil(t[i]).map(label).unwrap_or_default(),
                    civil(t[i0]).map(label).unwrap_or_default()
                ),
            )
        })?;
        at[(m / step) as usize] = Some(i);
    }
    let mut labels = Vec::with_capacity(at.len());
    let mut hour = Vec::with_capacity(at.len());
    for k in 0..at.len() {
        let c = civil(t[i0] + (k as i64 * step * 60) as f64 / axis.unit_seconds)?;
        hour.push(Some(f64::from((c.seconds + 30) / 60) / 60.0));
        labels.push(label(c));
    }
    let voice_fields = x
        .fields
        .iter()
        .zip(data)
        .map(|(f, (rows, _))| {
            let pick = |r: &Vec<f64>| -> Vec<Option<f64>> {
                at.iter()
                    .map(|a| a.and_then(|i| r.get(i).copied()).filter(|v| v.is_finite()))
                    .collect()
            };
            (f.id.clone(), rows.iter().map(pick).collect())
        })
        .collect();
    let elapsed = (0..at.len())
        .map(|k| Some((k as i64 * step) as f64 / 60.0))
        .collect();
    let mut piece = serde_json::Map::new();
    piece.insert("step_minutes".into(), json!(x.step_minutes));
    Ok(Part {
        id: x.id.clone(),
        plan_kind: "time_series/1",
        labels,
        voices: inp
            .sites
            .iter()
            .map(|s| VoiceInfo {
                id: s.id.clone(),
                name: s.name.clone(),
                lon: s.lon,
                lat: s.lat,
                elevation_m: s.elevation_m,
            })
            .collect(),
        voice_fields,
        step_fields: BTreeMap::from([
            ("hour".to_string(), hour),
            ("elapsed_hours".to_string(), elapsed),
        ]),
        curves: BTreeMap::new(),
        value_words: match shared_unit(data) {
            Some(u) if !u.is_empty() => format!("value at the time step, {u}"),
            _ => "value at the time step".into(),
        },
        summary_words: "the median site's value".into(),
        voice_noun: "site".into(),
        piece,
        sources,
    })
}

/// Days since Monday 2000-01-03, so a week is a division by 7.
const MONDAY: &str = "days since 2000-01-03";

/// Which period a date is in, as a number that rises by one a period.
fn period(b: &Bucket, c: CivilDate) -> Result<i64, Error> {
    let cal = Calendar::Standard;
    let day = || -> Result<i64, Error> {
        let monday = civil(cal, 2000, 1, 3).map_err(|e| Error::invalid("time", e.0))?;
        Ok(days_between(cal, c, monday))
    };
    Ok(match b.by {
        BucketBy::Day => day()?,
        BucketBy::Week => day()?.div_euclid(7),
        BucketBy::Month => i64::from(c.year) * 12 + i64::from(c.month) - 1,
        BucketBy::Year => {
            let m0 = b.year_start_month.unwrap_or(1);
            i64::from(c.year) + i64::from(m0 != 1 && c.month >= m0)
        }
    })
}

/// The centre of a window of days in period `k`'s year: a year from October holds October to
/// December of the year before it.
fn centre(b: &Bucket, w: &Around, k: i64) -> Result<CivilDate, Error> {
    let m0 = b.year_start_month.unwrap_or(1);
    let y = if m0 != 1 && w.month >= m0 { k - 1 } else { k };
    civil(Calendar::Standard, y as i32, w.month, w.day)
        .map_err(|e| Error::invalid("take.shapers.bucket.around", e.0))
}

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

/// The window in words (a choice, never a value), or nothing for the whole period.
fn window_words(b: &Bucket) -> String {
    match &b.around {
        None => String::new(),
        Some(w) => {
            let on = format!(
                "{} {}",
                w.day,
                MONTHS[usize::from(w.month.clamp(1, 12)) - 1]
            );
            if w.days == 0 {
                format!(", on {on}")
            } else {
                let s = if w.days == 1 { "" } else { "s" };
                format!(", within {} day{s} of {on}", w.days)
            }
        }
    }
}

fn period_label(b: &Bucket, k: i64) -> Result<String, Error> {
    let on = |days: i64| -> Result<String, Error> {
        let axis = TimeAxis::parse(MONDAY, "standard").map_err(|e| Error::invalid("time", e.0))?;
        let c = axis
            .decode(days as f64)
            .ok_or_else(|| Error::invalid("time", "a period is not a date"))?;
        Ok(format!("{:04}-{:02}-{:02}", c.year, c.month, c.day))
    };
    match b.by {
        BucketBy::Day => on(k),
        BucketBy::Week => on(k * 7),
        BucketBy::Month => Ok(format!(
            "{:04}-{:02}",
            k.div_euclid(12),
            k.rem_euclid(12) + 1
        )),
        BucketBy::Year => Ok(format!("{k:04}")),
    }
}

fn date_named(s: &str, path: &str) -> Result<CivilDate, Error> {
    let n = |r: std::ops::Range<usize>| s.get(r).and_then(|x| x.parse::<i32>().ok());
    match (n(0..4), n(5..7), n(8..10)) {
        (Some(y), Some(m), Some(d)) => {
            civil(Calendar::Standard, y, m as u8, d as u8).map_err(|e| Error::invalid(path, e.0))
        }
        _ => Err(Error::invalid(path, "a date, like 2026-10-16")),
    }
}

fn period_stat(stat: BucketStat, v: &[f64]) -> f64 {
    match stat {
        BucketStat::Mean => v.iter().sum::<f64>() / v.len() as f64,
        BucketStat::Sum => v.iter().sum(),
        BucketStat::Lowest => v.iter().copied().fold(f64::INFINITY, f64::min),
        BucketStat::Highest => v.iter().copied().fold(f64::NEG_INFINITY, f64::max),
        BucketStat::Last => v[v.len() - 1],
        BucketStat::Median => {
            let mut s = v.to_vec();
            s.sort_by(f64::total_cmp);
            let m = s.len() / 2;
            if s.len().is_multiple_of(2) {
                (s[m - 1] + s[m]) / 2.0
            } else {
                s[m]
            }
        }
    }
}

/// Steps by calendar period. Fields: one per `fields` entry (its `stat` over the period's values)
/// and, for each, `<id>_n`, how many values the period had: 0 where it had none. A period with
/// fewer than `min_count` is a step with no value; its count still shows.
fn bucket_part(
    x: &TimeShaper,
    b: &Bucket,
    inp: &daily_series::Input<'_>,
    data: &[Column],
    sources: BTreeMap<String, String>,
) -> Result<Part, Error> {
    let bad = |p: &str, m: String| Error::invalid(p, m);
    let axis = TimeAxis::parse(inp.time_units, inp.calendar).map_err(|e| bad("time", e.0))?;
    if !matches!(
        axis.calendar,
        Calendar::Standard | Calendar::ProlepticGregorian
    ) {
        return Err(bad("time", "a bucket needs the standard calendar".into()));
    }
    let t = inp.time_offsets;
    if t.windows(2)
        .any(|w| !matches!(w[0].partial_cmp(&w[1]), Some(std::cmp::Ordering::Less)))
    {
        return Err(bad(
            "time",
            "the time axis is not strictly increasing".into(),
        ));
    }
    let shift = f64::from(x.utc_offset_minutes) * 60.0 / axis.unit_seconds;
    // Each row between from and to, with its period. With a window of days, only the rows
    // within it enter a statistic; the others still set the steps, so the labels are the year's.
    let mut at: Vec<(usize, i64)> = Vec::new();
    let mut inside: Vec<bool> = Vec::new();
    for (i, v) in t.iter().enumerate() {
        let c = axis
            .decode(v + shift)
            .ok_or_else(|| bad("time", "a time step is not a date".into()))?;
        let l = format!("{:04}-{:02}-{:02}", c.year, c.month, c.day);
        if x.from.as_ref().is_none_or(|a| l >= *a) && x.to.as_ref().is_none_or(|z| l <= *z) {
            let k = period(b, c)?;
            inside.push(match &b.around {
                Some(w) => {
                    days_between(Calendar::Standard, c, centre(b, w, k)?).abs() <= i64::from(w.days)
                }
                None => true,
            });
            at.push((i, k));
        }
    }
    let end = |s: &Option<String>, k: &str, seen: Option<&(usize, i64)>| match s {
        Some(s) => period(b, date_named(s, &format!("take.shapers.{k}"))?),
        None => seen.map(|r| r.1).ok_or_else(|| {
            bad(
                "take.shapers.from",
                "no time steps fall between from and to".into(),
            )
        }),
    };
    if at.is_empty() {
        return Err(bad(
            "take.shapers.from",
            "no time steps fall between from and to".into(),
        ));
    }
    let (k0, k1) = (
        end(&x.from, "from", at.first())?,
        end(&x.to, "to", at.last())?,
    );
    let n = k1 - k0 + 1;
    if !(1..=MAX_STEPS).contains(&n) {
        return Err(bad(
            "take.shapers",
            format!("{n} steps; the limit is {MAX_STEPS}: set from and to, or a longer bucket"),
        ));
    }
    let labels = (k0..=k1)
        .map(|k| period_label(b, k))
        .collect::<Result<Vec<_>, _>>()?;
    let mut voice_fields = BTreeMap::new();
    for (f, (rows, _)) in x.fields.iter().zip(data) {
        let stat = f
            .stat
            .ok_or_else(|| bad("take.shapers.fields", "a field has no stat".into()))?;
        let least = f.min_count.unwrap_or(1) as usize;
        let (mut vals, mut counts) = (Vec::new(), Vec::new());
        for r in rows {
            let mut got: Vec<Vec<f64>> = vec![Vec::new(); n as usize];
            for ((i, k), _) in at.iter().zip(&inside).filter(|(_, x)| **x) {
                if let Some(v) = r.get(*i).filter(|v| v.is_finite()) {
                    got[(k - k0) as usize].push(*v);
                }
            }
            vals.push(
                got.iter()
                    .map(|v| (!v.is_empty() && v.len() >= least).then(|| period_stat(stat, v)))
                    .collect::<Vec<Option<f64>>>(),
            );
            counts.push(got.iter().map(|v| Some(v.len() as f64)).collect());
        }
        voice_fields.insert(f.id.clone(), vals);
        voice_fields.insert(format!("{}_n", f.id), counts);
    }
    let noun = match b.by {
        BucketBy::Day => "day",
        BucketBy::Week => "week",
        BucketBy::Month => "month",
        BucketBy::Year => "year",
    };
    let word = |s: Option<BucketStat>| match s {
        Some(BucketStat::Sum) => "sum",
        Some(BucketStat::Lowest) => "lowest value",
        Some(BucketStat::Highest) => "highest value",
        Some(BucketStat::Last) => "last value",
        Some(BucketStat::Median) => "median",
        _ => "mean",
    };
    // Each field's own statistic: fields that share one are named once, as before; otherwise each
    // is named with its field (the first field's statistic was said for all of them).
    let first = word(x.fields.first().and_then(|f| f.stat));
    let stat = if x.fields.iter().all(|f| word(f.stat) == first) {
        format!("{first} of the {noun}{}", window_words(b))
    } else {
        let each: Vec<String> = x
            .fields
            .iter()
            .map(|f| format!("{} of {}", word(f.stat), f.id))
            .collect();
        format!("the {noun}'s {}{}", each.join(" and "), window_words(b))
    };
    let mut piece = serde_json::Map::new();
    piece.insert("bucket".into(), json!(noun));
    if let Some(m) = b.year_start_month {
        piece.insert("year_start_month".into(), json!(m));
    }
    Ok(Part {
        id: x.id.clone(),
        plan_kind: "time_series/1",
        labels,
        voices: inp
            .sites
            .iter()
            .map(|s| VoiceInfo {
                id: s.id.clone(),
                name: s.name.clone(),
                lon: s.lon,
                lat: s.lat,
                elevation_m: s.elevation_m,
            })
            .collect(),
        voice_fields,
        step_fields: BTreeMap::new(),
        curves: BTreeMap::new(),
        value_words: match shared_unit(data) {
            Some(u) if !u.is_empty() => format!("{stat}, {u}"),
            _ => stat,
        },
        summary_words: "the median site's value".into(),
        voice_noun: "site".into(),
        piece,
        sources,
    })
}
