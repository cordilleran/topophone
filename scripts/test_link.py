"""Live-link test: the bench, the page in headless Firefox and the agent's MCP
server, end to end. The page shares the Snow Course take; the agent (sg mcp, over stdio) halves
the courses' level; the page hears it (its score's velocities halve); the agent is refused a
take's sources; stop_all stops the page's playing; the agent's undo brings the level back; the
bench refuses a post without its header or from another origin. Then the link's edges: one
share's epoch against another's, a restarted bench, a stop while the take reloads, a share the
page has moved on from, a bench that stalls, and a share that ends. The page is made to stall
by wrapping its fetch. Exits 1 on any failed check.
  python3 -I scripts/test_link.py <outdir> <path to the sg binary>"""
import json, subprocess, sys, threading, time, traceback, urllib.request
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

OUT = Path(sys.argv[1]); OUT.mkdir(parents=True, exist_ok=True)
SG = sys.argv[2]
ROOT = Path(__file__).resolve().parent.parent
PORT, GD = 8793, 4446
fails, res = [], {}


def start_bench():
    return subprocess.Popen([sys.executable, "-I", str(ROOT / "scripts/bench.py"), "--dir", str(ROOT / "web"), "--port", str(PORT), "--bind", "127.0.0.1"],
                            stdout=open(OUT / "bench.log", "a"), stderr=subprocess.STDOUT)


bench = start_bench()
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


def wait(sid, cond, limit=60):
    t = time.time()
    while time.time() - t < limit:
        r = js(sid, f"return {cond}")
        if r:
            return r
        time.sleep(0.2)
    return None


def post(path, body, headers):
    req = urllib.request.Request(f"http://127.0.0.1:{PORT}{path}", method="POST", data=json.dumps(body).encode(), headers=headers)
    try:
        with urllib.request.urlopen(req, timeout=5) as r:
            return r.status
    except urllib.error.HTTPError as e:
        return e.code


class Mcp:
    def __init__(self, port=PORT):
        self.p = subprocess.Popen([SG, "mcp", str(ROOT / "data/batches/link_snow.json"), "--bench", f"http://127.0.0.1:{port}"],
                                  stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=open(OUT / "mcp.stderr", "w"), text=True)
        self.n = 0

    def rpc(self, method, params=None):
        self.n += 1
        self.p.stdin.write(json.dumps({"jsonrpc": "2.0", "id": self.n, "method": method, "params": params or {}}) + "\n")
        self.p.stdin.flush()
        return json.loads(self.p.stdout.readline())

    def tool(self, name, args=None):
        r = self.rpc("tools/call", {"name": name, "arguments": args or {}})["result"]
        return r["isError"], r["content"][0]["text"]


HEAD = {"Content-Type": "application/json", "X-SG-Link": "1"}
# The page's fetch, so a test can hold a request until it says, hang it, or fail it; and what
# the page said and the play button showed.
WRAP = """
const t = window.__t = {rules: {}, held: [], posts: [], said: [], button: []}, real = window.fetch;
window.fetch = (u, init) => {
  if (init?.method === 'POST') t.posts.push([String(u), init.body]);
  const mode = Object.entries(t.rules).find(([k]) => String(u).includes(k))?.[1];
  if (mode === 'hold') return new Promise((res) => t.held.push(() => res(real(u, init))));
  if (mode === 'hang') return new Promise((_, rej) => init?.signal?.addEventListener('abort', () => rej(init.signal.reason)));
  if (mode === 'lose') return real(u, init).then(() => { throw new TypeError('lost'); });
  if (mode === 'fail') return Promise.reject(new TypeError('down'));
  return real(u, init);
};
for (const [id, to] of [['live', t.said], ['play', t.button]]) {
  const n = document.getElementById(id);
  new MutationObserver(() => n.textContent && to.push(n.textContent)).observe(n, {childList: true, characterData: true, subtree: true});
}
"""
BASEMAP = "data/basemap.json"  # a reload reads it: held, the reload stays unfinished


def state():
    return json.loads(urllib.request.urlopen(f"http://127.0.0.1:{PORT}/link/state", timeout=5).read())


def base(take="other"):
    post("/link/base", {"take": take, "plan": {}}, HEAD)


def said(sid, words, limit=10):
    return wait(sid, f"window.__t.said.some((x) => x.includes({json.dumps(words)}))", limit)


def rule(sid, key, mode):
    js(sid, f"window.__t.rules[{json.dumps(key)}] = {json.dumps(mode)}")


def release(sid, key):
    js(sid, f"delete window.__t.rules[{json.dumps(key)}]; window.__t.held.splice(0).forEach((f) => f())")


def fresh(sid, share=True):
    call("POST", f"/session/{sid}/url", {"url": f"http://127.0.0.1:{PORT}/index.html?source=snow"})
    need(wait(sid, "window.__sg && window.__sg.ready === true && window.__sg.link().ok", 120), "page ready again")
    js(sid, "const v = document.getElementById('version'); v.value = 'take_plan'; v.dispatchEvent(new Event('change'));")
    need(wait(sid, "window.__sg.state().plan === 'take_plan' && !document.getElementById('share').disabled"), "the page reaches the state the next step needs (1)")
    js(sid, WRAP)
    if share:
        js(sid, "window.__sg.share()")
        need(wait(sid, "window.__sg.link().shared !== null"), "page shared again")


def mute(m, rev, value):
    return m.tool("take_op", {"take": "take_plan", "rev": rev, "ops": [{"op": "replace", "path": "/tracks/@courses/strip/mute", "value": value}]})


def close(m):
    m.p.stdin.close(); m.p.wait(timeout=10)


def epochs(sid):
    fresh(sid)
    first = state()["epoch"]
    need(1000 < first < 2**48, f"the epoch starts at a random number ({first})")
    op = {"kind": "op", "by": "person", "take": "take_plan", "rev": 0, "ops": []}
    need(post("/link/append", {**op, "epoch": first - 1}, HEAD) == 400, "an op made for another share is refused")
    need(post("/link/append", {**op, "kind": "undo", "epoch": first - 1}, HEAD) == 400, "an undo made for another share is refused")
    need(post("/link/append", {**op, "epoch": first}, HEAD) == 200, "an op for this share is taken")
    need(post("/link/append", op, HEAD) == 400, "an op with no epoch is refused")
    need(post("/link/append", {"kind": "stop", "by": "agent", "epoch": first - 1}, HEAD) == 200, "a stop needs no epoch")
    js(sid, "window.__sg.desk([{op: 'replace', path: '/tracks/@courses/strip/mute', value: true}])")
    need(wait(sid, "window.__t.posts.some(([u, b]) => u === 'link/append' && JSON.parse(b).epoch !== undefined)", 5), "the page's edit carries its epoch")
    old = json.loads(urllib.request.urlopen(f"http://127.0.0.1:{PORT}/link/log?after=0&wait=0&epoch={first - 1}", timeout=5).read())
    need(old["entries"] == [], "a poll for another share gets no entries")
    base()
    need(state()["epoch"] == first + 1, "a share moves the epoch up by one")
    need(said(sid, "The share ended or a new take was shared"), "the page says the share ended or another was made")
    # What sg mcp posts, seen by a stand-in bench.
    fresh(sid)
    plan = state()["base"]
    got = []

    class Fake(BaseHTTPRequestHandler):
        def reply(self, obj):
            b = json.dumps(obj).encode()
            self.send_response(200); self.send_header("Content-Length", str(len(b))); self.end_headers(); self.wfile.write(b)

        def do_GET(self):
            after = int(self.path.split("after=")[1].split("&")[0]) if "after=" in self.path else 0
            # As the bench does, the log drops what an entry carried only to be admitted.
            self.reply({"epoch": 77, "base": plan, "entries": [{k: v for k, v in e.items() if k != "epoch"} for e in got[after:]]})

        def do_POST(self):
            e = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
            got.append({**e, "seq": len(got) + 1})
            self.reply({"seq": len(got), "epoch": 77})

        def log_message(self, *a):
            pass
    fake = ThreadingHTTPServer(("127.0.0.1", 0), Fake)
    threading.Thread(target=fake.serve_forever, daemon=True).start()
    m = Mcp(fake.server_port)
    err, txt = mute(m, 0, True)
    need(not err and got and got[-1].get("epoch") == 77, f"sg mcp's edit carries its epoch ({txt[:80]})")
    close(m); fake.shutdown()


def restart(sid):
    global bench

    def again():
        global bench
        bench.terminate(); bench.wait(timeout=10)
        bench = start_bench()
        t = time.time()
        while time.time() - t < 20:
            try:
                return state()
            except OSError:
                time.sleep(0.2)
    again()
    fresh(sid)
    m = Mcp()
    need(not m.tool("commands")[0], "sg mcp has joined")  # before the bench goes
    again()
    base("take_plan")  # the first share of the new bench
    need(wait(sid, "window.__sg.link().shared === null", 30), "after a restart, the old page does not carry on with the new bench's take")
    err, txt = mute(m, 0, True)
    need(err and "the share ended or a new take was shared; restart sg mcp" in txt, f"after a restart, the old sg mcp is told to restart ({txt[:120]})")
    need(state()["n"] == 0, "and nothing of its edit lands")
    close(m)


def stop_while_loading(sid):
    """Play pressed, and a stop before the sounds have loaded: nothing starts."""
    fresh(sid)
    m = Mcp()
    rule(sid, "samples/", "hold")
    js(sid, "document.getElementById('play').click()")
    need(wait(sid, "window.__t.held.length > 0", 10), "the sounds are held while loading")
    m.tool("stop_all")
    need(wait(sid, "window.__sg.link().shared.after === 1", 5), "a stop is read while sounds load")
    js(sid, "delete window.__t.rules['samples/']; setInterval(() => window.__t.held.splice(0).forEach((f) => f()), 50)")
    need(wait(sid, "document.getElementById('play').textContent === 'Play'", 60), "the sounds load")
    time.sleep(2)
    need(not js(sid, "return window.__sg.link().playing"), "a stop while sounds load: nothing starts")
    js(sid, "document.getElementById('play').click()")
    need(wait(sid, "window.__sg.link().playing", 20), "Play works after it")
    close(m)


def stop_wins(sid):
    for who in ("agent", "person", "nobody"):
        fresh(sid)
        m = Mcp()
        js(sid, "document.getElementById('play').click()")
        need(wait(sid, "window.__sg.link().playing", 30), f"{who}: playing")
        rule(sid, BASEMAP, "hold")
        mute(m, 0, True)
        need(wait(sid, "window.__t.held.length === 1 && window.__sg.link().shared.rev === 1"), f"{who}: a reload is held")
        if who == "agent":
            m.tool("stop_all")
            need(wait(sid, "window.__sg.link().shared.after === 2", 5), "a stop is read while the take reloads")
        elif who == "person":
            js(sid, "document.getElementById('play').click()")
        else:
            mute(m, 1, False)
            need(wait(sid, "window.__t.held.length === 2 && window.__sg.link().shared.rev === 2", 5), "a second edit is read while the first reloads")
        time.sleep(0.5)
        js(sid, "window.__t.button.length = 0")
        release(sid, BASEMAP)
        time.sleep(3)
        playing, button = js(sid, "return window.__sg.link().playing"), js(sid, "return document.getElementById('play').textContent")
        if who == "nobody":
            need(playing and button == "Pause", "two quick edits and no stop: playing resumes")
        else:
            need(not playing and button == "Play" and "Pause" not in js(sid, "return window.__t.button"), f"a stop by the {who} during a reload: playing does not restart")
        close(m)


def moved_on(sid):
    for how, move in (("take", "const v = document.getElementById('version'); v.value = 'take_snow_starter'; v.dispatchEvent(new Event('change'));"),
                      ("entry", "const v = document.getElementById('source'); v.value = 'granby'; v.dispatchEvent(new Event('change'));")):
        fresh(sid, share=False)
        base()
        rule(sid, "link/base", "hold")
        js(sid, "window.__sg.share()")
        js(sid, move)
        need(wait(sid, "window.__sg.ready && window.__sg.state().plan !== 'take_plan'", 120), f"moved to another {how}")
        release(sid, "link/base")
        need(said(sid, "Not shared: the page moved on"), f"another {how} while sharing: the page says it is not shared")
        need(js(sid, "return window.__sg.link().shared") is None and state()["base"] is None, f"another {how} while sharing: the share is ended on the bench")
    fresh(sid, share=False)
    rule(sid, "link/base", "hold")
    js(sid, "window.__sg.share(); window.__sg.share()")
    time.sleep(0.3)
    release(sid, "link/base")
    need(wait(sid, "window.__sg.link().shared !== null"), "the page reaches the state the next step needs (2)")
    time.sleep(0.5)
    need(js(sid, "return window.__t.posts.filter(([u]) => u === 'link/base').length") == 1, "a double press makes one share")
    # An edit on its way when the share is ended and made again is not the new share's.
    fresh(sid)
    rule(sid, "link/append", "hold")
    js(sid, "window.__sg.desk([{op: 'replace', path: '/tracks/@courses/strip/mute', value: true}])")
    js(sid, "window.__sg.share()")
    need(wait(sid, "window.__sg.link().shared === null"), "the page reaches the state the next step needs (3)")
    js(sid, "window.__sg.share()")
    need(wait(sid, "window.__sg.link().shared !== null"), "the page reaches the state the next step needs (4)")
    js(sid, "window.__t.said.length = 0")
    release(sid, "link/append")
    time.sleep(1)
    need(state()["n"] == 0 and not js(sid, "return window.__t.said.some((x) => x.startsWith('Sent'))"), "an edit made for the old share does not land in the new one")


def stalls(sid):
    fresh(sid)
    rule(sid, "link/append", "hang")
    js(sid, "window.__sg.desk([{op: 'replace', path: '/tracks/@courses/strip/mute', value: true}])")
    need(said(sid, "it is not known whether the change landed"), "a stalled edit: the page says it is not known whether it landed")
    js(sid, "window.__t.rules = {'link/state': 'hang'}")
    got = call("POST", f"/session/{sid}/execute/async", {"args": [], "script": "const done = arguments[0]; setTimeout(() => done('waiting'), 8000); import('./link.js').then((l) => l.probeLink()).then(done);"})
    need(got is False, f"a stalled probe gives up ({got})")
    # The long poll: the one in flight is woken by a stop, and the next hangs.
    js(sid, "window.__t.rules = {'link/log': 'hang'}")
    post("/link/append", {"kind": "stop", "by": "agent"}, HEAD)
    need(said(sid, "The bench is not answering", 45), "a stalled long poll: the page says the bench is not answering")
    js(sid, "window.__t.rules = {'link/log': 'fail'}")
    time.sleep(5)
    js(sid, "window.__t.rules = {}")
    need(said(sid, "The bench is answering again"), "the page says when the bench is back")
    heard = js(sid, "return window.__t.said")
    need(sum("not answering" in x for x in heard) == 1 and sum("answering again" in x for x in heard) == 1, f"each is said once ({heard[-4:]})")
    need(js(sid, "return window.__sg.link().shared !== null"), "and the take stays shared")


def ends(sid):
    fresh(sid)
    m = Mcp()
    epoch = state()["epoch"]
    req = urllib.request.Request(f"http://127.0.0.1:{PORT}/link/end", method="POST", data=json.dumps({"epoch": epoch - 1}).encode(), headers=HEAD)
    with urllib.request.urlopen(req, timeout=5) as r:
        need(json.loads(r.read())["ended"] is False, "an end for another share ends nothing")
    need(state()["epoch"] == epoch and state()["base"] is not None, "and changes nothing")
    woke = []

    def poll():
        t = time.time()
        r = json.loads(urllib.request.urlopen(f"http://127.0.0.1:{PORT}/link/log?after=0&wait=20", timeout=30).read())
        woke.append((time.time() - t, r["epoch"]))
    th = threading.Thread(target=poll); th.start()
    time.sleep(0.5)
    js(sid, "window.__sg.share()")
    need(wait(sid, "window.__sg.link().shared === null", 5), "stop sharing")
    th.join(30)
    need(woke and woke[0][0] < 10 and woke[0][1] == epoch + 1, f"ending wakes a waiting poll ({woke})")
    need(state()["base"] is None and state()["n"] == 0, "stop sharing clears the bench's copy")
    need(post("/link/append", {"kind": "op", "by": "agent", "take": "take_plan", "rev": 0, "ops": []}, HEAD) == 400, "no edit is taken after")
    err, txt = mute(m, 0, True)
    need(err and "the share ended or a new take was shared" in txt, f"the agent is told the share ended ({txt[:120]})")
    close(m)
    js(sid, "window.__sg.share()")
    need(wait(sid, "window.__sg.link().shared !== null"), "the page reaches the state the next step needs (5)")
    js(sid, "const v = document.getElementById('source'); v.value = 'granby'; v.dispatchEvent(new Event('change'));")
    need(wait(sid, "window.__sg.ready && window.__sg.state().entry === 'granby'", 120), "another entry opened")
    need(js(sid, "return window.__sg.link().shared") is None and state()["base"] is None, "opening another entry ends the share on the bench")
    need(said(sid, "Stopped sharing: another source was chosen"), "and the page says so")
    for mode in ("fail", "hang"):
        fresh(sid)
        rule(sid, "link/end", mode)
        js(sid, "window.__sg.share()")
        need(said(sid, "it may still hold the take"), f"an end that gets no answer ({mode}): the page says the bench may still hold the take")
        need(state()["base"] is not None, "and it does")
        js(sid, "window.__t.rules = {}")
        need(said(sid, "it no longer holds the take", 20) and state()["base"] is None, f"the page asks again until the bench lets go ({mode})")
    # The answer to a share is lost: the page never learned its epoch, and ends it by its token.
    fresh(sid, share=False)
    js(sid, "window.__t.rules = {'link/base': 'lose', 'link/end': 'fail'}; window.__sg.share()")
    need(said(sid, "Not shared: the bench did not answer in time") and state()["base"] is not None, "a share whose answer is lost: the page says it is not shared")
    js(sid, "window.__t.rules = {}")
    need(said(sid, "it no longer holds the take", 20) and state()["base"] is None, "and the bench lets it go")
    post("/link/end", {"token": "late"}, HEAD)
    need(post("/link/base", {"take": "t", "plan": {}, "token": "late"}, HEAD) == 400, "a share that arrives after its own end is refused")
    # A source that cannot be read ends the share too, and the page says so.
    fresh(sid)
    rule(sid, "granby", "fail")
    js(sid, "const v = document.getElementById('source'); v.value = 'granby'; v.dispatchEvent(new Event('change'));")
    need(said(sid, "Stopped sharing: another source was chosen") and state()["base"] is None, "a source that fails to open: the share ends and the page says so")


def button(sid):
    """Share is for the take as edited; Stop sharing is there whatever version is on screen."""
    fresh(sid)
    js(sid, "const v = document.getElementById('version'); v.value = [...v.options].map((o) => o.value).find((x) => !x.startsWith('take')); v.dispatchEvent(new Event('change'));")
    need(wait(sid, "window.__sg.state().plan !== 'take_plan'", 20), "a piece plan on screen")
    time.sleep(1)
    need(js(sid, "const b = document.getElementById('share'); return !b.disabled && b.textContent === 'Stop sharing'"), "Stop sharing works from a version that is not a take")
    js(sid, "document.getElementById('share').click()")
    need(wait(sid, "window.__sg.link().shared === null", 5), "and it stops the share")
    fresh(sid, share=False)
    js(sid, "document.getElementById('ab').click()")
    need(wait(sid, "window.__sg.state().plan !== 'take_plan' && document.getElementById('share').disabled", 20), "the take as loaded cannot be shared")
    js(sid, "window.__sg.share()"); time.sleep(0.5)
    need(state()["base"] is None or state()["base"]["take"] == "take_plan", "and is not")


def reloads(sid):
    """Play and the map when a reload fails, a source changes under it, or Play is pressed twice."""
    fresh(sid)
    rule(sid, "samples/", "hold")
    js(sid, "document.getElementById('play').click(); document.body.dispatchEvent(new KeyboardEvent('keydown', {key: ' ', bubbles: true}))")
    need(wait(sid, "window.__t.held.length > 0", 10), "the page reaches the state the next step needs (6)")
    js(sid, "delete window.__t.rules['samples/']; setInterval(() => window.__t.held.splice(0).forEach((f) => f()), 50)")
    need(wait(sid, "window.__sg.link().playing", 60), "Play, and Space while the sounds load, is one Play")
    time.sleep(0.5)
    need(js(sid, "return window.__sg.link().playing"), "and it goes on")
    rule(sid, BASEMAP, "fail")
    edit = "window.__sg.desk([{op: 'replace', path: '/tracks/@courses/strip/mute', value: %s}])"
    js(sid, edit % "true")
    need(said(sid, "The take could not be reloaded"), "a reload that fails says so")
    need(js(sid, "return !window.__sg.link().playing && document.getElementById('play').textContent === 'Play'"), "and the button says Play")
    js(sid, "window.__t.rules = {}")
    js(sid, edit % "false")
    need(wait(sid, "window.__sg.link().shared.rev === 2", 10), "the page reaches the state the next step needs (7)"); time.sleep(2)
    need(not js(sid, "return window.__sg.link().playing"), "the next reload does not start the sound")
    js(sid, "document.getElementById('play').click()")
    need(wait(sid, "window.__sg.link().playing", 10), "Play works after a failed reload")
    # Two things to tell at one moment: both are told.
    js(sid, "window.__t.said.length = 0; window.__t.rules = {'link/append': 'fail', 'link/log': 'fail'}")
    post("/link/append", {"kind": "stop", "by": "agent"}, HEAD)
    need(wait(sid, "!window.__sg.link().playing", 10), "the page reaches the state the next step needs (8)")
    js(sid, edit % "true")
    need(said(sid, "not known whether the change landed") and said(sid, "The bench is not answering"), "two warnings at one moment are both told")
    # A map on its way when another source opens is not drawn over the new one.
    fresh(sid, share=False)
    rule(sid, BASEMAP, "hold")
    js(sid, "const v = document.getElementById('version'); v.value = 'plan'; v.dispatchEvent(new Event('change'));")
    need(wait(sid, "window.__t.held.length > 0", 10), "the map is held")
    js(sid, "const v = document.getElementById('source'); v.value = 'granby'; v.dispatchEvent(new Event('change'));")
    need(wait(sid, "window.__sg.ready && window.__sg.state().entry === 'granby'", 120), "another source opened")
    was = js(sid, "return document.getElementById('mapcap').textContent + document.getElementById('views').children.length")
    release(sid, BASEMAP); time.sleep(2)
    need(js(sid, "return document.getElementById('map').classList.contains('plain') && document.getElementById('mapcap').textContent + document.getElementById('views').children.length") == was, "the last source's map and charts are not drawn over it")



try:
    t = time.time()
    while time.time() - t < 20:
        try:
            urllib.request.urlopen(f"http://127.0.0.1:{GD}/status", timeout=2)
            urllib.request.urlopen(f"http://127.0.0.1:{PORT}/link/state", timeout=2)
            break
        except OSError:
            time.sleep(0.2)
    caps = {"capabilities": {"alwaysMatch": {"browserName": "firefox", "moz:firefoxOptions": {"args": ["-headless"], "prefs": {"media.volume_scale": "0.0", "media.autoplay.default": 0}}}}}
    sid = call("POST", "/session", caps)["sessionId"]
    call("POST", f"/session/{sid}/url", {"url": f"http://127.0.0.1:{PORT}/index.html?source=snow"})
    need(wait(sid, "window.__sg && window.__sg.ready === true", 120), "page ready")
    need(wait(sid, "window.__sg.link().ok"), "page sees the bench's link")
    js(sid, "const v = document.getElementById('version'); v.value = 'take_plan'; v.dispatchEvent(new Event('change'));")
    need(wait(sid, "window.__sg.state().plan === 'take_plan' && !document.getElementById('share').disabled"), "take selected, Share enabled")
    before = js(sid, "return window.__sg.notesOf(0)")
    js(sid, "window.__sg.share()")
    need(wait(sid, "window.__sg.link().shared !== null"), "page shared the take")
    m = Mcp()
    init = m.rpc("initialize", {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "test", "version": "0"}})
    need(init["result"]["serverInfo"]["name"] == "sonification-gis", "mcp initialize")
    tl = [t["name"] for t in m.rpc("tools/list")["result"]["tools"]]
    need(tl == ["commands", "run", "take_op", "take_undo", "stop_all"], f"mcp tools {tl}")
    err, txt = m.tool("run", {"command": "take.log", "params": {"take": "take_plan"}})
    need(not err and json.loads(txt)["rev"] == 0, "agent reads the take log at rev 0")
    err, txt = m.tool("take_op", {"take": "take_plan", "rev": 0, "ops": [{"op": "replace", "path": "/tracks/@courses/strip/level", "value": 0.5}]})
    res["take_op"] = txt
    need(not err and json.loads(txt)["ok"]["by"] == "agent", "agent edit applied as by agent")
    need(wait(sid, "window.__sg.link().shared.rev === 1"), "page applied the agent's edit")
    after = js(sid, "return window.__sg.notesOf(0)")
    need(len(before) == len(after) and len(before) > 100 and all(abs(a * 0.5 - b) < 1e-12 for a, b in zip(before, after)), f"page hears the level halved ({len(before)} notes)")
    err, txt = m.tool("take_op", {"take": "take_plan", "rev": 1, "ops": [{"op": "replace", "path": "/shapers/0/source", "value": "x"}]})
    need(err and "denied" in txt, "agent refused a take's sources")
    err, txt = m.tool("run", {"command": "plan.set", "params": {"name": "x", "plan": {}}})
    need(err and "denied" in txt, "agent refused plan.set")
    js(sid, "document.getElementById('play').click()")
    playing = wait(sid, "window.__sg.link().playing", 20)
    need(playing, "Play plays the shared take")
    res["page_played"] = bool(playing)
    err, txt = m.tool("stop_all")
    need(not err, "stop_all relayed")
    if playing:
        need(wait(sid, "!window.__sg.link().playing", 20), "stop_all stopped the page")
    err, txt = m.tool("take_undo", {"take": "take_plan", "rev": 1})
    need(not err and json.loads(txt)["ok"]["undid"] == 1, "agent undo")
    need(wait(sid, "window.__sg.link().shared.rev === 2"), "page applied the undo")
    need(js(sid, "return window.__sg.notesOf(0)") == before, "page hears the level back")
    # The desk goes through the link when shared: the person's edit reaches the agent's session.
    js(sid, "window.__sg.desk([{op: 'replace', path: '/tracks/@courses/strip/mute', value: true}])")
    need(wait(sid, "window.__sg.link().shared.rev === 3"), "page desk edit relayed and applied")
    err, txt = m.tool("run", {"command": "take.log", "params": {"take": "take_plan", "after": 2}})
    lg = json.loads(txt) if not err else {}
    need(not err and lg.get("rev") == 3 and lg["log"][0]["by"] == "person", f"agent's session has the person's desk edit ({txt[:160]})")
    need(post("/link/append", {"kind": "stop", "by": "agent"}, {"Content-Type": "application/json"}) == 403, "bench refuses a post without X-SG-Link")
    need(post("/link/append", {"kind": "stop", "by": "agent"}, {"Content-Type": "application/json", "X-SG-Link": "1", "Origin": "http://evil.example"}) == 403, "bench refuses another origin")
    m.p.stdin.close(); m.p.wait(timeout=10)
    for part in (epochs, restart, stop_while_loading, stop_wins, moved_on, stalls, ends, button, reloads):
        try:
            part(sid)
        except Exception as e:  # one part's failure leaves the others to run
            need(False, f"{part.__name__}: {type(e).__name__}: {str(e)[:200]}")
            traceback.print_exc()
    call("DELETE", f"/session/{sid}")
finally:
    gd.terminate(); bench.terminate()
(OUT / "link_results.json").write_text(json.dumps({"checks": res, "fails": fails}, indent=1), encoding="utf-8")
print(json.dumps({"checks": len(res), "fails": fails}, indent=1))
sys.exit(1 if fails else 0)
