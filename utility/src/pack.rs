//! `sgu pack <out.sgpack.json> --title <title> <source files>`: source files the utility made (or
//! any the studio opens) to one pack the studio's "Open your data" opens on its own, as
//! `web/pack.js` reads it: `sg-pack/1`, private, each source under the id the page would give it
//! (`own.<FNV-1a 32 of its text>.<its id>`), no takes (the studio then starts a blank take). So a
//! set of choices travels as one file, and a take made on it keeps binding when the pack is
//! reopened. Every source is checked by the engine first, as the studio would open them together.
use crate::check;
use serde_json::{Map, Value, json};
use std::path::PathBuf;

/// `web/own.js` `plain`: a source id's own part, at most 40 characters.
fn plain(s: &str) -> String {
    let p: String = s
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let p: String = p.chars().take(40).collect();
    if p.is_empty() { "source".into() } else { p }
}

pub fn pack(out: &str, title: &str, files: &[String]) -> Result<(PathBuf, Value), String> {
    if files.is_empty() {
        return Err("name at least one source file".into());
    }
    if files.len() > check::MAX_FILES {
        return Err(format!(
            "a pack holds at most {} sources; this has {}",
            check::MAX_FILES,
            files.len()
        ));
    }
    let title = title.trim();
    if title.is_empty() || title.chars().count() > 80 || title.chars().any(char::is_control) {
        return Err("a title of 1 to 80 characters, no control characters".into());
    }
    let report = check::check(files);
    if report["ok"] != json!(true) {
        return Err(format!(
            "the studio would refuse these sources together, so no pack was written:\n{}",
            check::words(&report)
        ));
    }
    let mut sources = Vec::new();
    let mut ids = Vec::new();
    let mut credits: Vec<String> = Vec::new();
    for f in files {
        let text = std::fs::read_to_string(f).map_err(|e| format!("{f}: {e}"))?;
        let mut doc: Value = serde_json::from_str(&text).map_err(|e| format!("{f}: {e}"))?;
        let own_id = doc["descriptor"]["id"]
            .as_str()
            .unwrap_or("source")
            .to_string();
        let id: String = format!("own.{}.{}", check::fnv32(&text), plain(&own_id))
            .chars()
            .take(64)
            .collect();
        if ids.contains(&id) {
            return Err(format!("{f}: the same file twice"));
        }
        doc["descriptor"]["id"] = json!(id);
        if let Some(vars) = doc["descriptor"]["variables"].as_object() {
            for v in vars.values() {
                let a = &v["attributes"];
                let (c, l) = (a["credit"].as_str(), a["licence"].as_str());
                if c.is_some() || l.is_some() {
                    let s = format!(
                        "{} ({})",
                        c.unwrap_or(&own_id),
                        l.unwrap_or("no licence given in the file")
                    );
                    if !credits.contains(&s) {
                        credits.push(s);
                    }
                }
            }
        }
        let name: String = PathBuf::from(f)
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default()
            .chars()
            .take(120)
            .collect();
        sources.push(json!({"name": name, "source": doc}));
        ids.push(id);
    }
    let mut sorted = ids.clone();
    sorted.sort();
    let pack_id = format!("own.{}", check::fnv32(&sorted.join(" ")));
    let mut doc = Map::new();
    doc.insert("schema".into(), json!("sg-pack/1"));
    doc.insert("id".into(), json!(pack_id));
    doc.insert("title".into(), json!(title));
    doc.insert("private".into(), json!(true));
    doc.insert(
        "made_with".into(),
        json!(format!("sgu {}", env!("CARGO_PKG_VERSION"))),
    );
    let credit = credits.join("; ");
    if !credit.is_empty() {
        doc.insert(
            "credit".into(),
            json!(credit.chars().take(1000).collect::<String>()),
        );
    }
    doc.insert("sources".into(), Value::Array(sources));
    doc.insert("takes".into(), json!([]));
    let p = PathBuf::from(out);
    std::fs::write(&p, serde_json::to_string(&Value::Object(doc)).unwrap())
        .map_err(|e| format!("{out}: {e}"))?;
    Ok((p, json!({"id": pack_id, "sources": ids, "check": report})))
}
