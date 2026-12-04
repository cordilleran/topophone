"""Headless Firefox run of the workbench page's session script:
  python3 -I scripts/test_workbench_page.py <outdir>
For every catalogue entry: open it, check the EDA views (open, then blind, then open again), step
and seek by keyboard, switch tabs, mark (open and blind), check page = CLI on every plan, render
engine B offline and count what it scheduled. DPR 1 and 2 for every entry, screenshots of both
tabs at DPR 2. Exits 1 on any failed check. Stdlib only."""
import base64, json, re, subprocess, sys, time, urllib.request
from pathlib import Path

OUT = Path(sys.argv[1]); OUT.mkdir(parents=True, exist_ok=True)
WEB = Path(__file__).resolve().parent.parent / "web"
CAT = json.loads((WEB / "data/catalogue.json").read_text())
PORT, GD = 8766, 4445
srv = subprocess.Popen([sys.executable, "-m", "http.server", str(PORT), "--bind", "127.0.0.1"], cwd=WEB, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
gd = subprocess.Popen(["geckodriver", "--port", str(GD)], stdout=open(OUT / "geckodriver.log", "w"), stderr=subprocess.STDOUT)



def first_take(e):
    """An entry's first plan, when it is a take."""
    p = next((x for x in e.get("plans", []) if x["kind"] == "take/1"), None)
    return json.loads((WEB / p["url"]).read_text()) if p and p is e["plans"][0] else None


def usual(e):
    """Whether the first plan has a usual to compare with; only a take can lack one."""
    t = first_take(e)
    return t is None or bool(t["bars"].get("summary"))


def fixed_pans(e):
    """The pans of a take whose note tracks set their own; empty when none does."""
    t = first_take(e) or {"tracks": []}
    off = {x["id"] for x in t.get("layers", []) if not x["loaded"]}
    pans = [(x["strip"].get("pan") or {}).get("fixed") for x in t["tracks"] if x["emitter"]["type"] in ("series", "pattern") and x.get("layer") not in off]
    return {p or 0.0 for p in pans} if any(p is not None for p in pans) else set()


def call(method, path, body=None, timeout=300):
    req = urllib.request.Request(f"http://127.0.0.1:{GD}{path}", method=method, data=None if body is None else json.dumps(body).encode(), headers={"Content-Type": "application/json"})
    with urllib.request.urlopen(req, timeout=timeout) as r:
        return json.loads(r.read())["value"]


def up(limit=20):
    t = time.time()
    while time.time() - t < limit:
        try:
            urllib.request.urlopen(f"http://127.0.0.1:{GD}/status", timeout=2)
            urllib.request.urlopen(f"http://127.0.0.1:{PORT}/index.html", timeout=2)
            return
        except OSError:
            time.sleep(0.2)
    raise SystemExit("geckodriver or the page server did not start")


def session(dpr):
    caps = {"capabilities": {"alwaysMatch": {"browserName": "firefox", "moz:firefoxOptions": {"args": ["-headless", "--width=1280", "--height=1500"], "prefs": {"media.volume_scale": "0.0", "layout.css.devPixelsPerPx": str(dpr)}}}}}
    sid = call("POST", "/session", caps)["sessionId"]
    call("POST", f"/session/{sid}/timeouts", {"script": 900000})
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


def blur(sid):
    js(sid, "document.activeElement && document.activeElement.blur(); document.body.focus();")


def shot(sid, name):
    (OUT / f"{name}.png").write_bytes(base64.b64decode(call("GET", f"/session/{sid}/screenshot")))


fails, res = [], {}


def need(ok, what):
    if not ok:
        fails.append(what)


def run_entry(sid, e, dpr, zarr=False):
    r = {}
    q = f"?source={e['id']}" + ("&src=zarr" if zarr else "")
    # A blank page between entries, and a wait for this entry by name: the last entry's
    # "ready" can never stand in for this one's.
    call("POST", f"/session/{sid}/url", {"url": "about:blank"})
    call("POST", f"/session/{sid}/url", {"url": f"http://127.0.0.1:{PORT}/index.html{q}#eda"})
    ready = wait(sid, "window.__sg && ((window.__sg.ready && window.__sg.state().entry === %s) || window.__sg.diag.error) ? JSON.stringify(window.__sg.diag) : null" % json.dumps(e["id"]))
    d = json.loads(ready) if ready else {"error": "timeout"}
    r["diag"] = {k: d.get(k) for k in ("error", "timings_ms", "csp_violations", "views", "source")}
    tag = f"{e['id']}{' zarr' if zarr else ''} dpr{dpr}"
    need(not d.get("error"), f"{tag}: loads ({d.get('error')})")
    need(d.get("csp_violations") == [], f"{tag}: 0 CSP violations")
    need((d.get("source") or {}).get("id") == e["source"]["id"], f"{tag}: diagnostics are this entry's ({(d.get('source') or {}).get('id')})")
    if zarr:
        need("kind=zarr" in (d.get("source") or {}).get("datacat", ""), f"{tag}: read from Zarr")
    if d.get("error"):
        return r
    time.sleep(0.5)
    if dpr == 2:
        shot(sid, f"{e['id']}_eda_dpr2")
    v_open = js(sid, "return window.__sg.views()")
    r["views_open"] = v_open
    ids = [v["id"] for v in v_open]
    need(ids[:1] == ["coverage"], f"{tag}: coverage first ({ids})")
    if e.get("plans"):
        # A take whose bars have no usual has no pair to show.
        need((set(ids) == {"coverage", "gaps", "distribution", "series"}) if not usual(e) else {"series", "pair", "distribution"} <= set(ids), f"{tag}: series, pair and distribution views ({ids})")
    need(all(v["svg"] for v in v_open), f"{tag}: every view draws when open ({[v['id'] for v in v_open if not v['svg']]})")
    need(all(v["table"] for v in v_open), f"{tag}: every view has its table when open")
    if not e.get("plans"):
        return r
    blur(sid)
    keys(sid, "" * 3)  # ArrowRight x3
    time.sleep(0.4)
    st = js(sid, "return window.__sg.state()")
    r["after_3_right"] = st
    need(st["bar"] == 3, f"{tag}: arrows step ({st['bar']})")
    need(st["cursor"] == st["label"], f"{tag}: the visible linked view follows the step ({st['cursor']} vs {st['label']})")
    # Tabs: focus the EDA tab and press the right arrow; it must move to Canvas, and the step
    # must not move with it.
    js(sid, "document.getElementById('tab-eda').focus()")
    keys(sid, "\ue014")
    time.sleep(0.3)
    tb = js(sid, "return {tab: window.__sg.state().tab, bar: window.__sg.state().bar, focus: document.activeElement.id}")
    need(tb == {"tab": "canvas", "bar": 3, "focus": "tab-canvas"}, f"{tag}: the arrow on a focused tab moves the tab only ({tb})")
    if dpr == 2:
        shot(sid, f"{e['id']}_canvas_dpr2")
    cv = js(sid, "return {tab: window.__sg.state().tab, rows: document.querySelectorAll('#now tbody tr').length, legend: document.querySelectorAll('#legend li').length, heading: document.getElementById('nowcap').textContent, dots: document.querySelectorAll('#overlay circle.dot').length}")
    r["canvas"] = cv
    need(cv["tab"] == "canvas" and cv["rows"] == st["bar_voices"] and cv["legend"] > 0 and cv["dots"] == st["voices"], f"{tag}: canvas panel, legend and map ({cv})")
    # Open shows what blind hides: find a step whose panel has a share, say it, mark it.
    js(sid, "const k=document.getElementById('seek'); k.value=String(Math.min(Number(k.max), %d)); k.dispatchEvent(new Event('input')); k.blur();" % e.get("test_bar", 200))
    time.sleep(0.4)
    blur(sid)  # focus is still on the Canvas tab, where shortcuts rightly do nothing
    keys(sid, "s"); time.sleep(0.4)
    o = js(sid, "return {live: document.getElementById('live').textContent, shares: [...document.querySelectorAll('#now tbody tr td:nth-child(3)')].map(t=>t.textContent).filter(Boolean).length, values: [...document.querySelectorAll('#now tbody tr td:nth-child(2)')].map(t=>t.textContent)}")
    r["open_step"] = o
    need((o["shares"] == 0 and "%" not in o["live"] and "with a value" in o["live"] and any(o["values"])) if e.get("plans") and not usual(e) else "%" in o["live"] and o["shares"] > 0, f"{tag}: open says and shows shares ({o['live']})")
    keys(sid, "l"); time.sleep(0.2)
    js(sid, "document.getElementById('hide').click()")
    wait(sid, "window.__sg.state().mode === 'blind'")
    time.sleep(0.8)
    blur(sid)
    keys(sid, "s"); time.sleep(0.4)
    b = js(sid, "return {live: document.getElementById('live').textContent, shares: [...document.querySelectorAll('#now tbody tr td:nth-child(3)')].map(t=>t.textContent).filter(Boolean).length, values: [...new Set([...document.querySelectorAll('#now tbody tr td:nth-child(2)')].map(t=>t.textContent))], badge: !document.getElementById('modebadge').hidden, cast: document.getElementById('cast').textContent}")
    r["blind_step"] = b
    label = js(sid, "return window.__sg.state().label")
    nums = [t for t in re.findall(r"\d+(?:\.\d+)?", b["live"]) if t not in re.findall(r"\d+", label)]
    # Only counts of voices may remain: no decimal, nothing above the voice count.
    need(all("." not in t and int(t) <= st["voices"] for t in nums), f"{tag}: blind words hold only counts ({b['live']})")
    need("%" not in b["live"] and b["shares"] == 0 and b["values"] == ["·"] and b["badge"] and "%" not in b["cast"], f"{tag}: blind hides shares and values ({b})")
    keys(sid, "l"); time.sleep(0.2)
    v_blind = js(sid, "return window.__sg.views()")
    js(sid, "document.getElementById('tab-eda').click()")
    r["views_blind"] = v_blind
    for v in v_blind:
        structure = v["id"] in ("coverage", "gaps")
        need(v["svg"] == structure and (v["table"] == structure), f"{tag}: blind {v['id']} {'keeps' if structure else 'drops'} its chart and table ({v})")
        if not structure:
            need(not re.search(r"Highest|Lowest|median \d", v["words"]), f"{tag}: blind {v['id']} words carry no values")
    js(sid, "document.getElementById('hide').click()")
    wait(sid, "window.__sg.state().mode === 'open'")
    time.sleep(0.8)
    v_back = js(sid, "return window.__sg.views()")
    need(all(v["svg"] for v in v_back), f"{tag}: views come back when the numbers are shown")
    m = js(sid, "return window.__sg.marks()")
    r["marks"] = m
    need(len(m) == 2 and [x["mode"] for x in m] == ["open", "blind"] and all(x["source_hash"].startswith("fnv1a64:") and x["label"] for x in m), f"{tag}: marks carry mode, label and source hash ({m})")
    par = js(sid, "const done = arguments[arguments.length-1]; window.__sg.parity().then(done)", asynch=True)
    r["parity"] = par
    need(all(x == "identical" for x in par.values()) and len(par) == len(e["plans"]), f"{tag}: page = CLI on every plan ({par})")
    sk = js(sid, "return window.__sg.scheduledKinds()")
    r["kinds"] = sk
    spec_kinds = set(json.loads((WEB / "data/render.json").read_text())["shared"]["kinds"])
    need(sk["kinds"] and set(sk["kinds"]) <= spec_kinds and (sk["pans"] == len(fixed_pans(e)) if fixed_pans(e) else sk["one_pan"]) and (0 < sk["sounding"] <= st["voices"] if fixed_pans(e) else sk["pans"] == st["voices"] if st["bar_voices"] == st["voices"] else 0 < sk["sounding"] <= st["voices"]), f"{tag}: every note kind has a voice in the render spec, one pan per voice ({sk})")
    if e["plans"][0]["kind"] == "take/1" and dpr == 1:
        # The desk: an edit by path is heard; A/B holds the take as loaded; undo.
        aw = lambda expr: js(sid, "const done = arguments[arguments.length-1]; Promise.resolve(%s).then(() => done(window.__sg.noteVels())).catch(e => done('ERR ' + e))" % expr, asynch=True)
        before = js(sid, "return window.__sg.noteVels()")
        tid = json.loads((WEB / e["plans"][0]["url"]).read_text())["tracks"][0]["id"]
        half = aw("window.__sg.desk([{op: 'replace', path: '/tracks/@%s/strip/level', value: 0.5}])" % tid)
        loaded = aw("window.__sg.ab()")
        edited = aw("window.__sg.ab()")
        undone = aw("window.__sg.deskUndo()")
        ok = (isinstance(half, list) and len(half) == len(before) and half != before
              and any(abs(h - b / 2) < 1e-12 for h, b in zip(half, before) if b)
              and loaded == before and edited == half and undone == before)
        r["desk"] = {"notes": len(before), "changed": half != before, "ab_loaded": loaded == before, "ab_back": edited == half, "undo": undone == before}
        need(ok and js(sid, "return !document.getElementById('desk').hidden"), f"{tag}: desk edit heard, A/B as loaded and back, undo ({r['desk']})")
    if len(e["plans"]) > 1:
        js(sid, "const s=document.getElementById('version'); s.value=s.options[1].value; s.dispatchEvent(new Event('change'));")
        time.sleep(1.5)
        st2 = js(sid, "return window.__sg.state()")
        r["version_switch"] = st2
        need(st2["plan"] == e["plans"][1]["name"], f"{tag}: version switch ({st2})")
        js(sid, "const s=document.getElementById('version'); s.value=s.options[0].value; s.dispatchEvent(new Event('change'));")
        time.sleep(1.5)
    if dpr == 1 and not zarr:
        t = time.time()
        n = js(sid, "const done = arguments[arguments.length-1]; window.__sg.renderOffline().then(done).catch(e => done('ERR ' + e))", asynch=True, timeout=900)
        if isinstance(n, str):
            need(False, f"{tag}: offline render ({n})")
        else:
            parts = [js(sid, f"return window.__sg.wavParts[{k}]") for k in range(n)]
            (OUT / f"B_{e['id']}.wav").write_bytes(b"".join(base64.b64decode(p) for p in parts))
            r["offline_render_s"] = round(time.time() - t, 1)
    return r


def source_switch(sid):
    """Switch sources in the page (not by URL), while stepped, then back: the loop keeps
    running, the canvas holds only the new source's rows, and the last switch wins."""
    a, b = CAT["entries"][0], CAT["entries"][1]
    call("POST", f"/session/{sid}/url", {"url": "about:blank"})
    call("POST", f"/session/{sid}/url", {"url": f"http://127.0.0.1:{PORT}/index.html?source={a['id']}#canvas"})
    wait(sid, "window.__sg && window.__sg.ready && window.__sg.state().entry === %s" % json.dumps(a["id"]))
    blur(sid); keys(sid, "\ue014" * 3); time.sleep(0.3)
    # Two switches back to back: a, then b at once. b must win.
    js(sid, "const s=document.getElementById('source'); s.value=%s; s.dispatchEvent(new Event('change')); s.value=%s; s.dispatchEvent(new Event('change'));" % (json.dumps(a["id"]), json.dumps(b["id"])))
    ok = wait(sid, "window.__sg.ready && window.__sg.state().entry === %s" % json.dumps(b["id"]), 60)
    time.sleep(1.0)
    st = js(sid, "return {s: window.__sg.state(), rows: document.querySelectorAll('#now tbody tr').length, dots: document.querySelectorAll('#overlay circle.dot').length, err: window.__sg.diag.loop_error || null, title: document.getElementById('title').textContent}")
    need(bool(ok) and st["s"]["entry"] == b["id"] and st["rows"] == st["s"]["voices"] == st["dots"] and st["err"] is None and st["title"] == b["title"], f"source switch: the last switch wins and the canvas is the new source's ({st})")
    blur(sid); keys(sid, "\ue014"); time.sleep(0.4)
    st2 = js(sid, "return window.__sg.state()")
    need(st2["bar"] >= 1, f"source switch: the clock still drives the page after it ({st2})")
    return st


try:
    up()
    for dpr in (1, 2):
        sid = session(dpr)
        for e in CAT["entries"]:
            res[f"{e['id']}_dpr{dpr}"] = run_entry(sid, e, dpr)
        if dpr == 1:
            snow = next((e for e in CAT["entries"] if e["source"].get("zarr_url")), None)
            if snow:
                res[f"{snow['id']}_zarr"] = run_entry(sid, snow, 1, zarr=True)
            res["source_switch"] = source_switch(sid)
        call("DELETE", f"/session/{sid}")
finally:
    res["assert_failures"] = fails
    (OUT / "results.json").write_text(json.dumps(res, indent=1))
    gd.terminate(); srv.terminate()
print(json.dumps({"assert_failures": fails, "entries": [k for k in res if k != "assert_failures"]}, indent=1))
sys.exit(1 if fails else 0)
