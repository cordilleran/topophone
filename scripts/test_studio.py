"""Headless Firefox run of the studio:
  python3 -I scripts/test_studio.py <outdir> [--packs a,b] [--roll] [--web <dir>]
--packs runs those packs alone; --roll adds the roll export, which the page hides (D92); --web
tests another copy of the page. With no option every pack runs. scripts/check.sh picks for you.
For each pack with a take: open it; for the layered take, play with a loop, switch a layer's
transform while it plays (the player is not restarted and the score is the engine's), unload and
reload a layer, duplicate one, change the harmony root (the drone follows), undo, and open the Map
and Composer tabs. Screenshots at DPR 1 and 2. Exits 1 on any failed check. Stdlib only."""
import argparse, base64, json, re, socket, subprocess, sys, time, urllib.error, urllib.request
from pathlib import Path

ap = argparse.ArgumentParser()
ap.add_argument("outdir", type=Path); ap.add_argument("--packs"); ap.add_argument("--roll", action="store_true")
ap.add_argument("--web", type=Path, default=Path(__file__).resolve().parent.parent / "web")
ARGS = ap.parse_args()
OUT, WEB = ARGS.outdir, ARGS.web; OUT.mkdir(parents=True, exist_ok=True)
CAT = json.loads((WEB / "data/catalogue.json").read_text())
TAKES = [x["id"] for x in CAT["entries"] if any(p["kind"] == "take/1" for p in x.get("plans", []))]
PACKS = ARGS.packs.split(",") if ARGS.packs else TAKES
if set(PACKS) - set(TAKES):
    sys.exit(f"no take in pack {sorted(set(PACKS) - set(TAKES))}; the packs are {TAKES}")


def free_port():
    with socket.socket() as k:
        k.bind(("127.0.0.1", 0))
        return k.getsockname()[1]


PORT, GD, WS = free_port(), free_port(), free_port()
srv = subprocess.Popen([sys.executable, "-m", "http.server", str(PORT), "--bind", "127.0.0.1"], cwd=WEB, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
gd = subprocess.Popen(["geckodriver", "--port", str(GD), "--websocket-port", str(WS)], stdout=open(OUT / "geckodriver.log", "w"), stderr=subprocess.STDOUT)


def call(method, path, body=None, timeout=300):
    req = urllib.request.Request(f"http://127.0.0.1:{GD}{path}", method=method, data=None if body is None else json.dumps(body).encode(), headers={"Content-Type": "application/json"})
    try:
        with urllib.request.urlopen(req, timeout=timeout) as r:
            return json.loads(r.read())["value"]
    except urllib.error.HTTPError as e:
        v = json.loads(e.read() or b"{}").get("value", {})
        raise RuntimeError(f"{path}: {v.get('message')}\n{str(v.get('stacktrace'))[:600]}") from None


def up(limit=20):
    t = time.time()
    while time.time() - t < limit:
        try:
            urllib.request.urlopen(f"http://127.0.0.1:{GD}/status", timeout=2)
            urllib.request.urlopen(f"http://127.0.0.1:{PORT}/studio.html", timeout=2)
            return
        except OSError:
            time.sleep(0.2)
    raise SystemExit("geckodriver or the page server did not start")


def session(dpr):
    caps = {"capabilities": {"alwaysMatch": {"browserName": "firefox", "moz:firefoxOptions": {"args": ["-headless", "--width=1440", "--height=1000"], "prefs": {"media.volume_scale": "0.0", "layout.css.devPixelsPerPx": str(dpr), "media.autoplay.default": 0}}}}}
    sid = call("POST", "/session", caps)["sessionId"]
    call("POST", f"/session/{sid}/timeouts", {"script": 600000})
    return sid


def js(sid, script, args=None, asynch=False, timeout=300):
    return call("POST", f"/session/{sid}/execute/{'async' if asynch else 'sync'}", {"script": script, "args": args or []}, timeout)


def wait(sid, cond, limit=90):
    t = time.time()
    while time.time() - t < limit:
        r = js(sid, f"return {cond}")
        if r:
            return r
        time.sleep(0.2)
    return None


def keys(sid, k):
    call("POST", f"/session/{sid}/actions", {"actions": [{"type": "key", "id": "kb", "actions": sum(([{"type": "keyDown", "value": c}, {"type": "keyUp", "value": c}] for c in k), [])}]})


def chord(sid, mod, k):
    # A held modifier: down, the key, up, then up the modifier (keys() releases each at once).
    call("POST", f"/session/{sid}/actions", {"actions": [{"type": "key", "id": "kb", "actions": [{"type": "keyDown", "value": mod}, {"type": "keyDown", "value": k}, {"type": "keyUp", "value": k}, {"type": "keyUp", "value": mod}]}]})
    call("DELETE", f"/session/{sid}/actions")


def blur(sid):
    js(sid, "document.activeElement && document.activeElement.blur(); document.body.focus();")


def shot(sid, name):
    (OUT / f"{name}.png").write_bytes(base64.b64decode(call("GET", f"/session/{sid}/screenshot")))


fails, res = [], {}


MAN = json.loads((WEB / "samples/manifest.json").read_text())
LAZY = [k for k, v in MAN.items() if isinstance(v, list) and k != "core" and k not in MAN["core"]]
LAZY_DONE = []  # the pack where the sampled-voice check ran
TIMES, LAST = [], [time.time()]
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
            if dpr == 1 and st["layers"]:
                L = st["layers"][0]["id"]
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
                    need(js(sid, f"return {S}.state()")["layers"][0]["preset"] == name or "per-voice" in str(js(sid, f"return {S}.diag.errors")[-1:]), f"{key}: the layer takes {name} ({js(sid, f'return {S}.diag.errors')[-1:]})")
                b = js(sid, f"return {S}.state()")
                swaps = js(sid, f"return {S}.diag.swaps")
                r["swaps"] = swaps
                need(b["playing"] and b["starts"] == a["starts"], f"{key}: transforms swapped in without a restart ({a['starts']} -> {b['starts']})")
                need(b["layers"][0]["preset"] == "Fit 0-1", f"{key}: the layer reads Fit 0-1 ({b['layers'][0]})")
                need(js(sid, f"return {S}.scoreEquals()"), f"{key}: after live edits, page score = engine score")
                need(all(s["build_ms"] < 400 for s in swaps), f"{key}: each rebuild under 400 ms ({[s['build_ms'] for s in swaps]})")
                # Unload and reload the layer: its tracks leave and come back.
                n0 = len(b["tracks"])
                js(sid, f"{S}.toggle('{L}')")
                c = js(sid, f"return {S}.state()")
                need(len(c["tracks"]) == n0 - 1 and c["playing"], f"{key}: unloading a layer takes its track off ({n0} -> {len(c['tracks'])})")
                js(sid, f"{S}.toggle('{L}')")
                need(len(js(sid, f"return {S}.state()")['tracks']) == n0, f"{key}: reloading brings it back")
                # Duplicate: one more layer and one more track.
                js(sid, f"{S}.duplicate('{L}')")
                dd = js(sid, f"return {S}.state()")
                need(len(dd["layers"]) == len(b["layers"]) + 1 and len(dd["tracks"]) == n0 + 1, f"{key}: duplicate adds a layer and its track")
                # Harmony: a root change moves the drone to the root's pitch class.
                h0 = dd["harmony"]["root_midi"]
                js(sid, f"{S}.harmony({h0 + 2}, 'Minor pentatonic')")
                h = js(sid, f"return {S}.state()")
                r["harmony"] = {"before": h0, "after": h["harmony"], "drones": h["drones"]}
                need(h["harmony"]["root_midi"] == h0 + 2 and h["harmony"]["scale"] == [0, 3, 5, 7, 10], f"{key}: harmony set")
                need(all((m - (h0 + 2)) % 12 == 0 for m in h["drones"]), f"{key}: drones follow the root ({h['drones']})")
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
                js(sid, f"{S}.tab('composer')")
                need(js(sid, "return document.querySelectorAll('#preview .blk').length") >= 3 and js(sid, "return document.getElementById('preview').getBoundingClientRect().height > 100"), f"{key}: composer shows blocks")
                shot(sid, f"{key}_composer")
                js(sid, f"{S}.tab('studio')")
                # two root rises keep each drone within a tritone of where it was.
                d0 = js(sid, f"return {S}.state()")["drones"]
                for up_ in (1, 2):
                    js(sid, f"{S}.harmony({h0 + up_}, null)")
                    hh = js(sid, f"return {S}.state()")
                    need(all(abs(m - o) <= 6 and (m - (h0 + up_)) % 12 == 0 for m, o in zip(hh["drones"], d0)), f"{key}: drones follow a root rise of {up_} nearby ({d0} -> {hh['drones']})")
                # a step field becomes a layer, and the transforms work on it.
                step = next((f["name"] for f in js(sid, f"return {S}.fieldInfo()") if f["voices"] is None), None)
                if need(step is not None, f"{key}: the take has a step field"):
                    nl = len(js(sid, f"return {S}.state()")["layers"])
                    js(sid, f"{S}.add('{step}')")
                    st2 = js(sid, f"return {S}.state()")
                    need(len(st2["layers"]) == nl + 1, f"{key}: step field {step} added as a layer ({js(sid, f'return {S}.diag.errors')[-1:]})")
                    for name in ("Top quarter", "Share of usual", "Smooth 7"):
                        js(sid, f"{S}.preset('{name}')")
                        need(js(sid, f"return {S}.state()")["layers"][-1]["preset"] == name, f"{key}: step layer takes {name} ({js(sid, f'return {S}.diag.errors')[-1:]})")
                # Percentiles: the two ends write a slice, kept stretched or in place; the whole range removes it.
                def slide(label, v):
                    js(sid, f"const r = [...document.querySelectorAll('input[type=range]')].find((x) => (x.getAttribute('aria-label') || '').endsWith('{label}')); r.value = '{v}'; r.dispatchEvent(new Event('input')); r.dispatchEvent(new Event('change'));")
                def press(group, text):
                    js(sid, f"const g = [...document.querySelectorAll('[role=radiogroup]')].find((x) => (x.getAttribute('aria-label') || '').endsWith('{group}')); [...g.querySelectorAll('button')].find((b) => b.textContent.trim() === '{text}').click();")
                steps_of = lambda: js(sid, f"return {S}.plan().layers.find((l) => l.id === '{L}').steps")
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
                    for k, stp in enumerate(tut["steps"]):
                        if stp.get("try"):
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
                        need(w["off"] < 0.1 and w["apart"] < 0.03, f"{key}: the WAV is at the level heard ({w['off']:.4f} dB, {w['apart']:.4f} apart)")
                        need(w["duration"] - 0.001 <= w["seconds"] <= w["duration"] + 4.001 and 0 < w["peak"] < 0.991, f"{key}: the WAV is as long as the take ({w['seconds']} of {w['duration']})")
                        need("Sources: " in w["info"] and "(" in w["info"].split("Sources: ")[1] and "ICMT" in w["info"] and (not e.get("credits") or e["credits"][:30] in w["info"]), f"{key}: the WAV carries the credits")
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
                        rp = OUT / f"{key}_roll.html"; rp.write_text(roll)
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
                    ct = js(sid, f"return {S}.pick({json.dumps(who0 + ' notes per step')}, '3') || null")
                    if need(ct or "count" not in tr0["emitter"] or "fixed" not in tr0["emitter"]["count"], f"{key}: the Sound section offers notes per step"):
                      if ct:
                        need(js(sid, f"return {S}.track('{t0}').emitter.count.fixed") == 3, f"{key}: three notes per step accepted ({js(sid, f'return {S}.diag.errors')[-1:]})")
                        js(sid, f"{S}.undo()")
                        print(f"{key}: notes-per-step check ran", file=sys.stderr)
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
                need("newer version" in msg and "Topophone 9.0.0" in msg and "sg-take/3" in msg, f"{key}: a newer take is refused in words ({msg})")
                need(js(sid, f"return [{S}.state().take, document.getElementById('take').options.length]") == before, f"{key}: a newer take file leaves the page as it was")
                need(js(sid, "return /^\\d+\\.\\d+\\.\\d+$/.test(document.getElementById('ver').textContent)"), f"{key}: the page shows its version")
                # unloading the first layer leaves the next tracks' notes on their own lanes.
                js(sid, f"{S}.toggle('{L}')")
                lanes = js(sid, "return [...document.querySelectorAll('.track')].map((t) => t.querySelectorAll('.lane svg rect, .lane svg polygon, .lane svg .hitmark').length)")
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
            idx = json.loads((WEB / "data/sources_index.json").read_text())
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
                        js(sid, f"{S}.pick({json.dumps(who + ' plays as')}, 'Drone')")
                        need(js(sid, f"return {S}.track('{tid}').emitter.type") == "hold" and js(sid, f"return {S}.state().tracks")[-1] == tid and js(sid, f"return {S}.scoreEquals()"), f"{pk}: {tid} plays as a drone in place")
                        js(sid, f"{S}.pick({json.dumps(who + ' plays as')}, 'Notes')")
                        need(js(sid, f"return {S}.track('{tid}').emitter.type") == "series", f"{pk}: and back to notes")
                        js(sid, f"{S}.undo()"); js(sid, f"{S}.undo()")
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
                # Explain moves nothing; the dock switches by key and widens; removing a
                # layer repaints no other.
                blur(sid); top0 = js(sid, "return document.getElementById('tracks').getBoundingClientRect().top")
                keys(sid, "e"); time.sleep(0.3); top1 = js(sid, "return document.getElementById('tracks').getBoundingClientRect().top"); keys(sid, "e"); time.sleep(0.2)
                need(abs(top1 - top0) < 1 and js(sid, "return !document.getElementById('hudwords').hidden") is False, f"{pk}: Explain overlays and moves nothing ({top0} -> {top1})")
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
                    if js(sid, f"return {S}.score().voices.length") > 1 and js(sid, f"return !!{S}.track('{ser}').emitter.register"):
                        js(sid, f"{S}.selectTrack('{ser}')"); js(sid, f"{S}.dock('sound')")
                        o0 = js(sid, f"return {S}.track('{ser}').emitter.register.order")
                        want = "lat" if o0 != "lat" else "lon"
                        need(js(sid, f"return {S}.pick({json.dumps(who + ' pitch order')}, {json.dumps('South to north' if want == 'lat' else 'West to east')})")
                             and js(sid, f"return {S}.track('{ser}').emitter.register.order") == want and js(sid, f"return {S}.scoreEquals()"), f"{pk}: pitch order picks {want}")
                        ok = js(sid, f"const r = document.querySelector('[aria-label={json.dumps(who + ' stagger')}]'); if (!r) return false; r.value = '0.5'; r.dispatchEvent(new Event('change')); return true")
                        need(ok and abs(js(sid, f"return {S}.track('{ser}').emitter.stagger") - 0.5) < 1e-9 and js(sid, f"return {S}.scoreEquals()"), f"{pk}: Stagger sets 0.5")
                        for _ in range(2): js(sid, f"{S}.undo()")
                        need(js(sid, f"return {S}.track('{ser}')") == tr, f"{pk}: Undo restores the track after pitch order and stagger")
                    # The window: a take that has one plays all on the first press; then the loop's span is kept.
                    win0 = js(sid, f"return {S}.plan().clock.play || null")
                    loop0 = js(sid, "return [document.getElementById('loopa').value, document.getElementById('loopb').value]")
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
                    for _ in range(3 if win0 else 2): js(sid, f"{S}.undo()")
                    need(js(sid, f"return {S}.plan().clock.play || null") == win0, f"{pk}: Undo restores the take's own window ({win0})")
                    js(sid, "const [x, y] = arguments[0]; const a = document.getElementById('loopa'), b = document.getElementById('loopb'); b.value = y; b.dispatchEvent(new Event('change')); a.value = x; a.dispatchEvent(new Event('change'))", [loop0])
                    print(f"{pk}: S2 controls checked, window {nw} of {nb} bars")
                    # Measures: the stepper, the readout, snapping, notes a measure, one value a measure, undo.
                    doc0 = js(sid, f"return {S}.plan()")
                    click = lambda label: js(sid, "const b = [...document.querySelectorAll('button')].find((x) => x.getAttribute('aria-label') === arguments[0]); if (!b || b.disabled) return false; b.focus(); b.click(); return true", [label])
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
                        for _ in range(n_ed): js(sid, f"{S}.undo()")
                        need(js(sid, f"return {S}.plan()") == doc0, f"{pk}: Undo restores the take after the measures")
                        js(sid, "const [x, y] = arguments[0]; const a = document.getElementById('loopa'), b = document.getElementById('loopb'); a.value = '0'; a.dispatchEvent(new Event('change')); b.value = y; b.dispatchEvent(new Event('change')); a.value = x; a.dispatchEvent(new Event('change'))", [loop0])
                        js(sid, f"{S}.selectTrack('{ser}')"); js(sid, f"{S}.dock('sound')")
                        print(f"{pk}: measures checked, {n_ed} edits undone")
                    # The level is measured again after an edit, so a louder voice never clips. The first
                    # series track gets each struck voice in turn; the output stays under the ceiling.
                    doc1 = js(sid, f"return {S}.plan()")
                    js(sid, f"{S}.selectTrack('{ser}')"); js(sid, f"{S}.dock('sound')")
                    nmv = js(sid, f"return {S}.plan().tracks.find((t) => t.id === '{ser}').name") or ser
                    if js(sid, f"return {S}.level().take") and js(sid, f"return {S}.pick({json.dumps(nmv + ' voice family')}, 'Struck')"):
                        rev1 = js(sid, f"return {S}.level().take")
                        # The measure of this edit, not one still running for an earlier edit.
                        settled = wait(sid, f"{S}.level().take === {S}.state().take + '@' + {S}.state().rev", 60)
                        pk_out = js(sid, f"const d = arguments[arguments.length - 1]; {S}.offline(22050, 8).then((r) => d(r.peak), (e) => d('ERR ' + e));", asynch=True, timeout=120)
                        need(settled and js(sid, f"return {S}.level().take") != rev1 and isinstance(pk_out, float) and pk_out < 0.97, f"{pk}: a louder voice is measured again and stays under the ceiling ({rev1}, {pk_out})")
                        print(f"{pk}: level after an edit checked, peak {pk_out}")
                    while js(sid, f"return {S}.plan()") != doc1:
                        js(sid, f"{S}.undo()")
                    # Octave: the whole track down, then back as written, which removes the key.
                    oct0 = js(sid, f"return {S}.plan()")
                    js(sid, f"{S}.selectTrack('{ser}')"); js(sid, f"{S}.dock('sound')")
                    nm = js(sid, f"return {S}.plan().tracks.find((t) => t.id === '{ser}').name") or ser
                    moved = js(sid, f"return {S}.pick({json.dumps(nm + ' octave')}, '+1')")
                    got = js(sid, f"return {S}.plan().tracks.find((t) => t.id === '{ser}').octave ?? null")
                    need(moved and got == 1 and js(sid, f"return {S}.scoreEquals()"), f"{pk}: Octave +1 moves the track ({moved}, {got})")
                    js(sid, f"{S}.pick({json.dumps(nm + ' octave')}, '0')")
                    need(js(sid, f"return {S}.plan()") == oct0, f"{pk}: Octave 0 leaves no key behind")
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
                    if js(sid, f"return {S}.pick({json.dumps(who + ' pan mode')}, 'Fixed')"):
                        pans = {n["pan"] for n in js(sid, f"return {S}.score().notes.filter((n) => n.track === {ci})")}
                        need(pans == {0}, f"{pk}: Fixed pan puts every note at the centre ({sorted(pans)[:3]})")
                        js(sid, f"{S}.pick({json.dumps(who + ' pan mode')}, 'Spread')")
                        pans = {n["pan"] for n in js(sid, f"return {S}.score().notes.filter((n) => n.track === {ci})")}
                        nv = js(sid, f"return {S}.score().tracks[{ci}]") 
                        need(len(pans) >= 2 or len({n["voice"] for n in js(sid, f"return {S}.score().notes.filter((n) => n.track === {ci})")}) < 2, f"{pk}: Spread 0.7 gives distinct pans ({len(pans)})")
                        js(sid, f"{S}.undo()"); js(sid, f"{S}.undo()")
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
                # titled axes with units and round ticks; a keyboard readout;
                # Log relabels without an edit, or says why not; blind mode shows no value.
                ser7 = next((t for t in js(sid, f"return {S}.state().tracks") if js(sid, f"return {S}.track('{t}').emitter.type") in ("series", "hold")), None)
                if ser7:
                    js(sid, f"{S}.selectTrack('{ser7}')"); time.sleep(0.3)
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
                        need(js(sid, "return /above zero/.test(document.querySelector('.popover').textContent)"), f"{pk}: Log off says why")
                    keys(sid, "\ue00c"); time.sleep(0.2)
                    js(sid, "document.getElementById('hide').click()"); time.sleep(0.5)
                    leaks = js(sid, "return [...document.querySelectorAll('#eda text, #eda dd, #eda td')].map((t) => t.textContent).filter((x) => /[0-9]\\.[0-9]/.test(x)).slice(0, 3)")
                    need(not leaks, f"{pk}: blind mode shows no value in the EDA ({leaks})")
                    js(sid, "document.getElementById('hide').click()"); time.sleep(0.4)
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
                if not js(sid, f"return {S}.plan().harmony.changes"):
                    js(sid, f"{S}.dock('harmony')"); sc0 = js(sid, f"return JSON.stringify({S}.score().notes)")
                    js(sid, "[...document.querySelectorAll('[aria-label=\"Progression starters\"] button')].find((b) => b.textContent === 'I IV V I').click()"); time.sleep(0.5)
                    pr = js(sid, f"return {S}.plan().harmony.progression || []")
                    need(len(pr) == 4 and js(sid, "return document.querySelectorAll('#chords .chord').length") == 4 and js(sid, f"return {S}.scoreEquals()"), f"{pk}: I IV V I lays four chords ({len(pr)})")
                    bars = js(sid, f"return {S}.score().bars.map((b) => b.label)")
                    if len(pr) == 4:
                        b1 = bars.index(pr[1]["from"]); b2 = bars.index(pr[2]["from"])
                        # Block 2 (IV) moves pitches against the one-chord score (an in-key IV may keep
                        # the same pitch classes, so pitches are compared, not classes).
                        old = [n["midi"] for n in json.loads(sc0) if b1 <= n["bar"] < b2]
                        new = [n["midi"] for n in js(sid, f"return {S}.score().notes.filter((n) => n.bar >= {b1} && n.bar < {b2})")]
                        need(old != new or not old, f"{pk}: block 2 moves pitches against one chord ({old[:4]} / {new[:4]})")
                        js(sid, f"{S}.bed('0')")
                        js(sid, "document.getElementById('pt-drones').click()"); time.sleep(0.3)
                        js(sid, "[...document.querySelectorAll('#dronespane button')].find((b) => b.textContent === 'Drones follow the chords').click()"); time.sleep(0.4)
                        js(sid, "document.getElementById('pt-eda').click()")
                        bi = js(sid, f"return {S}.score().tracks.findIndex((t) => t.id === 'bed_0')")
                        mids = js(sid, f"return {S}.score().drone.filter((d) => d.track === {bi}).map((d) => d.midi)")
                        ch = sum(1 for a_, b_ in zip(mids, mids[1:]) if a_ != b_)
                        need(ch == 3, f"{pk}: a following bed drone changes note three times ({ch})")
                        js(sid, f"{S}.undo()"); js(sid, f"{S}.undo()")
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
                    labels = [x for x in js(sid, f"return {S}.weave()") if x.startswith("Add ") or x.startswith("Fuse ")]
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
                # The Sources tab adds daily series to a daily clock. A pack on another clock offers its
                # own variables in the catalogue instead.
                if any(x.get("kind") == "time_series" for x in js(sid, f"return {S}.plan().shapers")[:1]):
                    need(js(sid, "return document.querySelectorAll('.morebox .field button').length") >= 1, f"{pk}: the catalogue offers its source's other variables")
                else:
                    need(woven >= 1, f"{pk}: at least one source weaves in ({woven})")
                print(f"{pk}: sources woven {woven}", file=sys.stderr)
        call("DELETE", f"/session/{sid}")
finally:
    res["assert_failures"] = fails
    (OUT / "timings.json").write_text(json.dumps(TIMES))
    (OUT / "results.json").write_text(json.dumps(res, indent=1, default=str))
    gd.terminate(); srv.terminate()
print(json.dumps({"failures": fails}, indent=1))
sys.exit(1 if fails else 0)
