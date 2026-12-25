# Topophone

**Turn geographic time series into music you can play, take apart and learn from, in the browser.**

> **Status: 0.5.1 preview.** It works for its author in Firefox and Edge on a desktop. Formats will change before 1.0. One maintainer, in spare time. See [Known limits](#known-limits).

[Hear it](https://cordilleran.github.io/topophone/) · [Start](#start) · [Roadmap](ROADMAP.md) · [For developers and agents](AGENTS.md)

Topophone is a studio for data sonification. Pick a starter pack (mountain snow, river flow and groundwater, a lake's ice, a weather forecast, an island's climate and sea over fifty-four years) or open your own data (any time series as a CSV table), hear it play, and walk its tutorial. Then change how the data becomes sound, and hear the difference. It uses open data and open code. The engine is Rust, compiled to WebAssembly. There is no account and no server.

## Why

> "I've been a map maker for over 25 years, and an early adopter of open source software, including GRASS, QGIS and R. I've continued to favour open source software but never developed it. Then I saw a particular need as I got into sonification."

Early pieces made with AI coding agents were exciting, but:

> "What wasn't satisfying was not knowing what was going on under the surface. [...] The concepts were mine, but the music wasn't, really."

So this is a place to see and change every step between a measurement and a note.

> "I'm not a trained musician. [...] This software has become an instrument, of a kind, and I hope to build my musical training around it as it improves."

> "This project started for me, but I hope that others in the middle of the Venn diagram of geographers, open source enthusiasts, music lovers and musicians can build something interesting with it too."

— Graham Watt. The full text is in [docs/WHY.md](docs/WHY.md).

## Start

**Try it in the browser, nothing to install:** the [demo deck](https://cordilleran.github.io/topophone/) plays five songs, each with the studio a click away.

**Or run it on your machine:**

1. Download `topophone-0.5.1.zip` from [Releases](https://github.com/cordilleran/topophone/releases), unzip it and follow `START.md`: it is already built, and needs Python 3 and a desktop browser. Or build the page and serve it yourself ([docs/dev/BUILDING.md](docs/dev/BUILDING.md)).
2. Pick a pack from the list at the top. Press Space to play.
3. Press the Guide button and follow the tutorial. Each "Try it" step is one edit, and Undo takes it back.

[docs/user/getting-started.md](docs/user/getting-started.md) has the keys and the rest.

## What it does

- **Takes.** A take is a JSON document that says how data becomes sound: its sources, transforms, tracks (notes, drones, textures, drums) and harmony. Every edit in the studio is an edit to the take, and can be undone.
- **Chords the data can choose.** Type a progression, or let a field pick which loop of chords plays: one loop for each of its codes, its values split into equal shares, or split at "usual" (below and above normal). A field read at several sites can follow their median. The chord lane says, in a line, which choices are the data's and which are yours.
- **See where a note comes from.** Trace follows the note at the playhead from the measured value, through each transform and channel, to its pitch and loudness. Each track says in one line what drives it ("pitch: rain; loudness: fixed"). The Rings chart draws a year as a circle, one ring per layer, with the chord loop's field as its own ring.
- **Edits you can name, undo and replay.** Undo says which edit it took back, and Redo puts it back. The Edits panel (**T**) lists every edit to the open take in words, with the ops behind each one, and saves the list as a file. Opened again on the same take, in the page or with `sg replay`, it plays back to the same bytes.
- **Every field in reach.** The Inspector tab lists every field of the open take, found by name or path and changed in place; a value the engine refuses says why beside its cell.
- **Noise from a field.** A track can play a band of noise whose loudness, brightness and place follow fields of their own.
- **Arpeggios, ostinatos and strummed chords.** The Figure card lays a repeating shape over the data's own pitch: an arpeggio, a short pattern you draw, or a whole chord at each hit, strummed or struck. The shape is yours and is marked as made; the data still sets where it sits and how loud it is, and can set how many of its notes sound.
- **Arrangement.** A track can fade in and out with a field (or a drawn line), open only above a level, and grow brighter as it grows louder; the take's pace can slow over a season. A take can open on its first chord and slow into its last, keep loops as cards, and play Data only: the take without the parts made by hand, so you can hear what the data does alone.
- **Weave any source in.** The Sources tab lists every source the studio ships. Any of them can be woven into the open take at the take's own steps: a day for a day, a month, week or year as the statistic you pick (mean, sum, lowest, highest, median or last), or a water year for a take that steps by spring year. No reload, no step outside the page.
- **Voices.** Sampled instruments (harp, strings, winds, mallets, piano, hollowbody electric and acoustic guitars, and more) and twenty-two synth voices made in the browser, from sine and reed to supersaw, acid bass, chip lead, FM bass, choir, kalimba, hoover, chord stab, Reese bass, overdrive guitar and rock organ; two drum kits, one synthesised and one sampled.
- **Out of the page.** Save a take (JSON), what it sounds like (WAV), or a roll: one HTML file that plays the take from disk.
- **Gaps stay gaps.** A missing day is a rest, never a filled value. A check on every build tests that fewer sites reporting does not sound like lower values.
- **One engine.** The page, the `sg` command line and an agent (over MCP) run the same Rust code. Tests check that the page and the command line give the same score.
- **Your own data.** Open your own source files, or import a CSV or TSV table: the pane shows the table first, with each column's role in its header, and asks only what the file cannot settle (the decimal mark, the date order, how rows that share a time combine); what a larger number means starts as "not said", and texts in a value column are kept as gaps and counted unless named. Columns of labels stay labels. The result is a private pack: one file with your sources, takes, import answers and the tables they answered, which reopens to the same score. The browser can keep a copy too; it asks first.
- **A data utility.** `sgu` (in `utility/`) checks source files as the studio opens them, reduces a netCDF or Zarr grid or a source file to steps, reads tables with the studio's own reader, turns many series into a few voices (principal components or groups), writes a pack the studio opens, and computes the sun's altitude and day length and a river's phase from its flow, each marked as computed or derived.
- **A skill for coding agents.** `skills/sonification-judgement/` is the judgement side of the work: mappings that do not mislead, form, words, and what checks cannot hear.
- **Local only.** The page loads only its own files. It sends nothing anywhere.

## Coming from other tools

*This section is written by the coding agent that builds Topophone with its author, from what it knows of these tools and of his aim. He has not used them.*

Topophone treats sound the way a GIS treats a map: as a way to understand a place. Its words come from that discipline. A pack is a set of sources from sites with known coordinates, each with its licence. A field is drawn into a layer through transforms you can see. A take is the composition, the way a map document holds its layers and symbology. Several sites can sound at once, as several features share a map.

If you know **TwoTone**, the start is the same: a table of numbers becomes notes. The difference is that every step between the two stays in view and can be changed: each field's transforms, the scale and the chords, and the measured value behind each note (Trace, in the EDA tab: exploratory data analysis, the selected track's data as a chart).

If you know **Highcharts Sonification**, sound there follows a chart. Here the sound is the main work: a take is arranged like a piece of music, with tracks, drums, an opening and an ending, and anything not read from the data is marked as made.

If you write sound with **SuperCollider**, **Sonic Pi** or **Strudel**, Topophone gives up that freedom for fixed instruments and controls. In return, a take is one plain JSON file, and the command line builds the same score from it, note for note.

What Topophone adds is place, and the discipline of a map: sources and sites named, classes and transforms open to question, and a legend that says which parts the data chose and which a person chose.

## Known limits

- Tested in Firefox (headless, at two pixel densities), and used by its author in Firefox and Edge on a desktop. The phone layout is tested in headless Firefox at four sizes and used by its author in Firefox on one Android phone, where Listen plays with the screen off. Other browsers, phones and tablets are not tested yet. Drafts stay in the browser that made them (the last eight of each pack).
- Keyboard paths and screen-reader labels are tested on every pack, and an automated accessibility check runs before each release. Listening sessions with low-vision people and musicians are planned, not done. Beyond those tests, nothing is claimed about accessibility.
- The command-line WAV render (engine A) needs a sampler that is not in this repository. It also does not yet play drum hits, breathing drones, field-driven noise or the synth voices that the page plays.
- The snow pack downloads about 17 MB, because it reads netCDF through terrio. The other packs download about 2.5 MB, and about 1 MB more when a take uses the sampled drum kit.
- Your own data has been tried by its author on a desktop. On a phone, Open your data and Import a table are in the pack menu but not yet polished. A table must be long (one row per time and place); wide tables come later. Categories are shown, not yet played.
- The release zip has been run on Linux only.
- No format is stable before 1.0. A newer version reads takes made by an older one, and an older version refuses newer takes with a message.

## How it was built

Topophone is built by a planner and geographer working with AI coding agents (Claude Code, with other models as reviewers). On GitHub, every change runs the Rust checks and tests, and compares scores byte for byte with saved ones. Before a merge, the maintainer's machine also tests the pages in a browser, the page against the command line on every pack, and the sound the page renders. `CONSTRAINTS.md` lists the checks.

Checks measure sound; they do not hear it. A person listens as the work goes, and many sounds here are still experiments. The changelog says what was listened to, and by whom.

## Licences

- Code: [Apache-2.0](LICENSE).
- Documentation, tutorials and example takes: [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/).
- Data, samples and vendored libraries: each has its own licence and attribution, listed in [DATA-LICENSES.md](DATA-LICENSES.md).

## Credits

The data comes from the Water Survey of Canada, the US Geological Survey, Environment and Climate Change Canada, the CanSWE snow dataset, the BC Freshwater Atlas, NOAA GLERL, ECMWF (an AIFS forecast, CC BY 4.0), ERA5 and ERA5-Land through Open-Meteo.com, the BC Ministry of Environment's snow pillows and observation wells (Open Government Licence – British Columbia), NASA's MODIS productivity through the ORNL DAAC, and for the Salt Spring Island pack, Fisheries and Oceans Canada's shore stations (Open Government Licence – Canada), the Permanent Service for Mean Sea Level, NOAA's Global Monitoring Laboratory, Climate Prediction Center and NCEI, and NASA GISS's GISTEMP (see [DATA-LICENSES.md](DATA-LICENSES.md)). The samples are from VSCO 2 Community Edition, the Versilian Community Sample Library, and Karoryfer Samples (Bear Sax, Big Rusty Drums, Growlybass and War Tuba). The charts use Vega-Lite, and netCDF and Zarr are read with terrio. Thanks to the researchers and friends whose early encouragement kept this going.
