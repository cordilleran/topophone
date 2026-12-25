//! A take (the `sg-take/4` document; `take/1` is its plan kind in a session): what a piece plays,
//! as data. Shapers read sources into a step table; `derive` adds fields to it; each track turns
//! fields into sound through one emitter, and a strip sets its level, pan, mute and solo. One
//! harmony lane per take: pitched tracks name scale degrees, never MIDI notes, so a change of
//! mode moves them all. A track that still needs its own code is a `kernel` track, named in the
//! kernel table, with typed parameters; each new kernel is a decision row.
//!
//! Types and validation only; the compiler is `sg-score::take`.
use crate::error::Error;
use crate::source::valid_id;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const SCHEMA: &str = "sg-take/4";
/// The take format this build reads and writes. Before 1.0 the number goes up with any change
/// to the format, and `upgrade` carries a take from each older number forward.
pub const VERSION: u32 = 4;
/// The most steps a take's time-stamped shaper makes, and a blank take over a source.
pub const MAX_STEPS: i64 = 8192;

/// Checks a take document's schema before it is parsed. A take from a newer build is refused in
/// words, not by an unknown-field error; a take from an older format is carried forward, one
/// number at a time. 2 added only optional fields (a slice's `below`, a track's `sampler`, a drum
/// track's `kit`), and the `time_series` shaper, `octave` and `sum` before it, so a 1 becomes a 2 unchanged.
/// 3 adds a `time_series` bucket and lets a take have no tracks, so a 2 becomes a 3 unchanged.
/// 4 adds optional fields only (a spread's `rotate_by` and `hits_read`, a track's `jitter`), so a 3
/// becomes a 4 unchanged.
pub fn upgrade(doc: &mut serde_json::Value) -> Result<(), Error> {
    let schema = doc
        .get("schema")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("");
    // Only the plain spelling counts: "sg-take/04" or "sg-take/+4" is not a version.
    let n = schema
        .strip_prefix("sg-take/")
        .filter(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) && !n.starts_with('0'))
        .map(|n| n.parse::<u32>().unwrap_or(u32::MAX));
    match n {
        Some(n @ 1..=VERSION) => {
            // One step a number. Every step so far adds optional fields only, so it is the
            // schema string alone; a step that moves a field goes in its own arm here.
            for to in n + 1..=VERSION {
                step_to(doc, to);
            }
            Ok(())
        }
        Some(n) if n > VERSION => Err(bad(
            "take.schema",
            format!("this take is {schema}, made by a newer version; this version reads {SCHEMA}"),
        )),
        _ => Err(bad("take.schema", format!("expected {SCHEMA}"))),
    }
}

/// Carries a take document from `to - 1` to `to`.
fn step_to(doc: &mut serde_json::Value, to: u32) {
    // 2, 3 and 4 each added optional fields only.
    doc["schema"] = format!("sg-take/{to}").into();
}

/// A kernel a take may name: what it emits, and its parameters (name, what it is), so a desk
/// or an agent can show and edit them. Each new kernel is a decision row.
pub struct KernelSpec {
    pub name: &'static str,
    pub doc: &'static str,
    pub params: &'static [(&'static str, &'static str)],
}

pub const KERNELS: &[KernelSpec] = &[
    KernelSpec {
        name: "pillow_texture",
        doc: "the Snow Course pillow: one envelope per step from a daily curve (until an envelope can nest inside a coarser step)",
        params: &[
            (
                "curve",
                "the curve to read (a shaper's, such as snow.pillow)",
            ),
            ("points", "envelope points per step, 2 to 1024 (default 48)"),
            (
                "degree",
                "a scale degree, 0 to 48: the held note when the track's voice is pitched, not noise",
            ),
        ],
    },
    KernelSpec {
        name: "field_noise",
        doc: "a band of noise driven by step fields: loudness, brightness and place",
        params: &[
            ("level", "loudness, 0 to 1 (fixed or bound to a step field)"),
            (
                "bright",
                "band centre, 0 to 1 (250 Hz to 6,000 Hz, fixed or bound)",
            ),
            ("pan", "place left to right, -1 to 1 (fixed or bound)"),
        ],
    },
];

/// Typed parameters of the `field_noise` kernel.
#[derive(Debug, Clone, PartialEq)]
pub struct FieldNoiseParams {
    pub level: Num,
    pub bright: Option<Num>,
    pub pan: Option<Num>,
}

/// Reads `field_noise` kernel params, naming each field's path on error.
pub fn field_noise_params(
    path: &str,
    params: &serde_json::Value,
) -> Result<FieldNoiseParams, Error> {
    let Some(m) = params.as_object() else {
        return Err(bad(format!("{path}.level"), "level is required"));
    };
    let Some(lv) = m.get("level").filter(|v| !v.is_null()) else {
        return Err(bad(format!("{path}.level"), "level is required"));
    };
    let level: Num = crate::error::body(&format!("{path}.level"), lv)?;
    let bright = m
        .get("bright")
        .filter(|v| !v.is_null())
        .map(|v| crate::error::body(&format!("{path}.bright"), v))
        .transpose()?;
    let pan = m
        .get("pan")
        .filter(|v| !v.is_null())
        .map(|v| crate::error::body(&format!("{path}.pan"), v))
        .transpose()?;
    Ok(FieldNoiseParams { level, bright, pan })
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Take {
    /// `sg-take/4`.
    pub schema: String,
    pub id: String,
    #[serde(default)]
    pub title: String,
    /// Where the take came from: the pack, the take it forked, who made it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<Origin>,
    /// The software and version that last wrote the take ("Topophone 0.1.0"). Informative only:
    /// `schema` decides how a take is read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub made_with: Option<String>,
    pub shapers: Vec<Shaper>,
    pub clock: Clock,
    pub harmony: Harmony,
    #[serde(default)]
    pub derive: Vec<Derive>,
    /// Layers: a named field and its transform steps, after `derive`. A track names
    /// the layer it plays; an unloaded layer's tracks stay in the take but are not compiled.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub layers: Vec<Layer>,
    pub tracks: Vec<Track>,
    pub bars: BarsSpec,
    /// Fields shown in the piece block by key (`ratio`, `placed`), for the words and the
    /// before/after view.
    #[serde(default)]
    pub exhibit: std::collections::BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub words: Option<Words>,
    /// The map's layers: their order (index 0 draws on top) and style. Absent: the
    /// page draws one layer per voiced track in track order.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub map: Option<MapSpec>,
    /// The sources the take was saved on, each by its id and a hash of its values and their
    /// meaning (`m1:`). Opened on other data (other units, years, places or flags),
    /// the take is refused in words. Absent on a pack's own takes and on drafts.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sources: Vec<SourceRef>,
    /// Loops saved as cards (sg-take/4): spans by step label, at most 32. The player loops one
    /// and may queue the next; a take plays the same with or without them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub loops: Vec<Loop>,
    /// Scenes (0.4.5): spans by step label, at most 16, none overlapping. Inside a scene's span
    /// its `mute` list replaces every track's `strip.mute`; outside every span the strips hold.
    /// One score: the WAV and the roll play the arrangement. Data only leaves them out.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scenes: Vec<Scene>,
    /// A made span before the data (sg-take/4): the first chord held, with no pulse and no
    /// bass, for `seconds`; the data starts that much later. Data only leaves it out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opening: Option<Span>,
    /// A made span after the data (sg-take/4): the last measures slow to twice their length,
    /// then the last chord is held for `seconds` and fades while the tail rings. Data only
    /// leaves it out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ending: Option<Span>,
    /// The whole mix (0.4.5): a low-pass on everything heard, drums and reverb too, its corner
    /// over the take. Absent: the mix is open, and the take scores to the bytes it had.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mix: Option<Mix>,
    /// Where the player's loop sits (0.5, D200): its first and last measure by step label, as a
    /// loop card's, kept so a saved take or a draft opens with the loop where it was left. The
    /// score does not read it. Absent: the page's own default span.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loop_span: Option<[String; 2]>,
    /// Whether the player's loop is on (0.5, D200); left out when off.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub loop_on: bool,
}

/// The whole mix: a filter that follows a step field or is drawn, 0 (dark) to 1 (open), and its
/// peak at the corner, 0 (none, left out) to 1. A gap in a bound field holds the filter where it
/// was; it never darkens or opens the mix.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Mix {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filter: Option<Fader>,
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub resonance: f64,
    /// The space (0.4.5 P1): how much of the reverb is heard, 0 (little) to 1 (the most), from a
    /// fader (bound or drawn) or from how busy the take is (the fader's `density`, the one fader
    /// that may take it). Absent: the reverb as the render spec sets it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub space: Option<Fader>,
}

/// Space from how busy the take is: the notes and hits that start in each played step over every
/// sounding track, as a share of the busiest step's; `flip` gives a quiet step more room; a mean
/// over `smooth_steps` each side (0 to 16); then placed in `range` (within 0 to 1).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Density {
    #[serde(default)]
    pub flip: bool,
    #[serde(default = "unit_range")]
    pub range: [f64; 2],
    #[serde(default)]
    pub smooth_steps: u8,
}

fn unit_range() -> [f64; 2] {
    [0.0, 1.0]
}

/// An opening or an ending: how long it holds, and its chord as semitones above the harmony's
/// root at that step (no note below the root, so no bass). Absent: the root, the fifth and the
/// scale's third an octave up.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Span {
    pub seconds: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chord: Option<Vec<u8>>,
}

/// A loop card or a scene: a span of steps by label, `from` to `to` inclusive. A scene (0.4.5)
/// also names the tracks muted inside it, by id, in place of each strip's own mute; a loop card
/// mutes nothing. One type, not two, so the page's engine stays small.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Loop {
    pub id: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// A scene's muted tracks (left out when none); refused on a loop card.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mute: Vec<String>,
    pub from: String,
    pub to: String,
}

/// A scene: a loop card's span with the tracks muted inside it.
pub type Scene = Loop;

/// A source a take was saved on.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SourceRef {
    pub id: String,
    /// `m1:` and 16 hex digits.
    pub hash: String,
}

/// The map's layers, in drawing order (index 0 on top).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MapSpec {
    pub layers: Vec<MapLayer>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum MapSize {
    #[default]
    Value,
    Fixed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum MapShape {
    #[default]
    Circle,
    Square,
    Triangle,
    Diamond,
}

/// One map layer: a voiced track's sites, how they are drawn, and whether they light when the
/// track sounds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MapLayer {
    pub id: String,
    #[serde(default = "yes")]
    pub on: bool,
    /// The track whose notes light the sites.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lit_by: Option<String>,
    #[serde(default)]
    pub size: MapSize,
    /// Symbol radius in screen pixels, 2 to 40.
    #[serde(default = "nine")]
    pub radius: f64,
    #[serde(default)]
    pub shape: MapShape,
    /// A series colour slot, 0 to 5.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<u8>,
    #[serde(default = "one")]
    pub opacity: f64,
    #[serde(default)]
    pub labels: bool,
    #[serde(default = "yes")]
    pub lit: bool,
}

fn nine() -> f64 {
    9.0
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Origin {
    #[serde(default)]
    pub pack: Option<String>,
    #[serde(default)]
    pub take: Option<String>,
    /// `gw`, `agent`, a person's handle.
    #[serde(default)]
    pub by: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Words {
    #[serde(default)]
    pub value: Option<String>,
    #[serde(default)]
    pub summary: Option<String>,
    #[serde(default)]
    pub voice_noun: Option<String>,
}

/// A shaper reads one source into the step table. Its fields are named `<id>.<field>`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind")]
pub enum Shaper {
    /// April 1 snow per voice per spring year (fields `apr1`, `apr1_shown`, step fields
    /// `pillow_apr1`; curve `pillow`).
    #[serde(rename = "snow_course")]
    SnowCourse(SnowShaper),
    /// One water year of a daily series per gauge (fields `value`, `usual`).
    #[serde(rename = "daily_series")]
    DailySeries(DailyShaper),
    /// A window of a time-stamped source, on a fixed grid of minutes: several variables as
    /// fields of the same sites, and the step fields `hour` and `elapsed_hours`.
    #[serde(rename = "time_series")]
    TimeSeries(TimeShaper),
}

impl Shaper {
    pub fn id(&self) -> &str {
        match self {
            Shaper::SnowCourse(s) => &s.id,
            Shaper::DailySeries(s) => &s.id,
            Shaper::TimeSeries(s) => &s.id,
        }
    }
    pub fn source(&self) -> &str {
        match self {
            Shaper::SnowCourse(s) => &s.source,
            Shaper::DailySeries(s) => &s.source,
            Shaper::TimeSeries(s) => &s.source,
        }
    }
    /// Derive steps on the shaper's own steps, before it is fused (a baseline over its whole
    /// record, not over the clock's steps). Their ids are named `<shaper>.<id>`.
    pub fn derive(&self) -> &[Derive] {
        match self {
            Shaper::SnowCourse(s) => &s.derive,
            Shaper::DailySeries(s) => &s.derive,
            Shaper::TimeSeries(s) => &s.derive,
        }
    }
    pub fn align(&self) -> Option<&Align> {
        match self {
            Shaper::SnowCourse(s) => s.align.as_ref(),
            Shaper::DailySeries(s) => s.align.as_ref(),
            Shaper::TimeSeries(_) => None,
        }
    }
    /// The piece kind whose words the shaper's fields carry.
    pub fn plan_kind(&self) -> &'static str {
        match self {
            Shaper::SnowCourse(_) => "snow_course/1",
            Shaper::DailySeries(_) => "daily_series/1",
            Shaper::TimeSeries(_) => "time_series/1",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SnowShaper {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<Origin>,
    pub source: String,
    #[serde(default = "snw")]
    pub variable: String,
    #[serde(default = "time_var")]
    pub time_variable: String,
    pub voices: Vec<crate::snow_course::VoiceDef>,
    #[serde(default)]
    pub texture_station: Option<String>,
    pub window_days: i64,
    /// Survey days besides April 1, each a voice field named by its id.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub survey_days: Vec<crate::snow_course::SurveyDay>,
    #[serde(default = "rec_first")]
    pub record_first_year: i32,
    #[serde(default = "rec_last")]
    pub record_last_year: i32,
    #[serde(default)]
    pub derive: Vec<Derive>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub align: Option<Align>,
}

/// How a shaper whose steps differ from the clock's lands on it (annual onto
/// daily): each clock day takes the value of the year it falls in (`hold`), or only the day
/// `at` (`MM-DD`) does. A year runs from `year_start_month` (10: the water year, named by the
/// year it ends, as a snow course's spring year is). Values are placed, never interpolated.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Align {
    #[serde(default)]
    pub hold: bool,
    #[serde(default)]
    pub at: Option<String>,
    #[serde(default = "october")]
    pub year_start_month: u8,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DailyShaper {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<Origin>,
    pub source: String,
    pub variable: String,
    #[serde(default = "time_var")]
    pub time_variable: String,
    pub gauges: Vec<String>,
    pub year: i32,
    #[serde(default = "october")]
    pub start_month: u8,
    #[serde(default)]
    pub min_valid: Option<f64>,
    #[serde(default)]
    pub usual: crate::daily_series::Usual,
    #[serde(default)]
    pub derive: Vec<Derive>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub align: Option<Align>,
}

/// One step per grid stamp; a stamp the source lacks is a step with no values. `from` and `to`
/// are labels in the shaper's own offset (`2026-10-16T07:00-05:00`, or `Z` at 0).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TimeShaper {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<Origin>,
    pub source: String,
    #[serde(default = "time_var")]
    pub time_variable: String,
    pub sites: Vec<String>,
    pub fields: Vec<TimeField>,
    /// The grid's step, in minutes. Left out (0) when the shaper has a bucket.
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub step_minutes: u32,
    /// Steps by calendar period instead of a grid: each field's `stat` over the period's values.
    /// `from` and `to` are then dates (`YYYY-MM-DD`), and the steps run from the period that holds
    /// `from` to the one that holds `to`, whatever the source covers, so tables join.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bucket: Option<Bucket>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,
    /// Added to UTC for the labels and `hour`: fixed, with no daylight saving.
    #[serde(default, skip_serializing_if = "is_zero_i16")]
    pub utc_offset_minutes: i16,
    #[serde(default)]
    pub derive: Vec<Derive>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TimeField {
    pub id: String,
    pub variable: String,
    /// With a bucket: what the period's values become. Required there, and refused without one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stat: Option<BucketStat>,
    /// With a bucket: a period with fewer values than this is a step with no value. Required for
    /// a sum (a sum over part of a period is not the period's); otherwise 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_count: Option<u32>,
}

/// A calendar period. A week starts on Monday and is labelled by it; a month is `YYYY-MM`; a year
/// that starts in another month than January is named by the year it ends.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bucket {
    pub by: BucketBy,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub year_start_month: Option<u8>,
    /// A year's statistic over a window of days: only values within `days` of this month and
    /// day, in each year, enter it. Left out: the whole year.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub around: Option<Around>,
}

/// A window of days in each year: the centre (month and day) and the reach each side, so the
/// window is `2 * days + 1` days long. 29 February is never a centre.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Around {
    pub month: u8,
    pub day: u8,
    pub days: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BucketBy {
    Day,
    Week,
    Month,
    Year,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BucketStat {
    Mean,
    Sum,
    Lowest,
    Highest,
    Last,
    /// The middle value (the mean of the two middle values when the count is even).
    Median,
}

/// The end of a stamp label: `Z`, or the offset as `-05:00`.
pub fn offset_suffix(minutes: i16) -> String {
    if minutes == 0 {
        return "Z".into();
    }
    let m = minutes.unsigned_abs();
    let sign = if minutes < 0 { '-' } else { '+' };
    format!("{sign}{:02}:{:02}", m / 60, m % 60)
}

/// A label like `2026-10-16T07:00` followed by the shaper's own offset.
fn is_stamp(s: &str, offset: i16) -> bool {
    let Some(t) = s.strip_suffix(offset_suffix(offset).as_str()) else {
        return false;
    };
    t.len() == 16
        && t.bytes()
            .zip("0000-00-00T00:00".bytes())
            .all(|(c, p)| match p {
                b'0' => c.is_ascii_digit(),
                _ => c == p,
            })
}

fn is_zero_i8(x: &i8) -> bool {
    *x == 0
}

fn is_zero_i16(x: &i16) -> bool {
    *x == 0
}

fn snw() -> String {
    "snw".into()
}
fn time_var() -> String {
    "time".into()
}
fn rec_first() -> i32 {
    1929
}
fn rec_last() -> i32 {
    2025
}
fn october() -> u8 {
    10
}
fn one() -> f64 {
    1.0
}

/// The take's clock: seconds per step, the lead-in, and which steps play (labels, inclusive).
/// Derived fields see every step, so a playback change never moves a baseline.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Clock {
    pub step_seconds: f64,
    pub lead_in_seconds: f64,
    #[serde(default)]
    pub play: Option<[String; 2]>,
    /// Steps in a measure: series and pattern slots are laid over the measure, counted from the
    /// table's first step (never the play window). None: every step is its own measure.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub measure_steps: Option<u32>,
    /// The pace (sg-take/4): a factor on `step_seconds` at each step, 0.25 to 4 (2 is twice as
    /// long), held through a measure. Read from a step field or drawn. None: the calendar's
    /// own pace, every step `step_seconds`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pace: Option<Fader>,
}

impl Clock {
    /// Steps in a measure, 1 when the take has no measures.
    pub fn measure(&self) -> usize {
        self.measure_steps.unwrap_or(1).max(1) as usize
    }
}

/// The harmony lane: a root and a scale, and optionally a mode per step chosen by a step field
/// (mode i where i edges are at or below the value; mode 0 where the field is empty).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Harmony {
    pub root_midi: u8,
    pub scale: Vec<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub changes: Option<Changes>,
    /// A chord progression set by hand: blocks in step order, each from its step
    /// label to the next block's. Steps before the first block keep the take's key. Refused
    /// together with `changes` (the data's own progression).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub progression: Vec<Chord>,
    /// How the chords move (0.4.5): by root (every data pitch jumps with the chord, the
    /// default, left out), or the short way (each block's root in the octave nearest the last).
    #[serde(default, skip_serializing_if = "Lead::is_root")]
    pub lead: Lead,
    /// A chord loop picked by a step field (0.5, Water Year Rings, D201): each range of the field
    /// owns a loop of scale degrees, walked on a grid of measures; a change of loop starts the
    /// new one at its first chord. Kept with `changes` (which picks the mode); refused with a
    /// hand progression.
    /// Kept as JSON and read by `Harmony::chord_loop`: serde types for it cost 5.7 KB more wasm.
    #[serde(default, rename = "loop", skip_serializing_if = "Option::is_none")]
    pub chord_loop: Option<serde_json::Value>,
}

impl Harmony {
    /// The chord loop, read from its JSON with every key checked (unknown keys refused, as
    /// elsewhere in a take). None: the take has none.
    #[inline(never)]
    pub fn chord_loop(&self) -> Result<Option<ChordLoop>, Error> {
        use serde_json::{Map, Value};
        let Some(v) = &self.chord_loop else {
            return Ok(None);
        };
        let p = "take.harmony.loop";
        let shape = || {
            bad(
                p,
                "a loop is {field, edges, loops: [{id, degrees}], measures, guard}",
            )
        };
        let keys = |o: &Map<String, Value>, ks: &[&str]| o.keys().all(|k| ks.contains(&k.as_str()));
        let num = |x: &Value| x.as_u64().and_then(|d| u8::try_from(d).ok());
        let o = v
            .as_object()
            .filter(|o| keys(o, &["field", "edges", "loops", "measures", "guard"]))
            .ok_or_else(shape)?;
        let lp = ChordLoop {
            field: o
                .get("field")
                .and_then(Value::as_str)
                .ok_or_else(shape)?
                .into(),
            edges: o
                .get("edges")
                .and_then(Value::as_array)
                .and_then(|a| a.iter().map(Value::as_f64).collect())
                .ok_or_else(shape)?,
            measures: o.get("measures").and_then(num).ok_or_else(shape)?,
            guard: match o.get("guard") {
                None => false,
                Some(g) => g.as_bool().ok_or_else(shape)?,
            },
            loops: o
                .get("loops")
                .and_then(Value::as_array)
                .and_then(|a| {
                    a.iter()
                        .map(|l| {
                            let l = l.as_object().filter(|l| keys(l, &["id", "degrees"]))?;
                            Some(LoopChords {
                                id: l.get("id")?.as_str()?.into(),
                                degrees: l
                                    .get("degrees")?
                                    .as_array()?
                                    .iter()
                                    .map(num)
                                    .collect::<Option<_>>()?,
                            })
                        })
                        .collect::<Option<Vec<_>>>()
                })
                .ok_or_else(shape)?,
        };
        if lp.edges.len() > 15
            || lp.edges.iter().any(|x| !x.is_finite())
            || lp.edges.windows(2).any(|w| w[0] >= w[1])
        {
            return Err(bad(
                format!("{p}.edges"),
                "edges must be at most 15 finite values, each above the last",
            ));
        }
        check_ids(&format!("{p}.loops"), lp.loops.iter().map(|l| &l.id))?;
        if lp.loops.len() != lp.edges.len() + 1 {
            return Err(bad(format!("{p}.loops"), "need one more loop than edges"));
        }
        if !(1..=16).contains(&lp.measures) {
            return Err(bad(
                format!("{p}.measures"),
                "a chord lasts 1 to 16 measures",
            ));
        }
        let modes = self.changes.iter().flat_map(|c| &c.modes);
        if modes.clone().any(|m| m.bass_offset.is_some()) {
            return Err(bad(
                "take.harmony.changes",
                "with a chord loop the bass is each chord's root: leave bass_offset out",
            ));
        }
        // Every scale the loop can meet: the take's and each mode `changes` picks.
        let least = modes
            .map(|m| m.scale.len())
            .fold(self.scale.len(), usize::min);
        for (i, l) in lp.loops.iter().enumerate() {
            if !(1..=8).contains(&l.degrees.len())
                || l.degrees.iter().any(|d| usize::from(*d) >= least)
            {
                return Err(bad(
                    format!("{p}.loops[{i}].degrees"),
                    format!(
                        "1 to 8 degrees, each below {least}: the fewest tones of a scale the loop meets"
                    ),
                ));
            }
        }
        Ok(Some(lp))
    }
}

/// The chord loop (D201, D205). Loop i where i edges are at or below the field's value. At each
/// grid line (`measures` measures, counted from the table's first step) the field is read: the
/// same loop moves to its next chord, another loop starts at its first, and an empty field holds
/// loop and place. Before the first value there is no loop. A chord is degree d of the mode in
/// force: its root the mode's root plus `scale[d]`, the scale turned to start there.
#[derive(Debug, Clone, PartialEq)]
pub struct ChordLoop {
    pub field: String,
    pub edges: Vec<f64>,
    pub loops: Vec<LoopChords>,
    pub measures: u8,
    /// The songs' guard (D205): on a seven-tone scale, a diminished chord (root to
    /// fifth six semitones) plays as the chord a third below. Off by default.
    pub guard: bool,
}

/// One range's loop: its scale degrees in order.
#[derive(Debug, Clone, PartialEq)]
pub struct LoopChords {
    pub id: String,
    pub degrees: Vec<u8>,
}

/// How a chord block's data pitches are placed (0.4.5, Ruling D179). `Root`: on the block's
/// root, so every pitch moves with the chord. `Nearest`: the block's true root an octave down, up
/// or not at all, whichever lies nearest the last block's placed root; degree 0 stays the root, so
/// the chord is heard. Each placed root stays within an octave of its true root, so a change moves
/// at most six semitones while the last placed root lies within 18 semitones of the new true root,
/// and more after a long climb or fall, or where a placing would leave MIDI 0 to 127.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Lead {
    #[default]
    Root,
    Nearest,
}

impl Lead {
    pub fn is_root(&self) -> bool {
        *self == Lead::Root
    }
}

/// One block of a progression: its root as semitones from the take's root, and its scale (the
/// take's when absent).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Chord {
    pub id: String,
    /// The step label the block starts at.
    pub from: String,
    #[serde(default)]
    pub root_offset: i8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale: Option<Vec<u8>>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// The bass under this block, in semitones from the take's root (sg-take/4), apart from the
    /// block's root. A drone with `bass` plays it. None: the block's root.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bass_offset: Option<i8>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Changes {
    pub field: String,
    pub edges: Vec<f64>,
    pub modes: Vec<Mode>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Mode {
    pub id: String,
    #[serde(default)]
    pub root_offset: i8,
    pub scale: Vec<u8>,
    /// The bass under this mode, as a chord block's (sg-take/4).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bass_offset: Option<i8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stat {
    Median,
    Mean,
    Min,
    Max,
    /// How many values there are (across voices: how many voices have one).
    Count,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Over {
    /// Every step the shaper made (the record).
    #[default]
    All,
    /// The steps the clock plays.
    Play,
}

/// A derived field (tier 1 `derive`). Each names its output `id`, read by later steps and tracks.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum Derive {
    /// Per voice, one statistic over steps, held at every step.
    Baseline {
        id: String,
        of: String,
        stat: Stat,
        #[serde(default)]
        over: Over,
    },
    /// `of / to`. Where `to` is at or below 0: `on_zero[0]` if `of` is above 0, else
    /// `on_zero[1]`; with no `on_zero`, empty.
    Ratio {
        id: String,
        of: String,
        to: String,
        #[serde(default)]
        on_zero: Option<[f64; 2]>,
        /// Set only by a layer's "share of usual" step, never read from a file: a usual value at
        /// or below zero is then refused in words rather than left empty.
        #[serde(skip)]
        refuse_zero: bool,
    },
    /// `of + to * mul`, empty where either is. The shape is `of`'s; `to` may be a step field.
    Sum {
        id: String,
        of: String,
        to: String,
        #[serde(default = "one", skip_serializing_if = "is_one")]
        mul: f64,
    },
    /// One statistic across voices per step: a step field.
    Reduce { id: String, of: String, stat: Stat },
    /// Per voice, the place of each value between its lowest and highest (0 to 1), on a log
    /// scale if asked, rounded to `digits` places (so every target agrees).
    Rescale {
        id: String,
        of: String,
        #[serde(default)]
        log: bool,
        #[serde(default)]
        over: Over,
        #[serde(default)]
        digits: Option<u8>,
    },
    /// The mean of the values in a window of `window` steps (centred if asked). An empty step
    /// stays empty: gaps stay gaps.
    Smooth {
        id: String,
        of: String,
        window: usize,
        #[serde(default)]
        centred: bool,
        /// What the window gives: the mean unless another is named (median, min or max).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        stat: Option<Stat>,
    },
    /// `x[t] - x[t - lag]`, empty where either is.
    Diff { id: String, of: String, lag: usize },
    /// `x * mul + add`.
    Affine {
        id: String,
        of: String,
        #[serde(default = "one")]
        mul: f64,
        #[serde(default)]
        add: f64,
    },
    /// An event table: one event per upward crossing of `above`, at least `refractory` steps
    /// apart per voice. Each event carries `value` (the value that crossed).
    Crossings {
        id: String,
        of: String,
        above: f64,
        #[serde(default)]
        refractory: usize,
    },
    /// Per voice, each value's place among the voice's values (the share below it), 0 to 1.
    Rank {
        id: String,
        of: String,
        #[serde(default)]
        over: Over,
    },
    /// Per voice, only values from the voice's `above` quantile to its `below` quantile stay
    /// (0 to 1, both ends kept). No `below`: no top end.
    Slice {
        id: String,
        of: String,
        above: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        below: Option<f64>,
    },
    /// Per voice, each value divided by how many voices sound at that step, to the power `exp`
    /// (0.5: the square root). A voice sounds when its value is at or above `above` (0 to 1) of
    /// the way from the field's lowest value to its highest, over every voice and the record;
    /// with none sounding, the value is kept. So each voice is quieter in a crowd.
    Crowd {
        id: String,
        of: String,
        above: f64,
        #[serde(default = "half")]
        exp: f64,
    },
    /// A step field: how many events of a table fall in each step.
    Bin { id: String, events: String },
    /// A step field: 1 on each step whose date label falls on `month`-`day`, else empty.
    OnDay { id: String, month: u8, day: u8 },
    /// Per voice, one statistic over each measure's steps (`clock.measure_steps`), held at every
    /// step of the measure. Empty where the measure has a gap, unless it has `min_count` values.
    Measure {
        id: String,
        of: String,
        stat: Stat,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        min_count: Option<u32>,
    },
}

impl Derive {
    pub fn id(&self) -> &str {
        match self {
            Derive::Baseline { id, .. }
            | Derive::Ratio { id, .. }
            | Derive::Reduce { id, .. }
            | Derive::Rescale { id, .. }
            | Derive::Smooth { id, .. }
            | Derive::Diff { id, .. }
            | Derive::Affine { id, .. }
            | Derive::Crossings { id, .. }
            | Derive::Rank { id, .. }
            | Derive::Slice { id, .. }
            | Derive::Crowd { id, .. }
            | Derive::Bin { id, .. }
            | Derive::OnDay { id, .. }
            | Derive::Measure { id, .. }
            | Derive::Sum { id, .. } => id,
        }
    }
}

/// A number, fixed (`{"fixed": 0.5}`) or bound to a field (`{"bind": {...}}`):
/// `range[0] + (range[1] - range[0]) * t`, with `t` the value's place in `domain`, clamped to 0
/// to 1 (flipped if asked), rounded if asked. Tagged, so a wrong key is named in the error.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Num {
    Fixed(f64),
    Bind(Binding),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Binding {
    pub field: String,
    #[serde(default = "unit")]
    pub domain: [f64; 2],
    pub range: [f64; 2],
    #[serde(default)]
    pub flip: bool,
    #[serde(default)]
    pub round: bool,
    /// The Brewer's levels: the value's place snapped to one of `levels` evenly spaced steps
    /// across the range (2 to 12), before `round`. None: continuous.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub levels: Option<u8>,
    /// Curve: the value's place raised to this power before it is spread over the range
    /// (0.2 to 5). Below 1 lifts the low values (0.7 is the Superior Ice Year ice level); above 1
    /// holds them down. None: straight.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub curve: Option<f64>,
}

fn unit() -> [f64; 2] {
    [0.0, 1.0]
}

/// A count, fixed (`{"fixed": 3}`) or by levels (`{"levels": {...}}`): `base` plus how many
/// `edges` are at or below the value.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Count {
    Fixed(u32),
    Levels(Levels),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Levels {
    pub field: String,
    pub edges: Vec<f64>,
    #[serde(default = "one_u")]
    pub base: u32,
}

fn one_u() -> u32 {
    1
}
fn one_count() -> Count {
    Count::Fixed(1)
}

impl Default for Count {
    fn default() -> Self {
        one_count()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Op {
    #[serde(rename = "<")]
    Lt,
    #[serde(rename = "<=")]
    Le,
    #[serde(rename = ">")]
    Gt,
    #[serde(rename = ">=")]
    Ge,
    #[serde(rename = "==")]
    Eq,
    #[serde(rename = "!=")]
    Ne,
}

/// `field op value` (tier 1 `when`). False where the field is empty.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Predicate {
    pub field: String,
    pub op: Op,
    pub value: f64,
}

impl Predicate {
    pub fn test(&self, x: Option<f64>) -> bool {
        let Some(x) = x else { return false };
        let v = self.value;
        match self.op {
            Op::Lt => x < v,
            Op::Le => x <= v,
            Op::Gt => x > v,
            Op::Ge => x >= v,
            Op::Eq => x == v,
            Op::Ne => x != v,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Order {
    /// The order the shaper lists its voices in.
    Listed,
    Elevation,
    Lon,
    Lat,
}

/// Each voice's base degree: its rank in `order` times `spacing_degrees`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Register {
    pub order: Order,
    pub spacing_degrees: u8,
}

/// A track's domain: steps on the clock's calendar grid, or an event table's own times.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Domain {
    CalendarGrid,
    EventStream,
}

/// A variant replaces parts of a struck note where its predicate holds (the first that holds).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Variant {
    pub id: String,
    pub when: Predicate,
    #[serde(default)]
    pub count: Option<u32>,
    #[serde(default)]
    pub velocity: Option<f64>,
    #[serde(default)]
    pub ring_slots: Option<f64>,
    /// Semitones from the note's pitch (bare ground: -12).
    #[serde(default)]
    pub semitones: i8,
    /// Drop the degree binding (the voice's base degree only).
    #[serde(default)]
    pub base_degree_only: bool,
    /// The render kind for these notes.
    #[serde(default)]
    pub kind: Option<String>,
}

/// Struck notes per voice per step. A voice sounds where `gate` has a value; `count` notes walk
/// up the scale from the voice's degree (down where `walk_down_when` holds), one per slot.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Series {
    pub gate: String,
    pub register: Register,
    #[serde(default)]
    pub degree: Option<Num>,
    pub velocity: Num,
    #[serde(default)]
    pub count: Count,
    #[serde(default)]
    pub walk_down_when: Option<Predicate>,
    /// Slots per step.
    #[serde(default = "one")]
    pub sub_steps: f64,
    /// Voices are spread over this share of a slot, in register order.
    #[serde(default)]
    pub stagger: f64,
    pub ring_slots: f64,
    #[serde(default)]
    pub bright: Option<Num>,
    #[serde(default)]
    pub variants: Vec<Variant>,
    /// Carry (the Brewer's articulation): a voice's single note that repeats the
    /// pitch and sound of its note on the step before is not struck again; that note is held
    /// on through this step instead. Off by default, so a take without it sounds as before.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub tie: bool,
    /// Swell: the share of each note's length taken by its rise, 0 to 0.9. Zero (the
    /// default, left out) strikes.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub attack: f64,
    /// Follow (with Carry): a held note's level follows each step's velocity, so a voice
    /// that keeps its pitch is not struck again and still gets louder or quieter with the data.
    /// Off by default, so a take without it sounds as before.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub glide: bool,
}

fn is_zero(x: &f64) -> bool {
    *x == 0.0
}

/// k of n hits on a grid inside each step (Euclidean, rotated), per voice.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pattern {
    pub gate: String,
    pub register: Register,
    #[serde(default)]
    pub degree: Option<Num>,
    pub velocity: Num,
    pub hits: Count,
    pub grid: u32,
    #[serde(default)]
    pub rotate: u32,
    /// A voice's own turn, by its site id; a voice not named takes `rotate`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub rotate_by: BTreeMap<String, u32>,
    #[serde(default, skip_serializing_if = "HitsRead::is_measure")]
    pub hits_read: HitsRead,
    pub ring_slots: f64,
    #[serde(default)]
    pub stagger: f64,
    #[serde(default)]
    pub bright: Option<Num>,
}

/// One struck note per event of a table, at the event's time. Bindings read the event's fields.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Events {
    pub table: String,
    #[serde(default)]
    pub register: Option<Register>,
    #[serde(default)]
    pub degree: Option<Num>,
    pub velocity: Num,
    pub ring_seconds: f64,
    #[serde(default)]
    pub bright: Option<Num>,
    /// Events in a step with no time inside it (sg-take/4): `together` at the step's start, or
    /// `in_order`, spread evenly through the step in the table's order. None: each event's own
    /// time. No time inside a step is invented as data: the words say which.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub within: Option<Within>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Within {
    Together,
    InOrder,
}

/// A held tone per step: MIDI note and level, silent (level 0) where `field` is empty or `when`
/// fails. Variants change the note or the level.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Hold {
    /// A step field: silent (level 0) where it is empty or the track's `when` fails. None: a
    /// bed, held on every step.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub field: Option<String>,
    /// The note (a drone's register is absolute).
    pub midi: u8,
    pub level: Num,
    #[serde(default)]
    pub bright: Option<Num>,
    #[serde(default)]
    pub variants: Vec<HoldVariant>,
    /// Follow the progression: the note moves by the step's root offset from the take's
    /// root (a progression's block or a `changes` mode). Off by default.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub follow: bool,
    /// Play the bass (sg-take/4): the note moves by the step's bass offset (a block's or a
    /// mode's `bass_offset`, else its root offset), apart from the chord, so no data pitch moves.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub bass: bool,
    /// Breathing (the Brewer's breath): the level dips by up to `depth` at mid-period,
    /// over `steps` steps, phase-locked to the take's first played step. Absent: steady.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sway: Option<Sway>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sway {
    pub steps: u32,
    pub depth: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HoldVariant {
    pub id: String,
    pub when: Predicate,
    #[serde(default)]
    pub midi: Option<u8>,
    #[serde(default)]
    pub level: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Kernel {
    pub kernel: String,
    #[serde(default)]
    pub params: serde_json::Value,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Emitter {
    Series(Series),
    Pattern(Pattern),
    Events(Events),
    Hold(Hold),
    Kernel(Kernel),
    /// A drum pattern on the take's clock.
    Drums(Drums),
}

/// A drum pattern: `length` cells repeat from the
/// first played step; a cell is `n` steps or `1/n` of a step. The four channels are the Brewer's V4
/// channels, each fixed or bound to a step field. Chance is drawn from a seeded hash, never at
/// play time, and an accented cell always sounds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Drums {
    #[serde(default = "sixteen", skip_serializing_if = "is_sixteen")]
    pub length: u32,
    #[serde(default, skip_serializing_if = "Cell::is_default")]
    pub cell: Cell,
    /// The sounds: drawn by the synth deck, or sampled.
    #[serde(default, skip_serializing_if = "KitName::is_drawn")]
    pub kit: KitName,
    pub rows: Vec<DrumRow>,
    /// dB, -24 to 0; fixed -6 when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accent: Option<Num>,
    /// Seconds, 0.02 to 1; fixed 0.15 when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decay: Option<Num>,
    /// 0 to 1; fixed 1 when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chance: Option<Num>,
    /// Semitones, -12 to 12, rounded; fixed 0 when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tuning: Option<Num>,
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub seed: u32,
}

fn sixteen() -> u32 {
    16
}
fn is_sixteen(x: &u32) -> bool {
    *x == 16
}
fn is_zero_u32(x: &u32) -> bool {
    *x == 0
}
fn is_zero_f64(x: &f64) -> bool {
    *x == 0.0
}

/// How a pattern cell sits on the clock: `{"steps": n}` (a cell lasts n steps) or
/// `{"per_step": n}` (n cells in a step).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Cell {
    Steps(u32),
    PerStep(u32),
}

impl Default for Cell {
    fn default() -> Self {
        Cell::Steps(1)
    }
}

impl Cell {
    fn is_default(&self) -> bool {
        *self == Cell::Steps(1)
    }
}

/// A drum track's sounds. The sampled kit has no woodblock or shaker: those two are drawn in both.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KitName {
    #[default]
    Drawn,
    Sampled,
}

impl KitName {
    pub fn is_drawn(&self) -> bool {
        *self == KitName::Drawn
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DrumRow {
    pub id: String,
    pub drum: Drum,
    /// One character a cell: '.' rest, 'x' hit, 'X' accented hit.
    pub steps: String,
    /// The row's level, -24 to +12 dB (to +6 before 0.4.2: a kick at its loudest was still quiet).
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub level_db: f64,
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub pan: f64,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub mute: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Drum {
    Kick,
    Snare,
    Hat,
    Block,
    Shaker,
    Crash,
    Ride,
    China,
    Tom,
}

impl Emitter {
    pub fn domain(&self) -> Domain {
        match self {
            Emitter::Events(_) => Domain::EventStream,
            _ => Domain::CalendarGrid,
        }
    }
    pub fn name(&self) -> &'static str {
        match self {
            Emitter::Series(_) => "series",
            Emitter::Pattern(_) => "pattern",
            Emitter::Events(_) => "events",
            Emitter::Hold(_) => "hold",
            Emitter::Kernel(_) => "kernel",
            Emitter::Drums(_) => "drums",
        }
    }
}

/// Fixed (`{"fixed": -0.3}`) or spread (`{"spread": {"order": "lon", "width": 0.8}}`): voices
/// evenly by rank in `order` across +-`width` (west left by `lon`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Pan {
    Fixed(f64),
    Spread(Spread),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Spread {
    pub order: Order,
    pub width: f64,
}

/// The track's desk strip.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Strip {
    /// Multiplies note velocity and held level.
    pub level: f64,
    pub pan: Option<Pan>,
    pub mute: bool,
    pub solo: bool,
    /// A fade over the take (sg-take/4): a factor on `level` at each step, 0 to 2, read from a
    /// step field or drawn. It shapes each note as it starts and each step of a drone, not a
    /// note already ringing. A gap in a bound field is silent.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fade: Option<Fader>,
    /// Brightness over the take (sg-take/4): the low-pass corner at each step, 0 (dark) to 1
    /// (open), on the brightness channel notes and drones already have. A note's own
    /// brightness is multiplied by it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bright: Option<Fader>,
}

impl Default for Strip {
    fn default() -> Self {
        Strip {
            level: 1.0,
            pan: None,
            mute: false,
            solo: false,
            fade: None,
            bright: None,
        }
    }
}

/// A value over the take, one at each step (sg-take/4): read from a step field through a
/// mapping card (`bind`), or drawn as points (`drawn`). A gate opens a bound fader when the
/// field's place passes `open` and shuts it below `close`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fader {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bind: Option<Binding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gate: Option<Gate>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drawn: Option<Drawn>,
    /// From how busy the take is, in place of `bind` or `drawn` (0.4.5): the whole mix's space
    /// only. A field of the fader, not a type of its own, so the page's engine stays small.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub density: Option<Density>,
}

/// A gate on a bound fader, on the field's place in the binding's domain (0 to 1, after `flip`),
/// so no data value is stored: it opens where the place reaches `open` and shuts where it falls
/// below `close` (at or below `open`), so a field that wavers between them does not flicker.
/// Shut, the fader is 0. Opened, it rises to its value over `ramp_seconds`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Gate {
    pub open: f64,
    pub close: f64,
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub ramp_seconds: f64,
}

/// A drawn fader: points at step labels, in step order, and how to go between them. Before the
/// first point and after the last, the nearest point's value holds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Drawn {
    pub points: Vec<(String, f64)>,
    #[serde(default)]
    pub ease: Ease,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Ease {
    #[default]
    Linear,
    Step,
    Smooth,
}

/// A fader's values must stay in `lo..=hi`; exactly one of `bind` and `drawn`; a gate only on a
/// binding.
pub fn check_fader(path: &str, f: &Fader, lo: f64, hi: f64) -> Result<(), Error> {
    if f.density.is_some() {
        return Err(bad(
            format!("{path}.density"),
            "only the whole mix's space follows how busy the take is",
        ));
    }
    match (&f.bind, &f.drawn) {
        (Some(b), None) => check_num(path, &Num::Bind(b.clone()), lo, hi)?,
        (None, Some(d)) => {
            if d.points.is_empty() || d.points.len() > 256 {
                return Err(bad(format!("{path}.drawn.points"), "1 to 256 points"));
            }
            for (i, (_, v)) in d.points.iter().enumerate() {
                check_range(&format!("{path}.drawn.points[{i}][1]"), *v, lo, hi)?;
            }
        }
        _ => {
            return Err(bad(
                path,
                "a fader is either bound to a field (bind) or drawn (drawn), not both or neither",
            ));
        }
    }
    if let Some(g) = &f.gate {
        if f.bind.is_none() {
            return Err(bad(
                format!("{path}.gate"),
                "only a bound fader takes a gate",
            ));
        }
        check_range(&format!("{path}.gate.open"), g.open, 0.0, 1.0)?;
        check_range(&format!("{path}.gate.close"), g.close, 0.0, g.open)?;
        check_range(
            &format!("{path}.gate.ramp_seconds"),
            g.ramp_seconds,
            0.0,
            30.0,
        )?;
    }
    Ok(())
}

/// Cooldown and cap (tier 1 `cap`): at least `min_gap_seconds` between kept notes (per voice if
/// asked), and at most `max_per_step` per step.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cap {
    #[serde(default)]
    pub min_gap_seconds: f64,
    #[serde(default)]
    pub max_per_step: Option<u32>,
    #[serde(default)]
    pub per_voice: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Track {
    pub id: String,
    #[serde(default)]
    pub name: String,
    /// The render kind (`course`, `flow`, `drone`): which instrument the render spec gives it.
    pub kind: String,
    pub emitter: Emitter,
    /// Every note of the track moved by whole octaves, after the key, the chord and any variant
    /// chose it. Note tracks only.
    #[serde(default, skip_serializing_if = "is_zero_i8")]
    pub octave: i8,
    #[serde(default)]
    pub strip: Strip,
    /// Emit only where this holds.
    #[serde(default)]
    pub when: Option<Predicate>,
    #[serde(default)]
    pub cap: Option<Cap>,
    /// When the track samples its data, in place of every step. `series` and `hold` tracks.
    /// A drone is opened and shut by it, and never started again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sampler: Option<Sampler>,
    /// Off the grid by a seeded draw. `series`, `pattern` and `drums` tracks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub jitter: Option<Jitter>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<Origin>,
    /// The layer this track plays: when that layer is unloaded, the track is not compiled.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer: Option<String>,
    /// A series colour slot, 0 to 5: kept, so removing another track repaints nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<u8>,
    /// Regions: a track with regions plays only inside them, as clips. Empty: the
    /// whole take, as before.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub regions: Vec<Region>,
}

/// A sampler: the moments at which a note track reads its data and plays, one note per voice and
/// moment. While it is set, `count`, `sub_steps`, the walk, Carry and Follow are not read. Pitch
/// and loudness stay the data's at the moment's own step.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sampler {
    pub by: By,
    /// Between moments: rest (the note rings for its length) or hold (until the voice's next
    /// moment, ending at a gap, where the track's `when` fails, or at a region's edge).
    #[serde(default, skip_serializing_if = "Between::is_rest")]
    pub between: Between,
    /// A shape the hits walk through, added to the data's own pitch. `series` tracks only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub figure: Option<Figure>,
}

/// An arpeggio or an ostinato: hit i plays `notes[i mod len]` scale steps above the pitch the
/// data gives, so the shape is made and its place is the data's. It moves on at every hit, a
/// silent one too, so a gap never shifts it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Figure {
    pub notes: Vec<u8>,
    /// Start again at each measure. Off, a shape of another length than the rhythm drifts.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub restart: bool,
    /// How many of the notes sound, from the first; the others rest. All of them when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sounding: Option<Count>,
    /// Every hit plays all the notes, as a chord: strummed or struck. One note a hit when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chord: Option<Chorded>,
}

/// A chord at each hit: `gap_seconds` from one string to the next (0: struck, all at once), in
/// the order of the stroke. The whole strum is held to half the hit's cell, so no string lands
/// far from its data. Each note's level is over the square root of the shape's length, so a
/// chord is about as loud as the one note it stands for.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Chorded {
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub gap_seconds: f64,
    #[serde(default, skip_serializing_if = "Stroke::is_down")]
    pub stroke: Stroke,
}

/// Down: lowest string first. Up: highest first. Both: the hand keeps time over the rhythm's
/// cells, down on the first and up on the next, whether or not it strikes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stroke {
    #[default]
    Down,
    Up,
    Both,
}

impl Stroke {
    fn is_down(&self) -> bool {
        *self == Stroke::Down
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Between {
    #[default]
    Rest,
    Hold,
}

impl Between {
    fn is_rest(&self) -> bool {
        *self == Between::Rest
    }
}

/// When the number of hits is read: once a measure, or again at each slot, so a pattern can thin
/// or fill inside a measure.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HitsRead {
    #[default]
    Measure,
    Slot,
}

impl HitsRead {
    fn is_measure(&self) -> bool {
        *self == HitsRead::Measure
    }
}

/// Each note moved a little off its time: `bias_seconds`, and up to `seconds` either way by a
/// seeded draw. Where `seconds` has no value the note rests.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Jitter {
    pub seconds: Num,
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub bias_seconds: f64,
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub seed: u32,
}

fn check_turns(p: &str, turns: &BTreeMap<String, u32>, grid: u32) -> Result<(), Error> {
    match turns.iter().find(|(_, r)| **r >= grid) {
        Some((id, _)) => Err(bad(format!("{p}.rotate_by.{id}"), "must be below grid")),
        None => Ok(()),
    }
}

fn check_jitter(p: &str, t: &Track, j: &Jitter) -> Result<(), Error> {
    match &t.emitter {
        Emitter::Series(s) => {
            if t.sampler.is_none() && s.tie {
                return Err(bad(
                    p,
                    "jitter and Carry do not go together yet: turn Carry off",
                ));
            }
        }
        Emitter::Pattern(_) | Emitter::Drums(_) => {}
        _ => {
            return Err(bad(p, "only a series, pattern or drums track takes jitter"));
        }
    }
    if t.sampler
        .as_ref()
        .is_some_and(|s| s.between == Between::Hold)
    {
        return Err(bad(
            p,
            "jitter does not go with a rhythm that holds between hits: set between to rest",
        ));
    }
    check_num(&format!("{p}.seconds"), &j.seconds, 0.0, 0.25)?;
    check_range(&format!("{p}.bias_seconds"), j.bias_seconds, -0.1, 0.1)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum By {
    /// `hits` spread over `grid` slots of each measure (of each step with no measures), as evenly
    /// as they go, then turned by `rotate` slots. Hits are read at the measure's first step, or with
    /// `hits_read: slot` at each slot's own.
    Spread {
        hits: Count,
        grid: u32,
        #[serde(default, skip_serializing_if = "is_zero_u32")]
        rotate: u32,
        /// A voice's own turn, by its site id; a voice not named takes `rotate`.
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        rotate_by: BTreeMap<String, u32>,
        #[serde(default, skip_serializing_if = "HitsRead::is_measure")]
        hits_read: HitsRead,
    },
    /// A drawn grid ('.' rest, 'x' moment) that repeats from the first played step.
    Grid {
        steps: String,
        #[serde(default, skip_serializing_if = "Cell::is_default")]
        cell: Cell,
    },
    /// Each step, with this probability, drawn from a seeded hash for each voice.
    Chance {
        chance: Num,
        #[serde(default, skip_serializing_if = "is_zero_u32")]
        seed: u32,
    },
    /// The steps at which the gate does something.
    Event { on: Happening },
    /// Every `every`th step from the first played one, `offset` steps in.
    Every {
        every: u32,
        #[serde(default, skip_serializing_if = "is_zero_u32")]
        offset: u32,
    },
}

/// What a gate does at a step, against its neighbours (a gap beside it is not a neighbour) or
/// against one of the voice's own quantiles over the record, as in a slice.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Happening {
    /// Higher than the step before, and the next different value is lower.
    Peak,
    /// Lower than the step before, and the next different value is higher.
    Trough,
    /// At or above the quantile, from below it the step before.
    Rises(f64),
    /// Below the quantile, from at or above it the step before.
    Falls(f64),
    /// A change from the step before at or above this quantile of the voice's changes, up or down.
    Jumps(f64),
}

/// A span of a track, from one step label to another (both inclusive), with its own mute,
/// level, voice and harmony. Voice and harmony apply to `series`, `pattern` and `hold` tracks.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Region {
    pub id: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    pub from: String,
    pub to: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub mute: bool,
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub level: f64,
    /// A render kind for the span's notes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    /// The span's own root (semitones from the take's) and scale, in place of the lane's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub harmony: Option<RegionHarmony>,
    /// Octaves the span's notes move by (sg-take/4), -4 to 4.
    #[serde(default, skip_serializing_if = "is_zero_i8")]
    pub octave: i8,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RegionHarmony {
    #[serde(default)]
    pub root_offset: i8,
    pub scale: Vec<u8>,
}

fn is_one(x: &f64) -> bool {
    *x == 1.0
}

/// A layer: the field `of` through its transform steps, in order, compiled into a
/// field named by the layer's `id`. Switching `loaded` off takes its tracks off the lay-down
/// without losing their settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Layer {
    pub id: String,
    #[serde(default)]
    pub name: String,
    pub of: String,
    #[serde(default)]
    pub steps: Vec<Step>,
    #[serde(default = "yes")]
    pub loaded: bool,
    /// A series colour slot, 0 to 5.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<u8>,
}

fn yes() -> bool {
    true
}

/// One transform step of a layer: the Sound Channel Brewer's set.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum Step {
    /// Per voice, 0 to 1 between the lowest and highest value, on a log scale if asked.
    Fit {
        #[serde(default)]
        log: bool,
        #[serde(default)]
        over: Over,
    },
    /// Per voice, each value's place among the voice's values, 0 to 1.
    Rank {
        #[serde(default)]
        over: Over,
    },
    /// Per voice, only values from the `above` quantile to the `below` quantile stay (0 to 1,
    /// both ends kept); the rest rest. No `below`: no top end.
    Slice {
        above: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        below: Option<f64>,
    },
    /// Per voice, each value over the voice's usual (its median, or `stat`, over the record).
    Usual {
        #[serde(default = "median")]
        stat: Stat,
    },
    /// The mean over `window` steps.
    Smooth {
        window: usize,
        #[serde(default)]
        centred: bool,
    },
    /// One statistic over each measure (`clock.measure_steps`), held at every step of it.
    Measure {
        stat: Stat,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        min_count: Option<u32>,
    },
    /// The change over `lag` steps.
    Diff { lag: usize },
    /// Each voice quieter in a crowd: divided by how many voices sound at the step (at or above
    /// `above` of the field's range), to the power `exp` (0.5, the square root, by default).
    Crowd {
        above: f64,
        #[serde(default = "half")]
        exp: f64,
    },
}

fn half() -> f64 {
    0.5
}

fn median() -> Stat {
    Stat::Median
}

impl Layer {
    /// The derive steps this layer compiles to: each step reads the one before; the last is
    /// named by the layer's id, the ones between `<id>__<k>`. No steps: a copy of `of`.
    pub fn derives(&self) -> Vec<Derive> {
        let n = self.steps.len();
        let name = |k: usize| {
            if k + 1 == n {
                self.id.clone()
            } else {
                format!("{}__{k}", self.id)
            }
        };
        if n == 0 {
            return vec![Derive::Affine {
                id: self.id.clone(),
                of: self.of.clone(),
                mul: 1.0,
                add: 0.0,
            }];
        }
        let mut out = Vec::new();
        let mut of = self.of.clone();
        for (k, st) in self.steps.iter().enumerate() {
            let id = name(k);
            match st {
                Step::Fit { log, over } => out.push(Derive::Rescale {
                    id: id.clone(),
                    of: of.clone(),
                    log: *log,
                    over: *over,
                    digits: None,
                }),
                Step::Rank { over } => out.push(Derive::Rank {
                    id: id.clone(),
                    of: of.clone(),
                    over: *over,
                }),
                Step::Slice { above, below } => out.push(Derive::Slice {
                    id: id.clone(),
                    of: of.clone(),
                    above: *above,
                    below: *below,
                }),
                Step::Crowd { above, exp } => out.push(Derive::Crowd {
                    id: id.clone(),
                    of: of.clone(),
                    above: *above,
                    exp: *exp,
                }),
                Step::Usual { stat } => {
                    let base = format!("{}__{k}u", self.id);
                    out.push(Derive::Baseline {
                        id: base.clone(),
                        of: of.clone(),
                        stat: *stat,
                        over: Over::All,
                    });
                    out.push(Derive::Ratio {
                        id: id.clone(),
                        of: of.clone(),
                        to: base,
                        on_zero: None,
                        refuse_zero: true,
                    });
                }
                Step::Smooth { window, centred } => out.push(Derive::Smooth {
                    id: id.clone(),
                    of: of.clone(),
                    window: *window,
                    centred: *centred,
                    stat: None,
                }),
                Step::Measure { stat, min_count } => out.push(Derive::Measure {
                    id: id.clone(),
                    of: of.clone(),
                    stat: *stat,
                    min_count: *min_count,
                }),
                Step::Diff { lag } => out.push(Derive::Diff {
                    id: id.clone(),
                    of: of.clone(),
                    lag: *lag,
                }),
            }
            of = id;
        }
        out
    }
}

/// What the bars show: a value per voice, coverage, the one-number summary and the baselines.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BarsSpec {
    pub values: String,
    pub coverage: String,
    #[serde(default)]
    pub summary: Option<String>,
    #[serde(default)]
    pub baselines: Option<String>,
}

fn check_derive(path: &str, list: &[Derive], names: &[&str]) -> Result<(), Error> {
    if list.len() > 64 {
        return Err(bad(path, "at most 64 steps"));
    }
    for (i, d) in list.iter().enumerate() {
        let p = format!("{path}[{i}]");
        valid_id(&format!("{p}.id"), d.id())?;
        if d.id().contains('.') || names.contains(&d.id()) {
            return Err(bad(
                format!("{p}.id"),
                "a derived id has no dot and is not a shaper id",
            ));
        }
        match d {
            Derive::Slice { above, below, .. } => check_slice(&p, *above, *below)?,
            Derive::Crowd { above, exp, .. }
                if !(0.0..=1.0).contains(above) || !(0.0..=2.0).contains(exp) =>
            {
                return Err(bad(&p, "above must be 0 to 1 and exp 0 to 2"));
            }
            Derive::Smooth { window, .. } if !(1..=366).contains(window) => {
                return Err(bad(format!("{p}.window"), "must be 1 to 366"));
            }
            Derive::Smooth {
                stat: Some(Stat::Count),
                ..
            } => {
                return Err(bad(
                    format!("{p}.stat"),
                    "a window's stat is mean, median, min or max",
                ));
            }
            Derive::Diff { lag, .. } if !(1..=366).contains(lag) => {
                return Err(bad(format!("{p}.lag"), "must be 1 to 366"));
            }
            Derive::Affine { mul, add, .. } if !mul.is_finite() || !add.is_finite() => {
                return Err(bad(&p, "mul and add must be finite"));
            }
            Derive::Ratio {
                on_zero: Some(z), ..
            } if z.iter().any(|x| !x.is_finite()) => {
                return Err(bad(format!("{p}.on_zero"), "must be finite"));
            }
            Derive::Crossings {
                above, refractory, ..
            } if !above.is_finite() || *refractory > 366 => {
                return Err(bad(&p, "above must be finite and refractory at most 366"));
            }
            Derive::Rescale {
                digits: Some(n), ..
            } if *n > 12 => {
                return Err(bad(format!("{p}.digits"), "must be at most 12"));
            }
            Derive::OnDay { month, day, .. }
                if !(1..=12).contains(month) || !(1..=31).contains(day) =>
            {
                return Err(bad(&p, "month 1 to 12, day 1 to 31"));
            }
            Derive::Sum { mul, .. } if !mul.is_finite() => {
                return Err(bad(format!("{p}.mul"), "must be finite"));
            }
            Derive::Measure {
                min_count: Some(n), ..
            } if !(1..=64).contains(n) => {
                return Err(bad(format!("{p}.min_count"), "must be 1 to 64"));
            }
            _ => {}
        }
        if list[..i].iter().any(|e| e.id() == d.id()) {
            return Err(bad(format!("{p}.id"), "derived ids must be distinct"));
        }
    }
    Ok(())
}

fn bad(path: impl Into<String>, why: impl Into<String>) -> Error {
    Error::invalid(path, why)
}

fn check_scale(path: &str, s: &[u8]) -> Result<(), Error> {
    if s.is_empty() || s.len() > 12 || s.iter().any(|x| *x >= 12) {
        return Err(bad(path, "must hold 1 to 12 steps below 12"));
    }
    Ok(())
}

fn check_rising(path: &str, e: &[f64]) -> Result<(), Error> {
    if e.len() > 32 || e.iter().any(|x| !x.is_finite()) || e.windows(2).any(|w| w[0] > w[1]) {
        return Err(bad(path, "edges must be at most 32 finite values, rising"));
    }
    Ok(())
}

/// A number's values must stay in `lo..=hi` (velocity, level and brightness 0 to 1; degrees 0
/// to 127), and a binding's widths must be finite.
fn check_num(path: &str, n: &Num, lo: f64, hi: f64) -> Result<(), Error> {
    match n {
        Num::Fixed(x) => check_range(&format!("{path}.fixed"), *x, lo, hi),
        Num::Bind(b) => {
            let w = [b.domain[1] - b.domain[0], b.range[1] - b.range[0]];
            if b.domain
                .iter()
                .chain(&b.range)
                .chain(&w)
                .any(|x| !x.is_finite())
            {
                return Err(bad(
                    path,
                    "domain and range must be finite, with finite widths",
                ));
            }
            if b.domain[0] == b.domain[1] {
                return Err(bad(format!("{path}.bind.domain"), "must span a width"));
            }
            if let Some(k) = b.levels
                && !(2..=12).contains(&k)
            {
                return Err(bad(format!("{path}.bind.levels"), "must be 2 to 12"));
            }
            if let Some(c) = b.curve {
                check_range(&format!("{path}.bind.curve"), c, 0.2, 5.0)?;
            }
            for (k, x) in b.range.iter().enumerate() {
                check_range(&format!("{path}.bind.range[{k}]"), *x, lo, hi)?;
            }
            Ok(())
        }
    }
}

fn max_count(c: &Count) -> u32 {
    match c {
        Count::Fixed(k) => *k,
        Count::Levels(l) => l
            .base
            .saturating_add(l.edges.len().min(u32::MAX as usize) as u32),
    }
}

fn check_ids<'a>(path: &str, ids: impl Iterator<Item = &'a String>) -> Result<(), Error> {
    let mut seen: Vec<&str> = Vec::new();
    for (i, id) in ids.enumerate() {
        valid_id(&format!("{path}[{i}].id"), id)?;
        if seen.contains(&id.as_str()) {
            return Err(bad(format!("{path}[{i}].id"), "ids must be distinct"));
        }
        seen.push(id);
    }
    Ok(())
}

fn check_count(path: &str, c: &Count, most: u32) -> Result<(), Error> {
    if let Count::Levels(l) = c {
        check_rising(&format!("{path}.levels.edges"), &l.edges)?;
    }
    if max_count(c) > most {
        return Err(bad(path, format!("at most {most} notes a step here")));
    }
    Ok(())
}

/// A slice's two ends, as shares of the record.
fn check_slice(p: &str, above: f64, below: Option<f64>) -> Result<(), Error> {
    check_range(&format!("{p}.above"), above, 0.0, 1.0)?;
    if let Some(b) = below {
        check_range(&format!("{p}.below"), b, 0.0, 1.0)?;
        if b < above {
            return Err(bad(format!("{p}.below"), "must not be under `above`"));
        }
    }
    Ok(())
}

fn check_sampler(p: &str, by: &By) -> Result<(), Error> {
    match by {
        By::Spread {
            hits,
            grid,
            rotate,
            rotate_by,
            ..
        } => {
            if !(1..=64).contains(grid) {
                return Err(bad(format!("{p}.grid"), "must be 1 to 64"));
            }
            if rotate >= grid {
                return Err(bad(format!("{p}.rotate"), "must be below grid"));
            }
            check_turns(p, rotate_by, *grid)?;
            check_count(&format!("{p}.hits"), hits, *grid)
        }
        By::Grid { steps, cell } => {
            if !(1..=64).contains(&steps.len()) || steps.bytes().any(|c| !matches!(c, b'.' | b'x'))
            {
                return Err(bad(
                    format!("{p}.steps"),
                    "1 to 64 cells: '.' rest or 'x' moment",
                ));
            }
            match cell {
                Cell::Steps(n) if !(1..=64).contains(n) => {
                    Err(bad(format!("{p}.cell.steps"), "a cell is 1 to 64 steps"))
                }
                Cell::PerStep(n) if !(2..=16).contains(n) => {
                    Err(bad(format!("{p}.cell.per_step"), "2 to 16 cells a step"))
                }
                _ => Ok(()),
            }
        }
        By::Chance { chance, .. } => check_num(&format!("{p}.chance"), chance, 0.0, 1.0),
        By::Event { on } => match on {
            Happening::Peak | Happening::Trough => Ok(()),
            Happening::Rises(q) | Happening::Falls(q) | Happening::Jumps(q) => {
                check_range(&format!("{p}.on"), *q, 0.0, 1.0)
            }
        },
        By::Every { every, offset } => {
            if !(1..=366).contains(every) {
                return Err(bad(format!("{p}.every"), "must be 1 to 366"));
            }
            if offset >= every {
                return Err(bad(format!("{p}.offset"), "must be below every"));
            }
            Ok(())
        }
    }
}

fn check_drums(e: &str, d: &Drums) -> Result<(), Error> {
    if d.kit.is_drawn()
        && let Some(j) = d
            .rows
            .iter()
            .position(|r| matches!(r.drum, Drum::Crash | Drum::Ride | Drum::China | Drum::Tom))
    {
        return Err(bad(
            format!("{e}.rows[{j}].drum"),
            "only the sampled kit has this drum",
        ));
    }
    if !(1..=64).contains(&d.length) {
        return Err(bad(format!("{e}.length"), "a pattern is 1 to 64 cells"));
    }
    match d.cell {
        Cell::Steps(n) if !(1..=64).contains(&n) => {
            return Err(bad(format!("{e}.cell.steps"), "a cell is 1 to 64 steps"));
        }
        Cell::PerStep(n) if !(2..=16).contains(&n) => {
            return Err(bad(format!("{e}.cell.per_step"), "2 to 16 cells a step"));
        }
        _ => {}
    }
    if d.rows.is_empty() || d.rows.len() > 8 {
        return Err(bad(format!("{e}.rows"), "a pattern has 1 to 8 rows"));
    }
    check_ids(&format!("{e}.rows"), d.rows.iter().map(|r| &r.id))?;
    for (j, r) in d.rows.iter().enumerate() {
        let q = format!("{e}.rows[{j}]");
        crate::source::valid_id(&format!("{q}.id"), &r.id)?;
        if r.steps.chars().count() != d.length as usize {
            return Err(bad(
                format!("{q}.steps"),
                format!("needs exactly {} characters, one a cell", d.length),
            ));
        }
        if let Some(c) = r.steps.chars().find(|c| !matches!(c, '.' | 'x' | 'X')) {
            return Err(bad(
                format!("{q}.steps"),
                format!("'{c}' is not a cell: use '.' rest, 'x' hit or 'X' accent"),
            ));
        }
        check_range(&format!("{q}.level_db"), r.level_db, -24.0, 12.0)?;
        check_range(&format!("{q}.pan"), r.pan, -1.0, 1.0)?;
    }
    for (k, n, lo, hi) in [
        ("accent", &d.accent, -24.0, 0.0),
        ("decay", &d.decay, 0.02, 1.0),
        ("chance", &d.chance, 0.0, 1.0),
        ("tuning", &d.tuning, -12.0, 12.0),
    ] {
        if let Some(n) = n {
            check_num(&format!("{e}.{k}"), n, lo, hi)?;
        }
    }
    Ok(())
}

fn check_range(path: &str, x: f64, lo: f64, hi: f64) -> Result<(), Error> {
    if !(lo..=hi).contains(&x) {
        return Err(bad(path, format!("must be {lo} to {hi}")));
    }
    Ok(())
}

/// `YYYY-MM-DD`, a day the calendar has.
fn is_date(s: &str) -> bool {
    let n = |r: std::ops::Range<usize>| s.get(r).and_then(|x| x.parse::<u16>().ok());
    s.len() == 10
        && s.bytes().enumerate().all(|(i, c)| match i {
            4 | 7 => c == b'-',
            _ => c.is_ascii_digit(),
        })
        && matches!((n(0..4), n(5..7), n(8..10)), (Some(y), Some(m), Some(d))
            if (1..=12).contains(&m) && d >= 1
                && d <= u16::from(crate::cftime::days_in_month(crate::cftime::Calendar::Standard, i64::from(y), m as u8)))
}

/// A window lies inside one year: from the year's start month (1 when unsaid) to the day before
/// it a year on, checked for every leap pattern around the centre.
fn check_around(p: &str, b: &Bucket, a: &Around) -> Result<(), Error> {
    use crate::cftime::{Calendar, civil, days_between};
    if b.by != BucketBy::Year {
        return Err(bad(p, "a window of days belongs to a bucket of years"));
    }
    let cal = Calendar::Standard;
    if a.month == 2 && a.day == 29 {
        return Err(bad(p, "29 February is not in every year: pick another day"));
    }
    if civil(cal, 2001, a.month, a.day).is_err() {
        return Err(bad(p, "a month (1 to 12) and a day of that month"));
    }
    if a.days > 183 {
        return Err(bad(format!("{p}.days"), "0 to 183 days each side"));
    }
    let m0 = b.year_start_month.unwrap_or(1);
    for y in 2000..2004 {
        let start_y = if a.month >= m0 { y } else { y - 1 };
        let (Ok(c), Ok(s), Ok(e)) = (
            civil(cal, y, a.month, a.day),
            civil(cal, start_y, m0, 1),
            civil(cal, start_y + 1, m0, 1),
        ) else {
            return Err(bad(p, "a month (1 to 12) and a day of that month"));
        };
        let d = i64::from(a.days);
        if d > days_between(cal, c, s) || d >= days_between(cal, e, c) {
            return Err(bad(
                p,
                "the window crosses the start of the year: move the year's start month",
            ));
        }
    }
    Ok(())
}

fn check_bucket(p: &str, x: &TimeShaper) -> Result<(), Error> {
    let Some(b) = &x.bucket else {
        if let Some(j) = x
            .fields
            .iter()
            .position(|f| f.stat.is_some() || f.min_count.is_some())
        {
            return Err(bad(
                format!("{p}.fields[{j}]"),
                "stat and min_count belong to a shaper with a bucket",
            ));
        }
        return Ok(());
    };
    if x.step_minutes != 0 {
        return Err(bad(
            format!("{p}.step_minutes"),
            "a shaper has a bucket or step_minutes, not both",
        ));
    }
    if b.year_start_month.is_some_and(|m| !(1..=12).contains(&m))
        || (b.year_start_month.is_some() && b.by != BucketBy::Year)
    {
        return Err(bad(
            format!("{p}.bucket.year_start_month"),
            "must be 1 to 12, and belongs to a bucket of years",
        ));
    }
    if let Some(a) = &b.around {
        check_around(&format!("{p}.bucket.around"), b, a)?;
    }
    for (j, f) in x.fields.iter().enumerate() {
        let q = format!("{p}.fields[{j}]");
        if f.stat.is_none() {
            return Err(bad(
                format!("{q}.stat"),
                "with a bucket, say mean, median, sum, lowest, highest or last",
            ));
        }
        if f.min_count == Some(0) || (f.min_count.is_none() && f.stat == Some(BucketStat::Sum)) {
            return Err(bad(
                format!("{q}.min_count"),
                "at least 1; a sum says how many values make a whole period",
            ));
        }
        if x.fields.iter().any(|g| g.id == format!("{}_n", f.id)) {
            return Err(bad(
                format!("{q}.id"),
                format!("{}_n is the count of this field's values", f.id),
            ));
        }
    }
    Ok(())
}

fn check_time_shaper(p: &str, x: &TimeShaper) -> Result<(), Error> {
    let n = &x.sites;
    if n.is_empty() || n.len() > 16 || n.iter().enumerate().any(|(i, a)| n[..i].contains(a)) {
        return Err(bad(format!("{p}.sites"), "name 1 to 16 distinct sites"));
    }
    let ids: Vec<&str> = x.fields.iter().map(|f| f.id.as_str()).collect();
    if ids.is_empty() || ids.len() > 16 || ids.iter().enumerate().any(|(i, a)| ids[..i].contains(a))
    {
        return Err(bad(
            format!("{p}.fields"),
            "name 1 to 16 fields with distinct ids",
        ));
    }
    for (j, f) in x.fields.iter().enumerate() {
        let q = format!("{p}.fields[{j}].id");
        valid_id(&q, &f.id)?;
        if f.id.contains('.') || f.id == "hour" || f.id == "elapsed_hours" {
            return Err(bad(
                q,
                "a field id has no dot, and hour and elapsed_hours are the shaper's own",
            ));
        }
    }
    check_bucket(p, x)?;
    if x.bucket.is_none() && (x.step_minutes == 0 || 1440 % x.step_minutes != 0) {
        return Err(bad(
            format!("{p}.step_minutes"),
            "must be 1 to 1440 and divide a day (1440 minutes) evenly",
        ));
    }
    if !(-720..=840).contains(&x.utc_offset_minutes) || x.utc_offset_minutes % 15 != 0 {
        return Err(bad(
            format!("{p}.utc_offset_minutes"),
            "must be -720 to 840, in quarter hours",
        ));
    }
    for (k, v) in [("from", &x.from), ("to", &x.to)] {
        if x.bucket.is_some() {
            if v.as_deref().is_some_and(|s| !is_date(s)) {
                return Err(bad(format!("{p}.{k}"), "a date, like 2026-10-16"));
            }
            continue;
        }
        if v.as_deref()
            .is_some_and(|s| !is_stamp(s, x.utc_offset_minutes))
        {
            return Err(bad(
                format!("{p}.{k}"),
                format!(
                    "a time stamp in the shaper's own offset, like 2026-10-16T12:00{}",
                    offset_suffix(x.utc_offset_minutes)
                ),
            ));
        }
    }
    if let (Some(a), Some(b)) = (&x.from, &x.to)
        && a > b
    {
        return Err(bad(format!("{p}.from"), "from must not be after to"));
    }
    Ok(())
}

fn check_pred(path: &str, p: &Predicate) -> Result<(), Error> {
    if !p.value.is_finite() {
        return Err(bad(format!("{path}.value"), "must be finite"));
    }
    Ok(())
}

impl Take {
    /// Every check that needs no data. Field names are resolved by the compiler, with paths.
    pub fn validate(&self) -> Result<(), Error> {
        if self.schema != SCHEMA {
            return Err(bad("take.schema", format!("expected {SCHEMA}")));
        }
        for (i, r) in self.sources.iter().enumerate() {
            valid_id(&format!("take.sources[{i}].id"), &r.id)?;
            let hex = r.hash.strip_prefix("m1:").unwrap_or("");
            if hex.len() != 16 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
                return Err(bad(
                    format!("take.sources[{i}].hash"),
                    "m1: and 16 hex digits",
                ));
            }
        }
        valid_id("take.id", &self.id)?;
        if self.shapers.is_empty() || self.shapers.len() > 16 {
            return Err(bad("take.shapers", "name 1 to 16 shapers"));
        }
        let mut names: Vec<&str> = Vec::new();
        for (i, s) in self.shapers.iter().enumerate() {
            let p = format!("take.shapers[{i}]");
            valid_id(&format!("{p}.id"), s.id())?;
            valid_id(&format!("{p}.source"), s.source())?;
            if names.contains(&s.id()) {
                return Err(bad(format!("{p}.id"), "shaper ids must be distinct"));
            }
            names.push(s.id());
            if i == 0 && s.align().is_some() {
                return Err(bad(
                    format!("{p}.align"),
                    "the first shaper sets the clock; it is not aligned",
                ));
            }
            if let Some(a) = s.align() {
                if !(1..=12).contains(&a.year_start_month) {
                    return Err(bad(
                        format!("{p}.align.year_start_month"),
                        "must be 1 to 12",
                    ));
                }
                let md_ok = a.at.as_deref().is_none_or(|m| {
                    m.len() == 5
                        && m.as_bytes()[2] == b'-'
                        && m[..2].parse::<u8>().is_ok_and(|x| (1..=12).contains(&x))
                        && m[3..].parse::<u8>().is_ok_and(|x| (1..=31).contains(&x))
                });
                if !md_ok || (a.hold == a.at.is_some()) {
                    return Err(bad(
                        format!("{p}.align"),
                        "hold, or at a day (MM-DD), not both",
                    ));
                }
            }
            check_derive(&format!("{p}.derive"), s.derive(), &names)?;
            for (j, d) in s.derive().iter().enumerate() {
                if matches!(d, Derive::Measure { .. }) {
                    return Err(bad(
                        format!("{p}.derive[{j}]"),
                        "a shaper's derive runs on its own record, before the clock: put a measure step in take.derive",
                    ));
                }
                if let Derive::Baseline {
                    over: Over::Play, ..
                }
                | Derive::Rescale {
                    over: Over::Play, ..
                }
                | Derive::Rank {
                    over: Over::Play, ..
                } = d
                {
                    return Err(bad(
                        format!("{p}.derive[{j}].over"),
                        "a shaper's derive runs on its own record, before the clock: use all",
                    ));
                }
            }
            match s {
                Shaper::SnowCourse(x) => {
                    if x.voices.is_empty() || x.voices.len() > 16 {
                        return Err(bad(format!("{p}.voices"), "name 1 to 16 voices"));
                    }
                    check_ids(&format!("{p}.voices"), x.voices.iter().map(|v| &v.id))?;
                    if x.voices
                        .iter()
                        .any(|v| v.stations.is_empty() || v.stations.len() > 254)
                    {
                        return Err(bad(
                            format!("{p}.voices"),
                            "a voice names 1 to 254 stations",
                        ));
                    }
                    crate::snow_course::check_survey_days(
                        &format!("{p}.survey_days"),
                        &x.survey_days,
                    )?;
                    if !(0..=120).contains(&x.window_days) {
                        return Err(bad(format!("{p}.window_days"), "must be 0 to 120"));
                    }
                    if !(1..=9999).contains(&x.record_first_year)
                        || !(1..=9999).contains(&x.record_last_year)
                        || x.record_first_year > x.record_last_year
                        || i64::from(x.record_last_year) - i64::from(x.record_first_year) >= 2000
                    {
                        return Err(bad(
                            format!("{p}.record_first_year"),
                            "record years must run forward, under 2000 winters",
                        ));
                    }
                }
                Shaper::DailySeries(x) => {
                    let g = &x.gauges;
                    if g.is_empty()
                        || g.len() > 16
                        || g.iter().enumerate().any(|(i, a)| g[..i].contains(a))
                    {
                        return Err(bad(format!("{p}.gauges"), "name 1 to 16 distinct gauges"));
                    }
                    if !(1..=12).contains(&x.start_month) {
                        return Err(bad(format!("{p}.start_month"), "must be 1 to 12"));
                    }
                    if !(1..=9999).contains(&x.year) {
                        return Err(bad(format!("{p}.year"), "must be 1 to 9999"));
                    }
                }
                Shaper::TimeSeries(x) => check_time_shaper(&p, x)?,
            }
        }
        let c = &self.clock;
        check_range("take.clock.step_seconds", c.step_seconds, 0.05, 60.0)?;
        check_range("take.clock.lead_in_seconds", c.lead_in_seconds, 0.0, 60.0)?;
        if let Some(f) = &c.pace {
            check_fader("take.clock.pace", f, 0.25, 4.0)?;
            if f.gate.is_some() {
                return Err(bad("take.clock.pace.gate", "a pace takes no gate"));
            }
        }
        if let Some(k) = c.measure_steps {
            if !(2..=64).contains(&k) {
                return Err(bad(
                    "take.clock.measure_steps",
                    "must be 2 to 64 steps; leave it out for one step a measure",
                ));
            }
            if c.step_seconds * f64::from(k) > 240.0 {
                return Err(bad(
                    "take.clock.measure_steps",
                    "a measure may last at most 240 seconds: shorten the step or the measure",
                ));
            }
        }
        let h = &self.harmony;
        if h.root_midi > 96 {
            return Err(bad("take.harmony.root_midi", "must be at most 96"));
        }
        check_scale("take.harmony.scale", &h.scale)?;
        if let Some(ch) = &h.changes {
            check_rising("take.harmony.changes.edges", &ch.edges)?;
            check_ids("take.harmony.changes.modes", ch.modes.iter().map(|m| &m.id))?;
            if ch.modes.len() != ch.edges.len() + 1 {
                return Err(bad(
                    "take.harmony.changes.modes",
                    "need one more mode than edges",
                ));
            }
            for (i, m) in ch.modes.iter().enumerate() {
                check_scale(&format!("take.harmony.changes.modes[{i}].scale"), &m.scale)?;
                if m.bass_offset.is_some_and(|b| !(-24..=24).contains(&b)) {
                    return Err(bad(
                        format!("take.harmony.changes.modes[{i}].bass_offset"),
                        "must be -24 to 24",
                    ));
                }
                if !(-24..=24).contains(&m.root_offset) {
                    return Err(bad(
                        format!("take.harmony.changes.modes[{i}].root_offset"),
                        "must be -24 to 24",
                    ));
                }
            }
        }
        let has_loop = h.chord_loop()?.is_some();
        if !h.progression.is_empty() {
            if has_loop {
                return Err(bad(
                    "take.harmony.progression",
                    "a take with a chord loop takes no progression: swap one for the other",
                ));
            }
            if h.changes.is_some() {
                return Err(bad(
                    "take.harmony.progression",
                    "a take with changes takes no progression: swap one for the other",
                ));
            }
            if h.progression.len() > 64 {
                return Err(bad("take.harmony.progression", "at most 64 blocks"));
            }
            check_ids(
                "take.harmony.progression",
                h.progression.iter().map(|c| &c.id),
            )?;
            for (i, c) in h.progression.iter().enumerate() {
                let p = format!("take.harmony.progression[{i}]");
                valid_id(&format!("{p}.id"), &c.id)?;
                if !(-11..=11).contains(&c.root_offset) {
                    return Err(bad(format!("{p}.root_offset"), "must be -11 to 11"));
                }
                if let Some(sc) = &c.scale {
                    check_scale(&format!("{p}.scale"), sc)?;
                }
                if c.bass_offset.is_some_and(|b| !(-24..=24).contains(&b)) {
                    return Err(bad(format!("{p}.bass_offset"), "must be -24 to 24"));
                }
            }
        }
        if self.loops.len() > 32 {
            return Err(bad("take.loops", "at most 32 loops"));
        }
        check_ids("take.loops", self.loops.iter().map(|l| &l.id))?;
        for (i, l) in self.loops.iter().enumerate() {
            valid_id(&format!("take.loops[{i}].id"), &l.id)?;
            if l.name.chars().count() > 40 || l.name.chars().any(char::is_control) {
                return Err(bad(format!("take.loops[{i}].name"), "1 to 40 letters"));
            }
            if !l.mute.is_empty() {
                return Err(bad(
                    format!("take.loops[{i}].mute"),
                    "a loop card mutes nothing: save the mutes as a scene",
                ));
            }
        }
        if self.scenes.len() > 16 {
            return Err(bad("take.scenes", "at most 16 scenes"));
        }
        check_ids("take.scenes", self.scenes.iter().map(|c| &c.id))?;
        for (i, c) in self.scenes.iter().enumerate() {
            if c.name.chars().count() > 40 || c.name.chars().any(char::is_control) {
                return Err(bad(format!("take.scenes[{i}].name"), "1 to 40 letters"));
            }
            for (j, m) in c.mute.iter().enumerate() {
                if !self.tracks.iter().any(|t| &t.id == m) {
                    return Err(bad(
                        format!("take.scenes[{i}].mute[{j}]"),
                        format!("no track has the id {m}"),
                    ));
                }
                if c.mute[..j].contains(m) {
                    return Err(bad(
                        format!("take.scenes[{i}].mute[{j}]"),
                        format!("{m} is named twice"),
                    ));
                }
            }
        }
        for (path, s) in [
            ("take.opening", &self.opening),
            ("take.ending", &self.ending),
        ] {
            let Some(s) = s else { continue };
            check_range(&format!("{path}.seconds"), s.seconds, 1.0, 30.0)?;
            if let Some(c) = &s.chord
                && (c.is_empty() || c.len() > 6 || c.iter().any(|x| *x > 36))
            {
                return Err(bad(
                    format!("{path}.chord"),
                    "1 to 6 notes, each 0 to 36 semitones above the root (an opening or ending has no bass)",
                ));
            }
        }
        if let Some(m) = &self.mix {
            if m.filter.is_none() && m.space.is_none() {
                return Err(bad("take.mix", "a mix holds a filter, a space or both"));
            }
            if let Some(f) = &m.filter {
                check_fader("take.mix.filter", f, 0.0, 1.0)?;
            }
            check_range("take.mix.resonance", m.resonance, 0.0, 1.0)?;
            if let Some(x) = &m.space {
                match &x.density {
                    None => check_fader("take.mix.space", x, 0.0, 1.0)?,
                    Some(_) if x.bind.is_some() || x.gate.is_some() || x.drawn.is_some() => {
                        return Err(bad(
                            "take.mix.space",
                            "a space follows the take's density or is a fader, not both",
                        ));
                    }
                    Some(d) => {
                        for (i, x) in d.range.iter().enumerate() {
                            check_range(
                                &format!("take.mix.space.density.range[{i}]"),
                                *x,
                                0.0,
                                1.0,
                            )?;
                        }
                        if d.smooth_steps > 16 {
                            return Err(bad(
                                "take.mix.space.density.smooth_steps",
                                "a mean over 0 to 16 steps each side",
                            ));
                        }
                    }
                }
            }
        }
        check_derive("take.derive", &self.derive, &names)?;
        // A double underscore is kept for a layer's compiled steps.
        for (j, d) in self.derive.iter().enumerate() {
            if d.id().contains("__") {
                return Err(bad(
                    format!("take.derive[{j}].id"),
                    "a derive id has no double underscore",
                ));
            }
        }
        if self.layers.len() > 64 {
            return Err(bad("take.layers", "at most 64 layers"));
        }
        check_ids("take.layers", self.layers.iter().map(|l| &l.id))?;
        for (i, l) in self.layers.iter().enumerate() {
            let p = format!("take.layers[{i}]");
            if l.steps.len() > 16 {
                return Err(bad(format!("{p}.steps"), "at most 16 steps"));
            }
            if l.id.contains("__") {
                return Err(bad(
                    format!("{p}.id"),
                    "a layer id has no double underscore",
                ));
            }
            if l.color.is_some_and(|c| c > 5) {
                return Err(bad(format!("{p}.color"), "a colour slot is 0 to 5"));
            }
            for (k, st) in l.steps.iter().enumerate() {
                match st {
                    Step::Slice { above, below } => {
                        check_slice(&format!("{p}.steps[{k}]"), *above, *below)?
                    }
                    Step::Crowd { above, exp }
                        if !(0.0..=1.0).contains(above) || !(0.0..=2.0).contains(exp) =>
                    {
                        return Err(bad(
                            format!("{p}.steps[{k}]"),
                            "a crowd's above must be 0 to 1 and exp 0 to 2",
                        ));
                    }
                    Step::Smooth { window, .. } if !(1..=366).contains(window) => {
                        return Err(bad(format!("{p}.steps[{k}].window"), "must be 1 to 366"));
                    }
                    Step::Diff { lag } if !(1..=366).contains(lag) => {
                        return Err(bad(format!("{p}.steps[{k}].lag"), "must be 1 to 366"));
                    }
                    _ => {}
                }
            }
            check_derive(&format!("{p}.compiled"), &l.derives(), &names)?;
            if self.derive.iter().any(|d| d.id() == l.id) {
                return Err(bad(format!("{p}.id"), "a derive step already has this id"));
            }
        }
        for (i, tr) in self.tracks.iter().enumerate() {
            if let Some(l) = &tr.layer
                && !self.layers.iter().any(|x| &x.id == l)
            {
                return Err(bad(format!("take.tracks[{i}].layer"), "names no layer"));
            }
        }
        if self.tracks.len() > 64 {
            return Err(bad("take.tracks", "at most 64 tracks"));
        }
        for (i, t) in self.tracks.iter().enumerate() {
            let p = format!("take.tracks[{i}]");
            if t.octave != 0 {
                if !(-4..=4).contains(&t.octave) {
                    return Err(bad(format!("{p}.octave"), "must be -4 to 4"));
                }
                if !matches!(
                    t.emitter,
                    Emitter::Series(_) | Emitter::Pattern(_) | Emitter::Events(_)
                ) {
                    return Err(bad(
                        format!("{p}.octave"),
                        "only a track of notes has an octave: a drone names its own note, and drums have tuning",
                    ));
                }
            }
            if let Some(s) = &t.sampler {
                if !matches!(t.emitter, Emitter::Series(_) | Emitter::Hold(_)) {
                    return Err(bad(
                        format!("{p}.sampler"),
                        "only a series or a hold track takes a sampler",
                    ));
                }
                if matches!(&t.emitter, Emitter::Hold(h) if h.field.is_none())
                    && matches!(s.by, By::Event { .. })
                {
                    return Err(bad(
                        format!("{p}.sampler.by"),
                        "a bed has no data for an event to happen in",
                    ));
                }
                check_sampler(&format!("{p}.sampler.by"), &s.by)?;
                if let Some(f) = &s.figure {
                    let q = format!("{p}.sampler.figure");
                    if !matches!(t.emitter, Emitter::Series(_)) {
                        return Err(bad(q, "only a series track plays a figure"));
                    }
                    if !(1..=32).contains(&f.notes.len()) || f.notes.iter().any(|n| *n > 28) {
                        return Err(bad(
                            format!("{q}.notes"),
                            "1 to 32 notes, each 0 to 28 scale steps up",
                        ));
                    }
                    if let Some(k) = &f.sounding {
                        check_count(&format!("{q}.sounding"), k, f.notes.len() as u32)?;
                    }
                    if let Some(c) = &f.chord {
                        check_range(&format!("{q}.chord.gap_seconds"), c.gap_seconds, 0.0, 0.15)?;
                    }
                }
            }
            if let Some(j) = &t.jitter {
                check_jitter(&format!("{p}.jitter"), t, j)?;
            }
            valid_id(&format!("{p}.id"), &t.id)?;
            valid_id(&format!("{p}.kind"), &t.kind)?;
            if self.tracks[..i].iter().any(|u| u.id == t.id) {
                return Err(bad(format!("{p}.id"), "track ids must be distinct"));
            }
            check_range(&format!("{p}.strip.level"), t.strip.level, 0.0, 4.0)?;
            if t.color.is_some_and(|c| c > 5) {
                return Err(bad(format!("{p}.color"), "a colour slot is 0 to 5"));
            }
            if t.regions.len() > 32 {
                return Err(bad(format!("{p}.regions"), "at most 32 regions"));
            }
            check_ids(&format!("{p}.regions"), t.regions.iter().map(|r| &r.id))?;
            let pitched = matches!(
                t.emitter,
                Emitter::Series(_) | Emitter::Pattern(_) | Emitter::Hold(_)
            );
            for (j, r) in t.regions.iter().enumerate() {
                let q = format!("{p}.regions[{j}]");
                valid_id(&format!("{q}.id"), &r.id)?;
                check_range(&format!("{q}.level"), r.level, 0.0, 4.0)?;
                if !(-4..=4).contains(&r.octave) {
                    return Err(bad(format!("{q}.octave"), "must be -4 to 4"));
                }
                if r.octave != 0 && matches!(&t.emitter, Emitter::Series(s) if s.tie) {
                    return Err(bad(
                        format!("{q}.octave"),
                        "a region's octave and Carry do not go together yet: a carried note crosses the region's edge",
                    ));
                }
                if r.octave != 0 && !matches!(t.emitter, Emitter::Series(_) | Emitter::Pattern(_)) {
                    return Err(bad(
                        format!("{q}.octave"),
                        "a region moves the notes of series and pattern tracks only",
                    ));
                }
                if let Some(k) = &r.kind {
                    valid_id(&format!("{q}.kind"), k)?;
                }
                if !pitched && (r.kind.is_some() || r.harmony.is_some()) {
                    return Err(bad(
                        q.clone(),
                        "a region sets voice or harmony on series, pattern and hold tracks only",
                    ));
                }
                if matches!(t.emitter, Emitter::Hold(_)) && r.kind.is_some() {
                    return Err(bad(format!("{q}.kind"), "a drone's voice is its own"));
                }
                if let Some(h) = &r.harmony {
                    check_scale(&format!("{q}.harmony.scale"), &h.scale)?;
                    if !(-11..=11).contains(&h.root_offset) {
                        return Err(bad(format!("{q}.harmony.root_offset"), "must be -11 to 11"));
                    }
                }
            }
            match &t.strip.pan {
                Some(Pan::Fixed(x)) => check_range(&format!("{p}.strip.pan.fixed"), *x, -1.0, 1.0)?,
                Some(Pan::Spread(sp)) => {
                    check_range(&format!("{p}.strip.pan.spread.width"), sp.width, 0.0, 1.0)?
                }
                None => {}
            }
            let held = matches!(t.emitter, Emitter::Hold(_) | Emitter::Kernel(_));
            if held && (t.cap.is_some() || t.strip.pan.is_some()) {
                return Err(bad(&p, "a hold or kernel track takes no cap or pan"));
            }
            if matches!(t.emitter, Emitter::Drums(_)) && (t.cap.is_some() || t.strip.pan.is_some())
            {
                return Err(bad(
                    &p,
                    "a drum track takes no cap or pan: its rows carry pan",
                ));
            }
            if let Some(f) = &t.strip.fade {
                check_fader(&format!("{p}.strip.fade"), f, 0.0, 2.0)?;
            }
            if let Some(f) = &t.strip.bright {
                check_fader(&format!("{p}.strip.bright"), f, 0.0, 1.0)?;
            }
            if matches!(t.emitter, Emitter::Drums(_)) && t.strip.bright.is_some() {
                return Err(bad(
                    format!("{p}.strip.bright"),
                    "drum hits have no brightness to follow",
                ));
            }
            if matches!(t.emitter, Emitter::Kernel(_))
                && (t.strip.fade.is_some() || t.strip.bright.is_some())
            {
                return Err(bad(
                    format!("{p}.strip"),
                    "a kernel track takes no fade or brightness",
                ));
            }
            if let Emitter::Kernel(k) = &t.emitter {
                if k.kernel == "field_noise" {
                    check_range(&format!("{p}.strip.level"), t.strip.level, 0.0, 2.0)?;
                } else if t.strip.level != 1.0 {
                    return Err(bad(
                        format!("{p}.strip.level"),
                        "a kernel track plays at level 1",
                    ));
                }
            }
            if let Some(w) = &t.when {
                check_pred(&format!("{p}.when"), w)?;
            }
            if let Some(c) = &t.cap {
                check_range(
                    &format!("{p}.cap.min_gap_seconds"),
                    c.min_gap_seconds,
                    0.0,
                    60.0,
                )?;
                if c.max_per_step == Some(0) {
                    return Err(bad(format!("{p}.cap.max_per_step"), "must be at least 1"));
                }
            }
            let e = format!("{p}.emitter");
            match &t.emitter {
                Emitter::Drums(d) => check_drums(&e, d)?,
                Emitter::Series(s) => {
                    check_num(&format!("{e}.velocity"), &s.velocity, 0.0, 1.0)?;
                    if let Some(d) = &s.degree {
                        check_num(&format!("{e}.degree"), d, 0.0, 127.0)?;
                    }
                    if let Some(b) = &s.bright {
                        check_num(&format!("{e}.bright"), b, 0.0, 1.0)?;
                    }
                    check_range(&format!("{e}.sub_steps"), s.sub_steps, 1.0, 64.0)?;
                    // A figure fits its step: no more notes than slots.
                    let most = (s.sub_steps.floor() as u32).min(16);
                    check_count(&format!("{e}.count"), &s.count, most)?;
                    check_range(&format!("{e}.stagger"), s.stagger, 0.0, 1.0)?;
                    check_range(&format!("{e}.ring_slots"), s.ring_slots, 0.01, 16.0)?;
                    check_range(&format!("{e}.attack"), s.attack, 0.0, 0.9)?;
                    if s.glide && !s.tie {
                        return Err(bad(
                            format!("{e}.glide"),
                            "a note can follow the data only while it is carried; set tie as well",
                        ));
                    }
                    if let Some(w) = &s.walk_down_when {
                        check_pred(&format!("{e}.walk_down_when"), w)?;
                    }
                    check_ids(&format!("{e}.variants"), s.variants.iter().map(|v| &v.id))?;
                    for (j, v) in s.variants.iter().enumerate() {
                        let q = format!("{e}.variants[{j}]");
                        check_pred(&format!("{q}.when"), &v.when)?;
                        if v.count.is_some_and(|k| k > most) {
                            return Err(bad(format!("{q}.count"), "no more notes than slots"));
                        }
                        if let Some(x) = v.velocity {
                            check_range(&format!("{q}.velocity"), x, 0.0, 1.0)?;
                        }
                        if let Some(x) = v.ring_slots {
                            check_range(&format!("{q}.ring_slots"), x, 0.01, 16.0)?;
                        }
                        if let Some(k) = &v.kind {
                            valid_id(&format!("{q}.kind"), k)?;
                        }
                        if !(-48..=48).contains(&v.semitones) {
                            return Err(bad(format!("{q}.semitones"), "must be -48 to 48"));
                        }
                    }
                }
                Emitter::Pattern(s) => {
                    check_num(&format!("{e}.velocity"), &s.velocity, 0.0, 1.0)?;
                    if let Some(d) = &s.degree {
                        check_num(&format!("{e}.degree"), d, 0.0, 127.0)?;
                    }
                    if let Some(b) = &s.bright {
                        check_num(&format!("{e}.bright"), b, 0.0, 1.0)?;
                    }
                    if !(1..=64).contains(&s.grid) {
                        return Err(bad(format!("{e}.grid"), "must be 1 to 64"));
                    }
                    if s.rotate >= s.grid {
                        return Err(bad(format!("{e}.rotate"), "must be below grid"));
                    }
                    check_turns(&e, &s.rotate_by, s.grid)?;
                    check_count(&format!("{e}.hits"), &s.hits, s.grid)?;
                    check_range(&format!("{e}.ring_slots"), s.ring_slots, 0.01, 16.0)?;
                    check_range(&format!("{e}.stagger"), s.stagger, 0.0, 1.0)?;
                }
                Emitter::Events(s) => {
                    check_num(&format!("{e}.velocity"), &s.velocity, 0.0, 1.0)?;
                    if let Some(d) = &s.degree {
                        check_num(&format!("{e}.degree"), d, 0.0, 127.0)?;
                    }
                    if let Some(b) = &s.bright {
                        check_num(&format!("{e}.bright"), b, 0.0, 1.0)?;
                    }
                    check_range(&format!("{e}.ring_seconds"), s.ring_seconds, 0.01, 60.0)?;
                }
                Emitter::Hold(s) => {
                    if s.bass && s.follow {
                        return Err(bad(
                            format!("{e}.bass"),
                            "a bass drone moves by the bass, so it does not also follow the root",
                        ));
                    }
                    if s.bass
                        && h.progression.is_empty()
                        && h.changes.is_none()
                        && h.chord_loop.is_none()
                    {
                        return Err(bad(
                            format!("{e}.bass"),
                            "a bass needs chords: a progression, changes or a loop in the harmony lane",
                        ));
                    }
                    if let Some(w) = &s.sway {
                        if !(2..=512).contains(&w.steps) {
                            return Err(bad(
                                format!("{e}.sway.steps"),
                                "breathing lasts 2 to 512 steps",
                            ));
                        }
                        check_range(&format!("{e}.sway.depth"), w.depth, 0.0, 1.0)?;
                    }
                    if s.midi > 127 {
                        return Err(bad(format!("{e}.midi"), "must be a MIDI note"));
                    }
                    check_num(&format!("{e}.level"), &s.level, 0.0, 1.0)?;
                    if let Some(b) = &s.bright {
                        check_num(&format!("{e}.bright"), b, 0.0, 1.0)?;
                    }
                    check_ids(&format!("{e}.variants"), s.variants.iter().map(|v| &v.id))?;
                    for (j, v) in s.variants.iter().enumerate() {
                        check_pred(&format!("{e}.variants[{j}].when"), &v.when)?;
                        if v.midi.is_some_and(|m| m > 127) {
                            return Err(bad(
                                format!("{e}.variants[{j}].midi"),
                                "must be a MIDI note",
                            ));
                        }
                        if let Some(x) = v.level {
                            check_range(&format!("{e}.variants[{j}].level"), x, 0.0, 1.0)?;
                        }
                    }
                }
                Emitter::Kernel(k) => {
                    let Some(spec) = KERNELS.iter().find(|x| x.name == k.kernel) else {
                        return Err(bad(
                            format!("{e}.kernel"),
                            format!(
                                "unknown kernel; known: {}",
                                KERNELS
                                    .iter()
                                    .map(|x| x.name)
                                    .collect::<Vec<_>>()
                                    .join(", ")
                            ),
                        ));
                    };
                    match k.params.as_object() {
                        Some(m) => {
                            if let Some(key) = m
                                .keys()
                                .find(|key| !spec.params.iter().any(|q| q.0 == key.as_str()))
                            {
                                return Err(bad(
                                    format!("{e}.params.{key}"),
                                    format!(
                                        "{} takes {}",
                                        spec.name,
                                        spec.params
                                            .iter()
                                            .map(|q| q.0)
                                            .collect::<Vec<_>>()
                                            .join(", ")
                                    ),
                                ));
                            }
                        }
                        None if k.params.is_null() => {}
                        None => {
                            return Err(bad(
                                format!("{e}.params"),
                                "an object of named parameters",
                            ));
                        }
                    }
                    if k.kernel == "field_noise" {
                        let fp = field_noise_params(&format!("{e}.params"), &k.params)?;
                        check_num(&format!("{e}.params.level"), &fp.level, 0.0, 1.0)?;
                        if let Some(b) = &fp.bright {
                            check_num(&format!("{e}.params.bright"), b, 0.0, 1.0)?;
                        }
                        if let Some(pn) = &fp.pan {
                            check_num(&format!("{e}.params.pan"), pn, -1.0, 1.0)?;
                        }
                    }
                }
            }
        }
        if let Some(m) = &self.map {
            if m.layers.len() > 32 {
                return Err(bad("take.map.layers", "at most 32 map layers"));
            }
            check_ids("take.map.layers", m.layers.iter().map(|l| &l.id))?;
            for (i, l) in m.layers.iter().enumerate() {
                let p = format!("take.map.layers[{i}]");
                valid_id(&format!("{p}.id"), &l.id)?;
                check_range(&format!("{p}.radius"), l.radius, 2.0, 40.0)?;
                check_range(&format!("{p}.opacity"), l.opacity, 0.0, 1.0)?;
                if l.color.is_some_and(|c| c > 5) {
                    return Err(bad(format!("{p}.color"), "a colour slot is 0 to 5"));
                }
                if let Some(t) = &l.lit_by
                    && !self.tracks.iter().any(|x| &x.id == t)
                {
                    return Err(bad(format!("{p}.lit_by"), "names no track"));
                }
            }
        }
        Ok(())
    }
}
