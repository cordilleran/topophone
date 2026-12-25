//! The piece-agnostic score (`sg-score/3`): timed events every renderer plays, and bars the
//! canvas shows. A piece puts its own numbers in `piece`; nothing generic names a piece's fields.
use serde::Serialize;
use std::collections::BTreeMap;

pub const SCHEMA: &str = "sg-score/3";
/// A take's score: sg-score/3 plus the track table and each event's track.
pub const SCHEMA_TAKE: &str = "sg-score/5";

/// One take track as the score lists it, for the desk and the words.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TrackInfo {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub emitter: &'static str,
    pub domain: &'static str,
    pub level: f64,
    pub mute: bool,
    pub solo: bool,
    pub events: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct VoiceInfo {
    pub id: String,
    pub name: String,
    /// Absent for a place the source does not give (`sg-source-json/2`); left out of the score then,
    /// so scores of known places keep their bytes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lon: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lat: Option<f64>,
    pub elevation_m: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Note {
    pub t: f64,
    pub dur: f64,
    pub midi: u8,
    pub vel: f64,
    pub pan: f64,
    pub voice: usize,
    pub bar: usize,
    /// The render spec's event kind (`course`, `bare`, `flow`).
    pub kind: String,
    /// The take track that made it (sg-score/5).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub track: Option<usize>,
    /// Brightness 0 to 1 (tier 1 `bright`): filter cutoff or timbre, as the engine reads it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bright: Option<f64>,
    /// The track's fader (studio strip level), applied after the engine's velocity law, so 0 is
    /// silent and 2 is twice the amplitude. Absent means 1.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gain: Option<f64>,
    /// Seconds the note takes to rise to its level (Swell). Absent: struck.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attack: Option<f64>,
    /// Follow: a carried note's level path, as (song time in seconds, velocity) from the
    /// note's start, one point per step it is held. Absent: the note keeps `vel`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub levels: Option<Vec<(f64, f64)>>,
    /// The chord this note belongs to, numbered within its track: jitter moves it and a cap keeps
    /// it as one. The compiler's own, not in the score.
    #[serde(skip)]
    pub chord: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Drone {
    pub t: f64,
    pub dur: f64,
    pub midi: u8,
    pub level: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub track: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bright: Option<f64>,
    /// Breathing: [period in seconds, depth 0..1, phase origin in song seconds]; two
    /// bars join into one run only when their sway is equal.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sway: Option<[f64; 3]>,
    /// A sampler holds the drone shut here (level 0): the run goes on through it, so the sample is
    /// not started again when it opens.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub shut: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Texture {
    pub t: f64,
    pub dur: f64,
    pub bar: usize,
    /// Envelope 0..1 over the bar; None is a gap.
    pub env: Vec<Option<f64>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub track: Option<usize>,
    /// The held note when the track's voice is pitched; absent for the noise band.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub midi: Option<u8>,
    /// Band centre 0..1 (250 Hz to 6,000 Hz); absent keeps the default band.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bright: Option<f64>,
    /// Place -1..1 (left to right); absent stays centred.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pan: Option<f64>,
}

/// One drum hit: `amp` is linear (accent, the accent mark and the row's level), `decay` in
/// seconds, `tune` in semitones; `gain` is the strip's level times a region's, when not 1.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Hit {
    pub t: f64,
    pub drum: crate::take::Drum,
    pub amp: f64,
    pub decay: f64,
    pub tune: f64,
    pub pan: f64,
    pub bar: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub track: Option<usize>,
    pub row: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gain: Option<f64>,
    /// Left out when the drum is drawn.
    #[serde(skip_serializing_if = "crate::take::KitName::is_drawn")]
    pub kit: crate::take::KitName,
}

/// One step on the clock: the label a listener hears ("1992", "2024-04-01"), each voice's value
/// (None: nothing measured), how many voices have one, and the piece's one-number summary.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Bar {
    pub index: usize,
    pub label: String,
    pub t: f64,
    pub dur: f64,
    pub values: Vec<Option<f64>>,
    pub coverage: usize,
    pub summary: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Score {
    pub schema: &'static str,
    pub plan_kind: &'static str,
    /// What a value is and what the summary is, in words.
    pub value_words: String,
    pub summary_words: String,
    /// What one voice is, singular ("course", "gauge").
    pub voice_noun: String,
    pub voices: Vec<VoiceInfo>,
    /// Each voice's baseline over its record (Snow Course: median April 1 SWE), for relative views.
    pub baselines: Vec<Option<f64>>,
    pub lead_in_seconds: f64,
    pub duration: f64,
    pub bars: Vec<Bar>,
    /// Sorted by time (ties keep voice order).
    pub notes: Vec<Note>,
    pub drone: Vec<Drone>,
    pub texture: Vec<Texture>,
    /// Drum hits, sorted by time; left out when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hits: Vec<Hit>,
    /// Source id to content hash.
    pub sources: BTreeMap<String, String>,
    pub engine_version: &'static str,
    /// The piece's own block (Snow Course: spec, medians, ratios, pillow).
    pub piece: serde_json::Value,
    /// A take's tracks (sg-score/5); empty for a piece plan.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tracks: Vec<TrackInfo>,
    /// The voices the bars count and the panel lists (first, count), when a take fuses shapers
    /// and the bars belong to one of them (sg-score/5); all voices when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bar_voices: Option<[usize; 2]>,
    /// The whole mix over the take (sg-score/5, 0.4.5); left out when the take has none, so a
    /// score without it keeps its bytes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mix: Option<MixLine>,
}

/// The whole-mix line: the filter as `[t, value]` points, 0 (dark) to 1 (open), one at each
/// played step whose value differs from the point before. A gap writes no point, so the
/// player holds the last corner. `resonance` (0 to 1) is the filter's peak, left out at 0.
/// The corner in hertz is the page's own law, so no transcendental function is in the score.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MixLine {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub filter: Vec<[f64; 2]>,
    #[serde(skip_serializing_if = "is_zero")]
    pub resonance: f64,
    /// The space (0.4.5 P1), points as the filter's, 0 (little reverb) to 1 (the most); left out
    /// when the take has none. The page scales the reverb's return by it.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub space: Vec<[f64; 2]>,
}

fn is_zero(x: &f64) -> bool {
    *x == 0.0
}

impl Score {
    /// The voices the bars speak for.
    pub fn bar_range(&self) -> std::ops::Range<usize> {
        match self.bar_voices {
            Some([a, n]) => a..a + n,
            None => 0..self.voices.len(),
        }
    }
}

impl Score {
    /// The bar sounding at time `t` (clamped to the first and last).
    pub fn bar_at(&self, t: f64) -> Option<usize> {
        if self.bars.is_empty() {
            return None;
        }
        let i = self.bars.partition_point(|b| b.t <= t);
        Some(i.saturating_sub(1))
    }
}

/// An f32 as the f64 with the same shortest decimal (450.1f32 becomes 450.1, not
/// 450.1000061035156), so a value read as f32 prints the same in every score and on both targets.
pub fn f32_dec(x: f32) -> f64 {
    if x.is_finite() {
        x.to_string().parse().unwrap_or(f64::from(x))
    } else {
        f64::from(x)
    }
}
