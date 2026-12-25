# Scripts

All Python runs with `python3 -I`. The data scripts need a geospatial environment (xarray, pandas, GDAL); the test scripts need Firefox and geckodriver. `requirements.txt` lists the packages and `docs/dev/BUILDING.md` gives the setup.

## Build

| Script | What it does |
|---|---|
| `build_web.sh` | Builds `sg-web` to WebAssembly for the page, then `web_inputs.py`. |
| `web_inputs.py` | Runs each catalogue entry's batch file through the CLI and writes the page's inputs and the CLI scores the parity tests compare with. |
| `make_starter_takes.py` | Writes the starter takes each pack opens on. |
| `tutorials.py` | Writes the packs' in-app tutorials. |
| `build_sources.py` | Builds the Sources GeoPackage from the packs' source files. |
| `roll.py` | Writes a roll: one HTML file that plays a take from disk. |
| `bench.py` | Serves the page on loopback and relays the live link to an agent's MCP process. |
| `release_tree.sh` | Writes the public source tree: the files at HEAD, plus the large files kept out of git, each with its licence. |

## Data (how each source file was made)

| Script | What it does |
|---|---|
| `subset_canswe.py` | Cuts eight Kettle and Granby headwater stations out of CanSWE v8 into `data/kettle2e.nc`. |
| `table_to_source.py` | Plain daily tables (CSV) to one `sg-source-json/2` source (a place may have no lat and lon), by a settings file. A bad date or a ragged row is refused with its line; `--selftest` checks that. |
| `wsc_to_source.py` | WSC daily hydrometric data to one `sg-source-json/1` source. |
| `eccc_climate_to_source.py` | ECCC daily climate data to one `sg-source-json/1` source. |
| `superior_to_source.py` | Lake Superior's daily ice cover to one `sg-source-json/1` source. |
| `make_model_pack.py` | The Sound Channel Brewer's eight invented data models as a source. |
| `make_river_fixture.py` | An invented two-gauge river, for tests. |
| `aifs_to_source.py` | One ECMWF AIFS point forecast to an `sg-source-json/1` source, with true UTC hours. |
| `daylength_to_source.py` | Day length at one latitude, computed (modelled, not measured). |
| `fetch_covariates.py` | Fetches the raw snow pillow, observation well, ERA5-Land and MODIS files (and the station locations) from the public services, for `covariates_to_source.py`. |
| `covariates_to_source.py` | Snow pillows, observation wells, ERA5-Land snow depth (modelled) and MODIS productivity to `sg-source-json/1`, over any window; reads every value back against the values read from its raw files. |
| `midway_fetch.py` | Fetches the raw files for the Midway pack from public services: the Kettle near Ferry (USGS), Boundary Creek (WSC HYDAT and real time), well OW444, ERA5-Land and ERA5 at Midway, and the CanDCS-U6 monthly projections (GeoMet-Climate WCS). |
| `midway_to_source.py` | Seven Midway sources (`sg-source-json/2`): river, creek, well, modelled weather, projections, streamflow normals and day length; reads every file back and checks it. The Midway starter pack does not ship these: its three files were converted earlier, outside this repository, and are kept as its take was composed on them (`DATA-LICENSES.md`). |
| `saltspring_fetch.py` | Fetches the raw files for the Salt Spring pack from the publishers: ECCC climate-monthly, the DFO shore station archives, PSMSL, well OW373 (BC PGOWN), ERA5 and ERA5-Land (Open-Meteo), and the NOAA and NASA index files. They go into a folder you name; they are not in the repository. |
| `saltspring_to_source.py` | The ten files in `data/saltspring/`, from that folder; `--check` rebuilds them and compares. The publishers revise their records, so a new fetch can differ from the raw files the shipped data was made from. |
| `make_godbout_take.py` | The Godbout count take: the song's hit counts read by take settings alone. |
| `make_awkward_tables.py`, `make_import_tables.py` | Invented tables written badly on purpose, with the truth each cell must equal, for the table reader and the import. |
| `prepare_map_data.py`, `build_map.sh`, `fit_basemap.py` | The Snow Course basemap (RustGIS), cropped to the map extent. |

## Checks

| Script | What it checks |
|---|---|
| `check_workbench.sh` | The workbench gates (see `CONSTRAINTS.md`). |
| `check_events.py` | Every heard event equals the spike's. |
| `check_takes.py` | A piece plan written as a take sounds as the piece. |
| `test_partial.py` | The studio with its starter data refused (404): it opens another pack, or waits on Open your data; 16 files open, 17 do not. |
| `check_pack.py` | Whether the studio will open a pack and play each take, through the engine (`sg batch`); notes variables with no values or that stop over a year early. |
| `check_q1_and_shape.py` | terrio against xarray, and the shaping against pandas. |
| `check_page_neutral.py` | The page code names no piece, source or variable. |
| `check_render.py` | A render's bar loudness against the score, so coverage is not heard as data. |
| `check.sh` | The page checks in three tiers: quick, full, release. |
| `gate.sh` | The Rust gates, the page build and the docs, in a build box (`RB_BOX`) or on this machine; prints GATE GREEN. |
| `golden_takes.py` | Scores every take and compares with a reference, `engine_version` masked: a format change must leave old takes' scores as they were. |
| `check_docs.py` | Every relative link in the Markdown resolves, and every example take compiles. |
| `check_godbout_hits.py` | The Godbout take's hits against the song's own rules. |
| `axe_studio.py` | The accessibility check (axe-core, WCAG 2.2 A and AA) in every UI state. |
| `wd.py` | The WebDriver harness the page tests share: a page server and geckodriver on free ports, and the calls. |
| `test_voices.py` | The voices as played (`web/voices.js`): every note in exactly one lane per track, counts equal the score's for each pack's starter take, empty lanes say why. |
| `test_own.py`, `test_own.js` | Your own data in the studio: a private pack, ids, licences and drafts kept apart. Invented values. |
| `test_cost.py` | The page cost on an invented long take: the draw loop sleeps when stopped, only the shown pane is drawn, an edit to a track reads no field again, no level measure after an edit, a drag commits on release, one note path a lane. In the full tier. |
| `test_sound.js` | The in-page half of `test_sound.py`. |
| `test_inspector.py`, `test_inspector.js` | The Inspector and EDA's sortable Table: every leaf of every shipped take is one row showing its value; one edit a schema row through its own control, refusals, focus, search; the Table's counts and sorts. `--planted` puts in three faults at run time and fails unless each is caught. In the full tier. |
| `test_edits_panel.py` | The Edits panel: the list against `take.edits`, Save, Open and Replay in a fresh browser to the same bytes, refusals, an edit on the 48-year take under 300 ms. `--planted` saves a log with one entry dropped. In the full tier. |
| `page_shared.py`, `page_tap.js` | What those tests and `test_replay.py` share: the edit families, opening a pack or take, and a page server that adds `/__tap.js` (engine calls, saved files and the clipboard, recorded in the page) beside `web/` without changing it. |
| `test_sound.py` | What engine B renders and schedules, against the score. |
| `test_studio.py`, `test_workbench_page.py` | The pages in headless Firefox, against the CLI. |
| `test_phone.py` | The studio at phone sizes, in a frame in desktop Firefox: widths, panels, lanes. Not a real phone. |
| `test_link.py`, `test_roll.py` | The live link end to end; a roll opened from disk. |
| `test_pace.py` | The player when steps move in time: a pace, a shorter step, Undo and Before, with a loop near the end of the take, with none, paused, and before Play. In the full tier. |
| `test_often.py` | How often and the pattern row: the steps each choice sounds, and that a note keeps its length from any rhythm to any other. In the full tier. |
| `test_figure.py` | The Figure card: an arpeggio, a strum, a struck chord and an ostinato, each against the notes that sound; the strum's order and time between strings; the data setting how many notes sound; the way back; the Salt Spring takes that ship with one. `--planted` breaks a strum's order. In the full tier. |
| `test_noise.py`, `test_noise.js` | The field noise: gaps, joins and loudness measured in the audio, the page's lane and controls, and the refusal in the offline render. Needs `sg`. In the full tier. |
| `test_replay.py` | The edit log: edits made through the studio's controls on every pack, replayed in a fresh page and with `sg replay` to the same bytes; a 48-year take times the log for its cap. |
| `walk_inspector.py` | A random walk through the Inspector and the Edits panel, checked against the engine after each step (Playwright). Run by hand. |
| `mcp_clock_probe.py` | Times an external clock driving RustGIS's map over MCP. |

## Engine A (the offline render)

`render_a.py` and `prepare_web_assets.py` use a sampler that is not in this repository, so they do not run from a clean clone. The page (engine B) and the roll need neither: the samples they play are in `web/samples/`.
