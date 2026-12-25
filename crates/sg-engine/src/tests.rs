//! Engine tests: junk parameters generated from every command's spec, the MCP policy both ways,
//! undo and history, words, and a synthetic second piece (an invented river year) taken
//! from source to chart. Values are invented, never work data.
use crate::policy::{AGENT_EDITS, REVIEWED, allowed};
use crate::registry::{COMMANDS, Kind, check_params};
use crate::store::{ArrayData, Arrays};
use crate::{Caller, Session};
use serde_json::{Value, json};
use sg_core::Error;
use std::collections::BTreeMap;

/// A valid value for each param kind, so a test can vary one param at a time.
fn good(kind: Kind) -> Value {
    match kind {
        Kind::Str => json!("x"),
        Kind::Id => json!("x"),
        Kind::Int { min, .. } => json!(min),
        Kind::Num { min, .. } => json!(min),
        Kind::Bool => json!(true),
        Kind::Enum { values } => json!(values[0]),
        Kind::Body => json!({}),
        Kind::List => json!([]),
        Kind::Text => json!("a,b\n1,2\n"),
    }
}
fn base(c: &crate::registry::CommandSpec) -> serde_json::Map<String, Value> {
    c.params
        .iter()
        .filter(|p| p.required)
        .map(|p| (p.name.to_string(), good(p.kind)))
        .collect()
}

#[test]
fn junk_params_are_refused_with_the_param_named() {
    for c in COMMANDS {
        let mut m = base(c);
        m.insert("zz_junk".into(), json!(1));
        let e = check_params(c, &Value::Object(m)).unwrap_err();
        assert_eq!(
            (e.code, e.path.as_str()),
            ("unknown_param", "zz_junk"),
            "{}",
            c.id
        );
        assert_eq!(
            check_params(c, &json!([1])).unwrap_err().code,
            "bad_type",
            "{}",
            c.id
        );
        for p in c.params {
            if p.required {
                let mut m = base(c);
                m.remove(p.name);
                let e = check_params(c, &Value::Object(m)).unwrap_err();
                assert_eq!(
                    (e.code, e.path.as_str()),
                    ("missing_param", p.name),
                    "{}",
                    c.id
                );
            }
            let mut m = base(c);
            m.insert(p.name.into(), json!([[]]));
            let e = check_params(c, &Value::Object(m)).unwrap_err();
            assert_eq!(
                (e.code, e.path.as_str()),
                ("bad_type", p.name),
                "{} {}",
                c.id,
                p.name
            );
            let out = match p.kind {
                Kind::Int { max, .. } => Some(json!(max + 1)),
                Kind::Num { max, .. } => Some(json!(max * 2.0 + 1.0)),
                Kind::Enum { .. } => Some(json!("zz")),
                Kind::Id => Some(json!("has space")),
                Kind::Str => Some(json!("x".repeat(201))),
                _ => None,
            };
            if let Some(v) = out {
                let mut m = base(c);
                m.insert(p.name.into(), v);
                let e = check_params(c, &Value::Object(m)).unwrap_err();
                assert!(
                    matches!(e.code, "out_of_bounds" | "invalid"),
                    "{} {}: {e}",
                    c.id,
                    p.name
                );
                assert_eq!(e.path, p.name);
            }
        }
        // The base call passes the param check (the command itself may still refuse).
        check_params(c, &Value::Object(base(c))).unwrap_or_else(|e| panic!("{}: {e}", c.id));
    }
    let mut s = Session::new(Caller::Cli);
    assert_eq!(
        s.run("no.such", &json!({})).unwrap_err().code,
        "unknown_command"
    );
}

#[test]
fn nested_unknown_keys_are_refused() {
    let mut s = Session::new(Caller::Cli);
    river(&mut s);
    let mut plan = river_plan();
    plan["spec"]["zz_junk"] = json!(1);
    let e = s
        .run("plan.set", &json!({"name": "p", "plan": plan}))
        .unwrap_err();
    assert_eq!((e.code, e.path.as_str()), ("bad_body", "plan"));
    assert!(e.message.contains("zz_junk"), "{e}");
    let e = s.run("render.set", &json!({"render": {"schema": "sg-render/1", "shared": {"kinds": {}, "reverb": {}, "seed": 1, "zz": 1}}})).unwrap_err();
    assert_eq!(e.code, "bad_body");
    let e = s
        .run(
            "plan.set",
            &json!({"name": "p", "plan": {"kind": "no_such/1"}}),
        )
        .unwrap_err();
    assert_eq!(e.code, "bad_body");
}

#[test]
fn mcp_runs_reviewed_reads_only() {
    for (id, _, _) in REVIEWED {
        let c = COMMANDS
            .iter()
            .find(|c| c.id == *id)
            .unwrap_or_else(|| panic!("reviewed row {id} names no command"));
        assert!(!c.mutates, "{id} is reviewed for MCP but mutates");
        assert!(allowed(Caller::Mcp, c), "{id}");
    }
    for (id, _, _) in AGENT_EDITS {
        let c = COMMANDS.iter().find(|c| c.id == *id).unwrap();
        assert!(c.mutates && allowed(Caller::Mcp, c), "{id}: an agent edit");
    }
    for c in COMMANDS {
        let edit = AGENT_EDITS.iter().any(|r| r.0 == c.id);
        if (c.mutates && !edit) || c.id == "undo" {
            assert!(!allowed(Caller::Mcp, c), "{} must be denied to MCP", c.id);
        }
        assert!(
            allowed(Caller::Cli, c) && allowed(Caller::Web, c),
            "{}",
            c.id
        );
    }
    let mut m = Session::new(Caller::Mcp);
    assert_eq!(
        m.run("project.new", &json!({"name": "x"}))
            .unwrap_err()
            .code,
        "denied"
    );
    assert_eq!(
        m.add_source(&json!({"source": {}}), Arrays::new())
            .unwrap_err()
            .code,
        "denied"
    );
    // A positive call: an agent can list what it may run, and that list is the reviewed rows.
    let v = m.run("commands", &json!({})).unwrap();
    assert_eq!(
        v["commands"].as_array().unwrap().len(),
        REVIEWED.len() + AGENT_EDITS.len()
    );
}

/// An invented river: two gauges, water year 2024 (Oct 2023 to Sep 2024) plus a margin, a
/// spring freshet, and a 10-day gap at the second gauge.
fn river(s: &mut Session) -> Value {
    let days = 400usize; // from 2023-09-01
    let t: Vec<f64> = (0..days).map(|d| d as f64).collect();
    let mut q = Vec::with_capacity(2 * days);
    for g in 0..2 {
        for d in 0..days {
            let x = d as f64;
            let base = 4.0 + 3.0 * g as f64;
            let freshet = 60.0 * (-((x - 270.0) / 25.0).powi(2)).exp();
            let gap = g == 1 && (150..160).contains(&d);
            q.push(if gap {
                f32::NAN
            } else {
                (base + freshet * (1.0 + 0.5 * g as f64)) as f32
            });
        }
    }
    let desc = json!({"source": {"id": "river", "kind": "fixture", "dims": {"site": 2, "time": days},
        "variables": {"time": {"dims": ["time"], "dtype": "f64", "units": "days since 2023-09-01", "attributes": {"calendar": "standard"}},
                      "q": {"dims": ["site", "time"], "dtype": "f32", "units": "m3/s"}},
        "site_dim": "site",
        "sites": [{"id": "G1", "name": "Upper gauge", "lat": 49.4, "lon": -118.5, "elevation_m": 900.0},
                  {"id": "G2", "name": "Lower gauge", "lat": 49.1, "lon": -118.2}]}});
    let arrays: Arrays = BTreeMap::from([
        ("time".to_string(), ArrayData::F64(t)),
        ("q".to_string(), ArrayData::F32(q)),
    ]);
    s.add_source(&desc, arrays).unwrap()
}
fn river_plan() -> Value {
    json!({"kind": "daily_series/1", "source": "river", "variable": "q", "gauges": ["G1", "G2"], "year": 2024})
}

#[test]
fn a_second_piece_goes_from_source_to_chart() {
    let mut s = Session::new(Caller::Cli);
    let added = river(&mut s);
    assert_eq!(added["coverage"]["q"][1]["observed"], 390);
    assert!(
        added["datacat"]
            .as_str()
            .unwrap()
            .starts_with("sgw source.add id=river kind=fixture")
    );
    let prof = s
        .run("source.profile", &json!({"id": "river", "variable": "q"}))
        .unwrap();
    assert_eq!(prof["sites"][1]["gaps"], 10);
    s.run("plan.set", &json!({"name": "wy2024", "plan": river_plan()}))
        .unwrap();
    let b = s.run("score.build", &json!({"plan": "wy2024"})).unwrap();
    let sc = &b["score"];
    assert_eq!(sc["schema"], "sg-score/3");
    assert_eq!(sc["plan_kind"], "daily_series/1");
    assert_eq!(
        sc["bars"].as_array().unwrap().len(),
        366,
        "2024 is a leap year"
    );
    assert_eq!(sc["bars"][0]["label"], "2023-10-01");
    // The gap is a rest at the second gauge: coverage 1 on those days, and no note there.
    let gap_bar = (150 - 30) as usize;
    assert_eq!(sc["bars"][gap_bar]["coverage"], 1);
    assert!(
        sc["notes"]
            .as_array()
            .unwrap()
            .iter()
            .all(|n| !(n["bar"] == gap_bar && n["voice"] == 1))
    );
    let notes = sc["notes"].as_array().unwrap();
    assert!(
        notes
            .windows(2)
            .all(|w| w[0]["t"].as_f64() <= w[1]["t"].as_f64()),
        "time-sorted"
    );
    assert!(b["cast_check"]["words"].is_string());
    let ids = s
        .run(
            "chart.profile",
            &json!({"source": "river", "variable": "q"}),
        )
        .unwrap();
    assert_eq!(ids["charts"][0], "river.q.coverage", "coverage comes first");
    s.run("chart.set", &json!({"chart": {"schema": "sg-chart/1", "id": "wy-lines", "kind": "series_line", "data": {"from": "score", "plan": "wy2024"}, "title": "Daily flow, water year 2024"}})).unwrap();
    let ex = s.run("chart.export", &json!({"id": "wy-lines"})).unwrap();
    // A score's line chart carries the cursor: one small chart per gauge, each line layered
    // with the clock's rule.
    let first = &ex["vega_lite"]["vconcat"][0]["layer"];
    assert_eq!(first[0]["mark"]["invalid"], "break-paths-filter-domains");
    assert_eq!(first[1]["mark"]["type"], "rule");
    assert_eq!(ex["vega_lite"]["params"][0]["name"], "cursor");
    // y_scale: log is refused on a value at or below 0, and on a kind with no value axis.
    let bad = s.run("chart.set", &json!({"chart": {"schema": "sg-chart/1", "id": "h", "kind": "series_heatmap", "data": {"from": "score", "plan": "wy2024"}, "title": "t", "y_scale": "log"}}));
    assert!(bad.is_err(), "y_scale on a heatmap is refused");
    assert!(
        ex["text"]["values"]
            .as_str()
            .unwrap()
            .starts_with("Highest")
    );
    // A project round trip: save, load in a new session, and the source waits for its arrays.
    let saved = s.run("project.save", &json!({})).unwrap();
    assert!(
        saved.to_string().len() < 20_000,
        "the project holds no arrays"
    );
    let mut t = Session::new(Caller::Cli);
    let l = t.run("project.load", &json!({"project": saved})).unwrap();
    assert_eq!(l["unattached"][0], "river");
    assert_eq!(
        t.run("score.build", &json!({"plan": "wy2024"}))
            .unwrap_err()
            .code,
        "not_found"
    );
    let again = river(&mut t);
    assert_eq!(again["reattached"], true);
    assert_eq!(
        t.run("score.build", &json!({"plan": "wy2024"})).unwrap()["score"],
        b["score"]
    );
}

#[test]
fn a_bars_words_carry_its_share_of_usual() {
    let mut s = Session::new(Caller::Cli);
    river(&mut s);
    s.run("plan.set", &json!({"name": "wy", "plan": river_plan()}))
        .unwrap();
    s.run("chart.set", &json!({"chart": {"schema": "sg-chart/1", "id": "heat", "kind": "series_heatmap", "data": {"from": "score", "plan": "wy"}, "title": "Flow", "relative": true}})).unwrap();
    let d = s
        .run("score.describe", &json!({"plan": "wy", "bar": 270}))
        .unwrap();
    assert!(d["words"].as_str().unwrap().contains('%'));
}

#[test]
fn undo_history_and_limits() {
    let mut s = Session::new(Caller::Cli);
    river(&mut s);
    for i in 0..60 {
        let mut p = river_plan();
        p["spec"] = json!({"step_seconds": 0.1 + i as f64 * 0.01});
        s.run("plan.set", &json!({"name": "p", "plan": p})).unwrap();
    }
    let mut n = 0;
    while s.run("undo", &json!({})).is_ok() {
        n += 1;
    }
    assert_eq!(n, crate::session::UNDO_DEPTH);
    let h = s.run("history", &json!({})).unwrap();
    let h = h.as_array().unwrap();
    assert_eq!(h[0]["id"], "source.add");
    assert!(
        h[0]["params"]["source"]["hash"]
            .as_str()
            .unwrap()
            .starts_with("fnv1a64:")
    );
    assert_eq!(h.last().unwrap()["id"], "undo");
    // Refusals change nothing and leave no record.
    let len = h.len();
    assert!(s.run("plan.set", &json!({"name": "q", "plan": {"kind": "daily_series/1", "source": "river", "variable": "q", "gauges": [], "year": 2024}})).is_err());
    assert_eq!(
        s.run("history", &json!({}))
            .unwrap()
            .as_array()
            .unwrap()
            .len(),
        len
    );
    // Wrong arrays for a descriptor are refused by name.
    let e = s.add_source(&json!({"source": {"id": "bad", "kind": "fixture", "dims": {"time": 3}, "variables": {"x": {"dims": ["time"], "dtype": "f64"}}}}), BTreeMap::from([("x".to_string(), ArrayData::F32(vec![1.0; 3]))])).unwrap_err();
    assert_eq!((e.code, e.path.as_str()), ("bad_type", "arrays.x"));
    assert_eq!(
        s.run("source.add", &json!({"source": {}}))
            .unwrap_err()
            .code,
        "bad_type"
    );
}

/// A one-gauge river from explicit days and values (invented), for edge cases.
fn tiny_river(
    s: &mut Session,
    id: &str,
    t: Vec<f64>,
    q: Vec<f32>,
) -> Result<Value, sg_core::Error> {
    let n = t.len();
    let desc = json!({"source": {"id": id, "kind": "fixture", "dims": {"site": 1, "time": n},
        "variables": {"time": {"dims": ["time"], "dtype": "f64", "units": "days since 2023-10-01", "attributes": {"calendar": "standard"}},
                      "q": {"dims": ["site", "time"], "dtype": "f32", "units": "m3/s"}},
        "site_dim": "site", "sites": [{"id": "G1", "name": "Gauge", "lat": 49.0, "lon": -118.0}]}});
    s.add_source(
        &desc,
        BTreeMap::from([
            ("time".to_string(), ArrayData::F64(t)),
            ("q".to_string(), ArrayData::F32(q)),
        ]),
    )
}

#[test]
fn a_missing_day_is_a_rest_not_skipped() {
    let mut s = Session::new(Caller::Cli);
    // Water year 2024 has 366 days; day 100 has no time step at all.
    let t: Vec<f64> = (0..366).filter(|d| *d != 100).map(f64::from).collect();
    let q = vec![5.0f32; t.len()];
    tiny_river(&mut s, "r", t, q).unwrap();
    s.run("plan.set", &json!({"name": "p", "plan": {"kind": "daily_series/1", "source": "r", "variable": "q", "gauges": ["G1"], "year": 2024, "spec": {"log_scale": false}}})).unwrap();
    let sc = s.run("score.build", &json!({"plan": "p"})).unwrap();
    let bars = sc["score"]["bars"].as_array().unwrap();
    assert_eq!(bars.len(), 366);
    assert_eq!(bars[100]["coverage"], 0);
    assert_eq!(bars[100]["label"], "2024-01-09");
    assert_eq!(bars[101]["coverage"], 1);
}

#[test]
fn non_finite_scores_are_refused_not_nulled() {
    let mut s = Session::new(Caller::Cli);
    let t: Vec<f64> = (0..366).map(f64::from).collect();
    let mut q = vec![1.0f32; 366];
    q[0] = -3.0e38;
    q[1] = 3.0e38;
    tiny_river(&mut s, "r", t, q).unwrap();
    s.run("plan.set", &json!({"name": "p", "plan": {"kind": "daily_series/1", "source": "r", "variable": "q", "gauges": ["G1"], "year": 2024, "spec": {"log_scale": false}}})).unwrap();
    // f32 extremes stay finite in f64, so this one builds; the guard is for a span that is not.
    let built = s.run("score.build", &json!({"plan": "p"})).unwrap();
    assert!(
        built["score"]["notes"]
            .as_array()
            .unwrap()
            .iter()
            .all(|n| n["vel"].is_f64())
    );
}

#[test]
fn undo_names_each_change_and_brings_back_removed_sources() {
    let mut s = Session::new(Caller::Cli);
    river(&mut s);
    s.run("plan.set", &json!({"name": "p", "plan": river_plan()}))
        .unwrap();
    s.run("plan.set", &json!({"name": "p2", "plan": river_plan()}))
        .unwrap();
    let u1 = s.run("undo", &json!({})).unwrap();
    let u2 = s.run("undo", &json!({})).unwrap();
    assert_ne!(
        u1["seq"], u2["seq"],
        "consecutive undos undo different changes"
    );
    assert_eq!(u1["undone"], "plan.set");
    // Remove the plan, then the source, then undo the source removal: its arrays are still there.
    while s.project().plans.contains_key("p") {
        s.run("undo", &json!({})).unwrap();
    }
    s.run("source.remove", &json!({"id": "river"})).unwrap();
    assert!(
        s.run("source.profile", &json!({"id": "river", "variable": "q"}))
            .is_err()
    );
    assert_eq!(
        s.run("undo", &json!({})).unwrap()["undone"],
        "source.remove"
    );
    assert!(
        s.run("source.profile", &json!({"id": "river", "variable": "q"}))
            .is_ok()
    );
}

#[test]
fn mcp_reads_a_reviewed_command_and_is_denied_the_rest() {
    let mut s = Session::new(Caller::Mcp);
    assert!(s.run("commands", &json!({})).is_ok());
    for id in ["plan.set", "source.remove", "undo", "project.load"] {
        let e = s.run(id, &json!({})).unwrap_err();
        assert_eq!(e.code, "denied", "{id}");
    }
    for c in COMMANDS {
        if !REVIEWED.iter().chain(AGENT_EDITS).any(|r| r.0 == c.id) {
            assert!(
                !allowed(Caller::Mcp, c),
                "{} is open to Mcp without review",
                c.id
            );
        }
    }
}

#[test]
fn eda_views_show_and_store_nothing() {
    let mut s = Session::new(Caller::Cli);
    river(&mut s);
    s.run("plan.set", &json!({"name": "p", "plan": river_plan()}))
        .unwrap();
    let before = s
        .run("history", &json!({}))
        .unwrap()
        .as_array()
        .unwrap()
        .len();
    let open = s
        .run(
            "eda.views",
            &json!({"source": "river", "variable": "q", "plan": "p", "year_start_month": 10}),
        )
        .unwrap();
    let ids: Vec<&str> = open["views"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["coverage", "gaps", "distribution", "series", "pair"]);
    for v in open["views"].as_array().unwrap() {
        assert!(
            !v["compiled"]["vega_lite"].is_null(),
            "{} open draws",
            v["id"]
        );
        assert!(
            v["compiled"]["table"]["rows"]
                .as_array()
                .is_some_and(|r| !r.is_empty()),
            "{} open has a table",
            v["id"]
        );
        assert!(v["compiled"]["marks"].as_u64().unwrap() <= 5000);
    }
    // The gap at G2 (10 days) is counted, never filled.
    let gaps = &open["views"][1]["compiled"]["text"]["structure"];
    assert!(gaps.as_str().unwrap().contains("10 missing"), "{gaps}");
    assert_eq!(
        s.run("history", &json!({}))
            .unwrap()
            .as_array()
            .unwrap()
            .len(),
        before,
        "eda.views stores nothing"
    );
    // Mcp may read it (reviewed, read-only).
    assert!(allowed(
        Caller::Mcp,
        COMMANDS.iter().find(|c| c.id == "eda.views").unwrap()
    ));
}

#[test]
fn flags_count_as_measured_and_are_named() {
    let mut s = Session::new(Caller::Cli);
    let n = 366;
    let t: Vec<f64> = (0..n).map(f64::from).collect();
    let q: Vec<f32> = (0..n)
        .map(|d| {
            if d == 5 {
                f32::NAN
            } else {
                3.0 + d as f32 / 100.0
            }
        })
        .collect();
    let f: Vec<f32> = (0..n)
        .map(|d| {
            if d < 40 {
                1.0
            } else if d == 200 {
                2.0
            } else {
                0.0
            }
        })
        .collect();
    let desc = json!({"source": {"id": "r", "kind": "fixture", "dims": {"site": 1, "time": n},
        "variables": {"time": {"dims": ["time"], "dtype": "f64", "units": "days since 2023-10-01", "attributes": {"calendar": "standard"}},
                      "q": {"dims": ["site", "time"], "dtype": "f32", "units": "m3/s"},
                      "q_flag": {"dims": ["site", "time"], "dtype": "f32", "attributes": {"flag_values": "1 2 3", "flag_meanings": "ice_conditions estimated partial_day"}}},
        "site_dim": "site", "sites": [{"id": "G1", "name": "Gauge", "lat": 49.0, "lon": -118.0}]}});
    s.add_source(
        &desc,
        BTreeMap::from([
            ("time".to_string(), ArrayData::F64(t)),
            ("q".to_string(), ArrayData::F32(q)),
            ("q_flag".to_string(), ArrayData::F32(f)),
        ]),
    )
    .unwrap();
    let v = s
        .run("eda.views", &json!({"source": "r", "variable": "q"}))
        .unwrap();
    let gaps = v["views"][1]["compiled"]["text"]["structure"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(
        gaps.contains("ice conditions")
            && gaps.contains("365 of 366 steps measured, 40 flagged, 1 missing"),
        "{gaps}"
    );
    let dist = v["views"][2]["compiled"]["text"]["structure"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(dist.contains("365 values, 40 of them flagged"), "{dist}");
}

#[test]
fn a_record_day_usual_is_the_same_day_across_complete_years() {
    let mut s = Session::new(Caller::Cli);
    // Three water years, WY2022 to WY2024 (2021-10-01 to 2024-09-30), each day's value = year
    // number, so the usual for any day is the middle year's value (2023 - 2020 = 3).
    let start = 0i64; // days since 2021-10-01
    let mut t = Vec::new();
    let mut q = Vec::new();
    let days = [365, 365, 366];
    let mut d = start;
    for (k, n) in days.iter().enumerate() {
        for _ in 0..*n {
            t.push(d as f64);
            q.push((k + 2) as f32);
            d += 1;
        }
    }
    let n = t.len();
    let desc = json!({"source": {"id": "r", "kind": "fixture", "dims": {"site": 1, "time": n},
        "variables": {"time": {"dims": ["time"], "dtype": "f64", "units": "days since 2021-10-01", "attributes": {"calendar": "standard"}},
                      "q": {"dims": ["site", "time"], "dtype": "f32", "units": "m3/s"}},
        "site_dim": "site", "sites": [{"id": "G1", "name": "Gauge", "lat": 49.0, "lon": -118.0}]}});
    s.add_source(
        &desc,
        BTreeMap::from([
            ("time".to_string(), ArrayData::F64(t)),
            ("q".to_string(), ArrayData::F32(q)),
        ]),
    )
    .unwrap();
    s.run("plan.set", &json!({"name": "p", "plan": {"kind": "daily_series/1", "source": "r", "variable": "q", "gauges": ["G1"], "year": 2024, "usual": "record_day"}})).unwrap();
    let sc = s.run("score.build", &json!({"plan": "p"})).unwrap();
    assert_eq!(sc["score"]["piece"]["usual_years"], json!([2022, 2024]));
    // WY2024's value is 4 against a usual of 3 on every day but 29 Feb (only 2024 has it: 4/4).
    let b = &sc["score"]["bars"][10];
    assert!(
        (b["summary"].as_f64().unwrap() - 4.0 / 3.0).abs() < 1e-9,
        "{b}"
    );
    let feb29 = sc["score"]["bars"]
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["label"] == "2024-02-29")
        .unwrap();
    assert!((feb29["summary"].as_f64().unwrap() - 1.0).abs() < 1e-9);
    let w = s
        .run("score.describe", &json!({"plan": "p", "bar": 10}))
        .unwrap();
    assert!(
        w["words"]
            .as_str()
            .unwrap()
            .ends_with("of usual for the day."),
        "{w}"
    );
    assert!(
        w["legend_lines"]
            .as_array()
            .unwrap()
            .iter()
            .any(|l| l.as_str().unwrap().contains("2022 to 2024"))
    );
    assert_eq!(w["panel"]["rows"][0]["share_text"], "133%");
}

fn one_gauge(
    s: &mut Session,
    n: usize,
    start: &str,
    q: ArrayData,
    extra: Value,
    more: Vec<(&str, ArrayData)>,
) -> Result<Value, Error> {
    let mut vars = json!({"time": {"dims": ["time"], "dtype": "f64", "units": format!("days since {start}"), "attributes": {"calendar": "standard"}},
                          "q": {"dims": ["site", "time"], "dtype": if matches!(q, ArrayData::F64(_)) { "f64" } else { "f32" }, "units": "m3/s"}});
    for (k, v) in extra.as_object().unwrap() {
        vars[k] = v.clone();
    }
    let desc = json!({"source": {"id": "r", "kind": "fixture", "dims": {"site": 1, "time": n}, "variables": vars,
        "site_dim": "site", "sites": [{"id": "G1", "name": "Gauge", "lat": 49.0, "lon": -118.0}]}});
    let mut arrays = BTreeMap::from([
        (
            "time".to_string(),
            ArrayData::F64((0..n).map(|d| d as f64).collect()),
        ),
        ("q".to_string(), q),
    ]);
    for (k, v) in more {
        arrays.insert(k.to_string(), v);
    }
    s.add_source(&desc, arrays)
}

#[test]
fn bad_flags_and_attributes_are_refused_not_read_as_measured() {
    let n = 30;
    let q = || ArrayData::F32(vec![1.0; 30]);
    // A flag code that flag_values does not declare.
    let mut s = Session::new(Caller::Cli);
    let mut f = vec![0.0f32; n];
    f[3] = 3.0;
    one_gauge(&mut s, n, "2024-01-01", q(), json!({"q_flag": {"dims": ["site", "time"], "dtype": "f32", "attributes": {"flag_values": "1 2", "flag_meanings": "ice estimated"}}}), vec![("q_flag", ArrayData::F32(f))]).unwrap();
    let e = s
        .run("eda.views", &json!({"source": "r", "variable": "q"}))
        .unwrap_err();
    assert!(
        e.to_string().contains("neither 0 nor one of flag_values"),
        "{e}"
    );
    // A flag variable with other dimensions.
    let mut s = Session::new(Caller::Cli);
    let r = one_gauge(
        &mut s,
        n,
        "2024-01-01",
        q(),
        json!({"q_flag": {"dims": ["time"], "dtype": "f32", "attributes": {"flag_values": "1", "flag_meanings": "ice"}}}),
        vec![("q_flag", ArrayData::F32(vec![0.0; 30]))],
    );
    if r.is_ok() {
        let e = s
            .run("eda.views", &json!({"source": "r", "variable": "q"}))
            .unwrap_err();
        assert!(e.to_string().contains("dimensions"), "{e}");
    }
    // valid_min "NaN" would hide every value.
    let mut s = Session::new(Caller::Cli);
    one_gauge(&mut s, n, "2024-01-01", q(), json!({"q": {"dims": ["site", "time"], "dtype": "f32", "units": "m3/s", "attributes": {"valid_min": "NaN"}}}), vec![]).unwrap();
    assert!(
        s.run("eda.views", &json!({"source": "r", "variable": "q"}))
            .is_err()
    );
}

#[test]
fn a_water_year_with_a_missing_day_is_not_complete_and_year_usual_names_no_years() {
    // WY2022 to WY2024 with 2022-01-15 missing: WY2022 drops out of the usual.
    let mut s = Session::new(Caller::Cli);
    let start = 0i64;
    let total = 365 + 365 + 366;
    let skip = 106; // 2022-01-15 is day 106 after 2021-10-01
    let t: Vec<f64> = (start..total)
        .filter(|d| *d != skip)
        .map(|d| d as f64)
        .collect();
    let n = t.len();
    let desc = json!({"source": {"id": "r", "kind": "fixture", "dims": {"site": 1, "time": n},
        "variables": {"time": {"dims": ["time"], "dtype": "f64", "units": "days since 2021-10-01", "attributes": {"calendar": "standard"}},
                      "q": {"dims": ["site", "time"], "dtype": "f32", "units": "m3/s"}},
        "site_dim": "site", "sites": [{"id": "G1", "name": "Gauge", "lat": 49.0, "lon": -118.0}]}});
    s.add_source(
        &desc,
        BTreeMap::from([
            ("time".to_string(), ArrayData::F64(t)),
            ("q".to_string(), ArrayData::F32(vec![2.0; n])),
        ]),
    )
    .unwrap();
    s.run("plan.set", &json!({"name": "p", "plan": {"kind": "daily_series/1", "source": "r", "variable": "q", "gauges": ["G1"], "year": 2024, "usual": "record_day"}})).unwrap();
    let sc = s.run("score.build", &json!({"plan": "p"})).unwrap();
    assert_eq!(sc["score"]["piece"]["usual_years"], json!([2023, 2024]));
    assert_eq!(sc["score"]["piece"]["usual_n"], 2);
    s.run("plan.set", &json!({"name": "y", "plan": {"kind": "daily_series/1", "source": "r", "variable": "q", "gauges": ["G1"], "year": 2024}})).unwrap();
    let sy = s.run("score.build", &json!({"plan": "y"})).unwrap();
    assert!(sy["score"]["piece"]["usual_years"].is_null());
    let w = s
        .run("score.describe", &json!({"plan": "y", "bar": 0}))
        .unwrap();
    assert!(
        w["legend_lines"]
            .as_array()
            .unwrap()
            .iter()
            .any(|l| l.as_str().unwrap().contains("median over this year")),
        "{w}"
    );
}

#[test]
fn an_f64_span_that_overflows_is_refused_not_nulled() {
    let mut s = Session::new(Caller::Cli);
    let mut q = vec![1.0f64; 366];
    q[0] = -1.0e308;
    q[1] = 1.0e308;
    one_gauge(
        &mut s,
        366,
        "2023-10-01",
        ArrayData::F64(q),
        json!({}),
        vec![],
    )
    .unwrap();
    s.run("plan.set", &json!({"name": "p", "plan": {"kind": "daily_series/1", "source": "r", "variable": "q", "gauges": ["G1"], "year": 2024, "spec": {"log_scale": false}}})).unwrap();
    let e = s.run("score.build", &json!({"plan": "p"})).unwrap_err();
    // Refused before placement, with the reason named (never a score with nulls in it).
    assert!(e.to_string().contains("too wide to place values"), "{e}");
}

/// Heard events, sorted: notes (t, dur, midi, vel, pan, kind), drone (t, dur, midi, level),
/// texture (t, dur, env).
type Heard = (
    Vec<(f64, f64, u64, f64, f64, String)>,
    Vec<(f64, f64, u64, f64)>,
    Vec<(f64, f64, Vec<Value>)>,
);
fn heard(sc: &Value) -> Heard {
    let f = |v: &Value| v.as_f64().unwrap();
    let mut n: Vec<_> = sc["notes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| {
            (
                f(&x["t"]),
                f(&x["dur"]),
                x["midi"].as_u64().unwrap(),
                f(&x["vel"]),
                f(&x["pan"]),
                x["kind"].as_str().unwrap().to_string(),
            )
        })
        .collect();
    n.sort_by(|a, b| {
        a.0.total_cmp(&b.0)
            .then(a.2.cmp(&b.2))
            .then(a.4.total_cmp(&b.4))
    });
    let d = sc["drone"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| {
            (
                f(&x["t"]),
                f(&x["dur"]),
                x["midi"].as_u64().unwrap(),
                f(&x["level"]),
            )
        })
        .collect();
    let t = sc["texture"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| {
            (
                f(&x["t"]),
                f(&x["dur"]),
                x["env"].as_array().unwrap().clone(),
            )
        })
        .collect();
    (n, d, t)
}

/// The lift gate in small: a take's heard events equal the piece's, times to 1e-9 s, the rest
/// exactly; and its bars carry the same labels, values, coverage and summary.
fn same_heard(a: &Value, b: &Value) {
    let (an, ad, at) = heard(a);
    let (bn, bd, bt) = heard(b);
    assert_eq!(an.len(), bn.len(), "note count");
    for (x, y) in an.iter().zip(&bn) {
        assert!((x.0 - y.0).abs() < 1e-9 && x.1 == y.1, "{x:?} {y:?}");
        assert_eq!((x.2, x.3, x.4, &x.5), (y.2, y.3, y.4, &y.5));
    }
    assert_eq!(ad, bd, "drone");
    assert_eq!(at, bt, "texture");
    for k in ["label", "values", "coverage", "summary", "t"] {
        let pa: Vec<&Value> = a["bars"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| &x[k])
            .collect();
        let pb: Vec<&Value> = b["bars"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| &x[k])
            .collect();
        assert_eq!(pa, pb, "bars.{k}");
    }
    assert_eq!(a["baselines"], b["baselines"]);
    assert_eq!(a["duration"], b["duration"]);
}

#[test]
fn a_lifted_river_plan_sounds_as_the_piece() {
    for usual in ["year", "record_day"] {
        let mut s = Session::new(Caller::Cli);
        river(&mut s);
        let mut p = river_plan();
        p["usual"] = json!(usual);
        s.run("plan.set", &json!({"name": "wy", "plan": p}))
            .unwrap();
        s.run("plan.lift", &json!({"name": "wy", "as": "wy_take"}))
            .unwrap();
        let piece = s.run("score.build", &json!({"plan": "wy"})).unwrap();
        let take = s.run("score.build", &json!({"plan": "wy_take"})).unwrap();
        assert_eq!(take["score"]["schema"], "sg-score/5");
        assert_eq!(take["score"]["tracks"][0]["id"], "flow");
        same_heard(&piece["score"], &take["score"]);
        assert_eq!(
            piece["score"]["piece"]["placed"],
            take["score"]["piece"]["placed"]
        );
        assert_eq!(
            piece["score"]["piece"]["usual_by_bar"],
            take["score"]["piece"]["usual_by_bar"]
        );
        assert_eq!(piece["cast_check"], take["cast_check"]);
        let w1 = s
            .run("score.describe", &json!({"plan": "wy", "bar": 270}))
            .unwrap()["words"]
            .clone();
        let w2 = s
            .run("score.describe", &json!({"plan": "wy_take", "bar": 270}))
            .unwrap()["words"]
            .clone();
        assert_eq!(w1, w2);
        // Lifting onto an existing name, or a take again, is refused.
        assert_eq!(
            s.run("plan.lift", &json!({"name": "wy", "as": "wy_take"}))
                .unwrap_err()
                .code,
            "exists"
        );
        assert!(
            s.run("plan.lift", &json!({"name": "wy_take", "as": "x"}))
                .is_err()
        );
    }
}

/// An invented snow source: 4 courses (one relocated, one bare in places) and a pillow, daily
/// from 1989-10-01 to 2001-09-30. Values are invented.
fn snow(s: &mut Session) {
    let n = 4383usize; // 12 water years
    let t: Vec<f64> = (0..n).map(|d| d as f64).collect();
    let ns = 5;
    let mut v = vec![f32::NAN; ns * n];
    for d in 0..n {
        let doy = (d % 365) as f64; // day 0 = Oct 1
        let wy = (d / 365) as i32;
        let season = (-((doy - 182.0) / 45.0).powi(2)).exp();
        for k in 0..ns {
            let amp = [300.0, 650.0, 120.0, 900.0, 500.0][k]
                * (1.0 + 0.35 * (((wy * 7 + k as i32 * 3) % 5) as f64 - 2.0) / 2.0);
            let surveyed = k == 4 || (170..=195).contains(&(d % 365));
            let bare = k == 2 && wy % 4 == 1;
            let relocated_gap = k == 3 && wy < 3;
            if surveyed && !relocated_gap {
                v[k * n + d] = if bare { 0.0 } else { (amp * season) as f32 };
            }
        }
    }
    let desc = json!({"source": {"id": "snowfx", "kind": "fixture", "dims": {"site": ns, "time": n},
        "variables": {"time": {"dims": ["time"], "dtype": "f64", "units": "days since 1989-10-01", "attributes": {"calendar": "standard"}},
                      "snw": {"dims": ["site", "time"], "dtype": "f32", "units": "mm"}},
        "site_dim": "site",
        "sites": [{"id": "C1", "name": "Low course", "lat": 49.5, "lon": -118.9, "elevation_m": 1200.0},
                  {"id": "C2", "name": "High course", "lat": 49.6, "lon": -118.6, "elevation_m": 1900.0},
                  {"id": "C3", "name": "Valley course", "lat": 49.4, "lon": -119.2, "elevation_m": 900.0},
                  {"id": "C4", "name": "Ridge course", "lat": 49.7, "lon": -118.4, "elevation_m": 2100.0},
                  {"id": "P1", "name": "Pillow", "lat": 49.55, "lon": -118.7, "elevation_m": 1600.0}]}});
    let arrays: Arrays = BTreeMap::from([
        ("time".to_string(), ArrayData::F64(t)),
        ("snw".to_string(), ArrayData::F32(v)),
    ]);
    s.add_source(&desc, arrays).unwrap();
}

#[test]
fn a_lifted_snow_plan_sounds_as_the_piece_in_every_mode() {
    let voices = json!([{"id": "C1", "name": "Low", "stations": ["C1"]}, {"id": "C2", "name": "High", "stations": ["C2"]},
                        {"id": "C3", "name": "Valley", "stations": ["C3"]}, {"id": "C4", "name": "Ridge", "stations": ["C4"]}]);
    let specs = [
        json!({"first_year": 1991, "last_year": 2000}),
        json!({"first_year": 1990, "last_year": 2001, "emphasis": "loudness", "drone_mode": "level", "descend_below_median": false}),
        json!({"first_year": 1993, "last_year": 1999, "drone_min_voices": 4, "slots_per_bar": 8.0, "bar_seconds": 1.5}),
    ];
    for (i, spec) in specs.iter().enumerate() {
        let mut s = Session::new(Caller::Cli);
        snow(&mut s);
        let mut plan = json!({"kind": "snow_course/1", "source": "snowfx", "voices": voices, "window_days": 15,
                              "record_first_year": 1990, "record_last_year": 2001, "spec": spec});
        if i != 2 {
            plan["texture_station"] = json!("P1");
        }
        s.run("plan.set", &json!({"name": "p", "plan": plan}))
            .unwrap();
        s.run("plan.lift", &json!({"name": "p", "as": "t"}))
            .unwrap();
        let a = s.run("score.build", &json!({"plan": "p"})).unwrap();
        let b = s.run("score.build", &json!({"plan": "t"})).unwrap();
        assert!(
            !heard(&a["score"]).0.is_empty(),
            "spec {i}: the fixture plays"
        );
        assert_eq!(
            heard(&a["score"]).2.is_empty(),
            i == 2,
            "spec {i}: texture iff a station"
        );
        assert!(
            heard(&a["score"]).0.iter().any(|n| n.5 == "bare"),
            "spec {i}: bare ground heard"
        );
        same_heard(&a["score"], &b["score"]);
        assert_eq!(a["score"]["piece"]["ratio"], b["score"]["piece"]["ratio"]);
        assert_eq!(
            a["score"]["piece"]["pillow_apr1"],
            b["score"]["piece"]["pillow_apr1"]
        );
        assert_eq!(a["cast_check"], b["cast_check"]);
        for bar in [0, 3] {
            let w1 = s
                .run("score.describe", &json!({"plan": "p", "bar": bar}))
                .unwrap()["words"]
                .clone();
            let w2 = s
                .run("score.describe", &json!({"plan": "t", "bar": bar}))
                .unwrap()["words"]
                .clone();
            assert_eq!(w1, w2, "spec {i} bar {bar}");
        }
    }
}

#[test]
fn a_take_with_a_bad_field_names_the_path() {
    let mut s = Session::new(Caller::Cli);
    river(&mut s);
    s.run("plan.set", &json!({"name": "wy", "plan": river_plan()}))
        .unwrap();
    s.run("plan.lift", &json!({"name": "wy", "as": "t"}))
        .unwrap();
    let mut t = s.run("plan.get", &json!({"name": "t"})).unwrap();
    t["tracks"][0]["emitter"]["gate"] = json!("river.valeu");
    s.run("plan.set", &json!({"name": "t2", "plan": t}))
        .unwrap();
    let e = s.run("score.build", &json!({"plan": "t2"})).unwrap_err();
    assert_eq!(e.path, "take.tracks[0].emitter.gate");
    assert!(e.message.contains("river.value"), "{}", e.message);
    // Unknown keys at any depth are refused when the plan is set.
    let mut t3 = s.run("plan.get", &json!({"name": "t"})).unwrap();
    t3["tracks"][0]["strip"]["gain"] = json!(1.0);
    assert_eq!(
        s.run("plan.set", &json!({"name": "t3", "plan": t3}))
            .unwrap_err()
            .code,
        "bad_body"
    );
}

fn lifted_river() -> Session {
    let mut s = Session::new(Caller::Cli);
    river(&mut s);
    s.run("plan.set", &json!({"name": "wy", "plan": river_plan()}))
        .unwrap();
    s.run("plan.lift", &json!({"name": "wy", "as": "t"}))
        .unwrap();
    s
}
fn vels(s: &mut Session) -> Vec<f64> {
    s.run("score.build", &json!({"plan": "t"})).unwrap()["score"]["notes"]
        .as_array()
        .unwrap()
        .iter()
        // The heard level: velocity through the track fader (a note's gain, absent at 1).
        .map(|n| n["vel"].as_f64().unwrap() * n["gain"].as_f64().unwrap_or(1.0))
        .collect()
}

#[test]
fn take_ops_edit_by_path_with_rev_and_who() {
    let mut s = lifted_river();
    let v0 = vels(&mut s);
    let op = |rev: u64, path: &str, value: Value| json!({"take": "t", "rev": rev, "ops": [{"op": "replace", "path": path, "value": value}]});
    let r = s
        .run("take.op", &op(0, "/tracks/@flow/strip/level", json!(0.5)))
        .unwrap();
    assert_eq!(
        (r["rev"].as_u64(), r["by"].as_str()),
        (Some(1), Some("person"))
    );
    let v1 = vels(&mut s);
    assert!(v0.iter().zip(&v1).all(|(a, b)| (a * 0.5 - b).abs() < 1e-12));
    // A stale rev is a conflict; nothing moves.
    let e = s
        .run("take.op", &op(0, "/tracks/@flow/strip/level", json!(0.2)))
        .unwrap_err();
    assert_eq!(e.code, "conflict");
    // An op that would not build (a misspelt field) is refused whole; rev and sound stay.
    let e = s
        .run(
            "take.op",
            &op(1, "/tracks/@flow/emitter/gate", json!("river.valeu")),
        )
        .unwrap_err();
    assert_eq!(e.path, "take.tracks[0].emitter.gate");
    // An op that breaks the schema is refused at parse.
    let e = s
        .run(
            "take.op",
            &op(1, "/tracks/@flow/strip/level", json!("loud")),
        )
        .unwrap_err();
    assert_eq!(e.code, "bad_body");
    assert_eq!(vels(&mut s), v1);
    let log = s.run("take.log", &json!({"take": "t"})).unwrap();
    assert_eq!(log["rev"], 1);
    assert_eq!(log["log"][0]["inverse"][0]["value"], 1.0);
    // Undo reverses it and is itself an entry.
    let u = s.run("take.undo", &json!({"take": "t", "rev": 1})).unwrap();
    assert_eq!((u["rev"].as_u64(), u["undid"].as_u64()), (Some(2), Some(1)));
    assert_eq!(vels(&mut s), v0);
    assert!(
        s.run("take.undo", &json!({"take": "t", "rev": 2})).is_err(),
        "nothing left to undo"
    );
    // Setting the plan afresh starts the log again.
    let t = s.run("plan.get", &json!({"name": "t"})).unwrap();
    s.run("plan.set", &json!({"name": "t", "plan": t})).unwrap();
    assert_eq!(s.run("take.log", &json!({"take": "t"})).unwrap()["rev"], 0);
}

#[test]
fn an_agent_edits_takes_only_and_undoes_only_its_own() {
    let s = lifted_river();
    let mut m = s.into_caller(Caller::Mcp);
    let op = |rev: u64, path: &str, value: Value| json!({"take": "t", "rev": rev, "ops": [{"op": "replace", "path": path, "value": value}]});
    let r = m
        .run("take.op", &op(0, "/tracks/@flow/strip/level", json!(0.5)))
        .unwrap();
    assert_eq!(r["by"], "agent");
    for path in [
        "/shapers/0/source",
        "/id",
        "/origin/by",
        "/sources",
        "/schema",
        "/title",
        "/words",
        "/map",
        "/scenes",
        "",
        "/",
        "//clock/step_seconds",
        "clock/step_seconds",
    ] {
        let e = m.run("take.op", &op(1, path, json!("x"))).unwrap_err();
        assert_eq!(
            (e.code, e.path.as_str()),
            ("denied", "ops[0].path"),
            "{path}"
        );
    }
    for id in [
        "plan.set",
        "plan.lift",
        "source.remove",
        "undo",
        "project.load",
    ] {
        assert_eq!(m.run(id, &json!({})).unwrap_err().code, "denied", "{id}");
    }
    // The person edits after the agent; the agent's undo passes the person's op by and reverses
    // its own. Then the person's undo reverses the person's.
    let mut p = m.into_caller(Caller::Cli);
    p.run("take.op", &op(1, "/harmony/root_midi", json!(50)))
        .unwrap();
    let mut m = p.into_caller(Caller::Mcp);
    let u = m.run("take.undo", &json!({"take": "t", "rev": 2})).unwrap();
    assert_eq!(u["undid"], 1);
    let doc = m.run("plan.get", &json!({"name": "t"})).unwrap();
    assert_eq!(
        (
            doc["tracks"][0]["strip"]["level"].as_f64(),
            doc["harmony"]["root_midi"].as_u64()
        ),
        (Some(1.0), Some(50))
    );
    assert!(
        m.run("take.undo", &json!({"take": "t", "rev": 3})).is_err(),
        "no agent op left"
    );
    let log = m
        .run("take.log", &json!({"take": "t", "after": 1}))
        .unwrap();
    assert_eq!(log["log"].as_array().unwrap().len(), 2);
}

#[test]
fn relayed_entries_keep_two_sessions_the_same() {
    // The page and the agent's process each hold a session; the bench orders the entries.
    let mut page = lifted_river().into_caller(Caller::Web);
    let mut agent = lifted_river().into_caller(Caller::Mcp);
    let entries = [
        json!({"seq": 1, "kind": "op", "by": "agent", "take": "t", "rev": 0, "ops": [{"op": "replace", "path": "/tracks/@flow/strip/level", "value": 0.7}]}),
        // Sent from rev 0 too, so it reaches both after the first: a conflict on both sides.
        json!({"seq": 2, "kind": "op", "by": "person", "take": "t", "rev": 0, "ops": [{"op": "replace", "path": "/harmony/root_midi", "value": 40}]}),
        json!({"seq": 3, "kind": "op", "by": "person", "take": "t", "rev": 1, "ops": [{"op": "replace", "path": "/tracks/@flow/strip/solo", "value": true}]}),
        json!({"seq": 4, "kind": "undo", "by": "agent", "take": "t", "rev": 2}),
    ];
    for e in &entries {
        let a = page.apply_relayed(e).map_err(|x| x.code);
        let b = agent.apply_relayed(e).map_err(|x| x.code);
        assert_eq!(a, b, "{e}");
    }
    let get = |s: &mut Session| {
        (
            s.run("plan.get", &json!({"name": "t"})).unwrap(),
            s.run("take.log", &json!({"take": "t"})).unwrap(),
        )
    };
    assert_eq!(get(&mut page), get(&mut agent));
    assert_eq!(get(&mut page).1["rev"], 3);
    let sc =
        |s: &mut Session| s.run("score.build", &json!({"plan": "t"})).unwrap()["score"].clone();
    assert_eq!(sc(&mut page), sc(&mut agent));
    assert!(
        page.apply_relayed(&json!({"kind": "op", "by": "robot", "take": "t", "rev": 3}))
            .is_err()
    );
}

// Slice 0 (0.5): an exported edit log replays to the same take and score bytes on a fresh
// session; a log whose `by` is lost, or one on another base, is refused and changes nothing.
#[test]
fn an_edit_log_replays_to_the_same_bytes_and_keeps_who() {
    let mut rec = lifted_river().into_caller(Caller::Web);
    let op = |seq: u64, by: &str, rev: u64, path: &str, value: Value| json!({"seq": seq, "kind": "op", "by": by, "take": "t", "rev": rev, "ops": [{"op": "replace", "path": path, "value": value}]});
    for e in [
        op(1, "person", 0, "/tracks/@flow/strip/level", json!(0.6)),
        op(2, "agent", 1, "/harmony/root_midi", json!(43)),
        op(3, "person", 2, "/tracks/@flow/strip/solo", json!(true)),
        // The agent's undo passes the person's later edit by and reverses its own.
        json!({"seq": 4, "kind": "undo", "by": "agent", "take": "t", "rev": 3}),
        json!({"seq": 5, "kind": "undo", "by": "person", "take": "t", "rev": 4}),
    ] {
        rec.apply_relayed(&e).unwrap();
    }
    let bytes = |s: &mut Session| {
        (
            s.run("plan.get", &json!({"name": "t"}))
                .unwrap()
                .to_string(),
            s.run("score.build", &json!({"plan": "t"}))
                .unwrap()
                .to_string(),
        )
    };
    let want = bytes(&mut rec);
    let log = rec.run("take.export", &json!({"take": "t"})).unwrap();
    assert_eq!(
        (log["schema"].as_str(), log["rev"].as_u64()),
        (Some("sg-edit-log/1"), Some(5))
    );
    assert!(log["base"].as_str().unwrap().starts_with("t1:"));
    // A fresh session on the same take: the base hash is the take as opened.
    let mut fresh = lifted_river().into_caller(Caller::Web);
    assert_eq!(
        fresh.run("take.export", &json!({"take": "t"})).unwrap()["base"],
        log["base"]
    );
    let r = fresh.replay(&log).unwrap();
    assert_eq!(
        (
            r["entries"].as_u64(),
            r["by_agent"].as_u64(),
            r["undone"].as_u64()
        ),
        (Some(5), Some(2), Some(2))
    );
    assert_eq!(bytes(&mut fresh), want);
    assert_eq!(
        fresh.run("take.log", &json!({"take": "t"})).unwrap(),
        rec.run("take.log", &json!({"take": "t"})).unwrap()
    );
    // Planted fault: every `by` set to person. The agent's undo then reverses the person's solo:
    // refused, and the take is as it was.
    let mut lost = log.clone();
    for e in lost["log"].as_array_mut().unwrap() {
        e["by"] = json!("person");
    }
    let mut s = lifted_river().into_caller(Caller::Web);
    let before = bytes(&mut s);
    let e = s.replay(&lost).unwrap_err();
    assert!(e.message.contains("entry 3"), "{}", e.message);
    assert_eq!(bytes(&mut s), before);
    assert_eq!(s.run("take.log", &json!({"take": "t"})).unwrap()["rev"], 0);
    // The wrong base: an edit made before the replay. Refused in words; nothing changes.
    s.run("take.op", &json!({"take": "t", "rev": 0, "ops": [{"op": "replace", "path": "/tracks/@flow/strip/level", "value": 0.3}]})).unwrap();
    let mid = bytes(&mut s);
    let e = s.replay(&log).unwrap_err();
    assert_eq!((e.code, e.path.as_str()), ("conflict", "log.base"));
    assert_eq!(bytes(&mut s), mid);
    // A changed inverse (a log edited by hand) is refused at its entry.
    let mut forged = log.clone();
    forged["log"][0]["inverse"][0]["value"] = json!(0.9);
    let mut s = lifted_river().into_caller(Caller::Web);
    assert!(s.replay(&forged).unwrap_err().message.contains("entry 0"));
    assert_eq!(s.run("take.log", &json!({"take": "t"})).unwrap()["rev"], 0);
    // Hand-made numbers: revs far from the take's, and an undo_of that would
    // go below zero or past u64, are refused at their entry, not a panic or a wrap.
    let mut far = log.clone();
    for e in far["log"].as_array_mut().unwrap() {
        e["rev"] = json!(e["rev"].as_u64().unwrap() + 999);
    }
    far["log"][3]["undo_of"] = json!(0);
    let mut s = lifted_river().into_caller(Caller::Web);
    assert!(s.replay(&far).unwrap_err().message.contains("entry 3"));
    far["log"][3]["undo_of"] = json!(u64::MAX);
    assert!(s.replay(&far).unwrap_err().message.contains("entry 3"));
    let mut end = log.clone();
    end["log"][0]["rev"] = json!(u64::MAX);
    assert!(s.replay(&end).unwrap_err().message.contains("entry 1"));
    end["log"][1]["rev"] = Value::Null; // past u64 on both sides is still refused
    assert!(s.replay(&end).unwrap_err().message.contains("entry 1"));
    // A log with no entries, or none at all, is refused; a bad ops is named by its entry.
    for gone in [json!([]), Value::Null] {
        let mut empty = log.clone();
        empty["log"] = gone;
        assert_eq!(s.replay(&empty).unwrap_err().path, "log.log");
    }
    let mut bad = log.clone();
    bad["log"][0]["ops"] = json!("not a list");
    assert!(s.replay(&bad).unwrap_err().message.contains("entry 0"));
    assert_eq!(s.run("take.log", &json!({"take": "t"})).unwrap()["rev"], 0);
    // The base hash reads keys in sorted order: the CLI keeps insertion order (preserve_order
    // is on natively through a dependency), the page sorts, and both must give one hash.
    let ab: Value = serde_json::from_str(r#"{"a": 1, "b": [{"y": 2.5, "x": null}]}"#).unwrap();
    let ba: Value = serde_json::from_str(r#"{"b": [{"x": null, "y": 2.5}], "a": 1}"#).unwrap();
    assert_eq!(
        crate::session::take_hash(&ab),
        crate::session::take_hash(&ba)
    );
    assert_ne!(
        crate::session::take_hash(&ab),
        crate::session::take_hash(&json!({"a": 1}))
    );
    // Replay keeps working on a take that already carries edits undone back to its start.
    let mut back = lifted_river().into_caller(Caller::Web);
    back.apply_relayed(&op(1, "person", 0, "/tracks/@flow/strip/level", json!(0.2)))
        .unwrap();
    back.run("take.undo", &json!({"take": "t", "rev": 1}))
        .unwrap();
    back.replay(&log).unwrap();
    assert_eq!(bytes(&mut back), want);
}

// The edit log's cap: at MAX_LOG entries an edit and an undo are refused in words, and the
// take is as it was.
#[test]
fn the_edit_log_stops_at_its_cap_in_words() {
    let mut s = lifted_river();
    for k in 0..crate::session::MAX_LOG as u64 {
        let v = if k % 2 == 0 { 0.4 } else { 0.6 };
        s.run("take.op", &json!({"take": "t", "rev": k, "ops": [{"op": "replace", "path": "/tracks/@flow/strip/level", "value": v}]})).unwrap();
    }
    let n = crate::session::MAX_LOG as u64;
    let doc = s.run("plan.get", &json!({"name": "t"})).unwrap();
    let e = s.run("take.op", &json!({"take": "t", "rev": n, "ops": [{"op": "replace", "path": "/tracks/@flow/strip/level", "value": 0.9}]})).unwrap_err();
    assert!(e.message.contains("2000 edits"), "{}", e.message);
    assert!(s.run("take.undo", &json!({"take": "t", "rev": n})).is_err());
    assert_eq!(s.run("plan.get", &json!({"name": "t"})).unwrap(), doc);
    assert_eq!(s.run("take.log", &json!({"take": "t"})).unwrap()["rev"], n);
}

#[test]
fn take_fields_lists_and_views() {
    // Studio S3: the studio reads a layer's values through take.fields.
    let mut s = lifted_river();
    let l = s.run("take.fields", &json!({"take": "t"})).unwrap();
    let names: Vec<&str> = l["fields"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["name"].as_str().unwrap())
        .collect();
    assert!(names.contains(&"placed"), "{names:?}");
    let v = s
        .run("take.fields", &json!({"take": "t", "field": "placed"}))
        .unwrap();
    let n = v["labels"].as_array().unwrap().len();
    assert!(n > 0);
    for r in v["rows"].as_array().unwrap() {
        assert_eq!(r["values"].as_array().unwrap().len(), n);
    }
    let e = s
        .run("take.fields", &json!({"take": "t", "field": "nope"}))
        .unwrap_err();
    assert_eq!(e.path, "field");
}

#[test]
fn takes_carry_their_version_and_a_newer_take_is_refused_in_words() {
    let mut s = Session::new(Caller::Cli);
    river(&mut s);
    s.run("plan.set", &json!({"name": "wy", "plan": river_plan()}))
        .unwrap();
    s.run("plan.lift", &json!({"name": "wy", "as": "t"}))
        .unwrap();
    let mut doc = s.run("plan.get", &json!({"name": "t"})).unwrap();
    assert_eq!(doc["schema"], sg_core::take::SCHEMA);
    // The writer's version is kept as written.
    doc["made_with"] = json!("Topophone 0.1.0");
    s.run("plan.set", &json!({"name": "t2", "plan": doc.clone()}))
        .unwrap();
    let back = s.run("plan.get", &json!({"name": "t2"})).unwrap();
    assert_eq!(back["made_with"], "Topophone 0.1.0");
    // A take from a newer format is refused before parsing, even with fields this build lacks.
    let mut newer = doc.clone();
    newer["schema"] = json!(format!("sg-take/{}", sg_core::take::VERSION + 1));
    newer["a_field_from_later"] = json!(true);
    let e = s
        .run("plan.set", &json!({"name": "t3", "plan": newer}))
        .unwrap_err();
    assert_eq!(e.path, "take.schema");
    assert!(e.message.contains("newer version"), "{}", e.message);
    // A take from format 1 is carried forward, and plays the same.
    let mut old = doc.clone();
    old["schema"] = json!("sg-take/1");
    s.run("plan.set", &json!({"name": "t5", "plan": old}))
        .unwrap();
    let mut back = s.run("plan.get", &json!({"name": "t5"})).unwrap();
    back["made_with"] = doc["made_with"].clone();
    assert_eq!(back, doc);
    // So is one inside a project file; a newer one there is refused in the same words.
    let mut saved = s.run("project.save", &json!({})).unwrap();
    saved["plans"]["t5"]["schema"] = json!("sg-take/1");
    let mut q = Session::new(Caller::Cli);
    q.run("project.load", &json!({"project": saved.clone()}))
        .unwrap();
    let mut held = q.run("plan.get", &json!({"name": "t5"})).unwrap();
    held["made_with"] = doc["made_with"].clone();
    assert_eq!(held, doc);
    saved["plans"]["t5"]["schema"] = json!(format!("sg-take/{}", sg_core::take::VERSION + 1));
    let e = Session::new(Caller::Cli)
        .run("project.load", &json!({"project": saved}))
        .unwrap_err();
    assert!(e.message.contains("newer version"), "{}", e.message);
    // Anything else is not a take.
    for bad in ["sg-take/x", "take/1", ""] {
        let mut d = doc.clone();
        d["schema"] = json!(bad);
        let e = s
            .run("plan.set", &json!({"name": "t4", "plan": d}))
            .unwrap_err();
        assert_eq!(e.message, "expected sg-take/4", "{bad}");
    }
}

#[test]
fn sixteen_flag_meanings_are_read_and_a_seventeenth_refused() {
    let n = 30;
    let q = || ArrayData::F32(vec![1.0; 30]);
    let flags = |k: usize| {
        let codes: Vec<String> = (1..=k).map(|c| c.to_string()).collect();
        let words: Vec<String> = (1..=k).map(|c| format!("code_{c}")).collect();
        json!({"q_flag": {"dims": ["site", "time"], "dtype": "f32",
            "attributes": {"flag_values": codes.join(" "), "flag_meanings": words.join(" ")}}})
    };
    let mut s = Session::new(Caller::Cli);
    let f: Vec<f32> = (0..n).map(|i| (i % 17) as f32).collect();
    one_gauge(
        &mut s,
        n,
        "2024-01-01",
        q(),
        flags(16),
        vec![("q_flag", ArrayData::F32(f))],
    )
    .unwrap();
    let v = s
        .run("eda.views", &json!({"source": "r", "variable": "q"}))
        .unwrap();
    assert!(
        v.to_string().contains("code 16"),
        "the sixteenth meaning is named"
    );
    let mut s = Session::new(Caller::Cli);
    one_gauge(
        &mut s,
        n,
        "2024-01-01",
        q(),
        flags(17),
        vec![("q_flag", ArrayData::F32(vec![0.0; 30]))],
    )
    .unwrap();
    let e = s
        .run("eda.views", &json!({"source": "r", "variable": "q"}))
        .unwrap_err();
    assert!(e.to_string().contains("1 to 16"), "{e}");
}

#[test]
fn agreed_attributes_are_checked_on_add() {
    let n = 30;
    for (attrs, key) in [
        (json!({"statistic": "average"}), "statistic"),
        (json!({"direction": "sideways"}), "direction"),
        (json!({"stamp": "noon"}), "stamp"),
        (json!({"address": "javascript:alert(1)"}), "address"),
        (json!({"address": "http://example.org"}), "address"),
        (json!({"licence": ""}), "licence"),
        (json!({"credit": "a\u{7}b"}), "credit"),
    ] {
        let mut s = Session::new(Caller::Cli);
        let e = one_gauge(
            &mut s,
            n,
            "2024-01-01",
            ArrayData::F32(vec![1.0; 30]),
            json!({"q": {"dims": ["site", "time"], "dtype": "f32", "units": "m3/s", "attributes": attrs}}),
            vec![],
        )
        .unwrap_err();
        assert_eq!(e.path, format!("variables.q.attributes.{key}"), "{attrs}");
    }
    let mut s = Session::new(Caller::Cli);
    one_gauge(
        &mut s,
        n,
        "2024-01-01",
        ArrayData::F32(vec![1.0; 30]),
        json!({"q": {"dims": ["site", "time"], "dtype": "f32", "units": "m3/s", "attributes": {
            "statistic": "mean", "direction": "down", "stamp": "end", "licence": "Open Government Licence - Canada",
            "credit": "<b>not markup</b>", "address": "https://example.org/data"}}}),
        vec![],
    )
    .unwrap();
}

#[test]
fn a_blank_take_holds_every_field_and_no_song() {
    // n daily values: a sum and a mean, and a flag that is not a field.
    let open = |n: usize, every: f64| {
        let mut s = Session::new(Caller::Web);
        let mut vars = json!({"time": {"dims": ["time"], "dtype": "f64", "units": "days since 2001-01-01", "attributes": {"calendar": "standard"}},
            "q": {"dims": ["site", "time"], "dtype": "f64", "units": "m3/s", "attributes": {"statistic": "mean"}},
            "rain": {"dims": ["site", "time"], "dtype": "f64", "units": "mm", "attributes": {"statistic": "sum"}},
            "rain_flag": {"dims": ["site", "time"], "dtype": "f32", "attributes": {"flag_values": "1", "flag_meanings": "trace"}}});
        vars["q"]["attributes"]["long_name"] = json!("invented");
        let desc = json!({"source": {"id": "own.0a1b2c3d.wells", "kind": "sg-source-json", "dims": {"site": 1, "time": n}, "variables": vars,
            "site_dim": "site", "sites": [{"id": "W1", "name": "Well"}]}});
        let arrays = BTreeMap::from([
            (
                "time".to_string(),
                ArrayData::F64((0..n).map(|i| i as f64 * every).collect()),
            ),
            (
                "q".to_string(),
                ArrayData::F64((0..n).map(|i| (i % 9) as f64).collect()),
            ),
            (
                "rain".to_string(),
                ArrayData::F64((0..n).map(|i| (i % 4) as f64).collect()),
            ),
            ("rain_flag".to_string(), ArrayData::F32(vec![0.0; n])),
        ]);
        s.add_source(&desc, arrays).unwrap();
        s
    };
    let blank = |s: &mut Session| {
        s.run(
            "take.blank",
            &json!({"sources": [{"id": "own.0a1b2c3d.wells"}]}),
        )
    };
    let mut s = open(500, 1.0);
    let got = blank(&mut s).unwrap();
    assert_eq!(got["steps"], 500);
    assert_eq!(got["spacing_days"], 1.0);
    assert_eq!(got["choices"], json!(["day", "week", "month", "year"]));
    let t = got["take"].clone();
    assert_eq!(t["tracks"], json!([]));
    let sh = &t["shapers"][0];
    assert_eq!(sh["id"], "wells");
    assert_eq!(sh["bucket"]["by"], "day");
    assert_eq!(
        sh["fields"],
        json!([{"id": "q", "variable": "q", "stat": "mean"}, {"id": "rain", "variable": "rain", "stat": "sum", "min_count": 1}])
    );
    // It is a take the engine stores and builds: silent, with every field listed.
    let mut plan = t.clone();
    plan["kind"] = json!("take/1");
    s.run("plan.set", &json!({"name": "blank", "plan": plan}))
        .unwrap();
    let built = s.run("score.build", &json!({"plan": "blank"})).unwrap();
    assert!(built["score"]["notes"].as_array().is_none_or(Vec::is_empty));
    let f = s
        .run("take.fields", &json!({"take": "blank"}))
        .unwrap()
        .to_string();
    assert!(
        f.contains("wells.q") && f.contains("wells.rain") && !f.contains("rain_flag"),
        "{f}"
    );
    // Longer than 8,192 days: by week; a sum then needs all seven days.
    let t = blank(&mut open(9000, 1.0)).unwrap()["take"].clone();
    assert_eq!(t["shapers"][0]["bucket"]["by"], "week");
    assert_eq!(t["shapers"][0]["fields"][1]["min_count"], 7);
    // A monthly table is never a day grid of rests.
    assert_eq!(
        blank(&mut open(240, 30.4)).unwrap()["take"]["shapers"][0]["bucket"]["by"],
        "month"
    );
    // A step and a window asked for.
    let ask = |s: &mut Session, extra: Value| {
        let mut p = json!({"sources": [{"id": "own.0a1b2c3d.wells"}]});
        for (k, v) in extra.as_object().unwrap() {
            p[k] = v.clone();
        }
        s.run("take.blank", &p)
    };
    let mut s = open(9000, 1.0);
    let m = ask(&mut s, json!({"by": "month"})).unwrap();
    assert_eq!(m["take"]["shapers"][0]["bucket"]["by"], "month");
    assert_eq!(m["take"]["shapers"][0]["fields"][1]["min_count"], 28);
    let w = ask(
        &mut s,
        json!({"by": "day", "from": "2003-01-01", "to": "2003-12-31"}),
    )
    .unwrap();
    assert_eq!(w["steps"], 365);
    assert_eq!(w["take"]["shapers"][0]["from"], "2003-01-01");
    let e = ask(&mut s, json!({"by": "day"})).unwrap_err();
    assert!(
        e.message.contains("9000 steps; the limit is 8192"),
        "{}",
        e.message
    );
    let e = ask(&mut s, json!({"from": "2003-02-30"})).unwrap_err();
    assert_eq!(e.path, "from");
    let e = ask(&mut s, json!({"from": "2004-01-01", "to": "2003-01-01"})).unwrap_err();
    assert_eq!(e.path, "to");
    let e = ask(&mut s, json!({"by": "fortnight"})).unwrap_err();
    assert_eq!(e.path, "by");
    let mut s = open(240, 30.4);
    let e = ask(&mut s, json!({"by": "day"})).unwrap_err();
    assert!(e.message.contains("mostly rests"), "{}", e.message);
    assert_eq!(
        ask(&mut s, json!({})).unwrap()["choices"],
        json!(["month", "year"])
    );
    let mut s = open(100, 1.0);
    // Refusals in words.
    assert!(s.run("take.blank", &json!({"sources": []})).is_err());
    assert!(
        s.run("take.blank", &json!({"sources": [{"id": "nope"}]}))
            .is_err()
    );
}

#[test]
fn a_blank_takes_spacing_of_an_even_count_is_the_mean_of_the_middle_two() {
    // Five invented times, 0, 1, 2, 4 and 6 days: gaps 1, 1, 2, 2, so the median spacing is 1.5
    // days (the upper middle gave 2).
    let mut s = Session::new(Caller::Web);
    let desc = json!({"source": {"id": "own.0a1b2c3d.even", "kind": "sg-source-json", "dims": {"site": 1, "time": 5},
        "variables": {"time": {"dims": ["time"], "dtype": "f64", "units": "days since 2001-01-01", "attributes": {"calendar": "standard"}},
            "q": {"dims": ["site", "time"], "dtype": "f64", "units": "m", "attributes": {"statistic": "mean"}}},
        "site_dim": "site", "sites": [{"id": "W1", "name": "Well"}]}});
    let arrays = BTreeMap::from([
        (
            "time".to_string(),
            ArrayData::F64(vec![0.0, 1.0, 2.0, 4.0, 6.0]),
        ),
        (
            "q".to_string(),
            ArrayData::F64(vec![1.0, 2.0, 3.0, 4.0, 5.0]),
        ),
    ]);
    s.add_source(&desc, arrays).unwrap();
    let got = s
        .run(
            "take.blank",
            &json!({"sources": [{"id": "own.0a1b2c3d.even"}]}),
        )
        .unwrap();
    assert_eq!(got["spacing_days"], 1.5);
}

#[test]
fn a_blank_take_splits_a_wide_source_and_never_averages_a_bearing() {
    // One place, n_fields daily fields (the first a compass bearing), and n_sites places.
    let open = |n_fields: usize, n_sites: usize| {
        let n = 60;
        let mut s = Session::new(Caller::Web);
        let mut vars = json!({"time": {"dims": ["time"], "dtype": "f64", "units": "days since 2001-01-01", "attributes": {"calendar": "standard"}}});
        let mut arrays = BTreeMap::from([(
            "time".to_string(),
            ArrayData::F64((0..n).map(|i| i as f64).collect()),
        )]);
        for k in 0..n_fields {
            let name = format!("v{k:02}");
            let attrs = if k == 0 {
                json!({"direction": "bearing"})
            } else {
                json!({"statistic": "mean"})
            };
            vars[&name] = json!({"dims": ["site", "time"], "dtype": "f64", "units": "1", "attributes": attrs});
            arrays.insert(
                name,
                ArrayData::F64((0..n * n_sites).map(|i| (i % 7) as f64).collect()),
            );
        }
        let sites: Vec<Value> = (0..n_sites)
            .map(|i| json!({"id": format!("S{i}"), "name": format!("Site {i}")}))
            .collect();
        let desc = json!({"source": {"id": "own.0a1b2c3d.wide", "kind": "sg-source-json", "dims": {"site": n_sites, "time": n}, "variables": vars,
            "site_dim": "site", "sites": sites}});
        s.add_source(&desc, arrays).unwrap();
        s
    };
    let blank = |s: &mut Session, by: Option<&str>| {
        let mut p = json!({"sources": [{"id": "own.0a1b2c3d.wide"}]});
        if let Some(b) = by {
            p["by"] = json!(b);
        }
        s.run("take.blank", &p)
    };
    // 21 fields (as Godbout has): two shapers of 16 and 5, and the engine stores the take.
    let mut s = open(21, 1);
    let t = blank(&mut s, Some("week")).unwrap()["take"].clone();
    let sh = t["shapers"].as_array().unwrap();
    assert_eq!(sh.len(), 2);
    assert_eq!(sh[0]["fields"].as_array().unwrap().len(), 16);
    assert_eq!(sh[1]["fields"].as_array().unwrap().len(), 5);
    assert_ne!(sh[0]["id"], sh[1]["id"]);
    // A bearing is not averaged.
    assert_eq!(sh[0]["fields"][0]["stat"], "last");
    assert_eq!(sh[0]["fields"][1]["stat"], "mean");
    let mut plan = t.clone();
    plan["kind"] = json!("take/1");
    s.run("plan.set", &json!({"name": "blank", "plan": plan}))
        .unwrap();
    // 20 places: two groups of places.
    let t = blank(&mut open(2, 20), None).unwrap()["take"].clone();
    assert_eq!(t["shapers"].as_array().unwrap().len(), 2);
    assert_eq!(t["shapers"][1]["sites"].as_array().unwrap().len(), 4);
    // 12 groups (8 was the most before 0.5): a take of 12 shapers, and the engine stores it.
    let mut s12 = open(40, 50);
    let t = blank(&mut s12, None).unwrap()["take"].clone();
    assert_eq!(t["shapers"].as_array().unwrap().len(), 12);
    let mut plan = t.clone();
    plan["kind"] = json!("take/1");
    s12.run("plan.set", &json!({"name": "blank", "plan": plan}))
        .unwrap();
    // Past 16 shapers: refused, with the numbers.
    let e = blank(&mut open(48, 100), None).unwrap_err();
    assert!(
        e.message.contains("need 21 groups") && e.message.contains("a take holds 16"),
        "{}",
        e.message
    );
}

#[test]
fn an_imported_table_opens_on_the_blank_take() {
    let text = "date,depth_m,rain\n2021-01-01,8.1,0\n2021-01-02,8.2,T\n2021-01-03,,1.5\n2021-01-04,8.4,T\n";
    let mut s = Session::new(Caller::Web);
    let seen = s.run("table.read", &json!({"text": text})).unwrap();
    assert_eq!(seen["rows"], 4);
    assert_eq!(seen["head"][1][2], "T", "the first rows, as read");
    let answers = json!({"id": "imp", "name": "invented.csv", "time": {"column": "date", "form": "year-first"},
        "values": [{"column": "depth_m", "name": "depth", "units": "m", "direction": "down"},
                   {"column": "rain", "name": "rain", "units": "mm", "statistic": "sum", "texts": {"T": {"as": "flag", "meaning": "trace", "value": 0}}}],
        "licence": "Invented Licence 1.0"});
    let src = s
        .run("table.source", &json!({"text": text, "answers": answers}))
        .unwrap()["source"]
        .clone();
    // The engine opens what it made, as the page will.
    let desc = src["descriptor"].clone();
    let arrays: Arrays = src["arrays"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(k, v)| {
            let x: Vec<f64> = v
                .as_array()
                .unwrap()
                .iter()
                .map(|x| x.as_f64().unwrap_or(f64::NAN))
                .collect();
            let a = if desc["variables"][k]["dtype"] == "f32" {
                ArrayData::F32(x.iter().map(|&y| y as f32).collect())
            } else {
                ArrayData::F64(x)
            };
            (k.clone(), a)
        })
        .collect();
    s.add_source(&json!({"source": desc}), arrays).unwrap();
    let b = s
        .run("take.blank", &json!({"sources": [{"id": "imp"}]}))
        .unwrap();
    assert_eq!(b["take"]["shapers"][0]["bucket"]["by"], "day");
    let fields: Vec<&str> = b["take"]["shapers"][0]["fields"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["variable"].as_str().unwrap())
        .collect();
    assert_eq!(fields, ["depth", "rain"], "the flag is not a field");
    // An unnamed text refuses the table, with where.
    let mut bad = answers.clone();
    bad["values"][1]["texts"] = json!({});
    let e = s
        .run("table.source", &json!({"text": text, "answers": bad}))
        .unwrap_err()
        .to_string();
    assert!(e.contains("\"T\" 2 times (first at row 2 (line 3)"), "{e}");
}

/// One change to an invented source: its descriptor, time and values.
type Edit = dyn Fn(&mut Value, &mut Vec<f64>, &mut Vec<f64>);

#[test]
fn a_saved_take_opens_only_on_the_same_values_with_the_same_meaning() {
    // An invented daily source; `edit` changes one thing about it.
    let src = |edit: &Edit| {
        let mut d = json!({"id": "inv", "kind": "fixture", "dims": {"site": 1, "time": 4}, "site_dim": "site",
            "sites": [{"id": "a", "name": "Invented A", "lat": 49.0, "lon": -118.0}],
            "variables": {"time": {"dims": ["time"], "dtype": "f64", "units": "days since 2020-01-01"},
                          "v": {"dims": ["site", "time"], "dtype": "f64", "units": "m", "attributes": {"licence": "Invented Licence 1.0"}}}});
        let (mut t, mut v) = (vec![0.0, 1.0, 2.0, 3.0], vec![1.0, 0.0, 2.5, f64::NAN]);
        edit(&mut d, &mut t, &mut v);
        let arrays: Arrays = BTreeMap::from([
            ("time".into(), ArrayData::F64(t)),
            ("v".into(), ArrayData::F64(v)),
        ]);
        (d, arrays)
    };
    let session_with = |d: &Value, a: &Arrays| {
        let mut s = Session::new(Caller::Web);
        s.add_source(&json!({"source": d}), a.clone()).unwrap();
        let b = s
            .run("take.blank", &json!({"sources": [{"id": "inv"}]}))
            .unwrap();
        let mut take = b["take"].clone();
        take["kind"] = json!("take/1");
        s.run("plan.set", &json!({"name": "t", "plan": take.clone()}))
            .unwrap();
        (s, take)
    };
    let (d0, a0) = src(&|_, _, _| {});
    let (mut s0, mut take) = session_with(&d0, &a0);
    let refs = s0.run("take.sources", &json!({"name": "t"})).unwrap();
    take["sources"] = refs["sources"].clone();
    assert!(
        take["sources"][0]["hash"]
            .as_str()
            .unwrap()
            .starts_with("m1:")
    );
    let opens_with = |take: &Value, edit: &Edit| {
        let (d, a) = src(edit);
        let mut s = Session::new(Caller::Web);
        s.add_source(&json!({"source": d}), a).unwrap();
        s.run("plan.set", &json!({"name": "t", "plan": take.clone()}))
    };
    let opens = |edit: &Edit| opens_with(&take, edit);
    assert!(opens(&|_, _, _| {}).is_ok(), "the same data");
    assert!(opens(&|_, _, v| v[1] = -0.0).is_ok(), "minus zero is zero");
    assert!(
        opens(&|d, _, _| d["variables"]["v"]["attributes"]["licence"] = json!("Another Licence"))
            .is_ok(),
        "provenance is not meaning"
    );
    for (what, e) in [
        (
            "other units",
            opens(&|d, _, _| d["variables"]["v"]["units"] = json!("ft")),
        ),
        (
            "other years",
            opens(&|d, _, _| d["variables"]["time"]["units"] = json!("days since 2021-01-01")),
        ),
        ("other values", opens(&|_, _, v| v[2] = 2.6)),
        (
            "a direction",
            opens(&|d, _, _| d["variables"]["v"]["attributes"]["direction"] = json!("down")),
        ),
        (
            "another place",
            opens(&|d, _, _| d["sites"][0]["lon"] = json!(-118.5)),
        ),
        (
            "a fill value",
            opens(&|d, _, _| d["variables"]["v"]["attributes"]["_FillValue"] = json!("2.5")),
        ),
    ] {
        let e = e.expect_err(what);
        assert!(
            e.to_string().contains("saved on other data for inv"),
            "{what}: {e}"
        );
    }
    // A take with no sources list (a pack's own, a draft) opens as before.
    let mut bare = take.clone();
    bare.as_object_mut().unwrap().remove("sources");
    assert!(opens_with(&bare, &|d, _, _| d["variables"]["v"]["units"] = json!("ft")).is_ok());
}

#[test]
fn an_f32_file_and_its_f64_copy_have_one_meaning_hash() {
    let desc = |dtype: &str| -> sg_core::source::SourceDescriptor {
        serde_json::from_value(json!({"id": "inv", "kind": "fixture", "dims": {"time": 3},
            "variables": {"time": {"dims": ["time"], "dtype": "f64", "units": "days since 2020-01-01"},
                          "v": {"dims": ["time"], "dtype": dtype, "units": "m"}}}))
        .unwrap()
    };
    let t = ArrayData::F64(vec![0.0, 1.0, 2.0]);
    let a32: Arrays = BTreeMap::from([
        ("time".into(), t.clone()),
        ("v".into(), ArrayData::F32(vec![0.1, 2.7, -0.0])),
    ]);
    let a64: Arrays = BTreeMap::from([
        ("time".into(), t),
        ("v".into(), ArrayData::F64(vec![0.1, 2.7, 0.0])),
    ]);
    assert_eq!(
        crate::store::meaning_hash(&desc("f32"), &a32),
        crate::store::meaning_hash(&desc("f64"), &a64)
    );
}

#[test]
fn the_0_4_parts_stay_closed_to_an_agent_whatever_op_reaches_them() {
    let s = lifted_river();
    let mut m = s.into_caller(Caller::Mcp);
    let one = |rev: u64, op: &str, path: &str, value: Value| json!({"take": "t", "rev": rev, "ops": [{"op": op, "path": path, "value": value}]});
    let pace = json!({"drawn": {"points": [[ "2023-10-01", 2.0 ]]}});
    let fade = json!({"drawn": {"points": [[ "2023-10-01", 0.5 ]]}});
    let doc = m.run("plan.get", &json!({"name": "t"})).unwrap();
    let mut clock = doc["clock"].clone();
    clock["pace"] = pace.clone();
    // A spread whose voices turn on their own, and one read at each slot: whole-track replaces.
    let flow = doc["tracks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == "flow")
        .unwrap()
        .clone();
    let mut spread_turn = flow.clone();
    spread_turn["sampler"] =
        json!({"by": {"kind": "spread", "hits": {"fixed": 3}, "grid": 8, "rotate_by": {"a": 1}}});
    let mut spread_read = flow.clone();
    spread_read["sampler"] =
        json!({"by": {"kind": "spread", "hits": {"fixed": 3}, "grid": 8, "hits_read": "slot"}});
    for (op, path, v) in [
        ("add", "/clock/pace", pace.clone()),
        ("replace", "/clock", clock),
        ("add", "/tracks/@flow/strip/fade", fade.clone()),
        ("add", "/tracks/@flow/strip/bright", fade.clone()),
        ("add", "/mix", json!({"filter": fade.clone()})),
        (
            "add",
            "/scenes",
            json!([{"id": "s1", "mute": [], "from": "2023-10-01", "to": "2023-10-02"}]),
        ),
        (
            "add",
            "/loops",
            json!([{"id": "l1", "from": "2023-10-01", "to": "2023-10-02"}]),
        ),
        (
            "add",
            "/tracks/@flow/jitter",
            json!({"seconds": {"fixed": 0.02}}),
        ),
        ("replace", "/tracks/@flow", spread_turn.clone()),
        ("replace", "/tracks/@flow", spread_read.clone()),
    ] {
        let e = m.run("take.op", &one(0, op, path, v)).unwrap_err();
        assert_eq!(e.code, "denied", "{path}");
    }
    // An open part is still open: the agent's level edit goes through.
    m.run(
        "take.op",
        &one(0, "replace", "/tracks/@flow/strip/level", json!(0.5)),
    )
    .unwrap();
    // The person may set a pace.
    let mut p = m.into_caller(Caller::Cli);
    p.run("take.op", &one(1, "add", "/clock/pace", pace))
        .unwrap();
}

#[test]
fn an_agent_cannot_move_a_0_4_part_by_a_change_of_id_and_may_add_defaults() {
    let s = lifted_river();
    let mut p = s.into_caller(Caller::Cli);
    let doc = p.run("plan.get", &json!({"name": "t"})).unwrap();
    let first = doc["tracks"][0]["id"].as_str().unwrap().to_string();
    // The person gives the first track a fade.
    let label = {
        let sc = p.run("score.build", &json!({"plan": "t"})).unwrap();
        sc["score"]["bars"][0]["label"]
            .as_str()
            .unwrap()
            .to_string()
    };
    let f = json!({"drawn": {"points": [[label, 0.5]]}});
    p.run("take.op", &json!({"take": "t", "rev": 0, "ops": [{"op": "add", "path": format!("/tracks/@{first}/strip/fade"), "value": f}]}))
        .unwrap();
    let mut m = p.into_caller(Caller::Mcp);
    // Renaming the track (so its fade sits under a new id) is a change to a 0.4 part.
    let e = m
        .run("take.op", &json!({"take": "t", "rev": 1, "ops": [{"op": "replace", "path": format!("/tracks/@{first}/id"), "value": "renamed"}]}))
        .unwrap_err();
    assert_eq!(e.code, "denied");
    // Setting a default (no bass) is not.
    let doc = m.run("plan.get", &json!({"name": "t"})).unwrap();
    let held = doc["tracks"]
        .as_array()
        .unwrap()
        .iter()
        .position(|t| t["emitter"]["type"] == "hold");
    if let Some(i) = held {
        m.run("take.op", &json!({"take": "t", "rev": 1, "ops": [{"op": "add", "path": format!("/tracks/{i}/emitter/bass"), "value": false}]}))
            .unwrap();
    }
}

#[test]
fn data_only_leaves_out_every_made_part_and_equals_the_take_without_them() {
    let mut s = lifted_river();
    let base = s.run("score.build", &json!({"plan": "t"})).unwrap()["score"].clone();
    // A made series on the river's time axis, read by a shaper of its own.
    let m = s
        .run("source.make", &json!({"recipe": {"id": "hand", "name": "Hand", "like": "river", "model": "trend", "seed": 3}}))
        .unwrap();
    assert_eq!(m["id"], "hand");
    let doc = s.run("plan.get", &json!({"name": "t"})).unwrap();
    let mut sh = doc["shapers"][0].clone();
    sh["id"] = json!("m");
    sh["source"] = json!("hand");
    sh["variable"] = json!("value");
    sh["gauges"] = json!(["made"]);
    let first = doc["tracks"][0]["id"].as_str().unwrap().to_string();
    let label = base["bars"][0]["label"].as_str().unwrap().to_string();
    let ops = json!([
        {"op": "add", "path": "/shapers/-", "value": sh},
        {"op": "add", "path": "/clock/pace", "value": {"drawn": {"points": [[label, 1.5]]}}},
        {"op": "add", "path": format!("/tracks/@{first}/strip/fade"), "value": {"drawn": {"points": [[label, 0.5]]}}},
        {"op": "add", "path": "/opening", "value": {"seconds": 4.0}},
        {"op": "add", "path": "/ending", "value": {"seconds": 6.0, "chord": [0, 7, 12]}},
        {"op": "add", "path": "/mix", "value": {"filter": {"drawn": {"points": [[label, 0.3]]}}, "resonance": 0.5}}
    ]);
    s.run("take.op", &json!({"take": "t", "rev": 0, "ops": ops}))
        .unwrap();
    let fields = s.run("take.fields", &json!({"take": "t"})).unwrap();
    let mf = fields["fields"]
        .as_array()
        .unwrap()
        .iter()
        .find_map(|f| f["name"].as_str().filter(|n| n.starts_with("m.")))
        .unwrap()
        .to_string();
    // A second fader, bound to the made series.
    let bound = json!({"bind": {"field": mf, "range": [0.5, 1.0]}});
    s.run("take.op", &json!({"take": "t", "rev": 1, "ops": [{"op": "add", "path": format!("/tracks/@{first}/strip/bright"), "value": bound}]}))
        .unwrap();
    let with = s.run("score.build", &json!({"plan": "t"})).unwrap()["score"].clone();
    assert_ne!(with["bars"], base["bars"], "the pace bends the steps");
    assert_eq!(
        with["mix"]["resonance"],
        json!(0.5),
        "the take's mix is in its score"
    );
    assert!(
        base.get("mix").is_none(),
        "a take with no mix has none in its score"
    );
    let plain = s
        .run("score.build", &json!({"plan": "t", "plain": true}))
        .unwrap()["score"]
        .clone();
    assert_eq!(
        plain, base,
        "Data only equals the take with the made parts removed"
    );
    let made = s.run("take.made", &json!({"take": "t"})).unwrap()["made"].clone();
    let parts: Vec<String> = made
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            format!(
                "{} {} {}",
                p["part"].as_str().unwrap(),
                p["at"].as_str().unwrap(),
                p["how"].as_str().unwrap()
            )
        })
        .collect();
    assert!(
        parts.contains(&"series m reads a made source".to_string()),
        "{parts:?}"
    );
    assert!(parts.contains(&"pace clock drawn".to_string()), "{parts:?}");
    for k in ["opening", "ending"] {
        assert!(
            parts.contains(&format!("{k} take made from the harmony")),
            "{parts:?}"
        );
    }
    assert!(parts.contains(&format!("fade {first} drawn")), "{parts:?}");
    assert!(parts.contains(&"filter mix drawn".to_string()), "{parts:?}");
    assert!(
        parts.contains(&format!("bright {first} bound to a made series")),
        "{parts:?}"
    );
    // A harmony that follows the made series has no Data only form, and says so.
    let ch = json!({"field": mf, "edges": [0.5], "modes": [
        {"id": "low", "scale": [0, 2, 4, 5, 7, 9, 11]}, {"id": "high", "root_offset": 7, "scale": [0, 2, 4, 5, 7, 9, 11]}]});
    s.run("take.op", &json!({"take": "t", "rev": 2, "ops": [{"op": "add", "path": "/harmony/changes", "value": ch}]}))
        .unwrap();
    let e = s
        .run("score.build", &json!({"plan": "t", "plain": true}))
        .unwrap_err();
    assert!(
        e.path == "harmony.changes" && e.message.contains("follows a made series"),
        "{e:?}"
    );
    // So does a chord loop that follows it (0.5).
    let lp = json!({"field": mf, "edges": [0.5], "measures": 1, "loops": [
        {"id": "low", "degrees": [0, 3]}, {"id": "high", "degrees": [4]}]});
    s.run("take.op", &json!({"take": "t", "rev": 3, "ops": [{"op": "remove", "path": "/harmony/changes"}, {"op": "add", "path": "/harmony/loop", "value": lp}]}))
        .unwrap();
    let e = s
        .run("score.build", &json!({"plan": "t", "plain": true}))
        .unwrap_err();
    assert!(
        e.path == "harmony.loop" && e.message.contains("follows a made series"),
        "{e:?}"
    );
    // The made source is marked made; a made series cannot borrow a made one's axis.
    let e = s
        .run(
            "source.make",
            &json!({"recipe": {"id": "hand2", "like": "hand", "model": "uniform", "seed": 1}}),
        )
        .unwrap_err();
    assert!(e.message.contains("from a data source"), "{}", e.message);
}

#[test]
fn a_blank_take_from_48_ice_years_of_weeks_builds_2496_steps() {
    // The shape of the Thinning Line's weekly extent: 48 ice years of 52 weekly values, invented
    // here. Past 2,000 steps the blank take once fell back to months; it keeps the weeks.
    let n = 48 * 52;
    let mut s = Session::new(Caller::Web);
    let vars = json!({"time": {"dims": ["time"], "dtype": "f64", "units": "days since 1978-10-01", "attributes": {"calendar": "standard"}},
        "extent": {"dims": ["site", "time"], "dtype": "f64", "units": "1", "attributes": {"statistic": "mean", "long_name": "invented weekly extent"}}});
    let desc = json!({"source": {"id": "own.0a1b2c3d.weekly", "kind": "sg-source-json", "dims": {"site": 1, "time": n}, "variables": vars,
        "site_dim": "site", "sites": [{"id": "arctic", "name": "Arctic"}]}});
    let arrays = BTreeMap::from([
        (
            "time".to_string(),
            ArrayData::F64((0..n).map(|i| i as f64 * 7.0).collect()),
        ),
        (
            "extent".to_string(),
            ArrayData::F64((0..n).map(|i| 5.0 + (i % 52) as f64 / 10.0).collect()),
        ),
    ]);
    s.add_source(&desc, arrays).unwrap();
    let got = s
        .run(
            "take.blank",
            &json!({"sources": [{"id": "own.0a1b2c3d.weekly"}]}),
        )
        .unwrap();
    assert_eq!(got["steps"], 2496);
    assert_eq!(got["take"]["shapers"][0]["bucket"]["by"], "week");
    assert_eq!(got["choices"], json!(["week", "month", "year"]));
    // The same limit as a take's own time-stamped shaper: one constant.
    assert_eq!(sg_core::take::MAX_STEPS, 8192);
}

#[test]
fn edit_log_switch_to_field_noise_replays_to_identical_score_bytes() {
    // Switching a step-field track to field_noise, adjusting bright/pan/strip.level,
    // and replaying the exported edit log on a CLI session gives identical score bytes.
    let make = |caller: Caller| {
        let mut s = Session::new(caller);
        let vars = json!({"time": {"dims": ["time"], "dtype": "f64", "units": "days since 2020-01-01", "attributes": {"calendar": "standard"}},
            "val": {"dims": ["site", "time"], "dtype": "f64", "units": "1", "attributes": {"statistic": "mean", "long_name": "invented series"}}});
        let desc = json!({"source": {"id": "own.11223344.s", "kind": "sg-source-json", "dims": {"site": 1, "time": 8}, "variables": vars,
            "site_dim": "site", "sites": [{"id": "a", "name": "A"}]}});
        let arrays = BTreeMap::from([
            (
                "time".to_string(),
                ArrayData::F64((0..8).map(|i| i as f64).collect()),
            ),
            (
                "val".to_string(),
                ArrayData::F64(vec![0.1, 0.4, f64::NAN, 0.8, 1.0, 0.6, 0.2, 0.9]),
            ),
        ]);
        s.add_source(&desc, arrays).unwrap();
        let blank = s
            .run(
                "take.blank",
                &json!({"sources": [{"id": "own.11223344.s"}]}),
            )
            .unwrap();
        let mut take = blank["take"].clone();
        take["kind"] = json!("take/1");
        take["id"] = json!("t");
        take["tracks"] = json!([{
            "id": "tr0", "kind": "drone", "strip": {"level": 1.0, "mute": false, "solo": false},
            "emitter": {"type": "hold", "field": "s.val", "midi": 48, "level": {"bind": {"field": "s.val", "domain": [0.0, 1.0], "range": [0.1, 0.5]}}}
        }]);
        s.run("plan.set", &json!({"name": "t", "plan": take}))
            .unwrap();
        s
    };
    let mut web = make(Caller::Web);
    let ops1 = json!([
        {"op": "replace", "path": "/tracks/@tr0/kind", "value": "texture"},
        {"op": "replace", "path": "/tracks/@tr0/emitter", "value": {
            "type": "kernel", "kernel": "field_noise", "params": {
                "level": {"bind": {"field": "s.val", "domain": [0.0, 1.0], "range": [0.1, 0.8], "flip": false, "round": false}}
            }
        }}
    ]);
    let r1 = web
        .run("take.op", &json!({"take": "t", "rev": 0, "ops": ops1}))
        .unwrap();
    let rev1 = r1["rev"].as_u64().unwrap();
    let ops2 = json!([
        {"op": "add", "path": "/tracks/@tr0/emitter/params/bright", "value": {"fixed": 0.5}},
        {"op": "add", "path": "/tracks/@tr0/emitter/params/pan", "value": {"bind": {"field": "s.val", "domain": [0.0, 1.0], "range": [-0.8, 0.8], "flip": false, "round": false}}},
        {"op": "replace", "path": "/tracks/@tr0/strip/level", "value": 1.5}
    ]);
    web.run("take.op", &json!({"take": "t", "rev": rev1, "ops": ops2}))
        .unwrap();
    let log = web.run("take.export", &json!({"take": "t"})).unwrap();
    let sa = web.run("score.build", &json!({"plan": "t"})).unwrap()["score"].clone();
    // Gap at step 2 stays silent; 7 sounding steps.
    assert_eq!(sa["texture"].as_array().unwrap().len(), 7);
    // Replay the exported edit log on a CLI session.
    let mut cli = make(Caller::Cli);
    cli.replay(&log).unwrap();
    let sb = cli.run("score.build", &json!({"plan": "t"})).unwrap()["score"].clone();
    assert_eq!(
        serde_json::to_vec(&sa).unwrap(),
        serde_json::to_vec(&sb).unwrap()
    );
}

/// A take is held without its defaults, so an edit that sets a default, empties a list or removes
/// a key held as null must still undo, leave the edits before it undoable, export and replay.
#[test]
fn an_edit_to_a_default_can_be_undone_exported_and_replayed() {
    let set = |s: &mut Session, ops: Value| {
        let rev = s.run("take.log", &json!({"take": "t"})).unwrap()["rev"].clone();
        s.run("take.op", &json!({"take": "t", "rev": rev, "ops": ops}))
            .unwrap();
    };
    let get = |s: &mut Session| s.run("plan.get", &json!({"name": "t"})).unwrap();
    let mut probe = lifted_river();
    let doc = get(&mut probe);
    let i = doc["tracks"]
        .as_array()
        .unwrap()
        .iter()
        .position(|t| t["emitter"]["type"] == "series")
        .unwrap();
    let day = doc["tracks"][i]["emitter"]["gate"].clone();
    let bars = probe.run("score.build", &json!({"plan": "t"})).unwrap()["score"]["bars"].clone();
    let t = |k: &str| format!("/tracks/{i}/{k}");
    let mut held = doc["tracks"][i]["emitter"].clone();
    held["tie"] = json!(true);
    held["glide"] = json!(true);
    let cases = [
        (
            json!([{"op": "replace", "path": t("emitter"), "value": held}]),
            json!([{"op": "replace", "path": t("emitter/tie"), "value": false},
                   {"op": "replace", "path": t("emitter/glide"), "value": false}]),
        ),
        (
            json!([{"op": "add", "path": t("regions"), "value":
                [{"id": "r1", "from": bars[0]["label"], "to": bars[2]["label"], "level": 0.5}]}]),
            json!([{"op": "remove", "path": t("regions/0")}]),
        ),
        (
            json!([{"op": "replace", "path": t("when"),
                "value": {"field": day, "op": ">=", "value": 0.0}}]),
            json!([{"op": "remove", "path": t("when")}]),
        ),
        // Sets what is already so: nothing held changes, and it still undoes.
        (
            json!([{"op": "replace", "path": t("strip/level"), "value": 0.5}]),
            json!([{"op": "add", "path": "/harmony/lead", "value": "root"}]),
        ),
    ];
    for (first, second) in cases {
        let mut s = lifted_river();
        set(&mut s, first);
        let before = get(&mut s);
        set(&mut s, second.clone());
        s.run("take.undo", &json!({"take": "t", "rev": 2}))
            .unwrap_or_else(|e| panic!("{second}: {e}"));
        assert_eq!(get(&mut s), before, "{second}");
        s.run("take.undo", &json!({"take": "t", "rev": 3})).unwrap();
        assert_eq!(get(&mut s), doc, "{second}");
        let log = s.run("take.export", &json!({"take": "t"})).unwrap();
        let mut again = lifted_river();
        again.replay(&log).unwrap();
        assert_eq!(get(&mut again), doc);
        assert_ne!(before, doc);
    }
}

#[test]
fn take_schema_and_take_edits_cover_harmony_ranges_and_agent_rules() {
    let mut s = lifted_river();
    let hist_before = s.run("history", &json!({})).unwrap();
    let proj_before = s.run("project.save", &json!({})).unwrap();

    // take.schema is read-only and stores nothing.
    let sch = s.run("take.schema", &json!({})).unwrap();
    assert_eq!(
        sch["parts"],
        json!([
            "kind",
            "schema",
            "id",
            "title",
            "origin",
            "made_with",
            "shapers",
            "clock",
            "harmony",
            "derive",
            "layers",
            "tracks",
            "bars",
            "exhibit",
            "words",
            "map",
            "sources",
            "loops",
            "scenes",
            "opening",
            "ending",
            "mix",
            "loop_span",
            "loop_on"
        ])
    );
    let rows = sch["rows"].as_array().unwrap();
    let harmony_rows: Vec<&Value> = rows
        .iter()
        .filter(|r| {
            let p = r["path"].as_str().unwrap();
            p == "/harmony" || p.starts_with("/harmony/")
        })
        .collect();
    assert!(!harmony_rows.is_empty());
    assert_eq!(s.run("history", &json!({})).unwrap(), hist_before);
    assert_eq!(s.run("project.save", &json!({})).unwrap(), proj_before);

    // MCP is refused both take.schema and take.edits.
    let mut mcp = lifted_river().into_caller(Caller::Mcp);
    assert_eq!(
        mcp.run("take.schema", &json!({})).unwrap_err().code,
        "denied"
    );
    assert_eq!(
        mcp.run("take.edits", &json!({"take": "t"}))
            .unwrap_err()
            .code,
        "denied"
    );

    // Ranged rows: both edges validate and one step outside each is refused.
    let base_take = s.run("plan.get", &json!({"name": "t"})).unwrap();
    let validate_with = |mut doc: Value, ops: Value| -> bool {
        doc["kind"] = json!("take/1");
        let Ok((next, _)) = sg_core::patch::apply(
            &doc,
            &serde_json::from_value::<Vec<sg_core::patch::Op>>(ops).unwrap(),
        ) else {
            return false;
        };
        serde_json::from_value::<sg_core::plan::Plan>(next)
            .and_then(|p| p.validate().map_err(|_| serde::de::Error::custom("bad")))
            .is_ok()
    };
    let with_changes = {
        let mut d = base_take.clone();
        d["harmony"]["changes"] = json!({
            "field": "summary",
            "edges": [10.0],
            "modes": [
                {"id": "m1", "root_offset": 0, "scale": [0, 2, 4, 7, 9], "bass_offset": 0},
                {"id": "m2", "root_offset": 0, "scale": [0, 2, 3, 7, 9]}
            ]
        });
        d
    };
    let with_prog = {
        let mut d = base_take.clone();
        d["harmony"]["progression"] = json!([
            {"id": "c1", "from": "2023-10-01", "root_offset": 0, "scale": [0, 2, 4, 7, 9], "name": "intro", "bass_offset": 0}
        ]);
        d
    };
    let with_loop = {
        let mut d = base_take.clone();
        d["harmony"]["loop"] = json!({
            "field": "summary",
            "edges": [10.0],
            "measures": 2,
            "guard": false,
            "loops": [
                {"id": "l1", "degrees": [0, 2]},
                {"id": "l2", "degrees": [1, 3]}
            ]
        });
        d
    };

    for row in &harmony_rows {
        let Some(rng) = row.get("range").and_then(Value::as_array) else {
            continue;
        };
        let lo = rng[0].as_i64().unwrap();
        let hi = rng[1].as_i64().unwrap();
        let pat = row["path"].as_str().unwrap();
        let (doc, concrete) = if pat.starts_with("/harmony/changes") {
            (&with_changes, pat.replace('*', "0"))
        } else if pat.starts_with("/harmony/progression") {
            (&with_prog, pat.replace('*', "0"))
        } else if pat.starts_with("/harmony/loop") {
            (&with_loop, pat.replace('*', "0"))
        } else {
            (&base_take, pat.replace('*', "0"))
        };
        for ok_v in [lo, hi] {
            let op = json!([{"op": "replace", "path": concrete, "value": ok_v}]);
            assert!(
                validate_with(doc.clone(), op),
                "{pat} edge {ok_v} should validate"
            );
        }
        for bad_v in [lo - 1, hi + 1] {
            let op = json!([{"op": "replace", "path": concrete, "value": bad_v}]);
            assert!(
                !validate_with(doc.clone(), op),
                "{pat} outside {bad_v} should fail"
            );
        }
    }

    // Agent rules: for each row in harmony, an agent take.op at that path is refused iff agent is false.
    let agent_case = |pat: &str| -> (Value, Value) {
        match pat {
            "/harmony" => (
                base_take.clone(),
                json!({"op": "replace", "path": "/harmony", "value": {"root_midi": 52, "scale": [0, 2, 4, 7, 9]}}),
            ),
            "/harmony/root_midi" => (
                base_take.clone(),
                json!({"op": "replace", "path": "/harmony/root_midi", "value": 52}),
            ),
            "/harmony/scale" => (
                base_take.clone(),
                json!({"op": "replace", "path": "/harmony/scale", "value": [0, 2, 3, 7, 9]}),
            ),
            "/harmony/scale/*" => (
                base_take.clone(),
                json!({"op": "replace", "path": "/harmony/scale/1", "value": 3}),
            ),
            "/harmony/lead" => (
                base_take.clone(),
                json!({"op": "add", "path": "/harmony/lead", "value": "nearest"}),
            ),
            "/harmony/changes" => (
                base_take.clone(),
                json!({"op": "add", "path": "/harmony/changes", "value": {"field": "summary", "edges": [10.0], "modes": [{"id": "a", "scale": [0, 2, 4]}, {"id": "b", "scale": [0, 3, 5]}]}}),
            ),
            "/harmony/changes/field" => (
                {
                    let mut d = with_changes.clone();
                    d["harmony"]["changes"]["modes"][0]
                        .as_object_mut()
                        .unwrap()
                        .remove("bass_offset");
                    d
                },
                json!({"op": "replace", "path": "/harmony/changes/field", "value": "summary"}),
            ),
            "/harmony/changes/edges" => (
                {
                    let mut d = with_changes.clone();
                    d["harmony"]["changes"]["modes"][0]
                        .as_object_mut()
                        .unwrap()
                        .remove("bass_offset");
                    d
                },
                json!({"op": "replace", "path": "/harmony/changes/edges", "value": [12.0]}),
            ),
            "/harmony/changes/edges/*" => (
                {
                    let mut d = with_changes.clone();
                    d["harmony"]["changes"]["modes"][0]
                        .as_object_mut()
                        .unwrap()
                        .remove("bass_offset");
                    d
                },
                json!({"op": "replace", "path": "/harmony/changes/edges/0", "value": 12.0}),
            ),
            "/harmony/changes/modes" => (
                {
                    let mut d = with_changes.clone();
                    d["harmony"]["changes"]["modes"][0]
                        .as_object_mut()
                        .unwrap()
                        .remove("bass_offset");
                    d
                },
                json!({"op": "replace", "path": "/harmony/changes/modes", "value": [{"id": "a", "scale": [0, 2, 4]}, {"id": "b", "scale": [0, 3, 5]}]}),
            ),
            "/harmony/changes/modes/*" => (
                {
                    let mut d = with_changes.clone();
                    d["harmony"]["changes"]["modes"][0]
                        .as_object_mut()
                        .unwrap()
                        .remove("bass_offset");
                    d
                },
                json!({"op": "replace", "path": "/harmony/changes/modes/0", "value": {"id": "m1", "root_offset": 1, "scale": [0, 2, 4]}}),
            ),
            "/harmony/changes/modes/*/id" => (
                {
                    let mut d = with_changes.clone();
                    d["harmony"]["changes"]["modes"][0]
                        .as_object_mut()
                        .unwrap()
                        .remove("bass_offset");
                    d
                },
                json!({"op": "replace", "path": "/harmony/changes/modes/0/id", "value": "m9"}),
            ),
            "/harmony/changes/modes/*/root_offset" => (
                {
                    let mut d = with_changes.clone();
                    d["harmony"]["changes"]["modes"][0]
                        .as_object_mut()
                        .unwrap()
                        .remove("bass_offset");
                    d
                },
                json!({"op": "replace", "path": "/harmony/changes/modes/0/root_offset", "value": 2}),
            ),
            "/harmony/changes/modes/*/scale" => (
                {
                    let mut d = with_changes.clone();
                    d["harmony"]["changes"]["modes"][0]
                        .as_object_mut()
                        .unwrap()
                        .remove("bass_offset");
                    d
                },
                json!({"op": "replace", "path": "/harmony/changes/modes/0/scale", "value": [0, 3, 5]}),
            ),
            "/harmony/changes/modes/*/scale/*" => (
                {
                    let mut d = with_changes.clone();
                    d["harmony"]["changes"]["modes"][0]
                        .as_object_mut()
                        .unwrap()
                        .remove("bass_offset");
                    d
                },
                json!({"op": "replace", "path": "/harmony/changes/modes/0/scale/1", "value": 3}),
            ),
            "/harmony/changes/modes/*/bass_offset" => (
                with_changes.clone(),
                json!({"op": "replace", "path": "/harmony/changes/modes/0/bass_offset", "value": -5}),
            ),
            "/harmony/progression" => (
                base_take.clone(),
                json!({"op": "add", "path": "/harmony/progression", "value": [{"id": "c1", "from": "2023-10-01"}]}),
            ),
            "/harmony/progression/*" => (
                {
                    let mut d = with_prog.clone();
                    d["harmony"]["progression"][0]
                        .as_object_mut()
                        .unwrap()
                        .remove("bass_offset");
                    d
                },
                json!({"op": "replace", "path": "/harmony/progression/0", "value": {"id": "c1", "from": "2023-10-02"}}),
            ),
            "/harmony/progression/*/id" => (
                {
                    let mut d = with_prog.clone();
                    d["harmony"]["progression"][0]
                        .as_object_mut()
                        .unwrap()
                        .remove("bass_offset");
                    d
                },
                json!({"op": "replace", "path": "/harmony/progression/0/id", "value": "c9"}),
            ),
            "/harmony/progression/*/from" => (
                {
                    let mut d = with_prog.clone();
                    d["harmony"]["progression"][0]
                        .as_object_mut()
                        .unwrap()
                        .remove("bass_offset");
                    d
                },
                json!({"op": "replace", "path": "/harmony/progression/0/from", "value": "2023-10-02"}),
            ),
            "/harmony/progression/*/root_offset" => (
                {
                    let mut d = with_prog.clone();
                    d["harmony"]["progression"][0]
                        .as_object_mut()
                        .unwrap()
                        .remove("bass_offset");
                    d
                },
                json!({"op": "replace", "path": "/harmony/progression/0/root_offset", "value": 3}),
            ),
            "/harmony/progression/*/scale" => (
                {
                    let mut d = with_prog.clone();
                    d["harmony"]["progression"][0]
                        .as_object_mut()
                        .unwrap()
                        .remove("bass_offset");
                    d
                },
                json!({"op": "replace", "path": "/harmony/progression/0/scale", "value": [0, 3, 5]}),
            ),
            "/harmony/progression/*/scale/*" => (
                {
                    let mut d = with_prog.clone();
                    d["harmony"]["progression"][0]
                        .as_object_mut()
                        .unwrap()
                        .remove("bass_offset");
                    d
                },
                json!({"op": "replace", "path": "/harmony/progression/0/scale/1", "value": 3}),
            ),
            "/harmony/progression/*/name" => (
                {
                    let mut d = with_prog.clone();
                    d["harmony"]["progression"][0]
                        .as_object_mut()
                        .unwrap()
                        .remove("bass_offset");
                    d
                },
                json!({"op": "replace", "path": "/harmony/progression/0/name", "value": "verse"}),
            ),
            "/harmony/progression/*/bass_offset" => (
                with_prog.clone(),
                json!({"op": "replace", "path": "/harmony/progression/0/bass_offset", "value": -5}),
            ),
            "/harmony/loop" => (
                base_take.clone(),
                json!({"op": "add", "path": "/harmony/loop", "value": with_loop["harmony"]["loop"]}),
            ),
            "/harmony/loop/field" => (
                with_loop.clone(),
                json!({"op": "replace", "path": "/harmony/loop/field", "value": "summary"}),
            ),
            "/harmony/loop/edges" => (
                with_loop.clone(),
                json!({"op": "replace", "path": "/harmony/loop/edges", "value": [12.0]}),
            ),
            "/harmony/loop/edges/*" => (
                with_loop.clone(),
                json!({"op": "replace", "path": "/harmony/loop/edges/0", "value": 12.0}),
            ),
            "/harmony/loop/measures" => (
                with_loop.clone(),
                json!({"op": "replace", "path": "/harmony/loop/measures", "value": 4}),
            ),
            "/harmony/loop/guard" => (
                with_loop.clone(),
                json!({"op": "replace", "path": "/harmony/loop/guard", "value": true}),
            ),
            "/harmony/loop/loops" => (
                with_loop.clone(),
                json!({"op": "replace", "path": "/harmony/loop/loops", "value": [{"id": "x", "degrees": [0]}, {"id": "y", "degrees": [1]}]}),
            ),
            "/harmony/loop/loops/*" => (
                with_loop.clone(),
                json!({"op": "replace", "path": "/harmony/loop/loops/0", "value": {"id": "x", "degrees": [0, 1]}}),
            ),
            "/harmony/loop/loops/*/id" => (
                with_loop.clone(),
                json!({"op": "replace", "path": "/harmony/loop/loops/0/id", "value": "x"}),
            ),
            "/harmony/loop/loops/*/degrees" => (
                with_loop.clone(),
                json!({"op": "replace", "path": "/harmony/loop/loops/0/degrees", "value": [0, 1]}),
            ),
            "/harmony/loop/loops/*/degrees/*" => (
                with_loop.clone(),
                json!({"op": "replace", "path": "/harmony/loop/loops/0/degrees/0", "value": 1}),
            ),
            other => panic!("unexpected row {other}"),
        }
    };
    for row in &harmony_rows {
        let pat = row["path"].as_str().unwrap();
        let want_ok = row["agent"].as_bool().unwrap();
        let (doc, op) = agent_case(pat);
        let mut sess = lifted_river();
        sess.run("plan.set", &json!({"name": "t", "plan": doc}))
            .unwrap();
        let mut ag = sess.into_caller(Caller::Mcp);
        let res = ag.run("take.op", &json!({"take": "t", "rev": 0, "ops": [op]}));
        assert_eq!(
            res.is_ok(),
            want_ok,
            "agent rule mismatch on {pat}: {res:?}"
        );
    }

    // Sentinels in chosen/derived leaves, a whole loop op and undo: the edit log says them.
    let mut sess = lifted_river();
    let sent_edge = 777.25;
    let sent_step = "2023-11-15";
    sess.run(
        "take.op",
        &json!({
            "take": "t",
            "rev": 0,
            "ops": [{"op": "add", "path": "/harmony/loop", "value": {
                "field": "summary",
                "edges": [sent_edge],
                "measures": 2,
                "guard": false,
                "loops": [{"id": "a", "degrees": [0]}, {"id": "b", "degrees": [1]}]
            }}]
        }),
    )
    .unwrap();
    sess.run("take.undo", &json!({"take": "t", "rev": 1}))
        .unwrap();
    sess.run(
        "take.op",
        &json!({
            "take": "t",
            "rev": 2,
            "ops": [{"op": "add", "path": "/harmony/progression", "value": [{"id": "c1", "from": sent_step}]}]
        }),
    )
    .unwrap();
    sess.run(
        "take.op",
        &json!({
            "take": "t",
            "rev": 3,
            "ops": [{"op": "replace", "path": "/harmony/progression/@c1/from", "value": "2023-12-20"}]
        }),
    )
    .unwrap();
    sess.run("take.undo", &json!({"take": "t", "rev": 4}))
        .unwrap();

    let edits_open = sess.run("take.edits", &json!({"take": "t"})).unwrap();
    let eo = edits_open["entries"].as_array().unwrap();
    assert!(edits_open.to_string().contains("777.25"));
    assert!(edits_open.to_string().contains(sent_step));
    assert!(edits_open.to_string().contains("2023-12-20"));
    assert_eq!(
        eo[3]["text"],
        "Harmony, chord block c1, starts at: 2023-11-15 to 2023-12-20."
    );
    assert!(eo[4]["text"].as_str().unwrap().starts_with("Undo: "));
    // `after` filter works.
    let after3 = sess
        .run("take.edits", &json!({"take": "t", "after": 3}))
        .unwrap();
    assert_eq!(after3["entries"].as_array().unwrap().len(), 2);
}
