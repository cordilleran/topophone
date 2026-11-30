//! The clock model (the audio clock leads; the map and the panel follow).
//! No audio and no timer here: a surface asks what sounds in a window ahead of its audio clock.
use serde::Serialize;
use sg_core::score::Score;

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Window {
    /// Indices into `notes`, `drone` and `texture` starting in `[t0, t1)`.
    pub notes: Vec<usize>,
    pub drone: Vec<usize>,
    pub texture: Vec<usize>,
    /// Drum hits, left out when none.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub hits: Vec<usize>,
    /// Bars whose start falls in the window (the canvas changes there).
    pub bars: Vec<usize>,
}

fn starts<T>(v: &[T], t: impl Fn(&T) -> f64, t0: f64, t1: f64) -> Vec<usize> {
    // Notes are time-sorted in sg-score/3, so this is two binary searches.
    let a = v.partition_point(|x| t(x) < t0);
    let b = v.partition_point(|x| t(x) < t1);
    (a..b).collect()
}

pub fn events_between(score: &Score, t0: f64, t1: f64) -> Window {
    if !(t0.is_finite() && t1.is_finite()) || t1 <= t0 {
        return Window::default();
    }
    Window {
        notes: starts(&score.notes, |n| n.t, t0, t1),
        drone: starts(&score.drone, |d| d.t, t0, t1),
        texture: starts(&score.texture, |x| x.t, t0, t1),
        hits: starts(&score.hits, |h| h.t, t0, t1),
        bars: starts(&score.bars, |b| b.t, t0, t1),
    }
}
