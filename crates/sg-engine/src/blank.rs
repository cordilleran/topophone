//! A blank take over opened sources: every field ready, no song assumed. One
//! `time_series` shaper per source on one calendar, no tracks, no layers. The page asks for it and
//! never names a shaper kind itself.
use serde_json::{Value, json};
use sg_core::Error;
use sg_core::cftime::{CivilDate, TimeAxis};
use sg_core::source::SourceDescriptor;
use std::collections::BTreeSet;

/// The engine's limit on a take's steps (`take/shape.rs`).
pub const MAX_STEPS: i64 = 2000;
/// A shaper names at most 16 sites and 16 fields, and a take at most 8 shapers (`take.rs`).
const MAX_PER_SHAPER: usize = 16;
const MAX_SHAPERS: usize = 8;
const BUCKETS: [&str; 4] = ["day", "week", "month", "year"];

/// One source as the blank take reads it: its descriptor, the time variable's name and values.
pub struct Opened<'a> {
    pub d: &'a SourceDescriptor,
    pub time_var: String,
    pub units: String,
    pub calendar: String,
    pub t: Vec<f64>,
}

/// Days since 1970-01-01 in the proleptic Gregorian calendar.
fn day_number(c: &CivilDate) -> i64 {
    let (y, m, d) = (i64::from(c.year), i64::from(c.month), i64::from(c.day));
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn periods(by: &str, a: &CivilDate, b: &CivilDate) -> i64 {
    let (da, db) = (day_number(a), day_number(b));
    // 1970-01-01 was a Thursday: back to Monday.
    let monday = |x: i64| x - (x + 3).rem_euclid(7);
    match by {
        "day" => db - da + 1,
        "week" => (monday(db) - monday(da)) / 7 + 1,
        "month" => {
            (i64::from(b.year) - i64::from(a.year)) * 12 + i64::from(b.month) - i64::from(a.month)
                + 1
        }
        _ => i64::from(b.year) - i64::from(a.year) + 1,
    }
}

fn ymd(c: &CivilDate) -> String {
    format!("{:04}-{:02}-{:02}", c.year, c.month, c.day)
}

/// The fields a take can read: `[site, time]` variables that are not flags, with their statistic
/// and whether they are compass bearings.
fn fields(o: &Opened<'_>) -> Vec<(String, Option<String>, bool)> {
    let site = o.d.site_dim.as_deref().unwrap_or("");
    o.d.variables
        .iter()
        .filter(|(name, v)| {
            **name != o.time_var
                && v.dims.len() == 2
                && v.dims[0] == site
                && v.dims[1] == o.time_var
                && !v.attributes.contains_key("flag_values")
        })
        .map(|(name, v)| {
            (
                name.clone(),
                v.attributes.get("statistic").cloned(),
                v.attributes.get("direction").map(String::as_str) == Some("bearing"),
            )
        })
        .collect()
}

/// A shaper id from a source id: its last dot-free part, letters, digits and '_' only.
fn shaper_id(src: &str, taken: &mut BTreeSet<String>) -> String {
    let last = src.rsplit('.').next().unwrap_or(src);
    let mut base: String = last
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' {
                c
            } else {
                '_'
            }
        })
        .take(24)
        .collect();
    if base.is_empty() || !base.starts_with(|c: char| c.is_ascii_alphabetic()) {
        base = format!("s_{base}");
    }
    let mut id = base.clone();
    let mut n = 2;
    while !taken.insert(id.clone()) {
        id = format!("{base}_{n}");
        n += 1;
    }
    id
}

/// What a person may ask for: a step and a window. Left out, the engine chooses.
#[derive(Debug, Default, Clone)]
pub struct Ask {
    pub by: Option<String>,
    pub from: Option<String>,
    pub to: Option<String>,
}

fn parse_date(p: &str, s: &str) -> Result<CivilDate, Error> {
    let bad = || Error::invalid(p, "a date is YYYY-MM-DD");
    let b = s.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return Err(bad());
    }
    let n = |r: std::ops::Range<usize>| s[r].parse::<u32>().map_err(|_| bad());
    let (year, month, day) = (n(0..4)?, n(5..7)?, n(8..10)?);
    let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
    let dim = [
        31,
        if leap { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    if !(1..=12).contains(&month) || day == 0 || day > dim[month as usize - 1] {
        return Err(bad());
    }
    Ok(CivilDate {
        year: year as i32,
        month: month as u8,
        day: day as u8,
        seconds: 0,
    })
}

/// The blank take, with how many steps it has and the sources' spacing in days.
pub fn blank(sources: &[Opened<'_>], ask: &Ask) -> Result<Value, Error> {
    let mut spans = Vec::new();
    for (i, o) in sources.iter().enumerate() {
        let p = format!("sources[{i}]");
        let axis = TimeAxis::parse(&o.units, &o.calendar)
            .map_err(|e| Error::invalid(&p, format!("time: {e}")))?;
        let dates: Vec<CivilDate> =
            o.t.iter()
                .filter(|x| x.is_finite())
                .map(|x| axis.decode(*x))
                .collect::<Option<_>>()
                .ok_or_else(|| Error::invalid(&p, "a time value could not be decoded"))?;
        let f = fields(o);
        if f.is_empty() || dates.is_empty() {
            continue;
        }
        // The median spacing, in days.
        let mut gaps: Vec<f64> =
            o.t.windows(2)
                .map(|w| (w[1] - w[0]) * axis.unit_seconds / 86_400.0)
                // A repeated or backward time is not a spacing (a zero gap made min_count huge).
                .filter(|g| g.is_finite() && *g > 0.0)
                .collect();
        gaps.sort_by(f64::total_cmp);
        let gap = gaps.get(gaps.len() / 2).copied().unwrap_or(1.0);
        let (first, last) = (
            dates.iter().min_by_key(|c| day_number(c)).copied(),
            dates.iter().max_by_key(|c| day_number(c)).copied(),
        );
        spans.push((
            o,
            f,
            gap,
            first.unwrap_or(dates[0]),
            last.unwrap_or(dates[0]),
        ));
    }
    if spans.is_empty() {
        return Err(Error::invalid(
            "sources",
            "no variable over [site, time] to hear (flags and the time itself are not fields)",
        ));
    }
    let mut first = spans
        .iter()
        .map(|s| s.3)
        .min_by_key(day_number)
        .unwrap_or(spans[0].3);
    let mut last = spans
        .iter()
        .map(|s| s.4)
        .max_by_key(day_number)
        .unwrap_or(spans[0].4);
    if let Some(f) = &ask.from {
        first = parse_date("from", f)?;
    }
    if let Some(t) = &ask.to {
        last = parse_date("to", t)?;
    }
    if day_number(&last) < day_number(&first) {
        return Err(Error::invalid("to", "to comes before from"));
    }
    let gap = spans.iter().map(|s| s.2).fold(0.0_f64, f64::max);
    let floor = if gap <= 1.5 {
        0
    } else if gap <= 8.0 {
        1
    } else if gap <= 32.0 {
        2
    } else {
        3
    };
    let by = match ask.by.as_deref() {
        Some(b) => {
            let k = BUCKETS
                .iter()
                .position(|x| *x == b)
                .ok_or_else(|| Error::invalid("by", "by is day, week, month or year"))?;
            // A step finer than the data is mostly rests: refused, with the spacing named.
            if k < floor {
                return Err(Error::invalid(
                    "by",
                    format!(
                        "the sources are about {} days apart: by {b} would be mostly rests; {} or longer",
                        gap.round(),
                        BUCKETS[floor]
                    ),
                ));
            }
            let n = periods(b, &first, &last);
            if n > MAX_STEPS {
                return Err(Error::invalid(
                    "by",
                    format!(
                        "{n} steps; the limit is {MAX_STEPS}: a shorter window, or a longer step"
                    ),
                ));
            }
            BUCKETS[k]
        }
        None => BUCKETS
            .iter()
            .enumerate()
            .find(|(i, b)| *i >= floor && periods(b, &first, &last) <= MAX_STEPS)
            .map(|x| *x.1)
            .ok_or_else(|| {
                Error::invalid(
                    "sources",
                    format!(
                        "{} to {} is more than {MAX_STEPS} years",
                        ymd(&first),
                        ymd(&last)
                    ),
                )
            })?,
    };
    // A sum over part of a period is not the period's: it needs the shortest period's values.
    let shortest = match by {
        "day" => 1.0,
        "week" => 7.0,
        "month" => 28.0,
        _ => 365.0,
    };
    // A shaper names at most 16 sites and 16 fields: larger sources are split into groups, and
    // a take past 8 shapers is refused with the numbers.
    let groups: usize = spans
        .iter()
        .map(|(o, f, ..)| {
            o.d.sites.len().div_ceil(MAX_PER_SHAPER) * f.len().div_ceil(MAX_PER_SHAPER)
        })
        .sum();
    if groups > MAX_SHAPERS {
        return Err(Error::invalid(
            "sources",
            format!(
                "these sources need {groups} groups of at most {MAX_PER_SHAPER} places and {MAX_PER_SHAPER} fields; a take holds {MAX_SHAPERS}: open fewer files, or reduce the fields or places first"
            ),
        ));
    }
    let mut taken = BTreeSet::new();
    let mut shapers: Vec<Value> = Vec::new();
    for (o, f, g, _, _) in &spans {
        let per = ((shortest / g.max(1e-9)).floor() as u32).max(1);
        let sites: Vec<String> = o.d.sites.iter().map(|s| s.id.clone()).collect();
        for site_group in sites.chunks(MAX_PER_SHAPER) {
            for field_group in f.chunks(MAX_PER_SHAPER) {
                let fields: Vec<Value> = field_group
                    .iter()
                    .map(|(name, stat, bearing)| {
                        // A bearing is circular: its mean is not a direction, so a step keeps
                        // its last bearing.
                        let stat = if *bearing {
                            "last"
                        } else {
                            match stat.as_deref() {
                                Some("sum" | "count") => "sum",
                                Some("minimum") => "lowest",
                                Some("median") => "median",
                                Some("maximum") => "highest",
                                _ => "mean",
                            }
                        };
                        let mut x = json!({"id": name, "variable": name, "stat": stat});
                        if stat == "sum" {
                            x["min_count"] = json!(per);
                        }
                        x
                    })
                    .collect();
                shapers.push(json!({"kind": "time_series", "id": shaper_id(&o.d.id, &mut taken), "source": o.d.id,
                   "time_variable": o.time_var, "sites": site_group,
                   "bucket": {"by": by}, "from": ymd(&first), "to": ymd(&last), "fields": fields}));
            }
        }
    }
    let lead = format!(
        "{}.{}",
        shapers[0]["id"].as_str().unwrap_or_default(),
        shapers[0]["fields"][0]["id"].as_str().unwrap_or_default()
    );
    let take = json!({"schema": "sg-take/3", "id": "blank", "title": "Blank take", "shapers": shapers,
        "clock": {"step_seconds": 0.25, "lead_in_seconds": 1.0},
        "harmony": {"root_midi": 48, "scale": [0, 2, 4, 7, 9]},
        "derive": [], "tracks": [], "bars": {"values": lead, "coverage": lead}});
    let choices: Vec<&str> = BUCKETS[floor..]
        .iter()
        .copied()
        .filter(|b| periods(b, &first, &last) <= MAX_STEPS)
        .collect();
    Ok(json!({"take": take, "steps": periods(by, &first, &last),
        "spacing_days": (gap * 1000.0).round() / 1000.0, "choices": choices}))
}
