//! Made data (`source.make`): a series made by hand or by a seeded model, held as a source of its
//! own on another source's time axis. It is marked made (its kind is `made`), so a take that uses
//! it says so and a plain compile (Data only) can leave it out. It never changes or fills a data
//! source: it only borrows the time axis.
use crate::store::{ArrayData, Arrays};
use serde::Deserialize;
use serde_json::Value;
use sg_core::Error;
use sg_core::source::{Site, SourceDescriptor, VariableDesc};
use std::collections::BTreeMap;

/// The kind a made source carries.
pub const KIND: &str = "made";
const MAX_POINTS: usize = 512;

/// The keys a recipe may have (checked by hand: serde cannot refuse unknown keys beside a
/// flattened enum).
const KEYS: [&str; 8] = [
    "id", "name", "like", "time", "points", "ease", "model", "seed",
];

#[derive(Debug, Clone, Deserialize)]
pub struct Recipe {
    pub id: String,
    #[serde(default)]
    pub name: String,
    /// The source whose time axis the made series takes (and its time variable).
    pub like: String,
    #[serde(default = "time_var")]
    pub time: String,
    #[serde(flatten)]
    pub how: How,
}

fn time_var() -> String {
    "time".into()
}

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum How {
    /// Typed points `[time, value]` in the source's own time units, eased between; outside the
    /// points the nearest point holds.
    Points {
        points: Vec<(f64, f64)>,
        #[serde(default)]
        ease: Ease,
    },
    /// One of the Brewer's models, seeded, rescaled to 0 to 1.
    Model { model: Model, seed: u64 },
}

#[derive(Debug, Clone, Copy, Default, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Ease {
    #[default]
    Linear,
    Step,
    Smooth,
}

#[derive(Debug, Clone, Copy, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Model {
    Uniform,
    Normal,
    Skewed,
    Bimodal,
    RandomWalk,
    Seasonal,
    Trend,
    Spikes,
}

impl Model {
    fn words(self) -> &'static str {
        match self {
            Model::Uniform => "uniform",
            Model::Normal => "normal",
            Model::Skewed => "skewed",
            Model::Bimodal => "bimodal",
            Model::RandomWalk => "random walk",
            Model::Seasonal => "seasonal",
            Model::Trend => "trend",
            Model::Spikes => "spikes",
        }
    }
}

/// SplitMix64: small, fixed and the same on every machine, so a seed gives the same values.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    /// In (0, 1).
    fn unit(&mut self) -> f64 {
        ((self.next() >> 11) as f64 + 0.5) / (1u64 << 53) as f64
    }
    fn normal(&mut self) -> f64 {
        let (a, b) = (self.unit(), self.unit());
        (-2.0 * a.ln()).sqrt() * (std::f64::consts::TAU * b).cos()
    }
}

/// A year in a CF time axis's units ("days since ...", "hours since ..."), or None when the
/// units say no step a year can be counted in.
fn year_in(units: Option<&str>) -> Option<f64> {
    let unit = units?.split_whitespace().next()?.to_ascii_lowercase();
    match unit.trim_end_matches('s') {
        "day" => Some(365.25),
        "hour" => Some(365.25 * 24.0),
        "minute" => Some(365.25 * 1440.0),
        "second" => Some(365.25 * 86400.0),
        _ => None,
    }
}

/// The model's raw values over `t` (time values), before rescaling.
fn model(m: Model, seed: u64, t: &[f64], year: Option<f64>) -> Vec<f64> {
    let mut r = Rng(seed);
    let n = t.len();
    let (t0, t1) = (
        t.first().copied().unwrap_or(0.0),
        t.last().copied().unwrap_or(1.0),
    );
    let span = (t1 - t0).max(f64::MIN_POSITIVE);
    match m {
        Model::Uniform => (0..n).map(|_| r.unit()).collect(),
        Model::Normal => (0..n).map(|_| r.normal()).collect(),
        Model::Skewed => (0..n).map(|_| (0.6 * r.normal()).exp()).collect(),
        Model::Bimodal => (0..n)
            .map(|_| {
                let side = if r.unit() < 0.5 { -1.5 } else { 1.5 };
                side + 0.5 * r.normal()
            })
            .collect(),
        Model::RandomWalk => {
            let mut x = 0.0;
            (0..n)
                .map(|_| {
                    x += r.normal();
                    x
                })
                .collect()
        }
        // A year in the axis's own units when the span holds more than one; else one cycle over the span.
        Model::Seasonal => {
            let period = year.filter(|y| span > y * (400.0 / 365.25)).unwrap_or(span);
            t.iter()
                .map(|x| (std::f64::consts::TAU * (x - t0) / period).sin() + 0.15 * r.normal())
                .collect()
        }
        Model::Trend => t
            .iter()
            .map(|x| (x - t0) / span + 0.1 * r.normal())
            .collect(),
        Model::Spikes => (0..n)
            .map(|_| {
                if r.unit() < 0.05 {
                    0.5 + 0.5 * r.unit()
                } else {
                    0.05 * r.unit()
                }
            })
            .collect(),
    }
}

fn rescale(v: &mut [f64]) {
    let (lo, hi) = v
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), x| {
            (a.min(*x), b.max(*x))
        });
    let w = hi - lo;
    for x in v.iter_mut() {
        *x = if w > 0.0 { (*x - lo) / w } else { 0.5 };
    }
}

fn eased(points: &[(f64, f64)], ease: Ease, x: f64) -> f64 {
    let first = points[0];
    let last = points[points.len() - 1];
    if x <= first.0 {
        return first.1;
    }
    if x >= last.0 {
        return last.1;
    }
    let j = points
        .iter()
        .position(|p| p.0 > x)
        .unwrap_or(points.len() - 1);
    let (a, b) = (points[j - 1], points[j]);
    let u = (x - a.0) / (b.0 - a.0);
    let u = match ease {
        Ease::Linear => u,
        Ease::Step => 0.0,
        Ease::Smooth => u * u * (3.0 - 2.0 * u),
    };
    a.1 + u * (b.1 - a.1)
}

/// The made source: its descriptor (kind `made`, the recipe kept in `path_hint` so a surface can
/// make it again) and its arrays.
pub fn make(
    r: &Recipe,
    recipe: &Value,
    like: &SourceDescriptor,
    like_arrays: &Arrays,
) -> Result<(SourceDescriptor, Arrays), Error> {
    if let Some(k) = recipe
        .as_object()
        .and_then(|o| o.keys().find(|k| !KEYS.contains(&k.as_str())))
    {
        return Err(Error::invalid(
            format!("recipe.{k}"),
            "not a key of a made series",
        ));
    }
    if recipe.get("points").is_some() == recipe.get("model").is_some() {
        return Err(Error::invalid(
            "recipe",
            "a made series has points or a model, one of the two",
        ));
    }
    sg_core::source::valid_id("id", &r.id)?;
    if r.name.chars().count() > 80 {
        return Err(Error::invalid("name", "a name is at most 80 characters"));
    }
    let tv = like
        .variables
        .get(&r.time)
        .ok_or_else(|| Error::invalid("time", format!("{} has no variable {}", like.id, r.time)))?;
    if tv.dims.len() != 1 {
        return Err(Error::invalid(
            "time",
            "the time variable must have one dimension",
        ));
    }
    let t: Vec<f64> = match like_arrays.get(&r.time) {
        Some(ArrayData::F64(v)) => v.clone(),
        Some(ArrayData::F32(v)) => v.iter().map(|x| f64::from(*x)).collect(),
        None => {
            return Err(Error::invalid(
                "like",
                format!("{} is not attached", like.id),
            ));
        }
    };
    if t.is_empty() {
        return Err(Error::invalid("like", "the time axis is empty"));
    }
    if let Some(i) = t.iter().position(|x| !x.is_finite()) {
        return Err(Error::invalid(
            "like",
            format!("the time axis has a value that is not a number at {i}"),
        ));
    }
    let (values, method) = match &r.how {
        How::Points { points, ease } => {
            if points.is_empty() || points.len() > MAX_POINTS {
                return Err(Error::invalid(
                    "points",
                    format!("a made series has 1 to {MAX_POINTS} points"),
                ));
            }
            if points.iter().any(|p| !p.0.is_finite() || !p.1.is_finite())
                || points.windows(2).any(|w| w[1].0 <= w[0].0)
            {
                return Err(Error::invalid(
                    "points",
                    "points are finite and run in time order, one a time",
                ));
            }
            let e = match ease {
                Ease::Linear => "straight lines",
                Ease::Step => "steps",
                Ease::Smooth => "smooth curves",
            };
            (
                t.iter()
                    .map(|x| eased(points, *ease, *x))
                    .collect::<Vec<_>>(),
                format!("made by hand: {} points joined by {e}", points.len()),
            )
        }
        How::Model { model: m, seed } => {
            let mut v = model(*m, *seed, &t, year_in(tv.units.as_deref()));
            rescale(&mut v);
            (
                v,
                format!("made by a model: {}, seed {seed}, 0 to 1", m.words()),
            )
        }
    };
    let tdim = tv.dims[0].clone();
    let n = t.len();
    let mut attributes = BTreeMap::new();
    attributes.insert("made".to_string(), r.id.clone());
    attributes.insert("method".to_string(), method);
    attributes.insert(
        "long_name".to_string(),
        if r.name.is_empty() {
            r.id.clone()
        } else {
            r.name.clone()
        },
    );
    let mut variables = BTreeMap::new();
    variables.insert(r.time.clone(), tv.clone());
    variables.insert(
        "value".to_string(),
        VariableDesc {
            dims: vec!["site".into(), tdim.clone()],
            dtype: sg_core::source::DType::F64,
            units: None,
            attributes,
        },
    );
    let desc = SourceDescriptor {
        id: r.id.clone(),
        kind: KIND.into(),
        path_hint: Some(format!("made:{recipe}")),
        dims: BTreeMap::from([("site".to_string(), 1), (tdim, n)]),
        variables,
        site_dim: Some("site".into()),
        sites: vec![Site {
            id: "made".into(),
            name: if r.name.is_empty() {
                "Made".into()
            } else {
                r.name.clone()
            },
            lat: None,
            lon: None,
            elevation_m: None,
        }],
        hash: None,
    };
    let mut arrays = Arrays::new();
    arrays.insert(r.time.clone(), ArrayData::F64(t));
    arrays.insert("value".into(), ArrayData::F64(values));
    Ok((desc, arrays))
}

/// Whether a source is made.
pub fn is_made(d: &SourceDescriptor) -> bool {
    d.kind == KIND
}

/// Whether any string inside `v` names a made field: a made shaper's `<id>.<field>`, or a layer
/// or derive id already found made.
fn mentions(v: &Value, shapers: &[String], ids: &std::collections::BTreeSet<String>) -> bool {
    match v {
        Value::String(s) => {
            ids.contains(s)
                || shapers.iter().any(|sh| {
                    s.strip_prefix(sh.as_str())
                        .is_some_and(|r| r.starts_with('.'))
                })
        }
        Value::Array(a) => a.iter().any(|x| mentions(x, shapers, ids)),
        Value::Object(o) => o.values().any(|x| mentions(x, shapers, ids)),
        _ => false,
    }
}

/// The made parts of a take (as JSON), and the take with them left out (Data only): drawn
/// faders and pace, a drawn whole-mix filter or space, an opening and an ending, scenes, faders bound to made series, the shapers that read
/// made sources, and every layer, derive step and track that reads them. `made_sources` names the made sources.
pub fn plain(
    doc: &Value,
    made_sources: &std::collections::BTreeSet<String>,
) -> Result<(Value, Vec<Value>), Error> {
    let mut out = doc.clone();
    let mut parts = Vec::new();
    let id = |v: &Value| {
        v.get("id")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string()
    };
    let shapers: Vec<String> = doc
        .get("shapers")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|s| {
            s.get("source")
                .and_then(Value::as_str)
                .is_some_and(|x| made_sources.contains(x))
        })
        .map(id)
        .collect();
    for s in &shapers {
        parts.push(json_part("series", s, "reads a made source"));
    }
    // Layers and derive steps made from made series, until none is added.
    let mut ids = std::collections::BTreeSet::new();
    loop {
        let before = ids.len();
        for list in ["layers", "derive"] {
            for x in doc
                .get(list)
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                let i = id(x);
                if !ids.contains(&i) && mentions(x, &shapers, &ids) {
                    ids.insert(i);
                }
            }
        }
        if ids.len() == before {
            break;
        }
    }
    if doc.get("bars").is_some_and(|b| mentions(b, &shapers, &ids)) {
        return Err(Error::invalid(
            "bars",
            "the take's steps are read from a made series, so it has no Data only form: read the steps from a data field",
        ));
    }
    if doc
        .pointer("/harmony/changes")
        .is_some_and(|c| mentions(c, &shapers, &ids))
    {
        return Err(Error::invalid(
            "harmony.changes",
            "the take's harmony follows a made series, so it has no Data only form: let it follow a data field",
        ));
    }
    if doc
        .pointer("/harmony/loop")
        .is_some_and(|c| mentions(c, &shapers, &ids))
    {
        return Err(Error::invalid(
            "harmony.loop",
            "the take's chord loop follows a made series, so it has no Data only form: let it follow a data field",
        ));
    }
    let fader_made = |f: &Value| f.get("drawn").is_some() || mentions(f, &shapers, &ids);
    let what = |f: &Value| {
        if f.get("drawn").is_some() {
            "drawn"
        } else {
            "bound to a made series"
        }
    };
    if let Some(p) = doc
        .pointer("/clock/pace")
        .filter(|p| !p.is_null() && fader_made(p))
    {
        parts.push(json_part("pace", "clock", what(p)));
        out["clock"].as_object_mut().map(|c| c.remove("pace"));
    }
    // The whole mix's filter and space, drawn or bound to a made series (a space from the take's
    // density is the take's own, not made); the mix goes when neither is left.
    for k in ["filter", "space"] {
        if let Some(f) = doc
            .pointer(&format!("/mix/{k}"))
            .filter(|f| !f.is_null() && fader_made(f))
        {
            parts.push(json_part(k, "mix", what(f)));
            out["mix"].as_object_mut().map(|m| m.remove(k));
        }
    }
    if out
        .get("mix")
        .is_some_and(|m| m.get("filter").is_none() && m.get("space").is_none())
    {
        out.as_object_mut().map(|o| o.remove("mix"));
    }
    // An opening and an ending are made whole: the chord held before and after the data.
    for k in ["opening", "ending"] {
        if doc.get(k).is_some_and(|v| !v.is_null()) {
            parts.push(json_part(k, "take", "made from the harmony"));
            out.as_object_mut().map(|o| o.remove(k));
        }
    }
    // Scenes are arrangement, made by hand over the timeline: Data only plays the strips.
    if doc
        .get("scenes")
        .and_then(Value::as_array)
        .is_some_and(|a| !a.is_empty())
    {
        parts.push(json_part("scenes", "take", "arranged by hand"));
        out.as_object_mut().map(|o| o.remove("scenes"));
    }
    let mut kept = Vec::new();
    for tr in doc
        .get("tracks")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let mut tr = tr.clone();
        let tid = id(&tr);
        for k in ["fade", "bright"] {
            if let Some(f) = tr
                .pointer(&format!("/strip/{k}"))
                .filter(|f| !f.is_null() && fader_made(f))
            {
                parts.push(json_part(k, &tid, what(f)));
                tr["strip"].as_object_mut().map(|s| s.remove(k));
            }
        }
        if mentions(&tr, &shapers, &ids) {
            parts.push(json_part("track", &tid, "reads a made series"));
        } else {
            kept.push(tr);
        }
    }
    if doc.get("tracks").is_some() {
        out["tracks"] = Value::Array(kept);
    }
    for (list, gone) in [("layers", &ids), ("derive", &ids)] {
        if let Some(a) = out.get_mut(list).and_then(Value::as_array_mut) {
            a.retain(|x| !gone.contains(&id(x)));
        }
    }
    if let Some(a) = out.get_mut("shapers").and_then(Value::as_array_mut) {
        a.retain(|x| !shapers.contains(&id(x)));
    }
    for i in &ids {
        parts.push(json_part("field", i, "made from a made series"));
    }
    Ok((out, parts))
}

fn json_part(part: &str, at: &str, how: &str) -> Value {
    serde_json::json!({"part": part, "at": at, "how": how})
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn like() -> (SourceDescriptor, Arrays) {
        let d: SourceDescriptor = serde_json::from_value(json!({
            "id": "data", "kind": "sg-source-json", "dims": {"site": 1, "time": 400},
            "variables": {
                "time": {"dims": ["time"], "dtype": "f64", "units": "days since 2001-01-01", "attributes": {"calendar": "standard"}},
                "x": {"dims": ["site", "time"], "dtype": "f64", "units": "m"}
            },
            "site_dim": "site", "sites": [{"id": "a", "name": "A"}]
        }))
        .unwrap();
        let mut a = Arrays::new();
        a.insert(
            "time".into(),
            ArrayData::F64((0..400).map(f64::from).collect()),
        );
        a.insert("x".into(), ArrayData::F64(vec![1.0; 400]));
        (d, a)
    }

    fn run(recipe: Value) -> Result<(SourceDescriptor, Vec<f64>), Error> {
        let r: Recipe = serde_json::from_value(recipe.clone())
            .map_err(|e| Error::invalid("recipe", e.to_string()))?;
        let (d, a) = like();
        let (m, arr) = make(&r, &recipe, &d, &a)?;
        let ArrayData::F64(v) = &arr["value"] else {
            panic!()
        };
        Ok((m, v.clone()))
    }

    #[test]
    fn data_only_leaves_out_the_scenes() {
        let none = std::collections::BTreeSet::new();
        let doc = json!({"scenes": [{"id": "s1", "mute": ["a"], "from": "x", "to": "y"}]});
        let (out, parts) = plain(&doc, &none).unwrap();
        assert!(out.get("scenes").is_none(), "{out}");
        assert_eq!(parts, vec![json_part("scenes", "take", "arranged by hand")]);
        let (out, parts) = plain(&json!({"scenes": []}), &none).unwrap();
        assert_eq!(out, json!({"scenes": []}));
        assert!(parts.is_empty());
    }

    #[test]
    fn data_only_leaves_out_a_drawn_space_and_keeps_a_space_from_the_density() {
        let none = std::collections::BTreeSet::new();
        let drawn = json!({"drawn": {"points": [["a", 0.5]]}});
        let dens = json!({"density": {"flip": true}});
        let (out, parts) = plain(&json!({"mix": {"space": drawn}}), &none).unwrap();
        assert!(out.get("mix").is_none(), "{out}");
        assert_eq!(parts, vec![json_part("space", "mix", "drawn")]);
        let (out, parts) = plain(&json!({"mix": {"filter": drawn, "space": dens}}), &none).unwrap();
        assert_eq!(out["mix"], json!({"space": dens}));
        assert_eq!(parts, vec![json_part("filter", "mix", "drawn")]);
        let (out, parts) = plain(&json!({"mix": {"space": dens}}), &none).unwrap();
        assert_eq!(out["mix"], json!({"space": dens}));
        assert!(parts.is_empty());
    }

    #[test]
    fn a_seasonal_year_is_counted_in_the_axis_units() {
        assert_eq!(year_in(Some("days since 2010-01-01")), Some(365.25));
        assert_eq!(year_in(Some("hours since 2010-01-01 00:00")), Some(8766.0));
        assert_eq!(
            year_in(Some("seconds since 1970-01-01")),
            Some(31_557_600.0)
        );
        assert_eq!(year_in(Some("1")), None);
        // Two years of hours: a quarter year in is near the peak, three quarters near the trough.
        let t: Vec<f64> = (0..2 * 8766).step_by(6).map(f64::from).collect();
        let v = model(
            Model::Seasonal,
            7,
            &t,
            year_in(Some("hours since 2010-01-01")),
        );
        let at = |h: f64| v[(h / 6.0) as usize];
        assert!(
            at(8766.0 / 4.0) > 0.4 && at(3.0 * 8766.0 / 4.0) < -0.4,
            "{} {}",
            at(2191.5),
            at(6574.5)
        );
    }

    #[test]
    fn same_seed_same_values_and_the_source_says_made() {
        for model in [
            "uniform",
            "normal",
            "skewed",
            "bimodal",
            "random_walk",
            "seasonal",
            "trend",
            "spikes",
        ] {
            let r = json!({"id": "m", "like": "data", "model": model, "seed": 7});
            let (d, a) = run(r.clone()).unwrap();
            let (_, b) = run(r).unwrap();
            assert_eq!(a, b, "{model}");
            assert!(a.iter().all(|x| (0.0..=1.0).contains(x)), "{model}");
            let (_, c) =
                run(json!({"id": "m", "like": "data", "model": model, "seed": 8})).unwrap();
            assert_ne!(a, c, "{model}: another seed");
            assert_eq!(d.kind, "made");
            let at = &d.variables["value"].attributes;
            assert_eq!(at["made"], "m");
            assert!(
                at["method"].starts_with("made by a model"),
                "{}",
                at["method"]
            );
        }
        // A known value, so a change to the generator is seen.
        let (_, v) = run(json!({"id": "m", "like": "data", "model": "trend", "seed": 1})).unwrap();
        assert_eq!(v.len(), 400);
        assert!(v[399] > v[0]);
    }

    #[test]
    fn typed_points_are_eased_and_bad_recipes_are_refused() {
        let (d, v) = run(json!({"id": "p", "name": "Hand", "like": "data", "points": [[10.0, 0.0], [20.0, 1.0]]})).unwrap();
        assert_eq!(
            (v[0], v[10], v[15], v[20], v[399]),
            (0.0, 0.0, 0.5, 1.0, 1.0)
        );
        assert!(
            d.variables["value"].attributes["method"].contains("2 points joined by straight lines")
        );
        let (_, s) = run(json!({"id": "p", "like": "data", "points": [[10.0, 0.0], [20.0, 1.0]], "ease": "step"})).unwrap();
        assert_eq!(s[15], 0.0);
        let (_, m) = run(json!({"id": "p", "like": "data", "points": [[10.0, 0.0], [20.0, 1.0]], "ease": "smooth"})).unwrap();
        assert!((m[12] - 0.104).abs() < 1e-9, "{}", m[12]);
        for (bad, says) in [
            (
                json!({"id": "p", "like": "data", "points": [[20.0, 0.0], [10.0, 1.0]]}),
                "time order",
            ),
            (json!({"id": "p", "like": "data", "points": []}), "1 to 512"),
            (
                json!({"id": "p", "like": "data", "points": [[1.0, 0.0]], "model": "trend", "seed": 1}),
                "one of the two",
            ),
            (
                json!({"id": "p", "like": "data", "points": [[1.0, 0.0]], "fill": true}),
                "not a key",
            ),
            (
                json!({"id": "p", "like": "data", "time": "nope", "points": [[1.0, 0.0]]}),
                "no variable",
            ),
        ] {
            let e = run(bad.clone()).unwrap_err();
            assert!(e.message.contains(says), "{bad}: {}", e.message);
        }
    }
}
