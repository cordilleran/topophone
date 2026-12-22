//! The Session every surface calls: `run(id, params)` for commands, `add_source(params,
//! arrays)` for data. Policy, then parameter checks, then the command; a change pushes an undo
//! snapshot and a history record. The engine reads no file and makes no request.
use crate::policy::{Caller, allowed};
use crate::registry::{self, COMMANDS, CommandSpec};
use crate::store::{self, ArrayData, Arrays, SourceStore};
use serde::Serialize;
use serde_json::{Value, json};
use sg_core::cftime::{CivilDate, TimeAxis};
use sg_core::chart::{ChartKind, ChartSpec, DataRef};
use sg_core::error::body;
use sg_core::patch::{self, By, Op, OpRecord, TakeLog};
use sg_core::plan::Plan;
use sg_core::project::{self, Project};
use sg_core::render::RenderSpec;
use sg_core::score::{Disclosure, Score};
use sg_core::source::DType;
use sg_core::source::SourceDescriptor;
use sg_core::take::Shaper;
use sg_core::{Error, snow_course};
use sg_score::chart::{Grid, compile};
use sg_score::eda;
use sg_score::pieces::{daily_series, snow_course as sc};
use sg_score::take::shape as take_shape;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

/// What an agent is told while values are hidden.
pub const PAUSED: &str =
    "values are hidden in the page: the agent is off until they are shown again";
pub const UNDO_DEPTH: usize = 50;

#[derive(Debug, Clone, Serialize)]
pub struct Record {
    pub seq: u64,
    pub id: String,
    pub params: Value,
}

pub struct Session {
    caller: Caller,
    project: Project,
    store: SourceStore,
    /// Snapshots before each change: (history seq, command id, project before).
    undo: Vec<(u64, String, Project)>,
    history: Vec<Record>,
    seq: u64,
    disclosure: Disclosure,
    /// Built scores by plan name, dropped on any change (scores are derived, never saved).
    cache: RefCell<BTreeMap<String, Rc<Score>>>,
}

/// The fill value of a variable, compared as the array holds it: an f32 variable's fill is read
/// as f32 and widened by its shortest decimal, as `ArrayData::to_f64` widens its values.
/// A numeric attribute that must be finite when present ("NaN" as valid_min would
/// hide every value).
fn finite_attr(v: &sg_core::source::VariableDesc, key: &str) -> Result<Option<f64>, Error> {
    match v.attributes.get(key) {
        None => Ok(None),
        Some(x) => match x.trim().parse::<f64>() {
            Ok(f) if f.is_finite() => Ok(Some(f)),
            _ => Err(Error::invalid(
                key,
                format!("{key} must be a finite number, not {x:?}"),
            )),
        },
    }
}

/// One missing-value rule for every reader: a value counts when it is finite, is not
/// the fill value and is not below `valid_min`.
#[derive(Clone, Copy)]
struct Valid {
    fill: Option<f64>,
    min: Option<f64>,
}

impl Valid {
    fn of(v: &sg_core::source::VariableDesc) -> Result<Self, Error> {
        Ok(Self {
            fill: fill_of(v),
            min: finite_attr(v, "valid_min")?,
        })
    }
    fn ok(self, x: f64) -> bool {
        x.is_finite() && self.fill.is_none_or(|f| x != f) && self.min.is_none_or(|m| x >= m)
    }
}

fn fill_of(v: &sg_core::source::VariableDesc) -> Option<f64> {
    let f = v.attributes.get("_FillValue")?.trim();
    match v.dtype {
        DType::F32 => f.parse::<f32>().ok().map(sg_core::score::f32_dec),
        DType::F64 => f.parse::<f64>().ok(),
    }
}

/// Refuses a score holding a non-finite number: serde_json would write it as null and hide a
/// bug as a gap. Checked on the typed score, before any serialization.
fn finite_score(s: &Score) -> Result<(), Error> {
    let bad = |path: String| Err(Error::invalid(path, "a non-finite number in the score"));
    let fin = |x: f64| x.is_finite();
    for (i, n) in s.notes.iter().enumerate() {
        if ![n.t, n.dur, n.vel, n.pan].into_iter().all(fin)
            || n.bright.is_some_and(|b| !fin(b))
            || n.gain.is_some_and(|g| !fin(g) || g < 0.0)
        {
            return bad(format!("score.notes[{i}]"));
        }
    }
    for (i, d) in s.drone.iter().enumerate() {
        if ![d.t, d.dur, d.level].into_iter().all(fin) || d.bright.is_some_and(|b| !fin(b)) {
            return bad(format!("score.drone[{i}]"));
        }
    }
    for (i, x) in s.texture.iter().enumerate() {
        if ![x.t, x.dur].into_iter().all(fin) || x.env.iter().flatten().any(|e| !e.is_finite()) {
            return bad(format!("score.texture[{i}]"));
        }
    }
    if let Some(m) = &s.mix
        && (!fin(m.resonance) || m.filter.iter().chain(&m.space).flatten().any(|x| !fin(*x)))
    {
        return bad("score.mix".into());
    }
    for (i, b) in s.bars.iter().enumerate() {
        if ![b.t, b.dur].into_iter().all(fin)
            || b.values.iter().flatten().any(|v| !v.is_finite())
            || b.summary.is_some_and(|v| !v.is_finite())
        {
            return bad(format!("score.bars[{i}]"));
        }
    }
    for (i, v) in s.voices.iter().enumerate() {
        if v.lon.is_some_and(|x| !x.is_finite())
            || v.lat.is_some_and(|x| !x.is_finite())
            || v.elevation_m.is_some_and(|e| !e.is_finite())
        {
            return bad(format!("score.voices[{i}]"));
        }
    }
    if !s.duration.is_finite() || s.baselines.iter().flatten().any(|b| !b.is_finite()) {
        return bad("score".into());
    }
    Ok(())
}

fn obj(params: &Value) -> serde_json::Map<String, Value> {
    params.as_object().cloned().unwrap_or_default()
}
/// `table.read` sends at most this many numbers a column (evenly spaced rows) to the page.
const NUMBERS_SHOWN: usize = 2000;

/// The parts of a take an agent may edit over MCP (`take.op` by agent). Default closed: a new
/// top-level field opens to agents only by being added here, with a test and a decision row.
pub const AGENT_ROOTS: &[&str] = &["tracks", "layers", "derive", "harmony", "clock", "bars"];

fn s<'a>(params: &'a Value, k: &str) -> &'a str {
    params.get(k).and_then(Value::as_str).unwrap_or("")
}
fn rev_of(params: &Value) -> Result<u64, Error> {
    params["rev"]
        .as_u64()
        .ok_or_else(|| Error::new("bad_type", "rev", "a whole number"))
}
fn not_found(path: &str, what: &str) -> Error {
    Error::new("not_found", path, format!("no {what}"))
}
fn ser<T: Serialize>(x: &T) -> Result<Value, Error> {
    serde_json::to_value(x).map_err(|e| Error::invalid("", format!("could not serialize: {e}")))
}

/// Turns -0.0 into 0.0 anywhere in an output, so both targets print the same bytes. It also
/// refuses a non-finite number, but a serde_json Value cannot hold one (`to_value` has already
/// made it null), so that check cannot fire: the real guard is `finite_score`, on the typed
/// score before serialization. Other replies have no such guard. The path of a
/// bad number is built only when one is found, so a large reply walks without allocating.
fn finite_out(v: &mut Value, path: &str) -> Result<(), Error> {
    fn walk(v: &mut Value) -> Result<(), Vec<String>> {
        match v {
            Value::Number(n) => {
                if let Some(x) = n.as_f64() {
                    if !x.is_finite() {
                        return Err(Vec::new());
                    }
                    if x == 0.0 && x.is_sign_negative() {
                        *v = json!(0.0);
                    }
                }
            }
            Value::Array(a) => {
                for (i, x) in a.iter_mut().enumerate() {
                    walk(x).map_err(|mut p| {
                        p.push(format!("[{i}]"));
                        p
                    })?;
                }
            }
            Value::Object(m) => {
                for (k, x) in m.iter_mut() {
                    walk(x).map_err(|mut p| {
                        p.push(format!(".{k}"));
                        p
                    })?;
                }
            }
            _ => {}
        }
        Ok(())
    }
    walk(v).map_err(|p| {
        let at: String = p.iter().rev().map(String::as_str).collect();
        Error::invalid(format!("{path}{at}"), "a non-finite number in the output")
    })
}

impl Session {
    pub fn new(caller: Caller) -> Self {
        Session {
            caller,
            project: Project::new("untitled"),
            store: SourceStore::default(),
            undo: Vec::new(),
            history: Vec::new(),
            seq: 0,
            disclosure: Disclosure::Open,
            cache: RefCell::new(BTreeMap::new()),
        }
    }
    /// The same session, handed to another caller: a surface loads sources and plans as `Cli`,
    /// then serves an agent as `Mcp` (the `sg mcp` server). Fixed in Rust, never by an argument.
    pub fn into_caller(mut self, caller: Caller) -> Self {
        self.caller = caller;
        self
    }
    pub fn caller(&self) -> Caller {
        self.caller
    }
    pub fn project(&self) -> &Project {
        &self.project
    }
    pub fn disclosure(&self) -> Disclosure {
        self.disclosure
    }

    /// Values hidden, set by the surface that holds the session (the link carries the page's
    /// setting). Not a command, so no argument of a caller's reaches it.
    pub fn set_disclosure(&mut self, d: Disclosure) {
        self.disclosure = d;
    }

    /// An agent is off while values are hidden: it may list its commands and nothing else, so
    /// no reply, refusal or edit result carries a value.
    pub fn paused(&self) -> bool {
        self.caller == Caller::Mcp && self.disclosure == Disclosure::Blind
    }

    fn gate(&self, id: &str, params: &Value) -> Result<&'static CommandSpec, Error> {
        let spec = registry::find(id)
            .ok_or_else(|| Error::new("unknown_command", id, "no such command"))?;
        if !allowed(self.caller, spec) {
            return Err(Error::new(
                "denied",
                id,
                format!("{id} is not open to this caller"),
            ));
        }
        if self.paused() && id != "commands" {
            return Err(Error::new("denied", "values_hidden", PAUSED));
        }
        registry::check_params(spec, params)?;
        Ok(spec)
    }

    fn record(&mut self, before: Project, id: &str, params: Value) {
        self.seq += 1;
        self.undo.push((self.seq, id.into(), before));
        if self.undo.len() > UNDO_DEPTH {
            self.undo.remove(0);
        }
        self.history.push(Record {
            seq: self.seq,
            id: id.into(),
            params,
        });
        self.changed();
    }

    /// After any change: drop cached scores, and drop arrays no longer named by the project or
    /// any undo snapshot (so undoing `source.remove` finds its arrays, and undone adds free theirs).
    fn changed(&mut self) {
        self.cache.borrow_mut().clear();
        let mut keep: Vec<String> = self
            .project
            .sources
            .values()
            .filter_map(|d| d.hash.clone())
            .collect();
        for (_, _, p) in &self.undo {
            keep.extend(p.sources.values().filter_map(|d| d.hash.clone()));
        }
        self.store.retain(|h| keep.iter().any(|k| k == h));
    }

    /// Runs a command. Arrays never come this way: `source.add` goes through `add_source`.
    pub fn run(&mut self, id: &str, params: &Value) -> Result<Value, Error> {
        let spec = self.gate(id, params)?;
        if id == "source.add" {
            return Err(Error::new(
                "bad_type",
                "arrays",
                "source.add takes its arrays through the surface's typed channel (add_source)",
            ));
        }
        let before = spec.mutates.then(|| self.project.clone());
        let mut out = self.dispatch(id, params)?;
        finite_out(&mut out, "result")?;
        if let Some(b) = before {
            self.record(b, id, params.clone());
        }
        Ok(out)
    }

    /// `source.add`: the descriptor in params, the arrays typed. One copy of each array, held
    /// by hash. Adding the same arrays under an id the project already has re-attaches them.
    pub fn add_source(&mut self, params: &Value, arrays: Arrays) -> Result<Value, Error> {
        self.gate("source.add", params)?;
        let mut desc: SourceDescriptor =
            body("source", params.get("source").unwrap_or(&Value::Null))?;
        desc.validate()?;
        store::check(&desc, &arrays)?;
        let h = store::hash(&desc, &arrays);
        if desc.hash.as_ref().is_some_and(|given| *given != h) {
            return Err(Error::new(
                "hash_mismatch",
                "source.hash",
                "these arrays are not the ones the descriptor was made from",
            ));
        }
        desc.hash = Some(h.clone());
        let reattach = match self.project.sources.get(&desc.id) {
            Some(old) if old.hash.as_deref() == Some(&h) => true,
            // A loaded descriptor with no hash takes these arrays as its own (a new record).
            Some(old) if old.hash.is_none() => false,
            Some(_) => {
                return Err(Error::new(
                    "exists",
                    "source.id",
                    "a source with this id holds other data; remove it first",
                ));
            }
            None => false,
        };
        // On a re-attach the project keeps its descriptor; report against that one.
        let desc = if reattach {
            self.project.sources[&desc.id].clone()
        } else {
            desc
        };
        let coverage = coverage(&desc, &arrays);
        let datacat = format!(
            "sgw source.add id={} kind={} path={} hash={} vars={}",
            desc.id,
            desc.kind,
            desc.path_hint.as_deref().unwrap_or("-"),
            h,
            desc.variables.keys().cloned().collect::<Vec<_>>().join(",")
        );
        self.store.insert(h.clone(), arrays);
        let id = desc.id.clone();
        if reattach {
            self.changed();
        } else {
            let before = self.project.clone();
            self.project.sources.insert(id.clone(), desc);
            // History holds the descriptor (with its hash), never an array.
            let mut rec = params.clone();
            rec["source"]["hash"] = json!(h);
            self.record(before, "source.add", rec);
        }
        let mut out = json!({"id": id, "hash": h, "reattached": reattach, "coverage": coverage, "datacat": datacat});
        finite_out(&mut out, "result")?;
        Ok(out)
    }

    fn arrays(&self, src: &str) -> Result<(&SourceDescriptor, &Arrays), Error> {
        let d = self
            .project
            .sources
            .get(src)
            .ok_or_else(|| not_found("source", &format!("source {src}")))?;
        let a = d
            .hash
            .as_deref()
            .and_then(|h| self.store.get(h))
            .ok_or_else(|| {
                Error::new(
                    "not_found",
                    "source",
                    format!("source {src} is not attached: add its arrays again"),
                )
            })?;
        Ok((d, a))
    }

    fn time(
        &self,
        d: &SourceDescriptor,
        a: &Arrays,
        var: &str,
    ) -> Result<(String, String, Vec<f64>), Error> {
        let v = d
            .variables
            .get(var)
            .ok_or_else(|| not_found("time_variable", &format!("variable {var}")))?;
        let units = v
            .units
            .clone()
            .or_else(|| v.attributes.get("units").cloned())
            .ok_or_else(|| Error::invalid(var, "the time variable has no units"))?;
        let cal = v
            .attributes
            .get("calendar")
            .cloned()
            .unwrap_or_else(|| "standard".into());
        Ok((units, cal, a[var].to_f64()))
    }

    /// Site-major rows of a `[site, time]` variable (or one row for `[time]`).
    /// Site-major rows of an f32 `[site, time]` variable, as stored (no widening): Snow Course
    /// reads SWE as f32, so this skips a decimal round trip per value.
    fn rows_f32(d: &SourceDescriptor, a: &Arrays, var: &str) -> Result<Vec<Vec<f32>>, Error> {
        let shape = d.shape(var)?;
        let (ArrayData::F32(x), [ns, nt]) = (
            a.get(var).ok_or_else(|| not_found("variable", var))?,
            shape.as_slice(),
        ) else {
            return Err(Error::invalid(var, "expected an f32 [site, time] variable"));
        };
        if d.site_dim.as_deref() != d.variables[var].dims.first().map(String::as_str) {
            return Err(Error::invalid(
                var,
                "expected [site, time]: the first dimension must be the site dimension",
            ));
        }
        Ok((0..*ns).map(|s| x[s * nt..(s + 1) * nt].to_vec()).collect())
    }

    fn rows(d: &SourceDescriptor, a: &Arrays, var: &str) -> Result<Vec<Vec<f64>>, Error> {
        let shape = d.shape(var)?;
        let x = a.get(var).ok_or_else(|| not_found("variable", var))?;
        match shape.as_slice() {
            [n] => Ok(vec![x.to_f64().into_iter().take(*n).collect()]),
            [ns, nt] => {
                let x = x.to_f64();
                let dims = &d.variables[var].dims;
                if d.site_dim.as_deref() != Some(dims[0].as_str()) {
                    return Err(Error::invalid(
                        var,
                        "expected [site, time]: the first dimension must be the site dimension",
                    ));
                }
                Ok((0..*ns).map(|s| x[s * nt..(s + 1) * nt].to_vec()).collect())
            }
            _ => Err(Error::invalid(var, "expected [time] or [site, time]")),
        }
    }

    fn snow_input(
        &self,
        p: &snow_course::Plan,
    ) -> Result<(sc::Output, BTreeMap<String, String>), Error> {
        self.with_snow(p, sc::run)
    }

    /// Reads a Snow Course plan's arrays and hands them to `f` (the piece's run, or a take
    /// shaper's shape), with the source hash.
    fn with_snow<R>(
        &self,
        p: &snow_course::Plan,
        f: impl FnOnce(&sc::Input<'_>, &snow_course::Plan) -> Result<R, String>,
    ) -> Result<(R, BTreeMap<String, String>), Error> {
        let src = p.source.as_deref().ok_or_else(|| {
            Error::new(
                "missing_param",
                "plan.source",
                "a project plan names its source",
            )
        })?;
        let (d, a) = self.arrays(src)?;
        let (units, cal, t) = self.time(d, a, &p.time_variable)?;
        let snw = Self::rows_f32(d, a, &p.variable)?;
        let fill = d.variables[&p.variable]
            .attributes
            .get("_FillValue")
            .and_then(|f| f.trim().parse::<f32>().ok());
        // A snow course is a place: one the source does not place is refused, never put somewhere.
        let stations: Vec<sc::StationMeta> = d
            .sites
            .iter()
            .enumerate()
            .map(|(i, s)| match (s.lat, s.lon) {
                (Some(lat), Some(lon)) => Ok(sc::StationMeta {
                    index: i,
                    id: s.id.clone(),
                    name: s.name.clone(),
                    lat,
                    lon,
                    elevation_m: s.elevation_m.unwrap_or(f64::NAN),
                }),
                _ => Err(Error::invalid(
                    format!("source.sites[{i}]"),
                    "a snow course needs a place (lat and lon)",
                )),
            })
            .collect::<Result<_, _>>()?;
        let input = sc::Input {
            time_units: &units,
            calendar: &cal,
            time_offsets: &t,
            snw: &snw,
            fill_value: fill,
            stations: &stations,
        };
        let out = f(&input, p).map_err(|m| Error::invalid("plan", m))?;
        Ok((
            out,
            BTreeMap::from([(src.to_string(), d.hash.clone().unwrap_or_default())]),
        ))
    }

    /// `score.export_v2`, typed: the spike's Output for a Snow Course plan, so the spike's files
    /// are written from the same structs (byte parity with commit 3fc74d6).
    pub fn export_v2(&self, plan: &str) -> Result<sc::Output, Error> {
        self.gate("score.export_v2", &json!({ "plan": plan }))?;
        match self.project.plans.get(plan) {
            Some(Plan::SnowCourse(p)) => Ok(self.snow_input(p)?.0),
            Some(_) => Err(Error::invalid(
                "plan",
                "score.export_v2 is for snow_course/1 plans",
            )),
            None => Err(not_found("plan", &format!("plan {plan}"))),
        }
    }

    /// Who this caller's changes are recorded as.
    fn by(&self) -> By {
        if self.caller == Caller::Mcp {
            By::Agent
        } else {
            By::Person
        }
    }

    fn take_doc(&self, name: &str) -> Result<(Value, u64), Error> {
        let rev = self
            .project
            .takes
            .get(name)
            .map(|l| l.rev)
            .ok_or_else(|| not_found("take", &format!("take {name}")))?;
        match self.project.plans.get(name) {
            Some(Plan::Take(t)) => Ok((ser(t)?, rev)),
            _ => Err(not_found("take", &format!("take {name}"))),
        }
    }

    /// Puts an edited take in place if it parses, validates and builds; else leaves all as it
    /// was and returns why.
    fn put_take(&mut self, name: &str, doc: Value) -> Result<(), Error> {
        let t: sg_core::take::Take = body("take", &doc)?;
        t.validate()?;
        let old = self
            .project
            .plans
            .insert(name.to_string(), Plan::Take(Box::new(t)));
        self.cache.borrow_mut().remove(name);
        if let Err(e) = self.build_score(name).and_then(|sc| finite_score(&sc)) {
            if let Some(o) = old {
                self.project.plans.insert(name.to_string(), o);
            }
            return Err(e);
        }
        Ok(())
    }

    fn take_op(&mut self, by: By, name: &str, rev: u64, ops: Vec<Op>) -> Result<Value, Error> {
        let (doc, cur) = self.take_doc(name)?;
        if rev != cur {
            return Err(Error::new(
                "conflict",
                "rev",
                format!("take {name} is at rev {cur}; read it again and resend"),
            ));
        }
        // An agent edits only the parts named in AGENT_ROOTS: a part added to the take later
        // (0.4 scenes, loops, pace) stays closed until it is reviewed and named there. The path
        // starts with one "/" and names the part first (no escape spells these differently).
        let closed = |o: &Op| {
            let head = o.path().strip_prefix('/').and_then(|r| r.split('/').next());
            !head.is_some_and(|h| AGENT_ROOTS.contains(&h))
        };
        if by == By::Agent
            && let Some(i) = ops.iter().position(closed)
        {
            return Err(Error::new(
                "denied",
                format!("ops[{i}].path"),
                "an agent edits tracks, layers, derive, harmony, clock and bars, never a take's shapers, sources, id, origin, words or map",
            ));
        }
        log_full(self.project.takes[name].log.len())?;
        let (new, inverse) = patch::apply(&doc, &ops)?;
        // The parts 0.4 added inside open parts (a pace, the whole mix, a fade, brightness, a bass, a region's
        // octave, events within a step, timing, a voice's own turn, where hits are read) stay closed to an agent until they are reviewed,
        // whatever op reaches them.
        if by == By::Agent && new_parts(&doc) != new_parts(&new) {
            return Err(Error::new(
                "denied",
                "ops",
                "an agent does not yet edit a pace, the whole mix, a fade, brightness, a bass, a region's octave, events within a step, timing (jitter), a voice's own turn or where hits are read",
            ));
        }
        self.put_take(name, new)?;
        let log = self.project.takes.entry(name.to_string()).or_default();
        log.rev += 1;
        log.log.push(OpRecord {
            rev: log.rev,
            by,
            ops,
            inverse,
            undo_of: None,
            undone: false,
        });
        Ok(json!({"take": name, "rev": log.rev, "by": by}))
    }

    fn take_undo(&mut self, by: By, name: &str, rev: u64) -> Result<Value, Error> {
        let (doc, cur) = self.take_doc(name)?;
        if rev != cur {
            return Err(Error::new(
                "conflict",
                "rev",
                format!("take {name} is at rev {cur}; read it again and resend"),
            ));
        }
        let log = &self.project.takes[name];
        log_full(log.log.len())?;
        let Some(k) = log.log.iter().rposition(|r| {
            r.undo_of.is_none() && !r.undone && (by == By::Person || r.by == By::Agent)
        }) else {
            return Err(Error::invalid("take", "nothing to undo"));
        };
        let target = log.log[k].clone();
        let (new, inverse) = patch::apply(&doc, &target.inverse)?;
        self.put_take(name, new)?;
        let log = self.project.takes.get_mut(name).expect("checked above");
        log.log[k].undone = true;
        log.rev += 1;
        log.log.push(OpRecord {
            rev: log.rev,
            by,
            ops: target.inverse,
            inverse,
            undo_of: Some(target.rev),
            undone: false,
        });
        Ok(json!({"take": name, "rev": log.rev, "by": by, "undid": target.rev}))
    }

    /// Applies one entry of the live link's log: an op or an undo, recorded as the
    /// entry's `by`. Surfaces call this for entries the bench relays, in the bench's order, so
    /// the page and the agent's process hold the same take. Not a command: no caller can reach
    /// it through `run`. Recorded in undo and history as the command it replays.
    pub fn apply_relayed(&mut self, entry: &Value) -> Result<Value, Error> {
        #[derive(serde::Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Entry {
            #[serde(default)]
            seq: Option<u64>,
            #[serde(default)]
            at: Option<String>,
            kind: String,
            by: By,
            take: String,
            rev: u64,
            #[serde(default)]
            ops: Vec<Op>,
        }
        let e: Entry = body("entry", entry)?;
        let _ = (e.seq, e.at);
        let before = self.project.clone();
        let out = match e.kind.as_str() {
            "op" => self.take_op(e.by, &e.take, e.rev, e.ops)?,
            "undo" => self.take_undo(e.by, &e.take, e.rev)?,
            k => {
                return Err(Error::invalid(
                    "entry.kind",
                    format!("{k} is not op or undo"),
                ));
            }
        };
        let id = if e.kind == "op" {
            "take.op"
        } else {
            "take.undo"
        };
        self.record(before, id, entry.clone());
        Ok(out)
    }

    /// The take as it stood before its log's first entry: each entry's inverse applied, last
    /// first. An undo's inverse redoes what it undid, so the walk needs no snapshot.
    fn base_take(&self, name: &str) -> Result<Value, Error> {
        let (mut doc, _) = self.take_doc(name)?;
        for r in self.project.takes[name].log.iter().rev() {
            doc = patch::apply(&doc, &r.inverse)?.0;
        }
        let t: sg_core::take::Take = body("take", &doc)?;
        ser(&t)
    }

    /// The edit log file (`sg-edit-log/1`): the take's name and id, the hash of its base take,
    /// the engine version and every entry whole, so a replay rebuilds the same bytes.
    fn edit_log(&self, name: &str) -> Result<Value, Error> {
        let (doc, rev) = self.take_doc(name)?;
        let base = take_hash(&self.base_take(name)?);
        Ok(
            json!({"schema": EDIT_LOG, "take": name, "id": doc.get("id"), "base": base,
            "engine": env!("CARGO_PKG_VERSION"), "rev": rev, "log": self.project.takes[name].log}),
        )
    }

    /// Replays an edit log file on the open take: all or none. The open take's hash must be the
    /// log's base. Each entry goes through `take_op` or `take_undo` as its own `by`, and the
    /// inverse and undo the engine computes must equal the file's. On any refusal or mismatch the
    /// project is put back and the error names the entry. Not a command, as `apply_relayed`.
    pub fn replay(&mut self, file: &Value) -> Result<Value, Error> {
        // Read as JSON, not through new serde types: each type's code costs the page's wasm.
        if file["schema"].as_str() != Some(EDIT_LOG) {
            return Err(Error::invalid(
                "log.schema",
                format!("not an edit log this engine reads ({EDIT_LOG})"),
            ));
        }
        let name = file["take"].as_str().unwrap_or_default().to_string();
        let log = match file["log"].as_array() {
            Some(l) if !l.is_empty() => l.as_slice(),
            _ => return Err(Error::invalid("log.log", "the edit log has no entries")),
        };
        let (doc, cur) = self.take_doc(&name)?;
        let now = take_hash(&ser(&body::<sg_core::take::Take>("take", &doc)?)?);
        if file["base"].as_str() != Some(now.as_str()) {
            return Err(Error::new(
                "conflict",
                "log.base",
                format!(
                    "this edit log starts from another take (or the open take has changed): the open take is {now}"
                ),
            ));
        }
        log_full(self.project.takes[&name].log.len() + log.len().saturating_sub(1))?;
        let first = log.first().and_then(|e| e["rev"].as_u64()).unwrap_or(1);
        let before = self.project.clone();
        let mut run = || -> Result<(u64, u64), Error> {
            let (mut agent, mut undone) = (0, 0);
            for (k, e) in log.iter().enumerate() {
                let at = |why: &str| {
                    Error::invalid(format!("log.log[{k}]"), format!("entry {k}: {why}"))
                };
                let by = match e["by"].as_str() {
                    Some("agent") => {
                        agent += 1;
                        By::Agent
                    }
                    Some("person") => By::Person,
                    _ => return Err(at("by is person or agent")),
                };
                undone += u64::from(e["undone"].as_bool() == Some(true));
                let want_rev = first.checked_add(k as u64);
                if want_rev.is_none() || e["rev"].as_u64() != want_rev {
                    return Err(at("the revs are not one after another"));
                }
                let rev = self.project.takes[&name].rev;
                match e["undo_of"].as_u64() {
                    Some(u) => {
                        let out = self
                            .take_undo(by, &name, rev)
                            .map_err(|x| at(&x.to_string()))?;
                        // Checked: a hand-made file's numbers must not wrap or panic.
                        let want = u
                            .checked_add(cur)
                            .and_then(|x| x.checked_add(1))
                            .and_then(|x| x.checked_sub(first));
                        if want.is_none() || out["undid"].as_u64() != want {
                            return Err(at("the undo reverses another entry here"));
                        }
                    }
                    None => {
                        let ops: Vec<Op> =
                            body("ops", &e["ops"]).map_err(|x| at(&x.to_string()))?;
                        self.take_op(by, &name, rev, ops)
                            .map_err(|x| at(&x.to_string()))?;
                    }
                }
                let got = self.project.takes[&name]
                    .log
                    .last()
                    .map(|r| ser(&r.inverse));
                if got.transpose()?.as_ref() != Some(&e["inverse"]) {
                    return Err(at("what reverses it differs from the file's"));
                }
            }
            let tail = &self.project.takes[&name].log;
            let tail = &tail[tail.len() - log.len()..];
            if let Some(k) = tail
                .iter()
                .zip(log)
                .position(|(a, b)| Some(a.undone) != b["undone"].as_bool())
            {
                return Err(at_undone(k));
            }
            Ok((agent, undone))
        };
        let (agent, undone) = match run() {
            Ok(x) => x,
            Err(e) => {
                self.project = before;
                self.cache.borrow_mut().clear();
                return Err(e);
            }
        };
        let n = log.len();
        self.record(before, "take.replay", json!({"take": name, "entries": n}));
        Ok(
            json!({"take": name, "rev": self.project.takes[&name].rev, "entries": n, "by_agent": agent, "undone": undone}),
        )
    }

    /// A named plan's score, as `score.build` builds it (gated as that command is). Cached until
    /// the next change.
    pub fn score(&self, plan: &str) -> Result<Score, Error> {
        self.gate("score.build", &json!({ "plan": plan }))?;
        self.score_cached(plan).map(|s| Score::clone(&s))
    }

    /// A take's score with its made parts left out (Data only), for the page's transport to hold.
    pub fn plain_score(&self, plan: &str) -> Result<Score, Error> {
        self.gate("score.build", &json!({ "plan": plan, "plain": true }))?;
        let Some(Plan::Take(t)) = self.project.plans.get(plan) else {
            return Err(not_found("plan", &format!("take {plan}")));
        };
        let (t, _) = self.plain_take(t)?;
        let sc = sg_score::take::compile(&t, self.take_parts(&t)?)?;
        finite_score(&sc)?;
        Ok(sc)
    }

    /// Shared, not copied: a roll asks for every bar's words, and a long take's score is large.
    fn score_cached(&self, plan: &str) -> Result<Rc<Score>, Error> {
        if let Some(s) = self.cache.borrow().get(plan) {
            return Ok(s.clone());
        }
        let s = Rc::new(self.build_score(plan)?);
        finite_score(&s)?;
        self.cache.borrow_mut().insert(plan.into(), s.clone());
        Ok(s)
    }

    fn build_score(&self, plan: &str) -> Result<Score, Error> {
        let p = self
            .project
            .plans
            .get(plan)
            .ok_or_else(|| not_found("plan", &format!("plan {plan}")))?;
        match p {
            Plan::SnowCourse(p) => {
                let (out, srcs) = self.snow_input(p)?;
                Ok(sc::to_v3(&out.score, srcs))
            }
            Plan::DailySeries(p) => self.with_daily(
                &p.source,
                &p.variable,
                &p.time_variable,
                &p.gauges,
                |inp, srcs| daily_series::build(inp, p, srcs),
            ),
            Plan::Take(t) => sg_score::take::compile(t, self.take_parts(t)?),
        }
    }

    /// A take with its made parts left out (Data only), and the list of them.
    fn plain_take(
        &self,
        t: &sg_core::take::Take,
    ) -> Result<(sg_core::take::Take, Vec<Value>), Error> {
        let made: std::collections::BTreeSet<String> = self
            .project
            .sources
            .values()
            .filter(|d| crate::made::is_made(d))
            .map(|d| d.id.clone())
            .collect();
        let doc = serde_json::to_value(t).map_err(|e| Error::invalid("take", e.to_string()))?;
        let (plain, parts) = crate::made::plain(&doc, &made)?;
        let t = body("take", &plain)?;
        Ok((t, parts))
    }

    /// A take's shaper parts, read from the attached sources.
    fn take_parts(&self, t: &sg_core::take::Take) -> Result<Vec<sg_score::take::Part>, Error> {
        let mut parts = Vec::new();
        for sh in &t.shapers {
            parts.push(match sh {
                Shaper::SnowCourse(x) => {
                    let (plan, lo, hi) = take_shape::snow_plan(x, &t.clock)?;
                    let (shaped, srcs) = self.with_snow(&plan, sc::shape)?;
                    take_shape::snow_part(x, shaped, (lo, hi), srcs)
                }
                Shaper::DailySeries(x) => self.with_daily(
                    &x.source,
                    &x.variable,
                    &x.time_variable,
                    &x.gauges,
                    |inp, srcs| take_shape::daily_part(x, inp, srcs),
                )?,
                Shaper::TimeSeries(x) => {
                    let mut data = Vec::new();
                    for f in &x.fields {
                        data.push(self.with_daily(
                            &x.source,
                            &f.variable,
                            &x.time_variable,
                            &x.sites,
                            |inp, _| Ok((inp.values.clone(), inp.units.map(str::to_string))),
                        )?);
                    }
                    self.with_daily(
                        &x.source,
                        &x.fields[0].variable,
                        &x.time_variable,
                        &x.sites,
                        |inp, srcs| take_shape::time_part(x, inp, &data, srcs),
                    )?
                }
            });
        }
        Ok(parts)
    }

    /// Reads a daily series' arrays for the named gauges and hands them to `f`, with the source
    /// hash: the piece and a take's shaper read the same way.
    fn with_daily<R>(
        &self,
        source: &str,
        variable: &str,
        time_variable: &str,
        gauges: &[String],
        f: impl FnOnce(&daily_series::Input<'_>, BTreeMap<String, String>) -> Result<R, Error>,
    ) -> Result<R, Error> {
        let (d, a) = self.arrays(source)?;
        let (units, cal, t) = self.time(d, a, time_variable)?;
        let var = d.variables.get(variable).ok_or_else(|| {
            not_found("plan.variable", &format!("variable {variable} in {source}"))
        })?;
        let valid = Valid::of(var)?;
        let rows: Vec<Vec<f64>> = Self::rows(d, a, variable)?
            .into_iter()
            .map(|r| {
                r.into_iter()
                    .map(|x| if valid.ok(x) { x } else { f64::NAN })
                    .collect()
            })
            .collect();
        let mut values = Vec::new();
        let mut sites = Vec::new();
        for (i, g) in gauges.iter().enumerate() {
            let k = d
                .sites
                .iter()
                .position(|s| s.id == *g)
                .ok_or_else(|| not_found(&format!("plan.gauges[{i}]"), &format!("site {g}")))?;
            values.push(
                rows.get(k)
                    .cloned()
                    .ok_or_else(|| Error::invalid("plan.gauges", "site has no row"))?,
            );
            sites.push(&d.sites[k]);
        }
        let inp = daily_series::Input {
            time_units: &units,
            calendar: &cal,
            time_offsets: &t,
            values,
            sites,
            units: var.units.as_deref(),
        };
        f(
            &inp,
            BTreeMap::from([(source.to_string(), d.hash.clone().unwrap_or_default())]),
        )
    }

    /// Observed steps per site and calendar year: the intake profile's grid.
    fn profile_grid(&self, src: &str, var: &str) -> Result<(Grid, Value), Error> {
        let (d, a) = self.arrays(src)?;
        let time_var = d
            .variables
            .get(var)
            .and_then(|v| v.dims.last())
            .cloned()
            .ok_or_else(|| not_found("variable", &format!("variable {var}")))?;
        let (units, cal, t) = self.time(d, a, &time_var)?;
        // The time variable must be the variable's last dimension, one value per step.
        if d.variables[&time_var].dims != [time_var.clone()]
            || t.len() != *d.dims.get(&time_var).unwrap_or(&0)
        {
            return Err(Error::invalid(
                format!("variables.{time_var}"),
                format!(
                    "{var}'s last dimension needs a 1-D time variable of the same name and length"
                ),
            ));
        }
        let axis =
            TimeAxis::parse(&units, &cal).map_err(|e| Error::invalid("time", e.to_string()))?;
        let dates: Vec<Option<CivilDate>> = t.iter().map(|x| axis.decode(*x)).collect();
        let years: Vec<i32> = dates.iter().flatten().map(|d| d.year).collect();
        let (y0, y1) = match (years.iter().min(), years.iter().max()) {
            (Some(a), Some(b)) => (*a, *b),
            _ => return Err(Error::invalid("time", "no decodable times")),
        };
        if y1 - y0 >= 2000 {
            return Err(Error::invalid("time", "over 2000 years"));
        }
        let rows = Self::rows(d, a, var)?;
        let valid = Valid::of(&d.variables[var])?;
        let ny = (y1 - y0 + 1) as usize;
        let mut sites = Vec::new();
        let mut values = Vec::new();
        for (k, r) in rows.iter().enumerate() {
            let mut per_year = vec![0usize; ny];
            let (mut n, mut lo, mut hi, mut first, mut last) =
                (0usize, f64::INFINITY, f64::NEG_INFINITY, None, None);
            for (i, x) in r.iter().enumerate() {
                if valid.ok(*x) {
                    if let Some(dt) = dates[i] {
                        per_year[(dt.year - y0) as usize] += 1;
                        first = first.or(Some(dt));
                        last = Some(dt);
                    }
                    n += 1;
                    lo = lo.min(*x);
                    hi = hi.max(*x);
                }
            }
            let name = d
                .sites
                .get(k)
                .map_or_else(|| var.to_string(), |s| s.name.clone());
            sites.push(json!({"id": d.sites.get(k).map(|s| s.id.clone()), "name": name, "steps": r.len(), "observed": n, "gaps": r.len() - n,
                "min": (n > 0).then_some(lo), "max": (n > 0).then_some(hi), "first": first.map(|d| d.to_string()), "last": last.map(|d| d.to_string())}));
            values.push(
                per_year
                    .iter()
                    .map(|c| (*c > 0).then_some(*c as f64))
                    .collect(),
            );
        }
        let grid = Grid {
            rows: sites
                .iter()
                .map(|s| s["name"].as_str().unwrap_or("").to_string())
                .collect(),
            cols: (y0..=y1).map(|y| y.to_string()).collect(),
            values,
            baselines: vec![None; rows.len()],
            value_words: "observed steps in the year".into(),
            noun: "site".into(),
            cursor: false,
        };
        let units = d.variables[var].units.clone();
        Ok((
            grid,
            json!({"source": src, "variable": var, "units": units, "years": [y0, y1], "sites": sites}),
        ))
    }

    /// Blind: a profile keeps who was measured and when, never the values' range (shared by
    /// source.profile and chart.profile).
    fn blind_profile(&self, mut prof: Value) -> Value {
        if self.disclosure == Disclosure::Blind {
            for site in prof["sites"].as_array_mut().into_iter().flatten() {
                if let Some(o) = site.as_object_mut() {
                    o.remove("min");
                    o.remove("max");
                }
            }
        }
        prof
    }

    /// A source variable over its whole record, for the EDA views. Missing: non-finite, the
    /// fill value, or below a declared `valid_min`. Flags: a `<variable>_flag`
    /// variable with CF `flag_values` and `flag_meanings`, when the source has one.
    fn record_of(&self, src: &str, var: &str) -> Result<eda::Record, Error> {
        let (d, a) = self.arrays(src)?;
        let v = d
            .variables
            .get(var)
            .ok_or_else(|| not_found("variable", &format!("variable {var}")))?;
        let time_var = v.dims.last().cloned().unwrap_or_default();
        let (units, cal, t) = self.time(d, a, &time_var)?;
        let axis =
            TimeAxis::parse(&units, &cal).map_err(|e| Error::invalid("time", e.to_string()))?;
        let dates: Vec<CivilDate> = t
            .iter()
            .map(|x| axis.decode(*x))
            .collect::<Option<_>>()
            .ok_or_else(|| Error::invalid("time", "a time value could not be decoded"))?;
        // The views read [site, time] or [time], with a one-dimensional time of the same length
        //: anything else is refused, never indexed past its end.
        if d.variables[&time_var].dims.len() != 1 {
            return Err(Error::invalid(
                "time",
                "the time variable must be one-dimensional",
            ));
        }
        finite_attr(v, "_FillValue")?;
        let valid = Valid::of(v)?;
        let rows = Self::rows(d, a, var)?;
        if rows.iter().any(|r| r.len() != dates.len()) {
            return Err(Error::invalid(
                format!("variables.{var}"),
                "the variable's time dimension does not match the time variable",
            ));
        }
        let one_series = rows.len() == 1 && v.dims.len() == 1;
        let values: Vec<Vec<Option<f64>>> = rows
            .iter()
            .map(|r| r.iter().map(|x| valid.ok(*x).then_some(*x)).collect())
            .collect();
        let flag_var = format!("{var}_flag");
        let flags = match d.variables.get(&flag_var) {
            Some(fv) => {
                let bad =
                    |why: &str| Error::invalid(format!("variables.{flag_var}"), why.to_string());
                if fv.dims != v.dims {
                    return Err(bad("the flag variable must have the variable's dimensions"));
                }
                let codes: Vec<u8> = fv
                    .attributes
                    .get("flag_values")
                    .map(|x| {
                        x.split_whitespace()
                            .map(|c| c.parse::<u8>().ok())
                            .collect::<Option<_>>()
                    })
                    .unwrap_or(Some(vec![]))
                    .ok_or_else(|| bad("flag_values must be whole numbers"))?;
                let words: Vec<String> = fv
                    .attributes
                    .get("flag_meanings")
                    .map(|x| x.split_whitespace().map(|w| w.replace('_', " ")).collect())
                    .unwrap_or_default();
                if codes.is_empty()
                    || codes.len() != words.len()
                    || codes.iter().any(|c| *c == 0 || *c > 16)
                {
                    return Err(Error::invalid(
                        format!("variables.{flag_var}"),
                        "flag_values (1 to 16) and flag_meanings must pair one to one",
                    ));
                }
                // A flag is 0 (none) or a declared code; anything else is refused, never read as
                // "measured".
                let f = Self::rows(d, a, &flag_var)?
                    .iter()
                    .map(|r| {
                        r.iter()
                            .map(|x| {
                                if *x == 0.0 {
                                    Some(0)
                                } else {
                                    codes.iter().find(|c| f64::from(**c) == *x).copied()
                                }
                            })
                            .collect::<Option<Vec<u8>>>()
                    })
                    .collect::<Option<Vec<_>>>()
                    .ok_or_else(|| bad("a flag is neither 0 nor one of flag_values"))?;
                Some((f, codes.into_iter().zip(words).collect()))
            }
            None => None,
        };
        let names = if one_series {
            vec![var.to_string()]
        } else {
            d.sites.iter().map(|s| s.name.clone()).collect()
        };
        if names.len() != values.len() {
            return Err(Error::invalid(
                format!("variables.{var}"),
                "one row per site is expected",
            ));
        }
        Ok(eda::Record {
            source: src.into(),
            variable: var.into(),
            units: v.units.clone().unwrap_or_default(),
            noun: if !one_series {
                "site".into()
            } else {
                "series".into()
            },
            names,
            dates,
            values,
            flags,
            standard_calendar: matches!(
                cal.to_ascii_lowercase().as_str(),
                "standard" | "gregorian" | "proleptic_gregorian"
            ),
        })
    }

    fn grid(&self, data: &DataRef) -> Result<Grid, Error> {
        match data {
            DataRef::Score { plan } => Ok(Grid::from_score(&*self.score_cached(plan)?)),
            DataRef::Source { source, variable } => Ok(self.profile_grid(source, variable)?.0),
        }
    }

    /// A source's identity for a take: its values and their meaning.
    fn source_ref(&self, id: &str) -> Result<sg_core::take::SourceRef, Error> {
        let d = self
            .project
            .sources
            .get(id)
            .ok_or_else(|| not_found("source", &format!("source {id} in the project")))?;
        let arrays = d
            .hash
            .as_deref()
            .and_then(|h| self.store.get(h))
            .ok_or_else(|| {
                Error::new(
                    "not_found",
                    "source",
                    format!("the values of {id} are not attached"),
                )
            })?;
        Ok(sg_core::take::SourceRef {
            id: id.to_string(),
            hash: store::meaning_hash(d, arrays),
        })
    }

    /// A take saved on some sources opens only on the same values with the same meaning.
    fn check_take_sources(&self, t: &sg_core::take::Take) -> Result<(), Error> {
        for (i, r) in t.sources.iter().enumerate() {
            let here = self.source_ref(&r.id).map_err(|_| {
                not_found(
                    &format!("plan.sources[{i}]"),
                    &format!("source {} in the project", r.id),
                )
            })?;
            if here.hash != r.hash {
                return Err(Error::new(
                    "conflict",
                    format!("plan.sources[{i}]"),
                    format!(
                        "this take was saved on other data for {}: the values, or what they mean (dates, units, places or flags), differ from the source open here",
                        r.id
                    ),
                ));
            }
        }
        Ok(())
    }

    fn dispatch(&mut self, id: &str, params: &Value) -> Result<Value, Error> {
        let pr = |k: &str| params.get(k).unwrap_or(&Value::Null);
        match id {
            "commands" => {
                let list: Vec<&CommandSpec> = COMMANDS
                    .iter()
                    .filter(|c| allowed(self.caller, c))
                    .collect();
                ser(&json!({"caller": self.caller, "commands": list}))
            }
            "project.new" => {
                self.project = Project::new(s(params, "name"));
                Ok(json!({"name": self.project.name}))
            }
            "project.load" => {
                // Takes of an older format are carried forward, as plan.set does.
                let mut doc = pr("project").clone();
                if let Some(plans) = doc.get_mut("plans").and_then(Value::as_object_mut) {
                    for pl in plans.values_mut() {
                        if pl.get("kind").and_then(Value::as_str) == Some("take/1") {
                            sg_core::take::upgrade(pl)?;
                        }
                    }
                }
                let p: Project = body("project", &doc)?;
                if p.schema != project::SCHEMA {
                    return Err(Error::invalid(
                        "project.schema",
                        format!("expected {}", project::SCHEMA),
                    ));
                }
                if p.name.chars().count() > 200 {
                    return Err(Error::new(
                        "out_of_bounds",
                        "project.name",
                        "at most 200 characters",
                    ));
                }
                // Keys name what they hold, and every reference resolves.
                for (k, d) in &p.sources {
                    d.validate()?;
                    if *k != d.id {
                        return Err(Error::invalid(
                            format!("project.sources.{k}"),
                            "the key must equal the source id",
                        ));
                    }
                }
                for (k, pl) in &p.plans {
                    sg_core::source::valid_id(&format!("project.plans.{k}"), k)?;
                    let srcs = pl.sources();
                    if srcs.is_empty() || srcs.iter().any(|src| !p.sources.contains_key(*src)) {
                        return Err(Error::invalid(
                            format!("project.plans.{k}.source"),
                            "names no source in the project",
                        ));
                    }
                }
                for (k, c) in &p.charts {
                    if *k != c.id {
                        return Err(Error::invalid(
                            format!("project.charts.{k}"),
                            "the key must equal the chart id",
                        ));
                    }
                    let ok = match &c.data {
                        DataRef::Score { plan } => p.plans.contains_key(plan),
                        DataRef::Source { source, .. } => p.sources.contains_key(source),
                    };
                    if !ok {
                        return Err(Error::invalid(
                            format!("project.charts.{k}.data"),
                            "refers to nothing in the project",
                        ));
                    }
                }
                for (n, pl) in &p.plans {
                    pl.validate().map_err(|e| {
                        Error::new(e.code, format!("plans.{n}.{}", e.path), e.message)
                    })?;
                }
                if let Some(r) = &p.render {
                    r.validate()?;
                }
                for c in p.charts.values() {
                    c.validate()?;
                }
                let (att, unatt): (Vec<_>, Vec<_>) = p
                    .sources
                    .values()
                    .partition(|d| d.hash.as_deref().is_some_and(|h| self.store.contains(h)));
                let out = json!({"name": p.name, "attached": att.iter().map(|d| &d.id).collect::<Vec<_>>(), "unattached": unatt.iter().map(|d| &d.id).collect::<Vec<_>>()});
                self.project = p;
                Ok(out)
            }
            "project.save" => ser(&self.project),
            "undo" => match self.undo.pop() {
                Some((seq, id, p)) => {
                    self.project = p;
                    // The audit trail keeps the change and says which one was undone; undo
                    // takes no snapshot of its own (no redo yet).
                    self.seq += 1;
                    self.history.push(Record {
                        seq: self.seq,
                        id: "undo".into(),
                        params: json!({ "undid": seq }),
                    });
                    self.changed();
                    Ok(json!({ "undone": id, "seq": seq }))
                }
                None => Err(Error::new("not_found", "", "nothing to undo")),
            },
            "history" => ser(&self.history),
            "session.disclosure" => {
                self.disclosure = if s(params, "mode") == "blind" {
                    Disclosure::Blind
                } else {
                    Disclosure::Open
                };
                ser(&json!({"mode": self.disclosure}))
            }
            "source.make" => {
                let recipe = params.get("recipe").cloned().unwrap_or(Value::Null);
                let r: crate::made::Recipe = body("recipe", &recipe)?;
                let (like, la) = self.arrays(&r.like)?;
                if crate::made::is_made(like) {
                    return Err(Error::invalid(
                        "recipe.like",
                        "a made series takes its time axis from a data source, not a made one",
                    ));
                }
                let (desc, arrays) = crate::made::make(&r, &recipe, like, la)?;
                let desc = serde_json::to_value(&desc)
                    .map_err(|e| Error::invalid("recipe", e.to_string()))?;
                self.add_source(&json!({ "source": desc }), arrays)
            }
            "source.remove" => {
                let sid = s(params, "id");
                if !self.project.sources.contains_key(sid) {
                    return Err(not_found("id", &format!("source {sid}")));
                }
                if self
                    .project
                    .plans
                    .values()
                    .any(|p| p.sources().contains(&sid))
                {
                    return Err(Error::invalid("id", "a plan uses this source"));
                }
                if self
                    .project
                    .charts
                    .values()
                    .any(|c| matches!(&c.data, DataRef::Source { source, .. } if source == sid))
                {
                    return Err(Error::invalid("id", "a chart uses this source"));
                }
                // The arrays stay while an undo snapshot names them (record() runs changed()).
                self.project.sources.remove(sid);
                Ok(json!({"removed": sid}))
            }
            "source.list" => {
                let list: Vec<Value> = self
                    .project
                    .sources
                    .values()
                    .map(|d| json!({"id": d.id, "kind": d.kind, "variables": d.variables.keys().collect::<Vec<_>>(), "sites": d.sites.len(), "attached": d.hash.as_deref().is_some_and(|h| self.store.contains(h))}))
                    .collect();
                Ok(json!({"sources": list}))
            }
            "source.profile" => {
                let prof = self.profile_grid(s(params, "id"), s(params, "variable"))?.1;
                Ok(self.blind_profile(prof))
            }
            "plan.set" => {
                let name = s(params, "name").to_string();
                let mut doc = pr("plan").clone();
                if doc.get("kind").and_then(Value::as_str) == Some("take/1") {
                    sg_core::take::upgrade(&mut doc)?;
                }
                let p: Plan = body("plan", &doc)?;
                p.validate()?;
                if let Plan::Take(t) = &p {
                    for (i, sh) in t.shapers.iter().enumerate() {
                        if !self.project.sources.contains_key(sh.source()) {
                            return Err(not_found(
                                &format!("plan.shapers[{i}].source"),
                                &format!("source {} in the project", sh.source()),
                            ));
                        }
                    }
                }
                if let Plan::Take(t) = &p {
                    self.check_take_sources(t)?;
                }
                match p.source() {
                    Some(src) if !self.project.sources.contains_key(src) => {
                        return Err(not_found(
                            "plan.source",
                            &format!("source {src} in the project"),
                        ));
                    }
                    None => {
                        return Err(Error::new(
                            "missing_param",
                            "plan.source",
                            "a project plan names its source",
                        ));
                    }
                    _ => {}
                }
                let kind = p.kind();
                // A take set afresh starts its log again; a piece plan has none.
                if matches!(p, Plan::Take(_)) {
                    self.project.takes.insert(name.clone(), TakeLog::default());
                } else {
                    self.project.takes.remove(&name);
                }
                self.project.plans.insert(name.clone(), p);
                Ok(json!({"name": name, "kind": kind}))
            }
            "take.op" => {
                let ops: Vec<Op> = body("ops", pr("ops"))?;
                let by = self.by();
                self.take_op(by, s(params, "take"), rev_of(params)?, ops)
            }
            "take.undo" => {
                let by = self.by();
                self.take_undo(by, s(params, "take"), rev_of(params)?)
            }
            "take.log" => {
                let t = s(params, "take");
                let log = self
                    .project
                    .takes
                    .get(t)
                    .ok_or_else(|| not_found("take", &format!("take {t}")))?;
                let after = params.get("after").and_then(Value::as_u64).unwrap_or(0);
                Ok(json!({"take": t, "rev": log.rev,
                    "log": log.log.iter().filter(|r| r.rev > after).collect::<Vec<_>>()}))
            }
            "take.export" => self.edit_log(s(params, "take")),
            "plan.lift" => {
                let (from, to) = (s(params, "name"), s(params, "as").to_string());
                if self.project.plans.contains_key(&to) {
                    return Err(Error::new(
                        "exists",
                        "as",
                        format!("plan {to} exists; choose another name"),
                    ));
                }
                let take = match self.project.plans.get(from) {
                    Some(Plan::SnowCourse(p)) => sg_score::take::lift::snow(p, &to)?,
                    Some(Plan::DailySeries(p)) => sg_score::take::lift::daily(p, &to),
                    Some(Plan::Take(_)) => {
                        return Err(Error::invalid("name", "that plan is already a take"));
                    }
                    None => return Err(not_found("name", &format!("plan {from}"))),
                };
                take.validate()?;
                self.project
                    .plans
                    .insert(to.clone(), Plan::Take(Box::new(take)));
                self.project.takes.insert(to.clone(), TakeLog::default());
                Ok(json!({"name": to, "kind": "take/1", "from": from}))
            }
            "plan.get" => {
                let n = s(params, "name");
                ser(self
                    .project
                    .plans
                    .get(n)
                    .ok_or_else(|| not_found("name", &format!("plan {n}")))?)
            }
            "score.build" if params.get("plain").and_then(Value::as_bool) == Some(true) => {
                let sc = self.plain_score(s(params, "plan"))?;
                Ok(json!({"score": ser(&sc)?, "plain": true}))
            }
            "take.made" => {
                let name = s(params, "take");
                let Some(Plan::Take(t)) = self.project.plans.get(name) else {
                    return Err(not_found("take", &format!("take {name}")));
                };
                let (_, parts) = self.plain_take(t)?;
                Ok(json!({"take": name, "made": parts}))
            }
            "score.build" => {
                let sc = self.score_cached(s(params, "plan"))?;
                let cast = sg_score::cast::check(&sc);
                let mut out = json!({"score": ser(&*sc)?, "cast_check": ser(&cast)?});
                // A take with measures says where they fall: its steps in a measure, and how many
                // of the table's steps come before the first one played.
                if let Some(Plan::Take(t)) = self.project.plans.get(s(params, "plan")) {
                    let t = t.clone();
                    if t.clock.measure_steps.is_some() {
                        let parts = self.take_parts(&t)?;
                        if let Some((k, first)) = sg_score::take::measure_place(&t, &parts)? {
                            out["measure"] = json!({"steps": k, "first_step": first});
                        }
                    }
                    // The chord loop's place at each played step (loop, degree played), for the
                    // chord lane. Not with values hidden: the loops follow the data.
                    if t.harmony.chord_loop.is_some() && self.disclosure != Disclosure::Blind {
                        let parts = self.take_parts(&t)?;
                        out["loop"] = json!(sg_score::take::loop_place(&t, &parts)?);
                    }
                }
                Ok(out)
            }
            "score.describe" => {
                let sc = self.score_cached(s(params, "plan"))?;
                let i = params["bar"].as_u64().unwrap_or(0) as usize;
                let words = sg_score::describe::bar(&sc, i, self.disclosure).ok_or_else(|| {
                    Error::new(
                        "out_of_bounds",
                        "bar",
                        format!("the score has {} bars", sc.bars.len()),
                    )
                })?;
                // The panel and the listening guide come with the words, so the page
                // holds no piece's words.
                let panel = sg_score::describe::panel(&sc, i, self.disclosure);
                Ok(
                    json!({"bar": i, "label": sc.bars[i].label, "words": words, "mode": self.disclosure,
                    "panel": panel, "legend_lines": sg_score::describe::legend(&sc),
                    "voice_noun": sc.voice_noun, "value_words": sc.value_words, "summary_words": sc.summary_words}),
                )
            }
            "eda.views" => {
                let (src, var) = (s(params, "source"), s(params, "variable"));
                let rec = self.record_of(src, var)?;
                let start = params["year_start_month"].as_u64().unwrap_or(1) as u8;
                let mode = self.disclosure;
                let mut views = vec![eda::coverage(&rec, start, mode)?];
                // A status strip needs a standard calendar; without one the coverage chart stands.
                // Any other refusal (too many runs) is the caller's to see.
                if rec.standard_calendar {
                    views.push(eda::gaps(&rec)?);
                }
                views.push(eda::distribution(&rec, mode)?);
                if let Some(plan) = params.get("plan").and_then(Value::as_str) {
                    let sc = self.score_cached(plan)?;
                    if !sc.sources.contains_key(src) {
                        return Err(Error::invalid("plan", "that plan reads another source"));
                    }
                    views.push(eda::series(&sc, mode)?);
                    if let Some(v) = eda::pair(&sc, mode)? {
                        views.push(v);
                    }
                }
                ser(&json!({"source": src, "variable": var, "mode": mode, "views": views}))
            }
            "take.sources" => {
                let Some(Plan::Take(t)) = self.project.plans.get(s(params, "name")) else {
                    return Err(not_found("name", &format!("take {}", s(params, "name"))));
                };
                let mut ids: Vec<&str> = t.shapers.iter().map(|sh| sh.source()).collect();
                ids.sort_unstable();
                ids.dedup();
                let refs = ids
                    .iter()
                    .map(|id| self.source_ref(id))
                    .collect::<Result<Vec<_>, _>>()?;
                Ok(json!({"sources": refs}))
            }
            "table.read" => {
                let decimal = match params.get("decimal").and_then(Value::as_str) {
                    Some("point") => Some(sg_core::table::Decimal::Point),
                    Some("comma") => Some(sg_core::table::Decimal::Comma),
                    _ => None,
                };
                let delimiter = params
                    .get("delimiter")
                    .and_then(Value::as_str)
                    .and_then(|d| d.chars().next());
                let t = sg_core::table::read(
                    s(params, "text"),
                    &sg_core::table::Options {
                        delimiter,
                        decimal,
                        ..Default::default()
                    },
                )?;
                let (cols, questions) = sg_core::table::profile(&t);
                let mut out = json!({"delimiter": t.delimiter.to_string(), "decimal": t.decimal, "header": t.header, "rows": t.rows.len(),
                    "lines": [t.lines.first(), t.lines.last()], "columns": cols, "notes": t.notes, "questions": questions});
                // With values hidden: counts, gaps and forms only; no rows, numbers or ranges.
                if self.disclosure == Disclosure::Blind {
                    for c in out["columns"].as_array_mut().into_iter().flatten() {
                        c["lowest"] = Value::Null;
                        c["highest"] = Value::Null;
                    }
                } else {
                    let cell = |c: &sg_core::table::Cell| match c {
                        sg_core::table::Cell::Empty => Value::Null,
                        sg_core::table::Cell::Number(v) => json!(v),
                        sg_core::table::Cell::Text(x) => json!(x),
                    };
                    out["head"] = json!(
                        t.rows
                            .iter()
                            .take(5)
                            .map(|r| r.iter().map(cell).collect::<Vec<_>>())
                            .collect::<Vec<_>>()
                    );
                    // Each column's numbers in row order, at most NUMBERS_SHOWN of them evenly
                    // spaced: the strip draws 320 and Hear plays 200, so an 80 MB table never
                    // crosses into the page whole.
                    let n = t.rows.len();
                    let take = n.min(NUMBERS_SHOWN);
                    let at = |k: usize| {
                        if take <= 1 {
                            0
                        } else {
                            // In 64 bits: on wasm32, k * (n - 1) overflows past about 2.1 million rows.
                            (k as u64 * (n as u64 - 1) / (take as u64 - 1)) as usize
                        }
                    };
                    out["numbers"] = json!(
                        (0..t.header.len())
                            .map(|j| (0..take)
                                .map(|k| match t.rows[at(k)][j] {
                                    sg_core::table::Cell::Number(v) => json!(v),
                                    _ => Value::Null,
                                })
                                .collect::<Vec<_>>())
                            .collect::<Vec<_>>()
                    );
                    out["numbers_every"] = json!(if take > 1 {
                        (n - 1) as f64 / (take - 1) as f64
                    } else {
                        1.0
                    });
                }
                Ok(out)
            }
            "table.source" => {
                let a: sg_core::import::Answers = serde_json::from_value(pr("answers").clone())
                    .map_err(|e| Error::invalid("answers", format!("not answers: {e}")))?;
                Ok(json!({"source": sg_core::import::to_source(s(params, "text"), &a)?}))
            }
            "take.blank" => {
                let ids: Vec<String> = pr("sources")
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .filter_map(|x| x.get("id").and_then(Value::as_str).map(String::from))
                            .collect()
                    })
                    .unwrap_or_default();
                if ids.is_empty() || ids.len() > 16 {
                    return Err(Error::invalid("sources", "1 to 16 sources, each {id}"));
                }
                let mut opened = Vec::new();
                for id in &ids {
                    let (d, a) = self.arrays(id)?;
                    let tv = d
                        .variables
                        .iter()
                        .find(|(_, v)| {
                            v.dims.len() == 1
                                && v.units.as_deref().is_some_and(|u| u.contains(" since "))
                        })
                        .map(|(k, _)| k.clone())
                        .ok_or_else(|| {
                            Error::invalid(
                                format!("source {id}"),
                                "no time variable (\"<unit> since <date>\", one dimension)",
                            )
                        })?;
                    let (units, calendar, t) = self.time(d, a, &tv)?;
                    opened.push(crate::blank::Opened {
                        d,
                        time_var: tv,
                        units,
                        calendar,
                        t,
                    });
                }
                let opt = |k: &str| pr(k).as_str().map(String::from);
                crate::blank::blank(
                    &opened,
                    &crate::blank::Ask {
                        by: opt("by"),
                        from: opt("from"),
                        to: opt("to"),
                    },
                )
            }
            "take.fields" => {
                if self.disclosure == Disclosure::Blind {
                    return Err(Error::new(
                        "denied",
                        "field",
                        "the numbers are hidden while marking by ear",
                    ));
                }
                let name = s(params, "take");
                let Some(Plan::Take(t)) = self.project.plans.get(name) else {
                    return Err(not_found("take", &format!("take {name}")));
                };
                let parts = self.take_parts(t)?;
                if params.get("field").is_none_or(|f| f.is_null()) {
                    let list: Vec<Value> = sg_score::take::field_list(t, &parts)?
                        .into_iter()
                        .map(|(name, shape)| match shape {
                            Some((fv, n)) => json!({"name": name, "first_voice": fv, "voices": n}),
                            None => json!({"name": name, "voices": null}),
                        })
                        .collect();
                    return Ok(json!({"take": name, "fields": list}));
                }
                let (labels, rows) = sg_score::take::field_view(t, &parts, s(params, "field"))?;
                let rows: Vec<Value> = rows
                    .into_iter()
                    .map(|(v, xs)| json!({"voice": v, "values": xs}))
                    .collect();
                Ok(
                    json!({"take": name, "field": s(params, "field"), "labels": labels, "rows": rows}),
                )
            }
            "field.describe" => {
                let name = s(params, "take");
                let Some(Plan::Take(t)) = self.project.plans.get(name) else {
                    return Err(not_found("take", &format!("take {name}")));
                };
                let doc =
                    serde_json::to_value(t).map_err(|e| Error::invalid("take", e.to_string()))?;
                let d = crate::describe::Describe {
                    take: &doc,
                    sources: &self.project.sources,
                };
                let shown = self.disclosure != Disclosure::Blind;
                let fields: Vec<Value> = match params.get("fields").and_then(Value::as_array) {
                    Some(list) => list
                        .iter()
                        .map(|f| d.all(f.get("field").and_then(Value::as_str).unwrap_or(""), shown))
                        .collect(),
                    None => vec![d.all(s(params, "field"), shown)],
                };
                Ok(json!({"take": name, "fields": fields}))
            }
            "score.events" => {
                let sc = self.score_cached(s(params, "plan"))?;
                let (t0, t1) = (
                    params["t0"].as_f64().unwrap_or(0.0),
                    params["t1"].as_f64().unwrap_or(0.0),
                );
                ser(&sg_score::transport::events_between(&sc, t0, t1))
            }
            "score.export_v2" => ser(&self.export_v2(s(params, "plan"))?),
            "render.set" => {
                let r: RenderSpec = body("render", pr("render"))?;
                r.validate()?;
                self.project.render = Some(r);
                Ok(json!({"ok": true}))
            }
            "render.get" => ser(&self.project.render),
            "chart.set" => {
                let c: ChartSpec = body("chart", pr("chart"))?;
                c.validate()?;
                match &c.data {
                    DataRef::Score { plan } if !self.project.plans.contains_key(plan) => {
                        return Err(not_found("chart.data.plan", &format!("plan {plan}")));
                    }
                    DataRef::Source { source, .. }
                        if !self.project.sources.contains_key(source) =>
                    {
                        return Err(not_found("chart.data.source", &format!("source {source}")));
                    }
                    _ => {}
                }
                // Compile once now, so a chart that cannot be drawn is refused when it is set.
                compile(&c, &self.grid(&c.data)?, self.disclosure)?;
                let id = c.id.clone();
                self.project.charts.insert(id.clone(), c);
                Ok(json!({"id": id}))
            }
            "chart.profile" => {
                let (src, var) = (
                    s(params, "source").to_string(),
                    s(params, "variable").to_string(),
                );
                let (grid, prof) = self.profile_grid(&src, &var)?;
                let mk = |suffix: &str, kind: ChartKind, title: String| ChartSpec {
                    schema: sg_core::chart::SCHEMA.into(),
                    id: format!("{src}.{var}.{suffix}"),
                    kind,
                    data: DataRef::Source {
                        source: src.clone(),
                        variable: var.clone(),
                    },
                    title,
                    units: Some("observed steps in the year".into()),
                    relative: false,
                    y_scale: None,
                };
                // Coverage first: who was measured comes before any value.
                let charts = [
                    mk(
                        "coverage",
                        ChartKind::CoverageBar,
                        format!("Sites with any {var} observation, by year"),
                    ),
                    mk(
                        "observed",
                        ChartKind::SeriesHeatmap,
                        format!("Observed {var} steps per site and year"),
                    ),
                ];
                let mut ids = Vec::new();
                for c in charts {
                    compile(&c, &grid, self.disclosure)?;
                    ids.push(c.id.clone());
                    self.project.charts.insert(c.id.clone(), c);
                }
                Ok(json!({"charts": ids, "profile": self.blind_profile(prof)}))
            }
            "chart.export" => {
                let cid = s(params, "id");
                let c = self
                    .project
                    .charts
                    .get(cid)
                    .ok_or_else(|| not_found("id", &format!("chart {cid}")))?;
                ser(&compile(c, &self.grid(&c.data)?, self.disclosure)?)
            }
            other => {
                let _ = obj(params);
                Err(Error::new("unknown_command", other, "no such command"))
            }
        }
    }
}

/// Valid values per site (or per variable for 1-D), for `source.add`'s reply.
fn coverage(d: &SourceDescriptor, a: &Arrays) -> Value {
    let mut out = serde_json::Map::new();
    for (name, v) in &d.variables {
        // A bad attribute is refused where the variable is read; here it counts no value.
        let valid = Valid::of(v).unwrap_or(Valid {
            fill: None,
            min: Some(f64::INFINITY),
        });
        let x = a[name].to_f64();
        let ok = |i: usize| valid.ok(x[i]);
        let shape = d.shape(name).unwrap_or_default();
        let val = match (shape.as_slice(), d.site_dim.as_deref()) {
            ([ns, nt], Some(sd)) if v.dims[0] == sd => {
                json!((0..*ns).map(|s| json!({"site": d.sites[s].id, "observed": (0..*nt).filter(|t| ok(s * nt + t)).count(), "steps": nt})).collect::<Vec<_>>())
            }
            _ => json!({"observed": (0..x.len()).filter(|i| ok(*i)).count(), "steps": x.len()}),
        };
        out.insert(name.clone(), val);
    }
    Value::Object(out)
}

/// The 0.4 parts inside a take's open parts, each with where it is and what it sits on (a
/// track's kind of emitter, a region's span), gathered so an agent's edit can be checked to
/// leave them as they were: a part moved to another track or span by a change of id or edges is
/// a change. Only parts set to something other than their default count, so adding or moving a
/// track that has none is not a change.
fn new_parts(doc: &Value) -> Vec<(String, Value)> {
    let mut out = Vec::new();
    // Unset, false (a bass) and 0 (an octave) are the defaults; a bass offset of 0 is a choice.
    let set = |v: Option<&Value>| -> Option<Value> {
        v.filter(|v| !matches!(v, Value::Null | Value::Bool(false)))
            .cloned()
    };
    if let Some(v) = set(doc.pointer("/clock/pace")) {
        out.push(("pace".into(), v));
    }
    if let Some(v) = set(doc.pointer("/mix")) {
        out.push(("mix".into(), v));
    }
    for (k, list) in ["/harmony/progression", "/harmony/changes/modes"]
        .iter()
        .enumerate()
    {
        for c in doc
            .pointer(list)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            if let Some(v) = set(c.get("bass_offset")) {
                let at = json!([c.get("id"), c.get("from"), c.get("root_offset")]);
                out.push((format!("{k}:bass:{at}"), v));
            }
        }
    }
    for tr in doc
        .get("tracks")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let id = tr.get("id").and_then(Value::as_str).unwrap_or("");
        let kind = tr.pointer("/emitter/type").cloned().unwrap_or(Value::Null);
        for q in [
            "/strip/fade",
            "/strip/bright",
            "/emitter/bass",
            "/emitter/within",
            "/emitter/rotate_by",
            "/emitter/hits_read",
            "/sampler/by/spread/rotate_by",
            "/sampler/by/spread/hits_read",
            "/jitter",
        ] {
            // An empty turn list and reading hits at the measure are the defaults.
            let v = set(tr.pointer(q)).filter(|v| {
                !(v.as_object().is_some_and(|o| o.is_empty()) || v.as_str() == Some("measure"))
            });
            if let Some(v) = v {
                out.push((format!("{id}{q}"), json!([kind, v])));
            }
        }
        for r in tr
            .get("regions")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            if let Some(v) = set(r.get("octave")).filter(|v| v.as_f64() != Some(0.0)) {
                let rid = r.get("id").and_then(Value::as_str).unwrap_or("");
                out.push((
                    format!("{id}/{rid}/octave"),
                    json!([kind, r.get("from"), r.get("to"), v]),
                ));
            }
        }
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

fn at_undone(k: usize) -> Error {
    Error::invalid(
        format!("log.log[{k}].undone"),
        format!("entry {k}: undone differs from the file's"),
    )
}

/// A take's edit log holds at most this many entries (0.5 slice 0: on an invented 48-year weekly
/// take a replay costs about 9.5 ms an entry in the page, so 2,000 replay in about 19 s, and the
/// file is about 200 bytes an entry). At the cap an edit is refused in words.
pub const MAX_LOG: usize = 2000;

fn log_full(n: usize) -> Result<(), Error> {
    if n >= MAX_LOG {
        return Err(Error::invalid(
            "take",
            format!(
                "this take's edit log holds {MAX_LOG} edits, its most: save the take as a file and open it again to start a new log"
            ),
        ));
    }
    Ok(())
}

/// The edit log file's schema line.
pub const EDIT_LOG: &str = "sg-edit-log/1";

/// A take's content id for an edit log's base: FNV-1a over its JSON with every object's keys in
/// sorted order and numbers by their shortest form. Sorted here because the CLI keeps keys in
/// insertion order (a dependency turns on serde_json's `preserve_order` natively) and the page
/// sorts them, so the same take reads the same on both. Against accidents, not a security check.
pub fn take_hash(doc: &Value) -> String {
    fn eat(h: &mut store::Fnv, v: &Value) {
        match v {
            Value::Object(m) => {
                let mut k: Vec<&String> = m.keys().collect();
                k.sort();
                h.eat(b"{");
                for key in k {
                    h.eat(serde_json::to_string(key).unwrap_or_default().as_bytes());
                    h.eat(b":");
                    eat(h, &m[key]);
                    h.eat(b",");
                }
                h.eat(b"}");
            }
            Value::Array(a) => {
                h.eat(b"[");
                for x in a {
                    eat(h, x);
                    h.eat(b",");
                }
                h.eat(b"]");
            }
            x => h.eat(x.to_string().as_bytes()),
        }
    }
    let mut h = store::Fnv::new();
    h.eat(b"t1");
    eat(&mut h, doc);
    h.hex().replacen("fnv1a64:", "t1:", 1)
}
