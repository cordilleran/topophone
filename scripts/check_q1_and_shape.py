"""The read and shaping check: terrio's reads (via `sg q1`) against xarray, on the subset and on the
full CanSWE file; and the Rust winter shaping against an independent pandas implementation.
Usage: check_q1_and_shape.py <CanSWE.nc> <workspace>"""
import json, sys
from pathlib import Path
import numpy as np, pandas as pd, xarray as xr

full, ws = Path(sys.argv[1]), Path(sys.argv[2])
meta = json.loads((ws / "data/kettle2e_stations.json").read_text(encoding="utf-8"))
sub = xr.open_dataset(ws / "data/kettle2e.nc")             # decoded times
big = xr.open_dataset(full, decode_times=False)
res = {"q1": [], "shape": {}}
for src in ("nc", "zarr"):
    t = json.loads((ws / f"out/q1_terrio_{src}.json").read_text(encoding="utf-8"))["stations"]
    for m, r in zip(meta, t):
        a = sub.snw.values[m["index"]].astype("float64")
        b = big.snw.sel(station_id=m["id"]).values.astype("float64")
        ok = np.isfinite(a)
        same = (np.array_equal(a[ok], b[np.isfinite(b)]) and r["n"] == ok.sum() and r["sum"] == a[ok].sum() and r["max"] == a[ok].max())
        res["q1"].append({"src": src, "id": m["id"], "n": int(ok.sum()), "terrio_n": r["n"], "identical": bool(same)})
# Independent shaping in pandas: April 1 nearest within 15 days (tie: earlier), peak Oct 1 - Jul 31.
plan = json.loads((ws / "data/plan.json").read_text(encoding="utf-8"))
rust = pd.read_csv(ws / "out/plan/winters.csv", dtype={"voice": str})   # "2E01" would parse as 20.0
times = pd.to_datetime(sub.time.values)
mism = 0; n = 0
for v in plan["voices"]:
    s = pd.Series(np.nan, index=times)
    for sid in v["stations"]:
        i = next(m["index"] for m in meta if m["id"] == sid)
        x = pd.Series(sub.snw.values[i], index=times)
        s = s.where(x.isna(), x)   # later station wins where it has a value
    s = s.dropna()
    for y in range(1935, 2026):
        a1 = pd.Timestamp(y, 4, 1)
        w = s[(s.index >= a1 - pd.Timedelta(days=15)) & (s.index <= a1 + pd.Timedelta(days=15))]
        if len(w):
            off = (w.index - a1).days
            k = np.lexsort((off, np.abs(off)))[0]
            apr = float(w.iloc[k])
        else:
            apr = np.nan
        win = s[(s.index >= pd.Timestamp(y - 1, 10, 1)) & (s.index <= pd.Timestamp(y, 7, 31))]
        peak = float(win.max()) if len(win) else np.nan
        r = rust[(rust.voice == v["id"]) & (rust.year == y)].iloc[0]
        n += 1
        ok = (np.isnan(apr) and np.isnan(r.apr1_swe_mm) or apr == r.apr1_swe_mm) and \
             (np.isnan(peak) and np.isnan(r.peak_swe_mm) or peak == r.peak_swe_mm) and len(win) == r.obs_days
        if not ok:
            mism += 1
            print("MISMATCH", v["id"], y, apr, r.apr1_swe_mm, peak, r.peak_swe_mm, len(win), r.obs_days)
res["shape"] = {"voice_winters": n, "mismatches": mism}
print(json.dumps(res["shape"]), sum(q["identical"] for q in res["q1"]), "of", len(res["q1"]), "station reads identical")
for q in res["q1"]:
    if not q["identical"]: print("Q1 DIFF", q)
(ws / "out/check_q1_shape.json").write_text(json.dumps(res, indent=1), encoding="utf-8")
# A gate that can fail: any shaping mismatch or non-identical read exits 1.
sys.exit(1 if mism or not all(q["identical"] for q in res["q1"]) else 0)
