//! sg-core: the workbench's data types and their validation: CF time, sources, tagged plans,
//! the render and chart specs, the generic score and the project. Pure: no I/O, no audio, no
//! clock, so the native CLI and the WebAssembly page share it.
pub mod cftime;
pub mod chart;
pub mod daily_series;
pub mod error;
pub mod fields;
pub mod import;
pub mod patch;
pub mod plan;
pub mod project;
pub mod render;
pub mod score;
pub mod snow_course;
pub mod source;
pub mod table;
pub mod take;

pub use error::Error;
