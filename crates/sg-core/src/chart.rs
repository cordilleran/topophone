//! The house chart spec (`sg-chart/1`). A chart names a kind and a data reference, never
//! rows or Vega-Lite; `sg-score` compiles it to Vega-Lite from templates and writes its text
//! alternative. So an agent's chart is small, reviewable data, and coverage cannot be hidden by
//! an aggregate the spec did not ask for.
use crate::error::Error;
use crate::source::valid_id;
use serde::{Deserialize, Serialize};

pub const SCHEMA: &str = "sg-chart/1";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChartKind {
    /// Voices (or sites) with a value, per step: the first profile chart.
    CoverageBar,
    /// Sites by steps, coloured by value; blank where nothing was measured.
    SeriesHeatmap,
    /// One line per site over steps; a gap breaks the line.
    SeriesLine,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "from", rename_all = "snake_case", deny_unknown_fields)]
pub enum DataRef {
    /// A score built from a plan: bars' values (per voice), coverage and summary.
    Score { plan: String },
    /// A source variable `[site, time]`, read through its profile.
    Source { source: String, variable: String },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChartSpec {
    pub schema: String,
    pub id: String,
    pub kind: ChartKind,
    pub data: DataRef,
    pub title: String,
    /// What a value is, in words a listener can say ("April 1 snow, mm").
    #[serde(default)]
    pub units: Option<String>,
    /// Colour a heatmap by each value's share of its row's baseline (diverging at 1), not by
    /// the value itself.
    #[serde(default)]
    pub relative: bool,
    /// The value axis of a line chart: linear, or log (Vega-Lite takes the log; refused when a
    /// value is at or below 0). None: the compiler chooses.
    #[serde(default)]
    pub y_scale: Option<YScale>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum YScale {
    Linear,
    Log,
}

impl ChartSpec {
    pub fn validate(&self) -> Result<(), Error> {
        if self.schema != SCHEMA {
            return Err(Error::invalid("chart.schema", format!("expected {SCHEMA}")));
        }
        valid_id("chart.id", &self.id)?;
        let t = self.title.trim();
        if t.is_empty() || t.chars().count() > 120 {
            return Err(Error::invalid("chart.title", "1 to 120 characters"));
        }
        if self.y_scale.is_some() && self.kind != ChartKind::SeriesLine {
            return Err(Error::invalid(
                "chart.y_scale",
                "only a series_line chart has a value axis to set",
            ));
        }
        if self.units.as_ref().is_some_and(|u| u.chars().count() > 60) {
            return Err(Error::invalid("chart.units", "at most 60 characters"));
        }
        match &self.data {
            DataRef::Score { plan } => valid_id("chart.data.plan", plan),
            DataRef::Source { source, variable } => {
                valid_id("chart.data.source", source)?;
                valid_id("chart.data.variable", variable)
            }
        }
    }
}
