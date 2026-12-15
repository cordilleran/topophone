"""The WebDriver harness the page tests share: a page server and geckodriver on free ports, and
the calls the tests make (a session, scripts, waits, keys, screenshots, checks). Stdlib only.

    from wd import Harness
    h = Harness(web_dir, out_dir, page="studio.html")
    sid = h.session(dpr=1)
    h.js(sid, "return 1")
    ...
    h.close()
"""
import base64
import json
import socket
import subprocess
import sys
import time
import urllib.error
import urllib.request


def free_port():
    with socket.socket() as k:
        k.bind(("127.0.0.1", 0))
        return k.getsockname()[1]


class Harness:
    def __init__(self, web, out, page="studio.html", size=(1440, 1000), script_timeout=600000, server=None):
        """`server`: the command that serves `web` on a port (the port is appended); the plain
        http.server by default."""
        self.web, self.out, self.page, self.size, self.script_timeout = web, out, page, size, script_timeout
        self.port, self.gd, ws = free_port(), free_port(), free_port()
        cmd = (server or [sys.executable, "-m", "http.server", "--bind", "127.0.0.1"]) + [str(self.port)]
        self.srv = subprocess.Popen(cmd, cwd=web, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        self.gdlog = open(out / "geckodriver.log", "w", encoding="utf-8")  # closed in close()
        self.gdp = subprocess.Popen(
            ["geckodriver", "--port", str(self.gd), "--websocket-port", str(ws)],
            stdout=self.gdlog,
            stderr=subprocess.STDOUT,
        )
        self.fails, self.res = [], {}
        try:
            self.up()
        except BaseException:
            self.close()  # a failed start leaves no server or driver behind
            raise

    @property
    def base(self):
        return f"http://127.0.0.1:{self.port}"

    def call(self, method, path, body=None, timeout=300):
        req = urllib.request.Request(
            f"http://127.0.0.1:{self.gd}{path}",
            method=method,
            data=None if body is None else json.dumps(body).encode(),
            headers={"Content-Type": "application/json"},
        )
        try:
            with urllib.request.urlopen(req, timeout=timeout) as r:
                return json.loads(r.read())["value"]
        except urllib.error.HTTPError as e:
            v = json.loads(e.read() or b"{}").get("value", {})
            raise RuntimeError(f"{path}: {v.get('message')}\n{str(v.get('stacktrace'))[:600]}") from None

    def up(self, limit=20):
        t = time.time()
        while time.time() - t < limit:
            try:
                with urllib.request.urlopen(f"http://127.0.0.1:{self.gd}/status", timeout=2):
                    pass
                with urllib.request.urlopen(f"{self.base}/{self.page}", timeout=2):
                    pass
                return
            except OSError:
                time.sleep(0.2)
        raise SystemExit("geckodriver or the page server did not start")

    def session(self, dpr=1, prefs=None, size=None):
        w, h = size or self.size
        p = {"media.volume_scale": "0.0", "layout.css.devPixelsPerPx": str(dpr), "media.autoplay.default": 0}
        p.update(prefs or {})
        caps = {"capabilities": {"alwaysMatch": {"browserName": "firefox", "moz:firefoxOptions": {"args": ["-headless", f"--width={w}", f"--height={h}"], "prefs": p}}}}
        sid = self.call("POST", "/session", caps)["sessionId"]
        self.call("POST", f"/session/{sid}/timeouts", {"script": self.script_timeout})
        return sid

    def js(self, sid, script, args=None, asynch=False, timeout=300):
        return self.call("POST", f"/session/{sid}/execute/{'async' if asynch else 'sync'}", {"script": script, "args": args or []}, timeout)

    def wait(self, sid, cond, limit=90):
        t = time.time()
        while time.time() - t < limit:
            r = self.js(sid, f"return {cond}")
            if r:
                return r
            time.sleep(0.2)
        return None

    def keys(self, sid, k):
        acts = sum(([{"type": "keyDown", "value": c}, {"type": "keyUp", "value": c}] for c in k), [])
        self.call("POST", f"/session/{sid}/actions", {"actions": [{"type": "key", "id": "kb", "actions": acts}]})

    def chord(self, sid, mod, k):
        # A held modifier: down, the key, up, then up the modifier (keys() releases each at once).
        acts = [{"type": "keyDown", "value": mod}, {"type": "keyDown", "value": k}, {"type": "keyUp", "value": k}, {"type": "keyUp", "value": mod}]
        self.call("POST", f"/session/{sid}/actions", {"actions": [{"type": "key", "id": "kb", "actions": acts}]})
        self.call("DELETE", f"/session/{sid}/actions")

    def blur(self, sid):
        self.js(sid, "document.activeElement && document.activeElement.blur(); document.body.focus();")

    def shot(self, sid, name):
        (self.out / f"{name}.png").write_bytes(base64.b64decode(self.call("GET", f"/session/{sid}/screenshot")))

    def need(self, ok, what):
        if not ok:
            self.fails.append(what)
        return ok

    def close(self):
        for p in (self.gdp, self.srv):
            p.terminate()
        for p in (self.gdp, self.srv):
            try:
                p.wait(5)
            except subprocess.TimeoutExpired:
                p.kill()
        self.gdlog.close()
