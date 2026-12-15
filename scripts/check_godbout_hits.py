"""The hit counts of a compiled Godbout count take against the song's own rules, recomputed from the
running totals as the song does (unrounded differences): one line a layer, exit 1 on any bar that
differs, except one. At bar 52 the rain is exactly 0.1 mm and the song asks for more than 0.1: its
unrounded difference is 0.1000000000000005, so it plays 3 hits; the take reads 0.1 and rests.
Usage: python3 -I scripts/check_godbout_hits.py <source.json> <score.build output.json>"""
import json
import sys
from collections import Counter
from pathlib import Path

if len(sys.argv) != 3:
    sys.exit(__doc__)
A = json.loads(Path(sys.argv[1]).read_text(encoding="utf-8"))["arrays"]
doc = json.loads(Path(sys.argv[2]).read_text(encoding="utf-8"))
S = doc.get("score", doc)
clip = lambda x, lo, hi: int(min(max(round(x), lo), hi))  # noqa: E731
lerp = lambda x, a, b, lo, hi: lo + (min(max(x, a), b) - a) / (b - a) * (hi - lo)  # noqa: E731
diff = lambda v: [0.0] + [max(y - x, 0) for x, y in zip(v, v[1:], strict=False)]  # noqa: E731
rain, snow = diff(A["rain_total"]), diff(A["snow_total"])
KNOWN = {("logs", 52): (3, 0)}
want = {
    "congas": [clip(lerp(w, 0, 40, 3, 9), 3, 9) for w in A["wind10"]],
    "logs": [clip(3 + round(r * 1.5), 3, 9) if r > 0.1 else 0 for r in rain],
    "glock": [clip(3 + round(s), 3, 7) if s > 0.1 else 0 for s in snow],
    "pizz": [clip(lerp(w, 10, 100, 2, 8), 2, 8) for w in A["wind700"]],
}
tracks = [t["id"] for t in S["tracks"]]
got = Counter((tracks[n["track"]] if isinstance(n.get("track"), int) else n.get("track"), n["bar"]) for n in S["notes"])
nb, bad = len(S["bars"]), 0
if nb != 61 or len(A["time"]) != 61:
    sys.exit(f"expected 61 bars and 61 steps, got {nb} and {len(A['time'])}")
for k, w in want.items():
    g = [got[(k, b)] for b in range(nb)]
    same = sum(a == b for a, b in zip(w, g, strict=True))
    diffs = {(k, b): (x, y) for b, (x, y) in enumerate(zip(w, g, strict=True)) if x != y}
    bad += any(KNOWN.get(q) != v for q, v in diffs.items())
    print(json.dumps({"layer": k, "bars_equal": same, "of": nb, "hits": sum(g), "song_hits": sum(w)}))
print(json.dumps({"first": S["bars"][0]["label"], "last": S["bars"][-1]["label"]}))
sys.exit(bad > 0)
