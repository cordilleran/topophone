//! The Snow Course piece's plan and mapping spec (`snow_course/1`): types and validation only.
//! The builders live in `sg-score::pieces::snow_course`.

use serde::{Deserialize, Serialize};

/// Station metadata, from the sidecar JSON (terrio's multidim layer carries numbers only).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StationMeta {
    pub index: usize,
    pub id: String,
    pub name: String,
    pub lat: f64,
    pub lon: f64,
    pub elevation_m: f64,
}

/// A voice: one place, from one or more station ids (a relocation is spliced).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VoiceDef {
    pub id: String,
    pub name: String,
    pub stations: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plan {
    /// The project source to read (the spike's plan files leave it out; the CLI fills it).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    /// The SWE variable, `[site, time]`, and the CF time variable.
    #[serde(default = "snw")]
    pub variable: String,
    #[serde(default = "time_var")]
    pub time_variable: String,
    pub voices: Vec<VoiceDef>,
    /// Station id of the daily pillow heard as the texture.
    pub texture_station: Option<String>,
    /// Half-width of the April 1 window, days.
    pub window_days: i64,
    /// Record years (spring years): winters, medians and trends use these, whatever the spec plays
    /// (a playback change must never move a median).
    #[serde(default = "record_first")]
    pub record_first_year: i32,
    #[serde(default = "record_last")]
    pub record_last_year: i32,
    #[serde(default)]
    pub spec: MappingSpec,
    /// More survey days besides April 1: each is read as the nearest
    /// observation within `window_days`, the April 1 rule, and becomes a voice field named by
    /// its id. Empty in the pieces' plans, so their files and scores do not change.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub survey_days: Vec<SurveyDay>,
}

/// A survey day: a field id (`mar1`), and the month and day it is read nearest to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SurveyDay {
    pub id: String,
    pub month: u8,
    pub day: u8,
}

fn snw() -> String {
    "snw".into()
}
fn time_var() -> String {
    "time".into()
}
fn record_first() -> i32 {
    1929
}
fn record_last() -> i32 {
    2025
}

/// How a voice says "more snow than usual".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Emphasis {
    /// More notes in the bar (1 to 5) for more snow, at an even level.
    Count,
    /// Always three notes; louder for more snow.
    Loudness,
}

/// What the drone says about the basin's winter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DroneMode {
    /// Level follows the median ratio (about 6 dB over the record: the review found it weak).
    Level,
    /// Fixed level; the pitch drops to `drone_low_midi` in lean winters (median below `drone_low_below`).
    Pitch,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct MappingSpec {
    /// Playback years (spring years). Shaping and medians use the plan's record years instead.
    pub first_year: i32,
    pub last_year: i32,
    /// Seconds per bar (one winter).
    pub bar_seconds: f64,
    /// Silence before the first bar.
    pub lead_in_seconds: f64,
    /// MIDI note of the scale's root for the lowest voice.
    pub root_midi: u8,
    /// Scale steps in semitones within an octave (major pentatonic by default).
    pub scale: Vec<u8>,
    /// Scale degrees between neighbouring voices (voices are ordered by elevation, low to high).
    pub voice_spacing_degrees: u8,
    pub emphasis: Emphasis,
    /// Ratio-to-median thresholds between 1,2,3,4,5 notes (count mode).
    pub count_breaks: [f64; 4],
    /// Note velocity in count mode; the loudness-mode range.
    pub count_velocity: f64,
    pub loudness_velocity: [f64; 2],
    /// A bar holds this many note slots; a note rings for `note_ring_slots` slots.
    pub slots_per_bar: f64,
    pub note_ring_slots: f64,
    /// Below-median winters play their figure falling instead of rising.
    pub descend_below_median: bool,
    /// Pan range; voices are spread evenly by longitude rank (west left).
    pub pan_width: f64,
    pub drone_mode: DroneMode,
    pub drone_midi: u8,
    pub drone_low_midi: u8,
    pub drone_low_below: f64,
    pub drone_level_min: f64,
    pub drone_level_max: f64,
    /// Fixed drone level in pitch mode.
    pub drone_level_pitch: f64,
    /// The drone sounds only when at least this many voices have an April 1 value.
    pub drone_min_voices: usize,
    /// Surveyed bare ground: a damped note this many semitones under the voice, at this velocity.
    pub bare_drop_semitones: u8,
    pub bare_velocity: f64,
    /// Points per bar in the pillow texture's envelope.
    pub texture_points: usize,
}

impl Default for MappingSpec {
    fn default() -> Self {
        MappingSpec {
            first_year: 1949,
            last_year: 2025,
            bar_seconds: 2.0,
            lead_in_seconds: 1.0,
            root_midi: 50,
            scale: vec![0, 2, 4, 7, 9],
            voice_spacing_degrees: 2,
            emphasis: Emphasis::Count,
            count_breaks: [0.6, 0.85, 1.15, 1.4],
            count_velocity: 0.55,
            loudness_velocity: [0.2, 0.8],
            slots_per_bar: 6.0,
            note_ring_slots: 1.8,
            descend_below_median: true,
            pan_width: 0.8,
            drone_mode: DroneMode::Pitch,
            drone_midi: 38,
            drone_low_midi: 35, // B1
            drone_low_below: 0.8,
            drone_level_min: 0.15,
            drone_level_max: 0.55,
            drone_level_pitch: 0.4,
            drone_min_voices: 3,
            bare_drop_semitones: 12,
            bare_velocity: 0.4,
            texture_points: 48,
        }
    }
}

/// MIDI pitch of scale degree `deg` above the root.
pub fn degree_midi(spec: &MappingSpec, deg: usize) -> u8 {
    let n = spec.scale.len().max(1);
    let oct = (deg / n) as u32;
    (spec.root_midi as u32 + 12 * oct + spec.scale[deg % n] as u32).min(127) as u8
}

impl MappingSpec {
    /// Refuses a spec the score cannot honour, so no field can panic or blow up the page.
    pub fn validate(&self) -> Result<(), String> {
        let max_notes = self.count_breaks.len() as f64 + 1.0;
        let checks: [(bool, &str); 9] = [
            (
                self.drone_midi <= 127 && self.scale.len() <= 12,
                "drone_midi must be a MIDI note (at most 127) and scale at most 12 steps",
            ),
            (
                !self.scale.is_empty() && self.scale.iter().all(|s| *s < 12),
                "scale must hold 1 to 12 steps below 12",
            ),
            (
                self.first_year <= self.last_year
                    && i64::from(self.last_year) - i64::from(self.first_year) < 2000,
                "playback years must run forward, under 2000 winters",
            ),
            (
                (0.05..=60.0).contains(&self.bar_seconds),
                "bar_seconds must be 0.05 to 60",
            ),
            (
                (0.0..=60.0).contains(&self.lead_in_seconds),
                "lead_in_seconds must be 0 to 60",
            ),
            (
                self.slots_per_bar >= max_notes && self.slots_per_bar <= 64.0,
                "slots_per_bar must fit the longest figure (5) and be at most 64",
            ),
            (
                self.note_ring_slots > 0.0 && self.note_ring_slots <= 16.0,
                "note_ring_slots must be above 0 and at most 16",
            ),
            (
                (2..=1024).contains(&self.texture_points),
                "texture_points must be 2 to 1024",
            ),
            (
                self.count_breaks.windows(2).all(|w| w[0] <= w[1]),
                "count_breaks must increase",
            ),
        ];
        match checks.iter().find(|(ok, _)| !ok) {
            Some((_, why)) => Err(format!("mapping spec: {why}")),
            None => Ok(()),
        }
    }
}

/// The checks on survey days, for a plan and for a take's snow shaper.
pub fn check_survey_days(path: &str, days: &[SurveyDay]) -> Result<(), crate::error::Error> {
    use crate::error::Error;
    if days.len() > 12 {
        return Err(Error::invalid(path, "at most 12 survey days"));
    }
    for (n, d) in days.iter().enumerate() {
        let p = format!("{path}[{n}]");
        let ok_id = !d.id.is_empty()
            && d.id.len() <= 32
            && d.id.chars().next().is_some_and(|c| c.is_ascii_lowercase())
            && d.id
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
        if !ok_id
            || matches!(
                d.id.as_str(),
                "apr1" | "apr1_shown" | "peak" | "pillow_apr1"
            )
        {
            return Err(Error::invalid(
                format!("{p}.id"),
                "a new lower-case name (a to z, 0 to 9, _)",
            ));
        }
        if !(1..=12).contains(&d.month) || d.day == 0 || d.day > 31 {
            return Err(Error::invalid(&p, "month 1 to 12 and day 1 to 31"));
        }
        if days[..n].iter().any(|e| e.id == d.id) {
            return Err(Error::invalid(format!("{p}.id"), "used twice"));
        }
    }
    Ok(())
}

impl Plan {
    /// Every check the pipeline makes before it reads an array, with paths.
    pub fn validate(&self) -> Result<(), crate::error::Error> {
        check_survey_days("plan.survey_days", &self.survey_days)?;
        use crate::error::Error;
        if let Some(s) = &self.source {
            crate::source::valid_id("plan.source", s)?;
        }
        self.spec
            .validate()
            .map_err(|m| Error::invalid("plan.spec", m))?;
        if !(0..=120).contains(&self.window_days) {
            return Err(Error::invalid("plan.window_days", "must be 0 to 120"));
        }
        if !(1..=9999).contains(&self.record_first_year)
            || !(1..=9999).contains(&self.record_last_year)
            || self.record_first_year > self.record_last_year
            || i64::from(self.record_last_year) - i64::from(self.record_first_year) >= 2000
        {
            return Err(Error::invalid(
                "plan.record_first_year",
                "record years must run forward, under 2000 winters",
            ));
        }
        if self.voices.is_empty() || self.voices.len() > 16 {
            return Err(Error::invalid("plan.voices", "name 1 to 16 voices"));
        }
        for (i, v) in self.voices.iter().enumerate() {
            if v.stations.is_empty() || v.stations.len() > 254 {
                return Err(Error::invalid(
                    format!("plan.voices[{i}].stations"),
                    "a voice names 1 to 254 stations",
                ));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plan(days: serde_json::Value) -> Plan {
        serde_json::from_value(serde_json::json!({
            "voices": [{"id": "a", "name": "A", "stations": ["s"]}],
            "texture_station": null, "window_days": 15, "survey_days": days
        }))
        .unwrap()
    }

    #[test]
    fn survey_days_are_named_once_and_on_real_dates() {
        assert!(
            plan(serde_json::json!([{"id": "mar1", "month": 3, "day": 1}]))
                .validate()
                .is_ok()
        );
        let bad = [
            serde_json::json!([{"id": "apr1", "month": 3, "day": 1}]),
            serde_json::json!([{"id": "Mar1", "month": 3, "day": 1}]),
            serde_json::json!([{"id": "m", "month": 13, "day": 1}]),
            serde_json::json!([{"id": "m", "month": 3, "day": 0}]),
            serde_json::json!([{"id": "m", "month": 3, "day": 1}, {"id": "m", "month": 5, "day": 1}]),
        ];
        for b in bad {
            assert!(plan(b.clone()).validate().is_err(), "{b}");
        }
        // Left out, it is not written: the pieces' plan files keep their bytes.
        let p = plan(serde_json::json!([]));
        assert!(!serde_json::to_string(&p).unwrap().contains("survey_days"));
    }
}
