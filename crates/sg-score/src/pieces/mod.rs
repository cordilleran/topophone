//! One module per piece: its shaping and its score builder, and what each piece shows of itself
//! in the before/after view (from the same code path that makes the notes).
pub mod daily_series;
pub mod snow_course;

use sg_core::score::Score;

/// One side of a before/after view: `values[voice][bar]`.
#[derive(Debug, Clone, PartialEq)]
pub struct Side {
    pub words: String,
    pub units: String,
    pub values: Vec<Vec<Option<f64>>>,
    /// A fixed domain when the side has one (a share, a place from 0 to 1).
    pub domain: Option<[f64; 2]>,
}

/// Raw values beside what the piece's shaping made of them.
#[derive(Debug, Clone, PartialEq)]
pub struct Pair {
    pub before: Side,
    pub after: Side,
    /// A sentence the view must carry (how the after side reads).
    pub note: String,
}

fn by_voice(score: &Score, f: impl Fn(usize, usize) -> Option<f64>) -> Vec<Vec<Option<f64>>> {
    score
        .bar_range()
        .map(|k| (0..score.bars.len()).map(|i| f(i, k)).collect())
        .collect()
}

pub fn pair(score: &Score) -> Option<Pair> {
    let before = Side {
        words: score.value_words.clone(),
        units: score
            .value_words
            .split_once(", ")
            .map_or(String::new(), |x| x.1.to_string()),
        values: by_voice(score, |i, k| score.bars[i].values.get(k).copied().flatten()),
        domain: None,
    };
    match score.plan_kind {
        "snow_course/1" => Some(Pair {
            before,
            after: Side {
                words: format!(
                    "share of the {}'s usual (median) April 1 snow",
                    score.voice_noun
                ),
                units: "share".into(),
                values: by_voice(score, |i, k| score.piece["ratio"][i][k].as_f64()),
                domain: None,
            },
            note: format!(
                "Each {} is shared against its own median, so a lean winter at a deep course and at a shallow one look alike.",
                score.voice_noun
            ),
        }),
        "daily_series/1" => Some(Pair {
            before,
            after: Side {
                words: format!(
                    "place within the {}'s own year, 0 lowest to 1 highest, which sets pitch and weight",
                    score.voice_noun
                ),
                units: "place".into(),
                values: by_voice(score, |i, k| score.piece["placed"][i][k].as_f64()),
                domain: Some([0.0, 1.0]),
            },
            note: format!(
                "Each {} is placed within its own year, so the same pitch at two {}s does not mean the same flow.",
                score.voice_noun, score.voice_noun
            ),
        }),
        _ => None,
    }
}
