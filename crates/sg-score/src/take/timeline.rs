//! When each step sounds. A take's clock gives one step length; a pace (sg-take/4) may stretch or
//! shorten steps, held through a measure, so the steps of one measure always share a length and
//! slots still divide a measure evenly. Every place the compiler turns a step position into
//! seconds goes through here.
//!
//! The even arm (no pace) keeps the float operations the compiler used before the timeline, in
//! the same order, so a take with no pace scores to the same bytes.

use std::ops::Range;

#[derive(Debug)]
pub struct Timeline {
    lead: f64,
    step: f64,
    start: usize,
    ms: usize,
    /// With a pace: the start of each table step in seconds (one more than the steps, the last
    /// being the end), with the first played step at `lead`. None: even steps.
    abs: Option<Vec<f64>>,
}

impl Timeline {
    /// Even steps of `step` seconds, the first played step at `lead`.
    pub fn even(lead: f64, step: f64, play: &Range<usize>, ms: usize) -> Timeline {
        Timeline {
            lead,
            step,
            start: play.start,
            ms: ms.max(1),
            abs: None,
        }
    }

    /// Steps of `step * factor[k]` seconds, `factor` one per table step.
    pub fn paced(lead: f64, step: f64, play: &Range<usize>, ms: usize, factor: &[f64]) -> Timeline {
        let n = factor.len();
        let mut abs = vec![0.0; n + 1];
        abs[play.start] = lead;
        for k in play.start..n {
            abs[k + 1] = abs[k] + step * factor[k];
        }
        for k in (0..play.start).rev() {
            abs[k] = abs[k + 1] - step * factor[k];
        }
        Timeline {
            lead,
            step,
            start: play.start,
            ms: ms.max(1),
            abs: Some(abs),
        }
    }

    /// The take's own step length (the calendar's pace).
    pub fn base(&self) -> f64 {
        self.step
    }

    /// A table position (a step index, with a fraction inside the step) in seconds.
    fn at_table(&self, k: f64, abs: &[f64]) -> f64 {
        if abs.len() < 2 {
            return self.lead;
        }
        let last = abs.len() - 2;
        let i = (k.floor().max(0.0) as usize).min(last);
        abs[i] + (k - i as f64) * (abs[i + 1] - abs[i])
    }

    /// The start of played step `b`.
    pub fn t0(&self, b: usize) -> f64 {
        match &self.abs {
            None => self.lead + b as f64 * self.step,
            Some(a) => a[self.start + b],
        }
    }

    /// The length of played step `b`.
    pub fn len(&self, b: usize) -> f64 {
        match &self.abs {
            None => self.step,
            Some(a) => a[self.start + b + 1] - a[self.start + b],
        }
    }

    /// The start of measure `g` (counted from the table's first step).
    pub fn tm(&self, g: usize) -> f64 {
        match &self.abs {
            None => self.lead + ((g * self.ms) as f64 - self.start as f64) * self.step,
            Some(a) => a[(g * self.ms).min(a.len() - 1)],
        }
    }

    /// One of `slots` equal slots of measure `g`: its width.
    pub fn slot(&self, g: usize, slots: f64) -> f64 {
        match &self.abs {
            None => self.step * self.ms as f64 / slots,
            // A measure's steps share one length (the pace is held through a measure), so its
            // width is that length times the steps in a measure, even for a last measure the
            // table cuts short.
            Some(a) => {
                let i = (g * self.ms).min(a.len().saturating_sub(2));
                (a[i + 1] - a[i]) * self.ms as f64 / slots
            }
        }
    }

    /// A played position `x` (steps from the first played step) in seconds.
    pub fn at(&self, x: f64) -> f64 {
        match &self.abs {
            None => self.t0(0) + x * self.step,
            Some(a) => self.at_table(self.start as f64 + x, a),
        }
    }

    /// The seconds from played position `x0` to `x1`.
    pub fn span(&self, x0: f64, x1: f64) -> f64 {
        match &self.abs {
            None => (x1 - x0) * self.step,
            Some(_) => self.at(x1) - self.at(x0),
        }
    }

    /// The seconds of `n` steps from played position `x`.
    pub fn span_len(&self, x: f64, n: f64) -> f64 {
        match &self.abs {
            None => n * self.step,
            Some(_) => self.at(x + n) - self.at(x),
        }
    }

    /// `cells` of played step `b`'s length (a note's ring, a phase).
    pub fn of_step(&self, b: usize, cells: f64) -> f64 {
        match &self.abs {
            None => cells * self.step,
            Some(_) => cells * self.len(b),
        }
    }

    /// Sub-step `sub` of `per` in played step `b`.
    pub fn sub(&self, b: usize, sub: u32, per: u32) -> f64 {
        match &self.abs {
            None => self.t0(b) + f64::from(sub) * self.step / f64::from(per),
            Some(_) => self.t0(b) + f64::from(sub) * self.len(b) / f64::from(per),
        }
    }

    /// The start of table step `k` (any step, played or not), in seconds.
    pub fn table(&self, k: usize) -> f64 {
        match &self.abs {
            None => self.lead + (k as f64 - self.start as f64) * self.step,
            Some(a) => a[k.min(a.len() - 1)],
        }
    }

    /// The end of the last of `n` played steps.
    pub fn end(&self, n: usize) -> f64 {
        match &self.abs {
            None => self.lead + n as f64 * self.step,
            Some(a) => a[(self.start + n).min(a.len() - 1)],
        }
    }
}
