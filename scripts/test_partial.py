"""Headless Firefox: the studio on a checkout whose starter data is missing or partly built, and a pack of up
to 16 files. The page is served with some data files refused (404), as a checkout whose built data is older
than its catalogue serves them:
  1. the first starter pack's files refused: the page passes it over in words and opens another;
  2. every starter pack's files refused: the page is still ready, says so, and Open your data opens 16
     invented files on a blank take; 17 are refused in words, and so are 16 files of over 20 million values
     in all.
  python3 -I scripts/test_partial.py <outdir> [--web <dir>]
Exits 1 on any failed check. Stdlib only. Every value is invented."""
import argparse, http.server, json, socket, subprocess, sys, threading, time, urllib.request
from pathlib import Path

ap = argparse.ArgumentParser()
ap.add_argument("outdir", type=Path); ap.add_argument("--web", type=Path, default=Path(__file__).resolve().parent.parent / "web")
A = ap.parse_args(); A.outdir.mkdir(parents=True, exist_ok=True)
REFUSE: set = set()


def free_port():
    with socket.socket() as k:
        k.bind(("127.0.0.1", 0))
        return k.getsockname()[1]


class H(http.server.SimpleHTTPRequestHandler):
    def __init__(self, *a, **k):
        super().__init__(*a, directory=str(A.web), **k)

    def do_GET(self):
        if self.path.split("?")[0].lstrip("/") in REFUSE:
            return self.send_error(404)
        return super().do_GET()

    def end_headers(self):
        self.send_header("Cache-Control", "no-store")  # a refused file is not read from the last load's cache
        super().end_headers()

    def log_message(self, *a):
        pass


cat = json.loads((A.web / "data/catalogue.json").read_text(encoding="utf-8"))
packs = [e for e in cat["entries"] if any(p.get("kind") == "take/1" for p in e.get("plans", []))]
light = [e for e in packs if not any((s or {}).get("format") == "netcdf" for s in [e.get("source"), *e.get("also", [])])]
files_of = lambda e: {s["url"] for s in [e.get("source"), *e.get("also", [])] if s and s.get("url")}
PORT, GD, WS = free_port(), free_port(), free_port()
srv = http.server.ThreadingHTTPServer(("127.0.0.1", PORT), H)
threading.Thread(target=srv.serve_forever, daemon=True).start()
gd = subprocess.Popen(["geckodriver", "--port", str(GD), "--websocket-port", str(WS)], stdout=open(A.outdir / "geckodriver.log", "w"), stderr=subprocess.STDOUT)


def call(method, path, body=None):
    r = urllib.request.Request(f"http://127.0.0.1:{GD}{path}", json.dumps(body or {}).encode() if method == "POST" else None, {"Content-Type": "application/json"}, method=method)
    return json.loads(urllib.request.urlopen(r, timeout=400).read())["value"]


def load(sid):
    call("POST", f"/session/{sid}/url", {"url": f"http://127.0.0.1:{PORT}/studio.html"})
    for _ in range(300):
        if call("POST", f"/session/{sid}/execute/sync", {"script": "return !!(window.__studio && window.__studio.ready)", "args": []}):
            return True
        time.sleep(0.2)
    return False


OPEN_MANY = """const done = arguments[arguments.length - 1], [n, len] = arguments;
(async () => { const S = window.__studio;
  localStorage.setItem('sg.studio.keep', 'no');
  const file = (k) => { const t = Array.from({ length: len }, (_, i) => i), v = t.map((i) => (i * 7 + k) % 11);
    return { name: `invented_${k}.json`, text: JSON.stringify({ schema: "sg-source-json/2", descriptor: { id: `invented_${k}`, kind: "sg-source-json", dims: { site: 1, time: len },
      variables: { time: { dims: ["time"], dtype: "f64", units: "days since 2001-01-01", attributes: { calendar: "standard" } },
                   rain: { dims: ["site", "time"], dtype: "f64", units: "mm", attributes: { long_name: "invented rain", statistic: "sum" } } },
      site_dim: "site", sites: [{ id: "a", name: "Site A", lat: 49.1, lon: -118.2 }] }, arrays: { time: t, rain: v } }) }; };
  const ok = await S.openOwn(Array.from({ length: n }, (_, k) => file(k)));
  let st = null; try { st = S.state(); } catch (_) { /* nothing open */ }
  done({ ok, log: S.log()[0], entry: st?.entry || null, take: st?.take || null });
})().catch((e) => done({ ok: false, log: `threw: ${e.message}` }));"""
out = {"checks": 0, "failures": []}


def need(ok, what):
    out["checks"] += 1
    if not ok:
        out["failures"].append(what)


sid = None
try:
    for _ in range(100):
        try:
            urllib.request.urlopen(f"http://127.0.0.1:{GD}/status", timeout=2); break
        except OSError:
            time.sleep(0.2)
    sid = call("POST", "/session", {"capabilities": {"alwaysMatch": {"browserName": "firefox", "moz:firefoxOptions": {"args": ["-headless"], "prefs": {"media.volume_scale": "0.0"}}}}})["sessionId"]
    call("POST", f"/session/{sid}/timeouts", {"script": 300000})
    js = lambda s: call("POST", f"/session/{sid}/execute/sync", {"script": s, "args": []})
    # 1. The first starter pack's data refused: another opens, and the page says which was passed over.
    REFUSE |= files_of(light[0])
    need(load(sid), "1: the studio gets ready")
    st = js("return window.__studio.state().entry")
    log = js("return window.__studio.log().join(' | ')")
    need(st and st != light[0]["id"], f"1: another pack opened, not {light[0]['id']}: {st}")
    need(f"Not opened: {light[0]['title']}" in log, f"1: the page names the pack passed over: {log[:300]}")
    # 2. Every starter pack's data refused: the page is ready, and says so.
    for e in packs:
        REFUSE |= files_of(e)
    need(load(sid), "2: the studio gets ready with no starter data")
    log = js("return window.__studio.log().join(' | ')")
    need("no starter pack's data loaded" in log, f"2: the page says no starter pack loaded: {log[:300]}")
    need(js("return document.querySelector('#entry').value") == "do.open", "2: the pack menu waits on Open your data")
    r = call("POST", f"/session/{sid}/execute/async", {"script": OPEN_MANY, "args": [16, 200]})
    need(r["ok"] and (r["entry"] or "").startswith("own.") and r["take"] == "blank", f"2: 16 files open on a blank take: {r}")
    r = call("POST", f"/session/{sid}/execute/async", {"script": OPEN_MANY, "args": [17, 200]})
    need(not r["ok"] and "at most 16 files" in (r["log"] or ""), f"2: 17 files refused in words: {r}")
    r = call("POST", f"/session/{sid}/execute/async", {"script": OPEN_MANY, "args": [16, 700_000]})
    need(not r["ok"] and "20000000 values in all the files" in (r["log"] or ""), f"2: over 20 million values in all refused in words: {r}")
finally:
    if sid:
        try:
            call("DELETE", f"/session/{sid}")
        except OSError:
            pass  # the driver is already gone
    gd.terminate(); srv.shutdown()
print(json.dumps(out, indent=1))
sys.exit(1 if out["failures"] or not out["checks"] else 0)
