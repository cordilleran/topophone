"""Headless Firefox run of the sound checks (scripts/test_sound.js): every voice's level, pan,
pitch, brightness and attack, the drums, the drone, the ceiling, and the scheduler against a clock
the test moves. It reads what the engine renders, so it needs no ear and no audio device.
  python3 -I scripts/test_sound.py <outdir> [--web <dir>]
Exits 1 on any failed check. Stdlib only."""
import argparse, json, socket, subprocess, sys, time, urllib.request
from pathlib import Path

ap = argparse.ArgumentParser()
ap.add_argument("outdir", type=Path); ap.add_argument("--web", type=Path, default=Path(__file__).resolve().parent.parent / "web")
A = ap.parse_args(); A.outdir.mkdir(parents=True, exist_ok=True)


def free_port():
    with socket.socket() as k:
        k.bind(("127.0.0.1", 0))
        return k.getsockname()[1]


PORT, GD, WS = free_port(), free_port(), free_port()
srv = subprocess.Popen([sys.executable, "-m", "http.server", str(PORT), "--bind", "127.0.0.1"], cwd=A.web, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
gd = subprocess.Popen(["geckodriver", "--port", str(GD), "--websocket-port", str(WS)], stdout=open(A.outdir / "geckodriver.log", "w"), stderr=subprocess.STDOUT)


def call(method, path, body=None):
    r = urllib.request.Request(f"http://127.0.0.1:{GD}{path}", json.dumps(body or {}).encode() if method == "POST" else None, {"Content-Type": "application/json"}, method=method)
    return json.loads(urllib.request.urlopen(r, timeout=400).read())["value"]


try:
    for _ in range(100):
        try:
            urllib.request.urlopen(f"http://127.0.0.1:{GD}/status", timeout=2); urllib.request.urlopen(f"http://127.0.0.1:{PORT}/index.html", timeout=2)
            break
        except OSError:
            time.sleep(0.2)
    sid = call("POST", "/session", {"capabilities": {"alwaysMatch": {"browserName": "firefox", "moz:firefoxOptions": {"args": ["-headless"], "prefs": {"media.volume_scale": "0.0"}}}}})["sessionId"]
    call("POST", f"/session/{sid}/timeouts", {"script": 300000})
    call("POST", f"/session/{sid}/url", {"url": f"http://127.0.0.1:{PORT}/index.html"})
    out = call("POST", f"/session/{sid}/execute/async", {"script": (Path(__file__).parent / "test_sound.js").read_text(encoding="utf-8"), "args": []})
    call("DELETE", f"/session/{sid}")
finally:
    gd.terminate(); srv.terminate()
print(json.dumps(out, indent=1))
sys.exit(1 if out["failures"] or not out["checks"] else 0)
