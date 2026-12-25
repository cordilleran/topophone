# Changelog

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/). Versions follow [Semantic Versioning](https://semver.org/). Before 1.0, any release can change a format; each change is named here.

## [Unreleased]

## [0.5.1] - 2026-12-24

The console: every edit to a take in a panel you can save and replay, and every field of a take in one place to find and change. Also noise from any field, and arpeggios, ostinatos and strummed chords. Takes are still `sg-take/4`; 0.5.1 adds the optional `sampler.figure` and the kernel `field_noise`, which 0.5.0 refuses. **If you use 0.5.0, update:** a change of pace there can leave a loop playing silence, and two of the Salt Spring pack's tide gauges are the wrong stations.

**Listened to:** by the author: noise from a field, in the studio and on a car stereo (a new noise track now starts quieter, and that start has not been heard), and the arpeggio and ostinato takes. Not listened to: the strummed take, struck chords, and the storm months added to the folk takes.

### Added

- **Figure**, a card beside Rhythm in Sound, for a track of notes: a shape that repeats over the data's own pitch and follows the chords. A layer can set how many of its notes sound, so a dry month thins it. Trace names it as made.
  - **Arpeggio**: up, down, up and down, or broken, over one or two octaves.
  - **Ostinato**: a short shape drawn on a grid; one of another length than its rhythm drifts against it.
  - **Strum** and **Struck**: the whole chord at every hit, one string after another or all at once. Three, four or six notes, fifths, or your own; a strum goes down, up, or down and up with the beat, with a set time between strings.
  - In the take it is the optional `sampler.figure`. A take without one is unchanged, takes stay `sg-take/4`, and 0.5.0 refuses a take that has one. Agents may not write it yet.
- Three takes in the Salt Spring pack that use it: **The Island Year (arpeggio)**, **(ostinato)** and **(strummed)**. `scripts/make_figure_takes.py` makes them.
- **Inspector**, a new tab: every field of the open take in tables, found by name or path, and changed in place. Each cell has the control its field needs, one change is one edit and one Undo, and a refused value says why beside its cell. It changes the fields a take has; it does not add or remove any.
- **Edits** (T), at the foot of the page: every edit to the open take in words, newest first, with who made it, whether it was undone and the ops behind it. **Save edit log** keeps the log as a file; **Open edit log** says what a file holds, and nothing runs until **Replay**, which runs every entry or none.
- **EDA's Table** says how many values and gaps each column has, their range and median, and sorts by any column, with gaps last. Sorting never changes the take.
- **A table of a take's fields** (`take.schema`): each field's name, kind, range, choices, whether an agent may change it and where its value comes from (fixed by the format, a person's setting, chosen from the data, derived from it, or text). `take.edits` gives the edit log in sentences. Both read only; the Inspector and the Edits panel are built on them.
- **Noise from any field.** "Plays as" gains **Noise**, beside Notes and Drone, and now heads the Instrument card on every track that plays a field: a band of noise whose loudness follows the field. Brightness and place (left to right) can each be fixed or follow a field of their own. A step where any of them has no value is silent. In the take it is the kernel `field_noise`; takes stay `sg-take/4`, and 0.5.0 refuses a take that uses it. The command-line WAV render refuses it too.
- **How often** in the Rhythm card, for a take with measures: strike a track once a measure, at each step, or at the measure's divisions between, in one press. A note keeps its length, and the card says how many of the track's values are heard. A track struck once a measure had always read its data only at the measure's first step, and the card called that "Every step"; it now says **Each measure**.
- `scripts/saltspring_fetch.py` and `scripts/saltspring_to_source.py`: the Salt Spring pack's ten source files can be rebuilt from the publishers' files, and `--check` compares them with `data/saltspring/`. Some descriptions in those files (the tides chord, evapotranspiration, minimum days, short windows and part periods) and two entries in the source links are corrected; no value changes but the two tide gauges under Fixed.

### Changed

- Salt Spring's **The Island Year (folk)** and **The Island Year, rising**: the frame drum sounds in every storm month (41), not only in a storm that opens a season (9).
- The Salt Spring **Tides and Currents** take: the bowed cymbal sounds in every storm month (73), not only in storms of January and July (14).
- terrio, which reads netCDF and Zarr for the command line and the data utility, moves from v0.10.0 to v0.14.2, and `serde_json` to 1.0.157. This removes 39 crates from each lock file, among them the `zip` 8.6.0 and `ruzstd` 0.8.3 that carried open advisories. Every score the command line writes is the same to the byte.
- `serde`, which reads and writes the JSON files, moves from 1.0.229 (withdrawn by its author) to 1.0.230. Every score is the same to the byte.
- A take with both measures and a chord loop reads its sources once when its score is asked for, not twice (a repeat `score.build` of the Granby Rings take with `sg`: 3.7 ms to 2.4 ms). The score is the same.

### Fixed

- **Two Salt Spring tide gauges were the wrong stations.** In `saltspring_tides.json`, Fulford Harbour held the record of Cananéia, Brazil (PSMSL 726), and Patricia Bay that of Se-Lakha, Russia (1200). They are now PSMSL 688 (1973 to 1992) and 1152 (1976 to 2025). A take that names either site by its old number needs the new one. No shipped take used them. The build script now stops at a gauge that does not move with Victoria Harbour.
- **A change of pace while the take plays** keeps the place and the loop on their own steps. They were kept in seconds, so a loop near the end of a take that a new pace made shorter went on past its end, in silence. The same holds for a new step length or play window, Undo, **Before** and **Data only**.
- A note keeps its length when the pattern row changes its rhythm too, not only How often.
- **Stop sharing** says what the bench answered when it refuses. The page had said that the bench did not answer and that it would keep asking.
- An agent is refused a voice's own turn and where its hits are read on a track with a spread rhythm, as was meant. The check looked for them in the wrong place.
- Undo works after an edit that puts a setting back to its default, such as Follow then Strike, taking out a track's last region, or removing its rest rule. It was refused, and every edit before it was stuck behind it; the edit log could not be saved either.
- A track of notes with an octave set, on the track or in a region, can be switched to a drone. The switch was refused.
- A chord loop on a field of several sites adds its median or mean once: picking the field again uses the one the take has, and **Remove the loop**, or moving the loop to another field, takes it out again when nothing else reads it. Undo brings it back.
- Keyboard focus stays on the Map and Rings switch when the view changes; the Guide opens the Drums or Drones pane by its step's place and no longer by its words; Trace numbers its stages without a gap on a track with no layer steps; the EDA table of one unnamed series heads its columns "played" and "measured"; the Rings chart's focus ring is the studio's focus colour; `scripts/check_pack.py` no longer reports an array that is not by time as stopping early.
- A chord loop's field is read only where the chord changes, so a loop can have played steps in its range and still not play. The Chords card called such a loop empty; it now says why it is silent and what may bring it in, and says so as soon as a split leaves one.
- Sharing a take with an agent: a bench that was restarted is no longer taken for the old one, which could leave the page and the agent on different takes; a stop that comes while the take reloads, or while sounds first load, is kept; a double press of Share makes one share; and switching takes or sources while a share is on its way no longer overwrites the take switched to.
- **Stop sharing**, or opening another source, clears the take from the bench. It had stayed there, where an agent could still read and edit it. If the bench does not answer, the page keeps asking until it lets go. Closing the page does not clear it.
- **Stop sharing** works whichever version is on screen; it was greyed out on a version that is not a take. The take as loaded (**Hear it as loaded**) can no longer be shared, which could leave the page and the agent on different takes.
- In the workbench: a second press of Space while sounds load no longer cancels the first; a reload that fails puts the button back to Play and does not start the sound later; Play pressed during a reload plays the new score; and a map or chart still on its way is not drawn over a source opened since.
- The page says when the bench stops answering and when it is back, and when it is not known whether an edit landed. A stalled connection had been silent.

### Removed

- **Values hidden** (H in the studio, **Mark by ear** in the workbench), with the command `session.disclosure` and the bench's `/link/hidden`. It had to be kept by every surface, and it was a setting rather than a lock. Working by ear without the numbers may come back in another form. To pause an agent, stop sharing. Update the bench, the page and `sg` together: an older `sg mcp` will not join this bench.

## [0.5.0] - 2026-12-21

The Water Year Rings: a year drawn as rings, chords that the data picks, Trace from a measured value to its note, an edit log the engine replays to the same bytes, and a new starter pack, Salt Spring Island, fifty-four years of an island's climate and sea. Takes are still `sg-take/4`; 0.5 adds the optional `loop_span`, `loop_on` and `harmony.loop`, which 0.4.5 refuses. The page's panel for the edit log is 0.5.1.

**Listened to:** by the author, in the studio on a desktop: the Water Year Rings A and B takes for Granby and Okanagan, and the Salt Spring pack, from which he built his own take with five data-picked chord loops (a diminished chord among them, kept for its ambivalence), with the Tides take's guard switched on and off during the listen; and the clips for the release. Not listened to: the fixes from the pre-publication reviews (they change words, checks and the edit log, not the sound).

### Added

- A pack holds up to 16 sources (8 before), and a take up to 16 shapers, so the blank take spans them all; a pack of 9 or more opens in 0.5 and not in 0.4.5. The files opened together are held to 20 million values in all (`MAX_PACK_VALUES`, also in `sgu check`), beside the 5 million a file, so 16 files cannot take the page's memory past about 160 MB of values. `scripts/test_partial.py` opens 16 invented files, and refuses 17 and 16 of too many values, in words.
- The studio no longer needs its starter packs' data to be ready. A starter pack whose files do not load (a checkout whose built data is older than its catalogue) is passed over in words and the next is opened; with none, the page waits on Open your data. `scripts/test_partial.py` serves the page with those files refused.
- `scripts/check_pack.py <pack.sgpack.json>`: whether the studio will open a pack and play each of its takes, checked by the engine (every source added, every take set and its score built through `sg batch`, as Open your data does), each refusal named by its source or take. It also notes a variable with no values, or one whose values stop more than a year before its time axis ends, which would be heard as silence. Made after a pack written outside the studio opened in no version.
- The edit log, replayed (0.5 slice 0): a read-only `take.export` gives a take's edit log as a file (`sg-edit-log/1`): the take's name and id, a hash of the take as it was before the first edit (`t1:`, keys read in sorted order), the engine version and every entry whole, with who made it, what reverses it and which undo reversed which edit. `sg replay <batch.json> <log.json> <outdir>` replays it on the batch's take and writes the take and its score; the page's engine replays it too. A replay is all or none: the open take must be the log's base, each entry runs as the person or the agent who made it, and what reverses each must equal the file's; any difference puts the take back and names the entry. A take's log holds at most 2,000 edits; at the cap an edit is refused in words. No interface yet: the Edits panel and Replay in the page are a later slice. `scripts/test_replay.py` records edits through the studio's controls on every pack (20 kinds of edit, an agent's edit and its undo) and checks the replay against the recording, byte for byte in the page and with the CLI.
- The loop is kept in the take (`loop_span`, its first and last measure by step label, and `loop_on`), so a saved take, a pack and a draft on a phone open with the loop where it was left. Setting the loop is an edit, so it is undone like the play window and replays; it does not change the score. 0.4.5 refuses a take that has one.
- A chord loop picked by the data (`harmony.loop`, for Water Year Rings): each range of a step field, such as a river's phase, owns a loop of scale degrees, walked on a grid of measures from the table's first step; a new range starts its loop again, and a gap holds it. Kept with `changes`, which still picks the mode. An optional guard plays a diminished chord as the chord a third below, as the song does. In the page, Harmony's "Loop chords by a field" makes one from a step field (a bar field first, a loop for each of its codes); each loop's chords are typed as roman numerals against the key (on a scale that is not seven tones, numerals of its degrees) and echoed as chord names, with the chord length and the guard beside them. Making a loop over a hand progression is one edit, so Undo brings the progression back. The chord lane shows the chords the loop plays; with values hidden it says only "by data". 0.4.5 refuses a take that has one.
- Measured values beside played ones (D208): a track that reads a layer with transform steps now shows the field the layer is of, as measured, in its own units. The EDA heading names it and its steps ("of river.value through Fit"); a second stats line gives its lowest, median and highest; the chart's readout adds the measured value at each step; **Played | Measured** above the charts redraws them from the measured field (a way of looking, kept in this browser, never an edit); the Table gains a measured column per voice; and the readout over the lanes gives both ("0.15 · 1.62 m3/s"). Values hidden hides these numbers as it hides the rest.
- The Rings chart (0.5 R4): the Map tab's **Map | Rings** switch shows the take as rings, one a loaded layer (its voices as their median), then any field a track reads without a layer, then the chord loop's field. The water year runs clockwise from October at the top; a take of many years shows the year under the hand and redraws at each new year; labels that are not dates make the whole take one turn. A ring's height is its value against its own lowest and highest over the take; a ring on a made field is dashed. Beside it, the step, the water year and the chord playing, and a table of each ring's played and measured value. Left and Right on the chart move a step, Shift a measure, Home and End to the ends, and the live region says the step, the chord and the first rings' values. Under 600 px at most 8 rings are drawn and the rest are named "table only". Values hidden empties the table's numbers; the shapes stay, as in the lanes. Measured in headless Firefox at 2x with 18 rings: a frame 1.2 to 1.3 ms, a one-year rebuild 7 to 20 ms. No wasm.
- Trace (D211): the EDA's third view, beside Played and Measured, follows the step at the playhead from the measured value through the layer's steps, each bound channel (its domain, flip, curve, levels and range), the voices' spread and the chord, to the note the score plays, for up to four voices. It follows the playhead; values hidden empties it.
- Values hidden draws no data shape (D210): the lanes draw every note, drone and texture at one height, a chord lane placed by the data shows one block, and a pane not on screen keeps no numbers.
- Easier to read (D211): the top bar wraps instead of running off a 1440 px screen (the disabled Agent tab is gone until it works); a chord loop of more than 24 chords shows one block a run of one loop, named with its chords, and draws guide lines only there; the + on the chord lane is off when a loop or the data places the chords; one spelling of the twelve notes everywhere (B♭, not A#). The Guide opens the dock tab, pane or folded card a step points into, and the tutorials gain the chord loop, Measured, Trace and Rings; the getting-started guide gains a five-minute first visit and a table of the words the page uses.
- The data utility derives two more of the songs' fields: a lake's phase from its level (`lake_phase/1`: winter, filling, full, drawdown) and whether a dam's outflow is held flat (`held_flat/1`). The Water Year Rings fields for WY2024 (Granby's river phase, Okanagan's lake phase and held outflow) are in `web/data/rings/` with their recipes, each derived on the water year's own window, and each agrees with its song on all 122 bars.
- From the author's use and Neon's audit (D224, D225): **Undo** says which edit it undid, and **Redo** is new (Ctrl+Z, Ctrl+Shift+Z or Ctrl+Y; a new edit empties Redo; a phone has Undo only). **Fit tracks** (F) slims the lanes and puts the side panels and bottom pane away, a way of looking kept in this browser; the selected track keeps its full lane and gets a lit edge and a halo. One line under the selected track's name says what drives it ("pitch: flow; loudness: flow"), every track's with Explain. Explain's words sit under the ruler in the page's flow instead of over it. The lane area's heading "Lay-down" is now **Tracks** ("Layers" already names the layer list). The Scenes row shows once a scene exists, and the loop's controls once the loop is on or a loop card or scene is kept. Rings past the sixth give a colour already used a lighter, then a darker shade. Trace's columns keep fixed widths as the playhead moves. Loop chords on a scale that is not seven tones show as numerals too (they turned into degree numbers after an edit). On a phone the fourth panel is **Sources**: the pack menu (open, save, import) moves there from the header, beside the take file and the source files.
- Chords picked by the data, made in the studio (D223): the chord loop's **Split** picks how a field's values are divided among the loops: **Auto** (a loop for each code, else two at the median of the played steps), **3, 4 or 5 shares** (each loop about as often as the others) or **By usual** (below, about and above usual, at 85 and 115 % of usual or the quarters of a rank), listed for every field and refused in words where the field is neither. A split that would leave a loop with no played step is refused and names the loop; a loop the take never reaches is named under the loops. A field read at several sites can now drive a loop: picking it adds the sites' median (or mean, under **Across sites**) to the take as a derived field and loops by it, in one edit. One line in Harmony and the chord lane's title say which choices are the data's and which are yours ("The data picks which loop plays (chord, by code); the loops' chords are yours"). `scripts/test_chords.py` (96 checks, in `check.sh`) plants the faults: an empty loop, several sites refused until reduced, equal shares within 10 points of equal, By usual on a plain field. Built by Gemini 4 Neon in a sandbox copy and checked and merged by Claude. Not listened to.
- **Salt Spring Island**, a new starter pack (D222): fifty-four years a month a step, 1973 to 2026, from ten sources: the island's ECCC climate stations, sea temperature and salinity at Race Rocks (DFO), sea level at Victoria Harbour (PSMSL), a BC observation well, ERA5 and ERA5-Land via Open-Meteo, a grower's calendar derived from them, the Pacific and global indices (NOAA GML, CPC and NCEI, NASA GISS), and day length and the lunar cycle computed. Three takes: **The Island Year** (folk), **The Island Year, rising** (the author's take in progress, 15 tracks) and **Tides and Currents** (ambient). The sources are in `data/saltspring/` as built; the songs' fields (season, chord, wet and storm months, tide wash) were derived outside this repo and say so in each variable's `made` and `method`. Every source's publisher, licence and address is in its file, the pack's credits and `source_links.json`. Not listened to by the builder; the author has played the pack on the bench.
- **Water Year Rings, A and B** (0.5 R5): Granby and Okanagan WY2024 each gain a pair of takes for listening. A loops the song's chords by the river's or the lake's phase (the phase fields from `web/data/rings/`), B is the same take with one chord. Both are fixed in Mixolydian, the mode each song spends most of its year in, with the guard on; a drone plays each chord's bass in A and holds the root in B, so the loop is the pair's only difference. Listened to by the author.
- Tests: `test_studio.py` picks the first layer a track reads (a take may lead with a chord loop's field), a seven-tone mode for a take whose chords loop, and spreads a track already fixed off centre before testing Fixed pan; `test_workbench_page.py` halves a track's level from its own, not from 1; `web_inputs.py` does not copy a source onto itself.
- Fixes from an independent review of the day's changes: Redo is kept per opened pack and emptied by a loop edit, an agent's edit or a replayed log; Undo and Redo no longer stack "Redone:"; a redone loop or play-window edit reaches the player; Ctrl+Z waits while a popover is open; Fit tracks and the wide dock exclude each other (together they hid every column); Play all stays in view on a take with a play window; a drone's drives line names the field it reads; Fit tracks hides with the lanes on a phone's other Tracks views; the Salt Spring pack takes are named as their plans.

### Fixed

- From two pre-publication reviews: a hand-made edit log is refused in words, at its entry, when its numbers run out of range or it has no entries (it could panic or wrap); with **Values hidden** the Rings readout and its spoken line no longer name the loop the data picked; Undo names a loop edit by what changed; keyboard focus follows a track renamed by a change of voice; an agent's relayed edit and a replayed log reach the player as an edit does; a page that fails to rebuild after an agent's edit says so. Licence rows and attribution for every Salt Spring source and the Rings fields.

## [0.4.5] - 2026-12-18

The whole mix: a filter and a space over everything that plays, scenes that mute tracks over a span of the timeline, chords that move the short way, a statistic over a window of days, and an import that shows the table first and keeps it for a later recode. Takes are still `sg-take/4`; a 0.4.3 take keeps its bytes.

**Listened to:** untested by its builder. The author's recent takes were made on earlier versions, so none of the features below has been heard yet; each line says "Not listened to". The six A/B pairs of the design (filter glide, resonance, the filter's floor, the space's tail, chords by root or the short way, notes over a scene's wrap) keep their defaults, and a phone has not yet tried the space's tail.

### Added

- The whole mix, engine (0.4.5 M1): a take's optional `mix` (`filter`, a fader 0 dark to 1 open, and `resonance`), and the score's optional `mix.filter` line, one point at each played step whose value changes; a gap writes no point, so the player holds. Takes stay `sg-take/4` and scores `sg-score/5` (Ruling D176); a take without a mix keeps its bytes. Data only leaves a drawn filter out; engine A refuses a score with a mix (a filter or a space), in words that say so. Not listened to.
- How the chords move (0.4.5 V1): a take's optional `harmony.lead`, `"root"` (the default, left out) or `"nearest"`. The short way places each chord block's root in the octave nearest the last block's (down, up or not at all), chained over the played steps, so the first block heard keeps its true root, and the data's pitches move less at a change of chord (at most six semitones while the last placed root lies within 18 semitones of the new one); degree 0 stays the root and each block keeps its tones. Series, pattern and events notes only: the bass, following drones, kernels, the opening and ending and a region's own key keep the true root. Harmony's chord card asks "Chords move": by root, or the short way. A fixture take on Granby and the snow (`take_fused_mix`) carries it and the whole-mix filter, so the page is checked against the CLI on both. Not listened to.
- Space, amount and density (0.4.5 P1): a take's optional `mix.space`, a fader or `{"density": {"flip", "range", "smooth_steps"}}`, the take's own notes and hits counted at each played step as a share of the busiest, flipped so a quiet step gets more room, smoothed and placed in a range; `mix.filter` is now optional beside it. The score's optional `mix.space` points; the page scales the reverb's return from 0.3 to 1.6 times the render spec's wet gain along them, in live play, the offline render and each 8 s part of the WAV; the level is measured at the spec's own gain (D182). A **Space** fader in the Whole mix card, with "Follows how busy the take is"; a density written without its `range` shows the default, 0 to 1. `take_fused_mix` carries a density space. Not listened to.
- Scenes, engine (0.4.5 S1): a take's optional `scenes`, up to 16 spans `{id, name, mute, from, to}` by step label that may not overlap. Inside a span the scene's mute list replaces the strips' mutes; outside every span the strips hold; solo stays on top. Compiled into the one score (D180): an event that starts where its track is muted is left out, a note or drone that rings on into such a span ends at its edge, and the space's density is counted after the scenes (D181). A take without scenes keeps its bytes; Data only leaves scenes out. `take_fused_mix` carries two scenes. Not listened to.
- Scenes, studio (0.4.5 S2): **Save mutes as scene** under the loop cards keeps the tracks muted now as a scene over the loop's span; each scene's card renames it, moves it to the loop's span or removes it, and says its span and how many tracks it mutes; a band with its name sits above the lanes over its span, and the live region names a scene as play enters it: at the next step, a loop's wrap, a seek or the start of play (a scene the play window cuts counts from the window's edge). A track removed with its layer or the drone bed leaves every scene. Not listened to.
- A statistic over a window of days (0.4.5 W1): a year bucket's optional `around: {month, day, days}`; only values within `days` (0 to 183) of that day in each year enter the statistic, `min_count` and `<id>_n` work as before (a thin window is a rest), and the labels are the year's. Refused for other buckets, for 29 February, and where the window crosses the year's start. A take without it keeps its bytes. The Sources tab, on a clock by spring year, reads a source **Around a day** beside the whole year: Month, Day, Give or take (0, 7, 14 or 30 days) and At least (any value, half the days, every day).
- Import, read first (0.4.5 R1): the first rows are a grid whose column headers hold each role menu (a native select), the reader's guess ("read as a value") and the counts; with values hidden the grid shows headers, roles and counts and no cell's text. Accept needs a time column and its form, one value or category column, the decimal mark when the file cannot settle it, and a combine where rows share a time; what a larger number means, units and the statistic start as "not said" and no longer block. Import answers gain an optional `values[].other_texts: "gap"` (left out, an unnamed text refuses the table as before, so `sgu` and old answers give the same bytes): every text not named is a gap, and the variable records `texts_as_gaps`, shown on the source's card ("Ice: 428 cells, kept as gaps"). The page sends it by default (Other texts are gaps). With values hidden and that box cleared, Accept asks to show the values first, since the texts cannot be named and the engine's refusal would quote them. A menu or box that redraws the pane keeps the focus. `field.describe` says "not said which way is up" for a listed field whose source gives no direction (not for labels, counts or changes), and the EDA heading and Explain carry it; nothing is flipped for it.
- "Not said", scoped (0.4.5, D187): the EDA heading and Explain say "not said which way is up" only for a source of your own (opened or imported); a starter pack's field says it only in its describe list (`field.describe`), so the starter packs do not read "not said" at the top. The roll's and the WAV's credits list names, licences and made parts, no direction words, so they are unchanged.
- The pack keeps the table (0.4.5 R2): a pack of your own gains an optional `tables` beside `imports`, each `{id, name, text}`: the table `imports[k]` answered, by the id of the source it made, kept as read. The 80 MB limit stays, per table as per source. A pack saved and opened again gives the same text, byte for byte; a pack without `tables` (0.4.3) opens as before, and its imported source's card in Sources says "This source cannot be recoded: its table was not kept." A table that is not `{id, name, text}`, names no source of the pack, or names a source another table names, is refused in words. The pack is about twice the size with its tables; it stays private.
- About and recode (0.4.5 R3a): each imported source whose table the pack kept has an **About and recode** card in Sources. It edits what each value says of itself (units, what a larger number means, the statistic) in the import's answers and converts the kept table again (`table.source`); values do not change. The source keeps its id (the path a reopened pack uses), so every take still finds it; its meaning hash changes, and the card says so before it applies ("This changes what the source says of itself. Takes saved on it are stamped again when you save."). Atomic: the new source and every take open in the session are built in a scratch session first, and the new source's time axis, sites and every array must equal the old one's, bit for bit (a pack edited by hand can pair a table with other answers); a refusal leaves the old source and says why. A value whose rows were combined shows its statistic in words, not as a choice (another would be refused), and a count of rows its units and direction too; a recode leaves them out. The session's takes lose the old stamp and are stamped again at Save pack; a take saved before the recode is refused in words until it is saved again. The card shows the answers as JSON, the recipe for `sgu`; with values hidden it shows no text of the table and no recipe. Recoding values (texts, combine, a count from a start; R3b) is cut to a later release (D188).
- Space, the tail (0.4.5 P2): the space now also shares the reverb's return between the hall and a short copy of it with equal power, alongside the amount (P1): at 0 the short copy alone, at 1 the hall. The page makes the copy at load from the same response (its first 1.2 s under an exponential window falling 60 dB), raised to the hall's energy below 500 Hz so the amount stays as designed. A second convolver plays it, made only when the score has a space line and let go when a take without one starts or the pack closes, so a take without one costs nothing more and keeps its sound. An edit that gives a playing take its first space line glides the return from the spec's gain at the cut, and the copy's gain is held finite (at most 8; a response silent below 500 Hz gets 1). No new asset, no render-spec key. Not listened to; a phone is not yet tried (spec section 7).
- The whole mix, page (0.4.5 M2): a low-pass before the compressor in the whole-mix stage (`web/mix.js`), 200 Hz at 0 to open at 1 in equal octaves, resonance up to a 9 dB peak. The player schedules the line with each look-ahead window, gliding to each point over the step before it, and moves to the new line over 40 ms at a loop's wrap or an edit; at a stop the filter opens and the space goes back to the spec's gain over 40 ms, so a level auditioned while stopped, or in another take, passes a plain stage; the WAV and the offline render run the whole line; the level is measured with the filter open (D182). A **Whole mix** card at the foot of Transform holds the filter (follows a field, or drawn). Not listened to.

## [0.4.3] - 2026-12-15

Techno and rock voices, two sampled guitars, and a studio dock that stays where you are working. Takes are still `sg-take/4`.

**Listened to:** by the author: the five drawn voices and both guitars on a listening page, then all of them in the studio. Not listened to: the `sgu derive` change (data only).

### Added

- Five drawn synth voices for techno and rock, each our own code after a standard voice named in its hint: **Hoover** (detuned saws that swoop up onto the note, with a quieter octave below), **Chord stab** (the note, its fifth and octave through a filter that snaps shut; no third, so it sits under any chord), **Reese bass** (two saws a few hertz apart over a sine), **Overdrive guitar** (a power chord on two plucked strings through overdrive and a speaker cabinet; the drive comes before the level, so a louder note is louder, not dirtier) and **Rock organ** (drawbars 8', 4', 2 2/3' and 2', a percussive second harmonic, a key click and a rotating-speaker shimmer). Measured at middle C within 1 dB of the deck (the stab, a struck voice, 2.7 dB under, as the marimba and electric piano sit).
- A sampled **Hollowbody guitar**: a green Gretsch Anniversary played clean, from Karoryfer Samples' Black And Green Guitars (CC0 1.0), every third note from E2 to D♭6. Its files are named an octave above the pitch they sound (the library's own map says so), and the sound check confirms each note at its pitch. Take the library from its release zip: a copy from GitHub's "Code" button has its WAVs damaged by line-ending conversion, as the library's readme warns.
- A sampled **Acoustic guitar**: Karoryfer Samples' Shinyguitar (an archtop played and mapped by D. Smolken, CC0 1.0) through its microphone, every note it has, 17 from D♭2 to C6, most a minor third apart.

### Fixed

- The studio's dock no longer jumps after a choice. Choosing a series in a card low in the Sound tab (Loudness, Brightness) moved the dock up by 470 to 1,800 pixels, so the card being worked in left the screen: focus went back to a control found by its label, and the same series labels sit in the Pitch card above, so the dock scrolled to Pitch's copy. Focus now returns to the control in the same card, without scrolling. Choosing a voice also returns focus to the track's voice button (it was lost).
- `sgu derive` (`river_phase/1`): a day beside a gap whose share of the peak is 0.1 or under is now low, not a gap. Its phase never needed the missing slope (rising needs a share over 0.1, recession over 0.15), so the rule now does what it says: only a day whose phase needs a missing value is a gap. The invented fixture gains two low days and two low bars.

## [0.4.2] - 2026-12-15

More voices and a louder kick. Takes are still `sg-take/4`; a drum row's level now reaches +12 dB.

**Listened to:** by the author: the six new voices and the kick in both kits, before and after, on a listening page. The kick is better. Not listened to: the choir's change for low notes (measured within 2 dB of the deck from A1 to C5), and the `sgu` changes (data only).

### Added

- Six synth voices, each after a standard voice in another open-source deck and written as our own code: Supersaw (Sonic Pi, Strudel), Acid bass (Sonic Pi's tb303, Tone.js's MonoSynth), Chip lead (Sonic Pi's chiplead), FM bass (Tone.js's FMSynth), Choir (Strudel's vowel filter) and Kalimba (Sonic Pi). Each is levelled to the deck at middle C. The choir's vowel follows the note a third of the way and its level rises as the note falls, to +6 dB at most: measured within 2 dB of the deck from A1 to C5.

### Changed

- The kick is louder again in both kits: the drawn kick has more drive and a short knock an octave up, about 3 dB over the snare on a small speaker; the sampled kick is 3 dB up.
- A drum row's level reaches +12 dB (it stopped at +6), and an accented hit is held to +12 dB.
- `sgu sun` computes the sun's position once a time step, not once a site and step.
- `scripts/check.sh release` pins Playwright for its accessibility step (`SG_PLAYWRIGHT` names another version).

### Fixed

- `sgu sun` refuses an unknown flag or a flag without its value; it ignored them.

## [0.4.1] - 2026-12-15

Weave any source into any take in the browser, and fixes. Takes are still `sg-take/4`.

**Listened to:** by the author, on a phone with earbuds and in a car: the Midway take with Summerland precipitation (a sum) and a median temperature woven in, and the kick in both kits after its change (still too quiet: more in the next build). Not listened to: `sgu sun` and `sgu derive` (data only, no sound).

### Added

- **Weave any daily source into a take that steps by month, week or year.** The Sources tab reads the source over the take's own periods, from and to, with a statistic you pick for each step (mean, sum, lowest, highest, median or last). A total such as rain, snowfall or a count of readings starts as a sum, a daily low or high as the lowest or highest, and the rest as a mean; a sum over a period with too few values is a rest. The other statistics use whatever values a period has, so a period at the edge of a record stands for part of it; the tab says so. Any source in the Sources file now weaves into the Midway take, and the three Midway sources weave into the daily takes wherever their records reach the take's year. The engine is unchanged: it already joins sources that share a take's periods.
- **Weave a daily source into a take that steps by spring year** (the snow-course takes). The Sources tab reads the source over each water year, October to September, named by the spring it ends in, with the statistic you pick. The engine now joins a shaper that steps by the same kind of period as the clock (years, months or days) by its labels, over any span: a clock step the shaper does not reach is a rest. A shaper that shares no step with the clock is refused in words. The take format is unchanged.
- A Midway starter pack: one place on the Kettle River across the border, with the river near Ferry, Washington (USGS 12401500, daily flow), the Midway climate station (ECCC 1135126, daily weather to June 2023) and observation well OW444 (BC, depth to water), April 2018 to October 2026. It opens on a take the project's author composed on these files, unchanged but for its title and its source names: the scores built from the take as composed and as shipped have the same notes. The three source files were converted outside this repository; their values are kept as the take used them, and only their ids, descriptions and the climate file's licence lines were rewritten (the climate data are under the ECCC Data Services End-use Licence 2.1.1, not the Open Government Licence – Canada). A short tutorial, rows in `DATA-LICENSES.md` and `web/data/source_links.json`, and the three sources in the Sources file. `scripts/web_inputs.py` now copies an `sg-source-json/2` source into `web/data/` as it did a `/1`, `scripts/build_sources.py` reads `/2` files whose places have a lat and lon, and the workbench page opens a catalogue entry whose sources are `/2` (a file opened from disk there must still be `/1`).
- **Components in the data utility** (`sgu reduce` with a `components` block): many series become a few voices. `sgu` prepares the anomalies: a log if asked; days, weeks or months; a climatology over a named base period of at least 10 years; one of three scales (covariance, correlation, or correlation by time of year); cos-latitude weights for grid cells. The fitter, `utility/fit/sgu_fit.py` (Python and numpy), then finds the weights:
  - **principal components**, each with its share of the variance and two intervals: North's rule at 95%, with an effective sample size from the lag-1 autocorrelation, and a bootstrap that resamples whole years. A component is marked "not separated" from its neighbour when the intervals meet, or when the two patterns trade places across the bootstrap. Its sign follows an anchor you name (a series, a place, or a half of the domain), or the mean of all the series; otherwise the words say the sign is arbitrary.
  - **k-medoids groups** on correlation. Each group is the mean of its members and is named by a real series at its centre.

  `sgu` applies the weights to every step, so a pattern fitted on the base period is applied to later years without changing. Each score is then summarised by the recipe's step and statistics, so the spread within a month becomes a field of its own. A fitted weights file can be named instead, and it is refused if it was fitted on other series or on data prepared another way. Every field carries its method, share, separation and sign in words. Nothing is filled: a step where a weighted series is missing has no score, a series with too little of the base period is dropped and named, and a fit with too few complete steps is refused, naming the series that cost the most. The grid case reads in time chunks: 30 years of hourly values over 100 by 100 cells (10.5 GB, invented) reduce to six weekly components in under 7 minutes, at a peak of 1.3 GB.
- `sgu derive`: a river-phase field from daily discharge (dormant, rising, peak, recession, low), by the Water Year Rings song's own rule, as ordinal codes with labels for each day and each 3-day bar, marked derived with the rule stated. A gap stays a gap. On Granby WY2024 (08NN002) it equals the song's phase day by day.
- `sgu sun`: a computed source, the sun's altitude by site and time step, and day length by site and day (`--daylength`), labelled computed and not observed, with the method named (NOAA's low-precision solar position, no new crate). Checked against the Meridian song's `solar.py` (sunrise and sunset within 2 minutes at 13 latitudes on 4 dates, 75 degrees at the equinoxes within 3.5) and against the existing day-length source.
- **`sgu pack`**: source files become one `sg-pack/1` file that the studio's Open your data opens on its own. Each source is named as the page names it, so a take made on the pack keeps binding.

### Changed

- **Pace is in every pack's tutorial.** A step points at the Pace card at the foot of Transform and says what it does; its Try it draws a pace on the pack's own steps (slow, then fast, then back to the calendar), and Undo takes it back. The forecast pack, whose steps are timestamps, has the words alone.
- **The kick is louder in both kits.** At its loudest and soloed, it sounded far under the other drums and most instruments. Both kits set each drum's level by RMS, which counts the kick's low end, and a phone, earbuds or a car door barely play that: above 120 Hz, the drawn kick sat 5 dB under the snare and the sampled kick 3.6 dB under. The drawn kick is now driven for harmonics, has a short beater click, and is 3 dB up. The sampled kick is 3 dB up (`scripts/prepare_web_assets.py`, and the kit's gains in `web/samples/manifest.json`).

### Fixed

- **The Guide says where Try it works.** On a take other than the tutorial's (a draft, say), a step's Try it was hidden without a word; the step now names the take it works on. The studio test opens a pack on a draft the way a pack switch leaves one, and checks the line.
- The WAV check compares 8-second windows where the WAV or the page averages above -60 dBFS, names its worst window, and fails when no window was compared. Midway's breathing bed had failed it by 0.17 dB in a near-silent window, where 16-bit rounding alone moves the level; over its sounding windows the WAV and the page differ by 0.00001 dB.
- The demo deck's front page allows its one style block by hash instead of `'unsafe-inline'`, and a roll's stamp no longer names a commit of the working repository (no reader could find it). `scripts/build_deck.py` runs from `main()`.
- From the 0.4.1 review: the Sources tab's choice rows (Month, Day, Each step's value) are no longer labels, so a click on the caption does not press the first choice; a take whose clock has no `from` or `to` still lists its stations; `build_deck.py` checks every song before it writes, cleans up its work folder on any failure, and refuses a page whose CSP still allows `'unsafe-inline'`. In `sgu`: a day near a pole whose sun is down at noon but up at a solar midnight is timed, not called polar night; day length names its -0.833 degree horizon; `sgu sun --daylength --json` prints one JSON document; a recipe's input is named by its file name on any system; `sgu derive` states its bar length and least run, and refuses an output path with no file name; a site's default name says N, S, E or W.
- `scripts/test_studio.py`: closures in loops bind their variables, a take's other variables are counted only from JSON sources, sources are read in a fixed order, and a multi-voice track without a register is reported as not applicable instead of passing silently.
- When a source cannot be woven into the open take, the Sources tab no longer ends on a panel with one line in it (at the foot of the page on a phone): the panel folds away, and the reason goes to the status bar and the Log, once per source and take.

Fixes to components before their first release, from a review of the utility:

- **The 10-year base period holds for the data.** The base period's steps are counted from the calendar, not from the record, so a record that starts late is judged against the whole base period. A series kept must have values across at least 10 years of it, give or take one fit step at either end; one that does not is refused by name, with its dates.
- **A weights file is checked before it is applied:** its method, its number of components, each component's name and each group's medoid. A bad name or medoid was a crash or a group named after the wrong series. The method words now say "weights from" the file instead of describing a fit that did not run.
- **Score units:** on the covariance scale (the default for grid cells) a score carries the input's units, `log of` them after the log transform; only the correlation scales are unitless.
- **No anomalies left behind:** with `fitted` they are not written unless `keep_anomalies` asks; a refused run removes them; a grid's licence and credit are checked before any work, and a source file's before the fit.
- **The fitter:** a group of one has a silhouette of 0 (Rousseeuw's definition), not 1; a series that never changes is refused by name instead of writing `NaN`; a bootstrap that did not run is recorded as 0 draws with the reason; the words say whether the bracket is the 90% bootstrap or the 95% North interval; too few steps is refused below 30, and below three per series for sites (for cells, 30 steps alone); a malformed place anchor is refused in words, and the nearest series to a place is found on the sphere; North's interval stays within 0 to 1.
- **Recipes:** an even `window_days` is refused (a centred window has an odd number of days); a region of 360 degrees is every longitude, not one meridian; k-medoids refuses `anchor` and `boot`, which it never used, a `keep` of 1, and more than 2000 series.
- **The day of the year** counts a 365-day year, so after 28 February in a leap year a day is compared with the same date in other years, not the day before.
- **Words:** "anomalies of daily means of logs" (the log is taken before the mean). Weights files fitted before this change are refused as prepared another way: fit them again.
- `sgu` looks for the fitter beside its own executable before the folder it was built in, and passes a place anchor as one argument. The README states the Rust, Python and numpy versions needed.

## [0.4.0] - 2026-12-15

The 0.4 release: arrangement. Takes are `sg-take/4` (a 0.2 or 0.3 take opens unchanged): faders, gates and pace that follow a field or a drawn line, opening and ending, loop cards, a bass apart from the chord, Data only, and voices under the roll.

### Added

- Voices under the roll's chart (`web/voices.js`): one lane a voice, each note that sounds after the faders and gates, made parts and faded notes dashed, an empty lane says why, and a table of the voices for a screen reader.
- Folds in the studio: Catalogue, Layers and every card in the styling dock fold to a headline bar coloured by family (blue what plays, amber when, green each note's tone, rose over the take, violet space), showing its choices while folded; Alt+click opens one card alone, Shift+click opens or folds every card; what is open is kept in this browser. Expand (D) is now a console: the dock across the studio, a column per family, every card open; Escape or D returns. The track's brightness fader is named Brightness over the take, apart from each note's Brightness (it was a second card called Brightness; the two multiply). Words that explain rather than act on (each source's provenance and licence line, the levels legend, the drums intro, the map's ordering note and caption, and others) show with Explain (E); credits stay in the Composer, the roll and the WAV. A choice that waits on another shows a short mark; pressed, its reason goes to the Log. On a phone, one card is open at a time in each panel: opening one folds the other and brings it to the top, under the dock's tabs, which now stay put with nothing showing above them.
- More fields to bind a fade, a gate or a pace to, in the Okanagan and Granby packs: snow on the plateau from the BC snow pillows (measured, with values not yet approved flagged), snow depth at each pillow's ERA5-Land cell (modelled), depth to water at observation wells along the valley and at Grand Forks, and MODIS productivity at three plateau pillows and Grano Creek (satellite-modelled; each 8-day total held on its own days). `scripts/covariates_to_source.py` writes each over any window and reads every value back against the values read from its raw files; `scripts/fetch_covariates.py` fetches those raw files from the public services; `scripts/test_covariates.py` checks it on invented files. Licences in `DATA-LICENSES.md`.
- Each voice of a spread rhythm can have its own turn, by its site (`rotate_by`; Fan and Turn each in the studio), and its number of hits can be read at every slot (`hits_read`).
- Scatter and Lean (`jitter`): a track's notes or drum hits moved a little off the grid, by a fixed amount or by a layer.
- A time-stamped take may have 8,192 steps (2,000 before). A take of more than 100,000 notes and hits is refused in words.
- A blank take from a source has the same limit as a take, 8,192 steps from one constant (2,000 before): a source of weekly values over 48 years opens by week (2,496 steps), not by month, and a daily source of 2,001 to 8,192 days opens by day, not by week.
- The level of a take over 240 seconds is measured from a sample of it, the loudest-looking stretches and others spread through it, not by rendering the whole take: within 1 dB of the full measure on long takes, in about 2 seconds. A take of 240 seconds or less is measured whole, as before.
- Faders over the take: a track's fade and brightness, and the take's pace, each bound to a field through the mapping card or drawn as points. A gate opens a bound fade above one level of its field and shuts it below another, and can ramp in. A pace is held through a measure; a pace bound to a field with a gap is refused in words.
- A step label that names two steps is refused wherever a take uses it (a region, the play window, a chord block).
- A bass apart from the chord (`bass_offset` on a chord block or mode; a drone with `bass`), loop cards (`loops`), an octave over a region, and events placed together or in order within a step.
- Made data (`source.make`): a series made by hand (typed points, eased between) or by one of the Brewer's seeded models (uniform, normal, skewed, bimodal, random walk, seasonal, trend, spikes), held as a source of its own on another source's time axis and marked made. The same seed gives the same values; no data source is changed.
- Data only: `take.made` lists every made part of a take (drawn faders and pace, faders bound to made series, made series and what reads them), and `score.build` with `plain` leaves them all out.
- Jitter is refused, in words naming the step, where its spread (and lean) reaches half the step it falls in, a step a pace may have shortened, so a note cannot land in the next step. The 48-year Thinning Line take builds all 30,995 of its notes on the timeline.
- The keys list is reachable by keyboard when it scrolls.
- Loop cards: Save as card keeps the loop's span in the take (at most 32); a card loops its span, or while a loop plays is queued to follow it (shown dashed); a card outside the take's window says why it cannot play.
- A region can move its notes by whole octaves (Octave in this region, up or down two); refused on a carried track, with the reason.
- A Brightness card on each track (Sound) opens and closes its tone over the take: follow a field, draw it, or Same as the fade, so louder is brighter.
- The bass apart from the chord: a chord block's bass can sit on another degree of the key (Chord bass, named as a slash chord), and a drone can move with the chord or play the bass (Sound, Moves with; refused, with the reason, on a take with no chords). No data pitch moves.
- Opening and ending (Transform): a made opening holds the first chord with no pulse and no bass, and the data starts that much later; a made ending slows the last measures to twice their length and holds the last chord while the tail rings. Data only leaves both out, and the Data only button names every made part before Play too. Take format: `opening`, `ending` (`{seconds, chord?}`), approved with `sg-take/4`.
- A fade that follows a field starts on the field's middle 90% (5th to 95th percentile), from 0.15 to 1.6, so the season fills the fade (it was faint over the field's extremes in the early listen).
- In the studio: a Fade card on each track (Sound) follows a field through the mapping card, with a gate that opens above one level and shuts below another and ramps in, or is drawn: a point list for the keyboard, and Draw on the lane. A Pace card (Harmony) draws or binds the take's pace and shows a pace line against the calendar's, with words at each change, spoken once while playing. Regions, chord blocks and their guides are placed by sounding time.
- A Data only button (key O) plays the take without its made parts, and says which they are. The WAV's comment and the roll name each made part.
- A field of one voice (one site, such as day length) can be read wherever one value per step is needed, so a fade or pace can follow it.
- `field.describe`: one engine call says what a field means (its units, what a larger number means, how it was made and its statistic). The studio's axes and words now ask it instead of working it out in the page.
- A loop queue in the player (`web/loop_queue.js`): a loop picked while another plays starts at that loop's end, to the sample. A pick in the last 0.3 s, after the wrap is scheduled, starts one loop later, and the page says so; a loop under 0.3 s cannot be queued, and the page says why. One loop is queued at a time: a new pick replaces it, and setting the loop again empties it. The loop cards queue one, and so does the studio's test hook (`queueLoop`, `loopQueue`).

### Changed

- Pace and Opening and ending sit at the foot of the Transform section (1), not Harmony (3): they shape the whole take, beside the transforms. In the console they get their own column, Pace and ends.
- The studio's script (`web/studio.js`, about 3,360 lines) is split into ES modules (`web/studio_*.js`) by its sections, none over 800 lines; `studio.js` stays the entry point. The page's module-level state is one object, `S`, in `studio_state.js`. No change in behaviour.
- The take format is `sg-take/4`. A `sg-take/2` or `sg-take/3` take opens unchanged; 0.3 refuses a `sg-take/4` take in words.
- A lane draws its notes as one shape, so a long take redraws faster. A bar's words no longer copy the score.
- Page cost on a long take (`docs/dev/page-cost-profile.md`): an edit on a 6,144-step, 30,995-note take reaches the screen in about 230 ms in headless Firefox, from about 850 ms. An edit to a track no longer reads every field again; an edit draws only the shown bottom pane (a hidden one is drawn when shown); drones and textures draw one path a lane; the preset thumbnails are worked out once a layer's row and no longer take time that grows with the square of the steps. The level is measured on Play and on export only, not after every edit, so a take made louder while playing is levelled at the next Play. The draw loop sleeps while stopped. The studio's test hooks `cost` and `drawing` read these; `scripts/test_cost.py` (full tier) checks them on an invented long take.

### Fixed

- Samples decode at most four at a time, and one that fails waits a quarter second before its second try: Firefox on Android refused good files as "invalid content" when the whole set decoded at once.
- The roll's own test reads each chart's last drawn row, and a chart with a single date reads the time scale of the chart before it.
- Data only plays the notes of the take without its made parts. The transport held the take's own score, so with a pace in the take it could start notes from the wrong one; it now holds the Data only score while Data only is on. Data only and Before are one at a time.
- Data only is refused in words when the take's harmony follows a made series (it failed to build).
- Plays as Drone clears a track's timing (jitter) in the same edit; it was refused.
- A chord split, and Use my own progression, keep a block's bass. Use my own progression keeps a mode's root more than 11 steps away as the same note an octave nearer, with its bass where it was, and refuses past 64 changes instead of cutting them.
- An agent joined through the bench cannot change a track's timing, a voice's own turn or where a spread reads its hits; these 0.4 parts stay closed to an agent with the others.
- A seasonal made series counts a year in its time axis's own units (days, hours, minutes or seconds), and is refused on a time axis with a value that is not a number.
- An ending inside a measure slows at least four played steps.
- A region's octave on a note held at the edge of the pitch range says so (it said the octave moved the note out of range).
- A field's units follow every step of a layer ("change, m" after a smoothing too).
- The Sources tab counts a flag variable's unlabelled days (null or code 0) as gaps, colours a code with no label grey, shows at most six labels in its key with the rest counted, and says why a recipe has no read days to add to instead of failing.
- A pack is not saved, or kept in the browser, when a take cannot be read: the take is named. A failure to keep the copy in the browser is said.
- The Map tab's scale bar is true on the ground in Web Mercator, and shows a round length at any extent.
- A pace read from a field shows no dated changes while values are hidden. A take paced the same throughout says its pace.
- Long series no longer overflow the call stack in the lanes, the Map tab, the transform chart and the import pane.
- A sample that will not decode is fetched again past the browser's cache, and if it still fails the message names the file and the sample rate. A failed load closes its audio context, and Play resumes the context within the click.
- `sgu reduce` refuses an output path that starts from the root on Windows too.
- `scripts/check.sh` fails when it reads no pack from the catalogue (every studio test was skipped). `scripts/golden_takes.py` fails when a reference take is not scored and when two saved takes would share a name.
- `scripts/covariates_to_source.py` stops a December composite at 31 December even when the next January composite is missing, and refuses ERA5-Land days and depths that do not pair.
- Save pack… is in the Pack menu, beside Open your data…, whenever a pack of your own is open. It was in the Steps box, which hides for a take with no stepped shaper.
- A pack file whose takes hold a null take is refused in words that name the take's place (it gave a raw error).
- A draft opened from the Take menu is saved into the pack. It was left out, so a pack saved after a reload lost the edits in its newest draft.
- A pack is recognised by its parsed `schema` (`sg-pack/1`), wherever the key falls in the file; it was looked for in the first 400 characters only. The 80 MB limit holds for each source file in a pack, as for a single file; it counted the whole pack.
- A median of an even count is the mean of the two middle values: the spacing `take.blank` reports (and the steps it offers from it), and in the page the EDA median row and stats, the histogram's median rule and the preset thumbnails. They took the upper middle value. No golden score changed.
- A shaper whose fields have different statistics names each field's own in its words ("the month's mean of level and sum of rain"); it named the first field's for all. Fields that share a statistic read as before. `sgu reduce` names a grid's real spacing in a made field's method ("7-day values"); it said daily for any spacing of a day or more.
- `scripts/table_to_source.py` refuses a bad date and a row with more or fewer cells than the header in words, with the line in the file (a raw traceback before; a long row lost its extra cell in silence).

## [0.3.0] - 2026-12-03

The 0.3 release: your own data. Takes are `sg-take/3` (a 0.2 take opens unchanged); source files `sg-source-json/2`; packs of your own `sg-pack/1`.

### Added

- **Open your data:** one or more source files from this machine become a private pack. Nothing is sent. Their ids start `own.` with a hash of the file, so an opened source never shows a starter pack's licence or touches its drafts; its credit, licence and address come from its own file. It opens on the engine's blank take (`take.blank`): every field ready, no song assumed. A file the engine refuses leaves the open pack as it was, in words. A file with more than 16 fields or places opens as several groups.
- **Import a table:** a pane with the table as read beside its questions. The engine converts the answers (`table.source`, the same as `sgu import`). It asks only what the file cannot settle, and Accept lists what is still open:
  - the decimal mark, and whether a comma separates thousands;
  - the date order, or a time written as a count of years, months or days from a start year;
  - the time zone of each row from its own column (USGS `tz_cd`), each name given in minutes;
  - what a larger number means, and each text in a value column (a gap or a flag);
  - numbers that mean no value (-9999);
  - how rows that share a time combine (sum, mean, highest, lowest, count).

  Columns of labels (a quality code, frozen or not) can be **categories**: kept as a CF flag variable (at most 16 labels, each nameable), never as a number with a direction; rows that share a time must agree, or become a count of each label. Hear plays each value column for 8 seconds. Save source file writes the result.
- **The table reader** (`sg-core` `table`, shared by the page and `sgu`): comma, tab or semicolon; RFC 4180 quotes; UTF-8 or UTF-16 with a byte-order mark; `#` comment lines and a USGS format row are skipped and said. A bad file is refused with its row, line and column.
- **A pack of your own:** Save pack writes `sg-pack/1`, one file with the sources, the takes and the import answers, marked private; it reopens to the same score. A take names its sources by a hash of their values and meaning (`m1:`), so a take saved on other data (other units, years, places or flags) is refused in words. The browser can keep a copy (IndexedDB): it asks once, and Delete from this browser removes the pack, its drafts and its view settings.
- **Steps** for an opened pack: by day, week, month or year, from and to. A step the data do not allow is listed with the engine's reason. `time_series` steps with a statistic (mean, median, sum, lowest, highest, last) and a least count for each field.
- **Each field in its own unit:** the EDA names each field's unit from its own source, says what a larger number means where the file says (`direction`), and how a made field was made (`made`, `method`, `inputs`, `fit`, `sign`).
- **Source files `sg-source-json/2`:** a place may be unknown (never drawn; ordering or panning by place is refused); up to 16 flag meanings; agreed attribute names (`statistic`, `direction`, `stamp`, and the made-field names), checked when a source is added.
- **The Sources tab** lists files you opened, from their own contents: title, provider, licence, each variable's values, gaps and range, categories with their counts, and the stations with their first and last dates.
- A ruler and a major grid for any length of take (months, years, five years, decades), with a line through every lane at each period's start.
- The roll charts every track's field, each in its own units, with every site of a field.
- The keys are listed in the page: **?** or the Keys button opens the list.
- **The data utility, `sgu`** (`utility/`): `sgu check` opens source files through the engine as the studio does and reports every limit; `sgu reduce` turns a netCDF or Zarr grid, or a source file, into a checked source at steps, with robust statistics; `sgu table` and `sgu import` read tables as the studio does.
- **A skill for coding agents**, `skills/sonification-judgement/`.
- `scripts/table_to_source.py`: plain daily tables to a source file, by a settings file.

### Changed

- The take format is `sg-take/3`. A `sg-take/2` take opens unchanged; 0.2 refuses a `sg-take/3` take in words.
- An agent's take edits are limited to a list of parts (tracks, layers, derive, harmony, clock, bars); words, map, title and sources are closed to agents.
- A tooltip with a key starts with it ("L · Loop the span set under the tracks").
- Headings and labels are no longer set in capitals.
- A score leaves out `lon` and `lat` for a voice whose source gives no place. Scores of placed voices keep their bytes.
- A shaper whose fields are in different units is worded with no unit.
- The flag status strip names up to 16 meanings.

### Fixed

- **Licence (errata):** the Water Survey of Canada daily means (Granby, Okanagan) and the ECCC daily climate (Summerland), fetched through MSC GeoMet, are under the [Environment and Climate Change Canada Data Services End-use Licence 2.1.1](https://eccc-msc.github.io/open-data/licence/readme_en/), not the Open Government Licence – Canada as 0.2 said. Corrected in `DATA-LICENSES.md`, the source links, the pack credits, the sources index and the converters; the attribution is "Data Source: Environment and Climate Change Canada". The data and their use are unchanged.
- A layer's "share of usual" on a usual value at or below zero is refused in words; before, it played as silence.
- Before release, a review of 0.3 found and fixed, each with a test: a table whose first cell ends in an accented letter stopped the engine; a place column of station numbers lost its leading zeros; a text with spaces round it could not be answered; a count kept the units of what it counted; a table of only categories lost its licence and credit; times on a long sub-daily table were kept to 9 digits (seconds lost); two place names that made one id were refused; an empty flag meaning was accepted; the page could pick a statistic for an added field when the engine gave none; a latitude typed with a comma became no place; each save and reopen of a pack added a blank take; a Zarr store could not be reduced.

## [0.2.3] - 2026-12-01

No sound changed, and no format.

### Fixed

- The command line refuses a source file cell that is neither a number nor null, as the page does. It read one as a gap.
- A project file that holds a take of an older format opens, with the take carried forward.
- The studio refuses a take whose variant or region names a sound it does not have. It checked only the track's own sound.
- The Sources tab reads a time axis in its own unit (days, hours, minutes or seconds) and refuses one it does not know. It read every unit as days. None of the sources it lists was affected.

## [0.2.2] - 2026-12-01

No sound changed. The roll's layout is tested in headless Firefox, and its author has looked at it. It has not been tried with a screen reader by a person.

### Added

- The roll's charts have a value axis with units and round ticks, and the studio's date axis. Gaps are hatched, and each chart reads out by mouse and by keyboard. The value axis is on a log scale where the values span two decades. Charts are drawn at the screen's width, so text keeps its size on a phone.
- The roll lists every source its take reads, with its licence, its address and the script that made the file, and links its own code (`web/data/source_links.json`). A saved WAV carries the same list of sources.

### Fixed

- The date axis in the studio and the roll: steps of six hours tick by day (their labels printed over each other), and no label prints on another or past the edge.

## [0.2.1] - 2026-12-01

Listened to by the author: the phone's Listen, in Firefox on one Android phone, not systematically.

### Added

- A phone layout of the studio (a narrow or short touch screen): four panels, icons with tips, lanes that zoom, and Listen, which makes the take into a sound file and plays it with the screen off. The Map page, the Composer's preview and the roll are left out of it. The studio's policy lets it play sound it made itself (`media-src blob:`).
- Drafts of the edited takes kept in the browser, the last eight of each pack. The studio opens on the newest; the others and the pack's takes are in the Take menu. Delete drafts is in the Composer.
- A third take for Snow Course: Slow snow, for falling asleep.

### Changed

- The documentation is shorter and plainer. Getting started covers the phone, drafts and Listen. SECURITY says what to send and what happens next.

### Fixed

- The container in BUILDING writes files as you, not as root, so the page checks run on them afterwards.

## [0.2.0] - 2026-12-01

Listened to by the author: the voices, a saved WAV (in VLC on headphones and in a podcast app on an Android phone) and a saved roll. Not a systematic listen, and by one person. The roll's chart axes need work.

### Added

- The shaper `time_series`: a window of a time-stamped source (six-hour forecast steps, hourly records) on a fixed grid, several variables as fields, labels that carry their offset from UTC. A stamp the source lacks is a rest.
- `octave` on a track of notes, with a control in the Spacing card; the voice Falling drop, a low sine that falls onto its note with a short crack.
- A forecast source (ECMWF AIFS, one point, one run) and a count take, checked against a song's own hit counts.
- Ten sampled voices, on any track of notes in any pack: double bass bowed and plucked, Bear Sax, congas, log drums, tambourine, triangle, bell tree, crash cymbal and timpani. The last seven play each sample at its own pitch; a note chooses among them where there are several.
- Nine more sampled voices: Growlybass, War Tuba (short), gong, bowed cymbal, vibraphone, wine glasses, frame drum, cajon and ocean drum.
- `scripts/check.sh`: the page checks in three tiers (quick, full, release). `scripts/test_sound.py`: what the engine renders and schedules, checked against the score.
- Percentiles in the Transform section: two ends, with the values kept stretched or in place. Three more presets: Top half, Up to the median, Middle half.
- Rhythm in the Sound section, for notes and drones: hits spread over the slots of each measure or step, a drawn grid, a chance, events in the data, or every nth step, with a rest or a hold between hits. A drone is opened and shut, and its sample does not start again.
- A fifth starter pack, Godbout Outlook: a 15-day forecast from ECMWF's AIFS model, one bar for every six hours, with the song's own hit counts and the sampled kit.
- A sampled drum kit (Big Rusty Drums, about 1 MB, loaded when a take uses it): a Kit control in the Drums pane, with tom, ride, crash and china besides kick, snare and hi-hat. Woodblock and shaker are drawn in both kits.
- Save roll (HTML) is back: one file that plays the take from disk with nothing fetched. It plays the drums (both kits), gated drones and struck voices at the measured level, and carries only the samples it uses. Not made while values are hidden.
- Save sound (WAV), in the Composer: what the take sounds like, at the level the page plays it (16-bit stereo, 48 kHz), with its credits in the file.
- With values hidden, an agent joined to a page is off: it gets one refusal for everything but its command list and stop. Both pages tell the bench; `sg mcp --bench` refuses a bench that does not say.
- The catalogue lists, under each source of the pack, the variables the take does not read yet. Adding one makes its layer and its track in one edit.

### Changed

- Voices with no pitch of their own have a family of their own, Percussion. Tiles stand four in a row, and the scroll bars are thin and dark.
- The take format is `sg-take/2`. A `sg-take/1` take opens unchanged; 0.1 refuses a `sg-take/2` take in words. New and optional: a slice's `below`, a track's `sampler` (five kinds), a drum track's `kit`.
- The score format is `sg-score/5`: a drone entry may be `shut`. Measure transforms are hidden until the take has measures.
- A drone holds one sample through every change of level and brightness, where it used to start again at each. Each step's level is reached within a third of the step, 0.4 s at most.

### Fixed

- Values hidden reaches the bench when the bench was away the first time the page asked, and the page says when it did not. A share that does not say whether values are hidden is refused.
- `scripts/check.sh` says when it skips the bench tests, `release` fails without them, and a stopped run leaves nothing running.
- The hall reverb's row in DATA-LICENSES names its maker (the author's sampler, CC0).
- The readout and the transport stay in view while a column scrolls; the whole page used to scroll them away.
- A long drone faded to near silence each time its sample looped (about every 12 s). It now loops the steady part of the sample.

## [0.1.0] - unreleased

First public preview.

### Added
- A saved take's file name says what it is: the day, the pack, the sounding tracks, the key, the pace, and the measure and chords when there are any. An opened take shows its file name in the picker.
- Play starts at once: a take whose level is not measured yet begins quietly and settles when it is. The status bar shows a percentage for anything that takes more than 300 ms.
- The studio page: starter packs with tutorials; layers and transforms; note, drone, texture and drum tracks; harmony with chords and a dial; regions; a mixer strip per track; the map tab; the Sources tab; undo for every edit.
- Values hidden (H): the page shows no value while you work by ear. It does not bind an agent over MCP, and the score the page plays still holds values.
- Take export as JSON. The roll (one HTML file that plays a take from disk) is in the code, but the studio hides it: it plays no drum hits and not at the measured level.
- The `sg` command line, batch files, and an MCP server on stdio.
- Takes record the version that wrote them (`made_with`). A take from a newer format is refused with a message that says so.
- The Sources file: one GeoPackage with every series the packs draw on.
- Measures: `clock.measure_steps` (2 to 64, left out for one step a measure) lays series and pattern slots over several steps, counted from the table's first step. Each slot plays its own step's values, so a missing step rests alone. Holds, events, drums and textures stay per step.
- The derive `measure`: one statistic per voice over each measure, held at every step of it. A measure with a gap is empty unless `min_count` says how many values are enough.
- The derive `sum`: one field plus another times a number, empty where either is.
- Studio controls for measures: a stepper beside Pace, notes per measure, four transforms that hold one value a measure (and what a measure with a gap does), Snap for loop, region and chord edges, faint measure lines, and the measure in the readout. A layer step `measure`; `score.build` replies with where the measures fall when a take has them. Pace gains 1.25 s.
- A modelled day-length source in the Okanagan pack (`scripts/daylength_to_source.py`): computed, not measured, and marked so. No take in the repository uses it yet.
- The derive `smooth` takes a `stat`: mean (as before), median, min or max over the window.
- Quieter in a crowd: a layer step (`crowd`, and the derive `crowd`) that divides each voice by how many voices sound at that step, to a power (0.5, the square root, by default); a voice sounds from `above` of the field's range. A transform preset uses it from 8 % of the range.
- Curve on any binding (`bind.curve`, 0.2 to 5): the value's place raised to a power before the range. Five tiles in each mapping card: Straight, Lift low (0.5), Gentle lift (0.7, the Superior Ice Year ice level), Hold low (1.5) and Steep (2); the transfer chart and level bars bend with it.
- Four controls for what a take already holds: Pace up to 2 s a step; pitch order (as listed, west to east, south to north, low to high) in Spacing; Stagger in Articulation; and "Keep as the take's window", which saves the loop's span as the take's `clock.play`.
- Six sampled voices from VSCO 2 Community Edition (CC0): violins, flute and tuba (held, looped so a note holds any length), marimba, glockenspiel and upright piano. Each loads the first time a take uses it; the boot fetches only the core samples. Their files are peak-normalised when prepared (`scripts/prepare_web_assets.py`); the core files are not rewritten.
- Follow, a fourth articulation: Carry, with each held note's loudness moving to every step's value (reached at the middle of the step). The take gains `glide` on a series emitter (needs `tie`); a score note gains `levels`. Engine A refuses a note that follows, in words.
- A Glass voice in the synth deck: a tone, a near copy that beats against it, and an inharmonic partial (from the Superior Ice Year song).
- An automated accessibility check (`scripts/axe_studio.py`), with two fixes it found: the contrast of an unloaded layer's text, and 24 px targets in the Sources tab.

### Formats
- Take `sg-take/1`, score `sg-score/4` (takes) and `sg-score/3` (pieces), source `sg-source-json/1`, render spec `sg-render/1`. See `docs/dev/ARCHITECTURE.md`.
