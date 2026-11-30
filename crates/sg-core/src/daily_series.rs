//! A daily series over one water year (`daily_series/1`): one voice per gauge, one step per day,
//! pitch and weight by the day's value within that gauge's year, and a missing day is a rest.
//! The second piece kind, so the spine is proved on more than Snow Course.
use crate::error::Error;
use crate::source::valid_id;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plan {
    pub source: String,
    /// The value variable, `[site, time]` or `[time]` for one gauge.
    pub variable: String,
    #[serde(default = "time_var")]
    pub time_variable: String,
    /// Site ids, one voice each (1 to 16).
    pub gauges: Vec<String>,
    /// The water year, named by the year it ends.
    pub year: i32,
    /// First month of the water year (10 = October).
    #[serde(default = "october")]
    pub start_month: u8,
    /// Values below this are gaps (None: every finite value counts).
    #[serde(default)]
    pub min_valid: Option<f64>,
    /// What a day's share is measured against.
    #[serde(default)]
    pub usual: Usual,
    #[serde(default)]
    pub spec: Spec,
}

/// A river day's "usual".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Usual {
    /// The gauge's median over this water year (the skeleton's rule).
    #[default]
    Year,
    /// The median of the same calendar day over the record's complete water years.
    RecordDay,
}

fn time_var() -> String {
    "time".into()
}
fn october() -> u8 {
    10
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Spec {
    pub step_seconds: f64,
    pub lead_in_seconds: f64,
    pub root_midi: u8,
    pub scale: Vec<u8>,
    /// Scale degrees from the year's lowest to highest value.
    pub span_degrees: u8,
    /// Degrees between gauges' registers.
    pub voice_spacing_degrees: u8,
    /// Velocity at the year's lowest and highest value.
    pub velocity: [f64; 2],
    pub note_ring_steps: f64,
    pub pan_width: f64,
    /// Place values on a log scale (river flow spans orders of magnitude).
    pub log_scale: bool,
}

impl Default for Spec {
    fn default() -> Self {
        Spec {
            step_seconds: 0.25,
            lead_in_seconds: 1.0,
            root_midi: 45,
            scale: vec![0, 2, 4, 7, 9],
            span_degrees: 10,
            voice_spacing_degrees: 3,
            velocity: [0.25, 0.75],
            note_ring_steps: 1.5,
            pan_width: 0.8,
            log_scale: true,
        }
    }
}

impl Plan {
    pub fn validate(&self) -> Result<(), Error> {
        valid_id("plan.source", &self.source)?;
        let s = &self.spec;
        let checks: [(bool, &str, &str); 10] = [
            (
                s.root_midi <= 96,
                "plan.spec.root_midi",
                "must be at most 96, so the top of the span stays a MIDI note",
            ),
            (
                !self.gauges.is_empty()
                    && self.gauges.len() <= 16
                    && self
                        .gauges
                        .iter()
                        .enumerate()
                        .all(|(i, g)| !self.gauges[..i].contains(g)),
                "plan.gauges",
                "name 1 to 16 distinct gauges",
            ),
            (
                (1..=12).contains(&self.start_month),
                "plan.start_month",
                "must be 1 to 12",
            ),
            (
                (1..=9999).contains(&self.year),
                "plan.year",
                "must be 1 to 9999",
            ),
            (
                (0.05..=10.0).contains(&s.step_seconds),
                "plan.spec.step_seconds",
                "must be 0.05 to 10",
            ),
            (
                (0.0..=60.0).contains(&s.lead_in_seconds),
                "plan.spec.lead_in_seconds",
                "must be 0 to 60",
            ),
            (
                !s.scale.is_empty() && s.scale.len() <= 12 && s.scale.iter().all(|x| *x < 12),
                "plan.spec.scale",
                "must hold 1 to 12 steps below 12",
            ),
            (
                s.span_degrees >= 1 && s.span_degrees <= 24,
                "plan.spec.span_degrees",
                "must be 1 to 24",
            ),
            (
                s.velocity.iter().all(|v| (0.0..=1.0).contains(v))
                    && s.velocity[0] <= s.velocity[1],
                "plan.spec.velocity",
                "must be two values from 0 to 1, low first",
            ),
            (
                (0.1..=16.0).contains(&s.note_ring_steps) && (0.0..=1.0).contains(&s.pan_width),
                "plan.spec",
                "note_ring_steps must be 0.1 to 16 and pan_width 0 to 1",
            ),
        ];
        match checks.iter().find(|(ok, _, _)| !ok) {
            Some((_, path, why)) => Err(Error::invalid(*path, *why)),
            None => Ok(()),
        }
    }
}
