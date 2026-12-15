"""Invented fixtures for the utility's tests (no real data). A small [time, lat, lon] grid with
planted gaps and a fill value, and the box means and nearest-cell values the tests expect,
computed here with numpy (an implementation separate from the Rust one). Needs numpy, xarray and
netCDF4. From utility/:
  python3 -I scripts/make_fixtures.py tests/fixtures"""
import json
import sys
from pathlib import Path

import numpy as np
import xarray as xr

out = Path(sys.argv[1]); out.mkdir(parents=True, exist_ok=True)
rng = np.random.default_rng(20261202)
time = np.arange(0, 40 * 24, 6.0)                     # 40 days every 6 hours, from 2001-01-01 (a Monday)
lat = np.arange(48.0, 52.01, 0.5)                     # 9 rows
lon = np.arange(-120.0, -115.99, 0.5)                 # 9 columns
v = (np.sin(time[:, None, None] / 24.0) + lat[None, :, None] / 10.0 + lon[None, None, :] / 100.0
     + rng.normal(0, 0.1, (time.size, lat.size, lon.size))).astype("float32")
v[5:9, 2:6, 2:6] = np.nan                             # a cloud over most of the box for four steps
v[30, 0, 0] = -9999.0                                 # a fill value
ds = xr.Dataset({"tas": (("time", "lat", "lon"), np.where(np.isnan(v), -9999.0, v).astype("float32"),
                         {"units": "degC", "long_name": "invented temperature"})},
                coords={"time": ("time", time, {"units": "hours since 2001-01-01 00:00:00", "calendar": "standard"}),
                        "lat": ("lat", lat), "lon": ("lon", lon)})
ds.to_netcdf(out / "grid.nc", encoding={"tas": {"_FillValue": np.float32(-9999.0)}})
x = np.where(v == -9999.0, np.nan, v).astype("float64")
# Box 49 to 51 N, -119 to -117 E: rows lat 49..51, columns lon -119..-117.
bi = (lat >= 49) & (lat <= 51); bj = (lon >= -119) & (lon <= -117)
w = np.cos(np.radians(lat[bi]))[:, None] * np.ones(bj.sum())[None, :]
sub = x[:, bi][:, :, bj]
pres = np.isfinite(sub)
cov = (w * pres).sum(axis=(1, 2)) / w.sum()
box = np.where(cov >= 0.9 - 1e-12, np.nansum(np.where(pres, sub, 0) * w, axis=(1, 2)) / np.maximum((w * pres).sum(axis=(1, 2)), 1e-300), np.nan)
# Nearest cell to 50.1 N, -118.2 E: lat 50.0 (row 4), lon -118.0 (column 4).
point = x[:, 4, 4]
day = (time // 24).astype(int)
week = day // 7                                        # weeks from Monday 2001-01-01
def per(series, key, f, need):
    r = []
    for k in range(key.max() + 1):
        s = series[(key == k) & np.isfinite(series)]
        r.append(None if s.size < need else float(f(s)))
    return r
exp = {"box_week_median": per(box, week, np.median, 4), "box_week_mean": per(box, week, np.mean, 4),
       "point_day_p90": per(point, day, lambda s: np.percentile(s, 90), 1), "box_steps_gap": int(np.isnan(box).sum())}
(out / "grid_expected.json").write_text(json.dumps(exp))
# A daily invented source for engine agreement: two sites, 120 days from 2003-01-01, gaps planted.
n = 120; vals = []
for s in range(2):
    for i in range(n):
        vals.append(None if (i % 17 == 3 or (s == 1 and 40 <= i < 46)) else round(float(5 + 3 * np.sin(i / 7) + s + (i * 37 % 11) / 10), 6))
src = {"schema": "sg-source-json/2", "descriptor": {"id": "invented_daily", "kind": "sg-source-json", "dims": {"site": 2, "time": n},
       "variables": {"time": {"dims": ["time"], "dtype": "f64", "units": "days since 2003-01-01", "attributes": {"calendar": "standard"}},
                     "level": {"dims": ["site", "time"], "dtype": "f64", "units": "m", "attributes": {"long_name": "invented level", "statistic": "mean", "licence": "Invented Licence 1.0", "credit": "Invented Survey", "direction": "down"}}},
       "site_dim": "site", "sites": [{"id": "A", "name": "Site A", "lat": 49.1, "lon": -118.2}, {"id": "B", "name": "Site B"}]},
       "arrays": {"time": list(range(n)), "level": vals}}
(out / "daily.src.json").write_text(json.dumps(src))
print("wrote", sorted(p.name for p in out.iterdir()))
