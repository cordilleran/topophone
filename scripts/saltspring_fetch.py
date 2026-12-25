"""Fetches the raw files for the Salt Spring pack, from public services only. Stdlib only.
Nothing is sent but the queries below.

  python3 -I scripts/saltspring_fetch.py <rawdir> [part ...]

Parts (all when none given):
  eccc       ECCC climate-monthly, six stations, whole record (ECCC OGC API)
  dfo        DFO BC Shore Station Oceanographic Program, the active and inactive station archives; the monthly
             CSVs for Active Pass, Entrance Island and Race Rocks are unpacked beside them
  psmsl      PSMSL Revised Local Reference monthly mean sea level, four gauges
  well       observation well OW373, daily mean depth to water, whole record (BC PGOWN)
  era5       ERA5-Land and ERA5 daily, 1973-01-01 to 2026-11-30, at 48.8167 N, 123.5 W (Open-Meteo)
  grower     ERA5-Land hourly temperature and daily values, and ERA5 daily rain and evapotranspiration, same days,
             at 48.80 N, 123.50 W, 60 m (Open-Meteo). The first requests were not recorded; these are written
             from what the saved replies hold.
  indices    the NOAA and NASA files of monthly climate indices

Writes <rawdir>/<part>/ (grower: <rawdir>/era5land_daily/). A reply that is not the expected file stops the run,
naming the file it would have written. A permanent HTTP error is not retried. The publishers revise their records, so a new fetch
need not rebuild the shipped files byte for byte. Licences and citations: DATA-LICENSES.md."""
import http.client
import io
import json
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
import zipfile
from pathlib import Path

UA = {"User-Agent": "topophone-data-fetch/0.5"}
ECCC = ["1016995", "1013051", "1016992", "1016990", "1017101", "1018621"]
DFO = "https://api-proxy.edh-cde.dfo-mpo.gc.ca/catalogue/records/719955f2-bf8e-44f7-bc26-6bd623e82884/attachments/"
DFO_ZIPS = [("Data_Active_Sites_20261103.zip", ("Entrance_Island", "Race_Rocks")),
            ("DATA_-_In-active_Sites.zip", ("Active_Pass",))]
PSMSL = ["166", "1152", "688", "193"]                    # Victoria, Patricia Bay, Fulford, Point Atkinson
WELL = "OW373"
CHUNKS = [("1973-01-01", "1990-12-31"), ("1991-01-01", "2008-12-31"), ("2009-01-01", "2026-11-30")]
ARCHIVE = "https://archive-api.open-meteo.com/v1/archive"
# The pack's ERA5 series.
ERA5 = [("era5_land", "era5_land", "temperature_2m_mean,temperature_2m_max,temperature_2m_min,"
                                   "shortwave_radiation_sum,et0_fao_evapotranspiration,wind_speed_10m_max"),
        ("era5", "era5", "precipitation_sum,rain_sum,snowfall_sum,wind_gusts_10m_max"),
        ("era5_extra", "era5", "shortwave_radiation_sum,et0_fao_evapotranspiration,wind_speed_10m_max")]
# The grower's climate.
GROWER = [("h", "era5_land", "&hourly=temperature_2m&daily=temperature_2m_max,temperature_2m_min,temperature_2m_mean,"
                             "precipitation_sum,et0_fao_evapotranspiration"),
          ("p", "era5", "&daily=precipitation_sum,et0_fao_evapotranspiration")]
INDICES = {
    "co2_mm_mlo.txt": "https://gml.noaa.gov/webdata/ccgg/trends/co2/co2_mm_mlo.txt",
    "oni.ascii.txt": "https://www.cpc.ncep.noaa.gov/data/indices/oni.ascii.txt",
    "ersst.v5.pdo.dat": "https://www.ncei.noaa.gov/pub/data/cmb/ersst/v5/index/ersst.v5.pdo.dat",
    "global_ocean_sst.csv": "https://www.ncei.noaa.gov/access/monitoring/climate-at-a-glance/global/time-series/"
                            "globe/ocean/tavg/1/0/1950-2025/data.csv",
    "gistemp_glb.csv": "https://data.giss.nasa.gov/gistemp/tabledata_v4/GLB.Ts+dSST.csv",
}
# Words each text file must hold.
MARKS = {"co2_mm_mlo.txt": b"de-season", "oni.ascii.txt": b"ANOM", "ersst.v5.pdo.dat": b"PDO",
         "global_ocean_sst.csv": b"Date,", "gistemp_glb.csv": b"Year,Jan,"}
PAUSE = 1.0                                          # seconds between two requests to one host
LAST = {}                                            # host -> when its last request ended


def get(url, tries=5, timeout=180):
    host, err = urllib.parse.urlsplit(url).netloc, None
    for i in range(tries):
        if host in LAST:
            time.sleep(max(0.0, LAST[host] + PAUSE - time.monotonic()))
        try:
            with urllib.request.urlopen(urllib.request.Request(url, headers=UA), timeout=timeout) as r:
                return r.read()
        except urllib.error.HTTPError as e:
            if e.code != 429 and e.code < 500:
                raise SystemExit(f"HTTP {e.code}, not retried: {url}")
            err = e
        except (OSError, http.client.HTTPException) as e:          # the second: a reply cut short
            err = e
        finally:
            LAST[host] = time.monotonic()
        time.sleep(3 * (i + 1))
    raise SystemExit(f"fetch failed after {tries} tries: {url}\n{err}")


def require(ok, p, what):
    if not ok:
        raise SystemExit(f"{p}: {what}; not written")


def reply(blob, p, *keys):
    """A JSON reply that holds these keys and reports no error."""
    try:
        d = json.loads(blob)
    except ValueError:
        d = None
    require(isinstance(d, dict) and not d.get("error") and all(d.get(k) is not None for k in keys), p,
            f"the reply is not the expected JSON: {blob[:200]!r}")
    return d


def text(blob, p, mark):
    """A text reply: not a web page, and holding the words the file must hold."""
    require(blob and not blob.lstrip().startswith(b"<") and mark in blob, p,
            f"the reply is not the expected file: {blob[:200]!r}")
    return blob


def save(p, data):
    p.parent.mkdir(parents=True, exist_ok=True)
    p.write_bytes(data if isinstance(data, bytes) else data.encode())
    print(f"{p} ({p.stat().st_size // 1024} KB)")


def eccc(raw):
    for cid in ECCC:
        p = raw / "eccc" / f"{cid}.json"
        features, offset = [], 0
        while True:
            u = ("https://api.weather.gc.ca/collections/climate-monthly/items"
                 f"?f=json&limit=1000&offset={offset}&sortby=LOCAL_DATE&CLIMATE_IDENTIFIER={cid}")
            page = reply(get(u), p, "features", "numberMatched")
            batch = page["features"]
            features += batch
            offset += len(batch)
            if not batch or offset >= page["numberMatched"]:
                break
        require(features and offset >= page["numberMatched"], p,
                f"{offset} of {page['numberMatched']} records came back")
        save(p, json.dumps(features))


def dfo(raw):
    for name, stations in DFO_ZIPS:
        p = raw / "dfo" / name
        blob, members = get(DFO + name), {}
        try:
            with zipfile.ZipFile(io.BytesIO(blob)) as z:
                for n in sorted(z.namelist()):
                    base = Path(n).name
                    if base.endswith(".csv") and "french" not in base.lower() and "Average_Monthly" in base \
                            and base.startswith(stations):
                        require(base not in members, p, f"two entries are named {base}")
                        members[base] = z.read(n)
        except zipfile.BadZipFile as e:
            require(False, p, f"not a zip archive ({e})")
        for station in stations:
            for what in ("Temperatures", "Salinities"):
                start = f"{station}_-_Average_Monthly_Sea_Surface_{what}_"
                require(sum(b.startswith(start) for b in members) == 1, p,
                        f"not exactly one monthly {what} file for {station}")
        save(p, blob)
        for base, data in members.items():
            save(raw / "dfo" / base, data)


def psmsl(raw):
    for sid in PSMSL:
        p = raw / "psmsl" / f"{sid}.rlrdata"
        save(p, text(get(f"https://psmsl.org/data/obtaining/rlr.monthly.data/{sid}.rlrdata"), p, b";"))


def well(raw):
    p = raw / "well" / f"{WELL}-average.csv"
    save(p, text(get(f"https://www.env.gov.bc.ca/wsd/data_searches/obswell/map/data/{WELL}-average.csv"), p,
                 b"QualifiedTime"))


def archive(path, url):
    d = reply(get(url, timeout=600), path, *(["daily", "hourly"] if "&hourly=" in url else ["daily"]))
    require(d["daily"].get("time"), path, "the reply holds no days")
    d["request_url"] = url
    save(path, json.dumps(d))


def era5(raw):
    for d0, d1 in CHUNKS:
        for prefix, model, daily in ERA5:
            archive(raw / "era5" / f"{prefix}_{d0[:4]}_{d1[:4]}.json",
                    f"{ARCHIVE}?latitude=48.8167&longitude=-123.5&start_date={d0}&end_date={d1}"
                    f"&daily={daily}&models={model}&timezone=America%2FVancouver")


def grower(raw):
    for d0, d1 in CHUNKS:
        for prefix, model, series in GROWER:
            archive(raw / "era5land_daily" / f"{prefix}_{d0}.json",
                    f"{ARCHIVE}?latitude=48.80&longitude=-123.50&elevation=60&start_date={d0}&end_date={d1}"
                    f"{series}&models={model}&timezone=America%2FVancouver")


def indices(raw):
    for name, url in INDICES.items():
        p = raw / "indices" / name
        save(p, text(get(url), p, MARKS[name]))


PARTS = {"eccc": eccc, "dfo": dfo, "psmsl": psmsl, "well": well, "era5": era5, "grower": grower, "indices": indices}

if __name__ == "__main__":
    if len(sys.argv) < 2 or sys.argv[1].startswith("-"):
        sys.exit(__doc__)
    raw = Path(sys.argv[1])
    for part in sys.argv[2:] or PARTS:
        if part not in PARTS:
            sys.exit(f"unknown part {part}; parts: {' '.join(PARTS)}")
        PARTS[part](raw)
