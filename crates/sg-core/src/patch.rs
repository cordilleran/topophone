//! Take ops: small edits to a take by path, the unit the op log records, undo
//! reverses, and the live link relays between the page and an agent. A path is a JSON pointer
//! (`/tracks/0/strip/level`) whose array steps may name an element by its id
//! (`/tracks/@courses/strip/level`), so an edit still finds its track after another is added.
//! Applying ops returns their inverse, with concrete indices, so undo needs no snapshot.
use crate::error::Error;
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const MAX_OPS: usize = 64;
pub const MAX_VALUE_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum Op {
    /// Change a value that exists.
    Replace {
        path: String,
        value: Value,
    },
    /// Add an object key that does not exist, or insert into an array (`-` appends).
    Add {
        path: String,
        value: Value,
    },
    Remove {
        path: String,
    },
}

impl Op {
    pub fn path(&self) -> &str {
        match self {
            Op::Replace { path, .. } | Op::Add { path, .. } | Op::Remove { path } => path,
        }
    }
}

/// Who made a change: the person at the page or the CLI, or an agent over MCP.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum By {
    Person,
    Agent,
}

/// One entry of a take's op log.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OpRecord {
    /// The take's rev after this entry.
    pub rev: u64,
    pub by: By,
    pub ops: Vec<Op>,
    /// What reverses it (concrete indices).
    pub inverse: Vec<Op>,
    /// Set when this entry is an undo: the rev it reversed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub undo_of: Option<u64>,
    /// Set on an entry once an undo has reversed it.
    #[serde(default)]
    pub undone: bool,
}

/// A take's rev and op log, kept in the project beside the plan.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TakeLog {
    pub rev: u64,
    #[serde(default)]
    pub log: Vec<OpRecord>,
}

fn bad(path: &str, why: impl Into<String>) -> Error {
    Error::invalid(format!("ops{path}"), why)
}

fn unescape(s: &str) -> String {
    s.replace("~1", "/").replace("~0", "~")
}

fn split(path: &str) -> Result<Vec<String>, Error> {
    if path.is_empty() {
        return Err(bad(
            path,
            "an op edits a part of the take, not the whole take",
        ));
    }
    if !path.starts_with('/') {
        return Err(bad(path, "a path starts with /"));
    }
    if path.len() > 512 {
        return Err(bad(path, "a path is at most 512 characters"));
    }
    Ok(path[1..].split('/').map(unescape).collect())
}

/// The index of an array step: a number below `len` (`len` itself when `end_ok`, or `-`), or
/// `@id` naming the element whose `id` equals it.
fn index(arr: &[Value], seg: &str, path: &str, end_ok: bool) -> Result<usize, Error> {
    if let Some(id) = seg.strip_prefix('@') {
        return arr
            .iter()
            .position(|v| v.get("id").and_then(Value::as_str) == Some(id))
            .ok_or_else(|| bad(path, format!("no element with id {id}")));
    }
    if seg == "-" && end_ok {
        return Ok(arr.len());
    }
    let i: usize = seg
        .parse()
        .map_err(|_| bad(path, format!("{seg} is not an index, - or @id")))?;
    if i < arr.len() || (end_ok && i == arr.len()) {
        Ok(i)
    } else {
        Err(bad(
            path,
            format!("index {i} is past the end ({})", arr.len()),
        ))
    }
}

fn esc(s: &str) -> String {
    s.replace('~', "~0").replace('/', "~1")
}

/// Walks to the parent of the last step; returns it, the last step and the concrete path of
/// the parent.
fn parent<'a>(
    root: &'a mut Value,
    segs: &[String],
    path: &str,
) -> Result<(&'a mut Value, String, String), Error> {
    let (last, head) = segs.split_last().ok_or_else(|| bad(path, "empty path"))?;
    let mut cur = root;
    let mut concrete = String::new();
    for s in head {
        cur = match cur {
            Value::Object(m) => {
                concrete.push('/');
                concrete.push_str(&esc(s));
                m.get_mut(s)
                    .ok_or_else(|| bad(path, format!("no key {s}")))?
            }
            Value::Array(a) => {
                let i = index(a, s, path, false)?;
                concrete.push_str(&format!("/{i}"));
                &mut a[i]
            }
            _ => {
                return Err(bad(
                    path,
                    format!("{s} steps into a value that has no parts"),
                ));
            }
        };
    }
    Ok((cur, last.clone(), concrete))
}

fn apply_one(root: &mut Value, op: &Op) -> Result<Op, Error> {
    let path = op.path();
    let segs = split(path)?;
    let (par, last, pc) = parent(root, &segs, path)?;
    match (op, par) {
        (Op::Replace { value, .. }, Value::Object(m)) => {
            let old = m
                .get_mut(&last)
                .ok_or_else(|| bad(path, format!("no key {last}; add it")))?;
            let prev = std::mem::replace(old, value.clone());
            Ok(Op::Replace {
                path: format!("{pc}/{}", esc(&last)),
                value: prev,
            })
        }
        (Op::Replace { value, .. }, Value::Array(a)) => {
            let i = index(a, &last, path, false)?;
            let prev = std::mem::replace(&mut a[i], value.clone());
            Ok(Op::Replace {
                path: format!("{pc}/{i}"),
                value: prev,
            })
        }
        (Op::Add { value, .. }, Value::Object(m)) => {
            if m.contains_key(&last) {
                return Err(bad(path, format!("{last} exists; replace it")));
            }
            m.insert(last.clone(), value.clone());
            Ok(Op::Remove {
                path: format!("{pc}/{}", esc(&last)),
            })
        }
        (Op::Add { value, .. }, Value::Array(a)) => {
            let i = index(a, &last, path, true)?;
            a.insert(i, value.clone());
            Ok(Op::Remove {
                path: format!("{pc}/{i}"),
            })
        }
        (Op::Remove { .. }, Value::Object(m)) => {
            let prev = m
                .remove(&last)
                .ok_or_else(|| bad(path, format!("no key {last}")))?;
            Ok(Op::Add {
                path: format!("{pc}/{}", esc(&last)),
                value: prev,
            })
        }
        (Op::Remove { .. }, Value::Array(a)) => {
            let i = index(a, &last, path, false)?;
            let prev = a.remove(i);
            Ok(Op::Add {
                path: format!("{pc}/{i}"),
                value: prev,
            })
        }
        _ => Err(bad(path, "the parent has no parts to edit")),
    }
}

/// Applies ops in order to a copy of `doc`; all or none. Returns the new document and the ops
/// that reverse them, in the order to apply.
pub fn apply(doc: &Value, ops: &[Op]) -> Result<(Value, Vec<Op>), Error> {
    if ops.is_empty() || ops.len() > MAX_OPS {
        return Err(Error::invalid("ops", format!("send 1 to {MAX_OPS} ops")));
    }
    for (i, op) in ops.iter().enumerate() {
        if let Op::Replace { value, .. } | Op::Add { value, .. } = op
            && value.to_string().len() > MAX_VALUE_BYTES
        {
            return Err(Error::invalid(
                format!("ops[{i}].value"),
                format!("at most {MAX_VALUE_BYTES} bytes"),
            ));
        }
    }
    let mut v = doc.clone();
    let inv = apply_held(&mut v, ops)?;
    Ok((v, inv))
}

/// Applies ops the engine made itself (a reversal) in place, without the limits on what a caller
/// may send: what was accepted can always be taken back.
pub fn apply_held(v: &mut Value, ops: &[Op]) -> Result<Vec<Op>, Error> {
    let mut inv = Vec::with_capacity(ops.len());
    for (i, op) in ops.iter().enumerate() {
        inv.push(apply_one(v, op).map_err(|mut e| {
            e.path = format!("ops[{i}].path: {}", e.path.trim_start_matches("ops"));
            e
        })?);
    }
    inv.reverse();
    Ok(inv)
}

/// Ops that turn `now` into `then`, at the smallest places that differ: objects by key, lists of
/// one length by element, anything else whole.
pub fn between(now: &Value, then: &Value) -> Vec<Op> {
    fn walk(now: &Value, then: &Value, path: &mut String, out: &mut Vec<Op>) {
        if now == then {
            return;
        }
        let base = path.len();
        match (now, then) {
            (Value::Object(a), Value::Object(b)) => {
                for (k, x) in a {
                    path.push('/');
                    path.push_str(&esc(k));
                    match b.get(k) {
                        Some(y) => walk(x, y, path, out),
                        None => out.push(Op::Remove { path: path.clone() }),
                    }
                    path.truncate(base);
                }
                for (k, y) in b.iter().filter(|(k, _)| !a.contains_key(*k)) {
                    out.push(Op::Add {
                        path: format!("{path}/{}", esc(k)),
                        value: y.clone(),
                    });
                }
            }
            (Value::Array(a), Value::Array(b)) if a.len() == b.len() => {
                for (i, (x, y)) in a.iter().zip(b).enumerate() {
                    path.push('/');
                    path.push_str(&i.to_string());
                    walk(x, y, path, out);
                    path.truncate(base);
                }
            }
            _ => out.push(Op::Replace {
                path: path.clone(),
                value: then.clone(),
            }),
        }
    }
    let mut out = Vec::new();
    walk(now, then, &mut String::new(), &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn ops_apply_by_index_and_id_and_reverse() {
        let doc = json!({"tracks": [{"id": "a", "strip": {"level": 1.0}}, {"id": "b", "strip": {"level": 1.0}}], "derive": []});
        let ops = vec![
            Op::Replace {
                path: "/tracks/@b/strip/level".into(),
                value: json!(0.5),
            },
            Op::Add {
                path: "/tracks/-".into(),
                value: json!({"id": "c"}),
            },
            Op::Add {
                path: "/tracks/@a/strip/mute".into(),
                value: json!(true),
            },
            Op::Remove {
                path: "/tracks/0".into(),
            },
        ];
        let (v, inv) = apply(&doc, &ops).unwrap();
        assert_eq!(v["tracks"][0]["strip"]["level"], 0.5);
        assert_eq!(v["tracks"].as_array().unwrap().len(), 2);
        let (back, _) = apply(&v, &inv).unwrap();
        assert_eq!(back, doc);
    }

    #[test]
    fn bad_ops_change_nothing_and_name_the_op() {
        let doc = json!({"tracks": [{"id": "a"}]});
        for (op, why) in [
            (
                Op::Replace {
                    path: "/tracks/@z/x".into(),
                    value: json!(1),
                },
                "no element",
            ),
            (
                Op::Replace {
                    path: "/tracks/0/x".into(),
                    value: json!(1),
                },
                "add it",
            ),
            (
                Op::Add {
                    path: "/tracks/0/id".into(),
                    value: json!("b"),
                },
                "replace it",
            ),
            (
                Op::Remove {
                    path: "/tracks/1".into(),
                },
                "past the end",
            ),
            (Op::Remove { path: "".into() }, "not the whole take"),
            (
                Op::Add {
                    path: "/tracks/0/id/x".into(),
                    value: json!(1),
                },
                "no parts",
            ),
        ] {
            let first = Op::Replace {
                path: "/tracks/0/id".into(),
                value: json!("a"),
            };
            let e = apply(&doc, &[first, op]).unwrap_err();
            assert!(e.path.starts_with("ops[1]"), "{e:?}");
            assert!(e.message.contains(why), "{why}: {e:?}");
        }
        assert!(apply(&doc, &[]).is_err());
    }
}
