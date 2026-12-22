//! `sgu derive <recipe>`: a field made from a source file by a stated rule. The rules are the Water
//! Year Rings songs': `river_phase/1`, the river's phase from daily discharge (dormant, rising,
//! peak, recession, low), as the Granby song chooses its four-chord loop; `lake_phase/1`, a lake's
//! phase from its daily level (winter, filling, full, drawdown), as the Okanagan song does; and
//! `held_flat/1`, whether a regulated river's outflow is held flat, as the Okanagan song plays its
//! piano strictly. It writes the phase of each
//! day and the phase of each bar (a bar is `bar_days` days; a run shorter than `min_run` bars is
//! absorbed into the run before it), as ordinal codes with their labels. Nothing is filled: a day
//! whose phase needs a value that is missing is a gap, and so is a bar with a gap day.
use crate::cal::{civil, day_number, parse_date, ymd};
use crate::check;
use crate::reduce::{Recipe, read_source};
use crate::stats::round_sig;
use serde::Deserialize;
use serde_json::{Map, Value, json};
use std::path::Path;

/// The phases in the order of a year on a snowmelt river; the code of a phase is its place + 1.
pub const PHASES: [&str; 5] = ["dormant", "rising", "peak", "recession", "low"];
const RULE: &str = "river_phase/1";
/// A lake's phases, in the order of its year; the code of a phase is its place + 1.
pub const LAKE_PHASES: [&str; 4] = ["winter", "filling", "full", "drawdown"];
const LAKE_RULE: &str = "lake_phase/1";
const LAKE_WORDS: &str = "Phase of the lake from its daily level L in metres, over the window. Fill = (L minus the window's lowest) divided by (the highest minus the lowest); \
rate = the change per day, in centimetres, of L averaged over 7 days centred on the day (the ends hold their first and last value), (next minus previous) over 2. \
In order: filling when the rate is over 0.4; full when the fill is over 0.85; drawdown when the rate is under -0.25; otherwise winter. \
The phase of a bar is the phase most days of its bar have (a tie goes to the earlier name in the alphabet), then any run shorter than the recipe's least run of bars is absorbed into the run before it.";
/// Whether an outflow is held: code 0 moving, 1 held.
pub const HELD: [&str; 2] = ["moving", "held"];
const HELD_RULE: &str = "held_flat/1";
const HELD_WORDS: &str = "Whether the outflow Q is held flat, over the window. Over the 15 days centred on each day (fewer at the window's ends), \
the range of Q (highest minus lowest) divided by its mean: held when under 0.06, otherwise moving. A day whose 15 days have a missing value, or a mean of 0 or below, is a gap. \
A bar is held when more than half its days are.";
/// What the rule says, in words (the file's `about`, the README).
const RULE_WORDS: &str = "Phase of the river from daily discharge Q, over the window. Share = Q divided by the window's highest Q, \
averaged over 9 days centred on the day (the ends hold their first and last value); slope = the change in that share per day, \
(next minus previous) over 2. In order: dormant when the day carries the ice flag, or when the share is under 0.1 and the day of year is after 300 or before 60; \
peak when the share is over 0.5; rising when the slope is over 0.004 and the share over 0.1; recession when the slope is under -0.003 and the share over 0.15; otherwise low. \
The phase of a bar is the phase most days of its bar have (a tie goes to the earlier name in the alphabet), then any run shorter than the recipe's least run of bars is absorbed into the run before it.";

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Derive {
    pub schema: String,
    pub id: String,
    pub rule: String,
    pub input: DInput,
    pub from: String,
    pub to: String,
    #[serde(default = "three")]
    pub bar_days: usize,
    /// Runs shorter than this many bars join the run before (6 for a river, 8 for a lake).
    #[serde(default)]
    pub min_run: Option<usize>,
    pub output: DOutput,
}
fn three() -> usize {
    3
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DInput {
    pub path: String,
    /// The discharge variable.
    pub variable: String,
    /// A flag variable with `flag_meanings` that name `ice_conditions`; none: no day is ice.
    #[serde(default)]
    pub flag: Option<String>,
    /// The site's id (or its number in the file when the file has no ids to match).
    pub site: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DOutput {
    pub id: String,
    pub path: String,
    #[serde(default)]
    pub about: Option<String>,
    pub licence: String,
    pub credit: String,
    #[serde(default)]
    pub address: Option<String>,
}

/// A `w`-day mean centred on each day (w odd), the ends holding their first and last value. NaN
/// where any of the values is missing: a mean over fewer would be a fill.
fn smooth(x: &[f64], w: usize) -> Vec<f64> {
    let n = x.len();
    (0..n)
        .map(|i| {
            let mut s = 0.0;
            for j in 0..w {
                let k = (i + j).saturating_sub(w / 2).min(n - 1);
                s += x[k];
            }
            s / w as f64
        })
        .collect()
}

/// The slope of `x` as numpy's gradient: central inside, one-sided at the ends.
fn slope(x: &[f64]) -> Vec<f64> {
    let n = x.len();
    (0..n)
        .map(|i| match (i, n) {
            (_, 1) => f64::NAN,
            (0, _) => x[1] - x[0],
            (i, n) if i == n - 1 => x[i] - x[i - 1],
            _ => (x[i + 1] - x[i - 1]) / 2.0,
        })
        .collect()
}

/// The phase of each day (an index into `PHASES`, None a gap). `q` is the discharge of each
/// calendar day of the window (NaN a gap), `ice` whether the day carries the ice flag and `doy`
/// the day of the year.
pub fn day_phases(q: &[f64], ice: &[bool], doy: &[i64]) -> Vec<Option<usize>> {
    let top = q
        .iter()
        .copied()
        .filter(|x| x.is_finite())
        .fold(f64::NAN, f64::max);
    let share: Vec<f64> = q.iter().map(|x| x / top).collect();
    let sm = smooth(&share, 9);
    let dq = slope(&sm);
    (0..q.len())
        .map(|i| {
            if ice[i] {
                return Some(0);
            }
            let s = sm[i];
            if !s.is_finite() {
                return None;
            }
            if s < 0.1 && (doy[i] > 300 || doy[i] < 60) {
                return Some(0);
            }
            if s > 0.5 {
                return Some(2);
            }
            let d = dq[i];
            if !d.is_finite() {
                // A share of 0.1 or under is low whatever the slope (rising needs over 0.1,
                // recession over 0.15), so only a day whose phase needs the slope is a gap.
                return if s <= 0.1 { Some(4) } else { None };
            }
            Some(if d > 0.004 && s > 0.1 {
                1
            } else if d < -0.003 && s > 0.15 {
                3
            } else {
                4
            })
        })
        .collect()
}

/// The lake's phase of each day (an index into `LAKE_PHASES`, None a gap), from its level in metres.
pub fn lake_days(level: &[f64]) -> Vec<Option<usize>> {
    let fin = level.iter().copied().filter(|x| x.is_finite());
    let (lo, hi) = (
        fin.clone().fold(f64::NAN, f64::min),
        fin.fold(f64::NAN, f64::max),
    );
    let rate: Vec<f64> = slope(&smooth(level, 7)).iter().map(|d| d * 100.0).collect();
    (0..level.len())
        .map(|i| {
            let (fill, d) = ((level[i] - lo) / (hi - lo + 1e-12), rate[i]);
            if !fill.is_finite() || !d.is_finite() {
                return None;
            }
            Some(if d > 0.4 {
                1
            } else if fill > 0.85 {
                2
            } else if d < -0.25 {
                3
            } else {
                0
            })
        })
        .collect()
}

/// Whether each day's outflow is held (1) or moving (0): the range of the 15 days centred on it
/// (fewer at the ends) under 0.06 of their mean. A missing value or a mean of 0 or below: a gap.
pub fn held_days(q: &[f64]) -> Vec<Option<usize>> {
    let n = q.len();
    (0..n)
        .map(|i| {
            let w = &q[i.saturating_sub(7)..(i + 8).min(n)];
            if w.iter().any(|x| !x.is_finite()) {
                return None;
            }
            let mean = w.iter().sum::<f64>() / w.len() as f64;
            let range = w.iter().copied().fold(f64::MIN, f64::max)
                - w.iter().copied().fold(f64::MAX, f64::min);
            (mean > 0.0).then_some(usize::from(range / mean < 0.06))
        })
        .collect()
}

/// A bar is held when more than half its days are; a bar with a gap day is a gap.
pub fn held_bars(days: &[Option<usize>], bar_days: usize) -> Vec<Option<usize>> {
    days.chunks(bar_days)
        .map(|c| {
            let held = c.iter().copied().collect::<Option<Vec<_>>>()?;
            Some(usize::from(2 * held.iter().sum::<usize>() > c.len()))
        })
        .collect()
}

/// The phase of each bar, as the song's: the phase most of its days have, then runs shorter than
/// `min_run` absorbed into the run before. A bar with a gap day is a gap, and ends a stretch: the
/// rule runs on each stretch of bars with none.
pub fn bar_phases(
    days: &[Option<usize>],
    bar_days: usize,
    min_run: usize,
    names: &[&str],
) -> Vec<Option<usize>> {
    // The phases in alphabetical order of their names, sorted once: a tie goes to the first.
    let mut by_name: Vec<usize> = (0..names.len()).collect();
    by_name.sort_by_key(|p| names[*p]);
    let bars = days.chunks(bar_days).map(|c| {
        if c.iter().any(Option::is_none) {
            return None;
        }
        let mut count = vec![0usize; names.len()];
        for p in c.iter().flatten() {
            count[*p] += 1;
        }
        // The first most-common phase in alphabetical order of the names.
        let best = by_name.iter().map(|p| count[*p]).max().unwrap_or(0);
        by_name.iter().copied().find(|p| count[*p] == best)
    });
    let bars: Vec<Option<usize>> = bars.collect();
    let mut out = vec![None; bars.len()];
    let mut i = 0;
    while i < bars.len() {
        if bars[i].is_none() {
            i += 1;
            continue;
        }
        let mut z = i;
        while z < bars.len() && bars[z].is_some() {
            z += 1;
        }
        let mut runs: Vec<(usize, usize, usize)> = Vec::new(); // phase, from, to
        let mut a = i;
        while a < z {
            let mut b = a;
            while b < z && bars[b] == bars[a] {
                b += 1;
            }
            runs.push((bars[a].unwrap_or(0), a, b));
            a = b;
        }
        let mut merged: Vec<(usize, usize, usize)> = Vec::new();
        for r in runs {
            match merged.last_mut() {
                Some(m) if r.2 - r.1 < min_run || m.0 == r.0 => m.2 = r.2,
                _ => merged.push(r),
            }
        }
        for (p, a, b) in merged {
            for slot in &mut out[a..b] {
                *slot = Some(p);
            }
        }
        i = z;
    }
    out
}

/// Runs a derive recipe: returns the written file's path and the check report.
pub fn derive(recipe_path: &str) -> Result<(std::path::PathBuf, Value), String> {
    let text = std::fs::read_to_string(recipe_path).map_err(|e| format!("{recipe_path}: {e}"))?;
    let r: Derive = serde_json::from_str(&text).map_err(|e| format!("{recipe_path}: {e}"))?;
    if r.schema != "sg-derive/1" {
        return Err("expected schema sg-derive/1".into());
    }
    // The rule: its words, its names (codes from `first`), its least run, its field names.
    let (rule, words, names, first, field): (&str, &str, &[&str], usize, &str) = match r
        .rule
        .as_str()
    {
        RULE => (RULE, RULE_WORDS, &PHASES, 1, "river_phase"),
        LAKE_RULE => (LAKE_RULE, LAKE_WORDS, &LAKE_PHASES, 1, "lake_phase"),
        HELD_RULE => (HELD_RULE, HELD_WORDS, &HELD, 0, "held_flat"),
        _ => {
            return Err(format!(
                "rule {:?}: the rules are {RULE} (a river's phase from daily discharge), {LAKE_RULE} (a lake's phase from its daily level in metres) and {HELD_RULE} (whether an outflow is held flat)",
                r.rule
            ));
        }
    };
    let min_run = match (rule, r.min_run) {
        (HELD_RULE, Some(_)) => {
            return Err(format!(
                "{HELD_RULE} takes no min_run: a bar is held when more than half its days are"
            ));
        }
        (LAKE_RULE, m) => m.unwrap_or(8),
        (_, m) => m.unwrap_or(6),
    };
    if r.input.flag.is_some() && rule != RULE {
        return Err(format!(
            "{rule} reads no flag: only {RULE} reads the ice flag"
        ));
    }
    if !check::plain_name(&r.id) {
        return Err(format!("recipe id {:?}: a plain name", r.id));
    }
    if r.bar_days == 0 || min_run == 0 {
        return Err("bar_days and min_run are at least 1".into());
    }
    let q = Path::new(&r.output.path);
    if q.is_absolute()
        || q.components().any(|c| {
            matches!(
                c,
                std::path::Component::ParentDir
                    | std::path::Component::Prefix(_)
                    | std::path::Component::RootDir
            )
        })
        || q.file_name().is_none()
    {
        return Err(format!(
            "output.path {:?}: a path beside the recipe, with no '..' and not from the root",
            r.output.path
        ));
    }
    let base = Path::new(recipe_path)
        .parent()
        .unwrap_or(Path::new("."))
        .to_path_buf();
    let (from, to) = (parse_date(&r.from)?, parse_date(&r.to)?);
    if to < from {
        return Err("to is before from".into());
    }
    let mut variables = vec![r.input.variable.clone()];
    variables.extend(r.input.flag.clone());
    let shim: Recipe = serde_json::from_value(json!({
        "schema": "sg-recipe/1", "id": r.id, "by": "day", "stats": ["mean"],
        "input": {"path": r.input.path, "variables": variables},
        "output": {"id": r.output.id, "path": r.output.path}}))
    .map_err(|e| e.to_string())?;
    let input_path = base.join(&r.input.path);
    let input_hash =
        check::fnv64_file(&input_path).map_err(|e| format!("{}: {e}", input_path.display()))?;
    let s = read_source(&shim, &base, Some(from), Some(to))?;
    let site = s
        .sites
        .iter()
        .position(|x| x["id"].as_str() == Some(r.input.site.as_str()))
        .ok_or(format!("no site {:?} in the input", r.input.site))?;
    let var = |name: &str| {
        s.vars
            .iter()
            .find(|v| v.0 == name)
            .ok_or(format!("no variable {name} in the input"))
    };
    let qv = var(&r.input.variable)?;
    let n = usize::try_from(to - from + 1).map_err(|e| e.to_string())?;
    // Each calendar day of the window; a day the file does not have is a gap.
    let mut flow = vec![f64::NAN; n];
    let mut ice = vec![false; n];
    let mut ice_code = None;
    if let Some(name) = &r.input.flag {
        let fv = var(name)?;
        let words = |k: &str| {
            fv.2.get(k)
                .and_then(Value::as_str)
                .unwrap_or("")
                .split_whitespace()
                .map(str::to_string)
                .collect::<Vec<_>>()
        };
        let (values, meanings) = (words("flag_values"), words("flag_meanings"));
        let at = meanings
            .iter()
            .position(|m| m == "ice_conditions")
            .ok_or(format!(
                "{name}: its flag_meanings do not name ice_conditions"
            ))?;
        let code: f64 = values
            .get(at)
            .and_then(|v| v.parse().ok())
            .ok_or(format!("{name}: flag_values and flag_meanings do not pair"))?;
        ice_code = Some(code);
        for (k, d) in s.days.iter().enumerate() {
            ice[usize::try_from(d - from).map_err(|e| e.to_string())?] = fv.3[site][k] == code;
        }
    }
    if rule == LAKE_RULE && qv.1 != "m" {
        return Err(format!(
            "{}: {LAKE_RULE} reads a level in metres (m), and this is in {:?}",
            r.input.variable, qv.1
        ));
    }
    let mut seen = vec![false; n];
    for (k, d) in s.days.iter().enumerate() {
        let i = usize::try_from(d - from).map_err(|e| e.to_string())?;
        if std::mem::replace(&mut seen[i], true) {
            return Err(format!("{} appears twice in the input", ymd(*d)));
        }
        if qv.3[site][k].is_finite() {
            if qv.3[site][k] < 0.0 && rule != LAKE_RULE {
                return Err(format!("{}: a negative discharge", ymd(*d)));
            }
            flow[i] = qv.3[site][k];
        }
    }
    if rule != LAKE_RULE && !flow.iter().any(|x| x.is_finite() && *x > 0.0) {
        return Err("the window holds no discharge above zero".into());
    }
    if !flow.iter().any(|x| x.is_finite()) {
        return Err("the window holds no value".into());
    }
    let doy: Vec<i64> = (from..=to)
        .map(|z| z - day_number(civil(z).0, 1, 1) + 1)
        .collect();
    let day = match rule {
        RULE => day_phases(&flow, &ice, &doy),
        LAKE_RULE => lake_days(&flow),
        _ => held_days(&flow),
    };
    let bars = if rule == HELD_RULE {
        held_bars(&day, r.bar_days)
    } else {
        bar_phases(&day, r.bar_days, min_run, names)
    };
    let bar: Vec<Option<usize>> = bars
        .into_iter()
        .flat_map(|p| std::iter::repeat_n(p, r.bar_days))
        .take(n)
        .collect();
    let code = |v: &[Option<usize>]| -> Vec<Value> {
        v.iter()
            .map(|p| p.map_or(Value::Null, |p| json!(round_sig((p + first) as f64))))
            .collect()
    };
    let labels = names
        .iter()
        .enumerate()
        .map(|(i, p)| format!("{}={p}", i + first))
        .collect::<Vec<_>>()
        .join(" ");
    let inputs = format!(
        "fnv1a64-bytes:{} {}",
        input_hash,
        Path::new(&r.input.path)
            .file_name()
            .and_then(|x| x.to_str())
            .unwrap_or("")
    );
    let mut vars = Map::new();
    let mut arrays = Map::new();
    vars.insert(
        "time".into(),
        json!({"dims": ["time"], "dtype": "f64", "units": format!("days since {}", ymd(from)), "attributes": {"calendar": "standard"}}),
    );
    arrays.insert("time".into(), json!((0..n).collect::<Vec<_>>()));
    let what = match rule {
        RULE => "river phase",
        LAKE_RULE => "lake phase",
        _ => "outflow held flat",
    };
    let day_method = match rule {
        RULE => format!(
            "{RULE} of daily {}: share of the window's peak, 9-day mean and slope; ice flag{}; a day needing a missing value is a gap",
            r.input.variable,
            if ice_code.is_some() {
                " used"
            } else {
                " not given"
            }
        ),
        LAKE_RULE => format!(
            "{LAKE_RULE} of daily {} in metres: fill between the window's lowest and highest, rate of the 7-day mean in cm a day; a day needing a missing value is a gap",
            r.input.variable
        ),
        _ => format!(
            "{HELD_RULE} of daily {}: range over mean of the 15 days centred on the day under 0.06; a missing value or a mean of 0 or below is a gap",
            r.input.variable
        ),
    };
    let bar_method = if rule == HELD_RULE {
        format!(
            "{HELD_RULE} per bar of {} days: held when more than half its days are; a bar with a gap day is a gap",
            r.bar_days
        )
    } else {
        format!(
            "{rule} per bar of {} days: the most common day phase, runs under {min_run} bars absorbed into the run before; a bar with a gap day is a gap",
            r.bar_days
        )
    };
    for (name, long, vals, method) in [
        (
            field.to_string(),
            format!("{what}, each day"),
            code(&day),
            day_method,
        ),
        (
            format!("{field}_bar"),
            format!("{what}, each bar"),
            code(&bar),
            bar_method,
        ),
    ] {
        let mut a = json!({"long_name": long, "labels": labels, "rule": rule, "stamp": "start",
            "made": r.id, "method": method.chars().take(300).collect::<String>(),
            "inputs": inputs.chars().take(300).collect::<String>(),
            "licence": r.output.licence, "credit": r.output.credit});
        if let Some(x) = &r.output.address {
            a["address"] = json!(x);
        }
        vars.insert(
            name.clone(),
            json!({"dims": ["site", "time"], "dtype": "f64", "units": "1", "attributes": a}),
        );
        arrays.insert(name, Value::Array(vals));
    }
    let run = if rule == HELD_RULE {
        String::new()
    } else {
        format!(" and the least run {min_run} bars")
    };
    let about = format!(
        "{} {words} Here a bar is {} days{run}. Codes {labels}. A gap stays a gap.",
        r.output
            .about
            .clone()
            .unwrap_or_else(|| format!("Derived by the data utility, recipe {}.", r.id)),
        r.bar_days
    );
    let file = json!({"schema": "sg-source-json/2", "about": about, "descriptor": {
        "id": r.output.id, "kind": "sg-source-json", "dims": {"site": 1, "time": n},
        "variables": vars, "site_dim": "site", "sites": [s.sites[site].clone()]}, "arrays": arrays});
    let out = base.join(&r.output.path);
    let tmp = out.with_extension("checking.json");
    std::fs::write(
        &tmp,
        serde_json::to_string(&file).map_err(|e| e.to_string())?,
    )
    .map_err(|e| format!("{}: {e}", tmp.display()))?;
    let report = check::check(&[tmp.to_string_lossy().to_string()]);
    if report["ok"] != json!(true) {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!(
            "the studio would refuse the result, so nothing was written:\n{}",
            check::words(&report)
        ));
    }
    std::fs::rename(&tmp, &out).map_err(|e| e.to_string())?;
    let mut report = report;
    report["files"][0]["path"] = json!(out.to_string_lossy());
    Ok((out, report))
}
