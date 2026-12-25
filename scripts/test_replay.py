"""The edit log's replay proof (0.5 slice 0), in headless Firefox and with the sg binary:
  python3 -I scripts/test_replay.py <outdir> <sg> [--packs a,b] [--no-long] [--web <dir>]
For each pack with a take, it makes edits through the studio's own controls, one edit family after
another (a level, a voice, a field, a transform, a layer added, duplicated and removed, a track
moved, the key, a chord split, a chord loop by a field (its chords typed and its guard), a region, drums, a drone bed, a fade, brightness, the pace, an
opening, a loop card, the loop moved and on, a source woven in), then an agent's edit, a person's edit and the agent's
undo, as the live link relays them. It exports the edit log (take.export) and replays it in a
fresh page (wasm) and with `sg replay` (native). The take and score bytes after each replay must
equal the recording page's. It prints the family-by-pack table it covered, so a family no pack
has is seen. Planted faults: the log with every `by` set to person, and a take set round take.op
in the middle of recording, must each fail. --no-long skips the invented 48-year take, on which it
times 500 edits and the log's export, save and replay, for the log cap. Exits 1 on any failure.
Stdlib only."""
import argparse, importlib.util, json, subprocess, sys, time
from pathlib import Path

ap = argparse.ArgumentParser()
ap.add_argument("outdir", type=Path); ap.add_argument("sg"); ap.add_argument("--packs"); ap.add_argument("--no-long", action="store_true")
ap.add_argument("--web", type=Path, default=Path(__file__).resolve().parent.parent / "web")
A = ap.parse_args()
OUT, WEB = A.outdir.resolve(), A.web.resolve(); OUT.mkdir(parents=True, exist_ok=True)
CAT = json.loads((WEB / "data/catalogue.json").read_text(encoding="utf-8"))
IDX = json.loads((WEB / "data/sources_index.json").read_text(encoding="utf-8"))
TAKES = [x["id"] for x in CAT["entries"] if any(p["kind"] == "take/1" for p in x.get("plans", []))]
PACKS = A.packs.split(",") if A.packs else TAKES

_spec = importlib.util.spec_from_file_location("page_shared", Path(__file__).with_name("page_shared.py"))
shared = importlib.util.module_from_spec(_spec); _spec.loader.exec_module(shared)
# The edit families, their order and the invented 48-year source: shared with test_edits_panel.py.
wd, FAMILIES, ORDER, LONG = shared.wd, shared.FAMILIES, shared.ORDER, shared.LONG
H = wd.Harness(WEB, OUT, page="studio.html")
call, js, wait = H.call, H.js, H.wait
fails, cover, res = [], {}, {}


def need(ok, what):
    if not ok:
        fails.append(what); print("FAIL", what, file=sys.stderr)
    return ok


S = "window.__studio"
def raw(sid, cmd, p):
    return js(sid, f"return {S}.raw({json.dumps(cmd)}, arguments[0])", [p])


def run_family(sid, name, ctx):
    return js(sid, f"""const done = arguments[arguments.length - 1];
      window.__fam[{json.dumps(name)}](arguments[0]).then((x) => done([x, arguments[0]]), (e) => done(['error: ' + e.message, arguments[0]]));""", [ctx], asynch=True)


def open_pack(sid, pack):
    call("POST", f"/session/{sid}/url", {"url": f"{H.base}/studio.html?pack={pack}"})
    ok = wait(sid, f"{S} && {S}.ready && document.querySelectorAll('.track').length > 0", 120)
    js(sid, "window.confirm = () => false; localStorage.setItem('sg.studio.keep', 'no');")
    js(sid, FAMILIES)
    return ok


def batch_for(pack, take, base, render, staged, own=None):
    """A batch that loads what the page loaded and sets the take as the page opened it."""
    e = next((x for x in CAT["entries"] if x["id"] == pack), None)
    srcs = [] if e is None else [e["source"], *(e.get("also") or [])]
    srcs += [s["page"] for s in IDX["sources"] if s["id"] in staged]
    out = []
    for s in srcs:
        b = {"id": s["id"], "path": str(WEB / s["url"])}
        if s.get("format") == "netcdf":
            b["variables"] = [s.get("time", "time"), s["variable"]]
            b["sites"] = str(WEB / s["url"].replace(".nc", "_stations.json"))
        out.append(b)
    if own:
        out = [{"id": own["id"], "path": str(own["path"])}]
    return {"about": f"replay batch for {pack}, written by test_replay.py", "sources": out,
            "commands": [{"id": "render.set", "params": {"render": render}},
                         {"id": "plan.set", "params": {"name": take, "plan": {**base, "kind": "take/1"}}}]}


def native(name, batch, log):
    d = OUT / name; d.mkdir(exist_ok=True)
    (d / "batch.json").write_text(json.dumps(batch), encoding="utf-8")
    (d / "log.json").write_text(json.dumps(log), encoding="utf-8")
    r = subprocess.run([A.sg, "replay", str(d / "batch.json"), str(d / "log.json"), str(d / "out")], capture_output=True, text=True)
    if r.returncode:
        return None, r.stderr.strip()[-400:]
    return ((d / "out/plan.json").read_text(encoding="utf-8"), (d / "out/score.json").read_text(encoding="utf-8")), None


def canon(text):
    """JSON text with every object's keys sorted, numbers as written. The CLI keeps keys in
    insertion order (terrio turns on serde_json's preserve_order natively) and the page sorts
    them, so page and CLI are compared on this; page against page stays byte for byte."""
    return json.dumps(json.loads(text, parse_float=str, parse_int=str), sort_keys=True, separators=(",", ":"))


def bytes_of(sid, take):
    return raw(sid, "plan.get", {"name": take}), raw(sid, "score.build", {"plan": take})


def long_take(sid):
    """The invented 48-year take: Steps by week (2,505 steps), two layers, then 500 edits. Times
    the log's read, the project's save, the export and the replay, for the log's cap."""
    call("POST", f"/session/{sid}/url", {"url": f"{H.base}/studio.html?pack={PACKS[0]}"}); wait(sid, f"{S} && {S}.ready", 120); js(sid, FAMILIES)
    r = js(sid, LONG, ["open", True], asynch=True)
    if not need(r and r.get("ok"), f"long: the 48-year source opens ({r and (r.get('log') or r.get('error'))})"):
        return
    take = r["take"]; base = json.loads(raw(sid, "plan.get", {"name": take})); render = json.loads(raw(sid, "render.get", {}))
    # The page names an opened file's source by its text's hash; the CLI reads the id in the file.
    doc = json.loads(r["text"]); doc["descriptor"]["id"] = base["shapers"][0]["source"]
    src = OUT / "long_source.json"; src.write_text(json.dumps(doc), encoding="utf-8")
    t0 = js(sid, f"return {S}.state().rev")
    note, _ = run_family(sid, "steps", {"own": ["1977-01-01", "2024-12-31"]})
    got = js(sid, f"return {S}.state().rev") - t0
    cover.setdefault("long", {})["steps"] = got if got else f"no edit ({note})"
    fl = js(sid, f"return {S}.fields()")
    for f in [x for x in fl if x.endswith("level")][:1] + [x for x in fl if x.endswith("rain")][:1]:
        js(sid, f"return {S}.add(arguments[0], 'notes')", [f])
    st = js(sid, f"return {S}.state()"); steps = js(sid, f"return {S}.score().bars.length")
    need(steps > 2400 and len(st["tracks"]) >= 2, f"long: a 48-year weekly take with two tracks ({steps} steps, {len(st['tracks'])} tracks)")
    tid = st["tracks"][0]
    ms = js(sid, f"""const t = []; for (let k = 0; k < 500; k++) {{ const a = performance.now(); {S}.setLevel(arguments[0], 0.5 + (k % 10) / 20); t.push(performance.now() - a); }}
      t.sort((x, y) => x - y); return [t[250], t[475], t[499]];""", [tid])
    tm = js(sid, f"""const T = (f) => {{ const a = performance.now(); const x = f(); return [performance.now() - a, x.length]; }};
      return {{ log: T(() => {S}.raw('take.log', {{take: arguments[0]}})), save: T(() => {S}.raw('project.save', {{}})), export: T(() => {S}.raw('take.export', {{take: arguments[0]}})) }};""", [take])
    log = json.loads(raw(sid, "take.export", {"take": take})); want = bytes_of(sid, take)
    # A fresh page: the same file opened, then the log replayed.
    call("POST", f"/session/{sid}/url", {"url": f"{H.base}/studio.html?pack={PACKS[0]}"}); wait(sid, f"{S} && {S}.ready", 120); js(sid, FAMILIES)
    js(sid, LONG, ["open", False], asynch=True)
    a = time.time(); rp = js(sid, f"return {S}.replay(arguments[0])", [json.dumps(log)]); rp_s = time.time() - a
    page = bytes_of(sid, take)
    need(page == want, "long: wasm replay of 500+ entries, take and score bytes equal")
    sid_ = base["shapers"][0]["source"]  # an opened file's id, as the page named it
    nb, err = native("long", {"sources": [{"id": sid_, "path": str(src)}], "commands": [{"id": "render.set", "params": {"render": render}}, {"id": "plan.set", "params": {"name": take, "plan": {**base, "kind": "take/1"}}}]}, log)
    if need(nb is not None, f"long: sg replay ran ({err})"):
        need(canon(nb[0]) == canon(want[0]) and canon(nb[1]) == canon(want[1]), "long: native replay, take and score bytes equal (keys sorted)")
    res["long"] = {"steps": steps, "entries": len(log["log"]), "edit_ms_median_p95_max": [round(x) for x in ms],
                   "read_ms_and_bytes": {k: [round(v[0], 1), v[1]] for k, v in tm.items()}, "replay_s_with_rebuild": round(rp_s, 2), "replay": rp}
    print("long:", json.dumps(res["long"]), file=sys.stderr)


try:
    sid = H.session(1)
    for pack in PACKS:
        if not need(open_pack(sid, pack), f"{pack}: the studio opens"):
            continue
        st = js(sid, f"return {S}.state()"); take = st["take"]
        base = json.loads(raw(sid, "plan.get", {"name": take})); render = json.loads(raw(sid, "render.get", {}))
        need(st["rev"] == 0, f"{pack}: the take opens at rev 0 ({st['rev']})")
        tr = js(sid, f"return {S}.plan().tracks.map((t) => [t.id, t.emitter.type])")
        ctx = {"t0": tr[0][0], "ser": next((t for t, k in tr if k == "series"), tr[0][0]),
               "layer": (base.get("layers") or [{}])[0].get("id"), "idx": IDX["sources"], "own": None}
        marks, got = [], {}
        for fam in ORDER:
            r0 = js(sid, f"return {S}.state().rev")
            note, ctx = run_family(sid, fam, ctx)
            time.sleep(0.3)
            r1 = js(sid, f"return {S}.state().rev")
            got[fam] = r1 - r0 if r1 > r0 else f"no edit ({note})"
            if r1 > r0:
                marks.append((fam, r1, *bytes_of(sid, take)))
        # As the live link relays them: an agent's edit, a person's, then the agent's undo, which
        # passes the person's edit by.
        rev = js(sid, f"return {S}.state().rev")
        try:
            js(sid, f"return {S}.relay(arguments[0])", [{"kind": "op", "by": "agent", "take": take, "rev": rev, "ops": [{"op": "replace", "path": f"/tracks/@{ctx['t0']}/strip/level", "value": 0.55}]}])
            js(sid, f"return {S}.setLevel(arguments[0], 0.45)", [ctx["ser"] if ctx["ser"] != ctx["t0"] else ctx["t0"]])
            js(sid, f"return {S}.relay(arguments[0])", [{"kind": "undo", "by": "agent", "take": take, "rev": rev + 2}])
            js(sid, f"{S}.undo()")  # and a person's undo
            got["agent_undo"] = js(sid, f"return {S}.state().rev") - rev
        except RuntimeError as x:
            got["agent_undo"] = f"no edit ({str(x)[:120]})"
        cover[pack] = got
        want = bytes_of(sid, take)
        want_loop = js(sid, f"return {S}.state().loop")
        log = json.loads(raw(sid, "take.export", {"take": take}))
        staged = set(json.loads(raw(sid, "project.save", {})).get("sources", {}).keys())
        (OUT / f"{pack}_log.json").write_text(json.dumps(log), encoding="utf-8")
        res[pack] = {"entries": len(log["log"]), "families": {k: v for k, v in got.items()}}
        # The page: a fresh page on the same pack, the woven source staged, then Replay. The fresh
        # page opens the newest draft first, as a phone does: the loop must be where it was left.
        time.sleep(0.8)
        open_pack(sid, pack)
        st2 = js(sid, f"return {S}.state()")
        need(st2["take"] != take and st2["loop"] == want_loop, f"{pack}: the draft reopens with the loop where it was left and on ({st2['take']}: {st2['loop']} against {want_loop})")
        for s in staged - {x for x in [*(lambda e: [e["source"]["id"], *[a["id"] for a in (e.get("also") or [])]])(next(x for x in CAT["entries"] if x["id"] == pack))]}:
            staged_ok = js(sid, f"""const done = arguments[arguments.length - 1];
              {S}.stage(arguments[0]).then(() => done(true), (e) => done(String(e)));""", [s], asynch=True)
            need(staged_ok is True, f"{pack}: the woven source {s} stages on the fresh page ({staged_ok})")
        need(json.loads(raw(sid, "take.export", {"take": take}))["base"] == log["base"], f"{pack}: the fresh page's take has the log's base hash")
        try:
            r = js(sid, f"return {S}.replay(arguments[0])", [json.dumps(log)])
            page = bytes_of(sid, take)
            need(page[0] == want[0], f"{pack}: wasm replay, take bytes equal")
            need(page[1] == want[1], f"{pack}: wasm replay, score bytes equal")
            got_loop = js(sid, f"return {S}.state().loop")
            need(want_loop is not None and got_loop == want_loop, f"{pack}: the loop is where it was left and on after replay ({got_loop} against {want_loop})")
            res[pack]["page_replay"] = r
        except RuntimeError as x:
            need(False, f"{pack}: wasm replay refused: {str(x)[:300]}")
        # Where it differs, the first family whose prefix differs is named.
        if any(f.startswith(f"{pack}: wasm replay") for f in fails):
            for fam, rv, p_, s_ in marks:
                cut = {**log, "log": log["log"][:rv - log["log"][0]["rev"] + 1]}
                open_pack(sid, pack)
                try:
                    js(sid, f"return {S}.replay(arguments[0])", [json.dumps(cut)])
                    if bytes_of(sid, take) != (p_, s_):
                        need(False, f"{pack}: the first family that does not replay is {fam}"); break
                except RuntimeError as x:
                    need(False, f"{pack}: {fam} refused on replay: {str(x)[:200]}"); break
        # Native: the same log with sg replay.
        nb, err = native(pack, batch_for(pack, take, base, render, staged), log)
        if need(nb is not None, f"{pack}: sg replay ran ({err})"):
            need(canon(nb[0]) == canon(want[0]), f"{pack}: native replay, take bytes equal (keys sorted)")
            need(canon(nb[1]) == canon(want[1]), f"{pack}: native replay, score bytes equal (keys sorted)")
        # Planted fault 1: every `by` set to person. The agent's undo then reverses the person's edit.
        lost = json.loads(json.dumps(log))
        for e in lost["log"]:
            e["by"] = "person"
        nb2, err2 = native(f"{pack}_lost_by", batch_for(pack, take, base, render, staged), lost)
        need(nb2 is None and "entry " in (err2 or ""), f"{pack}: planted fault, a log with every by set to person is refused ({err2})")
    # Planted fault 2: a take set round take.op mid-recording. The log restarts on the new take, so
    # its base is no longer the take as opened, and the replay is refused.
    p0 = PACKS[0]
    open_pack(sid, p0)
    take = js(sid, f"return {S}.state().take")
    base = json.loads(raw(sid, "plan.get", {"name": take}))
    js(sid, f"{S}.setLevel(arguments[0], 0.6)", [base["tracks"][0]["id"]])
    side = json.loads(raw(sid, "plan.get", {"name": take})); side["harmony"]["root_midi"] = (side["harmony"].get("root_midi") or 50) + 1
    raw(sid, "plan.set", {"name": take, "plan": {**side, "kind": "take/1"}})
    js(sid, f"{S}.setLevel(arguments[0], 0.4)", [base["tracks"][0]["id"]])
    log = json.loads(raw(sid, "take.export", {"take": take}))
    open_pack(sid, p0)
    try:
        js(sid, f"return {S}.replay(arguments[0])", [json.dumps(log)]); refused = None
    except RuntimeError as x:
        refused = str(x)
    need(refused and "base" in refused, f"planted fault: a take set round take.op is refused on replay ({(refused or 'replayed')[:160]})")
    if not A.no_long:
        long_take(sid)
finally:
    H.close()

fams = ORDER + ["agent_undo"]
COLS = PACKS + (["long"] if "long" in cover else [])
print("family".ljust(12) + "".join(p[:10].ljust(11) for p in COLS))
for f in fams:
    print(f.ljust(12) + "".join((str(cover.get(p, {}).get(f, "-")) if isinstance(cover.get(p, {}).get(f), int) else "no").ljust(11) for p in COLS))
nobody = [f for f in fams if not any(isinstance(cover.get(p, {}).get(f), int) for p in COLS)]
print(f"families no pack covered: {nobody or 'none'}")
(OUT / "results.json").write_text(json.dumps({"fails": fails, "cover": cover, "res": res, "uncovered": nobody}, indent=1), encoding="utf-8")
print(f"{len(fails)} failures" if fails else "replay: every log replayed to the same bytes in the page and the CLI")
sys.exit(1 if fails else 0)
