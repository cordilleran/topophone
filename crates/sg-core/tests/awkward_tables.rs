//! Every awkward table reads to its truth, cell by cell, or is refused with the
//! words that say where. The tables and truths are made by `scripts/make_awkward_tables.py`,
//! which builds each truth before writing its file.
use serde_json::{Value, json};
use sg_core::table::{Cell, Decimal, Options, decode, profile, read};
use std::path::Path;

fn as_json(c: &Cell) -> Value {
    match c {
        Cell::Empty => Value::Null,
        Cell::Number(v) => json!(v),
        Cell::Text(s) => json!({"text": s}),
    }
}

fn contains_all(have: &[String], want: &Value, what: &str, name: &str) {
    for w in want.as_array().unwrap() {
        let w = w.as_str().unwrap();
        assert!(
            have.iter().any(|h| h.contains(w)),
            "{name}: no {what} says {w:?}; got {have:?}"
        );
    }
}

fn cells(t: &sg_core::table::Table) -> Value {
    Value::Array(
        t.rows
            .iter()
            .map(|r| Value::Array(r.iter().map(as_json).collect()))
            .collect(),
    )
}

#[test]
fn every_awkward_table_reads_to_its_truth_or_says_where_it_fails() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/tables");
    let mut n = 0;
    let mut names: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(|e| {
            let p = e.unwrap().path();
            let f = p.file_name()?.to_str()?.to_string();
            f.strip_suffix(".truth.json").map(str::to_string)
        })
        .collect();
    names.sort();
    for name in names {
        n += 1;
        let truth: Value = serde_json::from_str(
            &std::fs::read_to_string(dir.join(format!("{name}.truth.json"))).unwrap(),
        )
        .unwrap();
        let bytes = std::fs::read(dir.join(format!("{name}.table"))).unwrap();
        let got = decode(&bytes).and_then(|(text, mut notes)| {
            read(&text, &Options::default()).map(|mut t| {
                notes.append(&mut t.notes);
                t.notes = notes;
                (text, t)
            })
        });
        if let Some(err) = truth.get("error") {
            let e = got
                .err()
                .unwrap_or_else(|| panic!("{name}: read, but should be refused"));
            contains_all(&[e.to_string()], err, "refusal", &name);
            continue;
        }
        let (text, t) = got.unwrap_or_else(|e| panic!("{name}: refused: {e}"));
        assert_eq!(
            t.delimiter.to_string(),
            truth["delimiter"].as_str().unwrap(),
            "{name}: delimiter"
        );
        assert_eq!(json!(t.decimal), truth["decimal"], "{name}: decimal mark");
        assert_eq!(json!(t.header), truth["header"], "{name}: header");
        assert_eq!(cells(&t), truth["cells"], "{name}: cells");
        assert_eq!(json!(t.lines), truth["lines"], "{name}: lines");
        let (prof, questions) = profile(&t);
        contains_all(&t.notes, &truth["notes"], "note", &name);
        contains_all(&questions, &truth["questions"], "question", &name);
        if truth["questions"].as_array().unwrap().is_empty() {
            assert!(questions.is_empty(), "{name}: asked {questions:?}");
        }
        if let Some(forms) = truth.get("date_forms") {
            for (col, want) in forms.as_object().unwrap() {
                let p = prof.iter().find(|p| &p.name == col).unwrap();
                assert_eq!(&json!(p.date_forms), want, "{name}: date forms of {col}");
            }
        }
        if let Some(common) = truth.get("common_texts") {
            for (col, want) in common.as_object().unwrap() {
                let p = prof.iter().find(|p| &p.name == col).unwrap();
                assert_eq!(&json!(p.common_texts), want, "{name}: texts in {col}");
            }
        }
        // An answer read again: the comma table once the person says the point is the decimal mark.
        let answer = dir.join(format!("{name}.point.json"));
        if answer.exists() {
            let a: Value = serde_json::from_str(&std::fs::read_to_string(answer).unwrap()).unwrap();
            let t2 = read(
                &text,
                &Options {
                    decimal: Some(Decimal::Point),
                    ..Options::default()
                },
            )
            .unwrap();
            assert_eq!(json!(t2.decimal), a["decimal"]);
            assert_eq!(cells(&t2), a["cells"], "{name}: cells once answered");
            assert!(t2.questions.is_empty(), "{name}: still asks once answered");
        }
    }
    assert_eq!(n, 24, "the awkward set has 24 tables");
}

#[test]
fn a_bad_cell_is_named_by_row_line_and_column() {
    let t = read(
        "date,v\n2026-01-01,1\n2026-01-02,\"two\nlines\"\n2026-01-03,x\n",
        &Options::default(),
    )
    .unwrap();
    assert_eq!(t.place(2, 1), "row 3 (line 5), column \"v\"");
}
