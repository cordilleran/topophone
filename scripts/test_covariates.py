"""Checks scripts/covariates_to_source.py on invented raw files (every value here is invented):
a pillow gap row stays a gap and an unapproved value is flagged; a well's day twice is refused;
an ERA5-Land null stays a gap; a MODIS 8-day total is held on its own days only, the last composite
of a year stops at 31 December, and a fill code is a gap; a window cuts the series.
  python3 -I scripts/test_covariates.py <outdir>      Exits 1 on any failed check. Stdlib only."""
import json, subprocess, sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
out = Path(sys.argv[1]); out.mkdir(parents=True, exist_ok=True)
raw = out / "raw"; raw.mkdir(exist_ok=True)
fails = []
def check(ok, what):
    print(("ok   " if ok else "FAIL ") + what)
    if not ok:
        fails.append(what)
def run(*a):
    return subprocess.run([sys.executable, "-I", str(HERE / "covariates_to_source.py"), *map(str, a)], capture_output=True, text=True)
def arr(p, k):
    return json.loads(Path(p).read_text(encoding="utf-8"))["arrays"][k]

stations = {"type": "FeatureCollection", "features": [
    {"type": "Feature", "geometry": {"type": "Point", "coordinates": [-118.5, 49.5]},
     "properties": {"LOCATION_ID": "9Z01P", "LOCATION_NAME": "Invented Ridge", "ELEVATION": 1700}}]}
(raw / "stations.json").write_text(json.dumps(stations), encoding="utf-8")

# Pillows: 2 header lines, a gap row with no value, a NaN row, an approved and a working value.
(raw / "9Z01P.csv").write_text(
    "#Data Set Export - SW.Daily@9Z01P,,,,\n\"GRADEDESCRIPTIONS...\",,,,\nTimestamp (UTC),Value (mm),Grade Code,Approval Level,Qualifiers\n"
    "2020-01-01 16:00:00,100,-1,1200,\n2020-01-02 16:00:00,,-3,800,\n2020-01-03 16:00:00,NaN,-3,800,\n2020-01-04 16:00:00,104.5,-1,800,\n", encoding="utf-8")
r = run("pillows", out / "p.json", "p", "2020-01-01", "2020-01-05", raw / "stations.json", raw / "9Z01P.csv")
check(r.returncode == 0, "pillows convert")
if r.returncode == 0:
    check(arr(out / "p.json", "swe") == [100, None, None, 104.5, None], "pillow gaps stay gaps, values equal the file")
    check(arr(out / "p.json", "swe_flag") == [None, None, None, 1, None], "only the working value is flagged")

# Wells: a day twice is refused.
(raw / "OW236-average.csv").write_text('"QualifiedTime","Value","myLocation"\n2020-01-01,5.1,"OW236"\n2020-01-01,5.2,"OW236"\n', encoding="utf-8")
locs = {"type": "FeatureCollection", "features": [{"type": "Feature", "geometry": {"type": "Point", "coordinates": [-119.4, 49.88]},
        "properties": {"OBSERVATION_WELL_NUMBER": 236, "AQUIFER_ID": 1, "FINISHED_WELL_DEPTH": 10}}]}
(raw / "loc.json").write_text(json.dumps(locs), encoding="utf-8")
r = run("wells", out / "w.json", "w", "2020-01-01", "2020-01-03", raw / "loc.json", raw / "OW236-average.csv")
check(r.returncode != 0 and "twice" in (r.stderr + r.stdout), "a well's day twice is refused in words")
(raw / "OW236-average.csv").write_text('"QualifiedTime","Value","myLocation"\n2019-12-31,4.0,"OW236"\n2020-01-02,5.25,"OW236"\n', encoding="utf-8")
r = run("wells", out / "w.json", "w", "2020-01-01", "2020-01-03", raw / "loc.json", raw / "OW236-average.csv")
check(r.returncode == 0 and arr(out / "w.json", "depth") == [None, 5.25, None], "a window cuts the well; a missing day is a gap")

# ERA5-Land: a null stays null.
(raw / "9Z01P.json").write_text(json.dumps({"latitude": 49.5, "longitude": -118.5, "elevation": 1700, "daily_units": {"time": "iso8601", "snow_depth_mean": "m"},
                                            "daily": {"time": ["2020-01-01", "2020-01-02"], "snow_depth_mean": [0.4, None]}}), encoding="utf-8")
r = run("era5", out / "e.json", "e", "2020-01-01", "2020-01-02", raw / "stations.json", raw / "9Z01P.json")
check(r.returncode == 0 and arr(out / "e.json", "snow_depth") == [0.4, None], "an ERA5-Land null stays a gap")

# MODIS: Dec 11 with a fill code, Dec 19, and Dec 27 last in the file (it runs to Dec 31, 5 days, not into the next year).
m = {"product": "MODTEST", "site": "9Z01P", "latitude": 49.5, "longitude": -118.5, "meta": {"scale": "0.0001", "units": "kgC/m^2 in 8 days"},
     "subset": [{"calendar_date": "2019-12-11", "data": [32767]}, {"calendar_date": "2019-12-19", "data": [120]}, {"calendar_date": "2019-12-27", "data": [80]}]}
(raw / "MODTEST_9Z01P_2019_2020.json").write_text(json.dumps(m), encoding="utf-8")
r = run("modis", out / "m.json", "m", "2019-12-10", "2020-01-02", raw / "stations.json", raw / "MODTEST_9Z01P_2019_2020.json")
check(r.returncode == 0, "modis converts")
if r.returncode == 0:
    g = arr(out / "m.json", "gpp")
    check(g == [None] * 9 + [0.012] * 8 + [0.008] * 5 + [None, None], "an 8-day total is held on its own days, the year's last stops at 31 December; a fill code is a gap")

# MODIS over two years with the 1 January composite missing: 27 December still stops at 31 December.
m2 = dict(m, subset=[{"calendar_date": "2019-12-27", "data": [80]}, {"calendar_date": "2020-01-09", "data": [100]}])
(raw / "MODTEST_9Z01P_2019_2021.json").write_text(json.dumps(m2), encoding="utf-8")
r = run("modis", out / "m2.json", "m2", "2019-12-27", "2020-01-10", raw / "stations.json", raw / "MODTEST_9Z01P_2019_2021.json")
check(r.returncode == 0 and arr(out / "m2.json", "gpp") == [0.008] * 5 + [None] * 8 + [0.01, 0.01], "a missing 1 January composite leaves a gap, never the December one held over")

sys.exit(1 if fails else 0)
