#!/usr/bin/env python3
"""Scores every take under data/ (and any folder of saved takes given) and compares them with a reference.

  python3 -I scripts/golden_takes.py SG OUTDIR [--takes DIR ...] [--ref REFDIR]

Without --ref it writes OUTDIR/<take>.score.json and stops: that folder is the reference.
With --ref it compares each score with the reference's, byte for byte once `engine_version`
is masked, and exits non-zero on any difference. A take the engine refuses is listed, and is
a failure only when the reference scored it.

Used while the take format changes (sg-take/3 to sg-take/4): a 0.3 take must give the same score.
"""
import json
import pathlib
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent


def sources():
    seen = {}
    for b in sorted((ROOT / "data/batches").glob("*.json")):
        for s in json.loads(b.read_text(encoding="utf-8")).get("sources", []):
            if s["id"] in seen:
                continue
            s = dict(s)
            s["path"] = str((b.parent / s["path"]).resolve())
            if "sites" in s:
                s["sites"] = str((b.parent / s["sites"]).resolve())
            seen[s["id"]] = s
    return list(seen.values())


def takes(extra):
    out = {}
    for f in sorted((ROOT / "data").glob("take_*.json")):
        out[f.stem] = f
    for d in extra:
        for f in sorted(pathlib.Path(d).glob("*.json")):
            doc = json.loads(f.read_text(encoding="utf-8"))
            if str(doc.get("schema", "")).startswith("sg-take/"):
                key = "saved_" + "".join(c if c.isalnum() else "_" for c in f.stem)[:56]
                if key in out:  # two files would score as one: the gate would skip a take in silence
                    sys.exit(f"golden_takes: {f} and {out[key]} take the same name {key}; rename one")
                out[key] = f
    return out


def masked(p):
    d = json.loads(p.read_text(encoding="utf-8"))

    def strip(v):
        if isinstance(v, dict):
            return {k: strip(x) for k, x in v.items() if k != "engine_version"}
        if isinstance(v, list):
            return [strip(x) for x in v]
        return v

    return json.dumps(strip(d), sort_keys=True, separators=(",", ":"))


def main(a):
    if len(a) < 2 or a[0] in ("-h", "--help"):
        sys.exit(__doc__)
    sg, out = a[0], pathlib.Path(a[1])
    extra, ref = [], None
    i = 2
    while i < len(a):
        if i + 1 >= len(a):
            sys.exit(f"golden_takes: {a[i]} needs a value")
        if a[i] == "--takes":
            extra.append(a[i + 1])
        elif a[i] == "--ref":
            ref = pathlib.Path(a[i + 1])
        else:
            sys.exit(f"unknown argument {a[i]}")
        i += 2
    out.mkdir(parents=True, exist_ok=True)
    srcs = sources()
    refused, scored = [], []
    for name, f in takes(extra).items():
        batch = {
            "about": "golden_takes.py: one take scored",
            "sources": srcs,
            "commands": [
                {"id": "plan.set", "params": {"name": name, "plan": {"$file": str(f), "$merge": {"kind": "take/1"}}}},
                {"id": "score.build", "params": {"plan": name}, "out": f"{name}.score.json"},
            ],
        }
        bf = out / f".{name}.batch.json"
        bf.write_text(json.dumps(batch), encoding="utf-8")
        run = out / f".{name}"
        r = subprocess.run([sg, "batch", str(bf), str(run)], capture_output=True, text=True)
        if r.returncode != 0 or not (run / f"{name}.score.json").exists():
            refused.append((name, (r.stderr or r.stdout).strip().splitlines()[-1:] or ["?"]))
            continue
        (out / f"{name}.score.json").write_bytes((run / f"{name}.score.json").read_bytes())
        scored.append(name)
    fails = 0
    for name, why in refused:
        was = ref is not None and (ref / f"{name}.score.json").exists()
        fails += was
        print(f"{'FAIL' if was else 'note'} refused {name}: {why[0][:200]}")
    if ref is not None:
        # Every reference must be scored again: a take that went missing is a failure, not a pass.
        for r in sorted(ref.glob("*.score.json")):
            name = r.name[: -len(".score.json")]
            if name not in scored and name not in {n for n, _ in refused}:
                fails += 1
                print(f"FAIL missing {name}: in the reference, not scored this run")
        for name in scored:
            r = ref / f"{name}.score.json"
            if not r.exists():
                print(f"note new {name} (no reference)")
                continue
            if masked(r) != masked(out / f"{name}.score.json"):
                fails += 1
                print(f"FAIL differs {name}")
    print(f"golden takes: {len(scored)} scored, {len(refused)} refused, {fails} failures" + ("" if ref else " (reference written)"))
    return 1 if fails else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
