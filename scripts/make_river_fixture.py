"""Writes data/fixtures/river_wy2024_synthetic.json: an invented river (two gauges, daily flow,
2023-09-01 to 2024-10-04) with a spring freshet, a July storm at the upper gauge and a 10-day
gap at the lower one. Every value is made up (no work or city data); it exists to prove the
workbench carries a second piece kind (daily_series/1). Deterministic: no randomness.
  python3 -I scripts/make_river_fixture.py"""
import json, math
from pathlib import Path

DAYS = 400
gauges = [{"id": "SYN-UP", "name": "Synthetic Creek, upper", "lat": 49.42, "lon": -118.61, "elevation_m": 1180.0},
          {"id": "SYN-LO", "name": "Synthetic Creek, lower", "lat": 49.08, "lon": -118.27, "elevation_m": 540.0}]
q = []
for g in range(2):
    for d in range(DAYS):
        base = 2.5 + 4.0 * g + 0.6 * math.cos(2 * math.pi * (d - 30) / 365)
        freshet = (38.0 + 30.0 * g) * math.exp(-((d - 265 - 6 * g) / (22.0 + 4 * g)) ** 2)
        storm = 9.0 * math.exp(-((d - 315) / 2.5) ** 2) if g == 0 else 0.0
        gap = g == 1 and 150 <= d < 160
        q.append(None if gap else round(base + freshet + storm, 3))
out = {
    "schema": "sg-source-json/1",
    "about": "Invented values for tests and demos only (scripts/make_river_fixture.py).",
    "descriptor": {"id": "river", "kind": "sg-source-json", "dims": {"gauge": 2, "time": DAYS},
                   "variables": {"time": {"dims": ["time"], "dtype": "f64", "units": "days since 2023-09-01", "attributes": {"calendar": "standard"}},
                                 "discharge": {"dims": ["gauge", "time"], "dtype": "f32", "units": "m3/s"}},
                   "site_dim": "gauge", "sites": gauges},
    "arrays": {"time": list(range(DAYS)), "discharge": q},
}
p = Path(__file__).resolve().parent.parent / "data/fixtures/river_wy2024_synthetic.json"
p.write_text(json.dumps(out, separators=(",", ":")) + "\n", encoding="utf-8")
print(p, sum(x is None for x in q), "gaps")
