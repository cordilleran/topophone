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
| `shapers` | yes | 1 to 16 shapers (8 before 0.5): each reads a source into the step table |
| `clock` | yes | `step_seconds` (the length of one step), `lead_in_seconds`, `play` (an optional first and last step label), and `measure_steps` (optional, 2 to 64: series and pattern slots are laid over this many steps, counted from the table's first step) |
| `harmony` | yes | `root_midi`, `scale` (semitones from the root), and either `changes` (a progression from the data) or `progression` (chords set by hand); `loop` (0.5), a chord loop picked by a step field, kept with `changes`, refused with `progression`: see "The chord loop"; `lead` (0.4.5), how the chords move: see "How the chords move" |
| `derive` | no | fields computed from other fields, in order: `baseline`, `ratio`, `sum` (`of + to * mul`), `reduce`, `rescale`, `smooth` (with an optional `stat`), `diff`, `affine`, `crossings`, `rank`, `slice`, `crowd`, `bin`, `on_day`, `measure` (needs `clock.measure_steps`) |
| `layers` | no | a field through its transform steps, which a track can play |
| `tracks` | yes | what sounds; see below |
| `bars` | yes | which fields the bars and words use: `values`, `coverage`, `summary`, `baselines` |
| `exhibit` | no | fields shown in the piece block by key |
| `words` | no | the words for each step |
| `map` | no | the map layers: their order and style |
| `sources` | no | the sources the take was saved on: each `{id, hash}`, the hash `m1:` and 16 hex digits over the values (read as f64, minus zero as zero, every gap alike) and what they mean (each variable's dims, units, calendar, statistic, direction, stamp and flags; each site's id and place). A take carrying it opens only on the same; licence and credit are not part of it. Written on Save take for your own data and in a pack; absent on a pack's own takes and on drafts |
| `mix` | no | the whole mix (0.4.5): `{filter?, resonance?, space?}`, a low-pass on everything heard, drums and reverb too, and how much reverb is heard; at least one of `filter` and `space`; see "The whole mix" |
| `loop_span` | no | where the player's loop sits (0.5): `[from, to]` by step label, as a loop card's; the score does not read it; see "Bass, loops" |
| `loop_on` | no | true when the player is looping (0.5); left out when off |
| `scenes` | no | scenes (0.4.5): up to 16 spans `{id, name, mute, from, to}` by step label, none overlapping; inside a span the scene's `mute` (track ids) replaces every strip's mute; see "Scenes" |
| `opening`, `ending` | no | made spans from the harmony (0.4): `{seconds, chord?}`, 1 to 30 s; `chord` is 1 to 6 notes, 0 to 36 semitones above the root at that step. The opening holds the first chord (default: root, fifth, the scale's third an octave up) and starts the data that much later; the ending slows the last measures covering at least 4 steps, by measure, to twice their length, then holds the last chord. Both sound as drones on no track; see "Made data and Data only" |

## Shapers

| Kind | What it reads | Fields it gives |
|---|---|---|
| `snow_course` | April 1 snow per course per spring year, from a CanSWE-style source | `apr1`, `apr1_shown`, the step field `pillow_apr1`, and other survey days |
| `daily_series` | one water year of a daily series per gauge | `value`, `usual` |
| `time_series` | a window of a time-stamped source on a fixed grid (`step_minutes`), labels with their offset from UTC; a missing stamp is a rest | one per `fields` entry, and the step fields `hour` and `elapsed_hours` |
| `time_series` with a `bucket` | the same source by calendar period: `by` day, week (from Monday), month or year (`year_start_month`; a year that starts after January is named by the year it ends). Each field says its `stat` (mean, median, sum, lowest, highest, last); a period with fewer than `min_count` values is a rest, and a sum must say its `min_count`. A year bucket may name a window, `around: {month, day, days}`: only values within `days` (0 to 183) of that month and day in each year enter the statistic, so the window is `2 * days + 1` days long; left out, the whole year. The window may not cross the year's start, and 29 February is never its centre. `from` and `to` are dates and set the steps whatever the source covers, so tables join. No `step_minutes` | one per `fields` entry, and `<id>_n`, how many values the period had |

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

**Field noise.** A `kernel` emitter named `field_noise` (0.5.1) plays a band of noise, one step at a time. Its `params` are `level` (0 to 1, required), `bright` (0 to 1, the band's centre from 250 to 6,000 Hz) and `pan` (-1 to 1), each `{"fixed": x}` or bound to a field. A step where any of them has no value is silent. The strip's `level` runs from 0 to 2; its `pan`, `fade` and `bright`, and a `cap`, are refused, as the kernel has its own. The page plays it; the command-line WAV render refuses it.

Pitched tracks name scale degrees, never MIDI notes. A change of key or mode moves every pitched track at once.

## Samplers

A `sampler` has `by` (the moments) and `between` (`rest`, the default, or `hold`).

- **At each moment** each voice plays one note, with the pitch, loudness and brightness of the moment's own step. A step with no value, or where `when` fails, is silent.
- **Between moments,** `rest` lets a note ring for `ring_slots` cells. `hold` keeps it until the voice's next moment, a gap or a region's edge.
- **Not read** while a sampler is set: `count`, `sub_steps`, the walk, Carry and Follow.
- **In a take with `measure_steps`,** a `series` track with no sampler and one note a measure reads its field only at the measure's first step. `every` with `every: 1` reads each step. The studio's **How often** writes this sampler, and scales `ring_slots` so a note keeps its length, as the pattern row does (within the 0.01 to 16 slots a note may have).

| `by.kind` | Moments | Fields |
|---|---|---|
| `spread` | `hits` spread evenly over `grid` slots of each measure (each step with no measures) | `hits` (fixed, or levels of a field read at the measure's first step), `grid` 1 to 64, `rotate`, `rotate_by` (a site id to its own turn; a voice not named takes `rotate`), `hits_read` (`measure`, the default, or `slot`: a slot with no value is silent and its neighbours sound) |
| `grid` | a drawn grid that repeats from the first played step | `steps` (`.` rest, `x` moment), `cell` |
| `chance` | each step, by a probability drawn from a seeded hash | `chance` (fixed or bound), `seed` |
| `event` | steps where the gate does something | `on`: `peak`, `trough`, `{"rises": q}`, `{"falls": q}`, `{"jumps": q}` (`q` a share of the voice's values, or of its changes) |
| `every` | every nth step | `every`, `offset` |

A `series` track's sampler may carry a `figure` (0.5.1): a repeating shape its hits walk through, for an arpeggio or an ostinato, or a chord at every hit. Hit i plays `notes[i mod length]` scale steps (0 to 28) above the pitch the data gives, so the shape is made and its place is the data's.

- `notes`: 1 to 32 scale steps. Rests are the rhythm's, not the figure's.
- `restart`: start again at each measure. Off (the default), a figure of another length than the rhythm drifts against it.
- `sounding`: how many of the notes sound, from the first, fixed or in levels of a field; the others rest in their places. Left out, all of them.
- A hit in a gap is silent and still moves the figure on, so a gap never shifts it.
- `chord`: every hit plays all the notes at once, in place of one after another. `{}` is struck. `gap_seconds` (0 to 0.15) is the time from one string to the next; the whole strum is held to half its cell (or half a step, if the cell is longer), so every string starts in its own step. `stroke` is `down` (lowest first, the default), `up`, or `both`: down on the first cell and up on the next, whether or not the hand strikes there. The cells of a `grid` count from the first played step, and a `spread`'s from its measures. On an `every`, `chance` or `event` rhythm, `both` alternates hit by hit. `sounding` keeps the first notes listed. Each note's gain is 1 over the square root of the number of notes listed, so a chord is about as loud as one note. Jitter moves a chord as one, and a cap counts it as one.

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

## The whole mix (0.4.5)

`mix.filter` is a fader (above), 0 (dark) to 1 (open): a low-pass on the whole mix, after every track's bus and the reverb's return, before the compressor. `mix.resonance` (0 to 1, left out at 0) is its peak at the corner. A gap in a bound field writes nothing: the filter holds where the field has no value, so a gap in one field neither darkens nor opens the mix. `strip.bright` stays a track's own.

In the score (`sg-score/5`) the line is `mix: {filter?: [[t, value], ...], resonance?, space?}`: one point at each played step whose value differs from the point before (the space below). It is left out when the take has no mix, so every other score keeps its bytes. The corner in hertz is the page's (`web/mix.js`): 0 is 200 Hz, 1 is open, in equal octave steps between; the player glides to each point over the step before it. Engine A refuses a score with a `mix` in words. A drawn filter or space, or one bound to a made series, is a made part: Data only leaves it out (and the mix, when nothing is left).

`mix.space` (0.4.5) is how much of the reverb is heard, 0 (the least) to 1 (the most): either a fader, or `{"density": {"flip", "range", "smooth_steps"}}`, the take's own density. Density counts the notes and hits that start in each played step, over every track that sounds (after mutes and solo), divides by the busiest step's count and rounds to 6 places; `flip` (default false) gives a quiet step more room (1 minus the share); `smooth_steps` (0 to 16, default 0) takes a mean over that many steps each side, fewer at the take's ends; the result is placed in `range` (default `[0, 1]`, each end within 0 to 1). A take with every track muted has no points. The score's `mix.space` holds the points as the filter's (one where the value changes; left out when there are none, as is an empty `filter`). The page scales the reverb's return from 0.3 (at 0) to 1.6 (at 1) times the render spec's `wet_gain`, straight between points (the amount), and shares the return between the hall and a short copy of it with equal power (the tail, 0.4.5 P2): at 0 the short copy plays alone, at 1 the hall. The page makes the copy at load from the same response (its first 1.2 s under an exponential window falling 60 dB) and raises it to the hall's energy below 500 Hz, so the space changes the tail's length, not the amount; the second convolver exists only for a score with a space line. No new asset or render-spec key. The take's level is measured with the filter open and the space at the spec's own gain (D182); the WAV, the roll and live play go through both lines.

## How the chords move (0.4.5)

`harmony.lead` is `"root"` (the default, left out) or `"nearest"`. By root, every data pitch of a series, pattern or events track moves with the chord: a block a fourth up moves them all a fourth up. The short way (`"nearest"`) places each chord block after the first with its root in the octave nearest the last block's placed root: an octave down, up or not at all (a tie stays), never a placing that takes the block's first octave (its root to its scale's top tone) out of MIDI 0 to 127. Degree 0 stays the chord's root and the scale does not change, so each block keeps its tones; only their octave moves. Each placed root stays within an octave of its block's true root, so a change of root moves at most six semitones while the last placed root lies within 18 semitones of the new true root; after a long climb or fall, or where a placing would leave MIDI 0 to 127, it moves more. The chain runs over the played steps: with `clock.play` the first block heard keeps its true root, as it does when the take plays from its first step. A block is a run of steps with one root and scale, so it applies to `progression` and to `changes` alike. The bass, a drone that follows the chord, a kernel's notes, the opening and ending chords keep the true root, and a region with its own harmony moves by root. A take without `lead` keeps its bytes.

## Scenes (0.4.5)

`scenes` holds up to 16 scenes, each `{id, name?, mute: [track id, ...], from, to}`: a span of steps by label, `from` to `to` inclusive, as a loop card's. Ids are distinct, names at most 40 letters, each track id names a track of the take once, the span runs forward, and no two spans share a step (the message names the two). Inside a scene's span its `mute` list replaces every track's `strip.mute`: a track muted on its strip but not in the list sounds there, and a track in the list is silent there. Outside every span the strips hold. Solo stays on top: while a track is soloed, the others stay silent in every scene.

The scenes are compiled into the one score, so live play, the roll and the WAV all play them. A note, drone, texture or hit that starts where its track is muted is left out whole: it does not start late when the span ends. A note or drone that starts where its track sounds and runs on to where it is muted ends at that edge (a Follow path keeps its points up to the new end); a drone's run ends there and starts again where its track sounds. A track's `events` in the score counts what is left. The space's density (above) is counted after the scenes, so a scene with fewer tracks gets more room. A take with no scenes leaves the field out and keeps its bytes; scenes whose lists equal the strips' mutes score as the take without them. Scenes are arrangement, a made part: Data only leaves them out. An agent does not yet edit them.

## Made data and Data only

A made series is a source of its own, kind `made`, made by `source.make` on another source's time axis: typed points `{id, name?, like, points: [[time, value]], ease?}` (time in that source's own units, eased `linear`, `step` or `smooth`, the nearest point held outside them) or a seeded model `{id, name?, like, model, seed}` (`uniform`, `normal`, `skewed`, `bimodal`, `random_walk`, `seasonal`, `trend`, `spikes`, rescaled to 0 to 1). Its one variable, `value`, says how it was made in `method`; the recipe is kept in the descriptor's `path_hint` (`made:{...}`) so a surface can make it again. A shaper reads it like any source, with the one site `made`. It never changes or fills a data source.

`take.made` lists a take's made parts: an opening and an ending, the scenes, a drawn pace or fader (the whole mix's filter and space too), a fader bound to a made series, each shaper that reads a made source, and every layer, derive step and track that reads one. `score.build` with `plain: true` builds the take with all of them left out (Data only). A take whose steps are read from a made series has no Data only form and is refused in words.

## Bass, loops, a region's octave, events within a step (0.4)

### The chord loop

`harmony.loop` (0.5) gives each range of a step field its own loop of chords, as Water Year Rings gives each phase of a river its own: `{field, edges, loops: [{id, degrees}], measures, guard?}`. Loop i plays where i edges are at or below the field's value; the edges rise strictly (at most 15), with one more loop than edges (1 to 16 loops, 1 to 8 degrees each). Chords change on a grid of `measures` measures (1 to 16; a measure is `clock.measure_steps` steps, or one step), counted from the table's first step, never the play window. At each grid line the field is read at that step: the same loop moves to its next chord, another loop starts at its first, and an empty field holds the loop and its place. A range that begins between grid lines waits for the next one, and one that ends before it never plays. Before the field's first value there is no loop, and the mode plays as it would without one. A voice field is refused, as for `changes`.

A chord is degree d of the mode in force at that step (the take's scale, or the mode `changes` picks): its root is the mode's root plus `scale[d]`, and the scale is turned to start there, so the pitch classes stay the mode's and the data's degree 0 is the chord's root. Each degree must lie inside every scale the loop can meet (the take's and each `changes` mode's), and a root above MIDI 127 is refused in words. `guard: true` (off by default, left out) makes the song's swap on a seven-tone scale: a diminished chord (root to fifth six semitones) plays as the chord a third below. The bass is each chord's root, in the octave below when it lies more than six semitones above the mode's root, so a falling loop steps down; with a loop, a mode's `bass_offset` is refused, and a `hold` with `bass` is allowed. `lead`, the opening and ending chords, a region's own harmony and Data only treat the loop's chords as they treat `changes`.

- A chord block or a `changes` mode may set `bass_offset` (semitones from the take's root, -24 to 24). A `hold` track with `bass: true` moves by the step's bass (the block's `bass_offset`, else its root offset), apart from the chord, so no data pitch moves. It needs a progression or changes, and does not also `follow`.
- `loop_span` and `loop_on` (0.5): the player's loop, `[from, to]`, and whether it is on, so a take, a pack or a draft opens with the loop where it was left and on or off as it was. The span runs forward and each label names a step of the table. Setting the loop is an edit, so it is in the edit log and undone like the play window; the page writes it without rebuilding the score, which does not read it. A take whose labels are outside the play window opens with the page's own span.
- `loops`: up to 32 cards `{id, name, from, to}` by step label (a scene's shape; a card takes no `mute`). They change nothing in the score; the player loops one and may queue the next. A queued loop starts when the loop playing ends; a pick in the last 0.3 s (the player's look-ahead) starts one loop later, and a loop under 0.3 s cannot be queued (`web/loop_queue.js`).
- A region's `octave` (-4 to 4) moves the notes of a series or pattern track inside its span.
- An `events` track's `within`: `together` (at the step's start) or `in_order` (spread evenly through the step in the table's order), for events in a period with no time inside it.

An agent does not yet edit a pace, the whole mix, a fade, brightness, a bass, a region's octave, events within a step, the loops or the scenes.

## Drum kits

A drum track's `kit` is `drawn` (the default) or `sampled`. The drums `crash`, `ride`, `china` and `tom` need the sampled kit; `block` and `shaker` are drawn in both. A sampled hit picks one of three loudness layers, plays at the hit's own loudness, and is cut short when `decay` is under 0.15 s; from there it rings whole. In the score a sampled hit has `kit: "sampled"`.

Each drum row has a `level_db`, -24 to +12 dB (0.4.2; to +6 before). A hit's loudness is the track's accent, 6 dB more for an accented cell (`X`), and the row's level, held to +12 dB.

## Versions

`sg-take/2` (0.2) adds a slice's `below`, a track's `sampler` and `octave`, a drum track's `kit` and the shaper `time_series`, all optional. A `sg-take/1` take opens unchanged.

`sg-take/3` (0.3) adds the `bucket` of a `time_series` shaper, with its fields' `stat` and `min_count`, and lets a take have no tracks. A `sg-take/2` take opens unchanged.

`sg-take/4` (0.4) adds a spread's `rotate_by` and `hits_read`, a track's `jitter`, a strip's `fade` and `bright`, the clock's `pace`, a block's or mode's `bass_offset`, a drone's `bass`, a region's `octave`, an events track's `within` and the take's `loops`, all optional. A `sg-take/3` take opens unchanged and scores to the same bytes. A step label a take uses must name one step.

0.4.5 adds, all optional, the take's `mix` (`filter`, `resonance`, `space`, and a fader's `density` under `space`), `harmony.lead`, `scenes` (with each scene's `mute`), and a year bucket's `around`; the score's `mix`; and the import answers' `values[].other_texts`. They stay on `sg-take/4` and `sg-score/5` (Ruling D176): a take without them keeps its bytes. Each is refused as an unknown field by 0.4.3: its page refuses a take that has one, and its engine and `sgu` refuse answers with `other_texts`.

0.5 adds the take's `loop_span` and `loop_on`, optional, on `sg-take/4` (D200); 0.4.5 refuses a take that has one.

Before 1.0, the take format makes no stability promise. The number in `schema` goes up with any change to the format. Each new number comes with a step that carries older takes forward, so a newer Topophone opens an older take. An older Topophone refuses a newer take and says which version made it.
