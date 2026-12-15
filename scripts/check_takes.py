"""Lift gate: a piece plan written as a take (plan.lift) must sound as the piece.
For each pair of score.build outputs: notes (t, dur, midi, vel, pan, kind) as multisets, with times
equal to 1e-9 s and the rest exact; drone and texture exact; bars (label, t, values, coverage,
summary), baselines, duration and the cast check exact; the describe words for one bar exact.
Prints one JSON line per pair, with how many note times are bit-identical. Exits 1 on any miss.
  python3 -I scripts/check_takes.py <batch outdir>"""
import json, sys

PAIRS = ["plan", "plan_cast3", "plan_dronelevel", "wy2024", "wy2024_year"]
WORDS = [("plan", 43), ("wy2024", 230)]

def notes(s):
    # Voice, bar and brightness too: a note heard right on the wrong voice is a miss.
    return sorted(((n["t"], n["dur"], n["midi"], n["vel"], n["pan"], n["kind"], n["voice"], n["bar"], n.get("bright")) for n in s["notes"]),
                  key=lambda x: (x[0], x[2], x[4], x[5]))

if len(sys.argv) != 2:
    sys.exit(__doc__)
o, bad = sys.argv[1], 0
for p in PAIRS:
    a = json.load(open(f"{o}/piece_{p}.json"))
    b = json.load(open(f"{o}/take_{p}_score.json"))
    sa, sb = a["score"], b["score"]
    na, nb = notes(sa), notes(sb)
    same_n = len(na) == len(nb) and all(abs(x[0] - y[0]) < 1e-9 and x[1:] == y[1:] for x, y in zip(na, nb))
    exact_t = sum(x[0] == y[0] for x, y in zip(na, nb))
    dmax = max((abs(x[0] - y[0]) for x, y in zip(na, nb)), default=0.0)
    dr = lambda s: [(d["t"], d["dur"], d["midi"], d["level"], d.get("bright")) for d in s["drone"]]
    tx = lambda s: [(x["t"], x["dur"], x["env"], x.get("bar")) for x in s["texture"]]
    drone, tex = dr(sa) == dr(sb), tx(sa) == tx(sb)
    keys = ("label", "t", "values", "coverage", "summary")
    bars = [[x[k] for k in keys] for x in sa["bars"]] == [[x[k] for k in keys] for x in sb["bars"]]
    rest = sa["baselines"] == sb["baselines"] and sa["duration"] == sb["duration"] and a["cast_check"] == b["cast_check"]
    ok = same_n and drone and tex and bars and rest and sb["schema"] == "sg-score/5"
    print(json.dumps({"pair": p, "notes": len(na), "notes_equal": same_n, "t_bit_identical": exact_t, "max_dt": dmax,
                      "drone_equal": drone, "texture_equal": tex, "bars_equal": bars, "rest_equal": rest,
                      "tracks": [t["id"] for t in sb["tracks"]], "ok": ok}))
    bad += not ok
for p, bar in WORDS:
    wa = json.load(open(f"{o}/describe_piece_{p}.json"))
    wb = json.load(open(f"{o}/describe_take_{p}.json"))
    ok = wa == wb
    print(json.dumps({"words": p, "bar": bar, "equal": ok}))
    bad += not ok
# The take documents the page and the batches load are the lift's output, not hand edits.
root = __import__("pathlib").Path(__file__).resolve().parent.parent
cat = json.loads((root / "web/data/catalogue.json").read_text(encoding="utf-8"))
docs = sorted({p["name"] for e in cat["entries"] for p in e.get("plans", []) if p["name"].startswith("take_")})
assert docs, "the catalogue names no take"
for n in docs:
    # A lifted take must equal the lift; a hand-made take (the fused take) the same in both places.
    import os
    if os.path.exists(f"{o}/{n}.json"):
        want = json.load(open(f"{o}/{n}.json"))
        want.pop("kind", None)
    else:
        want = json.loads((root / "data" / f"{n}.json").read_text(encoding="utf-8"))
    ok = all(json.loads((root / d / f"{n}.json").read_text(encoding="utf-8")) == want for d in ("data", "web/data"))
    print(json.dumps({"document": n, "equals_source": ok}))
    bad += not ok
sys.exit(1 if bad else 0)
