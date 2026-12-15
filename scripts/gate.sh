#!/bin/bash
# The Rust gates and the page build, stopping at the first failure:
#   RB_BOX=<box> RB_RUN=<its run script> bash scripts/gate.sh     in a build container
#   bash scripts/gate.sh                         with the tools on this machine
# fmt, clippy, the Rust tests, the workbench gates, the page build, the docs, page neutrality, the table script's refusals.
# Prints GATE GREEN only when every one passed.
set -euo pipefail
cd "$(dirname "$0")/.."
steps='set -euo pipefail; find crates -name "*.rs" -exec touch {} +; cargo fmt --all --check; cargo clippy --offline --locked --all-targets -- -D warnings; cargo test --offline --locked; bash scripts/check_workbench.sh; bash scripts/build_web.sh; python3 -I scripts/check_docs.py'
if [ -n "${RB_BOX:-}" ]; then
  RB_SRC=$PWD "${RB_RUN:?set RB_RUN to the run script of your build box}" "$RB_BOX" bash -c "cd /src; $steps"
else
  bash -c "$steps"
fi
python3 -I scripts/check_page_neutral.py --selftest
python3 -I scripts/table_to_source.py --selftest
echo "GATE GREEN $(git rev-parse --short HEAD) $(git status --porcelain . | wc -l) files changed"
