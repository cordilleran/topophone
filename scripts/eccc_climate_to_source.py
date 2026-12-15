"""ECCC daily climate features (MSC GeoMet OGC API climate-daily, as cached by a fetch script outside this
repository) to one sg-source-json/1 source with a site per station. Writes tmean, tmin, tmax (degC)
and precip (mm). A day missing from a station's file, or a value the file leaves null, is null.
Usage: python3 -I scripts/eccc_climate_to_source.py <out.json> <id> <features.json>...  (one per station)"""
import json, math, sys
from datetime import date, timedelta
from pathlib import Path

if len(sys.argv) < 4:
    sys.exit(__doc__)
out, sid, paths = Path(sys.argv[1]), sys.argv[2], sys.argv[3:]
def num(x):
    """A finite number, or None for a missing or empty value; anything else stops the run."""
    if x is None or x == "":
        return None
    v = float(x)
    if not math.isfinite(v):
        sys.exit(f"a value is not finite: {x!r}")
    return v
VARS = {"tmean": ("MEAN_TEMPERATURE", "degC", "daily mean air temperature"),
        "tmin": ("MIN_TEMPERATURE", "degC", "daily minimum air temperature"),
        "tmax": ("MAX_TEMPERATURE", "degC", "daily maximum air temperature"),
        "precip": ("TOTAL_PRECIPITATION", "mm", "daily total precipitation")}
stations, by = [], []
for p in paths:
    feats = json.loads(Path(p).read_text(encoding="utf-8"))
    if not isinstance(feats, list) or not feats:
        sys.exit(f"{p}: expected a list of GeoJSON features")
    pr = feats[0]["properties"]
    lon, lat = feats[0]["geometry"]["coordinates"][:2]
    stations.append({"id": str(pr["CLIMATE_IDENTIFIER"]), "name": pr["STATION_NAME"].title().replace(" Cs", " CS"), "lat": lat, "lon": lon})
    days, prev = {}, None
    for f in feats:
        q = f["properties"]
        if q["CLIMATE_IDENTIFIER"] != pr["CLIMATE_IDENTIFIER"]:
            sys.exit(f"{p}: more than one station")
        d = date(q["LOCAL_YEAR"], q["LOCAL_MONTH"], q["LOCAL_DAY"]).isoformat()
        if prev is not None and d <= prev:
            sys.exit(f"{p}: {d} follows {prev}: dates must increase, one per day")
        prev = d
        days[d] = {k: num(q.get(col)) for k, (col, _, _) in VARS.items()}
    by.append(days)
if len({s_["id"] for s_ in stations}) != len(stations):
    sys.exit("two files hold the same station")
first, last = min(min(d) for d in by), max(max(d) for d in by)
d0, d1 = date.fromisoformat(first), date.fromisoformat(last)
n = (d1 - d0).days + 1
dates = [(d0 + timedelta(days=k)).isoformat() for k in range(n)]
rows = lambda k: [d.get(t, {}).get(k) for d in by for t in dates]  # row-major: station, then time
src = {
    "schema": "sg-source-json/1",
    "about": f"ECCC daily climate, {first} to {last}, from the MSC GeoMet OGC API (climate-daily); Environment and Climate Change Canada Data Services End-use Licence 2.1.1. Converted by scripts/eccc_climate_to_source.py.",
    "descriptor": {
        "id": sid, "kind": "sg-source-json",
        "dims": {"station": len(stations), "time": n},
        "variables": {"time": {"dims": ["time"], "dtype": "f64", "units": f"days since {first}", "attributes": {"calendar": "standard"}},
                      **{k: {"dims": ["station", "time"], "dtype": "f32", "units": u, "attributes": {"long_name": ln}} for k, (_, u, ln) in VARS.items()}},
        "site_dim": "station", "sites": stations,
    },
    "arrays": {"time": list(range(n)), **{k: rows(k) for k in VARS}},
}
out.write_text(json.dumps(src, separators=(",", ":"), allow_nan=False), encoding="utf-8")  # NaN or Infinity refused
for s, d in zip(stations, by):
    print(f"{s['id']} {s['name']}: {len(d)} days, " + ", ".join(f"{k} null {sum(v[k] is None for v in d.values())}" for k in VARS))
print(f"wrote {out} ({n} days, {out.stat().st_size // 1024} KB)")
