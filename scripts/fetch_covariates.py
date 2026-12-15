"""Fetches the raw files that scripts/covariates_to_source.py converts, from public services only.
Every value it fetches is public; nothing is sent but the queries below. Stdlib only.

  python3 -I scripts/fetch_covariates.py <rawdir> stations          the pillow and well locations (DataBC WFS)
  python3 -I scripts/fetch_covariates.py <rawdir> pillows           daily snow water equivalent, whole record (BC ENV)
  python3 -I scripts/fetch_covariates.py <rawdir> wells             daily mean depth to water, whole record (BC PGOWN)
  python3 -I scripts/fetch_covariates.py <rawdir> era5 <end>        ERA5-Land daily mean snow depth, 2010-01-01 to <end> (Open-Meteo)
  python3 -I scripts/fetch_covariates.py <rawdir> modis <product> <first year> <last year>
                                                                    MODIS Gpp_500m at each cell (ORNL DAAC TESViS)

Writes <rawdir>/{stations,aswe,obswell,era5,modis}/. Licences and citations: DATA-LICENSES.md.
The packs use MOD17A2HGF (gap-filled, made once a year); MOD17A2H is its near-real-time product."""
import io
import json
import sys
import time
import urllib.request
import zipfile
from pathlib import Path

UA = {"User-Agent": "topophone-data-fetch/0.4"}
PILLOWS = ["2F05P", "2F18P", "2F08P", "2F01AP", "2F19P", "2F09P", "2E07P"]
WELLS = [236, 262, 154, 282, 332, 217]
# The pillows' locations as the DataBC layer SSL_SNOW_ASWS_STNS_SP gives them; the model and satellite
# cells are the ones round each pillow.
SITES = {"2F05P": (49.94467, -118.9497), "2F18P": (49.8623611, -119.9821111), "2F08P": (49.616344, -119.422678),
         "2F01AP": (49.74017, -120.1891), "2F19P": (50.11633, -119.279), "2F09P": (50.01669, -119.7461),
         "2E07P": (49.55197, -118.6773)}
MODIS_SITES = ["2F05P", "2F18P", "2F08P", "2E07P"]
WFS = ("https://openmaps.gov.bc.ca/geo/pub/ows?service=WFS&version=2.0.0&request=GetFeature"
       "&outputFormat=application/json&srsName=EPSG:4326&typeNames=pub:WHSE_WATER_MANAGEMENT.")


def get(url, tries=5):
    for i in range(tries):
        try:
            with urllib.request.urlopen(urllib.request.Request(url, headers=UA), timeout=180) as r:
                return r.read()
        except OSError as e:
            err = e
            time.sleep(5 * (i + 1))
    raise SystemExit(f"fetch_covariates: {url}: {err}")


def save(path, data):
    path.parent.mkdir(parents=True, exist_ok=True)
    (path.write_bytes if isinstance(data, bytes) else lambda d: path.write_text(d, encoding="utf-8"))(data)
    print(path.name, len(data), flush=True)


def stations(raw):
    save(raw / "stations" / "pillows.geojson", get(WFS + "SSL_SNOW_ASWS_STNS_SP"))
    ids = ",".join(map(str, WELLS))
    save(raw / "stations" / "wells.geojson", get(WFS + f"GW_WATER_WELLS_WRBC_SVW&cql_filter=OBSERVATION_WELL_NUMBER%20IN%20({ids})"))


def pillows(raw):
    for c in PILLOWS:
        b = get("https://bcmoe-prod.aquaticinformatics.net/Export/DataSet?DataSet=SW.Daily%40" + c +
                "&Calendar=CALENDARYEAR&DateRange=EntirePeriodOfRecord&UnitID=372&Conversion=Instantaneous"
                "&IntervalPoints=PointsAsRecorded&ApprovalLevels=True&Qualifiers=True&Step=1&ExportFormat=csv"
                "&Compressed=true&RoundData=False&GradeCodes=True&InterpolationTypes=False&Timezone=0")
        try:  # the export comes zipped, or as the CSV itself
            z = zipfile.ZipFile(io.BytesIO(b))
            b = z.read(next(n for n in z.namelist() if n.endswith(".csv")))
        except zipfile.BadZipFile:
            pass
        save(raw / "aswe" / f"{c}.csv", b)
        time.sleep(1)


def wells(raw):
    for n in WELLS:
        save(raw / "obswell" / f"OW{n}-average.csv", get(f"https://www.env.gov.bc.ca/wsd/data_searches/obswell/map/data/OW{n}-average.csv"))
        time.sleep(1)


def era5(raw, end):
    for c, (la, lo) in SITES.items():
        u = (f"https://archive-api.open-meteo.com/v1/archive?latitude={la}&longitude={lo}&start_date=2010-01-01&end_date={end}"
             "&daily=snow_depth_mean&models=era5_land&timezone=UTC")  # models=era5 has no snow depth there
        d = json.loads(get(u))
        d["request"] = {"site": c, "latitude": la, "longitude": lo, "url": u}
        save(raw / "era5" / f"{c}.json", json.dumps(d))
        time.sleep(2)


def modis(raw, prod, y0, y1):
    api = f"https://modis.ornl.gov/rst/api/v1/{prod}"
    for c in MODIS_SITES:
        la, lo = SITES[c]
        dates = [d["modis_date"] for d in json.loads(get(f"{api}/dates?latitude={la}&longitude={lo}"))["dates"]
                 if y0 <= int(d["modis_date"][1:5]) <= y1]
        out = {"product": prod, "site": c, "latitude": la, "longitude": lo, "subset": []}
        for k in range(0, len(dates), 10):  # the service gives at most 10 dates a request
            a, b = dates[k], dates[min(k + 9, len(dates) - 1)]
            r = json.loads(get(f"{api}/subset?latitude={la}&longitude={lo}&band=Gpp_500m"
                               f"&startDate={a}&endDate={b}&kmAboveBelow=0&kmLeftRight=0"))
            out.setdefault("meta", {k2: r[k2] for k2 in ("units", "scale", "cellsize", "xllcorner", "yllcorner")})
            out["subset"] += r["subset"]
            time.sleep(0.5)
        save(raw / "modis" / f"{prod}_{c}_{y0}_{y1}.json", json.dumps(out))


def main(a):
    if len(a) < 2:
        raise SystemExit(__doc__)
    raw, what = Path(a[0]), a[1]
    if what == "stations" and len(a) == 2:
        stations(raw)
    elif what == "pillows" and len(a) == 2:
        pillows(raw)
    elif what == "wells" and len(a) == 2:
        wells(raw)
    elif what == "era5" and len(a) == 3:
        era5(raw, a[2])
    elif what == "modis" and len(a) == 5:
        modis(raw, a[2], int(a[3]), int(a[4]))
    else:
        raise SystemExit(__doc__)


if __name__ == "__main__":
    main(sys.argv[1:])
