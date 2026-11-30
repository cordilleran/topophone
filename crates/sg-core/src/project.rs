//! The project file (`sgw-project/1`): descriptors, plans, the render spec and charts. Never
//! arrays, rows or scores, so it saves small and undo snapshots stay cheap.
use crate::chart::ChartSpec;
use crate::plan::Plan;
use crate::render::RenderSpec;
use crate::source::SourceDescriptor;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const SCHEMA: &str = "sgw-project/1";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Project {
    pub schema: String,
    pub name: String,
    #[serde(default)]
    pub sources: BTreeMap<String, SourceDescriptor>,
    #[serde(default)]
    pub plans: BTreeMap<String, Plan>,
    #[serde(default)]
    pub render: Option<RenderSpec>,
    #[serde(default)]
    pub charts: BTreeMap<String, ChartSpec>,
    /// Each take's rev and op log, by plan name.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub takes: BTreeMap<String, crate::patch::TakeLog>,
}

impl Project {
    pub fn new(name: &str) -> Self {
        Project {
            schema: SCHEMA.into(),
            name: name.into(),
            sources: BTreeMap::new(),
            plans: BTreeMap::new(),
            render: None,
            charts: BTreeMap::new(),
            takes: BTreeMap::new(),
        }
    }
}
