"""Event-projection gate: every heard event in the workbench's sg-score/3 equals the spike's
sg-score/2 at commit 3fc74d6. Compares notes (t, dur, midi, vel, pan, kind), the drone (t, dur,
midi, level) and textures (t, dur, env) exactly, as multisets, since sg-score/3 sorts notes by
time. Exits 1 on any difference.
  python3 -I scripts/check_events.py <golden v2 score.json> <score.build output json> [...pairs]"""
import json, sys

def v2(s):
    return (sorted((n["t"], n["dur"], n["midi"], n["vel"], n["pan"], n["kind"]) for n in s["notes"]),
            [(d["t"], d["dur"], d["midi"], d["level"]) for d in s["drone"]],
            [(x["t"], x["dur"], tuple(x["env"])) for x in s["texture"]])

def v3(s):
    return (sorted((n["t"], n["dur"], n["midi"], n["vel"], n["pan"], n["kind"]) for n in s["notes"]),
            [(d["t"], d["dur"], d["midi"], d["level"]) for d in s["drone"]],
            [(x["t"], x["dur"], tuple(x["env"])) for x in s["texture"]])

args = sys.argv[1:]
if not args or len(args) % 2:
    sys.exit(__doc__)
bad = 0
for g, n in zip(args[::2], args[1::2]):
    a = v2(json.load(open(g)))
    b3 = json.load(open(n))["score"]
    b = v3(b3)
    t_sorted = all(x["t"] <= y["t"] for x, y in zip(b3["notes"], b3["notes"][1:]))
    same = [x == y for x, y in zip(a, b)]
    print(json.dumps({"golden": g, "new": n, "schema": b3["schema"], "notes": len(b[0]), "notes_equal": same[0], "drone_equal": same[1], "texture_equal": same[2], "notes_time_sorted": t_sorted}))
    bad += (not all(same)) or (not t_sorted)
sys.exit(1 if bad else 0)
