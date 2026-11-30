//! A plan is tagged by its piece kind, so `score.build` dispatches on the kind and no command
//! binds to one piece's fields.
use crate::error::Error;
use crate::{daily_series, snow_course, take};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind")]
pub enum Plan {
    #[serde(rename = "snow_course/1")]
    SnowCourse(snow_course::Plan),
    #[serde(rename = "daily_series/1")]
    DailySeries(daily_series::Plan),
    /// A take: shapers, derived fields, tracks and a harmony lane, as data.
    #[serde(rename = "take/1")]
    Take(Box<take::Take>),
}

impl Plan {
    pub fn kind(&self) -> &'static str {
        match self {
            Plan::SnowCourse(_) => "snow_course/1",
            Plan::DailySeries(_) => "daily_series/1",
            Plan::Take(_) => "take/1",
        }
    }
    /// Every source the plan reads (a take may fuse several).
    pub fn sources(&self) -> Vec<&str> {
        match self {
            Plan::Take(t) => t.shapers.iter().map(|s| s.source()).collect(),
            _ => self.source().into_iter().collect(),
        }
    }
    pub fn source(&self) -> Option<&str> {
        match self {
            Plan::SnowCourse(p) => p.source.as_deref(),
            Plan::DailySeries(p) => Some(&p.source),
            Plan::Take(t) => t.shapers.first().map(|s| s.source()),
        }
    }
    pub fn validate(&self) -> Result<(), Error> {
        match self {
            Plan::SnowCourse(p) => p.validate(),
            Plan::DailySeries(p) => p.validate(),
            Plan::Take(t) => t.validate(),
        }
    }
}
