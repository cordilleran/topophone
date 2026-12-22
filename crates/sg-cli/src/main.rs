//! `sg`: the workbench's native surface. Every command goes through one `Session` (sg-engine),
//! as the page's does, so the CLI and the page cannot disagree.
//!
//!   sg batch <batch.json> <outdir>   read sources, run commands, write each result and the project
//!   sg replay <batch.json> <log.json> <outdir>   replay an edit log on the batch's take; write the take and score
//!   sg commands [--caller cli|mcp]   the commands a caller may run, with parameters (MCP preview)
//!   sg run <command> [--params JSON | --params-file F]   one command on an empty session
//!   sg shape <data> <stations.json> <plan.json> <outdir>   the spike's outputs, through the Session
//!   sg q1 <data>                     per-station count, sum and max of snw (spike Q1)
//!   sg mcp <batch.json> [--bench http://127.0.0.1:8841]   the MCP server on stdio
use sg_cli::io;
mod mcp;

use serde_json::{Value, json};
use sg_core::plan::Plan;
use sg_core::snow_course;
use sg_engine::{Caller, Session};
use sg_score::pieces::snow_course::Output;
use std::{env, fs, path::Path, process::ExitCode};

fn q1(path: &str) -> Result<(), String> {
    let d = io::read(path)?;
    let rows: Vec<_> = d
        .snw
        .iter()
        .enumerate()
        .map(|(i, v)| {
            let ok: Vec<f64> = v.iter().filter(|x| x.is_finite() && d.fill.is_none_or(|f| **x != f)).map(|x| *x as f64).collect();
            json!({"index": i, "n": ok.len(), "sum": ok.iter().sum::<f64>(), "max": ok.iter().copied().reduce(f64::max)})
        })
        .collect();
    println!(
        "{}",
        serde_json::to_string(
            &json!({"fill": d.fill, "units": d.units, "calendar": d.calendar, "stations": rows})
        )
        .unwrap()
    );
    Ok(())
}

fn add_source(
    s: &mut Session,
    id: &str,
    path: &str,
    vars: &[String],
    sidecar: Option<&str>,
) -> Result<Value, String> {
    let (desc, arrays) = if path.ends_with(".json") {
        io::read_json_source(path)?
    } else {
        let sites = match sidecar {
            Some(p) => io::sites(p)?,
            None => vec![],
        };
        io::read_multidim(path, id, vars, sites)?
    };
    s.add_source(&json!({ "source": desc }), arrays)
        .map_err(|e| e.to_string())
}

/// A spike plan file (no kind, no source) as a project plan on `source`.
fn spike_plan(path: &str, source: &str) -> Result<Value, String> {
    let mut p: snow_course::Plan =
        serde_json::from_str(&fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?)
            .map_err(|e| format!("plan: {e}"))?;
    p.source = Some(source.into());
    serde_json::to_value(Plan::SnowCourse(p)).map_err(|e| e.to_string())
}

fn shape(data: &str, stations: &str, plan: &str, out: &str) -> Result<(), String> {
    let mut s = Session::new(Caller::Cli);
    add_source(
        &mut s,
        "canswe",
        data,
        &["time".into(), "snw".into()],
        Some(stations),
    )?;
    s.run(
        "plan.set",
        &json!({"name": "plan", "plan": spike_plan(plan, "canswe")?}),
    )
    .map_err(|e| e.to_string())?;
    let o = s.export_v2("plan").map_err(|e| e.to_string())?;
    write_spike(&o, out)
}

/// Replaces `{"$file": "x.json", "$merge": {...}}` with the file's JSON, keys merged over it.
fn expand(v: &mut Value, dir: &Path) -> Result<(), String> {
    if let Some(f) = v.get("$file").and_then(Value::as_str) {
        let path = dir.join(f);
        let mut x: Value = serde_json::from_str(
            &fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?,
        )
        .map_err(|e| format!("{}: {e}", path.display()))?;
        if let (Some(m), Some(over)) = (
            x.as_object_mut(),
            v.get("$merge").and_then(Value::as_object),
        ) {
            for (k, val) in over {
                m.insert(k.clone(), val.clone());
            }
        }
        *v = x;
        return Ok(());
    }
    match v {
        Value::Array(a) => a.iter_mut().try_for_each(|x| expand(x, dir)),
        Value::Object(m) => m.values_mut().try_for_each(|x| expand(x, dir)),
        _ => Ok(()),
    }
}

fn batch(file: &str, out: &str) -> Result<(), String> {
    setup(file, Some(Path::new(out))).map(|_| ())
}

/// Reads a batch's sources and runs its commands; writes each result, the project and the
/// datacat ledger to `out` when given. The MCP server uses it without `out`.
fn setup(file: &str, out: Option<&Path>) -> Result<Session, String> {
    let dir = Path::new(file).parent().unwrap_or(Path::new("."));
    let mut b: Value =
        serde_json::from_str(&fs::read_to_string(file).map_err(|e| format!("{file}: {e}"))?)
            .map_err(|e| format!("{file}: {e}"))?;
    expand(&mut b, dir)?;
    if let Some(o) = out {
        fs::create_dir_all(o).map_err(|e| e.to_string())?;
    }
    let mut s = Session::new(Caller::Cli);
    let mut ledger = String::new();
    for src in b["sources"].as_array().map(Vec::as_slice).unwrap_or(&[]) {
        let id = src["id"].as_str().ok_or("a source needs an id")?;
        let path = dir.join(src["path"].as_str().ok_or("a source needs a path")?);
        let vars: Vec<String> = src["variables"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default();
        let side = src["sites"]
            .as_str()
            .map(|p| dir.join(p).to_string_lossy().into_owned());
        let r = add_source(&mut s, id, &path.to_string_lossy(), &vars, side.as_deref())
            .map_err(|e| format!("source {id}: {e}"))?;
        ledger += r["datacat"].as_str().unwrap_or("");
        ledger += "\n";
    }
    for (k, c) in b["commands"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or(&[])
        .iter()
        .enumerate()
    {
        let id = c["id"].as_str().ok_or("a command needs an id")?;
        let r = s
            .run(id, c.get("params").unwrap_or(&Value::Null))
            .map_err(|e| format!("command {k} ({id}): {e}"))?;
        let name = c["out"]
            .as_str()
            .map_or_else(|| format!("{k:02}-{id}.json"), String::from);
        // A plain file name only: a batch file never writes outside its output folder.
        if name.is_empty() || name.contains(['/', '\\']) || name.starts_with('.') {
            return Err(format!(
                "command {k} ({id}): out must be a plain file name, not {name:?}"
            ));
        }
        if let Some(o) = out {
            fs::write(o.join(&name), serde_json::to_string(&r).unwrap())
                .map_err(|e| e.to_string())?;
        }
    }
    let Some(out) = out else {
        return Ok(s);
    };
    let p = s
        .run("project.save", &json!({}))
        .map_err(|e| e.to_string())?;
    fs::write(
        out.join("project.json"),
        serde_json::to_string_pretty(&p).unwrap(),
    )
    .map_err(|e| e.to_string())?;
    fs::write(out.join("datacat.txt"), ledger).map_err(|e| e.to_string())?;
    eprintln!(
        "sg batch: {} sources, {} commands -> {}",
        s.project().sources.len(),
        b["commands"].as_array().map_or(0, Vec::len),
        out.display()
    );
    Ok(s)
}

/// Replays an edit log on a batch's take and writes the take (`plan.json`) and its score
/// (`score.json`) as the engine returns them, for a byte comparison with the page.
fn replay(file: &str, log: &str, out: &str) -> Result<(), String> {
    let mut s = setup(file, None)?;
    let f: Value =
        serde_json::from_str(&fs::read_to_string(log).map_err(|e| format!("{log}: {e}"))?)
            .map_err(|e| format!("{log}: {e}"))?;
    let r = s.replay(&f).map_err(|e| e.to_string())?;
    let name = r["take"].as_str().unwrap_or_default().to_string();
    let o = Path::new(out);
    fs::create_dir_all(o).map_err(|e| e.to_string())?;
    let w = |n: &str, v: Value| fs::write(o.join(n), v.to_string()).map_err(|e| e.to_string());
    w(
        "plan.json",
        s.run("plan.get", &json!({"name": name}))
            .map_err(|e| e.to_string())?,
    )?;
    w(
        "score.json",
        s.run("score.build", &json!({"plan": name}))
            .map_err(|e| e.to_string())?,
    )?;
    eprintln!("sg replay: {} entries on {name} -> {out}", r["entries"]);
    Ok(())
}

fn commands(caller: &str) -> Result<(), String> {
    let c = match caller {
        "cli" => Caller::Cli,
        "mcp" => Caller::Mcp,
        other => return Err(format!("no caller {other}: cli or mcp")),
    };
    let v = Session::new(c)
        .run("commands", &json!({}))
        .map_err(|e| e.to_string())?;
    println!("{}", serde_json::to_string_pretty(&v).unwrap());
    Ok(())
}

fn run_one(a: &[String]) -> Result<(), String> {
    let id = a.first().ok_or("sg run <command>")?;
    let params: Value = match (a.get(1).map(String::as_str), a.get(2)) {
        (Some("--params"), Some(j)) => {
            serde_json::from_str(j).map_err(|e| format!("--params: {e}"))?
        }
        (Some("--params-file"), Some(f)) => {
            serde_json::from_str(&fs::read_to_string(f).map_err(|e| format!("{f}: {e}"))?)
                .map_err(|e| format!("{f}: {e}"))?
        }
        (None, _) => json!({}),
        _ => return Err("sg run <command> [--params JSON | --params-file F]".into()),
    };
    let v = Session::new(Caller::Cli)
        .run(id, &params)
        .map_err(|e| e.to_string())?;
    println!("{}", serde_json::to_string_pretty(&v).unwrap());
    Ok(())
}

/// Writes the spike's five files from its Output (unchanged, so the bytes match 3fc74d6).
fn write_spike(o: &Output, out: &str) -> Result<(), String> {
    let out = Path::new(out);
    fs::create_dir_all(out).map_err(|e| e.to_string())?;
    let w = |name: &str, s: String| fs::write(out.join(name), s).map_err(|e| e.to_string());
    w("score.json", serde_json::to_string(&o.score).unwrap())?;
    w("winters.json", serde_json::to_string_pretty(&serde_json::json!({
        "first_date": o.first_date.map(|d| d.to_string()), "last_date": o.last_date.map(|d| d.to_string()),
        "voices": o.voices, "medians": o.score.medians })).unwrap())?;
    let mut csv = String::from(
        "voice,name,year,apr1_swe_mm,apr1_offset_days,apr1_source,peak_swe_mm,peak_date,obs_days,ratio_to_median\n",
    );
    for (vi, v) in o.voices.iter().enumerate() {
        for w in &v.winters {
            let ratio = match (w.apr1_swe, o.score.medians[vi]) {
                (Some(s), Some(m)) if m > 0.0 => format!("{:.4}", s as f64 / m),
                _ => String::new(),
            };
            let opt = |x: Option<String>| x.unwrap_or_default();
            // RFC 4180: quote a field holding a comma, quote or newline.
            let q = |x: &str| {
                if x.contains([',', '"', '\n']) {
                    format!("\"{}\"", x.replace('"', "\"\""))
                } else {
                    x.to_string()
                }
            };
            csv += &format!(
                "{},{},{},{},{},{},{},{},{},{}\n",
                q(&v.id),
                q(&v.name),
                w.year,
                opt(w.apr1_swe.map(|x| x.to_string())),
                opt(w.apr1_offset_days.map(|x| x.to_string())),
                q(&opt(w.apr1_source.map(|k| v.stations[k as usize].clone()))),
                opt(w.peak_swe.map(|x| x.to_string())),
                opt(w.peak_date.map(|d| d.to_string())),
                w.obs_days,
                ratio
            );
        }
    }
    w("winters.csv", csv)?;
    let feats: Vec<_> = o
        .voices
        .iter()
        .zip(&o.score.voices)
        .zip(&o.score.medians)
        .map(|((v, info), med)| {
            serde_json::json!({"type": "Feature",
                "geometry": {"type": "Point", "coordinates": [info.lon, info.lat]},
                "properties": {"voice": v.id, "name": v.name, "elevation_m": info.elevation_m,
                    "median_apr1_swe_mm": med, "years_with_apr1": v.years_with_apr1,
                    "trend_mm_per_decade": v.trend_mm_per_decade, "trend_p": v.trend.map(|t| t.p),
                    "stations": v.stations.join(" then ")}})
        })
        .collect();
    w(
        "stations.geojson",
        serde_json::to_string_pretty(
            &serde_json::json!({"type": "FeatureCollection", "features": feats}),
        )
        .unwrap(),
    )?;
    eprintln!(
        "sg shape: {} to {}, {} voices, {} notes, {} texture bars -> {}",
        o.first_date.map(|d| d.to_string()).unwrap_or_default(),
        o.last_date.map(|d| d.to_string()).unwrap_or_default(),
        o.voices.len(),
        o.score.notes.len(),
        o.score.texture.len(),
        out.display()
    );
    Ok(())
}

fn main() -> ExitCode {
    let a: Vec<String> = env::args().collect();
    let r = match a.get(1).map(String::as_str) {
        Some("shape") if a.len() == 6 => shape(&a[2], &a[3], &a[4], &a[5]),
        Some("q1") if a.len() == 3 => q1(&a[2]),
        Some("batch") if a.len() == 4 => batch(&a[2], &a[3]),
        Some("replay") if a.len() == 5 => replay(&a[2], &a[3], &a[4]),
        Some("commands") => commands(if a.get(2).map(String::as_str) == Some("--caller") { a.get(3).map_or("", String::as_str) } else { "cli" }),
        Some("run") => run_one(&a[2..]),
        Some("mcp") if a.len() == 3 || (a.len() == 5 && a[3] == "--bench") => {
            setup(&a[2], None).and_then(|s| mcp::serve(s, a.get(4).map(String::as_str)))
        }
        _ => Err("usage: sg batch <batch.json> <outdir> | sg replay <batch.json> <log.json> <outdir> | sg commands [--caller cli|mcp] | sg run <command> [--params JSON] | sg shape <data> <stations.json> <plan.json> <outdir> | sg q1 <data> | sg mcp <batch.json> [--bench URL]".into()),
    };
    match r {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("sg: {e}");
            ExitCode::FAILURE
        }
    }
}
