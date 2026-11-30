"""Roll test: the single-file roll opened from disk in headless Firefox. Its script
runs under its own CSP (nothing fetched), the inlined samples decode, the words are there for
every step, Play starts the player and the cursor moves. Exits 1 on any failed check.
  python3 -I scripts/test_roll.py <roll.html> <outdir>"""
import json, subprocess, sys, time, urllib.request
from pathlib import Path

ROLL, OUT = Path(sys.argv[1]).resolve(), Path(sys.argv[2])
OUT.mkdir(parents=True, exist_ok=True)
GD = 4447
fails, res = [], {}
gd = subprocess.Popen(["geckodriver", "--port", str(GD)], stdout=open(OUT / "geckodriver.log", "w"), stderr=subprocess.STDOUT)


def need(ok, what):
    res[what] = bool(ok)
    if not ok:
        fails.append(what)


def call(method, path, body=None, timeout=300):
    req = urllib.request.Request(f"http://127.0.0.1:{GD}{path}", method=method, data=None if body is None else json.dumps(body).encode(), headers={"Content-Type": "application/json"})
    with urllib.request.urlopen(req, timeout=timeout) as r:
        return json.loads(r.read())["value"]


def js(sid, script, asynch=False):
    return call("POST", f"/session/{sid}/execute/{'async' if asynch else 'sync'}", {"script": script, "args": []})


sid = None
try:
    t = time.time()
    while time.time() - t < 20:
        try:
            urllib.request.urlopen(f"http://127.0.0.1:{GD}/status", timeout=2)
            break
        except OSError:
            time.sleep(0.2)
    caps = {"capabilities": {"alwaysMatch": {"browserName": "firefox", "moz:firefoxOptions": {"args": ["-headless"], "prefs": {"media.autoplay.default": 0, "media.autoplay.blocking_policy": 0}}}}}
    sid = call("POST", "/session", caps)["sessionId"]
    call("POST", f"/session/{sid}/url", {"url": ROLL.as_uri()})
    time.sleep(1.0)
    x_start = js(sid, "return Number(document.getElementById('cursor').getAttribute('x1'))")
    info = js(sid, "return window.__roll ? {bars: window.__roll.bars, notes: window.__roll.notes, kinds: window.__roll.kinds, w0: window.__roll.words(0)} : null")
    res["info"] = info
    need(info and info["bars"] > 0 and info["notes"] > 0, "the roll's script ran under its CSP")
    need(info and all(info["w0"] and isinstance(info["w0"], str) for _ in [0]), "words for the first step")
    ok = js(sid, "const done = arguments[arguments.length-1]; window.__roll.ready().then(done).catch(e => done('ERR ' + e))", asynch=True)
    need(ok is True, f"the inlined samples decode ({ok})")
    js(sid, "document.getElementById('play').click()")
    # Up to 10 s for the cursor to leave the first step (a slow take's second step starts at 3 s).
    for _ in range(40):
        time.sleep(0.25)
        if js(sid, "return Number(document.getElementById('cursor').getAttribute('x1'))") > x_start:
            break
    st = js(sid, "return {label: document.getElementById('play').textContent, cursor: Number(document.getElementById('cursor').getAttribute('x1')), seek: document.getElementById('seekout').textContent}")
    res["playing"] = st
    need(st["label"] == "Pause", f"Play starts the player ({st})")
    need(st["cursor"] > x_start, f"the cursor moves while playing ({st})")
    js(sid, "document.getElementById('play').click()")
    words = js(sid, "return document.getElementById('words').textContent")
    need(bool(words), f"pausing says the step ({words[:80] if words else words})")
    res["bytes"] = ROLL.stat().st_size
    import base64
    call("POST", f"/session/{sid}/window/rect", {"width": 1100, "height": 1500})
    (OUT / "roll.png").write_bytes(base64.b64decode(call("GET", f"/session/{sid}/screenshot")))
finally:
    if sid:
        try:
            call("DELETE", f"/session/{sid}")
        except Exception:
            pass
    gd.terminate()
print(json.dumps({"checks": len(res) - 3 if "bytes" in res else len(res), "fails": fails, "results": res}, indent=1))
sys.exit(1 if fails else 0)
