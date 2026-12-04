//! The words for one bar, as the page says them, the CLI prints them and an agent reads them.
//! In blind mode only the label, the count of voices and their names (structure) are spoken.
use sg_core::score::{Disclosure, Score};

fn pct(x: f64) -> String {
    format!("{}%", (x * 100.0).round() as i64)
}

pub fn bar(score: &Score, i: usize, mode: Disclosure) -> Option<String> {
    let b = score.bars.get(i)?;
    let nv = score.bar_range().len();
    let noun = &score.voice_noun;
    let plural = |n: usize| {
        if n == 1 {
            noun.clone()
        } else {
            format!("{noun}s")
        }
    };
    let mut s = format!(
        "{}. {} of {} {} with a value.",
        b.label,
        b.coverage,
        nv,
        plural(nv)
    );
    // Snow Course's pillow can sound in a winter no course was surveyed.
    let pillow = (score.plan_kind == "snow_course/1")
        .then(|| score.piece["pillow_apr1"][i].as_f64())
        .flatten();
    if b.coverage == 0 && pillow.is_none() {
        s.push_str(" A rest: nothing was measured.");
        return Some(s);
    }
    if mode == Disclosure::Blind {
        if pillow.is_some() {
            s.push_str(" The pillow has a value.");
        }
        return Some(s);
    }
    if let Some(m) = b.summary {
        let for_day = if score.summary_words.ends_with("for the day") {
            " for the day"
        } else {
            ""
        };
        s.push_str(&format!(
            " The median {noun} is at {} of usual{for_day}.",
            pct(m)
        ));
    }
    // Snow Course adds its leanest course and the pillow, from its own block.
    if score.plan_kind == "snow_course/1" {
        let ratio = score.piece["ratio"][i].as_array();
        let lean = ratio.and_then(|r| {
            r.iter()
                .enumerate()
                .filter_map(|(k, x)| x.as_f64().map(|x| (x, k)))
                .min_by(|a, b| a.0.total_cmp(&b.0))
        });
        if let Some((r, k)) = lean.filter(|_| b.coverage > 1) {
            s.push_str(&format!(" Leanest: {}, {}.", score.voices[k].name, pct(r)));
        }
        if let Some(p) = pillow {
            s.push_str(&format!(" Pillow {} millimetres.", p.round() as i64));
        }
    }
    Some(s)
}

/// One voice's row in the panel. `state` is for styling only (the page never tests a value):
/// `value`, `zero`, `absent`, or `blind`.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct PanelRow {
    pub voice: usize,
    pub name: String,
    pub value_text: String,
    pub share_text: String,
    /// The share as a number, open mode only (the map sizes a dot by it).
    pub share: Option<f64>,
    pub state: &'static str,
}

/// Everything the canvas shows for one bar, in the engine's words (carried by
/// `score.describe`, not a command of its own).
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Panel {
    pub heading: String,
    pub count_line: String,
    pub columns: [String; 3],
    pub rows: Vec<PanelRow>,
    pub extra_lines: Vec<String>,
}

pub fn cap_first(s: &str) -> String {
    cap(s)
}

fn cap(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map(|f| f.to_uppercase().chain(c).collect())
        .unwrap_or_default()
}

fn short_value(x: f64) -> String {
    if x.abs() >= 100.0 || x.fract() == 0.0 {
        format!("{}", x.round() as i64)
    } else if x.abs() >= 10.0 {
        format!("{x:.1}")
    } else {
        format!("{x:.2}")
    }
}

/// The share of usual for voice `k` at bar `i`, as the piece defines it.
fn share(score: &Score, i: usize, k: usize) -> Option<f64> {
    match score.plan_kind {
        "snow_course/1" => score.piece["ratio"][i][k].as_f64(),
        _ => {
            let x = score.bars.get(i)?.values.get(k).copied().flatten()?;
            let u = score.piece["usual_by_bar"][i][k]
                .as_f64()
                .filter(|u| *u > 0.0)?;
            Some(x / u).filter(|r| r.is_finite())
        }
    }
}

pub fn panel(score: &Score, i: usize, mode: Disclosure) -> Option<Panel> {
    let b = score.bars.get(i)?;
    let nv = score.bar_range().len();
    let blind = mode == Disclosure::Blind;
    let noun = &score.voice_noun;
    let plural = if nv == 1 {
        noun.clone()
    } else {
        format!("{noun}s")
    };
    let snow = score.plan_kind == "snow_course/1";
    let (heading, units) = if snow {
        (
            format!("April 1 snow, winter of {}", b.label),
            "mm".to_string(),
        )
    } else {
        let u = score
            .value_words
            .split_once(", ")
            .map_or("value", |x| x.1)
            .to_string();
        (
            format!(
                "{}, {}",
                cap(score.value_words.split(',').next().unwrap_or("value")),
                b.label
            ),
            u,
        )
    };
    let measured = if snow { "surveyed" } else { "with a value" };
    let mut count_line = format!("{} of {nv} {plural} {measured}", b.coverage);
    if let (false, Some(m)) = (blind, b.summary) {
        let for_day = if score.summary_words.ends_with("for the day") {
            " for the day"
        } else {
            ""
        };
        count_line.push_str(&format!(" · median {} of usual{for_day}", pct(m)));
    }
    let rows = score
        .bar_range()
        .map(|k| {
            let v = b.values.get(k).copied().flatten();
            let sh = share(score, i, k);
            let state = match (blind, v) {
                (true, _) => "blind",
                (_, None) => "absent",
                (_, Some(0.0)) => "zero",
                _ => "value",
            };
            PanelRow {
                voice: k,
                name: format!("{}. {}", k + 1, score.voices[k].name),
                value_text: match (blind, v) {
                    (true, _) => "·".into(),
                    (_, None) => {
                        if snow {
                            "no survey".into()
                        } else {
                            "no value".into()
                        }
                    }
                    (_, Some(x)) => short_value(x),
                },
                share_text: if blind {
                    String::new()
                } else {
                    sh.map(pct).unwrap_or_default()
                },
                share: if blind { None } else { sh },
                state,
            }
        })
        .collect();
    let mut extra_lines = Vec::new();
    if snow {
        match (blind, score.piece["pillow_apr1"][i].as_f64()) {
            (true, Some(_)) => extra_lines.push("The pillow has a value.".to_string()),
            (false, Some(p)) => {
                extra_lines.push(format!("Snow pillow, April 1: {} mm", p.round() as i64))
            }
            _ => {}
        }
    }
    Some(Panel {
        heading,
        count_line,
        columns: [cap(noun), units, "of usual".into()],
        rows,
        extra_lines,
    })
}

/// The listening guide for a score: what one hears, from the piece (structure only).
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

pub fn legend(score: &Score) -> Vec<String> {
    let mut out = piece_legend(score);
    // A fused take: name the layers beyond the bars' own voices.
    if score.bar_voices.is_some() && score.tracks.len() > 1 {
        let names: Vec<&str> = score.tracks[1..].iter().map(|t| t.name.as_str()).collect();
        out.push(format!(
            "This take adds more layers: {}. The words for each step speak for the {}s.",
            names.join("; "),
            score.voice_noun
        ));
    }
    out
}

fn piece_legend(score: &Score) -> Vec<String> {
    let n = score.bars.len();
    let first = score
        .bars
        .first()
        .map(|b| b.label.clone())
        .unwrap_or_default();
    let last = score
        .bars
        .last()
        .map(|b| b.label.clone())
        .unwrap_or_default();
    let step = score.bars.first().map(|b| b.dur).unwrap_or(0.0);
    match score.plan_kind {
        "snow_course/1" => vec![
            format!("One bar is one winter, {step} seconds each, from {first} to {last}."),
            "Each snow course is a harp voice. Higher courses play higher, and voices sit left to right from west to east.".into(),
            "More notes mean more snow than that course's usual April 1 (its median). A figure that falls means less than usual.".into(),
            "A rest means nobody surveyed the course near April 1. A low, dry pluck means they did, and the ground was bare.".into(),
            "The cello drone starts once three courses are sounding. It drops a third in lean winters, when the courses' median is under 80% of usual.".into(),
            "The breath is the snow pillow: the winter's daily build and melt, where it has a record.".into(),
            "When courses drop out, that is a change in who measured, not in the snow.".into(),
            "The trends are description, not attribution.".into(),
        ],
        "time_series/1" => {
            let m = score.piece["step_minutes"].as_u64().unwrap_or(0);
            if let Some(noun) = score.piece["bucket"].as_str() {
                let month = score.piece["year_start_month"].as_u64().filter(|m| *m > 1);
                let name = match month.and_then(|m| MONTHS.get(m as usize - 1)) {
                    Some(m) => format!(" A year runs from {m} and is named by the year it ends."),
                    None if noun == "week" => " A week runs from Monday, its label.".into(),
                    None => String::new(),
                };
                return vec![
                    format!("One bar is one {noun}, {step} seconds each, {n} {noun}s from {first} to {last}.{name}"),
                    format!("Each track reads one value of each {} over that {noun}.", score.voice_noun),
                    format!("A rest means too few values in that {noun}."),
                ];
            }
            let long = match m {
                _ if m >= 60 && m.is_multiple_of(60) => {
                    format!("{} {}", m / 60, if m == 60 { "hour" } else { "hours" })
                }
                _ => format!("{m} minutes"),
            };
            vec![
                format!("One bar is one step of {long}, {step} seconds each, {n} steps from {first} to {last}."),
                format!("Each track reads one value of each {} at that step.", score.voice_noun),
                "A rest means no value at that step.".into(),
            ]
        }
        _ => {
            // Gated on the plan's own rule, never on a field that might be present.
            let usual = match (score.piece["usual"].as_str(), score.piece["usual_years"].as_array(), score.piece["usual_n"].as_u64()) {
                (Some("record_day"), Some(y), Some(n)) if y.len() == 2 => {
                    let span = y[1].as_i64().unwrap_or(0) - y[0].as_i64().unwrap_or(0) + 1;
                    if span == n as i64 {
                        format!("Usual is the median for that calendar day over water years {} to {}, including this one.", y[0], y[1])
                    } else {
                        format!("Usual is the median for that calendar day over the {n} complete water years between {} and {}, including this one.", y[0], y[1])
                    }
                }
                _ => "Usual is the gauge's median over this year.".into(),
            };
            vec![
                format!("One bar is one day, {step} seconds each, {n} days from {first} to {last}."),
                format!("Each {} is a synthesised organ voice, panned west to east.", score.voice_noun),
                format!("Pitch and weight show the day's value within that {}'s own year, so pitch does not compare one {} with another.", score.voice_noun, score.voice_noun),
                "A rest means no value that day.".into(),
                usual,
            ]
        }
    }
}
