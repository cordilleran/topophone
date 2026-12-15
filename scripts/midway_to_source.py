"""Converts the raw files from scripts/midway_fetch.py into the Midway pack's sources (sg-source-json/2).

  python3 -I scripts/midway_to_source.py <rawdir> <outdir>

Writes to <outdir>, one file each:
  midway_kettle.src.json       Kettle River near Ferry (USGS 12401500), daily mean discharge with codes, 1996 on
  midway_boundary.src.json     Boundary Creek near Boundary Falls (WSC 08NN029), daily discharge and level, 2024 on:
                               HYDAT where it reaches, then daily means of the real-time five-minute data (provisional)
  midway_ow444.src.json        Observation well OW444, daily mean depth to water, its whole record (2018 on)
  midway_era5.src.json         Modelled weather at Midway, daily, 1996 on: ERA5-Land temperatures and snow depth,
                               ERA5 precipitation, rain and snowfall
  midway_projections.src.json  CanDCS-U6 monthly ensemble percentiles 1996-2056: historical runs to 2014, then
                               SSP1-2.6, SSP2-4.5 and SSP5-8.5
  midway_normals.src.json      Streamflow normals by day of year (1961-1990, 1991-2020, 2016-2025, 1929-1977) for the
                               Kettle near Ferry and Boundary Creek near Midway (WSC 08NN011), laid on the calendar 1996-2056
  midway_daylength.src.json    Day length at Midway, computed, 1996-2056

Gaps stay gaps: a missing day is null, never filled. Every file is read back and each value compared with
the value worked out from the raw files; the script exits 1 on any mismatch. CanDCS-U6 needs rasterio
(the geospatial environment); the rest is the standard library."""
import csv
import json
import math
import sys
from collections import defaultdict
from datetime import date, datetime, timedelta, timezone
from pathlib import Path

CFS = 0.028316846592
T0 = date(1996, 1, 1)
T_END = date(2056, 12, 31)
MIDWAY = (49.0094, -118.7811)
ECCC_LICENCE = "Environment and Climate Change Canada Data Services End-use Licence 2.1.1"
CCBY_C3S = "CC BY 4.0 (Copernicus Climate Change Service)"
NORMALS = [("1961_1990", 1961, 1990), ("1991_2020", 1991, 2020), ("2016_2025", 2016, 2025), ("1929_1977", 1929, 1977)]
HALF_WINDOW = 7          # a normal for a day reads the 15 days centred on it, in every year of the period
MIN_YEARS = 5            # and needs at least this many years with a value in that window
RT_MIN_SHARE = 0.8       # a real-time day needs 80 percent of its 288 five-minute readings
LST = timezone(timedelta(hours=-8))   # WSC daily means are in local standard time


def days(d0, d1):
    return [d0 + timedelta(days=k) for k in range((d1 - d0).days + 1)]


def var(units, long_name, dtype="f64", **attrs):
    a = {"long_name": long_name, **{k: str(v) for k, v in attrs.items() if v is not None}}
    return {"dims": ["site", "time"], "dtype": dtype, "units": units, "attributes": a}


def flagvar(values, meanings):
    return {"dims": ["site", "time"], "dtype": "f32", "units": "1",
            "attributes": {"flag_values": " ".join(map(str, values)), "flag_meanings": " ".join(meanings)}}


def write(out, sid, about, t0, offsets, sites, variables, arrays, stamp=None):
    """arrays: name -> list (one site) or list of lists (one per site), stored flat, site by site."""
    flat = {k: [x for row in v for x in row] if v and isinstance(v[0], list) else v for k, v in arrays.items()}
    for k, v in flat.items():
        if len(v) != len(sites) * len(offsets):
            raise SystemExit(f"{sid}.{k}: {len(v)} values for {len(sites)} sites by {len(offsets)} steps")
    arrays = flat
    tv = {"dims": ["time"], "dtype": "f64", "units": f"days since {t0.isoformat()}", "attributes": {"calendar": "standard"}}
    if stamp:
        tv["attributes"]["stamp"] = stamp
    src = {"schema": "sg-source-json/2", "about": about,
           "descriptor": {"id": sid, "kind": "sg-source-json", "dims": {"site": len(sites), "time": len(offsets)},
                          "variables": {"time": tv, **variables}, "site_dim": "site", "sites": sites},
           "arrays": {"time": offsets, **arrays}}
    p = out / f"{sid}.src.json"
    p.write_text(json.dumps(src, separators=(",", ":"), allow_nan=False))
    back = json.loads(p.read_text())["arrays"]
    bad = [k for k in arrays if back[k] != arrays[k]] + ([] if back["time"] == offsets else ["time"])
    print(f"{p.name}: {len(offsets)} steps, {len(variables)} variables, {p.stat().st_size // 1024} KB"
          + (f"  MISMATCH {bad}" if bad else ""))
    return not bad


def rnd(x, n=4):
    return None if x is None else round(x, n)


# ---- Kettle River near Ferry (USGS)

def read_usgs(raw):
    rows = {}
    with open(raw / "usgs" / "12401500_dv.rdb") as f:
        lines = [l.rstrip("\n").split("\t") for l in f if not l.startswith("#")]
    head = lines[0]
    iv = next(i for i, h in enumerate(head) if h.endswith("_00060_00003"))
    for r in lines[2:]:
        if len(r) > iv + 1 and r[iv] not in ("", "Ice", "Eqp", "Bkw"):
            rows[date.fromisoformat(r[2])] = (round(float(r[iv]) * CFS, 4), r[iv + 1])
    return rows


USGS_CODES = {"A": 1, "A:e": 2, "P": 3, "A:>": 4, "P:e": 5}


def kettle(raw, out):
    rows = read_usgs(raw)
    last = max(rows)
    ds = days(T0, last)
    flow = [rows[d][0] if d in rows else None for d in ds]
    flag = [USGS_CODES.get(rows[d][1], 6) if d in rows else None for d in ds]
    prov = sum(1 for f in flag if f in (3, 5))
    about = (f"Daily mean discharge, Kettle River near Ferry, Washington (USGS 12401500), {T0} to {last}, converted from "
             f"cubic feet per second. {prov} days are provisional (code P) and may be revised. US public domain. "
             "Converted by scripts/midway_to_source.py.")
    v = {"flow": var("m3 s-1", "daily mean discharge", statistic="mean", credit="US Geological Survey, 12401500 Kettle River near Ferry",
                     licence="US public domain", address="https://waterdata.usgs.gov/monitoring-location/12401500/"),
         "flow_flag": flagvar([1, 2, 3, 4, 5, 6], ["approved", "approved_estimated", "provisional", "approved_greater_than",
                                                    "provisional_estimated", "other_code"])}
    site = [{"id": "12401500", "name": "Kettle River near Ferry", "lat": 48.98128428, "lon": -118.7664259}]
    return write(out, "midway_kettle", about, T0, [(d - T0).days for d in ds], site, v, {"flow": flow, "flow_flag": flag}), rows


# ---- Boundary Creek near Boundary Falls (WSC 08NN029)

def boundary(raw, out):
    w = json.loads((raw / "wsc" / "08NN029.json").read_text())
    hy = {date.fromisoformat(r["DATE"]): r for r in w["daily"]}
    hy_last = max(hy)
    sym = {"Ice Conditions": 1, "Estimated": 2, "Partial Day": 3, "Dry": 4, "Revised": 5}
    # Real-time five-minute values to daily means in local standard time, for days after HYDAT.
    acc = defaultdict(lambda: {46: [], 47: []})
    for f in sorted((raw / "realtime").glob("08NN029_*.csv")):
        with open(f, encoding="utf-8-sig") as fh:
            for r in csv.reader(fh):
                if not r or r[0].strip() != "08NN029" or not r[3]:
                    continue
                t = datetime.fromisoformat(r[1].replace("Z", "+00:00")).astimezone(LST)
                acc[t.date()][int(r[2])].append((t, float(r[3])))
    rt = {}
    for d, p in acc.items():
        if d <= hy_last:
            continue
        row = {}
        for par in (46, 47):
            vals = {t: v for t, v in p[par]}            # the service repeats a stamp across monthly requests
            if len(vals) >= RT_MIN_SHARE * 288:
                row[par] = round(sum(vals.values()) / len(vals), 4)
        if row:
            rt[d] = row
    first = min(hy)
    last = max([hy_last, *rt])
    ds = days(first, last)
    q, lv, qf = [], [], []
    for d in ds:
        if d in hy:
            r = hy[d]
            q.append(rnd(r["DISCHARGE"])); lv.append(rnd(r["LEVEL"]))
            qf.append(sym.get(r["DISCHARGE_SYMBOL_EN"], 6) if r["DISCHARGE_SYMBOL_EN"] else (0 if r["DISCHARGE"] is not None else None))
        elif d in rt:
            q.append(rt[d].get(47)); lv.append(rt[d].get(46)); qf.append(7)
        else:
            q.append(None); lv.append(None); qf.append(None)
    st = w["station"]
    lon, lat = st["geometry"]["coordinates"][:2]
    nrt = sum(1 for f in qf if f == 7)
    about = (f"Boundary Creek near Boundary Falls (WSC 08NN029), a gauge opened in 2024, {first} to {last}. To {hy_last}: HYDAT "
             f"daily means (ECCC OGC API, hydrometric-daily-mean). After it: {nrt} days averaged here from the real-time "
             "five-minute data (local standard time, at least 80 percent of a day's readings), provisional and unchecked. "
             f"{ECCC_LICENCE}. Converted by scripts/midway_to_source.py.")
    credit = "Environment and Climate Change Canada, Water Survey of Canada, 08NN029 Boundary Creek near Boundary Falls"
    addr = "https://wateroffice.ec.gc.ca/report/real_time_e.html?stn=08NN029"
    v = {"discharge": var("m3 s-1", "daily mean discharge", statistic="mean", credit=credit, licence=ECCC_LICENCE, address=addr),
         "level": var("m", "daily mean water level (gauge datum)", statistic="mean", credit=credit, licence=ECCC_LICENCE, address=addr),
         "discharge_flag": flagvar([0, 1, 2, 3, 4, 5, 6, 7], ["hydat", "hydat_ice_conditions", "hydat_estimated", "hydat_partial_day",
                                                             "hydat_dry", "hydat_revised", "hydat_other", "realtime_provisional"])}
    site = [{"id": "08NN029", "name": "Boundary Creek near Boundary Falls", "lat": round(lat, 6), "lon": round(lon, 6)}]
    return write(out, "midway_boundary", about, first, [(d - first).days for d in ds], site, v,
                 {"discharge": q, "level": lv, "discharge_flag": qf})


# ---- Observation well OW444

def ow444(raw, out):
    rows = {}
    with open(raw / "well" / "OW444-average.csv") as f:
        for r in csv.DictReader(f):
            if r["Value"] not in ("", "NA"):
                rows[date.fromisoformat(r["QualifiedTime"][:10])] = round(float(r["Value"]), 4)
    first, last = min(rows), max(rows)
    ds = days(first, last)
    about = (f"Daily mean depth to water below ground, observation well OW444 at Midway, {first} to {last}, from the Provincial "
             "Groundwater Observation Well Network's daily averages. A larger depth is less water. Open Government Licence - "
             "British Columbia. Converted by scripts/midway_to_source.py.")
    v = {"depth": var("m", "depth to water", statistic="mean", credit="Province of British Columbia, observation well OW444",
                      licence="Open Government Licence - British Columbia", direction="down",
                      address="https://www2.gov.bc.ca/gov/content/environment/air-land-water/water/groundwater-wells-aquifers/groundwater-observation-well-network")}
    site = [{"id": "OW444", "name": "Observation well OW444, Midway", "lat": 49.0128, "lon": -118.7739}]
    return write(out, "midway_ow444", about, first, [(d - first).days for d in ds], site, v, {"depth": [rows.get(d) for d in ds]})


# ---- Modelled weather (ERA5-Land, ERA5)

def era5(raw, out):
    land = json.loads((raw / "era5" / "midway.json").read_text())
    pr = json.loads((raw / "era5" / "midway_precip.json").read_text())
    tl = [date.fromisoformat(t) for t in land["daily"]["time"]]
    tp = [date.fromisoformat(t) for t in pr["daily"]["time"]]
    L = {k: dict(zip(tl, v)) for k, v in land["daily"].items() if k != "time"}
    P = {k: dict(zip(tp, v)) for k, v in pr["daily"].items() if k != "time"}
    last = max(d for d in tl if L["temperature_2m_mean"][d] is not None)
    ds = days(T0, last)
    credit_l = "Contains modified Copernicus Climate Change Service information: ERA5-Land, via Open-Meteo"
    credit_e = "Contains modified Copernicus Climate Change Service information: ERA5, via Open-Meteo"
    addr = "https://open-meteo.com/en/docs/historical-weather-api"
    spec = [("tmean", L, "temperature_2m_mean", "degC", "daily mean air temperature at 2 m, ERA5-Land (modelled)", "mean", credit_l, 2),
            ("tmax", L, "temperature_2m_max", "degC", "daily highest air temperature at 2 m, ERA5-Land (modelled)", "maximum", credit_l, 2),
            ("tmin", L, "temperature_2m_min", "degC", "daily lowest air temperature at 2 m, ERA5-Land (modelled)", "minimum", credit_l, 2),
            ("snow_depth", L, "snow_depth_mean", "m", "daily mean snow depth, ERA5-Land (modelled)", "mean", credit_l, 3),
            ("precip", P, "precipitation_sum", "mm", "daily precipitation, ERA5 (modelled)", "sum", credit_e, 2),
            ("rain", P, "rain_sum", "mm", "daily rain, ERA5 (modelled)", "sum", credit_e, 2),
            ("snowfall", P, "snowfall_sum", "cm", "daily snowfall, ERA5 (modelled)", "sum", credit_e, 2)]
    v, arr = {}, {}
    for name, D, key, units, ln, stat, cr, n in spec:
        v[name] = var(units, ln, statistic=stat, credit=cr, licence=CCBY_C3S, address=addr)
        arr[name] = [rnd(D[key].get(d), n) for d in ds]
    about = (f"Modelled, not measured: daily weather at Midway, {T0} to {last}, from reanalysis via the Open-Meteo archive API. "
             f"Temperatures and snow depth from the ERA5-Land cell (about 9 km; cell centre {land['latitude']} N, "
             f"{-land['longitude']} W, model height {land['elevation']} m). Precipitation, rain and snowfall from the ERA5 cell "
             f"(about 25 km; centre {pr['latitude']} N, {-pr['longitude']} W), since the archive's ERA5-Land has none. "
             "It carries on where the Midway climate station stopped in June 2023, and reaches back before it. Days the archive "
             "has not filled are gaps. Munoz-Sabater et al. (2021) ESSD 13, 4349-4383; Hersbach et al. (2020) QJRMS 146, "
             f"1999-2049. {CCBY_C3S}. Converted by scripts/midway_to_source.py.")
    site = [{"id": "midway_era5", "name": "Midway (reanalysis cells)", "lat": MIDWAY[0], "lon": MIDWAY[1]}]
    return write(out, "midway_era5", about, T0, [(d - T0).days for d in ds], site, v, arr)


# ---- CanDCS-U6 projections, monthly

CANDCS = [("tmean", "AirTemp", "degC", "monthly mean of daily mean temperature", "mean"),
          ("tmax", "AirTempMax", "degC", "monthly mean of daily highest temperature", "mean"),
          ("tmin", "AirTempMin", "degC", "monthly mean of daily lowest temperature", "mean"),
          ("precip", "Precip", "mm", "monthly total precipitation", "sum")]


def read_tifs(raw, cid):
    import rasterio
    vals = []
    for f in sorted((raw / "candcs").glob(f"{cid}_b*.tif"), key=lambda p: int(p.stem.rsplit("_b", 1)[1].split("-")[0])):
        with rasterio.open(f) as r:
            a = r.read()
            nod = r.nodata
            b0, b1 = map(int, f.stem.rsplit("_b", 1)[1].split("-"))
            if r.count != b1 - b0 + 1:
                raise SystemExit(f"{f.name}: {r.count} bands, expected {b1 - b0 + 1}")
            for k in range(r.count):
                x = float(a[k].ravel()[0])
                vals.append(None if (nod is not None and x == nod) or not math.isfinite(x) else x)
    return vals


def projections(raw, out):
    months = [date(y, m, 1) for y in range(1996, 2057) for m in range(1, 13)]
    nh = (2014 - 1996 + 1) * 12
    v, arr = {}, {}
    for name, cv, units, ln, stat in CANDCS:
        for p in (10, 50, 90):
            hist = read_tifs(raw, f"CanDCSU6_{cv}-Pct{p}_1950-2014_P1M")
            if len(hist) != nh:
                raise SystemExit(f"{cv} p{p} historical: {len(hist)} months, expected {nh}")
            for ssp in ("SSP126", "SSP245", "SSP585"):
                proj = read_tifs(raw, f"CanDCSU6-{ssp}_{cv}-Pct{p}_2015-2100_P1M")
                if len(proj) != len(months) - nh:
                    raise SystemExit(f"{cv} {ssp} p{p}: {len(proj)} months, expected {len(months) - nh}")
                key = f"{name}_{ssp.lower()}_p{p}"
                v[key] = var(units, f"{ln}, {p}th percentile of 26 models, historical to 2014 then {ssp[:4]}-{ssp[4]}.{ssp[5]} (modelled)",
                             statistic=stat if p == 50 else None,
                             credit="ECCC and PCIC, CanDCS-U6 (BCCAQv2) statistically downscaled CMIP6, via MSC GeoMet-Climate",
                             licence=ECCC_LICENCE + "; CMIP6 terms of use",
                             address="https://eccc-msc.github.io/open-data/msc-data/climate_candcs-u6/readme_candcs-u6_en/")
                arr[key] = [rnd(x, 3) for x in hist + proj]
    v["forcing"] = flagvar([1, 2], ["historical", "scenario"])
    arr["forcing"] = [1] * nh + [2] * (len(months) - nh)
    about = ("Modelled, not measured: monthly climate projections at the Midway cell (about 6 by 10 km), 1996-01 to 2056-12, "
             "from CanDCS-U6: 26 CMIP6 global models statistically downscaled for Canada by PCIC and ECCC (BCCAQv2, target "
             "NRCANmet). Each value is a percentile across the 26 models (10th, 50th, 90th), not one model's run, so a line "
             "is smoother than any year will be. To 2014 every scenario carries the same historical runs (forcing 1); from 2015 "
             "they part: SSP1-2.6, SSP2-4.5 and SSP5-8.5. Time stamps mark the start of each month. The whole span overlaps the "
             "ERA5 file to 2026, so modelled and reanalysed weather can be heard together. Cannon, Sobie and Murdock (2015) "
             f"J. Climate 28, 6938-6959. {ECCC_LICENCE}; model data under the CMIP6 terms of use. Converted by scripts/midway_to_source.py.")
    site = [{"id": "candcs_midway", "name": "Midway (CanDCS-U6 cell)", "lat": 49.0417, "lon": -118.7917}]
    return write(out, "midway_projections", about, T0, [(m - T0).days for m in months], site, v, arr, stamp="start")


# ---- Streamflow normals

def doy(d):
    """Day of year on a 365-day calendar: 29 February reads as 28 February."""
    return (date(2001, d.month, min(d.day, 28) if d.month == 2 else d.day) - date(2001, 1, 1)).days


def pct(xs, q):
    s = sorted(xs)
    k = (len(s) - 1) * q / 100
    f = math.floor(k)
    return s[f] if f == len(s) - 1 else s[f] + (s[f + 1] - s[f]) * (k - f)


def normal(series, y0, y1):
    """series: date -> value. Returns doy -> (p10, p50, p90) or None."""
    by = defaultdict(list)        # doy -> [(year, value)]
    for d, x in series.items():
        if y0 <= d.year <= y1 and x is not None:
            by[doy(d)].append((d.year, x))
    res = {}
    for k in range(365):
        win = [yv for j in range(-HALF_WINDOW, HALF_WINDOW + 1) for yv in by[(k + j) % 365]]
        years = {y for y, _ in win}
        if len(years) >= MIN_YEARS:
            xs = [x for _, x in win]
            res[k] = (pct(xs, 10), pct(xs, 50), pct(xs, 90))
        else:
            res[k] = None
    return res


def normals(raw, out, usgs_rows):
    kettle_s = {d: x for d, (x, _) in usgs_rows.items()}
    w = json.loads((raw / "wsc" / "08NN011.json").read_text())
    bnd_s = {date.fromisoformat(r["DATE"]): r["DISCHARGE"] for r in w["daily"] if r["DISCHARGE"] is not None}
    ds = days(T0, T_END)
    v, arr, cover = {}, {}, {}
    for tag, y0, y1 in NORMALS:
        nk, nb = normal(kettle_s, y0, y1), normal(bnd_s, y0, y1)
        cover[tag] = (sum(1 for x in nk.values() if x), sum(1 for x in nb.values() if x))
        for i, q in ((0, 10), (1, 50), (2, 90)):
            key = f"q{q}_{tag}"
            v[key] = var("m3 s-1", f"{q}th percentile of daily mean discharge for this day of the year, {y0}-{y1}",
                         statistic="median" if q == 50 else None,
                         method=f"day-of-year percentile over the {2 * HALF_WINDOW + 1} days centred on each day, in every year "
                                f"{y0}-{y1}; at least {MIN_YEARS} years with a value, or a gap; 29 February reads as 28 February",
                         credit="USGS 12401500 (Kettle near Ferry); ECCC Water Survey of Canada 08NN011 (Boundary Creek near Midway)")
            arr[key] = [[rnd(nk[doy(d)][i] if nk[doy(d)] else None, 3) for d in ds],
                        [rnd(nb[doy(d)][i] if nb[doy(d)] else None, 3) for d in ds]]
    about = ("Computed from measured flow: streamflow normals by day of the year, repeated on the calendar 1996-2056 so they "
             "play beside the record as a bed. Four periods: 1961-1990 and 1991-2020 (the standard periods), 2016-2025 (recent "
             "ten years) and 1929-1977 (the span of the old Boundary Creek gauge). Two sites: the Kettle River near Ferry (USGS "
             "12401500, from 1928) and Boundary Creek near Midway (WSC 08NN011, 1929-1977, mostly April to September and many "
             "years missing; a day with fewer than five years in its window is a gap). Days covered of 365, Kettle and Boundary: "
             + "; ".join(f"{t.replace('_', '-')} {a} and {b}" for t, (a, b) in cover.items())
             + f". US public domain (USGS); {ECCC_LICENCE} (WSC). Computed by scripts/midway_to_source.py.")
    sites = [{"id": "12401500", "name": "Kettle River near Ferry", "lat": 48.98128428, "lon": -118.7664259},
             {"id": "08NN011", "name": "Boundary Creek near Midway (1929-1977)", "lat": 49.00222, "lon": -118.76167}]
    ok = write(out, "midway_normals", about, T0, [(d - T0).days for d in ds], sites, v, arr)
    # Read-back against the raw: recompute one day per period from the raw series directly.
    d = date(2020, 6, 1)
    for tag, y0, y1 in NORMALS:
        xs = [x for dd, x in kettle_s.items() if y0 <= dd.year <= y1 and abs((date(2001, dd.month, min(dd.day, 28)) - date(2001, 6, 1)).days) <= HALF_WINDOW]
        k = (d - T0).days
        got = json.loads((out / "midway_normals.src.json").read_text())["arrays"][f"q50_{tag}"][k]
        if xs and abs(rnd(pct(xs, 50), 3) - got) > 1e-9:
            print(f"normals {tag}: 1 June median {got} against {pct(xs, 50)} from the raw"); ok = False
    return ok, cover


# ---- Day length

def daylength(out):
    lat = MIDWAY[0]

    def hours(d):
        decl = math.radians(23.44) * math.sin(2 * math.pi * (284 + d.timetuple().tm_yday) / 365)
        c = -math.tan(math.radians(lat)) * math.tan(decl)
        return round(24 / math.pi * math.acos(max(-1.0, min(1.0, c))), 4)

    ds = days(T0, T_END)
    about = (f"Modelled, not measured: hours of daylight at {lat} N, {T0} to {T_END}, from the sun's declination (after "
             "Cooper 1969), as in scripts/daylength_to_source.py. No refraction, no terrain: the valley's hills shorten the real day. "
             "CC BY 4.0 (this project). Computed by scripts/midway_to_source.py.")
    v = {"daylength": var("h", "day length (computed, not measured)", statistic="point", licence="CC BY 4.0 (this project)",
                          credit="Computed by Topophone; declination after Cooper (1969) Solar Energy 12(3), 333-346")}
    site = [{"id": "sun_midway", "name": f"Daylight at Midway, {lat} N (computed)", "lat": lat, "lon": MIDWAY[1]}]
    return write(out, "midway_daylength", about, T0, [(d - T0).days for d in ds], site, v, {"daylength": [hours(d) for d in ds]})


if __name__ == "__main__":
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    raw, out = Path(sys.argv[1]), Path(sys.argv[2])
    out.mkdir(parents=True, exist_ok=True)
    ok_k, usgs_rows = kettle(raw, out)
    oks = [ok_k, boundary(raw, out), ow444(raw, out), era5(raw, out)]
    if any((raw / "candcs").glob("*.tif")):
        oks.append(projections(raw, out))
    else:
        print("midway_projections: no CanDCS-U6 files in the raw folder; run midway_fetch.py candcs")
    ok_n, cover = normals(raw, out, usgs_rows)
    oks += [ok_n, daylength(out)]
    if not all(oks):
        sys.exit("MISMATCH: see above")
    print("all files read back and match")
