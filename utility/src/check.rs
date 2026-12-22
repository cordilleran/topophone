//! `sgu check`: opens source files as the studio's "Open your data" does, through the engine
//! itself, and reports every limit before the studio sees the file. Nothing here restates an
//! engine rule it can ask the engine for: the blank take and `plan.set` answer for steps, the 16
//! places and fields of a shaper and the 8 shapers of a take. The page's own limits, which live
//! only in JavaScript, are copied here with their source named, and `tests.rs` reads the page to
//! check the copies.
use serde_json::{Value, json};
use sg_engine::{Caller, Session};

/// `web/own.js` MAX_FILES; `web/studio.js` OWN_MAX_BYTES (80e6) per file; `web/sources.js` MAX_ELEMENTS.
pub const MAX_FILES: usize = 16;
/// `web/own.js` MAX_PACK_VALUES: values in all the files opened together.
pub const MAX_PACK_VALUES: usize = 20_000_000;
pub const MAX_BYTES: u64 = 80_000_000;
pub const MAX_VALUES: usize = 5_000_000;
/// A variable name the page and the take both accept: `web/sources.js` allows a '.', which a
/// take's field id refuses (`take.rs`), so the stricter rule is used.
pub fn plain_name(name: &str) -> bool {
    let b = name.as_bytes();
    !b.is_empty()
        && b.len() <= 64
        && b[0].is_ascii_alphabetic()
        && b.iter()
            .all(|c| c.is_ascii_alphanumeric() || *c == b'_' || *c == b'-')
        && !matches!(name, "hour" | "elapsed_hours")
}

/// FNV-1a 32 over UTF-16 code units, as `web/own.js` `fnv`: the opened source's id depends on it.
pub fn fnv32(text: &str) -> String {
    let mut h: u32 = 0x811c_9dc5;
    for u in text.encode_utf16() {
        h ^= u32::from(u);
        h = h.wrapping_mul(0x0100_0193);
    }
    format!("{h:08x}")
}

/// FNV-1a 64 over a file's bytes, read in blocks so a file of any size hashes in little memory:
/// an input's identity in a made field's `inputs` (not a security check). A folder (a Zarr store)
/// hashes each file's path within it and its bytes, in sorted order.
pub fn fnv64_file(path: &std::path::Path) -> std::io::Result<String> {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut buf = vec![0u8; 1 << 20];
    if path.is_dir() {
        let mut files = Vec::new();
        let mut todo = vec![path.to_path_buf()];
        while let Some(d) = todo.pop() {
            for e in std::fs::read_dir(&d)? {
                let e = e?;
                let p = e.path();
                // Links are not followed: a store that links back into itself would never end.
                let kind = e.file_type()?;
                if kind.is_dir() {
                    todo.push(p);
                } else if kind.is_file() {
                    files.push(p);
                }
            }
        }
        files.sort();
        for f in files {
            let rel = f
                .strip_prefix(path)
                .unwrap_or(&f)
                .to_string_lossy()
                .into_owned();
            // '/' on every system, and a 0 byte after the path, so a path never runs into bytes.
            fnv_bytes(&mut h, rel.replace('\\', "/").as_bytes());
            fnv_bytes(&mut h, &[0]);
            fnv_reader(&mut h, &f, &mut buf)?;
        }
    } else {
        fnv_reader(&mut h, path, &mut buf)?;
    }
    Ok(format!("{h:016x}"))
}

fn fnv_bytes(h: &mut u64, b: &[u8]) {
    for x in b {
        *h ^= u64::from(*x);
        *h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
}

fn fnv_reader(h: &mut u64, path: &std::path::Path, buf: &mut [u8]) -> std::io::Result<()> {
    use std::io::Read;
    let mut f = std::fs::File::open(path)?;
    loop {
        let n = f.read(buf)?;
        if n == 0 {
            break;
        }
        fnv_bytes(h, &buf[..n]);
    }
    Ok(())
}

fn plain_id(s: &str) -> String {
    let p: String = s
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .take(40)
        .collect();
    if p.is_empty() { "source".into() } else { p }
}

/// The report: what the studio will do with these files, and every problem found.
pub fn check(paths: &[String]) -> Value {
    let mut problems: Vec<String> = Vec::new();
    let mut files = Vec::new();
    let mut s = Session::new(Caller::Web);
    let mut ids = Vec::new();
    let mut all_values = 0usize;
    if paths.is_empty() {
        problems.push("no file".into());
    }
    if paths.len() > MAX_FILES {
        problems.push(format!(
            "{} files: the studio opens at most {MAX_FILES} at once",
            paths.len()
        ));
    }
    for p in paths {
        let text = match std::fs::read_to_string(p) {
            Ok(t) => t,
            Err(e) => {
                problems.push(format!("{p}: {e}"));
                continue;
            }
        };
        let bytes = text.len() as u64;
        if bytes > MAX_BYTES {
            problems.push(format!(
                "{p}: {} MB; the studio opens files up to 80 MB: fewer steps, sites or fields",
                bytes / 1_000_000
            ));
        }
        let (mut desc, arrays) = match sg_cli::io::read_json_source(p) {
            Ok(x) => x,
            Err(e) => {
                problems.push(e);
                continue;
            }
        };
        let values: usize = arrays.values().map(|a| a.len()).sum();
        if values > MAX_VALUES {
            problems.push(format!("{p}: {values} values; the studio takes {MAX_VALUES} in a file: a shorter window, a longer step, or fewer sites"));
        }
        all_values += values;
        if all_values > MAX_PACK_VALUES && all_values - values <= MAX_PACK_VALUES {
            problems.push(format!("{p}: more than {MAX_PACK_VALUES} values in all the files together; the studio opens no more: fewer files, a shorter window or a longer step"));
        }
        for name in desc.variables.keys() {
            if !plain_name(name) {
                problems.push(format!("{p}: variable {name:?}: a name is a letter, then letters, digits, '_' or '-', at most 64, and not hour or elapsed_hours"));
            }
            if let Some(base) = name.strip_suffix("_n")
                && desc.variables.contains_key(base)
            {
                problems.push(format!("{p}: variable {name:?} would clash with the count the studio makes for {base:?}"));
            }
        }
        let own = format!("own.{}.{}", fnv32(&text), plain_id(&desc.id));
        let own: String = own.chars().take(64).collect();
        desc.id = own.clone();
        desc.kind = "sg-source-json".into();
        desc.path_hint = Some(p.clone());
        let vars: Vec<String> = desc.variables.keys().cloned().collect();
        match s.add_source(&json!({"source": desc}), arrays) {
            Ok(_) => ids.push(own.clone()),
            Err(e) => problems.push(format!(
                "{p}: the engine refuses it: {} ({})",
                e.message, e.path
            )),
        }
        files.push(
            json!({"path": p, "bytes": bytes, "values": values, "id": own, "variables": vars}),
        );
    }
    let mut blank = Value::Null;
    if !ids.is_empty() && ids.len() == files.len() {
        let srcs: Vec<Value> = ids.iter().map(|i| json!({"id": i})).collect();
        match s.run("take.blank", &json!({"sources": srcs})) {
            Ok(b) => {
                let mut plan = b["take"].clone();
                plan["kind"] = json!("take/1");
                if let Err(e) = s.run("plan.set", &json!({"name": "blank", "plan": plan})) {
                    problems.push(format!(
                        "the studio could not store the blank take: {} ({})",
                        e.message, e.path
                    ));
                }
                let shapers = b["take"]["shapers"].as_array().map_or(0, Vec::len);
                blank = json!({"by": b["take"]["shapers"][0]["bucket"]["by"], "steps": b["steps"],
                    "spacing_days": b["spacing_days"], "choices": b["choices"], "shapers": shapers});
            }
            Err(e) => problems.push(format!(
                "the studio's blank take refuses these: {} ({})",
                e.message, e.path
            )),
        }
    }
    json!({"ok": problems.is_empty(), "files": files, "blank": blank, "problems": problems})
}

/// The report in words, one line each.
pub fn words(r: &Value) -> String {
    let mut out = Vec::new();
    for f in r["files"].as_array().into_iter().flatten() {
        out.push(format!(
            "{}: {} values in {} variables, {} KB",
            f["path"].as_str().unwrap_or(""),
            f["values"],
            f["variables"].as_array().map_or(0, Vec::len),
            f["bytes"].as_u64().unwrap_or(0) / 1024
        ));
    }
    if !r["blank"].is_null() {
        let b = &r["blank"];
        out.push(format!(
            "The studio opens them by {} in {} steps ({} groups); the data are about {} days apart; steps it allows: {}.",
            b["by"].as_str().unwrap_or("?"),
            b["steps"],
            b["shapers"],
            b["spacing_days"],
            b["choices"].as_array().map(|c| c.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(", ")).unwrap_or_default()
        ));
    }
    for p in r["problems"].as_array().into_iter().flatten() {
        out.push(format!("Problem: {}", p.as_str().unwrap_or("")));
    }
    out.push(if r["ok"] == json!(true) {
        "OK: the studio will open these.".into()
    } else {
        "Not OK.".into()
    });
    out.join("\n")
}
