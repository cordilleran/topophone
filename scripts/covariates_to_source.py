"""Covariates to sg-source-json/1: snow pillows, observation wells, ERA5-Land snow depth and MODIS productivity.

Each reads the raw files `scripts/fetch_covariates.py` fetches and writes one daily source over a
chosen window, so the same converter serves a fixed pack (2010 to 2024) and a record to the present.
A day the file does not hold is null: nothing is filled or interpolated. The one exception is said in
words: MODIS productivity is an 8-day total, held on each day of its own 8 days. After writing, the
converter reads its output back and checks every value against the value read from the raw file; any difference exits 1.

  python3 -I scripts/covariates_to_source.py pillows <out.json> <id> <from> <to> <stations.geojson> <CODE.csv>...
  python3 -I scripts/covariates_to_source.py wells   <out.json> <id> <from> <to> <locations.geojson> <OWnnn-average.csv>...
  python3 -I scripts/covariates_to_source.py era5    <out.json> <id> <from> <to> <stations.geojson> <CODE.json>...
  python3 -I scripts/covariates_to_source.py modis   <out.json> <id> <from> <to> <stations.geojson> <PRODUCT_CODE_Y0_Y1.json>...

pillows: BC ENV automated snow pillows, daily snow water equivalent (Aquarius export CSV, mm), with
  swe_flag 1 where the value is still working data (approval level below 1200, not yet approved).
  Stations from the DataBC layer WHSE_WATER_MANAGEMENT.SSL_SNOW_ASWS_STNS_SP.
wells: BC Provincial Groundwater Observation Well Network daily means (portal CSV), depth to water below
  the ground in metres: a larger value is a lower water table. Locations from the DataBC layer
  WHSE_WATER_MANAGEMENT.GW_WATER_WELLS_WRBC_SVW, rounded to 0.001 degree; named by place, not address.
era5: Open-Meteo archive daily mean snow depth (ERA5-Land, m) at each pillow; the site is the ERA5-Land cell
  (0.1 degree) the archive answered with, named after the pillow it stands for. Modelled, not measured.
modis: ORNL DAAC TESViS subsets of Gpp_500m (kg C m-2 per 8 days after the scale factor); out-of-range
  codes (fill, water, barren and the like, above 30000) are null.
Everything here is Open Government Licence - British Columbia (pillows, wells, station layers),
CC BY 4.0 (ERA5-Land via Open-Meteo) or NASA EOSDIS open data (MODIS); see DATA-LICENSES.md."""
import csv, json, math, sys
from datetime import date, timedelta
from pathlib import Path

WELL_PLACE = {"154": "Summerland", "236": "Kelowna (Rutland)", "262": "East Kelowna", "282": "Willowbrook",
              "332": "Oliver", "217": "Grand Forks"}


def fail(msg):
    sys.exit(msg)


def days(d0, d1):
    a, b = date.fromisoformat(d0), date.fromisoformat(d1)
    if b < a:
        fail(f"{d1} is before {d0}")
    return [(a + timedelta(days=k)).isoformat() for k in range((b - a).days + 1)]


def finite(x, where):
    v = float(x)
    if not math.isfinite(v):
        fail(f"{where}: a value is not finite: {x!r}")
    return v


def pillow_sites(path):
    out = {}
    for f in json.loads(Path(path).read_text(encoding="utf-8"))["features"]:
        p = f["properties"]
        lon, lat = f["geometry"]["coordinates"][:2]
        out[p["LOCATION_ID"]] = {"name": p["LOCATION_NAME"], "lat": lat, "lon": lon, "elevation_m": p.get("ELEVATION")}
    return out


def read_pillow(path):
    lines = Path(path).read_text(encoding="utf-8", errors="replace").splitlines()
    h = next((i for i, l in enumerate(lines) if l.startswith("Timestamp")), None)
    if h is None:
        fail(f"{path}: no Timestamp header (not an Aquarius export?)")
    vals = {}
    for r in csv.DictReader(lines[h:]):
        v = (r.get("Value (mm)") or "").strip()
        if not v or v.lower() == "nan":          # Aquarius lists gap rows (grade -3) with no value
            continue
        d = r["Timestamp (UTC)"][:10]
        if d in vals:
            fail(f"{path}: {d} twice")
        appr = int(r["Approval Level"]) if (r.get("Approval Level") or "").strip() else 0
        vals[d] = (finite(v, path), 1.0 if appr < 1200 else 0.0)
    return vals


def read_well(path):
    vals = {}
    with open(path, encoding="utf-8") as fh:
        for r in csv.DictReader(fh):
            v = (r.get("Value") or "").strip()
            if not v:
                continue
            d = r["QualifiedTime"][:10]
            if d in vals:
                fail(f"{path}: {d} twice")
            vals[d] = finite(v, path)
    return vals


def read_era5(path):
    j = json.loads(Path(path).read_text(encoding="utf-8"))
    if j["daily_units"]["snow_depth_mean"] != "m":
        fail(f"{path}: snow depth not in m")
    days, depth = j["daily"]["time"], j["daily"]["snow_depth_mean"]
    if len(days) != len(depth) or len(set(days)) != len(days):
        fail(f"{path}: the days and the depths do not pair one to one")
    vals = {d: finite(v, path) for d, v in zip(days, depth, strict=True) if v is not None}
    return vals, j


def read_modis(path):
    j = json.loads(Path(path).read_text(encoding="utf-8"))
    scale = float(j["meta"]["scale"])
    comps = sorted((s["calendar_date"], s["data"][0]) for s in j["subset"])
    if len({c[0] for c in comps}) != len(comps):
        fail(f"{path}: a composite date twice")
    vals = {}
    for k, (d, raw) in enumerate(comps):
        start = date.fromisoformat(d)
        nxt = date.fromisoformat(comps[k + 1][0]) if k + 1 < len(comps) else start + timedelta(days=8)
        # Never past its 8 days, nor the next composite, nor 31 December: the composites start
        # again on 1 January, so the year's last is shorter (even when the next is missing).
        end = min(nxt, start + timedelta(days=8), date(start.year + 1, 1, 1))
        v = None if not (0 <= raw <= 30000) else round(raw * scale, 6)
        for n in range((end - start).days):
            vals[(start + timedelta(days=n)).isoformat()] = v
    return {d: v for d, v in vals.items() if v is not None}, j


def write(out, sid, about, dates, sites, variables, series):
    """series: {var: [ {date: value} per site ]}."""
    n = len(dates)
    arrays = {"time": list(range(n))}
    for k in variables:
        arrays[k] = [s.get(t) for s in series[k] for t in dates]
    src = {"schema": "sg-source-json/1", "about": about,
           "descriptor": {"id": sid, "kind": "sg-source-json", "dims": {"station": len(sites), "time": n},
                          "variables": {"time": {"dims": ["time"], "dtype": "f64", "units": f"days since {dates[0]}", "attributes": {"calendar": "standard"}},
                                        **{k: {"dims": ["station", "time"], "dtype": "f32", "units": u, "attributes": a} for k, (u, a) in variables.items()}},
                          "site_dim": "station", "sites": sites},
           "arrays": arrays}
    Path(out).write_text(json.dumps(src, separators=(",", ":"), allow_nan=False), encoding="utf-8")
    # Read it back: every value equals its source, as an f32 would hold it, and every null is a day the file lacks.
    back = json.loads(Path(out).read_text(encoding="utf-8"))
    bad = 0
    for k in variables:
        a = back["arrays"][k]
        for i, s in enumerate(series[k]):
            for j, t in enumerate(dates):
                want, got = s.get(t), a[i * n + j]
                if (want is None) != (got is None) or (want is not None and abs(want - got) > 1e-6 * max(1.0, abs(want))):
                    bad += 1
    if bad:
        fail(f"{out}: {bad} values differ from those read from the raw files")
    for i, st in enumerate(sites):
        counts = ", ".join(f"{k} {sum(series[k][i].get(t) is not None for t in dates)}" for k in variables)
        print(f"{st['id']} {st['name']}: {counts} of {n} days")
    print(f"wrote {out} ({n} days, {Path(out).stat().st_size // 1024} KB); every value equals the value read from its raw file")


def main(a):
    if len(a) < 7 or a[0] not in ("pillows", "wells", "era5", "modis"):
        fail(__doc__)
    kind, out, sid, d0, d1, meta, files = a[0], a[1], a[2], a[3], a[4], a[5], a[6:]
    dates = days(d0, d1)
    inside = lambda vals: {d: v for d, v in vals.items() if d0 <= d <= d1}
    span = f"{d0} to {d1}"
    if kind == "pillows":
        st = pillow_sites(meta)
        sites, swe, flag = [], [], []
        for f in files:
            code = Path(f).stem
            if code not in st:
                fail(f"{code}: not in the station layer")
            s = st[code]
            sites.append({"id": code, "name": f"{s['name']} pillow, {s['elevation_m']} m", "lat": s["lat"], "lon": s["lon"]})
            v = inside(read_pillow(f))
            swe.append({d: x[0] for d, x in v.items()}); flag.append({d: x[1] for d, x in v.items() if x[1]})
        about = (f"BC Ministry of Environment automated snow pillows, daily snow water equivalent, {span}, from the BC ENV Aquarius "
                 "data export (SW.Daily); Open Government Licence - British Columbia. Measured on the plateau above the valley. "
                 "swe_flag 1 marks working data not yet approved. A day with no reading is a gap. Converted by scripts/covariates_to_source.py.")
        write(out, sid, about, dates, sites,
              {"swe": ("mm", {"long_name": "snow water equivalent on the pillow", "valid_min": "0"}),
               "swe_flag": ("1", {"flag_values": "1", "flag_meanings": "working_data_not_yet_approved"})},
              {"swe": swe, "swe_flag": flag})
    elif kind == "wells":
        loc = {}
        for f in json.loads(Path(meta).read_text(encoding="utf-8"))["features"]:
            p = f["properties"]
            loc[str(p["OBSERVATION_WELL_NUMBER"])] = (f["geometry"]["coordinates"], p.get("AQUIFER_ID"), p.get("FINISHED_WELL_DEPTH"))
        sites, depth = [], []
        for f in files:
            num = Path(f).name.split("-")[0][2:].lstrip("0")
            if num not in loc or num not in WELL_PLACE:
                fail(f"OW{num}: no location or no place name")
            (lon, lat), aq, fd = loc[num]
            sites.append({"id": f"OW{num.zfill(3)}", "name": f"{WELL_PLACE[num]} well (OW{num.zfill(3)}, aquifer {aq})",
                          "lat": round(lat, 3), "lon": round(lon, 3)})
            depth.append(inside(read_well(f)))
        about = (f"BC Provincial Groundwater Observation Well Network, daily mean depth to water below the ground, {span}, from the "
                 "provincial observation well portal; locations from the DataBC well layer, rounded to 0.001 degree. Open Government "
                 "Licence - British Columbia. A larger depth is a lower water table. A day with no reading is a gap. "
                 "Converted by scripts/covariates_to_source.py.")
        write(out, sid, about, dates, sites,
              {"depth": ("m", {"long_name": "depth to water below the ground", "positive": "down"})}, {"depth": depth})
    elif kind == "era5":
        st = pillow_sites(meta)
        sites, sd = [], []
        for f in files:
            code = Path(f).stem
            v, j = read_era5(f)
            sites.append({"id": code, "name": f"ERA5-Land cell at {st[code]['name']} ({j['latitude']:.2f} N, {-j['longitude']:.2f} W)",
                          "lat": j["latitude"], "lon": j["longitude"]})
            sd.append(inside(v))
        about = (f"ERA5-Land reanalysis daily mean snow depth, {span}, at the ERA5-Land cell over each plateau snow pillow, via the Open-Meteo "
                 "archive API (Munoz-Sabater et al. 2021, ESSD 13, 4349-4383). Modelled, not measured: a land-model cell about 9 km across, not the pillow. Contains modified Copernicus "
                 "Climate Change Service information; CC BY 4.0. Days the archive has not yet filled are gaps. "
                 "Converted by scripts/covariates_to_source.py.")
        write(out, sid, about, dates, sites, {"snow_depth": ("m", {"long_name": "daily mean snow depth, ERA5-Land (modelled)", "valid_min": "0"})},
              {"snow_depth": sd})
    else:
        st = pillow_sites(meta)
        sites, gpp, products = [], [], set()
        for f in files:
            code = Path(f).stem.split("_")[1]
            v, j = read_modis(f)
            products.add(j["product"])
            sites.append({"id": code, "name": f"500 m cell at {st[code]['name']}", "lat": j["latitude"], "lon": j["longitude"]})
            gpp.append(inside(v))
        about = (f"MODIS/Terra gross primary productivity ({', '.join(sorted(products))}, version 061, 500 m), {span}, at the 500 m "
                 "cell around each site, through the ORNL DAAC TESViS web service. Satellite-modelled, not measured on the ground. "
                 "Each value is an 8-day total, held on each day of its own 8 days (the last of a year runs to 31 December). "
                 "Running, S. and Zhao, M. (2021), doi:10.5067/MODIS/MOD17A2HGF.061; NASA EOSDIS data, used without restriction. "
                 "Converted by scripts/covariates_to_source.py.")
        write(out, sid, about, dates, sites,
              {"gpp": ("kg m-2", {"long_name": "gross primary productivity, carbon, 8-day total held over its 8 days", "valid_min": "0"})},
              {"gpp": gpp})


if __name__ == "__main__":
    main(sys.argv[1:])
