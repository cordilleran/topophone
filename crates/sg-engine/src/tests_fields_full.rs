//! The full field table's acceptance tests (0.5.1): every part of a take, written from sections
//! 7 and 8 of the design. The takes made here use every field and every variant of every tagged
//! type, on invented series; no work data. `every_field_of_the_types_is_in_a_made_take` asks the
//! take's own types what they accept, so a field left out here fails there.
use crate::store::{ArrayData, Arrays};
use crate::tests_fields::{
    add, data_takes, edits, entries, is_leaf, matches, op, path_of, plain_words, remove, replace,
    row_for, rows, said, take_of, text, undo, walk,
};
use crate::{Caller, Session};
use serde_json::{Map, Value, json};
use sg_core::take::Take;
use std::collections::{BTreeMap, BTreeSet};

// ---- the made takes

/// Step labels the takes are made with. No other string in a take spells them.
const L: [&str; 4] = ["2023-10-17", "2024-01-23", "2024-05-13", "2024-08-27"];

/// Two invented gauges, daily, 2019-09-01 on: `q` (and the same numbers read as snow).
fn source(s: &mut Session) {
    let days = 1900usize;
    let t: Vec<f64> = (0..days).map(|d| d as f64).collect();
    let mut q = Vec::with_capacity(2 * days);
    for g in 0..2 {
        for d in 0..days {
            let x = (d % 365) as f64;
            let peak = 60.0 * (-((x - 270.0) / 40.0).powi(2)).exp();
            let low = 40.0 * (-((x - 210.0) / 60.0).powi(2)).exp();
            q.push((4.0 + 2.0 * f64::from(g) + peak + low + (d % 7) as f64) as f32);
        }
    }
    let desc = json!({"source": {"id": "river", "kind": "fixture", "dims": {"site": 2, "time": days},
        "variables": {"time": {"dims": ["time"], "dtype": "f64", "units": "days since 2019-09-01", "attributes": {"calendar": "standard"}},
                      "q": {"dims": ["site", "time"], "dtype": "f32", "units": "mm"}},
        "site_dim": "site",
        "sites": [{"id": "G1", "name": "Upper", "lat": 49.4, "lon": -118.5, "elevation_m": 900.0},
                  {"id": "G2", "name": "Lower", "lat": 49.1, "lon": -118.2, "elevation_m": 500.0}]}});
    let arrays: Arrays = BTreeMap::from([
        ("time".to_string(), ArrayData::F64(t)),
        ("q".to_string(), ArrayData::F32(q)),
    ]);
    s.add_source(&desc, arrays).unwrap();
}

/// A session holding this take as "t", with an empty log.
fn open(doc: &Value) -> Session {
    let mut s = Session::new(Caller::Cli);
    source(&mut s);
    s.run("plan.set", &json!({"name": "t", "plan": doc}))
        .unwrap_or_else(|e| panic!("{}: {e}", doc["id"]));
    s.run("score.build", &json!({"plan": "t"}))
        .unwrap_or_else(|e| panic!("{}: {e}", doc["id"]));
    s
}

/// A number: fixed, or bound with every key a binding has.
fn num(bound: bool, field: &str, x: f64, lo: f64, hi: f64) -> Value {
    if bound {
        json!({"bind": {"field": field, "domain": [0.0, 90.0], "range": [lo, hi], "flip": true,
            "round": false, "levels": 4, "curve": 1.5}})
    } else {
        json!({"fixed": x})
    }
}
fn levels(bound: bool, fixed: u32) -> Value {
    if bound {
        json!({"levels": {"field": "placed", "edges": [0.5], "base": 1}})
    } else {
        json!({"fixed": fixed})
    }
}
fn when(field: &str) -> Value {
    json!({"field": field, "op": ">", "value": 7.0})
}
fn drawn(v: f64) -> Value {
    json!({"drawn": {"points": [[L[0], v], [L[2], v]], "ease": "step"}})
}
fn bound_fader(gate: bool, lo: f64, hi: f64) -> Value {
    let mut f = json!({"bind": {"field": "summary", "domain": [0.0, 90.0], "range": [lo, hi],
        "flip": false, "round": false, "levels": 3, "curve": 2.0}});
    if gate {
        f["gate"] = json!({"open": 0.6, "close": 0.0, "ramp_seconds": 1.0});
    }
    f
}

/// Every derive step, each of them on the river's field. A shaper's own list takes no measure.
fn derives(tag: &str, of: &str, shaper: bool) -> Vec<Value> {
    let mut d = vec![
        json!({"op": "baseline", "id": "base", "of": of, "stat": "median", "over": "all"}),
        json!({"op": "ratio", "id": "rat", "of": of, "to": "river.usual", "on_zero": [2.0, 0.0]}),
        json!({"op": "sum", "id": "plus", "of": of, "to": "river.usual", "mul": 0.5}),
        json!({"op": "reduce", "id": "red", "of": of, "stat": "max"}),
        json!({"op": "rescale", "id": "res", "of": of, "log": true, "over": "all", "digits": 6}),
        json!({"op": "smooth", "id": "smo", "of": of, "window": 3, "centred": true, "stat": "median"}),
        json!({"op": "diff", "id": "dif", "of": of, "lag": 2}),
        json!({"op": "affine", "id": "aff", "of": of, "mul": 2.0, "add": 1.0}),
        json!({"op": "crossings", "id": "cro", "of": of, "above": 20.0, "refractory": 3}),
        json!({"op": "rank", "id": "ran", "of": of, "over": "all"}),
        json!({"op": "slice", "id": "sli", "of": of, "above": 0.1, "below": 0.9}),
        json!({"op": "crowd", "id": "cwd", "of": of, "above": 0.5, "exp": 0.5}),
        json!({"op": "bin", "id": "bin", "events": "cro"}),
        json!({"op": "on_day", "id": "day", "month": 4, "day": 1}),
    ];
    if !shaper {
        d.push(json!({"op": "measure", "id": "mea", "of": of, "stat": "mean", "min_count": 2}));
    }
    for x in &mut d {
        x["id"] = json!(format!("{tag}{}", x["id"].as_str().unwrap()));
        if x["op"] == "bin" {
            x["events"] = json!(format!("{tag}cro"));
        }
    }
    d
}

fn origin() -> Value {
    json!({"pack": "made", "take": "none", "by": "test"})
}

fn track(id: &str, name: &str, kind: &str, emitter: Value) -> Value {
    json!({"id": id, "name": name, "kind": kind, "emitter": emitter,
        "strip": {"level": 1.0, "mute": false, "solo": false}})
}

fn series(bound: bool) -> Value {
    json!({"type": "series", "gate": "river.value",
        "register": {"order": "listed", "spacing_degrees": 3},
        "degree": num(bound, "placed", 3.0, 0.0, 10.0),
        "velocity": num(bound, "placed", 0.5, 0.25, 0.75),
        "count": levels(bound, 2), "walk_down_when": when("river.value"),
        "sub_steps": 4.0, "stagger": 0.25, "ring_slots": 1.5,
        "bright": num(bound, "placed", 0.5, 0.25, 0.75),
        "variants": [{"id": "low", "when": when("river.value"), "count": 1, "velocity": 0.5,
            "ring_slots": 1.0, "semitones": -12, "base_degree_only": true, "kind": "flow"}],
        "tie": true, "attack": 0.2, "glide": true})
}

fn sampled(by: Value, name: &str) -> Value {
    let mut e = series(false);
    e["tie"] = json!(false);
    e["glide"] = json!(false);
    let mut t = track(name, name, "flow", e);
    t["sampler"] = json!({"by": by, "between": "rest"});
    t
}

/// The take with everything in it. `bound` picks which variant every number, count, fader, pan
/// and cell takes, so the two together hold both.
fn full(bound: bool) -> Value {
    let mut first = track("flow", "Flow", "flow", series(bound));
    first["octave"] = json!(1);
    first["strip"]["pan"] = if bound {
        json!({"spread": {"order": "lon", "width": 0.8}})
    } else {
        json!({"fixed": -0.25})
    };
    first["strip"]["fade"] = if bound {
        bound_fader(true, 0.5, 1.5)
    } else {
        drawn(0.75)
    };
    first["strip"]["bright"] = if bound {
        bound_fader(true, 0.25, 0.75)
    } else {
        drawn(0.5)
    };
    first["when"] = when("river.value");
    first["cap"] = json!({"min_gap_seconds": 0.1, "max_per_step": 4, "per_voice": true});
    first["sampler"] = json!({"between": "hold", "by": {"kind": "spread", "hits": levels(bound, 2),
        "grid": 8, "rotate": 1, "rotate_by": {"G1": 2}, "hits_read": "slot"},
        "figure": {"notes": [0, 2, 4], "restart": bound, "sounding": levels(bound, 2),
            "chord": {"gap_seconds": 0.02, "stroke": "up"}}});
    first["origin"] = origin();
    first["layer"] = json!("smoothed");
    first["color"] = json!(2);
    first["regions"] = json!([{"id": "thaw", "name": "Thaw", "from": L[1], "to": L[2],
        "level": 0.5, "kind": "flow", "harmony": {"root_offset": 2, "scale": [0, 3, 7]}}]);

    let mut pattern = track(
        "beat",
        "Beat",
        "course",
        json!({"type": "pattern",
        "gate": "river.value", "register": {"order": "lat", "spacing_degrees": 2},
        "degree": num(bound, "placed", 2.0, 0.0, 7.0),
        "velocity": num(bound, "placed", 0.5, 0.25, 0.75), "hits": levels(bound, 3),
        "grid": 8, "rotate": 1, "rotate_by": {"G1": 3}, "hits_read": "slot",
        "ring_slots": 1.0, "stagger": 0.1, "bright": num(bound, "placed", 0.5, 0.25, 0.75)}),
    );
    pattern["jitter"] = json!({"seconds": num(bound, "placed", 0.02, 0.0, 0.05),
        "bias_seconds": 0.01, "seed": 3});
    pattern["regions"] = json!([{"id": "up", "name": "Up", "from": L[0], "to": L[1],
        "mute": true, "octave": 1}]);

    let mut events = json!({"type": "events", "table": "cro",
        "register": {"order": "elevation", "spacing_degrees": 2},
        "degree": num(bound, "value", 2.0, 0.0, 7.0),
        "velocity": num(bound, "value", 0.5, 0.25, 0.75), "ring_seconds": 1.0,
        "bright": num(bound, "value", 0.5, 0.25, 0.75), "within": "in_order"});
    if !bound {
        events["within"] = json!("together");
    }
    let drone = |bass: bool| {
        json!({"type": "hold", "field": "summary", "midi": 40,
            "level": num(bound, "summary", 0.4, 0.1, 0.6),
            "bright": num(bound, "summary", 0.5, 0.25, 0.75),
            "variants": [{"id": "deep", "when": when("summary"), "midi": 33, "level": 0.3}],
            "follow": !bass, "bass": bass, "sway": {"steps": 16, "depth": 0.3}})
    };
    let mut held = track("bass", "Bass", "drone", drone(true));
    held["sampler"] = json!({"by": {"kind": "grid", "steps": "x...x...",
        "cell": if bound { json!({"per_step": 2}) } else { json!({"steps": 2}) }}});
    let follower = track("pad", "Pad", "drone", drone(false));
    let noise = track(
        "wind",
        "Wind",
        "noise",
        json!({"type": "kernel", "kernel": "field_noise",
        "params": {"level": num(bound, "summary", 0.3, 0.1, 0.5),
            "bright": num(bound, "summary", 0.5, 0.2, 0.8),
            "pan": num(bound, "summary", 0.2, -0.5, 0.5)}}),
    );
    let pillow = track(
        "pillow",
        "Pillow",
        "snow",
        json!({"type": "kernel",
        "kernel": "pillow_texture",
        "params": {"curve": "snow.pillow", "points": 48, "degree": 2}}),
    );
    let mut drums = track(
        "kit",
        "Kit",
        "drums",
        json!({"type": "drums", "length": 8,
        "cell": if bound { json!({"per_step": 2}) } else { json!({"steps": 2}) },
        "kit": "sampled",
        "rows": [{"id": "k", "drum": "kick", "steps": "x...X...", "level_db": -3.0,
            "pan": 0.25, "mute": true}],
        "accent": num(bound, "summary", -6.0, -12.0, -3.0),
        "decay": num(bound, "summary", 0.2, 0.1, 0.5),
        "chance": num(bound, "summary", 0.9, 0.5, 1.0),
        "tuning": num(bound, "summary", 1.0, -2.0, 2.0), "seed": 5}),
    );
    drums["jitter"] = json!({"seconds": num(bound, "summary", 0.02, 0.0, 0.05), "seed": 4});

    let mut high = sampled(json!({"kind": "every", "every": 3}), "high");
    high["emitter"]["variants"] = json!([]);
    high["emitter"]["degree"] = json!({"fixed": 14});
    high["emitter"]["count"] = json!({"fixed": 1});
    high["octave"] = json!(1);
    let mut tracks = vec![
        first,
        pattern,
        track("drops", "Drops", "course", events),
        held,
        follower,
        noise,
        pillow,
        drums,
    ];
    tracks.push(sampled(
        json!({"kind": "chance", "chance": num(bound, "placed", 0.5, 0.2, 0.8),
        "seed": 9}),
        "luck",
    ));
    tracks.push(sampled(
        json!({"kind": "every", "every": 8, "offset": 2}),
        "nth",
    ));
    tracks.push(high);
    for (i, on) in [
        json!("peak"),
        json!("trough"),
        json!({"rises": 0.5}),
        json!({"falls": 0.4}),
        json!({"jumps": 0.9}),
    ]
    .into_iter()
    .enumerate()
    {
        tracks.push(sampled(
            json!({"kind": "event", "on": on}),
            &format!("turn{i}"),
        ));
    }

    let align = if bound {
        json!({"hold": true, "year_start_month": 10})
    } else {
        json!({"at": "04-01", "year_start_month": 10})
    };
    let mut river_derive = derives("s", "river.value", true);
    river_derive.retain(|d| d["op"] != "ratio" && d["op"] != "sum");
    river_derive.push(
        json!({"op": "ratio", "id": "srat", "of": "river.value", "to": "river.value",
        "on_zero": [2.0, 0.0]}),
    );
    river_derive.push(
        json!({"op": "sum", "id": "splus", "of": "river.value", "to": "river.value",
        "mul": 0.5}),
    );
    let mut derive = vec![
        json!({"op": "rescale", "id": "placed", "of": "river.value", "log": true, "over": "all", "digits": 9}),
        json!({"op": "reduce", "id": "summary", "of": "river.value", "stat": "median"}),
    ];
    derive.extend(derives("", "river.value", false));
    let space = if bound {
        json!({"density": {"flip": true, "range": [0.2, 0.8], "smooth_steps": 2}})
    } else {
        drawn(0.5)
    };
    json!({"kind": "take/1", "schema": sg_core::take::SCHEMA, "id": if bound { "bound" } else { "fixed" },
        "title": "Made take", "origin": origin(), "made_with": "a test",
        "shapers": [
            {"kind": "daily_series", "id": "river", "origin": origin(), "source": "river",
             "variable": "q", "time_variable": "time", "gauges": ["G1"], "year": 2024,
             "start_month": 10, "min_valid": 0.5, "usual": "record_day", "derive": river_derive},
            {"kind": "snow_course", "id": "snow", "origin": origin(), "source": "river",
             "variable": "q", "time_variable": "time",
             "voices": [{"id": "A", "name": "Alpha", "stations": ["G1"]}],
             "texture_station": "G2", "window_days": 15,
             "survey_days": [{"id": "mar1", "month": 3, "day": 1}],
             "record_first_year": 2020, "record_last_year": 2024, "derive": [], "align": align}],
        "clock": {"step_seconds": 0.25, "lead_in_seconds": 1.0, "play": [L[0], L[3]],
            "measure_steps": 4,
            "pace": if bound { bound_fader(false, 0.5, 2.0) } else { drawn(1.5) }},
        "harmony": if bound { crate::tests_fields::looped() } else { crate::tests_fields::progression(true) },
        "derive": derive,
        "layers": [{"id": "smoothed", "name": "Smoothed", "of": "river.value", "loaded": true,
            "color": 1, "steps": [
                {"op": "fit", "log": true, "over": "all"}, {"op": "rank", "over": "all"},
                {"op": "slice", "above": 0.1, "below": 0.9}, {"op": "usual", "stat": "mean"},
                {"op": "smooth", "window": 3, "centred": true},
                {"op": "measure", "stat": "mean", "min_count": 2}, {"op": "diff", "lag": 1},
                {"op": "crowd", "above": 0.5, "exp": 0.5}]}],
        "tracks": tracks,
        "bars": {"values": "river.value", "coverage": "river.value", "summary": "summary",
            "baselines": "base"},
        "exhibit": {"placed": "placed"},
        "words": {"value": "flow", "summary": "middle", "voice_noun": "gauge"},
        "map": {"layers": [{"id": "dots", "on": true, "lit_by": "flow", "size": "fixed",
            "radius": 9.0, "shape": "diamond", "color": 3, "opacity": 0.5, "labels": true,
            "lit": true}]},
        "loops": [{"id": "spring", "name": "Spring", "from": L[1], "to": L[2]}],
        "scenes": [{"id": "quiet", "name": "Quiet", "mute": ["beat"], "from": L[2], "to": L[3]}],
        "opening": {"seconds": 4.0, "chord": [0, 7, 12]},
        "ending": {"seconds": 6.0, "chord": [0, 7]},
        "mix": {"filter": if bound { bound_fader(true, 0.25, 0.75) } else { drawn(0.5) },
            "resonance": 0.5, "space": space},
        "loop_span": [L[0], L[2]], "loop_on": true})
}

/// A small take on a time-stamped shaper, by calendar buckets or by a grid of minutes.
fn timed(bucket: bool) -> Value {
    let mut sh = json!({"kind": "time_series", "id": "ts", "origin": origin(), "source": "river",
        "time_variable": "time", "sites": ["G1"],
        "fields": [{"id": "flow", "variable": "q"}], "derive": []});
    if bucket {
        sh["bucket"] = json!({"by": "year", "year_start_month": 10,
            "around": {"month": 4, "day": 1, "days": 10}});
        sh["fields"][0]["stat"] = json!("mean");
        sh["fields"][0]["min_count"] = json!(1);
        sh["from"] = json!("2020-01-13");
        sh["to"] = json!("2023-11-29");
    } else {
        sh["step_minutes"] = json!(1440);
        sh["utc_offset_minutes"] = json!(60);
        sh["from"] = json!("2023-10-03T01:00+01:00");
        sh["to"] = json!("2023-12-19T01:00+01:00");
    }
    let mut e = series(false);
    e["gate"] = json!("ts.flow");
    e["degree"] = json!({"fixed": 0});
    e["walk_down_when"] = when("ts.flow");
    e["variants"] = json!([]);
    json!({"kind": "take/1", "schema": sg_core::take::SCHEMA,
        "id": if bucket { "yearly" } else { "stamped" }, "title": "Timed", "shapers": [sh],
        "clock": {"step_seconds": 0.5, "lead_in_seconds": 0.0},
        "harmony": {"root_midi": 45, "scale": [0, 2, 4, 7, 9]}, "derive": [],
        "tracks": [track("flow", "Flow", "flow", e)],
        "bars": {"values": "ts.flow", "coverage": "ts.flow"}, "exhibit": {}})
}

/// A take that names no step label, so what moves the labels can move.
fn unlabelled() -> Value {
    let mut e = series(false);
    e["count"] = json!({"fixed": 1});
    e["tie"] = json!(false);
    e["glide"] = json!(false);
    json!({"kind": "take/1", "schema": sg_core::take::SCHEMA, "id": "unlabelled", "title": "Plain",
        "shapers": [{"kind": "daily_series", "id": "river", "source": "river", "variable": "q",
            "gauges": ["G1"], "year": 2023}],
        "clock": {"step_seconds": 0.25, "lead_in_seconds": 1.0},
        "harmony": {"root_midi": 45, "scale": [0, 2, 4, 7, 9]},
        "derive": [{"op": "rescale", "id": "placed", "of": "river.value"}],
        "tracks": [track("flow", "Flow", "flow", e)],
        "bars": {"values": "river.value", "coverage": "river.value"}, "exhibit": {}})
}

/// Each made take as the engine writes it back, its sources recorded.
pub(crate) fn made_full() -> Vec<Value> {
    let mut chords = full(false);
    chords["id"] = json!("modes");
    chords["harmony"] = crate::tests_fields::bass_modes();
    chords["mix"]["space"] = bound_fader(true, 0.25, 0.75);
    let mut empty = full(false);
    empty["id"] = json!("empty");
    empty["harmony"] = crate::tests_fields::empty_edges();
    [
        full(true),
        full(false),
        chords,
        empty,
        timed(true),
        timed(false),
        unlabelled(),
    ]
    .into_iter()
    .map(|d| {
        let mut s = open(&d);
        let refs = s.run("take.sources", &json!({"name": "t"})).unwrap();
        let mut out = take_of(&mut s);
        out["sources"] = refs["sources"].clone();
        take_of(&mut open(&out))
    })
    .collect()
}

/// Rows the types call for that no accepted take can hold, so no take.op can reach them: a row
/// there is allowed and not required.
const NEVER_IN_A_TAKE: [&str; 6] = [
    "/clock/pace/gate",
    "/clock/pace/density",
    "/tracks/*/strip/fade/density",
    "/tracks/*/strip/bright/density",
    "/mix/filter/density",
    "/loops/*/mute",
];

fn never(path: &str) -> bool {
    let p = pattern(path);
    NEVER_IN_A_TAKE
        .iter()
        .any(|n| p == *n || p.starts_with(&format!("{n}/")))
        || p.starts_with("/shapers/*/derive/*/min_count")
        || p == "/shapers/*/derive/*/op/measure"
}

/// A concrete path with every index and map key as `*`, except the two places of a drawn pair.
fn pattern(path: &str) -> String {
    let segs: Vec<&str> = path.split('/').collect();
    let mut out: Vec<String> = Vec::new();
    for (i, s) in segs.iter().enumerate() {
        let in_map = i > 0 && ["rotate_by", "exhibit"].contains(&segs[i - 1]);
        let in_pair = i > 1 && segs[i - 2] == "points";
        let index = s.parse::<usize>().is_ok() && !in_pair;
        out.push(if index || in_map {
            "*".into()
        } else {
            (*s).to_string()
        });
    }
    out.join("/")
}

/// Every node under the root of each take: (take, path, value).
fn every_node(docs: &[Value]) -> Vec<(usize, String, Value)> {
    let mut out = Vec::new();
    for (i, d) in docs.iter().enumerate() {
        let mut all = Vec::new();
        walk("", d, &mut all);
        out.extend(
            all.into_iter()
                .filter(|x| !x.0.is_empty())
                .map(|x| (i, x.0, x.1)),
        );
    }
    out
}

// ---- 1: every field of every type has one row

/// The backquoted names after "expected" in a serde refusal.
fn expected(message: &str, what: &str) -> Vec<String> {
    let Some((_, rest)) = message.split_once(&format!("unknown {what} `zz_probe`, expected"))
    else {
        return Vec::new();
    };
    rest.split('`')
        .skip(1)
        .step_by(2)
        .map(String::from)
        .collect()
}

/// What the types say of `doc` with the node at `path` replaced.
fn refusal(doc: &Value, path: &str, with: Value) -> String {
    let mut d = doc.clone();
    d.as_object_mut().unwrap().remove("kind");
    *d.pointer_mut(path).unwrap() = with;
    serde_json::from_value::<Take>(d).map_or_else(|e| e.to_string(), |_| String::new())
}

/// The tag that picks a node's variant, where the node is a tagged type.
fn tag(path: &str, v: &Value) -> String {
    let key = match pattern(path).as_str() {
        "/shapers/*" | "/tracks/*/sampler/by" => "kind",
        "/derive/*" | "/shapers/*/derive/*" | "/layers/*/steps/*" => "op",
        "/tracks/*/emitter" => "type",
        _ => return String::new(),
    };
    v[key].as_str().unwrap_or("").to_string()
}

#[test]
fn every_field_of_the_types_is_in_a_made_take() {
    let docs = made_full();
    // What the made takes hold, by pattern and tag: keys, or a tag and variant strings.
    let mut seen: BTreeMap<(String, String), BTreeSet<String>> = BTreeMap::new();
    let mut want: BTreeMap<(String, String), BTreeSet<String>> = BTreeMap::new();
    let mut filled: BTreeMap<String, bool> = BTreeMap::new();
    let mut probed: BTreeSet<(usize, String)> = BTreeSet::new();
    for (i, path, v) in every_node(&docs) {
        // The engine's own tag on a plan, not a field of the take.
        if path == "/kind" {
            continue;
        }
        let p = pattern(&path);
        let full = !v.is_null() && v != json!([]) && v != json!({});
        *filled.entry(p.clone()).or_default() |= full;
        let at = (p.clone(), tag(&path, &v));
        match &v {
            Value::Object(m) => {
                seen.entry(at.clone())
                    .or_default()
                    .extend(m.keys().cloned());
                if !probed.insert((i, format!("{p}|{}", at.1))) {
                    continue;
                }
                let mut more = m.clone();
                more.insert("zz_probe".into(), json!(0));
                let fields = expected(&refusal(&docs[i], &path, Value::Object(more)), "field");
                want.entry(at.clone()).or_default().extend(fields);
                // An enum told apart by its one key (a number, a count, a pan, a cell).
                if m.len() == 1 {
                    let msg = refusal(&docs[i], &path, json!({"zz_probe": 1}));
                    want.entry(at)
                        .or_default()
                        .extend(expected(&msg, "variant"));
                }
            }
            Value::String(x) => {
                let tagged = ["/kind", "/op", "/type"].iter().any(|k| p.ends_with(k));
                if p.ends_with("/sampler/by/on") || tagged {
                    seen.entry(at.clone()).or_default().insert(x.clone());
                    let msg = refusal(&docs[i], &path, json!("zz_probe"));
                    // A predicate's `op` is a value, not a tag.
                    if !p.ends_with("when/op") {
                        want.entry(at)
                            .or_default()
                            .extend(expected(&msg, "variant"));
                    }
                }
            }
            _ => {}
        }
    }
    // A unit variant of `on` is a string, the others a key: both count.
    let on = ("/tracks/*/sampler/by/on".to_string(), String::new());
    let strings = seen.get(&on).cloned().unwrap_or_default();
    assert_eq!(strings.len(), 5, "{strings:?}");
    let mut fields = 0;
    let mut missing = Vec::new();
    for (at, names) in &want {
        for n in names {
            fields += 1;
            let here = format!("{}/{n}", at.0);
            // Only a yearly shaper can be aligned: the snow course's `align` stands for it.
            let yearly_only = at.1 == "daily_series" && n == "align";
            if !seen.get(at).is_some_and(|s| s.contains(n)) && !never(&here) && !yearly_only {
                missing.push(format!("{} {}: {n}", at.0, at.1));
            }
        }
    }
    assert!(missing.is_empty(), "no made take holds {missing:#?}");
    assert!(
        fields > 350,
        "the types named only {fields} fields and variants"
    );
    // A struct behind a field that is only ever null or empty would not have been asked.
    let hollow: Vec<&String> = filled
        .iter()
        .filter(|(p, full)| !**full && !never(p))
        .map(|x| x.0)
        .collect();
    assert!(hollow.is_empty(), "only ever empty: {hollow:?}");
    // The two the types cannot say: a chord loop is kept as JSON, and so are kernel params.
    let keys = |p: &str| {
        seen.iter()
            .filter(|(at, _)| at.0 == p)
            .flat_map(|x| x.1.iter().map(String::as_str))
            .collect::<BTreeSet<_>>()
    };
    assert!(
        keys("/harmony/loop").is_superset(&["field", "edges", "loops", "measures", "guard"].into())
    );
    let params = keys("/tracks/*/emitter/params");
    for k in sg_core::take::KERNELS {
        for (name, _) in k.params {
            assert!(params.contains(name), "no made take sets {}.{name}", k.name);
        }
    }
}

#[test]
fn every_leaf_and_container_matches_exactly_one_row() {
    let rows = rows();
    assert!(rows.len() >= 300, "only {} rows", rows.len());
    let mut docs = made_full();
    let data = data_takes();
    let made = docs.len();
    docs.extend(data.iter().map(|x| x.1.clone()));
    let mut bad = BTreeMap::new();
    let mut leaves = 0;
    for (i, path, v) in every_node(&docs) {
        let n = row_for(&rows, &path).len();
        if n != 1 && !(n == 0 && never(&path)) {
            let name = if i < made {
                docs[i]["id"].to_string()
            } else {
                data[i - made].0.clone()
            };
            bad.entry(pattern(&path)).or_insert((n, name, path.clone()));
        }
        leaves += usize::from(is_leaf(&v));
    }
    assert!(leaves > 2000, "only {leaves} leaves walked");
    assert!(
        bad.is_empty(),
        "{} patterns without exactly one row: {bad:#?}",
        bad.len()
    );
}

// ---- 2: no dead rows

#[test]
fn every_row_is_matched_by_something() {
    let rows = rows();
    let mut docs = made_full();
    docs.extend(data_takes().into_iter().map(|x| x.1));
    let nodes = every_node(&docs);
    let dead: Vec<&str> = rows
        .iter()
        .map(path_of)
        .filter(|p| !never(p) && !nodes.iter().any(|x| matches(p, &x.1)))
        .collect();
    assert!(dead.is_empty(), "rows no take holds: {dead:#?}");
    let parts = crate::tests_fields::parts();
    for r in &rows {
        let head = path_of(r).split('/').nth(1).unwrap();
        assert!(parts.iter().any(|p| p == head), "{head} is not in parts");
    }
}

// ---- 3: ranges

/// The fields `validate` limits by themselves.
const RANGES: [(&str, f64, f64); 64] = [
    ("/clock/step_seconds", 0.05, 60.0),
    ("/clock/lead_in_seconds", 0.0, 60.0),
    ("/clock/measure_steps", 2.0, 64.0),
    ("/clock/pace/drawn/points/*/1", 0.25, 4.0),
    ("/clock/pace/bind/range/*", 0.25, 4.0),
    ("/harmony/root_midi", 0.0, 96.0),
    ("/harmony/scale/*", 0.0, 11.0),
    ("/harmony/loop/measures", 1.0, 16.0),
    ("/harmony/progression/*/root_offset", -11.0, 11.0),
    ("/harmony/progression/*/scale/*", 0.0, 11.0),
    ("/harmony/changes/modes/*/scale/*", 0.0, 11.0),
    ("/harmony/progression/*/bass_offset", -24.0, 24.0),
    ("/harmony/changes/modes/*/root_offset", -24.0, 24.0),
    ("/harmony/changes/modes/*/bass_offset", -24.0, 24.0),
    ("/opening/seconds", 1.0, 30.0),
    ("/opening/chord/*", 0.0, 36.0),
    ("/ending/seconds", 1.0, 30.0),
    ("/ending/chord/*", 0.0, 36.0),
    ("/mix/resonance", 0.0, 1.0),
    ("/mix/filter/bind/range/*", 0.0, 1.0),
    ("/mix/space/density/range/*", 0.0, 1.0),
    ("/mix/space/density/smooth_steps", 0.0, 16.0),
    ("/tracks/*/strip/level", 0.0, 4.0),
    ("/tracks/*/strip/pan/fixed", -1.0, 1.0),
    ("/tracks/*/strip/pan/spread/width", 0.0, 1.0),
    ("/tracks/*/strip/fade/drawn/points/*/1", 0.0, 2.0),
    ("/tracks/*/strip/bright/drawn/points/*/1", 0.0, 1.0),
    ("/tracks/*/strip/fade/gate/open", 0.0, 1.0),
    ("/tracks/*/strip/fade/gate/ramp_seconds", 0.0, 30.0),
    ("/tracks/*/octave", -4.0, 4.0),
    ("/tracks/*/color", 0.0, 5.0),
    ("/tracks/*/cap/min_gap_seconds", 0.0, 60.0),
    ("/tracks/*/regions/*/level", 0.0, 4.0),
    ("/tracks/*/regions/*/octave", -4.0, 4.0),
    ("/tracks/*/regions/*/harmony/root_offset", -11.0, 11.0),
    ("/tracks/*/regions/*/harmony/scale/*", 0.0, 11.0),
    ("/tracks/*/emitter/sub_steps", 1.0, 64.0),
    ("/tracks/*/emitter/stagger", 0.0, 1.0),
    ("/tracks/*/emitter/attack", 0.0, 0.9),
    ("/tracks/*/emitter/ring_slots", 0.01, 16.0),
    ("/tracks/*/emitter/ring_seconds", 0.01, 60.0),
    ("/tracks/*/emitter/midi", 0.0, 127.0),
    ("/tracks/*/emitter/sway/steps", 2.0, 512.0),
    ("/tracks/*/emitter/sway/depth", 0.0, 1.0),
    ("/tracks/*/emitter/variants/*/velocity", 0.0, 1.0),
    ("/tracks/*/emitter/variants/*/ring_slots", 0.01, 16.0),
    ("/tracks/*/emitter/variants/*/semitones", -48.0, 48.0),
    ("/tracks/*/emitter/variants/*/midi", 0.0, 127.0),
    ("/tracks/*/emitter/variants/*/level", 0.0, 1.0),
    ("/tracks/*/emitter/rows/*/level_db", -24.0, 12.0),
    ("/tracks/*/emitter/rows/*/pan", -1.0, 1.0),
    ("/tracks/*/jitter/bias_seconds", -0.1, 0.1),
    ("/tracks/*/sampler/by/every", 1.0, 366.0),
    ("/tracks/*/sampler/by/on/rises", 0.0, 1.0),
    ("/tracks/*/sampler/by/on/falls", 0.0, 1.0),
    ("/tracks/*/sampler/by/on/jumps", 0.0, 1.0),
    ("/map/layers/*/radius", 2.0, 40.0),
    ("/map/layers/*/opacity", 0.0, 1.0),
    ("/map/layers/*/color", 0.0, 5.0),
    ("/layers/*/color", 0.0, 5.0),
    ("/shapers/*/start_month", 1.0, 12.0),
    ("/shapers/*/window_days", 0.0, 120.0),
    ("/shapers/*/align/year_start_month", 1.0, 12.0),
    ("/shapers/*/bucket/year_start_month", 1.0, 12.0),
];

#[test]
fn every_range_is_the_engines_rule_at_both_edges() {
    let rows = rows();
    for (p, low, high) in RANGES {
        let found = rows.iter().find(|r| path_of(r) == p);
        let got = found.and_then(|r| r.get("range"));
        assert_eq!(
            got.map(|r| [r[0].as_f64(), r[1].as_f64()]),
            Some([Some(low), Some(high)]),
            "{p} has no row, or not this range"
        );
    }
    let docs = made_full();
    let nodes = every_node(&docs);
    let mut wrong = Vec::new();
    let mut tried = 0;
    for r in rows.iter().filter(|r| r.get("range").is_some()) {
        let p = path_of(r);
        let (low, high) = (
            r["range"][0].as_f64().unwrap(),
            r["range"][1].as_f64().unwrap(),
        );
        let whole = r["kind"] == "whole" || r["kind"] == "step";
        let step = match (p.ends_with("utc_offset_minutes"), whole) {
            (true, _) => 15.0,
            (false, true) => 1.0,
            (false, false) => 0.001,
        };
        // The row holds if some place it names bears it out.
        let at: Vec<_> = nodes
            .iter()
            .filter(|x| matches(p, &x.1) && x.2.is_number())
            .collect();
        assert!(!at.is_empty(), "{p}: a range and no number to try it on");
        let mut why = Vec::new();
        let held = at.iter().any(|(i, path, was)| {
            why.clear();
            for (x, ok) in [
                (low, true),
                (high, true),
                (low - step, false),
                (high + step, false),
            ] {
                let value = if (whole || was.is_u64() || was.is_i64()) && x.fract() == 0.0 {
                    json!(x as i64)
                } else {
                    json!(x)
                };
                let mut ops = vec![replace(path, value)];
                // A drum pattern's rows have one character a cell.
                if p == "/tracks/*/emitter/length" && x >= 0.0 {
                    let cells = json!(".".repeat(x as usize));
                    let row = path.replace("/length", "/rows/0/steps");
                    ops.push(replace(&row, cells));
                }
                // A range is the widest the engine takes; a field beside it may narrow it, and is
                // moved out of the way first.
                let (parent, key) = path.rsplit_once('/').unwrap();
                let beside = |k: &str, v: Value| {
                    let q = format!("{parent}/{k}");
                    docs[*i].pointer(&q).map(|_| replace(&q, v))
                };
                let first: Vec<_> = match key {
                    "below" => vec![beside("above", json!(0.0))],
                    "above" => vec![beside("below", json!(1.0))],
                    "close" => vec![beside("open", json!(1.0))],
                    "open" => vec![beside("close", json!(0.0))],
                    "grid" => vec![
                        beside("rotate", json!(0)),
                        beside("rotate_by", json!({})),
                        beside("hits", json!({"fixed": 1})),
                    ],
                    _ => Vec::new(),
                };
                ops.splice(0..0, first.into_iter().flatten());
                // Notes a step need slots to stand in.
                let room = match p {
                    "/tracks/*/emitter/count/fixed" | "/tracks/*/emitter/variants/*/count" => {
                        Some(("/emitter/sub_steps", json!(64.0)))
                    }
                    "/tracks/*/emitter/hits/fixed" => Some(("/emitter/grid", json!(64))),
                    "/tracks/*/sampler/by/hits/fixed" => Some(("/sampler/by/grid", json!(64))),
                    "/tracks/*/sampler/figure/sounding/fixed" => {
                        Some(("/sampler/figure/notes", json!(vec![0; 32])))
                    }
                    _ => None,
                };
                if let Some((k, v)) = room {
                    let track: Vec<&str> = path.splitn(4, '/').take(3).collect();
                    ops.insert(0, replace(&format!("{}{k}", track.join("/")), v));
                }
                // A layer's step is tried alone: what follows it has rules on its values.
                if p == "/layers/*/steps/*/below" {
                    let mut alone = docs[*i].pointer(parent).unwrap().clone();
                    alone["above"] = json!(0.0);
                    alone["below"] = json!(x);
                    let steps = parent.rsplit_once('/').unwrap().0;
                    ops = vec![replace(steps, json!([alone]))];
                }
                let mut s = open(&docs[*i]);
                let got = s.run("take.op", &json!({"take": "t", "rev": 0, "ops": ops}));
                if got.is_ok() != ok {
                    why.push(format!(
                        "{path} = {x}: {:?}",
                        got.map_err(|e| e.to_string())
                    ));
                }
            }
            why.is_empty()
        });
        tried += 1;
        if !held {
            wrong.push((p, why));
        }
    }
    assert!(tried >= RANGES.len(), "{tried}");
    assert!(
        wrong.is_empty(),
        "ranges the engine does not bear out: {wrong:#?}"
    );
}

// ---- 4: the agent key

/// The take with every part closed to an agent inside an open root taken out, so no open field
/// has one beside it.
fn bare(doc: &Value) -> Value {
    fn drop(v: &mut Value, path: &str) {
        if let Value::Object(m) = v {
            let gone: Vec<String> = m
                .keys()
                .filter(|k| {
                    let p = pattern(&format!("{path}/{k}"));
                    [
                        "/clock/pace",
                        "/mix",
                        "/harmony/progression/*/bass_offset",
                        "/harmony/changes/modes/*/bass_offset",
                        "/tracks/*/strip/fade",
                        "/tracks/*/strip/bright",
                        "/tracks/*/emitter/bass",
                        "/tracks/*/emitter/within",
                        "/tracks/*/emitter/rotate_by",
                        "/tracks/*/emitter/hits_read",
                        "/tracks/*/sampler/by/rotate_by",
                        "/tracks/*/sampler/by/hits_read",
                        "/tracks/*/sampler/figure",
                        "/tracks/*/jitter",
                        "/tracks/*/regions/*/octave",
                    ]
                    .contains(&p.as_str())
                })
                .cloned()
                .collect();
            for k in gone {
                m.remove(&k);
            }
            for (k, x) in m {
                drop(x, &format!("{path}/{k}"));
            }
        } else if let Value::Array(a) = v {
            for (i, x) in a.iter_mut().enumerate() {
                drop(x, &format!("{path}/{i}"));
            }
        }
    }
    let mut d = doc.clone();
    drop(&mut d, "");
    d
}

/// A different value of the same shape.
fn other(v: &Value) -> Value {
    match v {
        Value::Null => json!(1),
        Value::Bool(b) => json!(!b),
        Value::Number(n) => match (n.as_i64(), n.as_f64()) {
            (Some(i), _) => json!(if i > 0 { i - 1 } else { i + 1 }),
            (_, Some(x)) => json!(if x == 0.0 { 0.01 } else { x * 0.75 }),
            _ => unreachable!(),
        },
        Value::String(s) => json!(match s.as_str() {
            "slot" => "measure".to_string(),
            "in_order" => "together".to_string(),
            _ => format!("{s}x"),
        }),
        Value::Array(a) => {
            let mut a = a.clone();
            match a.first().cloned() {
                Some(x) => a[0] = other(&x),
                None => a.push(json!(0)),
            }
            Value::Array(a)
        }
        Value::Object(m) => {
            let mut m: Map<String, Value> = m.clone();
            match m.keys().next().cloned() {
                Some(k) => {
                    let x = other(&m[&k]);
                    m.insert(k, x);
                }
                None => {
                    m.insert("zz".into(), json!(1));
                }
            }
            Value::Object(m)
        }
    }
}

#[test]
fn an_agent_is_refused_exactly_where_each_row_says() {
    let rows = rows();
    let full = made_full();
    let bare: Vec<Value> = full.iter().map(bare).collect();
    let (in_full, in_bare) = (every_node(&full), every_node(&bare));
    let mut sessions: BTreeMap<(bool, usize), Session> = BTreeMap::new();
    let (mut allowed, mut denied, mut built) = (0, 0, 0);
    let mut wrong = Vec::new();
    for r in &rows {
        let p = path_of(r);
        let agent = r["agent"].as_bool().unwrap();
        // With no closed part beside it where there is such a place; else the field is itself
        // closed, or under a closed part.
        let found = in_bare
            .iter()
            .find(|x| matches(p, &x.1))
            .map(|x| (true, x))
            .or_else(|| {
                in_full
                    .iter()
                    .find(|x| matches(p, &x.1))
                    .map(|x| (false, x))
            });
        let (is_bare, i, one) = match found {
            Some((b, (i, path, v))) => (b, *i, replace(path, other(v))),
            None => {
                // No take can hold it: add it to its parent, which the agent check reads first.
                assert!(never(p), "{p}: no take holds it");
                let (parent, key) = p.rsplit_once('/').unwrap();
                let Some((i, at, _)) = in_full.iter().find(|x| matches(parent, &x.1)) else {
                    continue;
                };
                (false, *i, add(&format!("{at}/{key}"), json!(1)))
            }
        };
        let s = sessions.entry((is_bare, i)).or_insert_with(|| {
            let d = if is_bare { &bare[i] } else { &full[i] };
            open(d).into_caller(Caller::Mcp)
        });
        let rev = s.run("take.log", &json!({"take": "t"})).unwrap()["rev"].clone();
        let got = s.run(
            "take.op",
            &json!({"take": "t", "rev": rev, "ops": [one.clone()]}),
        );
        let refused = got.as_ref().is_err_and(|e| e.code == "denied");
        if refused == agent {
            wrong.push(format!(
                "{p}: row says agent {agent}; {one} gave {:?}",
                got.as_ref().map_err(|e| e.to_string())
            ));
        }
        if refused {
            denied += 1;
        } else {
            allowed += 1;
        }
        // Each row edits the take as made.
        if got.is_ok() {
            built += 1;
            sessions.remove(&(is_bare, i));
        }
    }
    assert!(wrong.is_empty(), "{} rows: {wrong:#?}", wrong.len());
    assert!(
        allowed > 150 && denied > 80,
        "{allowed} allowed, {denied} denied"
    );
    assert!(
        built > 60,
        "only {built} allowed edits were also valid takes"
    );
}

// ---- 5: nothing picked from the data or written from it gets out

/// Chosen and derived by section 8's rules, told without the table. `**` is any run of places.
const PICKED: [&str; 17] = [
    // derived: a binding's domain, any edges, a comparison's value, min_valid
    "**/bind/domain/*",
    "**/edges/*",
    "**/when/value",
    "**/walk_down_when/value",
    "/shapers/*/min_valid",
    // chosen: a step label or date a person picks
    "/clock/play/*",
    "/loops/*/from",
    "/loops/*/to",
    "/scenes/*/from",
    "/scenes/*/to",
    "/tracks/*/regions/*/from",
    "/tracks/*/regions/*/to",
    "**/drawn/points/*/0",
    "/harmony/progression/*/from",
    "/loop_span/*",
    "/shapers/*/from",
    "/shapers/*/to",
];

fn picked_by_rule(path: &str) -> bool {
    PICKED.iter().any(|h| suffix(h, path))
}

#[test]
fn what_is_picked_or_written_from_the_data_is_classed_chosen_or_derived() {
    let rows = rows();
    let mut used: BTreeSet<&&str> = BTreeSet::new();
    let mut seen = 0;
    for doc in made_full() {
        for (_, path, v) in every_node(std::slice::from_ref(&doc)) {
            if is_leaf(&v) && picked_by_rule(&path) {
                for r in row_for(&rows, &path) {
                    assert!(
                        r["origin"] == "chosen" || r["origin"] == "derived",
                        "{path}: {}",
                        r["origin"]
                    );
                }
                assert!(!row_for(&rows, &path).is_empty(), "no row for {path}");
                used.extend(PICKED.iter().filter(|h| suffix(h, &path)));
                seen += 1;
            }
        }
    }
    assert_eq!(
        used.len(),
        PICKED.len(),
        "patterns no take exercised: {used:?}"
    );
    assert!(seen > 100, "only {seen}");
}

fn suffix(h: &str, path: &str) -> bool {
    match h.strip_prefix("**") {
        Some(tail) => {
            let n = tail.matches('/').count();
            let b: Vec<_> = path.split('/').collect();
            b.len() > n && matches(&tail[1..], &b[b.len() - n..].join("/"))
        }
        None => matches(h, path),
    }
}

/// Dates and numbers for the edits, none of them already in the take.
const D: [&str; 12] = [
    "2023-10-09",
    "2023-11-07",
    "2023-12-11",
    "2024-01-03",
    "2024-02-19",
    "2024-03-05",
    "2024-04-09",
    "2024-05-21",
    "2024-06-25",
    "2024-07-07",
    "2024-09-11",
    "2023-10-25",
];

#[test]
fn edits_and_undos_say_their_values_anywhere_in_a_take() {
    let base = made_full().remove(0);
    let mut s = open(&base);
    let t = |id: &str| format!("/tracks/@{id}");
    let flow = t("flow");
    let mut whole_track = base["tracks"][1].clone();
    whole_track["when"] = json!({"field": "river.value", "op": ">", "value": 7.015625});
    whole_track["regions"] = json!([{"id": "new", "from": D[3], "to": D[4]},
        {"id": "more", "from": D[7], "to": D[8]}]);
    let changes: Vec<Value> = vec![
        replace(&format!("{flow}/when/value"), json!(7.126953125)),
        replace(
            &format!("{flow}/emitter/velocity/bind/domain"),
            json!([1.3125, 71.4375]),
        ),
        replace(
            &format!("{flow}/emitter/degree/bind/domain/1"),
            json!(72.5625),
        ),
        replace(
            &format!("{flow}/emitter/count"),
            json!({"levels": {"field": "placed", "edges": [0.3759765625], "base": 1}}),
        ),
        replace(
            &format!("{flow}/emitter/walk_down_when"),
            json!({"field": "river.value", "op": "<", "value": 9.251953125}),
        ),
        replace(
            &format!("{flow}/strip/fade"),
            json!({"drawn": {"points": [[D[0], 0.5], [D[1], 1.5]]}}),
        ),
        replace(&format!("{flow}/regions/@thaw/from"), json!(D[2])),
        add(
            &format!("{flow}/regions/-"),
            json!({"id": "late", "from": D[7], "to": D[8]}),
        ),
        add("/loops/-", json!({"id": "cut", "from": D[5], "to": D[6]})),
        replace("/scenes/@quiet/to", json!(D[10])),
        replace("/loop_span", json!([D[11], D[9]])),
        replace("/clock/play", json!(["2023-10-02", "2024-09-23"])),
        replace("/mix/filter/bind/domain", json!([2.0625, 73.8125])),
        replace("/shapers/@river/min_valid", json!(0.1337890625)),
        add(
            "/tracks/-",
            json!({"id": "copy", "kind": "course", "emitter": whole_track["emitter"],
            "when": whole_track["when"], "regions": whole_track["regions"]}),
        ),
        replace(&t("beat"), whole_track),
        remove("/tracks/@beat/regions/@new"),
        remove("/loops/@spring"),
    ];
    let count = changes.len();
    for e in changes {
        op(&mut s, vec![e]);
    }
    // The new values show at once; the take's own old labels (`L`) show in the lines of the
    // undos.
    let new_values = [
        "7.126953125",
        "1.3125",
        "71.4375",
        "72.5625",
        "0.3759765625",
        "9.251953125",
        "2.0625",
        "73.8125",
        "0.1337890625",
        "7.015625",
        D[0],
        D[1],
        D[2],
        D[3],
        D[4],
        D[5],
        D[6],
        D[7],
        D[8],
        D[9],
        D[10],
        D[11],
        "2023-10-02",
        "2024-09-23",
    ];
    let check = |s: &mut Session, n: usize, shown: &[&str]| {
        let v = edits(s);
        let o = v.to_string();
        for x in shown {
            assert!(o.contains(x), "not said: {x}");
        }
        assert_eq!(entries(&v).len(), n);
        for e in entries(&v) {
            plain_words(text(&e));
        }
    };
    check(&mut s, count, &new_values);
    for _ in 0..count {
        undo(&mut s);
    }
    let all: Vec<&str> = new_values.iter().chain(&L).copied().collect();
    check(&mut s, 2 * count, &all);
}

// ---- 6: a person's settings

#[test]
fn a_persons_settings_are_not_classed_chosen_or_derived() {
    let settings = [
        "/schema",
        "/id",
        "/title",
        "/tracks/*/id",
        "/tracks/*/name",
        "/tracks/*/kind",
        "/tracks/*/strip/level",
        "/tracks/*/strip/mute",
        "/tracks/*/strip/pan/fixed",
        "/tracks/*/strip/pan/spread/width",
        "/tracks/*/octave",
        "/harmony/root_midi",
        "/harmony/scale/*",
        "/clock/step_seconds",
        "/clock/pace/drawn/points/*/1",
        "/clock/pace/bind/range/*",
        "/words/value",
    ];
    let rows = rows();
    let mut used = BTreeSet::new();
    for doc in made_full() {
        for (_, path, v) in every_node(std::slice::from_ref(&doc)) {
            for p in settings {
                if is_leaf(&v) && matches(p, &path) {
                    for r in row_for(&rows, &path) {
                        assert!(
                            r["origin"] != "chosen" && r["origin"] != "derived",
                            "{path} is a setting"
                        );
                    }
                    used.insert(p);
                }
            }
        }
    }
    assert_eq!(used.len(), settings.len(), "{used:?}");
    let mut s = open(&made_full()[1]);
    op(
        &mut s,
        vec![replace("/tracks/@flow/strip/level", json!(0.8125))],
    );
    op(&mut s, vec![replace("/harmony/root_midi", json!(47))]);
    let e = entries(&edits(&mut s));
    assert!(said(&e[0]).contains("0.8125"), "{}", said(&e[0]));
    assert!(said(&e[1]).contains("47"), "{}", said(&e[1]));
}

// ---- 7: read-only rows

#[test]
fn read_only_rows_say_why_and_cover_what_the_design_names() {
    let rows = rows();
    let tags = [
        "/shapers/*/kind",
        "/derive/*/op",
        "/shapers/*/derive/*/op",
        "/layers/*/steps/*/op",
        "/tracks/*/emitter/type",
        "/tracks/*/sampler/by/kind",
    ];
    let mut wrong = Vec::new();
    let mut named = 0;
    for r in &rows {
        let p = path_of(r);
        let why = r.get("read_only").map(|w| w.as_str().unwrap_or(""));
        if let Some(w) = why {
            assert!(
                w.split_whitespace().count() >= 2,
                "{p}: a reason in words, not {w:?}"
            );
        }
        let must = [
            "/schema",
            "/id",
            "/kind",
            "/made_with",
            "/origin",
            "/sources",
        ]
        .contains(&p)
            || p.starts_with("/origin/")
            || p.starts_with("/sources/")
            || p.ends_with("/id")
            || p.ends_with("/origin")
            || p.contains("/origin/")
            || tags.contains(&p);
        if must {
            named += 1;
            if why.is_none() {
                wrong.push(p);
            }
        }
    }
    assert!(wrong.is_empty(), "no reason given: {wrong:#?}");
    assert!(named > 30, "only {named} of the named rows exist");
    for p in [
        "/title",
        "/harmony/root_midi",
        "/clock/step_seconds",
        "/tracks/*/name",
        "/tracks/*/strip/level",
        "/tracks/*/strip/mute",
        "/tracks/*/kind",
    ] {
        let r = rows.iter().find(|r| path_of(r) == p);
        assert!(
            r.is_some_and(|r| r.get("read_only").is_none()),
            "{p} is a person's to edit"
        );
    }
}

// ---- 8: sentences name tracks, layers and regions

/// The last entry's sentence.
fn last(s: &mut Session) -> String {
    let e = entries(&edits(s));
    let o = text(e.last().unwrap());
    plain_words(o);
    o.to_string()
}

fn says(s: &mut Session, ops: Vec<Value>, want: &str) {
    op(s, ops);
    assert_eq!(last(s), want);
}

#[test]
fn a_track_is_named_by_its_name_or_else_its_id_and_an_undo_too() {
    let mut doc = made_full().remove(1);
    doc["tracks"][1]["name"] = json!("Lake cover");
    let mut s = open(&doc);
    // By id, by place, and a track that is not the first.
    says(
        &mut s,
        vec![replace("/tracks/@beat/strip/level", json!(0.8))],
        "Track Lake cover, level: 1 to 0.8.",
    );
    undo(&mut s);
    assert_eq!(last(&mut s), "Undo: Track Lake cover, level: 0.8 to 1.");
    says(
        &mut s,
        vec![replace("/tracks/1/strip/level", json!(0.5))],
        "Track Lake cover, level: 1 to 0.5.",
    );
    op(&mut s, vec![replace("/tracks/@flow/name", json!(""))]);
    says(
        &mut s,
        vec![replace("/tracks/0/strip/level", json!(0.8))],
        "Track flow, level: 1 to 0.8.",
    );
    // Removed: the name comes from the take as it was. Its undo adds it back.
    op(&mut s, vec![remove("/tracks/@pad")]);
    let t = last(&mut s);
    assert!(
        t.starts_with("Track Pad") && t.ends_with(" removed."),
        "{t}"
    );
    undo(&mut s);
    let t = last(&mut s);
    assert!(
        t.starts_with("Undo: Track Pad") && t.contains(" added"),
        "{t}"
    );
}

#[test]
fn layers_regions_and_scenes_are_named_too() {
    let mut s = open(&made_full().remove(1));
    for (ops, head) in [
        (
            replace("/layers/@smoothed/loaded", json!(false)),
            "Layer Smoothed, ",
        ),
        (
            replace("/layers/0/steps/4/window", json!(5)),
            "Layer Smoothed, ",
        ),
        (
            replace("/tracks/@flow/regions/@thaw/level", json!(0.25)),
            "Track Flow, ",
        ),
        (
            replace("/scenes/@quiet/mute", json!(["pad"])),
            "Scene Quiet, ",
        ),
    ] {
        op(&mut s, vec![ops]);
        let t = last(&mut s);
        assert!(t.starts_with(head), "{head}: {t}");
    }
    let o = {
        op(
            &mut s,
            vec![replace("/tracks/@flow/regions/@thaw/level", json!(0.75))],
        );
        last(&mut s)
    };
    assert!(
        o.contains("Thaw") && o.ends_with("level: 0.25 to 0.75."),
        "{o}"
    );
    undo(&mut s);
    let t = last(&mut s);
    assert!(
        t.starts_with("Undo: Track Flow, ")
            && t.contains("Thaw")
            && t.ends_with("level: 0.75 to 0.25."),
        "{t}"
    );
    // A region's start is a date a person picked.
    op(
        &mut s,
        vec![replace("/tracks/0/regions/0/from", json!(D[2]))],
    );
    let o = last(&mut s);
    assert!(
        o.starts_with("Track Flow, ") && o.contains("Thaw") && o.contains(D[2]) && o.contains(L[1]),
        "{o}"
    );
    // With no name, a region and a layer go by id.
    op(
        &mut s,
        vec![
            remove("/tracks/@flow/regions/@thaw/name"),
            remove("/layers/@smoothed/name"),
        ],
    );
    op(
        &mut s,
        vec![replace("/tracks/@flow/regions/@thaw/level", json!(0.5))],
    );
    let o = last(&mut s);
    assert!(o.contains("thaw") && !o.contains("Thaw"), "{o}");
    op(&mut s, vec![replace("/layers/0/loaded", json!(true))]);
    let o = last(&mut s);
    assert!(o.starts_with("Layer smoothed, "), "{o}");
}

// ---- 10: what a review found

#[test]
fn a_reversal_in_another_order_does_not_lend_its_value_to_the_sentence() {
    let mut doc = made_full().remove(1);
    let i = doc["tracks"]
        .as_array()
        .unwrap()
        .iter()
        .position(|t| t["regions"].as_array().is_some_and(|r| !r.is_empty()))
        .unwrap();
    doc["tracks"][i]["regions"][0]["level"] = json!(0.5);
    let mut s = open(&doc);
    let root = doc["harmony"]["root_midi"].as_i64().unwrap();
    // Level 1 is a default, so the held take drops it and the reversal is made anew.
    op(
        &mut s,
        vec![
            replace("/harmony/root_midi", json!(root + 1)),
            replace(&format!("/tracks/{i}/regions/0/level"), json!(1.0)),
        ],
    );
    let want = format!(
        "Harmony, root note: {root} to {}, and 1 more change.",
        root + 1
    );
    assert_eq!(last(&mut s), want);
    undo(&mut s);
    assert_eq!(
        s.run("plan.get", &json!({"name": "t"})).unwrap()["tracks"],
        doc["tracks"]
    );
}

#[test]
fn an_edit_that_changes_nothing_says_so_when_undone() {
    let mut s = open(&made_full().remove(0));
    let doc = s.run("plan.get", &json!({"name": "t"})).unwrap();
    assert!(doc["harmony"].get("lead").is_none() || doc["harmony"]["lead"] == "nearest");
    let i = (0..doc["tracks"].as_array().unwrap().len()).find(|i| {
        doc["tracks"][i].get("octave").is_none() && doc["tracks"][i]["emitter"]["type"] == "series"
    });
    let Some(i) = i else {
        panic!("no series track without an octave")
    };
    op(
        &mut s,
        vec![json!({"op": "add", "path": format!("/tracks/{i}/octave"), "value": 0})],
    );
    undo(&mut s);
    assert_eq!(last(&mut s), "Undo: Nothing changed.");
    assert_eq!(s.run("plan.get", &json!({"name": "t"})).unwrap(), doc);
}

#[test]
fn a_take_too_large_for_one_edit_still_undoes_and_exports() {
    let mut s = open(&made_full().remove(1));
    let doc = s.run("plan.get", &json!({"name": "t"})).unwrap();
    let i = doc["tracks"]
        .as_array()
        .unwrap()
        .iter()
        .position(|t| t["regions"].as_array().is_some_and(|r| !r.is_empty()))
        .unwrap();
    // Long names carry `/tracks` past the 64 KB one edit may hold.
    let long = "n".repeat(5_000);
    let n = doc["tracks"].as_array().unwrap().len();
    op(
        &mut s,
        vec![replace(&format!("/tracks/{i}/regions/0/level"), json!(0.5))],
    );
    for k in 0..15 {
        let mut t = doc["tracks"][i].clone();
        t["id"] = json!(format!("copy{k}"));
        t["name"] = json!(long);
        op(
            &mut s,
            vec![json!({"op": "add", "path": "/tracks/-", "value": t})],
        );
    }
    let before = s.run("plan.get", &json!({"name": "t"})).unwrap();
    assert!(before["tracks"].to_string().len() > 64 * 1024);
    let mut one = doc["tracks"][i].clone();
    one["id"] = json!("last");
    op(
        &mut s,
        vec![
            json!({"op": "add", "path": "/tracks/-", "value": one}),
            replace(&format!("/tracks/{i}/regions/0/level"), json!(1.0)),
        ],
    );
    assert_eq!(
        s.run("plan.get", &json!({"name": "t"})).unwrap()["tracks"]
            .as_array()
            .unwrap()
            .len(),
        n + 16
    );
    undo(&mut s);
    assert_eq!(s.run("plan.get", &json!({"name": "t"})).unwrap(), before);
    s.run("take.export", &json!({"take": "t"})).unwrap();
}
