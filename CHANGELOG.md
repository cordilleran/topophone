# Changelog

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/). Versions follow [Semantic Versioning](https://semver.org/). Before 1.0, any release can change a format; each change is named here.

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
