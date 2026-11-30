//! Compiles a house chart (`sg-chart/1`) to Vega-Lite and writes its text alternative.
//! The Vega-Lite is built from structs and constants: finite domain arrays, no expression built
//! from data, at most `MAX_MARKS` marks. Text comes in two tiers: structure (what is plotted,
//! the axes, coverage) and values (at most five numbers), and blind mode gets structure only.
use serde::Serialize;
use serde_json::{Value, json};
use sg_core::Error;
use sg_core::chart::{ChartKind, ChartSpec, YScale};
use sg_core::score::{Disclosure, Score};
use sg_timeseries::runs;

pub const MAX_MARKS: usize = 5000;
/// A value and where it sits: (value, row, column).
type Cell = (f64, usize, usize);
const BG: &str = "#0c1822";
const LABEL: &str = "#a9b8c2";
const INK: &str = "#c9d6de";
const BLUE: &str = "#7fb2d6";
const AMBER: &str = "#e8a35c";
const MID: &str = "#5b676e";
const DEEP: &str = "#3b6787";

/// Rows (voices or sites) by columns (steps): what every house chart draws.
#[derive(Debug, Clone, PartialEq)]
pub struct Grid {
    pub rows: Vec<String>,
    pub cols: Vec<String>,
    /// `values[row][col]`; None is nothing measured.
    pub values: Vec<Vec<Option<f64>>>,
    pub baselines: Vec<Option<f64>>,
    /// What a value is ("April 1 snow water equivalent, millimetres", "observed days").
    pub value_words: String,
    pub noun: String,
    /// Draw the clock's cursor (charts of a score).
    pub cursor: bool,
}

impl Grid {
    pub fn from_score(s: &Score) -> Grid {
        let r = s.bar_range();
        Grid {
            rows: s.voices[r.clone()].iter().map(|v| v.name.clone()).collect(),
            cols: s.bars.iter().map(|b| b.label.clone()).collect(),
            values: r
                .clone()
                .map(|v| {
                    s.bars
                        .iter()
                        .map(|b| b.values.get(v).copied().flatten())
                        .collect()
                })
                .collect(),
            baselines: s.baselines[r].to_vec(),
            value_words: s.value_words.clone(),
            noun: s.voice_noun.clone(),
            cursor: true,
        }
    }
    pub fn coverage(&self) -> Vec<usize> {
        (0..self.cols.len())
            .map(|c| {
                self.values
                    .iter()
                    .filter(|r| r.get(c).copied().flatten().is_some())
                    .count()
            })
            .collect()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TextAlt {
    pub structure: String,
    /// Empty in blind mode.
    pub values: String,
}

/// The values behind a view, as text, capped (`eda::MAX_TABLE_ROWS`); `more` rows were left out.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Table {
    pub caption: String,
    pub columns: Vec<String>,
    pub rows: Vec<Vec<String>>,
    pub more: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Compiled {
    pub vega_lite: Value,
    pub text: TextAlt,
    pub marks: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub table: Option<Table>,
}

pub fn axis_x_pub(cols: &[String]) -> Value {
    axis_x(cols)
}
pub fn cursor_layer_pub(cols: &[String]) -> Value {
    cursor_layer(cols)
}

fn plural(noun: &str, n: usize) -> String {
    if n == 1 {
        noun.to_string()
    } else {
        format!("{noun}s")
    }
}

/// "1 course from 1949, 6 from 1975, 3 from 2016": labels and counts only.
pub fn coverage_words(g: &Grid) -> String {
    let r = runs(&g.coverage());
    let mut parts: Vec<String> = r
        .iter()
        .take(8)
        .enumerate()
        .map(|(k, (c, n))| {
            if k == 0 {
                format!("{n} {} from {}", plural(&g.noun, *n), g.cols[*c])
            } else {
                format!("{n} from {}", g.cols[*c])
            }
        })
        .collect();
    if r.len() > 8 {
        parts.push("and more changes after that".into());
    }
    parts.join(", ")
}

fn fmt_value(x: f64, relative: bool) -> String {
    if relative {
        format!("{}%", (x * 100.0).round() as i64)
    } else if x.fract() == 0.0 || x.abs() >= 100.0 {
        format!("{}", x.round() as i64)
    } else {
        format!("{x:.1}")
    }
}

/// The house x axis (P2 of the studio spec). One helper for every view.
/// Years label by decade on long records; ISO dates label the first day of a month, about
/// a dozen at most, as "Oct", with the year on a second line at January and at the first label; anything else
/// takes an even stride of about ten. Labels that still collide are dropped (greedy), stay
/// inside the chart edge, and long text labels turn 40 degrees. Ticks mark each label.
fn axis_x(cols: &[String]) -> Value {
    let years: Option<Vec<i32>> = cols
        .iter()
        .map(|c| (c.len() == 4).then(|| c.parse().ok()).flatten())
        .collect();
    let is_date = |c: &String| {
        let b = c.as_bytes();
        c.len() == 10
            && b[4] == b'-'
            && b[7] == b'-'
            && c.bytes()
                .enumerate()
                .all(|(i, x)| i == 4 || i == 7 || x.is_ascii_digit())
    };
    let base = json!({"labelColor": LABEL, "labelFont": "DejaVu Sans", "labelFontSize": 11.5, "labelOverlap": "greedy", "labelBound": true, "labelFlush": false,
        "domain": false, "ticks": true, "tickSize": 4, "tickColor": LABEL, "title": null});
    let mut ax = base;
    if !cols.is_empty() && cols.iter().all(is_date) {
        let firsts: Vec<&String> = cols.iter().filter(|c| c.ends_with("-01")).collect();
        let stride = firsts.len().div_ceil(12).max(1);
        let vals: Vec<&String> = firsts.into_iter().step_by(stride).collect();
        ax["values"] = json!(vals);
        // Flat, starting at the month's first day like a calendar, so the first label stays inside.
        ax["labelAngle"] = json!(0);
        ax["labelAlign"] = json!("left");
        ax["labelPadding"] = json!(3);
        // A constant expression: month names from the label's own value, UTC so no zone shifts a day.
        ax["labelExpr"] = json!(
            "(utcmonth(toDate(datum.value)) == 0 || datum.index == 0) ? [utcFormat(toDate(datum.value), '%b'), utcFormat(toDate(datum.value), '%Y')] : utcFormat(toDate(datum.value), '%b')"
        );
        return ax;
    }
    let vals: Vec<&String> = match years {
        // A decade too near either end would be cut by the chart edge; leave it out with its tick.
        Some(y) if cols.len() > 20 => {
            let edge = cols.len() / 30 + 1;
            cols.iter()
                .zip(y)
                .enumerate()
                .filter(|(i, (_, y))| y % 10 == 0 && *i >= edge && *i + edge < cols.len())
                .map(|(_, (c, _))| c)
                .collect()
        }
        _ => cols
            .iter()
            .step_by(cols.len().div_ceil(10).max(1))
            .collect(),
    };
    let longest = vals.iter().map(|c| c.chars().count()).max().unwrap_or(0);
    ax["values"] = json!(vals);
    if longest > 6 && vals.len() > 5 {
        ax["labelAngle"] = json!(-40);
        ax["labelAlign"] = json!("right");
        ax["labelBaseline"] = json!("top");
    } else {
        ax["labelAngle"] = json!(0);
    }
    ax
}

fn cursor_layer(cols: &[String]) -> Value {
    // A constant expression naming the param: nothing in it comes from data.
    json!({
        "data": {"values": [{"k": 1}]},
        "transform": [{"calculate": "cursor", "as": "c"}],
        "mark": {"type": "rule", "color": "#e9f1f5", "strokeWidth": 1.5, "aria": false},
        "encoding": {"x": {"field": "c", "type": "ordinal", "scale": {"domain": cols}, "bandPosition": 0.5}}
    })
}

pub fn compile(spec: &ChartSpec, g: &Grid, mode: Disclosure) -> Result<Compiled, Error> {
    spec.validate()?;
    let (nr, nc) = (g.rows.len(), g.cols.len());
    if nc == 0 || nr == 0 {
        return Err(Error::invalid("chart.data", "nothing to plot"));
    }
    if g.values.len() != nr || g.values.iter().any(|r| r.len() != nc) {
        return Err(Error::invalid(
            "chart.data",
            "the grid does not match its rows and columns",
        ));
    }
    // Rows are told apart by name in the chart and its words: two rows with one name would merge.
    let mut names: Vec<&String> = g.rows.iter().collect();
    names.sort();
    if names.windows(2).any(|w| w[0] == w[1]) {
        return Err(Error::invalid(
            "chart.data",
            "two rows share a name; give each a distinct name",
        ));
    }
    // checked: a 32-bit usize (wasm32) wraps 65536 x 65536 to 0.
    let marks = match spec.kind {
        ChartKind::CoverageBar => Some(nc),
        _ => nr.checked_mul(nc),
    }
    .unwrap_or(usize::MAX);
    if marks > MAX_MARKS {
        return Err(Error::new(
            "out_of_bounds",
            "chart.data",
            format!("{marks} marks; the limit is {MAX_MARKS} (profile the source by year first)"),
        ));
    }
    if spec.relative && spec.kind != ChartKind::SeriesHeatmap {
        return Err(Error::invalid(
            "chart.relative",
            "only a series_heatmap can be relative",
        ));
    }
    // A relative chart needs a usual value for every row that has data: without one, a measured
    // value would draw as a blank, and a blank means nothing was measured.
    if spec.relative {
        for (r, row) in g.values.iter().enumerate() {
            let has = row.iter().any(Option::is_some);
            let usual = g
                .baselines
                .get(r)
                .copied()
                .flatten()
                .is_some_and(|b| b > 0.0);
            if has && !usual {
                return Err(Error::invalid(
                    "chart.relative",
                    format!(
                        "{} has values but no positive usual value to share them against",
                        g.rows[r]
                    ),
                ));
            }
        }
    }
    let cov = g.coverage();
    let base = json!({"$schema": "https://vega.github.io/schema/vega-lite/v6.json", "description": spec.title, "background": BG, "padding": {"left": 4, "right": 8, "top": 6, "bottom": 4}, "config": {"view": {"stroke": null}, "axis": {"grid": false}}});
    let mut vl = base;
    let value_words = if spec.relative {
        "share of its usual value".to_string()
    } else {
        spec.units.clone().unwrap_or_else(|| g.value_words.clone())
    };
    let (kind_words, values_words);
    match spec.kind {
        ChartKind::CoverageBar => {
            let rows: Vec<Value> = g
                .cols
                .iter()
                .zip(&cov)
                .map(|(c, n)| json!({"col": c, "n": n}))
                .collect();
            vl["width"] = json!(560);
            vl["height"] = json!(120);
            vl["data"] = json!({"values": rows});
            vl["mark"] = json!({"type": "bar", "color": BLUE});
            vl["encoding"] = json!({
                "x": {"field": "col", "type": "ordinal", "scale": {"domain": g.cols, "paddingInner": 0.15}, "axis": axis_x(&g.cols)},
                "y": {"field": "n", "type": "quantitative", "title": format!("{}s with a value", g.noun), "scale": {"domain": [0, nr]}, "axis": {"labelColor": LABEL, "titleColor": INK, "tickMinStep": 1, "format": "d"}},
                "tooltip": [{"field": "col", "title": "step"}, {"field": "n", "title": format!("{}s", g.noun)}]
            });
            kind_words = format!(
                "Bars: how many of the {nr} {} have a value at each step",
                plural(&g.noun, nr)
            );
            let mx = cov.iter().copied().max().unwrap_or(0);
            let at = cov
                .iter()
                .position(|n| *n == mx)
                .map(|i| g.cols[i].clone())
                .unwrap_or_default();
            values_words = format!("At most {mx} at once, first at {at}.");
        }
        ChartKind::SeriesHeatmap | ChartKind::SeriesLine => {
            let mut rows = Vec::new();
            let (mut best, mut worst): (Option<Cell>, Option<Cell>) = (None, None);
            for (r, row) in g.values.iter().enumerate() {
                for (c, v) in row.iter().enumerate() {
                    let x = match (*v, spec.relative) {
                        (Some(x), true) => g
                            .baselines
                            .get(r)
                            .copied()
                            .flatten()
                            .filter(|b| *b > 0.0)
                            .map(|b| x / b),
                        (x, _) => x,
                    };
                    if let Some(x) = x {
                        if best.is_none_or(|b| x > b.0) {
                            best = Some((x, r, c));
                        }
                        if worst.is_none_or(|w| x < w.0) {
                            worst = Some((x, r, c));
                        }
                    }
                    if spec.kind == ChartKind::SeriesHeatmap && x.is_none() {
                        continue;
                    }
                    rows.push(json!({"row": g.rows[r], "order": r, "col": g.cols[c], "v": x}));
                }
            }
            // A finite domain from the data: never left to the renderer to infer.
            let domain = match (worst, best) {
                (Some(w), Some(b)) if b.0 > w.0 => json!([w.0, b.0]),
                (Some(w), _) => json!([w.0 - 1.0, w.0 + 1.0]),
                _ => json!([0, 1]),
            };
            let color = if spec.relative {
                json!({"field": "v", "type": "quantitative", "title": "share of usual", "scale": {"type": "linear", "domain": [0.4, 1, 1.6], "range": [AMBER, MID, BLUE], "interpolate": "lab", "clamp": true}, "legend": {"orient": "bottom", "direction": "horizontal", "gradientLength": 180, "format": ".0%", "values": [0.4, 0.7, 1, 1.3, 1.6], "labelColor": LABEL, "titleColor": INK}})
            } else {
                json!({"field": "v", "type": "quantitative", "title": value_words, "scale": {"type": "linear", "domain": domain, "range": [DEEP, BLUE], "interpolate": "lab"}, "legend": {"orient": "bottom", "direction": "horizontal", "gradientLength": 180, "labelColor": LABEL, "titleColor": INK}})
            };
            let y = json!({"field": "row", "type": "nominal", "title": null, "sort": {"field": "order", "order": "ascending"}, "axis": {"labelColor": INK, "labelFont": "DejaVu Sans", "labelFontSize": 12.5, "domain": false, "ticks": false, "labelPadding": 6}});
            if spec.kind == ChartKind::SeriesHeatmap {
                vl["width"] = json!(560);
                vl["height"] = json!((28 * nr).clamp(60, 448));
                vl["data"] = json!({"values": rows});
                let cell = json!({"mark": {"type": "rect", "tooltip": true, "aria": false}, "encoding": {"x": {"field": "col", "type": "ordinal", "title": null, "scale": {"domain": g.cols, "paddingInner": 0.08}, "axis": axis_x(&g.cols)}, "y": y, "color": color}});
                if g.cursor {
                    vl["params"] = json!([{"name": "cursor", "value": g.cols[0]}]);
                    vl["layer"] = json!([cell, cursor_layer(&g.cols)]);
                } else {
                    vl["mark"] = cell["mark"].clone();
                    vl["encoding"] = cell["encoding"].clone();
                }
                kind_words = format!(
                    "A grid: one row per {}, one column per step, coloured by {value_words}",
                    g.noun
                );
            } else {
                // The value axis: log only on positive values, chosen when they span
                // two decades unless the spec says which.
                let (lo, hi) = (worst.map(|w| w.0), best.map(|b| b.0));
                let auto_log = matches!((lo, hi), (Some(l), Some(h)) if l > 0.0 && h >= 100.0 * l);
                let log = match spec.y_scale {
                    Some(YScale::Log) if lo.is_some_and(|l| l <= 0.0) => {
                        return Err(Error::invalid(
                            "chart.y_scale",
                            "a log axis needs every value above 0",
                        ));
                    }
                    Some(YScale::Log) => true,
                    Some(YScale::Linear) => false,
                    None => auto_log,
                };
                let yscale = if log {
                    json!({"type": "log", "domain": domain})
                } else {
                    json!({"domain": domain})
                };
                let line = json!({"mark": {"type": "line", "color": BLUE, "strokeWidth": 2, "invalid": "break-paths-filter-domains"}, "encoding": {"x": {"field": "col", "type": "ordinal", "title": null, "scale": {"domain": g.cols}, "axis": axis_x(&g.cols)}, "y": {"field": "v", "type": "quantitative", "title": null, "scale": yscale, "axis": {"labelColor": LABEL, "tickCount": 3}}}});
                if g.cursor {
                    // A facet cannot hold a layer with its own data, so one small chart per row,
                    // each with the cursor (as the EDA series view).
                    vl["params"] = json!([{"name": "cursor", "value": g.cols[0]}]);
                    vl["vconcat"] = json!((0..nr).map(|r| {
                        let mut ln = line.clone();
                        ln["data"] = json!({"values": rows.iter().filter(|x| x["order"] == r).cloned().collect::<Vec<_>>()});
                        json!({"title": {"text": g.rows[r], "color": INK, "anchor": "start", "fontSize": 12}, "width": 560, "height": 48, "layer": [ln, cursor_layer(&g.cols)]})
                    }).collect::<Vec<_>>());
                } else {
                    vl["data"] = json!({"values": rows});
                    vl["facet"] = json!({"row": {"field": "row", "type": "nominal", "title": null, "sort": {"field": "order", "order": "ascending"}, "header": {"labelColor": INK, "labelAngle": 0, "labelAlign": "left"}}});
                    let mut sp = line;
                    sp["width"] = json!(560);
                    sp["height"] = json!(48);
                    vl["spec"] = sp;
                }
                kind_words = format!(
                    "One small line chart per {}, {value_words}; a break in a line is a gap",
                    g.noun
                );
            }
            values_words = match (best, worst) {
                (Some(b), Some(w)) => format!(
                    "Highest {} ({}, {}). Lowest {} ({}, {}).",
                    fmt_value(b.0, spec.relative),
                    g.rows[b.1],
                    g.cols[b.2],
                    fmt_value(w.0, spec.relative),
                    g.rows[w.1],
                    g.cols[w.2]
                ),
                _ => String::new(),
            };
        }
    }
    let structure = format!(
        "{}. {}. {} {}, {} to {}, {} steps. Blank means nothing was measured. Coverage: {}.",
        spec.title,
        kind_words,
        nr,
        plural(&g.noun, nr),
        g.cols[0],
        g.cols[nc - 1],
        nc,
        coverage_words(g)
    );
    // Blind: a value chart carries no values; its words keep the structure. A
    // coverage bar is structure (counts), so it stays.
    if mode == Disclosure::Blind && spec.kind != ChartKind::CoverageBar {
        vl = Value::Null;
    }
    Ok(Compiled {
        vega_lite: vl,
        text: TextAlt {
            structure,
            values: if mode == Disclosure::Open {
                values_words
            } else {
                String::new()
            },
        },
        marks,
        table: None,
    })
}

#[cfg(test)]
mod axis_tests {
    use super::axis_x;

    #[test]
    fn a_daily_year_labels_months_not_dates() {
        let mut cols = Vec::new();
        for (m, days) in [(10, 31), (11, 30), (12, 31)] {
            for d in 1..=days {
                cols.push(format!("2023-{m:02}-{d:02}"));
            }
        }
        for (m, days) in [
            (1, 31),
            (2, 29),
            (3, 31),
            (4, 30),
            (5, 31),
            (6, 30),
            (7, 31),
            (8, 31),
            (9, 30),
        ] {
            for d in 1..=days {
                cols.push(format!("2024-{m:02}-{d:02}"));
            }
        }
        let ax = axis_x(&cols);
        let vals = ax["values"].as_array().unwrap();
        assert_eq!(vals.len(), 12, "one label per month");
        assert!(vals.iter().all(|v| v.as_str().unwrap().ends_with("-01")));
        assert!(ax["labelExpr"].as_str().unwrap().contains("utcFormat"));
        assert_eq!(ax["labelOverlap"], "greedy");
    }

    #[test]
    fn long_text_labels_turn_and_short_ones_stay_flat() {
        let long: Vec<String> = (0..12).map(|i| format!("Station number {i}")).collect();
        assert_eq!(axis_x(&long)["labelAngle"], -40);
        let years: Vec<String> = (1950..2025).map(|y| y.to_string()).collect();
        let ax = axis_x(&years);
        assert_eq!(ax["labelAngle"], 0);
        assert_eq!(
            ax["values"].as_array().unwrap().len(),
            7,
            "1950 is too near the edge"
        );
    }
}
