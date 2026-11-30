//! The score: a mapping spec turns shaped winters into timed events that every renderer plays
//! (the Python sampler, Web Audio in the page, a native renderer later). The event list is the
//! contract between data and sound, so two engines given one score play the same notes, and a
//! change in sound is always a change in the spec or the data (repeatable renders).
//!
//! Revised 11-28 after a design review: playback years
//! are separate from record years (medians never move with the start year), count breaks
//! re-centred, below-median figures descend, the drone waits for 3 voices and can speak by
//! pitch, bare ground has its own event kind, pan follows longitude rank, and every sound
//! constant lives in the spec.

use super::winters::Winter;
use serde::Serialize;
pub use sg_core::snow_course::{DroneMode, Emphasis, MappingSpec, degree_midi};
use sg_timeseries::median;

/// Score format version; bump when an event's meaning changes.
pub const SCHEMA: &str = "sg-score/2";

/// What a score needs to know about one voice.
#[derive(Debug, Clone, Serialize)]
pub struct VoiceInfo {
    pub id: String,
    pub name: String,
    pub lon: f64,
    pub lat: f64,
    pub elevation_m: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum NoteKind {
    /// A surveyed winter with snow.
    Course,
    /// Surveyed, and the ground was bare (SWE 0): not a rest.
    Bare,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Note {
    pub t: f64,
    pub dur: f64,
    pub midi: u8,
    pub vel: f64,
    pub pan: f64,
    pub voice: usize,
    pub year: i32,
    pub kind: NoteKind,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Drone {
    pub t: f64,
    pub dur: f64,
    pub midi: u8,
    /// 0..1 level; 0 when fewer than `drone_min_voices` voices sound.
    pub level: f64,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Texture {
    pub t: f64,
    pub dur: f64,
    pub year: i32,
    /// Envelope 0..1 over the bar (the pillow's daily SWE over its record maximum); None = a gap.
    pub env: Vec<Option<f32>>,
}

/// What the canvas shows for one bar: the numbers on the audio clock.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Bar {
    pub year: i32,
    pub t: f64,
    /// Per voice: April 1 SWE (mm) and its ratio to the voice's median, None = no survey.
    pub swe: Vec<Option<f32>>,
    pub ratio: Vec<Option<f64>>,
    pub median_ratio: Option<f64>,
    pub voices_sounding: usize,
    /// The pillow's April 1 SWE (mm), shown, not played as a voice (review item 2).
    pub pillow_apr1: Option<f32>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Score {
    pub schema: &'static str,
    pub spec: MappingSpec,
    pub voices: Vec<VoiceInfo>,
    /// Each voice's median April 1 SWE (mm) over its record years: the baseline its ratios use.
    pub medians: Vec<Option<f64>>,
    pub pan: Vec<f64>,
    pub duration: f64,
    pub bars: Vec<Bar>,
    pub notes: Vec<Note>,
    pub drone: Vec<Drone>,
    pub texture: Vec<Texture>,
}

fn notes_for(spec: &MappingSpec, ratio: f64) -> (usize, f64) {
    match spec.emphasis {
        Emphasis::Count => (
            1 + spec.count_breaks.iter().filter(|b| ratio >= **b).count(),
            spec.count_velocity,
        ),
        Emphasis::Loudness => {
            let [lo, hi] = spec.loudness_velocity;
            (3, lo + (hi - lo) * (ratio / 2.0).clamp(0.0, 1.0))
        }
    }
}

/// Inputs per voice: its winters over the record years (any order), and the pillow per year.
pub struct ScoreInput<'a> {
    pub voices: Vec<VoiceInfo>,
    pub winters: &'a [Vec<Winter>],
    /// The pillow's daily curve per spring year (NaN where unobserved).
    pub texture: &'a [(i32, Vec<f32>)],
    pub pillow_apr1: &'a [(i32, Option<f32>)],
}

pub fn build(spec: &MappingSpec, inp: ScoreInput<'_>) -> Score {
    let voices = inp.voices;
    let nv = voices.len();
    // Medians over every record winter, never just the played ones.
    let medians: Vec<Option<f64>> = inp
        .winters
        .iter()
        .map(|w| {
            median(
                &w.iter()
                    .filter_map(|x| x.apr1_swe.map(f64::from))
                    .collect::<Vec<_>>(),
            )
        })
        .collect();
    let mut by_elev: Vec<usize> = (0..nv).collect();
    by_elev.sort_by(|a, b| voices[*a].elevation_m.total_cmp(&voices[*b].elevation_m));
    let mut base_degree = vec![0usize; nv];
    let mut elev_rank = vec![0usize; nv];
    for (rank, v) in by_elev.iter().enumerate() {
        base_degree[*v] = rank * spec.voice_spacing_degrees as usize;
        elev_rank[*v] = rank;
    }
    // Pan by longitude rank: an even spread, west on the left.
    let mut by_lon: Vec<usize> = (0..nv).collect();
    by_lon.sort_by(|a, b| voices[*a].lon.total_cmp(&voices[*b].lon));
    let mut pan = vec![0.0; nv];
    for (rank, v) in by_lon.iter().enumerate() {
        pan[*v] = if nv > 1 {
            spec.pan_width * (2.0 * rank as f64 / (nv - 1) as f64 - 1.0)
        } else {
            0.0
        };
    }
    let tex_max = inp
        .texture
        .iter()
        .flat_map(|(_, c)| c.iter().copied())
        .filter(|x| x.is_finite())
        .fold(0.0f32, f32::max);
    let slot = spec.bar_seconds / spec.slots_per_bar.max(1.0);

    let mut bars = Vec::new();
    let mut notes = Vec::new();
    let mut drone = Vec::new();
    let mut tex = Vec::new();
    for (b, year) in (spec.first_year..=spec.last_year).enumerate() {
        let t0 = spec.lead_in_seconds + b as f64 * spec.bar_seconds;
        let mut swe = vec![None; nv];
        let mut ratio = vec![None; nv];
        for v in 0..nv {
            let Some(w) = inp.winters[v].iter().find(|w| w.year == year) else {
                continue;
            };
            let (Some(s), Some(m)) = (w.apr1_swe, medians[v]) else {
                continue;
            };
            swe[v] = Some(s);
            // A voice whose median is bare ground: any snow is well above usual.
            let r = if m > 0.0 {
                f64::from(s) / m
            } else if s > 0.0 {
                2.0
            } else {
                0.0
            };
            ratio[v] = Some(r);
            let phase = (elev_rank[v] as f64 / nv.max(1) as f64) * slot;
            if s <= 0.0 {
                let midi =
                    degree_midi(spec, base_degree[v]).saturating_sub(spec.bare_drop_semitones);
                notes.push(Note {
                    t: t0 + phase,
                    dur: slot,
                    midi,
                    vel: spec.bare_velocity,
                    pan: pan[v],
                    voice: v,
                    year,
                    kind: NoteKind::Bare,
                });
                continue;
            }
            let (k, vel) = notes_for(spec, r);
            let falling = spec.descend_below_median && r < 1.0;
            for j in 0..k {
                let step = if falling { k - 1 - j } else { j };
                notes.push(Note {
                    t: t0 + phase + j as f64 * slot,
                    dur: slot * spec.note_ring_slots,
                    midi: degree_midi(spec, base_degree[v] + step),
                    vel,
                    pan: pan[v],
                    voice: v,
                    year,
                    kind: NoteKind::Course,
                });
            }
        }
        let rs: Vec<f64> = ratio.iter().flatten().copied().collect();
        let med = median(&rs);
        let sounding = rs.len() >= spec.drone_min_voices;
        let (midi, level) = match (spec.drone_mode, med) {
            (_, None) => (spec.drone_midi, 0.0),
            _ if !sounding => (spec.drone_midi, 0.0),
            (DroneMode::Level, Some(m)) => (
                spec.drone_midi,
                spec.drone_level_min
                    + (spec.drone_level_max - spec.drone_level_min) * (m / 1.5).clamp(0.0, 1.0),
            ),
            (DroneMode::Pitch, Some(m)) => (
                if m < spec.drone_low_below {
                    spec.drone_low_midi
                } else {
                    spec.drone_midi
                },
                spec.drone_level_pitch,
            ),
        };
        drone.push(Drone {
            t: t0,
            dur: spec.bar_seconds,
            midi,
            level,
        });
        if let Some((_, curve)) = inp
            .texture
            .iter()
            .find(|(y, c)| *y == year && c.iter().any(|x| x.is_finite()))
        {
            let n = spec.texture_points.max(2);
            let env = (0..n)
                .map(|i| {
                    let x = curve[i * (curve.len() - 1) / (n - 1)];
                    (x.is_finite() && tex_max > 0.0).then(|| (x / tex_max).clamp(0.0, 1.0))
                })
                .collect();
            tex.push(Texture {
                t: t0,
                dur: spec.bar_seconds,
                year,
                env,
            });
        }
        let pillow_apr1 = inp
            .pillow_apr1
            .iter()
            .find(|(y, _)| *y == year)
            .and_then(|(_, v)| *v);
        bars.push(Bar {
            year,
            t: t0,
            swe,
            ratio,
            median_ratio: med,
            voices_sounding: rs.len(),
            pillow_apr1,
        });
    }
    // Figures may ring into the next winter on purpose; the piece ends 3 s after the last sound.
    let last_note = notes.iter().map(|n| n.t + n.dur).fold(0.0, f64::max);
    let duration =
        (spec.lead_in_seconds + bars.len() as f64 * spec.bar_seconds).max(last_note) + 3.0;
    Score {
        schema: SCHEMA,
        spec: spec.clone(),
        voices,
        medians,
        pan,
        duration,
        bars,
        notes,
        drone,
        texture: tex,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(year: i32, s: Option<f32>) -> Winter {
        Winter {
            year,
            apr1_swe: s,
            apr1_offset_days: s.map(|_| 0),
            apr1_source: None,
            peak_swe: s,
            peak_date: None,
            obs_days: 1,
            days: vec![],
        }
    }
    fn vi(id: &str, lon: f64, elev: f64) -> VoiceInfo {
        VoiceInfo {
            id: id.into(),
            name: id.into(),
            lon,
            lat: 49.5,
            elevation_m: elev,
        }
    }
    fn inp<'a>(voices: Vec<VoiceInfo>, winters: &'a [Vec<Winter>]) -> ScoreInput<'a> {
        ScoreInput {
            voices,
            winters,
            texture: &[],
            pillow_apr1: &[],
        }
    }

    #[test]
    fn rests_bare_counts_and_direction() {
        let spec = MappingSpec {
            first_year: 2000,
            last_year: 2002,
            drone_min_voices: 2,
            ..Default::default()
        };
        let voices = vec![vi("low", -119.0, 900.0), vi("high", -118.5, 2000.0)];
        let winters = vec![
            vec![w(2000, Some(100.0)), w(2001, Some(0.0)), w(2002, None)],
            vec![
                w(2000, Some(400.0)),
                w(2001, Some(800.0)),
                w(2002, Some(100.0)),
            ],
        ];
        let s = build(&spec, inp(voices, &winters));
        assert_eq!(s.medians, vec![Some(50.0), Some(400.0)]);
        let of = |y: i32, v: usize| {
            s.notes
                .iter()
                .filter(|n| n.voice == v && n.year == y)
                .collect::<Vec<_>>()
        };
        assert_eq!(of(2000, 0).len(), 5); // ratio 2.0
        assert_eq!(of(2001, 0).len(), 1); // bare ground: its own kind, an octave down
        assert_eq!(of(2001, 0)[0].kind, NoteKind::Bare);
        assert_eq!(of(2001, 0)[0].midi, degree_midi(&spec, 0) - 12);
        assert_eq!(of(2002, 0).len(), 0); // no survey: a rest
        assert_eq!(of(2000, 1).len(), 3); // ratio 1.0
        let lean = of(2002, 1); // ratio 0.25: one note
        assert_eq!(lean.len(), 1);
        assert_eq!(s.bars[2].voices_sounding, 1);
        assert_eq!(s.drone[2].level, 0.0); // fewer than drone_min_voices
        assert!(s.drone[0].level > 0.0);
        let lo = of(2000, 0)[0];
        let hi = of(2000, 1)[0];
        assert!(lo.midi < hi.midi && lo.pan < hi.pan);
    }

    #[test]
    fn below_median_falls_and_drone_drops() {
        let spec = MappingSpec {
            first_year: 2000,
            last_year: 2001,
            drone_min_voices: 1,
            ..Default::default()
        };
        let winters = vec![vec![
            w(2000, Some(70.0)),
            w(2001, Some(100.0)),
            w(1990, Some(100.0)),
        ]];
        let s = build(&spec, inp(vec![vi("a", -119.0, 900.0)], &winters));
        // Median over all three record winters is 100, so 2000 is 0.7: 2 notes, falling.
        let n: Vec<u8> = s
            .notes
            .iter()
            .filter(|n| n.year == 2000)
            .map(|n| n.midi)
            .collect();
        assert_eq!(n.len(), 2);
        assert!(n[0] > n[1]);
        assert_eq!(s.drone[0].midi, spec.drone_low_midi); // 0.7 < 0.8
        assert_eq!(s.drone[1].midi, spec.drone_midi);
    }

    #[test]
    fn pan_by_rank() {
        let spec = MappingSpec {
            first_year: 2000,
            last_year: 2000,
            ..Default::default()
        };
        let voices = vec![
            vi("a", -119.09, 1.0),
            vi("b", -119.05, 2.0),
            vi("c", -118.5, 3.0),
        ];
        let winters = vec![vec![], vec![], vec![]];
        let s = build(&spec, inp(voices, &winters));
        assert_eq!(s.pan, vec![-0.8, 0.0, 0.8]);
    }

    #[test]
    fn deterministic_json() {
        let spec = MappingSpec::default();
        let winters = vec![
            (1935..=2025)
                .map(|y| w(y, Some((y % 7) as f32 * 10.0)))
                .collect::<Vec<_>>(),
        ];
        let a = serde_json::to_string(&build(&spec, inp(vec![vi("a", -119.0, 900.0)], &winters)))
            .unwrap();
        let b = serde_json::to_string(&build(&spec, inp(vec![vi("a", -119.0, 900.0)], &winters)))
            .unwrap();
        assert_eq!(a, b);
    }

    #[test]
    fn spec_rejects_unknown_fields() {
        assert!(serde_json::from_str::<MappingSpec>(r#"{"tempo": 3}"#).is_err());
        let s: MappingSpec =
            serde_json::from_str(r#"{"emphasis": "loudness", "drone_mode": "level"}"#).unwrap();
        assert_eq!(s.emphasis, Emphasis::Loudness);
        assert_eq!(s.drone_mode, DroneMode::Level);
        assert_eq!(s.first_year, 1949);
    }
}
