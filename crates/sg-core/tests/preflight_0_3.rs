//! Faults the 0.3 pre-release review found in reading and importing a table, each reproduced
//! before it was fixed. Tables and values are invented.
use serde_json::Value;
use sg_core::import::{Answers, to_source};
use sg_core::table::{Options, read};

fn imp(t: &str, a: &str) -> Result<Value, String> {
    let a: Answers = serde_json::from_str(a).unwrap();
    to_source(t, &a).map_err(|e| format!("{e:?}"))
}
const DAILY: &str = r#""time":{"column":"date","form":"year-first"}"#;

#[test]
fn a_first_cell_ending_in_an_accented_letter_is_read() {
    let t = read("place,v\nCafé,1\nGaspé,2\n", &Options::default()).unwrap();
    assert_eq!(t.rows.len(), 2, "both rows are data");
}

#[test]
fn a_place_id_keeps_its_leading_zeros() {
    let s = imp(
        "date,site,v\n2025-01-01,01646500,1\n2025-01-02,01646500,2\n",
        &format!(r#"{{"id":"g",{DAILY},"place":{{"column":"site"}},"values":[{{"column":"v","name":"v"}}]}}"#),
    )
    .unwrap();
    assert_eq!(s["descriptor"]["sites"][0]["name"], "01646500");
    assert_eq!(s["descriptor"]["sites"][0]["id"], "s_01646500");
}

#[test]
fn a_text_with_spaces_round_it_is_answered_as_written() {
    let s = imp(
        "date,v\n2025-01-01,1\n2025-01-02, ice\n",
        &format!(r#"{{"id":"g",{DAILY},"values":[{{"column":"v","name":"v","texts":{{" ice":{{"as":"gap"}}}}}}]}}"#),
    )
    .unwrap();
    assert_eq!(s["arrays"]["v"][1], Value::Null);
}

#[test]
fn a_count_of_rows_has_no_units_of_what_it_counts() {
    let s = imp(
        "year,v\n0,1\n0,2\n1,3\n",
        r#"{"id":"g","time":{"column":"year","count":{"unit":"year","from":1800}},"values":[{"column":"v","name":"v","units":"mm","combine":"count"}]}"#,
    )
    .unwrap();
    assert_eq!(s["descriptor"]["variables"]["v"]["units"], "1");
}

#[test]
fn categories_carry_the_licence_and_credit() {
    let s = imp(
        "date,c\n2025-01-01,A\n2025-01-02,P\n",
        &format!(r#"{{"id":"g",{DAILY},"categories":[{{"column":"c","name":"q"}}],"licence":"CC BY 4.0","credit":"me"}}"#),
    )
    .unwrap();
    let at = &s["descriptor"]["variables"]["q"]["attributes"];
    assert_eq!(at["licence"], "CC BY 4.0");
    assert_eq!(at["credit"], "me");
}

#[test]
fn a_time_thirty_years_on_keeps_its_second() {
    let s = imp(
        "t,v\n2000-01-01 00:00,1\n2030-01-01 02:00,2\n",
        r#"{"id":"g","time":{"column":"t","form":"year-first"},"values":[{"column":"v","name":"v"}]}"#,
    )
    .unwrap();
    let d = s["arrays"]["time"][1].as_f64().unwrap();
    let secs = (d * 86400.0 - (10958.0 * 86400.0 + 7200.0)).abs();
    assert!(secs < 0.5, "02:00 is off by {secs} s");
}

#[test]
fn two_place_names_that_make_one_id_each_keep_a_place() {
    let s = imp(
        "date,site,v\n2025-01-01,Sité A,1\n2025-01-01,Sitè A,2\n",
        &format!(r#"{{"id":"g",{DAILY},"place":{{"column":"site"}},"values":[{{"column":"v","name":"v"}}]}}"#),
    )
    .unwrap();
    let sites = s["descriptor"]["sites"].as_array().unwrap();
    assert_eq!(sites.len(), 2);
    assert_ne!(sites[0]["id"], sites[1]["id"]);
}

#[test]
fn a_flag_with_no_meaning_is_refused() {
    let e = imp(
        "date,v\n2025-01-01,1\n2025-01-02,ice\n",
        &format!(r#"{{"id":"g",{DAILY},"values":[{{"column":"v","name":"v","texts":{{"ice":{{"as":"flag","meaning":"  "}}}}}}]}}"#),
    )
    .unwrap_err();
    assert!(e.contains("1 to 40 letters"), "{e}");
}
