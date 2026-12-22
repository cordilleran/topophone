//! Today's piece plans written as takes. A lifted take must sound as its piece
//! does: the gate compares every heard event with the piece's own score.
use sg_core::Error;
use sg_core::daily_series::Plan as DailyPlan;
use sg_core::snow_course::{DroneMode, Emphasis, Plan as SnowPlan};
use sg_core::take::*;
use std::collections::BTreeMap;

fn bound(field: &str, domain: [f64; 2], range: [f64; 2], round: bool) -> Num {
    Num::Bind(Binding {
        field: field.into(),
        domain,
        range,
        flip: false,
        round,
        levels: None,
        curve: None,
    })
}
fn pred(field: &str, op: Op, value: f64) -> Predicate {
    Predicate {
        field: field.into(),
        op,
        value,
    }
}
fn origin(kind: &str) -> Option<Origin> {
    Some(Origin {
        pack: Some(kind.into()),
        take: None,
        by: Some("lift".into()),
    })
}

/// A Snow Course plan as a take: the courses (count or loudness, falling below the usual, bare
/// ground an octave down), the basin drone (by pitch or level), and the pillow kernel.
pub fn snow(p: &SnowPlan, id: &str) -> Result<Take, Error> {
    let s = &p.spec;
    let source = p.source.clone().ok_or_else(|| {
        Error::new(
            "missing_param",
            "plan.source",
            "a project plan names its source",
        )
    })?;
    if s.bare_drop_semitones > 48 {
        return Err(Error::invalid(
            "plan.spec.bare_drop_semitones",
            "a take moves a variant at most 48 semitones",
        ));
    }
    let (velocity, count) = match s.emphasis {
        Emphasis::Count => (
            Num::Fixed(s.count_velocity),
            Count::Levels(Levels {
                field: "ratio".into(),
                edges: s.count_breaks.to_vec(),
                base: 1,
            }),
        ),
        Emphasis::Loudness => (
            bound("ratio", [0.0, 2.0], s.loudness_velocity, false),
            Count::Fixed(3),
        ),
    };
    let courses = Track {
        octave: 0,
        layer: None,
        color: None,
        regions: vec![],
        id: "courses".into(),
        name: "Snow courses".into(),
        kind: "course".into(),
        emitter: Emitter::Series(Series {
            gate: "ratio".into(),
            register: Register {
                order: Order::Elevation,
                spacing_degrees: s.voice_spacing_degrees,
            },
            degree: None,
            velocity,
            count,
            walk_down_when: s.descend_below_median.then(|| pred("ratio", Op::Lt, 1.0)),
            sub_steps: s.slots_per_bar,
            stagger: 1.0,
            ring_slots: s.note_ring_slots,
            bright: None,
            variants: vec![Variant {
                id: "bare".into(),
                when: pred("snow.apr1", Op::Le, 0.0),
                count: Some(1),
                velocity: Some(s.bare_velocity),
                ring_slots: Some(1.0),
                semitones: -(s.bare_drop_semitones as i8),
                base_degree_only: true,
                kind: Some("bare".into()),
            }],
            tie: false,
            glide: false,
            attack: 0.0,
        }),
        strip: Strip {
            pan: Some(Pan::Spread(Spread {
                order: Order::Lon,
                width: s.pan_width,
            })),
            ..Default::default()
        },
        when: None,
        cap: None,
        sampler: None,
        jitter: None,
        origin: origin("snow_course/1"),
    };
    let (level, variants) = match s.drone_mode {
        DroneMode::Level => (
            bound(
                "basin",
                [0.0, 1.5],
                [s.drone_level_min, s.drone_level_max],
                false,
            ),
            vec![],
        ),
        DroneMode::Pitch => (
            Num::Fixed(s.drone_level_pitch),
            vec![HoldVariant {
                id: "low".into(),
                when: pred("basin", Op::Lt, s.drone_low_below),
                midi: Some(s.drone_low_midi),
                level: None,
            }],
        ),
    };
    let drone = Track {
        octave: 0,
        layer: None,
        color: None,
        regions: vec![],
        id: "drone".into(),
        name: "Basin drone".into(),
        kind: "drone".into(),
        emitter: Emitter::Hold(Hold {
            field: Some("basin".into()),
            midi: s.drone_midi,
            level,
            bright: None,
            variants,
            follow: false,
            bass: false,
            sway: None,
        }),
        strip: Strip::default(),
        when: Some(pred("sounding", Op::Ge, s.drone_min_voices as f64)),
        cap: None,
        sampler: None,
        jitter: None,
        origin: origin("snow_course/1"),
    };
    let mut tracks = vec![courses, drone];
    let exhibit = BTreeMap::from([
        ("ratio".to_string(), "ratio".to_string()),
        ("pillow_apr1".to_string(), "snow.pillow_apr1".to_string()),
    ]);
    if p.texture_station.is_some() {
        tracks.push(Track {
            octave: 0,
            layer: None,
            color: None,
            regions: vec![],
            id: "pillow".into(),
            name: "Snow pillow".into(),
            kind: "texture".into(),
            emitter: Emitter::Kernel(Kernel {
                kernel: "pillow_texture".into(),
                params: serde_json::json!({"curve": "snow.pillow", "points": s.texture_points}),
            }),
            strip: Strip::default(),
            when: None,
            cap: None,
            sampler: None,
            jitter: None,
            origin: origin("snow_course/1"),
        });
    }
    Ok(Take {
        layers: Vec::new(),
        schema: SCHEMA.into(),
        id: id.into(),
        title: "Snow Course, lifted".into(),
        origin: origin("snow_course/1"),
        made_with: None,
        shapers: vec![Shaper::SnowCourse(SnowShaper {
            id: "snow".into(),
            source,
            variable: p.variable.clone(),
            time_variable: p.time_variable.clone(),
            voices: p.voices.clone(),
            texture_station: p.texture_station.clone(),
            window_days: p.window_days,
            survey_days: p.survey_days.clone(),
            record_first_year: p.record_first_year,
            record_last_year: p.record_last_year,
            origin: None,
            derive: vec![],
            align: None,
        })],
        clock: Clock {
            step_seconds: s.bar_seconds,
            lead_in_seconds: s.lead_in_seconds,
            play: Some([s.first_year.to_string(), s.last_year.to_string()]),
            measure_steps: None,
            pace: None,
        },
        harmony: Harmony {
            root_midi: s.root_midi,
            scale: s.scale.clone(),
            changes: None,
            progression: vec![],
            chord_loop: None,
            lead: Default::default(),
        },
        derive: vec![
            Derive::Baseline {
                id: "median".into(),
                of: "snow.apr1".into(),
                stat: Stat::Median,
                over: Over::All,
            },
            Derive::Ratio {
                id: "ratio".into(),
                of: "snow.apr1".into(),
                to: "median".into(),
                on_zero: Some([2.0, 0.0]),
                refuse_zero: false,
            },
            Derive::Reduce {
                id: "basin".into(),
                of: "ratio".into(),
                stat: Stat::Median,
            },
            Derive::Reduce {
                id: "sounding".into(),
                of: "ratio".into(),
                stat: Stat::Count,
            },
        ],
        tracks,
        bars: BarsSpec {
            values: "snow.apr1_shown".into(),
            coverage: "ratio".into(),
            summary: Some("basin".into()),
            baselines: Some("median".into()),
        },
        exhibit,
        words: None,
        map: None,
        sources: Vec::new(),
        loops: Vec::new(),
        scenes: Vec::new(),
        loop_span: None,
        loop_on: false,
        opening: None,
        ending: None,
        mix: None,
    })
}

/// A daily-series plan as a take: one flow track, pitch and weight by each day's place in its
/// gauge's year, and the median share of the usual as the summary.
pub fn daily(p: &DailyPlan, id: &str) -> Take {
    let s = &p.spec;
    Take {
        layers: Vec::new(),
        schema: SCHEMA.into(),
        id: id.into(),
        title: "Daily series, lifted".into(),
        origin: origin("daily_series/1"),
        made_with: None,
        shapers: vec![Shaper::DailySeries(DailyShaper {
            id: "river".into(),
            source: p.source.clone(),
            variable: p.variable.clone(),
            time_variable: p.time_variable.clone(),
            gauges: p.gauges.clone(),
            year: p.year,
            start_month: p.start_month,
            min_valid: p.min_valid,
            usual: p.usual,
            origin: None,
            derive: vec![],
            align: None,
        })],
        clock: Clock {
            step_seconds: s.step_seconds,
            lead_in_seconds: s.lead_in_seconds,
            play: None,
            measure_steps: None,
            pace: None,
        },
        harmony: Harmony {
            root_midi: s.root_midi,
            scale: s.scale.clone(),
            changes: None,
            progression: vec![],
            chord_loop: None,
            lead: Default::default(),
        },
        derive: vec![
            Derive::Rescale {
                id: "placed".into(),
                of: "river.value".into(),
                log: s.log_scale,
                over: Over::All,
                digits: Some(9),
            },
            Derive::Baseline {
                id: "year_median".into(),
                of: "river.value".into(),
                stat: Stat::Median,
                over: Over::All,
            },
            Derive::Ratio {
                id: "share".into(),
                of: "river.value".into(),
                to: "river.usual".into(),
                on_zero: None,
                refuse_zero: false,
            },
            Derive::Reduce {
                id: "summary".into(),
                of: "share".into(),
                stat: Stat::Median,
            },
        ],
        tracks: vec![Track {
            octave: 0,
            layer: None,
            color: None,
            regions: vec![],
            id: "flow".into(),
            name: "Flow".into(),
            kind: "flow".into(),
            emitter: Emitter::Series(Series {
                gate: "river.value".into(),
                register: Register {
                    order: Order::Listed,
                    spacing_degrees: s.voice_spacing_degrees,
                },
                degree: Some(bound(
                    "placed",
                    [0.0, 1.0],
                    [0.0, f64::from(s.span_degrees)],
                    true,
                )),
                velocity: bound("placed", [0.0, 1.0], s.velocity, false),
                count: Count::Fixed(1),
                walk_down_when: None,
                sub_steps: 1.0,
                stagger: 0.25,
                ring_slots: s.note_ring_steps,
                bright: None,
                variants: vec![],
                tie: false,
                glide: false,
                attack: 0.0,
            }),
            strip: Strip {
                pan: Some(Pan::Spread(Spread {
                    order: Order::Lon,
                    width: s.pan_width,
                })),
                ..Default::default()
            },
            when: None,
            cap: None,
            sampler: None,
            jitter: None,
            origin: origin("daily_series/1"),
        }],
        bars: BarsSpec {
            values: "river.value".into(),
            coverage: "river.value".into(),
            summary: Some("summary".into()),
            baselines: Some("year_median".into()),
        },
        exhibit: BTreeMap::from([
            ("placed".to_string(), "placed".to_string()),
            ("usual_by_bar".to_string(), "river.usual".to_string()),
        ]),
        words: None,
        map: None,
        sources: Vec::new(),
        loops: Vec::new(),
        scenes: Vec::new(),
        loop_span: None,
        loop_on: false,
        opening: None,
        ending: None,
        mix: None,
    }
}
