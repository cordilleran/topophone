//! The utility's checks that can fail: agreement with numpy on a grid, agreement with the engine's
//! own periods, determinism, refusals, and the page's limits copied from the page. Fixtures are
//! invented (`scripts/make_fixtures.py`).
use crate::{check, reduce};
use serde_json::{Value, json};
use sg_engine::{Caller, Session};
use std::path::{Path, PathBuf};

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

fn scratch(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("sgu-test-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// Writes a recipe into a fresh folder and runs it; returns the output file as JSON.
fn run(tag: &str, mut recipe: Value) -> Result<(Value, String), String> {
    let d = scratch(tag);
    let input = fixtures().join(recipe["input"]["path"].as_str().unwrap());
    recipe["input"]["path"] = json!(input.to_string_lossy());
    recipe["schema"] = json!("sg-recipe/1");
    let p = d.join("recipe.json");
    std::fs::write(&p, recipe.to_string()).unwrap();
    let (out, _) = reduce::reduce(&p.to_string_lossy())?;
    let text = std::fs::read_to_string(out).unwrap();
    Ok((serde_json::from_str(&text).unwrap(), text))
}

fn close(a: &Value, b: &Value, what: &str) {
    let (a, b) = (a.as_array().unwrap(), b.as_array().unwrap());
    assert_eq!(a.len(), b.len(), "{what}: lengths");
    for (i, (x, y)) in a.iter().zip(b).enumerate() {
        match (x.as_f64(), y.as_f64()) {
            (Some(x), Some(y)) => assert!(
                (x - y).abs() <= 1e-7 * y.abs().max(1.0),
                "{what}[{i}]: {x} against {y}"
            ),
            (None, None) => {}
            _ => panic!("{what}[{i}]: {x} against {y} (a gap on one side only)"),
        }
    }
}

const OPEN: &str = "Invented Licence 1.0";

#[test]
fn a_grid_reduces_to_box_means_and_points_as_numpy_does() {
    let exp: Value = serde_json::from_str(
        &std::fs::read_to_string(fixtures().join("grid_expected.json")).unwrap(),
    )
    .unwrap();
    let out = |stats: Value, by: &str, need: u32, places: Value| {
        run(
            "grid",
            json!({"id": "grid_test", "input": {"path": "grid.nc", "variable": "tas"}, "places": places, "by": by, "stats": stats,
                "min_count": need, "output": {"id": "grid_test", "path": "out.json", "licence": OPEN, "credit": "Invented Survey"}}),
        )
        .unwrap()
        .0
    };
    let b = out(
        json!(["median", "mean"]),
        "week",
        4,
        json!([{"kind": "box", "id": "box", "name": "A box", "south": 49.0, "north": 51.0, "west": -119.0, "east": -117.0}]),
    );
    close(
        &b["arrays"]["tas_median"],
        &exp["box_week_median"],
        "box weekly median",
    );
    close(
        &b["arrays"]["tas_mean"],
        &exp["box_week_mean"],
        "box weekly mean",
    );
    assert_eq!(b["descriptor"]["dims"]["time"], 6);
    let v = &b["descriptor"]["variables"]["tas_median"]["attributes"];
    assert_eq!(v["made"], "grid_test");
    assert!(
        v["method"]
            .as_str()
            .unwrap()
            .starts_with("weekly median of 6-hourly values, a period kept where it has at least 4"),
        "{}",
        v["method"]
    );
    assert!(v["inputs"].as_str().unwrap().starts_with("fnv1a64-bytes:"));
    assert_eq!(v["statistic"], "median");
    assert_eq!(v["licence"], OPEN);
    assert!(
        b["about"]
            .as_str()
            .unwrap()
            .contains("cos-latitude weighted mean of 25 cells"),
        "{}",
        b["about"]
    );
    let p = out(
        json!(["p90"]),
        "day",
        1,
        json!([{"kind": "point", "id": "pt", "name": "A point", "lat": 50.1, "lon": -118.2}]),
    );
    close(
        &p["arrays"]["tas_p90"],
        &exp["point_day_p90"],
        "point daily 90th percentile",
    );
    assert!(
        p["about"]
            .as_str()
            .unwrap()
            .contains("the cell at 50.000, -118.000"),
        "{}",
        p["about"]
    );
}

#[test]
fn periods_agree_with_the_engines_own_buckets() {
    let src = fixtures().join("daily.src.json");
    let (desc, arrays) = sg_cli::io::read_json_source(&src.to_string_lossy()).unwrap();
    for stat in ["mean", "median"] {
        let (out, _) = run(
            "engine",
            json!({"id": "agree", "input": {"path": "daily.src.json"}, "by": "week", "stats": [stat], "output": {"id": "agree", "path": "out.json"}}),
        )
        .unwrap();
        // The engine: the same daily source, by week with the same statistic.
        let mut s = Session::new(Caller::Web);
        s.add_source(&json!({"source": desc}), arrays.clone())
            .unwrap();
        let mut take = s
            .run(
                "take.blank",
                &json!({"sources": [{"id": "invented_daily"}], "by": "week"}),
            )
            .unwrap()["take"]
            .clone();
        take["shapers"][0]["fields"][0]["stat"] = json!(stat);
        take["kind"] = json!("take/1");
        s.run("plan.set", &json!({"name": "w", "plan": take}))
            .unwrap();
        let v = s
            .run(
                "take.fields",
                &json!({"take": "w", "field": "invented_daily.level"}),
            )
            .unwrap();
        let labels = v["labels"].as_array().unwrap();
        assert_eq!(
            labels[0], "2002-12-30",
            "the first week starts on the Monday before 2003-01-01"
        );
        let n = labels.len();
        assert_eq!(out["descriptor"]["dims"]["time"], n);
        let ours = out["arrays"][format!("level_{stat}")].as_array().unwrap();
        for (k, row) in v["rows"].as_array().unwrap().iter().enumerate() {
            close(
                &json!(ours[k * n..(k + 1) * n]),
                &row["values"],
                &format!("{stat}, site {k}"),
            );
        }
        // The input's own licence and direction travel; the making is added.
        let a = &out["descriptor"]["variables"][format!("level_{stat}")]["attributes"];
        assert_eq!(
            (
                a["licence"].as_str(),
                a["direction"].as_str(),
                a["made"].as_str()
            ),
            (Some(OPEN), Some("down"), Some("agree"))
        );
    }
}

#[test]
fn the_same_recipe_writes_the_same_bytes() {
    let r = json!({"id": "same", "input": {"path": "grid.nc", "variable": "tas"}, "by": "day", "stats": ["mean", "trim10", "mad"],
        "places": [{"kind": "box", "id": "b", "name": "B", "south": 48.0, "north": 52.0, "west": -120.0, "east": -116.0, "min_coverage": 0.5}],
        "output": {"id": "same", "path": "out.json", "licence": OPEN, "credit": "Invented Survey"}});
    let a = run("same1", r.clone()).unwrap().1;
    let b = run("same2", r).unwrap().1;
    assert_eq!(a, b);
}

#[test]
fn refusals_are_in_words() {
    let base = json!({"id": "no", "input": {"path": "grid.nc", "variable": "tas"}, "by": "day", "stats": ["mean"],
        "places": [{"kind": "point", "id": "p", "name": "P", "lat": 50.0, "lon": -118.0}], "output": {"id": "no", "path": "out.json"}});
    let e = run("lic", base.clone()).unwrap_err();
    assert!(e.contains("no licence or credit"), "{e}");
    let mut far = base.clone();
    far["output"]["licence"] = json!(OPEN);
    far["output"]["credit"] = json!("C");
    far["places"][0]["lat"] = json!(10.0);
    assert!(run("far", far.clone()).unwrap_err().contains("km away"));
    let mut st = far.clone();
    st["places"][0]["lat"] = json!(50.0);
    st["stats"] = json!(["mode"]);
    assert!(run("stat", st).unwrap_err().contains("is not a statistic"));
    let mut name = far.clone();
    name["places"][0]["lat"] = json!(50.0);
    name["output"]["name"] = json!("2m_temp");
    let e = run("name", name).unwrap_err();
    assert!(
        e.contains("nothing was written") && e.contains("2m_temp"),
        "{e}"
    );
    // A bearing has no mean.
    let d = scratch("bearing");
    let mut src: Value =
        serde_json::from_str(&std::fs::read_to_string(fixtures().join("daily.src.json")).unwrap())
            .unwrap();
    src["descriptor"]["variables"]["level"]["attributes"]["direction"] = json!("bearing");
    std::fs::write(d.join("wind.src.json"), src.to_string()).unwrap();
    std::fs::write(d.join("r.json"), json!({"schema": "sg-recipe/1", "id": "w", "input": {"path": "wind.src.json"}, "by": "week", "stats": ["mean"], "output": {"id": "w", "path": "o.json"}}).to_string()).unwrap();
    let e = reduce::reduce(&d.join("r.json").to_string_lossy()).unwrap_err();
    assert!(e.contains("compass bearing"), "{e}");
}

#[test]
fn check_opens_files_as_the_studio_does() {
    let r = check::check(&[fixtures()
        .join("daily.src.json")
        .to_string_lossy()
        .to_string()]);
    assert_eq!(r["ok"], true, "{}", check::words(&r));
    assert_eq!(r["blank"]["by"], "day");
    assert_eq!(r["blank"]["steps"], 120);
    assert!(r["files"][0]["id"].as_str().unwrap().starts_with("own."));
    // A count clash and a name with a dot are found before the studio sees them.
    let d = scratch("check");
    let mut src: Value =
        serde_json::from_str(&std::fs::read_to_string(fixtures().join("daily.src.json")).unwrap())
            .unwrap();
    src["descriptor"]["variables"]["level_n"] = src["descriptor"]["variables"]["level"].clone();
    src["arrays"]["level_n"] = src["arrays"]["level"].clone();
    std::fs::write(d.join("clash.json"), src.to_string()).unwrap();
    let r = check::check(&[d.join("clash.json").to_string_lossy().to_string()]);
    assert_eq!(r["ok"], false);
    assert!(
        check::words(&r).contains("would clash with the count"),
        "{}",
        check::words(&r)
    );
    // The id is the page's: FNV-1a 32 over UTF-16 code units (own.js), known values.
    assert_eq!(check::fnv32(""), "811c9dc5");
    assert_eq!(check::fnv32("a"), "e40c292c");
}

#[test]
fn the_pages_limits_are_copied_exactly() {
    let web = Path::new(env!("CARGO_MANIFEST_DIR")).join("../web");
    let read = |f: &str| std::fs::read_to_string(web.join(f)).unwrap();
    assert!(read("own.js").contains(&format!("const MAX_FILES = {};", check::MAX_FILES)));
    assert!(
        read("sources.js").contains("const MAX_ELEMENTS = 5e6;") && check::MAX_VALUES == 5_000_000
    );
    assert!(
        read("own.js").contains("const MAX_PACK_VALUES = 2e7;")
            && check::MAX_PACK_VALUES == 20_000_000
    );
    assert!(
        read("studio.js").contains("const OWN_MAX_BYTES = 80e6;") && check::MAX_BYTES == 80_000_000
    );
}

// A Zarr store is a folder: its identity hashes each file's place in it and its bytes (before
// 0.3's review, a folder failed to open as a file).
#[test]
fn a_folder_input_hashes_and_a_changed_byte_changes_it() {
    let d = std::env::temp_dir().join(format!("sgu-fnv-{}", std::process::id()));
    std::fs::create_dir_all(d.join("v")).unwrap();
    std::fs::write(d.join(".zgroup"), b"{}").unwrap();
    std::fs::write(d.join("v/0"), b"abc").unwrap();
    let a = crate::check::fnv64_file(&d).unwrap();
    std::fs::write(d.join("v/0"), b"abd").unwrap();
    let b = crate::check::fnv64_file(&d).unwrap();
    std::fs::remove_dir_all(&d).unwrap();
    assert_ne!(a, b);
    assert_eq!(
        crate::check::fnv64_file(std::path::Path::new("Cargo.toml"))
            .unwrap()
            .len(),
        16
    );
}

// ---- Components. Fixtures: `scripts/make_component_fixtures.py`, invented, with a numpy
// implementation of the preparation separate from the Rust one.

fn comp_recipe(extra: Value) -> Value {
    let mut r = json!({"id": "comp_test", "input": {"path": "sites4.src.json", "variables": ["flow"]}, "by": "month",
        "stats": ["mean", "p90"], "min_count": 20,
        "components": {"of": "sites", "series": ["A", "B", "C", "D"], "transform": "log", "fit_step": "day",
            "anomaly": {"against": "day-of-year", "window_days": 31, "base": ["2001-01-01", "2010-12-31"]},
            "method": "pca", "keep": 2},
        "output": {"id": "comp_test", "path": "out.json"}});
    for (k, v) in extra.as_object().unwrap() {
        if k == "components" {
            for (a, b) in v.as_object().unwrap() {
                r["components"][a] = b.clone();
            }
        } else {
            r[k] = v.clone();
        }
    }
    r
}

/// Runs a components recipe with the fixtures' weights copied beside it.
fn run_comp(tag: &str, extra: Value) -> Result<(Value, PathBuf), String> {
    let d = scratch(tag);
    std::fs::copy(
        fixtures().join("sites4_weights.json"),
        d.join("sites4_weights.json"),
    )
    .unwrap();
    let mut recipe = comp_recipe(extra);
    recipe["input"]["path"] = json!(fixtures().join("sites4.src.json").to_string_lossy());
    recipe["schema"] = json!("sg-recipe/1");
    let p = d.join("recipe.json");
    std::fs::write(&p, recipe.to_string()).unwrap();
    let (out, _) = reduce::reduce(&p.to_string_lossy())?;
    Ok((
        serde_json::from_str(&std::fs::read_to_string(out).unwrap()).unwrap(),
        d,
    ))
}

#[test]
fn components_prepare_and_project_as_numpy_does() {
    let exp: Value = serde_json::from_str(
        &std::fs::read_to_string(fixtures().join("sites4_expected.json")).unwrap(),
    )
    .unwrap();
    let (out, d) = run_comp(
        "comp-proj",
        json!({"components": {"fitted": "sites4_weights.json", "keep_anomalies": true}}),
    )
    .unwrap();
    // The prepared anomalies, value for value (a gap where numpy has one).
    let head: Value =
        serde_json::from_str(&std::fs::read_to_string(d.join("out.anomalies.json")).unwrap())
            .unwrap();
    let bytes = std::fs::read(d.join("out.anomalies.f64")).unwrap();
    let vals: Vec<f64> = bytes
        .as_chunks::<8>()
        .0
        .iter()
        .map(|c| f64::from_le_bytes(*c))
        .collect();
    let t = head["shape"][1].as_u64().unwrap() as usize;
    for (k, row) in exp["anomalies"].as_array().unwrap().iter().enumerate() {
        let got: Vec<Value> = vals[k * t..(k + 1) * t]
            .iter()
            .map(|x| if x.is_finite() { json!(x) } else { Value::Null })
            .collect();
        close(&json!(got), row, &format!("anomalies of series {k}"));
    }
    // Scores summarised by month: the fixed weights applied, a gap where any series has one.
    for (c, name) in [("c1", "pc1"), ("c2", "pc2")] {
        close(
            &out["arrays"][format!("{name}_mean")],
            &exp[format!("{c}_mean")],
            &format!("{name} monthly mean"),
        );
        close(
            &out["arrays"][format!("{name}_p90")],
            &exp[format!("{c}_p90")],
            &format!("{name} monthly 90th percentile"),
        );
    }
    let a = &out["descriptor"]["variables"]["pc2_mean"]["attributes"];
    for k in [
        "made", "method", "inputs", "fit", "sign", "licence", "credit",
    ] {
        assert!(
            a[k].as_str().is_some_and(|s| !s.is_empty()),
            "pc2_mean has no {k}"
        );
    }
    assert!(
        a["method"]
            .as_str()
            .unwrap()
            .contains("seasonal-correlation")
    );
    assert_eq!(out["descriptor"]["variables"]["pc1_mean"]["units"], "1");
    assert!(
        a["method"]
            .as_str()
            .unwrap()
            .contains("weights from sites4_weights.json"),
        "the method names the weights file it applied: {}",
        a["method"]
    );
}

#[test]
fn a_fitted_run_leaves_no_anomalies_and_a_refused_run_takes_them_away() {
    let (_, d) = run_comp(
        "comp-noanom",
        json!({"components": {"fitted": "sites4_weights.json"}}),
    )
    .unwrap();
    assert!(!d.join("out.anomalies.f64").exists() && !d.join("out.anomalies.json").exists());
    // Asked to keep them, but refused after they were written: they go with the refusal.
    let e = run_comp(
        "comp-anom-refused",
        json!({"components": {"fitted": "w.json", "keep_anomalies": true}}),
    );
    assert!(e.is_err());
    let d = scratch("comp-anom-refused");
    assert!(
        !d.join("out.anomalies.f64").exists() && !d.join("out.anomalies.json").exists(),
        "a refused run left its anomalies behind"
    );
}

/// A copy of the fixture weights, changed, written as `w.json` in the folder `run_comp` uses.
fn weights_variant(tag: &str, change: impl Fn(&mut Value)) {
    let mut w: Value = serde_json::from_str(
        &std::fs::read_to_string(fixtures().join("sites4_weights.json")).unwrap(),
    )
    .unwrap();
    change(&mut w);
    std::fs::write(scratch(tag).join("w.json"), w.to_string()).unwrap();
}

#[test]
fn a_weights_file_is_checked_before_it_is_applied() {
    let refused = |tag: &str, method: &str, change: &dyn Fn(&mut Value), want: &str| {
        weights_variant(tag, change);
        let mut c = json!({"fitted": "w.json", "keep_anomalies": true});
        if method == "kmedoids" {
            c["method"] = json!("kmedoids");
        }
        let e = run_comp(tag, json!({ "components": c })).unwrap_err();
        assert!(e.contains(want), "{tag}: {e}");
        let d = scratch(tag);
        assert!(
            !d.join("out.anomalies.f64").exists(),
            "{tag}: anomalies left"
        );
    };
    refused(
        "w-method",
        "kmedoids",
        &|w| w["method"] = json!("pca"),
        "its weights are from method pca, but the recipe asks for kmedoids",
    );
    refused(
        "w-name",
        "pca",
        &|w| w["components"][1]["name"] = json!("x"),
        "a component is named \"x\"",
    );
    refused(
        "w-name-utf8",
        "pca",
        &|w| w["components"][1]["name"] = json!("é"),
        "a component is named",
    );
    refused(
        "w-count",
        "pca",
        &|w| {
            w["components"].as_array_mut().unwrap().pop();
        },
        "it holds 1 components, but the recipe keeps 2",
    );
    refused(
        "w-medoid",
        "kmedoids",
        &|w| {
            w["method"] = json!("kmedoids");
            for (k, m) in [(0, "A"), (1, "Z")] {
                w["components"][k]["name"] = json!(format!("g{}", k + 1));
                w["components"][k]["medoid"] = json!(m);
            }
        },
        "group g2 is named after \"Z\", which is not one of its series",
    );
}

/// The fitter needs python3 with numpy (`SGU_PYTHON`, as `sgu` itself reads it); without it the
/// test says so and does not pass silently.
fn have_numpy() -> bool {
    std::process::Command::new(std::env::var_os("SGU_PYTHON").unwrap_or_else(|| "python3".into()))
        .args(["-I", "-c", "import numpy"])
        .status()
        .is_ok_and(|s| s.success())
}

#[test]
fn components_fitted_by_the_fitter_recover_the_planted_patterns_and_repeat_exactly() {
    assert!(
        have_numpy(),
        "the components tests need python3 with numpy (the fitter, fit/sgu_fit.py)"
    );
    let (a, d1) = run_comp(
        "comp-fit-1",
        json!({"components": {"anchor": "A", "boot": 50}}),
    )
    .unwrap();
    let (b, d2) = run_comp(
        "comp-fit-2",
        json!({"components": {"anchor": "A", "boot": 50}}),
    )
    .unwrap();
    assert_eq!(a, b, "the same recipe gives the same file");
    assert_eq!(
        std::fs::read(d1.join("out.weights.json")).unwrap(),
        std::fs::read(d2.join("out.weights.json")).unwrap(),
        "the same weights"
    );
    let w: Value =
        serde_json::from_str(&std::fs::read_to_string(d1.join("out.weights.json")).unwrap())
            .unwrap();
    let pc = |k: usize| -> Vec<f64> {
        w["components"][k]["weights"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_f64().unwrap())
            .collect()
    };
    // pc1: all four the same sign; pc2: A and B against C and D, positive at the anchor A.
    assert!(pc(0).iter().all(|x| *x > 0.2), "pc1 {:?}", pc(0));
    let p2 = pc(1);
    assert!(
        p2[0] > 0.2 && p2[1] > 0.2 && p2[2] < -0.2 && p2[3] < -0.2,
        "pc2 {p2:?}"
    );
    assert!(w["components"][0]["share"].as_f64().unwrap() > 0.4);
    // The anomalies are not kept unless asked.
    assert!(!d1.join("out.anomalies.f64").exists());
    assert!(
        b["descriptor"]["variables"]["pc1_mean"]["attributes"]["sign"]
            .as_str()
            .unwrap()
            .contains("Gauge A")
    );
}

#[test]
fn kmedoids_groups_follow_the_planted_seesaw() {
    assert!(have_numpy(), "the components tests need python3 with numpy");
    let (out, d) = run_comp(
        "comp-km",
        json!({"components": {"method": "kmedoids", "keep": 2}}),
    )
    .unwrap();
    let w: Value =
        serde_json::from_str(&std::fs::read_to_string(d.join("out.weights.json")).unwrap())
            .unwrap();
    let mut groups: Vec<Vec<String>> = w["components"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| {
            let mut m: Vec<String> = c["members"]
                .as_array()
                .unwrap()
                .iter()
                .map(|x| x.as_str().unwrap().to_string())
                .collect();
            m.sort();
            m
        })
        .collect();
    groups.sort();
    assert_eq!(groups, vec![vec!["A", "B"], vec!["C", "D"]]);
    assert!(
        out["descriptor"]["variables"]["g1_mean"]["attributes"]["long_name"]
            .as_str()
            .unwrap()
            .starts_with("group 1 (around Gauge")
    );
}

#[test]
fn components_refusals_are_in_words() {
    let refuse = |tag: &str, extra: Value, want: &str| {
        let e = run_comp(tag, extra).unwrap_err();
        assert!(e.contains(want), "{tag}: {e}");
    };
    refuse(
        "r-base",
        json!({"components": {"anomaly": {"against": "day-of-year", "base": ["2001-01-01", "2009-12-30"]}}}),
        "under 10 years",
    );
    refuse(
        "r-log",
        json!({"components": {"series": ["A", "E"]}}),
        "the log of a value at or below zero",
    );
    refuse(
        "r-coarse",
        json!({"by": "week", "components": {"fit_step": "month", "anomaly": {"against": "month", "base": ["2001-01-01", "2010-12-31"]}}}),
        "coarser than the output step",
    );
    refuse(
        "r-keep",
        json!({"components": {"keep": 7}}),
        "keep is 1 to 6",
    );
    refuse(
        "r-against",
        json!({"components": {"anomaly": {"against": "month", "base": ["2001-01-01", "2010-12-31"]}}}),
        "takes anomalies against day-of-year",
    );
    refuse(
        "r-series",
        json!({"components": {"series": ["A", "Z"]}}),
        "no site \"Z\"",
    );
    refuse(
        "r-stat",
        json!({"stats": ["sum"]}),
        "a score's sum or count has no meaning",
    );
    refuse(
        "r-complete",
        json!({"components": {"min_complete": 1.0, "fit_on": "all"}}),
        "Most missing: Gauge",
    );
    refuse(
        "r-other",
        json!({"components": {"series": ["A", "B", "C"], "fitted": "sites4_weights.json"}}),
        "its weights are for other series",
    );
    refuse(
        "r-prep",
        json!({"components": {"scale": "correlation", "fitted": "sites4_weights.json"}}),
        "fitted on data prepared as",
    );
    // A record that starts late is judged against the whole base period, not the steps it has.
    refuse(
        "r-late",
        json!({"from": "2004-01-01", "components": {"fitted": "sites4_weights.json"}}),
        "Gauge A (70% of the base period, values from 2004-01-01 to 2010-12-31)",
    );
    refuse(
        "r-late-span",
        json!({"from": "2004-01-01", "components": {"fitted": "sites4_weights.json", "min_coverage": 0.5}}),
        "under 10 years of the base period 2001-01-01 to 2010-12-31 have values, and a climatology needs at least 10: Gauge A (values from 2004-01-01 to 2010-12-31)",
    );
    // One fit step missing at the start of a 10-year base is not "under 10 years".
    if let Err(e) = run_comp(
        "r-late-one-step",
        json!({"from": "2001-01-02", "components": {"fitted": "sites4_weights.json"}}),
    ) {
        assert!(!e.contains("under 10 years"), "r-late-one-step: {e}");
    }
    // The window is a day-of-year setting: a monthly anomaly does not check it.
    if let Err(e) = run_comp(
        "r-window-month",
        json!({"components": {"fit_step": "month", "anomaly": {"against": "month", "window_days": 30, "base": ["2001-01-01", "2010-12-31"]}}}),
    ) {
        assert!(!e.contains("odd number of days"), "r-window-month: {e}");
    }
    refuse(
        "r-window",
        json!({"components": {"anomaly": {"against": "day-of-year", "window_days": 30, "base": ["2001-01-01", "2010-12-31"]}}}),
        "an odd number of days",
    );
    refuse(
        "r-km-anchor",
        json!({"components": {"method": "kmedoids", "anchor": "A"}}),
        "k-medoids group has no sign to set",
    );
    refuse(
        "r-km-keep",
        json!({"components": {"method": "kmedoids", "keep": 1}}),
        "k-medoids makes 2 to 6 groups",
    );
}

#[test]
fn a_pack_names_each_source_as_the_page_would() {
    let d = scratch("pack");
    let src = fixtures().join("daily.src.json");
    let out = d.join("p.sgpack.json");
    let (_, r) = crate::pack::pack(
        &out.to_string_lossy(),
        "A test pack",
        &[src.to_string_lossy().to_string()],
    )
    .unwrap();
    let text = std::fs::read_to_string(&src).unwrap();
    let id = format!("own.{}.invented_daily", check::fnv32(&text));
    assert_eq!(r["sources"][0], json!(id));
    let p: Value = serde_json::from_str(&std::fs::read_to_string(&out).unwrap()).unwrap();
    assert_eq!(p["schema"], "sg-pack/1");
    assert_eq!(p["private"], true);
    assert_eq!(p["sources"][0]["source"]["descriptor"]["id"], json!(id));
    assert_eq!(
        p["id"],
        json!(format!("own.{}", check::fnv32(&id))),
        "the pack's id from its sorted source ids, as own.js"
    );
    assert_eq!(p["takes"], json!([]));
    let e = crate::pack::pack(
        &out.to_string_lossy(),
        "",
        &[src.to_string_lossy().to_string()],
    )
    .unwrap_err();
    assert!(e.contains("a title"), "{e}");
}

fn run_cells(tag: &str, comps: Value) -> Result<(Value, PathBuf), String> {
    run_cells_out(
        tag,
        comps,
        json!({"id": "cells_test", "path": "out.json", "licence": OPEN, "credit": "Invented Survey"}),
    )
}

fn run_cells_out(tag: &str, comps: Value, output: Value) -> Result<(Value, PathBuf), String> {
    let d = scratch(tag);
    std::fs::copy(
        fixtures().join("cells_weights.json"),
        d.join("cells_weights.json"),
    )
    .unwrap();
    let mut c = json!({"of": "cells", "fit_step": "week",
        "anomaly": {"against": "week-of-year", "base": ["2001-01-01", "2010-12-31"]}, "method": "pca", "keep": 2});
    for (k, v) in comps.as_object().unwrap() {
        c[k] = v.clone();
    }
    let recipe = json!({"schema": "sg-recipe/1", "id": "cells_test",
        "input": {"path": fixtures().join("cells.zarr").to_string_lossy(), "variable": "tas"},
        "by": "month", "stats": ["mean"], "components": c, "output": output});
    let p = d.join("recipe.json");
    std::fs::write(&p, recipe.to_string()).unwrap();
    let (out, _) = reduce::reduce(&p.to_string_lossy())?;
    Ok((
        serde_json::from_str(&std::fs::read_to_string(out).unwrap()).unwrap(),
        d,
    ))
}

#[test]
fn cells_aggregate_to_weeks_and_project_as_numpy_does() {
    let exp: Value = serde_json::from_str(
        &std::fs::read_to_string(fixtures().join("cells_expected.json")).unwrap(),
    )
    .unwrap();
    let (out, d) = run_cells(
        "cells-proj",
        json!({"fitted": "cells_weights.json", "keep_anomalies": true, "min_complete": 0.5}),
    )
    .unwrap();
    let head: Value =
        serde_json::from_str(&std::fs::read_to_string(d.join("out.anomalies.json")).unwrap())
            .unwrap();
    assert_eq!(head["shape"][0], 20, "every cell a series");
    let bytes = std::fs::read(d.join("out.anomalies.f64")).unwrap();
    let vals: Vec<f64> = bytes
        .as_chunks::<8>()
        .0
        .iter()
        .map(|c| f64::from_le_bytes(*c))
        .collect();
    let t = head["shape"][1].as_u64().unwrap() as usize;
    for (k, row) in exp["anomalies"].as_array().unwrap().iter().enumerate() {
        let got: Vec<Value> = vals[k * t..(k + 1) * t]
            .iter()
            .map(|x| if x.is_finite() { json!(x) } else { Value::Null })
            .collect();
        close(&json!(got), row, &format!("weekly anomalies of cell {k}"));
    }
    close(
        &out["arrays"]["pc1_mean"],
        &exp["c1_mean"],
        "cells pc1 monthly mean",
    );
    close(
        &out["arrays"]["pc2_mean"],
        &exp["c2_mean"],
        "cells pc2 monthly mean",
    );
    assert!(
        out["descriptor"]["variables"]["pc1_mean"]["attributes"]["method"]
            .as_str()
            .unwrap()
            .contains("cos-latitude")
    );
    // The covariance scale keeps the input's units.
    assert_eq!(out["descriptor"]["variables"]["pc1_mean"]["units"], "degC");
}

#[test]
fn a_region_around_the_whole_globe_holds_every_cell() {
    let (_, d) = run_cells(
        "cells-globe",
        json!({"fitted": "cells_weights.json", "keep_anomalies": true, "min_complete": 0.5,
            "region": {"south": -90.0, "north": 90.0, "west": -180.0, "east": 180.0}}),
    )
    .unwrap();
    let head: Value =
        serde_json::from_str(&std::fs::read_to_string(d.join("out.anomalies.json")).unwrap())
            .unwrap();
    assert_eq!(head["shape"][0], 20, "every cell a series");
}

#[test]
fn a_grid_without_a_licence_is_refused_before_any_work() {
    let e = run_cells_out(
        "cells-nolicence",
        json!({"anchor": "east", "boot": 0}),
        json!({"id": "cells_test", "path": "out.json", "credit": "Invented Survey"}),
    )
    .unwrap_err();
    assert!(e.contains("no licence or credit"), "{e}");
    let d = scratch("cells-nolicence");
    assert!(
        !d.join("out.weights.json").exists() && !d.join("out.anomalies.json").exists(),
        "the fitter ran before the licence was checked"
    );
}

#[test]
fn cells_fitted_recover_the_planted_dipole_with_an_anchor() {
    assert!(have_numpy(), "the components tests need python3 with numpy");
    let (_, d) = run_cells("cells-fit", json!({"anchor": "east", "boot": 40})).unwrap();
    let w: Value =
        serde_json::from_str(&std::fs::read_to_string(d.join("out.weights.json")).unwrap())
            .unwrap();
    let p2: Vec<f64> = w["components"][1]["weights"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_f64().unwrap())
        .collect();
    // Columns 0 and 1 are west, 3 and 4 east, in every row; the middle column is 0.
    for row in 0..4 {
        let (west, east) = (
            p2[row * 5] + p2[row * 5 + 1],
            p2[row * 5 + 3] + p2[row * 5 + 4],
        );
        assert!(east > 0.1 && west < -0.1, "row {row}: {p2:?}");
    }
    assert!(
        w["components"][1]["sign"]
            .as_str()
            .unwrap()
            .contains("east half")
    );
}

#[test]
fn reduce_drops_input_only_attributes_keeps_a_full_turn_box_whole_and_writes_beside_itself() {
    // Attributes that described the input values do not follow a statistic.
    let d = scratch("attrs");
    let mut src: Value =
        serde_json::from_str(&std::fs::read_to_string(fixtures().join("daily.src.json")).unwrap())
            .unwrap();
    let a = &mut src["descriptor"]["variables"]["level"]["attributes"];
    a["valid_max"] = json!("9.0");
    a["cell_methods"] = json!("time: mean");
    a["_FillValue"] = json!("-999");
    std::fs::write(d.join("in.json"), src.to_string()).unwrap();
    let recipe = |out: &str, vars: Value| {
        json!({"schema": "sg-recipe/1", "id": "attrs", "input": {"path": "in.json", "variables": vars}, "by": "week",
               "stats": ["mean"], "output": {"id": "attrs", "path": out}})
    };
    let p = d.join("recipe.json");
    std::fs::write(&p, recipe("out.json", json!(["level"])).to_string()).unwrap();
    let (out, _) = reduce::reduce(&p.to_string_lossy()).unwrap();
    let o: Value = serde_json::from_str(&std::fs::read_to_string(out).unwrap()).unwrap();
    let v = &o["descriptor"]["variables"]["level_mean"]["attributes"];
    for k in ["valid_max", "cell_methods", "_FillValue"] {
        assert!(v.get(k).is_none(), "{k} kept: {v}");
    }
    assert!(v["long_name"].as_str().unwrap().contains("invented level"));
    // A variable named twice would be made twice: refused.
    std::fs::write(
        &p,
        recipe("out2.json", json!(["level", "level"])).to_string(),
    )
    .unwrap();
    assert!(
        reduce::reduce(&p.to_string_lossy())
            .unwrap_err()
            .contains("made twice")
    );
    // The output is written beside the recipe only.
    for bad in ["../out.json", "/tmp/sgu-out.json"] {
        std::fs::write(&p, recipe(bad, json!(["level"])).to_string()).unwrap();
        let e = reduce::reduce(&p.to_string_lossy()).unwrap_err();
        assert!(e.contains("beside the recipe"), "{bad}: {e}");
    }
    // A box from -180 to 180 holds every cell, as a box just inside the turn does.
    let cells = |west: f64, east: f64| {
        let (o, _) = run(
            "turn",
            json!({"id": "turn", "input": {"path": "grid.nc", "variable": "tas"}, "by": "day", "stats": ["mean"],
                   "places": [{"kind": "box", "id": "b", "name": "B", "south": -90.0, "north": 90.0, "west": west, "east": east}],
                   "output": {"id": "turn", "path": "out.json", "licence": OPEN, "credit": "Invented Survey"}}),
        )
        .unwrap();
        o["about"].as_str().unwrap().to_string()
    };
    let whole = cells(-180.0, 180.0);
    assert_eq!(whole, cells(-179.99, 179.99));
    // The fixture grid is 9 by 9.
    assert!(whole.contains("mean of 81 cells"), "{whole}");
}

#[test]
fn a_grids_step_words_follow_its_real_spacing() {
    use crate::reduce::grid_step_words as w;
    assert_eq!(w(6.0), "6-hourly");
    assert_eq!(w(24.0), "daily");
    assert_eq!(w(24.0 * 7.0), "7-day");
    assert_eq!(w(24.0 * 30.4), "about 30-day");
}

// ---- sgu sun: the computed sun ----

/// The Meridian song's own `solar.py`, run once for the 100th meridian (fixture): sunrise and
/// sunset (the centre crossing -0.833 degrees) must agree within 2 minutes at 13 latitudes on 4
/// dates, and a day without a crossing must be said so, polar day or polar night.
#[test]
fn sunrise_and_sunset_agree_with_the_songs_solar_py_within_two_minutes() {
    let text = std::fs::read_to_string(fixtures().join("solar_py_expected.json")).unwrap();
    let rows: Value = serde_json::from_str(&text).unwrap();
    let (mut worst, mut n, mut polar) = (0.0_f64, 0, 0);
    for r in rows["rows"].as_array().unwrap() {
        let (date, lat) = (r["date"].as_str().unwrap(), r["lat"].as_f64().unwrap());
        let z = crate::cal::parse_date(date).unwrap();
        let d = crate::sun::day(lat, -100.0, z);
        match (r["sunrise"].as_f64(), r["sunset"].as_f64()) {
            (Some(rise), Some(set)) => {
                let (Some(a), Some(b)) = (d.rise, d.set) else {
                    panic!("{date} {lat}: solar.py has a sunrise, sgu has none");
                };
                for (got, want, what) in [
                    (crate::sun::solar_hours(-100.0, a), rise, "sunrise"),
                    (crate::sun::solar_hours(-100.0, b), set, "sunset"),
                ] {
                    let minutes = (got - want).abs() * 60.0;
                    worst = worst.max(minutes);
                    // solar.py takes one declination per day (noon UTC). Near the equinox at 75 degrees the
                    // declination moves 0.2 degree between that noon and the sunset, which is 3 minutes
                    // there (solar.py with the declination at the sunset's own instant agrees with sgu
                    // to 0.1 minute). Everywhere else the bound is 2 minutes.
                    let loose = lat.abs() == 75.0
                        && what == "sunset"
                        && date[5..7] != *"06"
                        && date[5..7] != *"12";
                    let bound = if loose { 3.5 } else { 2.0 };
                    assert!(
                        minutes <= bound,
                        "{date} {lat} {what}: {minutes:.2} min from solar.py"
                    );
                    n += 1;
                }
                let dl = (d.hours - r["daylength"].as_f64().unwrap()).abs() * 60.0;
                assert!(
                    dl <= 4.0,
                    "{date} {lat} day length: {dl:.2} min from solar.py"
                );
            }
            _ => {
                polar += 1;
                assert!(
                    d.rise.is_none() && d.set.is_none(),
                    "{date} {lat}: no crossing in solar.py"
                );
                let want = r["daylength"].as_f64().unwrap();
                assert_eq!(d.hours, want, "{date} {lat}");
                assert_eq!(
                    d.state,
                    if want == 24.0 {
                        crate::sun::State::PolarDay
                    } else {
                        crate::sun::State::PolarNight
                    }
                );
            }
        }
    }
    assert_eq!(
        (n, polar),
        (80, 12),
        "40 days with a crossing (80 times), 12 without"
    );
    eprintln!("worst sunrise/sunset difference from solar.py: {worst:.2} min over {n} times");
}

#[test]
fn the_sun_file_opens_in_the_studio_says_computed_and_names_its_method() {
    let d = scratch("sun");
    let out = d.join("sun.json").to_string_lossy().to_string();
    let dl = d.join("day.json").to_string_lossy().to_string();
    let lats = [90, 75, 60, 45, 30, 15, 0, -15, -30, -45, -60, -75, -90];
    let list = lats
        .iter()
        .map(|l| format!("{l},-100"))
        .collect::<Vec<_>>()
        .join(";");
    let req = crate::sun::Request {
        sites: crate::sun::sites(&list).unwrap(),
        start: crate::sun::parse_time("2026-06-21").unwrap(),
        end: crate::sun::parse_time("2026-06-24").unwrap(),
        step: crate::sun::parse_step("hour").unwrap(),
        out: out.clone(),
        id: "sun".into(),
        daylength: Some(dl.clone()),
    };
    let reports = crate::sun::sun(&req).unwrap();
    assert!(reports.iter().all(|r| r["ok"] == json!(true)));
    let f: Value = serde_json::from_str(&std::fs::read_to_string(&out).unwrap()).unwrap();
    assert_eq!(f["descriptor"]["dims"]["time"], json!(72));
    assert_eq!(
        f["arrays"]["sun_altitude"].as_array().unwrap().len(),
        13 * 72
    );
    let a = &f["descriptor"]["variables"]["sun_altitude"]["attributes"];
    assert!(a["long_name"].as_str().unwrap().contains("computed"));
    assert!(a["long_name"].as_str().unwrap().contains("not observed"));
    assert!(a["method"].as_str().unwrap().contains("Meeus"));
    assert!(
        f["about"]
            .as_str()
            .unwrap()
            .starts_with("Computed, not observed")
    );
    // The pole at the June solstice holds one altitude near 23.4 degrees all day.
    let pole = &f["arrays"]["sun_altitude"].as_array().unwrap()[..72];
    assert!(
        pole.iter()
            .all(|v| (v.as_f64().unwrap() - 23.4).abs() < 0.1)
    );
    let g: Value = serde_json::from_str(&std::fs::read_to_string(&dl).unwrap()).unwrap();
    assert!(g["about"].as_str().unwrap().contains("polar-day"));
    // Same bytes on a rerun.
    let first = std::fs::read(&out).unwrap();
    crate::sun::sun(&req).unwrap();
    assert_eq!(first, std::fs::read(&out).unwrap());
}

/// Against the existing day-length source (Cooper's one-term declination, no refraction, at
/// 49.6 N): this one adds refraction and the sun's half-width, so it is longer (about 15 minutes a day on average at 49.6 N, up to 21)
/// at 49.6 N and agrees in shape. Measured here, not assumed.
#[test]
fn day_length_agrees_with_the_existing_day_length_source() {
    let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("../data/okanagan_daylength_2010_2024.json");
    let f: Value = serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap();
    let hours = f["arrays"]["daylength"].as_array().unwrap();
    let z0 = crate::cal::parse_date("2010-01-01").unwrap();
    let (mut worst, mut sum) = (0.0_f64, 0.0);
    for (k, h) in hours.iter().enumerate() {
        let mine = crate::sun::day(49.6, -119.6, z0 + k as i64).hours;
        let diff = mine - h.as_f64().unwrap();
        worst = worst.max(diff.abs());
        sum += diff;
    }
    let mean = sum / hours.len() as f64;
    eprintln!(
        "day length at 49.6 N against the existing source: mean {mean:+.3} h, worst {worst:.3} h over {} days",
        hours.len()
    );
    assert!(worst < 0.45, "worst {worst} h");
    assert!(
        mean > 0.15 && mean < 0.30,
        "refraction makes it longer: mean {mean}"
    );
}

#[test]
fn the_step_counts_for_the_meridian_layout_against_the_limit() {
    // 122 breaths of one day each; the take allows 8,192 steps.
    let days = 122 * 1440;
    let (hourly, quarter) = (
        crate::sun::steps(0, days, 60),
        crate::sun::steps(0, days, 15),
    );
    assert_eq!((hourly, quarter), (2_928, 11_712));
    assert_eq!(8_192 / (24 * 4), 85);
    assert!(hourly <= 8_192 && quarter > 8_192);
    assert!(crate::sun::parse_step("0").is_err() && crate::sun::parse_step("15").unwrap() == 15);
    assert!(crate::sun::parse_time("2026-06-21T24:00").is_err());
    assert!(crate::sun::sites("91,0").is_err());
}

fn phase_recipe(d: &Path, extra: Value) -> String {
    let mut r = json!({"schema": "sg-derive/1", "id": "phase_test", "rule": "river_phase/1",
        "input": {"path": fixtures().join("river.src.json").to_string_lossy(), "variable": "discharge", "flag": "discharge_flag", "site": "X1"},
        "from": "2001-10-01", "to": "2002-09-30",
        "output": {"id": "phase_test", "path": "phase.json", "licence": OPEN, "credit": "Invented Survey"}});
    for (k, v) in extra.as_object().unwrap() {
        r[k] = v.clone();
    }
    let p = d.join("recipe.json");
    std::fs::write(&p, r.to_string()).unwrap();
    p.to_string_lossy().into_owned()
}

#[test]
fn river_phase_agrees_with_numpy_keeps_gaps_and_says_how_it_was_made() {
    let exp: Value = serde_json::from_str(
        &std::fs::read_to_string(fixtures().join("river_phase_expected.json")).unwrap(),
    )
    .unwrap();
    let d = scratch("phase");
    let (out, report) = crate::derive::derive(&phase_recipe(&d, json!({}))).unwrap();
    assert_eq!(report["ok"], json!(true));
    let f: Value = serde_json::from_str(&std::fs::read_to_string(out).unwrap()).unwrap();
    close(&f["arrays"]["river_phase"], &exp["day"], "day phase");
    let bars = exp["bar"].as_array().unwrap();
    let per_day: Vec<Value> = (0..exp["day"].as_array().unwrap().len())
        .map(|i| bars[i / 3].clone())
        .collect();
    close(
        &f["arrays"]["river_phase_bar"],
        &Value::Array(per_day),
        "bar phase",
    );
    // The fixture plants gaps: they stay gaps, and the other four phases and a gap all occur.
    let day = f["arrays"]["river_phase"].as_array().unwrap();
    assert!(day.iter().any(Value::is_null));
    for code in 1..=5 {
        assert!(day.iter().any(|x| x.as_f64() == Some(f64::from(code))));
    }
    let v = &f["descriptor"]["variables"]["river_phase"]["attributes"];
    assert_eq!(v["made"], "phase_test");
    assert_eq!(v["rule"], "river_phase/1");
    assert_eq!(v["labels"], "1=dormant 2=rising 3=peak 4=recession 5=low");
    assert!(v["inputs"].as_str().unwrap().starts_with("fnv1a64-bytes:"));
    assert!(f["about"].as_str().unwrap().contains("A gap stays a gap"));
}

#[test]
fn river_phase_refusals_are_in_words() {
    let d = scratch("phase-refuse");
    let e = |extra: Value| crate::derive::derive(&phase_recipe(&d, extra)).unwrap_err();
    assert!(e(json!({"rule": "river_phase/2"})).contains("the rules are"));
    assert!(e(json!({"input": {"path": fixtures().join("river.src.json").to_string_lossy(), "variable": "discharge", "site": "Z"}})).contains("no site"));
    assert!(e(json!({"input": {"path": fixtures().join("river.src.json").to_string_lossy(), "variable": "level", "site": "X1"}})).contains("no variable level"));
    assert!(e(json!({"to": "2001-09-01"})).contains("before from"));
    assert!(
        e(json!({"output": {"id": "p", "path": "../x.json", "licence": OPEN, "credit": "C"}}))
            .contains("beside the recipe")
    );
}

/// A lake-phase or held-flat recipe on the invented lake and dam.
fn lake_recipe(d: &Path, rule: &str, variable: &str, site: &str, extra: Value) -> String {
    let mut r = json!({"schema": "sg-derive/1", "id": "lake_test", "rule": rule,
        "input": {"path": fixtures().join("lake.src.json").to_string_lossy(), "variable": variable, "site": site},
        "from": "2001-10-01", "to": "2002-09-30",
        "output": {"id": "lake_test", "path": "lake.json", "licence": OPEN, "credit": "Invented Survey"}});
    for (k, v) in extra.as_object().unwrap() {
        r[k] = v.clone();
    }
    let p = d.join("recipe.json");
    std::fs::write(&p, r.to_string()).unwrap();
    p.to_string_lossy().into_owned()
}

#[test]
fn lake_phase_and_held_flat_agree_with_numpy_and_keep_gaps() {
    for (rule, var, site, field, want, codes) in [
        (
            "lake_phase/1",
            "level",
            "L1",
            "lake_phase",
            "lake_phase_expected.json",
            1..=4,
        ),
        (
            "held_flat/1",
            "discharge",
            "D1",
            "held_flat",
            "held_flat_expected.json",
            0..=1,
        ),
    ] {
        let exp: Value =
            serde_json::from_str(&std::fs::read_to_string(fixtures().join(want)).unwrap()).unwrap();
        let d = scratch(field);
        let (out, report) =
            crate::derive::derive(&lake_recipe(&d, rule, var, site, json!({}))).unwrap();
        assert_eq!(report["ok"], json!(true));
        let f: Value = serde_json::from_str(&std::fs::read_to_string(out).unwrap()).unwrap();
        close(&f["arrays"][field], &exp["day"], field);
        let bars = exp["bar"].as_array().unwrap();
        let per_day: Vec<Value> = (0..exp["day"].as_array().unwrap().len())
            .map(|i| bars[i / 3].clone())
            .collect();
        close(
            &f["arrays"][&format!("{field}_bar")],
            &Value::Array(per_day),
            field,
        );
        let day = f["arrays"][field].as_array().unwrap();
        assert!(
            day.iter().any(Value::is_null),
            "{field}: the planted gap stays a gap"
        );
        for c in codes {
            assert!(
                day.iter().any(|x| x.as_f64() == Some(f64::from(c))),
                "{field}: code {c}"
            );
        }
        assert_eq!(
            f["descriptor"]["variables"][field]["attributes"]["rule"],
            rule
        );
    }
}

#[test]
fn lake_phase_and_held_flat_refusals_are_in_words() {
    let d = scratch("lake-refuse");
    let e = |rule: &str, var: &str, site: &str, extra: Value| {
        crate::derive::derive(&lake_recipe(&d, rule, var, site, extra)).unwrap_err()
    };
    assert!(e("lake_phase/1", "discharge", "D1", json!({})).contains("a level in metres"));
    assert!(
        e("held_flat/1", "discharge", "D1", json!({"min_run": 4})).contains("takes no min_run")
    );
    let flagged = json!({"input": {"path": fixtures().join("lake.src.json").to_string_lossy(), "variable": "level", "site": "L1", "flag": "level"}});
    assert!(e("lake_phase/1", "level", "L1", flagged).contains("reads no flag"));
}

#[test]
fn sgu_sun_refuses_an_unknown_flag_or_a_flag_without_a_value() {
    let a = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    assert!(
        crate::sun::check_flags(&a(&[
            "--sites",
            "49,-118",
            "--start",
            "2026-01-01",
            "--daylength",
            "d.json"
        ]))
        .is_ok()
    );
    assert_eq!(
        crate::sun::check_flags(&a(&["--sites", "49,-118", "--day-length", "d.json"])).unwrap_err(),
        "sgu sun does not take --day-length"
    );
    assert_eq!(
        crate::sun::check_flags(&a(&["--out", "--id", "x"])).unwrap_err(),
        "--out needs a value"
    );
    assert_eq!(
        crate::sun::check_flags(&a(&["--out"])).unwrap_err(),
        "--out needs a value"
    );
}
