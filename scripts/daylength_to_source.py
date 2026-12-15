"""Day length at one latitude, computed (modelled, not measured), as an sg-source-json/1 source.
Hours of daylight from the sun's declination, 23.44 sin(2 pi (284 + day of year) / 365) degrees
(Cooper 1969), and the sunset hour angle; no refraction, no terrain.
Usage: python3 -I scripts/daylength_to_source.py <out.json> <id> <site id> <site name> <lat> <lon> <first date> <last date>"""
import json, math, sys
from datetime import date, timedelta
from pathlib import Path

if len(sys.argv) != 9:
    sys.exit(__doc__)
out, sid, site, name = sys.argv[1:5]
lat, lon = float(sys.argv[5]), float(sys.argv[6])
d0, d1 = date.fromisoformat(sys.argv[7]), date.fromisoformat(sys.argv[8])
if not (-90 < lat < 90 and d0 <= d1):
    sys.exit("a latitude between the poles, and the first date not after the last")


def hours(d):
    decl = math.radians(23.44) * math.sin(2 * math.pi * (284 + d.timetuple().tm_yday) / 365)
    c = -math.tan(math.radians(lat)) * math.tan(decl)
    return round(24 / math.pi * math.acos(max(-1.0, min(1.0, c))), 4)


days = [d0 + timedelta(days=k) for k in range((d1 - d0).days + 1)]
src = {
    "schema": "sg-source-json/1",
    "about": f"Modelled, not measured: hours of daylight at {lat} N, {d0} to {d1}, computed from the sun's declination by scripts/daylength_to_source.py. No refraction, no terrain.",
    "descriptor": {
        "id": sid, "kind": "sg-source-json",
        "dims": {"station": 1, "time": len(days)},
        "variables": {"time": {"dims": ["time"], "dtype": "f64", "units": f"days since {d0}", "attributes": {"calendar": "standard"}},
                      "daylength": {"dims": ["station", "time"], "dtype": "f32", "units": "h", "attributes": {"long_name": "modelled day length (computed, not measured)"}}},
        "site_dim": "station", "sites": [{"id": site, "name": name, "lat": lat, "lon": lon}],
    },
    "arrays": {"time": list(range(len(days))), "daylength": [hours(d) for d in days]},
}
Path(out).write_text(json.dumps(src, separators=(",", ":"), allow_nan=False), encoding="utf-8")
print(f"wrote {out} ({len(days)} days, {min(src['arrays']['daylength'])} to {max(src['arrays']['daylength'])} h)")
