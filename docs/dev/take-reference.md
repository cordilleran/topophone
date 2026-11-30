# The take format (`sg-take/1`)

A take is a JSON document that says how data becomes sound. The types are in `crates/sg-core/src/take.rs`, and their doc comments are the full reference. This page gives the top level and the main parts. Every type refuses unknown fields, so a misspelt key is an error, not a silent default.

**Examples that compile.** `docs/examples/` holds three takes on the Granby source: `take_wy2024.json` (the smallest: one track), `take_granby_starter.json` (layers and transforms) and `take_granby_drums.json` (a drum track bound to data). `scripts/check_docs.py` builds each one through the engine, so they cannot drift from the code.

## Top level

| Field | Required | What it holds |
|---|---|---|
| `schema` | yes | `"sg-take/1"`. A newer number is refused with a message; see "Versions" below |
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

## Shapers

| Kind | What it reads | Fields it gives |
|---|---|---|
| `snow_course` | April 1 snow per course per spring year, from a CanSWE-style source | `apr1`, `apr1_shown`, the step field `pillow_apr1`, and other survey days |
| `daily_series` | one water year of a daily series per gauge | `value`, `usual` |

## Layers and transform steps

A layer has an `id`, a `name`, the field it is `of`, a list of `steps`, and `loaded` (an unloaded layer's tracks stay in the take but are not compiled). The steps are Fit, Rank, Slice, Usual, Smooth, Diff, Crowd and Measure; `docs/dev/ARCHITECTURE.md` ("Inside the transforms") says what each one assumes about the data.

## Tracks

| Field | What it holds |
|---|---|
| `id`, `name` | the track's id and label |
| `kind` | the render kind (which instrument the render spec gives it) |
| `emitter` | how the track makes sound, by its `type`: `series` (a note per step), `pattern`, `events`, `hold` (a drone), `kernel` (a named piece of code with typed parameters), or `drums` |
| `strip` | `level`, `pan`, `mute`, `solo` |
| `when` | emit only where this condition holds |
| `layer` | the layer this track plays |
| `regions` | spans from one step label to another, each with its own mute, level, voice and harmony |

Pitched tracks name scale degrees, never MIDI notes. A change of key or mode moves every pitched track at once.

## Versions

Before 1.0, the take format makes no stability promise. The number in `schema` goes up with any change to the format. Each new number comes with a step that carries older takes forward, so a newer Topophone opens an older take. An older Topophone refuses a newer take and says which version made it.
