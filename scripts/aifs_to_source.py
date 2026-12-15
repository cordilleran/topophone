"""One ECMWF AIFS point forecast, as saved by sonify-viz, as an sg-source-json/1 source.
The stored stamps are UTC-5 clock time written with a false Z (the file's header says so); this
script writes true UTC hours from the run time, and stops if a stamp disagrees. Rain and snow are
running totals: the totals are kept, and the amount in the six hours before each stamp is added.
Usage: python3 -I scripts/aifs_to_source.py <stored.json> <out.json> <source id> <site id> <site name>"""
import json
import re
import sys
from datetime import datetime, timedelta
from pathlib import Path

if len(sys.argv) != 6:
    sys.exit(__doc__)
src_path, out, sid, site, name = sys.argv[1:]
d = json.loads(Path(src_path).read_text(encoding="utf-8"))
S = d["series"]
m = re.search(r"run (\d{8}) (\d{2})z", d["source"])
if not m or not d["tz"].startswith("UTC-5 fixed"):
    sys.exit("the file does not name its run, or its stamps are not fixed UTC-5")
run = datetime.strptime("".join(m.groups()), "%Y%m%d%H")
stamps = [r[0] for r in S["Temp."]]
hours = [6 * k for k in range(len(stamps))]
want = [(run + timedelta(hours=h - 5)).strftime("%Y-%m-%dT%H:%MZ") for h in hours]
for k, rows in S.items():
    if [r[0] for r in rows] != want:
        sys.exit(f"{k}: a stamp is not the run time plus six hours a step, less five hours")


def amounts(key):
    v = [r[1] for r in S[key]]
    a = [0.0] + [round(y - x, 1) for x, y in zip(v, v[1:], strict=False)]
    if v[0] != 0 or min(a) < 0:
        sys.exit(f"{key}: the running total does not start at 0, or it falls")
    return a


ONE = {"t2m": ("Temp.", "degC", "2 m temperature"), "dewpoint": ("Dew point", "degC", "2 m dew point"), "rh": ("RH", "percent", "relative humidity"),
       "t850": ("850mb", "degC", "temperature at 850 hPa"), "t700": ("700mb", "degC", "temperature at 700 hPa"), "mslp": ("Pressure", "hPa", "mean sea level pressure"),
       "cloud": ("Cloud Cover", "percent", "total cloud cover"), "sw": ("Downward Shortwave", "W/m2", "downward shortwave, mean over the 6 h ending at the stamp"),
       "rain_total": ("Ttl Rain", "mm", "running total of rain from the run time"), "snow_total": ("Ttl Snow", "cm", "running total of snow from the run time (1 cm a mm of water)")}
var, arr = {"time": {"dims": ["time"], "dtype": "f64", "units": f"hours since {run:%Y-%m-%d %H:%M:%S}",
                     "attributes": {"calendar": "standard", "forecast_reference_time": f"{run:%Y-%m-%dT%H:%MZ}"}}}, {"time": hours}


def put(n, units, long_name, values):
    if any(v is None for v in values):
        sys.exit(f"{n}: a value is missing")
    var[n] = {"dims": ["point", "time"], "dtype": "f64", "units": units, "attributes": {"long_name": f"{long_name} (forecast)"}}
    arr[n] = values


for n, (k, u, w) in ONE.items():
    put(n, u, w, [r[1] for r in S[k]])
rain, snow = amounts("Ttl Rain"), amounts("Ttl Snow")
put("rain", "mm", "rain in the 6 h ending at the stamp", rain)
put("snow", "cm", "snow in the 6 h ending at the stamp", snow)
put("precip", "mm", "rain plus snow water in the 6 h ending at the stamp", [round(a + b, 1) for a, b in zip(rain, snow, strict=True)])
for lev, k in (("10", "10m Wind"), ("100", "100m Wind"), ("850", "850mb Wind"), ("700", "700mb Wind")):
    where = f"{lev} m" if lev in ("10", "100") else f"{lev} hPa"
    put(f"wind{lev}", "km/h", f"wind speed at {where}", [r[1] for r in S[k]])
    put(f"wdir{lev}", "degrees", f"wind direction at {where}, from; circular, so not to be averaged or differenced", [r[2] for r in S[k]])
p = d["point"]
doc = {"schema": "sg-source-json/1",
       "about": f"Every value is a model forecast from one frozen run, not a measurement: ECMWF AIFS Single open data, run {run:%Y-%m-%d %H} UTC, steps 0 to {hours[-1]} h, bilinear on the 0.25 degree grid to {p['lat']} N {p['lon']} E. Not for route, marine or avalanche decisions. Converted by scripts/aifs_to_source.py.",
       "descriptor": {"id": sid, "kind": "sg-source-json", "dims": {"point": 1, "time": len(hours)}, "variables": var, "site_dim": "point",
                      "sites": [{"id": site, "name": name, "lat": p["lat"], "lon": p["lon"]}]}, "arrays": arr}
Path(out).write_text(json.dumps(doc, separators=(",", ":"), allow_nan=False), encoding="utf-8")
print(f"wrote {out}: {len(hours)} steps, {len(var) - 1} variables")
