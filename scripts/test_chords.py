"""Headless Chromium run of the chord-loop checks (scripts/test_chords.js) in the studio over the
bench: C1 equal shares (terciles, quartiles, quintiles), C2 split by usual, C3 multi-site reduce
(median and mean, one edit), C5 who chose, and the four planted-fault
checks. Every value is invented. Always passes --mute-audio to Chromium.
  python3 -I scripts/test_chords.py <outdir> [--web <dir>] [--url <studio url>]
Exits 1 on any failed check. Stdlib only."""
import argparse, json, shutil, socket, subprocess, sys, time, urllib.request
from pathlib import Path

ap = argparse.ArgumentParser()
ap.add_argument("outdir", type=Path)
ap.add_argument("--web", type=Path, default=Path(__file__).resolve().parent.parent / "web")
ap.add_argument("--url", default=None, help="already-running bench studio.html URL (otherwise starts bench.py)")
A = ap.parse_args()
A.outdir.mkdir(parents=True, exist_ok=True)


def free_port():
    with socket.socket() as k:
        k.bind(("127.0.0.1", 0))
        return k.getsockname()[1]


ROOT = Path(__file__).resolve().parent.parent
srv = None
url = A.url
if not url:
    PORT = free_port()
    srv = subprocess.Popen(
        [sys.executable, "-I", str(ROOT / "scripts/bench.py"), "--dir", str(A.web), "--port", str(PORT), "--bind", "127.0.0.1"],
        stdout=open(A.outdir / "bench.log", "w"),
        stderr=subprocess.STDOUT,
    )
    url = f"http://127.0.0.1:{PORT}/studio.html"

CD = free_port()
cd = None


def call(method, path, body=None):
    data = json.dumps(body or {}).encode() if method == "POST" else None
    r = urllib.request.Request(
        f"http://127.0.0.1:{CD}{path}",
        data,
        {"Content-Type": "application/json"} if data is not None else {},
        method=method,
    )
    return json.loads(urllib.request.urlopen(r, timeout=400).read())["value"]


out = {"checks": 0, "failures": ["did not run"]}
sid = None
try:
    cd = subprocess.Popen(
        ["chromedriver", f"--port={CD}"],
        stdout=open(A.outdir / "chromedriver.log", "w"),
        stderr=subprocess.STDOUT,
    )
    for _ in range(100):
        try:
            urllib.request.urlopen(f"http://127.0.0.1:{CD}/status", timeout=2)
            urllib.request.urlopen(url, timeout=2)
            break
        except OSError:
            time.sleep(0.2)
    # Named when it is on the path; else chromedriver finds its own browser.
    chrome_bin = shutil.which("chromium-browser") or shutil.which("chromium")
    caps = {
        "capabilities": {
            "alwaysMatch": {
                "browserName": "chrome",
                "goog:chromeOptions": {
                    **({"binary": chrome_bin} if chrome_bin else {}),
                    "args": ["--headless=new", "--mute-audio", "--disable-gpu"],
                },
            }
        }
    }
    sid = call("POST", "/session", caps)["sessionId"]
    call("POST", f"/session/{sid}/timeouts", {"script": 300000})
    call("POST", f"/session/{sid}/url", {"url": url})
    for _ in range(300):
        if call("POST", f"/session/{sid}/execute/sync", {"script": "return !!(window.__studio && window.__studio.ready)", "args": []}):
            break
        time.sleep(0.2)
    else:
        raise SystemExit("the studio did not get ready")
    call("POST", f"/session/{sid}/execute/sync", {"script": "localStorage.clear(); return true", "args": []})
    script = (Path(__file__).parent / "test_chords.js").read_text(encoding="utf-8")
    out = call("POST", f"/session/{sid}/execute/async", {"script": script, "args": []})
finally:
    if sid:
        try:
            call("DELETE", f"/session/{sid}")
        except Exception:
            pass
    if cd:
        cd.terminate()
    if srv:
        srv.terminate()

print(json.dumps(out, indent=1))
sys.exit(1 if out["failures"] or not out["checks"] else 0)
