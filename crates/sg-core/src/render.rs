//! The render spec (`sg-render/1`): one file both engines read. `shared` holds what both
//! must honour, by the score's event kinds; `engine.<name>` holds declared differences. Gains are
//! linear (engine A's numbers, so its renders do not move). Readers refuse unknown keys.
use crate::error::Error;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const SCHEMA: &str = "sg-render/1";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KindRender {
    /// A sample-library path (`Strings/Harp`) or a synthetic source (`noise`).
    pub instrument: String,
    pub gain: f64,
    /// Reverb send, 0 to 1.
    pub send: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub octave_offset: Option<i8>,
    /// Low-pass corner, Hz.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lp: Option<f64>,
    /// Release after a note's written end, seconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub release: Option<f64>,
    /// Band-pass edges, Hz (noise textures).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub band_hz: Option<[f64; 2]>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reverb {
    pub ir: String,
    pub seconds: f64,
    pub bright: f64,
    pub wet_gain: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shared {
    /// By event kind: `course`, `bare`, `drone`, `texture`, or a new piece's kinds.
    pub kinds: BTreeMap<String, KindRender>,
    pub reverb: Reverb,
    pub seed: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RenderSpec {
    pub schema: String,
    pub shared: Shared,
    /// Per engine (`a`, `b`): declared differences, key to number. Each engine refuses keys it
    /// does not know.
    #[serde(default)]
    pub engine: BTreeMap<String, BTreeMap<String, f64>>,
}

impl RenderSpec {
    pub fn validate(&self) -> Result<(), Error> {
        if self.schema != SCHEMA {
            return Err(Error::invalid(
                "render.schema",
                format!("expected {SCHEMA}"),
            ));
        }
        if self.shared.kinds.is_empty() {
            return Err(Error::invalid(
                "render.shared.kinds",
                "name at least one event kind",
            ));
        }
        for (k, r) in &self.shared.kinds {
            let p = format!("render.shared.kinds.{k}");
            if !(0.0..=4.0).contains(&r.gain) {
                return Err(Error::invalid(
                    format!("{p}.gain"),
                    "must be 0 to 4 (linear)",
                ));
            }
            if !(0.0..=1.0).contains(&r.send) {
                return Err(Error::invalid(format!("{p}.send"), "must be 0 to 1"));
            }
            if r.release.is_some_and(|x| !(0.0..=10.0).contains(&x)) {
                return Err(Error::invalid(format!("{p}.release"), "must be 0 to 10 s"));
            }
            if r.lp.is_some_and(|f| !(20.0..=20000.0).contains(&f)) {
                return Err(Error::invalid(format!("{p}.lp"), "must be 20 to 20000 Hz"));
            }
            if r.band_hz.is_some_and(|[a, b]| {
                !(20.0..=20000.0).contains(&a) || !(20.0..=20000.0).contains(&b) || b <= a
            }) {
                return Err(Error::invalid(
                    format!("{p}.band_hz"),
                    "must rise within 20 to 20000 Hz",
                ));
            }
        }
        let rv = &self.shared.reverb;
        if !(0.1..=10.0).contains(&rv.seconds)
            || !(0.0..=1.0).contains(&rv.bright)
            || !(0.0..=1.0).contains(&rv.wet_gain)
        {
            return Err(Error::invalid(
                "render.shared.reverb",
                "seconds 0.1 to 10, bright and wet_gain 0 to 1",
            ));
        }
        for (e, m) in &self.engine {
            if m.values().any(|x| !x.is_finite()) {
                return Err(Error::invalid(
                    format!("render.engine.{e}"),
                    "values must be finite",
                ));
            }
        }
        Ok(())
    }
}
