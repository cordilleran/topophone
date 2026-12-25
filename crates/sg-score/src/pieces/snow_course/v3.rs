//! Snow Course into the generic score (`sg-score/3`). The v2 builder is unchanged, so every
//! heard event is the spike's; this only re-shapes it: notes sorted by time, bars generic, and
//! the piece's own numbers (spec, medians, ratios, pillow) in `piece`.
use super::score::{NoteKind, Score as V2};
use sg_core::score::{Bar, Drone, Note, Score, Texture, VoiceInfo, f32_dec};
use std::collections::{BTreeMap, HashMap};

pub fn to_v3(v2: &V2, sources: BTreeMap<String, String>) -> Score {
    let bar_of: HashMap<i32, usize> = v2
        .bars
        .iter()
        .enumerate()
        .map(|(i, b)| (b.year, i))
        .collect();
    let mut notes: Vec<Note> = v2
        .notes
        .iter()
        .map(|n| Note {
            t: n.t,
            dur: n.dur,
            midi: n.midi,
            vel: n.vel,
            pan: n.pan,
            voice: n.voice,
            bar: bar_of.get(&n.year).copied().unwrap_or(0),
            kind: match n.kind {
                NoteKind::Course => "course",
                NoteKind::Bare => "bare",
            }
            .into(),
            track: None,
            bright: None,
            gain: None,
            attack: None,
            levels: None,
            chord: None,
        })
        .collect();
    // Stable: equal times keep voice order (lighting followed voice order, not time).
    notes.sort_by(|a, b| a.t.total_cmp(&b.t));
    let bars = v2
        .bars
        .iter()
        .enumerate()
        .map(|(i, b)| Bar {
            index: i,
            label: b.year.to_string(),
            t: b.t,
            dur: v2.spec.bar_seconds,
            values: b.swe.iter().map(|x| x.map(f32_dec)).collect(),
            coverage: b.voices_sounding,
            summary: b.median_ratio,
        })
        .collect();
    let piece = serde_json::json!({
        "spec": v2.spec,
        "medians": v2.medians,
        "pan": v2.pan,
        "ratio": v2.bars.iter().map(|b| b.ratio.clone()).collect::<Vec<_>>(),
        "pillow_apr1": v2.bars.iter().map(|b| b.pillow_apr1.map(f32_dec)).collect::<Vec<_>>(),
        "first_year": v2.spec.first_year,
        "last_year": v2.spec.last_year,
    });
    Score {
        schema: sg_core::score::SCHEMA,
        plan_kind: "snow_course/1",
        value_words: "April 1 snow water equivalent, millimetres".into(),
        summary_words: "the median course's share of its usual April 1 snow".into(),
        voice_noun: "course".into(),
        voices: v2
            .voices
            .iter()
            .map(|v| VoiceInfo {
                id: v.id.clone(),
                name: v.name.clone(),
                lon: Some(v.lon),
                lat: Some(v.lat),
                elevation_m: Some(v.elevation_m),
            })
            .collect(),
        baselines: v2.medians.clone(),
        lead_in_seconds: v2.spec.lead_in_seconds,
        duration: v2.duration,
        bars,
        notes,
        drone: v2
            .drone
            .iter()
            .map(|d| Drone {
                t: d.t,
                dur: d.dur,
                midi: d.midi,
                level: d.level,
                track: None,
                bright: None,
                sway: None,
                shut: false,
            })
            .collect(),
        texture: v2
            .texture
            .iter()
            .map(|x| Texture {
                t: x.t,
                dur: x.dur,
                bar: bar_of.get(&x.year).copied().unwrap_or(0),
                env: x.env.iter().map(|e| e.map(f32_dec)).collect(),
                track: None,
                midi: None,
                bright: None,
                pan: None,
            })
            .collect(),
        sources,
        engine_version: env!("CARGO_PKG_VERSION"),
        piece,
        tracks: vec![],
        bar_voices: None,
        mix: None,
        hits: vec![],
    }
}
