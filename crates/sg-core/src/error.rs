//! One error shape for every surface: a stable code, the path of the offending value, and a
//! plain sentence. The CLI prints it, the page shows it, an agent reads it.
use serde::Serialize;
use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Error {
    /// Stable, machine-readable: `unknown_command`, `unknown_param`, `missing_param`, `bad_type`,
    /// `out_of_bounds`, `bad_body`, `denied`, `not_found`, `exists`, `hash_mismatch`, `invalid`.
    pub code: &'static str,
    /// Where: `plan`, `plan.spec.bar_seconds`, `arrays.snw`. Empty when it is the whole call.
    pub path: String,
    pub message: String,
}

impl Error {
    pub fn new(code: &'static str, path: impl Into<String>, message: impl Into<String>) -> Self {
        Error {
            code,
            path: path.into(),
            message: message.into(),
        }
    }
    pub fn invalid(path: impl Into<String>, message: impl Into<String>) -> Self {
        Error::new("invalid", path, message)
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.path.is_empty() {
            write!(f, "{}: {}", self.code, self.message)
        } else {
            write!(f, "{} at {}: {}", self.code, self.path, self.message)
        }
    }
}

impl std::error::Error for Error {}

/// Parses a typed body from JSON, naming the parameter in the error (serde's message names the
/// field; `deny_unknown_fields` on every body type refuses unknown keys at any depth).
pub fn body<T: serde::de::DeserializeOwned>(path: &str, v: &serde_json::Value) -> Result<T, Error> {
    serde_json::from_value(v.clone()).map_err(|e| Error::new("bad_body", path, e.to_string()))
}
