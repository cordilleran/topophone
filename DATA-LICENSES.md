# Data, samples and third-party files

The code is licensed under Apache-2.0 (`LICENSE`). The documentation, the tutorials and the example takes are licensed under CC BY 4.0. Everything else in this repository that the project did not write is listed here, with its licence and how it was made. Each pack's credits in `web/data/catalogue.json` repeat the attribution, and the page shows them.

Retrieval dates are given as "by" a date where the exact day was not recorded.

## Data

| Files | Source | Licence | Retrieved | Made by |
|---|---|---|---|---|
| `data/kettle2e.nc`, `data/kettle2e.zarr/`, `data/kettle2e_stations.json` (copied to `web/data/`) | CanSWE v8, the Canadian historical snow water equivalent dataset (Vionnet et al. 2021, *Earth System Science Data*): eight stations in BC basin 2E | Open Government Licence – Canada, as the dataset's own licence statement says. That statement excepts Hydro-Québec's data (CC BY-NC-SA 4.0); none is here: all eight stations come from British Columbia Environment | by 2026-11-28 | `scripts/subset_canswe.py`; Zarr by `terrio mdconvert` |
| `data/granby_2010_2024.json`, `data/okanagan_2010_2024.json` | Water Survey of Canada daily means (HYDAT), ECCC OGC API `hydrometric-daily-mean` | [Environment and Climate Change Canada Data Services End-use Licence 2.1.1](https://eccc-msc.github.io/open-data/licence/readme_en/) | by 2026-11-28 | `scripts/wsc_to_source.py` |
| `data/summerland_climate_2010_2024.json` | ECCC daily climate, MSC GeoMet OGC API `climate-daily` | [Environment and Climate Change Canada Data Services End-use Licence 2.1.1](https://eccc-msc.github.io/open-data/licence/readme_en/) | by 2026-11-29 | `scripts/eccc_climate_to_source.py` |
| `data/okanagan_daylength_2010_2024.json` | Modelled, not measured: hours of daylight at 49.6° N, computed from the date | CC BY 4.0 (this project) | — | `scripts/daylength_to_source.py` |
| `data/superior_2025_26.json` | NOAA GLERL and CoastWatch Great Lakes Node (GLSEA ice concentration and surface temperature; lake-average ice cover) | US public domain | by 2026-11-29 | `scripts/superior_to_source.py` |
| the same file, weather series | ERA5 reanalysis (Copernicus Climate Change Service, ECMWF), through the Open-Meteo archive API | CC BY 4.0 | by 2026-11-29 | `scripts/superior_to_source.py` |
| `data/godbout_aifs_20261016.json` | ECMWF AIFS Single open data, run of 16 October 2026 12 UTC, steps 0 to 360 h, at 49.3167 N, 67.6167 W. Every value is a model forecast | CC BY 4.0 | by 2026-10-17 | `scripts/aifs_to_source.py`, from a saved point series |
| `web/data/basemap.png`, `web/data/basemap_1x.png` | Rendered with RustGIS from the Canadian Digital Elevation Model and the BC Freshwater Atlas streams | Open Government Licence – Canada; Open Government Licence – British Columbia | by 2026-11-28 | `scripts/prepare_map_data.py`, `scripts/build_map.sh`, `scripts/fit_basemap.py` |
| `data/fixtures/*.json` | Invented values, seeded | CC BY 4.0 (this project) | — | `scripts/make_river_fixture.py`, `scripts/make_model_pack.py` |

**Attribution statements.** Water Survey of Canada and ECCC climate data (fetched through MSC GeoMet): "Data Source: Environment and Climate Change Canada", under the ECCC Data Services End-use Licence (https://eccc-msc.github.io/open-data/licence/readme_en/). "Contains information licensed under the Open Government Licence – Canada." "Contains information licensed under the Open Government Licence – British Columbia." ECMWF AIFS: "Forecast data © 2026 European Centre for Medium-Range Weather Forecasts (ECMWF), licensed under CC BY 4.0 (https://creativecommons.org/licenses/by/4.0/)." It was interpolated from the 0.25-degree grid to one point, and rain and snow in each six hours were taken from running totals. ERA5: "Contains modified Copernicus Climate Change Service information (2026). Neither the European Commission nor ECMWF is responsible for any use that may be made of the Copernicus information or data it contains." Weather data by [Open-Meteo.com](https://open-meteo.com/), from its archive API (CC BY 4.0); this project selected the series and rewrote them as a source file. Hersbach, H., et al. (2020), The ERA5 global reanalysis, *Quarterly Journal of the Royal Meteorological Society* 146, 1999–2049, [doi:10.1002/qj.3803](https://doi.org/10.1002/qj.3803).

## Sound

| Files | Source | Licence | Notes |
|---|---|---|---|
| `web/samples/*.ogg` (all but the files in the rows below) | VSCO 2 Community Edition (Versilian Studios): harp, cello pizzicato and cello section; violin section, flute, tuba, marimba, glockenspiel, upright piano, solo contrabass (bowed and plucked), congas, log drums, tambourine, triangle, bell tree, crash cymbal, timpani, gong and bowed cymbal (loaded when a take uses them) | CC0 | Cut and converted to Ogg Vorbis by `scripts/prepare_web_assets.py`. `web/samples/manifest.json` names the source file of each sample |
| `web/samples/hall_ir.wav` | Made by the author's own sampler (shaped noise and a few early reflections; no recording), called from `scripts/prepare_web_assets.py` | CC0 1.0 | The room the sampled voices play in |
| `web/samples/bearsax_*.ogg` (10 files) | Bear Sax, Karoryfer Samples (github.com/sfzinstruments/karoryfer.bear-sax, commit 7abb3c6), a 1926 baritone saxophone | CC0 1.0 | Cut, looped and converted to Ogg Vorbis by `scripts/prepare_web_assets.py` |
| `web/samples/growlybass_*.ogg` (14 files) | Growlybass, Karoryfer Samples (github.com/sfzinstruments/karoryfer.growlybass, commit 4f48326) | CC0 1.0 | Cut and converted by `scripts/prepare_web_assets.py`; loaded when a take uses them |
| `web/samples/wartuba_*.ogg` (9 files) | War Tuba, Karoryfer Samples (github.com/sfzinstruments/karoryfer.war-tuba, commit 5b62dd6) | CC0 1.0 | Cut and converted by `scripts/prepare_web_assets.py`; loaded when a take uses them |
| `web/samples/{vibraphone,wineglass,framedrum,cajon,oceandrum}_*.ogg` (21 files) | Versilian Community Sample Library (github.com/sgossner/VCSL, commit c1ea7bc, retrieved 2026-11-30) | CC0 1.0 | Cut, levelled between the ears and converted by `scripts/prepare_web_assets.py`; loaded when a take uses them |
| `web/samples/kit_*.ogg` (30 files) | Big Rusty Drums, Karoryfer Samples (github.com/sfzinstruments/karoryfer.big-rusty-drums, commit f07ce00) | CC0 1.0 | Microphones summed, cut, levelled and converted to Ogg Vorbis by `scripts/prepare_web_assets.py`; loaded when a take uses them |
| `web/synth.js`, the organ partials in `web/engine_b.js` | The Sound Channel Brewer's synth deck, by the same author as this project | Apache-2.0 (this project) | Copied in from the author's own earlier code |

## Third-party code in `web/vendor/`

| Folder | What | Version | Licence |
|---|---|---|---|
| `web/vendor/vega/` | Vega, Vega-Lite, vega-interpreter and vega-util (University of Washington Interactive Data Lab) | vega 6.4.0, vega-lite 6.5.0, vega-interpreter 2.3.2, vega-util 2.1.3 | BSD-3-Clause; licence files beside the code |
| `web/vendor/terrio/` | terrio-js, the WebAssembly build of terrio (Qiusheng Wu and the terrio contributors) | commit `92be754d` (v0.10.0) | MIT; `LICENSE`, `NOTICE` and `LICENSE-THIRD-PARTY.md` beside the code |

The Rust dependencies and their licences are in `Cargo.lock`. `cargo deny check licenses` checks them against `deny.toml`.
