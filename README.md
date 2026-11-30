# Topophone

**Turn geographic time series into music you can play, take apart and learn from, in the browser.**

> **Status: 0.1 preview.** It works for its author in Firefox and Edge on a desktop. Formats will change before 1.0. One maintainer, in spare time. See [Known limits](#known-limits).

[Start](#start) · [Roadmap](ROADMAP.md) · [For developers and agents](AGENTS.md)

Topophone is a studio for data sonification. Pick a starter pack (a snow course, a river, a lake's ice), hear it play, and walk its tutorial. Then change how the data becomes sound, and hear the difference. It uses open data and open code, with a Rust and WebAssembly engine. There is no account and no server.

## Why

> "I've been a map maker for over 25 years, and an early adopter of open source software, including GRASS, QGIS and R. I've continued to favour open source software but never developed it. Then I saw a particular need as I got into sonification."

Early pieces made with AI coding agents were exciting, but:

> "What wasn't satisfying was not knowing what was going on under the surface. [...] The concepts were mine, but the music wasn't, really."

So this is a place to see and change every step between a measurement and a note.

> "I'm not a trained musician. [...] This software has become an instrument, of a kind, and I hope to build my musical training around it as it improves."

> "This project started for me, but I hope that others in the middle of the Venn diagram of geographers, open source enthusiasts, music lovers and musicians can build something interesting with it too."

— Graham Watt. The full text is in [docs/WHY.md](docs/WHY.md).

## Start

1. Open the demo, or serve the page yourself ([docs/dev/BUILDING.md](docs/dev/BUILDING.md)).
2. Pick a pack from the list at the top. Press Space to play.
3. Press the Guide button and follow the tutorial. Each "Try it" step is one edit, and Undo takes it back.
4. Turn on **Values hidden** (H) to work by ear: the page shows no number, line or field.

[docs/user/getting-started.md](docs/user/getting-started.md) has the keys and the rest.

## What it does

- **Takes.** A take is a JSON document that says how data becomes sound: which sources, which transforms (Fit, Rank, Slice, Usual, Smooth, Diff, Crowd, Measure), which tracks (notes, drones, textures, drums) and which harmony. Every edit in the studio is an edit to the take, with undo.
- **Honest by construction.** Gaps stay gaps: a missing day is a rest, never a filled value. A check on every build makes sure that fewer sites reporting does not sound like lower values.
- **The same engine everywhere.** The page, the `sg` command line and an agent over MCP run the same Rust engine, and the tests check that the page and the command line give the same score.
- **Local only.** The page loads only its own files. It sends nothing anywhere.

## Known limits

- Tested in Firefox (headless, at two pixel densities), and used by its author in Firefox and Edge on a desktop. Chrome on one Android phone has been tried by its author: it plays, and the layout is awkward there. Other browsers, phones and tablets are not tested yet.
- Keyboard paths and screen-reader labels are tested on every pack. An automated accessibility check runs before each release. Sessions with low-vision and musician listeners are planned, not done, so this release makes no accessibility claim beyond its tests.
- The offline WAV render (engine A) needs a sampler that is not in this repository. It also does not yet play drum hits, breathing drones or the synth voices that the page plays.
- Values hidden is for working by ear at the screen. The page shows no value, but the score it plays from still holds them, and an agent over MCP has its own session that does not follow the page's setting. Do not use it to keep data from an agent.
- The snow pack downloads about 17 MB, because it reads netCDF through terrio. The other packs download about 2.5 MB.
- No format is stable before 1.0. A newer version reads takes made by an older one, and an older version refuses newer takes with a message.

## How it was built

Topophone is built by a planner and geographer working with AI coding agents (Claude Code, with other models as reviewers). Every change runs the same checks: Rust format, lints and tests; byte-exact golden scores; page against command line on every pack; headless page tests; and a check that the page code names no piece of data. `CONSTRAINTS.md` lists them. Sound changes are listened to by a person before they count as done.

## Licences

- Code: [Apache-2.0](LICENSE).
- Documentation, tutorials and example takes: [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/).
- Data, samples and vendored libraries: each has its own licence and attribution, listed in [DATA-LICENSES.md](DATA-LICENSES.md).

## Credits

The data comes from the Water Survey of Canada, Environment and Climate Change Canada, the CanSWE snow dataset, the BC Freshwater Atlas, NOAA GLERL, and ERA5 through Open-Meteo.com (see [DATA-LICENSES.md](DATA-LICENSES.md)). The samples are from VSCO 2 Community Edition. The charts use Vega-Lite, and netCDF and Zarr are read with terrio. Thanks to the researchers and friends whose early encouragement kept this going.
