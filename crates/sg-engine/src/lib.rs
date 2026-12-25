//! sg-engine: the Session every surface calls (CLI, page, later MCP). Command registry with a
//! policy table, a SourceStore for arrays outside the project, undo and an audit history.
//! Pure: it reads no file and makes no request; surfaces do, and hand the results in.
pub mod blank;
pub mod describe;
pub mod made;
pub mod policy;
pub mod registry;
pub mod session;
pub mod store;

pub use policy::Caller;
pub use session::Session;
pub use store::{ArrayData, Arrays};

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_fields;
#[cfg(test)]
mod tests_fields_full;
