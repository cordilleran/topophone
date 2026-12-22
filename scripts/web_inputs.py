"""The page's inputs from the CLI, for every catalogue entry (build_web.sh runs it).
Each entry's batch file (data/batches/<entry>.json, or named by the entry's "batch" key in
web/data/catalogue.json) is run with the native sg, and each plan's score.build output is
copied to web/data/cli/<entry>__<plan>.json for the page's parity check. A source in
sg-source-json/1 or /2 (the entry's own or one in "also") is copied into web/data/ when the catalogue names it there.
Usage: python3 -I scripts/web_inputs.py <path to sg> (build_web.sh runs it). Scratch goes to $SG_WORK."""
import json, os, shutil, subprocess, sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SG = sys.argv[1]
cat = json.loads((ROOT / "web/data/catalogue.json").read_text(encoding="utf-8"))
out = ROOT / "web/data/cli"
out.mkdir(parents=True, exist_ok=True)
for e in cat["entries"]:
    batch = ROOT / "data/batches" / e.get("batch", f"{e['id']}.json")
    if not batch.exists():
        sys.exit(f"{e['id']}: no batch file {batch.relative_to(ROOT)}")
    b = json.loads(batch.read_text(encoding="utf-8"))
    # The entry's source and each source it names in "also", when in sg-source-json/1 or /2.
    for s_ in [e["source"], *e.get("also", [])]:
        if s_.get("format") in ("sg-source-json/1", "sg-source-json/2"):
            src = next(x for x in b["sources"] if x["id"] == s_["id"])
            frm, to = (batch.parent / src["path"]).resolve(), (ROOT / "web" / s_["url"]).resolve()
            to.parent.mkdir(parents=True, exist_ok=True)
            if frm != to:  # the Rings fields are kept in web/data/rings itself
                shutil.copyfile(frm, to)
    work = Path(os.environ.get("SG_WORK") or "out") / "web_cli" / e["id"]
    shutil.rmtree(work, ignore_errors=True)
    r = subprocess.run([SG, "batch", str(batch), str(work)], capture_output=True, text=True)
    if r.returncode:
        sys.exit(f"{e['id']}: sg batch failed:\n{r.stderr}")
    builds = {c["params"]["plan"]: c["out"] for c in b["commands"] if c["id"] == "score.build"}
    for p in e.get("plans", []):
        if p["name"] not in builds:
            sys.exit(f"{e['id']}: the batch builds no score for plan {p['name']}")
        shutil.copyfile(work / builds[p["name"]], out / f"{e['id']}__{p['name']}.json")
    print(f"{e['id']}: {len(e.get('plans', []))} plan(s) for the parity check")
