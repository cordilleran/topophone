"""Lake Superior's ice year (sonify-viz data/icecover/superior_daily.json and superior_regions.json,
built by the Superior Ice Year piece) to one sg-source-json/1 source. Sites: the eight regions (at
their centroids) and the whole lake. Variables: ice (percent cover), sst (degC), tmean (air,
degC), wind (km/h, the file's units), snow (cm), and ice_median (the lake's median cover on the
same day over the 17 winters 2008/09 to 2024/25, whole lake only). Missing values are null.
Sources: NOAA GLERL / CoastWatch (ice, SST; US public domain) and ERA5 via Open-Meteo (weather;
Copernicus licence, CC BY 4.0).
Usage: python3 -I scripts/superior_to_source.py <out.json> <superior_daily.json> <superior_regions.json>"""
import json, math, sys
from datetime import date
from pathlib import Path

out, daily_p, regions_p = Path(sys.argv[1]), Path(sys.argv[2]), Path(sys.argv[3])
d = json.loads(daily_p.read_text(encoding="utf-8"))
regions = json.loads(regions_p.read_text(encoding="utf-8"))
dates = d["dates"]
n = len(dates)
if n == 0 or not regions or len({r["id"] for r in regions}) != len(regions) or any(r["id"] == "lake" for r in regions):
    sys.exit("need dates and distinct regions (\"lake\" is the whole lake's id)")
if n != d["n"] or any(date.fromisoformat(b).toordinal() - date.fromisoformat(a).toordinal() != 1 for a, b in zip(dates, dates[1:])):
    sys.exit("dates must be daily and complete")
sites = [{"id": r["id"], "name": r["name"], "lat": r["centroid"][1], "lon": r["centroid"][0]} for r in regions]
lake_lon = sum(r["centroid"][0] * r["share"] for r in regions) / sum(r["share"] for r in regions)
lake_lat = sum(r["centroid"][1] * r["share"] for r in regions) / sum(r["share"] for r in regions)
sites.append({"id": "lake", "name": "Whole lake", "lat": lake_lat, "lon": lake_lon})
VARS = {"ice": ("percent", "ice concentration"), "sst": ("degC", "surface water temperature"),
        "tmean": ("degC", "daily mean air temperature"), "wind": ("km/h", "daily maximum wind speed"),
        "snow": ("cm", "daily snowfall"), "ice_median": ("percent", "median lake ice cover on the same day, winters 2008/09 to 2024/25")}
def col(rid, k):
    if rid == "lake":
        v = {"ice": d["lake_ice"], "sst": d["lake_sst"], "ice_median": d["hist"]["med"]}.get(k)
    else:
        v = None if k == "ice_median" else d["regions"][rid].get(k)
    if v is None:
        return [None] * n
    if len(v) != n:
        sys.exit(f"{rid}.{k}: {len(v)} values for {n} days")
    out = [None if x is None else float(x) for x in v]
    if any(x is not None and not math.isfinite(x) for x in out):
        sys.exit(f"{rid}.{k}: a value is not finite")
    return out
src = {
    "schema": "sg-source-json/1",
    "about": f"Lake Superior ice year {dates[0]} to {dates[-1]}: {d['source']['ice']}; {d['source']['sst']}; lakewide median from {d['source']['lakewide']} ({d['hist_seasons']}); weather {d['source']['weather']}. Converted by scripts/superior_to_source.py.",
    "descriptor": {
        "id": "superior", "kind": "sg-source-json",
        "dims": {"region": len(sites), "time": n},
        "variables": {"time": {"dims": ["time"], "dtype": "f64", "units": f"days since {dates[0]}", "attributes": {"calendar": "standard"}},
                      **{k: {"dims": ["region", "time"], "dtype": "f32", "units": u, "attributes": {"long_name": ln}} for k, (u, ln) in VARS.items()}},
        "site_dim": "region", "sites": sites,
    },
    "arrays": {"time": list(range(n)), **{k: [x for s in sites for x in col(s["id"], k)] for k in VARS}},
}
out.write_text(json.dumps(src, separators=(",", ":"), allow_nan=False), encoding="utf-8")  # NaN or Infinity refused
for k in VARS:
    print(k, "non-null per site:", [sum(x is not None for x in col(s["id"], k)) for s in sites])
print(f"wrote {out} ({n} days, {out.stat().st_size // 1024} KB)")
