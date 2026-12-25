#!/bin/bash
# The page checks, by how far the change reaches:
#   scripts/check.sh quick [pack]   the sound, then one pack, about a minute and a half: after an edit to the page
#   scripts/check.sh full           the sound, every pack and the bench: before a merge
#                                   (the bench needs the sg binary: SG, or target/release/sg)
#   scripts/check.sh release        full, with the roll export and the accessibility check: before a push
# The Rust gates (fmt, clippy, tests, check_workbench.sh) take half a minute and always run apart
# from these. Writes to out/check/. Exits non-zero on any failure.
set -euo pipefail
cd "$(dirname "$0")/.."
tier=${1:-quick}; O=out/check; mkdir -p "$O"
run() { local n=$1; shift; if "$@" > "$O/$n.log" 2>&1; then echo "ok   $n"; else echo "FAIL $n ($O/$n.log)"; tail -5 "$O/$n.log"; return 1; fi; }
run sound python3 -I scripts/test_sound.py "$O/sound"
run covariates python3 -I scripts/test_covariates.py "$O/covariates"
if [ "$tier" = quick ]; then run voices python3 -I scripts/test_voices.py "$O/voices" --packs "${2:-superior}"; run quick python3 -I scripts/test_studio.py "$O/quick" --packs "${2:-superior}"; run own python3 -I scripts/test_own.py "$O/own"; run chords python3 -I scripts/test_chords.py "$O/chords"; exit; fi
[ "$tier" = full ] || [ "$tier" = release ] || { sed -n 2,6p "$0"; exit 2; }
SG=${SG:-target/release/sg}
if [ ! -x "$SG" ]; then
  if [ "$tier" = release ]; then echo "FAIL link (no sg binary: set SG, or run scripts/check_workbench.sh)"; exit 1; fi
  echo "skip link (no sg binary: set SG, or run scripts/check_workbench.sh)"; SG=
fi
roll=(); [ "$tier" = release ] && roll=(--roll)
pids=(); bad=0
# Each job has its own process group, so a stopped run takes its browsers and servers with it.
set -m; trap 'for p in "${pids[@]}"; do kill -- "-$p" 2>/dev/null || true; done' EXIT; trap 'exit 130' INT TERM
# Grouped so each group takes about as long as the others.
run workbench python3 -I scripts/test_workbench_page.py "$O/workbench" & pids+=($!)
# Every pack in the catalogue with a take, read from it, so a new pack is tested without an edit here;
# at most four studio runs at once, beside the other page tests.
mapfile -t packs < <(python3 -I -c 'import json; print("\n".join(x["id"] for x in json.load(open("web/data/catalogue.json"))["entries"] if any(p["kind"] == "take/1" for p in x.get("plans", []))))')
# A failed read leaves the list empty, which would skip every studio test without a failure.
[ "${#packs[@]}" -gt 0 ] || { echo "FAIL packs: no pack with a take read from web/data/catalogue.json"; exit 1; }
run phone python3 -I scripts/test_phone.py "$O/phone" & pids+=($!)
run own python3 -I scripts/test_own.py "$O/own" & pids+=($!)
run partial python3 -I scripts/test_partial.py "$O/partial" & pids+=($!)
run pace python3 -I scripts/test_pace.py "$O/pace" & pids+=($!)
run often python3 -I scripts/test_often.py "$O/often" & pids+=($!)
run chords python3 -I scripts/test_chords.py "$O/chords" & pids+=($!)
run figure python3 -I scripts/test_figure.py "$O/figure" & pids+=($!)
run cost python3 -I scripts/test_cost.py "$O/cost" & pids+=($!)
run inspector python3 -I scripts/test_inspector.py "$O/inspector" & pids+=($!)
run edits python3 -I scripts/test_edits_panel.py "$O/edits" & pids+=($!)
run voices python3 -I scripts/test_voices.py "$O/voices" & pids+=($!)
if [ -n "$SG" ]; then run link python3 -I scripts/test_link.py "$O/link" "$SG" & pids+=($!); fi
if [ -n "$SG" ]; then run noise python3 -I scripts/test_noise.py "$O/noise" "$SG" & pids+=($!); fi
if [ -n "$SG" ]; then run replay python3 -I scripts/test_replay.py "$O/replay" "$SG" & pids+=($!); fi
for p in "${pids[@]}"; do wait "$p" || bad=1; done; pids=()
for g in "${packs[@]}"; do
  run "studio-$g" python3 -I scripts/test_studio.py "$O/$g" --packs "$g" "${roll[@]}" & pids+=($!)
  if [ "${#pids[@]}" -ge 4 ]; then for p in "${pids[@]}"; do wait "$p" || bad=1; done; pids=(); fi
done
for p in "${pids[@]}"; do wait "$p" || bad=1; done; pids=()
# Playwright is pinned: an unpinned run takes the newest, whose browsers may not be installed
# (0.4.1's release check). SG_PLAYWRIGHT names another version, one whose browsers you have.
if [ "$tier" = release ]; then run axe uv run -q --no-project --with "playwright==${SG_PLAYWRIGHT:-1.65.3}" --with axe-playwright-python python scripts/axe_studio.py web "$O/axe.json" || bad=1; fi
exit $bad
