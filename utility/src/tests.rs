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
