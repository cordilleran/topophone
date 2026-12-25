//! The field table's acceptance tests (0.5.1, trial on the harmony part): `take.schema`,
//! `take.edits`, written from the design before the code. The takes made
//! here run on an invented river year; no work data.
use crate::policy::{AGENT_EDITS, REVIEWED};
use crate::store::{ArrayData, Arrays};
use crate::{Caller, Session};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

/// Step labels of the made progression, and the labels the edits move them to. None appears
/// anywhere else in a take or a reply, so each is its own sentinel.
const FROM_1: &str = "2023-11-15";
const FROM_1B: &str = "2023-11-20";
const FROM_2: &str = "2024-03-17";
const FROM_2B: &str = "2024-03-22";
const FROM_3: &str = "2024-05-23";
/// Edges no other number in a take or a reply spells; all exact in binary.
const EDGE_1: f64 = 1234.5625;
const EDGE_2: f64 = 2345.6875;
const EDGE_3: f64 = 3456.8125;
const EDGE_1B: f64 = 1299.4375;
const EDGE_2B: f64 = 2399.3125;

const MAJOR: [u8; 7] = [0, 2, 4, 5, 7, 9, 11];

// ---- takes

pub(crate) fn progression(bass: bool) -> Value {
    let mut h = json!({"root_midi": 45, "scale": MAJOR, "lead": "nearest", "progression": [
        {"id": "c1", "from": FROM_1, "root_offset": 0, "scale": [0, 3, 7], "name": "first words"},
        {"id": "c2", "from": FROM_2, "root_offset": 5}]});
    if bass {
        h["progression"][0]["bass_offset"] = json!(2);
    }
    h
}

pub(crate) fn looped() -> Value {
    json!({"root_midi": 45, "scale": MAJOR,
        "changes": {"field": "river.value", "edges": [EDGE_1], "modes": [
            {"id": "low", "root_offset": 0, "scale": MAJOR},
            {"id": "high", "root_offset": 5, "scale": MAJOR}]},
        "loop": {"field": "river.value", "edges": [EDGE_2, EDGE_3], "loops": [
            {"id": "dry", "degrees": [0, 3]}, {"id": "mid", "degrees": [4]},
            {"id": "wet", "degrees": [5]}], "measures": 2, "guard": true}})
}

/// Changes with a bass under each mode (a chord loop refuses one).
pub(crate) fn bass_modes() -> Value {
    json!({"root_midi": 45, "scale": MAJOR,
        "changes": {"field": "river.value", "edges": [EDGE_1], "modes": [
            {"id": "low", "root_offset": 0, "scale": MAJOR, "bass_offset": 2},
            {"id": "high", "root_offset": 5, "scale": MAJOR, "bass_offset": -5}]}})
}

/// Lists that are empty leaves.
pub(crate) fn empty_edges() -> Value {
    json!({"root_midi": 45, "scale": MAJOR,
        "changes": {"field": "river.value", "edges": [], "modes": [{"id": "one", "scale": MAJOR}]},
        "loop": {"field": "river.value", "edges": [], "loops": [{"id": "one", "degrees": [0]}],
            "measures": 1, "guard": false}})
}

fn plain() -> Value {
    json!({"root_midi": 45, "scale": MAJOR})
}

fn made() -> Vec<Value> {
    vec![progression(true), looped(), bass_modes(), empty_edges()]
}

/// A one-gauge river year lifted to a take "t", with this harmony and an empty log.
fn session(harmony: Value) -> Session {
    let days = 400usize; // from 2023-09-01
    let t: Vec<f64> = (0..days).map(|d| d as f64).collect();
    let q: Vec<f32> = (0..days)
        .map(|d| (4.0 + 60.0 * (-((d as f64 - 270.0) / 25.0).powi(2)).exp()) as f32)
        .collect();
    let desc = json!({"source": {"id": "river", "kind": "fixture", "dims": {"site": 1, "time": days},
        "variables": {"time": {"dims": ["time"], "dtype": "f64", "units": "days since 2023-09-01", "attributes": {"calendar": "standard"}},
                      "q": {"dims": ["site", "time"], "dtype": "f32", "units": "m3/s"}},
        "site_dim": "site",
        "sites": [{"id": "G1", "name": "Gauge", "lat": 49.4, "lon": -118.5}]}});
    let arrays: Arrays = BTreeMap::from([
        ("time".to_string(), ArrayData::F64(t)),
        ("q".to_string(), ArrayData::F32(q)),
    ]);
    let mut s = Session::new(Caller::Cli);
    s.add_source(&desc, arrays).unwrap();
    let plan = json!({"kind": "daily_series/1", "source": "river", "variable": "q", "gauges": ["G1"], "year": 2024});
    s.run("plan.set", &json!({"name": "wy", "plan": plan}))
        .unwrap();
    s.run("plan.lift", &json!({"name": "wy", "as": "t"}))
        .unwrap();
    let mut doc = take_of(&mut s);
    doc["harmony"] = harmony;
    s.run("plan.set", &json!({"name": "t", "plan": doc}))
        .unwrap();
    s.run("score.build", &json!({"plan": "t"}))
        .expect("the made take builds");
    s
}

pub(crate) fn take_of(s: &mut Session) -> Value {
    s.run("plan.get", &json!({"name": "t"})).unwrap()
}

pub(crate) fn data_takes() -> Vec<(String, Value)> {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../data");
    let mut out = Vec::new();
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        let name = p.file_name().unwrap().to_string_lossy().into_owned();
        if name.starts_with("take_") && name.ends_with(".json") {
            let text = std::fs::read_to_string(&p).unwrap();
            out.push((name, serde_json::from_str(&text).unwrap()));
        }
    }
    assert!(out.len() >= 20, "only {} takes read", out.len());
    out
}

// ---- rows and paths

pub(crate) fn parts() -> Vec<String> {
    let v = Session::new(Caller::Cli)
        .run("take.schema", &json!({}))
        .unwrap();
    let parts: Vec<String> = serde_json::from_value(v["parts"].clone()).unwrap();
    let once: BTreeSet<&String> = parts.iter().collect();
    assert_eq!(once.len(), parts.len(), "{parts:?}");
    for p in ["harmony", "tracks", "layers", "clock", "shapers", "mix"] {
        assert!(parts.iter().any(|x| x == p), "no part {p}: {parts:?}");
    }
    parts
}

pub(crate) fn rows() -> Vec<Value> {
    parts();
    let v = Session::new(Caller::Cli)
        .run("take.schema", &json!({}))
        .unwrap();
    let rows = v["rows"].as_array().unwrap().clone();
    assert!(rows.len() >= 30, "only {} rows", rows.len());
    rows
}

pub(crate) fn path_of(row: &Value) -> &str {
    row["path"].as_str().expect("a row has a path")
}

pub(crate) fn matches(pattern: &str, path: &str) -> bool {
    let (a, b): (Vec<_>, Vec<_>) = (pattern.split('/').collect(), path.split('/').collect());
    a.len() == b.len() && a.iter().zip(&b).all(|(p, s)| p == s || *p == "*")
}

pub(crate) fn is_leaf(v: &Value) -> bool {
    match v {
        Value::Object(m) => m.is_empty(),
        Value::Array(a) => a.is_empty(),
        _ => true,
    }
}

/// Every value at and under `path`, containers too.
pub(crate) fn walk(path: &str, v: &Value, out: &mut Vec<(String, Value)>) {
    out.push((path.to_string(), v.clone()));
    match v {
        Value::Object(m) => {
            for (k, x) in m {
                walk(&format!("{path}/{k}"), x, out);
            }
        }
        Value::Array(a) => {
            for (i, x) in a.iter().enumerate() {
                walk(&format!("{path}/{i}"), x, out);
            }
        }
        _ => {}
    }
}

fn nodes(harmony: &Value) -> Vec<(String, Value)> {
    let mut out = Vec::new();
    walk("/harmony", harmony, &mut out);
    out
}

pub(crate) fn row_for<'a>(rows: &'a [Value], path: &str) -> Vec<&'a Value> {
    rows.iter().filter(|r| matches(path_of(r), path)).collect()
}

fn harmony_row(row: &Value) -> bool {
    let p = path_of(row);
    p == "/harmony" || p.starts_with("/harmony/")
}

// ---- ops and replies

pub(crate) fn replace(path: &str, value: Value) -> Value {
    json!({"op": "replace", "path": path, "value": value})
}
pub(crate) fn add(path: &str, value: Value) -> Value {
    json!({"op": "add", "path": path, "value": value})
}
pub(crate) fn remove(path: &str) -> Value {
    json!({"op": "remove", "path": path})
}

fn rev(s: &mut Session) -> u64 {
    s.run("take.log", &json!({"take": "t"})).unwrap()["rev"]
        .as_u64()
        .unwrap()
}

fn apply(s: &mut Session, ops: Vec<Value>) -> Result<Value, sg_core::Error> {
    let at = rev(s);
    s.run("take.op", &json!({"take": "t", "rev": at, "ops": ops}))
}

pub(crate) fn op(s: &mut Session, ops: Vec<Value>) {
    apply(s, ops.clone()).unwrap_or_else(|e| panic!("{ops:?}: {e}"));
}

pub(crate) fn undo(s: &mut Session) {
    let at = rev(s);
    s.run("take.undo", &json!({"take": "t", "rev": at}))
        .unwrap();
}

/// The `take.edits` reply for "t".
pub(crate) fn edits(s: &mut Session) -> Value {
    s.run("take.edits", &json!({"take": "t"})).unwrap()
}

pub(crate) fn entries(v: &Value) -> Vec<Value> {
    v["entries"].as_array().expect("entries").clone()
}

pub(crate) fn text(e: &Value) -> &str {
    e["text"].as_str().expect("text")
}

pub(crate) fn lines(e: &Value) -> Vec<String> {
    e["lines"]
        .as_array()
        .expect("lines")
        .iter()
        .map(|l| l.as_str().expect("a line is a string").to_string())
        .collect()
}

/// A line's verb and path, and its value read back from compact JSON.
fn parse_line(l: &str) -> (String, String, Option<Value>) {
    let mut it = l.splitn(3, ' ');
    let verb = it.next().unwrap().to_string();
    let path = it.next().expect("a path").to_string();
    let value = it.next().map(|v| {
        let x: Value = serde_json::from_str(v).unwrap_or_else(|e| panic!("{l}: {e}"));
        assert_eq!(x.to_string().len(), v.len(), "compact JSON: {l}");
        x
    });
    (verb, path, value)
}

/// What an entry says: its sentence and lines as one string.
pub(crate) fn said(e: &Value) -> String {
    format!("{}\n{}", text(e), lines(e).join("\n"))
}

pub(crate) fn plain_words(t: &str) {
    for bad in ["/", "{", "}", "[", "]", "\"", "root_midi", "root_offset"] {
        assert!(!t.contains(bad), "{bad} in a sentence: {t}");
    }
    assert!(t.chars().count() <= 160, "over 160 characters: {t}");
}

// ---- 1 and 2: the rows cover the takes

#[test]
fn t1_every_harmony_leaf_and_container_matches_exactly_one_row() {
    let rows = rows();
    let mut docs: Vec<(String, Value)> = data_takes()
        .into_iter()
        .map(|(n, d)| (n, d["harmony"].clone()))
        .collect();
    for (i, h) in made().into_iter().enumerate() {
        // Through the engine, so these are takes it accepts, as it writes them.
        let mut s = session(h);
        docs.push((format!("made {i}"), take_of(&mut s)["harmony"].clone()));
    }
    let mut leaves = 0;
    let mut keys = BTreeSet::new();
    for (name, h) in &docs {
        assert!(h.is_object(), "{name} has a harmony");
        for (path, v) in nodes(h) {
            let n = row_for(&rows, &path).len();
            assert_eq!(n, 1, "{name}: {path} matches {n} rows");
            leaves += usize::from(is_leaf(&v));
            keys.insert(path.rsplit('/').next().unwrap().to_string());
        }
    }
    assert!(leaves > 150, "only {leaves} leaves walked");
    for k in [
        "root_midi",
        "scale",
        "changes",
        "progression",
        "lead",
        "loop",
        "field",
        "edges",
        "modes",
        "id",
        "from",
        "root_offset",
        "name",
        "bass_offset",
        "loops",
        "degrees",
        "measures",
        "guard",
    ] {
        assert!(keys.contains(k), "no take here uses {k}");
    }
}

#[test]
fn t2_no_path_has_two_rows_and_no_row_is_unused() {
    let rows = rows();
    for (i, a) in rows.iter().enumerate() {
        for b in &rows[i + 1..] {
            let (x, y): (Vec<_>, Vec<_>) = (
                path_of(a).split('/').collect(),
                path_of(b).split('/').collect(),
            );
            let overlap = x.len() == y.len()
                && x.iter()
                    .zip(&y)
                    .all(|(p, q)| p == q || *p == "*" || *q == "*");
            assert!(!overlap, "{} and {}", path_of(a), path_of(b));
        }
    }
    let mut seen = Vec::new();
    for h in made() {
        let mut s = session(h);
        seen.extend(nodes(&take_of(&mut s)["harmony"]));
    }
    for r in rows.iter().filter(|r| harmony_row(r)) {
        let p = path_of(r);
        assert!(
            seen.iter().any(|(q, _)| matches(p, q)),
            "{p} matches nothing"
        );
    }
}

#[test]
fn the_rows_have_the_shape_and_classes_the_design_gives() {
    let rows = rows();
    for r in &rows {
        let p = path_of(r);
        for k in r.as_object().unwrap().keys() {
            assert!(
                [
                    "path",
                    "label",
                    "kind",
                    "origin",
                    "agent",
                    "range",
                    "choices",
                    "read_only"
                ]
                .contains(&k.as_str()),
                "{p}: {k}"
            );
        }
        let label = r["label"].as_str().expect("label");
        assert!(
            !label.is_empty() && label == label.to_lowercase() && !label.contains(['_', '/']),
            "{p}: {label}"
        );
        let kind = r["kind"].as_str().expect("kind");
        assert!(
            [
                "number", "whole", "switch", "choice", "text", "step", "field", "id", "list",
                "object"
            ]
            .contains(&kind),
            "{p}: {kind}"
        );
        let origin = r["origin"].as_str().expect("origin");
        assert!(
            ["open", "setting", "chosen", "derived", "text"].contains(&origin),
            "{p}: {origin}"
        );
        assert!(r["agent"].is_boolean(), "{p}");
        assert_eq!(r.get("choices").is_some(), kind == "choice", "{p}");
        if let Some(w) = r.get("read_only") {
            assert!(w.as_str().is_some_and(|w| !w.is_empty()), "{p}");
        }
    }
    let class = [
        ("open", "/harmony/changes/field"),
        ("open", "/harmony/loop/field"),
        ("open", "/harmony/changes/modes/*/id"),
        ("open", "/harmony/progression/*/id"),
        ("open", "/harmony/loop/loops/*/id"),
        ("setting", "/harmony/root_midi"),
        ("setting", "/harmony/scale/*"),
        ("setting", "/harmony/changes/modes/*/scale/*"),
        ("setting", "/harmony/progression/*/scale/*"),
        ("setting", "/harmony/loop/loops/*/degrees/*"),
        ("setting", "/harmony/loop/measures"),
        ("setting", "/harmony/loop/guard"),
        ("chosen", "/harmony/progression/*/from"),
        ("derived", "/harmony/changes/edges/*"),
        ("derived", "/harmony/loop/edges/*"),
        ("text", "/harmony/progression/*/name"),
    ];
    for (want, p) in class {
        let r = rows.iter().find(|r| path_of(r) == p);
        assert_eq!(
            r.unwrap_or_else(|| panic!("no row {p}"))["origin"],
            want,
            "{p}"
        );
    }
    let lead = rows.iter().find(|r| path_of(r) == "/harmony/lead").unwrap();
    let choices: BTreeSet<&str> = lead["choices"]
        .as_array()
        .expect("lead has choices")
        .iter()
        .filter_map(Value::as_str)
        .collect();
    assert_eq!(choices, BTreeSet::from(["nearest", "root"]));
}

// ---- 3: ranges are the engine's rules

#[test]
fn t3_each_range_is_the_engines_rule_at_both_edges() {
    let want: [(&str, &str, Value, i64, i64); 9] = [
        (
            "/harmony/root_midi",
            "/harmony/root_midi",
            progression(true),
            0,
            96,
        ),
        (
            "/harmony/scale/*",
            "/harmony/scale/1",
            progression(true),
            0,
            11,
        ),
        (
            "/harmony/changes/modes/*/root_offset",
            "/harmony/changes/modes/0/root_offset",
            bass_modes(),
            -24,
            24,
        ),
        (
            "/harmony/changes/modes/*/bass_offset",
            "/harmony/changes/modes/0/bass_offset",
            bass_modes(),
            -24,
            24,
        ),
        (
            "/harmony/changes/modes/*/scale/*",
            "/harmony/changes/modes/0/scale/1",
            bass_modes(),
            0,
            11,
        ),
        (
            "/harmony/progression/*/root_offset",
            "/harmony/progression/0/root_offset",
            progression(true),
            -11,
            11,
        ),
        (
            "/harmony/progression/*/bass_offset",
            "/harmony/progression/0/bass_offset",
            progression(true),
            -24,
            24,
        ),
        (
            "/harmony/progression/*/scale/*",
            "/harmony/progression/0/scale/1",
            progression(true),
            0,
            11,
        ),
        (
            "/harmony/loop/measures",
            "/harmony/loop/measures",
            looped(),
            1,
            16,
        ),
    ];
    let rows = rows();
    let ranged: BTreeSet<&str> = rows
        .iter()
        .filter(|r| harmony_row(r) && r.get("range").is_some())
        .map(path_of)
        .collect();
    assert_eq!(ranged, want.iter().map(|w| w.0).collect::<BTreeSet<_>>());
    for (pattern, at, harmony, low, high) in want {
        let r = rows.iter().find(|r| path_of(r) == pattern).unwrap();
        let range: Vec<f64> = r["range"]
            .as_array()
            .expect("[low, high]")
            .iter()
            .map(|x| x.as_f64().unwrap())
            .collect();
        assert_eq!(range, [low as f64, high as f64], "{pattern}");
        for (v, ok) in [
            (low, true),
            (high, true),
            (low - 1, false),
            (high + 1, false),
        ] {
            let mut s = session(harmony.clone());
            match apply(&mut s, vec![replace(at, json!(v))]) {
                Ok(_) => assert!(ok, "{at} = {v} was accepted"),
                Err(e) => {
                    assert!(!ok, "{at} = {v} was refused: {e}");
                    assert!(e.code != "denied" && e.code != "conflict", "{at}: {e}");
                }
            }
        }
    }
}

// ---- 4: the agent key

#[test]
fn t4_an_agent_is_refused_exactly_where_the_row_says() {
    let l = looped;
    let p = || progression(false);
    let at = |h: Value, ptr: &str| h.pointer(&ptr["/harmony".len()..]).unwrap().clone();
    let changed = |ptr: &str, inner: &str, v: Value, h: Value| {
        let mut x = at(h, ptr);
        *x.pointer_mut(inner).unwrap() = v;
        x
    };
    let mut new_root = p();
    new_root["root_midi"] = json!(46);
    #[rustfmt::skip]
    let cases: Vec<(&str, &str, Value, Value)> = vec![
        ("/harmony", "/harmony", p(), new_root),
        ("/harmony/root_midi", "/harmony/root_midi", p(), json!(46)),
        ("/harmony/scale", "/harmony/scale", p(), json!([0, 2, 3, 5, 7, 8, 10])),
        ("/harmony/scale/*", "/harmony/scale/1", p(), json!(1)),
        ("/harmony/lead", "/harmony/lead", p(), json!("root")),
        ("/harmony/changes", "/harmony/changes", l(), changed("/harmony/changes", "/edges/0", json!(1.5), l())),
        ("/harmony/changes/field", "/harmony/changes/field", l(), json!("placed")),
        ("/harmony/changes/edges", "/harmony/changes/edges", l(), json!([1.5])),
        ("/harmony/changes/edges/*", "/harmony/changes/edges/0", l(), json!(1.5)),
        ("/harmony/changes/modes", "/harmony/changes/modes", l(), changed("/harmony/changes/modes", "/0/root_offset", json!(1), l())),
        ("/harmony/changes/modes/*", "/harmony/changes/modes/0", l(), changed("/harmony/changes/modes/0", "/root_offset", json!(1), l())),
        ("/harmony/changes/modes/*/id", "/harmony/changes/modes/0/id", l(), json!("other")),
        ("/harmony/changes/modes/*/root_offset", "/harmony/changes/modes/0/root_offset", l(), json!(1)),
        ("/harmony/changes/modes/*/scale", "/harmony/changes/modes/0/scale", l(), json!([0, 2, 3, 5, 7, 8, 10])),
        ("/harmony/changes/modes/*/scale/*", "/harmony/changes/modes/0/scale/1", l(), json!(1)),
        ("/harmony/changes/modes/*/bass_offset", "/harmony/changes/modes/0/bass_offset", bass_modes(), json!(3)),
        ("/harmony/progression", "/harmony/progression", p(), changed("/harmony/progression", "/1/root_offset", json!(6), p())),
        ("/harmony/progression/*", "/harmony/progression/0", p(), changed("/harmony/progression/0", "/root_offset", json!(1), p())),
        ("/harmony/progression/*/id", "/harmony/progression/0/id", p(), json!("other")),
        ("/harmony/progression/*/from", "/harmony/progression/0/from", p(), json!(FROM_1B)),
        ("/harmony/progression/*/root_offset", "/harmony/progression/0/root_offset", p(), json!(1)),
        ("/harmony/progression/*/scale", "/harmony/progression/0/scale", p(), json!([0, 4, 7])),
        ("/harmony/progression/*/scale/*", "/harmony/progression/0/scale/1", p(), json!(4)),
        ("/harmony/progression/*/name", "/harmony/progression/0/name", p(), json!("other words")),
        ("/harmony/progression/*/bass_offset", "/harmony/progression/0/bass_offset", progression(true), json!(3)),
        ("/harmony/loop", "/harmony/loop", l(), changed("/harmony/loop", "/measures", json!(3), l())),
        ("/harmony/loop/field", "/harmony/loop/field", l(), json!("placed")),
        ("/harmony/loop/edges", "/harmony/loop/edges", l(), json!([1.5, 2.5])),
        ("/harmony/loop/edges/*", "/harmony/loop/edges/0", l(), json!(1.5)),
        ("/harmony/loop/loops", "/harmony/loop/loops", l(), changed("/harmony/loop/loops", "/0/degrees", json!([0, 4]), l())),
        ("/harmony/loop/loops/*", "/harmony/loop/loops/0", l(), changed("/harmony/loop/loops/0", "/degrees", json!([0, 4]), l())),
        ("/harmony/loop/loops/*/id", "/harmony/loop/loops/0/id", l(), json!("other")),
        ("/harmony/loop/loops/*/degrees", "/harmony/loop/loops/0/degrees", l(), json!([0, 4])),
        ("/harmony/loop/loops/*/degrees/*", "/harmony/loop/loops/0/degrees/0", l(), json!(1)),
        ("/harmony/loop/measures", "/harmony/loop/measures", l(), json!(3)),
        ("/harmony/loop/guard", "/harmony/loop/guard", l(), json!(false)),
    ];
    let rows = rows();
    assert_eq!(
        rows.iter()
            .filter(|r| harmony_row(r))
            .map(path_of)
            .collect::<BTreeSet<_>>(),
        cases.iter().map(|c| c.0).collect::<BTreeSet<_>>(),
        "a row with no case here, or a case with no row"
    );
    let (mut allowed, mut denied) = (0, 0);
    for (pattern, path, harmony, value) in cases {
        let agent = rows.iter().find(|r| path_of(r) == pattern).unwrap()["agent"]
            .as_bool()
            .unwrap();
        let mut s = session(harmony);
        let mut whole = take_of(&mut s);
        assert_ne!(
            whole.pointer_mut(path).expect(path),
            &value,
            "{path}: no change"
        );
        let mut m = s.into_caller(Caller::Mcp);
        match apply(&mut m, vec![replace(path, value)]) {
            Ok(_) => {
                assert!(agent, "{path}: allowed, but the row says an agent may not");
                allowed += 1;
            }
            Err(e) => {
                assert_eq!(e.code, "denied", "{path}: refused for another reason: {e}");
                assert!(!agent, "{path}: denied, but the row says an agent may: {e}");
                denied += 1;
            }
        }
    }
    assert!(
        allowed >= 30 && denied >= 2,
        "{allowed} allowed, {denied} denied"
    );
}

// ---- 5: the edit log says the values

fn holds_each(s: &mut Session, sentinels: &[String]) {
    let o = edits(s).to_string();
    assert!(!sentinels.is_empty());
    for x in sentinels {
        assert!(o.contains(x.as_str()), "not said: {x}: {o}");
    }
}

#[test]
fn t5_edits_say_their_old_and_new_values() {
    let mut s = session(progression(false));
    op(
        &mut s,
        vec![replace("/harmony/progression/@c1/from", json!(FROM_1B))],
    );
    op(
        &mut s,
        vec![replace("/harmony/progression/1/from", json!(FROM_2B))],
    );
    op(
        &mut s,
        vec![add(
            "/harmony/progression/-",
            json!({"id": "c3", "from": FROM_3}),
        )],
    );
    holds_each(
        &mut s,
        &[FROM_1, FROM_1B, FROM_2, FROM_2B, FROM_3].map(String::from),
    );
    // Each entry alone, old value and new: the sentence too.
    let open = entries(&edits(&mut s));
    assert_eq!(open.len(), 3);
    for (i, old, new) in [(0, FROM_1, FROM_1B), (1, FROM_2, FROM_2B)] {
        for x in [old, new] {
            assert!(text(&open[i]).contains(x), "{}", text(&open[i]));
        }
    }
    assert!(said(&open[2]).contains(FROM_3));

    let mut s = session(looped());
    op(
        &mut s,
        vec![replace("/harmony/changes/edges/0", json!(EDGE_1B))],
    );
    op(
        &mut s,
        vec![replace("/harmony/loop/edges/0", json!(EDGE_2B))],
    );
    op(
        &mut s,
        vec![replace("/harmony/loop/edges", json!([EDGE_1, EDGE_2]))],
    );
    holds_each(
        &mut s,
        &[EDGE_1, EDGE_1B, EDGE_2, EDGE_2B, EDGE_3].map(|x| x.to_string()),
    );
}

// ---- 6: whole objects, and undo

#[test]
fn t6_a_whole_loop_or_progression_is_logged_whole_and_so_is_its_undo() {
    let labels = [FROM_1, FROM_2, FROM_3].map(String::from);
    let edges = [EDGE_1, EDGE_2, EDGE_3].map(|x| x.to_string());

    // A loop added, then undone; then replaced whole inside a replaced harmony.
    let lp = looped()["loop"].clone();
    let mut s = session(plain());
    op(&mut s, vec![add("/harmony/loop", lp.clone())]);
    let open = entries(&edits(&mut s));
    let (verb, path, value) = parse_line(&lines(&open[0])[0]);
    assert_eq!((verb.as_str(), path.as_str()), ("add", "/harmony/loop"));
    assert_eq!(value, Some(lp.clone()));
    assert_eq!(text(&open[0]), "Harmony, chord loop added.");
    undo(&mut s);
    assert_eq!(
        text(&entries(&edits(&mut s))[1]),
        "Undo: Harmony, chord loop removed."
    );
    holds_each(&mut s, &edges[1..]);
    // The undo of a removal carries the whole loop again.
    let mut s = session(looped());
    op(&mut s, vec![remove("/harmony/loop")]);
    undo(&mut s);
    let back = &entries(&edits(&mut s))[1];
    assert!(text(back).starts_with("Undo: "), "{}", text(back));
    assert_eq!(parse_line(&lines(back)[0]).2, Some(lp));
    holds_each(&mut s, &edges[1..]);

    // The whole progression replaced, the whole harmony replaced, and both undone.
    let mut s = session(progression(false));
    let mut next = progression(false)["progression"].clone();
    next[0]["from"] = json!(FROM_1B);
    op(&mut s, vec![replace("/harmony/progression", next)]);
    let mut all = progression(false);
    all["progression"][1]["from"] = json!(FROM_3);
    op(&mut s, vec![replace("/harmony", all)]);
    undo(&mut s);
    let mut sentinels = vec![FROM_1B.to_string()];
    sentinels.extend(labels.iter().cloned());
    holds_each(&mut s, &sentinels);
    let open = entries(&edits(&mut s));
    assert_eq!(open.len(), 3);
    for o in &open {
        assert!(
            sentinels.iter().any(|x| said(o).contains(x.as_str())),
            "{}",
            said(o)
        );
        plain_words(text(o));
    }
    let v = parse_line(&lines(&open[0])[0]).2.unwrap();
    assert_eq!(v[0]["from"], FROM_1B);
    assert_eq!(
        (&v[0]["id"], &v[1]["root_offset"]),
        (&json!("c1"), &json!(5))
    );
    assert!(text(&open[2]).starts_with("Undo: "), "{}", text(&open[2]));
}

// ---- 7: the log's shape and lines

#[test]
fn edits_are_one_entry_per_log_entry_oldest_first() {
    let mut s = session(plain());
    op(&mut s, vec![replace("/harmony/root_midi", json!(46))]);
    let mut m = s.into_caller(Caller::Mcp);
    op(&mut m, vec![replace("/harmony/root_midi", json!(47))]);
    let mut s = m.into_caller(Caller::Web);
    undo(&mut s);
    let v = s.run("take.edits", &json!({"take": "t"})).unwrap();
    assert_eq!((&v["take"], &v["rev"]), (&json!("t"), &json!(3)));
    let e = entries(&v);
    assert_eq!(e.len(), 3);
    for (i, (x, by)) in e.iter().zip(["person", "agent", "person"]).enumerate() {
        assert_eq!((&x["rev"], &x["by"]), (&json!(i + 1), &json!(by)));
        for k in x.as_object().unwrap().keys() {
            assert!(
                ["rev", "by", "undo_of", "undone", "text", "lines"].contains(&k.as_str()),
                "{k}"
            );
        }
    }
    assert_eq!(e[2]["undo_of"], 2);
    assert!(e[0].get("undo_of").is_none_or(Value::is_null));
    assert_eq!(e[1]["undone"], true);
    assert_ne!(e[0]["undone"], true);
    assert_eq!(lines(&e[0]), ["replace /harmony/root_midi 46"]);
    let later = s
        .run("take.edits", &json!({"take": "t", "after": 2}))
        .unwrap();
    assert_eq!(later["rev"], 3);
    assert_eq!(entries(&later), e[2..]);
    let none = s
        .run("take.edits", &json!({"take": "t", "after": 3}))
        .unwrap();
    assert!(entries(&none).is_empty());
}

// ---- section 4 and the lines of section 3

/// The one entry's sentence after these ops.
fn sentence(harmony: Value, ops: Vec<Value>) -> String {
    let mut s = session(harmony);
    op(&mut s, ops);
    let o = entries(&edits(&mut s));
    plain_words(text(&o[0]));
    text(&o[0]).to_string()
}

fn same(harmony: Value, ops: Vec<Value>, want: &str) {
    assert_eq!(sentence(harmony, ops), want);
}

#[test]
fn the_sentences_the_design_gives() {
    same(
        plain(),
        vec![replace("/harmony/root_midi", json!(47))],
        "Harmony, root note: 45 to 47.",
    );
    same(
        plain(),
        vec![replace("/harmony/scale", json!([0, 2, 3, 5, 7, 8, 10]))],
        "Harmony, scale: 0 2 4 5 7 9 11 to 0 2 3 5 7 8 10.",
    );
    same(
        plain(),
        vec![add("/harmony/loop", looped()["loop"].clone())],
        "Harmony, chord loop added.",
    );
    same(
        progression(false),
        vec![remove("/harmony/progression/@c2")],
        "Harmony, chord block c2 removed.",
    );
    same(
        progression(false),
        vec![remove("/harmony/progression/1")],
        "Harmony, chord block c2 removed.",
    );
    same(
        plain(),
        vec![
            replace("/harmony/root_midi", json!(46)),
            replace("/harmony/scale/1", json!(1)),
            replace("/harmony/scale/2", json!(3)),
        ],
        "Harmony, root note: 45 to 46, and 2 more changes.",
    );
    for path in [
        "/harmony/progression/@c1/from",
        "/harmony/progression/0/from",
    ] {
        let o = sentence(progression(false), vec![replace(path, json!(FROM_1B))]);
        assert_eq!(
            o,
            format!("Harmony, chord block c1, starts at: {FROM_1} to {FROM_1B}.")
        );
    }
}

#[test]
fn an_undo_says_what_its_own_ops_did() {
    let mut s = session(plain());
    op(&mut s, vec![replace("/harmony/root_midi", json!(47))]);
    undo(&mut s);
    let v = edits(&mut s);
    assert_eq!(text(&entries(&v)[1]), "Undo: Harmony, root note: 47 to 45.");
    assert_eq!(lines(&entries(&v)[1]), ["replace /harmony/root_midi 45"]);
}

#[test]
fn a_tracks_setting_is_said_with_its_path() {
    let mut s = session(plain());
    op(
        &mut s,
        vec![replace("/tracks/@flow/strip/level", json!(0.4375))],
    );
    let e = &entries(&edits(&mut s))[0];
    assert_eq!(text(e), "Track Flow, level: 1 to 0.4375.");
    assert_eq!(lines(e), ["replace /tracks/@flow/strip/level 0.4375"]);
}

#[test]
fn a_long_sentence_is_cut_at_a_word() {
    // Two-byte letters: a cut by bytes would fall short or split one.
    let long = vec!["rivière"; 60].join(" ");
    let t = sentence(
        progression(false),
        vec![replace("/harmony/progression/@c1/name", json!(long))],
    );
    assert!(t.starts_with("Harmony, chord block c1, "), "{t}");
    let head = t.strip_suffix('…').unwrap_or_else(|| panic!("no …: {t}"));
    assert!(
        head.trim_end().ends_with("rivière"),
        "cut inside a word: {t}"
    );
    assert!(t.chars().count() > 140, "cut far short: {t}");
}

// ---- 9: read only, and not for agents

#[test]
fn t9_mcp_is_refused_both_and_neither_changes_anything() {
    let calls = [
        ("take.schema", json!({})),
        ("take.edits", json!({"take": "t"})),
    ];
    let mut s = session(progression(false));
    op(&mut s, vec![replace("/harmony/root_midi", json!(47))]);
    let state = |s: &mut Session| {
        [
            ("project.save", json!({})),
            ("history", json!({})),
            ("take.log", json!({"take": "t"})),
        ]
        .map(|(id, p)| s.run(id, &p).unwrap())
    };
    let before = state(&mut s);
    for (id, p) in &calls {
        s.run(id, p).unwrap_or_else(|e| panic!("{id}: {e}"));
    }
    assert_eq!(state(&mut s), before);
    let mut m = s.into_caller(Caller::Mcp);
    let listed = m.run("commands", &json!({})).unwrap().to_string();
    for (id, p) in &calls {
        assert_eq!(m.run(id, p).unwrap_err().code, "denied", "{id}");
        assert!(!listed.contains(id), "{id} is listed to an agent");
        assert!(REVIEWED.iter().all(|r| r.0 != *id), "{id}");
        assert!(AGENT_EDITS.iter().all(|r| r.0 != *id), "{id}");
    }
    let mut w = m.into_caller(Caller::Web);
    for (id, p) in &calls {
        w.run(id, p)
            .unwrap_or_else(|e| panic!("{id} from the page: {e}"));
    }
    assert_eq!(state(&mut w), before);
}
