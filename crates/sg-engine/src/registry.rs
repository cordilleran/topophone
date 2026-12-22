//! The command registry: every command any surface can call, its parameters, effects and
//! whether it changes the project (RustGIS's `CommandSpec` pattern, written from its
//! review). Parameters are checked here, so every surface gets the same refusal.
use serde::Serialize;
use serde_json::Value;
use sg_core::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Effect {
    /// Reads the project.
    ReadProject,
    /// Changes the project (undo and history record it).
    MutateProject,
    /// Reads arrays a surface handed in.
    ReadSource,
    /// Returns bytes or JSON for the surface to write.
    Export,
    /// Changes session state that is not the project (disclosure).
    Session,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Kind {
    Str,
    /// A project id: 1 to 64 letters, digits, `_`, `-`, `.`.
    Id,
    Int {
        min: i64,
        max: i64,
    },
    Num {
        min: f64,
        max: f64,
    },
    Bool,
    Enum {
        values: &'static [&'static str],
    },
    /// A typed JSON body, checked by its own type (unknown keys refused at any depth).
    Body,
    /// A list of typed JSON bodies (take ops).
    List,
    /// A whole file's text (a table), up to the page's 80 MB cap.
    Text,
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct ParamSpec {
    pub name: &'static str,
    pub kind: Kind,
    pub required: bool,
    pub doc: &'static str,
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct CommandSpec {
    pub id: &'static str,
    pub summary: &'static str,
    pub params: &'static [ParamSpec],
    pub effects: &'static [Effect],
    pub mutates: bool,
}

const fn p(name: &'static str, kind: Kind, required: bool, doc: &'static str) -> ParamSpec {
    ParamSpec {
        name,
        kind,
        required,
        doc,
    }
}
const ID: Kind = Kind::Id;
const BODY: Kind = Kind::Body;
const REV: Kind = Kind::Int {
    min: 0,
    max: 1_000_000_000,
};
use Effect::*;

pub static COMMANDS: &[CommandSpec] = &[
    CommandSpec {
        id: "commands",
        summary: "List the commands this caller may run, with their parameters.",
        params: &[],
        effects: &[ReadProject],
        mutates: false,
    },
    CommandSpec {
        id: "project.new",
        summary: "Start an empty project (undo can bring the last one back).",
        params: &[p("name", Kind::Str, true, "a name for people")],
        effects: &[MutateProject],
        mutates: true,
    },
    CommandSpec {
        id: "project.load",
        summary: "Load a project file. Sources stay unattached until a surface adds the same arrays again.",
        params: &[p("project", BODY, true, "an sgw-project/1 object")],
        effects: &[MutateProject],
        mutates: true,
    },
    CommandSpec {
        id: "project.save",
        summary: "The project as sgw-project/1 JSON, for the surface to write.",
        params: &[],
        effects: &[ReadProject, Export],
        mutates: false,
    },
    CommandSpec {
        id: "undo",
        summary: "Put back the project as it was before the last change.",
        params: &[],
        effects: &[MutateProject],
        mutates: false,
    },
    CommandSpec {
        id: "history",
        summary: "The audit trail of changes this session (arrays by hash only).",
        params: &[],
        effects: &[ReadProject],
        mutates: false,
    },
    CommandSpec {
        id: "session.disclosure",
        summary: "Open: words carry values. Blind (values hidden): structure only, for marking by ear.",
        params: &[p(
            "mode",
            Kind::Enum {
                values: &["open", "blind"],
            },
            true,
            "open or blind",
        )],
        effects: &[Session],
        mutates: false,
    },
    CommandSpec {
        id: "source.add",
        summary: "Add a source: its descriptor here, its arrays through the surface's typed channel. Returns coverage and a datacat line.",
        params: &[p("source", BODY, true, "a source descriptor")],
        effects: &[MutateProject, ReadSource],
        mutates: true,
    },
    CommandSpec {
        id: "source.make",
        summary: "Make a series by hand (typed points, eased between) or by one of the Brewer's seeded models (uniform, normal, skewed, bimodal, random_walk, seasonal, trend, spikes; 0 to 1), on another source's time axis. It is added as a source of its own, marked made; no data source is changed.",
        params: &[p(
            "recipe",
            BODY,
            true,
            "{id, name?, like, time?, points: [[time, value]], ease?} or {id, name?, like, time?, model, seed}",
        )],
        effects: &[MutateProject, ReadSource],
        mutates: true,
    },
    CommandSpec {
        id: "take.made",
        summary: "Every made part of a take: drawn faders and pace, faders bound to made series, made series and what reads them. Data only (score.build with plain) leaves these out.",
        params: &[p("take", ID, true, "the take's plan name")],
        effects: &[ReadProject],
        mutates: false,
    },
    CommandSpec {
        id: "source.remove",
        summary: "Remove a source no plan or chart uses.",
        params: &[p("id", ID, true, "source id")],
        effects: &[MutateProject],
        mutates: true,
    },
    CommandSpec {
        id: "source.list",
        summary: "Sources, attached or not.",
        params: &[],
        effects: &[ReadProject],
        mutates: false,
    },
    CommandSpec {
        id: "source.profile",
        summary: "Per site: values, gaps, range and units, and observed steps per year.",
        params: &[
            p("id", ID, true, "source id"),
            p("variable", ID, true, "a [site, time] variable"),
        ],
        effects: &[ReadProject, ReadSource],
        mutates: false,
    },
    CommandSpec {
        id: "plan.set",
        summary: "Set a named plan (tagged by piece kind); it is checked before it is stored.",
        params: &[
            p("name", ID, true, "plan name"),
            p(
                "plan",
                BODY,
                true,
                "a plan with kind snow_course/1, daily_series/1 or take/1",
            ),
        ],
        effects: &[MutateProject],
        mutates: true,
    },
    CommandSpec {
        id: "plan.get",
        summary: "A named plan.",
        params: &[p("name", ID, true, "plan name")],
        effects: &[ReadProject],
        mutates: false,
    },
    CommandSpec {
        id: "take.op",
        summary: "Edit a take by path (replace, add, remove; `/tracks/@id/...` names a track by id). All or none; refused unless `rev` is the take's rev and the result builds. Recorded with who made it.",
        params: &[
            p("take", ID, true, "the take's plan name"),
            p("rev", REV, true, "the rev you edited from"),
            p(
                "ops",
                Kind::List,
                true,
                "1 to 64 ops: {op: replace|add|remove, path, value}",
            ),
        ],
        effects: &[MutateProject],
        mutates: true,
    },
    CommandSpec {
        id: "take.undo",
        summary: "Reverse the take's latest op that is not yet undone (an agent: the latest agent op). Recorded as an op.",
        params: &[
            p("take", ID, true, "the take's plan name"),
            p("rev", REV, true, "the rev you undo from"),
        ],
        effects: &[MutateProject],
        mutates: true,
    },
    CommandSpec {
        id: "take.log",
        summary: "A take's rev and its op log (who made each change, and what reverses it).",
        params: &[
            p("take", ID, true, "the take's plan name"),
            p("after", REV, false, "only entries after this rev"),
        ],
        effects: &[ReadProject],
        mutates: false,
    },
    CommandSpec {
        id: "take.export",
        summary: "A take's edit log file (sg-edit-log/1): its name and id, the hash of the take as it was before the first entry, the engine version and every entry whole, for a replay to rebuild the same bytes.",
        params: &[p("take", ID, true, "the take's plan name")],
        effects: &[ReadProject],
        mutates: false,
    },
    CommandSpec {
        id: "take.blank",
        summary: "A blank take over sources in the project: every [site, time] field on one calendar (the shortest bucket the sources and the step limit allow, or the step and window asked for), no tracks, no layers. Gives {take, steps, spacing_days, choices}. Stores nothing.",
        params: &[
            p("sources", Kind::List, true, "1 to 16 sources: {id}"),
            p(
                "by",
                ID,
                false,
                "day, week, month or year; left out, the engine chooses",
            ),
            p(
                "from",
                ID,
                false,
                "YYYY-MM-DD; left out, the first date of any source",
            ),
            p(
                "to",
                ID,
                false,
                "YYYY-MM-DD; left out, the last date of any source",
            ),
        ],
        effects: &[ReadProject, ReadSource],
        mutates: false,
    },
    CommandSpec {
        id: "take.sources",
        summary: "The sources a take plays, each by id and a hash of its values and their meaning (`m1:`), for a saved take to carry. A take carrying them opens only on the same values with the same dates, units, places and flags.",
        params: &[p("name", Kind::Id, true, "the take")],
        effects: &[ReadProject],
        mutates: false,
    },
    CommandSpec {
        id: "table.read",
        summary: "What the reader sees in a CSV or TSV table's text: delimiter, decimal mark, header, each column's profile, notes and the questions the table cannot answer; with values shown, the first rows and each column's numbers. Nothing is kept.",
        params: &[
            p("text", Kind::Text, true, "the table's text"),
            p(
                "delimiter",
                Kind::Enum {
                    values: &[",", "\t", ";"],
                },
                false,
                "comma, tab or semicolon; left out, read from the table",
            ),
            p(
                "decimal",
                Kind::Enum {
                    values: &["point", "comma"],
                },
                false,
                "the decimal mark, when the table cannot say",
            ),
        ],
        effects: &[ReadSource],
        mutates: false,
    },
    CommandSpec {
        id: "table.source",
        summary: "A long table and the answers about it to an sg-source-json/2 source: time, place, values, texts and flags as answered; refused in words naming the row, line and column. Nothing is kept: the surface opens what it returns.",
        params: &[
            p("text", Kind::Text, true, "the table's text"),
            p(
                "answers",
                Kind::Body,
                true,
                "the answers (sg-core import::Answers)",
            ),
        ],
        effects: &[ReadSource, Export],
        mutates: false,
    },
    CommandSpec {
        id: "take.fields",
        summary: "One field of a take (a layer, a derived or a source field) over the steps it plays, per voice; with no field, the list of fields. Refused while values are hidden.",
        params: &[
            p("take", ID, true, "the take's plan name"),
            p(
                "field",
                ID,
                false,
                "the field: a layer id, a derive id or <shaper>.<field>; none lists every field",
            ),
        ],
        effects: &[ReadProject, ReadSource],
        mutates: false,
    },
    CommandSpec {
        id: "field.describe",
        summary: "What a field of a take means: its units, what a larger number means, how it was made and the statistic it holds, from the take's layers, derive steps and shapers and the sources' own descriptors. Allowed while values are hidden (the fit is then left out).",
        params: &[
            p("take", ID, true, "the take's plan name"),
            p(
                "field",
                ID,
                false,
                "one field: a layer id, a derive id or <shaper>.<field>",
            ),
            p(
                "fields",
                Kind::List,
                false,
                "several fields at once, each {field}, in place of field",
            ),
        ],
        effects: &[ReadProject, ReadSource],
        mutates: false,
    },
    CommandSpec {
        id: "plan.lift",
        summary: "Write a piece plan as a take (take/1) under a new name; the piece plan stays.",
        params: &[
            p("name", ID, true, "the piece plan to lift"),
            p("as", ID, true, "the take's plan name"),
        ],
        effects: &[ReadProject, MutateProject],
        mutates: true,
    },
    CommandSpec {
        id: "score.build",
        summary: "Build the plan's score (sg-score/3, or sg-score/5 for a take) and its cast check; with plain, a take's Data only score (its made parts left out, see take.made).",
        params: &[
            p("plan", ID, true, "plan name"),
            p(
                "plain",
                Kind::Bool,
                false,
                "a take with its made parts left out (Data only)",
            ),
        ],
        effects: &[ReadProject, ReadSource],
        mutates: false,
    },
    CommandSpec {
        id: "eda.views",
        summary: "The Intake/EDA views of a source variable (coverage, status, spread) and, with a plan, its series and before/after over the plan's window. Read-only: nothing is stored.",
        params: &[
            p("source", ID, true, "source id"),
            p("variable", ID, true, "the value variable"),
            p(
                "plan",
                ID,
                false,
                "a plan on this source, for the windowed views",
            ),
            p(
                "year_start_month",
                Kind::Int { min: 1, max: 12 },
                false,
                "first month of the year the coverage counts by (10: water year)",
            ),
        ],
        effects: &[ReadProject, ReadSource, Export],
        mutates: false,
    },
    CommandSpec {
        id: "score.describe",
        summary: "The words for one bar, honouring the disclosure mode.",
        params: &[
            p("plan", ID, true, "plan name"),
            p(
                "bar",
                Kind::Int {
                    min: 0,
                    max: 100_000,
                },
                true,
                "bar index",
            ),
        ],
        effects: &[ReadProject, ReadSource],
        mutates: false,
    },
    CommandSpec {
        id: "score.events",
        summary: "What starts in a time window: the transport's look-ahead.",
        params: &[
            p("plan", ID, true, "plan name"),
            p("t0", Kind::Num { min: 0.0, max: 1e6 }, true, "seconds"),
            p("t1", Kind::Num { min: 0.0, max: 1e6 }, true, "seconds"),
        ],
        effects: &[ReadProject, ReadSource],
        mutates: false,
    },
    CommandSpec {
        id: "score.export_v2",
        summary: "Snow Course only: the spike's sg-score/2 output, for the spike's checks.",
        params: &[p("plan", ID, true, "plan name")],
        effects: &[ReadProject, ReadSource, Export],
        mutates: false,
    },
    CommandSpec {
        id: "render.set",
        summary: "Set the render spec (sg-render/1) both engines read.",
        params: &[p("render", BODY, true, "an sg-render/1 object")],
        effects: &[MutateProject],
        mutates: true,
    },
    CommandSpec {
        id: "render.get",
        summary: "The render spec.",
        params: &[],
        effects: &[ReadProject],
        mutates: false,
    },
    CommandSpec {
        id: "chart.set",
        summary: "Set a house chart (sg-chart/1) by id.",
        params: &[p("chart", BODY, true, "an sg-chart/1 object")],
        effects: &[MutateProject],
        mutates: true,
    },
    CommandSpec {
        id: "chart.profile",
        summary: "Add a source's intake charts: coverage first, then observed steps per site and year.",
        params: &[
            p("source", ID, true, "source id"),
            p("variable", ID, true, "a [site, time] variable"),
        ],
        effects: &[MutateProject, ReadSource],
        mutates: true,
    },
    CommandSpec {
        id: "chart.export",
        summary: "A chart as Vega-Lite with its text alternative.",
        params: &[p("id", ID, true, "chart id")],
        effects: &[ReadProject, ReadSource, Export],
        mutates: false,
    },
];

pub fn find(id: &str) -> Option<&'static CommandSpec> {
    COMMANDS.iter().find(|c| c.id == id)
}

/// Checks params against the spec: an object, no unknown keys, every required one, each the
/// right type and in bounds. Bodies are checked later by their own types.
pub fn check_params(spec: &CommandSpec, params: &Value) -> Result<(), Error> {
    let obj = match params {
        Value::Null => &serde_json::Map::new(),
        Value::Object(m) => m,
        _ => return Err(Error::new("bad_type", "", "params must be an object")),
    };
    for k in obj.keys() {
        if !spec.params.iter().any(|p| p.name == k) {
            return Err(Error::new(
                "unknown_param",
                k.clone(),
                format!("{} takes no parameter {k}", spec.id),
            ));
        }
    }
    for p in spec.params {
        let Some(v) = obj.get(p.name) else {
            if p.required {
                return Err(Error::new(
                    "missing_param",
                    p.name,
                    format!("{} needs {} ({})", spec.id, p.name, p.doc),
                ));
            }
            continue;
        };
        let bad = |want: &str| Error::new("bad_type", p.name, format!("{} must be {want}", p.name));
        match p.kind {
            Kind::Str => {
                let s = v.as_str().ok_or_else(|| bad("a string"))?;
                if s.chars().count() > 200 {
                    return Err(Error::new(
                        "out_of_bounds",
                        p.name,
                        "at most 200 characters",
                    ));
                }
            }
            Kind::Id => {
                let s = v.as_str().ok_or_else(|| bad("an id string"))?;
                sg_core::source::valid_id(p.name, s)?;
            }
            Kind::Int { min, max } => {
                let x = v.as_i64().ok_or_else(|| bad("a whole number"))?;
                if x < min || x > max {
                    return Err(Error::new(
                        "out_of_bounds",
                        p.name,
                        format!("must be {min} to {max}"),
                    ));
                }
            }
            Kind::Num { min, max } => {
                let x = v.as_f64().ok_or_else(|| bad("a number"))?;
                if !x.is_finite() || x < min || x > max {
                    return Err(Error::new(
                        "out_of_bounds",
                        p.name,
                        format!("must be {min} to {max}"),
                    ));
                }
            }
            Kind::Bool => {
                v.as_bool().ok_or_else(|| bad("true or false"))?;
            }
            Kind::Enum { values } => {
                let s = v.as_str().ok_or_else(|| bad("a string"))?;
                if !values.contains(&s) {
                    return Err(Error::new(
                        "out_of_bounds",
                        p.name,
                        format!("must be one of {}", values.join(", ")),
                    ));
                }
            }
            Kind::Body => {
                if !v.is_object() {
                    return Err(bad("an object"));
                }
            }
            Kind::Text => {
                let s = v.as_str().ok_or_else(|| bad("a string"))?;
                if s.len() > 80_000_000 {
                    return Err(Error::new("out_of_bounds", p.name, "at most 80 MB"));
                }
            }
            Kind::List => {
                if !v.as_array().is_some_and(|a| a.iter().all(Value::is_object)) {
                    return Err(bad("a list of objects"));
                }
            }
        }
    }
    Ok(())
}
