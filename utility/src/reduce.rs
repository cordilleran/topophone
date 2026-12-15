//! `sgu reduce <recipe>`: a grid (netCDF or Zarr, any size, read in time chunks) or a source file
//! to an `sg-source-json/2` file the studio opens: a window, points or box means of a grid, then
//! calendar periods with chosen statistics. Every made field says how it was made (`made`,
//! `method`, `inputs`), carries its licence, and the file is checked by the engine (`check.rs`)
//! before it is written. Nothing is filled: a gap stays a gap, a period short of values is a gap,
//! and a box short of area is a gap.
use crate::cal::{By, day_of, parse_date, ymd};
use crate::check;
use crate::stats::{Stat, round_sig};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use sg_core::cftime::TimeAxis;
use std::path::{Path, PathBuf};
use terrio::DataType;
use terrio::multidim::{self, Buffer};

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Recipe {
    pub schema: String,
    pub id: String,
    pub input: Input,
    #[serde(default)]
    pub from: Option<String>,
    #[serde(default)]
    pub to: Option<String>,
    #[serde(default)]
    pub places: Vec<Place>,
    pub by: String,
    pub stats: Vec<String>,
    #[serde(default = "one")]
    pub min_count: usize,
    pub output: Output,
    /// Principal components or groups of many series (`components.rs`); `by` and `stats` then
    /// summarise each component's scores.
    #[serde(default)]
    pub components: Option<crate::components::Components>,
}
fn one() -> usize {
    1
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Input {
    pub path: String,
    /// A grid's variable; for a source file, leave out and name `variables` (or none for all).
    #[serde(default)]
    pub variable: Option<String>,
    #[serde(default)]
    pub variables: Vec<String>,
    #[serde(default = "time")]
    pub time: String,
    #[serde(default = "lat")]
    pub lat: String,
    #[serde(default = "lon")]
    pub lon: String,
}
fn time() -> String {
    "time".into()
}
fn lat() -> String {
    "lat".into()
}
fn lon() -> String {
    "lon".into()
}

#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Place {
    /// The nearest cell's value.
    Point {
        id: String,
        name: String,
        lat: f64,
        lon: f64,
    },
    /// The mean over cells whose centres fall in the box, weighted by cos(latitude); a step is a
    /// gap where less than `min_coverage` of the box's weight had a value.
    Box {
        id: String,
        name: String,
        south: f64,
        north: f64,
        west: f64,
        east: f64,
        #[serde(default = "coverage")]
        min_coverage: f64,
    },
}
fn coverage() -> f64 {
    0.9
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Output {
    pub id: String,
    pub path: String,
    #[serde(default)]
    pub about: Option<String>,
    #[serde(default)]
    pub licence: Option<String>,
    #[serde(default)]
    pub credit: Option<String>,
    #[serde(default)]
    pub address: Option<String>,
    #[serde(default)]
    pub long_name: Option<String>,
    /// A grid's variable name in the output (default: the input's).
    #[serde(default)]
    pub name: Option<String>,
}

/// A variable: its name, units, attributes, and per place a value per step (NaN a gap).
pub(crate) type Var = (String, String, Map<String, Value>, Vec<Vec<f64>>);
/// A place: its cells and weights, its coverage floor, and in words.
type Cells = (Vec<(usize, f64)>, f64, String);

/// The input as steps: one day number per step, and per variable and place a value per step
/// (NaN a gap), with each variable's units and attributes.
pub(crate) struct Series {
    pub(crate) days: Vec<i64>,
    pub(crate) sites: Vec<Value>,
    pub(crate) vars: Vec<Var>,
    pub(crate) notes: Vec<String>,
    pub(crate) step_words: String,
}

pub(crate) fn f64s(b: &Buffer) -> Result<Vec<f64>, String> {
    let w = b.data_type.size_bytes();
    let le = |c: &[u8]| -> f64 {
        match b.data_type {
            DataType::F64 => f64::from_le_bytes(c.try_into().unwrap()),
            DataType::F32 => f64::from(f32::from_le_bytes(c.try_into().unwrap())),
            DataType::I64 => i64::from_le_bytes(c.try_into().unwrap()) as f64,
            DataType::U64 => u64::from_le_bytes(c.try_into().unwrap()) as f64,
            DataType::I32 => f64::from(i32::from_le_bytes(c.try_into().unwrap())),
            DataType::U32 => f64::from(u32::from_le_bytes(c.try_into().unwrap())),
            DataType::I16 => f64::from(i16::from_le_bytes(c.try_into().unwrap())),
            DataType::U16 => f64::from(u16::from_le_bytes(c.try_into().unwrap())),
            DataType::I8 => f64::from(c[0] as i8),
            DataType::U8 => f64::from(c[0]),
        }
    };
    Ok(b.bytes.chunks_exact(w).map(le).collect())
}

pub(crate) fn attr_f64(a: &Value, k: &str) -> Option<f64> {
    match a.get(k)? {
        Value::Number(n) => n.as_f64(),
        Value::Array(v) => v.first().and_then(Value::as_f64),
        Value::String(s) => s.parse().ok(),
        _ => None,
    }
}
pub(crate) fn attr_str(a: &Value, k: &str) -> Option<String> {
    a.get(k).and_then(Value::as_str).map(str::to_string)
}

pub(crate) fn norm_lon(x: f64) -> f64 {
    (x + 180.0).rem_euclid(360.0) - 180.0
}

/// Steps whose day falls in the window, as an index range; time must increase.
pub(crate) fn window(
    days: &[i64],
    from: Option<i64>,
    to: Option<i64>,
) -> Result<(usize, usize), String> {
    if days.windows(2).any(|w| w[1] < w[0]) {
        return Err("time goes backwards: the utility reads increasing time only".into());
    }
    let a = from.map_or(0, |f| days.partition_point(|d| *d < f));
    let b = to.map_or(days.len(), |t| days.partition_point(|d| *d <= t));
    if a >= b {
        return Err("no step falls in the window".into());
    }
    Ok((a, b))
}

fn read_grid(
    r: &Recipe,
    base: &Path,
    from: Option<i64>,
    to: Option<i64>,
) -> Result<Series, String> {
    let path = base.join(&r.input.path);
    let p = path.to_string_lossy().to_string();
    let ds = multidim::open(&p).map_err(|e| format!("{p}: {e}"))?;
    let name = r
        .input
        .variable
        .as_deref()
        .ok_or("a grid needs input.variable")?;
    let one_d = |n: &str| -> Result<(Vec<f64>, Value), String> {
        let a = ds.array(n).map_err(|e| format!("{p}: {n}: {e}"))?;
        let attrs = serde_json::to_value(&a.info.attributes).unwrap_or(Value::Null);
        Ok((f64s(&a.read().map_err(|e| e.to_string())?)?, attrs))
    };
    let (t, tattrs) = one_d(&r.input.time)?;
    let units = attr_str(&tattrs, "units").ok_or("time has no units")?;
    let calendar = attr_str(&tattrs, "calendar").unwrap_or_else(|| "standard".into());
    let axis = TimeAxis::parse(&units, &calendar).map_err(|e| format!("time: {e:?}"))?;
    let days: Vec<i64> = t
        .iter()
        .map(|x| axis.decode(*x).map(|c| day_of(&c)))
        .collect::<Option<_>>()
        .ok_or("a time value could not be decoded")?;
    let (i0, i1) = window(&days, from, to)?;
    let (lats, _) = one_d(&r.input.lat)?;
    let (lons, _) = one_d(&r.input.lon)?;
    let lons: Vec<f64> = lons.iter().map(|x| norm_lon(*x)).collect();
    let var = ds.array(name).map_err(|e| format!("{p}: {name}: {e}"))?;
    let dims: Vec<String> = var.info.dimensions.iter().map(|d| d.name.clone()).collect();
    let pos = |n: &str| {
        dims.iter()
            .position(|d| d == n)
            .ok_or(format!("{name} has no dimension {n} (it has {dims:?})"))
    };
    if dims.len() != 3 {
        return Err(format!(
            "{name} has dimensions {dims:?}: the utility reads [time, lat, lon] grids"
        ));
    }
    let perm = [pos(&r.input.time)?, pos(&r.input.lat)?, pos(&r.input.lon)?];
    let va = serde_json::to_value(&var.info.attributes).unwrap_or(Value::Null);
    let fill = attr_f64(&va, "_FillValue").or_else(|| attr_f64(&va, "missing_value"));
    let (scale, offset) = (
        attr_f64(&va, "scale_factor").unwrap_or(1.0),
        attr_f64(&va, "add_offset").unwrap_or(0.0),
    );
    let vunits = attr_str(&va, "units").unwrap_or_default();
    let (nlat, nlon) = (lats.len(), lons.len());
    // Each place as cells and weights.
    let mut sites = Vec::new();
    let mut cells: Vec<Cells> = Vec::new();
    for pl in &r.places {
        match pl {
            Place::Point { id, name, lat, lon } => {
                let (lo, la) = (norm_lon(*lon), *lat);
                let mut best = (f64::INFINITY, 0);
                for (i, y) in lats.iter().enumerate() {
                    for (j, x) in lons.iter().enumerate() {
                        let dx = norm_lon(x - lo) * la.to_radians().cos();
                        let d = (y - la).powi(2) + dx.powi(2);
                        if d < best.0 {
                            best = (d, i * nlon + j);
                        }
                    }
                }
                let (ci, cj) = (best.1 / nlon, best.1 % nlon);
                let km = best.0.sqrt() * 111.2;
                if km > 200.0 {
                    return Err(format!(
                        "place {id}: the nearest cell is {km:.0} km away: is it inside the grid?"
                    ));
                }
                cells.push((
                    vec![(best.1, 1.0)],
                    0.0,
                    format!(
                        "{id}: the cell at {:.3}, {:.3}, {km:.1} km from the point",
                        lats[ci], lons[cj]
                    ),
                ));
                sites.push(json!({"id": id, "name": name, "lat": la, "lon": lo}));
            }
            Place::Box {
                id,
                name,
                south,
                north,
                west,
                east,
                min_coverage,
            } => {
                if !(0.0..=1.0).contains(min_coverage) || south > north {
                    return Err(format!(
                        "place {id}: south to north, and min_coverage 0 to 1"
                    ));
                }
                let (w, e) = (norm_lon(*west), norm_lon(*east));
                // A box at least a full turn wide (-180 to 180) holds every longitude; folded,
                // its two edges would meet as one column.
                let whole = east - west >= 360.0;
                let mut c = Vec::new();
                for (i, y) in lats.iter().enumerate() {
                    for (j, x) in lons.iter().enumerate() {
                        let inside = if whole {
                            true
                        } else if w <= e {
                            *x >= w && *x <= e
                        } else {
                            *x >= w || *x <= e
                        };
                        if *y >= *south && *y <= *north && inside {
                            c.push((i * nlon + j, y.to_radians().cos()));
                        }
                    }
                }
                if c.is_empty() {
                    return Err(format!("place {id}: no cell centre falls in the box"));
                }
                let words = format!(
                    "{id}: the cos-latitude weighted mean of {} cells, a step kept where {:.0}% of the box's weight had a value",
                    c.len(),
                    min_coverage * 100.0
                );
                cells.push((c, *min_coverage, words));
                let clat = (south + north) / 2.0;
                let clon = if whole {
                    0.0
                } else if w <= e {
                    (w + e) / 2.0
                } else {
                    norm_lon((w + e + 360.0) / 2.0)
                };
                sites.push(json!({"id": id, "name": name, "lat": clat, "lon": clon}));
            }
        }
    }
    if cells.is_empty() {
        return Err("a grid needs places: points or boxes".into());
    }
    // Read in time chunks of at most 8 million values: memory stays flat whatever the length.
    let plane = nlat * nlon;
    let chunk = (8_000_000 / plane.max(1)).max(1);
    let view = var.view().transpose(&perm).map_err(|e| e.to_string())?;
    let mut out: Vec<Vec<f64>> = vec![Vec::with_capacity(i1 - i0); cells.len()];
    let mut start = i0;
    while start < i1 {
        let n = chunk.min(i1 - start);
        let b = view
            .slice_axis(0, start, n, 1)
            .and_then(|v| v.read())
            .map_err(|e| format!("{name} at step {start}: {e}"))?;
        let raw = f64s(&b)?;
        for k in 0..n {
            let row = &raw[k * plane..(k + 1) * plane];
            for (pi, (c, cov, _)) in cells.iter().enumerate() {
                let (mut sw, mut sx, mut tw) = (0.0, 0.0, 0.0);
                for (ix, w) in c {
                    tw += w;
                    let x = row[*ix];
                    if x.is_finite() && fill.is_none_or(|f| x != f) {
                        sw += w;
                        sx += w * (x * scale + offset);
                    }
                }
                out[pi].push(if sw > 0.0 && sw >= cov * tw - 1e-12 {
                    sx / sw
                } else {
                    f64::NAN
                });
            }
        }
        start += n;
    }
    let mut attrs = Map::new();
    if let Some(l) = attr_str(&va, "long_name") {
        attrs.insert("long_name".into(), json!(l));
    }
    let gap = if i1 - i0 > 1 {
        (t[i1 - 1] - t[i0]) / (i1 - i0 - 1) as f64 * axis.unit_seconds / 3600.0
    } else {
        24.0
    };
    let step_words = grid_step_words(gap);
    Ok(Series {
        days: days[i0..i1].to_vec(),
        sites,
        vars: vec![(
            r.output.name.clone().unwrap_or_else(|| name.to_string()),
            vunits,
            attrs,
            out,
        )],
        notes: cells.into_iter().map(|c| c.2).collect(),
        step_words,
    })
}

/// A grid's time spacing in words, from the mean gap in hours: hourly steps, daily, or the number
/// of days (it said "daily" for any spacing of a day or more, a weekly or monthly grid too).
pub(crate) fn grid_step_words(gap_hours: f64) -> String {
    if gap_hours < 23.0 {
        format!("{gap_hours:.0}-hourly")
    } else if gap_hours <= 25.0 {
        "daily".into()
    } else {
        let days = gap_hours / 24.0;
        let whole = days.round();
        if (days - whole).abs() < 0.05 {
            format!("{whole:.0}-day")
        } else {
            format!("about {whole:.0}-day")
        }
    }
}

pub(crate) fn read_source(
    r: &Recipe,
    base: &Path,
    from: Option<i64>,
    to: Option<i64>,
) -> Result<Series, String> {
    let path = base.join(&r.input.path);
    let (d, arrays) = sg_cli::io::read_json_source(&path.to_string_lossy())?;
    let tname = d
        .variables
        .iter()
        .find(|(_, v)| {
            v.dims.len() == 1 && v.units.as_deref().is_some_and(|u| u.contains(" since "))
        })
        .map(|(k, _)| k.clone())
        .ok_or("no time variable (one dimension, units with ' since ')")?;
    let tv = &d.variables[&tname];
    let axis = TimeAxis::parse(
        tv.units.as_deref().unwrap_or(""),
        tv.attributes
            .get("calendar")
            .map_or("standard", String::as_str),
    )
    .map_err(|e| format!("time: {e:?}"))?;
    let as_f64 = |name: &str| -> Vec<f64> {
        match &arrays[name] {
            sg_engine::ArrayData::F64(v) => v.clone(),
            sg_engine::ArrayData::F32(v) => v.iter().map(|x| f64::from(*x)).collect(),
        }
    };
    let days: Vec<i64> = as_f64(&tname)
        .iter()
        .map(|x| axis.decode(*x).map(|c| day_of(&c)))
        .collect::<Option<_>>()
        .ok_or("a time value could not be decoded")?;
    let (i0, i1) = window(&days, from, to)?;
    let n = days.len();
    let site = d.site_dim.clone().unwrap_or_default();
    let names: Vec<String> = if r.input.variables.is_empty() {
        d.variables
            .iter()
            .filter(|(k, v)| {
                **k != tname
                    && v.dims.len() == 2
                    && v.dims[0] == site
                    && v.dims[1] == tname
                    && !v.attributes.contains_key("flag_values")
            })
            .map(|(k, _)| k.clone())
            .collect()
    } else {
        r.input.variables.clone()
    };
    let mut vars = Vec::new();
    for name in names {
        let v = d
            .variables
            .get(&name)
            .ok_or(format!("no variable {name}"))?;
        let all = as_f64(&name);
        let rows: Vec<Vec<f64>> = (0..d.sites.len())
            .map(|s| all[s * n + i0..s * n + i1].to_vec())
            .collect();
        let attrs: Map<String, Value> = v
            .attributes
            .iter()
            .filter(|(k, _)| {
                // What described the input values, not the reduced ones: a range, a fill value,
                // a packing or a cell method no longer hold after a statistic.
                ![
                    "statistic",
                    "stamp",
                    "made",
                    "method",
                    "inputs",
                    "fit",
                    "sign",
                    "valid_min",
                    "valid_max",
                    "valid_range",
                    "actual_range",
                    "_FillValue",
                    "missing_value",
                    "scale_factor",
                    "add_offset",
                    "cell_methods",
                ]
                .contains(&k.as_str())
            })
            .map(|(k, x)| (k.clone(), json!(x)))
            .collect();
        vars.push((name, v.units.clone().unwrap_or_default(), attrs, rows));
    }
    let sites = d
        .sites
        .iter()
        .map(|s| {
            let mut x = json!({"id": s.id, "name": s.name});
            if let (Some(a), Some(b)) = (s.lat, s.lon) {
                x["lat"] = json!(a);
                x["lon"] = json!(b);
            }
            x
        })
        .collect();
    let gaps: Vec<i64> = days[i0..i1].windows(2).map(|w| w[1] - w[0]).collect();
    let step_words = if gaps.iter().all(|g| *g <= 1) {
        "daily".into()
    } else {
        "recorded".into()
    };
    Ok(Series {
        days: days[i0..i1].to_vec(),
        sites,
        vars,
        notes: Vec::new(),
        step_words,
    })
}

/// Runs a recipe: returns the written file's path and the check report.
pub fn reduce(recipe_path: &str) -> Result<(PathBuf, Value), String> {
    let text = std::fs::read_to_string(recipe_path).map_err(|e| format!("{recipe_path}: {e}"))?;
    let r: Recipe = serde_json::from_str(&text).map_err(|e| format!("{recipe_path}: {e}"))?;
    if r.schema != "sg-recipe/1" {
        return Err("expected schema sg-recipe/1".into());
    }
    if !check::plain_name(&r.id) {
        return Err(format!("recipe id {:?}: a plain name", r.id));
    }
    let base = Path::new(recipe_path)
        .parent()
        .unwrap_or(Path::new("."))
        .to_path_buf();
    if r.components.is_some() {
        return crate::components::run(&r, &base);
    }
    let by = By::parse(&r.by)?;
    let stats: Vec<Stat> = r
        .stats
        .iter()
        .map(|s| Stat::parse(s))
        .collect::<Result<_, _>>()?;
    if stats.is_empty() {
        return Err("name at least one statistic".into());
    }
    let from = r.from.as_deref().map(parse_date).transpose()?;
    let to = r.to.as_deref().map(parse_date).transpose()?;
    // A recipe may read a grid from anywhere, but writes only beside itself: no absolute
    // output path, no "..".
    {
        let (k, p) = ("output.path", &r.output.path);
        let q = Path::new(p);
        if q.is_absolute()
            || q.components().any(|c| {
                matches!(
                    c,
                    std::path::Component::ParentDir
                        | std::path::Component::Prefix(_)
                        | std::path::Component::RootDir
                )
            })
        {
            return Err(format!(
                "{k} {p:?}: a path beside the recipe, with no '..' and not from the root"
            ));
        }
    }
    let input_path = base.join(&r.input.path);
    let input_hash =
        check::fnv64_file(&input_path).map_err(|e| format!("{}: {e}", input_path.display()))?;
    let s = if r.input.variable.is_some() {
        read_grid(&r, &base, from, to)?
    } else {
        read_source(&r, &base, from, to)?
    };
    // Periods from the first step's period to the last's.
    let first = by.start(from.unwrap_or(s.days[0]).max(by.start(s.days[0])));
    let last = to.unwrap_or(*s.days.last().unwrap());
    let mut starts = vec![by.start(first)];
    while by.next(*starts.last().unwrap()) <= last {
        starts.push(by.next(*starts.last().unwrap()));
    }
    let steps = starts.len();
    let period = |d: i64| starts.partition_point(|s| *s <= d).checked_sub(1);
    let mut variables = Map::new();
    let mut arrays = Map::new();
    let origin = starts[0];
    variables.insert("time".into(), json!({"dims": ["time"], "dtype": "f64", "units": format!("days since {}", ymd(origin)), "attributes": {"calendar": "standard"}}));
    arrays.insert(
        "time".into(),
        json!(starts.iter().map(|z| z - origin).collect::<Vec<_>>()),
    );
    let inputs = format!(
        "fnv1a64-bytes:{} {}",
        input_hash,
        std::path::Path::new(&r.input.path)
            .file_name()
            .and_then(|x| x.to_str())
            .unwrap_or("")
    );
    for (name, units, attrs, rows) in &s.vars {
        let bearing = attrs.get("direction").and_then(Value::as_str) == Some("bearing");
        for st in &stats {
            if bearing && !matches!(st, Stat::Last | Stat::Count) {
                return Err(format!(
                    "{name} is a compass bearing: its {} has no meaning (359 and 1 are neighbours); use last or count",
                    st.words()
                ));
            }
            let vname = format!("{name}_{}", st.name());
            let mut vals: Vec<Value> = Vec::with_capacity(rows.len() * steps);
            for row in rows {
                let mut per: Vec<Vec<f64>> = vec![Vec::new(); steps];
                for (k, d) in s.days.iter().enumerate() {
                    if let Some(p) = period(*d)
                        && row[k].is_finite()
                    {
                        per[p].push(row[k]);
                    }
                }
                for v in &per {
                    let x = if v.len() < r.min_count {
                        None
                    } else {
                        st.of(v)
                    };
                    vals.push(x.map_or(Value::Null, |x| json!(round_sig(x))));
                }
            }
            let mut a = attrs.clone();
            if matches!(st, Stat::Count | Stat::Mad | Stat::Iqr) {
                a.remove("direction");
            }
            if let Some(l) = &r.output.long_name {
                a.insert("long_name".into(), json!(l));
            }
            let lname = a
                .get("long_name")
                .and_then(Value::as_str)
                .unwrap_or(name)
                .to_string();
            a.insert(
                "long_name".into(),
                json!(format!("{} of {lname}", st.words())),
            );
            if let Some(x) = st.agreed() {
                a.insert("statistic".into(), json!(x));
            }
            a.insert("stamp".into(), json!("start"));
            for (k, v) in [
                ("licence", &r.output.licence),
                ("credit", &r.output.credit),
                ("address", &r.output.address),
            ] {
                if let Some(v) = v {
                    a.insert(k.into(), json!(v));
                }
            }
            if !a.contains_key("licence") || !a.contains_key("credit") {
                return Err(format!(
                    "{vname}: no licence or credit: name them in output (the input's own are carried when it has them)"
                ));
            }
            a.insert("made".into(), json!(r.id));
            let mut method = format!(
                "{} {} of {} values, a period kept where it has at least {}",
                by.word(),
                st.words(),
                s.step_words,
                r.min_count
            );
            if !s.notes.is_empty() {
                method.push_str(
                    if r.places.iter().all(|p| matches!(p, Place::Point { .. })) {
                        "; at the nearest grid cell"
                    } else {
                        "; at grid cells or box means (see the file's about)"
                    },
                );
            }
            a.insert(
                "method".into(),
                json!(method.chars().take(300).collect::<String>()),
            );
            a.insert(
                "inputs".into(),
                json!(inputs.chars().take(300).collect::<String>()),
            );
            let vunits = if *st == Stat::Count {
                "1".to_string()
            } else {
                units.clone()
            };
            if variables.contains_key(&vname) {
                return Err(format!(
                    "{vname} would be made twice: rename an input variable"
                ));
            }
            variables.insert(
                vname.clone(),
                json!({"dims": ["site", "time"], "dtype": "f64", "units": vunits, "attributes": a}),
            );
            arrays.insert(vname, Value::Array(vals));
        }
    }
    // The studio makes a count `<name>_n` for each variable: an output named so would clash.
    if let Some(k) = variables.keys().find(|k| {
        k.strip_suffix("_n")
            .is_some_and(|base| variables.contains_key(base))
    }) {
        return Err(format!(
            "{k} would clash with the count the studio makes for {}: rename an input variable",
            k.trim_end_matches("_n")
        ));
    }
    let mut about = r
        .output
        .about
        .clone()
        .unwrap_or_else(|| format!("Made by the data utility, recipe {}.", r.id));
    if !s.notes.is_empty() {
        about.push_str(" Places: ");
        about.push_str(&s.notes.join("; "));
        about.push('.');
    }
    let file = json!({"schema": "sg-source-json/2", "about": about, "descriptor": {
        "id": r.output.id, "kind": "sg-source-json", "dims": {"site": s.sites.len(), "time": steps},
        "variables": variables, "site_dim": "site", "sites": s.sites}, "arrays": arrays});
    write_checked(&file, base.join(&r.output.path))
}

/// Writes a source file only if the engine accepts it, as the studio would open it; returns the
/// path and the check report.
pub(crate) fn write_checked(file: &Value, out: PathBuf) -> Result<(PathBuf, Value), String> {
    let tmp = out.with_extension("checking.json");
    std::fs::write(
        &tmp,
        serde_json::to_string(file).map_err(|e| e.to_string())?,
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
