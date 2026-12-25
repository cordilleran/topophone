//! Acceptance tests for the `field_noise` kernel (noise from any step field): a take as JSON in,
//! a score out, read as the JSON a surface gets. Values are invented.
use super::*;
use serde_json::json;

/// One value a step, over eight steps; `_` in a row is a gap.
type Row = [Option<f64>; 8];

const fn row(v: [f64; 8]) -> Row {
    [
        Some(v[0]),
        Some(v[1]),
        Some(v[2]),
        Some(v[3]),
        Some(v[4]),
        Some(v[5]),
        Some(v[6]),
        Some(v[7]),
    ]
}

fn gapped(mut r: Row, at: &[usize]) -> Row {
    for &i in at {
        r[i] = None;
    }
    r
}

const LEVEL: Row = row([1.5, 1.6, 1.7, 1.8, 1.9, 2.0, 1.1, 1.2]);
const BRIGHT: Row = row([-1.0, -0.5, 0.0, 0.5, 1.0, 1.5, -1.5, 0.25]);
const PAN: Row = row([0.5, 1.0, -1.0, -0.5, 0.0, 1.5, -1.5, 0.75]);

/// Step fields `s.lv`, `s.br`, `s.pn`; a two-voice field `s.x`; a curve `s.env` for the pillow.
fn part(lv: Row, br: Row, pn: Row) -> Part {
    let voice = |id: &str, lon: f64| VoiceInfo {
        id: id.into(),
        name: id.into(),
        lon: Some(lon),
        lat: Some(49.0),
        elevation_m: Some(500.0),
    };
    let x: Vec<Option<f64>> = row([0.1, 0.2, 0.6, 0.9, 0.4, 0.3, 0.8, 1.0]).to_vec();
    Part {
        id: "s".into(),
        plan_kind: "daily_series/1",
        labels: (0..8).map(|i| format!("d{i}")).collect(),
        voices: vec![voice("a", -119.0), voice("b", -118.0)],
        voice_fields: BTreeMap::from([("x".to_string(), vec![x.clone(), x])]),
        step_fields: BTreeMap::from([
            ("lv".to_string(), lv.to_vec()),
            ("br".to_string(), br.to_vec()),
            ("pn".to_string(), pn.to_vec()),
        ]),
        curves: BTreeMap::from([(
            "env".to_string(),
            (0..8).map(|_| Some(vec![0.2, 0.6, 1.0])).collect(),
        )]),
        value_words: "invented".into(),
        summary_words: "invented".into(),
        voice_noun: "voice".into(),
        piece: serde_json::Map::new(),
        sources: BTreeMap::new(),
    }
}

/// A take of these tracks, compiled. A refusal from reading, validating or building comes back.
fn run(tracks: Value, p: Part) -> Result<Score, Error> {
    let take: Take = serde_json::from_value(json!({
        "schema": "sg-take/4", "id": "t", "shapers": [{"kind": "daily_series", "id": "s", "source": "src", "variable": "x", "gauges": ["a", "b"], "year": 2024}],
        "clock": {"step_seconds": 1.0, "lead_in_seconds": 0.0},
        "harmony": {"root_midi": 48, "scale": [0, 2, 4, 7, 9]}, "derive": [], "tracks": tracks,
        "bars": {"values": "s.x", "coverage": "s.x"}
    }))
    .map_err(|e| Error::invalid("take", e.to_string()))?;
    compile(&take, vec![p])
}

fn noise(params: Value) -> Value {
    json!({"id": "nz", "kind": "texture", "emitter": {"type": "kernel", "kernel": "field_noise", "params": params}})
}

fn pillow(degree: Option<u8>) -> Value {
    let mut params = json!({"curve": "s.env", "points": 3});
    if let Some(d) = degree {
        params["degree"] = json!(d);
    }
    json!({"id": "pw", "kind": "texture", "emitter": {"type": "kernel", "kernel": "pillow_texture", "params": params}})
}

fn with(mut track: Value, key: &str, value: Value) -> Value {
    track[key] = value;
    track
}

fn bound(field: &str, domain: [f64; 2], range: [f64; 2]) -> Value {
    json!({"bind": {"field": field, "domain": domain, "range": range}})
}

fn level() -> Value {
    bound("s.lv", [1.0, 2.2], [0.1, 1.0])
}

/// The design's example: level and pan follow fields, brightness is fixed.
fn all_three() -> Value {
    json!({"level": level(), "bright": {"fixed": 0.5}, "pan": bound("s.pn", [-2.0, 2.0], [-0.8, 0.8])})
}

fn texture(s: &Score) -> Vec<Value> {
    serde_json::to_value(s).unwrap()["texture"]
        .as_array()
        .unwrap()
        .clone()
}

fn events(params: Value, p: Part) -> Vec<Value> {
    texture(&run(json!([noise(params)]), p).unwrap_or_else(|e| panic!("{e}")))
}

/// The steps that sound, in order.
fn steps(ev: &[Value]) -> Vec<u64> {
    ev.iter().map(|x| x["bar"].as_u64().unwrap()).collect()
}

/// The one level of each event.
fn levels(ev: &[Value]) -> Vec<f64> {
    ev.iter()
        .map(|x| {
            let env = x["env"].as_array().unwrap();
            assert_eq!(env.len(), 1, "one value a step: {x}");
            env[0].as_f64().unwrap()
        })
        .collect()
}

fn near(got: &[f64], want: &[f64]) {
    assert!(
        got.len() == want.len() && got.iter().zip(want).all(|(a, b)| (a - b).abs() < 1e-6),
        "got {got:?}, want {want:?}"
    );
}

/// A binding's own law, for the expected values: the place in the domain, clamped, flipped,
/// raised to the curve, then spread over the range.
fn law(x: f64, d: [f64; 2], r: [f64; 2], flip: bool, curve: f64) -> f64 {
    let mut u = ((x - d[0]) / (d[1] - d[0])).clamp(0.0, 1.0);
    if flip {
        u = 1.0 - u;
    }
    r[0] + (r[1] - r[0]) * u.powf(curve)
}

// Planted fault for these tests: in the field_noise arm of the engine's `kernel`, carry the last
// value over a gap, i.e. read the level as `let level = cx.num(&p.level).or(last);` where the
// right code is `let level = cx.num(&p.level);` (a step with none is skipped). Steps 3 and 4
// would then sound and the exact list below would fail.
#[test]
fn a_gap_is_silent_and_its_neighbours_sound() {
    let ev = events(
        json!({"level": level()}),
        part(gapped(LEVEL, &[3, 4]), BRIGHT, PAN),
    );
    assert_eq!(steps(&ev), [0, 1, 2, 5, 6, 7]);
    let want: Vec<f64> = [1.5, 1.6, 1.7, 2.0, 1.1, 1.2]
        .iter()
        .map(|&x| law(x, [1.0, 2.2], [0.1, 1.0], false, 1.0))
        .collect();
    near(&levels(&ev), &want);
    for (x, step) in ev.iter().zip(steps(&ev)) {
        assert_eq!(x["t"].as_f64(), Some(step as f64), "{x}");
        assert_eq!(x["dur"].as_f64(), Some(1.0), "{x}");
        assert_eq!(x["track"].as_u64(), Some(0), "{x}");
        // Noise holds no note; a param left out leaves its key out.
        for key in ["midi", "bright", "pan"] {
            assert!(x.get(key).is_none(), "{key} in {x}");
        }
    }
}

#[test]
fn a_gap_in_brightness_or_place_alone_silences_the_step() {
    let br = bound("s.br", [-2.0, 2.0], [0.0, 1.0]);
    let pn = bound("s.pn", [-2.0, 2.0], [-0.8, 0.8]);
    let ev = events(
        json!({"level": level(), "bright": br}),
        part(LEVEL, gapped(BRIGHT, &[5]), PAN),
    );
    assert_eq!(steps(&ev), [0, 1, 2, 3, 4, 6, 7]);
    let ev = events(
        json!({"level": level(), "pan": pn}),
        part(LEVEL, BRIGHT, gapped(PAN, &[1])),
    );
    assert_eq!(steps(&ev), [0, 2, 3, 4, 5, 6, 7]);
    let ev = events(
        json!({"level": level(), "bright": br, "pan": pn}),
        part(gapped(LEVEL, &[6]), gapped(BRIGHT, &[2]), gapped(PAN, &[4])),
    );
    assert_eq!(steps(&ev), [0, 1, 3, 5, 7]);
    // A fixed param does not stand in for a bound field's gap.
    let ev = events(
        json!({"level": {"fixed": 0.5}, "bright": br}),
        part(LEVEL, gapped(BRIGHT, &[0, 7]), PAN),
    );
    assert_eq!(steps(&ev), [1, 2, 3, 4, 5, 6]);
}

#[test]
fn values_land_where_the_binding_says() {
    // Below, at and above each domain's edges, with flip and curve.
    let lv = row([0.5, 1.0, 1.3, 1.6, 1.9, 2.2, 2.5, 1.0]);
    let br = row([-3.0, -2.0, -1.0, 0.0, 1.0, 2.0, 3.0, 0.5]);
    for (flip, curve) in [(false, 1.0), (true, 1.0), (false, 0.5), (true, 2.0)] {
        let b = |field: &str, domain: [f64; 2], range: [f64; 2]| json!({"bind": {"field": field, "domain": domain, "range": range, "flip": flip, "curve": curve}});
        let ev = events(
            json!({"level": b("s.lv", [1.0, 2.2], [0.1, 1.0]),
                   "bright": b("s.br", [-2.0, 2.0], [0.0, 1.0]),
                   "pan": b("s.pn", [-2.0, 2.0], [-1.0, 1.0])}),
            part(lv, br, br),
        );
        assert_eq!(steps(&ev), [0, 1, 2, 3, 4, 5, 6, 7]);
        let want = |v: Row, d: [f64; 2], r: [f64; 2]| -> Vec<f64> {
            v.iter()
                .map(|x| law(x.unwrap(), d, r, flip, curve))
                .collect()
        };
        let key =
            |k: &str| -> Vec<f64> { ev.iter().map(|x| x[k].as_f64().expect("a value")).collect() };
        near(&levels(&ev), &want(lv, [1.0, 2.2], [0.1, 1.0]));
        near(&key("bright"), &want(br, [-2.0, 2.0], [0.0, 1.0]));
        near(&key("pan"), &want(br, [-2.0, 2.0], [-1.0, 1.0]));
    }
    // Fixed values, at the limits.
    for (l, b, p) in [(1.0, 0.0, -1.0), (0.3, 1.0, 1.0), (0.7, 0.5, 0.0)] {
        let ev = events(
            json!({"level": {"fixed": l}, "bright": {"fixed": b}, "pan": {"fixed": p}}),
            part(LEVEL, BRIGHT, PAN),
        );
        assert_eq!(ev.len(), 8);
        near(&levels(&ev), &[l; 8]);
        for x in &ev {
            near(
                &[x["bright"].as_f64().unwrap(), x["pan"].as_f64().unwrap()],
                &[b, p],
            );
        }
    }
}

#[test]
fn each_refusal_names_its_path() {
    let p = || part(LEVEL, BRIGHT, PAN);
    // The take every case starts from plays.
    assert_eq!(events(all_three(), p()).len(), 8);
    let set = |key: &str, v: Value| {
        let mut m = all_three();
        m[key] = v;
        noise(m)
    };
    let mut cases: Vec<(Value, Vec<&str>)> = vec![(
        noise(json!({"bright": {"fixed": 0.5}})),
        vec!["emitter.params", "level"],
    )];
    for (key, lo, hi) in [
        ("level", 0.0, 1.0),
        ("bright", 0.0, 1.0),
        ("pan", -1.0, 1.0),
    ] {
        let path = match key {
            "level" => "params.level",
            "bright" => "params.bright",
            _ => "params.pan",
        };
        for v in [
            json!({"fixed": lo - 0.1}),
            json!({"fixed": hi + 0.1}),
            bound("s.lv", [1.0, 2.2], [lo - 0.1, hi]),
            bound("s.lv", [1.0, 2.2], [lo, hi + 0.1]),
            // One value a voice.
            bound("s.x", [0.0, 1.0], [0.1, 0.9]),
        ] {
            cases.push((set(key, v), vec![path]));
        }
    }
    cases.push((set("colour", json!({"fixed": 0.5})), vec!["params.colour"]));
    let strip = |k: &str, v: Value| {
        let mut s = json!({"level": 1.0, "mute": false, "solo": false});
        s[k] = v;
        with(noise(all_three()), "strip", s)
    };
    cases.push((strip("level", json!(-0.1)), vec!["strip.level"]));
    cases.push((strip("level", json!(2.1)), vec!["strip.level"]));
    // These stay refused, as for the present kernel.
    for (k, v) in [
        ("pan", json!({"fixed": 0.2})),
        ("fade", json!({"drawn": {"points": [["d0", 1.0]]}})),
        ("bright", json!({"drawn": {"points": [["d0", 0.5]]}})),
    ] {
        let why = if k == "pan" {
            "takes no cap or pan"
        } else {
            "takes no fade or brightness"
        };
        cases.push((strip(k, v), vec!["take.tracks[0]", why]));
    }
    cases.push((
        with(
            noise(all_three()),
            "cap",
            json!({"max_per_step": 1, "per_voice": false}),
        ),
        vec!["take.tracks[0]", "takes no cap or pan"],
    ));
    // The present kernel still plays at level 1.
    cases.push((
        with(
            pillow(None),
            "strip",
            json!({"level": 0.5, "mute": false, "solo": false}),
        ),
        vec!["strip.level"],
    ));
    // A muted track's params are checked too.
    let mut muted = set("level", json!({"fixed": 1.5}));
    muted["strip"] = json!({"level": 1.0, "mute": true, "solo": false});
    cases.push((muted, vec!["params.level"]));

    let mut wrong = Vec::new();
    for (track, names) in cases {
        match run(json!([track.clone()]), p()) {
            Ok(_) => wrong.push(format!("not refused: {track}")),
            Err(e) => {
                let e = e.to_string();
                if !names.iter().all(|n| e.contains(n)) {
                    wrong.push(format!("{names:?} not named in `{e}`: {track}"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn level_when_regions_mute_and_solo_work_on_a_noise_track() {
    let p = || part(LEVEL, BRIGHT, PAN);
    let go = |tracks: Value| texture(&run(tracks, p()).unwrap_or_else(|e| panic!("{e}")));
    let strip = |level: f64, mute: bool, solo: bool| {
        with(
            noise(json!({"level": {"fixed": 0.4}})),
            "strip",
            json!({"level": level, "mute": mute, "solo": solo}),
        )
    };
    // The strip level scales the level.
    near(&levels(&go(json!([strip(0.5, false, false)]))), &[0.2; 8]);
    near(&levels(&go(json!([strip(2.0, false, false)]))), &[0.8; 8]);
    assert!(go(json!([strip(1.0, true, false)])).is_empty());
    // Solo on another track silences this one; its own solo keeps it.
    let other = with(
        pillow(None),
        "strip",
        json!({"level": 1.0, "mute": false, "solo": true}),
    );
    let heard = go(json!([strip(1.0, false, false), other]));
    assert!(!heard.is_empty() && heard.iter().all(|x| x["track"] == json!(1)));
    let heard = go(json!([strip(1.0, false, true), pillow(None)]));
    assert_eq!(heard.len(), 8);
    assert!(heard.iter().all(|x| x["track"] == json!(0)));
    let when = with(
        noise(json!({"level": {"fixed": 0.4}})),
        "when",
        json!({"field": "s.lv", "op": ">=", "value": 1.5}),
    );
    assert_eq!(steps(&go(json!([when]))), [0, 1, 2, 3, 4, 5]);
    let regions = with(
        noise(json!({"level": {"fixed": 0.4}})),
        "regions",
        json!([{"id": "a", "from": "d1", "to": "d2", "level": 0.5},
               {"id": "b", "from": "d4", "to": "d4", "mute": true},
               {"id": "c", "from": "d6", "to": "d7"}]),
    );
    let ev = go(json!([regions]));
    assert_eq!(steps(&ev), [1, 2, 6, 7]);
    near(&levels(&ev), &[0.2, 0.2, 0.4, 0.4]);
}

/// Step `i`'s event, as the present engine writes it.
fn pillow_bytes(midi: &str) -> String {
    let ev: Vec<String> = (0..8)
        .map(|i| {
            format!(r#"{{"t":{i}.0,"dur":1.0,"bar":{i},"env":[0.2,0.6,1.0],"track":0{midi}}}"#)
        })
        .collect();
    format!("[{}]", ev.join(","))
}

#[test]
fn pillow_texture_scores_are_the_same_bytes() {
    let bytes = |tracks: Value| {
        let s = run(tracks, part(LEVEL, BRIGHT, PAN)).unwrap_or_else(|e| panic!("{e}"));
        serde_json::to_string(&s.texture).unwrap()
    };
    assert_eq!(bytes(json!([pillow(None)])), pillow_bytes(""));
    assert_eq!(
        bytes(json!([pillow(Some(2))])),
        pillow_bytes(r#","midi":52"#)
    );
}

#[test]
fn a_noise_track_beside_the_pillow_leaves_its_events_alone() {
    let p = || part(LEVEL, BRIGHT, PAN);
    let alone = texture(&run(json!([pillow(None)]), p()).unwrap());
    let both = texture(
        &run(json!([pillow(None), noise(all_three())]), p()).unwrap_or_else(|e| panic!("{e}")),
    );
    let of = |t: u64| -> Vec<Value> {
        both.iter()
            .filter(|x| x["track"] == json!(t))
            .cloned()
            .collect()
    };
    assert_eq!(of(0), alone);
    assert_eq!(of(1).len(), 8);
}
