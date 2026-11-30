//! The cast check at score level: does loudness follow how many voices sound (coverage) more
//! than it follows the data (the summary)? The Snow Course spike's first mapping did: measured
//! on audio, bar loudness r 0.85 with the cast and 0.17 with the median ratio. The audio
//! check (`scripts/check_render.py`) stays the measure on real renders; this one runs on every
//! `score.build`, before anything is rendered.
use serde::Serialize;
use sg_core::score::Score;
use sg_timeseries::pearson;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CastCheck {
    /// Bars with at least one voice sounding.
    pub bars_used: usize,
    /// Pearson r of the bar's energy (dB) with coverage, and with the summary.
    pub r_loudness_coverage: Option<f64>,
    pub r_loudness_summary: Option<f64>,
    /// True when coverage explains loudness better than the data does, by a margin of 0.2.
    pub cast_leads: bool,
    pub words: String,
}

/// Energy per bar: the sum of velocity squared times duration over its notes, plus the drone's
/// level squared times duration. A proxy for loudness that needs no render.
pub fn bar_energy_db(score: &Score) -> Vec<f64> {
    let mut e = vec![0.0; score.bars.len()];
    for n in &score.notes {
        if let Some(x) = e.get_mut(n.bar) {
            let g = n.gain.unwrap_or(1.0);
            *x += n.vel * n.vel * g * g * n.dur;
        }
    }
    for d in &score.drone {
        if let Some(i) = score.bar_at(d.t) {
            e[i] += d.level * d.level * d.dur;
        }
    }
    e.into_iter().map(|x| 10.0 * (x + 1e-9).log10()).collect()
}

pub fn check(score: &Score) -> CastCheck {
    let db = bar_energy_db(score);
    let use_bar: Vec<bool> = score.bars.iter().map(|b| b.coverage > 0).collect();
    let pick = |f: &dyn Fn(usize) -> f64| -> Vec<f64> {
        (0..score.bars.len())
            .filter(|i| use_bar[*i])
            .map(f)
            .collect()
    };
    let l = pick(&|i| db[i]);
    let cov = pick(&|i| score.bars[i].coverage as f64);
    let sum = pick(&|i| score.bars[i].summary.unwrap_or(f64::NAN));
    // Rounded to 6 places: log10 comes from different maths libraries on x86_64 and wasm32 and
    // can differ in the last bit, and a diagnostic must print the same on every surface (as
    // seen in the page test 11-28). Scores themselves use no transcendental function.
    let r6 = |r: Option<f64>| r.map(|x| (x * 1e6).round() / 1e6);
    let rc = r6(pearson(&l, &cov));
    let rs = r6(pearson(&l, &sum));
    let cast_leads = rc.unwrap_or(0.0).abs() > rs.unwrap_or(0.0).abs() + 0.2;
    let f = |r: Option<f64>| r.map_or("undefined".to_string(), |r| format!("{r:.2}"));
    let words = if cast_leads {
        format!(
            "Warning: loudness follows how many {}s sound (r {}) more than {} (r {}). A listener will hear coverage as data.",
            score.voice_noun,
            f(rc),
            score.summary_words,
            f(rs)
        )
    } else {
        format!(
            "Loudness follows {} (r {}) at least as much as the number of {}s sounding (r {}).",
            score.summary_words,
            f(rs),
            score.voice_noun,
            f(rc)
        )
    };
    CastCheck {
        bars_used: l.len(),
        r_loudness_coverage: rc,
        r_loudness_summary: rs,
        cast_leads,
        words,
    }
}
