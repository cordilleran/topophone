#!/bin/bash
# Builds sg-web for the page and writes the page's inputs from the CLI. Needs the Rust toolchain,
# the wasm32 target, wasm-bindgen-cli 0.2.129 and wasm-opt (docs/dev/BUILDING.md).
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd); cd "$ROOT"
# Build output and scratch: the container's /target and /work when present, else under the repo.
T=${CARGO_TARGET_DIR:-$([ -d /target ] && echo /target || echo "$ROOT/target")}
W=${SG_WORK:-$([ -d /work ] && echo /work || echo "$ROOT/out")}; export SG_WORK=$W
mkdir -p "$W"
s=$(date +%s)
cargo build --offline --locked --profile wasm-release --target wasm32-unknown-unknown -p sg-web 2>&1 | grep -E '^(error|warning)|Finished'
wasm-bindgen --target web --out-dir web/pkg --out-name sg_web $T/wasm32-unknown-unknown/wasm-release/sg_web.wasm
wasm-opt -Oz --enable-bulk-memory --enable-nontrapping-float-to-int --enable-sign-ext --enable-mutable-globals --enable-reference-types --enable-multivalue -o web/pkg/sg_web_bg.wasm web/pkg/sg_web_bg.wasm
echo "build_s=$(( $(date +%s) - s ))"; ls -l web/pkg/*.wasm
# The page's inputs from the CLI: the render spec, and the CLI's score.build for the parity check.
cp data/render.json web/data/render.json
cp data/voices.json web/data/voices.json
cp data/kit.json web/data/kit.json
# The Snow Course source (netCDF and Zarr) the page reads.
cp data/kettle2e.nc web/data/kettle2e.nc
rm -rf web/data/kettle2e.zarr && cp -r data/kettle2e.zarr web/data/kettle2e.zarr
cargo build --offline --locked --release -q -p sg-cli
rm -rf $W/web_cli && $T/release/sg batch data/batches/snow.json $W/web_cli/spike
mkdir -p web/data/cli && cp $W/web_cli/spike/score3_*.json web/data/cli/
# Every catalogue entry: its batch run natively, for the workbench page's parity check.
python3 -I scripts/web_inputs.py $T/release/sg
ls -l web/data/cli
