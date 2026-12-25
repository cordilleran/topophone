"""Converts the raw files from scripts/saltspring_fetch.py into the Salt Spring pack's ten sources
(sg-source-json/2). Stdlib only.

  python3 -I scripts/saltspring_to_source.py <rawdir> <outdir>
  python3 -I scripts/saltspring_to_source.py --check <rawdir>

Writes to <outdir>, one file each, named as in data/saltspring/:
  saltspring_climate       ECCC climate-monthly, six stations
  saltspring_ocean         DFO shore stations: Active Pass, Entrance Island, Race Rocks
  saltspring_tides         PSMSL monthly mean sea level, four gauges, and its anomaly
  saltspring_era5          monthly values from ERA5-Land and ERA5 daily
  saltspring_well          observation well OW373, monthly mean depth to water
  pacific_indices          NOAA and NASA monthly indices
  saltspring_cycles        day length, the lunar nodal cycle and the king-tide index, computed
  saltspring_island_year   the fields of the song The Island Year, derived from the above
  saltspring_tides_year    the fields of the song Tides and Currents, derived from the above
  saltspring_grower        a grower's climate from ERA5-Land hourly and daily and ERA5 daily

All share one monthly calendar, 1973-01 to 2026-11. A measured value that is missing is null, never filled. The
derived fields are not all gap-keeping:
  - ERA5 monthly values use the days present (20 or more; 25 or more for sums), and the well's months 15 or more.
  - The grower's monthly values use the days that have a value; a month or a year with none is null. Its yearly
    fields are held over all twelve months, and some are given for 2026, which ends in November.
  - The songs' season and year values are averaged from the months that have a value, however few, and held over
    every month of the season or year, those without one included. The freshet's two windows are the same.
  - The tides song's chord takes a neutral chord by turns where a half-year has no index (all of 2026).
  - The PDO's 36-month mean holds fewer months near the two ends of its record.
A raw file that is missing, or is not the expected file, stops the run with its name.

--check rebuilds into a temporary folder and compares with data/saltspring/: the bytes, and where they differ
the descriptor and each array. It exits 1 on any difference."""
import calendar
import csv
import json
import math
import sys
import tempfile
from contextlib import contextmanager
from datetime import date
from pathlib import Path

SHIPPED = Path(__file__).resolve().parent.parent / "data" / "saltspring"
T0 = date(1973, 1, 1)
MONTHS = [(y, m) for y in range(1973, 2027) for m in range(1, 13) if (y, m) <= (2026, 11)]
NT = len(MONTHS)
IDX = {f"{y:04d}-{m:02d}": i for i, (y, m) in enumerate(MONTHS)}
OFFSETS = [float((date(y, m, 1) - T0).days) for y, m in MONTHS]
YEARS = sorted({y for y, _ in MONTHS})

ECCC_LIC = "Environment and Climate Change Canada Data Services End-use Licence 2.1.1"
ECCC_URL = "https://api.weather.gc.ca/collections/climate-monthly"
OGL_CA = "Open Government Licence - Canada"
OGL_BC = "Open Government Licence - British Columbia"
CCBY_C3S = "CC BY 4.0 (Copernicus Climate Change Service via Open-Meteo)"
PSMSL_LIC = "PSMSL (Permanent Service for Mean Sea Level); Canadian data courtesy CHS/DFO"
PSMSL_URL = "https://psmsl.org/data/obtaining/"
DFO_URL = "https://open.canada.ca/data/en/dataset/719955f2-bf8e-44f7-bc26-6bd623e82884"
WELL_URL = "https://www.env.gov.bc.ca/wsd/data_searches/obswell/map/data/OW373-average.csv"
METEO_URL = "https://open-meteo.com/en/docs/historical-weather-api"
US_PD = "Public domain: a work of the US federal government (17 U.S.C. 105); the publisher asks to be credited"
SSI = (48.8167, -123.5000)


@contextmanager
def reading(path):
    """Whatever goes wrong while a raw file is read stops the run with the file's name."""
    try:
        yield
    except (OSError, ValueError, KeyError, IndexError, TypeError, StopIteration, AttributeError) as e:
        raise SystemExit(f"{path}: not the expected file ({type(e).__name__}: {e})")


def require(ok, path, what):
    if not ok:
        raise SystemExit(f"{path}: {what}")


def has_value(xs):
    return any(x is not None for x in xs)


def read_json(path):
    return json.loads(path.read_text(encoding="utf-8"))


def num(v, digits=4):
    """A finite number, rounded, or None."""
    if v is None or v == "":
        return None
    try:
        f = float(v)
    except (TypeError, ValueError):
        return None
    return round(f, digits) if math.isfinite(f) else None


def mean(xs):
    xs = [x for x in xs if x is not None and math.isfinite(x)]
    return sum(xs) / len(xs) if xs else None


def normal(x):
    """The 1981-2010 mean of each calendar month (index 0 is January)."""
    return [mean([x[i] for i, (y, mo) in enumerate(MONTHS) if 1981 <= y <= 2010 and mo == m]) for m in range(1, 13)]


def var(units, long_name, credit, licence, address, statistic, direction="up", made=None, method=None):
    a = {"long_name": long_name, "credit": credit, "licence": licence, "address": address,
         "statistic": statistic, "direction": direction, "made": made, "method": method}
    return {"dims": ["site", "time"], "dtype": "f32", "units": units, "attributes": {k: v for k, v in a.items() if v}}


def site(sid, name, lat, lon):
    return {"id": sid, "name": name, "lat": lat, "lon": lon}


def source(sid, about, sites, variables, arrays):
    """arrays: name -> one list of NT values per site."""
    flat = {}
    for k, rows in arrays.items():
        if len(rows) != len(sites) or any(len(r) != NT for r in rows):
            raise SystemExit(f"{sid}.{k}: not {len(sites)} sites by {NT} months")
        flat[k] = [v for r in rows for v in r]
    time_var = {"dims": ["time"], "dtype": "f64", "units": f"days since {T0.isoformat()}",
                "attributes": {"calendar": "standard", "stamp": "start"}}
    return {"schema": "sg-source-json/2", "about": about,
            "descriptor": {"id": sid, "kind": "sg-source-json", "dims": {"site": len(sites), "time": NT},
                           "variables": {"time": time_var, **variables}, "site_dim": "site", "sites": sites},
            "arrays": {"time": OFFSETS, **flat}}


# ---- ECCC climate-monthly

def climate(raw):
    stations = [("1016995", "Saltspring St. Mary's Lake"), ("1013051", "Ganges Mansell Rd"),
                ("1016992", "Saltspring Cusheon Lake"), ("1016990", "Saltspring Island (historical)"),
                ("1017101", "Saturna Island CS"), ("1018621", "Victoria Int'l A")]
    cols = [("tmean", "MEAN_TEMPERATURE", "degC", "monthly mean air temperature", "mean"),
            ("tmax", "MAX_TEMPERATURE", "degC", "monthly extreme maximum air temperature", "maximum"),
            ("tmin", "MIN_TEMPERATURE", "degC", "monthly extreme minimum air temperature", "minimum"),
            ("precip", "TOTAL_PRECIPITATION", "mm", "monthly total precipitation", "sum"),
            ("snow", "TOTAL_SNOWFALL", "cm", "monthly total snowfall", "sum")]
    sites, arrays = [], {c[0]: [] for c in cols}
    for cid, label in stations:
        path = raw / "eccc" / f"{cid}.json"
        with reading(path):
            feats = read_json(path)
            require(feats, path, "no records")
            wanted = {"LOCAL_DATE", *(c[1] for c in cols)}
            require(all(wanted <= set(f["properties"]) for f in feats), path, "a record lacks an expected column")
            lon, lat = feats[0]["geometry"]["coordinates"][:2]
            sites.append(site(cid, label, round(lat, 5), round(lon, 5)))
            rows = {c[0]: [None] * NT for c in cols}
            for f in feats:
                p = f["properties"]
                i = IDX.get(str(p.get("LOCAL_DATE") or "")[:7])
                if i is not None:
                    for key, prop, *_ in cols:
                        rows[key][i] = num(p.get(prop), 3)
        require(any(has_value(row) for row in rows.values()), path, "no value in 1973-01 to 2026-11")
        for key, row in rows.items():
            arrays[key].append(row)
    variables = {key: var(units, f"{name} (ECCC climate-monthly, observed)", "Environment and Climate Change Canada",
                          ECCC_LIC, ECCC_URL, stat) for key, _, units, name, stat in cols}
    return source("saltspring_climate",
                  "ECCC climate-monthly observations for four Salt Spring Island stations plus Saturna Island CS and "
                  "Victoria Int'l A (1973-01 to 2026-11). Missing months stay null; stations start and end on their true "
                  "operating dates.", sites, variables, arrays)


# ---- DFO shore stations

def dfo_monthly(raw, station, what):
    found = [p for p in (raw / "dfo").glob(f"{station}_-_Average_Monthly_Sea_Surface_{what}_*.csv")
             if "french" not in p.name.lower()]
    if len(found) != 1:
        raise SystemExit(f"{raw / 'dfo'}: {len(found)} monthly {what} files for {station}, expected one")
    out = [None] * NT
    with reading(found[0]):
        lines = found[0].read_text(encoding="latin-1").splitlines()
        head = next(i for i, ln in enumerate(lines) if ln.upper().startswith("YEAR,"))
        reader = csv.reader(lines[head:])
        names = [c.strip().upper() for c in next(reader)]
        cols = [names.index(calendar.month_abbr[m].upper()) for m in range(1, 13)]
        for row in reader:
            if not row or not row[0].strip().isdigit():
                continue
            for m, col in enumerate(cols, 1):
                i = IDX.get(f"{int(row[0]):04d}-{m:02d}")
                if i is None or col >= len(row):
                    continue
                v = num(row[col].strip(), 3)
                out[i] = None if v is None or v >= 900.0 or v < -5.0 else v     # 999.9 and 999.99 mark a missing month
    require(has_value(out), found[0], "no value in 1973-01 to 2026-11")
    return out


def ocean(raw):
    stations = [("ACTIVE_PASS", "Active Pass (Georgina Point)", 48.8667, -123.2900, "Active_Pass"),
                ("ENTRANCE_ISLAND", "Entrance Island (Strait of Georgia)", 49.2095, -123.8080, "Entrance_Island"),
                ("RACE_ROCKS", "Race Rocks (Juan de Fuca Strait)", 48.2981, -123.5313, "Race_Rocks")]
    sites = [site(*s[:4]) for s in stations]
    credit = "Fisheries and Oceans Canada (IOS BCSOP)"
    variables = {
        "sst": var("degC", "monthly mean sea surface temperature (DFO BCSOP)", credit, OGL_CA, DFO_URL, "mean"),
        "salinity": var("PSS", "monthly mean sea surface salinity (DFO BCSOP; dips during Fraser freshet)",
                        credit, OGL_CA, DFO_URL, "mean")}
    return source("saltspring_ocean",
                  "DFO British Columbia Shore Station Oceanographic Program (BCSOP) monthly mean sea surface temperature "
                  "and salinity. Active Pass covers 1973-2011 (inactive thereafter), Entrance Island through May 2025, and "
                  "Race Rocks through Aug 2026. Sentinels (>= 900) and any value below -5 converted to null.",
                  sites, variables, {"sst": [dfo_monthly(raw, s[4], "Temperatures") for s in stations],
                                     "salinity": [dfo_monthly(raw, s[4], "Salinities") for s in stations]})


# ---- PSMSL tide gauges

def psmsl_monthly(path):
    out = [None] * NT
    with reading(path):
        for ln in path.read_text(encoding="utf-8").splitlines():
            parts = [p.strip() for p in ln.split(";")]
            if len(parts) < 2:
                continue
            t = float(parts[0])                              # the middle of the month, in decimal years
            year = math.floor(t)
            month = min(12, max(1, round((t - year) * 12.0 + 0.5)))
            i = IDX.get(f"{year:04d}-{month:02d}")
            if i is not None:
                v = num(parts[1], 1)
                out[i] = None if v is None or v <= -99000 else v
    require(has_value(out), path, "no value in 1973-01 to 2026-11")
    return out


def without_season(row):
    """Each value less the mean of its calendar month."""
    means = [mean(row[m::12]) for m in range(12)]
    return [None if v is None else v - means[i % 12] for i, v in enumerate(row)]


def correlation(a, b):
    pairs = [(x, y) for x, y in zip(a, b) if x is not None and y is not None]
    if len(pairs) < 60:
        return 0.0
    ma, mb = mean([x for x, _ in pairs]), mean([y for _, y in pairs])
    saa, sbb = sum((x - ma) ** 2 for x, _ in pairs), sum((y - mb) ** 2 for _, y in pairs)
    return sum((x - ma) * (y - mb) for x, y in pairs) / math.sqrt(saa * sbb) if saa and sbb else 0.0


def tides(raw):
    gauges = [("1152", "Patricia Bay (across from Fulford)", 48.6536, -123.4515),
              ("166", "Victoria Harbour", 48.4244, -123.3708),
              ("688", "Fulford Harbour (Salt Spring)", 48.7690, -123.4510),
              ("193", "Point Atkinson", 49.3370, -123.2540)]
    levels, anomalies, notes = [], [], []
    for sid, name, *_ in gauges:
        row = psmsl_monthly(raw / "psmsl" / f"{sid}.rlrdata")
        base = [v for v, (y, _) in zip(row, MONTHS) if v is not None and 1981 <= y <= 2010]
        note = "1981-2010"
        if len(base) < 120:                              # too few baseline months: the gauge's mean since 1973
            base, note = [v for v in row if v is not None], "full-record"
        ref = sum(base) / len(base)
        levels.append(row)
        anomalies.append([None if v is None else round(v - ref, 1) for v in row])
        notes.append(f"{name}: {note}")
    # These gauges share one sea: a station number from elsewhere shows as a gauge that does not move with Victoria.
    victoria = without_season(levels[1])
    for (sid, name, *_), row in zip(gauges, levels):
        r = correlation(without_season(row), victoria)
        require(r > 0.7, raw / "psmsl" / f"{sid}.rlrdata",
                f"{name} does not move with Victoria Harbour (correlation {r:.2f}); is this its station number?")
    credit = "PSMSL / Canadian Hydrographic Service"
    variables = {
        "sea_level_mm": var("mm", "monthly mean sea level (PSMSL RLR datum)", credit, PSMSL_LIC, PSMSL_URL, "mean"),
        "sea_level_anom_mm": var("mm", "monthly mean sea level anomaly (centred on baseline mean)", credit, PSMSL_LIC,
                                 PSMSL_URL, "mean", made="derived",
                                 method="RLR monthly sea level minus station baseline mean (" + "; ".join(notes) + ").")}
    return source("saltspring_tides",
                  "PSMSL Revised Local Reference (RLR) monthly observed mean sea level from Salish Sea tide gauges "
                  "(1973-01 to 2025-12; missing sentinels -99999 kept as null). Fulford Harbour spans 1973-1992, Patricia "
                  "Bay 1976-2025, Victoria Harbour and Point Atkinson 1973-2025.",
                  [site(*g) for g in gauges], variables, {"sea_level_mm": levels, "sea_level_anom_mm": anomalies})


# ---- ERA5 and ERA5-Land

def era5(raw):
    sets = [("era5_land", [("temperature_2m_mean", "tmean"), ("temperature_2m_max", "tmax"),
                           ("temperature_2m_min", "tmin")]),
            ("era5", [("precipitation_sum", "precip"), ("rain_sum", "rain"), ("snowfall_sum", "snowfall"),
                      ("wind_gusts_10m_max", "wind_gust")]),
            ("era5_extra", [("shortwave_radiation_sum", "solar_rad"), ("et0_fao_evapotranspiration", "et0"),
                            ("wind_speed_10m_max", "wind_max")])]
    days = {out: [[] for _ in range(NT)] for _, pairs in sets for _, out in pairs}
    for chunk in ("1973_1990", "1991_2008", "2009_2026"):
        for prefix, pairs in sets:
            path = raw / "era5" / f"{prefix}_{chunk}.json"
            with reading(path):
                daily = read_json(path)["daily"]
                for key, out in pairs:
                    require(len(daily[key]) == len(daily["time"]) and has_value(daily[key]), path,
                            f"{key} is empty or does not match the days")
                for k, stamp in enumerate(daily["time"]):
                    i = IDX.get(stamp[:7])
                    if i is None:
                        continue
                    for key, out in pairs:
                        v = num(daily[key][k])
                        if v is not None:
                            days[out][i].append(v)

    def monthly(key, how, need, digits):
        return [round(how(xs), digits) if len(xs) >= need else None for xs in days[key]]

    def avg(xs):
        return sum(xs) / len(xs)

    values = {"tmean": monthly("tmean", avg, 20, 3), "tmax": monthly("tmax", max, 20, 3),
              "tmin": monthly("tmin", min, 20, 3), "precip": monthly("precip", sum, 25, 2),
              "rain": monthly("rain", sum, 25, 2), "snowfall": monthly("snowfall", sum, 25, 2),
              "wind_max": monthly("wind_max", max, 20, 3), "wind_gust": monthly("wind_gust", max, 20, 3),
              "solar_rad": monthly("solar_rad", avg, 20, 3), "et0": monthly("et0", sum, 25, 2)}
    values["water_balance"] = [None if p is None or e is None else round(p - e, 2)
                               for p, e in zip(values["precip"], values["et0"])]
    land, fine = "Copernicus ERA5-Land (Open-Meteo)", "Copernicus ERA5 (Open-Meteo)"
    table = [
        ("tmean", "degC", "ERA5-Land monthly mean 2 m air temperature", land, "mean",
         "Monthly mean of daily ERA5-Land temperature_2m_mean (min 20 days)."),
        ("tmax", "degC", "ERA5-Land monthly highest daily max temperature", land, "maximum",
         "Monthly max of daily ERA5-Land temperature_2m_max (min 20 days)."),
        ("tmin", "degC", "ERA5-Land monthly lowest daily min temperature", land, "minimum",
         "Monthly min of daily ERA5-Land temperature_2m_min (min 20 days)."),
        ("precip", "mm", "ERA5 monthly total precipitation", fine, "sum",
         "Monthly sum of daily ERA5 precipitation_sum (min 25 days)."),
        ("rain", "mm", "ERA5 monthly total rain", fine, "sum", "Monthly sum of daily ERA5 rain_sum (min 25 days)."),
        ("snowfall", "cm", "ERA5 monthly total snowfall", fine, "sum",
         "Monthly sum of daily ERA5 snowfall_sum (min 25 days)."),
        ("wind_max", "km/h", "ERA5 monthly peak daily 10 m wind speed", fine, "maximum",
         "Monthly max of daily ERA5 wind_speed_10m_max (min 20 days)."),
        ("wind_gust", "km/h", "ERA5 monthly peak daily 10 m wind gust", fine, "maximum",
         "Monthly max of daily ERA5 wind_gusts_10m_max (min 20 days)."),
        ("solar_rad", "MJ/m2", "ERA5 monthly mean daily shortwave radiation", fine, "mean",
         "Monthly mean of daily ERA5 shortwave_radiation_sum (min 20 days)."),
        ("et0", "mm", "ERA5 monthly total reference evapotranspiration (ET0)", fine, "sum",
         "Monthly sum of daily ERA5 et0_fao_evapotranspiration (min 25 days)."),
        ("water_balance", "mm", "monthly climatic water balance (ERA5 precip minus ET0)", fine, "sum",
         "precip - et0; negative values indicate summer moisture deficit.")]
    variables = {key: var(units, name, credit, CCBY_C3S, METEO_URL, stat,
                          made="derived" if key == "water_balance" else "reanalysis", method=method)
                 for key, units, name, credit, stat, method in table}
    return source("saltspring_era5",
                  "Gridded reanalysis (modelled, not a point gauge): Copernicus ERA5-Land (~9 km) for air temperature, "
                  "paired with ERA5 (~25 km) for precipitation, rain, snowfall, wind speed, wind gusts, solar radiation, "
                  "and ET0 at Salt Spring Island (48.8167 N, -123.5000 W), 1973-01 to 2026-11.",
                  [site("SSI_ERA5", "Salt Spring Island (ERA5/ERA5-Land)", *SSI)], variables,
                  {key: [values[key]] for key, *_ in table})


# ---- Observation well OW373

def well(raw):
    days = [[] for _ in range(NT)]
    path = raw / "well" / "OW373-average.csv"
    with reading(path), open(path, encoding="utf-8") as f:
        reader = csv.DictReader(f)
        require({"QualifiedTime", "Value"} <= set(reader.fieldnames or []), path, "no QualifiedTime and Value columns")
        for r in reader:
            i = IDX.get((r.get("QualifiedTime") or "").strip()[:7])
            v = num(r.get("Value"))
            if i is not None and v is not None:
                days[i].append(v)
    require(any(days), path, "no value in 1973-01 to 2026-11")
    credit = "BC Provincial Groundwater Observation Well Network"
    variables = {
        "depth_m": var("m", "monthly mean depth to water below ground (larger = deeper / drier)", credit, OGL_BC,
                       WELL_URL, "mean", direction="down",
                       method="Monthly mean of daily OW373 values (min 15 daily readings required)."),
        "readings": var("days", "count of daily groundwater readings in month", credit, OGL_BC, WELL_URL, "sum")}
    return source("saltspring_well",
                  "BC Observation Well OW373 (Mt. Belcher Heights, Salt Spring Island) monthly mean depth to water (m "
                  "below ground; direction=down means larger numbers indicate a lower water table). Record begins April "
                  "2006.",
                  [site("OW373", "Salt Spring Island OW373 (Mt. Belcher Heights)", 48.8435, -123.4875)], variables,
                  {"depth_m": [[round(sum(x) / len(x), 4) if len(x) >= 15 else None for x in days]],
                   "readings": [[float(len(x)) if x else None for x in days]]})


# ---- NOAA and NASA indices, 1958-01 to 2025-12

INDEX_MONTHS = [(y, m) for y in range(1958, 2026) for m in range(1, 13)]


def on_index_months(triples, missing=None):
    """(year, month, value) -> one list over INDEX_MONTHS, four decimals; absent or missing is None."""
    at = {ym: i for i, ym in enumerate(INDEX_MONTHS)}
    out = [None] * len(INDEX_MONTHS)
    for y, m, v in triples:
        if (y, m) in at and math.isfinite(v) and (missing is None or abs(v - missing) > 1e-6):
            out[at[(y, m)]] = round(v, 4)
    return out


def read_indices(raw):
    def table(name, header, parse, missing=(None,)):
        """One series for each entry of missing, from the file's parsed (year, month, value...) rows."""
        path = raw / "indices" / name
        with reading(path):
            lines = path.read_text(errors="replace").splitlines()
            require(any(header in " ".join(ln.split()) for ln in lines), path, f"no header holding '{header}'")
            rows = list(parse(lines))
            out = [on_index_months(((r[0], r[1], r[2 + k]) for r in rows), mark) for k, mark in enumerate(missing)]
        require(all(has_value(xs) for xs in out), path, "no values from 1958-01 to 2025-12")
        return out

    def co2(lines):
        for f in (ln.split() for ln in lines if ln.strip() and not ln.startswith("#")):
            yield int(f[0]), int(f[1]), float(f[3]), float(f[4])

    def oni(lines):                                     # a season counts at its middle month
        seasons = "DJF JFM FMA MAM AMJ MJJ JJA JAS ASO SON OND NDJ".split()
        for f in (ln.split() for ln in lines[1:]):
            if len(f) == 4 and f[0] in seasons:
                yield int(f[1]), seasons.index(f[0]) + 1, float(f[3])

    def pdo(lines):
        for f in (ln.split() for ln in lines):
            if len(f) >= 13 and len(f[0]) == 4 and f[0].isdigit():
                yield from ((int(f[0]), m, float(f[m])) for m in range(1, 13))

    def sst(lines):
        for f in (ln.split(",") for ln in lines):
            if len(f) >= 2 and len(f[0]) == 6 and f[0].isdigit():
                yield int(f[0][:4]), int(f[0][4:]), float(f[1])

    def gistemp(lines):
        for f in (ln.split(",") for ln in lines):
            if len(f[0]) == 4 and f[0].isdigit():
                yield from ((int(f[0]), m, float(f[m])) for m in range(1, 13) if f[m].strip() not in ("***", ""))

    co2_ppm, co2_deseason = table("co2_mm_mlo.txt", "de-season", co2, (-99.99, -99.99))
    return {
        "co2_ppm": co2_ppm,
        "co2_deseason_ppm": co2_deseason,
        "oni": table("oni.ascii.txt", "SEAS YR TOTAL ANOM", oni)[0],
        "pdo": table("ersst.v5.pdo.dat", "Year Jan Feb", pdo, (99.99,))[0],
        "sst_global_anom": table("global_ocean_sst.csv", "Date,", sst)[0],
        "gistemp_anom": table("gistemp_glb.csv", "Year,Jan,Feb,Mar,Apr,May,Jun,Jul,Aug,Sep,Oct,Nov,Dec",
                              gistemp)[0]}


def pdo_smooth(pdo):
    """The 36-month centred mean of the PDO over 1958-2025 (the 18 months before, the month and the 17 after,
    fewer at the two ends of the record). A window with a missing month is a gap."""
    windows = (pdo[max(0, i - 18):i + 18] for i in range(len(pdo)))
    return [None if None in w else round(sum(w) / len(w), 4) for w in windows]


def pacific(raw):
    series = read_indices(raw)
    smooth = pdo_smooth(series["pdo"])
    arrays = {k: [None] * NT for k in series}
    arrays["co2_cycle"], arrays["pdo_3yr"] = [None] * NT, [None] * NT
    for j, (y, m) in enumerate(INDEX_MONTHS):
        i = IDX.get(f"{y:04d}-{m:02d}")
        if i is None:
            continue
        for k, xs in series.items():
            arrays[k][i] = xs[j]
        a, b = arrays["co2_ppm"][i], arrays["co2_deseason_ppm"][i]
        if a is not None and b is not None:
            arrays["co2_cycle"][i] = round(a - b, 4)
        if arrays["pdo"][i] is not None:
            arrays["pdo_3yr"][i] = smooth[j]
    co2_url = "https://gml.noaa.gov/webdata/ccgg/trends/co2/co2_mm_mlo.txt"
    pdo_url = "https://www.ncei.noaa.gov/pub/data/cmb/ersst/v5/index/ersst.v5.pdo.dat"
    table = [
        ("co2_ppm", "ppm", "Mauna Loa CO2 monthly mean",
         "NOAA Global Monitoring Laboratory, Mauna Loa monthly mean CO2", co2_url, None),
        ("co2_deseason_ppm", "ppm", "Mauna Loa CO2 deseasonalized trend",
         "NOAA Global Monitoring Laboratory, Mauna Loa monthly CO2, deseasonalized", co2_url, None),
        ("co2_cycle", "ppm", "Mauna Loa CO2 seasonal biosphere cycle",
         "Derived from NOAA Global Monitoring Laboratory, Mauna Loa monthly CO2", co2_url,
         "co2_ppm minus co2_deseason_ppm."),
        ("oni", "degC", "Oceanic Nino Index (ENSO 3-month running SST anomaly)",
         "NOAA Climate Prediction Center, Oceanic Nino Index",
         "https://www.cpc.ncep.noaa.gov/data/indices/oni.ascii.txt", None),
        ("pdo", "index", "Pacific Decadal Oscillation monthly index",
         "NOAA National Centers for Environmental Information, ERSST v5 PDO index", pdo_url, None),
        ("pdo_3yr", "index", "PDO 3-year centered moving mean", "Derived from NOAA NCEI, ERSST v5 PDO index", pdo_url,
         "36-month centred moving mean computed on 1958-2025 PDO record; fewer months near its two ends "
         "(19 at 2025-12)."),
        ("sst_global_anom", "degC", "Global ocean surface temperature anomaly",
         "NOAA National Centers for Environmental Information, Climate at a Glance: global ocean temperature anomaly",
         "https://www.ncei.noaa.gov/access/monitoring/climate-at-a-glance/global/time-series/globe/ocean/tavg/1/0/"
         "1950-2025/data.csv", None),
        ("gistemp_anom", "degC", "Global surface temperature anomaly (vs 1951-1980)",
         "NASA Goddard Institute for Space Studies, GISTEMP v4 (GISTEMP Team; Lenssen et al. 2024)",
         "https://data.giss.nasa.gov/gistemp/tabledata_v4/GLB.Ts+dSST.csv", None)]
    variables = {key: var(units, name, credit, US_PD, url, "mean", made="derived" if method else None, method=method)
                 for key, units, name, credit, url, method in table}
    return source("pacific_indices",
                  "Global and North Pacific monthly climate indices (1973-01 to 2025-12; each read from its publisher, "
                  "as named on each variable). 2026-01 to 2026-11 left null awaiting update. Sunspots and IAP ocean heat "
                  "content intentionally excluded.",
                  [site("PACIFIC", "Global & North Pacific Climate Indices", 30.0, -150.0)], variables,
                  {key: [xs] for key, xs in arrays.items()})


# ---- Computed cycles

def daylength_hours(d, lat):
    decl = math.radians(23.44) * math.sin(2.0 * math.pi * (284 + d.timetuple().tm_yday) / 365.0)
    c = max(-1.0, min(1.0, -math.tan(math.radians(lat)) * math.tan(decl)))
    return 24.0 / math.pi * math.acos(c)


def cycles():
    hours, nodal, king = [], [], []
    for y, m in MONTHS:
        n = calendar.monthrange(y, m)[1]
        hours.append(round(sum(daylength_hours(date(y, m, d), SSI[0]) for d in range(1, n + 1)) / n, 3))
        moon = math.cos(2.0 * math.pi * (y + (m - 0.5) / 12.0 - 2006.5) / 18.613)
        nodal.append(round(moon, 4))
        solstice = 0.5 + 0.5 * math.cos(2.0 * math.pi * (m - 12.0) / 6.0)
        king.append(round(solstice * (0.75 + 0.25 * moon), 4))
    variables = {
        "daylength_h": var("h", "monthly mean astronomical day length (Cooper 1969)",
                           "Computed (Cooper 1969 declination formula)", "CC BY 4.0", "", "mean", made="computed",
                           method="Daily daylight hours averaged per calendar month at 48.8167 N; no refraction or "
                                  "terrain."),
        "lunar_nodal": var("index", "18.613-year lunar nodal tidal amplitude cycle (-1 to +1)",
                           "Computed (astronomical nodal period)", "CC BY 4.0", "", "mean", made="computed",
                           method="cos(2*pi*(year - 2006.5)/18.613); peaks near 1987.9, 2006.5, and 2025.1."),
        "solstice_king_tide_idx": var("index", "seasonal solstice spring/king-tide potential (0 to 1)",
                                      "Computed (solstice x lunar nodal cycle)", "CC BY 4.0", "", "mean",
                                      made="computed",
                                      method="Semiannual solstice envelope multiplied by (0.75 + 0.25 * lunar_nodal); "
                                             "not an observed water level.")}
    return source("saltspring_cycles",
                  "Computed astronomical cycles at Salt Spring Island (48.8167 N): monthly mean day length (Cooper "
                  "1969), 18.613-year lunar nodal tide-amplitude cycle, and seasonal solstice king-tide potential. Not "
                  "observed measurements.",
                  [site("SSI_48N", "Salt Spring Astronomical Reference (48.82 N)", *SSI)], variables,
                  {"daylength_h": [hours], "lunar_nodal": [nodal], "solstice_king_tide_idx": [king]})


# ---- The two songs' fields

def series(doc, key, sid):
    k = [s["id"] for s in doc["descriptor"]["sites"]].index(sid)
    return doc["arrays"][key][k * NT:(k + 1) * NT]


def derived_var(units, long_name, credit, method, statistic="mean"):
    return {"dims": ["site", "time"], "dtype": "f32", "units": units,
            "attributes": {"long_name": long_name, "credit": credit, "licence": "CC BY 4.0", "statistic": statistic,
                           "direction": "up", "made": "derived", "method": method}}


def whole_year(y):
    return [i for i, (yy, _) in enumerate(MONTHS) if yy == y]


def island_year(docs):
    tmean = series(docs["saltspring_era5"], "tmean", "SSI_ERA5")
    rain = series(docs["saltspring_era5"], "precip", "SSI_ERA5")
    gust = series(docs["saltspring_era5"], "wind_gust", "SSI_ERA5")
    sst = series(docs["saltspring_ocean"], "sst", "RACE_ROCKS")
    nt, nr, ns = normal(tmean), normal(rain), normal(sst)
    chord, t_season, beat, downbeat, warm, storm = ([None] * NT for _ in range(6))
    for y in YEARS:
        idx = whole_year(y)
        for season in range(4):
            sel = [i for i in idx if (MONTHS[i][1] - 1) // 3 == season]
            if not sel:
                continue
            wet_months = [i for i in sel if rain[i] is not None]
            wetness = (sum(rain[i] for i in wet_months) / sum(nr[MONTHS[i][1] - 1] for i in wet_months)
                       if wet_months else None)
            air = mean([tmean[i] - nt[MONTHS[i][1] - 1] for i in sel if tmean[i] is not None])
            c = None
            if wetness is not None and air is not None:
                c = [0, 1, 2, 0][season]                 # D G A D
                if season == 0 and wetness > 1.15:
                    c = 3                                # a wet winter: B minor
                if season == 2 and air < -0.5:
                    c = 4                                # a cool summer: E minor
            sea = mean([sst[i] - ns[MONTHS[i][1] - 1] for i in sel if sst[i] is not None])
            temp = mean([tmean[i] for i in sel])
            for i in sel:
                chord[i], t_season[i] = c, None if temp is None else round(temp, 2)
                warm[i] = round(sea, 2) if sea is not None and sea > 0.5 else None
            beat[sel[0]] = 1.0
            if season == 0:
                downbeat[sel[0]] = 1.0
        for i in idx:
            storm[i] = gust[i] if gust[i] is not None and gust[i] > 85 else None
    credit = ("Derived for this piece from ERA5-Land / ERA5 (Copernicus, CC BY 4.0) and DFO BCSOP Race Rocks "
              "(OGL-Canada)")
    table = [
        ("chord", chord, "index", "the season's chord (0 D, 1 G, 2 A, 3 Bm, 4 Em)",
         "D G A D by season, from the months the season has; Jan-Mar rain over 115% of the 1981-2010 normal gives "
         "Bm; Jul-Sep air 0.5 C under normal gives Em", "mean"),
        ("t_season", t_season, "degC", "season mean air temperature",
         "mean of the season's ERA5-Land monthly means, from the months it has (two for Oct-Dec 2026), held over "
         "the season", "mean"),
        ("beat", beat, "flag", "first month of each season", "1 at Jan, Apr, Jul, Oct; else empty", "mean"),
        ("downbeat", downbeat, "flag", "first month of each year", "1 each January; else empty", "mean"),
        ("warm_sea", warm, "degC", "warm-sea season anomaly at Race Rocks",
         "season mean anomaly to 1981-2010, from the months with a value (as few as one), where over +0.5 C; else "
         "empty", "mean"),
        ("storm", storm, "km/h", "storm month peak gust", "ERA5 monthly peak gust where over 85 km/h; else empty",
         "mean"),
        ("rain", rain, "mm", "monthly rain (ERA5)", "ERA5 monthly precipitation total", "sum"),
        ("wet", [r if r is not None and r >= 25 else None for r in rain], "mm", "monthly rain where 25 mm or more",
         "ERA5 monthly precipitation where at least 25 mm; else empty (dry months)", "sum")]
    return source("saltspring_island_year",
                  "Salt Spring Island, 1973-2026: the season values and chords of 'The Island Year', derived from ERA5 "
                  "and Race Rocks by the folk rules (not observations).",
                  [site("SSI", "Salt Spring Island", *SSI)],
                  {k: derived_var(units, name, credit, method, stat) for k, _, units, name, method, stat in table},
                  {k: [data] for k, data, *_ in table})


def half_year_chords(oni):
    """The chord degree of each half-year, from the Oceanic Nino Index; a neutral or unknown half takes its place
    in a four-step round."""
    out = []
    for h in range((NT + 5) // 6):
        o = mean(oni[h * 6:(h + 1) * 6])
        if o is not None and o >= 1.5:
            out.append(2)
        elif o is not None and o >= 0.5:
            out.append(5)
        elif o is not None and o <= -0.5:
            out.append(3)
        else:
            out.append([0, 6, 0, 4][h % 4])
    return out


def tides_year(docs):
    rain = series(docs["saltspring_era5"], "precip", "SSI_ERA5")
    gust = series(docs["saltspring_era5"], "wind_gust", "SSI_ERA5")
    sst = series(docs["saltspring_ocean"], "sst", "RACE_ROCKS")
    sal = series(docs["saltspring_ocean"], "salinity", "ENTRANCE_ISLAND")
    sea = series(docs["saltspring_tides"], "sea_level_anom_mm", "166")
    nodal = series(docs["saltspring_cycles"], "lunar_nodal", "SSI_48N")
    king = series(docs["saltspring_cycles"], "solstice_king_tide_idx", "SSI_48N")
    daylen = series(docs["saltspring_cycles"], "daylength_h", "SSI_48N")
    halves = half_year_chords(series(docs["pacific_indices"], "oni", "PACIFIC"))
    nr, ns = normal(rain), normal(sst)
    chord, wash, level, warm, freshet, wet, storm = ([None] * NT for _ in range(7))
    for i, (_, m) in enumerate(MONTHS):
        chord[i] = halves[i // 6]                        # the calendar starts in January, so i // 6 is the half-year
        wash[i] = round(min(1.0, max(0.15, 0.25 + 0.45 * king[i] + 0.35 * nodal[i])), 3)
        if rain[i] is not None and nr[m - 1] and rain[i] > nr[m - 1]:
            wet[i] = round(rain[i] / nr[m - 1], 3)
        if gust[i] is not None and gust[i] > 80:
            storm[i] = gust[i]
    for y in YEARS:
        idx = whole_year(y)
        year_level = mean([sea[i] for i in idx])
        for i in idx:
            level[i] = None if year_level is None else round(year_level, 1)
        for season in range(4):
            sel = [i for i in idx if (MONTHS[i][1] - 1) // 3 == season]
            a = mean([sst[i] - ns[MONTHS[i][1] - 1] for i in sel if sst[i] is not None and ns[MONTHS[i][1] - 1] is not None])
            for i in sel:
                warm[i] = round(a, 2) if a is not None and a > 0.5 else None
        by_month = {MONTHS[i][1]: sal[i] for i in idx}
        winter = mean([by_month.get(m) for m in (1, 2, 3, 4)])
        summer = [by_month[m] for m in (6, 7) if by_month.get(m) is not None]
        june = [i for i in idx if MONTHS[i][1] == 6]
        if winter is not None and summer and june:
            dip = winter - min(summer)
            freshet[june[0]] = round(dip, 2) if dip > 0.4 else None
    credit = ("Derived for this piece from ERA5-Land / ERA5 (Copernicus, CC BY 4.0), DFO BCSOP lightstations "
              "(OGL-Canada), PSMSL Victoria Harbour, NOAA ONI; lunar cycle and day length computed")
    table = [
        ("chord", chord, "index", "the half-year's chord degree",
         "degree from the half-year's mean ONI: 2 at 1.5 or more, 5 at 0.5 or more, 3 at -0.5 or less; else, and "
         "where the half-year has no ONI, 0, 6, 0, 4 by turns; held 6 months"),
        ("daylen", daylen, "h", "day length", "computed for 48.8 N, monthly mean"),
        ("tide_wash", wash, "index", "tide wash size",
         "0.25 + 0.45 king-tide index + 0.35 lunar nodal cycle, clipped 0.15 to 1"),
        ("sea_level", level, "mm", "the year's mean sea level anomaly, Victoria Harbour",
         "annual mean of the PSMSL monthly anomalies to 1981-2010 that the year has, held over all its months"),
        ("warm_sea", warm, "degC", "warm-sea season anomaly at Race Rocks",
         "season mean anomaly to 1981-2010, from the months with a value (as few as one), where over +0.5 C; else "
         "empty"),
        ("freshet", freshet, "psu", "Fraser freshet salinity dip at Entrance Island",
         "Jan-Apr mean minus the Jun-Jul low, from whichever of those months have a value, set in June where over "
         "0.4; else empty"),
        ("wet", wet, "ratio", "rain as a share of the month's normal",
         "ERA5 monthly rain over the 1981-2010 normal for the month, where over 1; else empty"),
        ("storm", storm, "km/h", "storm month peak gust", "ERA5 monthly peak gust where over 80 km/h; else empty")]
    return source("saltspring_tides_year",
                  "Salt Spring Island, 1973-2026: the monthly values of 'Tides and Currents', derived from the Victoria "
                  "tide gauge, Race Rocks, Entrance Island, ERA5, and the ONI index by the ambient rules (not "
                  "observations).",
                  [site("SSI", "Salt Spring Island", *SSI)],
                  {k: derived_var(units, name, credit, method) for k, _, units, name, method in table},
                  {k: [data] for k, data, *_ in table})


# ---- The grower's climate

GROWER = {  # units, long name, statistic, method
    "gdd5": ("degC day", "growing degree days over 5 C", "sum", "sum over the month of the daily mean above 5 C"),
    "gdd10": ("degC day", "growing degree days over 10 C (warm crops)", "sum",
              "sum over the month of the daily mean above 10 C"),
    "frost_nights": ("count", "frost nights", "sum", "days with a minimum under 0 C"),
    "hard_freeze": ("count", "hard-freeze nights", "sum", "days with a minimum under -5 C"),
    "warm_days": ("count", "warm days", "sum", "days with a maximum over 25 C"),
    "hot_days": ("count", "hot days", "sum", "days with a maximum over 30 C"),
    "chill_hours": ("h", "chill hours", "sum", "hours from 0 to 7.2 C (the classic chilling model)"),
    "et0": ("mm", "reference evapotranspiration (FAO-56)", "sum", "Open-Meteo FAO Penman-Monteith from ERA5"),
    "rain": ("mm", "precipitation", "sum", "ERA5 daily totals"),
    "deficit": ("mm", "moisture deficit", "sum", "the month's et0 minus its rain, where positive (CMD-style)"),
    "gdd5_year": ("degC day", "the year's degree days over 5 C", "mean", "held over the year; empty for a part year"),
    "gdd10_year": ("degC day", "the year's degree days over 10 C", "mean", "held over the year; empty for a part year"),
    "last_frost": ("day of year", "last spring frost", "mean",
                   "the last day before 1 July with a minimum under 0 C, held over the year"),
    "first_frost": ("day of year", "first fall frost", "mean",
                    "the first day from 1 July with a minimum under 0 C, held over the year"),
    "frost_free": ("days", "frost-free period", "mean",
                   "days between the last spring and first fall frost, held over the year"),
    "summer_deficit": ("mm", "summer moisture deficit", "mean",
                       "May to September deficit, held over the year: the irrigation season"),
    "dry_spell": ("days", "longest dry spell", "mean",
                  "longest run of days under 1 mm, April to October, held over the year"),
    "fall_rains": ("day of year", "return of the fall rains", "mean",
                   "from 15 August, the day 7 days first sum 25 mm, held over the year"),
    "chill_winter": ("h", "winter chill hours", "mean",
                     "chill hours from the November before to February, held over the year"),
}


def total(xs):
    xs = [x for x in xs if x is not None]
    return round(sum(xs), 1) if xs else None


def grower_days(raw):
    """The daily values and hourly temperatures from the grower's six files."""
    day, hours, rained = {}, {}, set()
    folder = raw / "era5land_daily"
    for start in ("1973-01-01", "1991-01-01", "2009-01-01"):
        path = folder / f"h_{start}.json"
        with reading(path):
            d = read_json(path)
            daily, hourly = d["daily"], d["hourly"]
            for key in ("temperature_2m_max", "temperature_2m_min", "temperature_2m_mean"):
                require(len(daily[key]) == len(daily["time"]) and has_value(daily[key]), path,
                        f"{key} is empty or does not match the days")
            require(len(hourly["temperature_2m"]) == len(hourly["time"]) and has_value(hourly["temperature_2m"]),
                    path, "the hourly temperature is empty or does not match the hours")
            for k, t in enumerate(daily["time"]):
                day[t] = {key: xs[k] for key, xs in daily.items() if key != "time"}
            for t, v in zip(hourly["time"], hourly["temperature_2m"]):
                hours.setdefault(t[:7], []).append(v)
        path = folder / f"p_{start}.json"                    # rain and evapotranspiration come from ERA5
        with reading(path):
            d = read_json(path)["daily"]
            for key in ("precipitation_sum", "et0_fao_evapotranspiration"):
                require(len(d[key]) == len(d["time"]) and has_value(d[key]), path,
                        f"{key} is empty or does not match the days")
            for k, t in enumerate(d["time"]):
                require(t in day, path, f"{t} is not a day of h_{start}.json")
                day[t]["precipitation_sum"] = d["precipitation_sum"][k]
                day[t]["et0_fao_evapotranspiration"] = d["et0_fao_evapotranspiration"][k]
                rained.add(t)
    require(rained == set(day), folder, "the p_*.json files do not cover every day of the h_*.json files")
    return day, hours


def grower(raw):
    day, hours = grower_days(raw)
    days = sorted(day)
    keys = [f"{y:04d}-{m:02d}" for y, m in MONTHS]

    def over(values, one):
        """The sum of one(value) over the values there are; with none, a gap."""
        return total([one(v) for v in values if v is not None])

    mon = {k: [] for k in list(GROWER)[:10]}
    for key in keys:
        ds = [day[t] for t in days if t.startswith(key)]
        means, lows, highs = ([x[f"temperature_2m_{k}"] for x in ds] for k in ("mean", "min", "max"))
        mon["gdd5"].append(over(means, lambda v: max(0, v - 5)))
        mon["gdd10"].append(over(means, lambda v: max(0, v - 10)))
        mon["frost_nights"].append(over(lows, lambda v: v < 0))
        mon["hard_freeze"].append(over(lows, lambda v: v < -5))
        mon["warm_days"].append(over(highs, lambda v: v > 25))
        mon["hot_days"].append(over(highs, lambda v: v > 30))
        mon["chill_hours"].append(over(hours.get(key, []), lambda v: 0 <= v <= 7.2))
        e = total([x["et0_fao_evapotranspiration"] for x in ds])
        r = total([x["precipitation_sum"] for x in ds])
        mon["et0"].append(e)
        mon["rain"].append(r)
        mon["deficit"].append(None if e is None or r is None else round(max(0.0, e - r), 1))
    year = {k: {} for k in list(GROWER)[10:]}
    for y in YEARS:
        yd = [t for t in days if t.startswith(str(y))]
        full = len(yd) >= 365
        ix = whole_year(y)

        def doy(t):
            return (date.fromisoformat(t) - date(y, 1, 1)).days + 1

        def frosts(ts):
            return [t for t in ts if day[t]["temperature_2m_min"] is not None and day[t]["temperature_2m_min"] < 0]

        def rain_of(ts):
            return [day[t]["precipitation_sum"] for t in ts]

        for key in ("gdd5", "gdd10"):
            months = [mon[key][i] for i in ix]
            year[f"{key}_year"][y] = total(months) if full and None not in months else None
        spring = frosts(t for t in yd if t[5:] < "07-01")
        fall = frosts(t for t in yd if t[5:] >= "07-01")
        last = doy(spring[-1]) if spring else None
        first = doy(fall[0]) if fall else None
        year["last_frost"][y], year["first_frost"][y] = last, first
        year["frost_free"][y] = first - last - 1 if last is not None and first is not None else None
        year["summer_deficit"][y] = total([mon["deficit"][i] for i in ix if 5 <= MONTHS[i][1] <= 9])
        season = rain_of(t for t in yd if "04-01" <= t[5:] <= "10-31")
        run = best = 0
        for r in season:
            run = run + 1 if r is not None and r < 1 else 0            # a day with no value ends a run
            best = max(best, run)
        year["dry_spell"][y] = best if has_value(season) else None
        late = [t for t in yd if t[5:] >= "08-15"]
        weeks = ((late[j + 6], rain_of(late[j:j + 7])) for j in range(len(late) - 6))
        year["fall_rains"][y] = next((doy(t) for t, week in weeks if None not in week and sum(week) >= 25), None)
        winter = [f"{y - 1}-11", f"{y - 1}-12", f"{y}-01", f"{y}-02"]
        chill = [mon["chill_hours"][keys.index(k)] if k in keys else None for k in winter]
        year["chill_winter"][y] = None if None in chill else sum(chill)
    credit = ("Derived from ERA5-Land (temperature) and ERA5 (rain, evapotranspiration), Copernicus Climate Change "
              "Service, via the Open-Meteo historical archive, CC BY 4.0; temperatures lapse-rate corrected to 60 m by "
              "Open-Meteo")
    variables, arrays = {}, {}
    for key, (units, name, stat, method) in GROWER.items():
        data = mon[key] if key in mon else [year[key][y] for y, _ in MONTHS]
        variables[key] = derived_var(units, name, credit, method, stat)
        arrays[key] = [[None if v is None else float(v) for v in data]]
    return source("saltspring_grower",
                  "Salt Spring Island, 1973-2026: a grower's climate (degree days, frosts, heat, chill, "
                  "evapotranspiration and moisture deficit), derived from ERA5-Land daily and hourly temperatures and ERA5 "
                  "daily rain and evapotranspiration (reanalyses, not a station).",
                  [site("SSI", "Salt Spring Island, valley farms (60 m)", 48.80, -123.50)], variables, arrays)


# ---- Build and check

def build(raw, out):
    docs = {d["descriptor"]["id"]: d for d in
            (climate(raw), ocean(raw), tides(raw), era5(raw), well(raw), pacific(raw), cycles())}
    for d in (island_year(docs), tides_year(docs), grower(raw)):
        docs[d["descriptor"]["id"]] = d
    out.mkdir(parents=True, exist_ok=True)
    for sid, doc in docs.items():
        p = out / f"{sid}.json"
        p.write_bytes(json.dumps(doc, separators=(",", ":"), ensure_ascii=False, allow_nan=False).encode())
        print(f"{p.name}: {NT} months, {len(doc['descriptor']['variables']) - 1} variables, {p.stat().st_size // 1024} KB")
    return [f"{sid}.json" for sid in docs]


def compact(v):
    return json.dumps(v, ensure_ascii=False)


def differences(a, b, path):
    """Each place where rebuilt (a) and shipped (b) differ, as written."""
    if isinstance(a, dict) and isinstance(b, dict):
        if list(a) != list(b) and set(a) == set(b):
            yield f"{path}: the same keys in another order"
        for k in list(a) + [k for k in b if k not in a]:
            if k not in a or k not in b:
                yield f"{path}.{k}: only in the {'rebuilt' if k in a else 'shipped'} file"
            else:
                yield from differences(a[k], b[k], f"{path}.{k}")
    elif isinstance(a, list) and isinstance(b, list):
        if len(a) != len(b):
            yield f"{path}: {len(a)} entries rebuilt, {len(b)} shipped"
        elif all(not isinstance(x, (dict, list)) for x in a + b):
            bad = [i for i, (x, y) in enumerate(zip(a, b)) if compact(x) != compact(y)]
            if bad:
                both = [abs(a[i] - b[i]) for i in bad
                        if isinstance(a[i], (int, float)) and isinstance(b[i], (int, float))]
                gaps = sum(1 for i in bad if (a[i] is None) != (b[i] is None))
                largest = f", largest difference {max(both):.6g}" if both else ""
                i = bad[0]
                yield (f"{path}: {len(bad)} of {len(a)} values differ{largest}, {gaps} a gap on one side only; "
                       f"first at index {i}: {compact(a[i])} rebuilt, {compact(b[i])} shipped")
        else:
            for i, (x, y) in enumerate(zip(a, b)):
                yield from differences(x, y, f"{path}[{i}]")
    elif compact(a) != compact(b):
        yield f"{path}: {compact(a)[:200]} rebuilt, {compact(b)[:200]} shipped"


def check(raw):
    failed = []
    with tempfile.TemporaryDirectory() as tmp:
        names = build(raw, Path(tmp))
        for name in sorted(set(names) | {p.name for p in SHIPPED.glob("*.json")}):
            new, old = Path(tmp) / name, SHIPPED / name
            if not new.exists() or not old.exists():
                print(f"DIFFERS {name}: {'not made by this script' if old.exists() else 'not in data/saltspring/'}")
            elif new.read_bytes() == old.read_bytes():
                print(f"same    {name}: byte for byte")
                continue
            else:
                print(f"DIFFERS {name}: {new.stat().st_size} bytes rebuilt, {old.stat().st_size} shipped")
                found = list(differences(json.loads(new.read_bytes()), json.loads(old.read_bytes()), name[:-5]))
                for line in found or ["every field is equal; only the writing differs"]:
                    print(f"          {line}")
            failed.append(name)
    if failed:
        sys.exit(f"{len(failed)} files differ from data/saltspring/")
    print(f"all {len(names)} files equal data/saltspring/ byte for byte")


if __name__ == "__main__":
    args = sys.argv[1:]
    if len(args) == 2 and args[0] == "--check":
        check(Path(args[1]))
    elif len(args) == 2 and not any(a.startswith("-") for a in args):
        build(Path(args[0]), Path(args[1]))
    else:
        sys.exit(__doc__)
