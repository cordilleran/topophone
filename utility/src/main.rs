//! `sgu`, the data utility. `sgu check <files>` says whether the studio will open source files
//! and how; `sgu reduce <recipe.json>` makes one from a grid or a source file. `--json` prints
//! the report as JSON; `sgu table <file>` says what the studio's reader sees in a CSV or TSV.
//! Exits 1 on a problem.
use std::process::ExitCode;

fn main() -> ExitCode {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let as_json = args.iter().any(|a| a == "--json");
    args.retain(|a| a != "--json");
    let usage = "usage: sgu check <source files> [--json] | sgu reduce <recipe.json> [--json] | sgu derive <recipe.json> [--json] | sgu table <csv or tsv> [--decimal point|comma] [--json] | sgu import <table> <answers.json> <out.json> | sgu pack <out.sgpack.json> --title <title> <source files> | sgu sun --sites <file or lat,lon;lat,lon> --start <date[Thh:mm]> --end <date[Thh:mm]> --step <minutes|hour|day> --out <file> [--id <id>] [--daylength <file>] [--json]";
    match args.first().map(String::as_str) {
        Some("check") => {
            let r = sgu::check::check(&args[1..]);
            println!(
                "{}",
                if as_json {
                    serde_json::to_string_pretty(&r).unwrap_or_default()
                } else {
                    sgu::check::words(&r)
                }
            );
            if r["ok"] == serde_json::json!(true) {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            }
        }
        Some("table") => {
            let decimal = match args
                .iter()
                .position(|a| a == "--decimal")
                .map(|i| args.get(i + 1).map(String::as_str))
            {
                None => None,
                Some(Some("point")) => Some(sg_core::table::Decimal::Point),
                Some(Some("comma")) => Some(sg_core::table::Decimal::Comma),
                Some(_) => {
                    eprintln!("--decimal is point or comma");
                    return ExitCode::FAILURE;
                }
            };
            // The table is the first argument that is neither a flag nor a flag's value.
            let skip = args.iter().position(|a| a == "--decimal").map(|i| i + 1);
            let Some(path) = args
                .iter()
                .enumerate()
                .skip(1)
                .find(|(i, a)| !a.starts_with("--") && Some(*i) != skip)
                .map(|(_, a)| a)
            else {
                eprintln!("{usage}");
                return ExitCode::FAILURE;
            };
            match sgu::table::table(path, decimal) {
                Ok(r) => {
                    if as_json {
                        println!("{}", serde_json::to_string_pretty(&r).unwrap_or_default());
                    } else {
                        println!("{}", sgu::table::words(&r));
                    }
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("{e}");
                    ExitCode::FAILURE
                }
            }
        }
        Some("sun") => {
            let opt = |f: &str| {
                args.iter()
                    .position(|a| a == f)
                    .and_then(|i| args.get(i + 1))
                    .cloned()
            };
            let made = (|| -> Result<_, String> {
                let need = |f: &str| opt(f).ok_or_else(|| format!("{f} is needed\n{usage}"));
                // A mistyped flag is refused, not ignored.
                sgu::sun::check_flags(&args[1..]).map_err(|e| format!("{e}\n{usage}"))?;
                let req = sgu::sun::Request {
                    sites: sgu::sun::sites(&need("--sites")?)?,
                    start: sgu::sun::parse_time(&need("--start")?)?,
                    end: sgu::sun::parse_time(&need("--end")?)?,
                    step: sgu::sun::parse_step(&need("--step")?)?,
                    out: need("--out")?,
                    id: opt("--id").unwrap_or_else(|| "sun".into()),
                    daylength: opt("--daylength"),
                };
                sgu::sun::sun(&req)
            })();
            match made {
                Ok(reports) => {
                    // With --json, one document: the report, or an array when day length was written too.
                    if as_json {
                        let doc = if reports.len() == 1 {
                            reports[0].clone()
                        } else {
                            serde_json::json!(reports)
                        };
                        println!("{}", serde_json::to_string_pretty(&doc).unwrap_or_default());
                    }
                    for r in &reports {
                        if !as_json {
                            println!(
                                "Wrote {}\n{}",
                                r["files"][0]["path"].as_str().unwrap_or(""),
                                sgu::check::words(r)
                            );
                            for n in r["notes"].as_array().into_iter().flatten() {
                                println!("Note: {}", n.as_str().unwrap_or(""));
                            }
                        }
                    }
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("{e}");
                    ExitCode::FAILURE
                }
            }
        }
        Some("import") if args.len() == 4 => match sgu::table::import(&args[1], &args[2], &args[3])
        {
            Ok(r) => {
                println!("Wrote {}\n{}", args[3], sgu::check::words(&r));
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("{e}");
                ExitCode::FAILURE
            }
        },
        Some("derive") if args.len() == 2 => match sgu::derive::derive(&args[1]) {
            Ok((path, r)) => {
                if as_json {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(
                            &serde_json::json!({"written": path, "check": r})
                        )
                        .unwrap_or_default()
                    );
                } else {
                    println!("Wrote {}\n{}", path.display(), sgu::check::words(&r));
                }
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("{e}");
                ExitCode::FAILURE
            }
        },
        Some("reduce") if args.len() == 2 => match sgu::reduce::reduce(&args[1]) {
            Ok((path, r)) => {
                if as_json {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(
                            &serde_json::json!({"written": path, "check": r})
                        )
                        .unwrap_or_default()
                    );
                } else {
                    println!("Wrote {}\n{}", path.display(), sgu::check::words(&r));
                }
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("{e}");
                ExitCode::FAILURE
            }
        },
        Some("pack") => {
            let ti = args.iter().position(|a| a == "--title");
            let title = ti.and_then(|i| args.get(i + 1)).cloned();
            let rest: Vec<String> = args
                .iter()
                .enumerate()
                .skip(1)
                .filter(|(i, _)| Some(*i) != ti && Some(*i) != ti.map(|t| t + 1))
                .map(|(_, a)| a.clone())
                .collect();
            let (Some(title), Some((out, files))) = (title, rest.split_first()) else {
                eprintln!("{usage}");
                return ExitCode::FAILURE;
            };
            match sgu::pack::pack(out, &title, files) {
                Ok((p, r)) => {
                    if as_json {
                        println!("{}", serde_json::to_string_pretty(&r).unwrap_or_default());
                    } else {
                        println!(
                            "Wrote {} ({} sources); open it on its own with Open your data",
                            p.display(),
                            files.len()
                        );
                    }
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("{e}");
                    ExitCode::FAILURE
                }
            }
        }
        _ => {
            eprintln!("{usage}");
            ExitCode::FAILURE
        }
    }
}
