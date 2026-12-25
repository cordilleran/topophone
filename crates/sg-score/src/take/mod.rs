//! The take compiler: shaped parts in, a score out (`sg-score/5`). Shapers
//! make a step table (`shape`); the take's `derive` list adds fields to it; each track's emitter
//! turns fields into events, pitched through the harmony lane; the strip sets level, pan, mute
//! and solo, and the cap thins what is left. `lift` writes today's piece plans as takes, and
//! their heard events are the gate: a lifted plan must sound as the piece does.
pub mod lift;
pub mod shape;
mod timeline;
use timeline::Timeline;

use crate::util::{degree_midi, ranks};
use serde_json::{Value, json};
use sg_core::Error;
use sg_core::score::{
    Bar, Drone, Hit, Note, SCHEMA_TAKE, Score, Texture, TrackInfo, VoiceInfo, f32_dec,
};
use sg_core::take::{
    Binding, Count, Density, Derive, Ease, Emitter, Fader, HitsRead, Num, Order, Over, Pan,
    Predicate, Stat, Take, Within,
};
use sg_timeseries::median;
use std::collections::BTreeMap;

/// One event of an event table: its step, its place within the step (0 to 1), its voice (a
/// score voice index, or none) and its own fields.
#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    pub step: usize,
    pub frac: f64,
    pub voice: Option<usize>,
    pub fields: BTreeMap<String, f64>,
}

/// A field of the step table: per voice (`data[local voice][step]`, for the voices from
/// `first_voice`), or one value per step.
#[derive(Debug, Clone, PartialEq)]
pub enum Field {
    Voice {
        first_voice: usize,
        data: Vec<Vec<Option<f64>>>,
    },
    Step(Vec<Option<f64>>),
}

/// What one shaper hands the compiler.
#[derive(Debug, Clone)]
pub struct Part {
    pub id: String,
    pub plan_kind: &'static str,
    pub labels: Vec<String>,
    pub voices: Vec<VoiceInfo>,
    /// By local name (`apr1`); the compiler names them `<id>.<name>`.
    pub voice_fields: BTreeMap<String, Vec<Vec<Option<f64>>>>,
    pub step_fields: BTreeMap<String, Vec<Option<f64>>>,
    /// A curve per step (the pillow's daily snow), NaN where unobserved.
    pub curves: BTreeMap<String, Vec<Option<Vec<f32>>>>,
    pub value_words: String,
    pub summary_words: String,
    pub voice_noun: String,
    pub piece: serde_json::Map<String, Value>,
    pub sources: BTreeMap<String, String>,
}

/// Per voice, per step.
type Rows = [Vec<Option<f64>>];
/// A field's rows with its first voice (`None` for a step field).
type OwnedRows = (Option<usize>, Vec<Vec<Option<f64>>>);

/// The step table every derive step and track reads.
#[derive(Debug, Clone, Default)]
pub struct Table {
    pub labels: Vec<String>,
    pub voices: Vec<VoiceInfo>,
    pub fields: BTreeMap<String, Field>,
    pub curves: BTreeMap<String, Vec<Option<Vec<f32>>>>,
    pub events: BTreeMap<String, Vec<Event>>,
    /// Per event table: the voices its events belong to (first, count), and its field names.
    pub event_meta: BTreeMap<String, ((usize, usize), Vec<String>)>,
    /// Steps in a measure, when the take's clock has measures.
    pub measure: Option<usize>,
}

fn names(t: &Table) -> String {
    let mut v: Vec<&str> = t
        .fields
        .keys()
        .chain(t.events.keys())
        .map(|s| s.as_str())
        .collect();
    v.truncate(40);
    v.join(", ")
}

impl Table {
    fn field(&self, path: &str, name: &str) -> Result<&Field, Error> {
        self.fields.get(name).ok_or_else(|| {
            Error::invalid(
                path,
                format!("no field {name}; the table has: {}", names(self)),
            )
        })
    }
    fn voice_field(&self, path: &str, name: &str) -> Result<(usize, &Rows), Error> {
        match self.field(path, name)? {
            Field::Voice { first_voice, data } => Ok((*first_voice, data)),
            Field::Step(_) => Err(Error::invalid(
                path,
                format!("{name} is one value per step; this needs a value per voice"),
            )),
        }
    }
    /// A field as rows: a voice field's rows, or a step field as one row (`None` voice), so a
    /// layer's Fit or Usual works on a step field too.
    fn rows(&self, path: &str, name: &str) -> Result<OwnedRows, Error> {
        Ok(match self.field(path, name)? {
            Field::Voice { first_voice, data } => (Some(*first_voice), data.clone()),
            Field::Step(d) => (None, vec![d.clone()]),
        })
    }
    /// A step field, or a field of one voice (one site: a covariate such as day length), which
    /// is one value per step too.
    fn step_field(&self, path: &str, name: &str) -> Result<&[Option<f64>], Error> {
        match self.field(path, name)? {
            Field::Step(d) => Ok(d),
            Field::Voice { data, .. } if data.len() == 1 => Ok(&data[0]),
            Field::Voice { .. } => Err(Error::invalid(
                path,
                format!("{name} is per voice; this needs one value per step"),
            )),
        }
    }
    /// A value at a voice (score index) and step: a voice field at that voice, or a step field.
    fn at(&self, name: &str, voice: Option<usize>, step: usize) -> Option<f64> {
        match self.fields.get(name)? {
            Field::Step(d) => d.get(step).copied().flatten(),
            Field::Voice { first_voice, data } => {
                let v = voice?.checked_sub(*first_voice)?;
                data.get(v)?.get(step).copied().flatten()
            }
        }
    }
    /// Checks that a field can be read where it is used: a step field anywhere; a voice field
    /// only over the same voices (`shape`), never in a step context.
    fn check_shape(
        &self,
        path: &str,
        name: &str,
        shape: Option<(usize, usize)>,
    ) -> Result<(), Error> {
        match (self.field(path, name)?, shape) {
            (Field::Step(_), _) => Ok(()),
            (Field::Voice { first_voice, data }, Some(sh)) if (*first_voice, data.len()) == sh => {
                Ok(())
            }
            (Field::Voice { .. }, Some(_)) => Err(Error::invalid(
                path,
                format!(
                    "{name} belongs to other voices than this track's; read a step field, or a field of the same shaper"
                ),
            )),
            (Field::Voice { .. }, None) => Err(Error::invalid(
                path,
                format!("{name} is per voice; this needs one value per step"),
            )),
        }
    }
}

fn stat(s: Stat, xs: &[f64]) -> Option<f64> {
    if xs.is_empty() {
        return if s == Stat::Count { Some(0.0) } else { None };
    }
    Some(match s {
        Stat::Median => median(xs)?,
        Stat::Mean => xs.iter().sum::<f64>() / xs.len() as f64,
        Stat::Min => xs.iter().copied().fold(f64::INFINITY, f64::min),
        Stat::Max => xs.iter().copied().fold(f64::NEG_INFINITY, f64::max),
        Stat::Count => xs.len() as f64,
    })
}

/// Applies one field-to-field map to a voice or step field, keeping its shape.
fn map_field(f: &Field, g: impl Fn(&[Option<f64>]) -> Vec<Option<f64>>) -> Field {
    match f {
        Field::Voice { first_voice, data } => Field::Voice {
            first_voice: *first_voice,
            data: data.iter().map(|r| g(r)).collect(),
        },
        Field::Step(d) => Field::Step(g(d)),
    }
}

/// Rows back into a field: per voice, or the one row of a step field.
fn from_rows(fv: Option<usize>, mut out: Vec<Vec<Option<f64>>>) -> Field {
    match fv {
        Some(first_voice) => Field::Voice {
            first_voice,
            data: out,
        },
        None => Field::Step(out.pop().unwrap_or_default()),
    }
}

fn derive(
    t: &mut Table,
    d: &Derive,
    path: &str,
    play: &std::ops::Range<usize>,
) -> Result<(), Error> {
    let n = t.labels.len();
    let steps = |o: Over| if o == Over::Play { play.clone() } else { 0..n };
    match d {
        Derive::Baseline {
            id,
            of,
            stat: s,
            over,
        } => {
            let (fv, data) = t.rows(&format!("{path}.of"), of)?;
            let r = steps(*over);
            let out = data
                .iter()
                .map(|row| {
                    let xs: Vec<f64> = row[r.clone()].iter().flatten().copied().collect();
                    vec![stat(*s, &xs); n]
                })
                .collect();
            t.fields.insert(id.clone(), from_rows(fv, out));
        }
        Derive::Ratio {
            id,
            of,
            to,
            on_zero,
            refuse_zero,
        } => {
            let f = t.field(&format!("{path}.of"), of)?.clone();
            let shape = match &f {
                Field::Voice { first_voice, data } => Some((*first_voice, data.len())),
                Field::Step(_) => None,
            };
            t.check_shape(&format!("{path}.to"), to, shape)?;
            // A layer's share of a usual value at or below zero has no meaning: it is refused in
            // words, never played as silence. A take's own ratio keeps its declared rule.
            if *refuse_zero && on_zero.is_none() {
                let voices: Vec<Option<usize>> = match &f {
                    Field::Voice { first_voice, data } => {
                        (0..data.len()).map(|v| Some(first_voice + v)).collect()
                    }
                    Field::Step(_) => vec![None],
                };
                for v in voices {
                    if let Some(b) = (0..n).find_map(|i| t.at(to, v, i).filter(|b| *b <= 0.0)) {
                        return Err(Error::invalid(
                            format!("{path}.to"),
                            format!(
                                "a share of the usual value needs a usual value above zero; here it is {b}: a field centred on zero (an anomaly, a component, a difference) is better heard as it is, or fitted"
                            ),
                        ));
                    }
                }
            }
            let out = match &f {
                Field::Voice { first_voice, data } => Field::Voice {
                    first_voice: *first_voice,
                    data: (0..data.len())
                        .map(|v| {
                            (0..n)
                                .map(|i| {
                                    ratio(data[v][i], t.at(to, Some(first_voice + v), i), *on_zero)
                                })
                                .collect()
                        })
                        .collect(),
                },
                Field::Step(data) => Field::Step(
                    (0..n)
                        .map(|i| ratio(data[i], t.at(to, None, i), *on_zero))
                        .collect(),
                ),
            };
            t.fields.insert(id.clone(), out);
        }
        Derive::Sum { id, of, to, mul } => {
            let f = t.field(&format!("{path}.of"), of)?.clone();
            let shape = match &f {
                Field::Voice { first_voice, data } => Some((*first_voice, data.len())),
                Field::Step(_) => None,
            };
            t.check_shape(&format!("{path}.to"), to, shape)?;
            let add = |x: Option<f64>, v: Option<usize>, i: usize| Some(x? + t.at(to, v, i)? * mul);
            let out = match &f {
                Field::Voice { first_voice, data } => Field::Voice {
                    first_voice: *first_voice,
                    data: data
                        .iter()
                        .enumerate()
                        .map(|(v, r)| {
                            (0..n)
                                .map(|i| add(r[i], Some(first_voice + v), i))
                                .collect()
                        })
                        .collect(),
                },
                Field::Step(data) => Field::Step((0..n).map(|i| add(data[i], None, i)).collect()),
            };
            t.fields.insert(id.clone(), out);
        }
        Derive::Reduce { id, of, stat: s } => {
            let (_, data) = t.voice_field(&format!("{path}.of"), of)?;
            let out = (0..n)
                .map(|i| {
                    let xs: Vec<f64> = data.iter().filter_map(|r| r[i]).collect();
                    stat(*s, &xs)
                })
                .collect();
            t.fields.insert(id.clone(), Field::Step(out));
        }
        Derive::Rescale {
            id,
            of,
            log,
            over,
            digits,
        } => {
            let (fv, data) = t.rows(&format!("{path}.of"), of)?;
            let place = |x: f64| {
                if *log {
                    x.max(f64::MIN_POSITIVE).ln()
                } else {
                    x
                }
            };
            let r = steps(*over);
            // ln can differ in the last bit across targets: a log scale is always rounded.
            let digits = digits.or(log.then_some(9));
            let mut out = Vec::with_capacity(data.len());
            for row in &data {
                let xs: Vec<f64> = row[r.clone()].iter().flatten().copied().collect();
                if xs.is_empty() {
                    out.push(vec![None; n]);
                    continue;
                }
                if *log && row.iter().flatten().any(|x| *x <= 0.0) {
                    return Err(Error::invalid(
                        format!("{path}.log"),
                        "a voice has values at or below 0; use log false",
                    ));
                }
                let lo = xs.iter().map(|x| place(*x)).fold(f64::INFINITY, f64::min);
                let hi = xs
                    .iter()
                    .map(|x| place(*x))
                    .fold(f64::NEG_INFINITY, f64::max);
                let span = hi - lo;
                let mut o = Vec::with_capacity(n);
                for x in row {
                    let Some(x) = x else {
                        o.push(None);
                        continue;
                    };
                    if !span.is_finite() {
                        return Err(Error::invalid(
                            path,
                            "the range is too wide to place values",
                        ));
                    }
                    let v = if span > 0.0 {
                        ((place(*x) - lo) / span).clamp(0.0, 1.0)
                    } else {
                        0.5
                    };
                    o.push(Some(match digits {
                        Some(k) => {
                            let p = 10f64.powi(i32::from(k));
                            (v * p).round() / p
                        }
                        None => v,
                    }));
                }
                out.push(o);
            }
            t.fields.insert(id.clone(), from_rows(fv, out));
        }
        Derive::Smooth {
            id,
            of,
            window,
            centred,
            stat: st,
        } => {
            let f = t.field(&format!("{path}.of"), of)?;
            let (w, st) = (*window, st.unwrap_or(Stat::Mean));
            let out = map_field(f, |r| {
                (0..r.len())
                    .map(|i| {
                        r[i]?;
                        let (a, b) = if *centred {
                            (i.saturating_sub(w / 2), (i + w - w / 2).min(r.len()))
                        } else {
                            ((i + 1).saturating_sub(w), i + 1)
                        };
                        let xs: Vec<f64> = r[a..b].iter().flatten().copied().collect();
                        stat(st, &xs)
                    })
                    .collect()
            });
            t.fields.insert(id.clone(), out);
        }
        Derive::Rank { id, of, over } => {
            let f = t.field(&format!("{path}.of"), of)?;
            let r = steps(*over);
            let out = map_field(f, |row| {
                let mut xs: Vec<f64> = row[r.clone()].iter().flatten().copied().collect();
                xs.sort_by(f64::total_cmp);
                let m = xs.len();
                row.iter()
                    .map(|x| {
                        let x = (*x)?;
                        // No values in the steps ranked over: a gap, as Rescale gives.
                        if m == 0 {
                            return None;
                        }
                        if m < 2 {
                            return Some(0.5);
                        }
                        // Mid-rank, so ties share a place and a level voice sits at 0.5.
                        let below = xs.partition_point(|y| *y < x);
                        let upto = xs.partition_point(|y| *y <= x);
                        let r = (below + upto) as f64 / 2.0 - 0.5;
                        // Rounded so every target agrees, as a log rescale is.
                        Some(((r / (m - 1) as f64).clamp(0.0, 1.0) * 1e9).round() / 1e9)
                    })
                    .collect()
            });
            t.fields.insert(id.clone(), out);
        }
        Derive::Slice {
            id,
            of,
            above,
            below,
        } => {
            let f = t.field(&format!("{path}.of"), of)?;
            let out = map_field(f, |row| {
                let mut xs: Vec<f64> = row.iter().flatten().copied().collect();
                xs.sort_by(f64::total_cmp);
                let (Some(cut), top) =
                    (quantile(&xs, *above), below.and_then(|b| quantile(&xs, b)))
                else {
                    return vec![None; row.len()];
                };
                row.iter()
                    .map(|x| x.filter(|v| *v >= cut && top.is_none_or(|t| *v <= t)))
                    .collect()
            });
            t.fields.insert(id.clone(), out);
        }
        Derive::Crowd { id, of, above, exp } => {
            let p = format!("{path}.of");
            let Field::Voice { first_voice, data } = t.field(&p, of)?.clone() else {
                return Err(Error::invalid(
                    p,
                    "a crowd is counted across voices; read a per-voice field",
                ));
            };
            // A voice sounds at a step when its value is at or above `above` of the way from the
            // field's lowest value to its highest, over every voice and the whole record.
            let all = data.iter().flatten().flatten().copied();
            let (lo, hi) = all.fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), x| {
                (a.min(x), b.max(x))
            });
            let cut = lo + above * (hi - lo);
            let n = data.first().map_or(0, Vec::len);
            let count: Vec<usize> = (0..n)
                .map(|i| {
                    data.iter()
                        .filter(|r| r[i].is_some_and(|x| x >= cut))
                        .count()
                })
                .collect();
            let out = data
                .iter()
                .map(|r| {
                    (0..n)
                        .map(|i| {
                            let d = (count[i].max(1) as f64).powf(*exp);
                            r[i].map(|x| ((x / d) * 1e9).round() / 1e9)
                                .filter(|v| v.is_finite())
                        })
                        .collect()
                })
                .collect();
            t.fields.insert(
                id.clone(),
                Field::Voice {
                    first_voice,
                    data: out,
                },
            );
        }
        Derive::Diff { id, of, lag } => {
            let f = t.field(&format!("{path}.of"), of)?;
            let out = map_field(f, |r| {
                (0..r.len())
                    .map(|i| Some(r[i]? - r[i.checked_sub(*lag)?]?).filter(|v| v.is_finite()))
                    .collect()
            });
            t.fields.insert(id.clone(), out);
        }
        Derive::Affine { id, of, mul, add } => {
            let f = t.field(&format!("{path}.of"), of)?;
            let out = map_field(f, |r| {
                r.iter()
                    .map(|x| x.map(|x| x * mul + add).filter(|v| v.is_finite()))
                    .collect()
            });
            t.fields.insert(id.clone(), out);
        }
        Derive::Crossings {
            id,
            of,
            above,
            refractory,
        } => {
            let f = t.field(&format!("{path}.of"), of)?;
            let rows: Vec<(Option<usize>, &[Option<f64>])> = match f {
                Field::Voice { first_voice, data } => data
                    .iter()
                    .enumerate()
                    .map(|(v, r)| (Some(first_voice + v), r.as_slice()))
                    .collect(),
                Field::Step(d) => vec![(None, d.as_slice())],
            };
            let mut ev = Vec::new();
            for (voice, r) in rows {
                let mut last: Option<usize> = None;
                for i in 1..r.len() {
                    let (Some(a), Some(b)) = (r[i - 1], r[i]) else {
                        continue;
                    };
                    if a < *above && b >= *above && last.is_none_or(|l| i - l >= *refractory) {
                        last = Some(i);
                        ev.push(Event {
                            step: i,
                            frac: 0.0,
                            voice,
                            fields: BTreeMap::from([("value".to_string(), b)]),
                        });
                    }
                }
            }
            ev.sort_by_key(|e| (e.step, e.voice));
            let owner = match f {
                Field::Voice { first_voice, data } => (*first_voice, data.len()),
                Field::Step(_) => (0, 0),
            };
            t.events.insert(id.clone(), ev);
            t.event_meta
                .insert(id.clone(), (owner, vec!["value".to_string()]));
        }
        Derive::Bin { id, events } => {
            let ev = t.events.get(events).ok_or_else(|| {
                Error::invalid(
                    format!("{path}.events"),
                    format!("no event table {events}; the table has: {}", names(t)),
                )
            })?;
            let mut c = vec![0.0; n];
            for e in ev {
                if let Some(x) = c.get_mut(e.step) {
                    *x += 1.0;
                }
            }
            t.fields
                .insert(id.clone(), Field::Step(c.into_iter().map(Some).collect()));
        }
        Derive::OnDay { id, month, day } => {
            let md = format!("-{month:02}-{day:02}");
            let out = t
                .labels
                .iter()
                .map(|l| (l.len() == 10 && l.ends_with(&md)).then_some(1.0))
                .collect();
            t.fields.insert(id.clone(), Field::Step(out));
        }
        Derive::Measure {
            id,
            of,
            stat: s,
            min_count,
        } => {
            let ms = t.measure.ok_or_else(|| {
                Error::invalid(path, "a measure step needs take.clock.measure_steps")
            })?;
            let f = t.field(&format!("{path}.of"), of)?;
            let out = map_field(f, |r| {
                r.chunks(ms)
                    .flat_map(|c| {
                        let xs: Vec<f64> = c.iter().flatten().copied().collect();
                        let need = min_count.map_or(c.len(), |n| n as usize);
                        let v = if xs.len() >= need {
                            stat(*s, &xs)
                        } else {
                            None
                        };
                        std::iter::repeat_n(v, c.len())
                    })
                    .collect()
            });
            t.fields.insert(id.clone(), out);
        }
    }
    Ok(())
}

fn ratio(x: Option<f64>, b: Option<f64>, on_zero: Option<[f64; 2]>) -> Option<f64> {
    let (x, b) = (x?, b?);
    if b > 0.0 {
        let r = x / b;
        r.is_finite().then_some(r)
    } else {
        on_zero.map(|[pos, zero]| if x > 0.0 { pos } else { zero })
    }
}

/// `range[0] + (range[1] - range[0]) * t`, `t` the value's clamped place in the domain (flipped,
/// then raised to `curve`, then snapped to `levels`).
fn bind(b: &Binding, x: f64) -> f64 {
    let [d0, d1] = b.domain;
    let [r0, r1] = b.range;
    let mut u = ((x - d0) / (d1 - d0)).clamp(0.0, 1.0);
    if b.flip {
        u = 1.0 - u;
    }
    if let Some(c) = b.curve {
        // Rounded so every target agrees (powf may differ in the last bit).
        u = (u.powf(c) * 1e9).round() / 1e9;
    }
    if let Some(k) = b.levels.filter(|k| *k >= 2) {
        let k = f64::from(k - 1);
        u = (u * k).round() / k;
    }
    let v = r0 + (r1 - r0) * u;
    if b.round { v.round() } else { v }
}

struct Ctx<'a> {
    t: &'a Table,
    /// Event fields, read before the table's (an events emitter).
    ev: Option<&'a BTreeMap<String, f64>>,
    voice: Option<usize>,
    step: usize,
}

impl Ctx<'_> {
    fn get(&self, name: &str) -> Option<f64> {
        if let Some(x) = self.ev.and_then(|e| e.get(name)) {
            return Some(*x);
        }
        self.t.at(name, self.voice, self.step)
    }
    fn num(&self, n: &Num) -> Option<f64> {
        match n {
            Num::Fixed(x) => Some(*x),
            Num::Bind(b) => self.get(&b.field).map(|x| bind(b, x)),
        }
    }
    fn count(&self, c: &Count) -> Option<u32> {
        match c {
            Count::Fixed(k) => Some(*k),
            Count::Levels(l) => {
                let x = self.get(&l.field)?;
                Some(
                    l.base
                        .saturating_add(l.edges.iter().filter(|e| x >= **e).count() as u32),
                )
            }
        }
    }
    fn holds(&self, p: &Option<Predicate>) -> bool {
        p.as_ref().is_none_or(|p| p.test(self.get(&p.field)))
    }
}

/// The voices a track reads (first, count), or none for a step context (a hold, a kernel).
type Shape = Option<(usize, usize)>;

fn check_num(t: &Table, path: &str, n: &Option<Num>, shape: Shape) -> Result<(), Error> {
    if let Some(Num::Bind(b)) = n {
        t.check_shape(&format!("{path}.bind.field"), &b.field, shape)?;
    }
    Ok(())
}
fn check_pred(t: &Table, path: &str, p: &Option<Predicate>, shape: Shape) -> Result<(), Error> {
    if let Some(p) = p {
        t.check_shape(&format!("{path}.field"), &p.field, shape)?;
    }
    Ok(())
}
fn check_count(t: &Table, path: &str, c: &Count, shape: Shape) -> Result<(), Error> {
    if let Count::Levels(l) = c {
        t.check_shape(&format!("{path}.levels.field"), &l.field, shape)?;
    }
    Ok(())
}

/// Ranks of a run of voices in an order (ties keep the listed order). A voice with no
/// elevation cannot be ranked by elevation.
fn order_ranks(voices: &[VoiceInfo], o: Order, path: &str) -> Result<Vec<usize>, Error> {
    if o == Order::Elevation && voices.iter().any(|v| v.elevation_m.is_none()) {
        return Err(Error::invalid(
            path,
            "a voice has no elevation; order by listed, lon or lat",
        ));
    }
    // A place the source does not give is never ranked as if it were somewhere (sg-source-json/2).
    if (o == Order::Lon && voices.iter().any(|v| v.lon.is_none()))
        || (o == Order::Lat && voices.iter().any(|v| v.lat.is_none()))
    {
        return Err(Error::invalid(
            path,
            "a voice has no place; order by listed (or elevation, if every voice has one)",
        ));
    }
    let key = |v: &VoiceInfo| match o {
        Order::Listed => 0.0,
        Order::Elevation => v.elevation_m.unwrap_or(0.0),
        Order::Lon => v.lon.unwrap_or(0.0),
        Order::Lat => v.lat.unwrap_or(0.0),
    };
    Ok(ranks(&voices.iter().map(key).collect::<Vec<_>>()))
}

fn pans(voices: &[VoiceInfo], p: &Option<Pan>, path: &str) -> Result<Vec<f64>, Error> {
    let n = voices.len();
    Ok(match p {
        None => vec![0.0; n],
        Some(Pan::Fixed(x)) => vec![*x; n],
        Some(Pan::Spread(sp)) => order_ranks(voices, sp.order, path)?
            .into_iter()
            .map(|r| {
                if n > 1 {
                    sp.width * (2.0 * r as f64 / (n - 1) as f64 - 1.0)
                } else {
                    0.0
                }
            })
            .collect(),
    })
}

/// The scale and root at each step: the take's harmony, or the mode its changes pick.
fn harmony(take: &Take, t: &Table) -> Result<Vec<(u8, Vec<u8>)>, Error> {
    let h = &take.harmony;
    let n = t.labels.len();
    if !h.progression.is_empty() {
        // Each block from its step label to the next block's, in step order.
        let mut out = vec![(h.root_midi, h.scale.clone()); n];
        let mut last: Option<usize> = None;
        for (i, c) in h.progression.iter().enumerate() {
            let p = format!("take.harmony.progression[{i}].from");
            let at = step_at(&t.labels, &c.from, &p)?;
            if last.is_some_and(|q| at <= q) {
                return Err(Error::invalid(
                    &p,
                    "blocks run in step order, one per step at most",
                ));
            }
            last = Some(at);
            let end = h
                .progression
                .get(i + 1)
                .map(|d| {
                    step_at(
                        &t.labels,
                        &d.from,
                        &format!("take.harmony.progression[{}].from", i + 1),
                    )
                })
                .transpose()?
                .unwrap_or(n);
            let root = (i16::from(h.root_midi) + i16::from(c.root_offset)).clamp(0, 127) as u8;
            let sc = c.scale.clone().unwrap_or_else(|| h.scale.clone());
            for x in out.iter_mut().take(end.max(at)).skip(at) {
                *x = (root, sc.clone());
            }
        }
        return Ok(out);
    }
    let base = modes_of(take, t)?;
    let Some(lp) = h.chord_loop()? else {
        return Ok(base.into_iter().map(|(r, sc)| (r as u8, sc)).collect());
    };
    let degs = loop_degrees(&lp, t, take.clock.measure())?;
    base.into_iter()
        .zip(&degs)
        .zip(&t.labels)
        .map(|(((root, sc), d), lab)| {
            let Some((_, d)) = d else {
                return Ok((root as u8, sc));
            };
            let (r, turned) = loop_chord(root, &sc, *d, lp.guard);
            u8::try_from(r).ok().filter(|r| *r <= 127).map(|r| (r, turned)).ok_or_else(|| {
                Error::invalid(
                    "take.harmony.loop",
                    format!("the chord at step {lab} has its root above MIDI 127: lower the take's root"),
                )
            })
        })
        .collect()
}

/// The mode at each table step, without a loop: the take's root and scale, or the mode its
/// changes pick (mode 0 where the field is empty).
#[inline(never)]
fn modes_of(take: &Take, t: &Table) -> Result<Vec<(u16, Vec<u8>)>, Error> {
    let h = &take.harmony;
    let Some(ch) = &h.changes else {
        return Ok(vec![
            (u16::from(h.root_midi), h.scale.clone());
            t.labels.len()
        ]);
    };
    let f = t.step_field("take.harmony.changes.field", &ch.field)?;
    Ok(f.iter()
        .map(|x| {
            let m = &ch.modes[x.map_or(0, |x| ch.edges.iter().filter(|e| x >= **e).count())];
            let root = (i16::from(h.root_midi) + i16::from(m.root_offset)).clamp(0, 127) as u16;
            (root, m.scale.clone())
        })
        .collect())
}

/// The loop's degree at each table step (D201, the song's `chord_track`): chords change on a grid
/// of `measures` measures of `ms` steps from the table's first step. At a grid line the field
/// picks a loop (i edges at or below its value): the same loop moves on one chord, another starts
/// at its first. An empty field holds loop and place; before the first value there is no loop.
#[inline(never)]
pub(crate) fn loop_degrees(
    lp: &sg_core::take::ChordLoop,
    t: &Table,
    ms: usize,
) -> Result<Vec<Option<(u8, u8)>>, Error> {
    let f = t.step_field("take.harmony.loop.field", &lp.field)?;
    let grid = usize::from(lp.measures).max(1) * ms.max(1);
    let mut cur: Option<(usize, usize)> = None;
    Ok(f.iter()
        .enumerate()
        .map(|(k, x)| {
            if let Some(x) = x.filter(|x| k % grid == 0 && x.is_finite()) {
                let i = lp.edges.iter().filter(|e| x >= **e).count();
                cur = match cur {
                    Some((j, p)) if j == i => Some((i, (p + 1) % lp.loops[i].degrees.len())),
                    _ => Some((i, 0)),
                };
            }
            cur.map(|(i, p)| (i as u8, lp.loops[i].degrees[p]))
        })
        .collect())
}

/// The degree played for degree `d`: with the guard, on a seven-tone scale, a diminished chord's
/// degree is the one a third below.
fn guarded(sc: &[u8], d: u8, guard: bool) -> usize {
    let (l, d) = (sc.len(), usize::from(d) % sc.len());
    if guard && l == 7 && (sc[(d + 4) % 7] + 12 - sc[d]) % 12 == 6 {
        (d + 5) % 7
    } else {
        d
    }
}

/// The chord loop over the played steps, for the page's chord lane: at each step the loop's
/// place in `loops` and the degree played (after the guard), or None where no loop plays.
pub fn loop_place(take: &Take, parts: &[Part]) -> Result<Option<Vec<Option<[u8; 2]>>>, Error> {
    let Some(lp) = take.harmony.chord_loop()? else {
        return Ok(None);
    };
    let (t, play) = table_for(take, parts)?;
    let modes = modes_of(take, &t)?;
    let degs = loop_degrees(&lp, &t, take.clock.measure())?;
    Ok(Some(
        play.map(|k| degs[k].map(|(i, d)| [i, guarded(&modes[k].1, d, lp.guard) as u8]))
            .collect(),
    ))
}

/// Degree `d` of a mode as a chord: its root (unclamped, so a root past 127 is refused, not
/// moved) and the scale turned to start there. With the guard, on a seven-tone scale, a
/// diminished chord (root to fifth six semitones) is the chord a third below, as in the songs.
#[inline(never)]
pub(crate) fn loop_chord(root: u16, sc: &[u8], d: u8, guard: bool) -> (u16, Vec<u8>) {
    let l = sc.len();
    let d = guarded(sc, d, guard);
    let turned = (0..l)
        .map(|k| (sc[(d + k) % l] + 12 - sc[d]) % 12)
        .collect();
    (root + u16::from(sc[d]), turned)
}

/// The steps' harmony as the data's pitches are placed (0.4.5, `harmony.lead`, Ruling D179). By
/// root: the harmony as it is. The short way: a block (a run of steps with one root and scale)
/// after the first has its root placed an octave down, up or not at all (o in -1, 0, +1) from its
/// true root, whichever lies nearest the last block's placed root (so a change moves at most six
/// semitones only while that lies within 18 of the new true root); a tie keeps o = 0, and a placing that
/// would take the block's first octave (its root to its scale's top tone) outside 0 to 127 is
/// skipped. The scale does not change, so each block keeps its pitch classes and degree 0 stays
/// the chord's root. Integers only. The bass, a drone that follows the chord, the opening and
/// ending chords and a region's own harmony keep the true root: they read `harmony()`.
pub(crate) fn voiced(
    lead: sg_core::take::Lead,
    modes: &[(u8, Vec<u8>)],
) -> std::borrow::Cow<'_, [(u8, Vec<u8>)]> {
    if lead == sg_core::take::Lead::Root || modes.is_empty() {
        return std::borrow::Cow::Borrowed(modes);
    }
    let mut out = modes.to_vec();
    for k in 1..modes.len() {
        if modes[k] == modes[k - 1] {
            out[k].0 = out[k - 1].0;
            continue;
        }
        let (prev, r) = (i16::from(out[k - 1].0), i16::from(modes[k].0));
        let top = i16::from(modes[k].1.iter().copied().max().unwrap_or(0));
        let mut best = r;
        for o in [-1i16, 1] {
            let c = r + 12 * o;
            if c >= 0 && c + top <= 127 && (c - prev).abs() < (best - prev).abs() {
                best = c;
            }
        }
        out[k].0 = best as u8;
    }
    std::borrow::Cow::Owned(out)
}

/// A fader's values at each table step, and where a gate last opened.
type FaderSteps = (Vec<Option<f64>>, Vec<Option<usize>>);

/// A fader's value at each table step (None where its bound field has a gap), and for a gated
/// fader the step where the gate last opened. The gate reads the field's place in the
/// binding's domain, after `flip`, so it holds no data value.
fn fader_steps(f: &Fader, t: &Table, path: &str) -> Result<FaderSteps, Error> {
    let n = t.labels.len();
    if let Some(b) = &f.bind {
        let col = t.step_field(&format!("{path}.bind.field"), &b.field)?;
        let mut vals = vec![None; n];
        let mut opened = vec![None; n];
        let mut open: Option<usize> = None;
        for (k, x) in col.iter().enumerate() {
            let Some(x) = x.filter(|x| x.is_finite()) else {
                continue;
            };
            if let Some(g) = &f.gate {
                let [d0, d1] = b.domain;
                let mut u = ((x - d0) / (d1 - d0)).clamp(0.0, 1.0);
                if b.flip {
                    u = 1.0 - u;
                }
                open = match open {
                    None if u >= g.open => Some(k),
                    Some(_) if u < g.close => None,
                    o => o,
                };
                opened[k] = open;
                vals[k] = Some(if open.is_some() { bind(b, x) } else { 0.0 });
            } else {
                vals[k] = Some(bind(b, x));
            }
        }
        return Ok((vals, opened));
    }
    let d = f
        .drawn
        .as_ref()
        .ok_or_else(|| Error::invalid(path, "a fader is bound or drawn"))?;
    let mut pts = Vec::with_capacity(d.points.len());
    for (i, (label, v)) in d.points.iter().enumerate() {
        let q = format!("{path}.drawn.points[{i}][0]");
        let k = step_at(&t.labels, label, &q)?;
        if pts.last().is_some_and(|(j, _)| k <= *j) {
            return Err(Error::invalid(&q, "points run in step order, one a step"));
        }
        pts.push((k, *v));
    }
    let vals = (0..n)
        .map(|k| {
            let j = pts.partition_point(|(s, _)| *s <= k);
            Some(match (j.checked_sub(1).map(|i| pts[i]), pts.get(j)) {
                (None, Some(&(_, v))) | (Some((_, v)), None) => v,
                (Some((a, va)), Some(&(z, vz))) => {
                    let u = (k - a) as f64 / (z - a) as f64;
                    let u = match d.ease {
                        Ease::Linear => u,
                        Ease::Step => 0.0,
                        Ease::Smooth => u * u * (3.0 - 2.0 * u),
                    };
                    va + (vz - va) * u
                }
                (None, None) => 1.0,
            })
        })
        .collect();
    Ok((vals, vec![None; n]))
}

/// A track's fader at each played step, with a gate's ramp; None when the track has none.
fn track_fader(
    f: &Option<Fader>,
    t: &Table,
    play: &std::ops::Range<usize>,
    tl: &Timeline,
    path: &str,
) -> Result<Option<Vec<Option<f64>>>, Error> {
    let Some(f) = f else { return Ok(None) };
    let (vals, opened) = fader_steps(f, t, path)?;
    let ramp = f.gate.as_ref().map_or(0.0, |g| g.ramp_seconds);
    Ok(Some(
        play.clone()
            .map(|k| {
                let v = vals[k]?;
                Some(match opened[k] {
                    Some(o) if ramp > 0.0 => {
                        v * ((tl.table(k) - tl.table(o)) / ramp).clamp(0.0, 1.0)
                    }
                    _ => v,
                })
            })
            .collect(),
    ))
}

/// The take's timeline: even steps, or a pace held through each measure. A pace bound to a
/// field with a gap on a played step is refused, since a step cannot last no time. An opening
/// (sg-take/4) starts the data that much later; an ending slows the last measures (`ritard`).
fn timeline(
    take: &Take,
    t: &Table,
    play: &std::ops::Range<usize>,
    ms: usize,
) -> Result<Timeline, Error> {
    let c = &take.clock;
    let lead = c.lead_in_seconds + take.opening.as_ref().map_or(0.0, |s| s.seconds);
    let tail = take.ending.as_ref().map_or(0.0, |s| s.seconds);
    let path = if c.pace.is_some() {
        "take.clock.pace"
    } else {
        "take.clock.step_seconds"
    };
    let mut factor = vec![1.0; t.labels.len()];
    if let Some(f) = &c.pace {
        let (vals, _) = fader_steps(f, t, "take.clock.pace")?;
        for (k, fk) in factor.iter_mut().enumerate() {
            let first = k - k % ms;
            *fk = match vals[first] {
                Some(x) => x,
                None if play.contains(&k) => {
                    return Err(Error::invalid(
                        "take.clock.pace.bind.field",
                        format!(
                            "the pace is read at the first step of each measure, and the field has no value at step {}, so its measure would have no length; draw the pace, or bind it to a field with no gap there",
                            t.labels[first]
                        ),
                    ));
                }
                None => 1.0,
            };
        }
    } else if take.ending.is_none() {
        let tl = Timeline::even(lead, c.step_seconds, play, ms);
        return within_limit(tl, play, tail, path);
    }
    if take.ending.is_some() {
        ritard(&mut factor, play, ms);
    }
    let tl = Timeline::paced(lead, c.step_seconds, play, ms, &factor);
    within_limit(tl, play, tail, path)
}

/// An ending's slowing: the last measures covering at least 4 steps, each held through its
/// measure, stretch by steps to twice their length at the last. Measures before the first
/// played step are left as they are.
fn ritard(factor: &mut [f64], play: &std::ops::Range<usize>, ms: usize) {
    if play.is_empty() {
        return;
    }
    let ms = ms.max(1);
    let last = (play.end - 1) - (play.end - 1) % ms;
    // The measures from the last back, until the played steps they hold reach 4 (a last measure
    // the take ends inside counts only its played steps).
    let mut starts = Vec::new();
    let mut covered = 0;
    let mut start = Some(last);
    while let Some(s0) = start {
        if s0 + ms <= play.start || covered >= 4 {
            break;
        }
        starts.push(s0);
        covered += (s0 + ms).min(play.end) - s0.max(play.start);
        start = s0.checked_sub(ms);
    }
    let m = starts.len();
    for (j, &s0) in starts.iter().enumerate() {
        let x = 1.0 + (m - j) as f64 / m as f64;
        for f in factor.iter_mut().skip(s0).take(ms) {
            *f *= x;
        }
    }
}

/// A take, lead-in, opening and ending all, lasts at most `MAX_SECONDS`.
fn within_limit(
    tl: Timeline,
    play: &std::ops::Range<usize>,
    tail: f64,
    path: &str,
) -> Result<Timeline, Error> {
    let total = tl.end(play.len()) + tail;
    if !total.is_finite() || total > MAX_SECONDS {
        return Err(Error::invalid(
            path,
            format!(
                "the take lasts {} s; the limit is {MAX_SECONDS:.0} s: quicken the pace, shorten the step or play fewer steps",
                total.ceil()
            ),
        ));
    }
    Ok(tl)
}

/// An opening's and an ending's held level.
const SPAN_LEVEL: f64 = 0.3;

/// A made span's chord, held from `at` for its seconds, one drone a note (the drone's own
/// attack brings it in; at the end its release and the reverb tail let it ring out): its own
/// chord, or the root, the fifth and the scale's third an octave up, all on or above the root,
/// so there is no bass and no pulse. One drone a note, since the players join a track's drones
/// into runs by time, and chord tones split into pieces would each start again.
fn span_drones(s: &sg_core::take::Span, (root, scale): &(u8, Vec<u8>), at: f64) -> Vec<Drone> {
    let chord = s.chord.clone().unwrap_or_else(|| {
        let fifth = if scale.contains(&7) {
            7
        } else {
            scale.get(4).copied().unwrap_or(7)
        };
        let third = scale.get(2).copied().unwrap_or(4);
        vec![0, fifth, third + 12]
    });
    chord
        .iter()
        .map(|x| Drone {
            t: at,
            dur: s.seconds,
            midi: root.saturating_add(*x).min(127),
            level: SPAN_LEVEL,
            track: None,
            bright: None,
            sway: None,
            shut: false,
        })
        .collect()
}

/// The longest take, in seconds, once a pace has bent it.
const MAX_SECONDS: f64 = 3600.0;

/// The one place a take's step label becomes a step index. A take names steps by label, so an
/// index never slides to another date when a record grows; a label that names two steps is
/// refused, since the take could mean either.
pub(crate) fn step_at(labels: &[String], label: &str, path: &str) -> Result<usize, Error> {
    let mut found = labels.iter().enumerate().filter(|(_, l)| *l == label);
    match (found.next(), found.next()) {
        (Some((i, _)), None) => Ok(i),
        (Some((i, _)), Some((j, _))) => Err(Error::invalid(
            path,
            format!(
                "the step label {label} names more than one step ({i} and {j}): a take cannot say which"
            ),
        )),
        _ => Err(Error::invalid(
            path,
            format!(
                "no step is labelled {label}; steps run {} to {}",
                labels.first().map_or("", |s| s.as_str()),
                labels.last().map_or("", |s| s.as_str())
            ),
        )),
    }
}

/// The bass at each table step, in semitones from the take's root: each block's or mode's
/// `bass_offset`, else its root offset; 0 before the first block.
fn bass_line(take: &Take, t: &Table) -> Result<Vec<i16>, Error> {
    let h = &take.harmony;
    let n = t.labels.len();
    let mut out = vec![0i16; n];
    if !h.progression.is_empty() {
        for (i, c) in h.progression.iter().enumerate() {
            let at = step_at(
                &t.labels,
                &c.from,
                &format!("take.harmony.progression[{i}].from"),
            )?;
            let end = h
                .progression
                .get(i + 1)
                .map(|d| step_at(&t.labels, &d.from, "take.harmony.progression"))
                .transpose()?
                .unwrap_or(n);
            let b = i16::from(c.bass_offset.unwrap_or(c.root_offset));
            for x in out.iter_mut().take(end.max(at)).skip(at) {
                *x = b;
            }
        }
    } else if let Some(lp) = h.chord_loop()? {
        // Each chord's root, in the octave below when it lies above a tritone, so a falling
        // loop steps down, as the songs' did; the mode's root offset under it.
        let degs = loop_degrees(&lp, t, take.clock.measure())?;
        for (k, (root, sc)) in modes_of(take, t)?.into_iter().enumerate() {
            let r = degs[k].map_or(0, |(_, d)| i16::from(sc[guarded(&sc, d, lp.guard)]));
            out[k] = root as i16 - i16::from(h.root_midi) + if r > 6 { r - 12 } else { r };
        }
    } else if let Some(ch) = &h.changes {
        let f = t.step_field("take.harmony.changes.field", &ch.field)?;
        for (k, x) in f.iter().enumerate() {
            let i = x.map_or(0, |x| ch.edges.iter().filter(|e| x >= **e).count());
            let m = &ch.modes[i];
            out[k] = i16::from(m.bass_offset.unwrap_or(m.root_offset));
        }
    }
    Ok(out)
}

fn shift(midi: u8, semis: i8) -> u8 {
    (i16::from(midi) + i16::from(semis)).clamp(0, 127) as u8
}

/// The voices a voice field covers: their score indices and info.
fn voices_of<'a>(t: &'a Table, path: &str, gate: &str) -> Result<(usize, &'a [VoiceInfo]), Error> {
    let (fv, data) = t.voice_field(path, gate)?;
    Ok((fv, &t.voices[fv..fv + data.len()]))
}

/// The step range the clock plays, by label.
/// Where the first played step falls in its measure (0 when it starts one), for a take with
/// measures: the page counts measures from it.
pub fn measure_place(take: &Take, parts: &[Part]) -> Result<Option<(u32, usize)>, Error> {
    let Some(k) = take.clock.measure_steps else {
        return Ok(None);
    };
    let (_, play) = table_for(take, parts)?;
    Ok(Some((k, play.start)))
}

fn play_range(take: &Take, labels: &[String]) -> Result<std::ops::Range<usize>, Error> {
    let Some([a, b]) = &take.clock.play else {
        return Ok(0..labels.len());
    };
    let (i, j) = (
        step_at(labels, a, "take.clock.play[0]")?,
        step_at(labels, b, "take.clock.play[1]")?,
    );
    if j < i {
        return Err(Error::invalid("take.clock.play", "must run forward"));
    }
    Ok(i..j + 1)
}

/// One part's table, its voice fields from score voice `fv`. Checks the part's lengths, so no
/// slice can fall outside it.
fn part_table(p: &Part, fv: usize) -> Result<Table, Error> {
    let n = p.labels.len();
    let nv = p.voices.len();
    let bad = |what: &str| {
        Error::invalid(
            "take.shapers",
            format!("shaper {} made a {what} of the wrong length", p.id),
        )
    };
    let mut t = Table {
        labels: p.labels.clone(),
        voices: p.voices.clone(),
        ..Default::default()
    };
    for (k, d) in &p.voice_fields {
        if d.len() != nv || d.iter().any(|r| r.len() != n) {
            return Err(bad("voice field"));
        }
        t.fields.insert(
            format!("{}.{k}", p.id),
            Field::Voice {
                first_voice: fv,
                data: d.clone(),
            },
        );
    }
    for (k, d) in &p.step_fields {
        if d.len() != n {
            return Err(bad("step field"));
        }
        t.fields
            .insert(format!("{}.{k}", p.id), Field::Step(d.clone()));
    }
    for (k, c) in &p.curves {
        if c.len() != n {
            return Err(bad("curve"));
        }
        t.curves.insert(format!("{}.{k}", p.id), c.clone());
    }
    Ok(t)
}

/// Merges parts that share the clock (no shaper derive or align): tests and simple takes.
pub fn table(parts: &[Part]) -> Result<Table, Error> {
    let mut tabs = Vec::new();
    let mut fv = 0;
    for p in parts {
        tabs.push(part_table(p, fv)?);
        fv += p.voices.len();
    }
    fuse(tabs, &vec![None; parts.len()])
}

fn date_of(l: &str) -> Option<(i32, u8, u8)> {
    let b = l.as_bytes();
    if l.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return None;
    }
    Some((
        l[..4].parse().ok()?,
        l[5..7].parse().ok()?,
        l[8..].parse().ok()?,
    ))
}

/// For each clock step, the step of `part` that lands on it (years onto days).
fn align_map(
    clock: &[String],
    part: &[String],
    a: &sg_core::take::Align,
    who: &str,
) -> Result<Vec<Option<usize>>, Error> {
    let path = format!("take.shapers.{who}.align");
    let years: BTreeMap<i32, usize> = part
        .iter()
        .enumerate()
        .map(|(i, l)| {
            l.parse::<i32>().map(|y| (y, i)).map_err(|_| {
                Error::invalid(
                    &path,
                    "the aligned shaper steps by year (annual onto daily)",
                )
            })
        })
        .collect::<Result<_, _>>()?;
    let at =
        a.at.as_ref()
            .and_then(|m| Some((m[..2].parse::<u8>().ok()?, m[3..].parse::<u8>().ok()?)));
    let m0 = a.year_start_month;
    let mut out = Vec::with_capacity(clock.len());
    for l in clock {
        let (y, mo, d) = date_of(l)
            .ok_or_else(|| Error::invalid(&path, "the clock steps by day (YYYY-MM-DD labels)"))?;
        let year = if m0 != 1 && mo >= m0 { y + 1 } else { y };
        let day_ok = a.hold || at == Some((mo, d));
        out.push(if day_ok {
            years.get(&year).copied()
        } else {
            None
        });
    }
    if out.iter().all(Option::is_none) {
        return Err(Error::invalid(&path, "the shapers share no year"));
    }
    Ok(out)
}

/// The kind of a period label: a year (`2018`), a month (`2018-04`) or a day (`2018-04-10`).
fn label_kind(l: &str) -> Option<u8> {
    let b = l.as_bytes();
    let digits = |r: std::ops::Range<usize>| b[r].iter().all(u8::is_ascii_digit);
    match b.len() {
        4 if digits(0..4) => Some(1),
        7 if digits(0..4) && b[4] == b'-' && digits(5..7) => Some(2),
        10 if date_of(l).is_some() && digits(0..4) && digits(5..7) && digits(8..10) => Some(3),
        _ => None,
    }
}

/// Clock and shaper step by the same kind of period (years, months or days) over different
/// spans: each clock step takes the shaper's step with the same label, and a clock step the
/// shaper does not reach is a rest. Values are placed, never interpolated.
fn label_join(clock: &[String], part: &[String]) -> Result<Vec<Option<usize>>, Error> {
    let kind = |ls: &[String]| {
        let k = ls.first().and_then(|l| label_kind(l))?;
        ls.iter().all(|l| label_kind(l) == Some(k)).then_some(k)
    };
    if kind(clock).is_none() || kind(clock) != kind(part) {
        return Err(Error::invalid(
            "take.shapers",
            "a shaper steps differently from the clock; give it an align (hold, or at a day)",
        ));
    }
    let at: BTreeMap<&str, usize> = part
        .iter()
        .enumerate()
        .map(|(i, l)| (l.as_str(), i))
        .collect();
    let out: Vec<Option<usize>> = clock.iter().map(|l| at.get(l.as_str()).copied()).collect();
    if out.iter().all(Option::is_none) {
        return Err(Error::invalid(
            "take.shapers",
            "a shaper and the clock share no step: set its from and to over the clock's span",
        ));
    }
    Ok(out)
}

fn remap(row: &[Option<f64>], map: &[Option<usize>]) -> Vec<Option<f64>> {
    map.iter().map(|m| m.and_then(|i| row[i])).collect()
}

/// Fuses per-shaper tables onto the first one's clock. A table with the same steps merges as
/// is; one with other steps needs its shaper's `align`.
fn fuse(
    mut tabs: Vec<Table>,
    aligns: &[Option<(&sg_core::take::Align, &str)>],
) -> Result<Table, Error> {
    if tabs.is_empty() {
        return Err(Error::invalid("take.shapers", "name at least one shaper"));
    }
    let mut t = tabs.remove(0);
    for (k, o) in tabs.into_iter().enumerate() {
        let map: Vec<Option<usize>> =
            match (o.labels == t.labels, aligns.get(k + 1).copied().flatten()) {
                (_, Some((a, who))) => align_map(&t.labels, &o.labels, a, who)?,
                (true, None) => (0..t.labels.len()).map(Some).collect(),
                (false, None) => label_join(&t.labels, &o.labels)?,
            };
        t.voices.extend(o.voices);
        for (name, f) in o.fields {
            let f = match f {
                Field::Voice { first_voice, data } => Field::Voice {
                    first_voice,
                    data: data.iter().map(|r| remap(r, &map)).collect(),
                },
                Field::Step(d) => Field::Step(remap(&d, &map)),
            };
            t.fields.insert(name, f);
        }
        for (name, c) in o.curves {
            t.curves.insert(
                name,
                map.iter().map(|m| m.and_then(|i| c[i].clone())).collect(),
            );
        }
        for (name, ev) in o.events {
            // An event lands on the first clock step its step maps to.
            let moved = ev
                .into_iter()
                .filter_map(|e| {
                    let s = map.iter().position(|m| *m == Some(e.step))?;
                    Some(Event { step: s, ..e })
                })
                .collect();
            t.events.insert(name, moved);
        }
        t.event_meta.extend(o.event_meta);
    }
    Ok(t)
}

/// Compiles a take over its shapers' parts into a score: each shaper's own derive steps on its
/// own steps, then the fuse onto the clock, then the take's derive steps and its tracks.
pub fn compile(take: &Take, parts: Vec<Part>) -> Result<Score, Error> {
    let (t, play) = table_for(take, &parts)?;
    compile_table(take, &t, play, &parts)
}

/// One field of a take's table over the steps the clock plays (the studio's layer view):
/// the step labels, and per voice (global index, values) or one row for a step field.
pub type FieldView = (Vec<String>, Vec<(Option<usize>, Vec<Option<f64>>)>);

pub fn field_view(take: &Take, parts: &[Part], name: &str) -> Result<FieldView, Error> {
    let (t, play) = table_for(take, parts)?;
    let labels = t.labels[play.clone()].to_vec();
    let rows = match t.field("field", name)? {
        Field::Voice { first_voice, data } => data
            .iter()
            .enumerate()
            .map(|(v, r)| (Some(first_voice + v), r[play.clone()].to_vec()))
            .collect(),
        Field::Step(d) => vec![(None, d[play.clone()].to_vec())],
    };
    Ok((labels, rows))
}

/// A field's name and shape: the first voice and voice count, or None for a step field.
pub type FieldShape = (String, Option<(usize, usize)>);

/// Every field of a take's table, after its layers: (name, the first voice and voice count of a
/// voice field, or None for a step field). Intermediate layer steps (`__`) are left out.
pub fn field_list(take: &Take, parts: &[Part]) -> Result<Vec<FieldShape>, Error> {
    let (t, _) = table_for(take, parts)?;
    Ok(t.fields
        .iter()
        .filter(|(k, _)| !k.contains("__"))
        .map(|(k, f)| {
            let shape = match f {
                Field::Voice { first_voice, data } => Some((*first_voice, data.len())),
                Field::Step(_) => None,
            };
            (k.clone(), shape)
        })
        .collect())
}

/// The take's table up to its tracks: each shaper's derive, the fuse, the take's derive and its
/// layers; and the steps the clock plays.
fn table_for(take: &Take, parts: &[Part]) -> Result<(Table, std::ops::Range<usize>), Error> {
    take.validate()?;
    if parts.len() != take.shapers.len() {
        return Err(Error::invalid("take.shapers", "one part per shaper"));
    }
    let mut tabs = Vec::new();
    let mut fv = 0;
    for (i, (sh, p)) in take.shapers.iter().zip(parts).enumerate() {
        let mut pt = part_table(p, fv)?;
        fv += p.voices.len();
        let all = 0..pt.labels.len();
        // A shaper's derive steps read its fields and each other by local id; the results are
        // named `<shaper>.<id>` once all have run.
        for (j, d) in sh.derive().iter().enumerate() {
            derive(&mut pt, d, &format!("take.shapers[{i}].derive[{j}]"), &all)?;
        }
        for (j, d) in sh.derive().iter().enumerate() {
            let local = d.id().to_string();
            let full = format!("{}.{local}", sh.id());
            if pt.fields.contains_key(&full) || pt.events.contains_key(&full) {
                return Err(Error::invalid(
                    format!("take.shapers[{i}].derive[{j}].id"),
                    format!("{full} is already one of the shaper's own fields"),
                ));
            }
            if let Some(f) = pt.fields.remove(&local) {
                pt.fields.insert(full.clone(), f);
            }
            if let Some(e) = pt.events.remove(&local) {
                pt.events.insert(full.clone(), e);
            }
            if let Some(m) = pt.event_meta.remove(&local) {
                pt.event_meta.insert(full, m);
            }
        }
        tabs.push(pt);
    }
    let aligns: Vec<_> = take
        .shapers
        .iter()
        .map(|s| s.align().map(|a| (a, s.id())))
        .collect();
    let mut t = fuse(tabs, &aligns)?;
    t.measure = take.clock.measure_steps.map(|k| k as usize);
    let play = play_range(take, &t.labels)?;
    for (i, d) in take.derive.iter().enumerate() {
        derive(&mut t, d, &format!("take.derive[{i}]"), &play)?;
    }
    for (i, l) in take.layers.iter().enumerate() {
        for d in l.derives() {
            derive(&mut t, &d, &format!("take.layers[{i}]"), &play)?;
        }
    }
    Ok((t, play))
}

/// Compiles over a ready table (tests and fused tables build their own).
pub fn compile_table(
    take: &Take,
    t: &Table,
    play: std::ops::Range<usize>,
    parts: &[Part],
) -> Result<Score, Error> {
    if parts.is_empty() || play.end > t.labels.len() || play.start >= play.end {
        return Err(Error::invalid(
            "take.clock.play",
            "the steps to play fall outside the table",
        ));
    }
    let c = &take.clock;
    // Measures: `ms` steps each, counted from the table's first step, so a play window moves
    // none of them. A slot belongs to the step it starts in, and only a played step sounds.
    let ms = c.measure();
    let measures = play.start / ms..play.end.div_ceil(ms);
    let tl = timeline(take, t, &play, ms)?;
    let t0 = |b: usize| tl.t0(b);
    let tm = |g: usize| tl.tm(g);
    let step_of = |g: usize, j: usize, slots: f64| {
        g * ms + ((j as f64 * ms as f64 / slots + 1e-9) as usize).min(ms - 1)
    };
    let modes_all = harmony(take, t)?;
    // Where the data's pitches are placed: the short way moves each block's root by octaves,
    // chained over the played steps only, so the first block heard keeps its true root (a play
    // window places nothing by steps never heard). Outside them, nothing sounds.
    let led_all: std::borrow::Cow<[(u8, Vec<u8>)]> =
        match voiced(take.harmony.lead, &modes_all[play.clone()]) {
            std::borrow::Cow::Borrowed(_) => std::borrow::Cow::Borrowed(&modes_all[..]),
            std::borrow::Cow::Owned(v) => {
                let mut all = modes_all.clone();
                all.splice(play.clone(), v);
                std::borrow::Cow::Owned(all)
            }
        };
    let basses = bass_line(take, t)?;
    for (i, l) in take.loops.iter().enumerate() {
        let a = step_at(&t.labels, &l.from, &format!("take.loops[{i}].from"))?;
        let z = step_at(&t.labels, &l.to, &format!("take.loops[{i}].to"))?;
        if z < a {
            return Err(Error::invalid(
                format!("take.loops[{i}]"),
                "a loop runs forward",
            ));
        }
    }
    if let Some([from, to]) = &take.loop_span {
        let a = step_at(&t.labels, from, "take.loop_span[0]")?;
        let z = step_at(&t.labels, to, "take.loop_span[1]")?;
        if z < a {
            return Err(Error::invalid("take.loop_span", "a loop runs forward"));
        }
    }
    // Scenes (0.4.5): the scene over each played step, if any.
    let scenes = scene_steps(take, t, &play)?;
    let unloaded = |tr: &sg_core::take::Track| {
        tr.layer
            .as_ref()
            .is_some_and(|l| take.layers.iter().any(|x| &x.id == l && !x.loaded))
    };
    let solo = take.tracks.iter().any(|x| x.strip.solo && !unloaded(x));
    let mut notes: Vec<Note> = Vec::new();
    let mut drone: Vec<Drone> = Vec::new();
    let mut texture: Vec<Texture> = Vec::new();
    let mut hits: Vec<Hit> = Vec::new();
    let mut infos = Vec::new();
    for (ti, tr) in take.tracks.iter().enumerate() {
        let p = format!("take.tracks[{ti}]");
        let e = format!("{p}.emitter");
        // A track whose layer is unloaded is off the lay-down: not compiled at all.
        // It is still checked, as a muted track is, so loading it again cannot fail.
        let off = unloaded(tr);
        // Notes, drones and textures name their track by its place in score.tracks, which skips
        // unloaded tracks, not by its place in take.tracks.
        let ci = infos.len();
        // A track muted on its strip is compiled when a scene lets it sound; `apply_scenes`
        // then keeps its events to where it sounds. Solo stays on top, as the listener's.
        let silent = off
            || (solo && !tr.strip.solo)
            || (tr.strip.mute
                && scenes
                    .iter()
                    .flatten()
                    .all(|c| take.scenes[*c].mute.contains(&tr.id)));
        let level = tr.strip.level;
        // Faders over the take (sg-take/4), one value a played step; None: a gap, silent.
        let fade = track_fader(&tr.strip.fade, t, &play, &tl, &format!("{p}.strip.fade"))?;
        let bright = track_fader(
            &tr.strip.bright,
            t,
            &play,
            &tl,
            &format!("{p}.strip.bright"),
        )?;
        // Regions: each played step's region, if the track has regions; the track's own
        // modes, with a region's harmony over its span.
        let reg_at = regions_at(tr, t, &play, &p)?;
        // `led` is the same with each block's root where the take's lead places it; a region with
        // its own harmony keeps its true root (by root) in both.
        let with_regions = |all: &[(u8, Vec<u8>)]| {
            let mut m = all.to_vec();
            for (b, step) in play.clone().enumerate() {
                if let Some(h) = reg_at[b].and_then(|r| tr.regions[r].harmony.as_ref()) {
                    let root = (i16::from(take.harmony.root_midi) + i16::from(h.root_offset))
                        .clamp(0, 127) as u8;
                    m[step] = (root, h.scale.clone());
                }
            }
            m
        };
        let own = tr.regions.iter().any(|r| r.harmony.is_some());
        let modes: std::borrow::Cow<[(u8, Vec<u8>)]> = if own {
            std::borrow::Cow::Owned(with_regions(&modes_all))
        } else {
            std::borrow::Cow::Borrowed(&modes_all[..])
        };
        let led: std::borrow::Cow<[(u8, Vec<u8>)]> = if own {
            std::borrow::Cow::Owned(with_regions(&led_all))
        } else {
            std::borrow::Cow::Borrowed(&led_all[..])
        };
        let inside =
            |b: usize| tr.regions.is_empty() || reg_at[b].is_some_and(|r| !tr.regions[r].mute);
        let mut mine: Vec<Note> = Vec::new();
        let mut held = 0usize;
        match &tr.emitter {
            Emitter::Series(s) => {
                // A gate with one value per step plays as one voice: it takes the
                // first voice's place in the score, centred, and reads step fields only.
                let stepwise = matches!(t.fields.get(&s.gate), Some(Field::Step(_)));
                let (fv, vs) = if stepwise {
                    let one = t.voices.get(0..1).ok_or_else(|| {
                        Error::invalid(
                            format!("{e}.gate"),
                            "this take has no voices to play a step field on",
                        )
                    })?;
                    (0, one)
                } else {
                    voices_of(t, &format!("{e}.gate"), &s.gate)?
                };
                let sh = if stepwise { None } else { Some((fv, vs.len())) };
                check_pred(t, &format!("{p}.when"), &tr.when, sh)?;
                check_num(t, &format!("{e}.degree"), &s.degree, sh)?;
                check_num(t, &format!("{e}.velocity"), &Some(s.velocity.clone()), sh)?;
                check_num(t, &format!("{e}.bright"), &s.bright, sh)?;
                check_count(t, &format!("{e}.count"), &s.count, sh)?;
                check_pred(t, &format!("{e}.walk_down_when"), &s.walk_down_when, sh)?;
                check_jitter(take, t, &p, tr, sh)?;
                for (j, v) in s.variants.iter().enumerate() {
                    check_pred(
                        t,
                        &format!("{e}.variants[{j}].when"),
                        &Some(v.when.clone()),
                        sh,
                    )?;
                }
                let reg = order_ranks(vs, s.register.order, &format!("{e}.register.order"))?;
                let pan = pans(vs, &tr.strip.pan, &format!("{p}.strip.pan"))?;
                let nv = vs.len();
                let slots = s.sub_steps.max(1.0);
                // Carry: per voice, the last note struck (its place in `mine`, measure, bar, pitch).
                let mut last: Vec<Option<(usize, usize, usize, u8)>> = vec![None; nv];
                if let Some(sm) = &tr.sampler {
                    use sg_core::take::{Between, By, Stroke};
                    let q = format!("{p}.sampler.by");
                    match &sm.by {
                        By::Spread {
                            hits, rotate_by, ..
                        } => {
                            check_count(t, &format!("{q}.hits"), hits, sh)?;
                            check_turns(&format!("{q}.rotate_by"), rotate_by, vs)?;
                        }
                        By::Chance { chance, .. } => {
                            check_num(t, &format!("{q}.chance"), &Some(chance.clone()), sh)?;
                        }
                        _ => {}
                    }
                    if let Some(k) = sm.figure.as_ref().and_then(|f| f.sounding.as_ref()) {
                        check_count(t, &format!("{p}.sampler.figure.sounding"), k, sh)?;
                    }
                    for v in 0..nv {
                        // The figure's place: hits so far, or hits so far in this measure.
                        let (mut hit, mut meas) = (0usize, usize::MAX);
                        let at = |step: usize| Ctx {
                            t,
                            ev: None,
                            voice: Some(fv + v),
                            step,
                        };
                        let sounds = |step: usize| {
                            at(step).get(&s.gate).is_some() && at(step).holds(&tr.when)
                        };
                        let ms_ = moments(
                            &sm.by,
                            &s.gate,
                            &at,
                            (v, &vs[v].id, t.labels.len()),
                            &play,
                            ms,
                        );
                        for (i, &(x, cell)) in ms_.iter().enumerate() {
                            let step = (play.start + (x + 1e-9).floor() as usize).min(play.end - 1);
                            let b = step - play.start;
                            if sm.figure.as_ref().is_some_and(|f| f.restart) && step / ms != meas {
                                (hit, meas) = (0, step / ms);
                            }
                            let place = hit;
                            hit += 1;
                            if !sounds(step) {
                                continue;
                            }
                            let cx = at(step);
                            // The steps above the data's pitch: none, the figure's next note, or
                            // a chord's notes in the order of its stroke.
                            let ups: Vec<usize> = match &sm.figure {
                                None => vec![0],
                                Some(f) => {
                                    let k = match &f.sounding {
                                        None => f.notes.len(),
                                        Some(k) => cx.count(k).unwrap_or(0) as usize,
                                    };
                                    match &f.chord {
                                        None => {
                                            let j = place % f.notes.len();
                                            (j < k)
                                                .then(|| f.notes[j] as usize)
                                                .into_iter()
                                                .collect()
                                        }
                                        Some(c) => {
                                            // A spread's slots are the measure's, wherever the
                                            // play window starts; a drawn grid's are the window's.
                                            let from = match &sm.by {
                                                _ if f.restart => {
                                                    (step / ms * ms) as f64 - play.start as f64
                                                }
                                                By::Spread { .. } => -(play.start as f64),
                                                _ => 0.0,
                                            };
                                            let turn = match &sm.by {
                                                By::Grid { .. } | By::Spread { .. } => {
                                                    ((x - from) / cell).round() as i64
                                                }
                                                _ => place as i64,
                                            };
                                            let mut u: Vec<usize> = f
                                                .notes
                                                .iter()
                                                .take(k)
                                                .map(|n| *n as usize)
                                                .collect();
                                            u.sort_unstable();
                                            u.dedup();
                                            if c.stroke == Stroke::Up
                                                || (c.stroke == Stroke::Both
                                                    && turn.rem_euclid(2) == 1)
                                            {
                                                u.reverse();
                                            }
                                            u
                                        }
                                    }
                                }
                            };
                            if ups.is_empty() {
                                continue;
                            }
                            let together = sm
                                .figure
                                .as_ref()
                                .and_then(|f| f.chord.as_ref().map(|c| (c, f.notes.len())));
                            let var = s
                                .variants
                                .iter()
                                .find(|y| y.when.test(cx.get(&y.when.field)));
                            let off = match (&s.degree, var.is_some_and(|y| y.base_degree_only)) {
                                (Some(d), false) => match cx.num(d) {
                                    Some(y) => y.clamp(0.0, 127.0) as usize,
                                    None => continue,
                                },
                                _ => 0,
                            };
                            let Some(vel) =
                                var.and_then(|y| y.velocity).or_else(|| cx.num(&s.velocity))
                            else {
                                continue;
                            };
                            let dur = match sm.between {
                                Between::Rest => {
                                    let ring =
                                        var.and_then(|y| y.ring_slots).unwrap_or(s.ring_slots);
                                    tl.of_step(b, cell) * ring
                                }
                                Between::Hold => {
                                    // To the next moment that sounds, or the first step that does
                                    // not sound or lies in another region.
                                    let end = (b + 1..play.len())
                                        .find(|&k| {
                                            !sounds(play.start + k) || reg_at[k] != reg_at[b]
                                        })
                                        .unwrap_or(play.len())
                                        as f64;
                                    let next = ms_.get(i + 1).map_or(end, |m| m.0);
                                    tl.span(x, next.min(end))
                                }
                            };
                            let (root, scale) = &led[step];
                            let base = reg[v] * s.register.spacing_degrees as usize;
                            let phase = tl
                                .of_step(b, (reg[v] as f64 / nv.max(1) as f64) * cell.min(1.0))
                                * s.stagger;
                            // One string to the next, the whole strum inside half the cell.
                            let gap = together.map_or(0.0, |(c, _)| {
                                let n = (ups.len() - 1).max(1) as f64;
                                c.gap_seconds.min(tl.of_step(b, cell.min(1.0)) * 0.5 / n)
                            });
                            let gain = together
                                .filter(|(_, n)| *n > 1)
                                .map(|(_, n)| 1.0 / (n as f64).sqrt());
                            for (q, up) in ups.iter().enumerate() {
                                let late = phase + q as f64 * gap;
                                mine.push(Note {
                                    t: tl.at(x) + late,
                                    dur: if sm.between == Between::Hold {
                                        (dur - late).max(0.01)
                                    } else {
                                        dur
                                    },
                                    midi: shift(
                                        degree_midi(*root, scale, base + off + up),
                                        var.map_or(0, |y| y.semitones),
                                    ),
                                    vel,
                                    pan: pan[v],
                                    voice: fv + v,
                                    bar: b,
                                    kind: var
                                        .and_then(|y| y.kind.clone())
                                        .unwrap_or_else(|| tr.kind.clone()),
                                    gain,
                                    attack: (s.attack > 0.0).then_some(dur * s.attack),
                                    levels: None,
                                    chord: together.map(|_| i),
                                    track: Some(ci),
                                    bright: s.bright.as_ref().and_then(|y| cx.num(y)),
                                });
                            }
                        }
                    }
                }
                // A sampler replaces the steps' own notes.
                let steps_play = if tr.sampler.is_some() {
                    0..0
                } else {
                    measures.clone()
                };
                for g in steps_play {
                    let slot = tl.slot(g, slots);
                    for v in 0..nv {
                        let at = |step: usize| Ctx {
                            t,
                            ev: None,
                            voice: Some(fv + v),
                            step,
                        };
                        // The measure's first step says how many notes and which way they walk;
                        // each slot's own step says whether it sounds, how high and how loud.
                        let cx = at(g * ms);
                        let var = s
                            .variants
                            .iter()
                            .find(|x| x.when.test(cx.get(&x.when.field)));
                        let base = reg[v] * s.register.spacing_degrees as usize;
                        let Some(k) = var.and_then(|x| x.count).or_else(|| cx.count(&s.count))
                        else {
                            continue;
                        };
                        let ring = var.and_then(|x| x.ring_slots).unwrap_or(s.ring_slots);
                        let semis = var.map_or(0, |x| x.semitones);
                        let kind = var
                            .and_then(|x| x.kind.clone())
                            .unwrap_or_else(|| tr.kind.clone());
                        let falling = s
                            .walk_down_when
                            .as_ref()
                            .is_some_and(|w| w.test(cx.get(&w.field)));
                        let phase = (reg[v] as f64 / nv.max(1) as f64) * slot * s.stagger;
                        let k = k as usize;
                        let mut tied = false;
                        for j in 0..k {
                            let step = step_of(g, j, slots);
                            if !play.contains(&step) {
                                continue;
                            }
                            let b = step - play.start;
                            let cx = at(step);
                            if cx.get(&s.gate).is_none() || !cx.holds(&tr.when) {
                                continue;
                            }
                            let off = match (&s.degree, var.is_some_and(|x| x.base_degree_only)) {
                                // Clamped before the cast: a degree past 127 is above MIDI anyway,
                                // and a huge one must not wrap differently on wasm32.
                                (Some(d), false) => match cx.num(d) {
                                    Some(x) => x.clamp(0.0, 127.0) as usize,
                                    None => continue,
                                },
                                _ => 0,
                            };
                            let Some(vel) =
                                var.and_then(|x| x.velocity).or_else(|| cx.num(&s.velocity))
                            else {
                                continue;
                            };
                            let (root, scale) = &led[step];
                            let walk = if falling { k - 1 - j } else { j };
                            let midi = shift(degree_midi(*root, scale, base + off + walk), semis);
                            if s.tie && k == 1 {
                                tied = true;
                                if let Some((ix, pg, pb, pm)) = last[v]
                                    && pg + 1 == g
                                    && reg_at[pb] == reg_at[b]
                                    && pm == midi
                                    && mine[ix].kind == kind
                                {
                                    let n = &mut mine[ix];
                                    n.dur = tm(g) + phase + slot * ring - n.t;
                                    if s.glide {
                                        n.levels
                                            .get_or_insert_with(|| vec![(n.t, n.vel)])
                                            .push((tm(g) + phase, vel));
                                    }
                                    last[v] = Some((ix, g, b, midi));
                                    continue;
                                }
                                last[v] = Some((mine.len(), g, b, midi));
                            }
                            mine.push(Note {
                                t: tm(g) + phase + j as f64 * slot,
                                dur: slot * ring,
                                midi,
                                vel,
                                pan: pan[v],
                                voice: fv + v,
                                bar: b,
                                kind: kind.clone(),
                                gain: None,
                                attack: (s.attack > 0.0).then_some(slot * ring * s.attack),
                                levels: None,
                                chord: None,
                                track: Some(ci),
                                bright: s.bright.as_ref().and_then(|x| cx.num(x)),
                            });
                        }
                        if !tied {
                            last[v] = None;
                        }
                    }
                }
            }
            Emitter::Pattern(s) => {
                let (fv, vs) = voices_of(t, &format!("{e}.gate"), &s.gate)?;
                let sh = Some((fv, vs.len()));
                check_pred(t, &format!("{p}.when"), &tr.when, sh)?;
                check_num(t, &format!("{e}.degree"), &s.degree, sh)?;
                check_num(t, &format!("{e}.velocity"), &Some(s.velocity.clone()), sh)?;
                check_num(t, &format!("{e}.bright"), &s.bright, sh)?;
                check_count(t, &format!("{e}.hits"), &s.hits, sh)?;
                check_turns(&format!("{e}.rotate_by"), &s.rotate_by, vs)?;
                check_jitter(take, t, &p, tr, sh)?;
                let reg = order_ranks(vs, s.register.order, &format!("{e}.register.order"))?;
                let pan = pans(vs, &tr.strip.pan, &format!("{p}.strip.pan"))?;
                let nv = vs.len();
                let n = s.grid as usize;
                for g in measures.clone() {
                    let slot = tl.slot(g, n as f64);
                    for v in 0..nv {
                        let at = |step: usize| Ctx {
                            t,
                            ev: None,
                            voice: Some(fv + v),
                            step,
                        };
                        let k = match s.hits_read {
                            HitsRead::Measure => match at(g * ms).count(&s.hits) {
                                Some(k) => Some(k),
                                None => continue,
                            },
                            HitsRead::Slot => None,
                        };
                        let turn = turn_of(&s.rotate_by, s.rotate, &vs[v].id);
                        let phase = (reg[v] as f64 / nv.max(1) as f64) * slot * s.stagger;
                        for i in slots_of(k, n, turn, &|i| {
                            let step = step_of(g, i, n as f64);
                            if play.contains(&step) {
                                at(step).count(&s.hits)
                            } else {
                                None
                            }
                        }) {
                            let step = step_of(g, i, n as f64);
                            if !play.contains(&step) {
                                continue;
                            }
                            let cx = at(step);
                            if cx.get(&s.gate).is_none() || !cx.holds(&tr.when) {
                                continue;
                            }
                            let Some(vel) = cx.num(&s.velocity) else {
                                continue;
                            };
                            let off = match &s.degree {
                                Some(d) => match cx.num(d) {
                                    Some(x) => x.clamp(0.0, 127.0) as usize,
                                    None => continue,
                                },
                                None => 0,
                            };
                            let (root, scale) = &led[step];
                            mine.push(Note {
                                t: tm(g) + phase + i as f64 * slot,
                                dur: slot * s.ring_slots,
                                midi: degree_midi(
                                    *root,
                                    scale,
                                    reg[v] * s.register.spacing_degrees as usize + off,
                                ),
                                vel,
                                pan: pan[v],
                                voice: fv + v,
                                bar: step - play.start,
                                kind: tr.kind.clone(),
                                gain: None,
                                attack: None,
                                levels: None,
                                chord: None,
                                track: Some(ci),
                                bright: s.bright.as_ref().and_then(|x| cx.num(x)),
                            });
                        }
                    }
                }
            }
            Emitter::Events(s) => {
                let ev = t.events.get(&s.table).ok_or_else(|| {
                    Error::invalid(
                        format!("{e}.table"),
                        format!("no event table {}; the table has: {}", s.table, names(t)),
                    )
                })?;
                let ((fv, nv), fields) = t
                    .event_meta
                    .get(&s.table)
                    .cloned()
                    .unwrap_or(((0, 0), vec![]));
                if nv == 0 && !ev.is_empty() {
                    return Err(Error::invalid(
                        format!("{e}.table"),
                        "this table's events have no voice; an events track plays voice events",
                    ));
                }
                let sh = Some((fv, nv));
                // A binding reads the event's own fields first, then the table's.
                let check_ev = |path: String, n: &Option<Num>| -> Result<(), Error> {
                    match n {
                        Some(Num::Bind(b)) if fields.contains(&b.field) => Ok(()),
                        _ => check_num(t, &path, n, sh),
                    }
                };
                check_ev(format!("{e}.velocity"), &Some(s.velocity.clone()))?;
                check_ev(format!("{e}.degree"), &s.degree)?;
                check_ev(format!("{e}.bright"), &s.bright)?;
                if let Some(w) = &tr.when
                    && !fields.contains(&w.field)
                {
                    check_pred(t, &format!("{p}.when"), &tr.when, sh)?;
                }
                let vs = &t.voices[fv..fv + nv];
                let reg = match &s.register {
                    Some(r) => Some((r, order_ranks(vs, r.order, &format!("{e}.register.order"))?)),
                    None => None,
                };
                let pan = pans(vs, &tr.strip.pan, &format!("{p}.strip.pan"))?;
                // Events in a step with no time inside it: their place in the step, by table order.
                // Only events this track sounds count: those of its voices, in the window, that
                // pass its `when`, with a velocity and a degree.
                let sounds = |x: &Event| {
                    if !play.contains(&x.step)
                        || !x
                            .voice
                            .and_then(|v| v.checked_sub(fv))
                            .is_some_and(|v| v < nv)
                    {
                        return false;
                    }
                    let cx = Ctx {
                        t,
                        ev: Some(&x.fields),
                        voice: x.voice,
                        step: x.step,
                    };
                    cx.holds(&tr.when)
                        && cx.num(&s.velocity).is_some()
                        && s.degree.as_ref().is_none_or(|d| cx.num(d).is_some())
                };
                let mut nth = vec![0usize; ev.len()];
                let mut per_step: BTreeMap<usize, usize> = BTreeMap::new();
                if s.within == Some(Within::InOrder) {
                    for (i, x) in ev.iter().enumerate() {
                        if sounds(x) {
                            let c = per_step.entry(x.step).or_insert(0);
                            nth[i] = *c;
                            *c += 1;
                        }
                    }
                }
                for (xi, x) in ev.iter().enumerate() {
                    if !play.contains(&x.step) {
                        continue;
                    }
                    let Some(v) = x.voice.and_then(|v| v.checked_sub(fv)).filter(|v| *v < nv)
                    else {
                        continue;
                    };
                    let b = x.step - play.start;
                    let cx = Ctx {
                        t,
                        ev: Some(&x.fields),
                        voice: x.voice,
                        step: x.step,
                    };
                    if !cx.holds(&tr.when) {
                        continue;
                    }
                    let Some(vel) = cx.num(&s.velocity) else {
                        continue;
                    };
                    let base = reg
                        .as_ref()
                        .map_or(0, |(r, rk)| rk[v] * r.spacing_degrees as usize);
                    let off = match &s.degree {
                        Some(d) => match cx.num(d) {
                            Some(y) => y.clamp(0.0, 127.0) as usize,
                            None => continue,
                        },
                        None => 0,
                    };
                    let (root, scale) = &led[x.step];
                    mine.push(Note {
                        t: t0(b)
                            + tl.of_step(
                                b,
                                match s.within {
                                    None => x.frac.clamp(0.0, 1.0),
                                    Some(Within::Together) => 0.0,
                                    Some(Within::InOrder) => {
                                        nth[xi] as f64 / per_step[&x.step] as f64
                                    }
                                },
                            ),
                        dur: s.ring_seconds,
                        midi: degree_midi(*root, scale, base + off),
                        vel,
                        pan: pan[v],
                        voice: fv + v,
                        bar: b,
                        kind: tr.kind.clone(),
                        gain: None,
                        attack: None,
                        levels: None,
                        chord: None,
                        track: Some(ci),
                        bright: s.bright.as_ref().and_then(|y| cx.num(y)),
                    });
                }
            }
            Emitter::Hold(s) => {
                if let Some(f) = &s.field {
                    t.step_field(&format!("{e}.field"), f)?;
                }
                check_pred(t, &format!("{p}.when"), &tr.when, None)?;
                check_num(t, &format!("{e}.level"), &Some(s.level.clone()), None)?;
                check_num(t, &format!("{e}.bright"), &s.bright, None)?;
                for (j, v) in s.variants.iter().enumerate() {
                    check_pred(
                        t,
                        &format!("{e}.variants[{j}].when"),
                        &Some(v.when.clone()),
                        None,
                    )?;
                }
                let at = |step: usize| Ctx {
                    t,
                    ev: None,
                    voice: None,
                    step,
                };
                // A step's note, level and brightness; None where the drone is silent.
                let value = |b: usize| {
                    let cx = at(play.start + b);
                    if s.field.as_ref().is_some_and(|f| cx.get(f).is_none())
                        || !cx.holds(&tr.when)
                        || !inside(b)
                    {
                        return None;
                    }
                    let var = s
                        .variants
                        .iter()
                        .find(|x| x.when.test(cx.get(&x.when.field)));
                    let m = var.and_then(|x| x.midi).unwrap_or(s.midi);
                    // A following drone moves by the step's root offset.
                    let shift = if s.follow {
                        i16::from(modes[play.start + b].0) - i16::from(take.harmony.root_midi)
                    } else if s.bass {
                        basses[play.start + b]
                    } else {
                        0
                    };
                    let rlv = reg_at[b].map_or(1.0, |r| tr.regions[r].level);
                    let lv = var
                        .and_then(|x| x.level)
                        .or_else(|| cx.num(&s.level))
                        .unwrap_or(0.0);
                    let mut l = lv * level * rlv;
                    if let Some(f) = &fade {
                        l *= f[b]?;
                    }
                    let mut br = s.bright.as_ref().and_then(|x| cx.num(x));
                    if let Some(f) = &bright {
                        let x = f[b]?;
                        br = Some(br.map_or(x, |o| o * x));
                    }
                    Some(((i16::from(m) + shift).clamp(0, 127) as u8, l, br))
                };
                let mut push = |x: f64, len: f64, v: Option<(u8, f64, Option<f64>)>, shut: bool| {
                    let (midi, lv, bright) = v.unwrap_or((s.midi, 0.0, None));
                    drone.push(Drone {
                        t: tl.at(x),
                        dur: tl.span_len(x, len),
                        midi,
                        level: if shut { 0.0 } else { lv },
                        track: Some(ci),
                        bright,
                        // Phase-locked to the first played step.
                        sway: s
                            .sway
                            .filter(|w| w.depth > 0.0)
                            // The sway keeps the calendar's step: a pace that bends the steps
                            // would otherwise split a held drone at every change of length.
                            .map(|w| [f64::from(w.steps) * tl.base(), w.depth, t0(0)]),
                        shut,
                    });
                    held += 1;
                };
                if let Some(sm) = &tr.sampler {
                    use sg_core::take::{Between, By};
                    let q = format!("{p}.sampler.by");
                    match &sm.by {
                        By::Spread {
                            hits, rotate_by, ..
                        } => {
                            check_count(t, &format!("{q}.hits"), hits, None)?;
                            // A drone is one sound: it has no voices to turn.
                            check_turns(&format!("{q}.rotate_by"), rotate_by, &[])?;
                        }
                        By::Chance { chance, .. } => {
                            check_num(t, &format!("{q}.chance"), &Some(chance.clone()), None)?;
                        }
                        _ => {}
                    }
                    let gate = s.field.as_deref().unwrap_or("");
                    if !silent {
                        let ms_ = moments(&sm.by, gate, &at, (0, "", t.labels.len()), &play, ms);
                        // The level changes only at a step, a moment or a cell's end.
                        let mut cuts: Vec<f64> = (0..=play.len()).map(|b| b as f64).collect();
                        for (x, cell) in &ms_ {
                            cuts.extend([*x, (x + cell).min(play.len() as f64)]);
                        }
                        cuts.sort_by(f64::total_cmp);
                        cuts.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
                        for w in cuts.windows(2) {
                            let (x, len) = (w[0], w[1] - w[0]);
                            let b = ((x + 1e-9) as usize).min(play.len() - 1);
                            let here = value(b);
                            let k = ms_.partition_point(|m| m.0 <= x + 1e-9);
                            let last = k.checked_sub(1).map(|i| ms_[i]);
                            let open = match (sm.between, last) {
                                (_, None) => None,
                                (Between::Rest, Some((m, cell))) => {
                                    (x < m + cell - 1e-9).then_some(here).flatten()
                                }
                                // The value at the moment, as long as every step since has one and
                                // lies in the same region.
                                (Between::Hold, Some((m, _))) => {
                                    let from = ((m + 1e-9) as usize).min(b);
                                    if (from..=b)
                                        .all(|j| value(j).is_some() && reg_at[j] == reg_at[from])
                                    {
                                        value(from)
                                    } else {
                                        None
                                    }
                                }
                            };
                            match open {
                                Some(v) => push(x, len, Some(v), false),
                                None => push(x, len, here, true),
                            }
                        }
                    }
                } else if !silent {
                    for b in 0..play.len() {
                        push(b as f64, 1.0, value(b), false);
                    }
                }
            }
            Emitter::Drums(d) => {
                check_pred(t, &format!("{p}.when"), &tr.when, None)?;
                // Drums read step fields only (one value a step), each with a path.
                for (k, n) in [
                    ("accent", &d.accent),
                    ("decay", &d.decay),
                    ("chance", &d.chance),
                    ("tuning", &d.tuning),
                ] {
                    if let Some(Num::Bind(b)) = n {
                        t.step_field(&format!("{e}.{k}.bind.field"), &b.field)?;
                    }
                }
                check_jitter(take, t, &p, tr, None)?;
                if let Some(sg_core::take::Jitter {
                    seconds: Num::Bind(b),
                    ..
                }) = &tr.jitter
                {
                    t.step_field(&format!("{p}.jitter.seconds.bind.field"), &b.field)?;
                }
                let mut mine = drum_hits(d, t, &play, (&tl, ci), &reg_at, tr, |b| {
                    !silent && inside(b)
                });
                if let Some(j) = &tr.jitter {
                    let lens = (0..play.len()).map(|b| tl.len(b)).collect();
                    let mut draw =
                        Draws::new(tr, j, t, play.start, lens, format!("{p}.jitter.seconds"));
                    mine.retain_mut(|h| draw.shift(&mut h.t, h.bar, None, &h.row));
                    draw.done()?;
                }
                if let Some(f) = &fade {
                    mine.retain(|h| f[h.bar].is_some());
                }
                held += mine.len();
                hits.extend(mine.into_iter().map(|mut h| {
                    let mut g = h.gain.unwrap_or(1.0) * level;
                    if let Some(f) = &fade {
                        g *= f[h.bar].unwrap_or(0.0);
                    }
                    h.gain = (g != 1.0).then_some(g);
                    h
                }));
            }
            Emitter::Kernel(k) => {
                check_pred(t, &format!("{p}.when"), &tr.when, None)?;
                // Run even when silent, so a muted kernel's params are checked now, not on unmute.
                let mut tex = Vec::new();
                let n = kernel(k, t, &play, &e, ci, (&tl, &tr.when, &modes[..]), &mut tex)?;
                tex.retain(|x| inside(x.bar));
                // A region's level scales its span's envelope; field_noise also reads strip.level.
                for x in &mut tex {
                    let r = reg_at[x.bar].map_or(1.0, |r| tr.regions[r].level);
                    let s = if k.kernel == "field_noise" {
                        level * r
                    } else {
                        r
                    };
                    if s != 1.0 {
                        for v in x.env.iter_mut().flatten() {
                            *v = if k.kernel == "field_noise" {
                                *v * s
                            } else {
                                (*v * s).min(1.0)
                            };
                        }
                    }
                }
                let n = if tr.regions.is_empty() { n } else { tex.len() };
                if !silent {
                    held += n;
                    texture.extend(tex);
                }
            }
        }
        if tr.octave != 0 {
            for n in &mut mine {
                // A note at the top may already be clamped there, so moving it would move the
                // wrong note: refused, like one that leaves the range.
                let m = i16::from(n.midi) + 12 * i16::from(tr.octave);
                n.midi = u8::try_from(m)
                    .ok()
                    .filter(|x| *x <= 127 && n.midi < 127)
                    .ok_or_else(|| {
                        Error::invalid(
                            format!("{p}.octave"),
                            format!(
                                "moves {} out of range (note {m}): choose an octave nearer 0",
                                t.voices.get(n.voice).map_or("a voice", |v| v.name.as_str())
                            ),
                        )
                    })?;
            }
        }
        if !tr.regions.is_empty() {
            mine.retain(|n| inside(n.bar));
            for n in &mut mine {
                if let Some(r) = reg_at[n.bar].map(|r| &tr.regions[r]) {
                    if let Some(k) = &r.kind {
                        n.kind = k.clone();
                    }
                    if r.level != 1.0 {
                        n.gain = Some(r.level);
                    }
                }
            }
            for n in &mut mine {
                let Some(o) = reg_at[n.bar]
                    .map(|r| tr.regions[r].octave)
                    .filter(|o| *o != 0)
                else {
                    continue;
                };
                let m = i16::from(n.midi) + 12 * i16::from(o);
                // A note at 0 or 127 was held at the edge of the range, so its pitch is not its
                // data's: moving it an octave would move that wrong pitch.
                if n.midi == 0 || n.midi == 127 {
                    return Err(Error::invalid(
                        format!("{p}.regions"),
                        "a note in this region is held at the edge of the pitch range, so an octave would move a wrong pitch: narrow the track's register first",
                    ));
                }
                if !(0..=127).contains(&m) {
                    return Err(Error::invalid(
                        format!("{p}.regions"),
                        "a region's octave moves a note out of range: move it fewer octaves",
                    ));
                }
                n.midi = m as u8;
            }
        }
        if let Some(j) = &tr.jitter {
            let lens = (0..play.len()).map(|b| tl.len(b)).collect();
            let mut draw = Draws::new(tr, j, t, play.start, lens, format!("{p}.jitter.seconds"));
            // A chord moves as one: its first string's draw is every string's.
            let mut lead: Option<((usize, usize), Option<f64>)> = None;
            mine.retain_mut(|n| {
                let key = n.chord.map(|c| (n.voice, c));
                if let (Some(k), Some((was, by))) = (key, lead)
                    && k == was
                {
                    n.t = (n.t + by.unwrap_or(0.0)).max(0.0);
                    return by.is_some();
                }
                let id = t.voices.get(n.voice).map_or("", |v| v.id.as_str());
                let t0 = n.t;
                let kept = draw.shift(&mut n.t, n.bar, Some(n.voice), id);
                lead = key.map(|k| (k, kept.then_some(n.t - t0)));
                kept
            });
            draw.done()?;
        }
        if let Some(cap) = &tr.cap {
            mine = apply_cap(mine, cap);
        }
        if silent {
            mine.clear();
        }
        // The strip level is a fader after the velocity law (level 0 still sounded at
        // the law's floor when it scaled velocity), so a note's velocity stays the data's.
        if level != 1.0 {
            for n in &mut mine {
                n.gain = Some(level * n.gain.unwrap_or(1.0));
            }
        }
        // The fade and brightness at each note's own step, as it starts.
        if let Some(f) = &fade {
            mine.retain_mut(|n| match f[n.bar] {
                Some(x) => {
                    n.gain = Some(x * n.gain.unwrap_or(1.0));
                    true
                }
                None => false,
            });
        }
        if let Some(f) = &bright {
            mine.retain_mut(|n| match f[n.bar] {
                Some(x) => {
                    n.bright = Some(n.bright.map_or(x, |o| o * x));
                    true
                }
                None => false,
            });
        }
        if off {
            continue;
        }
        infos.push(TrackInfo {
            id: tr.id.clone(),
            name: tr.name.clone(),
            kind: tr.kind.clone(),
            emitter: tr.emitter.name(),
            domain: match tr.emitter.domain() {
                sg_core::take::Domain::CalendarGrid => "calendar_grid",
                sg_core::take::Domain::EventStream => "event_stream",
            },
            level,
            mute: tr.strip.mute,
            solo: tr.strip.solo,
            events: mine.len() + held,
        });
        notes.extend(mine);
    }
    if !scenes.is_empty() {
        apply_scenes(
            take,
            &scenes,
            &tl,
            &mut infos,
            (&mut notes, &mut drone, &mut texture, &mut hits),
        );
    }
    let sounding = notes.len() + hits.len();
    if sounding > MAX_NOTES {
        return Err(Error::invalid(
            "take.tracks",
            format!(
                "{sounding} notes and hits; the limit is {MAX_NOTES}: play a shorter window, or thin a track"
            ),
        ));
    }
    // Stable: equal times keep track, then voice, order.
    notes.sort_by(|a, b| a.t.total_cmp(&b.t));
    // An opening and an ending (made, sg-take/4): the first and last chords held, on no track.
    if !play.is_empty() {
        if let Some(s) = &take.opening {
            drone.extend(span_drones(s, &modes_all[play.start], c.lead_in_seconds));
        }
        if let Some(s) = &take.ending {
            let at = tl.end(play.len());
            drone.extend(span_drones(s, &modes_all[play.end - 1], at));
        }
    }
    // Held layers too: a transport finds them by time; stable, so one track's
    // order is unchanged.
    drone.sort_by(|a, b| a.t.total_cmp(&b.t));
    texture.sort_by(|a, b| a.t.total_cmp(&b.t));
    let bs = &take.bars;
    let (vfv, vdata) = t.voice_field("take.bars.values", &bs.values)?;
    let (cfv, cdata) = t.voice_field("take.bars.coverage", &bs.coverage)?;
    // Coverage and baselines speak for the same voices as the values.
    let same = |path: &str, fv: usize, n: usize| {
        if fv == vfv && n == vdata.len() {
            Ok(())
        } else {
            Err(Error::invalid(
                path,
                "must cover the same voices as take.bars.values",
            ))
        }
    };
    same("take.bars.coverage", cfv, cdata.len())?;
    let summary = match &bs.summary {
        Some(f) => Some(t.step_field("take.bars.summary", f)?),
        None => None,
    };
    let nvoices = t.voices.len();
    let bars: Vec<Bar> = play
        .clone()
        .enumerate()
        .map(|(b, step)| {
            let mut values = vec![None; nvoices];
            for (v, row) in vdata.iter().enumerate() {
                values[vfv + v] = row[step];
            }
            Bar {
                index: b,
                label: t.labels[step].clone(),
                t: t0(b),
                dur: tl.len(b),
                values,
                coverage: cdata.iter().filter(|r| r[step].is_some()).count(),
                summary: summary.and_then(|s| s[step]),
            }
        })
        .collect();
    let baselines = match &bs.baselines {
        Some(f) => {
            let (fv, data) = t.voice_field("take.bars.baselines", f)?;
            same("take.bars.baselines", fv, data.len())?;
            let mut out = vec![None; nvoices];
            for (v, row) in data.iter().enumerate() {
                out[fv + v] = row.iter().flatten().next().copied();
            }
            out
        }
        None => vec![None; nvoices],
    };
    let mut piece = serde_json::Map::new();
    for p in parts {
        // The first shaper's words win a clash: its voice arrays are the ones
        // indexed from voice 0. A later shaper's arrays are not yet shifted to its voices.
        for (k, v) in &p.piece {
            piece.entry(k.clone()).or_insert_with(|| v.clone());
        }
    }
    for (k, f) in &take.exhibit {
        let path = format!("take.exhibit.{k}");
        let v = match t.field(&path, f)? {
            Field::Step(d) => json!(play.clone().map(|i| d[i]).collect::<Vec<_>>()),
            Field::Voice { first_voice, data } => json!(
                play.clone()
                    .map(|i| {
                        let mut row = vec![None; nvoices];
                        for (v, r) in data.iter().enumerate() {
                            row[first_voice + v] = r[i];
                        }
                        row
                    })
                    .collect::<Vec<_>>()
            ),
        };
        piece.insert(k.clone(), v);
    }
    piece.insert(
        "take".into(),
        json!({"id": take.id, "title": take.title, "origin": take.origin}),
    );
    let first = &parts[0];
    let words = take.words.clone().unwrap_or(sg_core::take::Words {
        value: None,
        summary: None,
        voice_noun: None,
    });
    let last = notes.iter().map(|n| n.t + n.dur).fold(0.0, f64::max);
    let duration = match &take.ending {
        Some(s) => (tl.end(bars.len()) + s.seconds).max(last) + 3.0,
        None => tl.end(bars.len()).max(last) + 3.0,
    };
    let mut sources = BTreeMap::new();
    for p in parts {
        sources.extend(p.sources.clone());
    }
    let mix = mix_line(take, t, &play, &tl, &notes, &hits)?;
    Ok(Score {
        schema: SCHEMA_TAKE,
        plan_kind: first.plan_kind,
        value_words: words.value.unwrap_or_else(|| first.value_words.clone()),
        summary_words: words.summary.unwrap_or_else(|| first.summary_words.clone()),
        voice_noun: words.voice_noun.unwrap_or_else(|| first.voice_noun.clone()),
        voices: t.voices.clone(),
        baselines,
        lead_in_seconds: c.lead_in_seconds,
        duration,
        bars,
        notes,
        drone,
        texture,
        hits: {
            hits.sort_by(|a, b| a.t.total_cmp(&b.t));
            hits
        },
        sources,
        engine_version: env!("CARGO_PKG_VERSION"),
        piece: Value::Object(piece),
        tracks: infos,
        bar_voices: (vdata.len() != t.voices.len()).then_some([vfv, vdata.len()]),
        mix,
    })
}

/// The whole mix's line (0.4.5): the filter's fader at each played step, one point where the
/// value differs from the point before. A gap writes no point: the player holds the last corner,
/// so a gap in one field neither darkens nor opens every voice. The space likewise, from a fader
/// or from the take's density (`density_line`).
fn mix_line(
    take: &Take,
    t: &Table,
    play: &std::ops::Range<usize>,
    tl: &Timeline,
    notes: &[Note],
    hits: &[Hit],
) -> Result<Option<sg_core::score::MixLine>, Error> {
    let Some(m) = &take.mix else { return Ok(None) };
    let points = |steps: Vec<Option<f64>>| {
        let mut out: Vec<[f64; 2]> = Vec::new();
        for (b, v) in steps.into_iter().enumerate() {
            let Some(v) = v else { continue };
            if out.last().is_none_or(|p| p[1] != v) {
                out.push([tl.t0(b), v]);
            }
        }
        out
    };
    let filter = track_fader(&m.filter, t, play, tl, "take.mix.filter")?.unwrap_or_default();
    let space = match &m.space {
        None => vec![],
        Some(Fader {
            density: Some(d), ..
        }) => density_line(d, play.len(), notes, hits),
        Some(f) => {
            track_fader(&Some(f.clone()), t, play, tl, "take.mix.space")?.unwrap_or_default()
        }
    };
    Ok(Some(sg_core::score::MixLine {
        filter: points(filter),
        resonance: m.resonance,
        space: points(space),
    }))
}

/// The scene over each played step (by its place in `take.scenes`), checked by label as a loop
/// card's span (forward, on a step the table has) and for overlap over the whole table. Empty
/// when the take has no scenes.
fn scene_steps(
    take: &Take,
    t: &Table,
    play: &std::ops::Range<usize>,
) -> Result<Vec<Option<usize>>, Error> {
    if take.scenes.is_empty() {
        return Ok(Vec::new());
    }
    let mut owner: Vec<Option<usize>> = vec![None; t.labels.len()];
    fn name(c: &sg_core::take::Loop) -> &str {
        if c.name.is_empty() { &c.id } else { &c.name }
    }
    for (i, c) in take.scenes.iter().enumerate() {
        let a = step_at(&t.labels, &c.from, &format!("take.scenes[{i}].from"))?;
        let z = step_at(&t.labels, &c.to, &format!("take.scenes[{i}].to"))?;
        if z < a {
            return Err(Error::invalid(
                format!("take.scenes[{i}]"),
                "a scene runs forward",
            ));
        }
        for (k, o) in owner[a..=z].iter_mut().enumerate() {
            if let Some(j) = o {
                return Err(Error::invalid(
                    "take.scenes",
                    format!(
                        "the scenes {} and {} overlap at {}: a step belongs to one scene at most",
                        name(&take.scenes[*j]),
                        name(c),
                        t.labels[a + k]
                    ),
                ));
            }
            *o = Some(i);
        }
    }
    Ok(owner[play.clone()].to_vec())
}

/// Scenes over the compiled events: inside a scene's span its mute list replaces the strips'
/// mutes, outside every span the strips hold. An event belongs to the step it starts in. One that
/// starts where its track is muted is dropped, whole: it does not start late when the span ends.
/// A note or drone that starts where its track sounds and runs on to where it is muted ends at that
/// step's start (a Follow path keeps its points up to the new end). Hits and textures are kept or
/// dropped by their start. Each track's event count loses what is dropped.
fn apply_scenes(
    take: &Take,
    scene_at: &[Option<usize>],
    tl: &Timeline,
    infos: &mut [TrackInfo],
    (notes, drone, texture, hits): (
        &mut Vec<Note>,
        &mut Vec<Drone>,
        &mut Vec<Texture>,
        &mut Vec<Hit>,
    ),
) {
    let n = scene_at.len();
    // The start of each played step, so a step's end is the next one's start.
    let starts: Vec<f64> = (0..n).map(|b| tl.t0(b)).collect();
    // Per compiled track: is it muted at each step, and where does it next fall silent after it.
    let plan: Vec<(Vec<bool>, Vec<f64>)> = infos
        .iter()
        .map(|info| {
            let strip = take
                .tracks
                .iter()
                .any(|tr| tr.id == info.id && tr.strip.mute);
            let muted: Vec<bool> = scene_at
                .iter()
                .map(|c| c.map_or(strip, |c| take.scenes[c].mute.contains(&info.id)))
                .collect();
            let mut next = vec![f64::INFINITY; n];
            for b in (0..n.saturating_sub(1)).rev() {
                next[b] = if muted[b + 1] {
                    starts[b + 1]
                } else {
                    next[b + 1]
                };
            }
            (muted, next)
        })
        .collect();
    // None: the event is dropped; Some(end): it ends there at the latest. Called through a
    // reference, so its one body serves the four kinds of event (the page's engine stays small).
    let fate: &dyn Fn(Option<usize>, f64) -> Option<f64> = &|track, t| {
        let Some((muted, next)) = track.and_then(|k| plan.get(k)) else {
            return Some(f64::INFINITY);
        };
        let b = starts.partition_point(|s| *s <= t + 1e-9).max(1) - 1;
        (!muted[b]).then_some(next[b])
    };
    let mut gone = vec![0usize; infos.len()];
    let mut drop = |track: Option<usize>| {
        if let Some(c) = track.and_then(|k| gone.get_mut(k)) {
            *c += 1;
        }
        false
    };
    notes.retain_mut(|x| match fate(x.track, x.t) {
        None => drop(x.track),
        Some(end) => {
            if x.t + x.dur > end {
                x.dur = end - x.t;
                if let Some(l) = &mut x.levels {
                    l.retain(|p| p.0 <= end);
                }
            }
            true
        }
    });
    drone.retain_mut(|x| match fate(x.track, x.t) {
        None => drop(x.track),
        Some(end) => {
            if x.t + x.dur > end {
                x.dur = end - x.t;
            }
            true
        }
    });
    texture.retain(|x| fate(x.track, x.t).is_some() || drop(x.track));
    hits.retain(|x| fate(x.track, x.t).is_some() || drop(x.track));
    for (info, g) in infos.iter_mut().zip(gone) {
        info.events = info.events.saturating_sub(g);
    }
}

/// Six places: the density's arithmetic is a count and divisions, so every target agrees.
fn round6(x: f64) -> f64 {
    (x * 1e6).round() / 1e6
}

/// The space from how busy the take is, one value a played step: the notes and hits that start in
/// the step (by their step in the score, over every track that sounds, after mutes and solo) as a
/// share of the busiest step's, rounded to six places; flipped so a quiet step gets more room; a
/// mean over `smooth_steps` each side (fewer at the take's ends); placed in `range`. A take with
/// nothing sounding has no busiest step: no value, so no point, and no division by zero.
fn density_line(d: &Density, n: usize, notes: &[Note], hits: &[Hit]) -> Vec<Option<f64>> {
    let mut count = vec![0u64; n];
    for b in notes
        .iter()
        .map(|x| x.bar)
        .chain(hits.iter().map(|h| h.bar))
    {
        if let Some(c) = count.get_mut(b) {
            *c += 1;
        }
    }
    let most = count.iter().copied().max().unwrap_or(0);
    if most == 0 {
        return vec![None; n];
    }
    let share: Vec<f64> = count
        .iter()
        .map(|c| {
            let u = round6(*c as f64 / most as f64);
            if d.flip { round6(1.0 - u) } else { u }
        })
        .collect();
    let w = usize::from(d.smooth_steps);
    let [lo, hi] = d.range;
    (0..n)
        .map(|b| {
            let (a, z) = (b.saturating_sub(w), (b + w).min(n - 1));
            let mean = round6(share[a..=z].iter().sum::<f64>() / (z - a + 1) as f64);
            Some(round6(lo + (hi - lo) * mean))
        })
        .collect()
}

/// The most notes and hits one score holds: the page pays by the note.
const MAX_NOTES: usize = 100_000;

/// The hit positions of k evenly spread hits on n slots, rotated (Euclidean rhythm).
pub fn euclid(k: usize, n: usize, rotate: usize) -> Vec<usize> {
    if n == 0 || k == 0 {
        return vec![];
    }
    let mut v: Vec<usize> = (0..n)
        .filter(|i| (i * k) % n < k)
        .map(|i| (i + rotate % n) % n)
        .collect();
    v.sort_unstable();
    v
}

/// Whether slot `i` is one of `euclid(k, n, rotate)`.
fn euclid_has(k: usize, n: usize, rotate: usize, i: usize) -> bool {
    n > 0 && ((i + n - rotate % n) % n * k) % n < k
}

/// A measure's hit slots: from one count for the measure, or from the count read at each slot,
/// where a slot with no count (a gap) is silent.
fn slots_of(
    k: Option<u32>,
    n: usize,
    turn: usize,
    here: &dyn Fn(usize) -> Option<u32>,
) -> Vec<usize> {
    match k {
        Some(k) => euclid((k as usize).min(n), n, turn),
        None => (0..n)
            .filter(|&i| here(i).is_some_and(|k| euclid_has((k as usize).min(n), n, turn, i)))
            .collect(),
    }
}

/// A voice's turn: its own, by site id, or the track's.
fn turn_of(by: &BTreeMap<String, u32>, rotate: u32, id: &str) -> usize {
    by.get(id).copied().unwrap_or(rotate) as usize
}

/// Every id a `rotate_by` names is a voice of the track.
fn check_turns(path: &str, by: &BTreeMap<String, u32>, vs: &[VoiceInfo]) -> Result<(), Error> {
    match by.keys().find(|k| !vs.iter().any(|v| &v.id == *k)) {
        None => Ok(()),
        Some(k) => Err(Error::invalid(
            path,
            if vs.is_empty() {
                format!("no voice {k}: this track is one sound, so set rotate")
            } else {
                let ids: Vec<&str> = vs.iter().map(|v| v.id.as_str()).collect();
                format!("no voice {k}; this track's voices are: {}", ids.join(", "))
            },
        )),
    }
}

fn check_jitter(
    take: &Take,
    t: &Table,
    p: &str,
    tr: &sg_core::take::Track,
    sh: Option<(usize, usize)>,
) -> Result<(), Error> {
    let Some(j) = &tr.jitter else { return Ok(()) };
    let path = format!("{p}.jitter.seconds");
    if let Num::Bind(b) = &j.seconds
        && b.field == take.bars.coverage
    {
        return Err(Error::invalid(
            format!("{path}.bind.field"),
            "jitter may not follow the coverage field: a listener would hear coverage as timing",
        ));
    }
    if matches!(tr.emitter, Emitter::Drums(_)) {
        return Ok(());
    }
    check_num(t, &path, &Some(j.seconds.clone()), sh)
}

/// A track's jitter draws. Each is keyed by track id, voice or row id, the table's step and the
/// note's place among that voice's notes in the step, so reordering sites or moving the play
/// window moves no draw.
struct Draws<'a> {
    j: &'a sg_core::take::Jitter,
    t: &'a Table,
    start: usize,
    track: u32,
    seen: BTreeMap<(usize, String), u32>,
    /// Each played step's length: a spread of half a step or more is refused (`err`), since a
    /// note could land in the next step and change what was measured when.
    lens: Vec<f64>,
    path: String,
    err: Option<Error>,
}

impl<'a> Draws<'a> {
    fn new(
        tr: &sg_core::take::Track,
        j: &'a sg_core::take::Jitter,
        t: &'a Table,
        start: usize,
        lens: Vec<f64>,
        path: String,
    ) -> Self {
        Draws {
            j,
            t,
            start,
            track: fnv1a(&tr.id),
            seen: BTreeMap::new(),
            lens,
            path,
            err: None,
        }
    }

    /// The first refusal met while drawing, if any.
    fn done(self) -> Result<(), Error> {
        self.err.map_or(Ok(()), Err)
    }

    /// Moves a time, held at 0 or later; false where the jitter has no value (the note rests).
    fn shift(&mut self, time: &mut f64, bar: usize, voice: Option<usize>, id: &str) -> bool {
        let step = self.start + bar;
        let cx = Ctx {
            t: self.t,
            ev: None,
            voice,
            step,
        };
        let n = self.seen.entry((bar, id.to_string())).or_default();
        let k = *n;
        *n += 1;
        let Some(most) = cx.num(&self.j.seconds) else {
            return false;
        };
        let spread = most.abs() + self.j.bias_seconds.abs();
        let len = self.lens.get(bar).copied().unwrap_or(f64::INFINITY);
        if spread >= len / 2.0 {
            self.err.get_or_insert_with(|| {
                Error::invalid(
                    &self.path,
                    format!(
                        "the jitter spreads {spread:.3} s, and step {} lasts {len:.3} s: keep the spread under half a step ({:.3} s), or slow the pace there",
                        self.t.labels[step],
                        len / 2.0
                    ),
                )
            });
            return false;
        }
        let z = (0..4u32)
            .map(|c| {
                let h = mix(self.j.seed, &[self.track, fnv1a(id), step as u32, k, c]);
                f64::from(h) / 4_294_967_296.0
            })
            .sum::<f64>()
            / 2.0
            - 1.0;
        let off = ((self.j.bias_seconds + most * z) * 1e6).round() / 1e6;
        *time = (*time + off).max(0.0);
        true
    }
}

/// The value at a share of sorted values, as a slice cuts them.
fn quantile(sorted: &[f64], q: f64) -> Option<f64> {
    (!sorted.is_empty()).then(|| sorted[((sorted.len() - 1) as f64 * q).floor() as usize])
}

/// A voice's moments, in time order: each one's place in steps from the first played step, and
/// the length of its cell in steps.
fn moments<'a>(
    by: &sg_core::take::By,
    gate: &str,
    at: &dyn Fn(usize) -> Ctx<'a>,
    (v, id, nsteps): (usize, &str, usize),
    play: &std::ops::Range<usize>,
    ms: usize,
) -> Vec<(f64, f64)> {
    use sg_core::take::{By, Cell, Happening};
    let len = play.len() as f64;
    let mut out = Vec::new();
    match by {
        By::Spread {
            hits,
            grid,
            rotate,
            rotate_by,
            hits_read,
        } => {
            let (n, cell) = (*grid as usize, ms as f64 / f64::from(*grid));
            let turn = turn_of(rotate_by, *rotate, id);
            for g in play.start / ms..play.end.div_ceil(ms) {
                let k = match hits_read {
                    HitsRead::Measure => match at(g * ms).count(hits) {
                        Some(k) => Some(k),
                        None => continue,
                    },
                    HitsRead::Slot => None,
                };
                let x0 = (g * ms) as f64 - play.start as f64;
                let here = |i: usize| {
                    let step = g * ms + ((i as f64 * cell + 1e-9) as usize).min(ms - 1);
                    if play.contains(&step) {
                        at(step).count(hits)
                    } else {
                        None
                    }
                };
                out.extend(
                    slots_of(k, n, turn, &here)
                        .into_iter()
                        .map(|i| (x0 + i as f64 * cell, cell)),
                );
            }
        }
        By::Grid { steps, cell } => {
            let w = match cell {
                Cell::Steps(n) => f64::from(*n),
                Cell::PerStep(n) => 1.0 / f64::from(*n),
            };
            let n = (len / w).ceil() as usize;
            out.extend(
                steps
                    .bytes()
                    .cycle()
                    .take(n)
                    .enumerate()
                    .filter(|(_, c)| *c == b'x')
                    .map(|(i, _)| (i as f64 * w, w)),
            );
        }
        By::Chance { chance, seed } => {
            for (b, step) in play.clone().enumerate() {
                let u = f64::from(mix(*seed, &[step as u32, v as u32])) / 4_294_967_296.0;
                if at(step).num(chance).is_some_and(|c| u < c) {
                    out.push((b as f64, 1.0));
                }
            }
        }
        By::Event { on } => {
            let get = |i: usize| (i < nsteps).then(|| at(i).get(gate)).flatten();
            let sorted = |mut xs: Vec<f64>| {
                xs.sort_by(f64::total_cmp);
                xs
            };
            let values = || sorted((0..nsteps).filter_map(get).collect());
            let change = |i: usize| Some((get(i)? - get(i.checked_sub(1)?)?).abs());
            // The next different value after step `i`, unless a gap or the end comes first.
            let turn =
                |i: usize, x: f64| (i + 1..nsteps).map(get).find(|y| *y != Some(x)).flatten();
            let cut = match on {
                Happening::Peak | Happening::Trough => None,
                Happening::Rises(q) | Happening::Falls(q) => quantile(&values(), *q),
                Happening::Jumps(q) => {
                    quantile(&sorted((0..nsteps).filter_map(change).collect()), *q)
                }
            };
            for (b, step) in play.clone().enumerate() {
                let hit = (|| {
                    let (x, was) = (get(step)?, get(step.checked_sub(1)?)?);
                    Some(match on {
                        Happening::Peak => x > was && turn(step, x)? < x,
                        Happening::Trough => x < was && turn(step, x)? > x,
                        Happening::Rises(_) => x >= cut? && was < cut?,
                        Happening::Falls(_) => x < cut? && was >= cut?,
                        // A step with no change never counts, whatever the quantile.
                        Happening::Jumps(_) => x != was && (x - was).abs() >= cut?,
                    })
                })();
                if hit == Some(true) {
                    out.push((b as f64, 1.0));
                }
            }
        }
        By::Every { every, offset } => {
            out.extend(
                (*offset as usize..play.len())
                    .step_by(*every as usize)
                    .map(|b| (b as f64, 1.0)),
            );
        }
    }
    // A first measure that starts before the played window, or a cell past its end.
    out.retain(|(x, _)| *x >= 0.0 && *x < len);
    out
}

fn apply_cap(mut notes: Vec<Note>, cap: &sg_core::take::Cap) -> Vec<Note> {
    notes.sort_by(|a, b| a.t.total_cmp(&b.t));
    let mut last: BTreeMap<usize, f64> = BTreeMap::new();
    let mut per: BTreeMap<(usize, usize), u32> = BTreeMap::new();
    // A chord counts as one note: its first string is kept or not, and the others go with it.
    let mut chords: BTreeMap<(usize, usize), bool> = BTreeMap::new();
    let mut keep = |n: &Note| {
        let key = if cap.per_voice { n.voice } else { usize::MAX };
        if last
            .get(&key)
            .is_some_and(|l| n.t - l + 1e-9 < cap.min_gap_seconds)
        {
            return false;
        }
        if let Some(m) = cap.max_per_step {
            let c = per.entry((n.bar, key)).or_default();
            if *c >= m {
                return false;
            }
            *c += 1;
        }
        last.insert(key, n.t);
        true
    };
    notes
        .into_iter()
        .filter(|n| match n.chord {
            None => keep(n),
            Some(c) => *chords.entry((n.voice, c)).or_insert_with(|| keep(n)),
        })
        .collect()
}

/// A 32-bit integer hash: the same take always draws the same hits.
fn mix(mut h: u32, parts: &[u32]) -> u32 {
    for &x in parts {
        h ^= x.wrapping_mul(0x9e37_79b9);
        h = h.rotate_left(13).wrapping_mul(0x85eb_ca6b);
        h ^= h >> 16;
        h = h.wrapping_mul(0xc2b2_ae35);
        h ^= h >> 13;
    }
    h
}

fn fnv1a(s: &str) -> u32 {
    s.bytes().fold(0x811c_9dc5_u32, |h, b| {
        (h ^ u32::from(b)).wrapping_mul(0x0100_0193)
    })
}

/// The hits of a drum track over the played steps: the pattern repeats from the first
/// played step (from a region's first step inside a region); a cell reads the step it starts on;
/// a bound channel with no value at that step drops the hit (a gap is silence).
fn drum_hits(
    d: &sg_core::take::Drums,
    t: &Table,
    play: &std::ops::Range<usize>,
    (tl, ci): (&Timeline, usize),
    reg_at: &[Option<usize>],
    tr: &sg_core::take::Track,
    on: impl Fn(usize) -> bool,
) -> Vec<Hit> {
    use sg_core::take::Cell;
    let mut out = Vec::new();
    let (per, every) = match d.cell {
        Cell::Steps(n) => (1u32, n.max(1)),
        Cell::PerStep(n) => (n.max(1), 1u32),
    };
    let len = d.length.max(1) as u64;
    let mut rel = 0u64; // steps since the pattern last restarted
    for (b, step) in play.clone().enumerate() {
        if b > 0 && reg_at[b] != reg_at[b - 1] {
            rel = 0;
        }
        let here = rel;
        rel += 1;
        if !on(b) || !here.is_multiple_of(u64::from(every)) {
            continue;
        }
        let cx = Ctx {
            t,
            ev: None,
            voice: None,
            step,
        };
        if !cx.holds(&tr.when) {
            continue;
        }
        let val = |n: &Option<Num>, rest: f64| match n {
            None => Some(rest),
            Some(n) => cx.num(n),
        };
        let (Some(accent), Some(decay), Some(chance), Some(tune)) = (
            val(&d.accent, -6.0),
            val(&d.decay, 0.15),
            val(&d.chance, 1.0),
            val(&d.tuning, 0.0),
        ) else {
            continue;
        };
        let rlv = reg_at[b].map_or(1.0, |r| tr.regions[r].level);
        for sub in 0..per {
            let cell = here / u64::from(every) * u64::from(per) + u64::from(sub);
            let j = (cell % len) as usize;
            for r in d.rows.iter().filter(|r| !r.mute) {
                let c = r.steps.as_bytes().get(j).copied().unwrap_or(b'.');
                if c == b'.' {
                    continue;
                }
                let u = f64::from(mix(d.seed, &[fnv1a(&r.id), step as u32, sub])) / 4_294_967_296.0;
                if c != b'X' && u >= chance {
                    continue;
                }
                let db = (accent + if c == b'X' { 6.0 } else { 0.0 } + r.level_db).min(12.0);
                out.push(Hit {
                    kit: match r.drum {
                        sg_core::take::Drum::Block | sg_core::take::Drum::Shaker => {
                            sg_core::take::KitName::Drawn
                        }
                        _ => d.kit,
                    },
                    t: tl.sub(b, sub, per),
                    drum: r.drum,
                    // Rounded to 1e-9: wasm and native powf can differ in the last bit (parity check).
                    amp: (10f64.powf(db / 20.0) * 1e9).round() / 1e9,
                    decay: decay.clamp(0.02, 1.0),
                    tune: tune.round().clamp(-12.0, 12.0),
                    pan: r.pan,
                    bar: b,
                    track: Some(ci),
                    row: r.id.clone(),
                    gain: (rlv != 1.0).then_some(rlv),
                });
            }
        }
    }
    out
}

/// Each played step's region (its index in `tr.regions`), checked: labels exist, each region
/// runs forward, and regions are in step order without overlap.
fn regions_at(
    tr: &sg_core::take::Track,
    t: &Table,
    play: &std::ops::Range<usize>,
    p: &str,
) -> Result<Vec<Option<usize>>, Error> {
    let mut out = vec![None; play.len()];
    let mut prev: Option<usize> = None;
    for (j, r) in tr.regions.iter().enumerate() {
        let q = format!("{p}.regions[{j}]");
        let (a, z) = (
            step_at(&t.labels, &r.from, &format!("{q}.from"))?,
            step_at(&t.labels, &r.to, &format!("{q}.to"))?,
        );
        if z < a {
            return Err(Error::invalid(&q, "a region ends at or after its start"));
        }
        if prev.is_some_and(|e| a <= e) {
            return Err(Error::invalid(
                &q,
                "regions run in step order without overlap",
            ));
        }
        prev = Some(z);
        for (b, step) in play.clone().enumerate() {
            if (a..=z).contains(&step) {
                out[b] = Some(j);
            }
        }
    }
    Ok(out)
}

/// What a kernel reads besides its table: the timeline, the track's gate and each step's mode.
type KernelCx<'a> = (&'a Timeline, &'a Option<Predicate>, &'a [(u8, Vec<u8>)]);

/// The kernel table's code. Each kernel reads typed parameters and returns its event count.
fn kernel(
    k: &sg_core::take::Kernel,
    t: &Table,
    play: &std::ops::Range<usize>,
    path: &str,
    ti: usize,
    (tl, when, modes): KernelCx,
    out: &mut Vec<Texture>,
) -> Result<usize, Error> {
    match k.kernel.as_str() {
        "pillow_texture" => {
            #[derive(serde::Deserialize)]
            #[serde(deny_unknown_fields)]
            struct P {
                curve: String,
                #[serde(default = "pts")]
                points: usize,
                #[serde(default)]
                degree: Option<usize>,
            }
            fn pts() -> usize {
                48
            }
            let p: P = sg_core::error::body(&format!("{path}.params"), &k.params)?;
            if !(2..=1024).contains(&p.points) {
                return Err(Error::invalid(
                    format!("{path}.params.points"),
                    "must be 2 to 1024",
                ));
            }
            if p.degree.is_some_and(|d| d > 48) {
                return Err(Error::invalid(
                    format!("{path}.params.degree"),
                    "must be 0 to 48",
                ));
            }
            let curves = t.curves.get(&p.curve).ok_or_else(|| {
                Error::invalid(
                    format!("{path}.params.curve"),
                    format!(
                        "no curve {}; curves: {}",
                        p.curve,
                        t.curves.keys().cloned().collect::<Vec<_>>().join(", ")
                    ),
                )
            })?;
            let tex_max = play
                .clone()
                .filter_map(|i| curves[i].as_ref())
                .flat_map(|c| c.iter().copied())
                .filter(|x| x.is_finite())
                .fold(0.0f32, f32::max);
            let n0 = out.len();
            let n = p.points.max(2);
            for (b, step) in play.clone().enumerate() {
                let cx = Ctx {
                    t,
                    ev: None,
                    voice: None,
                    step,
                };
                if !cx.holds(when) {
                    continue;
                }
                let Some(curve) = curves[step]
                    .as_ref()
                    .filter(|c| c.iter().any(|x| x.is_finite()))
                else {
                    continue;
                };
                let env = (0..n)
                    .map(|i| {
                        let x = curve[i * (curve.len() - 1) / (n - 1)];
                        (x.is_finite() && tex_max > 0.0)
                            .then(|| f32_dec((x / tex_max).clamp(0.0, 1.0)))
                    })
                    .collect();
                out.push(Texture {
                    t: tl.t0(b),
                    dur: tl.len(b),
                    bar: b,
                    env,
                    track: Some(ti),
                    midi: p.degree.map(|d| {
                        let (root, scale) = &modes[step];
                        degree_midi(*root, scale, d)
                    }),
                    bright: None,
                    pan: None,
                });
            }
            Ok(out.len() - n0)
        }
        "field_noise" => {
            let fp = sg_core::take::field_noise_params(&format!("{path}.params"), &k.params)?;
            let col_of = |name: &str, n: &Num| -> Result<Option<&[Option<f64>]>, Error> {
                match n {
                    Num::Fixed(_) => Ok(None),
                    Num::Bind(b) => Ok(Some(
                        t.step_field(&format!("{path}.params.{name}.bind.field"), &b.field)?,
                    )),
                }
            };
            let lv_col = col_of("level", &fp.level)?;
            let br_col = fp
                .bright
                .as_ref()
                .map(|n| col_of("bright", n))
                .transpose()?
                .flatten();
            let pn_col = fp
                .pan
                .as_ref()
                .map(|n| col_of("pan", n))
                .transpose()?
                .flatten();
            let eval = |n: &Num, col: Option<&[Option<f64>]>, step: usize| -> Option<f64> {
                match n {
                    Num::Fixed(x) => Some(*x),
                    Num::Bind(b) => col?[step].filter(|x| x.is_finite()).map(|x| bind(b, x)),
                }
            };
            let n0 = out.len();
            for (b, step) in play.clone().enumerate() {
                let cx = Ctx {
                    t,
                    ev: None,
                    voice: None,
                    step,
                };
                if !cx.holds(when) {
                    continue;
                }
                let Some(lv) = eval(&fp.level, lv_col, step) else {
                    continue;
                };
                let bright = match &fp.bright {
                    Some(n) => {
                        let Some(v) = eval(n, br_col, step) else {
                            continue;
                        };
                        Some(v)
                    }
                    None => None,
                };
                let pan = match &fp.pan {
                    Some(n) => {
                        let Some(v) = eval(n, pn_col, step) else {
                            continue;
                        };
                        Some(v)
                    }
                    None => None,
                };
                out.push(Texture {
                    t: tl.t0(b),
                    dur: tl.len(b),
                    bar: b,
                    env: vec![Some(lv)],
                    track: Some(ti),
                    midi: None,
                    bright,
                    pan,
                });
            }
            Ok(out.len() - n0)
        }
        other => Err(Error::invalid(
            format!("{path}.kernel"),
            format!("kernel {other} is not built"),
        )),
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_noise;
