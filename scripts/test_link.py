"""Live-link test: the bench, the page in headless Firefox and the agent's MCP
server, end to end. The page shares the Snow Course take; the agent (sg mcp, over stdio) halves
the courses' level; the page hears it (its score's velocities halve); the agent is refused a
take's sources; stop_all stops the page's playing; the agent's undo brings the level back; the
bench refuses a post without its header or from another origin. Exits 1 on any failed check.
  python3 -I scripts/test_link.py <outdir> <path to the sg binary>"""
import json, subprocess, sys, time, urllib.request
from pathlib import Path

OUT = Path(sys.argv[1]); OUT.mkdir(parents=True, exist_ok=True)
SG = sys.argv[2]
ROOT = Path(__file__).resolve().parent.parent
PORT, GD = 8793, 4446
fails, res = [], {}
bench = subprocess.Popen([sys.executable, "-I", str(ROOT / "scripts/bench.py"), "--dir", str(ROOT / "web"), "--port", str(PORT), "--bind", "127.0.0.1"],
                         stdout=open(OUT / "bench.log", "w"), stderr=subprocess.STDOUT)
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
    # Values hidden in the page: the agent is off. Every command, every edit and junk get one refusal.
    cmds = [c["id"] for c in json.loads(m.tool("commands")[1])["commands"]]
    good = {"plan.get": {"name": "take_plan"}, "take.log": {"take": "take_plan"}, "score.build": {"plan": "take_plan"},
            "score.describe": {"plan": "take_plan", "bar": 3}}
    opened = {c: m.tool("run", {"command": c, "params": p}) for c, p in good.items()}
    need(all(not e for e, _ in opened.values()), "reads work while values are shown")
    js(sid, "document.getElementById('hide').click()")

    def hidden(want, limit=10):
        t = time.time()
        while time.time() - t < limit:
            if json.loads(urllib.request.urlopen(f"http://127.0.0.1:{PORT}/link/state", timeout=2).read())["hidden"] is want:
                return True
            time.sleep(0.1)
        return False
    need(hidden(True), "the page tells the bench that values are hidden")
    REFUSAL = "values are hidden in the page: the agent is off until they are shown again"
    replies = {f"run {c}": m.tool("run", {"command": c, "params": good.get(c, {})}) for c in cmds if c not in ("commands", "take.op", "take.undo")}
    replies["take_op"] = m.tool("take_op", {"take": "take_plan", "rev": 3, "ops": [{"op": "replace", "path": "/tracks/@courses/strip/mute", "value": False}]})
    replies["take_op, junk"] = m.tool("take_op", {"take": "x"})
    replies["take_undo"] = m.tool("take_undo", {"take": "take_plan", "rev": 3})
    replies["no tool"] = m.tool("nothing", {})
    replies["run session.disclosure"] = m.tool("run", {"command": "session.disclosure", "params": {"mode": "open"}})
    for k, (err, txt) in replies.items():
        need(err and txt == REFUSAL, f"values hidden: {k} gets the one refusal ({txt[:80]})")
    need(len(replies) >= 16, f"the walk reached every command ({len(replies)})")
    need(not m.tool("commands")[0] and not m.tool("stop_all")[0], "values hidden: commands and stop_all still work")
    need(post("/link/append", {"kind": "op", "by": "agent", "take": "take_plan", "rev": 3, "ops": []}, {"Content-Type": "application/json", "X-SG-Link": "1"}) == 400, "values hidden: the bench takes no agent edit")
    need(post("/link/hidden", {"hidden": "no"}, {"Content-Type": "application/json", "X-SG-Link": "1"}) == 400, "hidden is true or false")
    m2 = Mcp()
    err, txt = m2.tool("run", {"command": "plan.get", "params": good["plan.get"]})
    need(err and txt == REFUSAL, "an agent that joins while values are hidden is off")
    m2.p.stdin.close(); m2.p.wait(timeout=10)
    js(sid, "document.getElementById('hide').click()")
    need(hidden(False), "the page tells the bench that values are shown")
    need({c: m.tool("run", {"command": c, "params": p}) for c, p in good.items()} == opened, "shown again: the replies are what they were")
    # A bench that hides values while a reply is being made: the reply is not sent. One that does not
    # say whether they are hidden is refused.
    import http.server
    import threading

    class Fake(http.server.BaseHTTPRequestHandler):
        says, n = {}, 0

        def do_GET(self):
            at = self.path.split("?")[0]
            base = json.loads(urllib.request.urlopen(f"http://127.0.0.1:{PORT}/link/state", timeout=5).read())["base"]
            Fake.n += at == "/link/log"
            b = json.dumps({"epoch": 1, "base": base, "entries": [], **Fake.says(Fake.n)}).encode()
            self.send_response(200); self.send_header("Content-Length", str(len(b))); self.end_headers(); self.wfile.write(b)

        def log_message(self, *a):
            pass
    fake = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Fake)
    threading.Thread(target=fake.serve_forever, daemon=True).start()
    # Pulls: one at the start, then one before and one after each call.
    Fake.says = lambda n: {"hidden": n == 3}
    m3 = Mcp(fake.server_port)
    err, txt = m3.tool("run", {"command": "plan.get", "params": good["plan.get"]})
    need(err and txt == REFUSAL and Fake.n == 3, f"hidden while the reply was made: it is not sent ({txt[:60]})")
    m3.p.stdin.close(); m3.p.wait(timeout=10)
    Fake.says = lambda n: {}
    m4 = Mcp(fake.server_port)
    need(m4.p.wait(timeout=10) != 0, "a bench that does not say whether values are hidden is refused")
    need(post("/link/base", {"take": "t", "plan": {}, "hidden": True}, {"Content-Type": "application/json", "X-SG-Link": "1"}) == 200 and hidden(True, 1), "the bench keeps a base's hidden")
    need(post("/link/base", {"take": "u", "plan": {}}, {"Content-Type": "application/json", "X-SG-Link": "1"}) == 400 and hidden(True, 1), "a base that does not say whether values are hidden is refused, and changes nothing")
    need(wait(sid, "window.__sg.link().shared === null"), "the page leaves when another take is shared")
    js(sid, "window.__sg.share()"); wait(sid, "window.__sg.link().shared !== null")
    need(hidden(False), "a share made with values shown says so")
    # Shared while hidden, the agent is off from the start; and the studio's own setting reaches the bench.
    js(sid, "document.getElementById('hide').click()"); hidden(True)
    js(sid, "window.__sg.share()"); wait(sid, "window.__sg.link().shared === null")
    js(sid, "window.__sg.share()"); wait(sid, "window.__sg.link().shared !== null")
    need(hidden(True), "a share made with values hidden says so")
    post("/link/hidden", {"hidden": False}, {"Content-Type": "application/json", "X-SG-Link": "1"})
    call("POST", f"/session/{sid}/url", {"url": f"http://127.0.0.1:{PORT}/studio.html"})
    need(wait(sid, "window.__studio && window.__studio.ready === true", 120), "studio ready")
    js(sid, "document.getElementById('hide').click()")
    need(hidden(True), "the studio tells the bench that values are hidden")
    js(sid, "document.getElementById('hide').click()")
    need(hidden(False), "the studio tells the bench that values are shown")
    # A server with no bench: the page says nothing of one.
    call("POST", f"/session/{sid}/url", {"url": f"http://127.0.0.1:{PORT}/studio.html"})
    need(wait(sid, "window.__studio && window.__studio.ready === true", 120), "studio ready, no bench")
    js(sid, "window.realFetch = window.fetch; window.fetch = (u, ...a) => String(u).startsWith('link/') ? Promise.resolve(new Response('<p>none', {status: 404})) : window.realFetch(u, ...a); document.getElementById('hide').click()"); time.sleep(1)
    need(not js(sid, "return document.body.textContent.includes('The bench did not answer')"), "no bench: no word of one")
    js(sid, "window.fetch = window.realFetch; document.getElementById('hide').click()"); time.sleep(0.5)
    js(sid, "document.getElementById('hide').click()")
    need(hidden(True), "a bench started later is told that values are hidden")
    js(sid, "document.getElementById('hide').click()"); hidden(False)
    # The bench is away when the page first asks: the page says so, and asks again.
    for how in ("Promise.reject(new TypeError('down'))", "Promise.resolve(new Response('busy', {status: 503}))", "Promise.resolve(new Response('{}', {status: 503}))"):
        call("POST", f"/session/{sid}/url", {"url": f"http://127.0.0.1:{PORT}/studio.html"})
        need(wait(sid, "window.__studio && window.__studio.ready === true", 120), "studio ready again")
        js(sid, f"window.realFetch = window.fetch; window.fetch = (u, ...a) => String(u).startsWith('link/') ? {how} : window.realFetch(u, ...a); document.getElementById('hide').click()")
        need(wait(sid, "document.body.textContent.includes('The bench did not answer')", 10), f"away ({how[8:15]}): the page says the bench did not hear")
        js(sid, "window.fetch = window.realFetch; document.getElementById('hide').click()"); time.sleep(0.5)
        js(sid, "document.getElementById('hide').click()")
        need(hidden(True), f"away ({how[8:15]}), then back: the bench is told that values are hidden")
        js(sid, "document.getElementById('hide').click()"); hidden(False)
    m.p.stdin.close(); m.p.wait(timeout=10)
    call("DELETE", f"/session/{sid}")
finally:
    gd.terminate(); bench.terminate()
(OUT / "link_results.json").write_text(json.dumps({"checks": res, "fails": fails}, indent=1), encoding="utf-8")
print(json.dumps({"checks": len(res), "fails": fails}, indent=1))
sys.exit(1 if fails else 0)
