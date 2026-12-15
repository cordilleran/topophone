"""Invented fixtures for the components tests (no real data), numpy only. From utility/:
  python3 -I scripts/make_component_fixtures.py tests/fixtures

Writes:
  sites4.src.json        four invented gauges, daily, 2001-01-01 to 2012-12-31, two planted
                         patterns (all four together; the first two against the last two), an
                         annual cycle, noise, planted gaps, and a site with a zero (for the log
                         refusal it is excluded by `series`).
  sites4_expected.json   what the Rust side must give, from a separate numpy implementation:
                         the prepared anomalies (log, day-of-year climatology over a 31-day window,
                         base 2001 to 2010, seasonal-correlation scale), and the monthly mean and
                         90th percentile of the scores under the fixed weights below.
  sites4_weights.json    fixed weights (`sg-weights/1`), not fitted: the projection is tested
                         apart from the fitter.
"""
import json
import shutil
import sys
from datetime import date, timedelta
from pathlib import Path

import numpy as np


def noleap_doy(d):
    """The climatology's day of the year: in a 365-day year, 29 February shares 28 February's."""
    return date(2001, d.month, 28 if (d.month, d.day) == (2, 29) else d.day).timetuple().tm_yday


def main(out):
    out.mkdir(parents=True, exist_ok=True)
    rng = np.random.default_rng(20261211)
    D0, D1 = date(2001, 1, 1), date(2012, 12, 31)
    days = [D0 + timedelta(i) for i in range((D1 - D0).days + 1)]
    n = len(days)
    gen_doy = np.array([min(d.timetuple().tm_yday, 365) for d in days])   # shapes the invented data only
    annual = np.sin(2 * np.pi * (gen_doy - 120) / 365.0)
    doy = np.array([noleap_doy(d) for d in days])
    p1 = np.convolve(rng.normal(0, 1, n + 30), np.ones(30) / 30, "valid")[:n] * 9   # slow, shared, the larger
    p2 = np.convolve(rng.normal(0, 1, n + 10), np.ones(10) / 10, "valid")[:n] * 3   # faster, a seesaw
    load1, load2 = np.array([1.0, 0.9, 0.8, 1.1]), np.array([1.0, 0.8, -0.9, -1.0])
    logq = np.array([2.0 + 1.2 * annual * (1 + 0.2 * k) + 0.6 * load1[k] * p1 + 0.5 * load2[k] * p2 + rng.normal(0, 0.15, n) for k in range(4)])
    q = np.exp(logq)
    q[1, 400:420] = np.nan                         # a gap inside the base period
    q[3, 4000:4010] = np.nan                       # a gap after it
    q5 = np.exp(logq[0] * 0.5)
    q5[100] = 0.0                                  # a fifth site with a zero
    vals = []
    for row in list(q) + [q5]:
        vals += [None if not np.isfinite(x) else round(float(x), 6) for x in row]
    src = {"schema": "sg-source-json/2", "about": "Invented gauges for the components tests.",
           "descriptor": {"id": "invented_gauges", "kind": "sg-source-json", "dims": {"site": 5, "time": n},
                          "variables": {"time": {"dims": ["time"], "dtype": "f64", "units": "days since 2001-01-01", "attributes": {"calendar": "standard"}},
                                        "flow": {"dims": ["site", "time"], "dtype": "f64", "units": "m3 s-1",
                                                 "attributes": {"long_name": "invented discharge", "statistic": "mean", "licence": "Invented Licence 1.0", "credit": "Invented Survey"}}},
                          "site_dim": "site",
                          "sites": [{"id": "A", "name": "Gauge A", "lat": 49.0, "lon": -119.5}, {"id": "B", "name": "Gauge B", "lat": 49.2, "lon": -119.3},
                                    {"id": "C", "name": "Gauge C", "lat": 49.4, "lon": -118.9}, {"id": "D", "name": "Gauge D", "lat": 49.6, "lon": -118.7},
                                    {"id": "E", "name": "Gauge E (has a zero)"}]},
           "arrays": {"time": list(range(n)), "flow": vals}}
    (out / "sites4.src.json").write_text(json.dumps(src))

    # The separate implementation of the preparation, from the rounded values the file holds.
    X = np.array([[np.nan if v is None else v for v in vals[k * n:(k + 1) * n]] for k in range(4)], float)
    L = np.log(X)
    base = np.array([d <= date(2010, 12, 31) for d in days])
    A = np.full_like(L, np.nan)
    for k in range(4):
        for j in range(1, 366):
            win = (np.abs(((doy - j + 182) % 365) - 182) <= 15) & base & np.isfinite(L[k])
            m, s = L[k, win].mean(), L[k, win].std()
            sel = doy == j
            A[k, sel] = (L[k, sel] - m) / s
    W = np.array([[0.5, 0.5, 0.5, 0.5], [0.5, 0.5, -0.5, -0.5]])
    months = sorted({(d.year, d.month) for d in days})
    mi = np.array([months.index((d.year, d.month)) for d in days])
    exp = {"anomalies": [[None if not np.isfinite(x) else float(x) for x in row] for row in A]}
    for c in range(2):
        s = W[c] @ np.where(np.isfinite(A), A, np.nan)                       # a gap anywhere is a gap
        def per(f, s=s):
            r = []
            for m in range(len(months)):
                v = s[(mi == m) & np.isfinite(s)]
                r.append(None if v.size < 20 else float(f(v)))
            return r
        exp[f"c{c + 1}_mean"] = per(np.mean)
        exp[f"c{c + 1}_p90"] = per(lambda v: np.percentile(v, 90))
    (out / "sites4_expected.json").write_text(json.dumps(exp))
    prepared = ("anomalies of daily means of logs (day-of-year climatology over a 31-day window, base 2001-01-01 to 2010-12-31), "
                "seasonal-correlation scale, equal area weights of flow, 4 series")
    w = {"schema": "sg-weights/1", "method": "pca", "words": "fixed weights for the projection test", "prepared": prepared,
         "series": ["A", "B", "C", "D"],
         "components": [{"name": "pc1", "weights": W[0].tolist(), "fit": "fixed weights: all four together", "sign": "positive when all four are above their usual"},
                        {"name": "pc2", "weights": W[1].tolist(), "fit": "fixed weights: A and B against C and D", "sign": "positive when A and B are above their usual and C and D below"}]}
    (out / "sites4_weights.json").write_text(json.dumps(w, indent=1))
    print("wrote sites4.src.json, sites4_expected.json, sites4_weights.json")

    # ---- Cells: an invented daily grid, 4 by 5 cells, 2001 to 2012, as a Zarr (v2) store written
    # with plain numpy (no compressor), and what the weekly cells case must give: weekly means (a week
    # needs 4 days), anomalies against a week-of-year climatology over 2001 to 2010, covariance scale,
    # sqrt(cos latitude) weights, and the monthly mean of the scores under fixed weights.
    ny_, nx_ = 4, 5
    lat_ = np.array([48.0, 50.0, 52.0, 54.0])
    lon_ = np.array([-122.0, -120.0, -118.0, -116.0, -114.0])
    mono_ = np.ones((ny_, nx_))
    dip_ = np.where(lon_[None, :] < -118.0, -1.0, np.where(lon_[None, :] > -118.0, 1.0, 0.0)) * np.ones((ny_, 1))
    s1 = np.convolve(rng.normal(0, 1, n + 14), np.ones(14) / 14, "valid")[:n] * 6
    s2 = np.convolve(rng.normal(0, 1, n + 7), np.ones(7) / 7, "valid")[:n] * 3
    g = (5 + 8 * annual[:, None, None] + mono_[None] * s1[:, None, None] + dip_[None] * s2[:, None, None]
         + rng.normal(0, 0.5, (n, ny_, nx_))).astype("<f4")
    g[300:303, 1, 1] = np.nan                                  # three missing days in one week, one cell
    g[2000:2010, :, :] = np.nan                                # ten days missing everywhere
    z = out / "cells.zarr"
    shutil.rmtree(z, ignore_errors=True)
    z.mkdir()
    (z / ".zgroup").write_text(json.dumps({"zarr_format": 2}))
    (z / ".zattrs").write_text(json.dumps({}))
    def zarr_array(name, arr, attrs):
        d = z / name
        d.mkdir()
        (d / ".zarray").write_text(json.dumps({"zarr_format": 2, "shape": list(arr.shape), "chunks": list(arr.shape), "dtype": arr.dtype.str,
                                               "compressor": None, "fill_value": "NaN" if arr.dtype.kind == "f" else 0, "order": "C", "filters": None}))
        (d / ".zattrs").write_text(json.dumps(attrs))
        (d / ".".join(["0"] * arr.ndim)).write_bytes(np.ascontiguousarray(arr).tobytes())
    zarr_array("time", np.arange(n, dtype="<f8"), {"_ARRAY_DIMENSIONS": ["time"], "units": "days since 2001-01-01", "calendar": "standard"})
    zarr_array("lat", lat_.astype("<f8"), {"_ARRAY_DIMENSIONS": ["lat"], "units": "degrees_north"})
    zarr_array("lon", lon_.astype("<f8"), {"_ARRAY_DIMENSIONS": ["lon"], "units": "degrees_east"})
    zarr_array("tas", g, {"_ARRAY_DIMENSIONS": ["time", "lat", "lon"], "units": "degC", "long_name": "invented temperature"})

    # Weeks from Monday; 2001-01-01 was a Monday.
    wk = np.arange(n) // 7
    nw = wk.max() + 1
    x = g.reshape(n, -1).astype("f8").T                       # cells by days, row-major cells
    W_ = np.full((x.shape[0], nw), np.nan)
    for k in range(nw):
        sel = wk == k
        for c in range(x.shape[0]):
            v = x[c, sel]
            v = v[np.isfinite(v)]
            if v.size >= 4:
                W_[c, k] = v.mean()
    wstart = [D0 + timedelta(7 * k) for k in range(nw)]
    wkey = np.array([min((noleap_doy(d) - 1) // 7, 51) for d in wstart])
    wbase = np.array([d <= date(2010, 12, 31) for d in wstart])
    A_ = np.full_like(W_, np.nan)
    for c in range(W_.shape[0]):
        for k in range(52):
            sel = (wkey == k)
            m = np.nanmean(np.where(wbase & sel & np.isfinite(W_[c]), W_[c], np.nan))
            A_[c, sel] = W_[c, sel] - m
    latc = np.repeat(lat_, nx_)
    A_ *= np.sqrt(np.cos(np.radians(latc)))[:, None]
    Wc = np.round(np.vstack([np.full(20, 1 / np.sqrt(20)), dip_.ravel() / np.linalg.norm(dip_.ravel())]), 6)   # as the weights file holds them
    mo = sorted({(d.year, d.month) for d in wstart})
    mi_ = np.array([mo.index((d.year, d.month)) for d in wstart])
    expc = {"anomalies": [[None if not np.isfinite(v) else float(v) for v in row] for row in A_]}
    for c in range(2):
        s = Wc[c] @ A_
        expc[f"c{c + 1}_mean"] = [None if not (np.isfinite(s[mi_ == m]).sum() >= 1) else float(np.mean(s[(mi_ == m) & np.isfinite(s)])) for m in range(len(mo))]
    (out / "cells_expected.json").write_text(json.dumps(expc))
    prep_c = ("anomalies of weekly means (week-of-year climatology, base 2001-01-01 to 2010-12-31), covariance scale, cos-latitude area weights of tas, 20 series")
    (out / "cells_weights.json").write_text(json.dumps({"schema": "sg-weights/1", "method": "pca", "words": "fixed weights for the cells projection test",
        "prepared": prep_c, "series": [f"c{i}_{j}" for i in range(ny_) for j in range(nx_)],
        "components": [{"name": "pc1", "weights": [round(float(v), 6) for v in Wc[0]], "fit": "fixed weights: every cell", "sign": "positive when the grid is warmer than usual"},
                       {"name": "pc2", "weights": [round(float(v), 6) for v in Wc[1]], "fit": "fixed weights: east against west", "sign": "positive when the east is warmer than the west"}]}, indent=1))
    print("wrote cells.zarr, cells_expected.json, cells_weights.json")


if __name__ == "__main__":
    main(Path(sys.argv[1]))
