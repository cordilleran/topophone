//! The Intake/EDA views (interface spec, I1b): coverage by water year and status runs over the
//! whole record, distributions over the whole record, and the series and before/after views over
//! the plan's window. Each is compiled here to Vega-Lite from structs (no expression built from
//! data, finite domains, at most `MAX_MARKS` marks) with a two-tier text alternative and a table
//! capped at `MAX_TABLE_ROWS`. In blind mode the value views carry no Vega-Lite and no table.
use crate::chart::{Compiled, MAX_MARKS, Table, TextAlt, compile};
use crate::pieces;
use serde_json::{Value, json};
use sg_core::Error;
use sg_core::cftime::{Calendar, CivilDate, days_in_month};
use sg_core::chart::{ChartKind, ChartSpec, DataRef, SCHEMA as CHART_SCHEMA};
use sg_core::score::{Disclosure, Score};
use sg_timeseries::{median, quantiles};

pub const MAX_TABLE_ROWS: usize = 400;
const BG: &str = "#0c1822";
const LABEL: &str = "#a9b8c2";
const INK: &str = "#c9d6de";
const BLUE: &str = "#7fb2d6";
const MEDIAN: &str = "#e9f1f5";

/// Status colours for the gap strip: measured, then flag codes 1, 2, 3 (validated with the
/// dataviz palette check on the page background, 11-28). Missing is drawn as nothing.
const STATUS: [&str; 4] = ["#338ced", "#00a888", "#e76624", "#9887ef"];

/// Flag codes `[site][step]` (0: none), and each code's meaning.
pub type Flags = (Vec<Vec<u8>>, Vec<(u8, String)>);

/// A source variable over its whole record, as the views read it.
#[derive(Debug, Clone)]
pub struct Record {
    pub source: String,
    pub variable: String,
    pub units: String,
    pub noun: String,
    pub names: Vec<String>,
    pub dates: Vec<CivilDate>,
    /// `values[site][step]`; None is nothing measured (NaN, fill, below `valid_min`).
    pub values: Vec<Vec<Option<f64>>>,
    /// Flag codes per site and step (0: none), with their meanings by code.
    pub flags: Option<Flags>,
    /// Dates can go on a temporal axis (a standard calendar).
    pub standard_calendar: bool,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct View {
    pub id: &'static str,
    pub title: String,
    /// "source" (whole record) or "score" (the plan's window).
    pub data: &'static str,
    /// The view moves with the clock and a click seeks.
    pub linked: bool,
    pub compiled: Compiled,
}

fn plural(noun: &str, n: usize) -> String {
    if n == 1 {
        noun.to_string()
    } else {
        format!("{noun}s")
    }
}

fn num(x: f64) -> String {
    if x.abs() >= 100.0 || x.fract() == 0.0 {
        format!("{}", x.round() as i64)
    } else if x.abs() >= 10.0 {
        format!("{x:.1}")
    } else {
        format!("{x:.2}")
    }
}

fn base(title: &str) -> Value {
    json!({"$schema": "https://vega.github.io/schema/vega-lite/v6.json", "description": title, "background": BG,
        "padding": {"left": 4, "right": 8, "top": 6, "bottom": 4}, "config": {"view": {"stroke": null}, "axis": {"grid": false}}})
}

fn wy(d: &CivilDate, start_month: u8) -> i32 {
    if start_month == 1 || d.month < start_month {
        d.year
    } else {
        d.year + 1
    }
}

fn iso(d: &CivilDate) -> String {
    format!("{:04}-{:02}-{:02}", d.year, d.month, d.day)
}

fn cap_rows(rows: Vec<Vec<String>>) -> (Vec<Vec<String>>, usize) {
    let n = rows.len();
    (
        rows.into_iter().take(MAX_TABLE_ROWS).collect(),
        n.saturating_sub(MAX_TABLE_ROWS),
    )
}

fn table(caption: String, columns: Vec<String>, rows: Vec<Vec<String>>) -> Option<Table> {
    let (rows, more) = cap_rows(rows);
    Some(Table {
        caption,
        columns,
        rows,
        more,
    })
}

/// A log axis only when every value is positive and the values span at least two decades
///. Vega-Lite takes the log; Rust sends only the finite min and max.
fn y_scale(values: &[Vec<Option<f64>>]) -> (Value, &'static str) {
    let all: Vec<f64> = values.iter().flatten().flatten().copied().collect();
    let lo = all.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = all.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    if !lo.is_finite() {
        return (json!({"type": "linear", "domain": [0, 1]}), "linear");
    }
    if lo > 0.0 && hi >= lo * 100.0 {
        (json!({"type": "log", "domain": [lo, hi]}), "log")
    } else if hi > lo {
        (
            json!({"type": "linear", "domain": [lo.min(0.0), hi]}),
            "linear",
        )
    } else {
        // All equal: pad in proportion, so 1e18 is not padded by 1.
        let pad = if lo == 0.0 { 1.0 } else { lo.abs() * 0.05 };
        (
            json!({"type": "linear", "domain": [lo - pad, hi + pad]}),
            "linear",
        )
    }
}

/// Coverage by water year: the intake profile, coverage first.
pub fn coverage(r: &Record, start_month: u8, mode: Disclosure) -> Result<View, Error> {
    let years: Vec<i32> = r.dates.iter().map(|d| wy(d, start_month)).collect();
    let (y0, y1) = match (years.iter().min(), years.iter().max()) {
        (Some(a), Some(b)) => (*a, *b),
        _ => return Err(Error::invalid("time", "no decodable times")),
    };
    if y1 - y0 >= 2000 {
        return Err(Error::invalid("time", "over 2000 years"));
    }
    let ny = (y1 - y0 + 1) as usize;
    let values: Vec<Vec<Option<f64>>> = r
        .values
        .iter()
        .map(|row| {
            let mut c = vec![0usize; ny];
            for (i, v) in row.iter().enumerate() {
                if v.is_some() {
                    c[(years[i] - y0) as usize] += 1;
                }
            }
            c.into_iter().map(|n| (n > 0).then_some(n as f64)).collect()
        })
        .collect();
    let cols: Vec<String> = (y0..=y1).map(|y| y.to_string()).collect();
    let grid = crate::chart::Grid {
        rows: r.names.clone(),
        cols: cols.clone(),
        values,
        baselines: vec![None; r.names.len()],
        value_words: "observed steps in the year".into(),
        noun: r.noun.clone(),
        cursor: false,
    };
    let which = if start_month == 1 {
        "calendar year".to_string()
    } else {
        format!("water year (from month {start_month}, named by the year it ends)")
    };
    let spec = ChartSpec {
        schema: CHART_SCHEMA.into(),
        id: "eda_coverage".into(),
        kind: ChartKind::CoverageBar,
        data: DataRef::Source {
            source: r.source.clone(),
            variable: r.variable.clone(),
        },
        title: format!(
            "{}s with any {} value, by {}",
            crate::describe::cap_first(&r.noun),
            r.variable,
            if start_month == 1 {
                "year"
            } else {
                "water year"
            }
        ),
        units: None,
        relative: false,
        y_scale: None,
    };
    let mut c = compile(&spec, &grid, mode)?;
    let cov = grid.coverage();
    c.table = table(
        format!(
            "{}s with a value in each {which}.",
            crate::describe::cap_first(&r.noun)
        ),
        vec![
            "Year".into(),
            format!("{}s", crate::describe::cap_first(&r.noun)),
        ],
        cols.iter()
            .zip(&cov)
            .map(|(y, n)| vec![y.clone(), n.to_string()])
            .collect(),
    );
    Ok(View {
        id: "coverage",
        title: spec.title,
        data: "source",
        linked: false,
        compiled: c,
    })
}

/// Status runs per site over the whole record: measured, each flag, and blank where nothing was
/// measured. Structure, so it stays in blind mode.
fn day(d: &CivilDate) -> (i32, u8, u8) {
    (d.year, d.month, d.day)
}

/// The day after `d` on the proleptic Gregorian calendar (the strip needs a standard calendar).
fn next_day(d: &CivilDate) -> (i32, u8, u8) {
    let n = days_in_month(Calendar::ProlepticGregorian, i64::from(d.year), d.month);
    match (d.day < n, d.month < 12) {
        (true, _) => (d.year, d.month, d.day + 1),
        (false, true) => (d.year, d.month + 1, 1),
        (false, false) => (d.year + 1, 1, 1),
    }
}

pub fn gaps(r: &Record) -> Result<View, Error> {
    if !r.standard_calendar {
        return Err(Error::invalid(
            "time",
            "the status strip needs a standard calendar; the coverage chart covers this source",
        ));
    }
    let title = format!("When each {} was measured, and how", r.noun);
    let nd = r.dates.len();
    let code = |s: usize, i: usize| -> u8 {
        match r.values[s][i] {
            None => 255,
            Some(_) => r.flags.as_ref().map_or(0, |(f, _)| f[s][i]),
        }
    };
    let meaning = |c: u8| -> String {
        if c == 0 {
            return "measured".into();
        }
        r.flags
            .as_ref()
            .and_then(|(_, m)| m.iter().find(|(k, _)| *k == c).map(|(_, w)| w.clone()))
            .unwrap_or_else(|| format!("flag {c}"))
    };
    let mut rows = Vec::new();
    let mut trows = Vec::new();
    let mut words = Vec::new();
    for s in 0..r.names.len() {
        let mut counts: std::collections::BTreeMap<u8, usize> = Default::default();
        let mut longest = 0usize;
        let mut i = 0;
        while i < nd {
            let c = code(s, i);
            // A run continues only over consecutive days: a jump in the time axis
            // ends it, so a sparse record never paints its gaps as measured.
            let mut j = i;
            while j + 1 < nd && code(s, j + 1) == c && next_day(&r.dates[j]) == day(&r.dates[j + 1])
            {
                j += 1;
            }
            *counts.entry(c).or_default() += j - i + 1;
            if c == 255 {
                longest = longest.max(j - i + 1);
            } else {
                // A run of drawn steps: from its first date to the day after its last.
                let (y, m, d) = next_day(&r.dates[j]);
                let end = format!("{y:04}-{m:02}-{d:02}");
                rows.push(json!({"row": r.names[s], "order": s, "start": iso(&r.dates[i]), "end": end, "status": meaning(c)}));
            }
            i = j + 1;
        }
        let missing = counts.get(&255).copied().unwrap_or(0);
        let flagged: usize = counts
            .iter()
            .filter(|(k, _)| **k != 0 && **k != 255)
            .map(|(_, n)| n)
            .sum();
        let mut row = vec![
            r.names[s].clone(),
            counts.get(&0).copied().unwrap_or(0).to_string(),
        ];
        if let Some((_, m)) = &r.flags {
            for (k, _) in m {
                row.push(counts.get(k).copied().unwrap_or(0).to_string());
            }
        }
        row.push(missing.to_string());
        row.push(longest.to_string());
        trows.push(row);
        words.push(format!("{}: {} of {nd} steps measured, {flagged} flagged, {missing} missing (longest gap {longest})", r.names[s], nd - missing));
    }
    if rows.len() > MAX_MARKS {
        return Err(Error::new(
            "out_of_bounds",
            "eda.gaps",
            format!("{} runs; the limit is {MAX_MARKS}", rows.len()),
        ));
    }
    let mut domain = vec!["measured".to_string()];
    let mut range = vec![STATUS[0]];
    if let Some((_, m)) = &r.flags {
        for (k, w) in m {
            domain.push(w.clone());
            range.push(STATUS[(*k as usize).min(3)]);
        }
    }
    let x = if r.standard_calendar {
        json!({"field": "start", "type": "temporal", "title": null, "axis": {"labelColor": LABEL, "format": "%Y", "labelOverlap": "greedy", "labelBound": true, "domain": false, "ticks": true, "tickSize": 4, "tickColor": LABEL}})
    } else {
        return Err(Error::invalid(
            "time",
            "the status strip needs a standard calendar; the coverage chart covers this source",
        ));
    };
    let mut vl = base(&title);
    vl["width"] = json!(560);
    vl["height"] = json!((26 * r.names.len()).clamp(40, 420));
    vl["data"] = json!({"values": rows});
    // A one-day run on a century axis is narrower than a pixel: a stroke in the fill's colour
    // keeps every measured step visible (seen on the Snow Course strip, 11-28).
    vl["mark"] = json!({"type": "rect", "tooltip": true, "strokeWidth": 1.5});
    vl["encoding"] = json!({
        "x": x, "x2": {"field": "end"},
        "stroke": {"field": "status", "type": "nominal", "scale": {"domain": domain, "range": range}, "legend": null},
        "y": {"field": "row", "type": "nominal", "title": null, "sort": {"field": "order", "order": "ascending"}, "axis": {"labelColor": INK, "domain": false, "ticks": false, "labelPadding": 6}},
        "color": {"field": "status", "type": "nominal", "title": null, "scale": {"domain": domain, "range": range}, "legend": {"orient": "bottom", "labelColor": LABEL}}
    });
    let mut cols = vec![crate::describe::cap_first(&r.noun), "Measured".into()];
    if let Some((_, m)) = &r.flags {
        cols.extend(m.iter().map(|(_, w)| w.clone()));
    }
    cols.push("Missing".into());
    cols.push("Longest gap".into());
    let first = r.dates.first().map(iso).unwrap_or_default();
    let last = r.dates.last().map(iso).unwrap_or_default();
    let structure = format!(
        "{title}. One strip per {}, {first} to {last}, {nd} steps. Coloured where measured ({}); blank where nothing was measured. {}.",
        r.noun,
        domain.join(", "),
        words.join("; ")
    );
    let marks = rows.len();
    Ok(View {
        id: "gaps",
        title,
        data: "source",
        linked: false,
        compiled: Compiled {
            vega_lite: vl,
            text: TextAlt {
                structure,
                values: String::new(),
            },
            marks,
            table: table(
                format!(
                    "Steps per {} by status. Flagged values count as measured.",
                    r.noun
                ),
                cols,
                trows,
            ),
        },
    })
}

/// The spread of each site's values over the whole record: every point when there are 200 or
/// fewer, else the 101-quantile curve (a duration curve for a river). Flagged values count, and
/// the words say how many.
pub fn distribution(r: &Record, mode: Disclosure) -> Result<View, Error> {
    let title = format!("How each {}'s {} values spread", r.noun, r.variable);
    let probs: Vec<f64> = (0..=100).map(|k| k as f64 / 100.0).collect();
    let mut rows = Vec::new();
    let mut trows = Vec::new();
    let mut words = Vec::new();
    let mut by_site: Vec<Vec<Option<f64>>> = Vec::new();
    // Points when every site is small and all of them fit under the mark limit; else the
    // 101-quantile curves.
    let mut total = 0usize;
    let mut points = true;
    for s in 0..r.names.len() {
        let v: Vec<f64> = r.values[s].iter().flatten().copied().collect();
        if v.len() > 200 {
            points = false;
        }
        total += v.len() + 1;
        by_site.push(v.iter().map(|x| Some(*x)).collect());
    }
    if total > MAX_MARKS {
        points = false;
    }
    for s in 0..r.names.len() {
        let v: Vec<f64> = r.values[s].iter().flatten().copied().collect();
        let flagged = r.flags.as_ref().map_or(0, |(f, _)| {
            r.values[s]
                .iter()
                .zip(&f[s])
                .filter(|(x, c)| x.is_some() && **c != 0)
                .count()
        });
        let q = quantiles(&v, &[0.0, 0.25, 0.5, 0.75, 1.0]);
        let med = median(&v);
        if points {
            for x in &v {
                rows.push(json!({"row": r.names[s], "order": s, "x": x, "kind": "value"}));
            }
            if let Some(m) = med {
                rows.push(json!({"row": r.names[s], "order": s, "x": m, "kind": "median"}));
            }
        } else if let Some(qs) = quantiles(&v, &probs) {
            for (k, x) in qs.iter().enumerate() {
                rows.push(json!({"row": r.names[s], "order": s, "exceed": 100 - k as i64, "x": x}));
            }
        }
        let mut row = vec![r.names[s].clone(), v.len().to_string(), flagged.to_string()];
        match &q {
            Some(q) => row.extend(q.iter().map(|x| num(*x))),
            None => row.extend(std::iter::repeat_n("–".to_string(), 5)),
        }
        trows.push(row);
        words.push(match (&q, med) {
            (Some(q), Some(m)) => format!(
                "{}: median {}, from {} to {}",
                r.names[s],
                num(m),
                num(q[0]),
                num(q[4])
            ),
            _ => format!("{}: no values", r.names[s]),
        });
    }
    if rows.len() > MAX_MARKS {
        return Err(Error::new(
            "out_of_bounds",
            "eda.distribution",
            format!("{} marks; the limit is {MAX_MARKS}", rows.len()),
        ));
    }
    let (ys, scale_name) = y_scale(&by_site);
    let mut vl = base(&title);
    let ycol = json!({"field": "row", "type": "nominal", "title": null, "sort": {"field": "order", "order": "ascending"}, "axis": {"labelColor": INK, "domain": false, "ticks": false, "labelPadding": 6}});
    let form = if points {
        vl["width"] = json!(560);
        vl["height"] = json!((32 * r.names.len()).clamp(60, 448));
        vl["data"] = json!({"values": rows});
        vl["mark"] = json!({"type": "tick", "thickness": 2, "tooltip": true});
        vl["encoding"] = json!({"y": ycol, "x": {"field": "x", "type": "quantitative", "title": r.units, "scale": ys, "axis": {"labelColor": LABEL, "titleColor": INK}},
            "color": {"field": "kind", "type": "nominal", "title": null, "scale": {"domain": ["value", "median"], "range": [BLUE, MEDIAN]}, "legend": {"orient": "bottom", "labelColor": LABEL}}});
        "Each tick is one value; the bright tick is the median"
    } else {
        vl["data"] = json!({"values": rows});
        vl["facet"] = json!({"row": {"field": "row", "type": "nominal", "title": null, "sort": {"field": "order", "order": "ascending"}, "header": {"labelColor": INK, "labelAngle": 0, "labelAlign": "left"}}});
        vl["spec"] = json!({"width": 560, "height": 90, "mark": {"type": "line", "color": BLUE, "strokeWidth": 2},
            "encoding": {"x": {"field": "exceed", "type": "quantitative", "title": "percent of steps with a higher value", "scale": {"domain": [0, 100]}, "axis": {"labelColor": LABEL, "titleColor": INK}},
                "y": {"field": "x", "type": "quantitative", "title": r.units, "scale": ys, "axis": {"labelColor": LABEL, "titleColor": INK, "tickCount": 4}}}});
        "One duration curve per site: each value against the percent of steps that had a higher one (101 quantiles, linear interpolation between order statistics)"
    };
    let total: usize = trows
        .iter()
        .map(|t| t[1].parse::<usize>().unwrap_or(0))
        .sum();
    let flagged: usize = trows
        .iter()
        .map(|t| t[2].parse::<usize>().unwrap_or(0))
        .sum();
    let structure = format!(
        "{title}. {form}{}. {} {}, {total} values, {flagged} of them flagged; flagged values count. Missing steps are left out, never filled.",
        // The axis kind says how the values spread: open only.
        if mode == Disclosure::Blind {
            String::new()
        } else {
            format!(", on a {scale_name} axis")
        },
        r.names.len(),
        plural(&r.noun, r.names.len())
    );
    let blind = mode == Disclosure::Blind;
    let marks = rows.len();
    Ok(View {
        id: "distribution",
        title,
        data: "source",
        linked: false,
        compiled: Compiled {
            vega_lite: if blind { Value::Null } else { vl },
            text: TextAlt {
                structure,
                values: if blind {
                    String::new()
                } else {
                    format!(
                        "{}.",
                        words.into_iter().take(5).collect::<Vec<_>>().join("; ")
                    )
                },
            },
            marks,
            table: if blind {
                None
            } else {
                table(
                    format!(
                        "{} values per {}: count, flagged, and the quartiles ({}).",
                        r.variable, r.noun, r.units
                    ),
                    vec![
                        crate::describe::cap_first(&r.noun),
                        "n".into(),
                        "flagged".into(),
                        "min".into(),
                        "25%".into(),
                        "median".into(),
                        "75%".into(),
                        "max".into(),
                    ],
                    trows,
                )
            },
        },
    })
}

/// Small multiples over the plan's window, one row per voice, with the clock's cursor.
fn lines(
    title: &str,
    cols: &[String],
    names: &[String],
    values: &[Vec<Option<f64>>],
    units: &str,
    fixed: Option<[f64; 2]>,
) -> (Value, &'static str, usize) {
    let (ys, scale_name) = match fixed {
        Some([a, b]) => (json!({"type": "linear", "domain": [a, b]}), "linear"),
        None => y_scale(values),
    };
    let x = json!({"field": "col", "type": "ordinal", "title": null, "scale": {"domain": cols}, "axis": crate::chart::axis_x_pub(cols)});
    let mut marks = 0;
    let charts: Vec<Value> = names
        .iter()
        .enumerate()
        .map(|(k, name)| {
            let rows: Vec<Value> = cols.iter().zip(&values[k]).map(|(c, v)| json!({"col": c, "v": v})).collect();
            marks += rows.len();
            json!({"title": {"text": name, "anchor": "start", "color": INK, "fontSize": 12},
                "width": 560, "height": 56,
                "layer": [
                    {"data": {"values": rows}, "mark": {"type": "line", "color": BLUE, "strokeWidth": 2, "invalid": "break-paths-filter-domains"},
                     "encoding": {"x": x, "y": {"field": "v", "type": "quantitative", "title": units, "scale": ys, "axis": {"labelColor": LABEL, "titleColor": LABEL, "tickCount": 3}}}},
                    crate::chart::cursor_layer_pub(cols)
                ]})
        })
        .collect();
    let mut vl = base(title);
    vl["params"] = json!([{"name": "cursor", "value": cols.first().cloned().unwrap_or_default()}]);
    vl["vconcat"] = json!(charts);
    (vl, scale_name, marks)
}

fn extremes(names: &[String], cols: &[String], values: &[Vec<Option<f64>>]) -> String {
    let mut best: Option<(f64, usize, usize)> = None;
    let mut worst: Option<(f64, usize, usize)> = None;
    for (r, row) in values.iter().enumerate() {
        for (c, v) in row.iter().enumerate() {
            if let Some(x) = v {
                if best.is_none_or(|b| *x > b.0) {
                    best = Some((*x, r, c));
                }
                if worst.is_none_or(|w| *x < w.0) {
                    worst = Some((*x, r, c));
                }
            }
        }
    }
    match (best, worst) {
        (Some(b), Some(w)) => format!(
            "Highest {} ({}, {}). Lowest {} ({}, {}).",
            num(b.0),
            names[b.1],
            cols[b.2],
            num(w.0),
            names[w.1],
            cols[w.2]
        ),
        _ => String::new(),
    }
}

/// The plan's window, one small line chart per voice; gaps break the line.
pub fn series(score: &Score, mode: Disclosure) -> Result<View, Error> {
    let names: Vec<String> = score.voices[score.bar_range()]
        .iter()
        .map(|v| v.name.clone())
        .collect();
    let cols: Vec<String> = score.bars.iter().map(|b| b.label.clone()).collect();
    let values: Vec<Vec<Option<f64>>> = score
        .bar_range()
        .map(|k| {
            score
                .bars
                .iter()
                .map(|b| b.values.get(k).copied().flatten())
                .collect()
        })
        .collect();
    let units = score
        .value_words
        .split_once(", ")
        .map_or(String::new(), |x| x.1.to_string());
    let title = format!(
        "{} at each {}, {} to {}",
        crate::describe::cap_first(score.value_words.split(',').next().unwrap_or("value")),
        score.voice_noun,
        cols.first().cloned().unwrap_or_default(),
        cols.last().cloned().unwrap_or_default()
    );
    let (vl, scale_name, marks) = lines(&title, &cols, &names, &values, &units, None);
    if marks > MAX_MARKS {
        return Err(Error::new(
            "out_of_bounds",
            "eda.series",
            format!("{marks} marks; the limit is {MAX_MARKS}"),
        ));
    }
    let gaps: usize = values.iter().flatten().filter(|v| v.is_none()).count();
    let structure = format!(
        "{title}. One small line chart per {}, {} steps{}; a break in a line is a gap ({gaps} steps with no value). The bright line is where the sound is.",
        score.voice_noun,
        cols.len(),
        if mode == Disclosure::Blind {
            String::new()
        } else {
            format!(", on a shared {scale_name} axis")
        }
    );
    let blind = mode == Disclosure::Blind;
    let mut tcols = vec!["Step".to_string()];
    tcols.extend(names.iter().cloned());
    let trows = cols
        .iter()
        .enumerate()
        .map(|(c, l)| {
            let mut r = vec![l.clone()];
            r.extend(
                values
                    .iter()
                    .map(|row| row[c].map(num).unwrap_or_else(|| "–".into())),
            );
            r
        })
        .collect();
    Ok(View {
        id: "series",
        title,
        data: "score",
        linked: true,
        compiled: Compiled {
            vega_lite: if blind { Value::Null } else { vl },
            text: TextAlt {
                structure,
                values: if blind {
                    String::new()
                } else {
                    extremes(&names, &cols, &values)
                },
            },
            marks,
            table: if blind {
                None
            } else {
                table(
                    format!("{}; a dash is a step with no value.", score.value_words),
                    tcols,
                    trows,
                )
            },
        },
    })
}

/// Raw values beside what the piece's shaping made of them, over the plan's window.
pub fn pair(score: &Score, mode: Disclosure) -> Result<Option<View>, Error> {
    let Some(p) = pieces::pair(score) else {
        return Ok(None);
    };
    let names: Vec<String> = score.voices[score.bar_range()]
        .iter()
        .map(|v| v.name.clone())
        .collect();
    let cols: Vec<String> = score.bars.iter().map(|b| b.label.clone()).collect();
    let title = format!(
        "Before and after: {} beside its {}",
        p.before.words, p.after.units
    );
    let (left, s1, m1) = lines(
        &format!("Before: {}", p.before.words),
        &cols,
        &names,
        &p.before.values,
        &p.before.units,
        None,
    );
    let (right, s2, m2) = lines(
        &format!("After: {}", p.after.words),
        &cols,
        &names,
        &p.after.values,
        &p.after.units,
        p.after.domain,
    );
    if m1 + m2 > MAX_MARKS {
        return Err(Error::new(
            "out_of_bounds",
            "eda.pair",
            format!("{} marks; the limit is {MAX_MARKS}", m1 + m2),
        ));
    }
    let mut vl = base(&title);
    vl["params"] = json!([{"name": "cursor", "value": cols.first().cloned().unwrap_or_default()}]);
    let strip = |mut v: Value, t: &str| {
        if let Some(o) = v.as_object_mut() {
            for k in [
                "params",
                "$schema",
                "background",
                "config",
                "padding",
                "description",
            ] {
                o.remove(k);
            }
        }
        v["title"] = json!({"text": t, "color": INK, "anchor": "start"});
        v
    };
    vl["hconcat"] = json!([strip(left, "Before"), strip(right, "After")]);
    let blind = mode == Disclosure::Blind;
    let ax = |k: &str| {
        if blind {
            String::new()
        } else {
            format!(" ({k} axis)")
        }
    };
    let structure = format!(
        "{title}. Left: {}{}. Right: {}{}. One row per {}, {} steps; a break is a gap. {}",
        p.before.words,
        ax(s1),
        p.after.words,
        ax(s2),
        score.voice_noun,
        cols.len(),
        p.note
    );
    let blind = mode == Disclosure::Blind;
    let mut tcols = vec!["Step".to_string()];
    for n in &names {
        tcols.push(format!("{n}, before"));
        tcols.push(format!("{n}, after"));
    }
    let trows = cols
        .iter()
        .enumerate()
        .map(|(c, l)| {
            let mut r = vec![l.clone()];
            for k in 0..names.len() {
                r.push(p.before.values[k][c].map(num).unwrap_or_else(|| "–".into()));
                r.push(p.after.values[k][c].map(num).unwrap_or_else(|| "–".into()));
            }
            r
        })
        .collect();
    Ok(Some(View {
        id: "pair",
        title,
        data: "score",
        linked: true,
        compiled: Compiled {
            vega_lite: if blind { Value::Null } else { vl },
            text: TextAlt {
                structure,
                values: if blind {
                    String::new()
                } else {
                    extremes(&names, &cols, &p.after.values)
                },
            },
            marks: m1 + m2,
            table: if blind {
                None
            } else {
                table(
                    format!(
                        "Before ({}) and after ({}); a dash is a step with no value.",
                        p.before.words, p.after.words
                    ),
                    tcols,
                    trows,
                )
            },
        },
    }))
}
