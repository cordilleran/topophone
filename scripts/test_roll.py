"""Roll test: the single-file roll opened from disk in headless Firefox. Its script
runs under its own CSP (nothing fetched), the inlined samples decode, the words are there for
every step, Play starts the player and the cursor moves. Exits 1 on any failed check.
  python3 -I scripts/test_roll.py <roll.html> <outdir>"""
import json, math, subprocess, sys, time, urllib.request
from pathlib import Path

ROLL, OUT = Path(sys.argv[1]).resolve(), Path(sys.argv[2])
OUT.mkdir(parents=True, exist_ok=True)
def free_port():
    """A port nothing holds: packs export and test their rolls side by side."""
    import socket
    with socket.socket() as k:
        k.bind(("127.0.0.1", 0))
        return k.getsockname()[1]


GD = free_port()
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
    caps = {"capabilities": {"alwaysMatch": {"browserName": "firefox", "moz:firefoxOptions": {"args": ["-headless"], "prefs": {"media.volume_scale": "0.0", "media.autoplay.default": 0, "media.autoplay.blocking_policy": 0}}}}}
    sid = call("POST", "/session", caps)["sessionId"]
    call("POST", f"/session/{sid}/url", {"url": ROLL.as_uri()})
    time.sleep(1.0)
    x_start = js(sid, "return Number(document.getElementById('cursor').getAttribute('x1'))")
    info = js(sid, "return window.__roll ? {bars: window.__roll.bars, notes: window.__roll.notes, kinds: window.__roll.kinds, w0: window.__roll.words(0)} : null")
    res["info"] = info
    need(info and info["bars"] > 0 and info["notes"] > 0, "the roll's script ran under its CSP")
    need(info and all(info["w0"] and isinstance(info["w0"], str) for _ in [0]), "words for the first step")
    # The axes, read back from what is drawn: a round tick's own words and place must agree with the
    # line's, so a wrong scale or a shifted date is seen. Sources and code are linked, https alone.
    ax = js(sid, r'''const S = window.__roll.score, P = window.__roll.panels(), out = [];
      for (let r = 0; r < P.length; r++) { const g = document.getElementById("chart" + r), vals = P[r].values; if (!g) { out.push({ none: vals.every((v) => v == null) }); continue; }
        const T = [...g.querySelectorAll("text")].filter((t) => t.textContent), yt = T.filter((t) => t.getAttribute("text-anchor") === "end" && !t.getAttribute("class")).map((t) => [Number(t.getAttribute("y")) - 4, Number(t.textContent)]);
        const xt = T.filter((t) => !t.getAttribute("text-anchor") && !t.getAttribute("class")).map((t) => [Number(t.getAttribute("x")) - 2, t.textContent, Number(t.getAttribute("y"))]);
        const d = [...g.querySelectorAll("path")].map((p) => p.getAttribute("d")).filter(Boolean).pop(), pts = [...d.matchAll(/[ML]([-\d.]+) ([-\d.]+)/g)].map((m) => [Number(m[1]), Number(m[2])]);
        const bb = T.filter((t) => !t.getAttribute("class")).map((t) => { const b = t.getBoundingClientRect(); return [b.left, b.right, b.top, b.bottom]; });
        let over = 0; for (let i = 0; i < bb.length; i++) for (let k = 0; k < i; k++) if (bb[i][0] < bb[k][1] - 1 && bb[k][0] < bb[i][1] - 1 && bb[i][2] < bb[k][3] - 6 && bb[k][2] < bb[i][3] - 6) over++;
        const R = g.getBoundingClientRect();
        out.push({ units: P[r].units, gaps: P[r].gaps, vals, yt, xt, pts, over, outside: bb.filter((b) => b[1] > R.right + 1 || b[0] < R.left - 1).length, title: g.querySelector("text.title").textContent, label: g.getAttribute("aria-label"), fs: g.getBoundingClientRect().width / g.viewBox.baseVal.width }); }
      return { panels: out, labels: S.bars.map((b) => b.label), units: String(S.value_words || "").split(", ").slice(1).join(", "), links: [...document.querySelectorAll("a")].map((a) => a.href), src: [...document.querySelectorAll("#sources li")].map((l) => l.textContent), want: (window.__roll.meta.sources || []).map((s) => s.parts.length || 1) };''')
    MON = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"]
    scale = (0, 0, 0)
    for r, p in enumerate(ax["panels"]):
        if "none" in p:
            need(p["none"], f"panel {r}: no chart only where there is no value")
            continue
        got = [v for v in p["vals"] if v is not None]
        log = ", log scale" in p["title"]
        f = math.log10 if log else (lambda v: v)
        need(len(p["yt"]) >= 3 and p["title"].startswith(p["units"] or "value"), f"panel {r}: three or more value ticks, with the units ({p['title']})")
        if len(p["yt"]) < 2:
            continue
        (ya, va), (yb, vb) = p["yt"][0], p["yt"][-1]
        val = lambda y: f(va) + (y - ya) * (f(vb) - f(va)) / (yb - ya)
        slack = abs(f(vb) - f(va)) * 0.012
        need(len(p["pts"]) == len(got) and all(abs(val(y) - f(v)) <= slack for (_, y), v in zip(p["pts"], got)), f"panel {r}: each point's height on the value axis is its value")
        need(all(abs(val(y) - f(v)) <= slack for y, v in p["yt"] if v or not log), f"panel {r}: the value ticks are evenly placed")
        idx = [i for i, v in enumerate(p["vals"]) if v is not None]
        # The panels share one time axis; a panel with a single value (one date in the take) cannot
        # measure it, so it reads the scale of the panel before it.
        if len(idx) >= 2:
            scale = (p["pts"][0][0], idx[0], (p["pts"][-1][0] - p["pts"][0][0]) / max(1, idx[-1] - idx[0]))
        x0, i0, step = scale
        at = lambda x: round((x - x0) / step) + i0 if step else 0
        top = min((y for *_, y in p["xt"]), default=0)
        ticks = [(at(x), w) for x, w, y in p["xt"] if y == top]
        under = [(at(x), w) for x, w, y in p["xt"] if y > top]
        def says(i, w):
            lb = ax["labels"][i]
            return w == lb or w == lb[:4] or (w in MON and len(lb) >= 10 and MON[int(lb[5:7]) - 1] == w) or (len(lb) > 10 and w == str(int(lb[8:10])))
        need(len(ticks) >= 2 and all(0 <= i < len(ax["labels"]) and says(i, w) for i, w in ticks), f"panel {r}: the date ticks stand at their own steps ({ticks[:4]})")
        need(all(w[-4:] == ax["labels"][i][:4] for i, w in under), f"panel {r}: the year under a tick is that step's")
        need(p["over"] == 0 and p["outside"] == 0, f"panel {r}: no axis label prints on another or past the edge ({p['over']}, {p['outside']})")
        need(abs(p["fs"] - 1) < 0.05, f"panel {r}: drawn at its own width, so text keeps its size ({p['fs']:.2f})")
        gaps = p["gaps"]
        need((f"{gaps} of {len(p['vals'])} steps with no value" in p["label"]) == bool(gaps), f"panel {r}: its words count the steps with no value at any site")
    need(len(ax["src"]) == sum(ax["want"]) > 0, f"every source the take reads has its line ({len(ax['src'])})")
    need(not any("no licence recorded" in x for x in ax["src"]), f"and its licence ({ax['src']})")
    need(ax["links"] and all(x.startswith("https://") for x in ax["links"]) and any("github.com/" in x for x in ax["links"]), "the links are https")
    code = js(sid, "return [...document.querySelectorAll('#code a')].map((a) => a.href)")
    need(len(code) == 3 and all("github.com/" in x for x in code), f"the roll's own code is linked ({code})")
    # The voices under the charts: a lane a voice, each note of the score in one lane, an empty lane said, a table, no value
    # drawn that the lanes do not hold; every lane's cursor moves with the charts'.
    vo = js(sid, r'''try { const V = window.__roll.voices, S = window.__roll.score, figs = [...document.querySelectorAll("#voices figure")], rows = [...document.querySelectorAll("#voicestable tbody tr, #voicestable tr")].filter((r) => r.querySelector("td"));
      return { lanes: V.lanes.length, figs: figs.length, svgs: document.querySelectorAll("#voices svg").length, filled: V.lanes.filter((L) => L.count).length, said: figs.filter((f) => !f.querySelector("svg")).every((f) => /no notes \(/.test(f.textContent)),
        notes: V.lanes.reduce((a, L) => a + L.notes.filter((n) => n.kind === "note").length + L.silencedNotes, 0), want: S.notes.length, rows: rows.length, th: document.querySelectorAll("#voicestable th[scope=col]").length, cap: !!document.querySelector("#voicestable caption"),
        counts: rows.map((r) => Number(r.children[2].textContent)), have: V.lanes.map((L) => L.count), labels: [...document.querySelectorAll("#voices svg")].map((g) => g.getAttribute("aria-label")), lines: document.querySelectorAll("#voices .now").length, dashed: document.querySelectorAll("#voices .vd").length > 0 || V.lanes.every((L) => !L.notes.some((n) => n.made || n.fade)) }; } catch (e) { return { err: String(e) }; }''')
    need("err" not in vo, f"the voices read back ({vo.get('err')})")
    res["voices"] = {k: vo[k] for k in ("lanes", "filled", "notes", "want", "dashed")}
    need(vo["lanes"] > 0 and vo["figs"] == vo["lanes"] and vo["svgs"] == vo["filled"], f"a lane for each voice, drawn when it has notes ({vo['figs']}, {vo['svgs']} of {vo['lanes']})")
    need(vo["said"], "an empty lane says it is empty")
    need(vo["notes"] == vo["want"], f"every note of the score is in one lane ({vo['notes']} of {vo['want']})")
    need(vo["rows"] == vo["lanes"] and vo["counts"] == vo["have"] and vo["th"] >= 5 and vo["cap"], f"the table has a row a lane and the lanes' counts ({vo['counts']} and {vo['have']})")
    need(all(vo["labels"]) and vo["lines"] == vo["svgs"], "each lane has its words and its cursor")
    need(vo["dashed"], "made and faded notes are drawn dashed")
    call("POST", f"/session/{sid}/window/rect", {"width": 420, "height": 900})
    time.sleep(0.5)
    # Narrower than a headless window goes: the charts' own box, 290 px wide.
    js(sid, "document.getElementById('charts').style.width = '290px'; dispatchEvent(new Event('resize'))")
    tight = js(sid, r'''let n = 0, out = 0; for (const g of document.querySelectorAll("#charts svg")) { const R = g.getBoundingClientRect(), bb = [...g.querySelectorAll("text:not([class])")].filter((t) => t.textContent).map((t) => t.getBoundingClientRect());
      for (let i = 0; i < bb.length; i++) { if (bb[i].right > R.right + 1) out++; for (let k = 0; k < i; k++) if (bb[i].left < bb[k].right - 1 && bb[k].left < bb[i].right - 1 && bb[i].top < bb[k].bottom - 6 && bb[k].top < bb[i].bottom - 6) n++; } } return [n, out];''')
    need(tight == [0, 0], f"on a narrow screen no axis label prints on another or past the edge ({tight})")
    js(sid, "document.getElementById('charts').style.width = ''; dispatchEvent(new Event('resize'))")
    nar = js(sid, "const g = document.getElementById('chart0'); return g ? [g.getBoundingClientRect().width / g.viewBox.baseVal.width, document.documentElement.scrollWidth <= innerWidth] : null")
    need(nar is None or (abs(nar[0] - 1) < 0.1 and nar[1]), f"on a narrow screen the charts are drawn again at its width ({nar})")
    call("POST", f"/session/{sid}/window/rect", {"width": 1100, "height": 1000})
    time.sleep(0.5)
    x_start = js(sid, "return Number(document.getElementById('cursor').getAttribute('x1'))")
    ok = js(sid, "const done = arguments[arguments.length-1]; window.__roll.ready().then(done).catch(e => done('ERR ' + e))", asynch=True)
    need(ok is True, f"the inlined samples decode ({ok})")
    # Every event of the score is asked for once, whatever the size of the scheduler's steps.
    asked = js(sid, '''const S = window.__roll.score, out = {}; let t = 0, k = 0;
      while (t < S.duration + 1) { const d = [0.025, 0.31, 0.007, 1.9][k++ % 4], w = JSON.parse(window.__roll.events(t, t + d)); for (const [n, v] of Object.entries(w)) (out[n] ||= []).push(...v); t += d; }
      return Object.fromEntries(["notes", "drone", "texture", "hits", "bars"].map((n) => [n, [(out[n] || []).length, new Set(out[n] || []).size, (S[n] || []).length]]));''')
    res["asked"] = asked
    for n, (got, uniq, want) in asked.items():
        need(got == uniq == want, f"every one of {n} is asked for once ({got}, {uniq} of {want})")
    heard = js(sid, "const done = arguments[arguments.length-1]; window.__roll.heard().then(done).catch(e => done('ERR ' + e))", asynch=True)
    res["heard"] = heard
    kit = js(sid, "const A = JSON.parse(document.getElementById('assets').textContent); return [[...new Set((window.__roll.score.hits || []).filter((h) => h.kit).map((h) => h.drum))].sort(), Object.keys(A.kit || {}).sort()]")
    res["kit"] = kit
    need(set(kit[1]) <= set(kit[0]) and (not kit[0] or kit[1]), f"the roll carries the kit's drums it plays, and no other ({kit})")
    need(isinstance(heard, dict) and 0.01 < heard["rms"] and heard["peak"] < 0.95, f"the roll sounds, and peaks under 0.95 ({heard})")
    mk = js(sid, "return window.__roll.makeup()")
    need(isinstance(mk, (int, float)) and mk > 0, f"the roll plays at a measured level ({mk})")
    need(js(sid, "return window.__roll.playsAt()") == max(0.05, min(12, mk)), "the roll's player is at that level")
    need(js(sid, "return performance.getEntriesByType('resource').length") == 0, "nothing is fetched")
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
    vid = call("POST", f"/session/{sid}/element", {"using": "css selector", "value": "#voices"})
    if vid and next(iter(vid.values())):
        (OUT / "voices.png").write_bytes(base64.b64decode(call("GET", f"/session/{sid}/element/{next(iter(vid.values()))}/screenshot")))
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
