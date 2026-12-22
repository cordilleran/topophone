//! sg-web: the workbench Session for the page. The page reads data with terrio-js, stages the
//! typed arrays here, and calls the same commands the CLI calls. The caller is fixed to `Web`
//! in Rust: no JavaScript argument can choose it.
use sg_core::score::Score;
use sg_engine::{ArrayData, Arrays, Caller, Session};
use wasm_bindgen::prelude::*;

fn err(e: sg_core::Error) -> JsError {
    // The page parses this: {code, path, message}.
    JsError::new(&serde_json::to_string(&e).unwrap_or_else(|_| e.to_string()))
}
fn parse(what: &str, s: &str) -> Result<serde_json::Value, JsError> {
    serde_json::from_str(s).map_err(|e| JsError::new(&format!("{what}: {e}")))
}

/// The software's version, for the page to show and to stamp on what it writes.
#[wasm_bindgen]
pub fn version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

#[wasm_bindgen]
pub struct WasmSession {
    s: Session,
    staged: Arrays,
    held: Option<Score>,
}

impl Default for WasmSession {
    fn default() -> Self {
        Self::new()
    }
}

#[wasm_bindgen]
impl WasmSession {
    #[wasm_bindgen(constructor)]
    pub fn new() -> WasmSession {
        WasmSession {
            s: Session::new(Caller::Web),
            staged: Arrays::new(),
            held: None,
        }
    }

    /// Stages one array for the next `add_source` (copied once into wasm memory).
    pub fn stage_f32(&mut self, name: &str, data: Vec<f32>) {
        self.staged.insert(name.into(), ArrayData::F32(data));
    }
    pub fn stage_f64(&mut self, name: &str, data: Vec<f64>) {
        self.staged.insert(name.into(), ArrayData::F64(data));
    }

    /// `source.add` with the staged arrays; the staging area is emptied either way.
    pub fn add_source(&mut self, params_json: &str) -> Result<String, JsError> {
        let arrays = std::mem::take(&mut self.staged);
        let v = self
            .s
            .add_source(&parse("params", params_json)?, arrays)
            .map_err(err)?;
        Ok(v.to_string())
    }

    /// Any command, as the CLI runs it. Returns the result as JSON text.
    pub fn run(&mut self, id: &str, params_json: &str) -> Result<String, JsError> {
        let p = if params_json.trim().is_empty() {
            serde_json::json!({})
        } else {
            parse("params", params_json)?
        };
        Ok(self.s.run(id, &p).map_err(err)?.to_string())
    }

    /// Applies one entry the bench relays (an op or an undo, with its `by`), in the bench's
    /// order, so the page and the agent hold the same take.
    pub fn apply_relayed(&mut self, entry_json: &str) -> Result<String, JsError> {
        let e = parse("entry", entry_json)?;
        Ok(self.s.apply_relayed(&e).map_err(err)?.to_string())
    }

    /// Replays an edit log file (`sg-edit-log/1`) on the open take, all or none: each entry as
    /// its own `by`, checked against the file. Returns the counts as JSON.
    pub fn replay(&mut self, log_json: &str) -> Result<String, JsError> {
        let f = parse("log", log_json)?;
        Ok(self.s.replay(&f).map_err(err)?.to_string())
    }

    /// Builds a plan's score and holds it for the transport (`events`, `bar_at`).
    pub fn hold(&mut self, plan: &str) -> Result<(), JsError> {
        self.held = Some(self.s.score(plan).map_err(err)?);
        Ok(())
    }

    /// Builds a take's Data only score (its made parts left out) and holds it for the transport,
    /// so the indices the transport gives are into the score the player plays.
    pub fn hold_plain(&mut self, plan: &str) -> Result<(), JsError> {
        self.held = Some(self.s.plain_score(plan).map_err(err)?);
        Ok(())
    }

    /// The transport's look-ahead: indices into the held score's notes, drone, texture and bars
    /// that start in `[t0, t1)`, as JSON.
    pub fn events(&self, t0: f64, t1: f64) -> Result<String, JsError> {
        let s = self
            .held
            .as_ref()
            .ok_or_else(|| JsError::new("no score held"))?;
        serde_json::to_string(&sg_score::transport::events_between(s, t0, t1))
            .map_err(|e| JsError::new(&e.to_string()))
    }

    /// The bar sounding at `t` in the held score, or -1.
    pub fn bar_at(&self, t: f64) -> i32 {
        self.held
            .as_ref()
            .and_then(|s| s.bar_at(t))
            .map_or(-1, |i| i as i32)
    }
}
