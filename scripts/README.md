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

## Data (how each source file was made)

| Script | What it does |
|---|---|
| `subset_canswe.py` | Cuts eight Kettle and Granby headwater stations out of CanSWE v8 into `data/kettle2e.nc`. |
| `table_to_source.py` | Plain daily tables (CSV) to one `sg-source-json/2` source (a place may have no lat and lon), by a settings file. |
| `wsc_to_source.py` | WSC daily hydrometric data to one `sg-source-json/1` source. |
| `eccc_climate_to_source.py` | ECCC daily climate data to one `sg-source-json/1` source. |
| `superior_to_source.py` | Lake Superior's daily ice cover to one `sg-source-json/1` source. |
| `make_model_pack.py` | The Sound Channel Brewer's eight invented data models as a source. |
| `make_river_fixture.py` | An invented two-gauge river, for tests. |
| `prepare_map_data.py`, `build_map.sh`, `fit_basemap.py` | The Snow Course basemap (RustGIS), cropped to the map extent. |

## Checks

| Script | What it checks |
|---|---|
| `check_workbench.sh` | The workbench gates (see `CONSTRAINTS.md`). |
| `check_events.py` | Every heard event equals the spike's. |
| `check_takes.py` | A piece plan written as a take sounds as the piece. |
| `check_q1_and_shape.py` | terrio against xarray, and the shaping against pandas. |
| `check_page_neutral.py` | The page code names no piece, source or variable. |
| `check_render.py` | A render's bar loudness against the score, so coverage is not heard as data. |
| `check.sh` | The page checks in three tiers: quick, full, release. |
| `test_sound.py` | What engine B renders and schedules, against the score. |
| `test_studio.py`, `test_workbench_page.py` | The pages in headless Firefox, against the CLI. |
| `test_phone.py` | The studio at phone sizes, in a frame in desktop Firefox: widths, panels, lanes. Not a real phone. |
| `test_link.py`, `test_roll.py` | The live link end to end; a roll opened from disk. |
| `mcp_clock_probe.py` | Times an external clock driving RustGIS's map over MCP. |

## Engine A (the offline render)

`render_a.py` and `prepare_web_assets.py` use a sampler that is not in this repository, so they do not run from a clean clone. The page (engine B) and the roll need neither: the samples they play are in `web/samples/`.
