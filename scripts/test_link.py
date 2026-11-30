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
    def __init__(self):
        self.p = subprocess.Popen([SG, "mcp", str(ROOT / "data/batches/link_snow.json"), "--bench", f"http://127.0.0.1:{PORT}"],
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
    caps = {"capabilities": {"alwaysMatch": {"browserName": "firefox", "moz:firefoxOptions": {"args": ["-headless"], "prefs": {"media.autoplay.default": 0}}}}}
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
    m.p.stdin.close(); m.p.wait(timeout=10)
    call("DELETE", f"/session/{sid}")
finally:
    gd.terminate(); bench.terminate()
(OUT / "link_results.json").write_text(json.dumps({"checks": res, "fails": fails}, indent=1))
print(json.dumps({"checks": len(res), "fails": fails}, indent=1))
sys.exit(1 if fails else 0)
