"""Invented tables, the answers a person gives about them, and the source each must become: the
expected time axis, sites, values and flags are computed here, from the rows, before
the table is written, so sg-core's import is checked against values it did not make.

Expect: {"time_units", "time": [...], "sites": [...], "arrays": {name: [...]}, "flags": {name: meanings},
"attrs": {name: {key: value}}} or {"error": [substrings]}.
Usage: python3 -I scripts/make_import_tables.py   (writes crates/sg-core/tests/imports/)"""
import json
from datetime import date, datetime, timedelta, timezone
from pathlib import Path

OUT = Path(__file__).resolve().parent.parent / "crates/sg-core/tests/imports"
OUT.mkdir(parents=True, exist_ok=True)
for old in OUT.iterdir():
    old.unlink()
LIC = "Invented Licence 1.0"


def case(name, rows, answers, expect, sep=","):
    (OUT / f"{name}.table").write_text("\n".join(sep.join(r) for r in rows) + "\n", encoding="utf-8")
    (OUT / f"{name}.answers.json").write_text(json.dumps(answers, indent=1) + "\n", encoding="utf-8")
    (OUT / f"{name}.expect.json").write_text(json.dumps(expect, indent=1) + "\n", encoding="utf-8")


def days(a, b):
    return (b - a).days


# 1. A daily well: depth to water, a reading count left out, a gap, direction down.
d0 = date(2018, 4, 10)
depth = [8.12, 8.13, None, 8.20, 8.18]
rows = [["date", "depth_m", "readings"]] + [[(d0 + timedelta(k)).isoformat(), "" if v is None else str(v), "24"] for k, v in enumerate(depth)]
case("well_daily", rows,
     {"id": "well", "name": "well.csv", "time": {"column": "date", "form": "year-first", "stamp": "start"},
      "place": {"sites": [{"id": "OW_A", "name": "Invented well A", "lat": 49.0, "lon": -118.7}]},
      "values": [{"column": "depth_m", "name": "depth", "long_name": "depth to water", "units": "m", "statistic": "mean", "direction": "down"}],
      "licence": LIC, "credit": "Invented Survey"},
     {"time_units": "days since 2018-04-10", "time": [0, 1, 2, 3, 4], "sites": [{"id": "OW_A", "name": "Invented well A", "lat": 49.0, "lon": -118.7}],
      "arrays": {"depth": depth}, "attrs": {"depth": {"direction": "down", "statistic": "mean", "stamp": "start", "licence": LIC, "units": "m"}}})

# 2. Two stations in one long monthly table, out of order, one month missing at one station.
recs = [("B", "2020-02", 2.0), ("A", "2020-01", 10.0), ("A", "2020-02", 11.0), ("B", "2020-01", 1.5), ("A", "2020-03", 12.5)]
axis = sorted({r[1] for r in recs})
first = date.fromisoformat(axis[0] + "-01")
t = [days(first, date.fromisoformat(m + "-01")) for m in axis]
order = ["B", "A"]  # first seen
arr = []
for s in order:
    for m in axis:
        v = [r[2] for r in recs if r[0] == s and r[1] == m]
        arr.append(v[0] if v else None)
case("stations_monthly", [["station", "month", "flow"]] + [[s, m, str(v)] for s, m, v in recs],
     {"id": "flows", "time": {"column": "month", "form": "year-month"}, "place": {"column": "station", "sites": [{"id": "A", "name": "Gauge A", "lat": 49.1, "lon": -118.2}]},
      "values": [{"column": "flow", "name": "flow", "units": "m3 s-1"}]},
     {"time_units": "days since 2020-01-01", "time": t, "sites": [{"id": "B", "name": "B"}, {"id": "A", "name": "Gauge A", "lat": 49.1, "lon": -118.2}],
      "arrays": {"flow": arr}, "attrs": {"flow": {"units": "m3 s-1"}}})

# 3. Rain with codes in the value column: T a trace (0, flagged), M a gap with a flag.
rain = ["0", "T", "1.2", "M", "T", "3"]
want, flag, meanings = [], [], []
for v in rain:
    if v == "T":
        want.append(0.0); meanings += [] if "trace" in meanings else ["trace"]; flag.append(meanings.index("trace") + 1)
    elif v == "M":
        want.append(None); meanings += [] if "missing" in meanings else ["missing"]; flag.append(meanings.index("missing") + 1)
    else:
        want.append(float(v)); flag.append(0)
case("rain_codes", [["date", "rain_mm"]] + [[(date(2021, 1, 1) + timedelta(k)).isoformat(), v] for k, v in enumerate(rain)],
     {"id": "rain", "time": {"column": "date", "form": "year-first"},
      "values": [{"column": "rain_mm", "name": "rain", "units": "mm", "statistic": "sum", "texts": {"T": {"as": "flag", "meaning": "trace", "value": 0}, "M": {"as": "flag", "meaning": "missing"}}}]},
     {"time_units": "days since 2021-01-01", "time": list(range(6)), "sites": [{"id": "rain", "name": "rain"}], "arrays": {"rain": want, "rain_flag": flag},
      "flags": {"rain_flag": " ".join(meanings)}, "attrs": {"rain": {"statistic": "sum"}}})

# 4. A code column beside the values (A approved, P provisional, "A e" estimated).
codes = ["A", "P", "A e", "", "P"]
cm = []
for c in codes:
    k = c.replace(" ", "_")
    if c and k not in cm:
        cm.append(k)
case("flow_codes", [["date", "q", "code"]] + [[(date(2022, 6, 1) + timedelta(k)).isoformat(), str(5.0 + k), c] for k, c in enumerate(codes)],
     {"id": "river", "time": {"column": "date", "form": "year-first"}, "values": [{"column": "q", "name": "flow", "units": "m3 s-1", "flag_column": "code"}]},
     {"time_units": "days since 2022-06-01", "time": list(range(5)), "sites": [{"id": "river", "name": "river"}],
      "arrays": {"flow": [5.0 + k for k in range(5)], "flow_flag": [cm.index(c.replace(" ", "_")) + 1 if c else 0 for c in codes]}, "flags": {"flow_flag": " ".join(cm)}})

# 5. Day-first dates, answered; decimal commas, read from the file.
dd = [date(2023, 3, 4), date(2023, 3, 5), date(2023, 3, 25)]
case("day_first_comma", [["Datum", "Pegel"]] + [[x.strftime("%d/%m/%Y"), f"{k},5"] for k, x in enumerate(dd)],
     {"id": "pegel", "time": {"column": "Datum", "form": "day-first"}, "values": [{"column": "Pegel", "name": "level", "units": "m"}]},
     {"time_units": "days since 2023-03-04", "time": [days(dd[0], x) for x in dd], "sites": [{"id": "pegel", "name": "pegel"}], "arrays": {"level": [0.5, 1.5, 2.5]}}, sep=";")

# 6. Times with zones: read as UTC; a time with no zone takes the zone the person gave.
st = ["2026-01-01T06:00-08:00", "2026-01-01T07:00-08:00", "2026-01-01 16:00"]
utc = [datetime(2026, 1, 1, 14, tzinfo=timezone.utc), datetime(2026, 1, 1, 15, tzinfo=timezone.utc), datetime(2026, 1, 2, 0, tzinfo=timezone.utc)]
o = datetime(2026, 1, 1, tzinfo=timezone.utc)
case("zones", [["time", "v"]] + [[s, str(k)] for k, s in enumerate(st)],
     {"id": "hourly", "time": {"column": "time", "form": "year-first", "zone": -480, "stamp": "instant"}, "values": [{"column": "v", "name": "v"}]},
     {"time_units": "days since 2026-01-01", "time": [round((u - o).total_seconds() / 86400, 9) for u in utc], "sites": [{"id": "hourly", "name": "hourly"}], "arrays": {"v": [0.0, 1.0, 2.0]}})

# 7. A missing-value code named by the person: -9999 is a gap.
lv = ["3.1", "-9999", "3.3", "-9999"]
case("missing_code", [["date", "level"]] + [[(date(2024, 5, 1) + timedelta(k)).isoformat(), v] for k, v in enumerate(lv)],
     {"id": "lvl", "time": {"column": "date", "form": "year-first"}, "values": [{"column": "level", "name": "level", "units": "m", "missing": [-9999]}]},
     {"time_units": "days since 2024-05-01", "time": [0, 1, 2, 3], "sites": [{"id": "lvl", "name": "lvl"}], "arrays": {"level": [None if v == "-9999" else float(v) for v in lv]}, "attrs": {"level": {"units": "m"}}})

# 8. "The comma separates thousands", answered: 1,500 is 1500.
case("thousands_answered", [["year", "flow"], ["2024", "1,500"], ["2025", "2,250"], ["2026", "7"]],
     {"id": "flows", "decimal": "point", "time": {"column": "year", "form": "year"}, "values": [{"column": "flow", "name": "flow"}]},
     {"time_units": "days since 2024-01-01", "time": [0, days(date(2024, 1, 1), date(2025, 1, 1)), days(date(2024, 1, 1), date(2026, 1, 1))], "sites": [{"id": "flows", "name": "flows"}], "arrays": {"flow": [1500.0, 2250.0, 7.0]}}, sep=";")

# 9. A code column of numbers (1 good, 2 estimated, 9 missing): each a code, none dropped.
nc = ["1", "2", "", "9", "1"]
ncm = []
for c in nc:
    if c and f"code_{c}" not in ncm:
        ncm.append(f"code_{c}")
case("numeric_codes", [["date", "q", "qc"]] + [[(date(2022, 6, 1) + timedelta(k)).isoformat(), str(5.0 + k), c] for k, c in enumerate(nc)],
     {"id": "river", "time": {"column": "date", "form": "year-first"}, "values": [{"column": "q", "name": "flow", "flag_column": "qc"}]},
     {"time_units": "days since 2022-06-01", "time": list(range(5)), "sites": [{"id": "river", "name": "river"}],
      "arrays": {"flow": [5.0 + k for k in range(5)], "flow_flag": [ncm.index(f"code_{c}") + 1 if c else 0 for c in nc]}, "flags": {"flow_flag": " ".join(ncm)}})

# 10. A model's years, written as a count (0, 1, 2...) and counted from a start the person gives.
yr = [0, 1, 2, 3]
case("years_counted", [["year", "sediment"]] + [[str(y), str(10.0 + y)] for y in yr],
     {"id": "model", "time": {"column": "year", "count": {"unit": "year", "from": 1800}}, "values": [{"column": "sediment", "name": "sediment", "units": "m3"}]},
     {"time_units": "days since 1800-01-01", "time": [days(date(1800, 1, 1), date(1800 + y, 1, 1)) for y in yr], "sites": [{"id": "model", "name": "model"}],
      "arrays": {"sediment": [10.0 + y for y in yr]}, "attrs": {"time": {"counted": "years from 1800: year 0 is 1800-01-01"}}})

# 11. Storms: several rows a model year, combined (a mean, the highest, a count); a gap row; a
# year with only a gap counts 0 readings and has no mean.
storms = [(0, "2.0"), (0, "4.0"), (0, "9.0"), (1, ""), (2, "1.0"), (2, "3.0")]
ys = sorted({y for y, _ in storms})
got = {y: [float(v) for z, v in storms if z == y and v] for y in ys}
case("storms_combined", [["year", "intensity"]] + [[str(y), v] for y, v in storms],
     {"id": "storms", "time": {"column": "year", "count": {"unit": "year", "from": 2000}},
      "values": [{"column": "intensity", "name": "mean_i", "units": "mm h-1", "combine": "mean"},
                 {"column": "intensity", "name": "peak_i", "units": "mm h-1", "combine": "maximum"},
                 {"column": "intensity", "name": "storms", "combine": "count"}]},
     {"time_units": "days since 2000-01-01", "time": [days(date(2000, 1, 1), date(2000 + y, 1, 1)) for y in ys], "sites": [{"id": "storms", "name": "storms"}],
      "arrays": {"mean_i": [sum(got[y]) / len(got[y]) if got[y] else None for y in ys], "peak_i": [max(got[y]) if got[y] else None for y in ys], "storms": [float(len(got[y])) for y in ys]},
      "attrs": {"mean_i": {"statistic": "mean"}, "peak_i": {"statistic": "maximum"}, "storms": {"statistic": "count"}}})

# 12. A zone per row from its own column (USGS tz_cd), across the autumn change: 00:45 PDT is
# 07:45 UTC and 01:00 PST is 09:00 UTC, 75 minutes later, not 15.
zr = [("2026-11-01 00:30", "PDT", "1"), ("2026-11-01 00:45", "PDT", "2"), ("2026-11-01 01:00", "PST", "3"), ("2026-11-01 01:15", "PST", "4")]
off = {"PDT": -420, "PST": -480}
utc = [datetime.fromisoformat(w).replace(tzinfo=timezone(timedelta(minutes=off[z]))).astimezone(timezone.utc) for w, z, _ in zr]
day0 = datetime(utc[0].year, utc[0].month, utc[0].day, tzinfo=timezone.utc)
case("zones_by_column", [["datetime", "tz_cd", "q"]] + [list(r) for r in zr],
     {"id": "gauge", "time": {"column": "datetime", "form": "year-first", "zone_column": "tz_cd", "zones": off}, "values": [{"column": "q", "name": "q"}]},
     {"time_units": f"days since {day0.date().isoformat()}", "time": [(u - day0).total_seconds() / 86400 for u in utc], "sites": [{"id": "gauge", "name": "gauge"}],
      "arrays": {"q": [1.0, 2.0, 3.0, 4.0]}})

# 13. Categories: a quality code column kept as labels, not a number (A approved, P provisional,
# A:e as written; an empty cell is none). Codes in first-seen order.
qc = ["A", "P", "", "A:e", "A", "P"]
qm = []
for c in qc:
    m = {"A": "approved", "P": "provisional"}.get(c, c)
    if c and m not in qm:
        qm.append(m)
case("categories_quality", [["date", "q", "q_cd"]] + [[(date(2025, 3, 1) + timedelta(k)).isoformat(), str(10 + k), c] for k, c in enumerate(qc)],
     {"id": "gauge", "time": {"column": "date", "form": "year-first"}, "values": [{"column": "q", "name": "q"}],
      "categories": [{"column": "q_cd", "name": "quality", "labels": {"A": "approved", "P": "provisional"}}]},
     {"time_units": "days since 2025-03-01", "time": list(range(6)), "sites": [{"id": "gauge", "name": "gauge"}],
      "arrays": {"q": [10.0 + k for k in range(6)], "quality": [qm.index({"A": "approved", "P": "provisional"}.get(c, c)) + 1 if c else 0 for c in qc]},
      "flags": {"quality": " ".join(qm)}})

# 14. Categories at shared times, counted: storms a year, frozen (1) or not (0), as a count of each.
fz = [(0, "0"), (0, "0"), (0, "1"), (1, "0"), (2, "1"), (2, "1")]
fy = sorted({y for y, _ in fz})
case("categories_counted", [["year", "frozen"]] + [[str(y), v] for y, v in fz],
     {"id": "storms", "time": {"column": "year", "count": {"unit": "year", "from": 2000}}, "categories": [{"column": "frozen", "name": "frozen", "combine": "count"}]},
     {"time_units": "days since 2000-01-01", "time": [days(date(2000, 1, 1), date(2000 + y, 1, 1)) for y in fy], "sites": [{"id": "storms", "name": "storms"}],
      "arrays": {"frozen_0": [float(sum(1 for z, v in fz if z == y and v == "0")) for y in fy], "frozen_1": [float(sum(1 for z, v in fz if z == y and v == "1")) for y in fy]},
      "attrs": {"frozen_0": {"statistic": "count"}, "frozen_1": {"statistic": "count"}}})

# A value column whose other texts are gaps (other_texts, 0.4.5): each text not named is a gap,
# a named flag stays a flag, and the variable counts the cells of text kept as gaps.
ice = ["1.5", "Ice", "2", "x", "T", "", "Ice"]
case("texts_as_gaps", [["date", "level"]] + [[(date(2021, 2, 1) + timedelta(k)).isoformat(), v] for k, v in enumerate(ice)],
     {"id": "lake", "time": {"column": "date", "form": "year-first"},
      "values": [{"column": "level", "name": "level", "texts": {"T": {"as": "flag", "meaning": "trace", "value": 0}}, "other_texts": "gap"}]},
     {"time_units": "days since 2021-02-01", "time": list(range(7)), "sites": [{"id": "lake", "name": "lake"}],
      "arrays": {"level": [1.5, None, 2.0, None, 0.0, None, None], "level_flag": [0, 0, 0, 0, 1, 0, 0]}, "flags": {"level_flag": "trace"},
      "attrs": {"level": {"texts_as_gaps": "3"}}})

# Refusals, each in words that say where.
case("text_not_named", [["date", "rain"], ["2021-01-01", "1"], ["2021-01-02", "Ice"], ["2021-01-03", "Ice"]],
     {"id": "r", "time": {"column": "date", "form": "year-first"}, "values": [{"column": "rain", "name": "rain"}]},
     {"error": ["say what each text in \"rain\" is", "\"Ice\" 2 times (first at row 2 (line 3)"]})
case("other_texts_not_gap", [["date", "rain"], ["2021-01-01", "1"], ["2021-01-02", "Ice"]],
     {"id": "r", "time": {"column": "date", "form": "year-first"}, "values": [{"column": "rain", "name": "rain", "other_texts": "flag"}]},
     {"error": ["other_texts is gap, or left out"]})
case("same_time_twice", [["date", "v"], ["2021-01-01", "1"], ["2021-01-01", "2"]],
     {"id": "r", "time": {"column": "date", "form": "year-first"}, "values": [{"column": "v", "name": "v"}]},
     {"error": ["row 1 (line 2)", "row 2 (line 3)", "same time and place", "say how they combine for \"v\""]})
case("zone_not_named", [["datetime", "tz_cd", "q"], ["2026-03-08 01:45", "PST", "1"], ["2026-03-08 03:00", "MDT", "2"]],
     {"id": "r", "time": {"column": "datetime", "form": "year-first", "zone_column": "tz_cd", "zones": {"PST": -480}}, "values": [{"column": "q", "name": "q"}]},
     {"error": ["say what zone \"MDT\" is", "row 2 (line 3), column \"tz_cd\""]})
case("categories_disagree", [["year", "frozen"], ["0", "0"], ["0", "1"]],
     {"id": "r", "time": {"column": "year", "count": {"unit": "year", "from": 2000}}, "categories": [{"column": "frozen", "name": "frozen"}]},
     {"error": ["row 1 (line 2), column \"frozen\" and row 2 (line 3), column \"frozen\"", "different labels (0 and 1)", "count each label"]})
case("counted_not_whole", [["year", "v"], ["0", "1"], ["1.5", "2"]],
     {"id": "r", "time": {"column": "year", "count": {"unit": "year", "from": 1900}}, "values": [{"column": "v", "name": "v"}]},
     {"error": ["row 2 (line 3), column \"year\"", "is not a whole count of years"]})
case("comma_unanswered", [["year", "flow"], ["2024", "1,500"], ["2025", "2,250"]],
     {"id": "r", "time": {"column": "year", "form": "year"}, "values": [{"column": "flow", "name": "flow"}]},
     {"error": ["comma is a decimal mark or separates thousands"]}, sep=";")
case("date_not_in_form", [["date", "v"], ["2021-01-01", "1"], ["01/02/2021", "2"]],
     {"id": "r", "time": {"column": "date", "form": "year-first"}, "values": [{"column": "v", "name": "v"}]},
     {"error": ["row 2 (line 3), column \"date\"", "\"01/02/2021\" is not a date in the form chosen"]})
case("header_only", [["date", "v"]],
     {"id": "r", "time": {"column": "date", "form": "year-first"}, "values": [{"column": "v", "name": "v"}]},
     {"error": ["a header and no rows"]})
case("no_such_column", [["date", "v"], ["2021-01-01", "1"]],
     {"id": "r", "time": {"column": "date", "form": "year-first"}, "values": [{"column": "level", "name": "level"}]},
     {"error": ["no column \"level\"", "it has date, v"]})
case("half_a_place", [["date", "v"], ["2021-01-01", "1"]],
     {"id": "r", "time": {"column": "date", "form": "year-first"}, "place": {"sites": [{"id": "p", "lat": 49.0}]}, "values": [{"column": "v", "name": "v"}]},
     {"error": ["give both lat and lon, or neither"]})
print(f"wrote {len(list(OUT.glob('*.expect.json')))} imports to {OUT}")
