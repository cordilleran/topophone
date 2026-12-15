"""Writes data/fixtures/model_pack.json: the Sound Channel Brewer's eight data models (pool.js MODELS,
11-28 copy) as one sg-source-json/1 source, one invented "site" per model, one value a day over
water year 2024 (2023-10-01 to 2024-09-30). (The models become a catalogue pack;
their teaching use stays with the Brewer). Every value is invented and seeded; nothing is measured.

The formulas are the Brewer's, with t the day's place in the year (0 to 1). The draws come from
mulberry32 (the Brewer's PRNG) at seed 1028 (its default), taken in a fixed order per day:
u, b, then two uniforms for one Box-Muller normal z. The order is this file's own, so a day's
value is not the Brewer's event of the same index; the shapes and their rules are the same.
  python3 -I scripts/make_model_pack.py"""
import json, math
from datetime import date, timedelta
from pathlib import Path

SEED, WALK_NODES = 1028, 128
START, DAYS = date(2023, 10, 1), 366


def mulberry32(seed):
    a = seed & 0xFFFFFFFF

    def imul(x, y):
        return (x * y) & 0xFFFFFFFF

    def r():
        nonlocal a
        a = (a + 0x6D2B79F5) & 0xFFFFFFFF
        t = a
        t = imul(t ^ (t >> 15), t | 1)
        t ^= (t + imul(t ^ (t >> 7), t | 61)) & 0xFFFFFFFF
        return ((t ^ (t >> 14)) & 0xFFFFFFFF) / 4294967296

    return r


def normal(a, b):
    return math.sqrt(-2 * math.log(1 - a)) * math.cos(2 * math.pi * b)


def clamp01(x):
    return min(1.0, max(0.0, x))


r = mulberry32(SEED)
phase = 2 * math.pi * r()
w = [0.0]
for _ in range(WALK_NODES):
    w.append(w[-1] + normal(r(), r()))
lo, hi = min(w), max(w)
wv = [0.05 + 0.9 * (x - lo) / ((hi - lo) or 1) for x in w]


def walk_at(f):
    p = clamp01(f) * WALK_NODES
    j = min(WALK_NODES - 1, math.floor(p))
    return wv[j] + (p - j) * (wv[j + 1] - wv[j])


MODELS = [  # id, name, formula (as words), rule
    ("uniform", "Uniform", "x = u", lambda d, t: d["u"]),
    ("normal", "Normal", "x = 0.5 + z/6", lambda d, t: clamp01(0.5 + d["z"] / 6)),
    ("skewed", "Skewed (exponential)", "x = -ln(1-u)/4", lambda d, t: clamp01(-math.log(1 - d["u"]) / 4)),
    ("bimodal", "Bimodal", "x = 0.25 or 0.75 (coin b) + z/14", lambda d, t: clamp01((0.25 if d["b"] < 0.5 else 0.75) + d["z"] / 14)),
    ("walk", "Random walk", "x = W(t) + z/40", lambda d, t: clamp01(walk_at(t) + d["z"] / 40)),
    ("seasonal", "Seasonal cycle + noise", "x = 0.5 + 0.38 sin(2 pi t + phase) + z/16", lambda d, t: clamp01(0.5 + 0.38 * math.sin(2 * math.pi * t + phase) + d["z"] / 16)),
    ("trend", "Trend + noise", "x = 0.08 + 0.84 t + z/16", lambda d, t: clamp01(0.08 + 0.84 * t + d["z"] / 16)),
    ("spikes", "Rare spikes", "x = 0.8 + 0.2u (coin b < 0.1), else 0.2u", lambda d, t: 0.8 + 0.2 * d["u"] if d["b"] < 0.1 else 0.2 * d["u"]),
]

draws = []
for _ in range(DAYS):
    u, b = r(), r()
    draws.append({"u": u, "b": b, "z": normal(r(), r())})

values = []
for _, _, _, rule in MODELS:
    for i, d in enumerate(draws):
        values.append(round(rule(d, i / (DAYS - 1)), 6))

# Invented positions on one east-west line, only so the voices pan apart and the map has a frame.
sites = [{"id": m[0].upper(), "name": f"{m[1]}: {m[2]}", "lat": 49.5, "lon": round(-119.4 + 0.1 * k, 2), "elevation_m": 1000.0}
         for k, m in enumerate(MODELS)]
out = {
    "schema": "sg-source-json/1",
    "about": "The Sound Channel Brewer's eight data models as invented daily series for water year 2024, seed 1028. Nothing here was measured (scripts/make_model_pack.py).",
    "descriptor": {"id": "models", "kind": "sg-source-json", "dims": {"model": len(MODELS), "time": DAYS},
                   "variables": {"time": {"dims": ["time"], "dtype": "f64", "units": f"days since {START.isoformat()}", "attributes": {"calendar": "standard"}},
                                 "idealised": {"dims": ["model", "time"], "dtype": "f32", "units": "index"}},
                   "site_dim": "model", "sites": sites},
    "arrays": {"time": list(range(DAYS)), "idealised": values},
}
p = Path(__file__).resolve().parent.parent / "data/fixtures/model_pack.json"
p.write_text(json.dumps(out, separators=(",", ":")) + "\n", encoding="utf-8")
assert (START + timedelta(days=DAYS - 1)).isoformat() == "2024-09-30"
for k, m in enumerate(MODELS):
    v = values[k * DAYS:(k + 1) * DAYS]
    print(f"{m[0]:9s} min {min(v):.3f} median {sorted(v)[DAYS // 2]:.3f} max {max(v):.3f}")
print(p)
