"""Cut the 8 Kettle/Granby headwater stations (BC basin 2E) out of CanSWE v8.

Writes data/kettle2e.nc (netCDF-4, numeric arrays only, time left CF-encoded) and
data/kettle2e_stations.json (names and ids: terrio's multidim layer reads numeric arrays,
so the string metadata travels beside the data). Usage: subset_canswe.py <CanSWE.nc> <outdir>
"""
import json, sys
from pathlib import Path
import numpy as np, xarray as xr

src, out = Path(sys.argv[1]), Path(sys.argv[2])
ds = xr.open_dataset(src, decode_times=False)
ids = ds.station_id.values.astype(str)
idx = [i for i, s in enumerate(ids) if s.startswith("BCE-2E0")]
sub = ds.isel(station_id=idx)
num = xr.Dataset(
    {k: sub[k] for k in ("snw", "snd", "lat", "lon", "elevation", "type_mes")},
    attrs={k: ds.attrs[k] for k in ("Conventions", "title", "comment", "redistribution")},
)
num = num.assign_coords(station=("station_id", np.arange(len(idx), dtype="int32"))).swap_dims({"station_id": "station"}).drop_vars("station_id")
num["time"].attrs = dict(ds.time.attrs)
num.attrs["subset"] = "BC basin 2E stations (Kettle and Granby headwaters), cut 2026-11-28 by SonificationGIS spike S1"
enc = {v: {"zlib": True, "complevel": 4} for v in ("snw", "snd")}
out.mkdir(parents=True, exist_ok=True)
num.to_netcdf(out / "kettle2e.nc", encoding=enc, format="NETCDF4")
meta = [{"index": j, "id": ids[i], "name": str(ds.station_name.values[i]).title(), "lat": float(ds.lat.values[i]),
         "lon": float(ds.lon.values[i]), "elevation_m": float(ds.elevation.values[i]), "type_mes": int(ds.type_mes.values[i]),
         "source": str(ds.source.values[i])} for j, i in enumerate(idx)]
(out / "kettle2e_stations.json").write_text(json.dumps(meta, indent=1), encoding="utf-8")
print(len(idx), "stations ->", out / "kettle2e.nc", (out / "kettle2e.nc").stat().st_size, "bytes")
