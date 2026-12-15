"""The awkward tables: invented values, each table written badly on purpose, and the
truth each cell must equal. The truth is built here first and the file written from it, so the
reader in sg-core/src/table.rs is checked against values it did not make.

Truth cells: null is empty, a number is a number, {"text": "..."} is text.
Usage: python3 -I scripts/make_awkward_tables.py   (writes crates/sg-core/tests/tables/)"""
import json
from pathlib import Path

OUT = Path(__file__).resolve().parent.parent / "crates/sg-core/tests/tables"
OUT.mkdir(parents=True, exist_ok=True)
for old in OUT.iterdir():
    old.unlink()
T = lambda s: {"text": s}  # noqa: E731


def case(name, data: bytes, expect):
    (OUT / f"{name}.table").write_bytes(data)
    (OUT / f"{name}.truth.json").write_text(json.dumps(expect, indent=1, ensure_ascii=False) + "\n", encoding="utf-8")


def plain(rows, sep=",", eol="\n"):
    return eol.join(sep.join(r) for r in rows) + eol


# 1. A byte-order mark and Windows line ends.
case("bom_crlf", b"\xef\xbb\xbf" + plain([["date", "level_m"], ["2026-01-01", "3.25"], ["2026-01-02", ""], ["2026-01-03", "-0.5"]], eol="\r\n").encode(),
     {"delimiter": ",", "decimal": "point", "header": ["date", "level_m"],
      "cells": [[T("2026-01-01"), 3.25], [T("2026-01-02"), None], [T("2026-01-03"), -0.5]], "lines": [2, 3, 4],
      "notes": ["byte-order mark"], "questions": [], "date_forms": {"date": ["year-first"]}})

# 2. Quotes: a comma, a line break and a doubled quote inside cells; a quoted number; a quoted empty.
q = 'site,note,flow\n"A, upper","said ""dry""",12.5\nB,"two\nlines","7"\nC,"",""\n'
case("quoted", q.encode(),
     {"delimiter": ",", "decimal": "point", "header": ["site", "note", "flow"],
      "cells": [[T("A, upper"), T('said "dry"'), 12.5], [T("B"), T("two\nlines"), 7.0], [T("C"), None, None]],
      "lines": [2, 3, 5], "notes": [], "questions": []})

# 3. Semicolons with decimal commas and day-first dotted dates: the file says both.
case("semicolon_comma", plain([["Datum", "Pegel"], ["01.12.2026", "2,5"], ["25.12.2026", "-0,75"], ["26.12.2026", "10"]], sep=";").encode(),
     {"delimiter": ";", "decimal": "comma", "header": ["Datum", "Pegel"],
      "cells": [[T("01.12.2026"), 2.5], [T("25.12.2026"), -0.75], [T("26.12.2026"), 10.0]], "lines": [2, 3, 4],
      "notes": ["decimal comma"], "questions": [], "date_forms": {"Datum": ["day-first"]}})

# 4. A comma that could separate thousands: asked, and the cells stay text until answered.
case("comma_ambiguous", plain([["year", "flow", "rain"], ["2024", "1,500", "2.5"], ["2025", "1,250", "3.0"]], sep="\t").encode(),
     {"delimiter": "\t", "decimal": None, "header": ["year", "flow", "rain"],
      "cells": [[2024.0, T("1,500"), T("2.5")], [2025.0, T("1,250"), T("3.0")]], "lines": [2, 3],
      "notes": [], "questions": ["decimal mark, or does it separate thousands"], "date_forms": {"year": ["year"]}})
# 4b. The same file once the person says "point" (the comma separates thousands): 1,500 is 1500
# (a whole group of three only). Before 0.3 these stayed text, so that answer led to a refusal.
(OUT / "comma_ambiguous.point.json").write_text(json.dumps({"decimal": "point", "cells": [[2024.0, 1500.0, 2.5], [2025.0, 1250.0, 3.0]]}) + "\n", encoding="utf-8")

# 4c. Only three digits after every comma and no point anywhere: still asked (1,500 may be 1.5 or 1500).
case("thousands_only", plain([["station", "flow"], ["A", "1,500"], ["B", "2,250"], ["C", "7"]], sep=";").encode(),
     {"delimiter": ";", "decimal": None, "header": ["station", "flow"], "cells": [[T("A"), T("1,500")], [T("B"), T("2,250")], [T("C"), 7.0]],
      "lines": [2, 3, 4], "notes": [], "questions": ["does it separate thousands"]})

# 5. Spaces around numbers are dropped and counted; spaces inside, a typographic minus, words: text.
case("spaces", plain([["id", "v"], ["a", " 12"], ["b", "7 "], ["c", "1 234"], ["d", "−5"], ["e", "NaN"], ["f", "-9999"]]).encode(),
     {"delimiter": ",", "decimal": "point", "header": ["id", "v"],
      "cells": [[T("a"), 12.0], [T("b"), 7.0], [T("c"), T("1 234")], [T("d"), T("−5")], [T("e"), T("NaN")], [T("f"), -9999.0]],
      "lines": [2, 3, 4, 5, 6, 7], "notes": ["2 numbers in \"v\" had spaces"], "questions": []})

# 6. A delimiter at the end of every line.
case("trailing_delimiter", plain([["t", "x", ""], ["2026-01", "1", ""], ["2026-02", "2", ""]]).encode(),
     {"delimiter": ",", "decimal": "point", "header": ["t", "x"], "cells": [[T("2026-01"), 1.0], [T("2026-02"), 2.0]],
      "lines": [2, 3], "notes": ["empty last column was dropped"], "questions": [], "date_forms": {"t": ["year-month"]}})

# 7. Blank lines inside, old Mac line ends, no line end at the close.
case("blank_lines_cr", "a,b\r\r1,2\r\r\r3,4".encode(),
     {"delimiter": ",", "decimal": "point", "header": ["a", "b"], "cells": [[1.0, 2.0], [3.0, 4.0]], "lines": [3, 6],
      "notes": ["3 blank lines were skipped (line 2, 4, 5)"], "questions": []})

# 8. Empty and repeated header names.
case("header_names", plain([["date", "", "flow", "flow"], ["2026-01-01", "1", "2", "3"]]).encode(),
     {"delimiter": ",", "decimal": "point", "header": ["date", "column 2", "flow", "flow (2)"],
      "cells": [[T("2026-01-01"), 1.0, 2.0, 3.0]], "lines": [2], "notes": ["Column 2 has no name", "repeats the name"], "questions": []})

# 9. A tab table whose text holds commas: tab, not comma.
case("tab_with_commas", plain([["place", "note", "v"], ["Grand Forks, BC", "a, b, c", "1"], ["Midway, BC", "d", "2"]], sep="\t").encode(),
     {"delimiter": "\t", "decimal": "point", "header": ["place", "note", "v"],
      "cells": [[T("Grand Forks, BC"), T("a, b, c"), 1.0], [T("Midway, BC"), T("d"), 2.0]], "lines": [2, 3], "notes": [], "questions": []})

# 10. Dates where day and month cannot be told apart: asked. And one where a 25 settles it.
case("dates_ambiguous", plain([["date", "v"], ["03/04/2026", "1"], ["05/06/2026", "2"]]).encode(),
     {"delimiter": ",", "decimal": "point", "header": ["date", "v"], "cells": [[T("03/04/2026"), 1.0], [T("05/06/2026"), 2.0]],
      "lines": [2, 3], "notes": [], "questions": ["could be day first or month first"], "date_forms": {"date": ["day-first", "month-first"]}})
case("dates_settled", plain([["date", "v"], ["03/04/2026", "1"], ["03/25/2026", "2"]]).encode(),
     {"delimiter": ",", "decimal": "point", "header": ["date", "v"], "cells": [[T("03/04/2026"), 1.0], [T("03/25/2026"), 2.0]],
      "lines": [2, 3], "notes": [], "questions": [], "date_forms": {"date": ["month-first"]}})

# 11. Flags and codes beside numbers: the texts are counted, commonest first.
rows = [["date", "rain_mm"]] + [[f"2026-01-{d:02d}", v] for d, v in enumerate(["0", "T", "1.2", "T", "M", "Ice", "T", "3"], 1)]
case("flags", plain(rows).encode(),
     {"delimiter": ",", "decimal": "point", "header": ["date", "rain_mm"],
      "cells": [[T(r[0]), (T(r[1]) if r[1] in ("T", "M", "Ice") else float(r[1]))] for r in rows[1:]], "lines": list(range(2, 10)),
      "notes": [], "questions": [], "common_texts": {"rain_mm": [["T", 3], ["Ice", 1], ["M", 1]]}})

# 12. Times, some with a zone and some without: asked.
case("zones_mixed", plain([["time", "v"], ["2026-01-01T00:00Z", "1"], ["2026-01-01 01:00", "2"]]).encode(),
     {"delimiter": ",", "decimal": "point", "header": ["time", "v"], "cells": [[T("2026-01-01T00:00Z"), 1.0], [T("2026-01-01 01:00"), 2.0]],
      "lines": [2, 3], "notes": [], "questions": ["some times carry a time zone"], "date_forms": {"time": ["year-first"]}})

# 13. UTF-16 with a mark (some spreadsheets save "Unicode text" so).
case("utf16le", b"\xff\xfe" + plain([["place", "v"], ["Château", "1"]], sep="\t").encode("utf-16-le"),
     {"delimiter": "\t", "decimal": "point", "header": ["place", "v"], "cells": [[T("Château"), 1.0]], "lines": [2],
      "notes": ["UTF-16"], "questions": []})

# 14. The silent cases: a missing-value code, a running total, a longitude without its minus, a bearing.
rows = [["date", "level_m", "rain_total_mm", "lon", "wind_dir"]]
level = [3.1, 3.4, -9999, 3.2, 3.0, -9999, 2.9, 3.3, 3.5, 3.1, -9999, 3.2]
total = [0, 1.5, 1.5, 4.0, 4.2, 4.2, 6.0, 9.5, 9.5, 10.0, 12.25, 12.25]
lon = [-118.8] * 7 + [118.8] + [-118.8] * 4
wind = [350, 10, 5, 355, 180, 200, 90, 0, 360, 270, 15, 345]
for d in range(12):
    rows.append([f"2026-02-{d + 1:02d}", str(level[d]), str(total[d]), str(lon[d]), str(wind[d])])
case("silent_cases", plain(rows).encode(),
     {"delimiter": ",", "decimal": "point", "header": rows[0],
      "cells": [[T(r[0])] + [float(x) for x in r[1:]] for r in rows[1:]], "lines": list(range(2, 14)), "notes": [],
      "questions": ["\"level_m\", -9999 appears 3 times, far from the rest", "\"rain_total_mm\" never falls: is it a running total",
                    "1 value is east (positive) while the others are west", "row 8 (line 9)", "Is \"wind_dir\" a compass bearing"]})

# 15. Real-looking tails that are not codes or totals: a flood that repeats, a count that wobbles. Nothing asked.
flow = [5.0, 6.1, 7.4, 8.0, 9.1, 10.2, 12.0, 15.5, 20.1, 25.0, 30.2, 35.0, 40.1, 410.0, 419.1, 421.9, 419.1, 421.9, 430.0, 9.8, 7.7, 6.0, 5.5, 5.2]
reads = [8, 8, 9, 9, 9, 10, 10, 10, 9, 10, 11, 11, 12, 12, 12, 12, 12, 13, 13, 13, 14, 14, 14, 15]
rows = [["date", "q", "readings"]] + [[f"2026-05-{d + 1:02d}", str(flow[d]), str(reads[d])] for d in range(24)]
case("tails_not_codes", plain(rows).encode(),
     {"delimiter": ",", "decimal": "point", "header": rows[0], "cells": [[T(r[0]), float(r[1]), float(r[2])] for r in rows[1:]],
      "lines": list(range(2, 26)), "notes": [], "questions": []})
# 16. A running total that restarts each year: still a running total.
tot = [0, 2, 2, 5, 9, 12, 1, 3, 3, 6, 10, 14]
rows = [["month", "precip_cum_mm"]] + [[f"{2024 + m // 6}-{(m % 6) * 2 + 1:02d}", str(tot[m])] for m in range(12)]
case("total_restarts", plain(rows).encode(),
     {"delimiter": ",", "decimal": "point", "header": rows[0], "cells": [[T(r[0]), float(r[1])] for r in rows[1:]],
      "lines": list(range(2, 14)), "notes": [], "questions": ["never falls except 1 times"], "date_forms": {"month": ["year-month"]}})
# 17. Dates in mixed forms: asked.
rows = [["date", "v"], ["2020-03-01", "1"], ["2020-03-02", "2"], ["03/04/2020", "3"], ["2020-03-05", "4"]]
case("dates_mixed", plain(rows).encode(),
     {"delimiter": ",", "decimal": "point", "header": ["date", "v"], "cells": [[T(r[0]), float(r[1])] for r in rows[1:]],
      "lines": [2, 3, 4, 5], "notes": [], "questions": ["\"date\" looks like dates, but 1 of 4 cells are not in one form"]})

# Refusals: each names where.
# 6. A USGS-style export (invented values): comment lines at the top, tab-separated, and a format
# row under the header (a width and a type per column). Both are skipped and said; line numbers
# still match the file.
usgs = "# invented header\n# --- more\n#\nagency\tdatetime\ttz\tq\tq_cd\n5s\t20d\t6s\t14n\t10s\nX\t2026-11-01 00:45\tPDT\t305\tP\nX\t2026-11-01 01:00\tPST\t300\tA:e\n"
case("usgs_rdb", usgs.encode(),
     {"delimiter": "\t", "decimal": "point", "header": ["agency", "datetime", "tz", "q", "q_cd"],
      "cells": [[T("X"), T("2026-11-01 00:45"), T("PDT"), 305.0, T("P")], [T("X"), T("2026-11-01 01:00"), T("PST"), 300.0, T("A:e")]], "lines": [6, 7],
      "notes": ["3 comment lines at the top", "Line 5 gives each column's width and type"], "questions": [], "date_forms": {"datetime": ["year-first"]}})

case("ragged", plain([["a", "b", "c"], ["1", "2", "3"], ["4", "5"], ["6", "7", "8"]]).encode(),
     {"error": ["row 2 (line 3) has 2 cells; the header has 3", "nothing was read"]})
case("unclosed_quote", 'a,b\n1,"open\n2,3\n'.encode(), {"error": ["opened on line 2 is never closed"]})
case("not_utf8", "a,b\nChâteau,1\n".encode("latin-1"), {"error": ["not UTF-8", "line 2"]})
case("junk_after_quote", 'a,b\n"x"y,1\n'.encode(), {"error": ["follows a closing quote"]})
print(f"wrote {len(list(OUT.glob('*.truth.json')))} tables to {OUT}")
