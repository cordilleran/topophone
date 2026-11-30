//! Who may run what. A table of (caller, effect) with default Deny, and a separate `reviewed`
//! table that MCP needs as well (RustGIS's `Unreviewed => Deny`). The caller is fixed in Rust
//! when the session is made: `sg-web` is always `Web`, `sg-cli` always `Cli`. This is a
//! contract between surfaces, not a browser security boundary: in the page, the CSP, safe DOM
//! and the refusing Vega loader are the boundary.
use crate::registry::{CommandSpec, Effect};
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Caller {
    Cli,
    Web,
    Mcp,
}

pub fn effect_allowed(c: Caller, e: Effect) -> bool {
    use Caller::*;
    use Effect::*;
    match (c, e) {
        (Cli | Web, _) => true,
        (Mcp, ReadProject | ReadSource | Export) => true,
        (Mcp, MutateProject | Session) => false,
    }
}

/// Commands an agent may run over MCP: read-only, each read for what it returns. Reviewer
/// and date per row.
pub static REVIEWED: &[(&str, &str, &str)] = &[
    ("commands", "Claude", "2026-11-28"),
    ("project.save", "Claude", "2026-11-28"),
    ("history", "Claude", "2026-11-28"),
    ("source.list", "Claude", "2026-11-28"),
    ("source.profile", "Claude", "2026-11-28"),
    ("plan.get", "Claude", "2026-11-28"),
    ("score.build", "Claude", "2026-11-28"),
    ("score.describe", "Claude", "2026-11-28"),
    ("render.get", "Claude", "2026-11-28"),
    ("chart.export", "Claude", "2026-11-28"),
    (
        "eda.views",
        "Claude (read-only, stores nothing)",
        "2026-11-28",
    ),
    ("take.log", "author (agents edit takes)", "2026-11-28"),
];

/// The changes an agent may make over MCP: take ops and their undo, recorded with
/// `by: agent`. They never reach a take's shapers (its sources), and an agent undoes only an
/// agent's ops. Sources, files, settings and every other change stay closed.
pub static AGENT_EDITS: &[(&str, &str, &str)] = &[
    ("take.op", "author", "2026-11-28"),
    ("take.undo", "author", "2026-11-28"),
];

pub fn allowed(c: Caller, spec: &CommandSpec) -> bool {
    if c == Caller::Mcp && AGENT_EDITS.iter().any(|r| r.0 == spec.id) {
        return true;
    }
    if c == Caller::Mcp && (spec.mutates || !REVIEWED.iter().any(|r| r.0 == spec.id)) {
        return false;
    }
    spec.effects.iter().all(|e| effect_allowed(c, *e))
}
