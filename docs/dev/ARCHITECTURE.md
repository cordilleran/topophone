# Architecture

This page explains how Topophone turns a measurement into a note, and why it is built this way. `AGENTS.md` has the commands, and `CONSTRAINTS.md` has the rules and their checks.

## The data path

1. **A source is read.** The page reads a pack's source files: netCDF or Zarr through terrio, or the project's own JSON format (`sg-source-json/1` or `/2`). The CLI reads the same files natively. Either way the result is typed arrays (sites by time) and a descriptor (units, calendar, flags).
2. **The arrays are staged in a Session.** The Session (`sg-engine`) holds the arrays in a store, keyed by a hash of their content. Only the surfaces (`sg-cli`, `sg-web`) do I/O. The engine crates never read a file.
3. **A take is set.** A take (`sg-take/4`) is a JSON document. **Shapers** read the sources into a step table, one row per step of the clock. **Layers** take a field through transform steps (Fit, Rank, Slice, Usual, Smooth, Diff and others). **Tracks** turn a layer into sound through one emitter (notes, a drone, a texture, drum hits), with a strip for level, pan, mute and solo. One **harmony** lane holds the key, mode and chords. Pitched tracks name scale degrees, never MIDI notes, so a change of mode moves every track at once.
4. **The take compiles to a score.** `sg-score` compiles the take into a score (`sg-score/5`): timed events, the bars (what each step says in words), and the **cast check**, which tests that coverage (how many sites report) is not heard as data.
5. **The score plays.** Engine B (`web/engine_b.js`) plays the score with Web Audio in the page. Engine A (`scripts/render_a.py`) renders a WAV offline. Both read one render spec (`data/render.json`).
6. **Every edit goes back to step 3.** A change in the studio is a take operation with an undo entry. The page rebuilds the score and swaps it in without stopping playback. It then draws only what shows: the lanes (one path a lane for notes, drones and textures), the dock and the shown bottom pane; a hidden pane is drawn when it is shown. Field views (`take.fields`) are read again only when the shapers, clock, derive, layers or sources change. The take's level is measured on Play and on export, never after an edit, and the draw loop runs only while the take plays (and while the meter falls after). `docs/dev/page-cost-profile.md` has the numbers.

```mermaid
flowchart LR
  S[Source files] -->|terrio or JSON| A[Arrays in the Session]
  A --> T[Take: shapers, layers, tracks, harmony]
  T -->|sg-score| SC[Score and cast check]
  SC --> B[Engine B: Web Audio]
  SC --> R[Roll: one HTML file]
  SC --> W[Engine A: offline WAV]
  E[Edits in the studio] -->|take ops, undo| T
```

## Design rules, and why

1. **Gaps stay gaps.** A missing day is a rest and a blank, never a filled value. Interpolation would play a sound that no measurement made.
2. **Coverage is never heard as data.** A step where fewer sites report must not sound quieter for that reason. The cast check measures this on every build.
3. **The engine does no I/O.** The same compiled engine runs natively and in the browser, and tests run without files or a network.
4. **One Session for every surface.** The CLI, the page and an agent over MCP call the same commands. Rust fixes the caller, so no argument can raise what a caller may do.
5. **The same output on every target.** Serialized maps are ordered (`BTreeMap`), and non-finite numbers are refused. Results of transcendental functions are rounded before they leave the engine, because native and wasm maths libraries can differ in the last bit. The page tests compare the page's score with the CLI's on every pack.
6. **The page names no piece.** The page code holds no pack, source, variable or shaper names. The catalogue and the take carry them, so a new pack needs no page code.
7. **A take is on the bench only while it is shared.** The bench orders the edits of the person and the agent, and each side applies an edit when it comes back.
   - **One share, one epoch.** The epoch starts at a random number, so a restarted bench is not taken for the old one, and it moves on every share and end. An edit made for another epoch, or with none, is refused.
   - **Ending it.** **Stop sharing**, or opening another source, clears the bench's copy (`POST /link/end`, by the epoch, or by the page's own token when the answer to its share was lost). If the bench does not answer, the page asks again until it does. A page that is closed or reloaded does not, so the bench then keeps the take until the next share or its own restart.
   - **A stop always wins.** The page goes on reading the bench while a take reloads or sounds load, and a stop cancels the restart.
   - **Who can read it.** While a take is shared, any program that can reach the bench can read it. The bench binds only the addresses given.
8. **Data is input, not instructions.** Takes, sources and credits are parsed and validated. Every take type refuses unknown fields.
9. **One table says what every part of a take is.** `sg-core/src/fields.rs` holds a row for each field: its name, kind, widest range, choices, whether an agent may change it, and its origin: open (fixed by the format), a person's setting, chosen from the data, derived from its values, or text.
   - **What reads it.** `take.schema` gives the table. `take.edits` gives the edit log in sentences.
   - **What the range means.** It is the widest the engine takes. A field beside it can narrow it, and the engine still checks every edit.
   - **Kept true by tests.** The tests walk every take in `data/` and made takes that use every part, and try each range at both edges, each choice and each agent refusal against the engine itself.

## Crates

| Crate | Role |
|---|---|
| `sg-core` | Types and validation for sources, plans, takes, scores, the render spec and charts |
| `sg-timeseries` | Daily-series statistics: medians, water years, the usual |
| `sg-score` | The pieces, the take compiler, the cast check, the EDA views, chart compilation to Vega-Lite |
| `sg-engine` | The Session: command registry, policy, undo and history, the source store |
| `sg-cli` | The `sg` binary: batch runs, the MCP server on stdio |
| `sg-web` | The Session as WebAssembly for the page |

## Formats

Before 1.0, no format promises stability. A format's number goes up with any change. For takes, the engine carries an older take forward one number at a time, and it refuses a take from a newer version with a message that says so.

| Format | Name now | Promise before 1.0 |
|---|---|---|
| Take | `sg-take/4` (inside a Session its plan kind is `take/1`) | a newer version reads older takes; an older version refuses newer ones in words. `made_with` records the software that wrote it. A take of your own data carries `sources`, each with an `m1:` hash of the values and their meaning; it is refused on other data |
| Score | `sg-score/5` (takes); `sg-score/3` (pieces) | none: a score is rebuilt from its take. A score records `engine_version` |
| Source | `sg-source-json/2` (a place may go without lat and lon; up to 16 flag meanings; agreed attribute names `statistic`, `direction`, `stamp`, `licence`, `credit`, `address`, checked on add) | `/1` files open unchanged and still need a place for every site |
| Pack of your own | `sg-pack/1`: the sources under their own `own.` ids, the takes, the import answers, optional `tables` (0.4.5: each `{id, name, text}`, the table `imports[k]` answered, by its source's id, so the source can be recoded; left out when none was kept), `private: true` (written by Save pack, `web/pack.js`) | none yet. The browser keeps a copy in IndexedDB; the file is the real copy |
| Render spec | `sg-render/1` | none yet |
| Chart | `sg-chart/1` | none: an internal format |
| Project file | `sgw-project/1` | none yet |
| Roll | one HTML file | it keeps playing, but it cannot be opened again as a take. It plays everything the page plays, at the level the page measured (one made by `scripts/roll.py` measures itself on the first play), and carries only the samples it uses |
| Sources file | a GeoPackage (`stations`, `sources`, `variables`, `observations`, `build`) | none yet |

## Inside the transforms

Each transform makes a judgement about the data. This table states it, so you can decide whether it fits your data.

| Step | What it does | The judgement in it |
|---|---|---|
| Fit | maps each voice's values to 0 to 1 between its lowest and highest, on a log scale if asked | each site is heard against its own range, not against the other sites |
| Rank | each value's place among the voice's values | order matters more than size; an outlier sounds no further away than the next value |
| Slice | keeps values between two quantiles; the rest rest | only that part of the record is of interest. Before a Fit, what is kept is stretched over the whole range; after it, each value keeps its place |
| Usual | each value over the voice's usual (its median, or another statistic, over the record) | "normal" is the site's own record, so a dry year at a wet site is heard as dry |
| Smooth | the mean over a window of steps (as a derive, also the median, lowest or highest) | short changes are noise |
| Diff | the change over a number of steps | the change matters, not the level |
| Crowd | each voice divided by how many voices sound at that step, to a power | a busy step should not be louder only because more sites report |
| Measure | one statistic over each measure, held through it; a measure with a gap is empty unless told to use what is there | the measure is the unit that matters, and a mean of two days is not a mean of three |

## Where to look

| To change | Look in |
|---|---|
| A take field or a transform | `crates/sg-core/src/take.rs`, then `crates/sg-score/src/take/mod.rs` |
| A command | `crates/sg-engine/src/registry.rs` and `session.rs` |
| Who may run a command | `crates/sg-engine/src/policy.rs` |
| How a score sounds in the page | `web/engine_b.js`, `web/synth.js`, `data/render.json` |
| When a loop wraps, and which loop plays after it (the loop queue) | `web/loop_queue.js` (pure; `scripts/test_sound.js` drives it) |
| The studio's panes | `web/studio.js` (the entry point) and its modules `web/studio_*.js` (sections start with `// ---- `; the shared state is `S` in `studio_state.js`), `web/studio_ui.js` |
