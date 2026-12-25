//! `daily_series/1`: one water year of a daily series (river flow, stage), one voice per gauge.
//! Each day is a step; a gauge's value sets pitch and weight within that gauge's own year, and a
//! missing day is a rest. Coverage per step is the number of gauges with a value.
use crate::util::{degree_midi, ranks};
use sg_core::Error;
use sg_core::cftime::{Calendar, CivilDate, TimeAxis, civil, days_in_month};
pub use sg_core::daily_series::Plan as DailyPlan;
use sg_core::daily_series::{Plan, Usual};
use sg_core::score::{Bar, Note, SCHEMA, Score, VoiceInfo};
use sg_core::source::Site;
use sg_timeseries::median;
use std::collections::BTreeMap;

pub struct Input<'a> {
    pub time_units: &'a str,
    pub calendar: &'a str,
    pub time_offsets: &'a [f64],
    /// One array per plan gauge, in plan order, over the time axis.
    pub values: Vec<Vec<f64>>,
    pub sites: Vec<&'a Site>,
    /// The variable's units, for the words ("m3/s").
    pub units: Option<&'a str>,
}

pub fn build(
    inp: &Input<'_>,
    plan: &Plan,
    sources: BTreeMap<String, String>,
) -> Result<Score, Error> {
    plan.validate()?;
    let Days {
        days,
        complete,
        usual_day,
    } = shape(inp, plan)?;
    let m = plan.start_month;
    let idx: Vec<usize> = days.iter().filter_map(|(_, i)| *i).collect();
    let ok = |x: f64| x.is_finite() && plan.min_valid.is_none_or(|lo| x >= lo);
    let s = &plan.spec;
    let ng = plan.gauges.len();
    let place = |x: f64| {
        if s.log_scale {
            x.max(f64::MIN_POSITIVE).ln()
        } else {
            x
        }
    };
    // Per gauge: the year's valid values, their range on the chosen scale, and the median.
    let mut lo = vec![f64::NAN; ng];
    let mut hi = vec![f64::NAN; ng];
    let mut baselines = vec![None; ng];
    for g in 0..ng {
        let year: Vec<f64> = idx
            .iter()
            .map(|i| inp.values[g][*i])
            .filter(|x| ok(*x))
            .collect();
        if s.log_scale && year.iter().any(|x| *x <= 0.0) {
            return Err(Error::invalid(
                "plan.spec.log_scale",
                format!(
                    "gauge {} has values at or below 0; use log_scale false",
                    plan.gauges[g]
                ),
            ));
        }
        lo[g] = year.iter().map(|x| place(*x)).fold(f64::INFINITY, f64::min);
        hi[g] = year
            .iter()
            .map(|x| place(*x))
            .fold(f64::NEG_INFINITY, f64::max);
        baselines[g] = median(&year);
    }
    // Pan follows longitude: a gauge with no place cannot be panned, and is refused, not placed.
    let lons = inp
        .sites
        .iter()
        .map(|x| x.lon)
        .collect::<Option<Vec<_>>>()
        .ok_or_else(|| {
            Error::invalid(
                "source.sites",
                "a gauge has no longitude; this piece pans by place",
            )
        })?;
    let lon_rank = ranks(&lons);
    let pan: Vec<f64> = (0..ng)
        .map(|g| {
            if ng > 1 {
                s.pan_width * (2.0 * lon_rank[g] as f64 / (ng - 1) as f64 - 1.0)
            } else {
                0.0
            }
        })
        .collect();
    let mut bars = Vec::with_capacity(days.len());
    let mut notes = Vec::new();
    // What makes the sound: each value's place within its gauge's year (0 to 1), per bar.
    let mut placed: Vec<Vec<Option<f64>>> = Vec::with_capacity(days.len());
    let mut usual_by_bar: Vec<Vec<Option<f64>>> = Vec::with_capacity(days.len());
    for (b, (day, slot)) in days.iter().enumerate() {
        let t0 = s.lead_in_seconds + b as f64 * s.step_seconds;
        let mut values = vec![None; ng];
        let mut shares = Vec::new();
        let mut placed_bar = vec![None; ng];
        let mut usual_bar = vec![None; ng];
        for g in 0..ng {
            let Some(i) = slot else { continue };
            let x = inp.values[g][*i];
            if !ok(x) {
                continue;
            }
            values[g] = Some(x);
            let usual = match plan.usual {
                Usual::Year => baselines[g],
                Usual::RecordDay => usual_day[g].get(&(day.month, day.day)).copied(),
            };
            usual_bar[g] = usual;
            if let Some(bl) = usual.filter(|bl| *bl > 0.0) {
                let r = x / bl;
                if r.is_finite() {
                    shares.push(r);
                }
            }
            let span = hi[g] - lo[g];
            if !span.is_finite() {
                return Err(Error::invalid(
                    "arrays",
                    format!(
                        "gauge {}: the year's range is too wide to place values",
                        plan.gauges[g]
                    ),
                ));
            }
            // Rounded to 9 places: ln can differ in the last bit between x86_64 and wasm32, and
            // a score must be the same on every target (as the cast check).
            let norm = if span > 0.0 {
                ((place(x) - lo[g]) / span).clamp(0.0, 1.0)
            } else {
                0.5
            };
            let norm = (norm * 1e9).round() / 1e9;
            placed_bar[g] = Some(norm);
            let deg = g * s.voice_spacing_degrees as usize
                + (norm * s.span_degrees as f64).round() as usize;
            notes.push(Note {
                t: t0 + g as f64 * s.step_seconds / (ng as f64 * 4.0),
                dur: s.step_seconds * s.note_ring_steps,
                midi: degree_midi(s.root_midi, &s.scale, deg),
                vel: s.velocity[0] + (s.velocity[1] - s.velocity[0]) * norm,
                pan: pan[g],
                voice: g,
                bar: b,
                kind: "flow".into(),
                gain: None,
                attack: None,
                levels: None,
                chord: None,
                track: None,
                bright: None,
            });
        }
        bars.push(Bar {
            index: b,
            label: day.to_string().chars().take(10).collect(),
            t: t0,
            dur: s.step_seconds,
            coverage: values.iter().flatten().count(),
            values,
            summary: median(&shares),
        });
        placed.push(placed_bar);
        usual_by_bar.push(usual_bar);
    }
    notes.sort_by(|a, b| a.t.total_cmp(&b.t));
    let last = notes.iter().map(|n| n.t + n.dur).fold(0.0, f64::max);
    let duration = (s.lead_in_seconds + bars.len() as f64 * s.step_seconds).max(last) + 3.0;
    Ok(Score {
        schema: SCHEMA,
        plan_kind: "daily_series/1",
        value_words: match inp.units {
            Some(u) if !u.is_empty() => format!("daily value, {u}"),
            _ => "daily value".into(),
        },
        summary_words: match plan.usual {
            Usual::Year => "the median gauge's share of its usual flow this year".into(),
            Usual::RecordDay => "the median gauge's share of its usual flow for the day".into(),
        },
        voice_noun: "gauge".into(),
        voices: inp
            .sites
            .iter()
            .map(|x| VoiceInfo {
                id: x.id.clone(),
                name: x.name.clone(),
                lon: x.lon,
                lat: x.lat,
                elevation_m: x.elevation_m,
            })
            .collect(),
        baselines,
        lead_in_seconds: s.lead_in_seconds,
        duration,
        bars,
        notes,
        drone: vec![],
        texture: vec![],
        hits: vec![],
        sources,
        engine_version: env!("CARGO_PKG_VERSION"),
        piece: serde_json::json!({ "spec": s, "year": plan.year, "start_month": m,
            "usual": plan.usual,
            "usual_years": (!complete.is_empty()).then(|| [complete[0], complete[complete.len() - 1]]),
            "usual_n": (!complete.is_empty()).then_some(complete.len()),
            "usual_by_bar": usual_by_bar, "placed": placed }),
        tracks: vec![],
        bar_voices: None,
        mix: None,
    })
}

/// The water years (named by the year they end) with a time step on every one of their days
/// (a year with a missing day is not complete). Two steps on one day anywhere in the
/// record are refused, since the usual takes one value per day.
fn complete_water_years(cal: Calendar, dates: &[CivilDate], m: u8) -> Result<Vec<i32>, Error> {
    let wy = |d: &CivilDate| {
        if m == 1 || d.month < m {
            d.year
        } else {
            d.year + 1
        }
    };
    let mut seen: BTreeMap<i32, std::collections::BTreeSet<(u8, u8)>> = BTreeMap::new();
    for d in dates {
        if !seen.entry(wy(d)).or_default().insert((d.month, d.day)) {
            return Err(Error::invalid(
                "time",
                "two time steps fall on one day: the record-day usual takes one value per day",
            ));
        }
    }
    let days_in = |y: i32| -> usize {
        (0..12)
            .map(|k| {
                let mo = (m - 1 + k) % 12 + 1;
                let yr = if m == 1 || mo >= m {
                    y - i32::from(m != 1)
                } else {
                    y
                };
                usize::from(days_in_month(cal, i64::from(yr), mo))
            })
            .sum()
    };
    Ok(seen
        .into_iter()
        .filter(|(y, d)| d.len() == days_in(*y))
        .map(|(y, _)| y)
        .collect())
}

/// The days of the plan's water year (each with its time step, None where the record has none),
/// the complete water years, and the record-day usual per gauge. Shared by the piece and a
/// take's `daily_series` shaper.
pub struct Days {
    pub days: Vec<(CivilDate, Option<usize>)>,
    pub complete: Vec<i32>,
    pub usual_day: Vec<BTreeMap<(u8, u8), f64>>,
}

pub fn shape(inp: &Input<'_>, plan: &Plan) -> Result<Days, Error> {
    let n = inp.time_offsets.len();
    if inp.values.len() != plan.gauges.len() || inp.values.iter().any(|v| v.len() != n) {
        return Err(Error::invalid(
            "arrays",
            "every gauge array must match the time axis",
        ));
    }
    let axis = TimeAxis::parse(inp.time_units, inp.calendar)
        .map_err(|e| Error::invalid("time", e.to_string()))?;
    let dates: Vec<CivilDate> = inp
        .time_offsets
        .iter()
        .map(|t| axis.decode(*t))
        .collect::<Option<_>>()
        .ok_or_else(|| Error::invalid("time", "a time value could not be decoded"))?;
    if dates.windows(2).any(|w| w[1] <= w[0]) {
        return Err(Error::invalid(
            "time",
            "the time axis is not strictly increasing",
        ));
    }
    let m = plan.start_month;
    let start_year = if m == 1 { plan.year } else { plan.year - 1 };
    let start = civil(axis.calendar, start_year, m, 1)
        .map_err(|e| Error::invalid("plan.year", e.to_string()))?;
    let end = civil(axis.calendar, start_year + 1, m, 1)
        .map_err(|e| Error::invalid("plan.year", e.to_string()))?;
    // One bar per calendar day of the water year, found by date: a day with no time step is a
    // bar with no values (a rest), never skipped (gaps stay gaps).
    let mut by_day: BTreeMap<(i32, u8, u8), usize> = BTreeMap::new();
    for (i, d) in dates.iter().enumerate() {
        if *d >= start && *d < end && by_day.insert((d.year, d.month, d.day), i).is_some() {
            return Err(Error::invalid(
                "time",
                "two time steps fall on one day: daily_series/1 takes one value per day",
            ));
        }
    }
    if by_day.is_empty() {
        return Err(Error::invalid(
            "plan.year",
            "no time steps fall in that water year",
        ));
    }
    let mut days: Vec<(CivilDate, Option<usize>)> = Vec::new();
    let (mut y, mut mo, mut d) = (start.year, start.month, start.day);
    while (y, mo, d) < (end.year, end.month, end.day) {
        let c =
            civil(axis.calendar, y, mo, d).map_err(|e| Error::invalid("time", e.to_string()))?;
        days.push((c, by_day.get(&(y, mo, d)).copied()));
        d += 1;
        if d > days_in_month(axis.calendar, y as i64, mo) {
            d = 1;
            mo += 1;
            if mo > 12 {
                mo = 1;
                y += 1;
            }
        }
    }
    let ok = |x: f64| x.is_finite() && plan.min_valid.is_none_or(|lo| x >= lo);
    let ng = plan.gauges.len();
    // The record-day usual: per gauge, per calendar day, the median over the water years
    // the record holds from their first day to their last.
    let complete = if plan.usual == Usual::RecordDay {
        complete_water_years(axis.calendar, &dates, m)?
    } else {
        vec![]
    };
    let usual_day: Vec<BTreeMap<(u8, u8), f64>> = if plan.usual == Usual::RecordDay {
        if complete.is_empty() {
            return Err(Error::invalid(
                "plan.usual",
                "the record holds no complete water year to take a usual from",
            ));
        }
        (0..ng)
            .map(|g| {
                let mut by: BTreeMap<(u8, u8), Vec<f64>> = BTreeMap::new();
                for (i, d) in dates.iter().enumerate() {
                    let wy = if m == 1 || d.month < m {
                        d.year
                    } else {
                        d.year + 1
                    };
                    let x = inp.values[g][i];
                    if complete.binary_search(&wy).is_ok() && ok(x) {
                        by.entry((d.month, d.day)).or_default().push(x);
                    }
                }
                by.into_iter()
                    .filter_map(|(k, v)| median(&v).map(|x| (k, x)))
                    .collect()
            })
            .collect()
    } else {
        vec![]
    };
    Ok(Days {
        days,
        complete,
        usual_day,
    })
}
