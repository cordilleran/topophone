# The take format (`sg-take/3`)

A take is a JSON document that says how data becomes sound. The types are in `crates/sg-core/src/take.rs`, and their doc comments are the full reference. This page gives the top level and the main parts. Every type refuses unknown fields, so a misspelt key is an error, not a silent default.

**Examples that compile.** `docs/examples/` holds three takes on the Granby source: `take_wy2024.json` (the smallest: one track), `take_granby_starter.json` (layers and transforms) and `take_granby_drums.json` (a drum track bound to data). `scripts/check_docs.py` builds each one through the engine, so they cannot drift from the code.

## Top level

| Field | Required | What it holds |
|---|---|---|
| `schema` | yes | `"sg-take/3"`. A newer number is refused with a message; see "Versions" below |
| `id` | yes | a short id: letters, digits, `_` and `-` |
| `title` | no | the name the page shows |
| `origin` | no | where the take came from: `pack`, `take` (the one it forked), `by` |
| `made_with` | no | the software and version that last wrote it, such as `"Topophone 0.1.0"`. Informative only |
| `shapers` | yes | 1 to 8 shapers: each reads a source into the step table |
| `clock` | yes | `step_seconds` (the length of one step), `lead_in_seconds`, `play` (an optional first and last step label), and `measure_steps` (optional, 2 to 64: series and pattern slots are laid over this many steps, counted from the table's first step) |
| `harmony` | yes | `root_midi`, `scale` (semitones from the root), and either `changes` (a progression from the data) or `progression` (chords set by hand) |
| `derive` | no | fields computed from other fields, in order: `baseline`, `ratio`, `sum` (`of + to * mul`), `reduce`, `rescale`, `smooth` (with an optional `stat`), `diff`, `affine`, `crossings`, `rank`, `slice`, `crowd`, `bin`, `on_day`, `measure` (needs `clock.measure_steps`) |
| `layers` | no | a field through its transform steps, which a track can play |
| `tracks` | yes | what sounds; see below |
| `bars` | yes | which fields the bars and words use: `values`, `coverage`, `summary`, `baselines` |
| `exhibit` | no | fields shown in the piece block by key |
| `words` | no | the words for each step |
| `map` | no | the map layers: their order and style |
| `sources` | no | the sources the take was saved on: each `{id, hash}`, the hash `m1:` and 16 hex digits over the values (read as f64, minus zero as zero, every gap alike) and what they mean (each variable's dims, units, calendar, statistic, direction, stamp and flags; each site's id and place). A take carrying it opens only on the same; licence and credit are not part of it. Written on Save take for your own data and in a pack; absent on a pack's own takes and on drafts |

## Shapers

| Kind | What it reads | Fields it gives |
|---|---|---|
| `snow_course` | April 1 snow per course per spring year, from a CanSWE-style source | `apr1`, `apr1_shown`, the step field `pillow_apr1`, and other survey days |
| `daily_series` | one water year of a daily series per gauge | `value`, `usual` |
| `time_series` | a window of a time-stamped source on a fixed grid (`step_minutes`), labels with their offset from UTC; a missing stamp is a rest | one per `fields` entry, and the step fields `hour` and `elapsed_hours` |
| `time_series` with a `bucket` | the same source by calendar period: `by` day, week (from Monday), month or year (`year_start_month`; a year that starts after January is named by the year it ends). Each field says its `stat` (mean, median, sum, lowest, highest, last); a period with fewer than `min_count` values is a rest, and a sum must say its `min_count`. `from` and `to` are dates and set the steps whatever the source covers, so tables join. No `step_minutes` | one per `fields` entry, and `<id>_n`, how many values the period had |

## Layers and transform steps

A layer has an `id`, a `name`, the field it is `of`, a list of `steps`, and `loaded` (an unloaded layer's tracks stay in the take but are not compiled). The steps are Fit, Rank, Slice, Usual, Smooth, Diff, Crowd and Measure; `docs/dev/ARCHITECTURE.md` ("Inside the transforms") says what each one assumes about the data. Slice takes `above` and an optional `below` (shares of the record, 0 to 1): values from one end to the other stay, both ends included.

## Tracks

| Field | What it holds |
|---|---|
| `id`, `name` | the track's id and label |
| `kind` | the render kind (which instrument the render spec gives it) |
| `emitter` | how the track makes sound, by its `type`: `series` (a note per step), `pattern`, `events`, `hold` (a drone), `kernel` (a named piece of code with typed parameters), or `drums` |
| `octave` | every note of a note track moved by -4 to 4 octaves, after the key, chord and variant; a note out of range is refused |
| `strip` | `level`, `pan`, `mute`, `solo` |
| `when` | emit only where this condition holds |
| `cap` | a limit on how often notes sound: `min_gap_seconds`, `max_per_step`, and `per_voice` |
| `layer` | the layer this track plays |
| `sampler` | when a `series` or `hold` track plays, in place of every step; see "Samplers" |
| `regions` | spans from one step label to another, each with its own mute, level, voice and harmony |

Pitched tracks name scale degrees, never MIDI notes. A change of key or mode moves every pitched track at once.

## Samplers

A `sampler` has `by` (the moments) and `between` (`rest`, the default, or `hold`).

- **At each moment** each voice plays one note, with the pitch, loudness and brightness of the moment's own step. A step with no value, or where `when` fails, is silent.
- **Between moments,** `rest` lets a note ring for `ring_slots` cells. `hold` keeps it until the voice's next moment, a gap or a region's edge.
- **Not read** while a sampler is set: `count`, `sub_steps`, the walk, Carry and Follow.

| `by.kind` | Moments | Fields |
|---|---|---|
| `spread` | `hits` spread evenly over `grid` slots of each measure (each step with no measures) | `hits` (fixed, or levels of a field read at the measure's first step), `grid` 1 to 64, `rotate` |
| `grid` | a drawn grid that repeats from the first played step | `steps` (`.` rest, `x` moment), `cell` |
| `chance` | each step, by a probability drawn from a seeded hash | `chance` (fixed or bound), `seed` |
| `event` | steps where the gate does something | `on`: `peak`, `trough`, `{"rises": q}`, `{"falls": q}`, `{"jumps": q}` (`q` a share of the voice's values, or of its changes) |
| `every` | every nth step | `every`, `offset` |

On a `hold` track a sampler opens and shuts one held sound; the sample does not start again. With `rest` it is open for the moment's cell, at each step's own level. With `hold` it keeps the level of the moment until the next moment, a gap or a region's edge. A bed (no `field`) refuses `event`. In the score (`sg-score/5`) a closed stretch is a drone entry with `shut: true` and level 0.

An `every` or `event` cell is one step. The studio edits all five kinds.

## Drum kits

A drum track's `kit` is `drawn` (the default) or `sampled`. The drums `crash`, `ride`, `china` and `tom` need the sampled kit; `block` and `shaker` are drawn in both. A sampled hit picks one of three loudness layers, plays at the hit's own loudness, and is cut short when `decay` is under 0.15 s; from there it rings whole. In the score a sampled hit has `kit: "sampled"`.

## Versions

`sg-take/2` (0.2) adds a slice's `below`, a track's `sampler` and `octave`, a drum track's `kit` and the shaper `time_series`, all optional. A `sg-take/1` take opens unchanged.

`sg-take/3` (0.3) adds the `bucket` of a `time_series` shaper, with its fields' `stat` and `min_count`, and lets a take have no tracks. A `sg-take/2` take opens unchanged.

Before 1.0, the take format makes no stability promise. The number in `schema` goes up with any change to the format. Each new number comes with a step that carries older takes forward, so a newer Topophone opens an older take. An older Topophone refuses a newer take and says which version made it.
