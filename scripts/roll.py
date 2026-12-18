"""The roll (the default export): one HTML file that plays a version from disk, with
no wasm and no network. It carries the built score, the samples its note kinds use, the player
(web/engine_b.js with the asset loader swapped for the inlined bytes), the words for every step,
the listening guide, and a chart of the bars' values with a moving cursor (drawn by the roll). The take
document, when the version is a take, rides along as data (provenance; the open roll is P9).
The CSP has no script hashes: inline script and style only, nothing fetched.

Usage (anywhere the native sg runs; ROLL_WORK names a scratch folder):
  python3 -I scripts/roll.py <sg binary> <entry id> <plan name> <out.html>"""
import base64, json, os, re, subprocess, sys, tempfile, time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
WEB = ROOT / "web"

if len(sys.argv) != 5:
    sys.exit(__doc__)
SG, ENTRY, PLAN, OUT = sys.argv[1], sys.argv[2], sys.argv[3], Path(sys.argv[4])
cat = json.loads((WEB / "data/catalogue.json").read_text(encoding="utf-8"))
entry = next((e for e in cat["entries"] if e["id"] == ENTRY), None) or sys.exit(f"no entry {ENTRY}")
pmeta = next((p for p in entry.get("plans", []) if p["name"] == PLAN), None) or sys.exit(f"{ENTRY} has no plan {PLAN}")

# 1. Build the score and every step's words with the native sg, through the entry's own batch.
batch_path = ROOT / "data/batches" / entry.get("batch", f"{ENTRY}.json")
batch = json.loads(batch_path.read_text(encoding="utf-8"))
builds = [c for c in batch["commands"] if c["id"] == "score.build" and c["params"]["plan"] == PLAN]
if not builds:
    sys.exit(f"{batch_path.name} builds no score for {PLAN}")
# The batch's relative paths resolve from its folder, so the extended batch sits beside it briefly.
tmp = batch_path.parent / f".roll-{ENTRY}-{PLAN}.json"
cmds = [c for c in batch["commands"] if c["id"] != "score.describe"]
work = Path(tempfile.mkdtemp(prefix="roll-", dir=os.environ.get("ROLL_WORK") or ("/work" if Path("/work").is_dir() else None)))
try:
    # The bar count comes from the batch's own build first.
    tmp.write_text(json.dumps({**batch, "commands": cmds}), encoding="utf-8")
    r = subprocess.run([SG, "batch", str(tmp), str(work / "a")], capture_output=True, text=True)
    if r.returncode:
        sys.exit(r.stderr)
    built = json.loads((work / "a" / builds[0]["out"]).read_text(encoding="utf-8"))
    score = built["score"]
    nb = len(score["bars"])
    desc = [{"id": "score.describe", "params": {"plan": PLAN, "bar": i}, "out": f"d{i}.json"} for i in range(nb)]
    tmp.write_text(json.dumps({**batch, "commands": cmds + desc}), encoding="utf-8")
    r = subprocess.run([SG, "batch", str(tmp), str(work / "b")], capture_output=True, text=True)
    if r.returncode:
        sys.exit(r.stderr)
    words = [json.loads((work / "b" / f"d{i}.json").read_text(encoding="utf-8")) for i in range(nb)]
finally:
    tmp.unlink(missing_ok=True)
legend = words[0].get("legend_lines", [])


def source_links(take, e):
    """What the version reads, as data/source_links.json lists it; a source it does not list is said."""
    known = json.loads((WEB / "data/source_links.json").read_text(encoding="utf-8"))["sources"]
    ids = list(dict.fromkeys(s["source"] for s in take["shapers"])) if take else [e["source"]["id"]]
    return [{"id": i, "parts": known.get(i, [])} for i in ids]


take_doc = None
if pmeta["kind"] == "take/1" and pmeta.get("url"):
    take_doc = json.loads((WEB / pmeta["url"]).read_text(encoding="utf-8"))

# 2. The samples the score's note kinds use (and the drone's, and the hall), inlined.
render = json.loads((WEB / "data/render.json").read_text(encoding="utf-8"))
man = json.loads((WEB / "samples/manifest.json").read_text(encoding="utf-8"))
# An empty list is left out of a score: read each as [].
for k in ("notes", "drone", "texture", "hits", "voices", "bars"):
    score[k] = score.get(k) or []
kinds = {n["kind"] for n in score["notes"]} | ({"drone"} if score["drone"] else set())
b64 = lambda p: base64.b64encode((WEB / p).read_bytes()).decode()
# Only the samples this score reaches: of each kind, those nearest to some note it plays.
pitches = lambda k: {n["midi"] for n in score["notes"] if n["kind"] == k} | ({d["midi"] for d in score["drone"]} if k == "drone" else set())
used = lambda k: {min(man[k], key=lambda z: abs(z["midi"] - p))["url"] for p in pitches(k)}
struck = sorted({h["drum"] for h in score["hits"] if h.get("kit")} & set(man.get("kit", {})))
assets = {"zones": {k: [{"midi": z["midi"], **({"loop": z["loop"]} if "loop" in z else {}), **({"fixed": True} if z.get("fixed") else {}), "b64": b64(z["url"])} for z in man[k] if z["url"] in used(k)]
                    for k in sorted(kinds) if isinstance(man.get(k), list)},
          **({"kit": {d: [{**{k: v for k, v in l.items() if k != "urls"}, "b64": [b64(u) for u in l["urls"]]} for l in man["kit"][d]] for d in struck}} if struck else {}),
          "ir": b64(man["ir"]["url"])}

# 3. The player: engine_b.js as a plain script, its loader reading the inlined bytes.
eng = (WEB / "engine_b.js").read_text(encoding="utf-8")
# The synth deck (web/synth.js) goes in where engine_b.js imports it.
IMP = 'import { DECK, Deck, Kit } from "./synth.js";'
if eng.count(IMP) != 1:
    sys.exit("engine_b.js: expected one import of the synth deck")
eng = eng.replace(IMP, (WEB / "synth.js").read_text(encoding="utf-8") + "\n" + (WEB / "line_chart.js").read_text(encoding="utf-8") + "\n" + (WEB / "voices.js").read_text(encoding="utf-8"))
# The loop queue (web/loop_queue.js, pure) goes in where engine_b.js imports it.
IMQ = 'import { pick, schedule } from "./loop_queue.js";'
if eng.count(IMQ) != 1:
    sys.exit("engine_b.js: expected one import of the loop queue")
eng = eng.replace(IMQ, (WEB / "loop_queue.js").read_text(encoding="utf-8"))
# The whole-mix stage (web/mix.js) goes in where engine_b.js imports it.
IMM = 'import { ceiling, dropShort, lineAt, lineGlide, lineTo, mixLine, mixStage, mixWhole, openMix, resonanceQ, spaceFrom, spaceGlide, spaceLine, spaceTo, stageRest } from "./mix.js";'
if eng.count(IMM) != 1:
    sys.exit("engine_b.js: expected one import of the mix stage")
eng = eng.replace(IMM, (WEB / "mix.js").read_text(encoding="utf-8"))
start = eng.index("export async function loadAssets")
end = eng.index("// Re-decodes into another context")
eng = eng[:start] + """async function loadAssets(ctx) {
  const bytes = (s) => Uint8Array.from(atob(s), (c) => c.charCodeAt(0)).buffer;
  const A = JSON.parse(document.getElementById("assets").textContent);
  const zones = {};
  // At most four decodes at once, as in the studio (Firefox on Android refuses good files when many decode together).
  let busy = 0; const queue = [];
  const dec = async (s) => {
    if (busy >= 4) await new Promise((go) => queue.push(go));
    busy++;
    try { return await ctx.decodeAudioData(bytes(s)); } finally { busy--; queue.shift()?.(); }
  };
  for (const [k, zs] of Object.entries(A.zones)) zones[k] = await Promise.all(zs.map(async (z) => ({ midi: z.midi, loop: z.loop, fixed: z.fixed, buf: await dec(z.b64) })));
  if (A.kit) zones.kit = Object.fromEntries(await Promise.all(Object.entries(A.kit).map(async ([d, ls]) => [d, await Promise.all(ls.map(async (l) => ({ ...l, b64: null, bufs: await Promise.all(l.b64.map((x) => dec(x))) })))])));
  return { zones, ir: await dec(A.ir) };
}
""" + eng[end:]
eng = re.sub(r"^export ", "", eng, flags=re.M)
if re.search(r"\b(import|fetch)\b", eng):
    sys.exit("engine_b.js fetches or imports something; the roll cannot carry it")

# 4. The file: web/roll_template.html, its markers filled once each in a single pass (the
# studio's export fills the same template, web/roll.js). The chart is drawn by the roll itself.
# Every < and > in the JSON is escaped, so no take text can open a script-data comment.
safe_json = lambda v: json.dumps(v, separators=(",", ":")).replace("<", "\\u003c").replace(">", "\\u003e")
step_words = [w["words"] for w in words]
made = time.strftime("%Y-%m-%d")
meta = {"title": entry["title"], "lede": entry.get("lede", ""), "version": pmeta["label"], "credits": entry.get("credits", ""), "legend": legend,
        "sources": source_links(take_doc, entry), "code": json.loads((WEB / "data/source_links.json").read_text(encoding="utf-8"))["code"],
        "made": f"Made {made} with Topophone {score.get('engine_version', '')}, plan {PLAN} ({pmeta['kind']}), score {score.get('schema')}."}
fill = {"SCORE": safe_json(score), "WORDS": safe_json(step_words), "RENDER": safe_json(render), "ASSETS": safe_json(assets),
        "TAKE": safe_json(take_doc), "META": safe_json(meta), "ENGINE": eng}
tpl = (WEB / "roll_template.html").read_text(encoding="utf-8")
marks = re.findall(r"@@([A-Z]+)@@", tpl)
if sorted(marks) != sorted(fill):
    sys.exit(f"roll_template.html markers {marks} do not match {sorted(fill)}")
page = re.sub(r"@@([A-Z]+)@@", lambda m: fill[m.group(1)], tpl)
n = len(score["bars"])
OUT.write_text(page, encoding="utf-8")
print(json.dumps({"roll": str(OUT), "bytes": OUT.stat().st_size, "bars": n, "notes": len(score["notes"]),
                  "kinds": sorted(kinds), "inlined_zones": sorted(assets["zones"]), "words": len(step_words)}))
