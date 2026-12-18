//! What a field of a take means: its units, what a larger number means (direction), how it was
//! made, and the statistic it holds. One answer for the page's axes and words, the roll and an
//! agent, worked out from the take's layers, derive steps and shapers and the sources' own
//! descriptors. Read from the take as JSON, as the page held it before (`field.describe`).
use serde_json::{Value, json};
use sg_core::source::{SourceDescriptor, VariableDesc};
use std::collections::BTreeMap;

/// The words for a direction the source does not give.
pub const NOT_SAID: &str = "not said which way is up";

const DEPTH: usize = 8;

pub struct Describe<'a> {
    pub take: &'a Value,
    pub sources: &'a BTreeMap<String, SourceDescriptor>,
}

fn by_id<'v>(list: Option<&'v Value>, id: &str) -> Option<&'v Value> {
    list?
        .as_array()?
        .iter()
        .find(|x| x.get("id").and_then(Value::as_str) == Some(id))
}

fn str_of<'v>(v: &'v Value, k: &str) -> &'v str {
    v.get(k).and_then(Value::as_str).unwrap_or("")
}

impl Describe<'_> {
    fn layer(&self, id: &str) -> Option<&Value> {
        by_id(self.take.get("layers"), id)
    }

    fn steps(l: &Value) -> impl Iterator<Item = &str> {
        l.get("steps")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .map(|s| str_of(s, "op"))
    }

    /// The shaper and the variable a `<shaper>.<field>` names, and whether it is a count.
    fn shaper_var(&self, field: &str) -> Option<(&Value, String, Option<&Value>)> {
        let (sid, name) = field.split_once('.')?;
        let sh = by_id(self.take.get("shapers"), sid)?;
        let f = sh
            .get("fields")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .find(|x| {
                let id = str_of(x, "id");
                id == name || format!("{id}_n") == name
            });
        let variable = match f {
            Some(f) => str_of(f, "variable").to_string(),
            None => str_of(sh, "variable").to_string(),
        };
        Some((sh, variable, f))
    }

    fn var(&self, sh: &Value, variable: &str) -> Option<&VariableDesc> {
        self.sources
            .get(str_of(sh, "source"))?
            .variables
            .get(variable)
    }

    pub fn units(&self, field: &str, depth: usize) -> String {
        if field.is_empty() || depth > DEPTH {
            return String::new();
        }
        if let Some(l) = self.layer(field) {
            // Through every step in order: a smoothing after a change keeps "change".
            let mut u = self.units(str_of(l, "of"), depth + 1);
            for step in Self::steps(l) {
                u = match step {
                    "fit" | "rank" => "0 to 1".into(),
                    "usual" => "share of usual".into(),
                    "diff" if u.is_empty() => "change".into(),
                    "diff" => format!("change, {u}"),
                    _ => u,
                };
            }
            return u;
        }
        if let Some(d) = by_id(self.take.get("derive"), field) {
            let op = str_of(d, "op");
            return if op == "ratio" {
                "share".into()
            } else if op == "reduce" && str_of(d, "stat") == "count" {
                "count".into()
            } else {
                self.units(str_of(d, "of"), depth + 1)
            };
        }
        let Some((sh, variable, f)) = self.shaper_var(field) else {
            return String::new();
        };
        let name = field.split_once('.').map_or("", |x| x.1);
        let tail = name.rsplit('_').next().unwrap_or("");
        if name == "ratio" || name == "share" || tail == "ratio" || tail == "share" {
            return "share".into();
        }
        if f.is_some_and(|f| format!("{}_n", str_of(f, "id")) == name) {
            return "count".into();
        }
        self.var(sh, &variable)
            .and_then(|v| v.units.clone())
            .unwrap_or_default()
    }

    /// The attributes of the source variable behind a field, through layers (and, for the
    /// statistic, through derive steps that keep the statistic).
    fn attrs(&self, field: &str, depth: usize) -> Option<&BTreeMap<String, String>> {
        if field.is_empty() || depth > DEPTH {
            return None;
        }
        if let Some(l) = self.layer(field) {
            return self.attrs(str_of(l, "of"), depth + 1);
        }
        // A listed field's own variable, else the shaper's; a period's count (`x_n`) has none.
        let (sh, variable, f) = self.shaper_var(field)?;
        let name = field.split_once('.').map_or("", |x| x.1);
        if f.is_some_and(|f| str_of(f, "id") != name) {
            return None;
        }
        self.var(sh, &variable).map(|v| &v.attributes)
    }

    /// A field whose source does not say what a larger number means: nothing is flipped for it.
    pub fn direction(&self, field: &str, depth: usize) -> String {
        if field.is_empty() || depth > DEPTH {
            return String::new();
        }
        if let Some(l) = self.layer(field) {
            return if Self::steps(l).any(|s| s == "diff") {
                String::new()
            } else {
                self.direction(str_of(l, "of"), depth + 1)
            };
        }
        // Only a field a shaper lists by name carries a direction.
        let Some((sh, variable, Some(f))) = self.shaper_var(field) else {
            return String::new();
        };
        if str_of(f, "id") != field.split_once('.').map_or("", |x| x.1) {
            return String::new();
        }
        let Some(v) = self.var(sh, &variable) else {
            return String::new();
        };
        let a = &v.attributes;
        match a.get("direction").map(String::as_str) {
            Some("down") => "a larger number is less".into(),
            Some("bearing") => "a compass bearing: 359 and 1 are neighbours".into(),
            Some(_) => String::new(),
            // Never guessed: a source that does not say is said not to. Labels (a flag
            // variable) and a count of rows have no way up to say.
            None if a.contains_key("flag_values")
                || a.get("statistic").is_some_and(|s| s == "count") =>
            {
                String::new()
            }
            None => NOT_SAID.into(),
        }
    }

    /// How a made field was made: (method, fit, sign), each empty when the source does not say.
    pub fn making(&self, field: &str) -> (String, String, String) {
        let Some(a) = self.attrs(field, 0) else {
            return Default::default();
        };
        let Some(m) = a.get("method") else {
            return Default::default();
        };
        let g = |k: &str| a.get(k).cloned().unwrap_or_default();
        (m.clone(), g("fit"), g("sign"))
    }

    pub fn statistic(&self, field: &str, depth: usize) -> String {
        if field.is_empty() || depth > DEPTH {
            return String::new();
        }
        if let Some(l) = self.layer(field) {
            return self.statistic(str_of(l, "of"), depth + 1);
        }
        if let Some(d) = by_id(self.take.get("derive"), field) {
            let st = str_of(d, "stat");
            return if st.is_empty() {
                self.statistic(str_of(d, "of"), depth + 1)
            } else {
                st.into()
            };
        }
        self.attrs(field, depth)
            .and_then(|a| a.get("statistic").cloned())
            .unwrap_or_default()
    }

    /// The whole answer; the fit (a share of variance) only while values are shown.
    pub fn all(&self, field: &str, shown: bool) -> Value {
        let (method, fit, sign) = self.making(field);
        let words = [
            if method.is_empty() {
                String::new()
            } else {
                format!("made: {method}")
            },
            if shown { fit.clone() } else { String::new() },
            if sign.is_empty() {
                String::new()
            } else {
                format!("sign: {sign}")
            },
        ]
        .into_iter()
        .filter(|s| !s.is_empty() && !method.is_empty())
        .collect::<Vec<_>>()
        .join("; ");
        json!({
            "field": field,
            "units": self.units(field, 0),
            "direction": self.direction(field, 0),
            "making": words,
            "method": method,
            "fit": if shown { fit } else { String::new() },
            "sign": sign,
            "statistic": self.statistic(field, 0),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::Describe;
    use serde_json::json;
    use sg_core::source::SourceDescriptor;
    use std::collections::BTreeMap;

    #[test]
    fn a_field_is_described_through_its_layers_and_derive_steps() {
        let src: SourceDescriptor = serde_json::from_value(json!({
            "id": "own", "kind": "sg-source-json", "dims": {"time": 3},
            "variables": {
                "depth": {"dims": ["time"], "dtype": "f64", "units": "m",
                          "attributes": {"direction": "down", "statistic": "mean"}},
                "pc1": {"dims": ["time"], "dtype": "f64", "units": "1",
                        "attributes": {"method": "pca", "fit": "62% of variance", "sign": "wetter is up"}}
            }
        }))
        .unwrap();
        let sources = BTreeMap::from([("own".to_string(), src)]);
        let take = json!({
            "shapers": [{"id": "s", "source": "own", "fields": [{"id": "d", "variable": "depth"}, {"id": "p", "variable": "pc1"}]}],
            "layers": [{"id": "dd", "of": "s.d", "steps": [{"op": "diff", "lag": 1}]},
                       {"id": "df", "of": "s.d", "steps": [{"op": "fit"}]},
                       {"id": "ds", "of": "s.d", "steps": [{"op": "diff", "lag": 1}, {"op": "smooth", "window": 3}]},
                       {"id": "pp", "of": "s.p", "steps": []}],
            "derive": [{"op": "reduce", "id": "r", "of": "s.d", "stat": "max"},
                       {"op": "ratio", "id": "q", "of": "s.d", "to": "s.d"}]
        });
        let d = Describe {
            take: &take,
            sources: &sources,
        };
        let a = d.all("s.d", true);
        assert_eq!(a["units"], "m");
        assert_eq!(a["direction"], "a larger number is less");
        assert_eq!(a["statistic"], "mean");
        assert_eq!(d.all("dd", true)["units"], "change, m");
        assert_eq!(d.all("dd", true)["direction"], "");
        assert_eq!(d.all("df", true)["units"], "0 to 1");
        // A smoothing after a change is still a change.
        assert_eq!(d.all("ds", true)["units"], "change, m");
        assert_eq!(d.all("df", true)["direction"], "a larger number is less");
        assert_eq!(d.all("s.d_n", true)["units"], "count");
        assert_eq!(d.all("s.d_n", true)["direction"], "");
        assert_eq!(d.all("r", true)["statistic"], "max");
        assert_eq!(d.all("q", true)["units"], "share");
        assert_eq!(
            d.all("pp", true)["making"],
            "made: pca; 62% of variance; sign: wetter is up"
        );
        // While values are hidden the fit (a number) is left out; the method is not.
        assert_eq!(
            d.all("pp", false)["making"],
            "made: pca; sign: wetter is up"
        );
        assert_eq!(d.all("nope", true)["units"], "");
        // A variable with no direction is said not to say; labels and counts have none to say.
        let src: SourceDescriptor = serde_json::from_value(json!({
            "id": "imp", "kind": "sg-source-json", "dims": {"time": 3},
            "variables": {
                "ice": {"dims": ["time"], "dtype": "f64", "units": "cm", "attributes": {}},
                "up": {"dims": ["time"], "dtype": "f64", "attributes": {"direction": "up"}},
                "n": {"dims": ["time"], "dtype": "f64", "attributes": {"statistic": "count"}},
                "q": {"dims": ["time"], "dtype": "f64", "attributes": {"flag_values": "1 2", "flag_meanings": "a b"}}
            }
        }))
        .unwrap();
        let sources = BTreeMap::from([("imp".to_string(), src)]);
        let take = json!({
            "shapers": [{"id": "s", "source": "imp", "fields": [{"id": "ice", "variable": "ice"}, {"id": "up", "variable": "up"}, {"id": "n", "variable": "n"}, {"id": "q", "variable": "q"}]}],
            "layers": [{"id": "li", "of": "s.ice", "steps": []}, {"id": "lc", "of": "s.ice", "steps": [{"op": "diff", "lag": 1}]}]
        });
        let d = Describe {
            take: &take,
            sources: &sources,
        };
        assert_eq!(
            d.all("s.ice", true)["direction"],
            "not said which way is up"
        );
        assert_eq!(d.all("li", false)["direction"], "not said which way is up");
        assert_eq!(d.all("lc", true)["direction"], "");
        assert_eq!(d.all("s.ice_n", true)["direction"], "");
        for f in ["s.up", "s.n", "s.q"] {
            assert_eq!(d.all(f, true)["direction"], "", "{f}");
        }
    }
}
