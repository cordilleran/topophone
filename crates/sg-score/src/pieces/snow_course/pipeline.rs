//! One pipeline for every surface: arrays in (from terrio natively, from terrio-js in the page),
//! winters, trends and the score out. The CLI and the WebAssembly page call only this, so they
//! cannot disagree (the same reason RustGIS routes every surface through one `Session::run`).

use super::score::{self, Score, VoiceInfo};
use super::winters::{Winter, splice, winter_curve, winters};
use serde::Serialize;
use sg_core::cftime::{CivilDate, TimeAxis};
pub use sg_core::snow_course::{Plan, StationMeta, VoiceDef};
use sg_timeseries::{Trend, trend};

/// The data a surface hands in: the CF time axis and one SWE array per station.
pub struct Input<'a> {
    pub time_units: &'a str,
    pub calendar: &'a str,
    pub time_offsets: &'a [f64],
    /// snw[station_index] over time; NaN or CF fill where nothing was measured.
    pub snw: &'a [Vec<f32>],
    pub fill_value: Option<f32>,
    pub stations: &'a [StationMeta],
}

#[derive(Debug, Clone, Serialize)]
pub struct VoiceResult {
    pub id: String,
    pub name: String,
    pub stations: Vec<String>,
    /// Days where a later station overwrote an earlier one in the splice.
    pub splice_overlap_days: usize,
    /// First spring year supplied by each spliced station.
    pub splice_first_years: Vec<Option<i32>>,
    pub winters: Vec<Winter>,
    pub years_with_apr1: usize,
    /// Theil-Sen of April 1 SWE (mm per decade, description only).
    pub trend_mm_per_decade: Option<f64>,
    pub trend: Option<Trend>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Output {
    pub first_date: Option<CivilDate>,
    pub last_date: Option<CivilDate>,
    pub undecodable_times: usize,
    pub voices: Vec<VoiceResult>,
    pub score: Score,
}

/// What shaping makes before any sound: the voices' winters, and the pillow's curves and April 1
/// values over the spec's playback years. A take's shaper reads this.
pub struct Shaped {
    pub first_date: Option<CivilDate>,
    pub last_date: Option<CivilDate>,
    pub undecodable_times: usize,
    pub voices: Vec<VoiceResult>,
    pub infos: Vec<VoiceInfo>,
    pub texture: Vec<(i32, Vec<f32>)>,
    pub pillow_apr1: Vec<(i32, Option<f32>)>,
}

pub fn run(input: &Input<'_>, plan: &Plan) -> Result<Output, String> {
    let sh = shape(input, plan)?;
    let winters_only: Vec<Vec<Winter>> = sh.voices.iter().map(|r| r.winters.clone()).collect();
    let score = score::build(
        &plan.spec,
        score::ScoreInput {
            voices: sh.infos,
            winters: &winters_only,
            texture: &sh.texture,
            pillow_apr1: &sh.pillow_apr1,
        },
    );
    Ok(Output {
        first_date: sh.first_date,
        last_date: sh.last_date,
        undecodable_times: sh.undecodable_times,
        voices: sh.voices,
        score,
    })
}

pub fn shape(input: &Input<'_>, plan: &Plan) -> Result<Shaped, String> {
    plan.spec.validate()?;
    if !(0..=120).contains(&plan.window_days) {
        return Err("window_days must be 0 to 120".into());
    }
    if plan.record_first_year > plan.record_last_year
        || i64::from(plan.record_last_year) - i64::from(plan.record_first_year) >= 2000
    {
        return Err("record years must run forward, under 2000 winters".into());
    }
    if let Some(v) = plan
        .voices
        .iter()
        .find(|v| v.stations.is_empty() || v.stations.len() > 254)
    {
        return Err(format!("voice {} must name 1 to 254 stations", v.id));
    }
    if input
        .snw
        .iter()
        .any(|a| a.len() != input.time_offsets.len())
    {
        return Err("every station array must match the time axis".into());
    }
    let axis = TimeAxis::parse(input.time_units, input.calendar).map_err(|e| e.to_string())?;
    let decoded: Vec<Option<CivilDate>> =
        input.time_offsets.iter().map(|t| axis.decode(*t)).collect();
    let undecodable = decoded.iter().filter(|d| d.is_none()).count();
    if undecodable > 0 {
        return Err(format!("{undecodable} time values could not be decoded"));
    }
    let dates: Vec<CivilDate> = decoded.into_iter().flatten().collect();
    // The winter search is a binary search, so the axis must increase.
    if dates.windows(2).any(|w| w[1] <= w[0]) {
        return Err("time axis is not strictly increasing".into());
    }
    let clean = |v: &Vec<f32>| -> Vec<f32> {
        v.iter()
            .map(|x| {
                if !x.is_finite() || input.fill_value.is_some_and(|f| *x == f) || *x < 0.0 {
                    f32::NAN
                } else {
                    *x
                }
            })
            .collect()
    };
    let by_id = |id: &str| input.stations.iter().find(|s| s.id == id);
    let survey: Vec<(u8, u8)> = plan.survey_days.iter().map(|d| (d.month, d.day)).collect();
    let spec = &plan.spec;
    let mut results = Vec::new();
    let mut infos = Vec::new();
    for v in &plan.voices {
        let metas: Vec<&StationMeta> = v
            .stations
            .iter()
            .map(|id| by_id(id).ok_or_else(|| format!("voice {}: no station {id}", v.id)))
            .collect::<Result<_, _>>()?;
        let arrays: Vec<Vec<f32>> = metas
            .iter()
            .map(|m| {
                input
                    .snw
                    .get(m.index)
                    .map(clean)
                    .ok_or_else(|| format!("station {} has no array", m.id))
            })
            .collect::<Result<_, _>>()?;
        let refs: Vec<&[f32]> = arrays.iter().map(|a| a.as_slice()).collect();
        let (series, overlap) = splice(&dates, &refs);
        let ws = winters(
            axis.calendar,
            &series,
            plan.record_first_year,
            plan.record_last_year,
            plan.window_days,
            &survey,
        );
        let splice_first_years = (0..metas.len())
            .map(|k| {
                series.source.iter().position(|s| *s == k as u8).map(|i| {
                    if dates[i].month >= 10 {
                        dates[i].year + 1
                    } else {
                        dates[i].year
                    }
                })
            })
            .collect();
        let (xs, ys): (Vec<f64>, Vec<f64>) = ws
            .iter()
            .filter_map(|w| w.apr1_swe.map(|s| (w.year as f64, s as f64)))
            .unzip();
        let tr = trend(&xs, &ys);
        // The voice sits at its last (current) station.
        let Some(here) = metas.last() else {
            return Err(format!("voice {} has no station", v.id));
        };
        infos.push(VoiceInfo {
            id: v.id.clone(),
            name: v.name.clone(),
            lon: here.lon,
            lat: here.lat,
            elevation_m: here.elevation_m,
        });
        results.push(VoiceResult {
            id: v.id.clone(),
            name: v.name.clone(),
            stations: v.stations.clone(),
            splice_overlap_days: overlap,
            splice_first_years,
            years_with_apr1: xs.len(),
            trend_mm_per_decade: tr.map(|t| t.slope * 10.0),
            trend: tr,
            winters: ws,
        });
    }
    let mut texture = Vec::new();
    let mut pillow_apr1 = Vec::new();
    if let Some(id) = &plan.texture_station {
        let m = by_id(id).ok_or_else(|| format!("no texture station {id}"))?;
        let arr = clean(
            input
                .snw
                .get(m.index)
                .ok_or("texture station has no array")?,
        );
        let (series, _) = splice(&dates, &[&arr]);
        for y in spec.first_year..=spec.last_year {
            texture.push((y, winter_curve(axis.calendar, &series, y)));
        }
        for w in winters(
            axis.calendar,
            &series,
            spec.first_year,
            spec.last_year,
            plan.window_days,
            &[],
        ) {
            pillow_apr1.push((w.year, w.apr1_swe));
        }
    }
    Ok(Shaped {
        first_date: dates.first().copied(),
        last_date: dates.last().copied(),
        undecodable_times: undecodable,
        voices: results,
        infos,
        texture,
        pillow_apr1,
    })
}
