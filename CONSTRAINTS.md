# Constraints

Read this before you change code. Do not weaken a rule to make a change pass. If a rule must change, change it in its own commit and say why.

Each rule has a check. The **Enforced** table names the command and when it runs. The changelog keeps the history of the numbers.

## Floor (always enforced)

- **No suppression comments.** No `#[allow(...)]`, `# noqa` or `eslint-disable`. The Rust crates have none. Two Python suppressions are older than this file: two `# noqa: E402` in `scripts/render_a.py` (imports after a path insert).
- **No skipped or deleted tests** without a reason in the commit message.
- **No secrets, tokens, personal emails or home paths** in tracked files.
- **Pinned dependencies.** `Cargo.lock` is committed. `wasm-bindgen = "=0.2.129"` matches the CLI that builds the page. terrio is pinned by git `rev`. A new third-party crate or JavaScript library needs a review first. Vega-Lite is the only chart library.
- **Gaps stay gaps.** No score, table or chart holds an interpolated or filled value. A missing survey or day is a rest and a blank.
- **Coverage is never heard as data.** Every `score.build` returns the cast check. A change to a mapping runs `scripts/check_render.py` on a render.
- **The engine does no I/O.** `sg-core`, `sg-timeseries`, `sg-score` and `sg-engine` read no file and make no request. The surfaces (`sg-cli`, `sg-web`) do, and hand arrays in. The project file never holds arrays, rows or scores.
- **One Session for every surface.** The CLI and the page call the same commands. The caller is fixed in Rust (`Cli`, `Web`, `Mcp`), never by an argument. `Mcp` runs the reviewed read-only commands and the agent edits (`take.op`, `take.undo`), never a change to a take's sources, id or origin. Every take edit is recorded in the take's log.
- **The bench binds loopback and a private network address only**, never every interface. A link post carries `X-SG-Link: 1` and comes from the same origin.
- **Values hidden means structure only.** With disclosure mode `blind` (shown as "Values hidden"), no command's words carry a value or a share: only labels, counts and coverage.
- **Outputs are finite and the same on every target.** Non-finite floats are refused. Serialized maps are `BTreeMap`. A diagnostic that uses a transcendental function is rounded before it is returned.
- **The page names no piece.** The studio's and workbench's JavaScript, HTML and CSS name no piece, source, variable or shaper kind. Drum names live only in `data/kit.json` and `web/synth.js`.

## Enforced

| Area | Rule | Command | Runs |
|---|---|---|---|
| Format and lints | clean, native and wasm32 | `cargo fmt --all --check && cargo clippy --all-targets -- -D warnings` | each change |
| Rust tests | all pass | `cargo test --offline --locked` | each change |
| Workbench gates | `sg shape` through the Session is byte-identical to `tests/golden-3fc74d6/` (netCDF and Zarr); every heard event of `sg-score/3` equals the spike's; the river fixture runs from source to chart; values-hidden words; the cast check flags `plan` and clears `plan_cast3` | `scripts/check_workbench.sh` | each change to a crate |
| Lift gate | each piece plan written as a take (`plan.lift`) sounds as the piece: notes (voice, bar, brightness), drone, texture, bars, baselines, duration, cast check and words are equal, with times to 1e-9 s | `scripts/check_takes.py` (in `check_workbench.sh`) | each change to a crate |
| Native and page parity | each plan's `score.build` in the page deep-equals the CLI's, score and cast check, on every catalogue entry | `scripts/test_workbench_page.py` | each change to `web/` or a crate |
| Studio page | headless Firefox at DPR 1 and 2, every pack: the page score equals the engine score; keys, focus and every control's name; edits and undo; values hidden hides every value; Strike, Carry, Follow and Swell; transforms, harmony, regions, drums and drones; terrio's wasm is not loaded at boot unless the pack reads netCDF; `web/geo.js` projects every site as terrio does, to 1 mm | `scripts/test_studio.py` | each studio change |
| Docs | every relative link in the Markdown resolves; every example take in `docs/examples/` compiles | `scripts/check_docs.py` | each change to docs or the take format |
| Page neutrality | the page code names no piece, source, variable or plan; a planted word and a planted structure must fail the check | `scripts/check_page_neutral.py --selftest` | each change to `web/` |
| Fused takes | a shaper on other steps lands through `align`, never interpolated; the words, panel and EDA speak for the bars' voices; page equals CLI on the fused take | `scripts/test_workbench_page.py` | each change |
| Live link | the bench, the page and `sg mcp` end to end: an agent's edit is heard in the page; the agent is refused a take's sources and `plan.set`; undo restores; the bench refuses a post without its header or from another origin | `scripts/test_link.py <out> <sg>` | each change to the link, page or MCP server |
| Roll | one HTML file plays from disk with no wasm and no network; one template (`web/roll_template.html`) for `scripts/roll.py` and the studio export; CSP inline-only, `base-uri` and `form-action` none; JSON with `<` and `>` escaped | `scripts/test_roll.py`; `scripts/test_studio.py` runs it per pack | each export change |
| Sources file | `scripts/build_sources.py` writes a GeoPackage that GDAL opens; every value equals the page's file; the same sources give the same bytes; a gap is a missing row | `python3 -I scripts/build_sources.py out/sg-sources.gpkg`; `ogrinfo -so` | each change to a pack's sources |
| Render spec | engine A rendered from `data/render.json` is byte-identical to the last render at the same seed; engine B's bar loudness correlates with A's (r ≥ 0.95); both readers refuse unknown keys and note kinds; `check_render.py` fails a non-finite, clipped or silent render | `scripts/render_a.py` then `cmp`; `scripts/check_render.py` | each render-spec or engine change |
| Data parity | terrio equals xarray; shaping equals pandas | `scripts/check_q1_and_shape.py` | each read or shaping change |
| Dependencies | licences and sources allowed; advisories only as in E1 | `cargo deny --offline check`, `cargo audit --no-fetch` | before a release |
| Accessibility | keyboard path and values-hidden marking on every entry at DPR 1 and 2; zero critical or serious axe violations | `scripts/test_workbench_page.py`, `scripts/test_studio.py`; `scripts/axe_studio.py` (7 packs, 11 UI states and 7 of the phone layout, Chromium and Firefox) | each change to `web/`; axe before a release and after a style change |

## Engines A and B

Engine B (the page) plays everything a score holds. Engine A (the offline WAV render) refuses what it cannot yet play, with a plain message: drum hits, breathing drones, pitched textures, the synth deck voices and notes that follow the data (Follow). Engine A ignores a note's `attack`. Calibrating A against B is on the roadmap.

## Measured, not enforced

| Metric | Now | Direction |
|---|---|---|
| sg-web wasm (wasm-opt -Oz) | 2,052 KB (0.4.3) | hold; 0.4.5 adds at most 54 KB |
| Studio boot transfer, a pack with no netCDF | 2.5 MB (no gzip) | down |
| Sampled voices loaded when used (25) and the sampled kit | 10.7 MB in all, 0.02 to 1.6 MB each; the kit 1.0 MB | hold |
| terrio wasm (netCDF/HDF5 and Zarr), loaded only for a netCDF or Zarr read | 15.6 MB, 5.9 MB gzipped | down (a multidim-only build) |
| Workbench page ready (headless Firefox, Snow Course) | about 370 ms netCDF, 440 ms Zarr | down |
| Engine B against A | bar dB r 0.96; B is 1.1 dB louder on average | toward a calibration record |

## Exceptions

| ID | Rule | Path | Reason | Expires |
|---|---|---|---|---|
| E1 | advisories | `Cargo.lock` | Inherited from terrio, native CLI only (none reach the page): advisories in `ruzstd` 0.8.3 (reached only through Zarr zstd, on the project's own data) and `zip` 8.6.0 (GitHub alerts 1 to 5: it enters only through `wbraster` 0.2.1's satellite sensor-bundle reader, which terrio never calls, so no zip archive is opened or extracted through it; terrio's own `zip` is 9.9.0, past every fix), and unsoundness warnings in `heapless` 0.8.0 (through `geo` and `rstar`; no code path here uses `Deque`, `FindMutView` or its `Drop`). Recheck at terrio's next release | 2027-02-28 |
| E2 | licences | `deny.toml` | IJG (permissive) and MPL-2.0 (terrio's eigensolver, file-level copyleft, used as a dependency only) are allowed | 2027-02-28 |
