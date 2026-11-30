//! Snow Course (`snow_course/1`): CanSWE snow courses shaped into winters, then a score.
mod pipeline;
pub mod score;
mod v3;
pub mod winters;
pub use pipeline::*;
pub use v3::to_v3;
