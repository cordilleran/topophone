//! Sources: what the project records about data it has read. The arrays themselves live in the
//! session's SourceStore, never in the project file, undo or history.
use crate::error::Error;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DType {
    F32,
    F64,
}

/// One variable: its dimensions (by name, slowest first), type, units and CF attributes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VariableDesc {
    pub dims: Vec<String>,
    pub dtype: DType,
    #[serde(default)]
    pub units: Option<String>,
    #[serde(default)]
    pub attributes: BTreeMap<String, String>,
}

/// A labelled place along a dimension (a station, a gauge): ids travel with the arrays, so no
/// voice is ever matched to data by position (index-keyed metadata).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Site {
    pub id: String,
    pub name: String,
    /// Unknown places (`sg-source-json/2`) have none: never a made-up point. Left out when absent,
    /// so a file with places writes the same bytes as before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lat: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lon: Option<f64>,
    #[serde(default)]
    pub elevation_m: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SourceDescriptor {
    pub id: String,
    /// What read it: `netcdf`, `zarr`, `sg-source-json`, `fixture`.
    pub kind: String,
    /// Where a surface can re-read it; the engine never opens it.
    #[serde(default)]
    pub path_hint: Option<String>,
    /// Dimension lengths.
    pub dims: BTreeMap<String, usize>,
    pub variables: BTreeMap<String, VariableDesc>,
    /// The dimension the sites label, and the sites in array order.
    #[serde(default)]
    pub site_dim: Option<String>,
    #[serde(default)]
    pub sites: Vec<Site>,
    /// Content hash of the arrays (`fnv1a64:<hex>`), set by the engine on add. A content id for
    /// re-attaching the same data, not a security check.
    #[serde(default)]
    pub hash: Option<String>,
}

pub fn valid_id(path: &str, id: &str) -> Result<(), Error> {
    let ok = !id.is_empty()
        && id.len() <= 64
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'));
    if ok {
        Ok(())
    } else {
        Err(Error::invalid(
            path,
            "an id is 1 to 64 letters, digits, '_', '-' or '.'",
        ))
    }
}

/// The attribute names a source file and the page agree on (`sg-source-json/2`). Others pass as
/// they are. Text is data: it is checked for length and control characters, never read as markup.
pub const STATISTICS: [&str; 7] = [
    "point", "mean", "median", "sum", "minimum", "maximum", "count",
];
/// `up`: a larger number is more; `down`: a larger number is less (depth to water); `bearing`: a
/// compass bearing in degrees, where 359 and 1 are neighbours.
pub const DIRECTIONS: [&str; 3] = ["up", "down", "bearing"];
/// How a made field was made, written by the data utility: the recipe's id, the method in words,
/// the inputs (named hashes), the fit (for example a share of variance) and the sign rule.
pub const MADE: [&str; 5] = ["made", "method", "inputs", "fit", "sign"];
/// What a time stamp marks: the start or end of its period, or an instant.
pub const STAMPS: [&str; 3] = ["start", "end", "instant"];

fn agreed_attributes(path: &str, a: &BTreeMap<String, String>) -> Result<(), Error> {
    let one_of = |key: &str, set: &[&str]| -> Result<(), Error> {
        match a.get(key) {
            Some(v) if !set.contains(&v.as_str()) => Err(Error::invalid(
                format!("{path}.{key}"),
                format!("{key} is one of {}", set.join(", ")),
            )),
            _ => Ok(()),
        }
    };
    one_of("statistic", &STATISTICS)?;
    one_of("direction", &DIRECTIONS)?;
    one_of("stamp", &STAMPS)?;
    // A made field says how it was made (the data utility): its recipe, method, inputs, fit and
    // sign, each short text.
    for key in MADE.iter().copied().chain(["licence", "credit", "address"]) {
        if let Some(v) = a.get(key)
            && (v.is_empty() || v.chars().count() > 300 || v.chars().any(char::is_control))
        {
            return Err(Error::invalid(
                format!("{path}.{key}"),
                "1 to 300 characters, with no control characters",
            ));
        }
    }
    if let Some(v) = a.get("address")
        && (!v.starts_with("https://") || v.contains(char::is_whitespace))
    {
        return Err(Error::invalid(
            format!("{path}.address"),
            "an address is one https:// link",
        ));
    }
    Ok(())
}

impl SourceDescriptor {
    /// Shape of a variable from its dims.
    pub fn shape(&self, var: &str) -> Result<Vec<usize>, Error> {
        let v = self.variables.get(var).ok_or_else(|| {
            Error::new("not_found", format!("variables.{var}"), "no such variable")
        })?;
        v.dims
            .iter()
            .map(|d| {
                self.dims.get(d).copied().ok_or_else(|| {
                    Error::invalid(
                        format!("variables.{var}.dims"),
                        format!("dimension {d} has no length"),
                    )
                })
            })
            .collect()
    }

    pub fn validate(&self) -> Result<(), Error> {
        valid_id("source.id", &self.id)?;
        if self.variables.is_empty() {
            return Err(Error::invalid(
                "source.variables",
                "a source needs at least one variable",
            ));
        }
        for (name, v) in &self.variables {
            self.shape(name)?;
            agreed_attributes(&format!("variables.{name}.attributes"), &v.attributes)?;
        }
        for (i, s) in self.sites.iter().enumerate() {
            let p = format!("source.sites[{i}]");
            if s.lat.is_some() != s.lon.is_some() {
                return Err(Error::invalid(
                    p,
                    "a place has both lat and lon, or neither",
                ));
            }
            if s.lat.is_some_and(|x| !(-90.0..=90.0).contains(&x))
                || s.lon.is_some_and(|x| !(-180.0..=180.0).contains(&x))
            {
                return Err(Error::invalid(p, "lat is -90 to 90 and lon -180 to 180"));
            }
        }
        if let Some(d) = &self.site_dim {
            let n = self
                .dims
                .get(d)
                .ok_or_else(|| Error::invalid("source.site_dim", format!("no dimension {d}")))?;
            if *n != self.sites.len() {
                return Err(Error::invalid(
                    "source.sites",
                    format!("{} sites for a {d} dimension of {n}", self.sites.len()),
                ));
            }
            let mut ids: Vec<&str> = self.sites.iter().map(|s| s.id.as_str()).collect();
            ids.sort_unstable();
            if ids.windows(2).any(|w| w[0] == w[1]) {
                return Err(Error::invalid("source.sites", "site ids must be unique"));
            }
        } else if !self.sites.is_empty() {
            return Err(Error::invalid("source.sites", "sites need a site_dim"));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn desc(sites: serde_json::Value) -> Result<SourceDescriptor, Error> {
        let d: SourceDescriptor =
            serde_json::from_value(json!({"id": "own.a", "kind": "sg-source-json",
            "dims": {"site": 2, "time": 1},
            "variables": {"v": {"dims": ["site", "time"], "dtype": "f64"}},
            "site_dim": "site", "sites": sites}))
            .unwrap();
        d.validate().map(|_| d)
    }

    #[test]
    fn a_place_may_be_unknown_but_never_half_known_or_off_the_globe() {
        let d = desc(
            json!([{"id": "a", "name": "A"}, {"id": "b", "name": "B", "lat": 49.0, "lon": -118.8}]),
        )
        .unwrap();
        assert_eq!(d.sites[0].lat, None);
        // Unknown places leave no key behind; a known one writes as before.
        let out = serde_json::to_value(&d.sites).unwrap();
        assert!(out[0].get("lat").is_none() && out[0].get("lon").is_none());
        assert_eq!(out[1]["lat"], json!(49.0));
        let e = desc(json!([{"id": "a", "name": "A", "lat": 49.0}, {"id": "b", "name": "B"}]))
            .unwrap_err();
        assert_eq!(e.path, "source.sites[0]");
        // 118.8 typed for 118.8 W stays in range (the import asks about it); 218.8 is refused.
        let e = desc(
            json!([{"id": "a", "name": "A", "lat": 49.0, "lon": 218.8}, {"id": "b", "name": "B"}]),
        )
        .unwrap_err();
        assert_eq!(e.path, "source.sites[0]");
        let e = desc(
            json!([{"id": "a", "name": "A", "lat": 91.0, "lon": 0.0}, {"id": "b", "name": "B"}]),
        )
        .unwrap_err();
        assert!(e.message.contains("-90 to 90"));
    }

    #[test]
    fn a_made_field_says_how_it_was_made_in_short_plain_text() {
        let with = |attrs: serde_json::Value| {
            let d: SourceDescriptor = serde_json::from_value(json!({"id": "own.a", "kind": "sg-source-json",
                "dims": {"site": 1, "time": 1},
                "variables": {"pc1": {"dims": ["site", "time"], "dtype": "f64", "attributes": attrs}},
                "site_dim": "site", "sites": [{"id": "domain", "name": "Domain"}]}))
            .unwrap();
            d.validate()
        };
        with(json!({"made": "r1", "method": "principal component 1 of weekly anomalies", "inputs": "sha256:00ff",
            "fit": "38% of the variance", "sign": "positive with the area-weighted mean"}))
        .unwrap();
        for key in MADE {
            let e = with(json!({key: ""})).unwrap_err();
            assert_eq!(e.path, format!("variables.pc1.attributes.{key}"));
            let e = with(json!({key: "x".repeat(301)})).unwrap_err();
            assert!(e.message.contains("1 to 300"), "{}", e.message);
            with(json!({key: "line\u{7}bell"})).unwrap_err();
        }
    }
}
