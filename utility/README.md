# The data utility (`sgu`)

A desktop tool that makes source files the studio opens, and checks them the way the studio will. It is its own Cargo workspace, so the studio's build does not grow; it reads files and runs the engine through the studio's own crates, so the two cannot disagree.

It needs Rust 1.99 or newer to build, and Python 3.10 or newer with numpy for components (the fitter). It is tested with Python 3.13 and numpy 2.5.

```
cargo build --release                      # in utility/; the first build fetches its crates
cargo build --offline --release            # later builds, or with the crates already fetched
sgu check <source files> [--json]          # will the studio open these, by which step, and what is wrong
sgu reduce <recipe.json> [--json]          # a grid or a source file to a checked sg-source-json/2 file
sgu derive <recipe.json> [--json]          # a field made by a stated rule: a river's or a lake's phase, or a held outflow
sgu table <csv or tsv> [--decimal point|comma] [--json]   # what the studio's table reader sees, and what it would ask
sgu import <table> <answers.json> <out.json>               # the studio's converter: a long table and its answers to a source file
sgu pack <out.sgpack.json> --title <title> <source files> # sources to one pack the studio opens on its own
sgu sun --sites <file or 'lat,lon;lat,lon'> --start <date[Thh:mm]> --end <date[Thh:mm]> --step <minutes|hour|day> --out <file> [--id <id>] [--daylength <file>]   # computed sun altitude (and day length) by site
```

A recipe (`sg-recipe/1`) names the input (a netCDF or Zarr grid with its variable, or a source file), an optional window (`from`, `to`), places for a grid (`point`: the nearest cell; `box`: the cos-latitude weighted mean, a step kept where `min_coverage` of the box had a value), the step (`by`: day, week from Monday, month, year) and statistics (`mean`, `median`, `sum`, `lowest`, `highest`, `last`, `count`, `p1` to `p99`, `trim1` to `trim49`, `mad`, `iqr`), the least values a period needs (`min_count`), and the output (id, path, licence, credit, address). Every made variable carries `made`, `method` and `inputs`; nothing is filled; a bearing has no mean.

`sgu derive` takes a recipe (`sg-derive/1`: `rule` `river_phase/1`, the input source file with its discharge variable, its ice flag variable and its site, a window `from` and `to`, the output). The rule is the Water Year Rings song's, which picks a four-chord loop by the river's phase. It writes two fields, as codes 1 dormant, 2 rising, 3 peak, 4 recession, 5 low (the codes and labels are in the field's `labels`): `river_phase` (each day) and `river_phase_bar` (each day carries its bar's phase; a bar is 3 days, and a run under 6 bars is absorbed into the run before it, as the song does). A day whose phase needs a missing value is a gap, a bar with a gap day is a gap, and the rule runs on each stretch of bars between gaps; nothing is filled. Each field says `made`, `rule`, `method` and `inputs`, and the file's `about` states the rule in full. The share of the peak is the window's own, so the window must be the year the song plays. The fixture is `scripts/make_phase_fixtures.py` (invented river, numpy reference).

Two more rules are the Okanagan song's. `lake_phase/1` reads a lake's daily level, in metres (another unit is refused), and writes `lake_phase` and `lake_phase_bar`, codes 1 winter, 2 filling, 3 full, 4 drawdown: filling when the 7-day mean level rises more than 0.4 cm a day, else full when the level is above 0.85 of the way from the window's lowest to its highest, else drawdown when it falls more than 0.25 cm a day, else winter; bars as for the river, with a least run of 8 bars unless the recipe says otherwise. `held_flat/1` reads an outflow and writes `held_flat` and `held_flat_bar`, codes 0 moving, 1 held: a day is held when the range of the 15 days centred on it (fewer at the window's ends) is under 0.06 of their mean, and a bar is held when more than half its days are; it takes no `min_run`. Only `river_phase/1` reads a flag. In each, a day that needs a missing value is a gap, as is a day whose 15 days have a mean of 0 or below, and a bar with a gap day. The fixture (an invented lake and dam, numpy reference) is made by the same script. The Water Year Rings fields for 2023-10-01 to 2024-09-30 are in `web/data/rings/`, with their recipes; each agrees with its song on all 122 bars.

`sgu table` runs the reader the studio's import will use (`sg-core` `table`): delimiter, decimal mark, each column's numbers, gaps, texts and date forms, and what the file cannot say (a comma that may separate thousands, a date that may be day or month first, a repeated far-off value that may be a missing-value code, a column that never falls, a longitude whose sign differs from the rest, a compass bearing). It writes nothing.

`sgu sun` writes a computed source: the sun's altitude in degrees above the horizon, by site and time step (UTC, the end instant not included), from NOAA's low-precision solar position (Meeus, ch. 25), written in the utility, no new crate. Each field says it is computed, not observed, and names the method; it is the geometric altitude of the sun's centre, with no refraction and no terrain. Sites come from a list, a JSON array of `{id, name, lat, lon}`, a source file, or lines of `lat,lon`. With `--daylength` it also writes hours above -0.833 degrees (sunrise and sunset) per site per day, from solar midnight to solar midnight; 24 and 0 are polar day and night, and the file's `about` counts those days. The file passes `sgu check`; it warns when the steps exceed the take's 8,192. Against the Meridian song's `solar.py`, sunrise and sunset agree within 2 minutes at 13 latitudes on the four 2026 solstice and equinox dates, except sunsets at 75 degrees on the equinoxes (3.2 minutes: solar.py holds one declination per day). Against `data/okanagan_daylength_2010_2024.json` it is longer by 0.26 h on average at 49.6 N (refraction and the sun's half-width; that source has neither).

Grids are read in time chunks: 30 years of hourly values over 100 by 100 cells (10.5 GB, invented) reduce in about 40 s at a peak of about 250 MB; the same grid to six weekly components takes about 7 minutes at a peak of 1.3 GB.

## Components: many series as a few voices

A recipe with a `components` block turns many series (the sites of a source file's variable, or every cell of a grid) into principal components or groups. The work is split so that each part is done where it is done best:

1. `sgu` **prepares** the anomalies: an optional log (of each value, before the fit step is made, so a daily value is a mean of logs), the fit step (day, week or month, made with mean or median, a week needing 4 days and a month 20), a climatology over a base period of at least 10 years (by day of year over a centred window of an odd number of days, by week of year, or by month), a scale (`covariance`, `correlation`, or `seasonal-correlation`: each series divided by its spread at that time of year), and `sqrt(cos latitude)` weights for cells. The day of the year counts a 365-day year: in a leap year 29 February shares 28 February's day, so 1 March is always day 60.
2. **The fitter**, `fit/sgu_fit.py` (Python, numpy only), finds the weights. `sgu` runs it itself, with one thread for the linear algebra. It looks for the fitter at `SGU_FIT`, then at `fit/sgu_fit.py` beside the `sgu` executable, then beside the utility's sources; `SGU_PYTHON` names the interpreter (default `python3`). For each component it writes the share of the variance with a 95% North's-rule interval and a 90% bootstrap interval (whole years resampled, a fixed seed), whether it is separated from its neighbour, and its sign rule in words; the words name which interval the bracket is. A bootstrap that did not run (none asked for, under 5 years of fit steps, or k-medoids) is recorded as 0 draws with the reason. Beside the weights it writes the loadings as CSV and as a markdown table.
3. `sgu` **applies** the weights to every step and summarises each score by `by` and `stats` (a mean, a median, percentiles, MAD or IQR; never a sum). The spread within each period becomes a field of its own. A score has no units on a correlation scale; on the covariance scale it carries the input's units (`log of` them after the log transform).

```json
"components": {"of": "sites", "series": ["A", "B", "C"], "transform": "log", "fit_step": "day",
  "anomaly": {"against": "day-of-year", "window_days": 31, "base": ["1991-01-01", "2020-12-31"]},
  "scale": "seasonal-correlation", "fit_on": "base", "method": "pca", "keep": 3, "anchor": "A"}
```

- `method`: `pca` or `kmedoids` (groups on 1 minus correlation, each the mean of its members and named by its medoid, a real series). `keep` is 1 to 6 components, or 2 to 6 groups. k-medoids takes no `anchor` or `boot` (a group's sign is its members' mean, and groups are not bootstrapped) and at most 2000 series; a group of one has a silhouette of 0.
- `fit_on`: `base` (the default) fits on the base period and applies the weights to every step, so adding a year never changes the past; `all` fits on every step.
- `anchor`: a series id, `[lat, lon]` (the nearest series on the sphere that has both), or `east`, `west`, `north` or `south`. Without one, a component is positive with the mean of all the series where it follows that mean (correlation of at least 0.25); otherwise its words say the sign is arbitrary.
- `fitted`: a weights file (`sg-weights/1`) to apply instead of fitting. It is refused if it was fitted with another method, on other series or on data prepared another way, if it holds another number of components than `keep`, or if a component's name or a group's medoid is not one it could have. The method words then say "weights from" the file, with the fit steps the file records.
- `min_coverage` (default 0.9): a series with less of the base period is dropped and named, with the dates it has. The base period's steps are counted from the calendar, not from the record, so a record that starts late is judged against the whole base period. A series kept must also have values across at least 10 years of the base period, give or take one fit step at either end; one that does not is refused by name, with its dates. `min_complete` (default 0.7): with fewer complete fit steps, the recipe is refused and the series that cost the most are named.
- Too few steps: the fitter needs at least 30 complete fit steps. Sites need three per series as well. Grid cells move with their neighbours, so for cells 30 complete steps is the rule: with at most six components kept, 30 steps hold them several times over. A series that has the same value at every fit step is refused by name.
- `region` (cells): a box of cell centres; a span of 360 degrees or more is every longitude. `keep_anomalies`: keep the prepared anomalies (`<out>.anomalies.json` and `.f64`) beside the output. Otherwise they are written only for the fitter and removed after it, and a refused run leaves none.

The licence and credit are checked before any work on a grid, whose must be named in `output`. A source file's own are carried when it has them, checked after the file is prepared and before the fit.

Defaults: `seasonal-correlation` and equal weights for sites; `covariance` and cos-latitude weights for cells. A component is a pattern of co-variation, not a process: its words never name a cause.

## Tests

`cargo test --offline --release` checks:

- numpy agreement on an invented grid, and on the prepared anomalies and projected scores of invented gauges and an invented Zarr grid;
- agreement with the engine's own periods;
- the fitter recovering planted patterns and groups;
- the same bytes on a rerun;
- refusals, including a record that starts late against its base period, an even window, a weights file of another method or with a bad component name or medoid, and a grid without a licence (refused before the fitter runs);
- scores in the input's units on the covariance scale, a region around the whole globe, and no anomalies left behind by a fitted or a refused run;
- the page's limits, read from the page;
- pack ids as the page makes them;
- the sun against `solar.py`'s values (`tests/fixtures/solar_py_expected.json`) and against the existing day-length source.

The components tests need Python with numpy (`SGU_PYTHON`, default `python3`), and they fail if it is missing rather than skip. `python3 -I fit/test_fit.py` checks the fitter on its own:

- recovery within 5 degrees and 2 points of share;
- a pair of equal variance flagged as not separated (observed in 10 of 10 seeds; the test requires at least 8), with no false flags;
- dipole signs, with an anchor by id, by half and by place;
- groups, and a group of one with a silhouette of 0;
- the bootstrap draws recorded as run, and the words naming the interval;
- refusals: too many or too few components, a malformed anchor, a flat series, too few steps, k-medoids with an anchor or over 2000 series, a short values file;
- the effective sample size and North's interval at their edges.

Fixtures, all invented: `scripts/make_fixtures.py` and `scripts/make_component_fixtures.py` (numpy only). From the repository root, `python3 -I scripts/test_own.py out/x --files <file>` opens a written file in the studio's own test.
