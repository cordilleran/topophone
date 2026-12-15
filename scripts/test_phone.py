"""The studio at phone sizes, in headless Firefox (a frame in a desktop window, touch pointer set):
  python3 -I scripts/test_phone.py <outdir> [--packs a,b] [--web <dir>]
At each size and in each panel: no sideways scroll, no control past the edge, the lanes have width,
the page's score is the engine's, and the panels stay under the header. Then the desktop size: the
phone parts are hidden. Screenshots of each. Exits 1 on any failed check. Not a real phone."""
import argparse, base64, json, shutil, socket, subprocess, sys, tempfile, time, urllib.request
from pathlib import Path

ap = argparse.ArgumentParser()
ap.add_argument("outdir", type=Path); ap.add_argument("--packs", default="superior,okanagan,godbout")
ap.add_argument("--web", type=Path, default=Path(__file__).resolve().parent.parent / "web")
A = ap.parse_args(); A.outdir.mkdir(parents=True, exist_ok=True)
SIZES = [(360, 700), (390, 780), (412, 850), (780, 360)]


def free_port():
    with socket.socket() as k:
        k.bind(("127.0.0.1", 0)); return k.getsockname()[1]


ROOT = Path(tempfile.mkdtemp(prefix="phone", dir=A.outdir))
for f in A.web.resolve().iterdir():
    (ROOT / f.name).symlink_to(f)
(ROOT / "frame.html").write_text('<!doctype html><meta charset="utf-8"><body style="margin:0"><iframe id="f" style="border:0"></iframe>', encoding="utf-8")
PORT, GD, WS = free_port(), free_port(), free_port()
srv = subprocess.Popen([sys.executable, "-m", "http.server", str(PORT), "--bind", "127.0.0.1"], cwd=ROOT, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
gd = subprocess.Popen(["geckodriver", "--port", str(GD), "--websocket-port", str(WS)], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


def call(m, p, x=None):
    r = urllib.request.Request(f"http://127.0.0.1:{GD}{p}", method=m, data=None if x is None else json.dumps(x).encode(), headers={"Content-Type": "application/json"})
    with urllib.request.urlopen(r, timeout=200) as f:
        return json.loads(f.read())["value"]


fails, checks, sid = [], 0, None


def need(ok, what):
    global checks
    checks += 1
    if not ok:
        fails.append(what)


MEASURE = """
 const p = d.querySelector('.panels'), W = w.innerWidth, off = [];
 // A control inside a box that scrolls sideways on purpose can be reached by scrolling it.
 const inScroller = (e) => { for (let q = e.parentElement; q && q !== p; q = q.parentElement) if (/auto|scroll/.test(w.getComputedStyle(q).overflowX) && q.scrollWidth > q.clientWidth) return true; return false; };
 for (const e of d.querySelectorAll('button,select,input')) { const r = e.getBoundingClientRect(); if (r.width && (r.right > W + 1 || r.left < -1) && !inScroller(e)) off.push(e.id || e.getAttribute('aria-label') || e.textContent.slice(0, 20)); }
 const h = d.querySelector('header.top').getBoundingClientRect(), n = d.getElementById('phnav').getBoundingClientRect(), l = d.querySelector('.track .lane')?.getBoundingClientRect(), pr = p.getBoundingClientRect();
 return { doc: d.documentElement.scrollWidth, panels: [p.scrollWidth, p.clientWidth, Math.round(pr.height)], off, head: Math.round(h.height), nav: [Math.round(n.top), Math.round(n.bottom)], chords: Math.round(d.getElementById('chords').getBoundingClientRect().height), lane: l ? Math.round(l.width) : 0, H: w.innerHeight, W };
"""
try:
    for _ in range(80):
        try:
            call("GET", "/status"); break
        except OSError:
            time.sleep(0.25)
    opts = {"args": ["-headless", "--width=1440", "--height=1000"], "prefs": {"media.volume_scale": "0.0", "ui.primaryPointerCapabilities": 1, "ui.allPointerCapabilities": 1, "media.autoplay.default": 0, "media.autoplay.blocking_policy": 0, "media.cubeb.force_sample_rate": 48000}}
    sid = call("POST", "/session", {"capabilities": {"alwaysMatch": {"browserName": "firefox", "moz:firefoxOptions": opts}}})["sessionId"]
    def js(q):
        return call("POST", f"/session/{sid}/execute/sync", {"script": "const fr=document.getElementById('f'),w=fr.contentWindow,d=w.document;" + q, "args": []})
    def ready(pack, W, H):
        call("POST", f"/session/{sid}/url", {"url": f"http://127.0.0.1:{PORT}/frame.html"})
        js(f"fr.style.width='{W}px';fr.style.height='{H}px';fr.src='studio.html?pack={pack}'")
        for _ in range(400):
            time.sleep(0.25)
            if js("return !!(w.__studio&&w.__studio.ready&&d.querySelectorAll('.track').length)"):
                return True
        return False
    for pack in A.packs.split(","):
        for W, H in SIZES:
            key = f"{pack} {W}x{H}"
            need(ready(pack, W, H), f"{key}: studio ready")
            need(js("return w.__studio.scoreEquals()"), f"{key}: page score = engine score")
            need(js("d.querySelector('#phnav [data-ph=more]').click(); return d.getElementById('exporttake').getBoundingClientRect().width > 0"), f"{key}: More opens on the take file")
            for ph in ("data", "tracks", "sound", "more"):
                subs = {"more": ["composer", "sources"], "sound": ["transform", "sound", "harmony"], "tracks": ["lanes", "eda", "drums", "drones"]}.get(ph, [""])
                for sub in subs:
                    js(f"d.querySelector('#phnav [data-ph={ph}]').click();" + (f"d.querySelector('#phmore [data-tab={sub}]').click()" if ph == "more" else f"d.getElementById('dt-{sub}').click()" if ph == "sound" else f"d.querySelector('#phsub [data-sub={sub}]').click()" if ph == "tracks" else ""))
                    time.sleep(0.5)
                    m, k = js(MEASURE), f"{key} {ph} {sub}".strip()
                    want = {"data": [1, 0, 0, 0, 0], "tracks": [0, 1, 0, 0, 0], "sound": [0, 0, 1, 0, 0], "more": [0, 0, 0, sub == "composer", sub == "sources"]}[ph]
                    seen = js("return ['#panel-studio > .left','#panel-studio > .centre','#panel-studio > .right','#exporttake','#srctree'].map(q => d.querySelector(q).getBoundingClientRect().width > 0)")
                    need(seen == [bool(x) for x in want], f"{k}: shows {seen}")
                    need(js("return !d.getElementById('panel-map').getBoundingClientRect().width && d.querySelector('#phnav [aria-current=true]').dataset.ph") == ph, f"{k}: its button is the current one, no map")
                    need(m["doc"] <= W, f"{k}: page {m['doc']} px wide")
                    need(m["panels"][0] <= m["panels"][1], f"{k}: panel content {m['panels'][0]} in {m['panels'][1]} px")
                    need(not m["off"], f"{k}: past the edge {m['off'][:6]} ({len(m['off'])})")
                    need(m["nav"][1] <= H + 1 and m["nav"][0] > 0, f"{k}: panel buttons at {m['nav']} in {H}")
                    need(m["panels"][2] >= (120 if H < 500 else 330), f"{k}: only {m['panels'][2]} px left for the panel")
                    if ph == "tracks":
                        vis = js("return ['lanes','eda','drumspane','dronespane'].map(i => d.getElementById(i).getBoundingClientRect().height > 0)")
                        need(vis == [x == sub for x in ("lanes", "eda", "drums", "drones")], f"{k}: shows {vis}")
                    if ph == "tracks" and sub == "lanes":
                        need(m["lane"] >= min(320, W - 40), f"{k}: lane {m['lane']} px wide")
                        need(m["chords"] >= 24, f"{k}: chord lane {m['chords']} px high")
                    if pack == A.packs.split(",")[0] and W in (360, 780):
                        (A.outdir / f"{W}-{ph}-{sub}.png").write_bytes(base64.b64decode(call("GET", f"/session/{sid}/screenshot")))
            d = js("return w.__studio.diag")
            need(not d["errors"] and not d["csp_violations"], f"{key}: errors {d['errors'][:2]} {d['csp_violations'][:1]}")
    def until(q, n=480):
        for _ in range(n):
            time.sleep(0.25)
            if js("return " + q): return True
        return False
    # The touch controls, the draft and the hidden page, once each.
    P = A.packs.split(",")[0]
    need(ready(P, 360, 700), "touch: ready")
    need(js("return d.body.dataset.sub === 'lanes' && w.localStorage.getItem('sg.studio.pane') === 'drones'"), "it opens on the lanes, whatever pane was last chosen")
    # Folds on a phone: one card open in each column; opening another folds it, and its bar shows.
    js("d.querySelector('#phnav [data-ph=sound]').click(); d.getElementById('dt-sound').click()"); time.sleep(0.5)
    opened = lambda where: [k for k, o, _ in js("return w.__studio.folds()")["cards"][where] if o]  # noqa: E731
    f0 = js("return w.__studio.folds()")
    need(f0["one"] and opened("sound") == ["voice"] and len(f0["cards"]["sound"]) > 4, f"Sound opens on one card: {opened('sound')}")
    later = f0["cards"]["sound"][-1][0]
    js(f"d.querySelector('#sound [data-fold=\"{later}\"] .foldbtn').click()"); time.sleep(0.3)
    need(opened("sound") == [later], f"opening {later} folds Voice: {opened('sound')}")
    need(js(f"const r = d.querySelector('#sound [data-fold=\"{later}\"] .foldbtn').getBoundingClientRect(); return r.top >= 0 && r.bottom <= w.innerHeight"), f"{later}'s bar is in sight")
    need(js("return d.getElementById('foldbar').hidden && !d.querySelector('.foldcols')"), "no fold-all bar and no console on a phone")
    js(f"d.querySelector('#sound [data-fold=\"{later}\"] .foldbtn').click()"); time.sleep(0.3)
    need(opened("sound") == [], "its bar folds it again, leaving none open")
    js("d.querySelector('#phnav [data-ph=data]').click()"); time.sleep(0.3)
    need(opened("left") == ["catalogue"], f"the data panel opens on the catalogue alone: {opened('left')}")
    js("w.localStorage.removeItem('sg.studio.fold'); d.querySelector('#phnav [data-ph=tracks]').click()")
    js("d.querySelector('.track .tname').click()"); time.sleep(0.3)
    names = "return [...d.querySelectorAll('.track .tname')].map(x => x.textContent)"
    a = js(names); js("d.querySelector('.mv-down').click()"); time.sleep(0.5); b = js(names)
    need(len(a) > 1 and b == [a[1], a[0], *a[2:]], f"Move down reorders: {a} {b}")
    small = js("return [...d.querySelectorAll('button,select,input[type=checkbox]')].filter(e => { const r = e.getBoundingClientRect(); return r.width && (r.height < 24 || r.width < 24) && !e.closest('label'); }).map(e => e.id || e.className || e.textContent).slice(0, 8)")
    need(not small, f"a target under 24 px: {small}")
    icons = js("return ['play','undo','loop','guidebtn','explain','beforebtn'].filter(i => { const e = d.getElementById(i); return !e.textContent.trim() || w.getComputedStyle(e, '::before').maskImage.length < 40; })")
    need(not icons, f"an icon with no words or no drawing: {icons}")
    js("d.getElementById('undo').dispatchEvent(new w.PointerEvent('pointerover', {bubbles: true, pointerType: 'pen'}))"); time.sleep(0.7)
    need(js("const t = d.getElementById('phtip'); return !t.hidden && t.textContent.includes('Undo the last edit')"), "a pen resting on a button shows its tip")
    rev = "return w.__studio.state().rev"; r0 = js(rev)
    js("const u = d.getElementById('undo'); u.dispatchEvent(new w.PointerEvent('pointerdown', {bubbles: true, pointerType: 'touch'}))"); time.sleep(0.8)
    js("const u = d.getElementById('undo'); u.dispatchEvent(new w.PointerEvent('pointerup', {bubbles: true, pointerType: 'touch'})); u.click()"); time.sleep(0.4)
    need(js(rev) == r0, "a long press shows the tip and does not press")
    js("d.getElementById('phzoom').click()"); time.sleep(0.3)
    need(js("return Math.abs(d.querySelector('.track .lane').getBoundingClientRect().width / d.getElementById('lanes').clientWidth - 3) < 0.1 && d.querySelector('.track .ctl').getBoundingClientRect().width <= d.getElementById('lanes').clientWidth + 1"), "zoom widens the lane, not its controls")
    take = js("return w.__studio.pageTake()"); time.sleep(0.6)
    keys = f"Object.keys(w.localStorage).filter(k => k.startsWith('sg.studio.draft.{P}.'))"
    kept = lambda: sorted(js(f"return {keys}.map(k => JSON.parse(w.localStorage.getItem(k)))"), key=lambda x: -x["at"])  # noqa: E731
    save = "w.dispatchEvent(new Event('pagehide'));"
    pick = lambda n: (js(f"const t = d.getElementById('take'); t.value = {n}; t.dispatchEvent(new w.Event('change'))"), time.sleep(1.5))  # noqa: E731
    plan = lambda x: json.loads(x)["tracks"]  # noqa: E731
    need(len(kept()) == 1, "a draft is kept a moment after an edit, before the page is left")
    need(ready(P, 360, 700), "draft: reopened")
    need(js("return w.__studio.pageTake()") == take, "a phone reopens on the draft, byte for byte")
    need(js("return w.__studio.state().take") == "draft_1", "the draft is the open take")
    js(f"d.querySelector('.ms-solo').click(); {save} d.getElementById('undo').click()"); need(len(kept()) == 1, "going on from a draft makes no second one")
    js(f"d.querySelector('.ms-mute').click(); {save}"); take = js("return w.__studio.pageTake()")
    need(ready(P, 1440, 1000), "draft: on a desktop")
    need(js("return w.__studio.state().take === 'draft_1' && w.__studio.pageTake()") == take, "a desktop reopens on the draft, byte for byte")
    first = js("return d.getElementById('take').options[0].value"); name = js("return d.getElementById('take').options[0].textContent")
    pick("t.options[0].value")
    need(js("return w.__studio.state().take") == first != "draft_1", "the pack's own take is still in the Take menu")
    js(f"d.querySelector('.ms-solo').click(); {save}"); one = js("return w.__studio.pageTake()"); k = kept()
    need(len(k) == 2 and k[1]["plan"]["tracks"] == plan(take), "editing another take keeps the draft")
    # Two drafts, one of them not opened: editing a third take leaves both.
    need(ready(P, 360, 700), "draft: two"); pick("t.options[0].value")
    js(f"d.querySelectorAll('.ms-solo')[1].click(); {save}"); k = kept()
    need([x["plan"]["tracks"] for x in k][1:] == [plan(one), plan(take)] and len(k) == 3, f"an unopened draft outlives a third ({len(k)})")
    need(ready(P, 360, 700), "draft: three"); pick("'draft_3'")
    need(js("return w.__studio.pageTake()") == take, "the oldest opens, byte for byte")
    need({x["label"] for x in kept()} == {name}, f"a draft keeps its take's name, with no date in it: {[x['label'] for x in kept()]}")
    need(js("return [...d.getElementById('take').options].filter(o => o.value.startsWith('draft')).every(o => (o.textContent.match(/Draft/g) || []).length === 1)"), "a menu entry has one date")
    # Another tab wrote this draft since: it is left, and a new one starts.
    js(f"const k = {keys}.find(k => JSON.stringify(JSON.parse(w.localStorage.getItem(k)).plan.tracks) === {json.dumps(json.dumps(plan(take), separators=(',', ':')))}); const x = JSON.parse(w.localStorage.getItem(k)); x.v = 'other'; x.label = 'other tab'; w.localStorage.setItem(k, JSON.stringify(x)); d.querySelector('.ms-solo').click(); {save}")
    k = kept(); need(len(k) == 4 and [x["plan"]["tracks"] for x in k if x["label"] == "other tab"] == [plan(take)], f"a draft another tab changed is left as it is ({len(k)})")
    # An edit, then another take at once: the draft has the name of the take edited.
    js("w.localStorage.clear()"); need(ready("snow", 360, 700), "names: ready")
    o = js("return [...d.getElementById('take').options].map(x => x.textContent)")
    js("d.querySelector('.ms-mute').click(); const t = d.getElementById('take'); t.value = t.options[1].value; t.dispatchEvent(new w.Event('change'))"); time.sleep(1)
    need(js("return Object.entries(w.localStorage).filter(([k]) => k.startsWith('sg.studio.draft.snow.')).map(([, v]) => JSON.parse(v).label)") == [o[0]] and len(o) > 1, "a draft made on the way to another take has its own take's name")
    # The first version's two slots come along, with the names they grew; the ninth draft drops the oldest and says so.
    js(f"w.localStorage.clear(); const p = JSON.parse({json.dumps(take)}); for (const [k, at] of [['now', 2], ['before', 1]]) w.localStorage.setItem('sg.studio.draft.' + k + '.{P}', JSON.stringify({{ at, label: 'Draft Nov 30, 11:05\\u202fPM: Draft Nov 30, 11:01 p.m.: Draft: a name', plan: p }}))")
    need(ready(P, 360, 700), "carried: ready")
    need(js("return w.__studio.pageTake()") == take and [x["label"] for x in kept()] == ["Draft: a name"] * 2 and js(f"return w.localStorage.getItem('sg.studio.draft.now.{P}') === null"), f"the first version's drafts come along ({[x['label'] for x in kept()]})")
    js(f"for (let i = 0; i < 6; i++) w.localStorage.setItem('sg.studio.draft.{P}.seed' + i, JSON.stringify({{ at: 10 + i, v: 'x', label: 'seed', plan: JSON.parse({json.dumps(take)}) }}))"); pick("t.options[0].value")
    js(f"d.querySelector('.ms-mute').click(); {save}"); k = kept()
    need(len(k) == 8 and [x["at"] for x in k][-1] == 2 and k[0]["label"] == name, f"the ninth draft drops the oldest ({[x['at'] for x in k][-2:]})")
    need(js("return d.body.textContent.includes('the oldest was dropped')"), "and the page says so")
    js(f"w.localStorage.setItem('sg.studio.draft.{P}-other.a', 'x'); d.querySelector('#phnav [data-ph=more]').click(); d.getElementById('draftdrop').click()")
    need(not kept() and js(f"return w.localStorage.getItem('sg.studio.draft.{P}-other.a') === 'x' && d.getElementById('draftbox').hidden"), "Delete drafts deletes this pack's, and no other's")
    js("w.localStorage.clear()")
    # Another pack: an edit just made is kept as the pack is left.
    need(ready(P, 360, 700), "leaving: ready")
    other = next(x for x in js("return [...d.getElementById('entry').options].map(o => o.value)") if x != P)
    js(f"d.querySelector('.ms-mute').click(); const e = d.getElementById('entry'); e.value = '{other}'; e.dispatchEvent(new w.Event('change'))"); time.sleep(0.1)
    need(len(kept()) == 1, "an edit just made is kept when another pack is opened")
    js("w.localStorage.clear()")
    # Listen and Save sound pressed before the pack is open: a word, and both work later.
    for b in ("listen", "exportwav"):
        js(f"fr.src = 'about:blank'"); time.sleep(0.3); js(f"fr.src = 'studio.html?pack={P}'")
        said = call("POST", f"/session/{sid}/execute/async", {"script": f"const done = arguments[0], t0 = Date.now(), go = () => {{ const W = document.getElementById('f').contentWindow, D = W.document; if (W.__studio?.ready || Date.now() - t0 > 60000) return done(false); const b = D.getElementById('{b}'); b?.click(); if (D.body?.textContent.includes('The pack is still opening')) return done(true); setTimeout(go, 2); }}; go();", "args": []})
        need(said, f"{b} before the pack is open says so")
        for _ in range(240):
            time.sleep(0.25)
            if js("return !!(w.__studio && w.__studio.ready)"): break
        need(js("return d.getElementById('listen').getAttribute('aria-pressed') === 'false' && d.getElementById('exportwav').textContent === 'Save sound (WAV)' && !w.__studio.diag.errors.length"), f"{b} early leaves nothing half begun")
    # The screen lock: one at a time, whatever the order of calls.
    js("""w.L = { asked: 0, held: 0, most: 0 }; const mk = () => { const l = new w.EventTarget(); w.L.held++; w.L.most = Math.max(w.L.most, w.L.held); l.release = async () => { await new Promise(r => setTimeout(r, 50)); w.L.held--; l.dispatchEvent(new w.Event('release')); }; return l; };
      Object.defineProperty(w.navigator, 'wakeLock', { configurable: true, value: { request: async () => { w.L.asked++; await new Promise(r => setTimeout(r, 200)); return mk(); } } });
      d.getElementById('awake').checked || d.getElementById('awake').click(); d.getElementById('play').click()""")
    need(until("w.__studio.state().playing", 80), "lock: playing")
    js("for (let i = 0; i < 3; i++) d.dispatchEvent(new w.Event('visibilitychange'))"); time.sleep(1)
    need(js("return [w.L.held, w.L.most]") == [1, 1], f"one lock while playing {js('return w.L')}")
    js("d.getElementById('play').click()"); time.sleep(0.5); need(js("return w.L.held") == 0, "none when paused")
    js("d.getElementById('play').click()"); time.sleep(0.15); js("d.getElementById('play').click()"); time.sleep(0.8)
    need(js("return [w.__studio.state().playing, w.L.held, w.L.most]") == [False, 0, 1], f"paused while the lock was on its way: none {js('return w.L')}")
    js("d.getElementById('play').click()"); time.sleep(0.8); js("d.getElementById('awake').click()"); time.sleep(0.4); need(js("return w.L.held") == 0, "switched off while playing: none")
    js("d.getElementById('play').click()"); js("w.localStorage.clear()")
    # Listen: the take as a sound file in an audio element. A locked phone cannot be tried here.
    need(ready(P, 360, 700), "listen: ready")
    js("d.getElementById('play').click()"); need(until("w.__studio.state().playing"), "listen: the page plays first")
    js("d.getElementById('listen').click()"); time.sleep(0.3)
    need(js("return !w.__studio.state().playing && !w.__studio.listening()"), "Listen stops the page's sound before the render")
    js("d.getElementById('exportwav').click()"); time.sleep(0.2)
    need(js("return d.body.textContent.includes('save it after that') && d.getElementById('listen').getAttribute('aria-pressed') === 'true'"), "Save sound while Listen is made says so, and stops nothing")
    need(until("w.__studio.listening() && d.getElementById('listenau').currentTime > 0.3"), "Listen makes the sound and plays it")
    need(not js("return w.__studio.state().playing"), "Listen stops the page's own sound")
    need(js("const a = d.getElementById('listenau'), s = w.__studio.score(); return a.src.startsWith('blob:') && a.duration > s.duration - 0.1 && a.duration < s.duration + 4.2"), "the sound is the take's length and its ring")
    m = js(MEASURE); need(m["doc"] <= 360 and not m["off"] and m["nav"][1] <= 701, f"the Listen bar fits: {m}")
    need(js("const b = d.getElementById('listenbar').getBoundingClientRect(), a = d.getElementById('listenau').getBoundingClientRect(); return a.width >= 320 && b.height <= 110"), "the Listen bar is a short bar with a full-width player")
    need(js("return d.getElementById('listenold').hidden"), "the sound is of this take as it is")
    js("d.querySelector('.ms-mute').click()"); time.sleep(0.4)
    need(js("return !d.getElementById('listenold').hidden && w.__studio.listening()"), "an edit says the sound is older, and it plays on")
    js("d.getElementById('listenloop').click()"); need(js("return d.getElementById('listenau').loop"), "Repeat")
    js("d.getElementById('play').click()"); need(until("w.__studio.state().playing", 40) and not js("return w.__studio.listening()"), "Play pauses the Listen sound")
    js("d.getElementById('listenau').play()"); time.sleep(0.8); need(js("return w.__studio.listening() && !w.__studio.state().playing"), "the Listen bar's play pauses the page")
    js("d.getElementById('listenclose').click()"); need(js("return d.getElementById('listenbar').hidden && !w.__studio.listening() && d.getElementById('listenau').paused && !d.getElementById('listenau').src"), "Close stops the sound and forgets it")
    js("w.performance.clearResourceTimings(); d.getElementById('listen').click()"); need(until("w.__studio.listening()"), "Listen again")
    need(js("return w.performance.getEntriesByType('resource').filter(e => e.name.includes('/samples/')).length") == 0, "Listen reads no sample a second time")
    js("d.getElementById('listenclose').click()")
    js("d.getElementById('listen').click()"); time.sleep(0.4); js("d.getElementById('listen').click()")
    need(until("d.getElementById('listen').getAttribute('aria-pressed') === 'false'") and js("return d.getElementById('listenbar').hidden"), "a second press stops it being made")
    need(not js("return w.__studio.diag.csp_violations.length"), "no CSP violation")
    need(not js("return w.__studio.diag.errors"), "no error in the touch checks"); js("w.localStorage.clear()")
    # The desktop size: no phone parts, the desktop tabs there, and back again.
    need(ready("superior", 1440, 1000), "desktop: studio ready")
    need(js("return d.getElementById('phnav').hidden && d.getElementById('phmore').hidden && !d.body.dataset.ph && d.querySelector('.tabs').getBoundingClientRect().width > 100"), "desktop: phone parts hidden")
    js("fr.style.width='360px';fr.style.height='700px'"); time.sleep(1)
    need(js("return !d.getElementById('phnav').hidden && d.body.dataset.ph === 'tracks'"), "narrowed: the panels appear")
    js("d.querySelector('#phnav [data-ph=more]').click();fr.style.width='1440px';fr.style.height='1000px'"); time.sleep(1)
    need(js("return d.getElementById('phnav').hidden && d.getElementById('phmore').hidden && !d.body.dataset.ph"), "widened: the panels go")
finally:
    if sid:
        call("DELETE", f"/session/{sid}")
    gd.terminate(); srv.terminate(); shutil.rmtree(ROOT)
print(json.dumps({"checks": checks, "failures": fails}, indent=1))
sys.exit(1 if fails else 0)
