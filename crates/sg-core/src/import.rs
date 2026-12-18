//! A long table and the person's answers to an `sg-source-json/2` source. The
//! page asks and shows; this converts, so the studio and `sgu import` cannot differ. Nothing is
//! guessed: a question the reader asked must be answered, every text in a value column must be
//! named (a gap, a flag, or a stop), and a time or place that cannot be read refuses the table
//! with its row, line and column.
use crate::Error;
use crate::source::{DIRECTIONS, STAMPS, STATISTICS, valid_id};
use crate::table::{Cell, DateForm, Decimal, Options, Table, parse_stamp, read};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// What the person said about one table.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Answers {
    /// The source's id (letters, digits and underscores).
    pub id: String,
    /// The file's name, kept as a hint.
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub delimiter: Option<char>,
    #[serde(default)]
    pub decimal: Option<Decimal>,
    pub time: Time,
    /// A place column (several stations in one table), or one place for the whole table.
    #[serde(default)]
    pub place: Place,
    #[serde(default)]
    pub values: Vec<ValueCol>,
    /// Columns of labels, not amounts (a quality code, a land cover, frozen or not).
    #[serde(default)]
    pub categories: Vec<CategoryCol>,
    #[serde(default)]
    pub licence: Option<String>,
    #[serde(default)]
    pub credit: Option<String>,
    #[serde(default)]
    pub address: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Time {
    pub column: String,
    /// The form the dates are written in; or `count`, for a time written as a count.
    #[serde(default)]
    pub form: Option<DateForm>,
    /// A time written as a count of years, months or days from a start (a model's year 0 to 149).
    #[serde(default)]
    pub count: Option<Count>,
    /// What a stamp marks: start, end or instant.
    #[serde(default)]
    pub stamp: Option<String>,
    /// Minutes east of UTC for times written without a zone; left out, they are read as written.
    #[serde(default)]
    pub zone: Option<i32>,
    /// A column naming each row's zone (USGS `tz_cd`: PST, PDT), with what each name is in
    /// minutes east of UTC. Every name in the column must be given.
    #[serde(default)]
    pub zone_column: Option<String>,
    #[serde(default)]
    pub zones: BTreeMap<String, i32>,
}

/// A count of `unit`s from 1 January of the year `from`: 0 is that day.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Count {
    /// year, month or day.
    pub unit: String,
    pub from: i32,
}

/// How the rows that share a time at one place become one value (a statistic's own word).
pub const COMBINE: [&str; 5] = ["sum", "mean", "maximum", "minimum", "count"];

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Place {
    #[serde(default)]
    pub column: Option<String>,
    /// The places: one for the table, or one per value in the place column (matched by `id`).
    #[serde(default)]
    pub sites: Vec<SiteAnswer>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SiteAnswer {
    pub id: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub lat: Option<f64>,
    #[serde(default)]
    pub lon: Option<f64>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ValueCol {
    pub column: String,
    /// The variable's name in the source.
    pub name: String,
    #[serde(default)]
    pub long_name: Option<String>,
    #[serde(default)]
    pub units: Option<String>,
    /// point (a reading), mean, median, sum, minimum, maximum, count.
    #[serde(default)]
    pub statistic: Option<String>,
    /// up, down or bearing.
    #[serde(default)]
    pub direction: Option<String>,
    /// What each text in the column is: `gap`, `flag` (with a meaning and an optional value), or
    /// left out, which refuses the table.
    #[serde(default)]
    pub texts: BTreeMap<String, TextAs>,
    /// `gap`: every text not named in `texts` is a gap, counted in the variable's `texts_as_gaps`.
    /// Left out, such a text refuses the table, as before.
    #[serde(default)]
    pub other_texts: Option<String>,
    /// A column of codes beside the values (A, P, e...): each becomes a flag of its own.
    #[serde(default)]
    pub flag_column: Option<String>,
    /// Numbers that mean "no value" (a code such as -9999): each becomes a gap.
    #[serde(default)]
    pub missing: Vec<f64>,
    /// Several rows at one time and place (storms in a year): how they become one value. Left
    /// out, such rows refuse the table.
    #[serde(default)]
    pub combine: Option<String>,
}

/// A column of labels: kept as a CF flag variable (a code a label, 0 none), never as a number
/// that is higher or lower. At most 16 labels.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CategoryCol {
    pub column: String,
    pub name: String,
    #[serde(default)]
    pub long_name: Option<String>,
    /// What each label as written is called (`A` is `approved`); left out, the label as written.
    #[serde(default)]
    pub labels: BTreeMap<String, String>,
    /// Rows that share a time: `count` makes a count of each label; left out, they must agree.
    #[serde(default)]
    pub combine: Option<String>,
}

/// A category column holds at most this many labels (the engine's flag limit).
pub const MAX_LABELS: usize = 16;

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "as", rename_all = "lowercase", deny_unknown_fields)]
pub enum TextAs {
    Gap,
    Flag {
        meaning: String,
        /// The value it stands for (a trace is 0); left out, the step is a gap with a flag.
        #[serde(default)]
        value: Option<f64>,
    },
}

fn col(t: &Table, name: &str, what: &str) -> Result<usize, Error> {
    t.header.iter().position(|h| h == name).ok_or_else(|| {
        Error::invalid(
            what,
            format!(
                "the table has no column {name:?}; it has {}",
                t.header.join(", ")
            ),
        )
    })
}

fn short(path: &str, v: &str) -> Result<String, Error> {
    let v = v.trim();
    if v.is_empty() || v.chars().count() > 300 || v.chars().any(char::is_control) {
        return Err(Error::invalid(
            path,
            "1 to 300 characters, with no control characters",
        ));
    }
    Ok(v.to_string())
}

/// The day number (days since 1970-01-01) and the fraction of a day, in UTC where a zone is known.
fn instant(s: &crate::table::Stamp, zone: Option<i32>) -> f64 {
    let day = days(s.year, s.month, s.day) as f64;
    let secs = f64::from(s.seconds.unwrap_or(0));
    let off = s.offset.or(zone).unwrap_or(0);
    day + (secs - f64::from(off) * 60.0) / 86_400.0
}

/// Converts one table. Returns the source file as JSON (`sg-source-json/2`).
pub fn to_source(text: &str, a: &Answers) -> Result<Value, Error> {
    valid_id("id", &a.id)?;
    let t = read(
        text,
        &Options {
            delimiter: a.delimiter,
            decimal: a.decimal,
            text_columns: a.place.column.iter().cloned().collect(),
        },
    )?;
    if t.decimal.is_none() {
        return Err(Error::invalid(
            "decimal",
            "say whether the comma is a decimal mark or separates thousands: the table cannot say",
        ));
    }
    if let Some(s) = &a.time.stamp
        && !STAMPS.contains(&s.as_str())
    {
        return Err(Error::invalid(
            "time.stamp",
            format!("stamp is one of {}", STAMPS.join(", ")),
        ));
    }
    let tc = col(&t, &a.time.column, "time.column")?;
    let pc = a
        .place
        .column
        .as_deref()
        .map(|c| col(&t, c, "place.column"))
        .transpose()?;
    if a.values.is_empty() && a.categories.is_empty() {
        return Err(Error::invalid(
            "values",
            "name at least one value or category column",
        ));
    }
    // Times: every row's, read in the one form the person chose, or as a count from a start.
    let count = match (&a.time.form, &a.time.count) {
        (Some(_), None) => None,
        (None, Some(c)) => {
            if !["year", "month", "day"].contains(&c.unit.as_str()) {
                return Err(Error::invalid(
                    "time.count.unit",
                    "a count is of years, months or days",
                ));
            }
            if !(-9999..=9999).contains(&c.from) {
                return Err(Error::invalid(
                    "time.count.from",
                    "the count starts in a year from -9999 to 9999",
                ));
            }
            Some(c)
        }
        _ => {
            return Err(Error::invalid(
                "time",
                "say the form the dates are written in, or that the time is a count from a start",
            ));
        }
    };
    let zc = a
        .time
        .zone_column
        .as_deref()
        .map(|c| col(&t, c, "time.zone_column"))
        .transpose()?;
    if zc.is_some() && count.is_some() {
        return Err(Error::invalid(
            "time.zone_column",
            "a count has no time zone",
        ));
    }
    for (name, m) in &a.time.zones {
        if !(-16 * 60..=16 * 60).contains(m) {
            return Err(Error::invalid(
                "time.zones",
                format!("{name:?}: a zone is from -960 to 960 minutes east of UTC"),
            ));
        }
    }
    let mut times = Vec::with_capacity(t.rows.len());
    for (k, r) in t.rows.iter().enumerate() {
        let w = match &r[tc] {
            Cell::Empty => {
                return Err(Error::invalid(
                    "time",
                    format!("{} has no time", t.place(k, tc)),
                ));
            }
            Cell::Number(v) => format!("{v}"),
            Cell::Text(s) => s.trim().to_string(),
        };
        if let Some(c) = count {
            times.push(counted(&r[tc], c).ok_or_else(|| {
                Error::invalid(
                    "time",
                    format!(
                        "{}: {w:?} is not a {}count of {}s",
                        t.place(k, tc),
                        if c.unit == "day" { "" } else { "whole " },
                        c.unit
                    ),
                )
            })?);
            continue;
        }
        let form = a.time.form.unwrap_or(DateForm::YearFirst);
        let s = parse_stamp(&w, form).ok_or_else(|| {
            Error::invalid(
                "time",
                format!(
                    "{}: {w:?} is not a date in the form chosen ({form:?})",
                    t.place(k, tc)
                ),
            )
        })?;
        let zone = match zc {
            None => a.time.zone,
            Some(zc) => {
                let z = match &r[zc] {
                    Cell::Text(x) => x.trim().to_string(),
                    Cell::Number(x) => format!("{x}"),
                    Cell::Empty => {
                        return Err(Error::invalid(
                            "time.zones",
                            format!("{} has no zone", t.place(k, zc)),
                        ));
                    }
                };
                Some(*a.time.zones.get(&z).ok_or_else(|| {
                    Error::invalid(
                        "time.zones",
                        format!(
                            "say what zone {z:?} is in minutes east of UTC (first at {})",
                            t.place(k, zc)
                        ),
                    )
                })?)
            }
        };
        times.push(instant(&s, zone));
    }
    // Places: from the column, matched to the answers; or the one place.
    let mut sites: Vec<Value> = Vec::new();
    let site_json = |s: &SiteAnswer| -> Result<Value, Error> {
        valid_id("place.sites.id", &s.id)?;
        let mut o = json!({"id": s.id, "name": s.name.clone().unwrap_or_else(|| s.id.clone())});
        match (s.lat, s.lon) {
            (Some(la), Some(lo)) => {
                o["lat"] = json!(la);
                o["lon"] = json!(lo);
            }
            (None, None) => {}
            _ => {
                return Err(Error::invalid(
                    "place.sites",
                    format!("{}: give both lat and lon, or neither", s.id),
                ));
            }
        }
        Ok(o)
    };
    let mut renamed_sites = 0usize;
    let site_of: Vec<usize> = match pc {
        None => {
            let s = match a.place.sites.as_slice() {
                [] => SiteAnswer {
                    id: a.id.clone(),
                    name: a.name.clone(),
                    lat: None,
                    lon: None,
                },
                [one] => one.clone(),
                _ => {
                    return Err(Error::invalid(
                        "place.sites",
                        "one place for a table with no place column",
                    ));
                }
            };
            sites.push(site_json(&s)?);
            vec![0; t.rows.len()]
        }
        Some(pc) => {
            let mut index: BTreeMap<String, usize> = BTreeMap::new();
            let mut ids = Vec::with_capacity(t.rows.len());
            for (k, r) in t.rows.iter().enumerate() {
                let w = match &r[pc] {
                    Cell::Empty => {
                        return Err(Error::invalid(
                            "place",
                            format!("{} has no place", t.place(k, pc)),
                        ));
                    }
                    Cell::Number(v) => format!("{v}"),
                    Cell::Text(s) => s.trim().to_string(),
                };
                let next = index.len();
                ids.push(*index.entry(w).or_insert(next));
            }
            let mut order: Vec<(&String, &usize)> = index.iter().collect();
            order.sort_by_key(|(_, i)| **i);
            let mut used: Vec<String> = a.place.sites.iter().map(|s| s.id.clone()).collect();
            for (w, _) in order {
                let s = a
                    .place
                    .sites
                    .iter()
                    .find(|s| &s.id == w || s.name.as_deref() == Some(w.as_str()));
                let s = match s {
                    Some(s) => s.clone(),
                    None => {
                        let slug: String = w
                            .chars()
                            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
                            .take(56)
                            .collect();
                        let slug = if slug.starts_with(|c: char| c.is_ascii_alphabetic()) {
                            slug
                        } else {
                            format!("s_{slug}")
                        };
                        // Two names that make one id (Sité A, Sitè A) each keep a place.
                        let mut id = slug.clone();
                        let mut k = 2;
                        while used.contains(&id) {
                            id = format!("{slug}_{k}");
                            k += 1;
                        }
                        if id != slug {
                            renamed_sites += 1;
                        }
                        used.push(id.clone());
                        SiteAnswer {
                            id,
                            name: Some(w.clone()),
                            lat: None,
                            lon: None,
                        }
                    }
                };
                sites.push(site_json(&s)?);
            }
            ids
        }
    };
    // The time axis: the stamps present, in order (a monthly table stays monthly).
    let mut axis: Vec<f64> = times.clone();
    axis.sort_by(f64::total_cmp);
    axis.dedup();
    let pos = |x: f64| axis.binary_search_by(|p| p.total_cmp(&x)).unwrap_or(0);
    let n = axis.len();
    let ns = sites.len();
    // Two rows for one place and time would silently overwrite: refused, unless every value
    // says how such rows combine.
    let mut seen: BTreeMap<(usize, usize), usize> = BTreeMap::new();
    let mut shared = 0usize;
    let mut first_pair = None;
    for (k, (&x, &s)) in times.iter().zip(&site_of).enumerate() {
        if let Some(j) = seen.insert((s, pos(x)), k) {
            shared += 1;
            first_pair.get_or_insert((j, k));
        }
    }
    if let Some((j, k)) = first_pair
        && let Some(v) = a.values.iter().find(|v| v.combine.is_none())
    {
        return Err(Error::invalid(
            "time",
            format!(
                "{} and {} have the same time and place ({shared} rows share a time with another): say how they combine for {:?} (a sum, a mean, the highest, the lowest or a count)",
                t.place(j, tc),
                t.place(k, tc),
                v.column
            ),
        ));
    }
    let Some(&first) = axis.first() else {
        return Err(Error::invalid("rows", "the table has a header and no rows"));
    };
    let first = first.floor() as i64;
    let origin = ymd(first);
    let mut variables = serde_json::Map::new();
    let mut arrays = serde_json::Map::new();
    let mut time_attrs = json!({"calendar": "proleptic_gregorian"});
    if let Some(c) = count {
        // Said on the time itself: the calendar dates are a count's stand-ins, not real dates.
        time_attrs["counted"] = json!(format!(
            "{}s from {}: {} 0 is {}-01-01",
            c.unit, c.from, a.time.column, c.from
        ));
    }
    variables.insert(
        "time".into(),
        json!({"dims": ["time"], "dtype": "f64", "units": format!("days since {origin}"), "attributes": time_attrs}),
    );
    arrays.insert(
        "time".into(),
        json!(
            axis.iter()
                .map(|x| to_second(x - first as f64))
                .collect::<Vec<_>>()
        ),
    );
    let mut notes = vec![format!(
        "from {}: time {:?} ({})",
        a.name.as_deref().unwrap_or("a table"),
        a.time.column,
        match count {
            Some(c) => format!("a count of {}s from {}", c.unit, c.from),
            None => format!("{:?}", a.time.form.unwrap_or(DateForm::YearFirst)),
        }
    )];
    if renamed_sites > 0 {
        notes.push(format!(
            "{renamed_sites} place names made the same id as another, so a number was added (_2, _3)"
        ));
    }
    if let Some(c) = &a.time.zone_column {
        let z: Vec<String> = a
            .time
            .zones
            .iter()
            .map(|(k, m)| format!("{k} {m}"))
            .collect();
        notes.push(format!(
            "zone from column {c:?} ({} minutes east of UTC)",
            z.join(", ")
        ));
    }
    if shared > 0 {
        notes.push(format!("{shared} rows shared a time and were combined"));
    }
    let mut names: Vec<&str> = vec!["time"];
    // What the person said of the whole table: on every variable made, values and categories.
    let mut shared = serde_json::Map::new();
    if let Some(s) = &a.time.stamp {
        shared.insert("stamp".into(), json!(s));
    }
    for (k, val) in [
        ("licence", &a.licence),
        ("credit", &a.credit),
        ("address", &a.address),
    ] {
        if let Some(x) = val {
            shared.insert(k.into(), json!(short(k, x)?));
        }
    }
    for (vi, v) in a.values.iter().enumerate() {
        // A flag's meaning is a word or two: never empty, no control characters (it is joined
        // with spaces into flag_meanings, so an empty one would shift every later meaning).
        for (k, x) in &v.texts {
            if let TextAs::Flag { meaning, .. } = x {
                let m = meaning.split_whitespace().collect::<Vec<_>>().join("_");
                if m.is_empty() || m.chars().count() > 40 || m.chars().any(char::is_control) {
                    return Err(Error::invalid(
                        format!("values[{vi}].texts"),
                        format!("the meaning of {k:?} in {:?} is 1 to 40 letters", v.column),
                    ));
                }
            }
        }
        let path = format!("values[{vi}]");
        valid_id(&format!("{path}.name"), &v.name)?;
        if names.contains(&v.name.as_str())
            || a.values
                .iter()
                .any(|w| format!("{}_flag", w.name) == v.name)
        {
            return Err(Error::invalid(
                format!("{path}.name"),
                format!("{:?} is used twice", v.name),
            ));
        }
        names.push(&v.name);
        let vc = col(&t, &v.column, &format!("{path}.column"))?;
        if vc == tc || Some(vc) == pc || Some(vc) == zc {
            return Err(Error::invalid(
                format!("{path}.column"),
                format!("{:?} is the time or place column", v.column),
            ));
        }
        let fc = v
            .flag_column
            .as_deref()
            .map(|c| col(&t, c, &format!("{path}.flag_column")))
            .transpose()?;
        let mut vals: Vec<Option<f64>> = vec![None; ns * n];
        let mut flags: Vec<u32> = vec![0; ns * n];
        let mut meanings: Vec<String> = Vec::new();
        let mut flag_of = |m: &str| -> u32 {
            let m = m.split_whitespace().collect::<Vec<_>>().join("_");
            match meanings.iter().position(|x| *x == m) {
                Some(i) => i as u32 + 1,
                None => {
                    meanings.push(m);
                    meanings.len() as u32
                }
            }
        };
        let combine = match v.combine.as_deref() {
            None => None,
            Some(c) if COMBINE.contains(&c) => Some(c),
            Some(_) => {
                return Err(Error::invalid(
                    format!("{path}.combine"),
                    format!("combine is one of {}", COMBINE.join(", ")),
                ));
            }
        };
        if combine.is_some() && fc.is_some() {
            return Err(Error::invalid(
                format!("{path}.combine"),
                format!(
                    "codes in {:?} cannot be combined: leave the code column out",
                    v.column
                ),
            ));
        }
        if let (Some(c), Some(s)) = (combine, &v.statistic)
            && c != s
        {
            return Err(Error::invalid(
                format!("{path}.statistic"),
                format!("rows combined as a {c} make a {c}, not a {s}"),
            ));
        }
        // Combining: each cell's rows, then one value (the count of readings, gaps left out).
        let mut acc: Vec<(usize, f64, f64, f64, bool)> = if combine.is_some() {
            vec![(0, 0.0, f64::INFINITY, f64::NEG_INFINITY, false); ns * n]
        } else {
            Vec::new()
        };
        let mut unnamed: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
        let other_gap = match v.other_texts.as_deref() {
            None => false,
            Some("gap") => true,
            Some(_) => {
                return Err(Error::invalid(
                    format!("{path}.other_texts"),
                    "other_texts is gap, or left out",
                ));
            }
        };
        // Cells of text that became gaps (named a gap, or other texts), said when other_texts is.
        let mut text_gaps = 0usize;
        for (k, r) in t.rows.iter().enumerate() {
            let at = site_of[k] * n + pos(times[k]);
            if combine.is_some() {
                let e = &mut acc[at];
                e.4 = true;
                match &r[vc] {
                    Cell::Number(x) if !v.missing.contains(x) => {
                        e.0 += 1;
                        e.1 += x;
                        e.2 = e.2.min(*x);
                        e.3 = e.3.max(*x);
                    }
                    Cell::Text(s) => {
                        match v.texts.get(s.as_str()).or_else(|| v.texts.get(s.trim())) {
                            Some(TextAs::Gap) => text_gaps += 1,
                            Some(TextAs::Flag { .. }) => {
                                return Err(Error::invalid(
                                    format!("{path}.texts"),
                                    format!(
                                        "{s:?} in {:?} is a flag, and flags cannot be combined: name it a gap",
                                        v.column
                                    ),
                                ));
                            }
                            None if other_gap => text_gaps += 1,
                            None => {
                                let e = unnamed.entry(s.as_str()).or_insert((0, k));
                                e.0 += 1;
                            }
                        }
                    }
                    _ => {}
                }
                continue;
            }
            match &r[vc] {
                Cell::Empty => {}
                Cell::Number(x) if v.missing.contains(x) => {}
                Cell::Number(x) => vals[at] = Some(*x),
                Cell::Text(s) => match v.texts.get(s.as_str()).or_else(|| v.texts.get(s.trim())) {
                    Some(TextAs::Gap) => text_gaps += 1,
                    Some(TextAs::Flag { meaning, value }) => {
                        vals[at] = *value;
                        flags[at] = flag_of(meaning);
                    }
                    None if other_gap => text_gaps += 1,
                    None => {
                        let e = unnamed.entry(s.as_str()).or_insert((0, k));
                        e.0 += 1;
                    }
                },
            }
            // A code column may hold words ("A", "P e") or numbers (1, 2, 9): both are codes.
            let code = fc.and_then(|fc| match &r[fc] {
                Cell::Text(c) if !c.trim().is_empty() => Some(c.clone()),
                Cell::Number(x) => Some(format!("code_{x}").replace(['.', '-'], "_")),
                _ => None,
            });
            if let Some(code) = code
                && flags[at] == 0
            {
                flags[at] = flag_of(&code);
            }
        }
        if let Some(c) = combine {
            for (cell, &(m, sum, lo, hi, any)) in vals.iter_mut().zip(&acc) {
                *cell = match (c, m) {
                    _ if !any => None,
                    ("count", _) => Some(m as f64),
                    (_, 0) => None,
                    // Twelve significant digits: 41.76, not 41.760000000000005.
                    ("sum", _) => Some(sig12(sum)),
                    ("mean", _) => Some(sig12(sum / m as f64)),
                    ("minimum", _) => Some(lo),
                    _ => Some(hi),
                };
            }
        }
        if !unnamed.is_empty() {
            let list: Vec<String> = unnamed
                .iter()
                .take(5)
                .map(|(s, (c, k))| {
                    format!(
                        "{s:?} {c} time{} (first at {})",
                        if *c == 1 { "" } else { "s" },
                        t.place(*k, vc)
                    )
                })
                .collect();
            return Err(Error::invalid(
                format!("{path}.texts"),
                format!(
                    "say what each text in {:?} is (a gap or a flag): {}",
                    v.column,
                    list.join("; ")
                ),
            ));
        }
        let mut attrs = serde_json::Map::new();
        attrs.insert(
            "long_name".into(),
            json!(short(
                &format!("{path}.long_name"),
                v.long_name.as_deref().unwrap_or(&v.column)
            )?),
        );
        if let Some(s) = v.statistic.as_deref().or(combine) {
            if !STATISTICS.contains(&s) {
                return Err(Error::invalid(
                    format!("{path}.statistic"),
                    format!("statistic is one of {}", STATISTICS.join(", ")),
                ));
            }
            attrs.insert("statistic".into(), json!(s));
        }
        if let Some(d) = &v.direction {
            if !DIRECTIONS.contains(&d.as_str()) {
                return Err(Error::invalid(
                    format!("{path}.direction"),
                    format!("direction is one of {}", DIRECTIONS.join(", ")),
                ));
            }
            // A count of rows has no "larger means" of the column it counts.
            if combine != Some("count") {
                attrs.insert("direction".into(), json!(d));
            }
        }
        attrs.extend(shared.clone());
        if other_gap && text_gaps > 0 {
            attrs.insert("texts_as_gaps".into(), json!(text_gaps.to_string()));
        }
        let texts: Vec<String> = v
            .texts
            .iter()
            .map(|(k, x)| match x {
                TextAs::Gap => format!("{k} a gap"),
                TextAs::Flag { meaning, value } => format!(
                    "{k} {meaning}{}",
                    value.map(|x| format!(" ({x})")).unwrap_or_default()
                ),
            })
            .collect();
        let mut note = format!("{} from column {:?}", v.name, v.column);
        if let Some(c) = combine {
            note.push_str(&format!(", rows at one time as a {c}"));
        }
        if !v.missing.is_empty() {
            note.push_str(&format!(
                "; {} a gap",
                v.missing
                    .iter()
                    .map(|x| format!("{x}"))
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
        if !texts.is_empty() {
            note.push_str(&format!("; texts: {}", texts.join(", ")));
        }
        if other_gap {
            note.push_str("; other texts a gap");
        }
        notes.push(note);
        // A count of rows is a number of rows, whatever the column measured.
        let units = if combine == Some("count") {
            Some("1".to_string())
        } else {
            v.units.clone().filter(|u| !u.trim().is_empty())
        };
        variables.insert(
            v.name.clone(),
            json!({"dims": ["site", "time"], "dtype": "f64", "units": units, "attributes": attrs}),
        );
        arrays.insert(v.name.clone(), json!(vals));
        if !meanings.is_empty() {
            variables.insert(
                format!("{}_flag", v.name),
                json!({"dims": ["site", "time"], "dtype": "f32", "units": "1", "attributes": {
                    "flag_values": (1..=meanings.len()).map(|i| i.to_string()).collect::<Vec<_>>().join(" "),
                    "flag_meanings": meanings.join(" ")}}),
            );
            arrays.insert(format!("{}_flag", v.name), json!(flags));
        }
    }
    let mut made: Vec<String> = a.values.iter().map(|v| v.name.clone()).collect();
    for (ci, c) in a.categories.iter().enumerate() {
        let path = format!("categories[{ci}]");
        valid_id(&format!("{path}.name"), &c.name)?;
        let cc = col(&t, &c.column, &format!("{path}.column"))?;
        if cc == tc || Some(cc) == pc || Some(cc) == zc {
            return Err(Error::invalid(
                format!("{path}.column"),
                format!("{:?} is the time, place or zone column", c.column),
            ));
        }
        let count = match c.combine.as_deref() {
            None => false,
            Some("count") => true,
            Some(_) => {
                return Err(Error::invalid(
                    format!("{path}.combine"),
                    "categories combine only as a count of each label",
                ));
            }
        };
        // Each label as written, then what it is called; first seen, first coded.
        let written = |cell: &Cell| match cell {
            Cell::Empty => None,
            Cell::Text(x) if x.trim().is_empty() => None,
            Cell::Text(x) => Some(x.trim().to_string()),
            Cell::Number(x) => Some(num_label(*x)),
        };
        let mut meanings: Vec<String> = Vec::new();
        let mut code_of: BTreeMap<String, u32> = BTreeMap::new();
        for r in &t.rows {
            if let Some(w) = written(&r[cc])
                && !code_of.contains_key(&w)
            {
                let m = c
                    .labels
                    .get(&w)
                    .map(|x| x.trim().to_string())
                    .unwrap_or_else(|| w.clone());
                if m.is_empty() || m.chars().count() > 40 || m.chars().any(char::is_control) {
                    return Err(Error::invalid(
                        format!("{path}.labels"),
                        format!("{w:?}: a label is 1 to 40 characters"),
                    ));
                }
                let m = m.split_whitespace().collect::<Vec<_>>().join("_");
                let k = match meanings.iter().position(|x| *x == m) {
                    Some(i) => i,
                    None => {
                        meanings.push(m);
                        meanings.len() - 1
                    }
                };
                code_of.insert(w, k as u32 + 1);
                if meanings.len() > MAX_LABELS {
                    return Err(Error::invalid(
                        format!("{path}.column"),
                        format!(
                            "{:?} has more than {MAX_LABELS} different labels: categories hold at most {MAX_LABELS} (is it a value?)",
                            c.column
                        ),
                    ));
                }
            }
        }
        let long = short(
            &format!("{path}.long_name"),
            c.long_name.as_deref().unwrap_or(&c.column),
        )?;
        let mut taken = |name: String| -> Result<String, Error> {
            valid_id(&format!("{path}.name"), &name)?;
            if made.contains(&name) || name == "time" || made.contains(&format!("{name}_flag")) {
                return Err(Error::invalid(
                    format!("{path}.name"),
                    format!("{name:?} is used twice"),
                ));
            }
            made.push(name.clone());
            Ok(name)
        };
        if count {
            // One count a label: how many rows at each time and place carry it.
            for (k, m) in meanings.iter().enumerate() {
                let slug: String = m
                    .chars()
                    .map(|ch| if ch.is_ascii_alphanumeric() { ch } else { '_' })
                    .collect();
                let name = taken(format!("{}_{slug}", c.name))?;
                let mut vals: Vec<Option<f64>> = vec![None; ns * n];
                for (row, r) in t.rows.iter().enumerate() {
                    let at = site_of[row] * n + pos(times[row]);
                    let here = written(&r[cc]).and_then(|w| code_of.get(&w).copied());
                    let v = vals[at].get_or_insert(0.0);
                    if here == Some(k as u32 + 1) {
                        *v += 1.0;
                    }
                }
                variables.insert(
                    name.clone(),
                    {
                        let mut at = serde_json::Map::new();
                        at.insert(
                            "long_name".into(),
                            json!(short("long_name", &format!("{long}: rows labelled {m}"))?),
                        );
                        at.extend(shared.clone());
                        at.insert("statistic".into(), json!("count"));
                        json!({"dims": ["site", "time"], "dtype": "f64", "units": "1", "attributes": at})
                    },
                );
                arrays.insert(name, json!(vals));
            }
            notes.push(format!(
                "{} from column {:?}: a count of each label ({})",
                c.name,
                c.column,
                meanings.join(", ")
            ));
            continue;
        }
        let name = taken(c.name.clone())?;
        let mut codes: Vec<Option<(u32, usize)>> = vec![None; ns * n];
        for (row, r) in t.rows.iter().enumerate() {
            let at = site_of[row] * n + pos(times[row]);
            let code = written(&r[cc])
                .and_then(|w| code_of.get(&w).copied())
                .unwrap_or(0);
            match codes[at] {
                Some((prev, first)) if prev != code => {
                    let say = |x: u32| {
                        if x == 0 {
                            "none".to_string()
                        } else {
                            meanings[x as usize - 1].clone()
                        }
                    };
                    return Err(Error::invalid(
                        format!("{path}.combine"),
                        format!(
                            "{} and {} have the same time and place and different labels ({} and {}): count each label, or leave {:?} out",
                            t.place(first, cc),
                            t.place(row, cc),
                            say(prev),
                            say(code),
                            c.column
                        ),
                    ));
                }
                Some(_) => {}
                None => codes[at] = Some((code, row)),
            }
        }
        variables.insert(name.clone(), {
            let mut at = serde_json::Map::new();
            at.insert("long_name".into(), json!(long));
            at.insert(
                "flag_values".into(),
                json!(
                    (1..=meanings.len())
                        .map(|i| i.to_string())
                        .collect::<Vec<_>>()
                        .join(" ")
                ),
            );
            at.insert("flag_meanings".into(), json!(meanings.join(" ")));
            at.extend(shared.clone());
            json!({"dims": ["site", "time"], "dtype": "f32", "units": "1", "attributes": at})
        });
        arrays.insert(
            name,
            json!(
                codes
                    .iter()
                    .map(|x| x.map_or(0, |(c, _)| c))
                    .collect::<Vec<_>>()
            ),
        );
        notes.push(format!(
            "{} from column {:?}: categories {}",
            c.name,
            c.column,
            meanings.join(", ")
        ));
    }
    // The import's choices, short, on every value variable.
    let mut import = notes.join(". ");
    if import.chars().count() > 300 {
        import = import.chars().take(297).collect::<String>() + "...";
    }
    for name in &made {
        if let Some(Value::Object(m)) = variables
            .get_mut(name)
            .and_then(|x| x.get_mut("attributes"))
        {
            m.insert("import".into(), json!(import));
        }
    }
    let out = json!({"schema": "sg-source-json/2", "descriptor": {
        "id": a.id, "kind": "sg-source-json", "path_hint": a.name, "dims": {"site": ns, "time": n},
        "variables": variables, "site_dim": "site", "sites": sites}, "arrays": arrays});
    // The engine's own check before anything leaves.
    let d: crate::source::SourceDescriptor = serde_json::from_value(out["descriptor"].clone())
        .map_err(|e| Error::invalid("source", format!("not a source: {e}")))?;
    d.validate()?;
    Ok(out)
}

/// A count cell's day number: whole years or months from 1 January of `from`, or days (a fraction
/// allowed). None for anything else.
fn counted(cell: &Cell, c: &Count) -> Option<f64> {
    let Cell::Number(x) = cell else { return None };
    if !x.is_finite() || x.abs() > 1e6 {
        return None;
    }
    let start = days(c.from, 1, 1) as f64;
    match c.unit.as_str() {
        "day" => Some(start + x),
        _ if x.fract() != 0.0 => None,
        "year" => Some(days(c.from + *x as i32, 1, 1) as f64),
        _ => {
            let m = c.from * 12 + *x as i32;
            Some(days(m.div_euclid(12), (m.rem_euclid(12) + 1) as u8, 1) as f64)
        }
    }
}

/// A number written as a label: 1, not 1.0.
fn num_label(x: f64) -> String {
    let s = format!("{x}");
    s.strip_suffix(".0").map(str::to_string).unwrap_or(s)
}

fn sig12(x: f64) -> f64 {
    if x == 0.0 || !x.is_finite() {
        return x;
    }
    format!("{x:.11e}").parse().unwrap_or(x)
}

/// The day number of a civil date, for `table` and `import`.
pub fn days(y: i32, m: u8, d: u8) -> i64 {
    let (y, m, d) = (i64::from(y), i64::from(m), i64::from(d));
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * ((m + 9) % 12) + 2) / 5 + d - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}

/// YYYY-MM-DD of a day number.
pub fn ymd(z: i64) -> String {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    format!("{:04}-{m:02}-{d:02}", yoe + era * 400 + i64::from(m <= 2))
}

/// Days kept to the nearest second: nine significant digits lost seconds on a long hourly
/// record (02:00 thirty years on read as 01:59:57).
pub fn to_second(days: f64) -> f64 {
    if !days.is_finite() {
        return days;
    }
    let s = (days * 86400.0).round();
    let d = if s == 0.0 { 0.0 } else { s / 86400.0 };
    format!("{d:.12e}").parse().unwrap_or(d)
}
