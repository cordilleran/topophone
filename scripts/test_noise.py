"""Noise from any field, in headless Firefox (muted) and with the sg binary:
  python3 -I scripts/test_noise.py <outdir> <sg> [--web <dir>] [--pack superior]
The render checks (scripts/test_noise.js): engine B offline on hand-made scores, for brightness,
place, the joins of a run, gaps, glides and starting mid-run. The studio check: a track that reads
a step field is switched with Plays as to Noise, undone, switched again, and the edit log is
replayed in a fresh page and with `sg replay`. The same studio steps run first on the other choice
that track already has (Notes or Drone), as a check of the check. Exits 1 on any failure.
Stdlib only."""
import argparse, importlib.util, json, subprocess, sys, time
from pathlib import Path

ap = argparse.ArgumentParser()
ap.add_argument("outdir", type=Path); ap.add_argument("sg"); ap.add_argument("--pack", default="superior")
ap.add_argument("--web", type=Path, default=Path(__file__).resolve().parent.parent / "web")
A = ap.parse_args()
OUT, WEB, SG = A.outdir.resolve(), A.web.resolve(), str(Path(A.sg).resolve()); OUT.mkdir(parents=True, exist_ok=True)
CAT = json.loads((WEB / "data/catalogue.json").read_text(encoding="utf-8"))
JS = Path(__file__).with_name("test_noise.js").read_text(encoding="utf-8")

_spec = importlib.util.spec_from_file_location("wd", Path(__file__).with_name("wd.py"))
wd = importlib.util.module_from_spec(_spec); _spec.loader.exec_module(wd)
S = "window.__studio"
HINT = "A band of noise whose loudness follows the field"
H = wd.Harness(WEB, OUT, page="studio.html")
need = H.need


def raw(sid, cmd, p):
    return H.js(sid, f"return {S}.raw({json.dumps(cmd)}, arguments[0])", [p])


def open_pack(sid):
    H.call("POST", f"/session/{sid}/url", {"url": f"{H.base}/studio.html?pack={A.pack}"})
    H.wait(sid, f"{S} && {S}.ready && document.querySelectorAll('.track').length > 0", 60)
    H.js(sid, "window.confirm = () => false; localStorage.setItem('sg.studio.keep', 'no');")


def fresh(sid):
    """A new browser profile: geckodriver holds one session at a time."""
    H.call("DELETE", f"/session/{sid}")
    return H.session(1)


def both(sid, take):
    return raw(sid, "plan.get", {"name": take}), raw(sid, "score.build", {"plan": take})


def show(sid, tid):
    """The track's Sound panel; its Plays as choices as [caption, hint], empty if it has none."""
    H.js(sid, f"{S}.selectTrack(arguments[0]); {S}.dock('sound')", [tid])
    time.sleep(0.2)
    return H.js(sid, f"""const t = {S}.track(arguments[0]), name = (t.name || t.id) + ' plays as';
      const g = [...document.querySelectorAll('#dock [aria-label]')].find((x) => x.getAttribute('aria-label') === name);
      return g ? [...g.querySelectorAll('button')].map((b) => [b.querySelector('.cap').textContent, b.getAttribute('aria-description') || '']) : [];""", [tid])


def pick(sid, tid, caption):
    show(sid, tid)
    r0 = H.js(sid, f"return {S}.state().rev")
    ok = H.js(sid, f"const t = {S}.track(arguments[0]); return {S}.pick((t.name || t.id) + ' plays as', arguments[1])", [tid, caption])
    time.sleep(0.3)
    return ok, H.js(sid, f"return {S}.state().rev") - r0


def canon(text):
    """Keys sorted, numbers as written: the CLI and the page order keys differently."""
    return json.dumps(json.loads(text, parse_float=str, parse_int=str), sort_keys=True, separators=(",", ":"))


def native(name, take, base, render, log):
    e = next(x for x in CAT["entries"] if x["id"] == A.pack)
    batch = {"about": "replay batch written by test_noise.py", "sources": [{"id": s["id"], "path": str(WEB / s["url"])} for s in [e["source"], *(e.get("also") or [])]],
             "commands": [{"id": "render.set", "params": {"render": render}}, {"id": "plan.set", "params": {"name": take, "plan": {**base, "kind": "take/1"}}}]}
    d = OUT / name; d.mkdir(exist_ok=True)
    (d / "batch.json").write_text(json.dumps(batch), encoding="utf-8")
    (d / "log.json").write_text(json.dumps(log), encoding="utf-8")
    r = subprocess.run([SG, "replay", str(d / "batch.json"), str(d / "log.json"), str(d / "out")], capture_output=True, text=True)
    if not need(r.returncode == 0, f"{name}: sg replay ran ({r.stderr.strip()[-400:]})"):
        return None
    return (d / "out/plan.json").read_text(encoding="utf-8"), (d / "out/score.json").read_text(encoding="utf-8")


def switch(sid, tid, to, tag):
    """Plays as `to`: one edit, one undo that returns the bytes, switched back, switched again,
    then the edit log replayed in a fresh page and with the CLI."""
    open_pack(sid)
    take = H.js(sid, f"return {S}.state().take")
    base = json.loads(raw(sid, "plan.get", {"name": take})); render = json.loads(raw(sid, "render.get", {}))
    before = both(sid, take)
    was = H.js(sid, f"return {S}.track(arguments[0]).emitter", [tid])
    back = {"series": "Notes", "hold": "Drone"}[was["type"]]
    field = was.get("field") or was.get("gate")
    choices = show(sid, tid)
    if not need(to in [c[0] for c in choices], f"{tag}: Plays as offers {to} (it offers {[c[0] for c in choices]})"):
        return
    ok, edits = pick(sid, tid, to)
    if not need(ok and edits == 1, f"{tag}: choosing {to} is one edit ({edits})"):
        return
    after = both(sid, take)
    need(after[0] != before[0] and after[1] != before[1], f"{tag}: the take and score change")
    if to == "Noise":
        need(dict(choices)["Noise"] == HINT, f"{tag}: the Noise hint ({dict(choices)['Noise']!r})")
        em = H.js(sid, f"return {S}.track(arguments[0]).emitter", [tid])
        bind = ((em.get("params") or {}).get("level") or {}).get("bind") or {}
        need(em["type"] == "kernel" and em.get("kernel") == "field_noise" and bind.get("field") == field, f"{tag}: the track is a field_noise kernel whose level follows its field {field} ({em})")
        ci = H.js(sid, f"return {S}.score().tracks.findIndex((t) => t.id === arguments[0])", [tid])
        ev = [x for x in H.js(sid, f"return {S}.score().texture") or [] if x.get("track") == ci]
        need(ev and all(len(x["env"]) == 1 and x["env"][0] is not None for x in ev), f"{tag}: the score has one level a sounding step ({len(ev)} events)")
        show(sid, tid)
        titles = H.js(sid, "return [...document.querySelectorAll('#dock h3')].filter((x) => x.offsetParent || x.closest('[data-fold]')).map((x) => x.textContent)")
        need({"Loudness", "Brightness", "Place"} <= set(titles), f"{tag}: the Sound panel has Loudness, Brightness and Place cards ({titles})")
    H.js(sid, f"{S}.undo()"); time.sleep(0.3)
    undone = both(sid, take)
    need(undone[0] == before[0], f"{tag}: one undo returns the take's bytes")
    need(undone[1] == before[1], f"{tag}: one undo returns the score's bytes")
    pick(sid, tid, to)
    ok, edits = pick(sid, tid, back)
    now = H.js(sid, f"return {S}.track(arguments[0]).emitter.type", [tid])
    need(ok and edits == 1 and now == was["type"], f"{tag}: it switches back to {back} in one edit ({edits}, {now})")
    pick(sid, tid, to)
    if to == "Noise":
        # Brightness and place as well, so the replay carries all three.
        em = H.js(sid, f"return {S}.track(arguments[0]).emitter", [tid])
        lv = em["params"]["level"]["bind"]
        ops = [{"op": "replace" if k in em["params"] else "add", "path": f"/tracks/@{tid}/emitter/params/{k}", "value": v}
               for k, v in (("bright", {"fixed": 0.25}), ("pan", {"bind": {**lv, "range": [-0.8, 0.8]}}))]
        H.js(sid, f"{S}.op(arguments[0])", [ops]); time.sleep(0.3)
        ev = H.js(sid, f"return {S}.score().texture") or []
        need(ev and all(x.get("bright") == 0.25 and -0.8 <= x.get("pan", 9) <= 0.8 for x in ev), f"{tag}: brightness and place reach the score ({ev[:2]})")
    want = both(sid, take)
    log = json.loads(raw(sid, "take.export", {"take": take}))
    open_pack(sid)
    try:
        H.js(sid, f"return {S}.replay(arguments[0])", [json.dumps(log)])
        page = both(sid, take)
        need(page[0] == want[0] and page[1] == want[1], f"{tag}: page replay gives the same take and score bytes")
    except RuntimeError as x:
        need(False, f"{tag}: page replay refused: {str(x)[:300]}")
    nb = native(tag, take, base, render, log)
    if nb:
        need(canon(nb[0]) == canon(want[0]) and canon(nb[1]) == canon(want[1]), f"{tag}: sg replay gives the page's take and score (keys sorted)")


def page(sid, tid):
    """What the page shows and offers for a noise track."""
    open_pack(sid)
    if H.js(sid, f"return {S}.track(arguments[0]).emitter.type", [tid]) != "series":
        pick(sid, tid, "Notes")
    before = H.js(sid, f"return {S}.track(arguments[0])", [tid])
    need(before["emitter"]["type"] == "series", "page: the track plays as notes")
    P = f"/tracks/@{tid}"
    chip = "[...document.querySelectorAll('.vchip')].find((b) => b.textContent === 'Noise')"
    mark = "document.querySelector('.track.sel .texmark')?.getAttribute('d') || ''"
    # A drone takes no octave, on the track or in a region: the switch clears both.
    bars = H.js(sid, f"const b = {S}.score().bars; return [b[0].label, b.at(-1).label]")
    ok = H.js(sid, f"return {S}.op(arguments[0])", [[{"op": "replace" if "octave" in before else "add", "path": f"{P}/octave", "value": 1},
         {"op": "replace" if "regions" in before else "add", "path": f"{P}/regions", "value": [{"id": "r1", "from": bars[0], "to": bars[1], "octave": -1}]}]])
    need(ok, f"page: an octave on the track and in a region ({H.js(sid, f'return {S}.log()[0]')})")
    for to in ("Drone", "Notes", "Noise", "Drone"):
        ok, edits = pick(sid, tid, to)
        need(ok and edits == 1, f"page: a track with octaves switches to {to} in one edit ({edits})")
        need(H.js(sid, f"return {S}.track(arguments[0]).emitter.type", [tid]) == {"Drone": "hold", "Notes": "series", "Noise": "kernel"}[to], f"page: it plays as {to}")
    pick(sid, tid, "Noise")
    # The Noise chip selects its track and shows that track's cards.
    other = H.js(sid, f"return {S}.plan().tracks.find((t) => t.id !== arguments[0]).id", [tid])
    H.js(sid, f"{S}.selectTrack(arguments[0]); ({chip}).click()", [other]); time.sleep(0.3)
    titles = H.js(sid, "return [...document.querySelectorAll('#sound h3')].map((x) => x.textContent)")
    need(H.js(sid, f"return {S}.state().sel.track") == tid and "Place" in titles, f"page: the Noise chip opens its own track's cards ({titles})")
    # A step at level 0 draws nothing.
    lv = H.js(sid, f"return {S}.track(arguments[0]).emitter.params.level.bind", [tid])
    lo, hi = lv["domain"]
    H.js(sid, f"{S}.op(arguments[0])", [[{"op": "replace", "path": f"{P}/emitter/params/level/bind", "value": {**lv, "domain": [(lo + hi) / 2, hi], "range": [0, 1]}}]]); time.sleep(0.3)
    ci = H.js(sid, f"return {S}.score().tracks.findIndex((t) => t.id === arguments[0])", [tid])
    lvls = [x["env"][0] for x in H.js(sid, f"return {S}.score().texture") if x["track"] == ci]
    need(0 in lvls and max(lvls) > 0, "page: some steps are at level 0")
    shown = H.js(sid, f"return ({mark}).split('M').length - 1")
    need(shown == sum(x > 0 for x in lvls), f"page: a step at level 0 draws nothing ({shown} of {len(lvls)} drawn)")
    # The lane's height tells a level over 1 from a level of 1.
    H.js(sid, f"{S}.op(arguments[0])", [[{"op": "replace", "path": f"{P}/strip/level", "value": 2}]]); time.sleep(0.3)
    tall = H.js(sid, f"return [...new Set([...({mark}).matchAll(/v([\\d.]+)h/g)].map((m) => Number(m[1])))].sort((a, b) => a - b)")
    apart = len({round(x, 3) for x in lvls if x > 0})
    need(max(tall) <= 44.1 and len(tall) > 0.6 * apart, f"page: the lane keeps {apart} levels apart at fader 2 ({len(tall)} heights)")
    # Every control fixed: the track still says what it is, and what would let it switch.
    H.js(sid, f"{S}.op(arguments[0])", [[{"op": "replace", "path": f"{P}/emitter/params", "value": {"level": {"fixed": 0.5}}}, *([{"op": "remove", "path": f"{P}/layer"}] if before.get("layer") else [])]]); time.sleep(0.3)
    c = dict(show(sid, tid))
    need(set(c) == {"Notes", "Drone", "Noise"} and "follow one first" in c["Notes"], f"page: noise with every control fixed keeps Plays as ({c})")
    hud = H.js(sid, "return document.querySelector('.hudrow.sel .v')?.textContent")
    need(hud and hud.startswith("noise "), f"page: a fixed noise track is not called a rest ({hud!r})")


def offered(sid):
    """Every loaded track that plays a field shows Plays as in its open Instrument card, and each choice
    offered is one the engine takes. Salt Spring's fields are of one voice; Lake Superior has fields of eight."""
    for pack in ("saltspring", "superior"):
        H.call("POST", f"/session/{sid}/url", {"url": f"{H.base}/studio.html?pack={pack}"})
        H.wait(sid, f"{S} && {S}.ready && document.querySelectorAll('.track').length > 0", 60)
        H.js(sid, "window.confirm = () => false; localStorage.setItem('sg.studio.keep', 'no');")
        fields = {f["name"]: f["voices"] for f in json.loads(raw(sid, "take.fields", {"take": H.js(sid, f"return {S}.state().take")}))["fields"]}
        seen = 0
        for tid, name, typ, field in H.js(sid, f"return {S}.plan().tracks.map((t) => [t.id, t.name || t.id, t.emitter.type, t.layer || t.emitter.field || t.emitter.gate || null])"):
            c = show(sid, tid)
            if typ not in ("series", "hold") or not field or H.js(sid, f"return {S}.state().sel.track") != tid:
                continue
            seen += 1
            if not need([x[0] for x in c] == ["Notes", "Drone", "Noise"], f"offered: {pack} {tid} has Plays as ({c})"):
                continue
            at = H.js(sid, """const g = [...document.querySelectorAll('#sound [role=radiogroup]')].find((x) => x.getAttribute('aria-label') === arguments[0] + ' plays as');
              return [g.closest('[data-fold]').querySelector('h3').textContent, g.getBoundingClientRect().height, [...g.querySelectorAll('button')].filter((b) => b.disabled || b.getAttribute('aria-disabled') === 'true').map((b) => b.querySelector('.cap').textContent)]""", [name])
            v = fields[field]
            need(at[0].startswith("Instrument") and at[1] > 0, f"offered: {pack} {tid} shows it in the open Instrument card ({at})")
            need(at[2] == ([] if v is None else ["Drone"] if v == 1 else ["Drone", "Noise"]), f"offered: {pack} {tid}, a field of {v} voices, greys out {at[2]}")
            if v is None or v == 1:
                ok, edits = pick(sid, tid, "Noise")
                need(ok and edits == 1 and H.js(sid, f"return {S}.track(arguments[0]).emitter.type", [tid]) == "kernel", f"offered: {pack} {tid} switches to Noise")
                H.js(sid, f"{S}.undo()"); time.sleep(0.2)
        need(seen >= 2, f"offered: {pack} has tracks to look at ({seen})")


t_start = time.time()
try:
    sid = H.session(1)
    H.call("POST", f"/session/{sid}/url", {"url": f"{H.base}/index.html"})
    sound = H.js(sid, JS, asynch=True)
    H.fails += sound["failures"]; H.res["render"] = sound
    need(sound["checks"] > 0, "the render checks ran")
    open_pack(sid)
    tid = next((t for t in H.js(sid, f"return {S}.plan().tracks.map((t) => t.id)") if ["Noise", HINT] in show(sid, t)), None)
    if need(tid is not None, f"{A.pack}: a track has Plays as"):
        now = H.js(sid, f"return {S}.track(arguments[0]).emitter.type", [tid])
        other = "Drone" if now == "series" else "Notes"
        n = len(H.fails)
        # A browser each: a page keeps its edits as a draft, which the next one would open.
        sid = fresh(sid)
        switch(sid, tid, other, "control")
        H.res["control_ok"] = len(H.fails) == n
        sid = fresh(sid)
        switch(sid, tid, "Noise", "noise")
        sid = fresh(sid)
        page(sid, tid)
        sid = fresh(sid)
        offered(sid)
finally:
    H.close()
H.res["seconds"] = round(time.time() - t_start, 1)
(OUT / "results.json").write_text(json.dumps({"fails": H.fails, **H.res}, indent=1), encoding="utf-8")
print(json.dumps({"checks": H.res.get("render", {}).get("checks"), "control_studio_ok": H.res.get("control_ok"), "seconds": H.res["seconds"], "measured": H.res.get("render", {}).get("measured")}))
for f in H.fails:
    print("FAIL", f)
print(f"{len(H.fails)} failures" if H.fails else "noise: every check passed")
sys.exit(1 if H.fails else 0)
