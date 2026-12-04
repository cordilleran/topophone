//! `sgu table <file>`: what the studio's reader (sg-core `table`) sees in a CSV or
//! TSV: the delimiter, the decimal mark, each column's numbers, gaps, texts and date forms, and
//! the questions the file cannot answer. Nothing is written.
use serde_json::{Value, json};
use sg_core::table::{self, Decimal, Options};

pub fn table(path: &str, decimal: Option<Decimal>) -> Result<Value, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
    let (text, mut notes) = table::decode(&bytes).map_err(|e| format!("{path}: {e}"))?;
    let t = table::read(
        &text,
        &Options {
            decimal,
            ..Options::default()
        },
    )
    .map_err(|e| format!("{path}: {e}"))?;
    notes.extend(t.notes.iter().cloned());
    let (cols, questions) = table::profile(&t);
    Ok(
        json!({"file": path, "delimiter": t.delimiter.to_string(), "decimal": t.decimal, "rows": t.rows.len(),
        "columns": cols, "notes": notes, "questions": questions}),
    )
}

pub fn words(r: &Value) -> String {
    let delim = match r["delimiter"].as_str() {
        Some("\t") => "tab",
        Some(";") => "semicolon",
        _ => "comma",
    };
    let mut out = vec![format!(
        "{}: {} rows, {delim}-separated, decimal mark {}.",
        r["file"].as_str().unwrap_or(""),
        r["rows"],
        r["decimal"].as_str().unwrap_or("not known (asked below)")
    )];
    for c in r["columns"].as_array().into_iter().flatten() {
        let mut parts = Vec::new();
        if let Some(f) = c["date_forms"].as_array().filter(|f| !f.is_empty()) {
            let f: Vec<&str> = f.iter().filter_map(Value::as_str).collect();
            parts.push(format!("dates ({})", f.join(" or ")));
        } else {
            if c["numbers"].as_u64() > Some(0) {
                parts.push(format!(
                    "{} numbers from {} to {}",
                    c["numbers"], c["lowest"], c["highest"]
                ));
            }
            if c["texts"].as_u64() > Some(0) {
                let common: Vec<String> = c["common_texts"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|p| format!("{} {}", p[0].as_str().unwrap_or(""), p[1]))
                    .collect();
                parts.push(format!("{} texts ({})", c["texts"], common.join(", ")));
            }
        }
        if c["empty"].as_u64() > Some(0) {
            parts.push(format!("{} empty", c["empty"]));
        }
        out.push(format!(
            "  {}: {}",
            c["name"].as_str().unwrap_or(""),
            parts.join("; ")
        ));
    }
    for n in r["notes"].as_array().into_iter().flatten() {
        out.push(format!("Note: {}", n.as_str().unwrap_or("")));
    }
    for q in r["questions"].as_array().into_iter().flatten() {
        out.push(format!("Asked: {}", q.as_str().unwrap_or("")));
    }
    out.join("\n")
}

/// `sgu import <table> <answers.json> <out.json>`: the studio's converter (sg-core `import`), then
/// the studio's own check on what it wrote. Nothing is written unless both pass.
pub fn import(table: &str, answers: &str, out: &str) -> Result<Value, String> {
    let bytes = std::fs::read(table).map_err(|e| format!("{table}: {e}"))?;
    let (text, _) = table::decode(&bytes).map_err(|e| format!("{table}: {e}"))?;
    let a: sg_core::import::Answers = serde_json::from_str(
        &std::fs::read_to_string(answers).map_err(|e| format!("{answers}: {e}"))?,
    )
    .map_err(|e| format!("{answers}: not answers: {e}"))?;
    let src = sg_core::import::to_source(&text, &a).map_err(|e| format!("{table}: {e}"))?;
    let tmp = format!("{out}.checking.json");
    std::fs::write(
        &tmp,
        serde_json::to_string(&src).map_err(|e| e.to_string())?,
    )
    .map_err(|e| format!("{tmp}: {e}"))?;
    let r = crate::check::check(std::slice::from_ref(&tmp));
    if r["ok"] != json!(true) {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!(
            "nothing was written: the studio would refuse it.\n{}",
            crate::check::words(&r)
        ));
    }
    std::fs::rename(&tmp, out).map_err(|e| format!("{out}: {e}"))?;
    Ok(r)
}
