//! Tier 1 on a small invented table: derive steps, harmony changes, `when`, `cap`, `bright`,
//! the four emitters and the strip. Values are invented.
use super::*;
use serde_json::json;

fn voice(id: &str, lon: f64, elev: f64) -> VoiceInfo {
    VoiceInfo {
        id: id.into(),
        name: id.into(),
        lon,
        lat: 49.0,
        elevation_m: Some(elev),
    }
}

/// Two voices over eight steps; voice b has a gap at step 3.
fn part() -> Part {
    let a = vec![0.1, 0.2, 0.6, 0.9, 0.4, 0.3, 0.8, 1.0];
    let b = vec![1.0, 2.0, 3.0, f64::NAN, 5.0, 6.0, 7.0, 8.0];
    let o = |v: Vec<f64>| v.into_iter().map(|x| x.is_finite().then_some(x)).collect();
    Part {
        id: "s".into(),
        plan_kind: "daily_series/1",
        labels: (0..8).map(|i| format!("d{i}")).collect(),
        voices: vec![voice("a", -119.0, 500.0), voice("b", -118.0, 300.0)],
        voice_fields: BTreeMap::from([("x".to_string(), vec![o(a), o(b)])]),
        step_fields: BTreeMap::from([(
            "mode".to_string(),
            vec![
                Some(0.0),
                Some(0.0),
                Some(1.0),
                Some(1.0),
                None,
                Some(2.0),
                Some(2.0),
                Some(0.0),
            ],
        )]),
        curves: BTreeMap::new(),
        value_words: "invented".into(),
        summary_words: "invented".into(),
        voice_noun: "voice".into(),
        piece: serde_json::Map::new(),
        sources: BTreeMap::new(),
    }
}

fn take(tracks: Value, derive: Value, harmony: Value) -> Take {
    serde_json::from_value(json!({
        "schema": "sg-take/1", "id": "t", "shapers": [{"kind": "daily_series", "id": "s", "source": "src", "variable": "x", "gauges": ["a", "b"], "year": 2024}],
        "clock": {"step_seconds": 1.0, "lead_in_seconds": 0.0},
        "harmony": harmony, "derive": derive, "tracks": tracks,
        "bars": {"values": "s.x", "coverage": "s.x"}
    }))
    .unwrap()
}

fn series(extra: Value) -> Value {
    let mut e = json!({"type": "series", "gate": "s.x", "register": {"order": "listed", "spacing_degrees": 0},
                       "velocity": {"fixed": 0.5}, "ring_slots": 1.0});
    for (k, v) in extra.as_object().unwrap() {
        e[k] = v.clone();
    }
    json!({"id": "n", "kind": "flow", "emitter": e})
}

fn build(t: &Take) -> Result<Score, Error> {
    compile(t, vec![part()])
}

#[test]
fn derive_steps_keep_gaps_and_name_their_fields() {
    let t = take(
        json!([series(json!({}))]),
        json!([
            {"op": "smooth", "id": "sm", "of": "s.x", "window": 3},
            {"op": "diff", "id": "d", "of": "s.x", "lag": 1},
            {"op": "rescale", "id": "r", "of": "s.x", "digits": 3},
            {"op": "reduce", "id": "n", "of": "s.x", "stat": "count"},
            {"op": "affine", "id": "twice", "of": "s.x", "mul": 2.0},
            {"op": "crossings", "id": "up", "of": "s.x", "above": 0.5, "refractory": 3},
            {"op": "bin", "id": "ups", "events": "up"}
        ]),
        json!({"root_midi": 48, "scale": [0, 2, 4, 7, 9]}),
    );
    let mut tb = table(&[part()]).unwrap();
    let play = 0..8;
    for (i, d) in t.derive.iter().enumerate() {
        derive(&mut tb, d, &format!("take.derive[{i}]"), &play).unwrap();
    }
    // A gap stays a gap through every step.
    for f in ["sm", "d", "r", "twice"] {
        assert_eq!(tb.at(f, Some(1), 3), None, "{f}");
    }
    assert_eq!(tb.at("sm", Some(1), 4), Some(4.0)); // mean of 3 and 5: the gap is not a zero
    assert_eq!(tb.at("d", Some(1), 4), None); // its lag is the gap
    assert_eq!(tb.at("r", Some(0), 7), Some(1.0));
    assert_eq!(tb.at("n", None, 3), Some(1.0));
    assert_eq!(tb.at("twice", Some(0), 2), Some(1.2));
    // Voice a crosses 0.5 at steps 2 and 6 (4 apart); voice b at step 1 (from 1.0? no: at or
    // above 0.5 from the start, so never crosses).
    let up = &tb.events["up"];
    assert_eq!(
        up.iter().map(|e| (e.step, e.voice)).collect::<Vec<_>>(),
        vec![(2, Some(0)), (6, Some(0))]
    );
    assert_eq!(tb.at("ups", None, 2), Some(1.0));
    // A misspelt field names the path and lists the fields.
    let bad = take(
        json!([series(json!({"gate": "s.y"}))]),
        json!([]),
        json!({"root_midi": 48, "scale": [0]}),
    );
    let e = build(&bad).unwrap_err();
    assert_eq!(e.path, "take.tracks[0].emitter.gate");
    assert!(e.message.contains("s.x"));
}

#[test]
fn harmony_changes_move_every_pitched_track() {
    let h = json!({"root_midi": 48, "scale": [0, 2, 4, 5, 7, 9, 11],
                   "changes": {"field": "s.mode", "edges": [1.0, 2.0],
                               "modes": [{"id": "maj", "scale": [0, 2, 4, 5, 7, 9, 11]}, {"id": "min", "scale": [0, 2, 3, 5, 7, 8, 10]}, {"id": "down", "root_offset": -5, "scale": [0, 2, 4, 5, 7, 9, 11]}]}});
    let t = take(
        json!([series(json!({"degree": {"fixed": 2.0}}))]),
        json!([]),
        h,
    );
    let s = build(&t).unwrap();
    let at = |b: usize| {
        s.notes
            .iter()
            .find(|n| n.bar == b && n.voice == 0)
            .unwrap()
            .midi
    };
    assert_eq!(at(0), 52); // major third over C
    assert_eq!(at(2), 51); // minor mode: the third falls
    assert_eq!(at(4), 52); // empty field: mode 0
    assert_eq!(at(5), 47); // root down a fourth
}

#[test]
fn when_variants_walk_and_bright() {
    let t = take(
        json!([series(json!({
            "count": {"levels": {"field": "s.x", "edges": [0.5], "base": 1}},
            "walk_down_when": {"field": "s.x", "op": "<", "value": 0.7},
            "sub_steps": 4.0,
            "bright": {"bind": {"field": "s.x", "domain": [0.0, 1.0], "range": [0.2, 1.0]}},
            "variants": [{"id": "peak", "when": {"field": "s.x", "op": ">=", "value": 0.95}, "count": 1, "semitones": 12, "kind": "peak"}]
        }))]),
        json!([]),
        json!({"root_midi": 48, "scale": [0, 2, 4, 7, 9]}),
    );
    let mut t2 = t.clone();
    t2.tracks[0].when = Some(Predicate {
        field: "s.mode".into(),
        op: sg_core::take::Op::Ne,
        value: 2.0,
    });
    let s = build(&t).unwrap();
    let of = |s: &Score, b: usize| {
        s.notes
            .iter()
            .filter(|n| n.bar == b && n.voice == 0)
            .cloned()
            .collect::<Vec<_>>()
    };
    assert_eq!(of(&s, 0).len(), 1); // 0.1: one note
    let b2 = of(&s, 2); // 0.6: two notes, falling (below 0.7)
    assert_eq!(b2.len(), 2);
    assert!(b2[0].midi > b2[1].midi && (b2[1].t - b2[0].t - 0.25).abs() < 1e-12);
    let b3 = of(&s, 3); // 0.9: two notes rising
    assert!(b3[0].midi < b3[1].midi);
    let b7 = of(&s, 7); // 1.0: the variant, an octave up, its own kind
    assert_eq!((b7.len(), b7[0].midi, b7[0].kind.as_str()), (1, 60, "peak"));
    assert_eq!(b7[0].bright, Some(1.0));
    assert!((of(&s, 0)[0].bright.unwrap() - 0.28).abs() < 1e-12);
    // Track-level when: no notes where the mode is 2.
    let s2 = build(&t2).unwrap();
    assert!(s2.notes.iter().all(|n| n.bar != 5 && n.bar != 6));
    // Voice b's gap is a rest.
    assert!(s.notes.iter().all(|n| !(n.voice == 1 && n.bar == 3)));
}

#[test]
fn cap_pattern_events_hold_and_the_strip() {
    let pattern = json!({"id": "p", "kind": "drum", "emitter": {"type": "pattern", "gate": "s.x",
        "register": {"order": "listed", "spacing_degrees": 0}, "velocity": {"fixed": 0.6}, "hits": {"fixed": 3}, "grid": 8, "ring_slots": 0.5}});
    let events = json!({"id": "e", "kind": "bell", "emitter": {"type": "events", "table": "up",
        "velocity": {"bind": {"field": "value", "domain": [0.5, 1.0], "range": [0.3, 0.9]}}, "ring_seconds": 2.0}});
    let hold = json!({"id": "h", "kind": "drone", "emitter": {"type": "hold", "field": "s.mode", "midi": 36,
        "level": {"bind": {"field": "s.mode", "domain": [0.0, 2.0], "range": [0.1, 0.5]}},
        "variants": [{"id": "low", "when": {"field": "s.mode", "op": ">=", "value": 2.0}, "midi": 31}]}});
    let mut capped = series(json!({"count": {"fixed": 3}, "sub_steps": 3.0}));
    capped["id"] = json!("c");
    capped["cap"] = json!({"max_per_step": 2, "per_voice": true});
    let t = take(
        json!([pattern, events, hold, capped]),
        json!([{"op": "crossings", "id": "up", "of": "s.x", "above": 0.5}]),
        json!({"root_midi": 48, "scale": [0, 2, 4, 7, 9]}),
    );
    let s = build(&t).unwrap();
    let by = |tr: usize| {
        s.notes
            .iter()
            .filter(|n| n.track == Some(tr))
            .collect::<Vec<_>>()
    };
    // Pattern: 3 of 8 at 0, 3, 6 eighths, per voice per sounding step (15 voice-steps).
    let p0: Vec<f64> = by(0)
        .iter()
        .filter(|n| n.bar == 0 && n.voice == 0)
        .map(|n| n.t)
        .collect();
    assert_eq!(p0, vec![0.0, 0.375, 0.75]);
    assert_eq!(by(0).len(), 3 * 15);
    // Events: voice a crosses at steps 2 and 6, its velocity bound to the crossing value.
    let e = by(1);
    assert_eq!(e.len(), 2);
    assert!((e[0].vel - (0.3 + 0.6 * 0.2)).abs() < 1e-12 && e[0].t == 2.0);
    // Hold: one per step, silent where the field is empty, the variant's note at mode 2.
    assert_eq!(s.drone.len(), 8);
    assert_eq!((s.drone[4].level, s.drone[4].midi), (0.0, 36));
    assert_eq!(s.drone[5].midi, 31);
    // Cap: 3 notes a step become 2 per voice.
    assert!(by(3).iter().all(|n| {
        by(3)
            .iter()
            .filter(|m| m.bar == n.bar && m.voice == n.voice)
            .count()
            <= 2
    }));
    assert_eq!(
        s.tracks.iter().map(|x| x.events).collect::<Vec<_>>(),
        vec![45, 2, 8, 30]
    );
    assert_eq!(s.tracks[1].domain, "event_stream");
    // Solo one track: the rest fall silent; mute it: nothing at all from it.
    let mut solo = t.clone();
    solo.tracks[1].strip.solo = true;
    let s = build(&solo).unwrap();
    assert!(s.notes.iter().all(|n| n.track == Some(1)) && s.drone.is_empty());
    solo.tracks[1].strip.mute = true;
    assert!(build(&solo).unwrap().notes.is_empty());
    // Level is the fader: velocity stays the data's, the gain carries it; a spread pan puts the
    // west voice left.
    let mut lv = t.clone();
    lv.tracks[3].strip.level = 0.5;
    lv.tracks[3].strip.pan = Some(Pan::Spread(sg_core::take::Spread {
        order: Order::Lon,
        width: 0.8,
    }));
    let s = build(&lv).unwrap();
    let c: Vec<_> = s.notes.iter().filter(|n| n.track == Some(3)).collect();
    assert!(c.iter().all(|n| n.vel == 0.5 && n.gain == Some(0.5)));
    assert!(
        c.iter()
            .all(|n| n.pan == if n.voice == 0 { -0.8 } else { 0.8 })
    );
}

#[test]
fn euclid_spreads_hits() {
    assert_eq!(euclid(3, 8, 0), vec![0, 3, 6]);
    assert_eq!(euclid(3, 8, 2), vec![0, 2, 5]);
    assert_eq!(euclid(4, 4, 0), vec![0, 1, 2, 3]);
    assert!(euclid(0, 8, 0).is_empty());
}

#[test]
fn validation_refuses_what_cannot_be_played() {
    let ok = take(
        json!([series(json!({}))]),
        json!([]),
        json!({"root_midi": 48, "scale": [0, 2]}),
    );
    assert!(ok.validate().is_ok());
    let mut t = ok.clone();
    t.harmony.scale = vec![12];
    assert_eq!(t.validate().unwrap_err().path, "take.harmony.scale");
    let mut t = ok.clone();
    t.tracks.push(t.tracks[0].clone());
    assert_eq!(t.validate().unwrap_err().path, "take.tracks[1].id");
    let k: Result<Take, _> = serde_json::from_value(
        json!({"schema": "sg-take/1", "id": "t", "shapers": [], "clock": {"step_seconds": 1.0, "lead_in_seconds": 0.0},
        "harmony": {"root_midi": 48, "scale": [0]}, "tracks": [], "bars": {"values": "a", "coverage": "a"}, "tempo": 3}),
    );
    assert!(k.is_err(), "unknown keys refused");
    let mut t = ok.clone();
    t.tracks[0].emitter = Emitter::Kernel(sg_core::take::Kernel {
        kernel: "birds".into(),
        params: json!({}),
    });
    let e = t.validate().unwrap_err();
    assert_eq!(e.path, "take.tracks[0].emitter.kernel");
    assert!(e.message.contains("pillow_texture"));
}

#[test]
fn first_review_guards_hold() {
    let base = take(
        json!([series(json!({}))]),
        json!([]),
        json!({"root_midi": 48, "scale": [0, 2, 4, 7, 9]}),
    );
    // a huge degree is refused, and degree_midi saturates rather than wrapping.
    let mut t = base.clone();
    t.tracks[0].emitter = serde_json::from_value(json!({"type": "series", "gate": "s.x",
        "register": {"order": "listed", "spacing_degrees": 0}, "velocity": {"fixed": 0.5},
        "degree": {"fixed": 1e12}, "ring_slots": 1.0}))
    .unwrap();
    assert_eq!(
        t.validate().unwrap_err().path,
        "take.tracks[0].emitter.degree.fixed"
    );
    assert_eq!(degree_midi(48, &[0, 2, 4], usize::MAX), 127);
    // rotate at or past the grid is refused.
    let mut t = base.clone();
    t.tracks[0].emitter = serde_json::from_value(json!({"type": "pattern", "gate": "s.x",
        "register": {"order": "listed", "spacing_degrees": 0}, "velocity": {"fixed": 0.5},
        "hits": {"fixed": 2}, "grid": 8, "rotate": 8, "ring_slots": 1.0}))
    .unwrap();
    assert_eq!(
        t.validate().unwrap_err().path,
        "take.tracks[0].emitter.rotate"
    );
    // a voice field read where one value per step is needed names the path.
    let mut t = base.clone();
    t.tracks.push(
        serde_json::from_value(json!({"id": "h", "kind": "drone", "emitter": {"type": "hold",
        "field": "s.mode", "midi": 36, "level": {"bind": {"field": "s.x", "domain": [0.0, 1.0], "range": [0.0, 1.0]}}}}))
        .unwrap(),
    );
    let e = build(&t).unwrap_err();
    assert_eq!(e.path, "take.tracks[1].emitter.level.bind.field");
    assert!(e.message.contains("per voice"));
    // more notes than slots is refused; an untagged number is refused by name.
    let t = take(
        json!([series(json!({"count": {"fixed": 3}, "sub_steps": 2.0}))]),
        json!([]),
        json!({"root_midi": 48, "scale": [0]}),
    );
    assert_eq!(
        t.validate().unwrap_err().path,
        "take.tracks[0].emitter.count"
    );
    let bad: Result<Take, _> = serde_json::from_value({
        let mut v = serde_json::to_value(&base).unwrap();
        v["tracks"][0]["emitter"]["velocity"] = json!(0.5);
        v
    });
    assert!(bad.is_err());
    // an events track honours a fixed pan.
    let t = take(
        json!([{"id": "e", "kind": "bell", "strip": {"pan": {"fixed": -0.5}},
                "emitter": {"type": "events", "table": "up", "velocity": {"fixed": 0.4}, "ring_seconds": 1.0}}]),
        json!([{"op": "crossings", "id": "up", "of": "s.x", "above": 0.5}]),
        json!({"root_midi": 48, "scale": [0]}),
    );
    let s = build(&t).unwrap();
    assert!(!s.notes.is_empty() && s.notes.iter().all(|n| n.pan == -0.5));
    // ranking by elevation where a voice has none is an error, not a silent order.
    let mut p = part();
    p.voices[1].elevation_m = None;
    let t = take(
        json!([series(
            json!({"register": {"order": "elevation", "spacing_degrees": 2}})
        )]),
        json!([]),
        json!({"root_midi": 48, "scale": [0]}),
    );
    let e = compile(&t, vec![p]).unwrap_err();
    assert_eq!(e.path, "take.tracks[0].emitter.register.order");
    // a kernel's unknown parameter is named.
    let mut t = base.clone();
    t.tracks[0].emitter = Emitter::Kernel(sg_core::take::Kernel {
        kernel: "pillow_texture".into(),
        params: json!({"curve": "s.c", "pts": 4}),
    });
    t.tracks[0].strip.pan = None;
    assert_eq!(
        t.validate().unwrap_err().path,
        "take.tracks[0].emitter.params.pts"
    );
}

#[test]
fn cap_keeps_a_gap_equal_to_the_minimum() {
    // notes exactly min_gap apart survive despite float sums.
    let n = |t: f64| Note {
        t,
        dur: 0.1,
        midi: 60,
        vel: 0.5,
        pan: 0.0,
        voice: 0,
        bar: 0,
        kind: "k".into(),
        gain: None,
        attack: None,
        levels: None,
        track: Some(0),
        bright: None,
    };
    let cap: sg_core::take::Cap = serde_json::from_value(json!({"min_gap_seconds": 0.1})).unwrap();
    let kept = apply_cap(vec![n(0.0), n(0.1), n(0.1 + 0.1), n(0.3)], &cap);
    assert_eq!(kept.len(), 4);
}

#[test]
fn an_annual_shaper_lands_on_daily_steps() {
    // A fused take: years onto days, held through the water year or placed on one day.
    let days = |y: i32| {
        (0..4)
            .map(|i| ["-04-01", "-04-02", "-09-30", "-10-01"][i])
            .map(|md| format!("{y}{md}"))
            .collect::<Vec<_>>()
    };
    let mut daily = part();
    daily.labels = days(2024);
    daily.labels.extend(days(2025));
    let annual = Part {
        id: "snow".into(),
        plan_kind: "snow_course/1",
        labels: vec!["2024".into(), "2025".into(), "2026".into()],
        voices: vec![voice("c", -117.0, 1500.0)],
        voice_fields: BTreeMap::from([(
            "apr1".to_string(),
            vec![vec![Some(10.0), Some(20.0), Some(30.0)]],
        )]),
        step_fields: BTreeMap::new(),
        curves: BTreeMap::new(),
        ..part()
    };
    let a = |hold: bool, at: Option<&str>| sg_core::take::Align {
        hold,
        at: at.map(String::from),
        year_start_month: 10,
    };
    let fused = |al: sg_core::take::Align| {
        let tabs = vec![
            part_table(&daily, 0).unwrap(),
            part_table(&annual, 2).unwrap(),
        ];
        fuse(tabs, &[None, Some((&al, "snow"))]).unwrap()
    };
    let h = fused(a(true, None));
    let got: Vec<_> = (0..8).map(|i| h.at("snow.apr1", Some(2), i)).collect();
    // April to September 2024 is WY2024; 2024-10-01 starts WY2025; 2025-10-01 starts WY2026.
    assert_eq!(
        got,
        [10.0, 10.0, 10.0, 20.0, 20.0, 20.0, 20.0, 30.0]
            .map(Some)
            .to_vec()
    );
    let d = fused(a(false, Some("04-01")));
    let got: Vec<_> = (0..8).map(|i| d.at("snow.apr1", Some(2), i)).collect();
    assert_eq!(
        got,
        vec![Some(10.0), None, None, None, Some(20.0), None, None, None]
    );
    assert_eq!(h.voices.len(), 3);
}

#[test]
fn second_review_guards_hold() {
    let base = take(
        json!([series(json!({}))]),
        json!([]),
        json!({"root_midi": 48, "scale": [0, 2, 4, 7, 9]}),
    );
    // a level count whose base would overflow is refused, not wrapped.
    let mut t = base.clone();
    t.tracks[0].emitter = serde_json::from_value(json!({"type": "series", "gate": "s.x",
        "register": {"order": "listed", "spacing_degrees": 0}, "velocity": {"fixed": 0.5},
        "count": {"levels": {"field": "s.x", "edges": [0.5], "base": u32::MAX}}, "ring_slots": 1.0}))
    .unwrap();
    assert_eq!(
        t.validate().unwrap_err().path,
        "take.tracks[0].emitter.count"
    );
    // two held tracks come out in time order, so a transport can binary-search them.
    let mut t = base.clone();
    for id in ["h1", "h2"] {
        t.tracks.push(
            serde_json::from_value(
                json!({"id": id, "kind": "drone", "emitter": {"type": "hold",
            "field": "s.mode", "midi": 36, "level": {"fixed": 0.2}}}),
            )
            .unwrap(),
        );
    }
    let s = build(&t).unwrap();
    assert!(s.drone.len() > 2);
    assert!(s.drone.windows(2).all(|w| w[0].t <= w[1].t));
}

#[test]
fn layers_compile_to_their_steps_and_unload_their_tracks() {
    // a layer is a field through its steps; Rank and Slice per voice; gaps stay gaps.
    let mut tb = table(&[part()]).unwrap();
    let play = 0..8;
    let l: sg_core::take::Layer = serde_json::from_value(json!({"id": "lr", "of": "s.x",
        "steps": [{"op": "smooth", "window": 1}, {"op": "rank"}]}))
    .unwrap();
    for d in l.derives() {
        derive(&mut tb, &d, "t", &play).unwrap();
    }
    assert!(tb.fields.contains_key("lr__0") && tb.fields.contains_key("lr"));
    // Voice a: 0.1 is lowest (0), 1.0 highest (1); voice b keeps its gap.
    assert_eq!(tb.at("lr", Some(0), 0), Some(0.0));
    assert_eq!(tb.at("lr", Some(0), 7), Some(1.0));
    assert_eq!(tb.at("lr", Some(1), 3), None);
    let sl = sg_core::take::Derive::Slice {
        id: "top".into(),
        of: "s.x".into(),
        above: 0.75,
    };
    derive(&mut tb, &sl, "t", &play).unwrap();
    // Voice a sorted: .1 .2 .3 .4 .6 .8 .9 1.0; the 0.75 quantile (index 5) is 0.8.
    let kept: Vec<_> = (0..8)
        .filter(|i| tb.at("top", Some(0), *i).is_some())
        .collect();
    assert_eq!(kept, vec![3, 6, 7]);
    // Through a take: a layer read by a track sounds as the same derive step does.
    let with_layer = |loaded: bool| {
        let mut t = take(
            json!([series(
                json!({"velocity": {"bind": {"field": "lf", "domain": [0.0, 1.0], "range": [0.2, 0.9]}}})
            )]),
            json!([]),
            json!({"root_midi": 48, "scale": [0, 2, 4, 7, 9]}),
        );
        t.layers = vec![
            serde_json::from_value(json!({"id": "lf", "name": "Fit", "of": "s.x",
            "steps": [{"op": "fit"}], "loaded": loaded}))
            .unwrap(),
        ];
        t.tracks[0].layer = Some("lf".into());
        t
    };
    let plain = take(
        json!([series(
            json!({"velocity": {"bind": {"field": "lf", "domain": [0.0, 1.0], "range": [0.2, 0.9]}}})
        )]),
        json!([{"op": "rescale", "id": "lf", "of": "s.x"}]),
        json!({"root_midi": 48, "scale": [0, 2, 4, 7, 9]}),
    );
    plain.validate().unwrap();
    let a = build(&with_layer(true)).unwrap();
    assert_eq!(a.notes, build(&plain).unwrap().notes);
    assert!(!a.notes.is_empty());
    // Unloaded: the track is off the lay-down, and it stays in the take.
    let off = with_layer(false);
    assert!(build(&off).unwrap().notes.is_empty());
    assert_eq!(off.tracks.len(), 1);
    // with an unloaded track first, the next track's notes name their place in
    // score.tracks (0), not in take.tracks (1).
    let mut two = with_layer(false);
    let mut second = two.tracks[0].clone();
    second.id = "second".into();
    second.layer = None;
    second.emitter =
        serde_json::from_value(serde_json::to_value(&plain.tracks[0].emitter).unwrap()).unwrap();
    two.tracks.push(second);
    two.derive = plain.derive.clone();
    two.layers[0].id = "lf_unused".into();
    two.tracks[0].layer = Some("lf_unused".into());
    let s2 = build(&two).unwrap();
    assert_eq!(s2.tracks.len(), 1);
    assert!(!s2.notes.is_empty());
    assert!(
        s2.notes.iter().all(|n| n.track == Some(0)),
        "notes index score.tracks"
    );
    // A track naming no layer, or a slice past 1, is refused by path.
    let mut bad = with_layer(true);
    bad.tracks[0].layer = Some("nope".into());
    assert_eq!(bad.validate().unwrap_err().path, "take.tracks[0].layer");
    let mut bad = with_layer(true);
    bad.layers[0].steps = vec![sg_core::take::Step::Slice { above: 1.5 }];
    assert_eq!(
        bad.validate().unwrap_err().path,
        "take.layers[0].steps[0].above"
    );
}

#[test]
fn neon_studio_layer_and_rank_fixes_hold() {
    // Fit and Usual work on a step field, and give a step field.
    let mut tb = table(&[part()]).unwrap();
    let play = 0..8;
    let l: sg_core::take::Layer = serde_json::from_value(
        json!({"id": "m", "of": "s.mode", "steps": [{"op": "usual"}, {"op": "fit"}]}),
    )
    .unwrap();
    for d in l.derives() {
        derive(&mut tb, &d, "t", &play).unwrap();
    }
    assert!(matches!(tb.fields.get("m"), Some(Field::Step(_))));
    assert_eq!(tb.at("m", None, 7), Some(0.0));
    assert_eq!(tb.at("m", None, 5), Some(1.0));
    assert_eq!(tb.at("m", None, 4), None);
    // mid-rank, so a level stretch shares a place; no values ranked over gives a gap.
    let rk = |id: &str, of: &str, over: Over| sg_core::take::Derive::Rank {
        id: id.into(),
        of: of.into(),
        over,
    };
    derive(&mut tb, &rk("r", "s.mode", Over::All), "t", &play).unwrap();
    // mode sorted: 0 0 0 1 1 2 2 (7 values); the 2s share places 5 and 6: (5 + 6) / 2 / 6.
    assert_eq!(
        tb.at("r", None, 5),
        Some(((5.5f64 / 6.0) * 1e9).round() / 1e9)
    );
    assert_eq!(
        tb.at("r", None, 0),
        Some(((1.0f64 / 6.0) * 1e9).round() / 1e9)
    );
    derive(&mut tb, &rk("g", "s.mode", Over::Play), "t", &(4..5)).unwrap();
    assert_eq!(tb.at("g", None, 0), None, "a gap, not 0.5");
    // a derive id with a double underscore is refused; M4: a shaper's rank over play is refused.
    let mut t = take(
        json!([series(json!({}))]),
        json!([{"op": "affine", "id": "a__0", "of": "s.x", "mul": 1.0}]),
        json!({"root_midi": 48, "scale": [0, 2, 4, 7, 9]}),
    );
    assert_eq!(t.validate().unwrap_err().path, "take.derive[0].id");
    t.derive.clear();
    t.validate().unwrap();
}

#[test]
fn binding_levels_snap_to_evenly_spaced_steps() {
    // The Brewer's levels: 3 levels over 0..10 give 0, 5 or 10.
    let b: sg_core::take::Binding = serde_json::from_value(
        json!({"field": "f", "domain": [0.0, 1.0], "range": [0.0, 10.0], "levels": 3}),
    )
    .unwrap();
    let got: Vec<f64> = [0.0, 0.2, 0.3, 0.6, 0.8, 1.0]
        .iter()
        .map(|x| bind(&b, *x))
        .collect();
    assert_eq!(got, vec![0.0, 0.0, 5.0, 5.0, 10.0, 10.0]);
    let mut t = take(
        json!([series(
            json!({"velocity": {"bind": {"field": "s.x", "domain": [0.0, 1.0], "range": [0.2, 0.9], "levels": 13}}})
        )]),
        json!([]),
        json!({"root_midi": 48, "scale": [0, 2, 4, 7, 9]}),
    );
    assert!(t.validate().unwrap_err().path.ends_with("bind.levels"));
    t.tracks[0] = serde_json::from_value(series(json!({}))).unwrap();
    t.validate().unwrap();
}

#[test]
fn a_hold_with_no_field_is_a_bed_on_every_step() {
    // The Brewer's drone bed: a held tone on every step played, at a fixed level.
    let t = take(
        json!([series(json!({})), {"id": "bed", "kind": "drone",
            "emitter": {"type": "hold", "midi": 36, "level": {"fixed": 0.2}}}]),
        json!([]),
        json!({"root_midi": 48, "scale": [0, 2, 4, 7, 9]}),
    );
    t.validate().unwrap();
    let s = build(&t).unwrap();
    let bed: Vec<_> = s.drone.iter().filter(|d| d.track == Some(1)).collect();
    assert_eq!(bed.len(), 8);
    assert!(
        bed.iter()
            .all(|d| d.midi == 36 && (d.level - 0.2).abs() < 1e-12)
    );
}

#[test]
fn a_step_field_plays_as_one_centred_voice() {
    // `mode` has one value per step; as a gate it plays one voice, resting where
    // it has no value (step 4), and a voice field cannot be bound on such a track.
    let t = take(
        json!([series(
            json!({"gate": "s.mode", "degree": {"bind": {"field": "s.mode", "domain": [0.0, 2.0], "range": [0.0, 4.0], "flip": false, "round": true}}})
        )]),
        json!([]),
        json!({"root_midi": 48, "scale": [0, 2, 4, 7, 9]}),
    );
    let s = build(&t).unwrap();
    assert_eq!(s.notes.len(), 7);
    assert!(s.notes.iter().all(|n| n.voice == 0 && n.pan == 0.0));
    assert!(!s.notes.iter().any(|n| n.bar == 4));
    let bad = take(
        json!([series(
            json!({"gate": "s.mode", "velocity": {"bind": {"field": "s.x", "domain": [0.0, 1.0], "range": [0.0, 1.0], "flip": false, "round": false}}})
        )]),
        json!([]),
        json!({"root_midi": 48, "scale": [0, 2, 4, 7, 9]}),
    );
    assert!(build(&bad).is_err());
}

#[test]
fn carry_holds_a_repeated_note_instead_of_striking_it_again() {
    // mode is 0 0 1 1 _ 2 2 0, so with a tie the notes are 0 (two steps), 1 (two
    // steps), then after the rest 2 (two steps) and 0: four notes, the first held for two steps.
    let tr = |tie: bool| {
        take(
            json!([series(
                json!({"gate": "s.mode", "tie": tie, "degree": {"bind": {"field": "s.mode", "domain": [0.0, 2.0], "range": [0.0, 2.0], "flip": false, "round": true}}})
            )]),
            json!([]),
            json!({"root_midi": 48, "scale": [0, 2, 4, 7, 9]}),
        )
    };
    let struck = build(&tr(false)).unwrap();
    let held = build(&tr(true)).unwrap();
    assert_eq!(struck.notes.len(), 7);
    assert_eq!(held.notes.len(), 4);
    assert_eq!(held.notes[0].bar, 0);
    assert!(
        (held.notes[0].dur - 2.0).abs() < 1e-9,
        "{}",
        held.notes[0].dur
    );
    // Without `tie` in the file, the track is unchanged and is written without it.
    let back = serde_json::to_value(tr(false)).unwrap();
    assert!(back["tracks"][0]["emitter"].get("tie").is_none());
}

#[test]
fn follow_gives_a_carried_note_the_level_of_each_step_it_holds() {
    // Each voice keeps one pitch, and its velocity is its own x. Carried and following, voice a
    // holds one note for all eight steps, with a level point at each: x is 0.1 0.2 0.6 ...
    let tr = |tie: bool, glide: bool| {
        take(
            json!([series(
                json!({"tie": tie, "glide": glide, "degree": {"fixed": 0.0},
                "velocity": {"bind": {"field": "s.x", "domain": [0.0, 1.0], "range": [0.0, 1.0], "flip": false, "round": false}}})
            )]),
            json!([]),
            json!({"root_midi": 48, "scale": [0, 2, 4, 7, 9]}),
        )
    };
    let carried = build(&tr(true, false)).unwrap();
    let follows = build(&tr(true, true)).unwrap();
    assert_eq!(carried.notes.len(), follows.notes.len());
    assert!(carried.notes.iter().all(|n| n.levels.is_none()));
    let a: Vec<_> = follows.notes.iter().filter(|n| n.voice == 0).collect();
    assert_eq!(a.len(), 1, "voice a is one held note");
    let lv = a[0]
        .levels
        .as_ref()
        .expect("a held note carries its level path");
    let want = [0.1, 0.2, 0.6, 0.9, 0.4, 0.3, 0.8, 1.0];
    assert_eq!(lv.len(), want.len());
    for (k, ((t, v), w)) in lv.iter().zip(want).enumerate() {
        assert!((t - (a[0].t + k as f64)).abs() < 1e-9, "{lv:?}");
        assert!((v - w).abs() < 1e-12, "{lv:?}");
    }
    // Without glide the key is left out of the file.
    assert!(
        serde_json::to_value(tr(true, false)).unwrap()["tracks"][0]["emitter"]
            .get("glide")
            .is_none()
    );
    // Following needs Carry, and says so.
    let err = build(&tr(false, true)).unwrap_err().to_string();
    assert!(err.contains("glide") && err.contains("carried"), "{err}");
}

#[test]
fn a_curve_bends_the_binding_and_is_left_out_when_straight() {
    // Velocity from x over 0..1 with curve 0.5: each note's velocity is the square root of x.
    let tr = |curve: Option<f64>| {
        let mut b = json!({"field": "s.x", "domain": [0.0, 1.0], "range": [0.0, 1.0], "flip": false, "round": false});
        if let Some(c) = curve {
            b["curve"] = json!(c);
        }
        take(
            json!([series(
                json!({"degree": {"fixed": 0.0}, "velocity": {"bind": b}})
            )]),
            json!([]),
            json!({"root_midi": 48, "scale": [0, 2, 4, 7, 9]}),
        )
    };
    let x = [0.1, 0.2, 0.6, 0.9, 0.4, 0.3, 0.8, 1.0];
    let straight = build(&tr(None)).unwrap();
    let bent = build(&tr(Some(0.5))).unwrap();
    let a: Vec<f64> = straight
        .notes
        .iter()
        .filter(|n| n.voice == 0)
        .map(|n| n.vel)
        .collect();
    let b: Vec<f64> = bent
        .notes
        .iter()
        .filter(|n| n.voice == 0)
        .map(|n| n.vel)
        .collect();
    for k in 0..8 {
        assert!(
            (a[k] - x[k]).abs() < 1e-12 && (b[k] - x[k].sqrt()).abs() < 1e-9,
            "{a:?} {b:?}"
        );
    }
    assert!(
        serde_json::to_value(tr(None)).unwrap()["tracks"][0]["emitter"]["velocity"]["bind"]
            .get("curve")
            .is_none()
    );
    let err = build(&tr(Some(9.0))).unwrap_err().to_string();
    assert!(err.contains("curve"), "{err}");
}

#[test]
fn crowd_divides_each_voice_by_the_square_root_of_the_voices_sounding() {
    // x: voice a 0.1 0.2 0.6 0.9 0.4 0.3 0.8 1.0, voice b 1 2 3 _ 5 6 7 8. The range is 0.1 to 8;
    // above 0.05 the cut is 0.495, so b sounds at every step it has and a from step 2 (0.6) on,
    // but not at 0.4 or 0.3 (steps 4 and 5). Counted at each step: 1 1 2 1 1 1 2 2.
    let t = |exp: f64| {
        let mut t = take(
            json!([series(json!({}))]),
            json!([]),
            json!({"root_midi": 48, "scale": [0, 2, 4, 7, 9]}),
        );
        t.layers = serde_json::from_value(json!([{"id": "c", "name": "crowd", "of": "s.x", "steps": [{"op": "crowd", "above": 0.05, "exp": exp}]}])).unwrap();
        t
    };
    let (tb, _) = table_for(&t(0.5), &[part()]).unwrap();
    let Some(Field::Voice { data: tbl, .. }) = tb.fields.get("c") else {
        panic!("the crowd layer is a per-voice field")
    };
    let want_a = [
        0.1,
        0.2,
        0.6 / 2f64.sqrt(),
        0.9,
        0.4,
        0.3,
        0.8 / 2f64.sqrt(),
        1.0 / 2f64.sqrt(),
    ];
    let want_b = [
        1.0,
        2.0,
        3.0 / 2f64.sqrt(),
        f64::NAN,
        5.0,
        6.0,
        7.0 / 2f64.sqrt(),
        8.0 / 2f64.sqrt(),
    ];
    for k in 0..8 {
        assert!(
            (tbl[0][k].unwrap() - want_a[k]).abs() < 1e-8,
            "a {k}: {:?}",
            tbl[0]
        );
        match tbl[1][k] {
            Some(v) => assert!((v - want_b[k]).abs() < 1e-8, "b {k}: {:?}", tbl[1]),
            None => assert!(want_b[k].is_nan()),
        }
    }
    let err = build(&t(3.0)).unwrap_err().to_string();
    assert!(err.contains("exp"), "{err}");
}

#[test]
fn swell_sets_each_notes_rise_and_is_left_out_at_zero() {
    // attack is the share of the note's length its rise takes.
    let tr = |attack: f64| {
        take(
            json!([series(json!({"attack": attack, "ring_slots": 2.0}))]),
            json!([]),
            json!({"root_midi": 48, "scale": [0, 2, 4, 7, 9]}),
        )
    };
    let struck = build(&tr(0.0)).unwrap();
    let swell = build(&tr(0.5)).unwrap();
    assert_eq!(struck.notes.len(), swell.notes.len());
    assert!(struck.notes.iter().all(|n| n.attack.is_none()));
    assert!(
        swell
            .notes
            .iter()
            .all(|n| (n.attack.unwrap() - 1.0).abs() < 1e-9)
    );
    assert!(
        serde_json::to_value(tr(0.0)).unwrap()["tracks"][0]["emitter"]
            .get("attack")
            .is_none()
    );
    let mut bad = tr(0.95);
    assert!(build(&bad).is_err());
    bad = tr(0.5);
    bad.tracks[0].color = Some(6);
    assert!(build(&bad).unwrap_err().to_string().contains("color"));
}

#[test]
fn a_texture_with_a_degree_holds_that_scale_note() {
    let mut p = part();
    p.curves.insert(
        "env".into(),
        (0..8)
            .map(|i| (i != 4).then(|| vec![0.0, 0.5, 1.0]))
            .collect(),
    );
    let tr = |params: Value| {
        take(
            json!([{"id": "tx", "kind": "texture", "emitter": {"type": "kernel", "kernel": "pillow_texture", "params": params}}]),
            json!([]),
            json!({"root_midi": 48, "scale": [0, 2, 4, 7, 9]}),
        )
    };
    let noise = compile(&tr(json!({"curve": "s.env"})), vec![p.clone()]).unwrap();
    assert_eq!(noise.texture.len(), 7);
    assert!(noise.texture.iter().all(|x| x.midi.is_none()));
    let held = compile(&tr(json!({"curve": "s.env", "degree": 2})), vec![p.clone()]).unwrap();
    assert!(
        held.texture.iter().all(|x| x.midi == Some(52)),
        "{:?}",
        held.texture[0].midi
    );
    assert!(compile(&tr(json!({"curve": "s.env", "degree": 49})), vec![p]).is_err());
}

#[test]
fn map_layers_are_checked_and_optional() {
    let mut t = take(
        json!([series(json!({}))]),
        json!([]),
        json!({"root_midi": 48, "scale": [0, 2, 4, 7, 9]}),
    );
    assert!(serde_json::to_value(&t).unwrap().get("map").is_none());
    t.map = Some(serde_json::from_value(json!({"layers": [{"id": "a", "lit_by": "n", "shape": "diamond", "color": 2}, {"id": "b", "size": "fixed", "radius": 5.0}]})).unwrap());
    let a = build(&t).unwrap();
    t.map = None;
    assert_eq!(
        serde_json::to_value(&a.notes).unwrap(),
        serde_json::to_value(&build(&t).unwrap().notes).unwrap()
    );
    for bad in [
        json!({"layers": [{"id": "a", "lit_by": "nope"}]}),
        json!({"layers": [{"id": "a", "radius": 1.0}]}),
        json!({"layers": [{"id": "a"}, {"id": "a"}]}),
    ] {
        t.map = Some(serde_json::from_value(bad).unwrap());
        assert!(build(&t).is_err());
    }
}

#[test]
fn a_progression_moves_pitched_tracks_and_following_drones() {
    // blocks from d2 (up a fourth) and d5 (up a fifth, a triad); a bed drone follows.
    let h = json!({"root_midi": 48, "scale": [0, 2, 4, 7, 9], "progression": [
        {"id": "c1", "from": "d2", "root_offset": 5},
        {"id": "c2", "from": "d5", "root_offset": 7, "scale": [0, 4, 7]}]});
    let tracks = json!([series(json!({"degree": {"fixed": 0.0}})),
        {"id": "bed", "kind": "drone", "emitter": {"type": "hold", "midi": 36, "level": {"fixed": 0.2}, "follow": true}},
        {"id": "still", "kind": "drone", "emitter": {"type": "hold", "midi": 36, "level": {"fixed": 0.2}}}]);
    let s = build(&take(tracks.clone(), json!([]), h)).unwrap();
    let roots: Vec<u8> = (0..8)
        .map(|b| {
            s.notes
                .iter()
                .find(|n| n.bar == b && n.voice == 0)
                .map(|n| n.midi)
                .unwrap_or(0)
        })
        .collect();
    assert_eq!(&roots[..2], &[48, 48]);
    assert_eq!(roots[2], 53);
    assert_eq!(roots[5], 55);
    let bed: Vec<u8> = s
        .drone
        .iter()
        .filter(|d| d.track == Some(1))
        .map(|d| d.midi)
        .collect();
    assert_eq!(bed, vec![36, 36, 41, 41, 41, 43, 43, 43]);
    assert!(
        s.drone
            .iter()
            .filter(|d| d.track == Some(2))
            .all(|d| d.midi == 36)
    );
    // No progression: the score equals the plain take's; a bad label or order is refused.
    let plain = build(&take(
        tracks.clone(),
        json!([]),
        json!({"root_midi": 48, "scale": [0, 2, 4, 7, 9]}),
    ))
    .unwrap();
    let empty = build(&take(
        tracks.clone(),
        json!([]),
        json!({"root_midi": 48, "scale": [0, 2, 4, 7, 9], "progression": []}),
    ))
    .unwrap();
    assert_eq!(
        serde_json::to_value(&plain.notes).unwrap(),
        serde_json::to_value(&empty.notes).unwrap()
    );
    for bad in [
        json!([{"id": "c", "from": "nope"}]),
        json!([{"id": "a", "from": "d4"}, {"id": "b", "from": "d2"}]),
        json!([{"id": "a", "from": "d2", "root_offset": 12}]),
    ] {
        assert!(
            build(&take(
                tracks.clone(),
                json!([]),
                json!({"root_midi": 48, "scale": [0, 2, 4, 7, 9], "progression": bad})
            ))
            .is_err()
        );
    }
    let both = json!({"root_midi": 48, "scale": [0, 2, 4, 7, 9], "progression": [{"id": "c", "from": "d2"}],
        "changes": {"field": "s.mode", "edges": [1.0], "modes": [{"id": "a", "scale": [0, 7]}, {"id": "b", "scale": [0, 7]}]}});
    assert!(build(&take(tracks, json!([]), both)).is_err());
}

#[test]
fn regions_play_a_track_only_inside_them_with_their_own_harmony() {
    // regions d1..d2 (muted d1 only? no: plain) and d5..d6 (a fifth up, its own scale,
    // half level); the track is silent elsewhere. Another track is untouched.
    let base = |regions: Value| {
        take(
            json!([
                {"id": "n", "kind": "flow", "regions": regions, "emitter": {"type": "series", "gate": "s.x", "register": {"order": "listed", "spacing_degrees": 0}, "velocity": {"fixed": 0.5}, "ring_slots": 1.0, "degree": {"fixed": 0.0}}},
                {"id": "o", "kind": "flow", "emitter": {"type": "series", "gate": "s.x", "register": {"order": "listed", "spacing_degrees": 0}, "velocity": {"fixed": 0.5}, "ring_slots": 1.0, "degree": {"fixed": 0.0}}}
            ]),
            json!([]),
            json!({"root_midi": 48, "scale": [0, 2, 4, 7, 9]}),
        )
    };
    let whole = build(&base(json!([]))).unwrap();
    let r = build(&base(json!([
        {"id": "a", "from": "d1", "to": "d2"},
        {"id": "b", "from": "d5", "to": "d6", "level": 0.5, "kind": "bell", "harmony": {"root_offset": 7, "scale": [0, 3, 7]}}
    ]))).unwrap();
    let mine: Vec<_> = r.notes.iter().filter(|n| n.track == Some(0)).collect();
    assert!(
        mine.iter().all(|n| [1, 2, 5, 6].contains(&n.bar)),
        "{:?}",
        mine.iter().map(|n| n.bar).collect::<Vec<_>>()
    );
    assert!(
        mine.iter()
            .filter(|n| n.bar >= 5)
            .all(|n| n.midi == 55 && n.kind == "bell" && n.gain == Some(0.5))
    );
    assert!(
        mine.iter()
            .filter(|n| n.bar < 5)
            .all(|n| n.midi == 48 && n.kind == "flow" && n.gain.is_none())
    );
    let other = |s: &Score| {
        serde_json::to_value(
            s.notes
                .iter()
                .filter(|n| n.track == Some(1))
                .collect::<Vec<_>>(),
        )
        .unwrap()
    };
    assert_eq!(other(&whole), other(&r));
    // A muted region silences its span; a texture-only override, overlap or reversed span is refused.
    let m = build(&base(
        json!([{"id": "a", "from": "d1", "to": "d2", "mute": true}]),
    ))
    .unwrap();
    assert!(m.notes.iter().all(|n| n.track != Some(0)));
    for bad in [
        json!([{"id": "a", "from": "d3", "to": "d1"}]),
        json!([{"id": "a", "from": "d1", "to": "d4"}, {"id": "b", "from": "d3", "to": "d5"}]),
        json!([{"id": "a", "from": "zz", "to": "d1"}]),
    ] {
        assert!(build(&base(bad)).is_err());
    }
    // Without regions the file is unchanged.
    assert!(
        serde_json::to_value(base(json!([]))).unwrap()["tracks"][0]
            .get("regions")
            .is_none()
    );
}

#[test]
fn a_region_level_scales_a_texture_span() {
    // a kernel track's region level reaches its envelope.
    let mut p = part();
    p.curves.insert(
        "env".into(),
        (0..8).map(|_| Some(vec![0.2, 0.6, 1.0])).collect(),
    );
    let tr = |regions: Value| {
        take(
            json!([{"id": "tx", "kind": "texture", "regions": regions, "emitter": {"type": "kernel", "kernel": "pillow_texture", "params": {"curve": "s.env"}}}]),
            json!([]),
            json!({"root_midi": 48, "scale": [0, 2, 4, 7, 9]}),
        )
    };
    let full = compile(
        &tr(json!([{"id": "a", "from": "d1", "to": "d3"}])),
        vec![p.clone()],
    )
    .unwrap();
    let half = compile(
        &tr(json!([{"id": "a", "from": "d1", "to": "d3", "level": 0.5}])),
        vec![p],
    )
    .unwrap();
    assert_eq!(full.texture.len(), 3);
    assert_eq!(full.texture.len(), half.texture.len());
    for (a, b) in full.texture.iter().zip(&half.texture) {
        for (x, y) in a.env.iter().zip(&b.env) {
            assert!((x.unwrap() * 0.5 - y.unwrap()).abs() < 1e-9);
        }
    }
}

fn drums_take(em: Value) -> Take {
    take(
        json!([{"id": "dr", "kind": "kit", "emitter": em}]),
        json!([]),
        json!({"root_midi": 48, "scale": [0, 2, 4, 7, 9]}),
    )
}

#[test]
fn drums_repeat_on_the_clock() {
    // a 4-cell pattern over 8 steps, one cell a step: the kick on cells 0 and 2 sounds at
    // steps 0, 2, 4, 6; the accented snare at 1 and 5.
    let s = build(&drums_take(json!({"type": "drums", "length": 4, "rows": [
        {"id": "k", "drum": "kick", "steps": "x.x."},
        {"id": "s", "drum": "snare", "steps": ".X.."}
    ]})))
    .unwrap();
    let bars = |row: &str| {
        s.hits
            .iter()
            .filter(|h| h.row == row)
            .map(|h| h.bar)
            .collect::<Vec<_>>()
    };
    assert_eq!(bars("k"), vec![0, 2, 4, 6]);
    assert_eq!(bars("s"), vec![1, 5]);
    // The accent mark adds 6 dB to the -6 dB default: 0 dB, amp 1.
    assert!(
        s.hits
            .iter()
            .filter(|h| h.row == "s")
            .all(|h| (h.amp - 1.0).abs() < 1e-9)
    );
    assert!(s.hits.windows(2).all(|w| w[0].t <= w[1].t));
}

#[test]
fn drums_cell_rates() {
    let n = |cell: Value| {
        build(&drums_take(json!({"type": "drums", "length": 4, "cell": cell, "rows": [{"id": "h", "drum": "hat", "steps": "xxxx"}]}))).unwrap().hits
    };
    assert_eq!(n(json!({"steps": 1})).len(), 8);
    assert_eq!(n(json!({"steps": 2})).len(), 4);
    let two = n(json!({"per_step": 2}));
    assert_eq!(two.len(), 16);
    assert!(two[1].t > two[0].t && two[1].bar == two[0].bar);
}

#[test]
fn drums_chance_is_seeded() {
    let em = |seed: u32, chance: f64, steps: &str| json!({"type": "drums", "length": 8, "seed": seed, "chance": {"fixed": chance}, "rows": [{"id": "h", "drum": "hat", "steps": steps}]});
    let a = build(&drums_take(em(3, 0.5, "xxxxxxxx"))).unwrap().hits;
    let b = build(&drums_take(em(3, 0.5, "xxxxxxxx"))).unwrap().hits;
    let c = build(&drums_take(em(4, 0.5, "xxxxxxxx"))).unwrap().hits;
    assert_eq!(
        serde_json::to_value(&a).unwrap(),
        serde_json::to_value(&b).unwrap()
    );
    assert_ne!(
        a.iter().map(|h| h.bar).collect::<Vec<_>>(),
        c.iter().map(|h| h.bar).collect::<Vec<_>>()
    );
    assert_eq!(
        build(&drums_take(em(3, 1.0, "xxxxxxxx")))
            .unwrap()
            .hits
            .len(),
        8
    );
    // Chance 0 drops every plain hit; accents hold.
    assert_eq!(
        build(&drums_take(em(3, 0.0, "XxXxXxXx")))
            .unwrap()
            .hits
            .len(),
        4
    );
}

#[test]
fn drums_refuse_a_voiced_field_and_a_pan() {
    let mut t = drums_take(
        json!({"type": "drums", "length": 1, "rows": [{"id": "k", "drum": "kick", "steps": "x"}],
        "accent": {"bind": {"field": "s.x", "domain": [0, 10], "range": [-18, 0], "levels": 4}}}),
    );
    let s = build(&t);
    // A voiced field is refused with its path.
    let e = s.unwrap_err().to_string();
    assert!(e.contains("accent"), "{e}");
    t.tracks[0].strip.pan = Some(sg_core::take::Pan::Fixed(0.2));
    assert!(build(&t).unwrap_err().to_string().contains("pan"));
}

#[test]
fn drums_defaults_are_left_out() {
    let t = drums_take(
        json!({"type": "drums", "rows": [{"id": "k", "drum": "kick", "steps": "x..............."}]}),
    );
    let v = serde_json::to_value(&t).unwrap()["tracks"][0]["emitter"].clone();
    for k in [
        "length", "cell", "accent", "decay", "chance", "tuning", "seed",
    ] {
        assert!(v.get(k).is_none(), "{k} written at its default");
    }
    assert!(v["rows"][0].get("level_db").is_none() && v["rows"][0].get("mute").is_none());
}

#[test]
fn drums_refuse() {
    let row = |steps: &str| json!({"id": "k", "drum": "kick", "steps": steps});
    for (em, word) in [
        (
            json!({"type": "drums", "length": 4, "rows": [row("x.?.")]}),
            "steps",
        ),
        (
            json!({"type": "drums", "length": 4, "rows": [row("x.")]}),
            "steps",
        ),
        (
            json!({"type": "drums", "length": 1, "rows": (0..9).map(|i| json!({"id": format!("r{i}"), "drum": "hat", "steps": "x"})).collect::<Vec<_>>()}),
            "rows",
        ),
        (
            json!({"type": "drums", "length": 0, "rows": [row("")]}),
            "length",
        ),
        (
            json!({"type": "drums", "length": 1, "rows": [row("x")], "chance": {"fixed": 2.0}}),
            "chance",
        ),
    ] {
        let e = build(&drums_take(em)).unwrap_err().to_string();
        assert!(e.contains(word), "{word}: {e}");
    }
}

#[test]
fn window_returns_hits() {
    let s = build(&drums_take(
        json!({"type": "drums", "length": 2, "rows": [{"id": "k", "drum": "kick", "steps": "x."}]}),
    ))
    .unwrap();
    let w = crate::transport::events_between(&s, 0.0, s.duration);
    assert_eq!(w.hits.len(), s.hits.len());
    assert!(!s.hits.is_empty());
}

fn bed(sway: Value) -> Take {
    let mut h = json!({"type": "hold", "midi": 38, "level": {"fixed": 0.5}});
    if !sway.is_null() {
        h["sway"] = sway;
    }
    take(
        json!([{"id": "bed", "kind": "drone", "emitter": h}]),
        json!([]),
        json!({"root_midi": 48, "scale": [0, 2, 4, 7, 9]}),
    )
}

#[test]
fn hold_sway_reaches_the_score() {
    let s = build(&bed(json!({"steps": 4, "depth": 0.5}))).unwrap();
    let w = s.drone[0].sway.unwrap();
    assert!((w[1] - 0.5).abs() < 1e-12 && w[0] > 0.0);
    assert!(
        s.drone.iter().all(|d| d.sway == s.drone[0].sway),
        "one phase origin for every bar"
    );
    assert!(
        build(&bed(Value::Null))
            .unwrap()
            .drone
            .iter()
            .all(|d| d.sway.is_none())
    );
    assert!(
        serde_json::to_value(bed(Value::Null)).unwrap()["tracks"][0]["emitter"]
            .get("sway")
            .is_none()
    );
}

#[test]
fn hold_sway_refuses_out_of_range() {
    for (w, word) in [
        (json!({"steps": 1, "depth": 0.5}), "steps"),
        (json!({"steps": 8, "depth": 1.5}), "depth"),
        (json!({"steps": 8}), "depth"),
    ] {
        let e = serde_json::from_value::<Take>(serde_json::to_value(bed(Value::Null)).unwrap())
            .ok()
            .map(|mut t| {
                if let sg_core::take::Emitter::Hold(h) = &mut t.tracks[0].emitter {
                    h.sway = serde_json::from_value(w.clone()).ok();
                }
                t
            });
        let t = e.unwrap();
        // A sway with a missing key does not parse; an out-of-range one is refused by name.
        if let sg_core::take::Emitter::Hold(h) = &t.tracks[0].emitter
            && h.sway.is_some()
        {
            let err = build(&t).unwrap_err().to_string();
            assert!(err.contains(word), "{word}: {err}");
        }
    }
}

fn measured(tracks: Value, k: Option<u32>, play: Option<[&str; 2]>) -> Take {
    let mut t = take(
        tracks,
        json!([]),
        json!({"root_midi": 48, "scale": [0, 2, 4, 7, 9]}),
    );
    t.clock.measure_steps = k;
    t.clock.play = play.map(|p| p.map(String::from));
    t.clock.lead_in_seconds = 0.5;
    t
}

#[test]
fn a_measure_lays_its_slots_over_several_steps() {
    // Eight steps in measures of three: two whole measures and one of two steps. Eight slots a
    // measure, each 3/8 s; voice b has a gap at step 3.
    let tr = json!([
        series(json!({"count": {"fixed": 8}, "sub_steps": 8.0})),
        json!({"id": "p", "kind": "drum", "emitter": {"type": "pattern", "gate": "s.x", "grid": 8, "ring_slots": 0.5,
            "register": {"order": "listed", "spacing_degrees": 0}, "velocity": {"fixed": 0.6}, "hits": {"fixed": 8}}})
    ]);
    let s = build(&measured(tr.clone(), Some(3), None)).unwrap();
    for track in 0..2 {
        let v = |voice: usize| -> Vec<(f64, usize)> {
            let mut x: Vec<_> = s
                .notes
                .iter()
                .filter(|n| n.track == Some(track) && n.voice == voice)
                .map(|n| (n.t, n.bar))
                .collect();
            x.sort_by(|a, b| a.0.total_cmp(&b.0));
            x
        };
        // The short last measure keeps the slots whose steps exist: 0 to 5.
        let a = v(0);
        assert_eq!(a.len(), 8 + 8 + 6);
        for (i, (t, bar)) in a.iter().enumerate() {
            let (g, j) = (i / 8, i % 8);
            assert!((t - (0.5 + g as f64 * 3.0 + j as f64 * 0.375)).abs() < 1e-9);
            assert_eq!(*bar, g * 3 + [0, 0, 0, 1, 1, 1, 2, 2][j]);
        }
        // A missing day rests its own slots and no others.
        let b = v(1);
        assert_eq!(b.len(), a.len() - 3);
        assert!(b.iter().all(|(_, bar)| *bar != 3));
    }
    // A window from mid-measure: the same slots, moved, and only those inside it.
    let w = build(&measured(tr, Some(3), Some(["d1", "d4"]))).unwrap();
    let key = |x: &Score, back: f64, off: usize| -> Vec<(i64, usize, usize, u8)> {
        x.notes
            .iter()
            .filter(|n| (1..=4).contains(&(n.bar + off)))
            .map(|n| {
                let us = ((n.t - back) * 1e6).round() as i64;
                (us, n.bar + off, n.voice, n.midi)
            })
            .collect()
    };
    let (mut want, mut got) = (key(&s, 1.0, 0), key(&w, 0.0, 1));
    want.sort();
    got.sort();
    assert_eq!(got, want);
    assert_eq!(got.len(), w.notes.len());
}

#[test]
fn carry_and_regions_work_across_measures() {
    let held = json!({"tie": true, "degree": {"fixed": 0.0}, "stagger": 0.0, "sub_steps": 1.0});
    let one = |tr: Value| {
        let s = build(&measured(json!([tr]), Some(2), None)).unwrap();
        let mut a: Vec<_> = s.notes.into_iter().filter(|n| n.voice == 0).collect();
        a.sort_by(|x, y| x.t.total_cmp(&y.t));
        a
    };
    let a = one(series(held.clone()));
    assert_eq!(a.len(), 1);
    assert!((a[0].dur - 8.0).abs() < 1e-9, "{a:?}");
    // A region edge inside a measure cuts its figure there.
    let mut cut = series(json!({"count": {"fixed": 2}, "sub_steps": 2.0}));
    cut["regions"] = json!([{"id": "r", "from": "d0", "to": "d4"}]);
    let bars: Vec<_> = one(cut).iter().map(|n| n.bar).collect();
    assert_eq!(bars, vec![0, 1, 2, 3, 4]);
}

#[test]
fn the_measure_key_is_optional_and_checked() {
    let t = measured(json!([series(json!({}))]), None, None);
    let j = serde_json::to_value(&t).unwrap();
    assert!(j["clock"].get("measure_steps").is_none());
    let mut n = j.clone();
    n["clock"]["measure_steps"] = Value::Null;
    assert_eq!(serde_json::from_value::<Take>(n).unwrap(), t);
    for (k, step, word) in [
        (1, 1.0, "leave it out"),
        (65, 1.0, "2 to 64"),
        (64, 4.0, "240"),
    ] {
        let mut t = measured(json!([series(json!({}))]), Some(k), None);
        t.clock.step_seconds = step;
        let e = build(&t).unwrap_err().to_string();
        assert!(e.contains("measure_steps") && e.contains(word), "{e}");
    }
}

#[test]
fn a_measure_statistic_is_held_and_keeps_its_gaps() {
    // x: voice a 0.1 0.2 0.6 | 0.9 0.4 0.3 | 0.8 1.0; voice b 1 2 3 | _ 5 6 | 7 8.
    let t = |min: Option<u32>, play: Option<[&str; 2]>, stat: &str| {
        let mut t = measured(json!([series(json!({}))]), Some(3), play);
        let mut d = json!({"op": "measure", "id": "m", "of": "s.x", "stat": stat});
        if let Some(n) = min {
            d["min_count"] = json!(n);
        }
        t.derive = serde_json::from_value(json!([d])).unwrap();
        t
    };
    let rows = |t: &Take| match table_for(t, &[part()]).unwrap().0.fields["m"].clone() {
        Field::Voice { data, .. } => data,
        Field::Step(_) => panic!("keeps the voice shape"),
    };
    let close = |a: &[Option<f64>], b: [Option<f64>; 8]| {
        assert_eq!(a.len(), 8);
        for (x, y) in a.iter().zip(b) {
            assert_eq!(x.is_some(), y.is_some(), "{a:?}");
            assert!((x.unwrap_or(0.0) - y.unwrap_or(0.0)).abs() < 1e-12, "{a:?}");
        }
    };
    let held = |x: [Option<f64>; 3]| [x[0], x[0], x[0], x[1], x[1], x[1], x[2], x[2]];
    let m = rows(&t(None, None, "mean"));
    close(&m[0], held([Some(0.3), Some(1.6 / 3.0), Some(0.9)]));
    close(&m[1], held([Some(2.0), None, Some(7.5)]));
    let one = rows(&t(Some(1), None, "mean"));
    close(&one[1], held([Some(2.0), Some(5.5), Some(7.5)]));
    // Asking for more than the short last measure holds leaves it empty.
    let three = rows(&t(Some(3), None, "max"));
    close(&three[0], held([Some(0.6), Some(0.9), None]));
    // A play window moves no measure and no value.
    assert_eq!(rows(&t(None, Some(["d1", "d4"]), "mean")), m);
    // A take with no measures refuses it, and so does a shaper's own derive.
    let mut none = t(None, None, "mean");
    none.clock.measure_steps = None;
    let e = build(&none).unwrap_err().to_string();
    assert!(e.contains("measure_steps"), "{e}");
    let mut own = serde_json::to_value(t(None, None, "mean")).unwrap();
    own["shapers"][0]["derive"] = json!([{"op": "measure", "id": "m", "of": "x", "stat": "mean"}]);
    own["derive"] = json!([]);
    let e = build(&serde_json::from_value(own).unwrap())
        .unwrap_err()
        .to_string();
    assert!(e.contains("before the clock"), "{e}");
    let e = build(&t(Some(0), None, "mean")).unwrap_err().to_string();
    assert!(e.contains("min_count"), "{e}");
}

#[test]
fn a_window_can_give_its_highest_or_lowest_and_keeps_gaps() {
    let f = |stat: Option<&str>| {
        let mut d = json!({"op": "smooth", "id": "w", "of": "s.x", "window": 3, "centred": true});
        if let Some(s) = stat {
            d["stat"] = json!(s);
        }
        let t = take(
            json!([series(json!({}))]),
            json!([d]),
            json!({"root_midi": 48, "scale": [0]}),
        );
        build(&t).map(|_| table_for(&t, &[part()]).unwrap().0.fields["w"].clone())
    };
    let Field::Voice { data: hi, .. } = f(Some("max")).unwrap() else {
        panic!()
    };
    let Field::Voice { data: lo, .. } = f(Some("min")).unwrap() else {
        panic!()
    };
    let some = |v: [f64; 8]| v.map(Some).to_vec();
    assert_eq!(hi[0], some([0.2, 0.6, 0.9, 0.9, 0.9, 0.8, 1.0, 1.0]));
    assert_eq!(lo[0], some([0.1, 0.1, 0.2, 0.4, 0.3, 0.3, 0.3, 0.8]));
    // The gap stays a gap, and its neighbours use what is there.
    assert_eq!(hi[1][2..5], [Some(3.0), None, Some(6.0)]);
    assert_eq!(f(None).unwrap(), f(Some("mean")).unwrap());
    let e = f(Some("count")).unwrap_err().to_string();
    assert!(e.contains("stat"), "{e}");
}

#[test]
fn a_layer_can_hold_one_value_a_measure() {
    let mut t = measured(
        json!([series(json!({"velocity": {"fixed": 0.5}}))]),
        Some(3),
        None,
    );
    t.layers = serde_json::from_value(
        json!([{"id": "l", "of": "s.x", "steps": [{"op": "measure", "stat": "max"}]}]),
    )
    .unwrap();
    let Field::Voice { data, .. } = table_for(&t, &[part()]).unwrap().0.fields["l"].clone() else {
        panic!()
    };
    assert_eq!(data[0][..4], [Some(0.6), Some(0.6), Some(0.6), Some(0.9)]);
    assert_eq!(data[1][3], None);
    assert_eq!(measure_place(&t, &[part()]).unwrap(), Some((3, 0)));
    t.clock.play = Some(["d4".into(), "d7".into()]);
    assert_eq!(measure_place(&t, &[part()]).unwrap(), Some((3, 4)));
    t.clock.measure_steps = None;
    assert_eq!(measure_place(&t, &[part()]).unwrap(), None);
    let e = build(&t).unwrap_err().to_string();
    assert!(e.contains("measure_steps"), "{e}");
}

#[test]
fn a_sum_adds_two_fields_and_keeps_their_gaps() {
    // x: voice b has a gap at step 3; mode (a step field) has a gap at step 4.
    let t = |d: Value| {
        take(
            json!([series(json!({}))]),
            json!([d]),
            json!({"root_midi": 48, "scale": [0]}),
        )
    };
    let f = |d: Value| table_for(&t(d), &[part()]).unwrap().0.fields["z"].clone();
    let Field::Voice { data, .. } =
        f(json!({"op": "sum", "id": "z", "of": "s.x", "to": "s.mode", "mul": 0.5}))
    else {
        panic!("the shape is of's")
    };
    assert_eq!(data[0][2], Some(0.6 + 0.5));
    assert_eq!((data[0][4], data[1][3], data[1][4]), (None, None, None));
    let Field::Step(d) = f(json!({"op": "sum", "id": "z", "of": "s.mode", "to": "s.mode"})) else {
        panic!()
    };
    assert_eq!((d[2], d[4], d[5]), (Some(2.0), None, Some(4.0)));
    // A step field cannot take a value per voice, and mul left out stays out of the file.
    let wide = t(json!({"op": "sum", "id": "z", "of": "s.mode", "to": "s.x"}));
    assert!(build(&wide).is_err());
    let plain = t(json!({"op": "sum", "id": "z", "of": "s.x", "to": "s.x"}));
    assert!(
        serde_json::to_value(&plain).unwrap()["derive"][0]
            .get("mul")
            .is_none()
    );
}
