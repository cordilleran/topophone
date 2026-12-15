#!/bin/bash
# Writes the public source tree: the committed files at HEAD, plus the large files this repo
# keeps out of git (samples, vendored libraries, the CanSWE subset, the basemap), each listed
# below with its licence in DATA-LICENSES.md. Usage: bash scripts/release_tree.sh <empty dir>
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd); cd "$ROOT"
OUT=${1:?usage: release_tree.sh <empty dir>}
mkdir -p "$OUT"; [ -z "$(ls -A "$OUT")" ] || { echo "release_tree: $OUT is not empty"; exit 1; }
[ -z "$(git status --porcelain -- .)" ] || { echo "release_tree: commit first (the tree is HEAD)"; exit 1; }
git archive --format=tar HEAD -- . | tar -x -C "$OUT"
# The first prototype page, its style and its test stay out of the public tree; nothing may name them.
# scripts/build_deck.py reads the web/ files on the next line and leaves them out of its studio copy too.
rm -f "$OUT"/web/spike.html "$OUT"/web/spike.js "$OUT"/scripts/test_spike_page.py "$OUT"/web/style.css
sed -i 's/, `test_spike_page.py`//' "$OUT/scripts/README.md"
SHIP=(data/kettle2e.nc data/kettle2e.zarr web/samples web/vendor web/data/basemap.png web/data/basemap_1x.png)
for p in "${SHIP[@]}"; do
  [ -e "$p" ] || { echo "release_tree: missing $p"; exit 1; }
  mkdir -p "$OUT/$(dirname "$p")"; cp -r "$p" "$OUT/$p"
done
# In the public tree these files are committed, so they leave .gitignore.
python3 -I - "$OUT/.gitignore" <<'PY'
import sys
p = sys.argv[1]; drop = {"data/*.nc", "data/*.zarr/", "web/vendor/", "web/samples/", "web/data/basemap*.png"}
lines = [l for l in open(p).read().splitlines() if l.strip() not in drop]
open(p, "w").write("\n".join(lines) + "\n")
PY
(cd "$OUT" && find "${SHIP[@]}" -type f -print0 | sort -z | xargs -0 sha256sum) > "$OUT/RELEASE-FILES.sha256"
! grep -rnE "test_spike_page|spike\.(html|js)" "$OUT" --include=*.md --include=*.py --include=*.sh --include=*.js --include=*.html --include=*.css --exclude=release_tree.sh || { echo "release_tree: a file still names the prototype page"; exit 1; }
echo "release_tree: $(find "$OUT" -type f | wc -l) files, $(du -sh "$OUT" | cut -f1) in $OUT"
