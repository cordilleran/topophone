# The data utility (`sgu`)

A desktop tool that makes source files the studio opens, and checks them the way the studio will. It is its own Cargo workspace, so the studio's build does not grow; it reads files and runs the engine through the studio's own crates, so the two cannot disagree.

```
cargo build --offline --release            # in utility/
sgu check <source files> [--json]          # will the studio open these, by which step, and what is wrong
sgu reduce <recipe.json> [--json]          # a grid or a source file to a checked sg-source-json/2 file
sgu table <csv or tsv> [--decimal point|comma] [--json]   # what the studio's table reader sees, and what it would ask
sgu import <table> <answers.json> <out.json>               # the studio's converter: a long table and its answers to a source file
```

A recipe (`sg-recipe/1`) names the input (a netCDF or Zarr grid with its variable, or a source file), an optional window (`from`, `to`), places for a grid (`point`: the nearest cell; `box`: the cos-latitude weighted mean, a step kept where `min_coverage` of the box had a value), the step (`by`: day, week from Monday, month, year) and statistics (`mean`, `median`, `sum`, `lowest`, `highest`, `last`, `count`, `p1` to `p99`, `trim1` to `trim49`, `mad`, `iqr`), the least values a period needs (`min_count`), and the output (id, path, licence, credit, address). Every made variable carries `made`, `method` and `inputs`; nothing is filled; a bearing has no mean.

`sgu table` runs the reader the studio's import will use (`sg-core` `table`): delimiter, decimal mark, each column's numbers, gaps, texts and date forms, and what the file cannot say (a comma that may separate thousands, a date that may be day or month first, a repeated far-off value that may be a missing-value code, a column that never falls, a longitude whose sign differs from the rest, a compass bearing). It writes nothing.

Grids are read in time chunks: 30 years of hourly values over 100 by 100 cells (10.5 GB, invented) reduce in about 40 s at a peak of about 250 MB.

Tests: `cargo test --offline --release` (numpy agreement on an invented grid, agreement with the engine's own periods, same bytes on a rerun, refusals, the page's limits read from the page). Fixtures: `scripts/make_fixtures.py`, invented data only. The studio opens a written file in its own test: `python3 -I scripts/test_own.py out/x --files <file>` from the repository root.
