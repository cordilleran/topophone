"""Headless Firefox: How often, in the Rhythm card of a take whose steps are grouped in measures. A track
struck once a measure reads its data only at the measure's first step; How often reads it at the
measure's own divisions. Checked in the Salt Spring Tides take, whose bowed cymbal plays every storm month:
  1. as shipped, the cymbal sounds at every step with a value, and the card says so;
  2. each choice writes the rhythm it names, sounds the steps it reads and no other, keeps a note's length
     in seconds, and leaves page and engine with the same score; the way back gives the take as it was;
  3. a play window that starts inside a measure still falls on the measure's beat;
  4. a take with no measures, and a drone, have no such control.
  python3 -I scripts/test_often.py <outdir> [--web <dir>]
Exits 1 on any failed check. Stdlib only."""
import argparse, http.server, json, socket, subprocess, sys, threading, time, urllib.request
from pathlib import Path

ap = argparse.ArgumentParser()
ap.add_argument("outdir", type=Path); ap.add_argument("--web", type=Path, default=Path(__file__).resolve().parent.parent / "web")
A = ap.parse_args(); A.outdir.mkdir(parents=True, exist_ok=True)


def free_port():
    with socket.socket() as k:
        k.bind(("127.0.0.1", 0))
        return k.getsockname()[1]


class H(http.server.SimpleHTTPRequestHandler):
    def __init__(self, *a, **k):
        super().__init__(*a, directory=str(A.web), **k)

    def log_message(self, *a):
        pass


PORT, GD, WS = free_port(), free_port(), free_port()
srv = http.server.ThreadingHTTPServer(("127.0.0.1", PORT), H)
threading.Thread(target=srv.serve_forever, daemon=True).start()
gd = subprocess.Popen(["geckodriver", "--port", str(GD), "--websocket-port", str(WS)], stdout=open(A.outdir / "geckodriver.log", "w"), stderr=subprocess.STDOUT)


def call(method, path, body=None):
    r = urllib.request.Request(f"http://127.0.0.1:{GD}{path}", json.dumps(body or {}).encode() if method == "POST" else None, {"Content-Type": "application/json"}, method=method)
    return json.loads(urllib.request.urlopen(r, timeout=400).read())["value"]


def load(sid, query=""):
    call("POST", f"/session/{sid}/url", {"url": f"http://127.0.0.1:{PORT}/studio.html{query}"})
    for _ in range(300):
        if call("POST", f"/session/{sid}/execute/sync", {"script": "return !!(window.__studio && window.__studio.ready)", "args": []}):
            return True
        time.sleep(0.2)
    return False


out = {"checks": 0, "failures": []}


def need(ok, what):
    out["checks"] += 1
    if not ok:
        out["failures"].append(what)


try:
    for _ in range(100):
        try:
            urllib.request.urlopen(f"http://127.0.0.1:{GD}/status", timeout=2); break
        except OSError:
            time.sleep(0.2)
    sid = call("POST", "/session", {"capabilities": {"alwaysMatch": {"browserName": "firefox", "moz:firefoxOptions": {"args": ["-headless"], "prefs": {"media.volume_scale": "0.0"}}}}})["sessionId"]
    call("POST", f"/session/{sid}/timeouts", {"script": 60000})
    js = lambda s: call("POST", f"/session/{sid}/execute/sync", {"script": s, "args": []})
    S = "window.__studio"
    row = "[...document.querySelectorAll('#sound [role=radiogroup]')].find((g) => g.getAttribute('aria-label').endsWith(' how often'))"
    press = lambda label: js(f"const b = [...({row})?.children || []].find((x) => x.querySelector('.cap').textContent === {json.dumps(label)}); b?.click(); return !!b")
    chosen = lambda: js(f"return ({row})?.querySelector('[aria-checked=true] .cap')?.textContent ?? null")
    words = lambda: js("return document.querySelector('#sound .oftenwords')?.textContent ?? null")
    # The steps a track's notes start at, and their lengths; and the steps where its gate has a value.
    notes = lambda id: js(f"const s = {S}.score(), i = s.tracks.findIndex((t) => t.id === '{id}'), n = s.notes.filter((x) => x.track === i); return {{bars: [...new Set(n.map((x) => x.bar))].sort((a, b) => a - b), dur: [...new Set(n.map((x) => x.dur.toFixed(3)))]}}")
    has = lambda id: js(f"return {S}.fieldValues({S}.track('{id}').emitter.gate).rows[0].values.map((x, i) => (x == null ? -1 : i)).filter((i) => i >= 0)")
    same = lambda what: need(js(f"return {S}.scoreEquals()"), f"{what}: page score = engine score")
    need(load(sid, "?pack=saltspring"), "the Tides take gets ready")
    js("const s = document.getElementById('take'); s.value = 'take_saltspring_tides'; s.dispatchEvent(new Event('change'))")
    for _ in range(150):
        if js(f"return {S}.state().take") == "take_saltspring_tides" and js(f"return !!{S}.track('wind')"):
            break
        time.sleep(0.2)
    need(js(f"return {S}.state().take") == "take_saltspring_tides", "the Tides take is open")
    # 1. As shipped.
    js(f"{S}.selectTrack('wind')")
    storms, n = has("wind"), notes("wind")
    need(len(storms) == 73 and n["bars"] == storms, f"1: the cymbal sounds in every storm month: {len(n['bars'])} of {len(storms)}")
    need(chosen() == "Every step", f"1: the card shows Every step: {chosen()}")
    need(words() == "73 values in the steps played; 73 are heard.", f"1: the count in words: {words()}")
    shipped, length = js(f"return JSON.stringify({S}.plan())"), n["dur"]
    # 2. Each choice, and the way back.
    ms = js(f"return {S}.measure().steps")
    for label, every in (("Every 3 steps", 3), ("Every 2 steps", 2), ("Once a measure", ms), ("Every step", 1)):
        need(press(label), f"2: {label} is offered")
        n, by = notes("wind"), js(f"return {S}.track('wind').sampler?.by ?? null")
        need((by is None) if label == "Once a measure" else (by["kind"] == "every" and by["every"] == every), f"2: {label} writes its rhythm: {by}")
        want = [i for i in storms if i % every == 0]
        need(n["bars"] == want, f"2: {label} sounds the {len(want)} steps it reads: {len(n['bars'])}")
        need(n["dur"] == length, f"2: {label} keeps the note's length: {n['dur']}, was {length}")
        need(words() == f"73 values in the steps played; {len(want)} are heard.", f"2: {label} in words: {words()}")
        need(chosen() == label, f"2: {label} is the one chosen: {chosen()}")
        same(f"2: {label}")
    need(js(f"return JSON.stringify({S}.plan())") == shipped, "2: back at Every step, the take is as it was")
    js(f"{S}.selectTrack('freshet')")
    need(js("return document.querySelector('#sound .rhythm').textContent.includes('Its run of notes plays only once a measure')"), "2: a track with a run of notes says what the other choices do")
    js(f"{S}.selectTrack('wind')")
    # 2b. From any rhythm to any other, in either row, a note rings as long as it did.
    shape = lambda label: js(f"return {S}.pick([...document.querySelectorAll('#sound [role=radiogroup]')].map((g) => g.getAttribute('aria-label')).find((x) => x.endsWith(' rhythm')), {json.dumps(label)})")
    kinds = js("return [...[...document.querySelectorAll('#sound [role=radiogroup]')].find((g) => g.getAttribute('aria-label').endsWith(' rhythm')).children].filter((b) => !b.disabled).map((b) => (b.querySelector('.cap') || b).textContent)")
    need(len(kinds) >= 5, f"2b: the pattern row offers its rhythms: {kinds}")
    path = [k for a in kinds for b in kinds if a != b for k in (a, b)]
    for i, label in enumerate(path):
        shape(label)
        got, by = [float(x) for x in notes("wind")["dur"]], js(f"return {S}.track('wind').sampler?.by ?? null")
        # A note is at most 16 slots: a fine grid may cut it, and the next rhythm gives it back.
        cell = (by or {}).get("cell", {})
        slot = (1 / cell["per_step"] if "per_step" in cell else cell["steps"]) * js(f"return {S}.plan().clock.step_seconds") if cell else None
        want = min(float(length[0]), 16 * slot) if slot else float(length[0])
        need(got and all(abs(x - want) <= 0.0015 for x in got), f"2b: {path[i - 1] if i else 'Every step'} to {label} keeps the note's length: {got[:3]}, want {want:.3f}")
    for label in ("Every step", kinds[0], "Every 3 steps", "Once a measure", "Every step"):
        press(label) or shape(label)
        need(notes("wind")["dur"] == length, f"2b: {label}, across the two rows, keeps the note's length: {notes('wind')['dur'][:3]}")
    need(js(f"return JSON.stringify({S}.plan())") == shipped, "2b: and the take is as it was")
    # 2c. A length cut by a fine grid comes back after an Undo too.
    shape("Grid"); shape("Every nth"); js(f"{S}.undo()"); press("Every step")
    need(notes("wind")["dur"] == length, f"2c: after an Undo to a cut length, the next rhythm gives the length back: {notes('wind')['dur'][:3]}")
    # 2d. The slots or cells of one rhythm, changed: a note rings as long as it did, and Every step brings the take back.
    pick = lambda end, label: js(f"return {S}.pick([...document.querySelectorAll('#sound [role=radiogroup]')].map((g) => g.getAttribute('aria-label')).find((x) => x.endsWith({json.dumps(end)})), {json.dumps(label)})")
    for kind, which, labels in (("Spread", " slots", ("5", "2", "7")), ("Grid", " grid cell", ("1", "2"))):
        pick(" how often", "Every step"); pick(" rhythm", kind)
        for label in labels:
            was = js(f"return JSON.stringify({S}.track('wind').sampler)")
            pick(which, label)
            need(js(f"return JSON.stringify({S}.track('wind').sampler)") != was, f"2d: {kind}, {label}: the rhythm changes")
            got = notes("wind")["dur"]
            need(got and all(abs(float(x) - float(length[0])) <= 0.0015 for x in got), f"2d: {kind}, {label} of{which} keeps the note's length: {got[:3]}, was {length[0]}")
        pick(" how often", "Every step")
        need(notes("wind")["dur"] == length, f"2d: after {kind}, Every step gives the length back: {notes('wind')['dur'][:3]}")
    need(js(f"return JSON.stringify({S}.plan())") == shipped, "2d: and the take is as it was")
    # 3. A window that starts two steps into a measure.
    js(f"const b = {S}.score().bars; {S}.op([{{op: 'replace', path: '/clock/play', value: [b[2].label, b[200].label]}}])")
    off = js(f"return {S}.measure().off")
    need(off == 2, f"3: the window starts inside a measure: {off}")
    here = has("wind")
    for label, every in (("Every 3 steps", 3), ("Once a measure", ms)):
        press(label)
        want = [i for i in here if (i + off) % every == 0]
        need(want and notes("wind")["bars"] == want, f"3: {label} falls on the measure's beat: {notes('wind')['bars']}, want {want}")
        need(chosen() == label, f"3: {label} is the one chosen: {chosen()}")
        same(f"3: {label}")
    # 4. Where it does not belong.
    js(f"{S}.selectTrack('bed')")
    need(js(f"return !({row})"), "4: a drone has no How often")
    js(f"{S}.op([{{op: 'replace', path: '/clock/measure_steps', value: null}}]); {S}.selectTrack('rain')")
    need(js(f"return !({row}) && !!document.querySelector('#sound .rhythm')"), "4: with no measures, the Rhythm card has no How often")
    call("DELETE", f"/session/{sid}")
finally:
    gd.terminate(); srv.shutdown()
print(json.dumps(out, indent=1))
sys.exit(1 if out["failures"] or not out["checks"] else 0)
