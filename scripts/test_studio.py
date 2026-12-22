"""Headless Firefox run of the studio:
  python3 -I scripts/test_studio.py <outdir> [--packs a,b] [--roll] [--web <dir>]
--packs runs those packs alone; --roll adds the roll export, which the page hides; --web
tests another copy of the page. With no option every pack runs. scripts/check.sh picks for you.
For each pack with a take: open it; for the layered take, play with a loop, switch a layer's
transform while it plays (the player is not restarted and the score is the engine's), unload and
reload a layer, duplicate one, change the harmony root (the drone follows), undo, and open the Map
and Composer tabs. Screenshots at DPR 1 and 2. Exits 1 on any failed check. Stdlib only."""
import importlib.util, argparse, json, re, subprocess, sys, time
from pathlib import Path

ap = argparse.ArgumentParser()
ap.add_argument("outdir", type=Path); ap.add_argument("--packs"); ap.add_argument("--roll", action="store_true")
ap.add_argument("--web", type=Path, default=Path(__file__).resolve().parent.parent / "web")
ARGS = ap.parse_args()
OUT, WEB = ARGS.outdir, ARGS.web; OUT.mkdir(parents=True, exist_ok=True)
CAT = json.loads((WEB / "data/catalogue.json").read_text(encoding="utf-8"))
TAKES = [x["id"] for x in CAT["entries"] if any(p["kind"] == "take/1" for p in x.get("plans", []))]
PACKS = ARGS.packs.split(",") if ARGS.packs else TAKES
if set(PACKS) - set(TAKES):
    sys.exit(f"no take in pack {sorted(set(PACKS) - set(TAKES))}; the packs are {TAKES}")


# The shared harness beside this script (python -I puts no script folder on the path).
_spec = importlib.util.spec_from_file_location("wd", Path(__file__).with_name("wd.py"))
wd = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(wd)
Harness = wd.Harness

H = Harness(WEB, OUT, page="studio.html")
PORT, GD, srv, gd = H.port, H.gd, H.srv, H.gdp
call, up, session, js, wait, keys, chord, blur, shot = H.call, H.up, H.session, H.js, H.wait, H.keys, H.chord, H.blur, H.shot


fails, res = [], {}


MAN = json.loads((WEB / "samples/manifest.json").read_text(encoding="utf-8"))
LAZY = [k for k, v in MAN.items() if isinstance(v, list) and k != "core" and k not in MAN["core"]]
LAZY_DONE = []  # the pack where the sampled-voice check ran
TIMES, LAST = [], [time.time()]
NA = []  # checks a take cannot have, by name: counted in the results and the printout, never silent
def not_applicable(what):
    NA.append(what); print(f"not applicable: {what}", file=sys.stderr)


# The drones as the page moves them on a root change: a bed drone (bed_<interval>) keeps its
# interval to the root; every other drone moves to the root's pitch class.
HOLDS = "return window.__studio.plan().tracks.filter((t) => t.emitter.type === 'hold').map((t) => [t.id, t.emitter.midi])"
def drone_ok(tid, midi, root):
    m = re.fullmatch(r"bed_(\d{1,2})", tid)
    return (midi - root) % 12 == (int(m.group(1)) % 12 if m else 0)


def need(ok, what):
    t = time.time(); TIMES.append((round(t - LAST[0], 2), what[:90])); LAST[0] = t
    if not ok:
        fails.append(what)
    return ok


S = "window.__studio"
try:
    up()
    for dpr in (1, 2):
        sid = session(dpr)
        for e in CAT["entries"]:
            if e["id"] not in PACKS:
                continue
            key = f"{e['id']}_dpr{dpr}"
            call("POST", f"/session/{sid}/url", {"url": f"http://127.0.0.1:{PORT}/studio.html?pack={e['id']}"})
            ok = wait(sid, f"{S} && {S}.ready && document.querySelectorAll('.track').length > 0", 120)
            d = js(sid, f"return {S}.diag")
            r = {"diag": {k: d[k] for k in ("timings_ms", "errors", "csp_violations")}}
            need(ok, f"{key}: studio ready with tracks ({d['errors'][:1]})")
            need(not d["csp_violations"], f"{key}: no CSP violations {d['csp_violations']}")
            st = js(sid, f"return {S}.state()")
            r["state"] = st
            need(js(sid, f"return {S}.scoreEquals()"), f"{key}: page score = engine score")
            if dpr == 1:
                if any((x or {}).get("format") == "netcdf" for x in [e.get("source"), *e.get("also", [])]):
                    pass  # this pack reads a netCDF source through terrio, so terrio loads at boot
                else:
                    n = js(sid, "return performance.getEntriesByType('resource').filter((x) => x.name.includes('terrio_bg')).length")
                    need(n == 0, f"{key}: terrio's wasm is not loaded at boot ({n})")
                # The sampled voices outside the manifest's core load only when a take uses one.
                n = js(sid, "return performance.getEntriesByType('resource').filter((x) => arguments[0].some((k) => x.name.includes(`samples/${k}_`))).length", [LAZY])
                need(n == 0, f"{key}: no sampled voice outside the core is fetched at boot ({n})")
                # geo.js projects the pack's sites as terrio does, to 1 mm.
                err = js(sid, """const done = arguments[arguments.length - 1];
                  (async () => { const g = await import('./geo.js'), t = await g.loadTerrio(), crs = arguments[0];
                    const v = window.__studio.voices(), lo = v.map((x) => x.lon), la = v.map((x) => x.lat);
                    const [a, b] = g.project(lo, la, crs), [c, d] = t.transformPoints(Float64Array.from(lo), Float64Array.from(la), 'EPSG:4326', crs, null, {});
                    done(Math.max(0, ...lo.map((_, k) => Math.hypot(a[k] - c[k], b[k] - d[k])))); })().catch((x) => done(String(x)));""",
                         [(e.get("map") or {}).get("crs") or "EPSG:3857"], asynch=True)
                need(isinstance(err, (int, float)) and err < 1e-3, f"{key}: geo.js matches terrio on every site ({err})")
            shot(sid, f"{key}_studio")
            if dpr == 2:
                # 0.5 R4 measure 3: 18 rings at 2x, a frame under 2 ms and a rebuild (one year) under 30 ms.
                js(sid, f"{S}.tab('map')"); time.sleep(0.5)
                js(sid, "[...document.querySelectorAll('#mapview button')].find((b) => b.textContent === 'Rings').click()"); time.sleep(0.5)
                rb = js(sid, f"return {S}.ringBench(240, 18)"); r["rings18"] = rb
                need(rb["dpr"] == 2 and rb["frame_mean"] < 8 and rb["rebuild_mean"] < 120, f"{key}: 18 rings at 2x under 8 ms a frame and 120 ms a rebuild with the packs side by side; the 2 ms and 30 ms targets are measured alone ({rb})")
                print(f"{key}: rings bench {rb}", file=sys.stderr)
                shot(sid, f"{key}_rings18")
                js(sid, "[...document.querySelectorAll('#mapview button')].find((b) => b.textContent === 'Map').click()"); js(sid, f"{S}.tab('studio')"); time.sleep(0.3)
            if dpr == 1 and st["layers"]:
                # The first layer a track reads (a take may lead with a layer no track reads, such as
                # a chord loop's field); with none, the first layer.
                laid = js(sid, f"return {S}.plan().tracks.map((t) => t.layer).filter(Boolean)")
                L = next((l["id"] for l in st["layers"] if l["id"] in laid), st["layers"][0]["id"])
                js(sid, f"{S}.select('{L}')")
                # Play with a loop; the clock moves.
                js(sid, f"{S}.loop(true); {S}.play().then(arguments[0], (e) => arguments[0](String(e)))", asynch=True)
                time.sleep(1.5)
                a = js(sid, f"return {S}.state()")
                need(a["playing"] and a["loop"], f"{key}: playing with a loop ({a['playing']}, {a['loop']})")
                # Switch the transform while it plays: no restart, the score is the engine's, the clock runs on.
                for name in ("Rank", "Top quarter", "Quieter in a crowd", "Fit 0-1"):
                    js(sid, f"{S}.preset('{name}')")
                    time.sleep(0.6)
                    need(next(l for l in js(sid, f"return {S}.state()")["layers"] if l["id"] == L)["preset"] == name or "per-voice" in str(js(sid, f"return {S}.diag.errors")[-1:]), f"{key}: the layer takes {name} ({js(sid, f'return {S}.diag.errors')[-1:]})")
                b = js(sid, f"return {S}.state()")
                swaps = js(sid, f"return {S}.diag.swaps")
                r["swaps"] = swaps
                need(b["playing"] and b["starts"] == a["starts"], f"{key}: transforms swapped in without a restart ({a['starts']} -> {b['starts']})")
                lb = next(l for l in b["layers"] if l["id"] == L)
                need(lb["preset"] == "Fit 0-1", f"{key}: the layer reads Fit 0-1 ({lb})")
                need(js(sid, f"return {S}.scoreEquals()"), f"{key}: after live edits, page score = engine score")
                need(all(s["build_ms"] < 400 for s in swaps), f"{key}: each rebuild under 400 ms ({[s['build_ms'] for s in swaps]})")
                # An agent's relayed edit while it plays reaches the player as an edit does.
                n_sw, t_rl = len(swaps), js(sid, f"return {S}.plan().tracks[0].id")
                js(sid, f"return {S}.relay(arguments[0])", [{"kind": "op", "by": "agent", "take": b["take"], "rev": b["rev"], "ops": [{"op": "replace", "path": f"/tracks/@{t_rl}/strip/level", "value": 0.5}]}])
                rl = js(sid, f"return {S}.state()")
                need(rl["playing"] and len(js(sid, f"return {S}.diag.swaps")) == n_sw + 1 and js(sid, f"return {S}.scoreEquals()"), f"{key}: a relayed edit swaps in while playing ({n_sw} swaps before)")
                # Unload and reload the layer: its tracks leave and come back.
                n0 = len(b["tracks"])
                js(sid, f"{S}.toggle('{L}')")
                c = js(sid, f"return {S}.state()")
                need(len(c["tracks"]) == n0 - 1 and c["playing"], f"{key}: unloading a layer takes its track off ({n0} -> {len(c['tracks'])})")
                js(sid, f"{S}.toggle('{L}')")
                need(len(js(sid, f"return {S}.state()")['tracks']) == n0, f"{key}: reloading brings it back")
                # The loop queue: a span from the first step, a second or more long and not the loop
                # playing, is queued (or, picked late, queued one loop later); the page says so. A step
                # under 0.3 s, where the take has one, is refused with the reason. Setting the loop again
                # cuts over and empties the queue.
                span = js(sid, f"const b = {S}.score().bars, lp = {S}.state().loop; for (let z = 0; z < b.length; z++) if (b[z].t + b[z].dur - b[0].t >= 1 && !(lp && lp[0] === 0 && lp[1] === z)) return [0, z]; return null")
                if need(span is not None, f"{key}: a span to queue"):
                    qr = js(sid, f"return {S}.queueLoop({span[0]}, {span[1]})")
                    qs = js(sid, f"return {S}.loopQueue()")
                    bars = js(sid, f"const b = {S}.score().bars; return [b[{span[0]}].t, b[{span[1]}].t + b[{span[1]}].dur]")
                    need(qr["kind"] in ("queued", "late") and qs["next"] and [qs["next"]["from"], qs["next"]["to"]] == span and qs["player"] and abs(qs["player"]["a"] - bars[0]) < 1e-9 and abs(qs["player"]["b"] - bars[1]) < 1e-9 and qs["loop"] == a["loop"], f"{key}: a loop is queued while one plays ({qr}, {qs})")
                    need(" is queued" in qs["toast"] and ("one loop later" in qs["toast"]) == (qr["kind"] == "late"), f"{key}: the page says the loop is queued ({qs['toast']})")
                    short = js(sid, f"const b = {S}.score().bars, i = b.findIndex((x) => x.dur < 0.3); return i < 0 ? null : i")
                    if short is not None:
                        sr_ = js(sid, f"return {S}.queueLoop({short}, {short})")
                        need(sr_["kind"] == "short" and "shorter than 0.3 s" in sr_["words"] and js(sid, f"return {S}.loopQueue()")["next"] == qs["next"], f"{key}: a loop under 0.3 s is refused, the queue kept ({sr_})")
                    js(sid, f"{S}.loop(false); {S}.loop(true)")
                    qe = js(sid, f"return {S}.loopQueue()")
                    need(qe["next"] is None and qe["player"] is None and qe["loop"] == a["loop"], f"{key}: setting the loop again empties the queue ({qe})")
                # Duplicate: one more layer and one more track.
                js(sid, f"{S}.duplicate('{L}')")
                dd = js(sid, f"return {S}.state()")
                need(len(dd["layers"]) == len(b["layers"]) + 1 and len(dd["tracks"]) == n0 + 1, f"{key}: duplicate adds a layer and its track")
                # Harmony: a root change moves the drone to the root's pitch class.
                h0 = dd["harmony"]["root_midi"]
                # A take whose chords loop by a field keeps seven tones (its loops name degrees up to vii):
                # Dorian; any other, the minor pentatonic.
                looped = js(sid, f"return !!{S}.plan().harmony.loop")
                mode, want = ("Dorian", [0, 2, 3, 5, 7, 9, 10]) if looped else ("Minor pentatonic", [0, 3, 5, 7, 10])
                js(sid, f"{S}.harmony({h0 + 2}, '{mode}')")
                h = js(sid, f"return {S}.state()")
                r["harmony"] = {"before": h0, "after": h["harmony"], "drones": h["drones"]}
                need(h["harmony"]["root_midi"] == h0 + 2 and h["harmony"]["scale"] == want, f"{key}: harmony set ({mode})")
                hd = js(sid, HOLDS)
                need([m for _, m in hd] == h["drones"] and all(drone_ok(i, m, h0 + 2) for i, m in hd), f"{key}: drones follow the root, a bed drone keeping its interval ({hd})")
                # Undo the harmony change.
                js(sid, f"{S}.undo()")
                need(js(sid, f"return {S}.state()")["harmony"]["root_midi"] == h0, f"{key}: undo puts the root back")
                shot(sid, f"{key}_edited")
                # The Map and Composer tabs.
                js(sid, f"{S}.tab('map')")
                time.sleep(0.8)
                need(js(sid, f"return {S}.mapSites()") > 0, f"{key}: the map draws its sites")
                need(js(sid, "return document.getElementById('mapsvg').getBoundingClientRect().width > 300 && document.getElementById('panel-studio').getBoundingClientRect().height === 0"), f"{key}: the Map tab shows the map and hides the studio")
                shot(sid, f"{key}_map")
                # 0.5 R4: the Rings view. One ring a layer or field; under 600 px at most 8 drawn and
                # the rest in the table; keys move the hand; values hidden empties the numbers only;
                # a frame under 2 ms and a rebuild under 30 ms.
                if js(sid, f"return {S}.state().playing"):
                    js(sid, f"{S}.play()"); time.sleep(0.3)  # paused, so the keys' steps hold
                js(sid, "[...document.querySelectorAll('#mapview button')].find((b) => b.textContent === 'Rings').click()"); time.sleep(0.6)
                rg = js(sid, f"return {S}.rings()")
                wpx = js(sid, "return document.getElementById('ringfig').getBoundingClientRect().width")
                need(rg["rings"] >= 1 and len(rg["rows"]) == rg["rings"] and rg["drawn"] <= (8 if wpx < 600 else 18) and js(sid, "return document.getElementById('mapfig').hidden && !document.getElementById('ringfig').hidden"), f"{key}: Rings draws a ring a layer with its table ({rg['rings']} rings, {rg['drawn']} drawn at {wpx:.0f} px)")
                js(sid, "document.getElementById('ringcv').focus()"); keys(sid, "\ue011"); time.sleep(0.2)
                need(js(sid, f"return {S}.score().bars[0].label") in js(sid, "return document.getElementById('ringnow').textContent"), f"{key}: Home puts the hand on the first step")
                keys(sid, "\ue014"); time.sleep(0.2)
                need(js(sid, f"return {S}.score().bars[1].label") in js(sid, "return document.getElementById('ringnow').textContent") and js(sid, "return document.getElementById('live').textContent.length > 0"), f"{key}: Right steps the hand and says the step")
                keys(sid, "\ue010"); time.sleep(0.2)
                need(js(sid, f"return {S}.score().bars.at(-1).label") in js(sid, "return document.getElementById('ringnow').textContent"), f"{key}: End puts the hand on the last step")
                rb = js(sid, f"return {S}.ringBench(120)"); r["rings"] = rb
                need(rb["frame_mean"] < 8 and rb["rebuild_mean"] < 120, f"{key}: a Rings frame under 8 ms and a rebuild under 120 ms, packs run side by side; the 2 ms and 30 ms targets are measured alone ({rb})")
                js(sid, "document.getElementById('hide').click()"); time.sleep(0.4)
                js(sid, "document.getElementById('ringcv').focus()"); keys(sid, "\ue011"); time.sleep(0.2)
                cells = [c for row in js(sid, f"return {S}.rings().rows") for c in row[1:]]
                need(all(c in ("·", "gap", "as played") for c in cells), f"{key}: values hidden empties the Rings table ({cells[:4]})")
                js(sid, "document.getElementById('hide').click()"); time.sleep(0.4)
                shot(sid, f"{key}_rings")
                js(sid, "[...document.querySelectorAll('#mapview button')].find((b) => b.textContent === 'Map').click()"); time.sleep(0.3)
                js(sid, f"{S}.tab('composer')")
                need(js(sid, "return document.querySelectorAll('#preview .blk').length") >= 3 and js(sid, "return document.getElementById('preview').getBoundingClientRect().height > 100"), f"{key}: composer shows blocks")
                shot(sid, f"{key}_composer")
                js(sid, f"{S}.tab('studio')")
                # two root rises keep each drone within a tritone of where it was.
                d0 = js(sid, f"return {S}.state()")["drones"]
                for up_ in (1, 2):
                    js(sid, f"{S}.harmony({h0 + up_}, null)")
                    hh = js(sid, f"return {S}.state()")
                    hd = js(sid, HOLDS)
                    need([m for _, m in hd] == hh["drones"] and len(hd) == len(d0) and all(abs(m - o) <= 6 and drone_ok(i, m, h0 + up_) for (i, m), o in zip(hd, d0, strict=False)), f"{key}: drones follow a root rise of {up_} nearby, a bed drone keeping its interval ({d0} -> {hd})")
                # a step field becomes a layer, and the transforms work on it.
                step = next((f["name"] for f in js(sid, f"return {S}.fieldInfo()") if f["voices"] is None), None)
                if step is None:
                    not_applicable(f"{key}: a step field as a layer (the take has no step field)")
                else:
                    nl = len(js(sid, f"return {S}.state()")["layers"])
                    js(sid, f"{S}.add('{step}')")
                    st2 = js(sid, f"return {S}.state()")
                    need(len(st2["layers"]) == nl + 1, f"{key}: step field {step} added as a layer ({js(sid, f'return {S}.diag.errors')[-1:]})")
                    for name in ("Top quarter", "Share of usual", "Smooth 7"):
                        js(sid, f"{S}.preset('{name}')")
                        need(js(sid, f"return {S}.state()")["layers"][-1]["preset"] == name, f"{key}: step layer takes {name} ({js(sid, f'return {S}.diag.errors')[-1:]})")
                # Percentiles: the two ends write a slice, kept stretched or in place; the whole range removes it.
                def slide(label, v, sid=sid):
                    js(sid, f"const r = [...document.querySelectorAll('input[type=range]')].find((x) => (x.getAttribute('aria-label') || '').endsWith('{label}')); r.value = '{v}'; r.dispatchEvent(new Event('input')); r.dispatchEvent(new Event('change'));")
                def press(group, text, sid=sid):
                    js(sid, f"const g = [...document.querySelectorAll('[role=radiogroup]')].find((x) => (x.getAttribute('aria-label') || '').endsWith('{group}')); [...g.querySelectorAll('button')].find((b) => b.textContent.trim() === '{text}').click();")
                steps_of = lambda sid=sid, L=L: js(sid, f"return {S}.plan().layers.find((l) => l.id === '{L}').steps")
                js(sid, f"{S}.select('{L}')"); was_steps = steps_of()
                js(sid, f"{S}.preset('Fit 0-1')")
                slide("percentiles to", 50)
                got = steps_of()
                need([x["op"] for x in got] == ["slice", "fit"] and got[0]["above"] == 0 and got[0]["below"] == 0.5, f"{key}: percentiles up to the median, stretched ({got})")
                slide("percentiles from", 20); press("values kept", "In place")
                got = steps_of()
                need([x["op"] for x in got] == ["fit", "slice"] and got[1]["above"] == 0.2 and got[1]["below"] == 0.5, f"{key}: kept in place, the slice comes last ({got})")
                slide("percentiles from", 0); slide("percentiles to", 100)
                need([x["op"] for x in steps_of()] == ["fit"], f"{key}: the whole range is no slice")
                js(sid, f"{S}.op([{{op: 'replace', path: '/layers/@{L}/steps', value: {json.dumps(was_steps)}}}])")
                # Rhythm: spread hits on a track of notes; its starts match the formula; Every step brings the notes back.
                nt = js(sid, f"return {S}.plan().tracks.find((t) => t.emitter.type === 'series' && {S}.score().tracks.some((x) => x.id === t.id && x.events > 0))?.id")
                if need(nt is not None, f"{key}: a track of notes to give a rhythm"):
                    notes_of = f"{S}.score().notes.filter((n) => {S}.score().tracks[n.track].id === '{nt}')"
                    before = js(sid, f"return JSON.stringify({notes_of})")
                    js(sid, f"{S}.selectTrack('{nt}')"); press(" rhythm", "Spread")
                    press(" slots", "5"); slide(" hits", 2)
                    sm = js(sid, f"return {S}.track('{nt}').sampler")
                    need(sm and sm["by"].get("grid") == 5 and sm["by"]["hits"] == {"fixed": 2}, f"{key}: the Rhythm card writes 2 hits over 5 slots ({sm})")
                    off = js(sid, f"""const p = {S}.plan(), sc = {S}.score(), st = p.clock.step_seconds, t0 = sc.bars[0].t, ms = {S}.measure()?.steps || 1;
                        const bad = {notes_of}.filter((n) => {{ const x = ((n.t - t0) / st) / ms * 5, r = x - Math.floor(x + 1e-6); return p.tracks.find((t) => t.id === '{nt}').emitter.stagger ? r > 1 : Math.abs(r) > 1e-6; }});
                        return [{notes_of}.length, bad.length]""")
                    need(off[0] > 0 and off[1] == 0, f"{key}: every note starts on a slot ({off})")
                    # Timing (sg-take/4): scatter moves notes within its bound and changes nothing else.
                    grid_t = js(sid, f"return {notes_of}.map((n) => [n.voice, n.bar, n.midi, n.t])")
                    need(js(sid, "return document.querySelectorAll('#sound .timing').length") == 1, f"{key}: a Timing card")
                    slide(" scatter", 0.04)
                    jit = js(sid, f"return {S}.track('{nt}').jitter")
                    need(jit == {"seconds": {"fixed": 0.04}}, f"{key}: Scatter writes the jitter ({jit})")
                    moved = js(sid, f"return {notes_of}.map((n) => [n.voice, n.bar, n.midi, n.t])")
                    need(sorted(x[:3] for x in moved) == sorted(x[:3] for x in grid_t) and sorted(x[3] for x in moved) != sorted(x[3] for x in grid_t), f"{key}: scatter keeps every note and moves times")
                    need(js(sid, f"return {S}.scoreEquals()"), f"{key}: with scatter, page score = engine score")
                    slide(" lean", 0.03)
                    js(sid, "[...document.querySelectorAll('#sound .timing button')].find((b) => b.textContent === 'Shuffle').click()")
                    jit = js(sid, f"return {S}.track('{nt}').jitter")
                    need(jit.get("bias_seconds") == 0.03 and jit.get("seed") == 1, f"{key}: Lean and Shuffle write the jitter ({jit})")
                    slide(" scatter", 0); slide(" lean", 0)
                    need(js(sid, f"return {S}.track('{nt}').jitter ?? null") is None, f"{key}: no scatter and no lean is no jitter")
                    need(js(sid, f"return JSON.stringify({notes_of}.map((n) => [n.voice, n.bar, n.midi, n.t]))") == json.dumps(grid_t, separators=(",", ":")) or js(sid, f"return {notes_of}.map((n) => [n.voice, n.bar, n.midi, n.t])") == grid_t, f"{key}: taking it off brings the times back")
                    if js(sid, f"return [...document.querySelectorAll('#sound .rhythm input[type=range]')].some((r) => r.getAttribute('aria-label').endsWith(' fan'))"):
                        slide(" fan", 2)
                        tb = js(sid, f"return {S}.track('{nt}').sampler.by.rotate_by")
                        need(tb and len(set(tb.values())) > 1 and all(v < 5 for v in tb.values()), f"{key}: Fan writes each voice's turn by its site ({tb})")
                        need(js(sid, f"return {S}.scoreEquals()"), f"{key}: fanned, page score = engine score")
                        need(js(sid, "return document.querySelectorAll('#sound .turneach input').length") == len(tb), f"{key}: one Turn each control a voice")
                        press(" slots", "4")
                        need(all(v < 4 for v in js(sid, f"return Object.values({S}.track('{nt}').sampler.by.rotate_by)")), f"{key}: fewer slots keep every turn below the grid")
                        press(" slots", "5"); slide(" fan", 0)
                        need("rotate_by" not in js(sid, f"return {S}.track('{nt}').sampler.by"), f"{key}: Fan at 0 clears the turns")
                    press(" between hits", "Hold")
                    need(js(sid, f"return {S}.track('{nt}').sampler.between") == "hold", f"{key}: hits held until the next")
                    need(js(sid, f"return {S}.scoreEquals()"), f"{key}: with a rhythm, page score = engine score")
                    for kind, label in (("grid", "Grid"), ("chance", "Chance"), ("event", "Events"), ("every", "Every nth")):
                        press(" rhythm", label)
                        sm = js(sid, f"return {S}.track('{nt}').sampler")
                        need(sm["by"]["kind"] == kind and sm.get("between") == "hold", f"{key}: Rhythm {label} writes its sampler and keeps the switch ({sm})")
                        need(js(sid, f"return {S}.scoreEquals()"), f"{key}: Rhythm {label}, page score = engine score")
                        if kind == "grid":
                            js(sid, "[...document.querySelectorAll('.cellrow button')][1].click()")
                            need(js(sid, f"return {S}.track('{nt}').sampler.by.steps")[1] == "x", f"{key}: a grid cell turns on")
                        if kind == "event":
                            press(" events", "Jumps"); slide(" changes from this percentile up", 80)
                            need(js(sid, f"return {S}.track('{nt}').sampler.by.on") == {"jumps": 0.8}, f"{key}: events at jumps past a percentile")
                        if kind == "chance":
                            one = js(sid, f"return JSON.stringify({notes_of})")
                            js(sid, "[...document.querySelectorAll('.rhythm button')].find((b) => b.textContent === 'Draw again').click()")
                            need(js(sid, f"return JSON.stringify({notes_of})") != one, f"{key}: Draw again draws again")
                    press(" rhythm", "Every step")
                    need(js(sid, f"return JSON.stringify({notes_of})") == before, f"{key}: Every step brings the notes back as they were")
                # A drone takes a rhythm too: it opens and shuts, and its parts still fill the take.
                dt = js(sid, f"return {S}.plan().tracks.find((t) => t.emitter.type === 'hold' && {S}.score().tracks.some((x) => x.id === t.id && x.events > 0))?.id")
                if dt:
                    js(sid, f"{S}.selectTrack('{dt}')"); press(" rhythm", "Every nth")
                    dz = js(sid, f"const sc = {S}.score(), d = sc.drone.filter((x) => sc.tracks[x.track].id === '{dt}'); return [d.length, d.filter((x) => x.shut).length, d.filter((x) => x.shut && x.level > 0).length]")
                    need(dz[0] > 0 and 0 < dz[1] < dz[0] and dz[2] == 0, f"{key}: a rhythm opens and shuts the drone ({dz})")
                    press(" rhythm", "Every step")
                    need(js(sid, f"return !{S}.score().drone.some((x) => x.shut)"), f"{key}: Every step opens it again")
                # Another kit: the hits name it, its sounds load, and going back gives a drum it lacks another.
                js(sid, "document.getElementById('pt-drums').click()")
                rev_k = js(sid, f"return {S}.state().tracks.length")
                if js(sid, f"return !{S}.plan().tracks.some((t) => t.emitter.type === 'drums')"):
                    js(sid, "[...document.querySelectorAll('#drumspane button')].find((b) => b.textContent === 'Add a drum track').click()")
                drum_of = f"{S}.plan().tracks.find((t) => t.emitter.type === 'drums')"
                press(" kit", "Big Rusty")
                kz = js(sid, f"return [{drum_of}.emitter.kit, {S}.score().hits.filter((h) => h.kit === 'sampled').length, {S}.score().hits.length]")
                need(kz[0] == "sampled" and 0 < kz[1] <= kz[2], f"{key}: the kit changes and its hits say so ({kz})")
                need(js(sid, f"return {S}.scoreEquals()"), f"{key}: another kit, page score = engine score")
                press(" row drum", "Crash")
                need(any(r["drum"] == "crash" for r in js(sid, f"return {drum_of}.emitter.rows")), f"{key}: a row takes a drum only this kit has")
                press(" kit", "Drawn")
                back = js(sid, f"return {drum_of}.emitter")
                need("kit" not in back and not any(r["drum"] == "crash" for r in back["rows"]), f"{key}: the first kit gives that row another drum ({back})")
                js(sid, f"while ({S}.state().tracks.length > {rev_k}) {S}.undo()")
                js(sid, "document.getElementById('pt-eda').click()")
                # The catalogue lists what else the pack's sources hold; adding one is one edit.
                blank = js(sid, "return [...document.querySelectorAll('.morebox .field button')].map((b) => b.getAttribute('aria-label'))")
                if blank:
                    n0, v0 = js(sid, f"return [{S}.plan().layers.length, {S}.state().rev]")
                    js(sid, f"[...document.querySelectorAll('.morebox .field button')].find((b) => b.getAttribute('aria-label') === {json.dumps(blank[0])}).click()")
                    n1, v1 = js(sid, f"return [{S}.plan().layers.length, {S}.state().rev]")
                    rest = js(sid, "return [...document.querySelectorAll('.morebox .field button')].map((b) => b.getAttribute('aria-label'))")
                    need(n1 == n0 + 1 and v1 == v0 + 1 and blank[0] not in rest and len(rest) == len(blank) - 1, f"{key}: {blank[0]} is one edit, and leaves the list ({n0} {n1}, {v0} {v1})")
                    js(sid, f"{S}.undo()")
                need(js(sid, f"return {S}.scoreEquals()"), f"{key}: after all edits, page score = engine score")
                # By keyboard alone: Space plays, L loops, arrows seek a bar, G opens the Guide, H hides
                # the numbers, and a layer's switch takes Space.
                js(sid, f"if ({S}.state().playing) {S}.play()")
                blur(sid); keys(sid, " "); time.sleep(0.6)
                k1 = js(sid, f"return {S}.state()")
                need(k1["playing"], f"{key}: Space plays")
                was_loop = k1["loop"]; blur(sid); keys(sid, "l")
                need((js(sid, f"return {S}.state()")["loop"] is None) == (was_loop is not None), f"{key}: L toggles the loop")
                blur(sid); keys(sid, "l"); blur(sid); keys(sid, " "); time.sleep(0.2)
                b0 = js(sid, "return document.getElementById('now').textContent")
                blur(sid); keys(sid, "\ue014"); time.sleep(0.2)
                need(js(sid, "return document.getElementById('now').textContent") != b0, f"{key}: Right arrow seeks a bar")
                if e.get("tutorial"):
                    blur(sid); keys(sid, "g")
                    need(js(sid, f"return {S}.guide().open"), f"{key}: G opens the Guide")
                    js(sid, "document.querySelector('#guide .gclose').click()")
                blur(sid); keys(sid, "h")
                need(js(sid, "return document.getElementById('hide').checked"), f"{key}: H hides the numbers")
                blur(sid); keys(sid, "h")
                cb = js(sid, "const c = document.querySelector('#layers input[type=checkbox]'); c.focus(); return c.checked")
                keys(sid, " ")
                need(js(sid, "return document.querySelector('#layers input[type=checkbox]').checked") != cb, f"{key}: Space on a layer switch toggles it")
                need(js(sid, "return document.activeElement && document.activeElement.matches('#layers input[type=checkbox]')"), f"{key}: focus stays on the layer switch after the edit")
                js(sid, "document.querySelector('#layers input[type=checkbox]').click()")
                # The drone bed: root and fifth, under the whole take; it follows a root change; off again.
                n_tr = len(js(sid, f"return {S}.state().tracks"))
                BEDJS = "return window.__studio.plan().tracks.filter((t) => /^bed_\\d{1,2}$/.test(t.id))"
                own_bed = js(sid, BEDJS)
                if own_bed:
                    # The take has its own bed: its level, its following the root, and off and back by Undo.
                    bid, lv0 = own_bed[0]["id"], own_bed[0]["strip"]["level"]
                    lv1 = round(lv0 / 2, 3) if lv0 >= 0.3 else round(lv0 + 0.2, 3)  # never the level it had
                    js(sid, f"{S}.setLevel('{bid}', {lv1})")
                    need(js(sid, f"return {S}.track('{bid}').strip.level") == lv1 and js(sid, f"return {S}.scoreEquals()"), f"{key}: the take's drone bed takes a level ({bid}: {lv0} -> {lv1})")
                    js(sid, f"{S}.undo()")
                    need(js(sid, f"return {S}.track('{bid}').strip.level") == lv0, f"{key}: undo puts the bed's level back")
                    r0 = js(sid, f"return {S}.state()")["harmony"]["root_midi"]
                    js(sid, f"{S}.harmony({r0 + 3}, null)")
                    moved = js(sid, BEDJS)
                    need(len(moved) == len(own_bed) and all((t["emitter"]["midi"] - r0 - 3) % 12 == int(t["id"][4:]) % 12 for t in moved) and js(sid, f"return {S}.scoreEquals()"), f"{key}: the take's bed follows the root, each keeping its interval ({[t['emitter']['midi'] for t in own_bed]} -> {[t['emitter']['midi'] for t in moved]})")
                    js(sid, f"{S}.undo()")
                    js(sid, f"{S}.bed('')")
                    need(not js(sid, BEDJS) and len(js(sid, f"return {S}.state().tracks")) == n_tr - len(own_bed) and js(sid, f"return {S}.scoreEquals()"), f"{key}: the take's drone bed off")
                    js(sid, f"{S}.undo()")
                    need(js(sid, BEDJS) == own_bed and len(js(sid, f"return {S}.state().tracks")) == n_tr, f"{key}: undo restores the take's drone bed")
                else:
                    js(sid, f"{S}.bed('0,7')")
                    bd = js(sid, f"return {S}.state()")
                    bed_midis = sorted(js(sid, "return window.__studio.plan().tracks.filter((t) => /^bed_/.test(t.id)).map((t) => t.emitter.midi)"))
                    need(len(bd["tracks"]) == n_tr + 2 and len(bed_midis) == 2 and bed_midis[1] - bed_midis[0] == 7 and (bed_midis[0] - bd["harmony"]["root_midi"]) % 12 == 0, f"{key}: drone bed root and fifth ({bed_midis}, root {bd['harmony']['root_midi']})")
                    js(sid, f"{S}.harmony({bd['harmony']['root_midi'] + 3}, null)")
                    bm2 = sorted(js(sid, "return window.__studio.plan().tracks.filter((t) => /^bed_/.test(t.id)).map((t) => t.emitter.midi)"))
                    need(bm2 and bm2[1] - bm2[0] == 7 and (bm2[0] - bd["harmony"]["root_midi"] - 3) % 12 == 0, f"{key}: the bed follows the root, fifth kept ({bm2})")
                    js(sid, f"{S}.bed('')")
                    need(len(js(sid, f"return {S}.state().tracks")) == n_tr, f"{key}: drone bed off")
                # Blind mode: no value line, number or field stays on the page; edits and play go on.
                v_open = js(sid, f"return {S}.values()")
                need(js(sid, f"return {S}.blind(true)"), f"{key}: blind on")
                vb = js(sid, f"return {S}.values()")
                need(all(x == 0 for x in vb.values()), f"{key}: blind hides every value ({vb}; open {v_open})")
                js(sid, f"{S}.select('{L}')"); js(sid, f"{S}.preset('Rank')")
                need(js(sid, f"return {S}.state().layers.find((l) => l.id === '{L}').preset === 'Rank'"), f"{key}: a transform still applies in blind mode ({js(sid, f'return {S}.diag.errors')[-1:]})")
                need(js(sid, f"return {S}.scoreEquals()"), f"{key}: blind score = engine score")
                js(sid, f"{S}.undo()")
                js(sid, f"{S}.blind(false)")
                need(js(sid, f"return {S}.values()")["sparks"] > 0, f"{key}: open again shows the lines")
                # The pack's tutorial: open the Guide, walk every step, take each Try it (Undo after).
                tut = e.get("tutorial")
                if tut:
                    js(sid, "document.getElementById('guidebtn').click()")
                    g = js(sid, f"return {S}.guide()")
                    need(g["has"] and g["open"] and "1 of" in g["text"], f"{key}: the Guide opens ({g})")
                    # A pack can reopen on a draft another pack's switch left: there Try it is
                    # hidden, and the step says which take it works on.
                    on_take = js(sid, f"return {S}.state().take") == tut.get("take")
                    for k, stp in enumerate(tut["steps"]):
                        # D211: the place a step points at is on screen, its tab, pane or card opened.
                        time.sleep(0.15)
                        pt = js(sid, "const n = document.querySelector('.gpoint'); if (!n) return null; const r = n.getBoundingClientRect(); return [n.id, r.width > 0 && r.height > 0]")
                        need(pt is None or pt[1], f"{key}: tutorial step {k + 1} points at something shown ({pt})")
                        if stp.get("try") and not on_take:
                            why = js(sid, "return document.querySelector('#guide .gwhy')?.textContent || ''")
                            need(not js(sid, "return !!document.querySelector('#guide .gtry')") and "Try it works on the" in why, f"{key}: tutorial step {k + 1} off its take says where Try it works ({why})")
                        elif stp.get("try"):
                            r0 = js(sid, f"return {S}.state().rev")
                            js(sid, "const b=document.querySelector('#guide .gtry'); b && b.click();")
                            r1 = js(sid, f"return {S}.state().rev")
                            need(r1 == r0 + 1, f"{key}: tutorial step {k + 1} try ({stp['try']['label']}) is one edit ({r0} -> {r1}, {js(sid, f'return {S}.diag.errors')[-1:]})")
                            js(sid, f"{S}.undo()")
                        if k < len(tut["steps"]) - 1:
                            js(sid, "[...document.querySelectorAll('#guide button')].find((b) => b.textContent === 'Next').click()")
                    need(js(sid, f"return {S}.guide().step") == len(tut["steps"]) - 1, f"{key}: walked all {len(tut['steps'])} steps")
                    js(sid, "[...document.querySelectorAll('#guide button')].find((b) => b.textContent === 'Done').click()")
                    need(not js(sid, f"return {S}.guide().open"), f"{key}: Done closes the Guide")
                # A take saved as JSON opens again as the same score.
                plan = js(sid, f"return {S}.plan()")
                notes = js(sid, f"return JSON.stringify({S}.score().notes)")
                js(sid, f"{S}.importPlan(arguments[0]).then(arguments[1], (e) => arguments[1](String(e)))", [plan], asynch=True)
                need(js(sid, f"return JSON.stringify({S}.score().notes)") == notes and js(sid, f"return {S}.state().take") == "opened_test", f"{key}: a saved take opens as the same score")
                js(sid, "document.getElementById('hide').click()")
                err = js(sid, f"{S}.roll().then(() => arguments[0]('made'), (e) => arguments[0](String(e.message)))", asynch=True, timeout=120)
                need("show them first" in err, f"{key}: no roll while values are hidden ({err})")
                js(sid, "document.getElementById('hide').click()")
                fn = js(sid, f"return {S}.fileName('2026-01-09T12:00:00')")
                need(fn.startswith(f"260109-{e['id'].lower().replace('_', '-')}-") and "-track" in fn and "s-steps" in fn and __import__("re").fullmatch(r"[a-z0-9.-]+", fn), f"{key}: a saved take's file name says what it is ({fn})")
                # The WAV (DPR 1): the level the page plays, over every 8 s, with its credits; the button can stop it.
                if dpr == 1:
                    w = js(sid, f"{S}.wav().then(arguments[0], (e) => arguments[0](String(e)))", asynch=True, timeout=600)
                    res[f"{key} wav"] = w
                    if need(isinstance(w, dict), f"{key}: the studio makes a WAV ({str(w)[:120]})"):
                        need(w.get("compared", 0) >= 1 and w["off"] < 0.1 and w["apart"] < 0.03, f"{key}: the WAV is at the level heard ({w.get('compared')} windows compared, {w['off']:.4f} dB at {w.get('offAt')}, {w['apart']:.4f} apart)")
                        need(w["duration"] - 0.001 <= w["seconds"] <= w["duration"] + 4.001 and 0 < w["peak"] < 0.991, f"{key}: the WAV is as long as the take ({w['seconds']} of {w['duration']})")
                        need("Sources: " in w["info"] and "(" in w["info"].split("Sources: ")[1] and "ICMT" in w["info"] and (not e.get("credits") or e["credits"][:30] in w["info"]), f"{key}: the WAV carries the credits")
                    # Under a bent pace and a drawn fade (made parts): the WAV is as long as the
                    # timeline, and it and the roll name each made part.
                    if e["id"] == "granby":
                        lab = js(sid, f"return {S}.score().bars[0].label")
                        js(sid, f"{S}.op([{{op: 'add', path: '/clock/pace', value: {{drawn: {{points: [['{lab}', 1.5]]}}}}}}, {{op: 'add', path: '/tracks/0/strip/fade', value: {{drawn: {{points: [['{lab}', 0.5]]}}}}}}], 'made')")
                        wp = js(sid, f"{S}.wav().then(arguments[0], (e) => arguments[0](String(e)))", asynch=True, timeout=600)
                        if need(isinstance(wp, dict), f"{key}: a WAV under a bent pace ({str(wp)[:120]})"):
                            need(wp["duration"] - 0.001 <= wp["seconds"] <= wp["duration"] + 4.001 and wp["duration"] > w["duration"], f"{key}: the WAV under a bent pace is as long as its timeline ({wp['seconds']} of {wp['duration']}, even {w['duration']})")
                            need("Made parts (not data): the pace, drawn; a fade" in wp["info"], f"{key}: the WAV names its made parts ({wp['info'][-200:]})")
                        rh = js(sid, f"{S}.roll().then(arguments[0], (e) => arguments[0]('ERR ' + e.message))", asynch=True, timeout=300)
                        need(isinstance(rh, str) and "Made parts (not data): the pace, drawn; a fade" in rh, f"{key}: the roll names its made parts")
                        js(sid, f"{S}.undo()")
                    js(sid, "document.getElementById('exportwav').click()")
                    need(js(sid, "return document.getElementById('exportwav').textContent") == "Stop making the WAV", f"{key}: the WAV button turns into a stop")
                    js(sid, "document.getElementById('exportwav').click()")
                    need(wait(sid, "document.getElementById('exportwav').textContent === 'Save sound (WAV)'", 60), f"{key}: and back")
                    need("stopped" in js(sid, "return document.getElementById('toast').textContent"), f"{key}: a stopped WAV says so")
                # The page exports a roll that plays on its own (checked by test_roll.py).
                if ARGS.roll:
                    for tid, o in js(sid, f"return {S}.plan().tracks.filter((t) => t.emitter.type === 'drums').map((t) => [t.id, t.emitter.kit ? 'replace' : 'add'])"):
                        need(js(sid, f"return {S}.op([{{op: '{o}', path: '/tracks/@{tid}/emitter/kit', value: 'sampled'}}])"), f"{key}: {tid} takes the sampled kit for the roll")
                    roll = js(sid, f"{S}.roll().then(arguments[0], (e) => arguments[0]('ERR ' + e))", asynch=True, timeout=600)
                    if need(isinstance(roll, str) and roll.startswith("<!doctype html>"), f"{key}: the studio makes a roll ({str(roll)[:120]})"):
                        rp = OUT / f"{key}_roll.html"; rp.write_text(roll, encoding="utf-8")
                        meta = json.loads(re.search(r'<script type="application/json" id="meta">(.*?)</script>', roll, re.S).group(1))
                        want = js(sid, f"return {S}.rollSeries().map((x) => x.name)")
                        need([x["name"] for x in meta.get("series", [])] == want and len(want) > 0, f"{key}: the roll charts every track's field ({want})")
                        rr = subprocess.run([sys.executable, "-I", str(Path(__file__).parent / "test_roll.py"), str(rp), str(OUT / f"{key}_rolltest")], capture_output=True, text=True, timeout=600)
                        need(rr.returncode == 0, f"{key}: the studio's roll passes test_roll.py ({rr.stdout[-300:]} {rr.stderr[-300:]})")
                        try:
                            rd = json.loads(rr.stdout)["results"]
                            env = js(sid, f"{S}.offline(22050, 1000).then(arguments[0], (e) => arguments[0](String(e)))", asynch=True, timeout=600)
                            import math
                            db = 20 * math.log10(rd["heard"]["rms"] / math.sqrt(sum(x * x for x in env["env"]) / len(env["env"])))
                            res[f"{key} roll"] = {"bytes": rd["bytes"], "db": db, "peak": rd["heard"]["peak"], "asked": rd["asked"]}
                            need(abs(db) < 0.01 and abs(rd["heard"]["peak"] - env["peak"]) < 0.03, f"{key}: the roll sounds as the studio does ({db:.3f} dB, peak {rd['heard']['peak']:.3f} and {env['peak']:.3f})")
                        except (KeyError, ValueError, TypeError) as x:
                            need(False, f"{key}: the roll's measurements read ({x!r})")
                # The Brewer's channels (Sound): a deck voice, brightness from the layer, pitch in 3 levels, pan spread.
                t0 = js(sid, f"return {S}.state().tracks[0]")
                tr0 = js(sid, f"return {S}.track('{t0}')")
                if tr0["emitter"]["type"] in ("series", "pattern"):
                    js(sid, f"{S}.select('{L}')")
                    for k in ("bell", "marimba", "pluck"):
                        need(js(sid, f"return {S}.op([{{op: 'replace', path: '/tracks/@{t0}/kind', value: '{k}'}}])"), f"{key}: voice {k} accepted")
                    lay = tr0.get("layer") or L
                    br = {"bind": {"field": lay, "domain": [0, 1], "range": [0.2, 0.9], "flip": False, "round": False}}
                    op_b = "replace" if "bright" in tr0["emitter"] else "add"
                    need(js(sid, f"return {S}.op([{{op: '{op_b}', path: '/tracks/@{t0}/emitter/bright', value: {json.dumps(br)}}}])"), f"{key}: brightness bound")
                    if tr0["emitter"].get("degree") and "bind" in tr0["emitter"]["degree"]:
                        need(js(sid, f"return {S}.op([{{op: 'add', path: '/tracks/@{t0}/emitter/degree/bind/levels', value: 3}}])"), f"{key}: pitch in 3 levels")
                        degs = js(sid, "return [...new Set(window.__studio.score().notes.filter((n) => n.track === 0 && n.voice === 0).map((n) => n.midi))].length")
                        need(degs <= 3, f"{key}: three levels give at most three pitches on a voice ({degs})")
                    need(js(sid, f"return {S}.scoreEquals()"), f"{key}: after Sound edits, page score = engine score")
                    need(js(sid, "return [...document.querySelectorAll('#sound .card h3')].filter((h) => ['Pitch', 'Loudness', 'Brightness'].includes(h.textContent)).length") >= 2, f"{key}: the Sound section shows channels")
                    js(sid, "window.__studio.diag.swaps.length = 0")
                    if not js(sid, f"return {S}.state().playing"):
                        js(sid, f"{S}.play().then(arguments[0], (e) => arguments[0](String(e)))", asynch=True)
                    time.sleep(1.2)
                    need(js(sid, f"return {S}.state().playing && {S}.diag.errors.length === 0"), f"{key}: plays a deck voice ({js(sid, f'return {S}.diag.errors')[-2:]})")
                    shot(sid, f"{key}_sound")
                    # Notes per step 3 through the Sound select raises the sub-steps.
                    js(sid, f"{S}.selectTrack('{t0}')")
                    who0 = js(sid, f"return {S}.track('{t0}').name") or t0
                    per = "measure" if js(sid, f"return !!{S}.plan().clock.measure_steps") else "step"
                    ct = js(sid, f"return {S}.pick({json.dumps(who0 + ' notes per ' + per)}, '3') || null")
                    if need(ct or "count" not in tr0["emitter"] or "fixed" not in tr0["emitter"]["count"], f"{key}: the Sound section offers notes per {per}"):
                      if ct:
                        need(js(sid, f"return {S}.track('{t0}').emitter.count.fixed") == 3, f"{key}: three notes per step accepted ({js(sid, f'return {S}.diag.errors')[-1:]})")
                        js(sid, f"{S}.undo()")
                        print(f"{key}: notes-per-{per} check ran", file=sys.stderr)
                # no channels on a texture track, no pan on a drone.
                for t in js(sid, f"return {S}.state().tracks"):
                    ty = js(sid, f"return {S}.track('{t}').emitter.type")
                    js(sid, f"{S}.selectTrack('{t}')")
                    if ty == "kernel":
                        need(js(sid, "return [...document.querySelectorAll('#sound .card h3')].filter((h) => ['Pitch', 'Loudness', 'Brightness'].includes(h.textContent)).length") == 0, f"{key}: a texture track shows no channels")
                    if ty == "hold":
                        need(js(sid, "return !document.querySelector('#sound [aria-label$=\"pan mode\"]')"), f"{key}: a drone shows no pan spread")
                # a broken take file changes nothing.
                before = js(sid, f"return [{S}.state().take, document.getElementById('take').options.length]")
                js(sid, "const dt = new DataTransfer(); dt.items.add(new File(['{\"schema\": \"sg-take/1\", \"tracks\": [{\"kind\": \"bogus\"}]}'], 'bad.json')); const i = document.getElementById('importtake'); i.files = dt.files; i.dispatchEvent(new Event('change'));")
                time.sleep(0.5)
                need(js(sid, f"return [{S}.state().take, document.getElementById('take').options.length]") == before, f"{key}: a broken take file leaves the page as it was")
                # so does this take with a variant, or a region, in a sound the page does not have.
                # The sound is the only thing wrong, so only the check on sounds can refuse it.
                for spot in ("e.variants = [{...(e.variants?.[0] || {id: 'v', when: {field: e.gate, op: '>=', value: 0}}), kind: 'bogus'}]", "t.regions = [{id: 'r', from: s.labels[0], to: s.labels[1], kind: 'bogus'}]"):
                    js(sid, f"const p = JSON.parse(JSON.stringify({S}.plan())), t = p.tracks.find((x) => x.emitter.type === 'series'), e = t?.emitter, s = {{labels: {S}.score().bars.map((b) => b.label)}}; if (!t) return; {spot}; const dt = new DataTransfer(); dt.items.add(new File([JSON.stringify(p)], 'odd.json')); const i = document.getElementById('importtake'); i.files = dt.files; document.getElementById('toast').textContent = ''; i.dispatchEvent(new Event('change'));")
                    time.sleep(0.5)
                    if js(sid, f"return {S}.plan().tracks.some((x) => x.emitter.type === 'series')"):
                        msg = js(sid, "return document.getElementById('toast').textContent")
                        need("no sound bogus here" in msg, f"{key}: a variant or region in an unknown sound is refused in words ({msg})")
                        need(js(sid, f"return [{S}.state().take, document.getElementById('take').options.length]") == before, f"{key}: that take file leaves the page as it was")
                # a source's times are read in their own unit, and an unknown one is refused.
                got = js(sid, """const done = arguments[arguments.length - 1]; import('./sources.js').then(({timeLabels: f}) => {
                  const v = (units, calendar) => ({units, attributes: calendar ? {calendar} : {}}), or = (g) => { try { return g(); } catch (e) { return 'refused'; } };
                  done([f(v('days since 2010-01-01'), [0, 59, 365]), f(v('hours since 2026-10-16 12:00:00'), [0, 6, 360]), f(v('minutes since 2020-01-01T00:00Z'), [0, 1440]),
                    f(v('seconds since 2020-01-01 00:00:00'), [0, 30 * 60]), f(v('days since 2020-02-28'), [0, 1, 2]), f(v('days since 2020-01-01'), [0, 0.5]),
                    ...['months since 2020-01-01', 'days since 2020-01-01 00:00 -7:00', 'days', 'constructor since 2020-01-01'].map((u) => or(() => f(v(u), [0, 1]))), or(() => f(v('days since 2020-01-01', 'noleap'), [0])), or(() => f(v('days since 2020-01-01'), [NaN]))]); }, (e) => done(String(e)));""", asynch=True)
                need(got == [["2010-01-01", "2010-03-01", "2011-01-01"], ["2026-10-16T12:00Z", "2026-10-16T18:00Z", "2026-10-31T12:00Z"], ["2020-01-01", "2020-01-02"], ["2020-01-01T00:00Z", "2020-01-01T00:30Z"], ["2020-02-28", "2020-02-29", "2020-03-01"], ["2020-01-01T00:00Z", "2020-01-01T12:00Z"]] + ["refused"] * 6, f"{key}: times are read in their own unit ({got})")
                # a take from a newer format is refused in words, and the page stays as it was.
                js(sid, "const dt = new DataTransfer(); dt.items.add(new File(['{\"schema\": \"sg-take/99\", \"made_with\": \"Topophone 9.0.0\"}'], 'newer.json')); const i = document.getElementById('importtake'); i.files = dt.files; i.dispatchEvent(new Event('change'));")
                time.sleep(0.5)
                msg = js(sid, "return document.getElementById('toast').textContent")
                need("newer version" in msg and "Topophone 9.0.0" in msg and "sg-take/4" in msg, f"{key}: a newer take is refused in words ({msg})")
                need(js(sid, f"return [{S}.state().take, document.getElementById('take').options.length]") == before, f"{key}: a newer take file leaves the page as it was")
                need(js(sid, "return /^\\d+\\.\\d+\\.\\d+$/.test(document.getElementById('ver').textContent)"), f"{key}: the page shows its version")
                # unloading the first layer leaves the next tracks' notes on their own lanes.
                js(sid, f"{S}.toggle('{L}')")
                lanes = js(sid, "return [...document.querySelectorAll('.track')].map((t) => t.querySelectorAll('.lane svg .dronemark, .lane svg .texmark, .lane svg .hitmark, .lane svg .notemark').length)")
                need(all(n > 0 for n in lanes), f"{key}: every loaded track draws its events after an unload ({lanes})")
                js(sid, f"{S}.toggle('{L}')")
                # M9 + H3: switch pack from the Map tab after playing, then play the new pack.
                js(sid, f"{S}.tab('map')")
                other = next(x["id"] for x in CAT["entries"] if x["id"] != e["id"] and any(p["kind"] == "take/1" for p in x.get("plans", [])))
                js(sid, f"{S}.openPack('{other}')")
                need(wait(sid, f"{S}.ready && {S}.state().entry === '{other}'", 60), f"{key}: switched pack to {other}")
                need(js(sid, f"return {S}.mapSites()") > 0, f"{key}: the Map redraws for the new pack")
                js(sid, "[...document.querySelectorAll('#mapstyle input[type=checkbox]')][0]?.click()")
                js(sid, f"{S}.play().then(arguments[0], (e) => arguments[0](String(e)))", asynch=True)
                time.sleep(0.5)
                need(js(sid, f"return {S}.state()")["playing"], f"{key}: Play works after a pack switch")
                js(sid, f"{S}.play()")
                # a track that reads no field (a kernel) selects cleanly.
                kt = js(sid, "return (window.__studio && document.querySelectorAll('.track').length) ? null : null")
                for tid in js(sid, f"return {S}.state().tracks"):
                    msg = js(sid, f"try {{ return {S}.selectTrack('{tid}'); }} catch (e) {{ return 'THROW ' + e; }}")
                    need(not str(msg).startswith("THROW"), f"{other}: selecting track {tid} ({msg})")
                js(sid, f"{S}.tab('studio')")
                js(sid, f"{S}.openPack('{e['id']}')")
                wait(sid, f"{S}.ready && {S}.state().entry === '{e['id']}'", 60)
                js(sid, f"{S}.play()")
                r["final"] = js(sid, f"return {S}.state()")
                r["errors"] = js(sid, f"return {S}.diag.errors")
            res[key] = r
        if dpr == 1:
            # keys answer anywhere, tracks reorder, the take's level, and
            # the Sources tab weaves any source in, each by data from the Sources index.
            ids = [x for x in TAKES if x in PACKS]
            idx = json.loads((WEB / "data/sources_index.json").read_text(encoding="utf-8"))
            for pk in ids:
                call("POST", f"/session/{sid}/url", {"url": f"http://127.0.0.1:{PORT}/studio.html?pack={pk}"})
                if not need(wait(sid, f"{S} && {S}.ready && document.querySelectorAll('.track').length > 0", 120), f"{pk}: opened for the 11-29 checks"):
                    continue
                js(sid, "document.getElementById('hide').focus()"); keys(sid, "h"); time.sleep(0.3)
                need(js(sid, "return document.getElementById('hide').checked"), f"{pk}: H works with focus on the Hide box")
                keys(sid, "h"); time.sleep(0.3); blur(sid)
                vis = js(sid, f"return {S}.state().tracks")
                if len(vis) > 1:
                    need(js(sid, f"return {S}.move('{vis[-1]}', -1)") and js(sid, f"return {S}.state().tracks")[-2] == vis[-1], f"{pk}: a track moves up")
                    need(js(sid, f"return {S}.scoreEquals()"), f"{pk}: after a move, page score = engine score")
                    js(sid, f"{S}.undo()"); need(js(sid, f"return {S}.state().tracks") == vis, f"{pk}: Undo puts the track back")
                # a field with one value per step lays down as notes, one centred voice.
                step_f = next((f["name"] for f in js(sid, f"return {S}.fieldInfo()") if f.get("voices") is None), None)
                if step_f:
                    n0 = len(js(sid, f"return {S}.state().tracks"))
                    js(sid, f"{S}.add('{step_f}', 'notes')")
                    st = js(sid, f"return {S}.state()")
                    tid = st["tracks"][-1] if len(st["tracks"]) == n0 + 1 else None
                    need(tid and js(sid, f"return {S}.track('{tid}').emitter.type") == "series" and js(sid, f"return {S}.scoreEquals()"), f"{pk}: step field {step_f} laid down as notes ({js(sid, f'return {S}.log().slice(0, 1)')})")
                    if tid:
                        # Carry holds repeated pitches, so never more notes than Strike, and the score is the engine's.
                        before = js(sid, f"return {S}.score().notes.length")
                        js(sid, f"{S}.op([{{op: 'add', path: '/tracks/@{tid}/emitter/tie', value: true}}], 'carry')")
                        after = js(sid, f"return {S}.score().notes.length")
                        need(js(sid, f"return {S}.track('{tid}').emitter.tie") is True and after <= before and js(sid, f"return {S}.scoreEquals()"), f"{pk}: Carry on {tid} ({before} -> {after} notes)")
                        print(f"{pk}: carry {before} -> {after} notes", file=sys.stderr)
                        js(sid, f"{S}.undo()")
                        # Plays as: drone and back keep the track's id and place.
                        js(sid, f"{S}.selectTrack('{tid}')"); js(sid, f"{S}.dock('sound')")
                        who = js(sid, f"return {S}.track('{tid}').name") or tid
                        # With timing set: a drone takes no jitter, so the switch clears it in the same edit.
                        js(sid, f"{S}.op([{{op: 'add', path: '/tracks/@{tid}/jitter', value: {{seconds: {{fixed: 0.02}}}}}}], 'timing')")
                        need(js(sid, f"return {S}.track('{tid}').jitter?.seconds?.fixed") == 0.02, f"{pk}: timing set on {tid} before the switch")
                        js(sid, f"{S}.pick({json.dumps(who + ' plays as')}, 'Drone')")
                        need(js(sid, f"return {S}.track('{tid}').emitter.type") == "hold" and js(sid, f"return {S}.track('{tid}').jitter ?? null") is None and js(sid, f"return {S}.state().tracks")[-1] == tid and js(sid, f"return {S}.scoreEquals()"), f"{pk}: {tid} plays as a drone in place, its timing cleared")
                        js(sid, f"{S}.pick({json.dumps(who + ' plays as')}, 'Notes')")
                        need(js(sid, f"return {S}.track('{tid}').emitter.type") == "series", f"{pk}: and back to notes")
                        js(sid, f"{S}.undo()"); js(sid, f"{S}.undo()"); js(sid, f"{S}.undo()")
                    js(sid, f"{S}.undo()")
                # Play never waits for the level: a take opened under a new name starts before it is
                # measured, at the quiet first level, and the status bar shows how far the measure is.
                fresh = js(sid, f"""const done = arguments[arguments.length - 1], S = {S};
                  (async () => {{ const was = S.state().take, notMine = () => !(S.level().take || '').startsWith(S.state().take + '@');
                    if (S.state().playing) await S.play();
                    await S.importPlan(S.plan()); const seen = [], iv = setInterval(() => {{ const b = document.getElementById('busy'); if (!b.hidden) seen.push(b.textContent.trim()); }}, 20);
                    const t = performance.now(); await S.play(); const ms = performance.now() - t, early = notMine(), now0 = S.level().now;
                    while (notMine() && performance.now() - t < 120000) await new Promise((r) => setTimeout(r, 30));
                    await new Promise((r) => setTimeout(r, 200)); clearInterval(iv); const l = S.level(); await S.play();
                    document.getElementById('take').value = was; document.getElementById('take').dispatchEvent(new Event('change'));
                    done({{ ms, early, now0, now: l.now, makeup: l.makeup, measured: performance.now() - t, seen, jobs: S.progress().length, back: S.state().take === was, total: l.ms }}); }})().catch((x) => done(String(x)));""", asynch=True)
                ok_f = isinstance(fresh, dict)
                need(ok_f and fresh["ms"] < 3000 and fresh["back"], f"{pk}: Play starts without waiting for the level ({fresh})")
                need(ok_f and (not fresh["early"] or abs(fresh["now"] - fresh["makeup"]) < 1e-6), f"{pk}: a take that started before its level settles on it ({fresh})")
                pcts = [int(x.rsplit(" ", 1)[1][:-1]) for x in fresh["seen"] if x.startswith("Measuring") and x.endswith("%")] if ok_f else []
                need(pcts == sorted(pcts) and (pcts or not ok_f or fresh["total"] < 800), f"{pk}: the measure shows a percentage that never runs back ({pcts[:12]})")
                print(f"{pk}: fresh play {fresh['ms'] if ok_f else fresh} ms, early {ok_f and fresh['early']}, measured in {ok_f and fresh['total']} ms, {len(pcts)} percentages")
                js(sid, f"{S}.play().then(arguments[0], (e) => arguments[0](String(e)))", asynch=True); time.sleep(1.0)
                wait(sid, f"{S}.level().take && {S}.level().take.startsWith({S}.state().take + '@')", 120)
                lv = js(sid, f"return {S}.level()"); js(sid, f"{S}.play()")
                need(lv["take"] and 0.25 <= lv["makeup"] <= 12 and lv["rms95"] and lv["rms95"] > 0, f"{pk}: the take is measured for its level ({lv})")
                # Explain's words sit under the ruler and cover nothing (D225: they used to overlay
                # the ruler); off again, they are gone. The dock switches by key and widens; removing
                # a layer repaints no other.
                blur(sid)
                keys(sid, "e"); time.sleep(0.3)
                ex = js(sid, "const r = (id) => document.getElementById(id).getBoundingClientRect(); return {ruler: r('ruler').bottom, top: r('hudwords').top, bottom: r('hudwords').bottom, tracks: r('tracks').top, shown: !document.getElementById('hudwords').hidden}")
                keys(sid, "e"); time.sleep(0.2)
                need(ex["shown"] and ex["top"] >= ex["ruler"] - 1 and ex["tracks"] >= ex["bottom"] - 1 and js(sid, "return !document.getElementById('hudwords').hidden") is False, f"{pk}: Explain's words under the ruler, covering nothing ({ex})")
                # "Not said which way is up" (0.4.5, D187): a shipped pack's field says it in its describe
                # list only, never in the heading or Explain; that is for data of your own (test_own).
                ns = js(sid, f"""const S = {S}, was = S.state().sel.track, out = [];
                  for (const t of S.state().tracks) {{ const tr = S.track(t), f = tr.layer || tr.emitter.gate || tr.emitter.field; if (!f) continue;
                    S.selectTrack(t); out.push({{ t, way: S.way(f), head: document.getElementById('eda-h').textContent }}); }}
                  // A field the describe list says is not said (a pack whose shapers list fields), laid down as a track.
                  const nf = S.fields().find((f) => /^not said/.test(S.way(f))), n0 = S.state().tracks.length;
                  if (nf) {{ S.add(nf, 'notes'); out.push({{ t: nf, way: S.way(nf), head: document.getElementById('eda-h').textContent }}); }}
                  document.getElementById('explain').click(); const hud = document.getElementById('hudwords').textContent; document.getElementById('explain').click();
                  if (nf) S.undo(); const back = S.state().tracks.length === n0;
                  if (was) S.selectTrack(was); return {{ out, hud, nf, back }};""")
                need(ns["back"] and not any("not said" in o["head"] for o in ns["out"]) and "not said" not in ns["hud"], f"{pk}: a shipped pack's field is not said in its describe list only, never in the heading or Explain ({ns['nf']} {[o['head'] for o in ns['out'] if 'not said' in o['head']][:2]} {ns['hud'][:120]})")
                print(f"{pk}: {sum('not said' in o['way'] for o in ns['out'])} of {len(ns['out'])} heard fields not said in the describe list ({ns['nf'] or 'no listed field'} laid down), none in the heading")
                blur(sid); keys(sid, "2"); time.sleep(0.2)
                need(js(sid, f"return {S}.dock().sec") == "sound" and js(sid, "return !document.getElementById('ds-sound').hidden"), f"{pk}: key 2 shows the Sound section")
                wide = js(sid, f"return {S}.dock('sound', true)"); narrow = js(sid, f"return {S}.dock('transform', false)")
                need(wide["width"] >= 470 and narrow["width"] < 340 and narrow["heading"].startswith("Layer styling"), f"{pk}: the dock expands and narrows ({wide['width']:.0f} / {narrow['width']:.0f})")
                c0 = js(sid, f"return {S}.colors()")
                if len(c0["layers"]) >= 2:
                    js(sid, f"{S}.removeLayer('{c0['layers'][0][0]}')"); c1 = js(sid, f"return {S}.colors()")
                    need(all(dict(c0["layers"])[k] == v for k, v in c1["layers"]), f"{pk}: removing a layer repaints no other ({c0['layers']} -> {c1['layers']})")
                    js(sid, f"{S}.undo()")
                # voice family tiles, Strike, Carry, Follow and Swell, and a texture's pitched voice.
                st = js(sid, f"return {S}.state()")
                ser = next((t for t in st["tracks"] if js(sid, f"return {S}.track('{t}').emitter.type") == "series"), None)
                if ser:
                    js(sid, f"{S}.selectTrack('{ser}')"); js(sid, f"{S}.dock('sound')")
                    tr = js(sid, f"return {S}.track('{ser}')"); who = tr.get("name") or tr["id"]
                    ci = js(sid, f"return {S}.score().tracks.findIndex((t) => t.id === '{ser}')")
                    n0 = js(sid, f"return {S}.score().notes.filter((n) => n.track === {ci}).length")
                    need(js(sid, f"return {S}.pick({json.dumps(who + ' articulation')}, 'Swell')"), f"{pk}: Swell is a picture to press")
                    sw = js(sid, f"return {S}.score().notes.filter((n) => n.track === {ci})")
                    need(len(sw) == n0 and all(n.get("attack", 0) > 0 for n in sw) and js(sid, f"return {S}.scoreEquals()"), f"{pk}: Swell gives every note of {ser} an attack ({len(sw)} of {n0})")
                    js(sid, f"{S}.pick({json.dumps(who + ' articulation')}, 'Carry')")
                    nc = js(sid, f"return {S}.score().notes.filter((n) => n.track === {ci}).length")
                    # Follow: Carry with each held note's level moving to every step's velocity.
                    need(js(sid, f"return {S}.pick({json.dumps(who + ' articulation')}, 'Follow')"), f"{pk}: Follow is a picture to press")
                    fo = js(sid, f"return {S}.score().notes.filter((n) => n.track === {ci})")
                    need(len(fo) == nc and js(sid, f"return {S}.track('{ser}').emitter.glide") is True and js(sid, f"return {S}.scoreEquals()")
                         and all(len(n["levels"]) >= 2 and abs(n["levels"][0][1] - n["vel"]) < 1e-12 for n in fo if "levels" in n),
                         f"{pk}: Follow keeps Carry's {nc} notes and gives held ones a level path")
                    js(sid, f"{S}.pick({json.dumps(who + ' articulation')}, 'Strike')")
                    ns = js(sid, f"return {S}.score().notes.filter((n) => n.track === {ci}).length")
                    need(nc <= n0 and ns == n0 and js(sid, f"return {S}.track('{ser}').emitter.tie") in (None, False) and js(sid, f"return {S}.track('{ser}').emitter.glide") in (None, False), f"{pk}: Carry {nc} <= Strike {ns} = {n0}")
                    k0 = tr["kind"]
                    need(js(sid, f"return {S}.pick({json.dumps(who + ' voice family')}, 'Struck')") or k0 in ("marimba", "bell", "epiano"), f"{pk}: the Struck tile is there")
                    k1 = js(sid, f"return {S}.track('{ser}').kind")
                    need(js(sid, f"return {S}.scoreEquals()") and (k1 != k0 or k0 in ("marimba", "bell", "epiano")), f"{pk}: a family tile changes the voice ({k0} -> {k1})")
                    for _ in range(5): js(sid, f"{S}.undo()")
                    need(js(sid, f"return {S}.track('{ser}')") == tr, f"{pk}: Undo restores the track after the S3 edits")
                    # A sampled voice outside the core: picked, it loads and sounds (once, the first pack).
                    if not LAZY_DONE:
                        LAZY_DONE.append(pk)
                        js(sid, "performance.setResourceTimingBufferSize(4000)")  # the browser keeps 250 by default, and this pack fills it
                        need(js(sid, f"return {S}.pick({json.dumps(who + ' voice family')}, 'Held')") or js(sid, f"return {S}.track('{ser}').kind") in ("sine", "pad", "violins"), f"{pk}: the Held tile is there")
                        need(js(sid, f"return {S}.pick({json.dumps(who + ' voice')}, 'Violins')"), f"{pk}: Violins is a voice to pick")
                        r = js(sid, f"const done = arguments[arguments.length - 1]; {S}.offline(22050, 8, false).then(done, (e) => done({{err: String(e)}}));", asynch=True, timeout=600)
                        nv = js(sid, "return performance.getEntriesByType('resource').filter((x) => /samples\\/violins_/.test(x.name)).length")
                        print(f"{pk}: sampled voice loaded when picked, {nv} files")
                        need("err" not in r and max(r["env"]) > 1e-4 and nv > 0 and js(sid, f"return {S}.scoreEquals()"), f"{pk}: Violins load when picked ({nv} files) and the take renders ({r.get('err') or round(max(r['env']), 4)})")
                        for _ in range(2):  # one or two edits: the family tile may already be Held
                            if js(sid, f"return {S}.track('{ser}')") == tr: break
                            js(sid, f"{S}.undo()")
                        need(js(sid, f"return {S}.track('{ser}')") == tr, f"{pk}: Undo restores the track after the voice pick")
                    # S2 controls: pitch order, stagger, the take's play window, a slower pace.
                    # On a series track with more than one voice (the studio offers both only there):
                    # the first series track when it has several, else the first that does.
                    fvoices = {f["name"]: f["voices"] for f in js(sid, f"return {S}.fieldInfo()")}
                    nvo = lambda tid, sid=sid, fvoices=fvoices: fvoices.get(js(sid, f"return {S}.track('{tid}').emitter.gate || null")) or 1
                    sers = [t for t in st["tracks"] if js(sid, f"return {S}.track('{t}').emitter.type") == "series"]
                    mv = ser if nvo(ser) > 1 else next((t for t in sers if nvo(t) > 1), None)
                    if mv is None:
                        not_applicable(f"{pk}: pitch order and stagger (no multi-voice track)")
                    elif js(sid, f"return !!{S}.track('{mv}').emitter.register"):
                        trm = js(sid, f"return {S}.track('{mv}')"); whom = trm.get("name") or trm["id"]
                        js(sid, f"{S}.selectTrack('{mv}')"); js(sid, f"{S}.dock('sound')")
                        o0 = js(sid, f"return {S}.track('{mv}').emitter.register.order")
                        want = "lat" if o0 != "lat" else "lon"
                        need(js(sid, f"return {S}.pick({json.dumps(whom + ' pitch order')}, {json.dumps('South to north' if want == 'lat' else 'West to east')})")
                             and js(sid, f"return {S}.track('{mv}').emitter.register.order") == want and js(sid, f"return {S}.scoreEquals()"), f"{pk}: pitch order picks {want}")
                        ok = js(sid, f"const r = document.querySelector('[aria-label={json.dumps(whom + ' stagger')}]'); if (!r) return false; r.value = '0.5'; r.dispatchEvent(new Event('change')); return true")
                        need(ok and abs(js(sid, f"return {S}.track('{mv}').emitter.stagger") - 0.5) < 1e-9 and js(sid, f"return {S}.scoreEquals()"), f"{pk}: Stagger sets 0.5")
                        for _ in range(2): js(sid, f"{S}.undo()")
                        need(js(sid, f"return {S}.track('{mv}')") == trm, f"{pk}: Undo restores the track after pitch order and stagger")
                        print(f"{pk}: pitch order and stagger checked on {mv}", file=sys.stderr)
                    else:
                        not_applicable(f"{pk}: pitch order and stagger ({mv} has no register)")
                    # The window: a take that has one plays all on the first press; then the loop's span is kept.
                    win0 = js(sid, f"return {S}.plan().clock.play || null")
                    loop0 = js(sid, "return [document.getElementById('loopa').value, document.getElementById('loopb').value]")
                    rv0 = js(sid, f"return {S}.state().rev")  # moving the loop is an edit too (D200): undo what was made
                    if win0:
                        js(sid, "document.getElementById('window').click()")
                        need(js(sid, f"return {S}.plan().clock.play || null") is None, f"{pk}: Play all clears the window {win0}")
                    nb = js(sid, f"return {S}.score().bars.length")
                    js(sid, "const a = document.getElementById('loopa'), b = document.getElementById('loopb'); b.value = String(Math.floor(%d * 0.6)); b.dispatchEvent(new Event('change')); a.value = String(Math.floor(%d * 0.2)); a.dispatchEvent(new Event('change'))" % (nb, nb))
                    js(sid, "document.getElementById('window').click()")
                    win = js(sid, f"return {S}.plan().clock.play || null")
                    nw = js(sid, f"return {S}.score().bars.length")
                    need(win and 0 < nw < nb and js(sid, "return document.getElementById('window').getAttribute('aria-pressed')") == "true" and js(sid, f"return {S}.scoreEquals()"), f"{pk}: the window keeps {nw} of {nb} bars ({win})")
                    js(sid, "document.getElementById('window').click()")
                    need(js(sid, f"return {S}.score().bars.length") == nb, f"{pk}: Play all restores the {nb} bars")
                    n_win = js(sid, f"return {S}.state().rev") - rv0
                    need(n_win >= (3 if win0 else 2), f"{pk}: the window's edits are in the log ({n_win})")
                    for _ in range(n_win): js(sid, f"{S}.undo()")
                    need(js(sid, f"return {S}.plan().clock.play || null") == win0, f"{pk}: Undo restores the take's own window ({win0})")
                    js(sid, "const [x, y] = arguments[0]; const a = document.getElementById('loopa'), b = document.getElementById('loopb'); b.value = y; b.dispatchEvent(new Event('change')); a.value = x; a.dispatchEvent(new Event('change'))", [loop0])
                    print(f"{pk}: S2 controls checked, window {nw} of {nb} bars")
                    # Measures: the stepper, the readout, snapping, notes a measure, one value a measure, undo.
                    doc0 = js(sid, f"return {S}.plan()")
                    rv5 = js(sid, f"return {S}.state().rev")
                    click = lambda label, sid=sid: js(sid, "const b = [...document.querySelectorAll('button')].find((x) => x.getAttribute('aria-label') === arguments[0]); if (!b || b.disabled) return false; b.focus(); b.click(); return true", [label])
                    n_ed = 0
                    if "measure_steps" not in doc0["clock"] and nb >= 12:
                        need(js(sid, "return [...document.querySelectorAll('#presets button')].filter((b) => /Measure/.test(b.textContent)).every((b) => b.disabled)"), f"{pk}: measure transforms are off with no measures")
                        for want in (2, 3):
                            need(click("More steps a measure"), f"{pk}: More steps a measure works"); n_ed += 1
                        need(js(sid, f"return {S}.plan().clock.measure_steps") == 3 and js(sid, f"return {S}.scoreEquals()"), f"{pk}: three steps a measure, page equals engine")
                        need(js(sid, "return document.activeElement?.getAttribute('aria-label')") == "More steps a measure", f"{pk}: focus stays on the measure button")
                        need("measure " in js(sid, "return document.getElementById('now').textContent") and "3 steps" in js(sid, "return document.querySelector('#measure output').textContent"), f"{pk}: the readout says the measure")
                        # The table's first played step sets where the measures start.
                        off = js(sid, f"return {S}.measure().off")
                        js(sid, "const a = document.getElementById('loopa'), b = document.getElementById('loopb'); b.value = b.max; b.dispatchEvent(new Event('change')); a.value = '0'; a.dispatchEvent(new Event('change')); a.value = '4'; a.dispatchEvent(new Event('change')); b.value = '7'; b.dispatchEvent(new Event('change'))")
                        a, b_ = int(js(sid, "return document.getElementById('loopa').value")), int(js(sid, "return document.getElementById('loopb').value"))
                        need((a + off) % 3 == 0 and (b_ + off) % 3 == 2 and a < b_, f"{pk}: the loop snaps to measures ({a} to {b_}, offset {off})")
                        js(sid, "const a = document.getElementById('loopb'); a.value = String(Number(a.value) + 1); a.dispatchEvent(new Event('change'))")
                        b2 = int(js(sid, "return document.getElementById('loopb').value"))
                        need(b2 == min(nb - 1, b_ + 3), f"{pk}: one arrow step moves the loop's end a measure ({b_} to {b2})")
                        click("Snap to measures")
                        js(sid, "const a = document.getElementById('loopb'); a.value = String(Number(a.value) - 1); a.dispatchEvent(new Event('change'))")
                        need(int(js(sid, "return document.getElementById('loopb').value")) == b2 - 1, f"{pk}: with Snap off the loop's end moves one step")
                        click("Snap to measures")
                        js(sid, f"{S}.selectTrack('{ser}')"); js(sid, f"{S}.dock('sound')")
                        if "fixed" in (tr["emitter"].get("count") or {}):
                            n0 = js(sid, f"return {S}.score().notes.filter((n) => n.track === {ci}).length")
                            if js(sid, f"return {S}.pick({json.dumps(who + ' notes per measure')}, '8')"): n_ed += 1
                            n1 = js(sid, f"return {S}.score().notes.filter((n) => n.track === {ci}).length")
                            need(n1 > n0 and js(sid, f"return {S}.track('{ser}').emitter.sub_steps") >= 8 and js(sid, f"return {S}.scoreEquals()"), f"{pk}: eight notes a measure ({n0} to {n1})")
                        lay5 = tr.get("layer")
                        if lay5:
                            js(sid, f"{S}.select('{lay5}')"); st5 = js(sid, f"return {S}.plan().layers.find((l) => l.id === '{lay5}').steps")
                            js(sid, f"{S}.preset('Measure mean')"); n_ed += 1
                            st6 = js(sid, f"return {S}.plan().layers.find((l) => l.id === '{lay5}').steps")
                            need(st6 and st6[0]["op"] == "measure" and js(sid, f"return {S}.scoreEquals()"), f"{pk}: Measure mean sets the layer ({st6})")
                            ln = js(sid, f"return {S}.plan().layers.find((l) => l.id === '{lay5}').name") or lay5
                            if js(sid, f"return {S}.pick({json.dumps(ln + ' measure with a gap')}, 'Uses what is there')"): n_ed += 1
                            need(js(sid, f"return {S}.plan().layers.find((l) => l.id === '{lay5}').steps")[0].get("min_count") == 1, f"{pk}: a measure with a gap can use what is there")
                        n_all = js(sid, f"return {S}.state().rev") - rv5  # the loop's moves are edits too (D200)
                        need(n_all >= n_ed, f"{pk}: the measures' edits are in the log ({n_all} of at least {n_ed})")
                        for _ in range(n_all): js(sid, f"{S}.undo()")
                        need(js(sid, f"return {S}.plan()") == doc0, f"{pk}: Undo restores the take after the measures")
                        js(sid, "const [x, y] = arguments[0]; const a = document.getElementById('loopa'), b = document.getElementById('loopb'); a.value = '0'; a.dispatchEvent(new Event('change')); b.value = y; b.dispatchEvent(new Event('change')); a.value = x; a.dispatchEvent(new Event('change'))", [loop0])
                        js(sid, f"{S}.selectTrack('{ser}')"); js(sid, f"{S}.dock('sound')")
                        print(f"{pk}: measures checked, {n_ed} edits undone")
                    # The level is measured again on Play after an edit (never on the edit itself), so a
                    # louder voice never clips. The first series track gets each struck voice in turn; Play
                    # measures it; the output stays under the ceiling.
                    doc1 = js(sid, f"return {S}.plan()")
                    js(sid, f"{S}.selectTrack('{ser}')"); js(sid, f"{S}.dock('sound')")
                    nmv = js(sid, f"return {S}.plan().tracks.find((t) => t.id === '{ser}').name") or ser
                    if js(sid, f"return {S}.level().take") and js(sid, f"return {S}.pick({json.dumps(nmv + ' voice family')}, 'Struck')"):
                        rev1 = js(sid, f"return {S}.level().take")
                        was_playing = js(sid, f"return {S}.state().playing")
                        if not was_playing:
                            js(sid, f"{S}.play().then(arguments[0], (e) => arguments[0](String(e)))", asynch=True)
                        # The measure of this edit, not one still running for an earlier edit.
                        settled = wait(sid, f"{S}.level().take === {S}.state().take + '@' + {S}.state().rev", 60)
                        if not was_playing:
                            js(sid, f"{S}.play().then(arguments[0], (e) => arguments[0](String(e)))", asynch=True)
                        pk_out = js(sid, f"const d = arguments[arguments.length - 1]; {S}.offline(22050, 8).then((r) => d(r.peak), (e) => d('ERR ' + e));", asynch=True, timeout=120)
                        need(settled and js(sid, f"return {S}.level().take") != rev1 and isinstance(pk_out, float) and pk_out < 0.97, f"{pk}: a louder voice is measured again and stays under the ceiling ({rev1}, {pk_out})")
                        print(f"{pk}: level after an edit checked, peak {pk_out}")
                    while js(sid, f"return {S}.plan()") != doc1:
                        js(sid, f"{S}.undo()")
                    # Octave: the whole track down, then back as written, which removes the key.
                    oct0 = js(sid, f"return {S}.plan()")
                    js(sid, f"{S}.selectTrack('{ser}')"); js(sid, f"{S}.dock('sound')")
                    nm = js(sid, f"return {S}.plan().tracks.find((t) => t.id === '{ser}').name") or ser
                    # One octave from where the track starts (up, or down from the top), then back.
                    ov0 = js(sid, f"return {S}.plan().tracks.find((t) => t.id === '{ser}').octave ?? 0")
                    ov1 = ov0 + 1 if ov0 < 4 else ov0 - 1
                    cap_ = lambda k: f"+{k}" if k > 0 else str(k).replace("-", "\u2212")
                    moved = js(sid, f"return {S}.pick({json.dumps(nm + ' octave')}, {json.dumps(cap_(ov1))})")
                    got = js(sid, f"return {S}.plan().tracks.find((t) => t.id === '{ser}').octave ?? null")
                    need(moved and got == (ov1 or None) and js(sid, f"return {S}.scoreEquals()"), f"{pk}: Octave {cap_(ov1)} moves the track from {ov0} ({moved}, {got})")
                    js(sid, f"{S}.pick({json.dumps(nm + ' octave')}, {json.dumps(cap_(ov0))})")
                    need(js(sid, f"return {S}.plan()") == oct0, f"{pk}: Octave {cap_(ov0)} (where it started) leaves no key behind")
                    js(sid, f"{S}.undo()"); js(sid, f"{S}.undo()")
                    need(js(sid, f"return {S}.plan()") == oct0, f"{pk}: Undo restores the take after Octave")
                    print(f"{pk}: octave checked")
                    # no drop-down left in Sound; levels as chips that audition without an
                    # edit; the pitch top moves the top note; the pan arc writes spread and fixed.
                    need(js(sid, "return document.querySelectorAll('#ds-sound select').length") == 0, f"{pk}: no drop-down left in Sound")
                    em = tr["emitter"]
                    if (em.get("degree") or {}).get("bind"):
                        rev0 = js(sid, f"return {S}.state().rev")
                        need(js(sid, f"return {S}.pick({json.dumps(who + ' pitch levels')}, '5')"), f"{pk}: pitch levels 5 is a button")
                        nch = js(sid, "return [...document.querySelectorAll('#ds-sound .lvchips')][0]?.querySelectorAll('button').length")
                        need(nch == 5 and js(sid, f"return {S}.track('{ser}').emitter.degree.bind.levels") == 5, f"{pk}: five level chips for five levels ({nch})")
                        js(sid, "[...document.querySelectorAll('#ds-sound .lvchips button')][2].click()"); time.sleep(0.4)
                        need(js(sid, f"return {S}.state().rev") == rev0 + 1, f"{pk}: hearing a level makes no edit")
                        js(sid, f"{S}.undo()")
                        hi0 = em["degree"]["bind"]["range"][1]; top0 = max([n["midi"] for n in js(sid, f"return {S}.score().notes.filter((n) => n.track === {ci})")] or [0])
                        js(sid, f"{S}.op([{{op: 'replace', path: '/tracks/@{ser}/emitter/degree/bind/range/1', value: {max(0, hi0 - 4)}}}], 'top down')")
                        top1 = max([n["midi"] for n in js(sid, f"return {S}.score().notes.filter((n) => n.track === {ci})")] or [0])
                        need(top1 < top0 or hi0 < 4, f"{pk}: Highest down four degrees lowers the top note ({top0} -> {top1})")
                        js(sid, f"{S}.undo()")
                        # Curve (bind.curve): Lift low raises the low pitches' place; the page's copy of the
                        # binding (transfer chart, level bars) agrees with the engine; Straight drops the key.
                        d0 = [n["midi"] for n in js(sid, f"return {S}.score().notes.filter((n) => n.track === {ci})")]
                        need(js(sid, f"return {S}.pick({json.dumps(who + ' pitch curve')}, 'Lift low')") and js(sid, f"return {S}.track('{ser}').emitter.degree.bind.curve") == 0.5
                             and js(sid, f"return {S}.scoreEquals()"), f"{pk}: Lift low sets the pitch curve to 0.5")
                        d1 = [n["midi"] for n in js(sid, f"return {S}.score().notes.filter((n) => n.track === {ci})")]
                        need(len(d0) == len(d1) and sum(d1) >= sum(d0) and d1 != d0 or len(set(d0)) < 2, f"{pk}: Lift low raises the pitches ({sum(d0)} -> {sum(d1)})")
                        js(sid, f"{S}.pick({json.dumps(who + ' pitch curve')}, 'Straight')")
                        need("curve" not in js(sid, f"return {S}.track('{ser}').emitter.degree.bind"), f"{pk}: Straight leaves no curve")
                        for _ in range(2): js(sid, f"{S}.undo()")
                        need(js(sid, f"return {S}.track('{ser}')") == tr, f"{pk}: Undo restores the track after the curve")
                    # A track already fixed off centre (Salt Spring's guitars) is spread first, so Fixed is a change.
                    pre = 1 if "fixed" in (js(sid, f"return {S}.track('{ser}').strip.pan") or {}) and js(sid, f"return {S}.pick({json.dumps(who + ' pan mode')}, 'Spread')") else 0
                    if js(sid, f"return {S}.pick({json.dumps(who + ' pan mode')}, 'Fixed')"):
                        pans = {n["pan"] for n in js(sid, f"return {S}.score().notes.filter((n) => n.track === {ci})")}
                        need(pans == {0}, f"{pk}: Fixed pan puts every note at the centre ({sorted(pans)[:3]})")
                        js(sid, f"{S}.pick({json.dumps(who + ' pan mode')}, 'Spread')")
                        pans = {n["pan"] for n in js(sid, f"return {S}.score().notes.filter((n) => n.track === {ci})")}
                        nv = js(sid, f"return {S}.score().tracks[{ci}]") 
                        need(len(pans) >= 2 or len({n["voice"] for n in js(sid, f"return {S}.score().notes.filter((n) => n.track === {ci})")}) < 2, f"{pk}: Spread 0.7 gives distinct pans ({len(pans)})")
                        js(sid, f"{S}.undo()"); js(sid, f"{S}.undo()")
                    for _ in range(pre): js(sid, f"{S}.undo()")
                    need(js(sid, f"return {S}.track('{ser}')") == tr, f"{pk}: Undo restores the track after the S4 edits")
                tex = next((t for t in st["tracks"] if js(sid, f"return {S}.track('{t}').emitter.type") == "kernel"), None)
                if tex:
                    js(sid, f"{S}.selectTrack('{tex}')"); js(sid, f"{S}.dock('sound')")
                    who = js(sid, f"return {S}.track('{tex}').name") or tex
                    js(sid, f"{S}.pick({json.dumps(who + ' voice family')}, 'Held')")
                    ci = js(sid, f"return {S}.score().tracks.findIndex((t) => t.id === '{tex}')")
                    mids = js(sid, f"return {S}.score().texture.filter((x) => x.track === {ci}).map((x) => x.midi)")
                    need(mids and all(isinstance(m, int) for m in mids) and js(sid, f"return {S}.scoreEquals()") and not js(sid, f"return {S}.diag.errors"), f"{pk}: a texture on a held voice holds a scale note ({mids[:2]})")
                    js(sid, f"{S}.undo()")
                # level bars count every value of the layer; R rests below a bar (one
                # edit, fewer notes); Undo brings them back.
                lb = js(sid, "return [...document.querySelectorAll('#levelbars .lbar')].length")
                lay = js(sid, f"return {S}.state().selLayer || null")
                if lb:
                    js(sid, f"{S}.dock('transform')")
                    tr5 = js(sid, "const b = document.querySelector('#levelbars .lbars'); return b && b.getAttribute('aria-label')")
                    ids = js(sid, f"return {S}.state().tracks")
                    tid5 = next((t for t in ids if js(sid, f"return {S}.track('{t}').layer") and js(sid, f"return {S}.track('{t}').emitter.type") == 'series'), None)
                    if tid5:
                        js(sid, f"{S}.select({S}.track('{tid5}').layer)"); js(sid, f"{S}.selectTrack('{tid5}')"); time.sleep(0.2)
                        ci5 = js(sid, f"return {S}.score().tracks.findIndex((t) => t.id === '{tid5}')")
                        n5 = js(sid, f"return {S}.score().notes.filter((n) => n.track === {ci5}).length")
                        bars = js(sid, "return [...document.querySelectorAll('#levelbars .lbar')].length")
                        js(sid, "const b = [...document.querySelectorAll('#levelbars .lbar')]; b[Math.min(2, b.length - 1)].focus()")
                        keys(sid, "r"); time.sleep(0.4)
                        n6 = js(sid, f"return {S}.score().notes.filter((n) => n.track === {ci5}).length")
                        need(bars >= 2 and js(sid, f"return {S}.track('{tid5}').when") and n6 < n5 and js(sid, f"return {S}.scoreEquals()"), f"{pk}: R on a level bar rests the track below it ({n5} -> {n6} notes, {bars} bars)")
                        need(js(sid, "return document.querySelectorAll('#levelbars .lbar.rest').length") >= 1, f"{pk}: resting levels draw hatched")
                        js(sid, f"{S}.undo()")
                        need(js(sid, f"return {S}.score().notes.filter((n) => n.track === {ci5}).length") == n5, f"{pk}: Undo brings the rested notes back")
                        need(js(sid, "return /over .* to /.test(document.querySelector('#levelbars .tcurve')?.getAttribute('aria-label') || '')"), f"{pk}: the transfer curve says its span")
                # the desk strip at 248 px with a fader in decibels; the voice browser by
                # keys; Pace; Before plays the take as loaded without an edit.
                hw = js(sid, "return document.querySelector('.track .ctl').getBoundingClientRect().width")
                need(abs(hw - 248) < 2, f"{pk}: the lane header is 248 px ({hw})")
                need("decibels" in (js(sid, "return document.querySelector('.track .fader input').getAttribute('aria-valuetext')") or "") or js(sid, "return document.querySelector('.track .fader input').disabled"), f"{pk}: the fader speaks in decibels")
                chip = js(sid, "const c = [...document.querySelectorAll('.track .vchip')].find((x) => !x.disabled); if (!c) return null; c.click(); return c.getAttribute('aria-label')")
                if chip:
                    time.sleep(0.3)
                    a0 = js(sid, "return document.querySelector('.vlist')?.getAttribute('aria-activedescendant')")
                    keys(sid, "\ue015"); time.sleep(0.2)
                    a1 = js(sid, "return document.querySelector('.vlist')?.getAttribute('aria-activedescendant')")
                    need(a0 and a1 and a0 != a1, f"{pk}: Down moves through the voice browser ({a0} -> {a1})")
                    keys(sid, "\ue00c"); time.sleep(0.3)
                    need(not js(sid, "return !!document.querySelector('.popover')") and js(sid, "return document.activeElement?.classList.contains('vchip')"), f"{pk}: Esc closes the browser and returns to the chip")
                    rv = js(sid, f"return {S}.state().rev")
                    js(sid, "document.querySelector('.track .vchip:not([disabled])').click()"); time.sleep(0.3); keys(sid, "\ue015"); keys(sid, "\ue007"); time.sleep(0.6)
                    need(js(sid, f"return {S}.state().rev") == rv + 1 and js(sid, f"return {S}.scoreEquals()"), f"{pk}: Enter in the browser sets the voice ({js(sid, f'return {S}.log().slice(0, 1)')})")
                    js(sid, f"{S}.undo()")
                sp0 = js(sid, f"return {S}.plan().clock.step_seconds")
                js(sid, "[...document.querySelectorAll('.pace button')].find((b) => b.getAttribute('aria-label') === 'Faster').click()"); time.sleep(0.4)
                sp1 = js(sid, f"return {S}.plan().clock.step_seconds")
                need(sp1 < sp0 and js(sid, f"return {S}.scoreEquals()"), f"{pk}: Faster shortens the step ({sp0} -> {sp1})")
                js(sid, f"{S}.op([{{op: 'replace', path: '/tracks/0/strip/mute', value: !{S}.plan().tracks[0].strip.mute}}], 'mute')")
                js(sid, f"{S}.play().then(arguments[0], (e) => arguments[0](String(e)))", asynch=True); time.sleep(0.6)
                rv = js(sid, f"return {S}.state().rev"); bf = js(sid, f"return {S}.before(true)")
                need(bf["on"] and bf["playing"] == bf["loaded"] and js(sid, f"return {S}.state().rev") == rv, f"{pk}: Before plays the take as loaded with no edit ({bf})")
                af = js(sid, f"return {S}.before(false)"); js(sid, f"{S}.play()")
                need(not af["on"] and af["playing"] == js(sid, f"return {S}.score().notes.length"), f"{pk}: After plays the take as it is now")
                js(sid, f"{S}.undo()"); js(sid, f"{S}.undo()")
                # The fade card (drawn points, Add at the playhead, Draw on the lane, a
                # field with a gate) and the pace card (drawn, its words); each edit keeps the page
                # score equal to the engine's. Undone after.
                ft = next((t for t in js(sid, f"return {S}.state().tracks") if js(sid, f"return {S}.track('{t}').emitter.type") in ("series", "hold", "pattern", "events")), None)
                if ft:
                    who = js(sid, f"const t = {S}.track('{ft}'); return t.name || t.id")
                    js(sid, f"{S}.selectTrack('{ft}'); {S}.dock('sound')"); time.sleep(0.3)
                    rv0 = js(sid, f"return {S}.state().rev")
                    need(js(sid, f"return {S}.pick({json.dumps(who + ' fade from')}, 'Drawn')"), f"{pk}: the fade card offers Drawn")
                    time.sleep(0.4)
                    fd = js(sid, f"return {S}.track('{ft}').strip.fade")
                    need(fd and len(fd["drawn"]["points"]) == 2 and js(sid, f"return {S}.scoreEquals()"), f"{pk}: Drawn writes two points ({fd})")
                    nb = js(sid, f"return {S}.score().bars.length")
                    js(sid, f"{S}.seekBar && {S}.seekBar({nb // 2})")
                    js(sid, "[...document.querySelectorAll('#sound button')].find((b) => b.textContent === 'Add a point at the playhead')?.click()"); time.sleep(0.4)
                    pts = js(sid, f"return {S}.track('{ft}').strip.fade.drawn.points")
                    need(len(pts) == 3 and abs(pts[1][1] - 1.0) < 1e-9, f"{pk}: Add puts a point on the line at the playhead ({pts})")
                    js(sid, "const r = document.querySelector('#sound [aria-label=\"Point 2 value\"]'); r.value = '0.5'; r.dispatchEvent(new Event('input')); r.dispatchEvent(new Event('change'));"); time.sleep(0.4)
                    pts = js(sid, f"return {S}.track('{ft}').strip.fade.drawn.points")
                    need(pts[1][1] == 0.5 and js(sid, f"return {S}.scoreEquals()"), f"{pk}: a point's value set from the keyboard ({pts})")
                    js(sid, "[...document.querySelectorAll('#sound button')].find((b) => b.textContent === 'Draw on the lane')?.click()")
                    lab = js(sid, f"""const lane = [...document.querySelectorAll('.track')].find((t) => t.dataset.id === '{ft}')?.querySelector('.lane') || document.querySelectorAll('.lane')[{js(sid, f"return {S}.state().tracks").index(ft)}];
                        const r = lane.getBoundingClientRect(); lane.dispatchEvent(new MouseEvent('click', {{ clientX: r.left + r.width * 0.2, clientY: r.top + r.height * 0.5, bubbles: true }})); return true""")
                    time.sleep(0.4)
                    pts = js(sid, f"return {S}.track('{ft}').strip.fade.drawn.points")
                    need(len(pts) == 4 and any(abs(v - 1.0) < 0.06 for _, v in pts[:2]) and js(sid, f"return {S}.scoreEquals()"), f"{pk}: Draw on the lane places a point by its height ({pts})")
                    js(sid, "[...document.querySelectorAll('#sound button')].find((b) => b.textContent === 'Draw on the lane')?.click()")
                    chips = js(sid, f"return [...document.querySelector('#sound [aria-label={json.dumps(who + ' fade from')}]').querySelectorAll('button')].map((b) => b.querySelector('.cap').textContent)")
                    fld = next((c for c in chips if c not in ("Off", "Drawn")), None)
                    if fld:
                        js(sid, f"{S}.pick({json.dumps(who + ' fade from')}, {json.dumps(fld)})"); time.sleep(0.4)
                        js(sid, f"{S}.pick({json.dumps(who + ' fade gate')}, 'Gate')"); time.sleep(0.4)
                        fd = js(sid, f"return {S}.track('{ft}').strip.fade")
                        need(fd.get("bind") and fd.get("gate") and fd["gate"]["close"] < fd["gate"]["open"] and js(sid, f"return {S}.scoreEquals()"), f"{pk}: a fade follows {fld} with a gate ({fd})")
                        # The domain is the field's middle 90%, inside its extremes.
                        xs = sorted(x for r in js(sid, f"return {S}.fieldValues({json.dumps(fd['bind']['field'])}).rows") for x in r["values"] if x is not None)
                        if len(xs) >= 20:
                            q = lambda p, xs=xs: xs[min(len(xs) - 1, int(p * (len(xs) - 1)))]
                            dm = fd["bind"]["domain"]
                            # A field whose middle 90% is one value keeps its extremes (a domain needs a width).
                            want = [q(0.05), q(0.95)] if q(0.95) > q(0.05) else [xs[0], xs[-1] if xs[-1] > xs[0] else xs[0] + 1]
                            need(abs(dm[0] - want[0]) < 1e-9 and abs(dm[1] - want[1]) < 1e-9 and fd["bind"]["range"] == [0.15, 1.6], f"{pk}: a bound fade starts on the field's 5th to 95th percentile, or its extremes when that has no width ({dm}, {want})")
                    # Brightness copies the fade at half its value (louder is brighter), with no gate.
                    fd = js(sid, f"return {S}.track('{ft}').strip.fade")
                    if fd and fd.get("bind"):
                        js(sid, "[...document.querySelectorAll('#sound button')].find((b) => b.textContent === 'Same as the fade')?.click()"); time.sleep(0.4)
                        br = js(sid, f"return {S}.track('{ft}').strip.bright")
                        need(br and br.get("bind", {}).get("field") == fd["bind"]["field"] and [round(x, 9) for x in br["bind"]["range"]] == [round(min(1, x / 2), 9) for x in fd["bind"]["range"]] and "gate" not in br and js(sid, f"return {S}.scoreEquals()"), f"{pk}: brightness follows the fade at half its value ({br})")
                        bi = js(sid, f"return {S}.score().tracks.findIndex((t) => t.id === '{ft}')")
                        bs = js(sid, f"const s = {S}.score(); return [...s.notes, ...s.drone].filter((n) => n.track === {bi}).map((n) => n.bright).filter((x) => x != null)")
                        need(bs and all(0 <= x <= 1 for x in bs) and len(set(round(x, 6) for x in bs)) > 1, f"{pk}: the track's notes or drones carry a brightness that moves ({bs[:5]})")
                    js(sid, "document.getElementById('hide').click()"); time.sleep(0.3)
                    # A choice that waits says why on its mark (its name for a screen reader and its
                    # tooltip), and pressed, in the Log, so every refusal is found in one place.
                    why = js(sid, "const b = [...document.querySelectorAll('#sound .waits')].find((x) => /cannot follow a field/.test(x.title + ' ' + x.getAttribute('aria-description'))); if (!b) return null; b.click(); return document.getElementById('toast').textContent")
                    need(why and "cannot follow a field" in why, f"{pk}: values hidden, the fade card says why it cannot follow a field")
                    js(sid, "document.getElementById('hide').click()"); time.sleep(0.3)
                    # The pace: drawn, slower at its second point; the take grows and the words say where.
                    d0 = js(sid, f"return {S}.score().duration")
                    js(sid, f"{S}.dock('transform')"); time.sleep(0.3)
                    need(js(sid, "return !document.querySelector('#harmony [data-fold=fader-pace], #harmony [data-fold=ends]') && !!document.querySelector('#ds-transform [data-fold=fader-pace]') && !!document.querySelector('#ds-transform [data-fold=ends]')"), f"{pk}: Pace and Opening and ending sit in Transform, not Harmony")
                    need(js(sid, f"return {S}.pick('Take pace from', 'Drawn')"), f"{pk}: the pace card offers Drawn"); time.sleep(0.4)
                    js(sid, "const r = document.querySelector('#ds-transform [aria-label=\"Point 2 value\"]'); r.value = '2'; r.dispatchEvent(new Event('input')); r.dispatchEvent(new Event('change'));"); time.sleep(0.5)
                    d1 = js(sid, f"return {S}.score().duration"); words = js(sid, "return [...document.querySelectorAll('#ds-transform .pacewords li')].map((l) => l.textContent)")
                    need(d1 > d0 and js(sid, f"return {S}.scoreEquals()") and any("times as long a step (slower)" in w for w in words), f"{pk}: a drawn pace lengthens the take and says where ({d0} -> {d1}, {words[:3]})")
                    need(js(sid, "return !!document.querySelector('#ds-transform svg.paceline line.calendar')"), f"{pk}: the pace line has the calendar's pace as a reference")
                    # The whole mix (0.4.5): a card at the foot of Transform holding the filter. Drawn, the
                    # score carries the line and its points read the corner; following a field with
                    # values hidden, the card says only how often it changes, with no hertz and no field list.
                    need(js(sid, "const c = document.querySelector('#ds-transform [data-fold=fader-mix]'); return !!c && c.querySelector('h3').textContent === 'Whole mix' && c.querySelector('h4').textContent === 'Filter' && c.querySelector('.hint').textContent.startsWith('A low-pass on everything you hear')"), f"{pk}: Transform has a Whole mix card holding the filter")
                    need(js(sid, f"return {S}.pick('Whole mix filter from', 'Drawn')"), f"{pk}: the whole-mix filter can be drawn"); time.sleep(0.4)
                    js(sid, "const r = document.querySelector('#ds-transform [aria-label=\"Whole mix filter points\"] [aria-label=\"Point 1 value\"]'); r.value = '0.3'; r.dispatchEvent(new Event('input')); r.dispatchEvent(new Event('change'));"); time.sleep(0.5)
                    mx = js(sid, f"return {{ mix: {S}.score().mix, vt: document.querySelector('#ds-transform [aria-label=\"Whole mix filter points\"] [aria-label=\"Point 1 value\"]')?.getAttribute('aria-valuetext'), eq: {S}.scoreEquals() }}")
                    need(mx["mix"] and mx["mix"]["filter"] and abs(mx["mix"]["filter"][0][1] - 0.3) < 1e-9 and mx["vt"] == "darker, 800 Hz" and mx["eq"], f"{pk}: a drawn whole-mix filter is in the score and its point reads the corner ({mx})")
                    made = js(sid, "return document.getElementById('plainbtn')?.title || ''")
                    need("the whole mix's filter, drawn" in made, f"{pk}: Data only names the drawn filter as made ({made[-160:]})")
                    mchips = js(sid, "return [...document.querySelector('#ds-transform [aria-label=\"Whole mix filter from\"]').querySelectorAll('button')].map((b) => b.querySelector('.cap').textContent)")
                    mf = next((c for c in mchips if c not in ("Off", "Drawn")), None)
                    if mf:
                        js(sid, f"{S}.pick('Whole mix filter from', {json.dumps(mf)})"); time.sleep(0.4)
                        js(sid, "document.getElementById('hide').click()"); time.sleep(0.4)
                        hid = js(sid, "const c = document.querySelector('#ds-transform [data-fold=fader-mix]'); return { text: c.textContent, chips: [...c.querySelector('[aria-label=\"Whole mix filter from\"]').querySelectorAll('button')].length }")
                        need("where is hidden while values are hidden" in hid["text"] and "Hz" not in hid["text"] and hid["chips"] <= 3, f"{pk}: values hidden, a filter that follows a field shows no hertz and no field list ({hid})")
                        js(sid, "document.getElementById('hide').click()"); time.sleep(0.4)
                    # The space (0.4.5 P1): a second fader in the Whole mix card, with a third mode that
                    # follows how busy the take is. The score carries its line; with values hidden the
                    # card says only how often it changes: no step label and no share of the data.
                    sp = js(sid, "const c = document.querySelector('#ds-transform [data-fold=fader-mix]'); const h = [...c.querySelectorAll('h4')].map((x) => x.textContent); const g = c.querySelector('[aria-label=\"Whole mix space from\"]'); return { h, caps: g ? [...g.querySelectorAll('button')].map((b) => b.querySelector('.cap').textContent) : [], hint: [...c.querySelectorAll('.hint')].map((x) => x.textContent) }")
                    need(sp["h"] == ["Filter", "Space"] and "Follows how busy the take is" in sp["caps"] and "More room when little is playing." in sp["hint"], f"{pk}: the Whole mix card holds a Space fader with a mode that follows how busy the take is ({sp})")
                    need(js(sid, f"return {S}.pick('Whole mix space from', 'Follows how busy the take is')"), f"{pk}: the space can follow how busy the take is"); time.sleep(0.5)
                    sx = js(sid, f"return {{ doc: {S}.plan().mix, line: {S}.score().mix?.space, eq: {S}.scoreEquals(), status: document.getElementById('status')?.textContent || '' }}")
                    need(sx["doc"].get("space", {}).get("density", {}).get("flip") is True and sx["line"] and sx["eq"], f"{pk}: a space from the take's density is in the take and its score, and the page equals the engine ({str(sx)[:300]})")
                    # A density written without its range (the engine's default, 0 to 1) draws the card.
                    js(sid, f"{S}.op([{{ op: 'replace', path: '/mix/space', value: {{ density: {{ flip: true }} }} }}], 'space with the default range')"); time.sleep(0.5)
                    dr = js(sid, "const c = document.querySelector('#ds-transform [data-fold=fader-mix]'); return c ? [...c.querySelectorAll('input[type=range]')].map((r) => `${r.getAttribute('aria-label')}=${r.value}`).filter((x) => / space /.test(x)) : []")
                    need(any(x.endswith("space lowest=0") for x in dr) and any(x.endswith("space highest=1") for x in dr) and js(sid, f"return {S}.scoreEquals()"), f"{pk}: a density with no range shows its default, 0 to 1 ({dr})")
                    js(sid, f"{S}.undo()"); time.sleep(0.4)
                    js(sid, "document.getElementById('hide').click()"); time.sleep(0.4)
                    labs = js(sid, f"return {S}.score().bars.map((b) => b.label)")
                    spw = js(sid, "return [...document.querySelector('#ds-transform [data-fold=fader-mix]').querySelectorAll('p.mute')].map((p) => p.textContent).find((t) => t.startsWith('The space')) || ''")
                    need("where is hidden while values are hidden" in spw and f"changes {max(0, len(sx['line']) - 1)} time{'' if len(sx['line']) == 2 else 's'}" in spw and not any(l in spw for l in labs) and "%" not in spw, f"{pk}: values hidden, the space from density says only how often it changes ({spw})")
                    js(sid, "document.getElementById('hide').click()"); time.sleep(0.4)
                    js(sid, f"{S}.undo()"); time.sleep(0.4)
                    need(not (js(sid, f"return {S}.plan().mix") or {}).get("space"), f"{pk}: Undo takes the space out")
                    # An opening and an ending, made; the data starts 4 s later, the last chord rings.
                    b0 = js(sid, f"return {S}.score().bars[0].t")
                    need(js(sid, f"return {S}.pick('Take opening', '4 s')"), f"{pk}: the Transform section offers an opening"); time.sleep(0.4)
                    need(js(sid, f"return {S}.pick('Take ending', '8 s')"), f"{pk}: the Transform section offers an ending"); time.sleep(0.4)
                    sc = js(sid, f"const s = {S}.score(); return {{ b0: s.bars[0].t, held: s.drone.filter((d) => d.track == null).map((d) => [d.t, d.dur]), dur: s.duration, end: s.bars.at(-1).t + s.bars.at(-1).dur }}")
                    need(abs(sc["b0"] - b0 - 4) < 1e-9 and any(abs(d[1] - 4) < 1e-9 for d in sc["held"]) and any(abs(d[0] - sc["end"]) < 1e-9 and abs(d[1] - 8) < 1e-9 for d in sc["held"]) and sc["dur"] >= sc["end"] + 8 and js(sid, f"return {S}.scoreEquals()"), f"{pk}: an opening moves the data 4 s later and an ending holds 8 s after it ({b0}, {sc})")
                    made = js(sid, "return document.getElementById('plainbtn')?.title || ''")
                    need("an opening, made from the harmony" in made and "an ending, made from the harmony" in made, f"{pk}: Data only names the opening and the ending as made ({made})")
                    for _ in range(js(sid, f"return {S}.state().rev") - rv0):
                        js(sid, f"{S}.undo()")
                    js(sid, f"{S}.dock('sound')")
                # Data only: a drawn fade is a made part; the button shows, and Data only plays
                # the take without it (as many notes as before the fade), with no edit.
                n0 = js(sid, f"return {S}.score().notes.length")
                need(js(sid, "return document.getElementById('plainbtn')?.hidden") is True, f"{pk}: no Data only on a take with no made part")
                js(sid, f"{S}.op([{{op: 'add', path: '/tracks/0/strip/fade', value: {{drawn: {{points: [[{S}.score().bars[0].label, 0.25]]}}}}}}], 'fade')")
                # A drawn pace too: the take's times then differ from Data only's, so the transport
                # must hold the score the player plays.
                js(sid, f"{S}.op([{{op: 'add', path: '/clock/pace', value: {{drawn: {{points: [[{S}.score().bars[0].label, 1.5]]}}}}}}], 'pace')")
                js(sid, f"{S}.play().then(arguments[0], (e) => arguments[0](String(e)))", asynch=True); time.sleep(0.6)
                rv = js(sid, f"return {S}.state().rev"); dn = js(sid, f"return {S}.plain(true)")
                need(dn["on"] and sorted(p["part"] for p in dn["made"]) == ["fade", "pace"] and dn["playing"] == n0 and js(sid, f"return {S}.state().rev") == rv, f"{pk}: Data only plays the take without its drawn fade and pace ({dn}, {n0} notes before)")
                hd = js(sid, f"const d = {S}.score().duration; return [0.25, 0.5, 0.75].map((f) => {S}.held(d * f / 1.5, d * f / 1.5 + 5))")
                need(all(x["held"] == x["playing"] for x in hd), f"{pk}: in Data only the transport reads the score that plays ({hd})")
                need("made parts" in js(sid, "return document.getElementById('plainbtn').title"), f"{pk}: Data only says what it leaves out")
                dn = js(sid, f"return {S}.plain(false)"); js(sid, f"{S}.play()")
                need(not dn["on"] and dn["playing"] == dn["take"], f"{pk}: Data only off plays the take as it is")
                hd = js(sid, f"const d = {S}.score().duration; return [0.25, 0.75].map((f) => {S}.held(d * f, d * f + 5))")
                need(all(x["held"] == x["playing"] for x in hd), f"{pk}: and the transport reads the take again ({hd})")
                # Before, then Data only: one at a time, and off again the take itself plays.
                bf = js(sid, f"return {S}.before(true)"); dn = js(sid, f"return {S}.plain(true)")
                need(dn["on"] and not js(sid, f"return {S}.before().on"), f"{pk}: Data only ends Before ({bf})")
                js(sid, f"{S}.plain(false)")
                hd = js(sid, f"const d = {S}.score().duration; return [0.5].map((f) => {S}.held(d * f, d * f + 5))")
                need(all(x["held"] == x["playing"] for x in hd), f"{pk}: after Before and Data only the transport reads the take ({hd})")
                js(sid, f"{S}.undo()"); js(sid, f"{S}.undo()")
                # titled axes with units and round ticks; a keyboard readout;
                # Log relabels without an edit, or says why not; blind mode shows no value.
                ser7 = next((t for t in js(sid, f"return {S}.state().tracks") if js(sid, f"return {S}.track('{t}').emitter.type") in ("series", "hold")), None)
                if ser7:
                    js(sid, f"{S}.selectTrack('{ser7}')"); js(sid, "document.getElementById('pt-eda').click()"); time.sleep(0.3)  # the Guide may have left another pane open
                    ttl = js(sid, "return [...document.querySelectorAll('#edaseries text.title')].map((t) => t.textContent)")
                    ticks = js(sid, "return [...document.querySelectorAll('#edaseries text')].filter((t) => /^-?[0-9.]+$/.test(t.textContent)).length")
                    need(ttl and ticks >= 3, f"{pk}: the series chart has an axis title and round ticks ({ttl[:1]}, {ticks})")
                    js(sid, "document.getElementById('edaseries').focus()"); keys(sid, "\ue014"); time.sleep(0.2)
                    tip = js(sid, "return document.querySelector('#edaseries .tip').textContent")
                    need(tip and ":" in tip, f"{pk}: Right on the focused chart reads a step ({tip[:40]})")
                    rv = js(sid, f"return {S}.state().rev")
                    js(sid, "document.getElementById('edastyle').click()"); time.sleep(0.3)
                    logb = js(sid, "const g = [...document.querySelectorAll('.popover [aria-label]')].find((x) => x.getAttribute('aria-label') === 'EDA scale'); const b = [...g.querySelectorAll('button')].find((x) => x.textContent === 'Log'); return b.disabled ? 'off' : (b.click(), 'on')")
                    time.sleep(0.3)
                    if logb == "on":
                        need("log scale" in js(sid, "return document.querySelector('#edaseries text.title').textContent") and js(sid, f"return {S}.state().rev") == rv, f"{pk}: Log relabels the axis and makes no edit")
                        js(sid, "Object.keys(localStorage).filter((k) => k.startsWith('sg.studio.eda.')).forEach((k) => localStorage.removeItem(k))")
                    else:
                        need(js(sid, "const b = document.querySelector('.popover .waits'); if (!b || !/above zero/.test(b.title + ' ' + b.getAttribute('aria-description'))) return false; b.click(); return /above zero/.test(document.getElementById('toast').textContent)"), f"{pk}: Log off says why")
                    keys(sid, "\ue00c"); time.sleep(0.2)
                    js(sid, "document.getElementById('hide').click()"); time.sleep(0.5)
                    leaks = js(sid, "return [...document.querySelectorAll('#eda text, #eda dd, #eda td')].map((t) => t.textContent).filter((x) => /[0-9]\\.[0-9]/.test(x)).slice(0, 3)")
                    need(not leaks, f"{pk}: blind mode shows no value in the EDA ({leaks})")
                    js(sid, "document.getElementById('hide').click()"); time.sleep(0.4)
                # D208: a track on a layer with steps shows the field it is of, as measured: a stats
                # line, a readout, a Measured view and Table columns, with no edit.
                lt = js(sid, f"const p = {S}.plan(), L = new Map((p.layers || []).filter((l) => l.loaded !== false && (l.steps || []).length).map((l) => [l.id, l.of])); const t = p.tracks.find((t) => L.has(t.layer)); return t ? [t.id, L.get(t.layer)] : null")
                if lt:
                    js(sid, f"{S}.selectTrack('{lt[0]}')"); js(sid, "document.getElementById('pt-eda').click()"); time.sleep(0.4)
                    need(lt[1] in js(sid, "return document.querySelector('#edastats .edadl.src')?.textContent || ''"), f"{pk}: the EDA names the measured field {lt[1]} beside the played values")
                    js(sid, "document.getElementById('edaseries').focus()"); keys(sid, "\ue014"); time.sleep(0.2)
                    need("measured" in js(sid, "return document.querySelector('#edaseries .tip').textContent"), f"{pk}: the readout gives the measured value")
                    rv = js(sid, f"return {S}.state().rev")
                    js(sid, "[...document.querySelectorAll('#edavalues button')].find((b) => b.textContent === 'Measured').click()"); time.sleep(0.4)
                    hd = js(sid, "return document.getElementById('eda-h').textContent")
                    need("as measured" in hd and js(sid, f"return {S}.state().rev") == rv, f"{pk}: Measured draws the source with no edit ({hd[:70]})")
                    js(sid, "document.getElementById('edatable').click()"); time.sleep(0.3)
                    need(js(sid, "return [...document.querySelectorAll('.popover .edatab thead th')].some((t) => /measured/.test(t.textContent))"), f"{pk}: the Table has measured columns")
                    keys(sid, "\ue00c"); time.sleep(0.2)
                    # D211: Trace follows the playhead's step to the note heard, with no edit;
                    # values hidden empties it.
                    js(sid, "[...document.querySelectorAll('#edavalues button')].find((b) => b.textContent === 'Trace').click()"); time.sleep(0.4)
                    tx = js(sid, "return document.getElementById('edatrace').innerText")
                    need("Measured" in tx and "Heard" in tx and js(sid, "return document.getElementById('edafigs').hidden") and js(sid, f"return {S}.state().rev") == rv, f"{pk}: Trace walks the step to the note heard, with no edit ({tx[:80]!r})")
                    js(sid, "document.getElementById('hide').click()"); time.sleep(0.5)
                    tx = js(sid, "return document.getElementById('edatrace').innerText + document.getElementById('edastats').innerText")
                    need("hidden" in tx and not re.search(r"[0-9]\.[0-9]", tx), f"{pk}: values hidden empties Trace ({tx[:80]!r})")
                    # D210: the lanes' marks are one height while values are hidden.
                    hs = js(sid, "return ['.notemark', '.dronemark'].map((c) => [...document.querySelectorAll(c)].map((p) => [...p.getAttribute('d').matchAll(/v(-?[0-9.]+)/g)].map((m) => m[1])).flat().filter((x, i, a) => a.indexOf(x) === i).slice(0, 5))")
                    need(all(len(h) <= 1 for h in hs), f"{pk}: values hidden draws every lane mark one height ({hs})")
                    js(sid, "document.getElementById('hide').click()"); time.sleep(0.4)
                    js(sid, "Object.keys(localStorage).filter((k) => k.startsWith('sg.studio.eda.')).forEach((k) => localStorage.removeItem(k))"); js(sid, f"{S}.selectTrack('{lt[0]}')")
                else:
                    not_applicable(f"{pk}: no track on a layer with steps (measured values)")
                # no harmony drop-down; Enter on the wedge a fifth up moves the
                # root by 7 (mod 12); Dorian sets seven tones; focus stays on the ring; Undo restores.
                js(sid, f"{S}.dock('harmony')"); time.sleep(0.2)
                need(js(sid, "return document.querySelectorAll('#ds-harmony select').length") == 0, f"{pk}: no drop-down left in Harmony")
                h0 = js(sid, f"return {S}.plan().harmony")
                if not h0.get("changes"):
                    js(sid, "document.querySelector('.ring-root .wedge[tabindex=\"0\"]').focus()"); keys(sid, "\ue014"); keys(sid, "\ue007"); time.sleep(0.5)
                    h1 = js(sid, f"return {S}.plan().harmony")
                    need((h1["root_midi"] - h0["root_midi"]) % 12 == 7 and 36 <= h1["root_midi"] <= 71 and js(sid, f"return {S}.scoreEquals()"), f"{pk}: a fifth up on the dial ({h0['root_midi']} -> {h1['root_midi']})")
                    need(js(sid, "return !!document.activeElement?.closest('.ring-root')"), f"{pk}: focus stays on the root ring after a pick")
                    js(sid, "[...document.querySelectorAll('.ring-mode .wedge')].find((w) => w.getAttribute('aria-label').startsWith('Dorian')).dispatchEvent(new MouseEvent('click', {bubbles: true}))"); time.sleep(0.4)
                    need(js(sid, f"return {S}.plan().harmony.scale") == [0, 2, 3, 5, 7, 9, 10], f"{pk}: Dorian sets seven tones")
                    need(js(sid, "return document.querySelectorAll('.hkeys .kscale, .hkeys .kroot').length") == 14, f"{pk}: the keyboard lights seven keys an octave")
                    js(sid, f"{S}.undo()"); js(sid, f"{S}.undo()")
                    need(js(sid, f"return {S}.plan().harmony") == h0, f"{pk}: Undo restores the harmony")
                # a starter lays four chords; pitched notes change pitch class
                # between blocks; a following bed drone changes note three times; one chord again
                # gives back the starting score.
                # A take whose chords loop by a field (Salt Spring) has no starters to lay: the loop is checked by test_chords.
                if js(sid, f"return !!{S}.plan().harmony.loop"):
                    not_applicable(f"{pk}: progression starters (the take's chords loop by a field)")
                elif not js(sid, f"return {S}.plan().harmony.changes"):
                    js(sid, f"{S}.dock('harmony')"); sc0 = js(sid, f"return JSON.stringify({S}.score().notes)")
                    js(sid, "[...document.querySelectorAll('[aria-label=\"Progression starters\"] button')].find((b) => b.textContent === 'I IV V I').click()"); time.sleep(0.5)
                    pr = js(sid, f"return {S}.plan().harmony.progression || []")
                    need(len(pr) == 4 and js(sid, "return document.querySelectorAll('#chords .chord').length") == 4 and js(sid, f"return {S}.scoreEquals()"), f"{pk}: I IV V I lays four chords ({len(pr)})")
                    bars = js(sid, f"return {S}.score().bars.map((b) => b.label)")
                    # How the chords move (0.4.5): a two-way radio group on the chord card. The short way
                    # keeps every note's pitch class and moves no note more than an octave; Undo restores.
                    cm = js(sid, "const g = document.querySelector('#harmony [aria-label=\"Chords move\"]'); return g && { role: g.getAttribute('role'), radios: [...g.querySelectorAll('[role=radio]')].map((b) => [b.getAttribute('aria-label'), b.getAttribute('aria-checked')]), words: g.closest('.card').textContent }")
                    need(cm and cm["role"] == "radiogroup" and [r[0] for r in cm["radios"]] == ["By root (every note jumps with the chord), 1 of 2", "The short way (the chord's root moves up or down, whichever is nearer), 2 of 2"] and cm["radios"][0][1] == "true" and "inversion" not in cm["words"].lower(), f"{pk}: Harmony asks how the chords move, by root first ({cm})")
                    nr = js(sid, f"return {S}.score().notes.map((n) => n.midi)")
                    need(js(sid, f"return {S}.pick('Chords move', 'The short way')"), f"{pk}: chords can move the short way"); time.sleep(0.5)
                    nn = js(sid, f"return {S}.score().notes.map((n) => n.midi)")
                    need(js(sid, f"return {S}.plan().harmony.lead") == "nearest" and js(sid, f"return {S}.scoreEquals()") and len(nn) == len(nr) and all((a_ - b_) % 12 == 0 and abs(a_ - b_) <= 12 for a_, b_ in zip(nr, nn, strict=True)), f"{pk}: the short way keeps each note's pitch class and the page equals the engine")
                    need("A region with its own key moves by root" in js(sid, "return document.querySelector('#harmony [aria-label=\"Chords move\"]').closest('.card').textContent"), f"{pk}: the short way says what keeps the root")
                    js(sid, f"{S}.undo()"); time.sleep(0.4)
                    need(js(sid, f"return {S}.plan().harmony.lead") is None, f"{pk}: Undo puts the chords back to by root")
                    if len(pr) == 4:
                        b1 = bars.index(pr[1]["from"]); b2 = bars.index(pr[2]["from"])
                        # Block 2 (IV) moves pitches against the one-chord score (an in-key IV may keep
                        # the same pitch classes, so pitches are compared, not classes).
                        old = [n["midi"] for n in json.loads(sc0) if b1 <= n["bar"] < b2]
                        new = [n["midi"] for n in js(sid, f"return {S}.score().notes.filter((n) => n.bar >= {b1} && n.bar < {b2})")]
                        need(old != new or not old, f"{pk}: block 2 moves pitches against one chord ({old[:4]} / {new[:4]})")
                        js(sid, f"{S}.bed('0')")
                        js(sid, "document.getElementById('pt-drones').click()"); time.sleep(0.3)
                        # Pressed only when the drones do not follow yet (a bed the take had keeps its following).
                        fol_on = js(sid, "return [...document.querySelectorAll('#dronespane button')].find((b) => b.textContent === 'Drones follow the chords')?.getAttribute('aria-pressed') === 'true'")
                        if not fol_on:
                            js(sid, "[...document.querySelectorAll('#dronespane button')].find((b) => b.textContent === 'Drones follow the chords').click()"); time.sleep(0.4)
                        js(sid, "document.getElementById('pt-eda').click()")
                        bi = js(sid, f"return {S}.score().tracks.findIndex((t) => t.id === 'bed_0')")
                        mids = js(sid, f"return {S}.score().drone.filter((d) => d.track === {bi}).map((d) => d.midi)")
                        ch = sum(1 for a_, b_ in zip(mids, mids[1:], strict=False) if a_ != b_)
                        need(ch == 3, f"{pk}: a following bed drone changes note three times ({ch})")
                        # Chord 2 takes the tonic as its bass; a drone that plays the bass moves to
                        # it there, and no note (no data pitch) moves.
                        nb = js(sid, f"return JSON.stringify({S}.score().notes)")
                        js(sid, "document.querySelectorAll('#chords .chord')[1].click()"); time.sleep(0.3)
                        caps = js(sid, "return [...(document.querySelector('[aria-label^=Chord][aria-label$=bass]')?.querySelectorAll('button') || [])].map((b) => b.querySelector('.cap').textContent)")
                        tonic = next((c for c in caps if c.startswith("I ")), None)
                        need(tonic and js(sid, f"const b = [...document.querySelector('[aria-label^=Chord][aria-label$=bass]').querySelectorAll('button')].find((x) => x.querySelector('.cap').textContent === {json.dumps(tonic)}); b?.click(); return !!b"), f"{pk}: a chord block offers its bass ({caps})"); time.sleep(0.4)
                        pr2 = js(sid, f"return {S}.plan().harmony.progression")
                        need(pr2[1].get("bass_offset") == 0 and "/" in (js(sid, "return document.querySelectorAll('#chords .chord')[1].getAttribute('aria-label') || document.querySelectorAll('#chords .chord')[1].textContent") or ""), f"{pk}: the block's bass is set and named over it ({pr2[1]})")
                        # A split inside that block keeps its bass in both halves.
                        a2, b2 = bars.index(pr2[1]["from"]), bars.index(pr2[2]["from"])
                        if b2 - a2 >= 2:
                            js(sid, f"{S}.seekBar({(a2 + b2) // 2})"); js(sid, "document.getElementById('chordadd').click()"); time.sleep(0.4)
                            half = next((c for c in js(sid, f"return {S}.plan().harmony.progression") if c["from"] == bars[(a2 + b2) // 2]), None)
                            need(half is not None and half.get("bass_offset") == 0 and half["root_offset"] == pr2[1]["root_offset"], f"{pk}: a split keeps the block's bass ({half})")
                            js(sid, f"{S}.undo()")
                        js(sid, f"{S}.selectTrack('bed_0')"); js(sid, f"{S}.dock('sound')"); time.sleep(0.3)
                        mw = js(sid, "return document.querySelector('#sound [aria-label$=with]')?.getAttribute('aria-label')")
                        need(mw and js(sid, f"return {S}.pick({json.dumps(mw)}, 'The bass')"), f"{pk}: a drone offers Moves with, the bass ({mw})"); time.sleep(0.4)
                        em = js(sid, f"return {S}.track('bed_0').emitter")
                        lo2 = bars.index(pr2[1]["from"]); hi2 = bars.index(pr2[2]["from"])
                        dm = js(sid, f"const s = {S}.score(), i = s.tracks.findIndex((t) => t.id === 'bed_0'); return s.drone.filter((d) => d.track === i && d.t >= s.bars[{lo2}].t - 1e-9 && d.t < s.bars[{hi2}].t - 1e-9).map((d) => d.midi)")
                        need(em.get("bass") is True and not em.get("follow") and dm and len(set(dm)) == 1 and (dm[0] - em["midi"]) % 12 == 0 and js(sid, f"return JSON.stringify({S}.score().notes)") == nb and js(sid, f"return {S}.scoreEquals()"), f"{pk}: a bass drone sits on the block's bass and no note moves ({em}, {dm[:3]})")
                        js(sid, f"{S}.undo()"); js(sid, f"{S}.undo()")
                        js(sid, f"{S}.dock('harmony')")
                        js(sid, f"{S}.undo()")
                        if not fol_on:
                            js(sid, f"{S}.undo()")
                    # an in-key chord keeps the take's notes (vi and V sit in every
                    # starter scale here, so their blocks sound only the take's pitch classes).
                    js(sid, "[...document.querySelectorAll('[aria-label=\"Progression starters\"] button')].find((b) => b.textContent === 'I vi IV V').click()"); time.sleep(0.5)
                    hh = js(sid, f"return {S}.plan().harmony"); pr = hh.get("progression") or []
                    if len(pr) == 4:
                        bars = js(sid, f"return {S}.score().bars.map((b) => b.label)"); inkey = {q % 12 for q in hh["scale"]}
                        for bi_ in (1, 3):
                            if (pr[bi_]["root_offset"] % 12) not in inkey: continue
                            lo_ = bars.index(pr[bi_]["from"]); hi_ = bars.index(pr[bi_ + 1]["from"]) if bi_ < 3 else len(bars)
                            outk = sorted({(n["midi"] - hh["root_midi"]) % 12 for n in js(sid, f"return {S}.score().notes.filter((n) => n.bar >= {lo_} && n.bar < {hi_})")} - inkey)
                            need(not outk, f"{pk}: in-key chord {bi_ + 1} sounds only the take's notes (outside: {outk})")
                    js(sid, "[...document.querySelectorAll('[aria-label=\"Progression starters\"] button')].find((b) => b.textContent === 'One chord').click()"); time.sleep(0.4)
                    need(js(sid, f"return JSON.stringify({S}.score().notes)") == sc0, f"{pk}: one chord again gives the starting score")
                    js(sid, f"{S}.undo()"); js(sid, f"{S}.undo()")
                    # S on the lane splits at the playhead.
                    js(sid, f"{S}.seek ? {S}.seek(5) : null")
                # map layers in the take; Alt+Up swaps the drawing order and
                # Undo swaps it back; map text is at least 12 px on screen.
                js(sid, f"{S}.tab('map')"); time.sleep(0.6)
                ml = js(sid, f"return {S}.mapLayers().map((l) => l.id)")
                if len(ml) >= 2:
                    g0 = js(sid, "return [...document.querySelectorAll('#mapsvg .maplayer-g')].map((g) => g.dataset.layer)")
                    js(sid, f"[...document.querySelectorAll('#maplayers .name')][1].click()"); time.sleep(0.2); blur(sid)
                    call("POST", f"/session/{sid}/actions", {"actions": [{"type": "key", "id": "kb", "actions": [{"type": "keyDown", "value": "\ue00a"}, {"type": "keyDown", "value": "\ue013"}, {"type": "keyUp", "value": "\ue013"}, {"type": "keyUp", "value": "\ue00a"}]}]}); time.sleep(0.6)
                    ml1 = js(sid, f"return ({S}.plan().map || {{layers: []}}).layers.map((l) => l.id)")
                    g1 = js(sid, "return [...document.querySelectorAll('#mapsvg .maplayer-g')].map((g) => g.dataset.layer)")
                    need(ml1[:2] == [ml[1], ml[0]] and g1 == list(reversed(ml1))[-len(g1):], f"{pk}: Alt+Up raises the lower map layer ({ml} -> {ml1}, drawn {g0} -> {g1})")
                    js(sid, f"{S}.undo()"); time.sleep(0.3)
                    need(js(sid, f"return {S}.mapLayers().map((l) => l.id)") == ml, f"{pk}: Undo restores the map order")
                fs = js(sid, "const t = document.querySelector('#mapsvg text'); return t ? t.getBoundingClientRect().height : 99")
                need(fs >= 12, f"{pk}: map text is 12 px or more on screen ({fs:.1f})")
                js(sid, f"{S}.tab('studio')"); time.sleep(0.3)
                # The loop's span saved as a card; a card loops its span again after the loop
                # moves; while a loop plays it is queued next (dashed); removed, the take has none.
                js(sid, f"{S}.loop(true)"); time.sleep(0.2)
                lpA = js(sid, f"return {S}.state().loop")
                if lpA:
                    nb = js(sid, f"return {S}.score().bars.length")
                    js(sid, "[...document.querySelectorAll('#loopcards button')].find((b) => b.textContent === 'Save as card')?.click()"); time.sleep(0.4)
                    lc = js(sid, f"return {S}.plan().loops || []")
                    labs = js(sid, f"return {S}.score().bars.map((b) => b.label)")
                    need(len(lc) == 1 and [labs.index(lc[0]["from"]), labs.index(lc[0]["to"])] == lpA and js(sid, f"return {S}.scoreEquals()"), f"{pk}: Save as card keeps the loop's span in the take ({lc}, {lpA})")
                    need(js(sid, "return [...document.querySelectorAll('#loopcards button')].find((b) => b.textContent === 'Save as card').disabled") is True, f"{pk}: the same span cannot be saved twice")
                    js(sid, "const a = document.getElementById('loopa'), b = document.getElementById('loopb'); a.value = '0'; a.dispatchEvent(new Event('change')); b.value = '1'; b.dispatchEvent(new Event('change'));"); time.sleep(0.3)
                    js(sid, "document.querySelector('#loopcards .lcard button').click()"); time.sleep(0.3)
                    need(js(sid, f"return {S}.state().loop") == lpA and js(sid, "return document.querySelector('#loopcards .lcard button').getAttribute('aria-pressed')") == "true", f"{pk}: a card loops its span again ({js(sid, f'return {S}.state().loop')} vs {lpA})")
                    # While a loop plays, a card for another span is queued next (dashed), not cut to.
                    js(sid, "const a = document.getElementById('loopa'), b = document.getElementById('loopb'); a.value = '0'; a.dispatchEvent(new Event('change')); b.value = '1'; b.dispatchEvent(new Event('change'));"); time.sleep(0.3)
                    js(sid, f"{S}.play().then(arguments[0], (e) => arguments[0](String(e)))", asynch=True); time.sleep(0.5)
                    lp0 = js(sid, f"return {S}.state().loop")
                    js(sid, "document.querySelector('#loopcards .lcard button').click()"); time.sleep(0.2)
                    q = js(sid, "const c = document.querySelector('#loopcards .lcard'); return [c?.className || '', getComputedStyle(c).borderStyle]")
                    need(js(sid, f"return {S}.state().loop") == lp0 and ("next" in q[0].split() and q[1] == "dashed"), f"{pk}: a card picked while a loop plays is queued next ({q}, loop {lp0})")
                    js(sid, f"{S}.play()"); time.sleep(0.2)
                    # Stopped, the card loops its span again, as the tests after this expect.
                    if js(sid, f"return {S}.state().loop") != lpA:
                        js(sid, "document.querySelector('#loopcards .lcard button').click()"); time.sleep(0.3)
                    need(js(sid, f"return {S}.state().loop") == lpA, f"{pk}: stopped, the card's span loops again")
                    js(sid, "document.querySelectorAll('#loopcards .lcard button')[1].click()"); time.sleep(0.4)
                    need((js(sid, f"return {S}.plan().loops") or []) == [] and not js(sid, "return document.querySelector('#loopcards .lcard')"), f"{pk}: a card is removed")
                    js(sid, f"{S}.undo()"); js(sid, f"{S}.undo()"); time.sleep(0.3)
                    # Scenes: a track muted on its strip, saved as a scene over the loop's span, then
                    # unmuted: it is silent in the span only (page = engine), the band and the card say
                    # so, a second scene cannot overlap it, a rename is kept; Undo restores the take.
                    dig = f"const s = {S}.score(); return [s.notes.length, s.drone.length, s.texture.length, (s.hits || []).length, JSON.stringify(s.notes).length, JSON.stringify(s.tracks)]"
                    d0 = js(sid, dig)
                    pick = js(sid, f"const s = {S}.score(), [ia, iz] = arguments[0], a = s.bars[ia].t, b = s.bars[iz].t + s.bars[iz].dur, inn = (x) => x.t >= a - 1e-9 && x.t < b - 1e-9; const k = s.tracks.findIndex((tr, i) => !tr.mute && [...s.notes, ...s.drone, ...s.texture, ...(s.hits || [])].some((x) => x.track === i && inn(x))); if (k < 0) return null; const tr = {S}.plan().tracks.find((t) => t.id === s.tracks[k].id); return [k, tr.id, tr.name || tr.id]", [lpA])
                    if pick:
                        k, tid, tname = pick
                        mute = f"document.querySelector('#tracks button[aria-label=\"Mute ' + arguments[0] + '\"]').click()"
                        js(sid, mute, [tname]); time.sleep(0.3)
                        js(sid, "[...document.querySelectorAll('#scenecards button')].find((b) => b.textContent === 'Save mutes as scene').click()"); time.sleep(0.4)
                        js(sid, mute, [tname]); time.sleep(0.4)
                        sc = js(sid, f"return {S}.plan().scenes || []")
                        need(len(sc) == 1 and tid in sc[0].get("mute", []) and [labs.index(sc[0]["from"]), labs.index(sc[0]["to"])] == lpA and js(sid, f"return {S}.scoreEquals()"), f"{pk}: Save mutes as scene keeps the mutes over the loop's span ({sc}, {lpA})")
                        inside = js(sid, f"const s = {S}.score(), [ia, iz] = arguments[0], a = s.bars[ia].t, b = s.bars[iz].t + s.bars[iz].dur, k = arguments[1]; return [...s.notes, ...s.drone, ...s.texture, ...(s.hits || [])].filter((x) => x.track === k && x.t >= a - 1e-9 && x.t < b - 1e-9).length", [lpA, k])
                        d1 = js(sid, dig)
                        need(inside == 0 and d1 != d0 and not js(sid, f"return {S}.plan().tracks.find((t) => t.id === arguments[0]).strip.mute", [tid]), f"{pk}: the scene silences {tid} in its span only, so the score changes ({inside} events inside)")
                        cw = js(sid, "return [document.querySelector('#scenecards .lcard')?.getAttribute('aria-label') || '', [...document.querySelectorAll('#scenebands div')].map((x) => x.textContent), [...document.querySelectorAll('#scenecards button')].find((b) => b.textContent === 'Save mutes as scene').disabled]")
                        need(cw[0].startswith("Scene Scene 1: ") and f"{sc[0]['from']} to {sc[0]['to']}" in cw[0] and "mutes " in cw[0] and cw[1] == ["Scene 1"] and cw[2] is True, f"{pk}: the scene's card and band say its name, span and mutes; its span cannot take a second scene ({cw})")
                        js(sid, "const i = document.querySelector('#scenecards .lcard input'); i.value = 'Break'; i.dispatchEvent(new Event('change'))"); time.sleep(0.4)
                        need((js(sid, f"return {S}.plan().scenes") or [{}])[0].get("name") == "Break" and js(sid, "return [...document.querySelectorAll('#scenebands div')].map((x) => x.textContent)") == ["Break"], f"{pk}: a scene is renamed")
                        # The scene under each step, which the live region names as play enters it.
                        sa = js(sid, f"const [a, z] = arguments[0]; return [{S}.sceneAt(a), {S}.sceneAt(z), a > 0 ? {S}.sceneAt(a - 1) : null, {S}.sceneAt(z + 1)]", [lpA])
                        need(sa == ["Break", "Break", None, None], f"{pk}: the scene under a step is found by its span ({sa})")
                        for _ in range(4):
                            js(sid, f"{S}.undo()"); time.sleep(0.25)
                        need(not js(sid, f"return {S}.plan().scenes") and js(sid, dig) == d0 and js(sid, f"return {S}.scoreEquals()") and not js(sid, "return document.querySelector('#scenecards .lcard')"), f"{pk}: Undo restores the take without the scene")
                # a region from the loop keeps the track's notes inside it;
                # its own mode changes only its track; muting silences it; removing it gives back
                # the starting score; a rebuild stays under 400 ms.
                rt = next((t for t in js(sid, f"return {S}.state().tracks") if js(sid, f"return {S}.track('{t}').emitter.type") == "series"), None)
                if rt:
                    js(sid, f"{S}.selectTrack('{rt}')"); js(sid, f"{S}.dock('sound')")
                    sc0 = js(sid, f"return JSON.stringify({S}.score().notes)")
                    ci = js(sid, f"return {S}.score().tracks.findIndex((t) => t.id === '{rt}')")
                    lp = js(sid, f"return [{S}.state().loop, document.getElementById('loopa').value, document.getElementById('loopb').value]")
                    a_, z_ = int(lp[1]), int(lp[2])
                    js(sid, "[...document.querySelectorAll('#ds-sound button')].find((b) => b.textContent === 'Region from loop').click()"); time.sleep(0.4)
                    bars_ = [n["bar"] for n in js(sid, f"return {S}.score().notes.filter((n) => n.track === {ci})")]
                    need(bars_ and all(a_ <= b <= z_ for b in bars_) and js(sid, f"return {S}.scoreEquals()"), f"{pk}: a region from the loop keeps {rt}'s notes in steps {a_} to {z_} ({min(bars_ or [0])}..{max(bars_ or [0])})")
                    js(sid, "document.querySelector('.region').click()"); time.sleep(0.3)
                    others = js(sid, f"return JSON.stringify({S}.score().notes.filter((n) => n.track !== {ci}))")
                    pc0 = sorted({n["midi"] % 12 for n in js(sid, f"return {S}.score().notes.filter((n) => n.track === {ci})")})
                    rid = js(sid, f"return {S}.track('{rt}').regions[0].id")
                    js(sid, f"{S}.pick('Region {rid} mode', 'Whole tone')"); time.sleep(0.4)
                    pc1 = sorted({n["midi"] % 12 for n in js(sid, f"return {S}.score().notes.filter((n) => n.track === {ci})")})
                    need(pc1 != pc0 and js(sid, f"return JSON.stringify({S}.score().notes.filter((n) => n.track !== {ci}))") == others, f"{pk}: the region's mode moves only its track ({pc0} -> {pc1})")
                    # An octave over the region moves its notes 12 up; other tracks stay. With Carry
                    # it is refused, and the button says why.
                    m0 = [n["midi"] for n in js(sid, f"return {S}.score().notes.filter((n) => n.track === {ci})")]
                    if js(sid, f"return !!{S}.track('{rt}').emitter.tie"):
                        need(js(sid, f"return [...(document.querySelector('[aria-label=\"Region {rid} octave\"]')?.querySelectorAll('button') || [])].find((b) => b.querySelector('.cap').textContent === '+1')?.disabled") is True, f"{pk}: a region's octave is refused on a carried track")
                    else:
                        js(sid, f"{S}.pick('Region {rid} octave', '+1')"); time.sleep(0.4)
                        m1 = [n["midi"] for n in js(sid, f"return {S}.score().notes.filter((n) => n.track === {ci})")]
                        need(m0 and m1 == [x + 12 for x in m0] and js(sid, f"return JSON.stringify({S}.score().notes.filter((n) => n.track !== {ci}))") == others and js(sid, f"return {S}.scoreEquals()"), f"{pk}: a region an octave up moves its notes 12 and no other track ({m0[:3]} -> {m1[:3]})")
                        js(sid, f"{S}.undo()"); time.sleep(0.3)
                    js(sid, "document.querySelector('.region').focus()"); keys(sid, "m"); time.sleep(0.4)
                    need(js(sid, f"return {S}.score().notes.filter((n) => n.track === {ci}).length") == 0, f"{pk}: M on a region mutes it")
                    js(sid, "document.querySelector('.region').focus()"); keys(sid, "\ue017"); time.sleep(0.4)
                    need(js(sid, f"return ({S}.track('{rt}').regions || []).length") == 0, f"{pk}: Delete removes the region")
                    js(sid, f"{S}.op([{{op: 'remove', path: '/tracks/@{rt}/regions'}}], 'no regions')")
                    need(js(sid, f"return JSON.stringify({S}.score().notes)") == sc0, f"{pk}: without regions the score is the starting one")
                    for _ in range(5): js(sid, f"{S}.undo()")
                    ms = js(sid, f"return {S}.diag.timings_ms.rebuild")
                    need(ms is None or ms < 400, f"{pk}: rebuild under 400 ms ({ms})")
                # keys 4, 5, 6 switch the bottom pane; the grid has one tab stop and its
                # arrows write no edit; the EDA is back on 4.
                js(sid, f"{S}.tab('studio')"); js(sid, "document.body.focus()")
                for k_, pn in (("5", "drums"), ("6", "drones"), ("4", "eda")):
                    keys(sid, k_); time.sleep(0.3)
                    need(js(sid, f"return document.getElementById('pt-{pn}').getAttribute('aria-selected')") == "true", f"{pk}: key {k_} shows the {pn} pane")
                keys(sid, "5"); time.sleep(0.3)
                if js(sid, "return !!document.querySelector('#drumspane [role=grid]')"):
                    r0 = js(sid, f"return {S}.state().rev")
                    js(sid, "document.querySelector('#drumspane [role=grid] button[tabindex=\"0\"]').focus()"); keys(sid, "\ue014\ue014\ue015"); time.sleep(0.2)
                    need(js(sid, "return document.querySelectorAll('#drumspane [role=grid] [tabindex=\"0\"]').length") == 1 and js(sid, f"return {S}.state().rev") == r0 and js(sid, "return document.activeElement.id"), f"{pk}: the grid's arrows move one tab stop and write nothing")
                    nameless_ = js(sid, "return [...document.querySelectorAll('#drumspane button')].filter((b) => !(b.getAttribute('aria-label') || b.textContent).trim()).length")
                    need(nameless_ == 0, f"{pk}: every grid cell has a name ({nameless_})")
                # "Add a drum track" is one edit; the lane draws a tick per hit; Enter on a
                # cell is one edit that changes the hits; Undo takes each back.
                if js(sid, "return !!document.querySelector('#drumspane button.primary')"):
                    r0 = js(sid, f"return {S}.state().rev"); h0 = js(sid, f"return ({S}.score().hits || []).length")
                    js(sid, "document.querySelector('#drumspane button.primary').click()"); time.sleep(0.5)
                    hs = js(sid, f"return ({S}.score().hits || []).length")
                    need(js(sid, f"return {S}.state().rev") == r0 + 1 and hs > 0 and h0 == 0, f"{pk}: Add a drum track is one edit that lays hits ({hs})")
                    did = js(sid, f"return {S}.plan().tracks.find((t) => t.emitter.type === 'drums')?.id")
                    ci_ = js(sid, f"return {S}.score().tracks.findIndex((t) => t.id === '{did}')")
                    marks = js(sid, "return [...document.querySelectorAll('.lane .hitmark')].reduce((n, p) => n + (p.getAttribute('d').match(/M/g) || []).length, 0)")
                    need(marks == js(sid, f"return {S}.score().hits.filter((h) => h.track === {ci_}).length"), f"{pk}: the drum lane draws one tick per hit ({marks})")
                    js(sid, "document.querySelector('#drumspane [role=grid] button[tabindex=\"0\"]').focus()"); keys(sid, "\ue015\ue014\ue014\ue007"); time.sleep(0.5)
                    need(js(sid, f"return {S}.state().rev") == r0 + 2 and js(sid, f"return {S}.score().hits.length") != hs and js(sid, "return document.activeElement?.closest('[role=grid]') != null"), f"{pk}: Enter on a cell is one edit, changes the hits and keeps focus in the grid")
                    js(sid, f"{S}.undo()"); time.sleep(0.3)
                    need(js(sid, f"return {S}.score().hits.length") == hs, f"{pk}: Undo takes the toggle back")
                    js(sid, f"{S}.undo()"); time.sleep(0.3)
                    need(not js(sid, f"return ({S}.score().hits || []).length"), f"{pk}: Undo removes the drum track")
                # Length 8 is one edit that cuts every row to 8 cells; Accent on a step
                # layer at 4 levels gives at most 4 loudnesses; Shuffle moves which plain hits sound;
                # with Values hidden the lane draws no hit.
                if js(sid, "return !!document.querySelector('#drumspane button.primary')"):
                    js(sid, "document.querySelector('#drumspane button.primary').click()"); time.sleep(0.5); ne = 1
                    did = js(sid, f"return {S}.plan().tracks.find((t) => t.emitter.type === 'drums').id")
                    js(sid, f"{S}.pick({json.dumps('Drums pattern length')}, '8')"); time.sleep(0.4); ne += 1
                    lens = js(sid, f"return {S}.track('{did}').emitter.rows.map((r) => r.steps.length)")
                    need(lens and all(x == 8 for x in lens) and js(sid, f"return {S}.track('{did}').emitter.length") == 8, f"{pk}: Length 8 cuts every row to 8 cells ({lens})")
                    # One tab stop survives the cut; Ctrl+A in the grid edits
                    # nothing; Down from a row name stays on the names.
                    time.sleep(0.3)
                    need(js(sid, "return document.querySelectorAll('#drumspane [role=grid] button[tabindex=\"0\"]').length") == 1, f"{pk}: the grid keeps one tab stop after Length 8")
                    rv = js(sid, f"return {S}.state().rev")
                    js(sid, "document.querySelector('#drumspane [role=grid] button[tabindex=\"0\"]').focus()"); chord(sid, "\ue009", "a"); time.sleep(0.3)
                    need(js(sid, f"return {S}.state().rev") == rv, f"{pk}: Ctrl+A in the grid edits nothing")
                    keys(sid, "\ue011\ue012"); time.sleep(0.1); keys(sid, "\ue015"); time.sleep(0.2)
                    need(str(js(sid, "return document.activeElement?.id")).endswith("-h") and js(sid, "return document.activeElement?.id") != js(sid, "return document.querySelector('#drumspane [role=grid] [id$=\"-h\"]').id"), f"{pk}: Down from a row name moves to the next name ({js(sid, 'return document.activeElement?.id')})")
                    js(sid, f"{S}.selectTrack('{did}')"); js(sid, f"{S}.dock('sound')"); time.sleep(0.3)
                    step_l = js(sid, "return [...document.querySelectorAll('[aria-label=\"Drums accent from\"] button')].filter((b) => !b.disabled && b.textContent !== 'Fixed').map((b) => b.textContent)")
                    if step_l:
                        js(sid, f"{S}.pick('Drums accent from', {json.dumps(step_l[0])})"); time.sleep(0.4); ne += 1
                        ci_ = js(sid, f"return {S}.score().tracks.findIndex((t) => t.id === '{did}')")
                        amps = {round(h["amp"], 6) for h in js(sid, f"return {S}.score().hits.filter((h) => h.track === {ci_})")}
                        need(2 <= len(amps) <= 8, f"{pk}: accent from a layer at 4 levels gives a few loudnesses ({len(amps)})")
                    js(sid, f"{S}.op([{{op: 'add', path: '/tracks/@{did}/emitter/chance', value: {{fixed: 0.5}}}}], 'half')"); time.sleep(0.3); ne += 1
                    ci_ = js(sid, f"return {S}.score().tracks.findIndex((t) => t.id === '{did}')")
                    t1 = js(sid, f"return JSON.stringify({S}.score().hits.filter((h) => h.track === {ci_}).map((h) => h.t))")
                    js(sid, f"{S}.dock('sound')"); time.sleep(0.2)
                    js(sid, "[...document.querySelectorAll('#sound button')].find((b) => b.textContent === 'Shuffle').click()"); time.sleep(0.4); ne += 1
                    t2 = js(sid, f"return JSON.stringify({S}.score().hits.filter((h) => h.track === {ci_}).map((h) => h.t))")
                    need(t1 != t2 and js(sid, f"return {S}.track('{did}').emitter.seed") == 1, f"{pk}: Shuffle draws other hits")
                    js(sid, "document.getElementById('hide').click()"); time.sleep(0.5)
                    need(js(sid, "return document.querySelectorAll('.lane .hitmark').length") == 0, f"{pk}: Values hidden takes the hit marks off the lane")
                    js(sid, "document.getElementById('hide').click()"); time.sleep(0.5)
                    for _ in range(ne): js(sid, f"{S}.undo()")
                    need(not js(sid, f"return ({S}.score().hits || []).length"), f"{pk}: Undo takes the drum edits back ({ne})")
                # Harmony holds no bed control; the Drones pane's bed writes the same
                # tracks as the hook; Breathing 32 adds sway to every drone in one edit and Off
                # removes it; the score's drones carry it.
                need(not js(sid, "return [...document.querySelectorAll('#harmony [aria-label]')].some((x) => /^Drone bed/.test(x.getAttribute('aria-label')))"), f"{pk}: Harmony holds no bed control")
                js(sid, "document.getElementById('pt-drones').click()"); time.sleep(0.3)
                js(sid, f"{S}.pick('Drone bed', 'Root + 5th')"); time.sleep(0.4)
                beds = [t for t in js(sid, f"return {S}.state().tracks") if t.startswith("bed_")]
                need(sorted(beds) == ["bed_0", "bed_7"], f"{pk}: the Drones pane lays a bed ({beds})")
                js(sid, f"{S}.pick('Drone breathing', '32 steps')"); time.sleep(0.4)
                sw = js(sid, f"return {S}.score().drone.filter((d) => d.sway).length")
                hs_ = js(sid, f"return {S}.plan().tracks.filter((t) => t.emitter.type === 'hold')")
                need(sw > 0 and all(t["emitter"].get("sway", {}).get("steps") == 32 for t in hs_), f"{pk}: Breathing 32 reaches every drone ({sw})")
                js(sid, f"{S}.pick('Drone breathing', 'Off')"); time.sleep(0.4)
                need(not js(sid, f"return {S}.score().drone.some((d) => d.sway)"), f"{pk}: Breathing Off removes it")
                for _ in range(3): js(sid, f"{S}.undo()")
                need(not any(t.startswith("bed_") for t in js(sid, f"return {S}.state().tracks")) or js(sid, f"return {S}.plan().tracks.some((t) => /^bed_/.test(t.id))") == any(t.startswith("bed_") for t in st["tracks"]), f"{pk}: Undo takes the bed back")
                js(sid, "document.getElementById('pt-eda').click()")
                js(sid, "document.activeElement?.blur()")
                keys(sid, "4"); time.sleep(0.3)
                # Explain's words show below the HUD, not clipped by it.
                js(sid, f"{S}.tab('studio')"); js(sid, "document.getElementById('explain').click()"); time.sleep(0.4)
                vis = js(sid, "const w = document.getElementById('hudwords'), r = w.getBoundingClientRect(); const e = document.elementFromPoint(r.left + r.width / 2, r.top + Math.min(10, r.height / 2)); return !w.hidden && r.height > 4 && !!e && w.contains(e)")
                need(vis, f"{pk}: Explain's words are visible")
                js(sid, "document.getElementById('explain').click()")
                # Folds (studio_fold.js, above 760 px): a bar opens and folds its card, an open card
                # stays open through an edit's re-render, Expand lays the dock out as a console (a
                # column per family, every card open), Escape leaves it; explain-only words follow E.
                if js(sid, f"return {S}.folds().on"):
                    sound = lambda sid=sid: {k: o for k, o, _ in js(sid, f"return {S}.folds()")["cards"]["sound"]}
                    js(sid, f"{S}.dock('sound')"); time.sleep(0.2)
                    shut = next((k for k, o in sound().items() if not o), None)
                    if shut:
                        bar = f"document.querySelector('#sound [data-fold=\"{shut}\"] .foldbtn').click()"
                        js(sid, bar); time.sleep(0.2)
                        tid = js(sid, f"return {S}.state().sel.track")
                        lv = js(sid, f"return {S}.track('{tid}').strip?.level ?? 1")
                        js(sid, f"{S}.setLevel('{tid}', {lv} * 0.9)"); time.sleep(0.5)
                        need(sound().get(shut) is True, f"{pk}: an opened card stays open through an edit ({shut})")
                        js(sid, f"{S}.undo()"); time.sleep(0.3)
                        js(sid, bar); time.sleep(0.2)
                        need(sound().get(shut) is False, f"{pk}: its bar folds it again ({shut})")
                    js(sid, "document.getElementById('dockwide').click()"); time.sleep(0.5)
                    fw = js(sid, f"return {S}.folds()")
                    need(fw["wide"] and fw["cols"] and max(fw["cols"]) >= 2 and all(o for _, o, _ in fw["cards"]["sound"]), f"{pk}: the console has a column per family, every card open ({fw['cols']})")
                    need(js(sid, "return document.querySelector('#panel-studio > .centre').getBoundingClientRect().width === 0"), f"{pk}: the console takes the studio's width")
                    keys(sid, "\ue00c"); time.sleep(0.4)
                    need(not js(sid, f"return {S}.folds().wide") and not js(sid, "return document.querySelector('.foldcols')"), f"{pk}: Escape leaves the console")
                    xo = "return [...document.querySelectorAll('#panel-studio .xo')].filter((n) => n.offsetParent !== null).length"
                    off = js(sid, xo); js(sid, "document.getElementById('explain').click()"); time.sleep(0.3); on = js(sid, xo); js(sid, "document.getElementById('explain').click()")
                    need(off == 0 and on > 0, f"{pk}: explain-only words show only with Explain ({off} / {on})")
                # removing a layer whose track lights a map layer works in one edit.
                lt = js(sid, f"return (() => {{ const p = {S}.plan(); const ex = JSON.stringify(p.exhibit || {{}}); const t = p.tracks.find((x) => x.layer && !ex.includes('\"' + x.layer + '\"')); return t ? [t.id, t.layer] : null; }})()")
                ml = js(sid, f"return {S}.mapLayers()")
                if lt and ml:
                    js(sid, f"{S}.op([{{op: 'add', path: '/map', value: {{layers: {S}.mapLayers().map((m, q) => q === 0 ? {{...m, lit_by: '{lt[0]}'}} : m)}}}}], 'lit')")
                    js(sid, f"{S}.removeLayer('{lt[1]}')"); time.sleep(0.4)
                    need(not any(l["id"] == lt[1] for l in js(sid, f"return {S}.plan().layers")), f"{pk}: a layer whose track lights the map can be removed")
                    for _ in range(2): js(sid, f"{S}.undo()")  # the map edit and the removal
                # every control in the studio, the dock sections and the map has a name a
                # screen reader can say (axe is not vendored: this is its name rule, by hand).
                for sec in ("transform", "sound", "harmony"):
                    js(sid, f"{S}.dock('{sec}')"); time.sleep(0.2)
                    nameless = js(sid, """return [...document.querySelectorAll('#panel-studio button, #panel-studio input, #panel-studio select, #panel-studio [role=radio], #panel-studio [role=option]')].filter((n) => n.offsetParent !== null || n.closest('svg')).filter((n) => {
                        const own = (n.getAttribute('aria-label') || n.textContent || '').trim(); if (own) return false;
                        if (n.id && document.querySelector(`label[for="${n.id}"]`)) return false; if (n.closest('label') && n.closest('label').textContent.trim()) return false;
                        return true; }).map((n) => n.outerHTML.slice(0, 80)).slice(0, 4)""")
                    need(not nameless, f"{pk}: every {sec} control has a name ({nameless})")
                js(sid, f"{S}.tab('sources')"); time.sleep(0.5)
                woven = 0
                for src in idx["sources"]:
                    v = next((q["variable"] for q in src["variables"] if not q["variable"].endswith("_flag")), None)
                    js(sid, f"{S}.srcSelect('{src['id']}', '{v}')"); time.sleep(0.4)
                    # A flag variable counts as values only its labelled days: a null or code 0 is a gap.
                    fv = next((q["variable"] for q in src["variables"] if q["variable"].endswith("_flag")), None)
                    fp = WEB / src.get("page", {}).get("url", f"data/{src['id']}.json")
                    if fv and fp.exists():
                        arr = json.loads(fp.read_text(encoding="utf-8"))["arrays"][fv]
                        want = sum(1 for x in arr if x not in (None, 0))
                        title = js(sid, f"return [...document.querySelectorAll('button')].find((b) => b.querySelector('span')?.textContent === {json.dumps(fv)})?.title || ''")
                        need(f"{want:,} values, {len(arr) - want:,} gaps" in title, f"{pk}: {src['id']} {fv} counts its labelled days as values ({title}; want {want:,})")
                    labels =[x for x in js(sid, f"return {S}.weave()") if x.startswith("Add ") or x.startswith("Fuse ")]
                    # Nothing to weave: the panel folds away and its reason is in the Log, never at the foot of the page.
                    if not js(sid, "return document.getElementById('srcweave').textContent.trim()"):
                        hid = js(sid, "return document.getElementById('srcweave').closest('aside').hidden")
                        need(hid and any(m.startswith(src["title"] + ":") for m in js(sid, f"return {S}.log()")), f"{pk}: {src['id']} has nothing to weave: the panel folds and the Log says why")
                    if not labels:
                        continue
                    before = len(js(sid, f"return {S}.state().tracks"))
                    need(js(sid, f"return {S}.weaveClick({json.dumps(labels[0])})"), f"{pk}: {src['id']} '{labels[0]}' is enabled")
                    time.sleep(1.5)
                    after = js(sid, f"return {S}.state().tracks")
                    errs = js(sid, f"return {S}.log().slice(0, 2)")
                    if need(len(after) == before + 1 and js(sid, f"return {S}.scoreEquals()"), f"{pk}: {src['id']} woven in and laid down ({errs})"):
                        woven += 1
                    js(sid, f"{S}.undo()"); js(sid, f"{S}.undo()")
                # The Sources tab adds daily series to a daily clock, and any daily source to a clock by
                # period, and to a clock by spring year as water years. A pack on
                # another clock also offers its own variables in the catalogue.
                ck = js(sid, f"return {S}.plan().shapers")[0]
                if ck.get("kind") in ("daily_series", "snow_course") or ck.get("bucket"):
                    need(woven >= 1, f"{pk}: at least one source weaves in ({woven})")
                if ck.get("kind") == "time_series":
                    # The variables a source has that no shaper of the take reads (flags aside), as the page counts them.
                    ent = next(x for x in CAT["entries"] if x["id"] == pk)
                    urls = {s_["id"]: s_["url"] for s_ in [ent["source"], *ent.get("also", [])] if s_.get("url")}
                    shp = js(sid, f"return {S}.plan().shapers")
                    unused = []
                    for sid_ in sorted({x["source"] for x in shp}):
                        if sid_ not in urls or not urls[sid_].endswith(".json") or not (WEB / urls[sid_]).exists():
                            unused.append(f"{sid_}: not read here")  # unknown: the check runs
                            continue
                        dv = json.loads((WEB / urls[sid_]).read_text(encoding="utf-8"))["descriptor"]["variables"]
                        used = {f["variable"] for x in shp if x["source"] == sid_ for f in (x.get("fields") or [{"variable": x.get("variable")}])}
                        unused += [f"{sid_}.{v}" for v, m in dv.items() if len(m.get("dims", [])) == 2 and "flag_values" not in m.get("attributes", {}) and v not in used]
                    if unused:
                        need(js(sid, "return document.querySelectorAll('.morebox .field button').length") >= 1, f"{pk}: the catalogue offers its source's other variables ({unused[:4]})")
                    else:
                        not_applicable(f"{pk}: the catalogue's other variables (the take reads every variable of its sources)")
                print(f"{pk}: sources woven {woven}", file=sys.stderr)
                # A statistic over a window of days (bucket.around), on a clock by spring year: the
                # chips set the window, the words say it (choices only, even with values hidden), and
                # each year's value equals pandas on the source file.
                if ck.get("kind") == "snow_course":
                    winsrc = next((x for x in idx["sources"] if any(w.get("name") == "Around a day" for w in x["weave"])), None)
                    if need(winsrc, f"{pk}: a source offers the window recipe"):
                        v = next(q["variable"] for q in winsrc["variables"] if not q["variable"].endswith("_flag"))
                        js(sid, f"{S}.srcSelect('{winsrc['id']}', '{v}')"); time.sleep(0.4)
                        for c in ("Around a day", "Apr", "1", "14 days", "Half the days", "Mean"):
                            need(js(sid, f"return {S}.weaveClick({json.dumps(c)})"), f"{pk}: window chip {c}"); time.sleep(0.2)
                        want_why = f"{v} for 1 April, give or take 14 days, in each year: the mean of the values in those 29 days. A year with fewer than 15 values there is a rest."
                        why = js(sid, "return [...document.querySelectorAll('#srcweave .why')].map((p) => p.textContent).join('|')")
                        need(want_why in why, f"{pk}: the window's words ({why})")
                        pressed = js(sid, "return [...document.querySelectorAll('#srcweave [role=group]')].map((g) => g.getAttribute('aria-label') + ':' + [...g.querySelectorAll('button[aria-pressed=true]')].map((b) => b.textContent).join())")
                        need(all(x in pressed for x in ("Read as:Around a day", "Month:Apr", "Day:1", "Give or take:14 days", "At least:Half the days")), f"{pk}: the window's chips are pressed buttons in labelled groups ({pressed})")
                        js(sid, f"{S}.blind(true)"); js(sid, f"{S}.srcSelect('{winsrc['id']}', '{v}')"); time.sleep(0.4)
                        bwhy = js(sid, "return [...document.querySelectorAll('#srcweave .why')].map((p) => p.textContent).join('|')")
                        need(want_why in bwhy, f"{pk}: with values hidden the window's words are the same choices ({bwhy})")
                        js(sid, f"{S}.blind(false)"); js(sid, f"{S}.srcSelect('{winsrc['id']}', '{v}')"); time.sleep(0.4)
                        before = len(js(sid, f"return {S}.state().tracks"))
                        need(js(sid, f"return {S}.weaveClick({json.dumps('Add ' + v + ' as a layer')})"), f"{pk}: window Add is enabled"); time.sleep(1.5)
                        sh = js(sid, f"return {S}.plan().shapers").pop()
                        need(sh.get("bucket", {}).get("around") == {"month": 4, "day": 1, "days": 14} and sh["fields"][0].get("min_count") == 15 and sh["fields"][0]["stat"] == "mean", f"{pk}: the shaper carries the window ({sh.get('bucket')}, {sh['fields']})")
                        need(len(js(sid, f"return {S}.state().tracks")) == before + 1 and js(sid, f"return {S}.scoreEquals()"), f"{pk}: the window field woven in and laid down")
                        # Data parity: pandas on the source file, each site and year.
                        import numpy as np, pandas as pd
                        fv = js(sid, f"return {S}.fieldValues({json.dumps(sh['id'] + '.' + v)})")
                        fp = WEB / winsrc["page"]["url"]
                        doc = json.loads(fp.read_text(encoding="utf-8"))
                        tu = doc["descriptor"]["variables"]["time"]["units"]
                        days = pd.to_datetime(tu.split(" since ")[1].strip()[:10]) + pd.to_timedelta(doc["arrays"]["time"], unit="D")
                        sites = [x["id"] for x in doc["descriptor"]["sites"]]
                        arr, n = doc["arrays"][v], len(days)
                        lo, hi = pd.Timestamp(sh["from"]), pd.Timestamp(sh["to"])
                        mism, checked = [], 0
                        # Rows come in the shaper's site order (each row's voice is its place in the take).
                        for k_, row in enumerate(fv["rows"]):
                            i = sites.index(sh["sites"][k_])
                            # The page stages an f32 variable as f32 and the engine reads each as its shortest
                            # decimal (f32_dec), so pandas is given the same numbers.
                            f32 = doc["descriptor"]["variables"][v].get("dtype") == "f32"
                            ser = pd.Series([float("nan") if x is None else float(str(np.float32(x))) if f32 else x for x in arr[i * n:(i + 1) * n]], index=days, dtype=float)
                            ser = ser[(ser.index >= lo) & (ser.index <= hi)].dropna()
                            for lab, got in zip(fv["labels"], row["values"]):
                                c = pd.Timestamp(int(lab), 4, 1)
                                win = ser[(ser.index >= c - pd.Timedelta(days=14)) & (ser.index <= c + pd.Timedelta(days=14))]
                                want = win.mean() if len(win) >= 15 else None
                                checked += 1
                                if (want is None) != (got is None) or (want is not None and abs(want - got) > 1e-9 * max(1, abs(want))):
                                    mism.append((sh["sites"][k_], lab, got, want))
                        need(checked and not mism, f"{pk}: the window's values equal pandas ({checked} site-years, {len(mism)} apart: {mism[:3]})")
                        print(f"{pk}: window parity {checked} site-years, {sum(1 for r in fv['rows'] for x in r['values'] if x is not None)} with a value", file=sys.stderr)
                        js(sid, f"{S}.undo()"); js(sid, f"{S}.undo()")
        call("DELETE", f"/session/{sid}")
finally:
    res["assert_failures"] = fails
    res["not_applicable"] = NA
    (OUT / "timings.json").write_text(json.dumps(TIMES), encoding="utf-8")
    (OUT / "results.json").write_text(json.dumps(res, indent=1, default=str), encoding="utf-8")
    gd.terminate(); srv.terminate()
print(json.dumps({"failures": fails, "not_applicable": NA}, indent=1))
sys.exit(1 if fails else 0)
