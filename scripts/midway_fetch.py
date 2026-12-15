"""Fetches the raw files for the Midway pack, from public services only. Stdlib only.
Nothing is sent but the queries below.

  python3 -I scripts/midway_fetch.py <rawdir> [part ...]

Parts (all when none given):
  usgs      Kettle River near Ferry (USGS 12401500), daily mean discharge with codes, whole record
  wsc       Boundary Creek near Boundary Falls (08NN029, from 2024) and near Midway (08NN011, 1929-1977),
            HYDAT daily means (ECCC OGC API)
  realtime  08NN029 five-minute discharge and level, the real-time service's last 18 months
  well      observation well OW444, daily mean depth to water, whole record (BC PGOWN)
  era5      ERA5-Land daily at Midway, 1996-01-01 to the archive's last day (Open-Meteo); precipitation,
            rain and snowfall from ERA5, since the archive's ERA5-Land has none
  candcs    CanDCS-U6 monthly ensemble percentiles (10, 50, 90) at the Midway cell: historical 1996-2014,
            and SSP1-2.6, SSP2-4.5 and SSP5-8.5 2015-2056 (MSC GeoMet-Climate WCS). The server sometimes answers
            with an out-of-memory error; the fetch waits and retries, and skips files it already has.

Writes <rawdir>/<part>/. Licences and citations: DATA-LICENSES.md."""
import json
import sys
import time
import urllib.parse
import urllib.request
from datetime import date, datetime, timedelta, timezone
from pathlib import Path

UA = {"User-Agent": "topophone-data-fetch/0.4"}
MIDWAY = (49.0094, -118.7811)          # the village; the ERA5-Land and CanDCS cells are the ones round it
FERRY = "12401500"
WSC = ["08NN029", "08NN011"]
WELL = 444
ERA5_FIRST = "1996-01-01"
# CanDCS-U6 at GeoMet-Climate: each month is a band, numbered from the coverage's first month.
CANDCS_VARS = ["AirTemp", "AirTempMax", "AirTempMin", "Precip"]
CANDCS_PCT = [10, 50, 90]
CANDCS_SSP = ["SSP126", "SSP245", "SSP585"]
HIST = ("1950-2014", 1950, 1996, 2014)  # coverage span, its first year, the first and last year kept
PROJ = ("2015-2100", 2015, 2015, 2056)
WCS = "https://geo.weather.gc.ca/geomet-climate"
CHUNK = 60
TIFF = (b"II*\x00", b"MM\x00*")


def get(url, tries=5, timeout=180):
    err = None
    for i in range(tries):
        try:
            with urllib.request.urlopen(urllib.request.Request(url, headers=UA), timeout=timeout) as r:
                return r.read()
        except OSError as e:
            err = e
            time.sleep(3 * (i + 1))
    raise SystemExit(f"fetch failed after {tries} tries: {url}\n{err}")


def save(p, data):
    p.parent.mkdir(parents=True, exist_ok=True)
    p.write_bytes(data if isinstance(data, bytes) else data.encode())
    print(f"{p} ({p.stat().st_size // 1024} KB)")


def usgs(raw):
    u = f"https://waterservices.usgs.gov/nwis/dv/?format=rdb&sites={FERRY}&parameterCd=00060&statCd=00003&startDT=1928-10-01"
    save(raw / "usgs" / f"{FERRY}_dv.rdb", get(u, timeout=600))


def wsc(raw):
    for s in WSC:
        rows, off = [], 0
        while True:
            u = ("https://api.weather.gc.ca/collections/hydrometric-daily-mean/items?f=json&limit=10000"
                 f"&offset={off}&STATION_NUMBER={s}&sortby=DATE")
            d = json.loads(get(u))
            rows += [f["properties"] for f in d["features"]]
            off += len(d["features"])
            if not d["features"] or off >= d.get("numberMatched", 0):
                break
        st = json.loads(get(f"https://api.weather.gc.ca/collections/hydrometric-stations/items?f=json&STATION_NUMBER={s}"))
        save(raw / "wsc" / f"{s}.json", json.dumps({"station": st["features"][0], "daily": rows}))


def realtime(raw):
    end = datetime.now(timezone.utc).replace(hour=0, minute=0, second=0, microsecond=0)
    start = (end - timedelta(days=548)).replace(day=1)
    m = start
    while m < end:
        n = (m.replace(day=28) + timedelta(days=4)).replace(day=1)
        q = urllib.parse.urlencode([("stations[]", "08NN029"), ("parameters[]", "46"), ("parameters[]", "47"),
                                    ("start_date", m.strftime("%Y-%m-%d %H:%M:%S")),
                                    ("end_date", min(n, end).strftime("%Y-%m-%d %H:%M:%S"))])
        save(raw / "realtime" / f"08NN029_{m:%Y-%m}.csv",
             get(f"https://wateroffice.ec.gc.ca/services/real_time_data/csv/inline?{q}", timeout=300))
        m = n
        time.sleep(1)


def well(raw):
    save(raw / "well" / f"OW{WELL}-average.csv",
         get(f"https://www.env.gov.bc.ca/wsd/data_searches/obswell/map/data/OW{WELL}-average.csv"))


def era5(raw):
    la, lo = MIDWAY
    end = (date.today() - timedelta(days=1)).isoformat()
    u = (f"https://archive-api.open-meteo.com/v1/archive?latitude={la}&longitude={lo}&start_date={ERA5_FIRST}&end_date={end}"
         "&daily=temperature_2m_mean,temperature_2m_max,temperature_2m_min,precipitation_sum,rain_sum,snowfall_sum,"
         "snow_depth_mean&models=era5_land&timezone=America%2FVancouver")
    d = json.loads(get(u, timeout=600))
    d["request"] = {"latitude": la, "longitude": lo, "url": u}
    save(raw / "era5" / "midway.json", json.dumps(d))
    # The archive's ERA5-Land has no precipitation; ERA5 (about 25 km, same licence) has it.
    u = (f"https://archive-api.open-meteo.com/v1/archive?latitude={la}&longitude={lo}&start_date={ERA5_FIRST}&end_date={end}"
         "&daily=precipitation_sum,rain_sum,snowfall_sum&models=era5&timezone=America%2FVancouver")
    d = json.loads(get(u, timeout=600))
    d["request"] = {"latitude": la, "longitude": lo, "url": u}
    save(raw / "era5" / "midway_precip.json", json.dumps(d))


def candcs(raw):
    la, lo = MIDWAY
    # A box round the Midway cell's centre (49.0417 N, 118.7917 W). Some other small boxes get an out-of-memory
    # error from the server every time (12-05); this one answers, with the value the OGC API gives for the cell.
    box = "&subset=lat(49.0,49.05)&subset=lon(-118.8,-118.75)&format=image/tiff"
    for span, y0, keep0, keep1 in (HIST, PROJ):
        b0, b1 = (keep0 - y0) * 12 + 1, (keep1 - y0 + 1) * 12
        for ssp in ([None] if span == HIST[0] else CANDCS_SSP):
            for v in CANDCS_VARS:
                for p in CANDCS_PCT:
                    cid = f"CanDCSU6{'-' + ssp if ssp else ''}_{v}-Pct{p}_{span}_P1M"
                    for c0 in range(b0, b1 + 1, CHUNK):  # the server runs out of memory on long band lists
                        c1 = min(c0 + CHUNK - 1, b1)
                        f = raw / "candcs" / f"{cid}_b{c0}-{c1}.tif"
                        if f.exists() and f.read_bytes()[:4] in TIFF:
                            continue
                        u = (f"{WCS}?service=WCS&version=2.0.1&request=GetCoverage&coverageId={cid}{box}"
                             f"&rangesubset={','.join(map(str, range(c0, c1 + 1)))}")
                        for i in range(8):  # the server's out-of-memory replies come and go
                            b = get(u)
                            if b[:4] in TIFF:
                                break
                            time.sleep(15 * (i + 1))
                        else:
                            raise SystemExit(f"no TIFF for {cid} bands {c0}-{c1}: {b[:300]!r}")
                        save(f, b)
                        time.sleep(0.5)


PARTS = {"usgs": usgs, "wsc": wsc, "realtime": realtime, "well": well, "era5": era5, "candcs": candcs}

if __name__ == "__main__":
    if len(sys.argv) < 2 or sys.argv[1].startswith("-"):
        sys.exit(__doc__)
    raw = Path(sys.argv[1])
    for part in sys.argv[2:] or PARTS:
        if part not in PARTS:
            sys.exit(f"unknown part {part}; parts: {' '.join(PARTS)}")
        PARTS[part](raw)
