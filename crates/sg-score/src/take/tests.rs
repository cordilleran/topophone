//! Tier 1 on a small invented table: derive steps, harmony changes, `when`, `cap`, `bright`,
//! the four emitters and the strip. Values are invented.
use super::*;
use serde_json::json;

fn voice(id: &str, lon: f64, elev: f64) -> VoiceInfo {
    VoiceInfo {
        id: id.into(),
        name: id.into(),
        lon: Some(lon),
        lat: Some(49.0),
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
        "schema": "sg-take/4", "id": "t", "shapers": [{"kind": "daily_series", "id": "s", "source": "src", "variable": "x", "gauges": ["a", "b"], "year": 2024}],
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
        json!({"schema": "sg-take/4", "id": "t", "shapers": [], "clock": {"step_seconds": 1.0, "lead_in_seconds": 0.0},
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
        chord: None,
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
fn a_shaper_by_the_same_kind_of_period_joins_the_clock_by_label() {
    // Snow years onto water years read from a daily source: same labels join, a year the
    // shaper does not reach is a rest, and other kinds of step are refused in words.
    let years = |ys: &[&str]| ys.iter().map(|y| y.to_string()).collect::<Vec<_>>();
    let mut clock = part();
    clock.labels = years(&["2023", "2024", "2025"]);
    clock.step_fields = BTreeMap::new();
    clock.voice_fields = BTreeMap::from([(
        "x".to_string(),
        vec![vec![Some(1.0), Some(2.0), Some(3.0)]; clock.voices.len()],
    )]);
    let other = |labels: Vec<String>| Part {
        id: "wx".into(),
        plan_kind: "time_series/1",
        voice_fields: BTreeMap::from([(
            "tmean".to_string(),
            vec![
                labels
                    .iter()
                    .enumerate()
                    .map(|(i, _)| Some(i as f64 + 10.0))
                    .collect(),
            ],
        )]),
        labels,
        voices: vec![voice("s", -117.0, 900.0)],
        step_fields: BTreeMap::new(),
        curves: BTreeMap::new(),
        ..part()
    };
    let fv = clock.voices.len();
    let tabs = |p: &Part| vec![part_table(&clock, 0).unwrap(), part_table(p, fv).unwrap()];
    let j = fuse(
        tabs(&other(years(&["2024", "2025", "2026"]))),
        &[None, None],
    )
    .unwrap();
    let got: Vec<_> = (0..3).map(|i| j.at("wx.tmean", Some(fv), i)).collect();
    assert_eq!(got, vec![None, Some(10.0), Some(11.0)]);
    let e = fuse(tabs(&other(years(&["2030", "2031"]))), &[None, None]).unwrap_err();
    assert!(e.message.contains("share no step"), "{}", e.message);
    let e = fuse(tabs(&other(years(&["2024-01", "2024-02"]))), &[None, None]).unwrap_err();
    assert!(e.message.contains("steps differently"), "{}", e.message);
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
        below: None,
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
    bad.layers[0].steps = vec![sg_core::take::Step::Slice {
        above: 1.5,
        below: None,
    }];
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
    // A field centred on zero has no share of its usual value: refused in words, not silence.
    let neg: sg_core::take::Derive =
        serde_json::from_value(json!({"op": "affine", "id": "neg", "of": "s.mode", "mul": -1.0}))
            .unwrap();
    derive(&mut tb, &neg, "t", &play).unwrap();
    let l: sg_core::take::Layer =
        serde_json::from_value(json!({"id": "z", "of": "neg", "steps": [{"op": "usual"}]}))
            .unwrap();
    let e = l
        .derives()
        .iter()
        .try_for_each(|d| derive(&mut tb, d, "t", &play))
        .unwrap_err();
    assert!(
        e.message.contains("usual value above zero"),
        "{}",
        e.message
    );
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

fn time_shaper(extra: Value) -> sg_core::take::TimeShaper {
    let mut v = json!({"id": "fc", "source": "src", "sites": ["a"], "step_minutes": 360,
                       "fields": [{"id": "x", "variable": "x"}], "utc_offset_minutes": -300});
    for (k, x) in extra.as_object().unwrap() {
        v[k] = x.clone();
    }
    serde_json::from_value(v).unwrap()
}

fn stamped(x: &sg_core::take::TimeShaper, t: &[f64], v: &[f64]) -> Result<Part, Error> {
    let site = sg_core::source::Site {
        id: "a".into(),
        name: "a".into(),
        lon: Some(-67.6),
        lat: Some(49.3),
        elevation_m: None,
    };
    let inp = crate::pieces::daily_series::Input {
        time_units: "hours since 2026-10-16 12:00:00",
        calendar: "standard",
        time_offsets: t,
        values: vec![v.to_vec()],
        sites: vec![&site],
        units: Some("degC"),
    };
    super::shape::time_part(
        x,
        &inp,
        &[(vec![v.to_vec()], Some("degC".into()))],
        BTreeMap::new(),
    )
}

#[test]
fn a_shapers_words_name_each_fields_own_statistic() {
    // Two invented fields over a month: a mean and a sum. The words named the first field's
    // statistic (mean) for both.
    let site = sg_core::source::Site {
        id: "a".into(),
        name: "a".into(),
        lon: None,
        lat: None,
        elevation_m: None,
    };
    let t = [0.0, 24.0, 48.0];
    let v = [1.0, 2.0, 3.0];
    let inp = crate::pieces::daily_series::Input {
        time_units: "hours since 2026-10-16 12:00:00",
        calendar: "standard",
        time_offsets: &t,
        values: vec![v.to_vec()],
        sites: vec![&site],
        units: Some("mm"),
    };
    let words = |fields: Value| {
        let x = bucketed(json!({"bucket": {"by": "month"}, "fields": fields}));
        let col = (vec![v.to_vec()], Some("mm".to_string()));
        super::shape::time_part(&x, &inp, &[col.clone(), col], BTreeMap::new())
            .unwrap()
            .value_words
    };
    assert_eq!(
        words(
            json!([{"id": "level", "variable": "x", "stat": "mean"}, {"id": "rain", "variable": "x", "stat": "sum"}])
        ),
        "the month's mean of level and sum of rain, mm"
    );
    // Fields that share a statistic are named once, as before.
    assert_eq!(
        words(
            json!([{"id": "level", "variable": "x", "stat": "sum"}, {"id": "rain", "variable": "x", "stat": "sum"}])
        ),
        "sum of the month, mm"
    );
}

#[test]
fn a_time_stamped_shaper_keeps_gaps_and_names_its_offset() {
    // The 12 h stamp is missing and the 18 h value is a gap: both are steps with no value.
    let p = stamped(
        &time_shaper(json!({})),
        &[0.0, 6.0, 18.0, 24.0],
        &[1.0, 2.0, f64::NAN, 4.0],
    )
    .unwrap();
    assert_eq!(
        p.labels,
        [
            "2026-10-16T07:00-05:00",
            "2026-10-16T13:00-05:00",
            "2026-10-16T19:00-05:00",
            "2026-10-17T01:00-05:00",
            "2026-10-17T07:00-05:00"
        ]
    );
    assert_eq!(
        p.voice_fields["x"][0],
        [Some(1.0), Some(2.0), None, None, Some(4.0)]
    );
    assert_eq!(p.step_fields["hour"][3], Some(1.0));
    assert_eq!(p.step_fields["elapsed_hours"][4], Some(24.0));
    // Midnight is written out, and offset 0 ends in Z.
    let z = stamped(
        &time_shaper(json!({"utc_offset_minutes": 0})),
        &[0.0, 6.0, 12.0],
        &[1.0; 3],
    )
    .unwrap();
    assert_eq!(z.labels[2], "2026-10-17T00:00Z");
    // A window starts the grid at its own first stamp.
    let w = stamped(
        &time_shaper(json!({"from": "2026-10-16T13:00-05:00", "to": "2026-10-16T19:00-05:00"})),
        &[0.0, 6.0, 12.0, 18.0],
        &[1.0, 2.0, 3.0, 4.0],
    )
    .unwrap();
    assert_eq!(w.voice_fields["x"][0], [Some(2.0), Some(3.0)]);
    assert_eq!(w.step_fields["elapsed_hours"][0], Some(0.0));
}

#[test]
fn a_time_stamped_shaper_refuses_in_words() {
    let x = time_shaper(json!({}));
    let m = |r: Result<Part, Error>| r.unwrap_err().message;
    assert!(
        m(stamped(&x, &[0.0, 3.0], &[1.0; 2])).contains("falls between grid steps of 360 minutes")
    );
    assert!(m(stamped(&x, &[6.0, 6.0], &[1.0; 2])).contains("strictly increasing"));
    assert!(
        m(stamped(&x, &[0.0, 6.0 * 8192.0], &[1.0; 2])).contains("8193 steps; the limit is 8192")
    );
    let late = time_shaper(json!({"from": "2027-01-01T00:00-05:00"}));
    assert!(m(stamped(&late, &[0.0], &[1.0])).contains("no time steps fall"));
    for (k, v) in [
        ("step_minutes", json!(7)),
        ("sites", json!([])),
        ("fields", json!([{"id": "hour", "variable": "x"}])),
        ("utc_offset_minutes", json!(10)),
        ("from", json!("2026-10-16T12:00Z")),
    ] {
        let mut t = take(
            json!([series(json!({}))]),
            json!([]),
            json!({"root_midi": 48, "scale": [0]}),
        );
        t.shapers = vec![sg_core::take::Shaper::TimeSeries(time_shaper(
            json!({ k: v }),
        ))];
        let e = t.validate().unwrap_err();
        assert!(
            e.path.starts_with(&format!("take.shapers[0].{k}")),
            "{k}: {}",
            e.path
        );
    }
    // Left-out keys stay out of the file.
    let s = serde_json::to_value(sg_core::take::Shaper::TimeSeries(time_shaper(
        json!({"utc_offset_minutes": 0}),
    )))
    .unwrap();
    assert!(
        s.get("from").is_none()
            && s.get("utc_offset_minutes").is_none()
            && s["kind"] == "time_series"
    );
}

fn bucketed(extra: Value) -> sg_core::take::TimeShaper {
    let mut v = json!({"id": "w", "source": "src", "sites": ["a"], "fields": [{"id": "x", "variable": "x", "stat": "mean"}]});
    for (k, x) in extra.as_object().unwrap() {
        v[k] = x.clone();
    }
    serde_json::from_value(v).unwrap()
}

#[test]
fn a_bucket_steps_by_calendar_period_and_counts_its_values() {
    // Hours from 2026-10-16 12:00 (a Friday): 16th noon, 17th noon, a gap on the 18th, the 19th
    // (a Monday), and 1 November. Months, weeks and days by hand.
    let t = [0.0, 24.0, 48.0, 72.0, 384.0];
    let v = [1.0, 3.0, f64::NAN, 8.0, 5.0];
    let p = stamped(&bucketed(json!({"bucket": {"by": "month"}})), &t, &v).unwrap();
    assert_eq!(p.labels, ["2026-10", "2026-11"]);
    assert_eq!(p.voice_fields["x"][0], [Some(4.0), Some(5.0)]);
    assert_eq!(p.voice_fields["x_n"][0], [Some(3.0), Some(1.0)]);
    assert_eq!(p.value_words, "mean of the month, degC");
    assert!(p.step_fields.is_empty(), "a month has no hour");
    let w = stamped(&bucketed(json!({"bucket": {"by": "week"}})), &t, &v).unwrap();
    assert_eq!(w.labels, ["2026-10-12", "2026-10-19", "2026-10-26"]);
    assert_eq!(w.voice_fields["x"][0], [Some(2.0), Some(8.0), Some(5.0)]);
    let d = stamped(&bucketed(json!({"bucket": {"by": "day"}})), &t, &v).unwrap();
    assert_eq!(d.labels.len(), 17);
    assert_eq!(
        (d.voice_fields["x"][0][2], d.voice_fields["x_n"][0][2]),
        (None, Some(0.0))
    );
    // Each statistic, and the least count: a short month is a step with no value, its count kept.
    for (stat, want) in [
        ("sum", 12.0),
        ("lowest", 1.0),
        ("highest", 8.0),
        ("last", 8.0),
        ("mean", 4.0),
        ("median", 3.0),
    ] {
        let f = json!([{"id": "x", "variable": "x", "stat": stat, "min_count": 3}]);
        let p = stamped(
            &bucketed(json!({"bucket": {"by": "month"}, "fields": f})),
            &t,
            &v,
        )
        .unwrap();
        assert_eq!(p.voice_fields["x"][0], [Some(want), None], "{stat}");
        assert_eq!(p.voice_fields["x_n"][0], [Some(3.0), Some(1.0)], "{stat}");
    }
    // One value fewer than the least count is a step with no value.
    let f = json!([{"id": "x", "variable": "x", "stat": "mean", "min_count": 2}]);
    let p = stamped(
        &bucketed(json!({"bucket": {"by": "month"}, "fields": f})),
        &t,
        &v,
    )
    .unwrap();
    assert_eq!(p.voice_fields["x"][0], [Some(4.0), None]);
    // A water year is named by the year it ends; the calendar year by itself.
    let y = |b: Value| {
        stamped(&bucketed(json!({"bucket": b})), &t, &v)
            .unwrap()
            .labels
    };
    assert_eq!(y(json!({"by": "year"})), ["2026"]);
    assert_eq!(
        y(json!({"by": "year", "year_start_month": 11})),
        ["2026", "2027"]
    );
    assert_eq!(y(json!({"by": "year", "year_start_month": 10})), ["2027"]);
    // A day is the shaper's own offset's day.
    let late = stamped(
        &bucketed(json!({"bucket": {"by": "day"}, "utc_offset_minutes": 780})),
        &[0.0],
        &[1.0],
    )
    .unwrap();
    assert_eq!(late.labels, ["2026-10-17"]);
    // from and to set the steps whatever the source covers, so two tables join; rows outside
    // them are left out.
    let j = json!({"bucket": {"by": "day"}, "from": "2026-10-15", "to": "2026-10-17"});
    let p = stamped(&bucketed(j), &t, &v).unwrap();
    assert_eq!(p.labels, ["2026-10-15", "2026-10-16", "2026-10-17"]);
    assert_eq!(p.voice_fields["x"][0], [None, Some(1.0), Some(3.0)]);
}

#[test]
fn a_window_of_days_takes_its_statistic_by_hand() {
    // An invented daily series from 2026-10-16 noon: day i has the value i, and day 160 is a gap.
    // 1 April is day 167 (2027), 533 (2028, a leap year between) and 898 (2029); the data end on
    // day 899, so the 2029 window holds days 884 to 899 only.
    let t: Vec<f64> = (0..900).map(|i| 24.0 * f64::from(i)).collect();
    let mut v: Vec<f64> = (0..900).map(f64::from).collect();
    v[160] = f64::NAN;
    let win = |v: &[f64], days: u16, least: u32| {
        let f = json!([{"id": "x", "variable": "x", "stat": "mean", "min_count": least}]);
        let b = json!({"by": "year", "year_start_month": 10, "around": {"month": 4, "day": 1, "days": days}});
        stamped(&bucketed(json!({"bucket": b, "fields": f})), &t, v).unwrap()
    };
    let p = win(&v, 14, 15);
    assert_eq!(
        p.labels,
        ["2027", "2028", "2029"],
        "the labels are the year's"
    );
    // 2027: days 153 to 181 less the gap, (29 * 167 - 160) / 28; 2028: 519 to 547; 2029: 884 to 899.
    let hand_2027 = ((153..=181).sum::<i32>() - 160) as f64 / 28.0;
    assert_eq!(hand_2027, 167.25);
    assert_eq!(
        p.voice_fields["x"][0],
        [Some(hand_2027), Some(533.0), Some(891.5)]
    );
    assert_eq!(
        p.voice_fields["x_n"][0],
        [Some(28.0), Some(29.0), Some(16.0)]
    );
    assert_eq!(
        p.value_words,
        "mean of the year, within 14 days of 1 April, degC"
    );
    // A thin window is a rest, its count kept.
    let thin = win(&v, 14, 17);
    assert_eq!(
        thin.voice_fields["x"][0],
        [Some(hand_2027), Some(533.0), None]
    );
    assert_eq!(thin.voice_fields["x_n"][0][2], Some(16.0));
    // 0 days is the value on the day; a gap on it is a rest with a count of 0.
    let on = win(&v, 0, 1);
    assert_eq!(
        on.voice_fields["x"][0],
        [Some(167.0), Some(533.0), Some(898.0)]
    );
    assert_eq!(on.value_words, "mean of the year, on 1 April, degC");
    v[533] = f64::NAN;
    let gap = win(&v, 0, 1);
    assert_eq!(gap.voice_fields["x"][0][1], None);
    assert_eq!(gap.voice_fields["x_n"][0][1], Some(0.0));
    // A sum by hand over a calendar year (no start month): 10 January give or take 2, in 2027
    // (days 84 to 88), 2028 (449 to 453) and 2029 (815 to 819).
    let f = json!([{"id": "x", "variable": "x", "stat": "sum", "min_count": 5}]);
    let b = json!({"by": "year", "around": {"month": 1, "day": 10, "days": 2}});
    let s = stamped(&bucketed(json!({"bucket": b, "fields": f})), &t, &v).unwrap();
    assert_eq!(s.labels, ["2026", "2027", "2028", "2029"]);
    assert_eq!(
        s.voice_fields["x"][0],
        [None, Some(430.0), Some(2255.0), Some(4085.0)]
    );
    assert_eq!(
        s.voice_fields["x_n"][0],
        [Some(0.0), Some(5.0), Some(5.0), Some(5.0)]
    );
    // Without a window, the whole year as before, and no around in the file.
    let whole = stamped(
        &bucketed(json!({"bucket": {"by": "year", "year_start_month": 10}})),
        &t,
        &v,
    )
    .unwrap();
    assert_eq!(whole.labels, p.labels);
    assert_eq!(whole.value_words, "mean of the year, degC");
    let j = serde_json::to_value(bucketed(json!({"bucket": {"by": "year"}}))).unwrap();
    assert_eq!(j["bucket"], json!({"by": "year"}));
}

#[test]
fn a_window_of_days_refuses_in_words() {
    let m = |b: Value| {
        let mut t = take(
            json!([series(json!({}))]),
            json!([]),
            json!({"root_midi": 48, "scale": [0]}),
        );
        t.shapers = vec![sg_core::take::Shaper::TimeSeries(bucketed(
            json!({"bucket": b}),
        ))];
        t.validate().map(|_| ()).map_err(|e| (e.path, e.message))
    };
    let at = |month: u8, day: u8, days: u16| json!({"month": month, "day": day, "days": days});
    let p = "take.shapers[0].bucket.around".to_string();
    let crosses = "the window crosses the start of the year: move the year's start month";
    for (b, path, words) in [
        (
            json!({"by": "month", "around": at(4, 1, 14)}),
            &p,
            "belongs to a bucket of years",
        ),
        (
            json!({"by": "year", "around": at(2, 29, 0)}),
            &p,
            "29 February",
        ),
        (
            json!({"by": "year", "around": at(4, 31, 0)}),
            &p,
            "a day of that month",
        ),
        (
            json!({"by": "year", "around": at(13, 1, 0)}),
            &p,
            "a day of that month",
        ),
        (
            json!({"by": "year", "around": at(7, 1, 184)}),
            &format!("{p}.days"),
            "0 to 183",
        ),
        (
            json!({"by": "year", "year_start_month": 10, "around": at(10, 5, 7)}),
            &p,
            crosses,
        ),
        (
            json!({"by": "year", "year_start_month": 10, "around": at(9, 28, 3)}),
            &p,
            crosses,
        ),
        (json!({"by": "year", "around": at(1, 1, 1)}), &p, crosses),
        (json!({"by": "year", "around": at(12, 31, 1)}), &p, crosses),
        (json!({"by": "year", "around": at(7, 2, 183)}), &p, crosses),
    ] {
        let (gp, gw) = m(b.clone()).unwrap_err();
        assert_eq!(&gp, path, "{b}");
        assert!(gw.contains(words), "{b}: {gw}");
    }
    for b in [
        json!({"by": "year", "year_start_month": 10, "around": at(9, 27, 3)}),
        json!({"by": "year", "year_start_month": 10, "around": at(10, 8, 7)}),
        json!({"by": "year", "around": at(1, 1, 0)}),
        json!({"by": "year", "around": at(12, 31, 0)}),
        json!({"by": "year", "year_start_month": 3, "around": at(2, 28, 0)}),
        json!({"by": "year", "around": at(7, 2, 181)}),
    ] {
        assert!(m(b.clone()).is_ok(), "{b}");
    }
}

#[test]
fn a_bucket_refuses_in_words() {
    let m = |x: Value, t: &[f64]| {
        stamped(&bucketed(x), t, &vec![1.0; t.len()])
            .unwrap_err()
            .message
    };
    let day = || json!({"by": "day"});
    assert!(m(json!({"bucket": day()}), &[0.0, 24.0 * 8192.0]).contains("8193 steps"));
    assert!(m(json!({"bucket": day()}), &[6.0, 6.0]).contains("strictly increasing"));
    assert!(
        m(json!({"bucket": day(), "from": "2027-01-01"}), &[0.0]).contains("no time steps fall")
    );
    let sum = json!([{"id": "x", "variable": "x", "stat": "sum"}]);
    let two = json!([{"id": "x", "variable": "x", "stat": "mean"}, {"id": "x_n", "variable": "x", "stat": "mean"}]);
    for (path, x) in [
        ("step_minutes", json!({"bucket": day(), "step_minutes": 60})),
        (
            "bucket.year_start_month",
            json!({"bucket": {"by": "month", "year_start_month": 10}}),
        ),
        (
            "bucket.year_start_month",
            json!({"bucket": {"by": "year", "year_start_month": 13}}),
        ),
        (
            "fields[0].stat",
            json!({"bucket": day(), "fields": [{"id": "x", "variable": "x"}]}),
        ),
        (
            "fields[0].min_count",
            json!({"bucket": day(), "fields": sum}),
        ),
        ("fields[0].id", json!({"bucket": day(), "fields": two})),
        ("fields[0]", json!({"step_minutes": 60})),
        (
            "step_minutes",
            json!({"fields": [{"id": "x", "variable": "x"}]}),
        ),
        (
            "from",
            json!({"bucket": day(), "from": "2026-10-16T00:00Z"}),
        ),
        ("from", json!({"bucket": day(), "from": "2026-13-01"})),
        ("from", json!({"bucket": day(), "from": "2026-02-29"})),
    ] {
        let mut t = take(
            json!([series(json!({}))]),
            json!([]),
            json!({"root_midi": 48, "scale": [0]}),
        );
        t.shapers = vec![sg_core::take::Shaper::TimeSeries(bucketed(x.clone()))];
        assert_eq!(
            t.validate().unwrap_err().path,
            format!("take.shapers[0].{path}"),
            "{x}"
        );
    }
}

#[test]
fn a_take_may_have_no_tracks_yet() {
    let t = take(json!([]), json!([]), json!({"root_midi": 48, "scale": [0]}));
    t.validate().unwrap();
    let s = build(&t).unwrap();
    assert!(s.notes.is_empty() && !s.bars.is_empty());
}

#[test]
fn an_octave_moves_the_whole_track_and_never_folds() {
    let h = || json!({"root_midi": 74, "scale": [0, 2, 4, 7, 9]});
    let t = |o: i64, h: Value| {
        let mut s = series(json!({"degree": {"fixed": 1}}));
        if o != 0 {
            s["octave"] = json!(o);
        }
        take(json!([s]), json!([]), h)
    };
    let at = build(&t(0, h())).unwrap();
    let low = build(&t(-3, h())).unwrap();
    assert_eq!(at.notes.len(), low.notes.len());
    assert!(
        at.notes
            .iter()
            .zip(&low.notes)
            .all(|(a, b)| b.midi + 36 == a.midi && a.t == b.t && a.vel == b.vel)
    );
    // The key still moves it.
    let key = build(&t(-3, json!({"root_midi": 76, "scale": [0, 2, 4, 7, 9]}))).unwrap();
    assert!(
        low.notes
            .iter()
            .zip(&key.notes)
            .all(|(a, b)| a.midi + 2 == b.midi)
    );
    // Out of range either way is refused, with the voice named; nothing is folded onto the edge.
    for (o, root) in [(-4, 20), (4, 90)] {
        let e = build(&t(o, json!({"root_midi": root, "scale": [0, 2]}))).unwrap_err();
        assert_eq!(e.path, "take.tracks[0].octave");
        assert!(e.message.contains("out of range"), "{}", e.message);
    }
    assert!(t(5, h()).validate().is_err());
    let mut d = serde_json::to_value(t(0, h())).unwrap();
    assert!(d["tracks"][0].get("octave").is_none());
    d["tracks"][0]["emitter"] = json!({"type": "hold", "midi": 50, "level": {"fixed": 0.5}});
    d["tracks"][0]["octave"] = json!(-1);
    let held: Take = serde_json::from_value(d).unwrap();
    assert!(
        held.validate()
            .unwrap_err()
            .message
            .contains("only a track of notes")
    );
}

fn sampled(by: Value, between: &str, emitter: Value) -> Result<Score, Error> {
    let mut n = series(emitter);
    n["sampler"] = json!({"by": by, "between": between});
    let t = take(
        json!([n]),
        json!([]),
        json!({"root_midi": 48, "scale": [0, 2, 4, 7, 9]}),
    );
    t.validate()?;
    build(&t)
}

/// Voice a (.1 .2 .3 .4 .6 .8 .9 1.0 in the order of the fixture) and voice b (a gap at step 3).
fn times(s: &Score, voice: usize) -> Vec<f64> {
    s.notes
        .iter()
        .filter(|n| n.voice == voice)
        .map(|n| n.t)
        .collect()
}

#[test]
fn a_slice_keeps_the_values_between_its_two_ends() {
    for (above, below) in [(0.0, 0.5), (0.25, 0.75), (0.5, 0.5), (0.75, 1.0)] {
        let d: sg_core::take::Derive = serde_json::from_value(
            json!({"op": "slice", "id": "c", "of": "s.x", "above": above, "below": below}),
        )
        .unwrap();
        let mut tb = table(&[part()]).unwrap();
        derive(&mut tb, &d, "t", &(0..8)).unwrap();
        for v in 0..2 {
            let xs: Vec<f64> = (0..8).filter_map(|i| tb.at("s.x", Some(v), i)).collect();
            let mut o = xs.clone();
            o.sort_by(f64::total_cmp);
            let at = |q: f64| o[((o.len() - 1) as f64 * q).floor() as usize];
            let want: Vec<f64> = xs
                .iter()
                .copied()
                .filter(|x| (at(above)..=at(below)).contains(x))
                .collect();
            let got: Vec<f64> = (0..8).filter_map(|i| tb.at("c", Some(v), i)).collect();
            assert_eq!(got, want, "{above} {below} voice {v}");
        }
        assert_eq!(tb.at("c", Some(1), 3), None, "a gap stays a gap");
    }
    for (above, below) in [(0.6, 0.5), (0.0, 1.5)] {
        let mut t = take(
            json!([series(json!({}))]),
            json!([]),
            json!({"root_midi": 48, "scale": [0]}),
        );
        t.layers = vec![
            serde_json::from_value(json!({"id": "l", "of": "s.x",
            "steps": [{"op": "slice", "above": above, "below": below}]}))
            .unwrap(),
        ];
        assert_eq!(
            t.validate().unwrap_err().path,
            "take.layers[0].steps[0].below"
        );
    }
}

#[test]
fn a_sampler_plays_its_moments_and_rests_in_a_gap() {
    // 3 of 8 in each step, and the same with the voice that has a gap at step 3.
    let by = json!({"kind": "spread", "hits": {"fixed": 3}, "grid": 8});
    let s = sampled(by, "rest", json!({})).unwrap();
    let cells: Vec<f64> = euclid(3, 8, 0).iter().map(|i| *i as f64 / 8.0).collect();
    let want = |gap: Option<usize>| -> Vec<f64> {
        (0..8)
            .filter(|g| Some(*g) != gap)
            .flat_map(|g| cells.iter().map(move |c| g as f64 + c))
            .collect()
    };
    assert_eq!(times(&s, 0), want(None));
    assert_eq!(times(&s, 1), want(Some(3)));
    assert!(s.notes.iter().all(|n| n.dur == 0.125));
    // Hits read from the data: one more above 0.5.
    let lv = json!({"levels": {"field": "s.x", "edges": [0.5], "base": 1}});
    let s = sampled(
        json!({"kind": "spread", "hits": lv, "grid": 4}),
        "rest",
        json!({}),
    )
    .unwrap();
    let tb = table(&[part()]).unwrap();
    for g in 0..8 {
        let n = s
            .notes
            .iter()
            .filter(|n| n.voice == 0 && n.bar == g)
            .count();
        let x = tb.at("s.x", Some(0), g).unwrap();
        assert_eq!(n, if x >= 0.5 { 2 } else { 1 }, "step {g}");
    }
    // Every third step, the second one in.
    let s = sampled(
        json!({"kind": "every", "every": 3, "offset": 1}),
        "rest",
        json!({}),
    )
    .unwrap();
    assert_eq!(times(&s, 0), vec![1.0, 4.0, 7.0]);
    // A drawn grid, half a step a cell.
    let s = sampled(
        json!({"kind": "grid", "steps": "x..x", "cell": {"per_step": 2}}),
        "rest",
        json!({}),
    )
    .unwrap();
    assert_eq!(times(&s, 0), vec![0.0, 1.5, 2.0, 3.5, 4.0, 5.5, 6.0, 7.5]);
}

#[test]
fn a_held_moment_ends_at_the_next_one_or_at_a_gap() {
    let s = sampled(json!({"kind": "every", "every": 4}), "hold", json!({})).unwrap();
    let spans = |v: usize| -> Vec<(f64, f64)> {
        s.notes
            .iter()
            .filter(|n| n.voice == v)
            .map(|n| (n.t, n.dur))
            .collect()
    };
    assert_eq!(spans(0), vec![(0.0, 4.0), (4.0, 4.0)]);
    assert_eq!(spans(1), vec![(0.0, 3.0), (4.0, 4.0)], "ends at the gap");
}

#[test]
fn chance_follows_its_seed_and_events_follow_the_data() {
    let c = |p: f64, seed: u32| {
        times(
            &sampled(
                json!({"kind": "chance", "chance": {"fixed": p}, "seed": seed}),
                "rest",
                json!({}),
            )
            .unwrap(),
            0,
        )
    };
    assert_eq!(c(1.0, 1).len(), 8);
    assert!(c(0.0, 1).is_empty());
    assert_eq!(c(0.5, 7), c(0.5, 7));
    assert!((0..20).any(|k| c(0.5, k) != c(0.5, 7)));
    let tb = table(&[part()]).unwrap();
    for v in 0..2 {
        let x: Vec<Option<f64>> = (0..8).map(|i| tb.at("s.x", Some(v), i)).collect();
        let mut o: Vec<f64> = x.iter().flatten().copied().collect();
        o.sort_by(f64::total_cmp);
        let mid = o[(o.len() - 1) / 2];
        let pair = |i: usize| Some((x[i.checked_sub(1)?]?, x[i]?));
        let got = |on: Value| {
            times(
                &sampled(json!({"kind": "event", "on": on}), "rest", json!({})).unwrap(),
                v,
            )
        };
        let want = |f: &dyn Fn(f64, f64) -> bool| -> Vec<f64> {
            (0..8)
                .filter(|i| pair(*i).is_some_and(|(a, b)| f(a, b)))
                .map(|i| i as f64)
                .collect()
        };
        assert_eq!(
            got(json!({"rises": 0.5})),
            want(&|a, b| a < mid && b >= mid)
        );
        assert_eq!(
            got(json!({"falls": 0.5})),
            want(&|a, b| a >= mid && b < mid)
        );
        assert_eq!(got(json!({"jumps": 0.0})), want(&|a, b| a != b));
        let top: Vec<f64> = (1..7)
            .filter(|i| matches!((x[i - 1], x[*i], x[i + 1]), (Some(a), Some(b), Some(c)) if a < b && c < b))
            .map(|i| i as f64)
            .collect();
        assert_eq!(got(json!("peak")), top, "voice {v}");
    }
}

/// A track with a figure on the invented part: voice b has a gap at step 3.
fn figured(figure: Value, ms: Option<u32>) -> Result<Score, Error> {
    let mut n = series(json!({"degree": {"fixed": 1.0}, "ring_slots": 1.0}));
    n["sampler"] = json!({"by": {"kind": "grid", "steps": "x", "cell": {"per_step": 2}},
        "figure": figure});
    let mut t = take(
        json!([n]),
        json!([]),
        json!({"root_midi": 48, "scale": [0, 2, 4, 5, 7, 9, 11]}),
    );
    t.clock.measure_steps = ms;
    t.validate()?;
    build(&t)
}

#[test]
fn a_figure_walks_its_notes_over_the_datas_pitch() {
    let midi = |s: &Score, v: usize| -> Vec<u8> {
        s.notes
            .iter()
            .filter(|n| n.voice == v)
            .map(|n| n.midi)
            .collect()
    };
    let plain = figured(json!({"notes": [0]}), None).unwrap();
    let base = midi(&plain, 0);
    assert_eq!(base.len(), 16, "two hits a step");
    // Degree 1 of the key is D; up two and four steps, F and A.
    let up = |j: usize| [0, 3, 7][j];
    let s = figured(json!({"notes": [0, 2, 4]}), None).unwrap();
    let want: Vec<u8> = (0..16).map(|i| base[i] + up(i % 3)).collect();
    assert_eq!(midi(&s, 0), want, "three notes drift over two hits a step");
    // A gap silences its hits and never shifts the figure.
    let scale = [0, 2, 4, 5, 7, 9, 11];
    let low = (0..12)
        .find(|d| crate::util::degree_midi(48, &scale, *d) == midi(&plain, 1)[0])
        .unwrap();
    let want: Vec<u8> = (0..16)
        .filter(|i| i / 2 != 3)
        .map(|i| crate::util::degree_midi(48, &scale, low + [0, 2, 4][i % 3]))
        .collect();
    assert_eq!(midi(&s, 1), want);
    // Restart: from the top at each measure of two steps, four hits.
    let r = figured(json!({"notes": [0, 2, 4], "restart": true}), Some(2)).unwrap();
    let want: Vec<u8> = (0..16).map(|i| base[i] + up(i % 4 % 3)).collect();
    assert_eq!(midi(&r, 0), want);
    // Two of three sound; the third rests in its place.
    let k = figured(json!({"notes": [0, 2, 4], "sounding": {"fixed": 2}}), None).unwrap();
    let want: Vec<u8> = (0..16)
        .filter(|i| i % 3 < 2)
        .map(|i| base[i] + up(i % 3))
        .collect();
    assert_eq!(midi(&k, 0), want);
}

#[test]
fn a_chord_figure_strikes_all_its_notes_at_each_hit() {
    let of = |s: &Score, v: usize| -> Vec<(f64, u8)> {
        s.notes
            .iter()
            .filter(|n| n.voice == v)
            .map(|n| (n.t, n.midi))
            .collect()
    };
    let base = of(&figured(json!({"notes": [0]}), None).unwrap(), 0);
    // Struck: the whole chord at each hit's own time, lowest first, at one note's loudness.
    let s = figured(json!({"notes": [4, 0, 2], "chord": {}}), None).unwrap();
    let want: Vec<(f64, u8)> = base
        .iter()
        .flat_map(|(t, m)| [0, 3, 7].map(|u| (*t, m + u)))
        .collect();
    assert_eq!(of(&s, 0), want);
    let power: f64 = s.notes[..3].iter().map(|n| n.gain.unwrap().powi(2)).sum();
    assert!((power - 1.0).abs() < 1e-3, "{power}");
    // A gap silences the hit and no other: two hits of three notes gone.
    assert_eq!(of(&s, 1).len(), 14 * 3);
    // Strummed, both ways: down on the first cell of the hand's swing, up on the next.
    let chord = json!({"gap_seconds": 0.01, "stroke": "both"});
    let s = figured(json!({"notes": [0, 2, 4], "chord": chord}), None).unwrap();
    let near = |x: (f64, u8), t: f64, m: u8| (x.0 - t).abs() < 1e-3 && x.1 == m;
    let mut got = of(&s, 0);
    got.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (i, (t, m)) in base.iter().enumerate() {
        let mut up = [0, 3, 7];
        if i % 2 == 1 {
            up.reverse();
        }
        for (q, u) in up.iter().enumerate() {
            let x = got[i * 3 + q];
            assert!(near(x, t + 0.01 * q as f64, m + u), "hit {i}: {x:?}");
        }
    }
    // Two of the three strings, from the lowest listed.
    let k = figured(
        json!({"notes": [0, 2, 4], "sounding": {"fixed": 2}, "chord": {}}),
        None,
    );
    assert_eq!(of(&k.unwrap(), 0).len(), 32);
    // A slow roll is held to half its cell, so no string lands on the next hit's data.
    let long = json!({"gap_seconds": 0.15, "stroke": "up"});
    let r = figured(
        json!({"notes": [0, 1, 2, 3, 4, 5, 6, 7], "chord": long}),
        None,
    )
    .unwrap();
    let hit = base[1].0 - base[0].0;
    let mut t: Vec<f64> = of(&r, 0).iter().take(8).map(|x| x.0).collect();
    t.sort_by(f64::total_cmp);
    assert!(t[7] - t[0] <= hit / 2.0 + 1e-3, "{t:?} in {hit}");
}

#[test]
fn a_spread_strum_keeps_its_hand_when_the_window_starts_inside_a_measure() {
    let up = |play: Option<[&str; 2]>, skip: usize| -> Vec<bool> {
        let mut n = series(json!({"degree": {"fixed": 1.0}, "ring_slots": 1.0}));
        n["sampler"] = json!({"by": {"kind": "spread", "hits": {"fixed": 4}, "grid": 4},
            "figure": {"notes": [0, 2], "chord": {"gap_seconds": 0.01, "stroke": "both"}}});
        let mut t = measured(json!([n]), Some(4), play);
        t.harmony.scale = vec![0, 2, 4, 5, 7, 9, 11];
        let mut s = build(&t).unwrap().notes;
        s.retain(|n| n.voice == 0 && n.bar >= skip);
        s.sort_by(|a, b| a.t.total_cmp(&b.t));
        s.chunks(2).map(|c| c[0].midi > c[1].midi).collect()
    };
    let whole = up(None, 1);
    assert!(
        whole.len() > 3 && whole[0],
        "the second slot goes up: {whole:?}"
    );
    assert_eq!(up(Some(["d1", "d7"]), 0), whole);
}

#[test]
fn a_chord_moves_and_is_capped_as_one() {
    let make = |more: Value| {
        let mut n = series(json!({"degree": {"fixed": 1.0}, "ring_slots": 1.0}));
        n["sampler"] = json!({"by": {"kind": "grid", "steps": "x", "cell": {"per_step": 2}},
            "figure": {"notes": [0, 2, 4], "chord": {"gap_seconds": 0.01}}});
        for (k, v) in more.as_object().unwrap() {
            n[k] = v.clone();
        }
        let h = json!({"root_midi": 48, "scale": [0, 2, 4, 5, 7, 9, 11]});
        let mut s = build(&take(json!([n]), json!([]), h)).unwrap().notes;
        s.retain(|n| n.voice == 0);
        s.sort_by(|a, b| a.t.total_cmp(&b.t));
        s
    };
    let plain = make(json!({}));
    let moved = make(json!({"jitter": {"seconds": {"fixed": 0.03}, "seed": 5}}));
    assert_eq!(moved.len(), plain.len());
    assert!((0..plain.len()).any(|i| (moved[i].t - plain[i].t).abs() > 1e-3));
    for c in moved.chunks(3) {
        assert!((c[1].t - c[0].t - 0.01).abs() < 1e-3 && (c[2].t - c[1].t - 0.01).abs() < 1e-3);
    }
    // One a step: the first chord whole, not its first string.
    let capped =
        make(json!({"cap": {"max_per_step": 1, "min_gap_seconds": 0.05, "per_voice": true}}));
    assert_eq!(capped.len(), plain.len() / 2);
}

#[test]
fn a_figure_that_cannot_play_is_refused_in_words() {
    for (f, at) in [
        (
            json!({"notes": [0, 2], "chord": {"gap_seconds": 0.5}}),
            "chord.gap_seconds",
        ),
        (json!({"notes": []}), "notes"),
        (json!({"notes": [29]}), "notes"),
        (
            json!({"notes": [0, 1], "sounding": {"fixed": 3}}),
            "sounding",
        ),
    ] {
        let e = figured(f, None).unwrap_err();
        assert!(
            e.path
                .starts_with(&format!("take.tracks[0].sampler.figure.{at}")),
            "{}",
            e.path
        );
    }
}

#[test]
fn a_sampler_or_kit_that_cannot_play_is_refused_in_words() {
    let bad = |by: Value, at: &str| {
        let e = sampled(by, "rest", json!({})).unwrap_err();
        assert_eq!(e.path, format!("take.tracks[0].sampler.by.{at}"));
    };
    bad(
        json!({"kind": "spread", "hits": {"fixed": 9}, "grid": 8}),
        "hits",
    );
    bad(
        json!({"kind": "spread", "hits": {"fixed": 1}, "grid": 0}),
        "grid",
    );
    bad(
        json!({"kind": "spread", "hits": {"fixed": 1}, "grid": 4, "rotate": 4}),
        "rotate",
    );
    bad(json!({"kind": "grid", "steps": "x.o"}), "steps");
    bad(
        json!({"kind": "chance", "chance": {"fixed": 1.5}}),
        "chance.fixed",
    );
    bad(json!({"kind": "event", "on": {"rises": 2.0}}), "on");
    bad(json!({"kind": "every", "every": 0}), "every");
    let drums = |kit: &str, drum: &str| {
        drums_take(json!({"type": "drums", "length": 1, "kit": kit, "rows": [{"id": "r", "drum": drum, "steps": "x"}]}))
            .validate()
    };
    assert!(drums("drawn", "kick").is_ok());
    assert!(drums("sampled", "kick").is_ok() && drums("sampled", "crash").is_ok());
    let kit_of = |kit: &str, drum: &str| {
        let t = drums_take(
            json!({"type": "drums", "length": 1, "kit": kit, "rows": [{"id": "r", "drum": drum, "steps": "x"}]}),
        );
        serde_json::to_value(&build(&t).unwrap().hits[0]).unwrap()["kit"].clone()
    };
    assert_eq!(kit_of("sampled", "kick"), json!("sampled"));
    // A row's level reaches +12 dB (0.4.2), and an accented hit is held to +12 dB.
    let lv = |db: f64| {
        drums_take(
            json!({"type": "drums", "length": 1, "kit": "drawn", "accent": {"fixed": 0.0},
        "rows": [{"id": "r", "drum": "kick", "steps": "X", "level_db": db}]}),
        )
    };
    assert!(lv(12.0).validate().is_ok());
    assert!(
        lv(12.5)
            .validate()
            .unwrap_err()
            .path
            .ends_with(".rows[0].level_db")
    );
    let amp = serde_json::to_value(&build(&lv(12.0)).unwrap().hits[0]).unwrap()["amp"]
        .as_f64()
        .unwrap();
    assert!((amp - 10f64.powf(12.0 / 20.0)).abs() < 1e-6, "amp {amp}");
    // The woodblock and the shaker are drawn in both kits, and a drawn hit says nothing.
    assert_eq!(kit_of("sampled", "block"), Value::Null);
    assert_eq!(kit_of("drawn", "kick"), Value::Null);
    assert!(
        drums("drawn", "crash")
            .unwrap_err()
            .path
            .ends_with(".rows[0].drum")
    );
    let mut t = drums_take(
        json!({"type": "drums", "length": 1, "rows": [{"id": "r", "drum": "kick", "steps": "x"}]}),
    );
    t.tracks[0].sampler =
        serde_json::from_value(json!({"by": {"kind": "every", "every": 2}})).unwrap();
    assert!(t.validate().unwrap_err().path.ends_with(".sampler"));
}

#[test]
fn a_sampler_turns_spans_measures_stops_at_regions_and_draws_each_voice_apart() {
    let full = |by: Value, between: &str, measure: Option<u32>, regions: Value| {
        let mut n = series(json!({}));
        n["sampler"] = json!({"by": by, "between": between});
        n["regions"] = regions;
        let mut t = take(
            json!([n]),
            json!([]),
            json!({"root_midi": 48, "scale": [0, 2, 4, 7, 9]}),
        );
        t.clock.measure_steps = measure;
        t.validate().unwrap();
        build(&t).unwrap()
    };
    // 2 hits over 4 slots of a measure of 4 steps: a slot is one step. Turned by one slot.
    let by = |r: u32| json!({"kind": "spread", "hits": {"fixed": 2}, "grid": 4, "rotate": r});
    let s = full(by(0), "rest", Some(4), json!([]));
    assert_eq!(times(&s, 0), vec![0.0, 2.0, 4.0, 6.0]);
    assert!(s.notes.iter().all(|n| n.dur == 1.0));
    let s = full(by(1), "rest", Some(4), json!([]));
    assert_eq!(times(&s, 0), vec![1.0, 3.0, 5.0, 7.0]);
    // Each voice draws its own chance.
    let c = full(
        json!({"kind": "chance", "chance": {"fixed": 0.5}, "seed": 3}),
        "rest",
        None,
        json!([]),
    );
    let apart = |v: usize| -> Vec<f64> { times(&c, v).into_iter().filter(|t| *t != 3.0).collect() };
    assert_ne!(apart(0), apart(1));
    // A held note ends where its region does.
    let l = |i: usize| part().labels[i].clone();
    let r = json!([{"id": "a", "from": l(0), "to": l(2)}, {"id": "b", "from": l(3), "to": l(7)}]);
    let s = full(json!({"kind": "every", "every": 4}), "hold", None, r);
    let spans: Vec<(f64, f64)> = s
        .notes
        .iter()
        .filter(|n| n.voice == 0)
        .map(|n| (n.t, n.dur))
        .collect();
    assert_eq!(spans, vec![(0.0, 3.0), (4.0, 4.0)]);
}

#[test]
fn a_sampler_opens_and_shuts_a_drone_without_ending_it() {
    let held = |by: Value, between: &str, field: bool| {
        let mut e = json!({"type": "hold", "midi": 40, "level": {"bind": {"field": "low", "domain": [0.0, 10.0], "range": [0.0, 1.0]}}});
        if field {
            e["field"] = json!("low");
        }
        let t = take(
            json!([{"id": "n", "kind": "drone", "emitter": e, "sampler": {"by": by, "between": between}}]),
            json!([{"op": "reduce", "id": "low", "of": "s.x", "stat": "max"}]),
            json!({"root_midi": 48, "scale": [0]}),
        );
        t.validate()?;
        build(&t)
    };
    let every = json!({"kind": "every", "every": 3});
    let s = held(every.clone(), "rest", true).unwrap();
    let tb = table(&[part()]).unwrap();
    let top = |b: usize| {
        (0..2)
            .filter_map(|v| tb.at("s.x", Some(v), b))
            .fold(0.0, f64::max)
            / 10.0
    };
    assert_eq!(s.drone.len(), 8);
    for (b, d) in s.drone.iter().enumerate() {
        assert_eq!(d.shut, b % 3 != 0, "step {b}");
        assert_eq!(d.level, if b % 3 == 0 { top(b) } else { 0.0 });
    }
    // Held: the level of the last moment, through to the next.
    let s = held(every, "hold", true).unwrap();
    for (b, d) in s.drone.iter().enumerate() {
        assert_eq!((d.shut, d.level), (false, top(b - b % 3)), "step {b}");
    }
    // Cells shorter than a step cut the step, and the parts add up to the take.
    let s = held(
        json!({"kind": "grid", "steps": "x.", "cell": {"per_step": 4}}),
        "rest",
        true,
    )
    .unwrap();
    assert_eq!(s.drone.len(), 32);
    assert!(
        s.drone
            .iter()
            .enumerate()
            .all(|(i, d)| d.shut == (i % 2 == 1))
    );
    assert!((s.drone.iter().map(|d| d.dur).sum::<f64>() - 8.0).abs() < 1e-9);
    // With no sampler nothing is shut, and a bed has no events.
    let e = held(json!({"kind": "event", "on": "peak"}), "rest", false).unwrap_err();
    assert_eq!(e.path, "take.tracks[0].sampler.by");
}

#[test]
fn a_held_drone_shuts_at_gaps_and_region_edges_and_before_the_first_moment() {
    let run = |by: Value, field: &str, regions: Value| {
        let t = take(
            json!([{"id": "n", "kind": "drone", "regions": regions, "sampler": {"by": by, "between": "hold"},
                "emitter": {"type": "hold", "midi": 40, "field": field, "level": {"fixed": 0.5}}}]),
            json!([]),
            json!({"root_midi": 48, "scale": [0]}),
        );
        t.validate().unwrap();
        let s = build(&t).unwrap();
        s.drone.iter().map(|d| !d.shut).collect::<Vec<bool>>()
    };
    let (o, x) = (true, false);
    let every = |offset: u32| json!({"kind": "every", "every": 8, "offset": offset});
    // `s.mode` has no value at step 4: the hold ends there and does not come back by itself.
    assert_eq!(run(every(0), "s.mode", json!([])), [o, o, o, o, x, x, x, x]);
    // Nothing sounds before the first moment.
    assert_eq!(run(every(2), "s.mode", json!([])), [x, x, o, o, x, x, x, x]);
    // A hold does not cross into the next region.
    let l = |i: usize| part().labels[i].clone();
    let r = json!([{"id": "a", "from": l(0), "to": l(1)}, {"id": "b", "from": l(2), "to": l(3)}]);
    assert_eq!(run(every(0), "s.mode", r), [o, o, x, x, x, x, x, x]);
}

#[test]
fn every_rings_for_one_step() {
    let mut n = series(json!({"ring_slots": 1.0}));
    n["sampler"] = json!({"by": {"kind": "every", "every": 4}, "between": "rest"});
    let s = build(&take(
        json!([n]),
        json!([]),
        json!({"root_midi": 48, "scale": [0]}),
    ))
    .unwrap();
    assert!(!s.notes.is_empty() && s.notes.iter().all(|n| n.dur == 1.0));
}

#[test]
fn a_voice_with_no_place_is_never_ordered_or_panned_by_place() {
    let mut vs = vec![voice("a", -118.0, 500.0), voice("b", -117.0, 600.0)];
    vs[1].lon = None;
    vs[1].lat = None;
    for o in [Order::Lon, Order::Lat] {
        let e = order_ranks(&vs, o, "p").unwrap_err();
        assert!(e.message.contains("no place"), "{}", e.message);
    }
    assert_eq!(order_ranks(&vs, Order::Listed, "p").unwrap(), [0, 1]);
    assert_eq!(order_ranks(&vs, Order::Elevation, "p").unwrap(), [0, 1]);
    // In the score the place is left out, not written as null or zero.
    let out = serde_json::to_value(&vs[1]).unwrap();
    assert!(out.get("lon").is_none() && out.get("lat").is_none());
    assert_eq!(
        serde_json::to_value(&vs[0]).unwrap()["lon"],
        serde_json::json!(-118.0)
    );
}

#[test]
fn fields_in_different_units_are_never_worded_in_the_first_ones() {
    let one = |u: &str| (vec![vec![1.0]], Some(u.to_string()));
    assert_eq!(super::shape::shared_unit(&[one("m"), one("m")]), Some("m"));
    assert_eq!(super::shape::shared_unit(&[one("m"), one("mm")]), None);
    assert_eq!(super::shape::shared_unit(&[]), None);
}

// ---- rotation by voice, hits read at each slot, jitter (sg-take/4) ----

const FIVE: [u8; 5] = [0, 2, 4, 7, 9];

/// A take of one series track over the invented table, with measures of `per` steps.
fn rhythm(by: Value, track: Value, per: u32) -> Take {
    let mut tr = series(json!({}));
    tr["sampler"] = json!({"by": by});
    for (k, v) in track.as_object().unwrap() {
        tr[k] = v.clone();
    }
    let mut t = take(
        json!([tr]),
        json!([]),
        json!({"root_midi": 48, "scale": FIVE}),
    );
    if per > 1 {
        let mut c = serde_json::to_value(&t.clock).unwrap();
        c["measure_steps"] = json!(per);
        t.clock = serde_json::from_value(c).unwrap();
    }
    t
}

/// A part with the two voices swapped in the list, data and all.
fn swapped() -> Part {
    let mut p = part();
    p.voices.swap(0, 1);
    for rows in p.voice_fields.values_mut() {
        rows.swap(0, 1);
    }
    p
}

/// Each note's site, step and time, in a fixed order.
fn by_site(s: &Score) -> Vec<(String, usize, i64)> {
    let mut out: Vec<_> = s
        .notes
        .iter()
        .map(|n| {
            (
                s.voices[n.voice].id.clone(),
                n.bar,
                (n.t * 1e6).round() as i64,
            )
        })
        .collect();
    out.sort();
    out
}

#[test]
fn a_turn_belongs_to_a_site_not_to_a_place_in_the_list() {
    let by = json!({"kind": "spread", "hits": {"fixed": 2}, "grid": 8, "rotate": 1, "rotate_by": {"b": 3}});
    let t = rhythm(
        by,
        json!({"jitter": {"seconds": {"fixed": 0.05}, "seed": 7}}),
        1,
    );
    let a = build(&t).unwrap();
    let b = compile(&t, vec![swapped()]).unwrap();
    assert_eq!(by_site(&a), by_site(&b));
    let t = rhythm(
        json!({"kind": "spread", "hits": {"fixed": 2}, "grid": 8, "rotate": 1, "rotate_by": {"b": 3}}),
        json!({}),
        1,
    );
    let s = build(&t).unwrap();
    let first = |v: usize| -> Vec<f64> { times(&s, v).into_iter().take(2).collect() };
    assert_eq!(first(0), [0.125, 0.625]); // the track's turn
    assert_eq!(first(1), [0.375, 0.875]); // its own
    let e = build(&rhythm(
        json!({"kind": "spread", "hits": {"fixed": 2}, "grid": 8, "rotate_by": {"c": 1}}),
        json!({}),
        1,
    ))
    .unwrap_err();
    assert!(
        e.message
            .contains("no voice c; this track's voices are: a, b"),
        "{}",
        e.message
    );
    let e = rhythm(
        json!({"kind": "spread", "hits": {"fixed": 2}, "grid": 8, "rotate_by": {"b": 8}}),
        json!({}),
        1,
    )
    .validate()
    .unwrap_err();
    assert!(e.message.contains("must be below grid"), "{}", e.message);
}

#[test]
fn a_slot_asked_alone_agrees_with_the_whole_rhythm() {
    for n in 1..=64usize {
        for k in 0..=n {
            for r in [0, 1, 5, n - 1] {
                let one: Vec<usize> = (0..n).filter(|i| euclid_has(k, n, r, *i)).collect();
                assert_eq!(one, euclid(k, n, r), "{k} of {n} turned {r}");
            }
        }
    }
}

#[test]
fn hits_read_at_each_slot_lose_only_the_slots_of_a_gap() {
    // Four slots, one a step; voice b has no value at step 3. Every slot is a hit.
    let by = |read: &str| json!({"kind": "spread", "grid": 4, "hits": {"levels": {"field": "s.x", "edges": [0.0], "base": 3}}, "hits_read": read});
    let steps = |s: &Score, v: usize| -> Vec<usize> {
        s.notes
            .iter()
            .filter(|n| n.voice == v)
            .map(|n| n.bar)
            .collect()
    };
    let slot = build(&rhythm(by("slot"), json!({}), 4)).unwrap();
    assert_eq!(steps(&slot, 1), [0, 1, 2, 4, 5, 6, 7]);
    // The gap at a measure's first step: the measure is silent read by measure, and only the
    // step's own slot read by slot.
    let gap = |read: &str| {
        let mut p = part();
        p.voice_fields.get_mut("x").unwrap()[0][4] = None;
        // The gate has every value: only the hits' field has the gap.
        p.voice_fields
            .insert("g".into(), vec![vec![Some(1.0); 8], vec![Some(1.0); 8]]);
        let mut t = rhythm(by(read), json!({}), 4);
        if let Emitter::Series(s) = &mut t.tracks[0].emitter {
            s.gate = "s.g".into();
        }
        compile(&t, vec![p]).unwrap()
    };
    assert_eq!(steps(&gap("measure"), 0), [0, 1, 2, 3]);
    assert_eq!(steps(&gap("slot"), 0), [0, 1, 2, 3, 5, 6, 7]);
    // A constant number: the two readings are the same bytes.
    let flat = |read: &str| {
        let by = json!({"kind": "spread", "grid": 8, "hits": {"fixed": 3}, "hits_read": read});
        serde_json::to_string(&build(&rhythm(by, json!({}), 4)).unwrap()).unwrap()
    };
    assert_eq!(flat("measure"), flat("slot"));
}

#[test]
fn a_pattern_track_takes_the_same_turns_and_readings() {
    let em = |extra: Value| {
        let mut e = json!({"type": "pattern", "gate": "s.x", "register": {"order": "listed", "spacing_degrees": 0},
            "velocity": {"fixed": 0.5}, "hits": {"fixed": 2}, "grid": 8, "ring_slots": 1.0});
        for (k, v) in extra.as_object().unwrap() {
            e[k] = v.clone();
        }
        build(&take(
            json!([{"id": "n", "kind": "flow", "emitter": e}]),
            json!([]),
            json!({"root_midi": 48, "scale": FIVE}),
        ))
    };
    let s = em(json!({"rotate_by": {"b": 3}})).unwrap();
    assert_eq!(times(&s, 0)[..2], [0.0, 0.5]);
    assert_eq!(times(&s, 1)[..2], [0.375, 0.875]);
    let lv = json!({"levels": {"field": "s.x", "edges": [0.0], "base": 7}});
    let s = em(json!({"hits": lv, "hits_read": "slot"})).unwrap();
    assert_eq!(times(&s, 0).len(), 64);
    assert!(em(json!({"rotate_by": {"z": 1}})).is_err());
}

#[test]
fn jitter_moves_a_time_within_its_bound_and_nothing_else() {
    let by = json!({"kind": "spread", "hits": {"fixed": 8}, "grid": 16});
    let plain = build(&rhythm(by.clone(), json!({}), 1)).unwrap();
    let j = |x: Value| rhythm(by.clone(), json!({"jitter": x}), 1);
    let t = j(json!({"seconds": {"fixed": 0.05}, "seed": 3}));
    let s = build(&t).unwrap();
    let key = |s: &Score| {
        let mut v: Vec<_> = s
            .notes
            .iter()
            .map(|n| (n.voice, n.bar, n.midi, (n.vel * 1e6) as i64))
            .collect();
        v.sort_unstable();
        v
    };
    assert_eq!(key(&plain), key(&s));
    // Slots are 62 ms apart, so a note cannot pass its neighbour by more than the bound.
    for v in 0..2 {
        let (a, b) = (times(&plain, v), times(&s, v));
        for (x, y) in a.iter().zip(&b) {
            assert!((x - y).abs() <= 0.050_001, "{x} {y}");
            assert!(*y >= 0.0);
        }
        assert!(a.iter().zip(&b).any(|(x, y)| x != y));
    }
    assert!(s.notes.windows(2).all(|w| w[0].t <= w[1].t));
    let text = |t: &Take| serde_json::to_string(&build(t).unwrap()).unwrap();
    assert_eq!(text(&t), text(&t));
    assert_ne!(
        text(&t),
        text(&j(json!({"seconds": {"fixed": 0.05}, "seed": 4})))
    );
    // A lean alone moves every note by the same time, and none before zero.
    let s = build(&j(json!({"seconds": {"fixed": 0.0}, "bias_seconds": -0.1}))).unwrap();
    assert_eq!(times(&s, 0)[0], 0.0);
    assert!((times(&s, 0)[1] - (times(&plain, 0)[1] - 0.1).max(0.0)).abs() < 1e-9);
    // An absent jitter writes nothing: the document is the one it was.
    let doc = serde_json::to_string(&rhythm(by.clone(), json!({}), 1)).unwrap();
    assert!(!doc.contains("jitter") && !doc.contains("rotate_by") && !doc.contains("hits_read"));
}

#[test]
fn a_note_whose_jitter_has_no_value_rests() {
    let by = json!({"kind": "spread", "hits": {"fixed": 1}, "grid": 1});
    let mut t = rhythm(
        by,
        json!({"jitter": {"seconds": {"bind": {"field": "s.x", "domain": [0.0, 10.0], "range": [0.0, 0.1]}}}}),
        1,
    );
    if let Emitter::Series(s) = &mut t.tracks[0].emitter {
        s.gate = "s.all".into();
    }
    t.bars = serde_json::from_value(json!({"values": "s.x", "coverage": "s.all"})).unwrap();
    let mut p = part();
    p.voice_fields
        .insert("all".into(), vec![vec![Some(1.0); 8], vec![Some(1.0); 8]]);
    let s = compile(&t, vec![p]).unwrap();
    let bars: Vec<usize> = s
        .notes
        .iter()
        .filter(|n| n.voice == 1)
        .map(|n| n.bar)
        .collect();
    assert_eq!(bars, [0, 1, 2, 4, 5, 6, 7]);
}

#[test]
fn jitter_runs_before_the_cap_and_keeps_its_draw_when_the_window_moves() {
    let by = json!({"kind": "spread", "hits": {"fixed": 8}, "grid": 8});
    let t = rhythm(
        by.clone(),
        json!({"jitter": {"seconds": {"fixed": 0.08}}, "cap": {"min_gap_seconds": 0.1, "per_voice": true}}),
        1,
    );
    let s = build(&t).unwrap();
    for v in 0..2 {
        assert!(times(&s, v).windows(2).all(|w| w[1] - w[0] >= 0.1 - 1e-9));
    }
    let all = rhythm(by, json!({"jitter": {"seconds": {"fixed": 0.05}}}), 1);
    let mut late = all.clone();
    let mut c = serde_json::to_value(&late.clock).unwrap();
    c["play"] = json!(["d2", "d7"]);
    late.clock = serde_json::from_value(c).unwrap();
    let (a, b) = (build(&all).unwrap(), build(&late).unwrap());
    let us = |x: f64| (x * 1e6).round() as i64;
    let tail: Vec<i64> = a
        .notes
        .iter()
        .filter(|n| n.voice == 0 && n.bar >= 2)
        .map(|n| us(n.t - 2.0))
        .collect();
    let mut tail = tail;
    tail.sort_unstable();
    let mut got: Vec<i64> = b
        .notes
        .iter()
        .filter(|n| n.voice == 0)
        .map(|n| us(n.t))
        .collect();
    got.sort_unstable();
    // The first note of the window may be held at 0.
    assert_eq!(tail.len(), got.len());
    assert!(tail.iter().zip(&got).all(|(x, y)| *y == (*x).max(0)));
}

#[test]
fn jitter_refuses_in_words() {
    let by = json!({"kind": "spread", "hits": {"fixed": 2}, "grid": 4});
    let m = |t: Take| {
        t.validate()
            .and_then(|()| build(&t).map(|_| ()))
            .unwrap_err()
            .message
    };
    let j = json!({"seconds": {"fixed": 0.02}});
    assert!(
        m(rhythm(
            by.clone(),
            json!({"jitter": {"seconds": {"fixed": 0.3}}}),
            1
        ))
        .contains("must be 0 to 0.25")
    );
    assert!(m(rhythm(by.clone(), json!({"jitter": {"seconds": {"bind": {"field": "s.x", "domain": [0.0, 1.0], "range": [0.0, 0.3]}}}}), 1)).contains("must be 0 to 0.25"));
    assert!(
        m(rhythm(
            by.clone(),
            json!({"jitter": {"seconds": {"fixed": 0.1}, "bias_seconds": 0.2}}),
            1
        ))
        .contains("must be -0.1 to 0.1")
    );
    assert!(
        m(rhythm(
            by.clone(),
            json!({"jitter": j, "sampler": {"by": by, "between": "hold"}}),
            1
        ))
        .contains("holds between hits")
    );
    assert!(m(rhythm(by.clone(), json!({"jitter": {"seconds": {"bind": {"field": "s.x", "domain": [0.0, 1.0], "range": [0.0, 0.1]}}}}), 1)).contains("coverage"));
    let mut carry = series(json!({"tie": true}));
    carry["jitter"] = j.clone();
    let one = |tr: Value| {
        take(
            json!([tr]),
            json!([]),
            json!({"root_midi": 48, "scale": FIVE}),
        )
    };
    assert!(m(one(carry)).contains("Carry"));
    let hold = json!({"id": "n", "kind": "drone", "jitter": j,
        "emitter": {"type": "hold", "midi": 36, "field": "s.mode", "level": {"fixed": 0.5}}});
    if let Ok(t) = serde_json::from_value::<Vec<sg_core::take::Track>>(json!([hold])) {
        let mut x = one(series(json!({})));
        x.tracks = t;
        assert!(m(x).contains("only a series, pattern or drums track"));
    }
}

#[test]
fn a_drum_tracks_hits_take_jitter_by_row() {
    let drums = |extra: Value| {
        let mut tr = json!({"id": "d", "kind": "drums", "emitter": {"type": "drums", "length": 4, "cell": {"per_step": 4},
            "rows": [{"id": "k", "drum": "kick", "steps": "x.x."}, {"id": "h", "drum": "hat", "steps": "xxxx"}]}});
        for (k, v) in extra.as_object().unwrap() {
            tr[k] = v.clone();
        }
        build(&take(
            json!([tr]),
            json!([]),
            json!({"root_midi": 48, "scale": FIVE}),
        ))
    };
    let (a, b) = (
        drums(json!({})).unwrap(),
        drums(json!({"jitter": {"seconds": {"fixed": 0.04}}})).unwrap(),
    );
    assert_eq!(a.hits.len(), b.hits.len());
    let ts = |s: &Score, row: &str| -> Vec<f64> {
        s.hits
            .iter()
            .filter(|h| h.row == row)
            .map(|h| h.t)
            .collect()
    };
    for row in ["k", "h"] {
        let (x, y) = (ts(&a, row), ts(&b, row));
        assert!(x.iter().zip(&y).all(|(p, q)| (p - q).abs() <= 0.040_001));
        assert!(x != y);
    }
    let e = drums(
        json!({"jitter": {"seconds": {"bind": {"field": "s.x", "domain": [0.0, 1.0], "range": [0.0, 0.1]}}}}),
    );
    assert!(e.is_err());
}

#[test]
fn a_three_opens_as_a_four_unchanged() {
    let mut doc = serde_json::to_value(rhythm(
        json!({"kind": "spread", "hits": {"fixed": 2}, "grid": 4}),
        json!({}),
        1,
    ))
    .unwrap();
    let now = doc.clone();
    doc["schema"] = json!("sg-take/3");
    sg_core::take::upgrade(&mut doc).unwrap();
    assert_eq!(doc, now);
    doc["schema"] = json!("sg-take/5");
    assert!(
        sg_core::take::upgrade(&mut doc)
            .unwrap_err()
            .message
            .contains("newer version")
    );
}

// ---- sg-take/4: the stepwise upgrade and the one step resolver (0.4 A5a, A5c) ----

#[test]
fn an_old_take_is_carried_forward_one_number_at_a_time_and_a_newer_one_is_refused() {
    for n in 1..=4 {
        let mut doc = json!({"schema": format!("sg-take/{n}"), "id": "t"});
        sg_core::take::upgrade(&mut doc).unwrap();
        assert_eq!(doc["schema"], "sg-take/4");
        assert_eq!(doc["id"], "t", "nothing else changes");
    }
    let mut doc = json!({"schema": "sg-take/5"});
    let e = sg_core::take::upgrade(&mut doc).unwrap_err();
    assert!(e.message.contains("newer version"), "{}", e.message);
    let mut doc = json!({"schema": "sg-take/0"});
    assert!(sg_core::take::upgrade(&mut doc).is_err());
}

#[test]
fn a_label_that_names_two_steps_is_refused_wherever_a_take_uses_it() {
    let mut p = part();
    p.labels[5] = "d1".into(); // "d1" now names steps 1 and 5
    let one = |t: &Take| compile(t, vec![p.clone()]);
    // A region.
    let mut tr = series(json!({}));
    tr["regions"] = json!([{"id": "a", "from": "d1", "to": "d6"}]);
    let t = take(
        json!([tr]),
        json!([]),
        json!({"root_midi": 48, "scale": [0, 2, 4, 7, 9]}),
    );
    let e = one(&t).unwrap_err();
    assert!(
        e.message.contains("more than one step (1 and 5)"),
        "{}",
        e.message
    );
    assert!(e.path.contains("regions[0].from"), "{}", e.path);
    // The play window.
    let mut t = take(
        json!([series(json!({}))]),
        json!([]),
        json!({"root_midi": 48, "scale": [0, 2, 4, 7, 9]}),
    );
    t.clock.play = Some(["d0".into(), "d1".into()]);
    assert!(one(&t).unwrap_err().message.contains("more than one step"));
    // A chord block.
    let t = take(
        json!([series(json!({}))]),
        json!([]),
        json!({"root_midi": 48, "scale": [0, 2, 4, 7, 9], "progression": [{"id": "c1", "from": "d1", "root_offset": 5}]}),
    );
    assert!(one(&t).unwrap_err().message.contains("more than one step"));
    // A label used once in the same table still works.
    let mut tr = series(json!({}));
    tr["regions"] = json!([{"id": "a", "from": "d2", "to": "d4"}]);
    let t = take(
        json!([tr]),
        json!([]),
        json!({"root_midi": 48, "scale": [0, 2, 4, 7, 9]}),
    );
    assert!(one(&t).is_ok());
}

// ---- sg-take/4: faders and pace (0.4 A5d) ----

const PENT: [u8; 5] = [0, 2, 4, 7, 9];

/// One series track, every step, with a strip and a clock as given.
fn faded(strip: Value, clock: Value) -> Result<Score, Error> {
    let mut tr = series(json!({}));
    tr["strip"] = strip;
    let mut t = take(
        json!([tr]),
        json!([]),
        json!({"root_midi": 48, "scale": PENT}),
    );
    let mut c = serde_json::to_value(&t.clock).unwrap();
    for (k, v) in clock.as_object().unwrap() {
        c[k] = v.clone();
    }
    t.clock = serde_json::from_value(c).unwrap();
    t.validate()?;
    build(&t)
}

/// Voice 0's notes: (step, time, gain, brightness).
fn v0(s: &Score) -> Vec<(usize, f64, Option<f64>, Option<f64>)> {
    s.notes
        .iter()
        .filter(|n| n.voice == 0)
        .map(|n| (n.bar, n.t, n.gain, n.bright))
        .collect()
}

#[test]
fn a_pace_stretches_whole_measures_and_moves_no_earlier_note() {
    let even = faded(json!({}), json!({"measure_steps": 4})).unwrap();
    let pace = json!({"drawn": {"points": [["d0", 1.0], ["d4", 3.0]], "ease": "step"}});
    let bent = faded(json!({}), json!({"measure_steps": 4, "pace": pace})).unwrap();
    // Each step's start, from the score's bars.
    let t = |s: &Score| s.bars.iter().map(|b| (b.index, b.t)).collect::<Vec<_>>();
    // The first measure keeps the calendar's pace; the second's steps last three times as long.
    assert_eq!(t(&even), (0..8).map(|b| (b, b as f64)).collect::<Vec<_>>());
    assert_eq!(
        t(&bent),
        vec![
            (0, 0.0),
            (1, 1.0),
            (2, 2.0),
            (3, 3.0),
            (4, 4.0),
            (5, 7.0),
            (6, 10.0),
            (7, 13.0)
        ]
    );
    assert_eq!(bent.bars[5].t, 7.0);
    assert_eq!(bent.bars[5].dur, 3.0);
    // A pace read inside a measure is held from its first step: a point at d6 changes nothing
    // until the next measure.
    let mid = json!({"drawn": {"points": [["d0", 1.0], ["d6", 3.0]], "ease": "step"}});
    let held = faded(json!({}), json!({"measure_steps": 4, "pace": mid})).unwrap();
    assert_eq!(t(&held), t(&even));
}

#[test]
fn a_pace_bound_to_a_field_with_a_gap_is_refused_in_words() {
    // `mode` has no value at d4.
    let pace = json!({"bind": {"field": "s.mode", "domain": [0.0, 2.0], "range": [1.0, 2.0]}});
    let e = faded(json!({}), json!({"pace": pace})).unwrap_err();
    assert!(e.message.contains("no value at step d4"), "{}", e.message);
    assert_eq!(e.path, "take.clock.pace.bind.field");
    // A pace outside 0.25 to 4 is refused before it is read.
    let fast = json!({"drawn": {"points": [["d0", 8.0]]}});
    assert!(faded(json!({}), json!({"pace": fast})).is_err());
}

#[test]
fn a_bound_fade_follows_its_field_and_a_gap_is_silent() {
    let fade = json!({"bind": {"field": "s.mode", "domain": [0.0, 2.0], "range": [0.5, 1.5]}});
    let s = faded(json!({"fade": fade}), json!({})).unwrap();
    let g: Vec<_> = v0(&s).iter().map(|x| (x.0, x.2)).collect();
    // mode: 0 0 1 1 gap 2 2 0
    assert_eq!(
        g,
        vec![
            (0, Some(0.5)),
            (1, Some(0.5)),
            (2, Some(1.0)),
            (3, Some(1.0)),
            (5, Some(1.5)),
            (6, Some(1.5)),
            (7, Some(0.5))
        ]
    );
    // With no fade the gains are the take's own.
    assert!(
        v0(&faded(json!({}), json!({})).unwrap())
            .iter()
            .all(|x| x.2.is_none())
    );
}

#[test]
fn a_drawn_fade_eases_between_points_and_holds_outside_them() {
    let at = |ease: &str| {
        let fade = json!({"drawn": {"points": [["d2", 0.2], ["d6", 1.0]], "ease": ease}});
        v0(&faded(json!({"fade": fade}), json!({})).unwrap())
            .iter()
            .map(|x| x.2.unwrap())
            .collect::<Vec<_>>()
    };
    let close = |a: &[f64], b: &[f64]| {
        a.len() == b.len() && a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-12)
    };
    assert!(
        close(&at("linear"), &[0.2, 0.2, 0.2, 0.4, 0.6, 0.8, 1.0, 1.0]),
        "{:?}",
        at("linear")
    );
    assert!(
        close(&at("step"), &[0.2, 0.2, 0.2, 0.2, 0.2, 0.2, 1.0, 1.0]),
        "{:?}",
        at("step")
    );
    // smooth at a quarter: 0.15625 of the way.
    let sm = at("smooth");
    assert!(
        (sm[3] - (0.2 + 0.8 * 0.15625)).abs() < 1e-12 && (sm[4] - 0.6).abs() < 1e-12,
        "{sm:?}"
    );
}

#[test]
fn a_gate_opens_above_one_place_shuts_below_another_and_ramps() {
    // mode: 0 0 1 1 gap 2 2 0; place: 0 0 .5 .5 - 1 1 0. Opens at d5, shuts at d7.
    let fade = json!({"bind": {"field": "s.mode", "domain": [0.0, 2.0], "range": [1.0, 1.0]},
                      "gate": {"open": 0.75, "close": 0.25}});
    let g: Vec<_> = v0(&faded(json!({"fade": fade}), json!({})).unwrap())
        .iter()
        .map(|x| (x.0, x.2.unwrap()))
        .collect();
    assert_eq!(
        g,
        vec![
            (0, 0.0),
            (1, 0.0),
            (2, 0.0),
            (3, 0.0),
            (5, 1.0),
            (6, 1.0),
            (7, 0.0)
        ]
    );
    // A place between close and open keeps the gate as it was: opened at 0.5, it stays open.
    let fade = json!({"bind": {"field": "s.mode", "domain": [0.0, 2.0], "range": [1.0, 1.0]},
                      "gate": {"open": 0.5, "close": 0.25}});
    let g: Vec<_> = v0(&faded(json!({"fade": fade}), json!({})).unwrap())
        .iter()
        .map(|x| x.2.unwrap())
        .collect();
    assert_eq!(g, vec![0.0, 0.0, 1.0, 1.0, 1.0, 1.0, 0.0]);
    // Flipped, the place is 1 1 .5 .5 - 0 0 1: open from the start, it stays open through the
    // places between close and open, shuts at 0 and opens again at 1.
    let fade = json!({"bind": {"field": "s.mode", "domain": [0.0, 2.0], "range": [1.0, 1.0], "flip": true},
                      "gate": {"open": 0.75, "close": 0.25}});
    let g: Vec<_> = v0(&faded(json!({"fade": fade}), json!({})).unwrap())
        .iter()
        .map(|x| x.2.unwrap())
        .collect();
    assert_eq!(g, vec![1.0, 1.0, 1.0, 1.0, 0.0, 0.0, 1.0]);
    // A ramp of 2 s: the opening step starts at 0 and the next is half way.
    let fade = json!({"bind": {"field": "s.mode", "domain": [0.0, 2.0], "range": [1.0, 1.0]},
                      "gate": {"open": 0.75, "close": 0.25, "ramp_seconds": 2.0}});
    let g: Vec<_> = v0(&faded(json!({"fade": fade}), json!({})).unwrap())
        .iter()
        .map(|x| x.2.unwrap())
        .collect();
    assert_eq!(&g[4..], &[0.0, 0.5, 0.0]);
}

#[test]
fn brightness_follows_its_fader() {
    let br = json!({"drawn": {"points": [["d0", 0.0], ["d7", 0.7]]}});
    let b: Vec<_> = v0(&faded(json!({"bright": br}), json!({})).unwrap())
        .iter()
        .map(|x| x.3.unwrap())
        .collect();
    assert!(
        (b[0] - 0.0).abs() < 1e-12 && (b[7] - 0.7).abs() < 1e-12 && (b[1] - 0.1).abs() < 1e-12,
        "{b:?}"
    );
}

#[test]
fn a_fader_is_bound_or_drawn_and_a_gate_only_on_a_binding() {
    let both = json!({"bind": {"field": "s.mode", "domain": [0.0, 2.0], "range": [0.0, 1.0]},
                      "drawn": {"points": [["d0", 1.0]]}});
    assert!(
        faded(json!({"fade": both}), json!({}))
            .unwrap_err()
            .message
            .contains("not both")
    );
    let gated = json!({"drawn": {"points": [["d0", 1.0]]}, "gate": {"open": 0.5, "close": 0.2}});
    assert!(
        faded(json!({"fade": gated}), json!({}))
            .unwrap_err()
            .message
            .contains("only a bound fader")
    );
    let back = json!({"drawn": {"points": [["d4", 1.0], ["d2", 0.5]]}});
    assert!(
        faded(json!({"fade": back}), json!({}))
            .unwrap_err()
            .message
            .contains("step order")
    );
    let loud = json!({"drawn": {"points": [["d0", 2.5]]}});
    assert!(faded(json!({"fade": loud}), json!({})).is_err());
    let shut = json!({"bind": {"field": "s.mode", "domain": [0.0, 2.0], "range": [0.0, 1.0]}, "gate": {"open": 0.2, "close": 0.5}});
    assert!(
        faded(json!({"fade": shut}), json!({})).is_err(),
        "close above open"
    );
}

// ---- sg-take/4: bass, a region's octave, loops, events within a step (0.4 A5e) ----

#[test]
fn a_bass_drone_moves_by_the_bass_and_no_data_pitch_moves() {
    let prog = |bass: Value| {
        let mut c = json!({"id": "c1", "from": "d4", "root_offset": 7});
        if !bass.is_null() {
            c["bass_offset"] = bass;
        }
        json!({"root_midi": 48, "scale": PENT, "progression": [c]})
    };
    let drone = json!({"id": "b", "kind": "drone", "emitter": {"type": "hold", "midi": 36, "level": {"fixed": 0.5}, "bass": true}});
    let with = |bass: Value| {
        build(&take(
            json!([series(json!({})), drone.clone()]),
            json!([]),
            prog(bass),
        ))
        .unwrap()
    };
    let pitches = |s: &Score| s.drone.iter().map(|d| (d.t, d.midi)).collect::<Vec<_>>();
    // Before the block the bass is the take's root; from it, the block's root, or its own bass.
    let root = with(Value::Null);
    assert!(
        pitches(&root)
            .iter()
            .all(|(t, m)| *m == if *t < 4.0 { 36 } else { 43 }),
        "{:?}",
        pitches(&root)
    );
    let low = with(json!(-5));
    assert!(
        pitches(&low)
            .iter()
            .all(|(t, m)| *m == if *t < 4.0 { 36 } else { 31 }),
        "{:?}",
        pitches(&low)
    );
    // The series track's notes are the same whatever the bass.
    let notes = |s: &Score| s.notes.iter().map(|n| (n.t, n.midi)).collect::<Vec<_>>();
    assert_eq!(notes(&root), notes(&low));
    // A bass needs chords, and does not also follow the root.
    let t = take(
        json!([drone.clone()]),
        json!([]),
        json!({"root_midi": 48, "scale": PENT}),
    );
    assert!(t.validate().unwrap_err().message.contains("needs chords"));
    let mut d = drone.clone();
    d["emitter"]["follow"] = json!(true);
    let t = take(json!([d]), json!([]), prog(Value::Null));
    assert!(t.validate().is_err());
}

#[test]
fn a_regions_octave_moves_only_its_span() {
    let at = |oct: i64| {
        let mut tr = series(json!({}));
        tr["regions"] = json!([{"id": "r", "from": "d2", "to": "d4", "octave": oct}]);
        let s = build(&take(
            json!([tr]),
            json!([]),
            json!({"root_midi": 48, "scale": PENT}),
        ))
        .unwrap();
        s.notes
            .iter()
            .filter(|n| n.voice == 0)
            .map(|n| (n.bar, n.midi))
            .collect::<Vec<_>>()
    };
    let (flat, up) = (at(0), at(1));
    for ((b, m0), (_, m1)) in flat.iter().zip(&up) {
        assert_eq!(
            *m1,
            if (2..=4).contains(b) { m0 + 12 } else { *m0 },
            "step {b}"
        );
    }
    let mut tr = series(json!({}));
    tr["regions"] = json!([{"id": "r", "from": "d2", "to": "d4", "octave": 5}]);
    assert!(
        take(
            json!([tr]),
            json!([]),
            json!({"root_midi": 48, "scale": PENT})
        )
        .validate()
        .is_err()
    );
}

#[test]
fn loops_are_checked_by_label_and_play_nothing() {
    let mut t = take(
        json!([series(json!({}))]),
        json!([]),
        json!({"root_midi": 48, "scale": PENT}),
    );
    let plain = build(&t).unwrap();
    t.loops =
        serde_json::from_value(json!([{"id": "a", "name": "spring", "from": "d1", "to": "d3"}]))
            .unwrap();
    t.validate().unwrap();
    assert_eq!(
        serde_json::to_string(&build(&t).unwrap().notes).unwrap(),
        serde_json::to_string(&plain.notes).unwrap()
    );
    t.loops = serde_json::from_value(json!([{"id": "a", "from": "d3", "to": "d1"}])).unwrap();
    assert!(build(&t).unwrap_err().message.contains("forward"));
    t.loops = serde_json::from_value(json!([{"id": "a", "from": "d9", "to": "d1"}])).unwrap();
    assert!(
        build(&t)
            .unwrap_err()
            .message
            .contains("no step is labelled d9")
    );
}

#[test]
fn the_loop_span_is_kept_by_label_and_scores_nothing() {
    let mut t = take(
        json!([series(json!({}))]),
        json!([]),
        json!({"root_midi": 48, "scale": PENT}),
    );
    let plain = serde_json::to_string(&build(&t).unwrap()).unwrap();
    let span = |a: &str, b: &str| Some([a.to_string(), b.to_string()]);
    for on in [true, false] {
        t.loop_span = span("d1", "d3");
        t.loop_on = on;
        t.validate().unwrap();
        assert_eq!(serde_json::to_string(&build(&t).unwrap()).unwrap(), plain);
        // Off is left out of the take, so a take saved with the loop off reads as before.
        let back = serde_json::to_value(&t).unwrap();
        assert_eq!(back["loop_span"], json!(["d1", "d3"]));
        assert_eq!(back.get("loop_on").is_some(), on);
        assert_eq!(serde_json::from_value::<Take>(back).unwrap(), t);
    }
    t.loop_span = span("d3", "d1");
    assert!(build(&t).unwrap_err().message.contains("forward"));
    t.loop_span = span("d9", "d1");
    let e = build(&t).unwrap_err();
    assert!(e.path.contains("take.loop_span[0]") && e.message.contains("no step is labelled d9"));
}

#[test]
fn events_within_a_step_go_together_or_in_order_and_invent_no_time() {
    let at = |within: Value| {
        let mut e = json!({"type": "events", "table": "up", "velocity": {"fixed": 0.4}, "ring_seconds": 1.0});
        if !within.is_null() {
            e["within"] = within;
        }
        let t = take(
            json!([{"id": "e", "kind": "bell", "emitter": e}]),
            json!([{"op": "crossings", "id": "up", "of": "s.x", "above": 0.5}]),
            json!({"root_midi": 48, "scale": [0]}),
        );
        // Both voices cross 0.5 in step 2, so that step holds two events.
        let mut p = part();
        p.voice_fields.get_mut("x").unwrap()[1] = vec![0.1, 0.2, 0.9, 0.95, 0.4, 0.3, 0.2, 0.1]
            .into_iter()
            .map(Some)
            .collect();
        let s = compile(&t, vec![p]).unwrap();
        s.notes.iter().map(|n| (n.bar, n.t)).collect::<Vec<_>>()
    };
    let own = at(Value::Null);
    assert_eq!(own.iter().filter(|(b, _)| *b == 2).count(), 2, "{own:?}");
    let together = at(json!("together"));
    assert!(
        together.iter().all(|(b, t)| *t == *b as f64),
        "{together:?}"
    );
    let ordered = at(json!("in_order"));
    assert_eq!(ordered.len(), own.len());
    let mut per: BTreeMap<usize, Vec<f64>> = BTreeMap::new();
    for (b, t) in &ordered {
        per.entry(*b).or_default().push(t - *b as f64);
    }
    for (b, fr) in per {
        let mut fr = fr;
        fr.sort_by(f64::total_cmp);
        let n = fr.len() as f64;
        let want: Vec<f64> = (0..fr.len()).map(|k| k as f64 / n).collect();
        assert_eq!(fr, want, "step {b}");
    }
}

// ---- after a review of the made parts ----

#[test]
fn a_paced_last_measure_cut_short_keeps_its_slots_even() {
    // 8 steps in measures of 3: the last measure (d6, d7) is cut short. A pace of 1 everywhere
    // must place every slot where the even timeline does.
    let pat = json!({"id": "p", "kind": "drum", "emitter": {"type": "pattern", "gate": "s.x",
        "register": {"order": "listed", "spacing_degrees": 0}, "velocity": {"fixed": 0.6}, "hits": {"fixed": 3}, "grid": 3, "ring_slots": 0.5}});
    let mk = |pace: Option<Value>| {
        let mut t = take(
            json!([pat.clone()]),
            json!([]),
            json!({"root_midi": 48, "scale": PENT}),
        );
        let mut c = serde_json::to_value(&t.clock).unwrap();
        c["measure_steps"] = json!(3);
        if let Some(p) = pace {
            c["pace"] = p;
        }
        t.clock = serde_json::from_value(c).unwrap();
        build(&t).unwrap()
    };
    let times = |s: &Score| s.notes.iter().map(|n| (n.t, n.dur)).collect::<Vec<_>>();
    let even = mk(None);
    let one = mk(Some(json!({"drawn": {"points": [["d0", 1.0]]}})));
    assert_eq!(times(&even), times(&one));
    assert!(times(&one).iter().all(|(t, _)| *t >= 0.0));
}

#[test]
fn events_in_order_spread_only_the_events_the_track_sounds() {
    let mut p = part();
    p.voice_fields.get_mut("x").unwrap()[1] = vec![0.1, 0.2, 0.9, 0.95, 0.4, 0.3, 0.2, 0.1]
        .into_iter()
        .map(Some)
        .collect();
    // Step 2 has two events, one a voice; a `when` on the voice field keeps only voice b's.
    let t = take(
        json!([{"id": "e", "kind": "bell", "when": {"field": "s.x", "op": ">=", "value": 0.85},
                "emitter": {"type": "events", "table": "up", "velocity": {"fixed": 0.4}, "ring_seconds": 1.0, "within": "in_order"}}]),
        json!([{"op": "crossings", "id": "up", "of": "s.x", "above": 0.5}]),
        json!({"root_midi": 48, "scale": [0]}),
    );
    let s = compile(&t, vec![p]).unwrap();
    let at2: Vec<f64> = s.notes.iter().filter(|n| n.bar == 2).map(|n| n.t).collect();
    assert_eq!(at2, vec![2.0], "the one sounding event starts its step");
}

#[test]
fn a_take_with_its_lead_in_lasts_at_most_an_hour_paced_or_not() {
    use super::timeline::Timeline;
    // 60 steps of 60 s: an hour exactly is kept; a minute's lead-in on top is refused.
    let ok = super::within_limit(Timeline::even(0.0, 60.0, &(0..60), 1), &(0..60), 0.0, "p");
    assert!(ok.is_ok());
    // An ending's held second on top of the hour is refused too.
    assert!(
        super::within_limit(Timeline::even(0.0, 60.0, &(0..60), 1), &(0..60), 1.0, "p").is_err()
    );
    let e = super::within_limit(Timeline::even(60.0, 60.0, &(0..60), 1), &(0..60), 0.0, "p")
        .unwrap_err();
    assert!(
        e.message.contains("lasts 3660 s; the limit is 3600 s"),
        "{}",
        e.message
    );
    // Paced: 60 steps at 61 s.
    let tl = Timeline::paced(0.0, 1.0, &(0..60), 1, &[61.0; 60]);
    assert!(super::within_limit(tl, &(0..60), 0.0, "p").is_err());
    // Through a take: 8 steps of 60 s at pace 4 with a minute's lead-in is 1,980 s, kept.
    let c = json!({"step_seconds": 60.0, "lead_in_seconds": 60.0, "pace": {"drawn": {"points": [["d0", 4.0]]}}});
    assert!(faded(json!({}), c).is_ok());
}

#[test]
fn bright_on_drums_and_octave_with_carry_are_refused_and_a_schema_is_spelled_plainly() {
    let drums = json!({"id": "d", "kind": "drums", "strip": {"bright": {"drawn": {"points": [["d0", 0.5]]}}},
        "emitter": {"type": "drums", "rows": []}});
    let t: Result<Take, _> = serde_json::from_value(json!({
        "schema": "sg-take/4", "id": "t", "shapers": [{"kind": "daily_series", "id": "s", "source": "src", "variable": "x", "gauges": ["a", "b"], "year": 2024}],
        "clock": {"step_seconds": 1.0, "lead_in_seconds": 0.0}, "harmony": {"root_midi": 48, "scale": PENT},
        "derive": [], "tracks": [drums], "bars": {"values": "s.x", "coverage": "s.x"}}));
    if let Ok(t) = t {
        assert!(t.validate().unwrap_err().message.contains("no brightness"));
    }
    let mut tr = series(json!({"tie": true}));
    tr["regions"] = json!([{"id": "r", "from": "d2", "to": "d4", "octave": 1}]);
    let t = take(
        json!([tr]),
        json!([]),
        json!({"root_midi": 48, "scale": PENT}),
    );
    assert!(t.validate().unwrap_err().message.contains("Carry"));
    for s in ["sg-take/04", "sg-take/+4", "sg-take/", "sg-take/4.0"] {
        let mut doc = json!({"schema": s});
        assert!(sg_core::take::upgrade(&mut doc).is_err(), "{s}");
    }
    let mut doc = json!({"schema": "sg-take/4294967296"});
    assert!(
        sg_core::take::upgrade(&mut doc)
            .unwrap_err()
            .message
            .contains("newer")
    );
}

/// A take with an opening and an ending (sg-take/4), four steps a measure.
fn spanned(opening: Value, ending: Value) -> Result<Score, Error> {
    spanned_by(4, opening, ending)
}

fn spanned_by(measure: usize, opening: Value, ending: Value) -> Result<Score, Error> {
    let mut t = take(
        json!([series(json!({}))]),
        json!([]),
        json!({"root_midi": 48, "scale": PENT}),
    );
    let mut v = serde_json::to_value(&t).unwrap();
    v["clock"]["measure_steps"] = json!(measure);
    if !opening.is_null() {
        v["opening"] = opening;
    }
    if !ending.is_null() {
        v["ending"] = ending;
    }
    t = serde_json::from_value(v).map_err(|e| Error::invalid("take", e.to_string()))?;
    t.validate()?;
    build(&t)
}

#[test]
fn an_opening_holds_the_first_chord_with_no_pulse_and_moves_the_data_later() {
    let base = spanned(Value::Null, Value::Null).unwrap();
    let open = spanned(json!({"seconds": 4.0}), Value::Null).unwrap();
    // Every note and bar is the same, 4 s later.
    assert_eq!(base.notes.len(), open.notes.len());
    for (a, b) in base.notes.iter().zip(&open.notes) {
        assert_eq!((a.t + 4.0, a.midi, a.vel), (b.t, b.midi, b.vel));
    }
    for (a, b) in base.bars.iter().zip(&open.bars) {
        assert_eq!(a.t + 4.0, b.t);
    }
    // The opening: the root, the fifth and the third an octave up, held from 0 to 4 s, on no
    // track; nothing below the root and no note or hit inside it.
    let held: Vec<_> = open.drone.iter().filter(|d| d.track.is_none()).collect();
    assert_eq!(
        held.iter()
            .map(|d| (d.t, d.dur, d.midi))
            .collect::<Vec<_>>(),
        vec![(0.0, 4.0, 48), (0.0, 4.0, 55), (0.0, 4.0, 64)]
    );
    assert!(open.notes.iter().all(|n| n.t >= 4.0) && open.hits.is_empty());
    assert_eq!(open.duration, base.duration + 4.0);
}

#[test]
fn an_ending_slows_the_last_measure_to_twice_then_holds_the_last_chord() {
    let base = spanned(Value::Null, Value::Null).unwrap();
    let end = spanned(Value::Null, json!({"seconds": 6.0, "chord": [0, 12]})).unwrap();
    // The first measure keeps its pace; the last (d4 to d7) is twice as long.
    let durs = |s: &Score| s.bars.iter().map(|b| b.dur).collect::<Vec<_>>();
    assert_eq!(durs(&base), vec![1.0; 8]);
    assert_eq!(durs(&end), vec![1.0, 1.0, 1.0, 1.0, 2.0, 2.0, 2.0, 2.0]);
    // Then its own chord, held from the end of the last step (12 s) for 6 s.
    let held: Vec<_> = end.drone.iter().filter(|d| d.track.is_none()).collect();
    assert_eq!(
        held.iter()
            .map(|d| (d.t, d.dur, d.midi))
            .collect::<Vec<_>>(),
        vec![(12.0, 6.0, 48), (12.0, 6.0, 60)]
    );
    assert!(end.duration >= 12.0 + 6.0 + 3.0);
    // Notes before the slowing do not move.
    for (a, b) in base.notes.iter().zip(&end.notes).filter(|(a, _)| a.t < 4.0) {
        assert_eq!(a.t, b.t);
    }
}

#[test]
fn an_ending_inside_a_measure_slows_at_least_four_played_steps() {
    // Six steps a measure over eight: the take ends two steps into its second measure, so the
    // measure before slows too (by half), and the last two steps to twice.
    let end = spanned_by(6, Value::Null, json!({"seconds": 6.0, "chord": [0, 12]})).unwrap();
    let durs: Vec<f64> = end.bars.iter().map(|b| b.dur).collect();
    assert_eq!(durs, vec![1.5, 1.5, 1.5, 1.5, 1.5, 1.5, 2.0, 2.0]);
}

#[test]
fn an_opening_or_ending_out_of_range_is_refused_in_words() {
    let e = spanned(json!({"seconds": 0.5}), Value::Null).unwrap_err();
    assert!(e.message.contains("must be 1 to 30"), "{}", e.message);
    let e = spanned(Value::Null, json!({"seconds": 4.0, "chord": [0, 40]})).unwrap_err();
    assert!(
        e.message.contains("has no bass") || e.message.contains("0 to 36"),
        "{}",
        e.message
    );
    let e = spanned(json!({"seconds": 4.0, "chord": []}), Value::Null).unwrap_err();
    assert!(e.message.contains("1 to 6 notes"), "{}", e.message);
}

#[test]
fn a_jitter_spread_of_half_a_step_or_more_is_refused_on_the_step_it_meets() {
    let by = json!({"kind": "spread", "hits": {"fixed": 8}, "grid": 16});
    let j = |x: Value, step: f64| {
        let mut t = rhythm(by.clone(), json!({"jitter": x}), 1);
        t.clock.step_seconds = step;
        t
    };
    // Steps of 0.4 s: a spread just under half a step is kept; half a step, or a lean that
    // makes it so, is refused in words naming the step.
    assert!(build(&j(json!({"seconds": {"fixed": 0.19}}), 0.4)).is_ok());
    let e = build(&j(json!({"seconds": {"fixed": 0.2}}), 0.4)).unwrap_err();
    assert!(
        e.message
            .contains("keep the spread under half a step (0.200 s)")
            && e.message.contains("step d0"),
        "{}",
        e.message
    );
    assert!(
        build(&j(
            json!({"seconds": {"fixed": 0.12}, "bias_seconds": 0.08}),
            0.4
        ))
        .is_err()
    );
    // A pace that quickens a measure to a quarter step refuses a spread the even steps allow.
    let mut t = j(json!({"seconds": {"fixed": 0.2}}), 1.0);
    assert!(build(&t).is_ok());
    let mut c = serde_json::to_value(&t.clock).unwrap();
    c["measure_steps"] = json!(4);
    c["pace"] = json!({"drawn": {"points": [["d0", 1.0], ["d4", 0.25]], "ease": "step"}});
    t.clock = serde_json::from_value(c).unwrap();
    let e = build(&t).unwrap_err();
    assert!(e.message.contains("step d4"), "{}", e.message);
}

// ---- 0.4.5: the whole mix ----

/// The faded take with a whole mix as given.
fn mixed(mix: Value) -> Result<Score, Error> {
    let mut tr = series(json!({}));
    tr["strip"] = json!({});
    let mut t = take(
        json!([tr]),
        json!([]),
        json!({"root_midi": 48, "scale": PENT}),
    );
    t.mix = serde_json::from_value(mix).map_err(|e| Error::invalid("take.mix", e.to_string()))?;
    t.validate()?;
    build(&t)
}

#[test]
fn the_mix_line_is_the_fader_at_each_played_step_and_a_gap_writes_no_point() {
    // mode: 0 0 1 1 gap 2 2 0, so the filter is 0 0 .5 .5 - 1 1 0.
    let f = json!({"bind": {"field": "s.mode", "domain": [0.0, 2.0], "range": [0.0, 1.0]}});
    let s = mixed(json!({"filter": f})).unwrap();
    let line = s.mix.as_ref().unwrap().filter.clone();
    // One point where the value changes, at its step's start; none at the gap (d4, 4 s).
    assert_eq!(
        line,
        vec![[0.0, 0.0], [2.0, 0.5], [5.0, 1.0], [7.0, 0.0]],
        "{line:?}"
    );
    // The line equals the same fader as a track's brightness, at every played step with a value.
    let br = faded(json!({"bright": f}), json!({})).unwrap();
    for (bar, t, _, b) in v0(&br) {
        let held = line.iter().rev().find(|p| p[0] <= t).unwrap()[1];
        assert_eq!(Some(held), b, "step {bar}");
    }
    // A drawn line eases as a drawn fader does, and holds past its last point.
    let d = json!({"drawn": {"points": [["d2", 0.2], ["d6", 1.0]]}});
    let s = mixed(json!({"filter": d})).unwrap();
    let line = &s.mix.as_ref().unwrap().filter;
    let want = [[0.0, 0.2], [3.0, 0.4], [4.0, 0.6], [5.0, 0.8], [6.0, 1.0]];
    assert!(
        line.len() == want.len()
            && line
                .iter()
                .zip(&want)
                .all(|(a, b)| a[0] == b[0] && (a[1] - b[1]).abs() < 1e-12),
        "{line:?}"
    );
}

#[test]
fn a_take_without_a_mix_scores_as_before_and_resonance_is_left_out_at_0() {
    let plain = faded(json!({}), json!({})).unwrap();
    assert!(plain.mix.is_none());
    let bytes = serde_json::to_string(&plain).unwrap();
    assert!(
        !bytes.contains("\"mix\""),
        "no mix key in a score without one"
    );
    // A take with no mix keeps its bytes too.
    let mut tr = series(json!({}));
    tr["strip"] = json!({});
    let t = take(
        json!([tr]),
        json!([]),
        json!({"root_midi": 48, "scale": PENT}),
    );
    assert!(!serde_json::to_string(&t).unwrap().contains("\"mix\""));
    // A drawn mix leaves every event as it was: the mix acts in the player, not on the notes.
    let d = json!({"drawn": {"points": [["d0", 0.3]]}});
    let s = mixed(json!({"filter": d})).unwrap();
    assert_eq!(s.notes, plain.notes);
    assert_eq!(s.bars, plain.bars);
    let j = serde_json::to_value(&s).unwrap();
    assert_eq!(j["mix"], json!({"filter": [[0.0, 0.3]]}));
    let s = mixed(json!({"filter": d, "resonance": 0.4})).unwrap();
    assert_eq!(
        serde_json::to_value(&s).unwrap()["mix"]["resonance"],
        json!(0.4)
    );
    let back: sg_core::take::Mix =
        serde_json::from_value(json!({"filter": d, "resonance": 0.0})).unwrap();
    assert!(!serde_json::to_string(&back).unwrap().contains("resonance"));
}

#[test]
fn a_mix_is_checked_as_a_fader_and_its_resonance_in_range() {
    let d = json!({"drawn": {"points": [["d0", 0.3]]}});
    let e = mixed(json!({"filter": {"drawn": {"points": [["d0", 1.5]]}}})).unwrap_err();
    assert!(e.path.starts_with("take.mix.filter"), "{e:?}");
    let e = mixed(json!({"filter": d, "resonance": 2.0})).unwrap_err();
    assert_eq!(e.path, "take.mix.resonance");
    let e = mixed(json!({"filter": {}})).unwrap_err();
    assert!(e.message.contains("not both or neither"), "{e:?}");
    assert!(
        mixed(json!({"resonance": 0.5})).is_err(),
        "a mix holds a filter"
    );
    assert!(
        mixed(json!({"filter": d, "echo": 1})).is_err(),
        "no unknown fields"
    );
}

// ---- 0.4.5: how the chords move (harmony.lead) ----

/// The steps' (root, scale) for a run of block roots, each one step long.
fn blocks(roots: &[u8], scale: &[u8]) -> Vec<(u8, Vec<u8>)> {
    roots.iter().map(|r| (*r, scale.to_vec())).collect()
}

/// Every degree's movement at each change of block, summed: one octave of degrees, 0 to n - 1.
fn movement(m: &[(u8, Vec<u8>)]) -> u32 {
    m.windows(2)
        .map(|w| {
            (0..w[1].1.len())
                .map(|d| {
                    let a = i32::from(crate::util::degree_midi(w[0].0, &w[0].1, d));
                    let b = i32::from(crate::util::degree_midi(w[1].0, &w[1].1, d));
                    (a - b).unsigned_abs()
                })
                .sum::<u32>()
        })
        .sum()
}

fn pitch_classes(m: &(u8, Vec<u8>)) -> std::collections::BTreeSet<u8> {
    (0..m.1.len())
        .map(|d| crate::util::degree_midi(m.0, &m.1, d) % 12)
        .collect()
}

#[test]
fn chords_the_short_way_move_less_than_by_root_and_keep_each_blocks_tones() {
    use sg_core::take::Lead;
    const TRIAD: [u8; 3] = [0, 4, 7];
    const MAJOR: [u8; 7] = [0, 2, 4, 5, 7, 9, 11];
    // I IV V I on C (48). By root every tone moves 5, 2, then 7 semitones. The short way, worked
    // by hand: F is nearest at 53 (41 is 7 away, 65 is 12), G at 55 (43 is 12, 67 is 12), and C
    // at 60 (48 is 7 away, 60 is 5), so every tone moves 5, 2, then 5.
    let i_iv_v_i = [48, 53, 55, 48];
    for (scale, by_root, nearest) in [(&TRIAD[..], 42, 36), (&MAJOR[..], 98, 84)] {
        let m = blocks(&i_iv_v_i, scale);
        let led = voiced(Lead::Nearest, &m);
        assert_eq!(
            led.iter().map(|x| x.0).collect::<Vec<_>>(),
            vec![48, 53, 55, 60]
        );
        assert_eq!(movement(&m), by_root, "by root, {scale:?}");
        assert_eq!(movement(&led), nearest, "the short way, {scale:?}");
        assert!(nearest < by_root);
        // Each block keeps its pitch classes, and its root is the chord's root.
        for (a, b) in m.iter().zip(led.iter()) {
            assert_eq!(pitch_classes(a), pitch_classes(b));
            assert_eq!(a.0 % 12, b.0 % 12);
        }
        // By root is the harmony unchanged.
        assert_eq!(&voiced(Lead::Root, &m)[..], &m[..]);
    }
    // I V: the short way goes down a fourth (43), not up a fifth: every tone moves 5, not 7.
    let m = blocks(&[48, 55], &TRIAD);
    let led = voiced(Lead::Nearest, &m);
    assert_eq!(led[1].0, 43);
    assert_eq!((movement(&m), movement(&led)), (21, 15));
    // A run of steps in one block is one block: every step of it is placed alike.
    let m = blocks(&[48, 48, 55, 55, 55, 48], &TRIAD);
    let led = voiced(Lead::Nearest, &m);
    assert_eq!(
        led.iter().map(|x| x.0).collect::<Vec<_>>(),
        vec![48, 48, 43, 43, 43, 48]
    );
    // A tie keeps the root where it is: a tritone (6 semitones) up stays up.
    let placed = |roots: &[u8], scale: &[u8]| -> Vec<u8> {
        voiced(Lead::Nearest, &blocks(roots, scale))
            .iter()
            .map(|x| x.0)
            .collect()
    };
    assert_eq!(placed(&[48, 54], &TRIAD), vec![48, 54]);
    // A placing that takes the block's octave out of 0 to 127 is skipped.
    assert_eq!(
        placed(&[120, 110], &[0, 7]),
        vec![120, 110],
        "122 + 7 is past 127"
    );
    assert_eq!(placed(&[0, 11], &[0, 7]), vec![0, 11], "-1 is below 0");
    assert_eq!(placed(&[3, 13], &[0, 7]), vec![3, 1]);
}

/// A take with a series track on degree 0 and a following drone, I IV V I by step.
fn led_take(lead: Option<&str>, changes: bool) -> Take {
    let mut h = if changes {
        // mode: 0 0 1 1 gap 2 2 0: C, C, F, F, C (a gap is mode 0), G, G, C.
        json!({"root_midi": 48, "scale": [0, 4, 7], "changes": {"field": "s.mode", "edges": [1.0, 2.0],
            "modes": [{"id": "i", "scale": [0, 4, 7]}, {"id": "iv", "root_offset": 5, "scale": [0, 4, 7]},
                      {"id": "v", "root_offset": 7, "scale": [0, 4, 7]}]}})
    } else {
        json!({"root_midi": 48, "scale": [0, 4, 7], "progression": [
            {"id": "i", "from": "d0"}, {"id": "iv", "from": "d2", "root_offset": 5},
            {"id": "v", "from": "d4", "root_offset": 7}, {"id": "i2", "from": "d6"}]})
    };
    if let Some(l) = lead {
        h["lead"] = json!(l);
    }
    let tracks = json!([series(json!({"degree": {"fixed": 0.0}})),
        {"id": "bed", "kind": "drone", "emitter": {"type": "hold", "midi": 36, "level": {"fixed": 0.2}, "follow": true}},
        {"id": "low", "kind": "drone", "emitter": {"type": "hold", "midi": 36, "level": {"fixed": 0.2}, "bass": true}}]);
    take(tracks, json!([]), h)
}

fn v0_midi(s: &Score) -> Vec<u8> {
    (0..8)
        .map(|b| {
            s.notes
                .iter()
                .find(|n| n.bar == b && n.voice == 0)
                .map_or(0, |n| n.midi)
        })
        .collect()
}

#[test]
fn the_short_way_moves_the_data_pitches_only_and_a_take_without_lead_keeps_its_bytes() {
    let root = build(&led_take(None, false)).unwrap();
    let near = build(&led_take(Some("nearest"), false)).unwrap();
    assert_eq!(v0_midi(&root), vec![48, 48, 53, 53, 55, 55, 48, 48]);
    assert_eq!(v0_midi(&near), vec![48, 48, 53, 53, 55, 55, 60, 60]);
    // The drones that follow the chord and the bass keep the true root.
    assert_eq!(
        serde_json::to_value(&root.drone).unwrap(),
        serde_json::to_value(&near.drone).unwrap()
    );
    // Lead absent and lead "root" score alike, and "root" is left out of the take.
    let explicit = led_take(Some("root"), false);
    assert!(
        !serde_json::to_string(&explicit)
            .unwrap()
            .contains("\"lead\"")
    );
    assert_eq!(
        serde_json::to_string(&build(&explicit).unwrap()).unwrap(),
        serde_json::to_string(&root).unwrap()
    );
    assert!(
        serde_json::to_string(&led_take(Some("nearest"), false))
            .unwrap()
            .contains("\"lead\":\"nearest\"")
    );
    // Under changes too: C C F F C G G C; the short way puts G down (43), then C back (48).
    let root = build(&led_take(None, true)).unwrap();
    let near = build(&led_take(Some("nearest"), true)).unwrap();
    assert_eq!(v0_midi(&root)[5..7], [55, 55]);
    assert_eq!(v0_midi(&near), vec![48, 48, 53, 53, 48, 43, 43, 48]);
    assert_eq!(
        serde_json::to_value(&root.drone).unwrap(),
        serde_json::to_value(&near.drone).unwrap()
    );
    // An unknown lead is refused.
    let mut h = serde_json::to_value(&led_take(None, false).harmony).unwrap();
    h["lead"] = json!("inversion");
    assert!(serde_json::from_value::<sg_core::take::Harmony>(h).is_err());
}

#[test]
fn the_short_way_starts_at_the_first_played_step() {
    // C C F F G G C C, played from d6: the chain starts there, so the first C heard keeps its
    // true root (48), not the 60 the chain over the whole table gives it. From d4, G is first and
    // keeps 55; C then goes up to 60, as over the whole table.
    let played = |from: &str| {
        let mut t = led_take(Some("nearest"), false);
        let mut c = serde_json::to_value(&t.clock).unwrap();
        c["play"] = json!([from, "d7"]);
        t.clock = serde_json::from_value(c).unwrap();
        let s = build(&t).unwrap();
        let mut m: Vec<(usize, u8)> = s
            .notes
            .iter()
            .filter(|n| n.voice == 0)
            .map(|n| (n.bar, n.midi))
            .collect();
        m.sort_unstable();
        m.dedup();
        m.into_iter().map(|x| x.1).collect::<Vec<_>>()
    };
    assert_eq!(played("d6"), vec![48, 48]);
    assert_eq!(played("d4"), vec![55, 55, 60, 60]);
}

#[test]
fn a_region_with_its_own_harmony_keeps_its_root_under_the_short_way() {
    let mut t = led_take(Some("nearest"), false);
    let mut tr = serde_json::to_value(&t.tracks[0]).unwrap();
    tr["regions"] = json!([{"id": "r", "from": "d6", "to": "d7", "harmony": {"root_offset": 0, "scale": [0, 4, 7]}}]);
    t.tracks[0] = serde_json::from_value(tr).unwrap();
    let s = build(&t).unwrap();
    assert_eq!(v0_midi(&s)[6..], [48, 48], "the region keeps by root");
}

// ---- 0.4.5: the space (mix.space) ----

/// A series track (two voices; voice b has a gap at d3) and a drum track over d2 to d7, with a
/// whole mix as given; `mute` mutes both tracks.
fn spaced(mix: Value, mute: bool) -> Result<Score, Error> {
    let mut tr = series(json!({}));
    tr["strip"] = json!({"mute": mute});
    let dr = json!({"id": "dr", "kind": "kit", "strip": {"mute": mute}, "emitter": {"type": "drums", "length": 4, "rows": [
        {"id": "k", "drum": "kick", "steps": "x.xx"}]}});
    let mut t = take(
        json!([tr, dr]),
        json!([]),
        json!({"root_midi": 48, "scale": PENT}),
    );
    let mut c = serde_json::to_value(&t.clock).unwrap();
    c["play"] = json!(["d2", "d7"]);
    t.clock = serde_json::from_value(c).unwrap();
    t.mix = serde_json::from_value(mix).map_err(|e| Error::invalid("take.mix", e.to_string()))?;
    t.validate()?;
    build(&t)
}

/// The space at each played step worked by the test from the score's own notes and hits: counted
/// by each event's step, as a share of the busiest, flipped, a mean over `w` steps each side, then
/// placed in [lo, hi]; six places at each stage.
fn density_by_hand(s: &Score, flip: bool, w: usize, lo: f64, hi: f64) -> Vec<f64> {
    let r6 = |x: f64| (x * 1e6).round() / 1e6;
    let n = s.bars.len();
    let mut c = vec![0u32; n];
    for b in s
        .notes
        .iter()
        .map(|x| x.bar)
        .chain(s.hits.iter().map(|h| h.bar))
    {
        c[b] += 1;
    }
    let most = f64::from(*c.iter().max().unwrap());
    let u: Vec<f64> = c
        .iter()
        .map(|x| {
            let v = r6(f64::from(*x) / most);
            if flip { r6(1.0 - v) } else { v }
        })
        .collect();
    (0..n)
        .map(|b| {
            let (a, z) = (b.saturating_sub(w), (b + w).min(n - 1));
            r6(lo + (hi - lo) * r6(u[a..=z].iter().sum::<f64>() / (z - a + 1) as f64))
        })
        .collect()
}

/// The line as one value a played step: the last point at or before each step's start.
fn line_at_steps(s: &Score, line: &[[f64; 2]]) -> Vec<f64> {
    s.bars
        .iter()
        .map(|b| line.iter().rev().find(|p| p[0] <= b.t).unwrap()[1])
        .collect()
}

#[test]
fn the_space_follows_the_takes_density_counted_from_its_notes_and_hits() {
    for (flip, w, lo, hi) in [
        (false, 0, 0.0, 1.0),
        (true, 0, 0.2, 1.0),
        (true, 1, 0.2, 0.9),
        (true, 16, 0.0, 1.0),
    ] {
        let m = json!({"space": {"density": {"flip": flip, "range": [lo, hi], "smooth_steps": w}}});
        let s = spaced(m, false).unwrap();
        assert_eq!(s.bars.len(), 6, "a play window of six steps");
        assert!(s.notes.iter().any(|n| n.bar == 1) && !s.hits.is_empty());
        let line = s.mix.as_ref().unwrap().space.clone();
        let want = density_by_hand(&s, flip, w, lo, hi);
        assert_eq!(
            line_at_steps(&s, &line),
            want,
            "flip {flip}, smooth {w}: {line:?}"
        );
        // One point where the value changes, at its step's start, and none elsewhere.
        assert!(line.windows(2).all(|p| p[0][1] != p[1][1]));
        assert_eq!(line[0][0], s.bars[0].t);
        assert!(line.iter().all(|p| s.bars.iter().any(|b| b.t == p[0])));
    }
    // The busy steps differ from the quiet ones: d3's gap in voice b makes it quieter.
    let s = spaced(json!({"space": {"density": {"flip": true}}}), false).unwrap();
    assert!(line_at_steps(&s, &s.mix.as_ref().unwrap().space)[1] > 0.0);
    // Every track muted: nothing to count, no busiest step, no division by zero, no points.
    let s = spaced(
        json!({"space": {"density": {"flip": true, "range": [0.2, 1.0]}}}),
        true,
    )
    .unwrap();
    assert!(s.notes.is_empty() && s.hits.is_empty());
    let mx = s.mix.as_ref().unwrap();
    assert!(mx.space.is_empty() && mx.filter.is_empty());
    let j = serde_json::to_value(&s).unwrap();
    assert_eq!(
        j["mix"],
        json!({}),
        "no space points and no filter: neither key"
    );
}

#[test]
fn a_space_fader_is_a_line_as_the_filter_and_a_space_is_checked() {
    let d = json!({"drawn": {"points": [["d2", 0.0], ["d7", 1.0]]}});
    let s = spaced(json!({"space": d}), false).unwrap();
    let j = serde_json::to_value(&s).unwrap();
    assert!(j["mix"].get("filter").is_none(), "{}", j["mix"]);
    assert_eq!(j["mix"]["space"].as_array().unwrap().len(), 6);
    assert_eq!(j["mix"]["space"][0], json!([s.bars[0].t, 0.0]));
    // A filter and a space together; a filter alone keeps M1's line and has no space key.
    let s = spaced(json!({"filter": d, "space": {"density": {}}}), false).unwrap();
    assert!(
        !s.mix.as_ref().unwrap().filter.is_empty() && !s.mix.as_ref().unwrap().space.is_empty()
    );
    let s = spaced(json!({"filter": d}), false).unwrap();
    assert!(
        serde_json::to_value(&s).unwrap()["mix"]
            .get("space")
            .is_none()
    );
    // Density's defaults: no flip, the full range, no smoothing; they round-trip as given.
    let back: sg_core::take::Mix =
        serde_json::from_value(json!({"space": {"density": {}}})).unwrap();
    assert_eq!(
        serde_json::to_value(&back).unwrap(),
        json!({"space": {"density": {"flip": false, "range": [0.0, 1.0], "smooth_steps": 0}}})
    );
    for (bad, at) in [
        (
            json!({"space": {"density": {"range": [0.0, 1.5]}}}),
            "take.mix.space.density.range[1]",
        ),
        (
            json!({"space": {"density": {"range": [-0.1, 1.0]}}}),
            "take.mix.space.density.range[0]",
        ),
        (
            json!({"space": {"density": {"smooth_steps": 17}}}),
            "take.mix.space.density.smooth_steps",
        ),
        (
            json!({"space": {"drawn": {"points": [["d2", 1.2]]}}}),
            "take.mix.space",
        ),
        (json!({"resonance": 0.2}), "take.mix"),
    ] {
        let e = spaced(bad.clone(), false).unwrap_err();
        assert!(e.path.starts_with(at), "{bad}: {e:?}");
    }
    assert!(
        spaced(
            json!({"space": {"density": {"flip": true, "echo": 1}}}),
            false
        )
        .is_err()
    );
    assert!(spaced(json!({"space": 0.5}), false).is_err());
    let e = spaced(
        json!({"space": {"density": {}, "drawn": {"points": [["d2", 0.5]]}}}),
        false,
    )
    .unwrap_err();
    assert!(e.message.contains("not both"), "{e:?}");
    // Only the space follows the take's density: a filter or a track's fade refuses it.
    let e = spaced(json!({"filter": {"density": {}}}), false).unwrap_err();
    assert_eq!(e.path, "take.mix.filter.density");
    let e = faded(json!({"fade": {"density": {}}}), json!({})).unwrap_err();
    assert!(e.path.ends_with("strip.fade.density"), "{e:?}");
}

// ---- Scenes (0.4.5 S1): spans on the timeline, compiled into the one score ----

/// Three tracks: `n` (a note a step a voice), `long` (notes that ring three steps) and `bed`
/// (a held drone, one run), with `scenes` and the strips' mutes as given.
fn scened(scenes: Value, strip_mute: &[&str]) -> Take {
    let mut long = series(json!({"ring_slots": 3.0}));
    long["id"] = json!("long");
    let mut tracks = json!([series(json!({})), long,
        {"id": "bed", "kind": "drone", "emitter": {"type": "hold", "midi": 36, "level": {"fixed": 0.2}}}]);
    for tr in tracks.as_array_mut().unwrap() {
        if strip_mute.contains(&tr["id"].as_str().unwrap()) {
            tr["strip"] = json!({"mute": true});
        }
    }
    let mut t = take(tracks, json!([]), json!({"root_midi": 48, "scale": PENT}));
    t.scenes = serde_json::from_value(scenes).unwrap();
    t
}

fn track_of(s: &Score, id: &str) -> usize {
    s.tracks.iter().position(|x| x.id == id).unwrap()
}

#[test]
fn a_scene_mutes_its_tracks_inside_its_span_and_the_strips_hold_outside() {
    let plain = build(&scened(json!([]), &[])).unwrap();
    // d2 to d4 (2 s to 5 s): n is silent there; bed, muted on its strip, sounds there only.
    let s = build(&scened(
        json!([{"id": "s1", "name": "Break", "mute": ["n"], "from": "d2", "to": "d4"}]),
        &["bed"],
    ))
    .unwrap();
    let (n, bed) = (track_of(&s, "n"), track_of(&s, "bed"));
    let inside = |t: f64| (2.0 - 1e-9..5.0 - 1e-9).contains(&t);
    let mine: Vec<&Note> = s.notes.iter().filter(|x| x.track == Some(n)).collect();
    assert!(
        !mine.is_empty() && mine.iter().all(|x| !inside(x.t)),
        "{mine:?}"
    );
    // Outside the span n is as it was.
    let was: Vec<&Note> = plain
        .notes
        .iter()
        .filter(|x| x.track == Some(n) && !inside(x.t))
        .collect();
    assert_eq!(mine, was);
    assert_eq!(s.tracks[n].events, mine.len());
    let beds: Vec<&Drone> = s.drone.iter().filter(|x| x.track == Some(bed)).collect();
    assert!(
        !beds.is_empty()
            && beds
                .iter()
                .all(|x| inside(x.t) && x.t + x.dur <= 5.0 + 1e-9)
    );
    assert_eq!(s.tracks[bed].events, beds.len());
    // Solo stays on top: a soloed track keeps the rest silent, scenes or not.
    let mut solo = scened(
        json!([{"id": "s1", "mute": ["n"], "from": "d2", "to": "d4"}]),
        &["bed"],
    );
    solo.tracks[1].strip.solo = true;
    let s = build(&solo).unwrap();
    assert!(
        s.notes
            .iter()
            .all(|x| x.track == Some(track_of(&s, "long")))
    );
    assert!(s.drone.is_empty());
}

#[test]
fn a_held_note_ends_at_the_edge_where_its_track_is_muted_and_never_starts_late() {
    let plain = build(&scened(json!([]), &[])).unwrap();
    let s = build(&scened(
        json!([{"id": "s1", "mute": ["long"], "from": "d3", "to": "d4"}]),
        &[],
    ))
    .unwrap();
    let k = track_of(&s, "long");
    let was: Vec<&Note> = plain.notes.iter().filter(|x| x.track == Some(k)).collect();
    let now: Vec<&Note> = s.notes.iter().filter(|x| x.track == Some(k)).collect();
    // Notes that start in d3 or d4 are gone; none starts at the span's end in their place.
    assert!(now.iter().all(|x| !(3.0 - 1e-9..5.0 - 1e-9).contains(&x.t)));
    assert_eq!(
        now.len(),
        was.iter()
            .filter(|x| !(3.0 - 1e-9..5.0 - 1e-9).contains(&x.t))
            .count()
    );
    // A note from d1 or d2 that rang into d3 ends at 3 s; the rest keep their length.
    let mut cut = 0;
    for x in &now {
        let w = was
            .iter()
            .find(|w| w.t == x.t && w.voice == x.voice)
            .unwrap();
        if w.t < 3.0 && w.t + w.dur > 3.0 + 1e-9 {
            assert!((x.t + x.dur - 3.0).abs() < 1e-9, "{x:?}");
            cut += 1;
        } else {
            assert_eq!(x.dur, w.dur);
        }
    }
    assert!(cut > 0, "the take has a note that rings into the span");
    // The drone's run ends at the edge where a scene mutes it, and comes back after.
    let s = build(&scened(
        json!([{"id": "s1", "mute": ["bed"], "from": "d3", "to": "d4"}]),
        &[],
    ))
    .unwrap();
    let b = track_of(&s, "bed");
    let beds: Vec<&Drone> = s.drone.iter().filter(|x| x.track == Some(b)).collect();
    assert!(
        beds.iter()
            .all(|x| x.t + x.dur <= 3.0 + 1e-9 || x.t >= 5.0 - 1e-9)
    );
    assert!(beds.iter().any(|x| x.t >= 5.0 - 1e-9) && beds.iter().any(|x| x.t < 3.0));
}

#[test]
fn scenes_are_checked_by_label_and_may_not_overlap() {
    let t = scened(
        json!([{"id": "a", "name": "Verse", "mute": [], "from": "d1", "to": "d3"},
               {"id": "b", "name": "Break", "mute": ["n"], "from": "d3", "to": "d5"}]),
        &[],
    );
    t.validate().unwrap();
    let e = build(&t).unwrap_err();
    assert_eq!(e.path, "take.scenes");
    assert!(e.message.contains("Verse and Break overlap at d3"), "{e:?}");
    let e = build(&scened(
        json!([{"id": "a", "mute": [], "from": "d3", "to": "d1"}]),
        &[],
    ))
    .unwrap_err();
    assert!(e.message.contains("forward"));
    let e = build(&scened(
        json!([{"id": "a", "mute": [], "from": "d9", "to": "d1"}]),
        &[],
    ))
    .unwrap_err();
    assert!(e.message.contains("no step is labelled d9"));
    // Track ids are checked, once each; ids distinct; at most 16.
    let bad = |v: Value| scened(v, &[]).validate().unwrap_err();
    assert!(
        bad(json!([{"id": "a", "mute": ["zz"], "from": "d1", "to": "d1"}]))
            .message
            .contains("no track has the id zz")
    );
    assert!(
        bad(json!([{"id": "a", "mute": ["n", "n"], "from": "d1", "to": "d1"}]))
            .message
            .contains("named twice")
    );
    assert!(
        bad(json!([{"id": "a", "from": "d1", "to": "d1"}, {"id": "a", "from": "d2", "to": "d2"}]))
            .message
            .contains("distinct")
    );
    let many: Vec<Value> = (0..17)
        .map(|i| json!({"id": format!("s{i}"), "from": "d0", "to": "d0"}))
        .collect();
    assert!(bad(json!(many)).message.contains("at most 16"));
    // A loop card shares the shape and mutes nothing.
    let mut t = scened(json!([]), &[]);
    t.loops = serde_json::from_value(json!([{"id": "l", "mute": ["n"], "from": "d1", "to": "d2"}]))
        .unwrap();
    assert!(t.validate().unwrap_err().message.contains("mutes nothing"));
    // Adjacent spans are fine.
    build(&scened(
        json!([{"id": "a", "mute": ["n"], "from": "d1", "to": "d2"},
               {"id": "b", "mute": ["bed"], "from": "d3", "to": "d5"}]),
        &[],
    ))
    .unwrap();
}

#[test]
fn scenes_that_mute_as_the_strips_do_score_as_the_take_without_them() {
    for strips in [&[][..], &["bed"][..], &["n", "long"][..]] {
        let plain = build(&scened(json!([]), strips)).unwrap();
        let same: Vec<Value> = [("d0", "d1"), ("d2", "d2"), ("d5", "d7")]
            .iter()
            .enumerate()
            .map(|(i, (a, z))| json!({"id": format!("s{i}"), "mute": strips, "from": a, "to": z}))
            .collect();
        let t = scened(json!(same), strips);
        assert!(serde_json::to_string(&t).unwrap().contains("\"scenes\""));
        assert_eq!(
            serde_json::to_string(&build(&t).unwrap()).unwrap(),
            serde_json::to_string(&plain).unwrap(),
            "{strips:?}"
        );
    }
    // No scenes: the field is left out of the take, so its bytes are the 0.4.3 bytes.
    assert!(
        !serde_json::to_string(&scened(json!([]), &[]))
            .unwrap()
            .contains("scenes")
    );
}

#[test]
fn the_space_counts_density_after_the_scenes() {
    let mut t = scened(
        json!([{"id": "s1", "mute": ["n", "long"], "from": "d2", "to": "d3"}]),
        &[],
    );
    t.mix = Some(serde_json::from_value(json!({"space": {"density": {"flip": true}}})).unwrap());
    let s = build(&t).unwrap();
    assert!(!s.notes.iter().any(|x| x.bar == 2 || x.bar == 3));
    let want = density_by_hand(&s, true, 0, 0.0, 1.0);
    assert_eq!(line_at_steps(&s, &s.mix.as_ref().unwrap().space), want);
    // The muted steps are the quietest, so they get the most room.
    assert_eq!(want[2], 1.0);
}

// ---- The chord loop (0.5, Water Year Rings, D201 to D205) ----

/// A table of one step field.
fn loop_table(f: Vec<Option<f64>>) -> Table {
    Table {
        labels: (0..f.len()).map(|i| format!("d{i}")).collect(),
        fields: BTreeMap::from([("s.ph".to_string(), Field::Step(f))]),
        ..Default::default()
    }
}

fn chord_loop(edges: Value, loops: Value, measures: u8, guard: bool) -> sg_core::take::ChordLoop {
    let h: sg_core::take::Harmony = serde_json::from_value(json!({"root_midi": 48, "scale": [0, 2, 4, 5, 7, 9, 11],
        "loop": {"field": "s.ph", "edges": edges, "loops": loops, "measures": measures, "guard": guard}})).unwrap();
    h.chord_loop().unwrap().unwrap()
}

const SONG_MODES: [[u8; 7]; 6] = [
    [0, 1, 3, 5, 7, 8, 10],
    [0, 2, 3, 5, 7, 8, 10],
    [0, 2, 3, 5, 7, 9, 10],
    [0, 2, 4, 5, 7, 9, 10],
    [0, 2, 4, 5, 7, 9, 11],
    [0, 2, 4, 6, 7, 9, 11],
];

/// The songs' WY2024 bars (Granby and Okanagan, 122 bars of 3 days from
/// 2023-10-01): phase code, the song's chord degree (before its guard) and mode (Phrygian 0 to
/// Lydian 5), one digit a bar.
struct Song {
    phase: &'static str,
    degree: &'static str,
    mode: &'static str,
    edges: Value,
    loops: Value,
    measures: u8,
}

fn granby() -> Song {
    Song {
        phase: "55555555511111111111111111111111111111111111111111111111111111111111111111333333333333333333335555555555555555555555555555",
        degree: "00330055000055003300550033005500330055003300550033005500330055003300550033553300445533004455330033005500330055003300550033",
        mode: "22222222111111111111111122222222111111112222222233333333333333333333333333333333333333334444444433333333333333333333333322",
        edges: json!([1.5, 2.5, 3.5, 4.5]),
        loops: json!([{"id": "dormant", "degrees": [0, 5, 0, 3]}, {"id": "rising", "degrees": [0, 3, 4, 5]}, {"id": "peak", "degrees": [5, 3, 0, 4]}, {"id": "recession", "degrees": [0, 6, 5, 3]}, {"id": "low", "degrees": [0, 3, 0, 5]}]),
        measures: 2,
    }
}

fn okanagan() -> Song {
    Song {
        phase: "11111111111111111111111111111111111111111111111111111111111111111111222222222222222222223333333333334444444444444444444444",
        degree: "00005555333355550000555533335555000055553333555500005555333355550000000022223333444400005555222266660000666655554444000066",
        mode: "11111111111111111111111111111111111111111111111122222222333333333333333333333333333333333333333333333333333333332222222222",
        edges: json!([1.5, 2.5, 3.5]),
        loops: json!([{"id": "winter", "degrees": [0, 5, 3, 5]}, {"id": "filling", "degrees": [0, 2, 3, 4]}, {"id": "full", "degrees": [5, 2, 6, 0]}, {"id": "drawdown", "degrees": [0, 6, 5, 4]}]),
        measures: 4,
    }
}

fn digits(s: &str) -> Vec<u8> {
    s.bytes().map(|b| b - b'0').collect()
}

/// Bars where the loop's degree differs from the song's, measure_steps 3 (a bar is 3 days).
fn song_diffs(song: &Song, loops: Value) -> usize {
    let days: Vec<Option<f64>> = digits(song.phase)
        .iter()
        .flat_map(|p| [Some(f64::from(*p)); 3])
        .collect();
    let lp = chord_loop(song.edges.clone(), loops, song.measures, false);
    let d = loop_degrees(&lp, &loop_table(days), 3).unwrap();
    digits(song.degree)
        .iter()
        .enumerate()
        .filter(|(b, want)| d[b * 3].map(|x| x.1) != Some(**want))
        .count()
}

#[test]
fn the_loop_plays_the_songs_own_chord_on_every_bar() {
    for song in [granby(), okanagan()] {
        assert_eq!(song.degree.len(), 122);
        assert_eq!(song_diffs(&song, song.loops.clone()), 0);
    }
    // Planted fault: two degrees swapped in Granby's low loop.
    let g = granby();
    let mut bad = g.loops.clone();
    bad[4]["degrees"] = json!([3, 0, 0, 5]);
    assert!(song_diffs(&g, bad) > 0);
}

#[test]
fn the_guard_swaps_the_songs_diminished_chords_for_the_chord_a_third_below() {
    // The songs' rule: a diminished triad takes deg - 2. There are 6 such bars in Granby and 12
    // in Okanagan.
    for (song, want) in [(granby(), 6), (okanagan(), 12)] {
        let (mut swapped, degs, modes) = (0, digits(song.degree), digits(song.mode));
        for (d, m) in degs.iter().zip(&modes) {
            let sc = &SONG_MODES[usize::from(*m)];
            let (plain, _) = loop_chord(50, sc, *d, false);
            let (kept, turned) = loop_chord(50, sc, *d, true);
            let dim = (sc[(usize::from(*d) + 4) % 7] + 12 - sc[usize::from(*d)]) % 12 == 6;
            let song_deg = if dim {
                (usize::from(*d) + 5) % 7
            } else {
                usize::from(*d)
            };
            assert_eq!(kept % 12, u16::from(50 + sc[song_deg]) % 12);
            assert_eq!(turned[4], 7, "the guarded chord has a perfect fifth");
            if plain != kept {
                swapped += 1;
            }
        }
        assert_eq!(swapped, want);
    }
}

#[test]
fn the_loop_walks_on_its_grid_and_holds_through_a_gap() {
    let lp = chord_loop(
        json!([1.5]),
        json!([{"id": "a", "degrees": [0, 3]}, {"id": "b", "degrees": [5, 4]}]),
        1,
        false,
    );
    // A change between grid lines waits for the next one.
    let f = [1.0, 1.0, 1.0, 1.0, 2.0, 2.0, 2.0, 2.0, 2.0]
        .map(Some)
        .to_vec();
    let d = loop_degrees(&lp, &loop_table(f), 3).unwrap();
    let deg = |d: Vec<Option<(u8, u8)>>| d.into_iter().map(|x| x.map(|x| x.1)).collect::<Vec<_>>();
    assert_eq!(deg(d), [0, 0, 0, 3, 3, 3, 5, 5, 5].map(Some).to_vec());
    // Before the first value, no loop; a gap at a grid line holds loop and place.
    let f = vec![None, Some(2.0), Some(2.0), None, Some(2.0), Some(1.0)];
    let d = loop_degrees(&lp, &loop_table(f), 1).unwrap();
    assert_eq!(
        deg(d),
        vec![None, Some(5), Some(4), Some(4), Some(5), Some(0)]
    );
    // Every range of five loops is reachable.
    let five = chord_loop(
        json!([1.5, 2.5, 3.5, 4.5]),
        json!([{"id": "a", "degrees": [0]}, {"id": "b", "degrees": [1]}, {"id": "c", "degrees": [2]}, {"id": "d", "degrees": [3]}, {"id": "e", "degrees": [4]}]),
        1,
        false,
    );
    let f = (1..=5).map(|x| Some(f64::from(x))).collect();
    let d = loop_degrees(&five, &loop_table(f), 1).unwrap();
    assert_eq!(d, (0..5).map(|i| Some((i, i))).collect::<Vec<_>>());
}

fn loop_harmony(guard: bool) -> Value {
    json!({"root_midi": 48, "scale": [0, 2, 4, 5, 7, 9, 11],
           "loop": {"field": "s.mode", "edges": [0.5, 1.5], "measures": 1, "guard": guard,
                    "loops": [{"id": "a", "degrees": [0, 4]}, {"id": "b", "degrees": [5]}, {"id": "c", "degrees": [6, 1]}]}})
}

#[test]
fn a_loop_moves_every_pitched_track_and_its_bass_steps_down() {
    let t = take(
        json!([series(json!({"degree": {"fixed": 2.0}}))]),
        json!([]),
        loop_harmony(false),
    );
    let s = build(&t).unwrap();
    let at = |s: &Score, b: usize| {
        s.notes
            .iter()
            .find(|n| n.bar == b && n.voice == 0)
            .unwrap()
            .midi
    };
    // s.mode: 0 0 1 1 _ 2 2 0. Chords I V vi vi (held) vii° ii I; the data's degree 2 is each
    // chord's third.
    let want = [52, 59, 60, 60, 60, 62, 53, 52];
    assert_eq!((0..8).map(|b| at(&s, b)).collect::<Vec<_>>(), want);
    let (tb, _) = table_for(&t, &[part()]).unwrap();
    assert_eq!(
        bass_line(&t, &tb).unwrap(),
        vec![0, -5, -3, -3, -3, -1, 2, 0]
    );
    // The guard: vii° (B D F) is played as V (G B D).
    let g = take(
        json!([series(json!({"degree": {"fixed": 2.0}}))]),
        json!([]),
        loop_harmony(true),
    );
    let sg = build(&g).unwrap();
    assert_eq!(at(&sg, 5), 59);
    assert_eq!(at(&sg, 6), 53);
}

#[test]
fn a_loop_is_refused_in_words_where_it_cannot_play() {
    let refused = |h: Value| {
        build(&take(
            json!([series(json!({"degree": {"fixed": 2.0}}))]),
            json!([]),
            h,
        ))
        .unwrap_err()
    };
    let mut h = loop_harmony(false);
    h["loop"]["edges"] = json!([0.5, 0.5]);
    assert_eq!(refused(h).path, "take.harmony.loop.edges");
    let mut h = loop_harmony(false);
    h["scale"] = json!([0, 2, 4, 7, 9]);
    let e = refused(h);
    assert_eq!(e.path, "take.harmony.loop.loops[1].degrees");
    assert!(e.message.contains("each below 5"));
    let mut h = loop_harmony(false);
    h["progression"] = json!([{"id": "x", "from": "d0"}]);
    assert!(refused(h).message.contains("swap one for the other"));
    // A root past MIDI 127 is refused, never moved: 96 + 24 + 11.
    let mut h = loop_harmony(false);
    h["root_midi"] = json!(96);
    h["changes"] = json!({"field": "s.mode", "edges": [], "modes": [{"id": "up", "root_offset": 24, "scale": [0, 2, 4, 5, 7, 9, 11]}]});
    let e = refused(h);
    assert_eq!(e.path, "take.harmony.loop");
    assert!(e.message.contains("above MIDI 127"));
    // With a loop, a mode's own bass is refused; a drone with `bass` is allowed.
    let mut h = loop_harmony(false);
    h["changes"] = json!({"field": "s.mode", "edges": [], "modes": [{"id": "m", "bass_offset": -5, "scale": [0, 2, 4, 5, 7, 9, 11]}]});
    assert!(refused(h).message.contains("leave bass_offset out"));
}

#[test]
fn the_lane_reads_the_loop_played_with_its_guard() {
    let t = take(
        json!([series(json!({"degree": {"fixed": 2.0}}))]),
        json!([]),
        loop_harmony(true),
    );
    let lane = loop_place(&t, &[part()]).unwrap().unwrap();
    // s.mode: 0 0 1 1 _ 2 2 0; loop c is [6, 1], and vii° plays as V.
    assert_eq!(lane[5], Some([2, 4]));
    assert_eq!(lane[6], Some([2, 1]));
    assert_eq!(lane[4], Some([1, 5]), "a gap holds the loop");
    let plain = take(
        json!([series(json!({"degree": {"fixed": 2.0}}))]),
        json!([]),
        json!({"root_midi": 48, "scale": [0, 2, 4, 5, 7, 9, 11]}),
    );
    assert!(loop_place(&plain, &[part()]).unwrap().is_none());
}

fn noise_part() -> Part {
    let mut p = part();
    p.step_fields.insert(
        "lv".into(),
        vec![
            Some(0.0),
            Some(0.25),
            Some(0.5),
            None,
            Some(0.75),
            Some(1.0),
            Some(0.5),
            Some(0.25),
        ],
    );
    p.step_fields.insert(
        "br".into(),
        vec![
            Some(0.0),
            Some(0.5),
            None,
            Some(0.5),
            Some(1.0),
            Some(0.5),
            Some(0.25),
            Some(0.75),
        ],
    );
    p.step_fields.insert(
        "pn".into(),
        vec![
            Some(-1.0),
            Some(0.0),
            Some(0.5),
            Some(0.0),
            Some(0.5),
            None,
            Some(1.0),
            Some(-0.5),
        ],
    );
    p
}

fn noise_take(track: Value) -> Take {
    take(
        json!([track]),
        json!([]),
        json!({"root_midi": 48, "scale": [0, 2, 4, 7, 9]}),
    )
}

#[test]
fn field_noise_keeps_gaps_in_level_bright_and_pan() {
    let p = noise_part();
    // Gap in level alone (step 3): absent in score, neighbours 2 and 4 present.
    let t = noise_take(json!({
        "id": "nx", "kind": "texture",
        "emitter": {"type": "kernel", "kernel": "field_noise", "params": {
            "level": {"bind": {"field": "s.lv", "domain": [0.0, 1.0], "range": [0.1, 0.9]}}
        }}
    }));
    let sc = compile(&t, vec![p.clone()]).unwrap();
    let bars: Vec<usize> = sc.texture.iter().map(|x| x.bar).collect();
    assert_eq!(bars, vec![0, 1, 2, 4, 5, 6, 7]);
    assert!(sc.texture.iter().all(|x| x.env.len() == 1));
    assert!(
        sc.texture
            .iter()
            .all(|x| x.bright.is_none() && x.pan.is_none())
    );
    // Absent bright and pan are omitted from serialized JSON.
    let v = serde_json::to_value(&sc.texture[0]).unwrap();
    assert!(v.get("bright").is_none() && v.get("pan").is_none());

    // Gap in bright alone (step 2) also silences step 2.
    let tb = noise_take(json!({
        "id": "nx", "kind": "texture",
        "emitter": {"type": "kernel", "kernel": "field_noise", "params": {
            "level": {"fixed": 0.5},
            "bright": {"bind": {"field": "s.br", "domain": [0.0, 1.0], "range": [0.0, 1.0]}}
        }}
    }));
    let scb = compile(&tb, vec![p.clone()]).unwrap();
    let bars_b: Vec<usize> = scb.texture.iter().map(|x| x.bar).collect();
    assert_eq!(bars_b, vec![0, 1, 3, 4, 5, 6, 7]);

    // Gap in pan alone (step 5) also silences step 5.
    let tp = noise_take(json!({
        "id": "nx", "kind": "texture",
        "emitter": {"type": "kernel", "kernel": "field_noise", "params": {
            "level": {"fixed": 0.5},
            "pan": {"bind": {"field": "s.pn", "domain": [-1.0, 1.0], "range": [-0.8, 0.8]}}
        }}
    }));
    let scp = compile(&tp, vec![p]).unwrap();
    let bars_p: Vec<usize> = scp.texture.iter().map(|x| x.bar).collect();
    assert_eq!(bars_p, vec![0, 1, 2, 3, 4, 6, 7]);
}

#[test]
fn field_noise_binding_edges_flip_curve_strip_regions_and_gates() {
    let p = noise_part();
    let t = noise_take(json!({
        "id": "nx", "kind": "texture",
        "strip": {"level": 1.5, "mute": false, "solo": false},
        "when": {"field": "s.lv", "op": ">=", "value": 0.0},
        "regions": [
            {"id": "r1", "from": "d0", "to": "d4", "level": 1.0},
            {"id": "r2", "from": "d5", "to": "d5", "level": 0.5},
            {"id": "r3", "from": "d6", "to": "d6", "mute": true}
        ],
        "emitter": {"type": "kernel", "kernel": "field_noise", "params": {
            "level": {"bind": {"field": "s.lv", "domain": [0.0, 1.0], "range": [0.2, 1.0], "flip": true, "curve": 2.0}},
            "bright": {"bind": {"field": "s.lv", "domain": [0.0, 1.0], "range": [0.1, 0.9]}},
            "pan": {"bind": {"field": "s.lv", "domain": [0.0, 1.0], "range": [-0.8, 0.8], "flip": true}}
        }}
    }));
    let sc = compile(&t, vec![p.clone()]).unwrap();
    // Bar 3 is a gap in s.lv; bar 6 is in muted region r3; bar 7 is outside all regions (inside = true only inside regions? No, unmuted outside regions plays at level 1).
    let at = |b: usize| sc.texture.iter().find(|x| x.bar == b);
    assert!(at(3).is_none());
    assert!(at(6).is_none());
    // Bar 0: lv=0 -> flip u=1 -> curve u^2=1 -> range 1.0 -> * strip 1.5 = 1.5.
    let x0 = at(0).unwrap();
    assert!((x0.env[0].unwrap() - 1.5).abs() < 1e-9);
    assert!((x0.bright.unwrap() - 0.1).abs() < 1e-9);
    assert!((x0.pan.unwrap() - 0.8).abs() < 1e-9);
    // Bar 2: lv=0.5 -> flip u=0.5 -> curve 0.25 -> 0.2 + 0.8*0.25 = 0.4 -> * strip 1.5 = 0.6.
    let x2 = at(2).unwrap();
    assert!((x2.env[0].unwrap() - 0.6).abs() < 1e-9);
    assert!((x2.bright.unwrap() - 0.5).abs() < 1e-9);
    assert!(x2.pan.unwrap().abs() < 1e-9);
    // Bar 5: lv=1 -> flip u=0 -> range 0.2 -> * strip 1.5 * region 0.5 = 0.15.
    let x5 = at(5).unwrap();
    assert!((x5.env[0].unwrap() - 0.15).abs() < 1e-9);
    assert!((x5.bright.unwrap() - 0.9).abs() < 1e-9);
    assert!((x5.pan.unwrap() + 0.8).abs() < 1e-9);

    // Muted track produces no texture events.
    let mut tm = t.clone();
    tm.tracks[0].strip.mute = true;
    assert!(compile(&tm, vec![p]).unwrap().texture.is_empty());
}

#[test]
fn field_noise_refusals_name_their_paths() {
    let p = noise_part();
    let check = |track: Value| {
        let t = noise_take(track);
        compile(&t, vec![p.clone()]).unwrap_err()
    };
    // Missing level.
    let e = check(json!({
        "id": "nx", "kind": "texture",
        "emitter": {"type": "kernel", "kernel": "field_noise", "params": {}}
    }));
    assert_eq!(e.path, "take.tracks[0].emitter.params.level");

    // Unknown param.
    let e = check(json!({
        "id": "nx", "kind": "texture",
        "emitter": {"type": "kernel", "kernel": "field_noise", "params": {"level": {"fixed": 0.5}, "bogus": 1}}
    }));
    assert_eq!(e.path, "take.tracks[0].emitter.params.bogus");

    // Out-of-range fixed and bind ranges for level, bright, pan.
    let e = check(json!({
        "id": "nx", "kind": "texture",
        "emitter": {"type": "kernel", "kernel": "field_noise", "params": {"level": {"fixed": 1.2}}}
    }));
    assert_eq!(e.path, "take.tracks[0].emitter.params.level.fixed");

    let e = check(json!({
        "id": "nx", "kind": "texture",
        "emitter": {"type": "kernel", "kernel": "field_noise", "params": {
            "level": {"fixed": 0.5},
            "bright": {"bind": {"field": "s.br", "domain": [0.0, 1.0], "range": [-0.1, 1.0]}}
        }}
    }));
    assert_eq!(e.path, "take.tracks[0].emitter.params.bright.bind.range[0]");

    let e = check(json!({
        "id": "nx", "kind": "texture",
        "emitter": {"type": "kernel", "kernel": "field_noise", "params": {
            "level": {"fixed": 0.5},
            "pan": {"bind": {"field": "s.pn", "domain": [-1.0, 1.0], "range": [-1.0, 1.5]}}
        }}
    }));
    assert_eq!(e.path, "take.tracks[0].emitter.params.pan.bind.range[1]");

    // Multi-voice field refused naming the param's field path (even when muted).
    for (param, extra) in [
        (
            "level",
            json!({"level": {"bind": {"field": "s.x", "domain": [0.0, 1.0], "range": [0.0, 1.0]}}}),
        ),
        (
            "bright",
            json!({"level": {"fixed": 0.5}, "bright": {"bind": {"field": "s.x", "domain": [0.0, 1.0], "range": [0.0, 1.0]}}}),
        ),
        (
            "pan",
            json!({"level": {"fixed": 0.5}, "pan": {"bind": {"field": "s.x", "domain": [0.0, 1.0], "range": [-1.0, 1.0]}}}),
        ),
    ] {
        let e = check(json!({
            "id": "nx", "kind": "texture",
            "strip": {"level": 1.0, "mute": true, "solo": false},
            "emitter": {"type": "kernel", "kernel": "field_noise", "params": extra}
        }));
        assert_eq!(
            e.path,
            format!("take.tracks[0].emitter.params.{param}.bind.field")
        );
    }

    // strip.level > 2 refused for field_noise; strip.level != 1 still refused for pillow_texture.
    let e = check(json!({
        "id": "nx", "kind": "texture",
        "strip": {"level": 2.5, "mute": false, "solo": false},
        "emitter": {"type": "kernel", "kernel": "field_noise", "params": {"level": {"fixed": 0.5}}}
    }));
    assert_eq!(e.path, "take.tracks[0].strip.level");

    let e = check(json!({
        "id": "px", "kind": "texture",
        "strip": {"level": 0.5, "mute": false, "solo": false},
        "emitter": {"type": "kernel", "kernel": "pillow_texture", "params": {"curve": "s.env"}}
    }));
    assert_eq!(e.path, "take.tracks[0].strip.level");

    // cap, strip.pan, strip.fade, strip.bright stay refused for field_noise.
    for (why, strip, cap) in [
        (
            "takes no cap or pan",
            json!({"level": 1.0, "pan": {"fixed": 0.0}}),
            json!(null),
        ),
        (
            "takes no fade or brightness",
            json!({"level": 1.0, "fade": {"drawn": {"points": [["d0", 1.0]]}}}),
            json!(null),
        ),
        (
            "takes no fade or brightness",
            json!({"level": 1.0, "bright": {"drawn": {"points": [["d0", 0.5]]}}}),
            json!(null),
        ),
        (
            "takes no cap or pan",
            json!({"level": 1.0}),
            json!({"min_gap_seconds": 0.5}),
        ),
    ] {
        let mut tr = json!({
            "id": "nx", "kind": "texture", "strip": strip,
            "emitter": {"type": "kernel", "kernel": "field_noise", "params": {"level": {"fixed": 0.5}}}
        });
        if !cap.is_null() {
            tr["cap"] = cap;
        }
        let e = check(tr);
        assert!(e.path.starts_with("take.tracks[0]"), "path: {}", e.path);
        assert!(e.message.contains(why), "{}, want {why}", e.message);
    }
}
