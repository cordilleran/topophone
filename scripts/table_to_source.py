"""Plain CSV tables to one sg-source-json/2 source, by a settings file. Nothing is inferred: the settings name the time
column, the value columns, the codes and the place. A date with no row, or an empty cell, is null.
A cell that is neither a number nor empty stops the run, with its row and column.

Settings: {"id", "about", "tables": [{"csv", "date", "site": {"id", "name", "lat", "lon"} (lat and lon may be left out),
  "variables": [{"name", "column", "units", "attributes": {}, "code_column": optional}]}]}
Every table is daily, one row a date, dates increasing (YYYY-MM-DD). Each code column becomes <name>_flag, with the codes
in the order they first appear; a code is kept as it was written (spaces as underscores), never merged with another.
Usage: python3 -I scripts/table_to_source.py <settings.json> <out.json>"""
import csv, json, math, sys
from datetime import date, timedelta
from pathlib import Path

if len(sys.argv) != 3:
    sys.exit(__doc__)
here = Path(sys.argv[1]).resolve().parent
conf = json.loads(Path(sys.argv[1]).read_text())


def cell(x, where):
    if x == "":
        return None
    try:
        v = float(x)
    except ValueError:
        sys.exit(f"{where}: {x!r} is not a number")
    if not math.isfinite(v) or x.strip() != x:
        sys.exit(f"{where}: {x!r} is not a plain number")
    return v


sites, rows, meta = [], [], {}
for t in conf["tables"]:
    sites.append(t["site"])
    got, prev = {}, None
    with open(here / t["csv"], newline="", encoding="utf-8") as f:
        r = csv.DictReader(f)
        need = {t["date"], *(v["column"] for v in t["variables"]), *(v["code_column"] for v in t["variables"] if v.get("code_column"))}
        if missing := need - set(r.fieldnames or []):
            sys.exit(f"{t['csv']}: no column {sorted(missing)}")
        for n, row in enumerate(r, start=2):
            d = row[t["date"]]
            if len(d) != 10 or date.fromisoformat(d).isoformat() != d or (prev and d <= prev):
                sys.exit(f"{t['csv']} row {n}: date {d!r} is not YYYY-MM-DD, after the one before it")
            prev, one = d, {}
            for v in t["variables"]:
                one[v["name"]] = cell(row[v["column"]], f"{t['csv']} row {n}, {v['column']}")
                m = meta.setdefault(v["name"], {"units": v["units"], "attributes": dict(v.get("attributes", {})), "codes": []})
                if (m["units"], m["attributes"]) != (v["units"], dict(v.get("attributes", {}))):
                    sys.exit(f"{v['name']}: two tables give it different units or attributes")
                if c := v.get("code_column"):
                    code = row[c].strip().replace(" ", "_")
                    if code and code not in m["codes"]:
                        m["codes"].append(code)
                    one[v["name"] + "_flag"] = m["codes"].index(code) + 1 if code else 0
                    m["coded"] = True
            got[d] = one
    rows.append(got)
if len({s["id"] for s in sites}) != len(sites):
    sys.exit("two tables name the same place")
first, last = min(min(r) for r in rows), max(max(r) for r in rows)
n = (date.fromisoformat(last) - date.fromisoformat(first)).days + 1
days = [(date.fromisoformat(first) + timedelta(days=k)).isoformat() for k in range(n)]
variables = {"time": {"dims": ["time"], "dtype": "f64", "units": f"days since {first}", "attributes": {"calendar": "standard"}}}
arrays = {"time": list(range(n))}
for name, m in meta.items():
    variables[name] = {"dims": ["site", "time"], "dtype": "f64", "units": m["units"], "attributes": m["attributes"]}
    arrays[name] = [r.get(d, {}).get(name) for r in rows for d in days]
    if m.get("coded"):
        variables[name + "_flag"] = {"dims": ["site", "time"], "dtype": "f32", "units": "1", "attributes": {
            "flag_values": " ".join(str(i + 1) for i in range(len(m["codes"]))), "flag_meanings": " ".join(m["codes"])}}
        arrays[name + "_flag"] = [r.get(d, {}).get(name + "_flag", 0) for r in rows for d in days]
Path(sys.argv[2]).write_text(json.dumps({"schema": "sg-source-json/2", "about": conf["about"], "descriptor": {
    "id": conf["id"], "kind": "sg-source-json", "dims": {"site": len(sites), "time": n}, "variables": variables,
    "site_dim": "site", "sites": sites}, "arrays": arrays}, separators=(",", ":"), allow_nan=False))
for k, v in variables.items():
    a = arrays[k]
    print(k, v["units"], len(a), "null", sum(x is None for x in a), v["attributes"].get("flag_meanings", ""))
