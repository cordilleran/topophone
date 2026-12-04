//! A table and its answers become the source the generator computed, or are refused
//! in words that say where. Made by `scripts/make_import_tables.py`; never edited by hand.
use serde_json::Value;
use sg_core::import::{Answers, to_source};
use std::path::Path;

fn same(a: &Value, b: &Value, what: &str) {
    match (a, b) {
        (Value::Array(x), Value::Array(y)) => {
            assert_eq!(x.len(), y.len(), "{what}: lengths ({a} against {b})");
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                same(p, q, &format!("{what}[{i}]"));
            }
        }
        (Value::Number(_), Value::Number(_)) => {
            let (p, q) = (a.as_f64().unwrap(), b.as_f64().unwrap());
            assert!(
                (p - q).abs() <= 1e-9 * q.abs().max(1.0),
                "{what}: {p} against {q}"
            );
        }
        _ => assert_eq!(a, b, "{what}"),
    }
}

#[test]
fn every_table_becomes_its_computed_source_or_is_refused_with_where() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/imports");
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(|e| {
            e.unwrap()
                .file_name()
                .to_str()?
                .strip_suffix(".expect.json")
                .map(str::to_string)
        })
        .collect();
    names.sort();
    assert_eq!(names.len(), 24, "the import set has 24 cases");
    for name in names {
        let read = |ext: &str| std::fs::read_to_string(dir.join(format!("{name}.{ext}"))).unwrap();
        let expect: Value = serde_json::from_str(&read("expect.json")).unwrap();
        let answers: Answers = serde_json::from_str(&read("answers.json")).unwrap();
        let got = to_source(&read("table"), &answers);
        if let Some(err) = expect.get("error") {
            let e = got
                .err()
                .unwrap_or_else(|| panic!("{name}: converted, but should be refused"))
                .to_string();
            for w in err.as_array().unwrap() {
                assert!(
                    e.contains(w.as_str().unwrap()),
                    "{name}: the refusal does not say {w}: {e}"
                );
            }
            continue;
        }
        let s = got.unwrap_or_else(|e| panic!("{name}: refused: {e}"));
        let d = &s["descriptor"];
        assert_eq!(s["schema"], "sg-source-json/2", "{name}");
        assert_eq!(
            d["variables"]["time"]["units"], expect["time_units"],
            "{name}: time units"
        );
        same(
            &s["arrays"]["time"],
            &expect["time"],
            &format!("{name}: time"),
        );
        assert_eq!(d["sites"], expect["sites"], "{name}: sites");
        for (k, want) in expect["arrays"].as_object().unwrap() {
            same(&s["arrays"][k], want, &format!("{name}: {k}"));
        }
        for (k, want) in expect
            .get("flags")
            .and_then(Value::as_object)
            .into_iter()
            .flatten()
        {
            assert_eq!(
                &d["variables"][k]["attributes"]["flag_meanings"], want,
                "{name}: {k} meanings"
            );
        }
        for (k, want) in expect
            .get("attrs")
            .and_then(Value::as_object)
            .into_iter()
            .flatten()
        {
            for (a, w) in want.as_object().unwrap() {
                let got = if a == "units" {
                    &d["variables"][k]["units"]
                } else {
                    &d["variables"][k]["attributes"][a]
                };
                assert_eq!(got, w, "{name}: {k}.{a}");
            }
            if k == "time" {
                continue;
            }
            let imp = d["variables"][k]["attributes"]["import"].as_str().unwrap();
            assert!(
                imp.starts_with("from ") && imp.chars().count() <= 300,
                "{name}: the import note: {imp}"
            );
        }
    }
}
