#!/bin/bash
# The workbench gates: bash scripts/check_workbench.sh
# 1. sg shape through the Session writes the spike's score.json byte for byte (tests/golden-3fc74d6).
# 2. sg-score/3: every heard event equals the spike's (scripts/check_events.py).
# 3. The second piece kind runs from source to charts on the synthetic river.
# 4. Lift gate: each piece plan written as a take sounds as the piece (scripts/check_takes.py).
# 5. The Godbout count take's hits against the song's rules (scripts/check_godbout_hits.py).
# Exits non-zero on any failure.
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd); cd "$ROOT"
# Build output and scratch: the container's /target and /work when present, else under the repo.
T=${CARGO_TARGET_DIR:-$([ -d /target ] && echo /target || echo "$ROOT/target")}
W=${SG_WORK:-$([ -d /work ] && echo /work || echo "$ROOT/out")}; export SG_WORK=$W
mkdir -p "$W"
cargo build --release --offline --locked -q -p sg-cli
O=$W/check_workbench; rm -rf "$O"; mkdir -p "$O"
G=tests/golden-3fc74d6
for p in plan plan_cast3 plan_dronelevel; do
  for src in data/kettle2e.nc data/kettle2e.zarr; do
    $T/release/sg shape "$src" data/kettle2e_stations.json data/$p.json "$O/shape/$p" 2>"$O/shape.stderr"
    cmp "$O/shape/$p/score.json" "$G/$p.score.json" || { echo "FAIL byte parity $p from $src"; exit 1; }
  done
done
echo "ok   byte parity: 3 plans x netCDF and Zarr"
$T/release/sg batch data/batches/snow.json "$O/snow" 2>"$O/snow.stderr"
python3 -I scripts/check_events.py $G/plan.score.json "$O/snow/score3_plan.json" $G/plan_cast3.score.json "$O/snow/score3_plan_cast3.json" $G/plan_dronelevel.score.json "$O/snow/score3_plan_dronelevel.json" > "$O/events.jsonl" || { cat "$O/events.jsonl"; echo "FAIL event projection"; exit 1; }
echo "ok   event projection: 3 plans (sg-score/3 against sg-score/2)"
$T/release/sg batch data/batches/river-fixture.json "$O/river" 2>"$O/river.stderr"
python3 -I - "$O" <<'PY'
import json, sys
o = sys.argv[1]
s = json.load(open(f"{o}/river/score3_wy2024.json"))["score"]
assert s["plan_kind"] == "daily_series/1" and len(s["bars"]) == 366, "river bars"
assert json.load(open(f"{o}/river/chart_profile.json"))["charts"][0].endswith(".coverage"), "coverage first"
b = json.load(open(f"{o}/snow/describe_1992_blind.json"))["words"]
assert "%" not in b, b
assert json.load(open(f"{o}/snow/chart_apr1_blind.json"))["text"]["values"] == "", "blind chart values"
assert json.load(open(f"{o}/snow/score3_plan.json"))["cast_check"]["cast_leads"] is True, "cast check flags the full plan"
assert json.load(open(f"{o}/snow/score3_plan_cast3.json"))["cast_check"]["cast_leads"] is False, "cast check clears the constant cast"
print("ok   river piece, coverage-first profile, blind words, cast check (plan flagged, cast3 clear)")
PY
$T/release/sg batch data/batches/takes.json "$O/takes" 2>"$O/takes.stderr"
python3 -I scripts/check_takes.py "$O/takes" > "$O/takes.jsonl" || { cat "$O/takes.jsonl"; echo "FAIL lift gate"; exit 1; }
echo "ok   lift gate: 5 plans as takes sound as their pieces (scripts/check_takes.py)"
$T/release/sg batch data/batches/godbout.json "$O/godbout" 2>"$O/godbout.stderr"
python3 -I scripts/check_godbout_hits.py data/godbout_aifs_20261016.json "$O/godbout/counts.json" > "$O/godbout.jsonl" || { cat "$O/godbout.jsonl"; echo "FAIL Godbout hit counts"; exit 1; }
echo "ok   Godbout: hits on 61 bars equal the song's rules, but the one known rain bar (scripts/check_godbout_hits.py)"
