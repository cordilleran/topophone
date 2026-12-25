"""Says whether the studio will open a pack (sg-pack/1) and play each of its takes, by running the engine itself:
every source is added and every take is set as a plan and its score built through `sg batch`, as the studio's
Open your data does through the same Session. Also says, for each source, any variable with no values at all or
whose values stop more than a year before its time axis ends (a column a service returned empty reads as silence).
  python3 -I scripts/check_pack.py <pack.sgpack.json> [--sg <sg binary>] [--json]
Exits 1 if the studio would refuse the pack or a take. Stdlib only.
Why (Salt Spring, 12-19): a pack checked only with web/pack.js readPack opened in no version of the studio; its
sources and takes failed in the engine one error at a time (statistic words, empty addresses, plain-number pans)."""
import argparse
import json
import math
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
ap = argparse.ArgumentParser()
ap.add_argument("pack", type=Path)
ap.add_argument("--sg", type=Path, default=ROOT / "target/release/sg")
ap.add_argument("--json", action="store_true")
A = ap.parse_args()
if not A.sg.exists():
    sys.exit(f"no sg binary at {A.sg}: cargo build --release -p sg-cli, or pass --sg")

MAX_TAKES = 32          # web/pack.js
pack = json.loads(A.pack.read_text(encoding="utf-8"))
report = {"pack": str(A.pack), "ok": True, "problems": [], "sources": [], "takes": []}


def problem(where, what):
    report["ok"] = False
    report["problems"].append(f"{where}: {what}")


if pack.get("schema") != "sg-pack/1":
    problem("pack", f"schema is {pack.get('schema')!r}, not sg-pack/1")
srcs, takes = pack.get("sources", []), pack.get("takes", [])
if len(takes) > MAX_TAKES:
    problem("pack", f"{len(takes)} takes; a pack holds at most {MAX_TAKES}")


def last_line(r):
    """The engine's refusal: its last line, or the exit code when it printed nothing."""
    return ((r.stderr or r.stdout).strip().splitlines() or [f"sg exited {r.returncode} and said nothing"])[-1][:400]


def coverage(doc):
    """Variables with no values, or whose last value is over a year before the axis ends."""
    notes = []
    arr, t = doc.get("arrays", {}), doc.get("arrays", {}).get("time") or []
    t_end = max((x for x in t if isinstance(x, (int, float))), default=None)
    units = doc.get("descriptor", {}).get("variables", {}).get("time", {}).get("units", "")
    per_year = 365.25 if units.startswith("days") else 8766 if units.startswith("hours") else None
    n_t = len(t)
    variables = doc.get("descriptor", {}).get("variables", {})
    for name, vals in arr.items():
        if name == "time" or not isinstance(vals, list) or not n_t:
            continue
        # Only an array whose last dimension is time splits into one column a site.
        timed = (variables.get(name, {}).get("dims", ["time"]) or [None])[-1] == "time"
        sites = max(1, len(vals) // n_t) if timed else 1
        for s in range(sites):
            col = vals[s * n_t:(s + 1) * n_t] if timed else vals
            ok = [i for i, v in enumerate(col) if isinstance(v, (int, float)) and math.isfinite(v)]
            where = f"{name}" + (f" (site {s + 1})" if sites > 1 else "")
            if not ok:
                notes.append(f"{where} has no values at all")
            elif timed and per_year and t_end is not None and isinstance(t[ok[-1]], (int, float)) and t_end - t[ok[-1]] > per_year:
                notes.append(f"{where} stops {round((t_end - t[ok[-1]]) / per_year, 1)} years before the axis ends")
    return notes


with tempfile.TemporaryDirectory() as d:
    d = Path(d)
    batch = {"sources": [], "commands": []}
    for k, s in enumerate(srcs):
        doc = s.get("source", {})
        sid = doc.get("descriptor", {}).get("id", f"source_{k}")
        f = d / f"s{k:02d}.json"
        f.write_text(json.dumps(doc), encoding="utf-8")
        batch["sources"].append({"id": sid, "path": f.name})
        report["sources"].append({"name": s.get("name"), "id": sid, "notes": coverage(doc)})
    # each source alone first, so a refusal names its file (the batch stops at the first)
    for k, src in enumerate(batch["sources"]):
        one = d / f"one{k:02d}.json"
        one.write_text(json.dumps({"sources": [src], "commands": []}), encoding="utf-8")
        r = subprocess.run([str(A.sg), "batch", str(one), str(d / f"o_one{k}")], capture_output=True, text=True)
        if r.returncode:
            problem(f"source {srcs[k].get('name')}", last_line(r))
    for k, tk in enumerate(takes):
        label = tk.get("label") or tk.get("take", {}).get("title") or f"take {k + 1}"
        bf = d / f"take{k:02d}.json"
        bf.write_text(json.dumps({"sources": batch["sources"], "commands": [
            {"id": "plan.set", "params": {"name": "t", "plan": {**tk.get("take", {}), "kind": "take/1"}}, "out": "plan.json"},
            {"id": "score.build", "params": {"plan": "t"}, "out": "score.json"}]}), encoding="utf-8")
        o = d / f"o_take{k}"
        r = subprocess.run([str(A.sg), "batch", str(bf), str(o)], capture_output=True, text=True)
        entry = {"label": label, "ok": r.returncode == 0}
        if r.returncode:
            entry["error"] = last_line(r)
            problem(f"take {label!r}", entry["error"])
        else:
            sc = json.loads((o / "score.json").read_text(encoding="utf-8")).get("score", {})
            entry["events"] = len(sc.get("notes") or []) + len(sc.get("drone") or [])
            if not entry["events"]:
                entry["note"] = "its score has no events: it would play silence"
        report["takes"].append(entry)

if A.json:
    print(json.dumps(report, indent=1))
else:
    print(f"{A.pack.name}: {len(srcs)} sources, {len(takes)} takes. " + ("The studio will open it." if report["ok"] else "The studio would refuse:"))
    for p in report["problems"]:
        print("  -", p)
    for s in report["sources"]:
        for n in s["notes"]:
            print(f"  note, {s['name']}: {n}")
    for t in report["takes"]:
        if t["ok"]:
            print(f"  take {t['label']!r}: plays, {t.get('events')} notes and drones" + (f" ({t['note']})" if t.get("note") else ""))
sys.exit(0 if report["ok"] else 1)
