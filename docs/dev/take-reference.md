# The take format (`sg-take/4`)

A take is a JSON document that says how data becomes sound. The types are in `crates/sg-core/src/take.rs`, and their doc comments are the full reference. This page gives the top level and the main parts. Every type refuses unknown fields, so a misspelt key is an error, not a silent default.

**Examples that compile.** `docs/examples/` holds three takes on the Granby source: `take_wy2024.json` (the smallest: one track), `take_granby_starter.json` (layers and transforms) and `take_granby_drums.json` (a drum track bound to data). `scripts/check_docs.py` builds each one through the engine, so they cannot drift from the code.

## Top level

| Field | Required | What it holds |
|---|---|---|
| `schema` | yes | `"sg-take/4"`. A newer number is refused with a message; see "Versions" below |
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
| `opening`, `ending` | no | made spans from the harmony (0.4): `{seconds, chord?}`, 1 to 30 s; `chord` is 1 to 6 notes, 0 to 36 semitones above the root at that step. The opening holds the first chord (default: root, fifth, the scale's third an octave up) and starts the data that much later; the ending slows the last measures covering at least 4 steps, by measure, to twice their length, then holds the last chord. Both sound as drones on no track; see "Made data and Data only" |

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
| `strip` | `level`, `pan`, `mute`, `solo`, and over the take `fade` (0 to 2, a factor on `level`) and `bright` (0 to 1, the low-pass corner), each a fader (below) |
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
| `spread` | `hits` spread evenly over `grid` slots of each measure (each step with no measures) | `hits` (fixed, or levels of a field read at the measure's first step), `grid` 1 to 64, `rotate`, `rotate_by` (a site id to its own turn; a voice not named takes `rotate`), `hits_read` (`measure`, the default, or `slot`: a slot with no value is silent and its neighbours sound) |
| `grid` | a drawn grid that repeats from the first played step | `steps` (`.` rest, `x` moment), `cell` |
| `chance` | each step, by a probability drawn from a seeded hash | `chance` (fixed or bound), `seed` |
| `event` | steps where the gate does something | `on`: `peak`, `trough`, `{"rises": q}`, `{"falls": q}`, `{"jumps": q}` (`q` a share of the voice's values, or of its changes) |
| `every` | every nth step | `every`, `offset` |

On a `hold` track a sampler opens and shuts one held sound; the sample does not start again. With `rest` it is open for the moment's cell, at each step's own level. With `hold` it keeps the level of the moment until the next moment, a gap or a region's edge. A bed (no `field`) refuses `event`. In the score (`sg-score/5`) a closed stretch is a drone entry with `shut: true` and level 0.

An `every` or `event` cell is one step. The studio edits all five kinds.

## Jitter

A `series`, `pattern` or `drums` track's `jitter` moves each note a little off its time: `bias_seconds` (-0.1 to 0.1), and a seeded draw of up to `seconds` (0 to 0.25, fixed or bound) either way. The draw is the mean of four hash draws, so most notes stay near the grid (its standard deviation is 0.29 of `seconds`). It is keyed by the track, the site or drum row, the step and the note's place in the step, so reordering sites or moving the play window changes no draw; `seed` gives another.

A note keeps its step, its region and its chord. Its time is held at 0 or later. Where a bound `seconds` has no value the note rests. Jitter runs before the cap, so the cap's least gap holds on the times heard. It is refused with Carry, with a rhythm that holds between hits, and when it would follow the take's coverage field. The studio calls it Scatter and Lean.

## Faders and pace

A fader is a value at each step. It is either bound to a step field through a mapping card, `{"bind": {field, domain, range, flip, curve, levels}}`, or drawn as points, `{"drawn": {"points": [[step label, value], ...], "ease": "linear" | "step" | "smooth"}}`. Drawn points run in step order, one a step; before the first and after the last, the nearest holds.

A bound fader may have a `gate`: `{"open", "close", "ramp_seconds"}`. It reads the field's place in the binding's domain (0 to 1, after `flip`), so it stores no data value. It opens where the place reaches `open`, shuts where it falls below `close`, and between the two stays as it was, so a wavering field does not flicker. Shut, the fader is 0; opened, it rises over `ramp_seconds` (0 to 30).

- A track's `strip.fade` multiplies its level at each step: each note as it starts, each step of a drone, each drum hit. A note already ringing keeps its level. A gap in the bound field is silent.
- A track's `strip.bright` sets the low-pass corner at each step on the brightness channel notes and drones already have (a note's own brightness is multiplied by it). Drum hits have no brightness.
- `clock.pace` is a factor on `step_seconds` (0.25 to 4: 2 is twice as long), held through a measure from its first step, so a measure keeps one tempo and its slots stay even. A pace bound to a field with a gap on a played step is refused in words; the take may last at most 3,600 s. A drone's sway keeps the calendar's step.

A kernel track takes no fade or brightness.

## Made data and Data only

A made series is a source of its own, kind `made`, made by `source.make` on another source's time axis: typed points `{id, name?, like, points: [[time, value]], ease?}` (time in that source's own units, eased `linear`, `step` or `smooth`, the nearest point held outside them) or a seeded model `{id, name?, like, model, seed}` (`uniform`, `normal`, `skewed`, `bimodal`, `random_walk`, `seasonal`, `trend`, `spikes`, rescaled to 0 to 1). Its one variable, `value`, says how it was made in `method`; the recipe is kept in the descriptor's `path_hint` (`made:{...}`) so a surface can make it again. A shaper reads it like any source, with the one site `made`. It never changes or fills a data source.

`take.made` lists a take's made parts: an opening and an ending, a drawn pace or fader, a fader bound to a made series, each shaper that reads a made source, and every layer, derive step and track that reads one. `score.build` with `plain: true` builds the take with all of them left out (Data only). A take whose steps are read from a made series has no Data only form and is refused in words.

## Bass, loops, a region's octave, events within a step (0.4)

- A chord block or a `changes` mode may set `bass_offset` (semitones from the take's root, -24 to 24). A `hold` track with `bass: true` moves by the step's bass (the block's `bass_offset`, else its root offset), apart from the chord, so no data pitch moves. It needs a progression or changes, and does not also `follow`.
- `loops`: up to 32 cards `{id, name, from, to}` by step label. They change nothing in the score; the player loops one and may queue the next. A queued loop starts when the loop playing ends; a pick in the last 0.3 s (the player's look-ahead) starts one loop later, and a loop under 0.3 s cannot be queued (`web/loop_queue.js`).
- A region's `octave` (-4 to 4) moves the notes of a series or pattern track inside its span.
- An `events` track's `within`: `together` (at the step's start) or `in_order` (spread evenly through the step in the table's order), for events in a period with no time inside it.

An agent does not yet edit a pace, a fade, brightness, a bass, a region's octave, events within a step, or the loops.

## Drum kits

A drum track's `kit` is `drawn` (the default) or `sampled`. The drums `crash`, `ride`, `china` and `tom` need the sampled kit; `block` and `shaker` are drawn in both. A sampled hit picks one of three loudness layers, plays at the hit's own loudness, and is cut short when `decay` is under 0.15 s; from there it rings whole. In the score a sampled hit has `kit: "sampled"`.

Each drum row has a `level_db`, -24 to +12 dB (0.4.2; to +6 before). A hit's loudness is the track's accent, 6 dB more for an accented cell (`X`), and the row's level, held to +12 dB.

## Versions

`sg-take/2` (0.2) adds a slice's `below`, a track's `sampler` and `octave`, a drum track's `kit` and the shaper `time_series`, all optional. A `sg-take/1` take opens unchanged.

`sg-take/3` (0.3) adds the `bucket` of a `time_series` shaper, with its fields' `stat` and `min_count`, and lets a take have no tracks. A `sg-take/2` take opens unchanged.

`sg-take/4` (0.4) adds a spread's `rotate_by` and `hits_read`, a track's `jitter`, a strip's `fade` and `bright`, the clock's `pace`, a block's or mode's `bass_offset`, a drone's `bass`, a region's `octave`, an events track's `within` and the take's `loops`, all optional. A `sg-take/3` take opens unchanged and scores to the same bytes. A step label a take uses must name one step.

Before 1.0, the take format makes no stability promise. The number in `schema` goes up with any change to the format. Each new number comes with a step that carries older takes forward, so a newer Topophone opens an older take. An older Topophone refuses a newer take and says which version made it.
