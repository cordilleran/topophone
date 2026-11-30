"""Per-bar loudness of a render against what the score says, to catch coverage heard as loudness. Usage: check_render.py <wav> <score.json>"""
import json, sys
import numpy as np, soundfile as sf
x, sr = sf.read(sys.argv[1]); s = json.load(open(sys.argv[2]))
m = x.mean(1); db = []; vs = []; mr = []
# Reads sg-score/2 (spike) and sg-score/3 (workbench: generic bars, score.build output or bare).
s = s.get("score", s)
v3 = s.get("schema") == "sg-score/3"
for b in s["bars"]:
    a = int(b["t"] * sr); seg = m[a:a + int((b["dur"] if v3 else s["spec"]["bar_seconds"]) * sr)]
    db.append(20 * np.log10(np.sqrt((seg ** 2).mean()) + 1e-9) if seg.size else np.nan); vs.append(b["coverage"] if v3 else b["voices_sounding"])
    r = b["summary"] if v3 else b["median_ratio"]
    mr.append(np.nan if r is None else r)
db, vs, mr = map(np.array, (db, vs, mr)); ok = ~np.isnan(mr)
out = {"wav": sys.argv[1], "peak": round(float(np.abs(x).max()), 3), "nonfinite": int((~np.isfinite(x)).sum()),
       "bar_db_range": round(float(db.max() - db.min()), 1),
       "r_db_voices": round(float(np.corrcoef(db, vs)[0, 1]), 2) if vs.std() > 0 else None,
       "r_db_median_ratio": round(float(np.corrcoef(db[ok], mr[ok])[0, 1]), 2) if ok.sum() > 1 and mr[ok].std() > 0 else None,
       "bars_past_end": int(np.isnan(db).sum())}
out["bar_db_range"] = None if np.isnan(out["bar_db_range"]) else out["bar_db_range"]
print(json.dumps(out))
# A render that is not finite, clips, is silent, or stops before the score ends fails;
# the correlations are read by a person (the log line).
bad = out["nonfinite"] or out["peak"] >= 1.0 or out["peak"] < 1e-4 or out["bars_past_end"]
sys.exit(1 if bad else 0)
