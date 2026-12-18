"""Builds the Sources file: one GeoPackage holding every series the starter
packs draw on, so a take can weave in any of it, not only what a pack's song uses.

  python3 -I scripts/build_sources.py <out.gpkg> [--vault <dir>]

Reads the packs' own source files under data/ (sg-source-json/1 and /2, and the CanSWE Zarr store,
which is uncompressed) and writes, with the standard library only:
  stations      a point layer (EPSG:4326): every station, site or region, with its record span
  sources       one row per source: title, provider, licence, citation, the file the page reads
  variables     one row per source variable: units, long name, counts, range
  observations  source, station, variable, ISO date, value: one row per value the source holds
                (a gap is a missing row; nothing is filled or interpolated)
  build         key and value: when, from what, and the parity check's result
It opens in QGIS as it stands. Then it checks parity (every value in the file equals the value
in the source the page reads, and the counts match) and writes web/data/sources_index.json, the
page's catalogue of the same file. With --vault it copies the GeoPackage and a README card there.
Exits 1 on any parity mismatch. Invented values never enter it: the packs' measured sources, and any computed one, whose kind and about say it is modelled."""
import hashlib, json, math, re, shutil, sqlite3, struct, subprocess, sys
from datetime import date, datetime, timedelta, timezone
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DATA, WEB = ROOT / "data", ROOT / "web"
args = sys.argv[1:]
if not args or args[0].startswith("-"):
    sys.exit(__doc__)
OUT = Path(args[0])
VAULT = Path(args[args.index("--vault") + 1]) if "--vault" in args else None

# Provenance, from each pack's credits and each converter's `about` (the catalogue holds both).
SOURCES = {
    "canswe": dict(title="CanSWE snow courses and pillow, Kettle and Granby headwaters",
                   provider="CanSWE v8 (Vionnet et al. 2021, Earth System Science Data); BC Environment snow surveys",
                   licence="Open Government Licence - Canada", citation="Vionnet, V. et al. (2021) Canadian historical Snow Water Equivalent dataset (CanSWE, 1928-2020). ESSD 13, 4603-4619; v8 extends the record",
                   kind="snow surveys and pillow"),
    "granby": dict(title="Granby and Kettle rivers at Grand Forks, daily", provider="Water Survey of Canada (HYDAT via the ECCC OGC API, hydrometric-daily-mean)",
                   licence="Environment and Climate Change Canada Data Services End-use Licence 2.1.1", citation="Environment and Climate Change Canada, Water Survey of Canada, HYDAT daily means", kind="river gauges", file="granby_2010_2024.json"),
    "okanagan": dict(title="Okanagan Lake and River, daily", provider="Water Survey of Canada (HYDAT via the ECCC OGC API, hydrometric-daily-mean)",
                     licence="Environment and Climate Change Canada Data Services End-use Licence 2.1.1", citation="Environment and Climate Change Canada, Water Survey of Canada, HYDAT daily means", kind="lake and river gauges", file="okanagan_2010_2024.json"),
    "summerland": dict(title="Summerland CS climate, daily", provider="ECCC daily climate (MSC GeoMet OGC API, climate-daily)",
                       licence="Environment and Climate Change Canada Data Services End-use Licence 2.1.1", citation="Environment and Climate Change Canada, daily climate data, station 112G8L1", kind="climate station", file="summerland_climate_2010_2024.json"),
    "daylight": dict(title="Day length at 49.6 N, modelled", provider="Modelled, not measured: computed by this project", licence="CC BY 4.0 (this project)",
                     citation="Declination after Cooper, P. I. (1969) The absorption of radiation in solar stills. Solar Energy 12(3), 333-346", kind="modelled day length (computed, not measured)", file="okanagan_daylength_2010_2024.json"),
    "okanagan_pillows": dict(title="Okanagan plateau snow pillows, daily", provider="BC Ministry of Environment automated snow pillows (Aquarius export SW.Daily)",
                             licence="Open Government Licence - British Columbia", citation="BC Ministry of Environment and Parks, automated snow weather stations, daily snow water equivalent",
                             kind="snow pillows (measured)", file="okanagan_pillows_2010_2024.json"),
    "granby_pillow": dict(title="Grano Creek snow pillow, daily", provider="BC Ministry of Environment automated snow pillows (Aquarius export SW.Daily)",
                          licence="Open Government Licence - British Columbia", citation="BC Ministry of Environment and Parks, automated snow weather stations, daily snow water equivalent",
                          kind="snow pillow (measured)", file="granby_pillow_2010_2024.json"),
    "okanagan_era5land_snow": dict(title="Snow depth over the Okanagan plateau pillows, ERA5-Land, modelled", provider="ERA5-Land via the Open-Meteo archive API",
                                   licence="CC BY 4.0 (Copernicus Climate Change Service)", citation="Munoz-Sabater, J. et al. (2021) ERA5-Land. ESSD 13, 4349-4383",
                                   kind="modelled snow depth (reanalysis, not measured)", file="okanagan_era5land_snow_2010_2024.json"),
    "granby_era5land_snow": dict(title="Snow depth over the Grano Creek pillow, ERA5-Land, modelled", provider="ERA5-Land via the Open-Meteo archive API",
                                 licence="CC BY 4.0 (Copernicus Climate Change Service)", citation="Munoz-Sabater, J. et al. (2021) ERA5-Land. ESSD 13, 4349-4383",
                                 kind="modelled snow depth (reanalysis, not measured)", file="granby_era5land_snow_2010_2024.json"),
    "okanagan_wells": dict(title="Okanagan valley observation wells, daily", provider="BC Provincial Groundwater Observation Well Network (observation well portal; DataBC well layer)",
                           licence="Open Government Licence - British Columbia", citation="BC Ministry of Water, Land and Resource Stewardship, Provincial Groundwater Observation Well Network",
                           kind="observation wells (depth to water)", file="okanagan_wells_2010_2024.json"),
    "granby_wells": dict(title="Grand Forks observation well, daily", provider="BC Provincial Groundwater Observation Well Network (observation well portal; DataBC well layer)",
                         licence="Open Government Licence - British Columbia", citation="BC Ministry of Water, Land and Resource Stewardship, Provincial Groundwater Observation Well Network",
                         kind="observation well (depth to water)", file="granby_wells_2010_2024.json"),
    "okanagan_gpp": dict(title="Productivity on the Okanagan plateau, MODIS, 8-day", provider="MODIS/Terra MOD17A2HGF v061 through the ORNL DAAC TESViS web service",
                         licence="NASA EOSDIS open data (no restriction on use; citation asked)", citation="Running, S. and Zhao, M. (2021) MOD17A2HGF v061, NASA LP DAAC, doi:10.5067/MODIS/MOD17A2HGF.061",
                         kind="satellite-modelled productivity (8-day totals, held)", file="okanagan_gpp_2010_2024.json"),
    "granby_gpp": dict(title="Productivity at Grano Creek, MODIS, 8-day", provider="MODIS/Terra MOD17A2HGF v061 through the ORNL DAAC TESViS web service",
                       licence="NASA EOSDIS open data (no restriction on use; citation asked)", citation="Running, S. and Zhao, M. (2021) MOD17A2HGF v061, NASA LP DAAC, doi:10.5067/MODIS/MOD17A2HGF.061",
                       kind="satellite-modelled productivity (8-day totals, held)", file="granby_gpp_2010_2024.json"),
    "superior": dict(title="Lake Superior ice year 2025/26, by region", provider="NOAA GLERL and CoastWatch Great Lakes Node (GLSEA ice and surface temperature; lake-average ice); ERA5 via Open-Meteo (weather)",
                     licence="US public domain (NOAA); CC BY 4.0 (ERA5, Copernicus Climate Change Service)", citation="NOAA GLERL GLSEA; Hersbach et al. (2020) ERA5, QJRMS 146, 1999-2049", kind="lake regions", file="superior_2025_26.json"),
    "midway_river": dict(title="Kettle River near Ferry, daily", provider="US Geological Survey (USGS 12401500, Water Data for the Nation); converted outside this repository",
                         licence="US public domain", citation="U.S. Geological Survey, 12401500 Kettle River near Ferry, WA, daily mean discharge; values from 2026-02-05 mostly provisional",
                         kind="river gauge", file="midway_river_2018_2026.json"),
    "midway_weather": dict(title="Midway climate, daily", provider="ECCC daily climate, station 1135126 Midway; converted outside this repository",
                           licence="Environment and Climate Change Canada Data Services End-use Licence 2.1.1", citation="Environment and Climate Change Canada, daily climate data, station 1135126",
                           kind="climate station", file="midway_weather_2018_2023.json"),
    "midway_well": dict(title="Midway observation well OW444, daily", provider="BC Provincial Groundwater Observation Well Network; converted outside this repository",
                        licence="Open Government Licence - British Columbia", citation="BC Provincial Groundwater Observation Well Network, observation well OW444",
                        kind="observation well (depth to water)", file="midway_well_2018_2026.json"),
}


def packs_using():
    """Which packs read each source, and the catalogue's own reading of it (the page reads a
    source exactly as the catalogue says, so the index repeats that object, not a new one)."""
    cat = json.loads((WEB / "data/catalogue.json").read_text(encoding="utf-8"))
    use, page = {}, {}
    for e in cat["entries"]:
        for s in [e["source"], *e.get("also", [])]:
            use.setdefault(s["id"], []).append(e["id"])
            page.setdefault(s["id"], s)
    return use, page


def recipes(sid, meta, page, snow, dates, variables):
    """How the Sources tab may weave a source into a take, as data (the page names no shaper
    kind, field or piece word: page neutrality). Each recipe says when it applies (the take's
    clock shaper kind, a kind the take has or lacks), what it adds, and which field it lays down."""
    long_record = (date.fromisoformat(dates[-1]) - date.fromisoformat(dates[0])).days >= 730
    out = []
    if page.get("format") in ("sg-source-json/1", "sg-source-json/2"):
        out.append({"when": {"clock": "daily_series"}, "action": "add_shaper",
                    "shaper": {"kind": "daily_series", "source": sid, "time_variable": "time", "min_valid": None, "derive": []},
                    "clock_keys": ["year", "start_month"], "pick": {"variable": "variable", "stations": "gauges", "usual": "usual"},
                    "usual": [["record_day", "Usual: same day over the record", "The median of each calendar day over the record's complete years"]] * long_record + [["year", "Usual: this year's median", "The median over the take's year"]],
                    "skip_variables_matching": "_flag$", "lay": "value", "label": "Add {variable} as a layer",
                    "why": "{variable} ({units}) for {a} to {b}, the take's year, one voice per station.", "none": "No station has {variable} in this take's year ({a} to {b})."})
    if page.get("format") in ("sg-source-json/1", "sg-source-json/2"):
        # A take whose clock steps by calendar period (a bucket): the source read over the same
        # periods, from and to, so its steps are the clock's and the engine joins them as they are.
        # Each period's value is a statistic the listener picks; a total (rain, snowfall, a count)
        # starts as a sum, a daily low or high as the lowest or highest, the rest as a mean.
        def stat_for(v):
            ln = v["long_name"].lower()
            if re.search(r"\b(total|rain|snowfall|readings)\b", ln) and "held" not in ln:
                return "sum"
            return "lowest" if "minimum" in ln else "highest" if "maximum" in ln else "mean"
        out.append({"when": {"clock": "time_series", "bucket": True}, "action": "add_shaper",
                    "shaper": {"kind": "time_series", "source": sid, "time_variable": "time", "derive": []},
                    "clock_keys": ["bucket", "from", "to", "utc_offset_minutes"], "pick": {"fields": "fields", "stations": "sites", "stat": True},
                    "stats": [["mean", "Mean", "The mean of each step's values"], ["sum", "Sum", "The total over each step; a step with too few values is a rest"],
                              ["lowest", "Lowest", "The lowest value in each step"], ["highest", "Highest", "The highest value in each step"],
                              ["median", "Median", "The middle value in each step"], ["last", "Last", "The last value in each step"]],
                    "stat_default": {v["variable"]: stat_for(v) for v in variables},
                    # A sum over part of a period is not the period's total: fewer values than this make a rest.
                    "min_count": {"day": 1, "week": 6, "month": 28, "year": 330},
                    "skip_variables_matching": "_flag$", "lay": "{variable}", "label": "Add {variable} as a layer",
                    "why": "{variable} ({units}) for {a} to {b}, read over the take's steps, one voice per station. A step the record only partly covers takes the statistic of the values it has; a sum needs most of them.", "none": "No station has {variable} between {a} and {b}."})
        # A take that steps by spring year (snow courses): the source read over each water year,
        # October to September, named by the spring it ends in, so its labels are the clock's
        # years and the engine joins them by label. from and to come from the clock's years.
        out.append({"when": {"clock": "snow_course"}, "name": "The whole year", "action": "add_shaper",
                    "shaper": {"kind": "time_series", "source": sid, "time_variable": "time", "bucket": {"by": "year", "year_start_month": 10}, "derive": []},
                    "span_keys": ["from", "to"], "pick": {"fields": "fields", "stations": "sites", "stat": True},
                    "stats": [["mean", "Mean", "The mean over each water year"], ["sum", "Sum", "The total over each water year; a year with too few values is a rest"],
                              ["lowest", "Lowest", "The lowest value in each water year"], ["highest", "Highest", "The highest value in each water year"],
                              ["median", "Median", "The middle value in each water year"], ["last", "Last", "The last value in each water year (late September)"]],
                    "stat_default": {v["variable"]: stat_for(v) for v in variables},
                    "min_count": {"year": 330},
                    "skip_variables_matching": "_flag$", "lay": "{variable}", "label": "Add {variable} as a layer",
                    "why": "{variable} ({units}) for each water year, October to September, named by the spring it ends in ({a} to {b}), one voice per station. A year the record only partly covers takes the statistic of the values it has; a sum needs most of them.", "none": "No station has {variable} between {a} and {b}."})
        # The same water years, with only the values within so many days of a month and day in
        # each year (bucket.around): a window that never crosses the year's start (October), so
        # its months run November to August. "At least" sets min_count: a thin window is a rest.
        out.append({"when": {"clock": "snow_course"}, "name": "Around a day", "action": "add_shaper",
                    "shaper": {"kind": "time_series", "source": sid, "time_variable": "time", "bucket": {"by": "year", "year_start_month": 10}, "derive": []},
                    "span_keys": ["from", "to"], "pick": {"fields": "fields", "stations": "sites", "stat": True, "around": True},
                    "around": {"months": [11, 12, 1, 2, 3, 4, 5, 6, 7, 8], "days": [1, 15], "give": [0, 7, 14, 30], "month": 4, "day": 1, "give_default": 14,
                               "least": [["any", "Any value", "A year with one value in the window has a value"], ["half", "Half the days", "A year needs values on half the window's days"], ["every", "Every day", "A year needs a value on every day of the window"]],
                               "least_default": "half",
                               "month_names": ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"]},
                    "stats": [["mean", "Mean", "The mean of the values in the window"], ["sum", "Sum", "The total over the window"],
                              ["lowest", "Lowest", "The lowest value in the window"], ["highest", "Highest", "The highest value in the window"],
                              ["median", "Median", "The middle value in the window"], ["last", "Last", "The last value in the window"]],
                    "stat_words": {"mean": "the mean of", "sum": "the sum of", "lowest": "the lowest of", "highest": "the highest of", "median": "the median of", "last": "the last of"},
                    "stat_default": {v["variable"]: stat_for(v) for v in variables},
                    "skip_variables_matching": "_flag$", "lay": "{variable}", "label": "Add {variable} as a layer",
                    "why": "{variable} for {day} {mon}, give or take {give} days, in each year: {stat} the values in those {span} days. {rest}",
                    "why_day": "{variable} on {day} {mon} in each year: the value on that day. {rest}",
                    "rest": "A year with fewer than {least} values there is a rest.", "rest_one": "A year with no value there is a rest.",
                    "none": "No station has {variable} between {a} and {b}."})
    if sid in snow:
        t = snow[sid]
        out.append({"when": {"clock": "daily_series", "lacks": "snow_course"}, "action": "add_shaper",
                    "shaper": {"kind": "snow_course", "source": sid, **t, "derive": []}, "align_from_clock": {"hold": True, "year_start_month": "start_month"},
                    "lay": "apr1", "label": "Fuse the snow courses", "fixed_variable": t.get("variable"),
                    "why": "Fuse the snow courses into this take: each day holds its water year's April 1 snow, per course. Add survey days after."})
        out.append({"when": {"has": "snow_course", "same_source": True}, "action": "add_days", "key": "survey_days", "window_key": "window_days",
                    "months": [11, 12, 1, 2, 3, 4, 5, 6], "days": [1, 15], "taken": [[4, 1]], "label": "Add {mon} {day} as a layer", "fixed_variable": t.get("variable"),
                    "why": "Survey days are read like April 1: the nearest survey within {window} days. Each becomes a field you can lay down.",
                    "extra": [{"field": "peak", "label": "Add each winter's peak as a layer"}]})
    if not out:
        out.append({"when": {}, "action": "none", "why": "No way yet to weave this source into a take."})
    return out


def snow_templates():
    """A starter take's snow-course shaper per source: how its stations make voices (a moved
    station spliced into one voice) and which is the pillow. The Sources tab fuses snow courses
    into another take from this, so the page never names a station."""
    out = {}
    for f in sorted(DATA.glob("take_*starter.json")):
        for sh in json.loads(f.read_text(encoding="utf-8")).get("shapers", []):
            if sh.get("kind") == "snow_course" and sh["source"] not in out:
                out[sh["source"]] = {k: sh[k] for k in ("variable", "time_variable", "voices", "texture_station", "window_days", "record_first_year", "record_last_year") if k in sh}
    return out


def decode_time(units, offsets):
    unit, _, origin = units.partition(" since ")
    if unit.strip() != "days":
        sys.exit(f"time units {units!r}: only days are read")
    o = datetime.fromisoformat(origin.strip().replace(" ", "T")).date()
    out = []
    for x in offsets:
        if x != int(x):
            sys.exit("a fractional day in the time axis")
        out.append((o + timedelta(days=int(x))).isoformat())
    return out


def read_json_source(sid, file):
    j = json.loads((DATA / file).read_text(encoding="utf-8"))
    if j.get("schema") not in ("sg-source-json/1", "sg-source-json/2"):
        sys.exit(f"{file}: not sg-source-json/1 or /2")
    d, arrays = j["descriptor"], j["arrays"]
    dates = decode_time(d["variables"]["time"]["units"], arrays["time"])
    sites = d["sites"]
    # A /2 place may go without lat and lon; the stations layer needs both, so such a file is refused here.
    if any(s.get("lat") is None or s.get("lon") is None for s in sites):
        sys.exit(f"{file}: a place without lat and lon cannot go on the stations layer")
    vs = {}
    for name, v in d["variables"].items():
        if name == "time" or v.get("dims") != [d["site_dim"], "time"]:
            continue
        a, n = arrays[name], len(dates)
        if len(a) != n * len(sites):
            sys.exit(f"{file}: {name} has {len(a)} values, not sites x days")
        # Flat, site-major (sg-source-json/1); null is a gap.
        vs[name] = dict(units=v.get("units", ""), long_name=v.get("attributes", {}).get("long_name", name), flag="flag_values" in v.get("attributes", {}), rows=[[None if x is None else float(x) for x in a[i * n:(i + 1) * n]] for i in range(len(sites))])
    return dict(sites=[dict(id=s["id"], name=s["name"], lat=s["lat"], lon=s["lon"], elevation_m=s.get("elevation_m")) for s in sites], dates=dates, vars=vs, about=j.get("about", ""))


def read_canswe():
    z = DATA / "kettle2e.zarr"
    def arr(name):
        meta = json.loads((z / name / ".zarray").read_text(encoding="utf-8"))
        if meta["compressor"] is not None or meta["filters"] is not None or meta["order"] != "C":
            sys.exit(f"{name}: the store must be uncompressed, C order")
        fmt = {"<f4": "f", "<i8": "q", "<f8": "d"}[meta["dtype"]]
        shape, chunks = meta["shape"], meta["chunks"]
        if len(shape) == 1:
            out = []
            for c in range(math.ceil(shape[0] / chunks[0])):
                b = (z / name / str(c)).read_bytes()
                out += list(struct.unpack(f"<{len(b) // struct.calcsize(fmt)}{fmt}", b))
            return out[: shape[0]]
        if chunks != shape:
            sys.exit(f"{name}: one chunk expected")
        b = (z / name / "0.0").read_bytes()
        flat = struct.unpack(f"<{shape[0] * shape[1]}{fmt}", b)
        return [list(flat[i * shape[1]:(i + 1) * shape[1]]) for i in range(shape[0])]
    tattr = json.loads((z / "time/.zattrs").read_text(encoding="utf-8"))
    dates = decode_time(tattr["units"], arr("time"))
    st = sorted(json.loads((DATA / "kettle2e_stations.json").read_text(encoding="utf-8")), key=lambda s: s["index"])
    vs = {}
    for name in ("snw", "snd"):
        at = json.loads((z / name / ".zattrs").read_text(encoding="utf-8"))
        rows = [[None if (x != x or x < 0) else float(x) for x in r] for r in arr(name)]
        vs[name] = dict(units={"kg m**-2": "kg m-2"}.get(at["units"], at["units"]), long_name=at.get("long_name", name), rows=rows)
    return dict(sites=[dict(id=s["id"], name=s["name"], lat=s["lat"], lon=s["lon"], elevation_m=s.get("elevation_m")) for s in st], dates=dates, vars=vs, about="CanSWE v8 extract: eight snow courses and the Grano Creek pillow in the Kettle and Granby headwaters (scripts/subset_canswe.py)")


def gpkg_point(lon, lat):
    # GeoPackage binary: magic, version 0, flags (little endian, no envelope), srs 4326, WKB point.
    return b"GP" + bytes([0, 1]) + struct.pack("<i", 4326) + struct.pack("<BIdd", 1, 1, lon, lat)


def build():
    use, pages = packs_using()
    snow = snow_templates()
    read = {"canswe": read_canswe(), **{k: read_json_source(k, v["file"]) for k, v in SOURCES.items() if "file" in v}}
    if OUT.exists():
        OUT.unlink()
    db = sqlite3.connect(OUT)
    db.executescript("""
PRAGMA application_id = 1196444487; PRAGMA user_version = 10400;
CREATE TABLE gpkg_spatial_ref_sys (srs_name TEXT NOT NULL, srs_id INTEGER PRIMARY KEY, organization TEXT NOT NULL, organization_coordsys_id INTEGER NOT NULL, definition TEXT NOT NULL, description TEXT);
INSERT INTO gpkg_spatial_ref_sys VALUES ('Undefined cartesian SRS', -1, 'NONE', -1, 'undefined', NULL), ('Undefined geographic SRS', 0, 'NONE', 0, 'undefined', NULL),
 ('WGS 84 geodetic', 4326, 'EPSG', 4326, 'GEOGCS["WGS 84",DATUM["WGS_1984",SPHEROID["WGS 84",6378137,298.257223563,AUTHORITY["EPSG","7030"]],AUTHORITY["EPSG","6326"]],PRIMEM["Greenwich",0,AUTHORITY["EPSG","8901"]],UNIT["degree",0.0174532925199433,AUTHORITY["EPSG","9122"]],AUTHORITY["EPSG","4326"]]', 'longitude/latitude in degrees on WGS 84');
CREATE TABLE gpkg_contents (table_name TEXT NOT NULL PRIMARY KEY, data_type TEXT NOT NULL, identifier TEXT UNIQUE, description TEXT DEFAULT '', last_change DATETIME NOT NULL, min_x DOUBLE, min_y DOUBLE, max_x DOUBLE, max_y DOUBLE, srs_id INTEGER);
CREATE TABLE gpkg_geometry_columns (table_name TEXT NOT NULL, column_name TEXT NOT NULL, geometry_type_name TEXT NOT NULL, srs_id INTEGER NOT NULL, z TINYINT NOT NULL, m TINYINT NOT NULL, CONSTRAINT pk_geom_cols PRIMARY KEY (table_name, column_name));
CREATE TABLE stations (fid INTEGER PRIMARY KEY AUTOINCREMENT, geom POINT, source_id TEXT NOT NULL, station_id TEXT NOT NULL, name TEXT, elevation_m REAL, first_date TEXT, last_date TEXT, n_values INTEGER, variables TEXT, UNIQUE (source_id, station_id));
CREATE TABLE sources (source_id TEXT PRIMARY KEY, title TEXT, kind TEXT, provider TEXT, licence TEXT, citation TEXT, about TEXT, first_date TEXT, last_date TEXT, n_stations INTEGER, page_file TEXT, used_by_packs TEXT);
CREATE TABLE variables (source_id TEXT, variable TEXT, units TEXT, long_name TEXT, n_values INTEGER, n_gaps INTEGER, min REAL, max REAL, PRIMARY KEY (source_id, variable));
CREATE TABLE observations (source_id TEXT NOT NULL, station_id TEXT NOT NULL, variable TEXT NOT NULL, date TEXT NOT NULL, value REAL NOT NULL, PRIMARY KEY (source_id, variable, station_id, date)) WITHOUT ROWID;
CREATE TABLE build (key TEXT PRIMARY KEY, value TEXT);
""")
    now = datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    # The file itself carries no build time or commit, so a rebuild from the same sources is the
    # same bytes and the vault copy changes only when the data does.
    stamp = max(src["dates"][-1] for src in read.values()) + "T00:00:00Z"
    index = {"schema": "sg-sources-index/1", "file": OUT.name, "built": now, "sources": []}
    for sid, src in read.items():
        meta = SOURCES[sid]
        dates, svars = src["dates"], src["vars"]
        vrows = []
        for name, v in svars.items():
            # A flag variable (CF flag_values) has a value only where it has a label: code 0 is none.
            vals = [x for r in v["rows"] for x in r if x is not None and not (v.get("flag") and x == 0)]
            if any(not math.isfinite(x) for x in vals):
                sys.exit(f"{sid}.{name}: a non-finite value")
            n_all = len(v["rows"]) * len(dates)
            vrows.append(dict(variable=name, units=v["units"], long_name=v["long_name"], n_values=len(vals), n_gaps=n_all - len(vals), min=min(vals) if vals else None, max=max(vals) if vals else None))
            db.execute("INSERT INTO variables VALUES (?,?,?,?,?,?,?,?)", (sid, name, v["units"], v["long_name"], len(vals), n_all - len(vals), vrows[-1]["min"], vrows[-1]["max"]))
            db.executemany("INSERT INTO observations VALUES (?,?,?,?,?)", ((sid, s["id"], name, dates[k], x) for i, s in enumerate(src["sites"]) for k, x in enumerate(v["rows"][i]) if x is not None))
        stations = []
        for i, s in enumerate(src["sites"]):
            have = [k for k in range(len(dates)) if any(v["rows"][i][k] is not None for v in svars.values())]
            n = sum(1 for v in svars.values() for x in v["rows"][i] if x is not None)
            vnames = [name for name, v in svars.items() if any(x is not None for x in v["rows"][i])]
            st = dict(id=s["id"], name=s["name"], lat=s["lat"], lon=s["lon"], elevation_m=s.get("elevation_m"), first_date=dates[have[0]] if have else None, last_date=dates[have[-1]] if have else None, n_values=n, variables=vnames)
            stations.append(st)
            db.execute("INSERT INTO stations (geom, source_id, station_id, name, elevation_m, first_date, last_date, n_values, variables) VALUES (?,?,?,?,?,?,?,?,?)",
                       (gpkg_point(s["lon"], s["lat"]), sid, s["id"], s["name"], s.get("elevation_m"), st["first_date"], st["last_date"], n, ",".join(vnames)))
        page = pages.get(sid)
        if not page:
            sys.exit(f"{sid}: no pack reads it, so the page has no reading for it")
        db.execute("INSERT INTO sources VALUES (?,?,?,?,?,?,?,?,?,?,?,?)", (sid, meta["title"], meta["kind"], meta["provider"], meta["licence"], meta["citation"], src["about"], dates[0], dates[-1], len(stations), page["url"], ",".join(use.get(sid, []))))
        index["sources"].append(dict(id=sid, title=meta["title"], kind=meta["kind"], provider=meta["provider"], licence=meta["licence"], citation=meta["citation"], about=src["about"], first_date=dates[0], last_date=dates[-1],
                                     used_by=use.get(sid, []), page=page, variables=vrows, stations=stations, weave=recipes(sid, meta, page, snow, dates, vrows)))
    lons = [s["lon"] for src in read.values() for s in src["sites"]]
    lats = [s["lat"] for src in read.values() for s in src["sites"]]
    db.execute("INSERT INTO gpkg_contents VALUES ('stations','features','stations','Every station, site or region the starter packs read',?,?,?,?,?,4326)", (stamp, min(lons), min(lats), max(lons), max(lats)))
    db.execute("INSERT INTO gpkg_geometry_columns VALUES ('stations','geom','POINT',4326,0,0)")
    for t, d in (("sources", "One row per source, with its licence and citation"), ("variables", "One row per source variable"), ("observations", "One row per value the source holds; a gap is a missing row"), ("build", "How this file was built")):
        db.execute("INSERT INTO gpkg_contents (table_name, data_type, identifier, description, last_change) VALUES (?, 'attributes', ?, ?, ?)", (t, t, d, stamp))
    db.commit()
    # Parity: every value in the file is the source's value, and the counts agree.
    bad = 0
    for sid, src in read.items():
        for name, v in src["vars"].items():
            got = {(r[0], r[1]): r[2] for r in db.execute("SELECT station_id, date, value FROM observations WHERE source_id=? AND variable=?", (sid, name))}
            want = {(s["id"], src["dates"][k]): x for i, s in enumerate(src["sites"]) for k, x in enumerate(v["rows"][i]) if x is not None}
            if got != want:
                bad += 1
                print(f"parity: {sid}.{name}: {len(got)} rows in the file, {len(want)} in the source", file=sys.stderr)
    n_obs = db.execute("SELECT count(*) FROM observations").fetchone()[0]
    rev = subprocess.run(["git", "-C", str(ROOT), "rev-parse", "--short", "HEAD"], capture_output=True, text=True).stdout.strip()
    for k, v in (("script", "scripts/build_sources.py"), ("observations", str(n_obs)), ("parity", "ok" if not bad else f"{bad} mismatches")):
        db.execute("INSERT INTO build VALUES (?,?)", (k, v))
    db.commit(); db.execute("VACUUM"); db.close()
    index["observations"] = n_obs
    index["sha256"] = hashlib.sha256(OUT.read_bytes()).hexdigest()
    (WEB / "data/sources_index.json").write_text(json.dumps(index, indent=1, allow_nan=False) + "\n", encoding="utf-8")
    print(f"{OUT}: {len(read)} sources, {sum(len(s['stations']) for s in index['sources'])} stations, {n_obs} observations, {OUT.stat().st_size / 1e6:.1f} MB; parity {'ok' if not bad else 'FAILED'}")
    if bad:
        sys.exit(1)
    if VAULT:
        VAULT.mkdir(parents=True, exist_ok=True)
        dest = VAULT / OUT.name
        if dest.exists() and hashlib.sha256(dest.read_bytes()).hexdigest() == index["sha256"]:
            print(f"{dest}: unchanged")
            return
        shutil.copy2(OUT, dest)
        lines = [f"| {s['id']} | {s['title']} | {s['first_date']} to {s['last_date']} | {len(s['stations'])} | {', '.join(v['variable'] for v in s['variables'])} | {s['licence']} |" for s in index["sources"]]
        (VAULT / "README.md").write_text(f"""---
created: 2026-11-29
modified: {now[:10]}
doc-type: readme
project: SonificationGIS
status: generated by scripts/build_sources.py; do not edit by hand
tags: [SonificationGIS, sources, geopackage]
authorship: 2
author_note: "Written by scripts/build_sources.py (Claude Code, Opus 5.5, 11-29) at each build of the Sources file."
---
# Sources file

- **Done:** `{OUT.name}` built {now} from commit {rev}: {len(read)} sources, {n_obs} observations; parity with the page's files is ok.
- **Open:** sources beyond the starter packs are added in the build script, then rebuilt.
- **Needs you:** nothing.

One GeoPackage with every series the starter packs draw on. Open it in QGIS: `stations` is a point layer; `sources`, `variables`, `observations` and `build` are tables. A gap is a missing row, never a filled value. The studio's Sources tab reads the same catalogue.

| Source | Title | Span | Stations | Variables | Licence |
|---|---|---|---|---|---|
""" + "\n".join(lines) + f"""

Rebuild: `python3 -I scripts/build_sources.py out/{OUT.name} --vault <this folder>` in `runtime/sonification-gis`. SHA-256 `{index['sha256']}`.
""", encoding="utf-8")
        print(f"copied to {VAULT}")


build()
