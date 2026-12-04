//! `sg mcp <batch.json> [--bench http://127.0.0.1:8841]`: our own
//! MCP server over stdio. It loads the batch's sources and plans as the CLI, then serves an agent
//! as `Mcp`, so the policy table decides what the agent may run. With `--bench`, it joins the
//! live link: it takes the shared take from the bench, replays the bench's entries in order, and
//! sends the agent's edits to the bench rather than applying them alone, so the page hears them
//! and both sides hold the same take. No network but the bench, and only http on loopback or
//! the tailnet. Newline-delimited JSON-RPC 2.0 (the MCP stdio transport).
use serde_json::{Value, json};
use sg_core::score::Disclosure;
use sg_engine::{Caller, PAUSED, Session};
use std::io::{BufRead, Read, Write};
use std::net::TcpStream;
use std::time::Duration;

const PROTOCOL: &str = "2025-06-18";

struct Bench {
    host: String,
    port: u16,
    after: u64,
    epoch: u64,
    take: Option<String>,
}

fn http(b: &Bench, method: &str, path: &str, body: Option<&Value>) -> Result<Value, String> {
    let mut s = TcpStream::connect((b.host.as_str(), b.port)).map_err(|e| format!("bench: {e}"))?;
    s.set_read_timeout(Some(Duration::from_secs(40))).ok();
    let payload = body.map(|v| v.to_string()).unwrap_or_default();
    let mut req = format!(
        "{method} {path} HTTP/1.1\r\nHost: {}:{}\r\nConnection: close\r\nX-SG-Link: 1\r\n",
        b.host, b.port
    );
    if body.is_some() {
        req += &format!(
            "Content-Type: application/json\r\nContent-Length: {}\r\n",
            payload.len()
        );
    }
    req += "\r\n";
    s.write_all(req.as_bytes())
        .and_then(|_| s.write_all(payload.as_bytes()))
        .map_err(|e| format!("bench: {e}"))?;
    let mut raw = Vec::new();
    s.read_to_end(&mut raw).map_err(|e| format!("bench: {e}"))?;
    let text = String::from_utf8_lossy(&raw);
    let (head, body) = text
        .split_once("\r\n\r\n")
        .ok_or("bench: a reply with no body")?;
    let v: Value = serde_json::from_str(body).map_err(|e| format!("bench: {e}"))?;
    if !head.starts_with("HTTP/1.0 200") && !head.starts_with("HTTP/1.1 200") {
        return Err(format!(
            "bench: {}",
            v["error"].as_str().unwrap_or("refused")
        ));
    }
    Ok(v)
}

fn parse_url(u: &str) -> Result<(String, u16), String> {
    let rest = u
        .strip_prefix("http://")
        .ok_or("--bench takes an http:// address")?;
    let hostport = rest.trim_end_matches('/');
    let (h, p) = hostport.rsplit_once(':').ok_or("--bench needs a port")?;
    // Loopback or the tailnet's 100.64.0.0/10, as an address: a name starting "100." is neither.
    let ok = h == "localhost"
        || h.parse::<std::net::Ipv4Addr>().is_ok_and(|a| {
            let o = a.octets();
            a.is_loopback() || (o[0] == 100 && (64..128).contains(&o[1]))
        });
    if !ok {
        return Err("--bench is loopback or the tailnet (100.64.0.0/10) only".into());
    }
    Ok((h.to_string(), p.parse().map_err(|_| "bad port")?))
}

/// The page's Values hidden, as the bench last heard it. A bench that does not say is refused,
/// so an agent never runs open by default.
fn hide(s: &mut Session, reply: &Value) -> Result<(), String> {
    let on = reply["hidden"]
        .as_bool()
        .ok_or("bench: it does not say whether values are hidden; update it")?;
    s.set_disclosure(if on {
        Disclosure::Blind
    } else {
        Disclosure::Open
    });
    Ok(())
}

/// Joins the link as the CLI (before the agent is served): the shared take is set from the
/// base, and every entry so far is replayed.
fn join(s: &mut Session, b: &mut Bench) -> Result<(), String> {
    let st = http(b, "GET", "/link/state", None)?;
    let base = &st["base"];
    if base.is_null() {
        return Err("bench: no take is shared yet; open it in the page and press Share".into());
    }
    let take = base["take"].as_str().ok_or("bench: base without a take")?;
    let mut plan = base["plan"].clone();
    plan["kind"] = json!("take/1");
    s.run("plan.set", &json!({"name": take, "plan": plan}))
        .map_err(|e| format!("the shared take: {e}"))?;
    b.take = Some(take.to_string());
    hide(s, &st)?;
    b.epoch = st["epoch"].as_u64().unwrap_or(0);
    b.after = 0;
    Ok(())
}

/// Applies every entry after the last one seen. Returns the result for `want` (a seq), if it
/// came by.
fn pull(
    s: &mut Session,
    b: &mut Bench,
    wait: f64,
    want: Option<u64>,
) -> Result<Option<Value>, String> {
    let v = http(
        b,
        "GET",
        &format!("/link/log?after={}&wait={wait}", b.after),
        None,
    )?;
    if v["epoch"].as_u64() != Some(b.epoch) {
        return Err("bench: the page shared a new take; restart sg mcp to join it".into());
    }
    hide(s, &v)?;
    let mut mine = None;
    for e in v["entries"].as_array().map(Vec::as_slice).unwrap_or(&[]) {
        let seq = e["seq"].as_u64().unwrap_or(0);
        b.after = b.after.max(seq);
        if e["kind"] == "stop" {
            if want == Some(seq) {
                mine = Some(json!({"stopped": true, "seq": seq}));
            }
            continue;
        }
        let r = s.apply_relayed(e);
        if want == Some(seq) {
            mine = Some(match r {
                Ok(v) => json!({"ok": v, "seq": seq}),
                Err(err) => json!({"error": err, "seq": seq}),
            });
        }
    }
    Ok(mine)
}

/// Sends an entry, then pulls until it comes back applied (in the bench's order).
fn relay(s: &mut Session, b: &mut Bench, mut entry: Value) -> Result<Value, String> {
    entry["by"] = json!("agent");
    let r = http(b, "POST", "/link/append", Some(&entry))?;
    let seq = r["seq"].as_u64().ok_or("bench: no seq")?;
    for _ in 0..8 {
        if let Some(v) = pull(s, b, 5.0, Some(seq))? {
            return Ok(v);
        }
    }
    Err("bench: the entry did not come back".into())
}

fn tools() -> Value {
    json!([
        {"name": "commands", "description": "The workbench commands this agent may run, with parameters.",
         "inputSchema": {"type": "object", "properties": {}}},
        {"name": "run", "description": "Run one reviewed read command (plan.get, score.build, score.describe, take.log, eda.views, ...). Edits go through take_op.",
         "inputSchema": {"type": "object", "properties": {"command": {"type": "string"}, "params": {"type": "object"}}, "required": ["command"]}},
        {"name": "take_op", "description": "Edit a take by path: ops [{op: replace|add|remove, path: \"/tracks/@id/strip/level\", value}] from rev. All or none; refused unless rev is current and the result builds. Recorded as by agent; with the live link, the page hears it.",
         "inputSchema": {"type": "object", "properties": {"take": {"type": "string"}, "rev": {"type": "integer"}, "ops": {"type": "array"}}, "required": ["take", "rev", "ops"]}},
        {"name": "take_undo", "description": "Undo the agent's latest op on a take.",
         "inputSchema": {"type": "object", "properties": {"take": {"type": "string"}, "rev": {"type": "integer"}}, "required": ["take", "rev"]}},
        {"name": "stop_all", "description": "Stop all sound in the page now (the panic button).",
         "inputSchema": {"type": "object", "properties": {}}}
    ])
}

/// One tool call. The page's setting is read before and after it, so a reply made while values
/// were shown is not sent once they are hidden. `stop_all` and `commands` always work: neither
/// reads the data.
fn call(s: &mut Session, b: &mut Option<Bench>, name: &str, args: &Value) -> Result<Value, String> {
    let open = matches!(name, "stop_all" | "commands");
    // Catching up with the bench first; for stop_all and commands a failure there must not stop
    // them (stop is the panic button).
    if let Some(bb) = b.as_mut() {
        let caught_up = pull(s, bb, 0.0, None);
        if !open {
            caught_up?;
        }
    }
    if s.paused() && !open {
        return Err(PAUSED.into());
    }
    let r = run_tool(s, b, name, args);
    if open {
        return r;
    }
    if let Some(bb) = b.as_mut() {
        pull(s, bb, 0.0, None)?;
    }
    if s.paused() {
        return Err(PAUSED.into());
    }
    r
}

fn run_tool(
    s: &mut Session,
    b: &mut Option<Bench>,
    name: &str,
    args: &Value,
) -> Result<Value, String> {
    let err = |e: sg_core::Error| serde_json::to_string(&e).unwrap_or_default();
    match name {
        "commands" => s.run("commands", &json!({})).map_err(err),
        "run" => {
            let c = args["command"].as_str().unwrap_or("");
            if c == "take.op" || c == "take.undo" {
                return Err("edits go through take_op and take_undo".into());
            }
            s.run(c, args.get("params").unwrap_or(&json!({})))
                .map_err(err)
        }
        "take_op" | "take_undo" => {
            let undo = name == "take_undo";
            match b.as_mut() {
                Some(bb) => {
                    let mut e = json!({"kind": if undo { "undo" } else { "op" },
                                       "take": args["take"], "rev": args["rev"]});
                    if !undo {
                        e["ops"] = args["ops"].clone();
                    }
                    let r = relay(s, bb, e)?;
                    match r.get("error") {
                        Some(x) => Err(x.to_string()),
                        None => Ok(r),
                    }
                }
                None => {
                    let id = if undo { "take.undo" } else { "take.op" };
                    s.run(id, args).map_err(err)
                }
            }
        }
        "stop_all" => match b.as_mut() {
            Some(bb) => relay(s, bb, json!({"kind": "stop"})),
            None => Ok(json!({"stopped": false, "why": "no live link: nothing is playing here"})),
        },
        _ => Err(format!("no tool {name}")),
    }
}

pub fn serve(mut s: Session, bench: Option<&str>) -> Result<(), String> {
    let mut b = match bench {
        Some(u) => {
            let (host, port) = parse_url(u)?;
            let mut bb = Bench {
                host,
                port,
                after: 0,
                epoch: 0,
                take: None,
            };
            join(&mut s, &mut bb)?;
            pull(&mut s, &mut bb, 0.0, None)?;
            Some(bb)
        }
        None => None,
    };
    let mut s = s.into_caller(Caller::Mcp);
    eprintln!(
        "sg mcp: serving on stdio{}",
        b.as_ref()
            .and_then(|x| x.take.as_ref())
            .map(|t| format!(", linked to the bench's take {t}"))
            .unwrap_or_default()
    );
    let stdin = std::io::stdin();
    let mut out = std::io::stdout();
    for line in stdin.lock().lines() {
        let line = line.map_err(|e| e.to_string())?;
        if line.trim().is_empty() {
            continue;
        }
        let req: Value = match serde_json::from_str(&line) {
            Ok(v) => v,
            Err(e) => {
                let r = json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32700, "message": e.to_string()}});
                writeln!(out, "{r}")
                    .and_then(|_| out.flush())
                    .map_err(|e| e.to_string())?;
                continue;
            }
        };
        let Some(id) = req.get("id").cloned() else {
            continue; // a notification
        };
        let m = req["method"].as_str().unwrap_or("");
        let result = match m {
            "initialize" => Ok(json!({
                "protocolVersion": req["params"]["protocolVersion"].as_str().unwrap_or(PROTOCOL),
                "capabilities": {"tools": {}},
                "serverInfo": {"name": "sonification-gis", "version": env!("CARGO_PKG_VERSION")},
                "instructions": "Edit takes with take_op (small ops, from the current rev, read with run take.log or plan.get). Times are steps and beats. stop_all stops the page's sound."
            })),
            "ping" => Ok(json!({})),
            "tools/list" => Ok(json!({"tools": tools()})),
            "tools/call" => {
                let p = &req["params"];
                let name = p["name"].as_str().unwrap_or("");
                let r = call(
                    &mut s,
                    &mut b,
                    name,
                    p.get("arguments").unwrap_or(&json!({})),
                );
                Ok(match r {
                    Ok(v) => {
                        json!({"content": [{"type": "text", "text": v.to_string()}], "isError": false})
                    }
                    Err(e) => json!({"content": [{"type": "text", "text": e}], "isError": true}),
                })
            }
            _ => Err(json!({"code": -32601, "message": format!("no method {m}")})),
        };
        let r = match result {
            Ok(v) => json!({"jsonrpc": "2.0", "id": id, "result": v}),
            Err(e) => json!({"jsonrpc": "2.0", "id": id, "error": e}),
        };
        writeln!(out, "{r}")
            .and_then(|_| out.flush())
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}
