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
    pub lat: f64,
    pub lon: f64,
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
        for name in self.variables.keys() {
            self.shape(name)?;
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
