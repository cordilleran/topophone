"""WSC daily hydrometric features (ECCC OGC API hydrometric-daily-mean, as cached by
sonify-viz/scripts/fetch_granby.py) to one sg-source-json/1 source with a site per station.
Writes discharge (m3/s), discharge_flag (CF flag_values 1 2 3: ice conditions, estimated,
partial day; 0 = no flag) and level (m). Level's own symbols (LEVEL_SYMBOL_EN) are not carried:
level is not sonified or charted in this build, so its flags are left for when it is. A day missing from a station's file is null. Ice
shows in the charts only, as a flag; it never changes a value.
Usage: python3 -I scripts/wsc_to_source.py <out.json> <id> <features.json>...  (one per station)"""
import json, sys
from datetime import date, timedelta
from pathlib import Path

out, sid, paths = Path(sys.argv[1]), sys.argv[2], sys.argv[3:]
CODES = {"Ice Conditions": 1, "Estimated": 2, "Partial Day": 3}
stations, by = [], []
for p in paths:
    feats = json.loads(Path(p).read_text(encoding="utf-8"))
    if not isinstance(feats, list) or not feats:
        sys.exit(f"{p}: expected a list of GeoJSON features")
    pr = feats[0]["properties"]
    lon, lat = feats[0]["geometry"]["coordinates"][:2]
    stations.append({"id": pr["STATION_NUMBER"], "name": pr["STATION_NAME"].title().replace(" At ", " at ").replace(" Above ", " above "), "lat": lat, "lon": lon})
    days, prev = {}, None
    for f in feats:
        q = f["properties"]
        if q["STATION_NUMBER"] != pr["STATION_NUMBER"]:
            sys.exit(f"{p}: more than one station")
        sym = q.get("DISCHARGE_SYMBOL_EN")
        if sym is not None and sym not in CODES:
            sys.exit(f"{p}: unknown discharge symbol {sym!r}")
        # Dates strictly increasing, one feature per day: never a silent overwrite.
        if prev is not None and q["DATE"] <= prev:
            sys.exit(f"{p}: {q['DATE']} follows {prev}: dates must increase, one per day")
        prev = q["DATE"]
        days[q["DATE"]] = (q["DISCHARGE"], CODES.get(sym, 0), q["LEVEL"])
    by.append(days)
first = min(min(d) for d in by)
last = max(max(d) for d in by)
d0, d1 = date.fromisoformat(first), date.fromisoformat(last)
n = (d1 - d0).days + 1
dates = [(d0 + timedelta(days=k)).isoformat() for k in range(n)]
rows = lambda k: [(d.get(t) or (None, 0, None))[k] for d in by for t in dates]  # row-major: station, then time
src = {
    "schema": "sg-source-json/1",
    "about": f"WSC daily means, {first} to {last}, from the ECCC OGC API (hydrometric-daily-mean); Environment and Climate Change Canada Data Services End-use Licence 2.1.1. Converted by scripts/wsc_to_source.py.",
    "descriptor": {
        "id": sid, "kind": "sg-source-json",
        "dims": {"station": len(stations), "time": n},
        "variables": {
            "time": {"dims": ["time"], "dtype": "f64", "units": f"days since {first}", "attributes": {"calendar": "standard"}},
            "discharge": {"dims": ["station", "time"], "dtype": "f32", "units": "m3/s", "attributes": {"long_name": "daily mean discharge", "valid_min": "0"}},
            "discharge_flag": {"dims": ["station", "time"], "dtype": "f32", "units": "1", "attributes": {"flag_values": "1 2 3", "flag_meanings": "ice_conditions estimated partial_day"}},
            "level": {"dims": ["station", "time"], "dtype": "f32", "units": "m", "attributes": {"long_name": "daily mean water level"}},
        },
        "site_dim": "station", "sites": stations,
    },
    "arrays": {"time": list(range(n)), "discharge": rows(0), "discharge_flag": rows(1), "level": rows(2)},
}
out.write_text(json.dumps(src, separators=(",", ":")), encoding="utf-8")
for s, d in zip(stations, by):
    fl = [v[1] for v in d.values()]
    print(f"{s['id']} {s['name']}: {len(d)} days, discharge null {sum(v[0] is None for v in d.values())}, ice {fl.count(1)}, estimated {fl.count(2)}, partial {fl.count(3)}, level null {sum(v[2] is None for v in d.values())}")
print(f"wrote {out} ({n} days, {out.stat().st_size // 1024} KB)")
