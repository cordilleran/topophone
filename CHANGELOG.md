# Changelog

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/). Versions follow [Semantic Versioning](https://semver.org/). Before 1.0, any release can change a format; each change is named here.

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
