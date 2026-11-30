//! Shapers: a source's arrays into a step table part. They reuse the pieces' own shaping (the
//! Snow Course winters and pillow, the river's days and usual), so a lifted take reads its data
//! exactly as the piece does.
use super::Part;
use crate::pieces::daily_series;
use crate::pieces::snow_course as sc;
use serde_json::json;
use sg_core::Error;
use sg_core::daily_series::Usual;
use sg_core::score::{VoiceInfo, f32_dec};
use sg_core::snow_course::{MappingSpec, Plan as SnowPlan};
use sg_core::take::{Clock, DailyShaper, SnowShaper};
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
                lon: v.lon,
                lat: v.lat,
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
