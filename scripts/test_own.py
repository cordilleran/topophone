"""Headless Firefox run of the own-data checks (scripts/test_own.js) in the studio: opened source
files become a private pack with a blank take, and their ids, licences and drafts stay apart from
the starter packs'. Every value is invented.
  python3 -I scripts/test_own.py <outdir> [--web <dir>] [--files <source files>...]
With --files, it opens those files instead (as the data utility's packs are checked): each must
open with a blank take, every field ready, its unit, and a made field's making in words.
Exits 1 on any failed check. Stdlib only."""
import argparse, json, socket, subprocess, sys, time, urllib.request
from pathlib import Path

ap = argparse.ArgumentParser()
ap.add_argument("outdir", type=Path); ap.add_argument("--web", type=Path, default=Path(__file__).resolve().parent.parent / "web")
ap.add_argument("--files", type=Path, nargs="+")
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


# Opens given files through the page's own path and reports what a person would see.
OPEN_FILES = """const done = arguments[arguments.length - 1], files = arguments[0];
(async () => { const S = window.__studio, failures = []; let checks = 0;
  const need = (ok, what) => { checks++; if (!ok) failures.push(what); };
  // The page opens its first starter take as it loads: wait for it, so the opened files replace it.
  for (let i = 0; i < 100; i++) { try { if (S.state().take && S.plan()) break; } catch (_) { /* still loading */ } await new Promise((r) => setTimeout(r, 200)); }
  await new Promise((r) => setTimeout(r, 500));
  const opened = await S.openOwn(files);
  need(opened, `opened: ${S.log()[0]}`);
  if (!opened) return done({ checks, failures, log: S.log().slice(0, 3) });
  const st = S.state(), fields = S.fields();
  need(st.take === "blank" && st.notes === 0, `a blank take: ${JSON.stringify(st)}`);
  need(fields.length > 0, "fields ready");
  const seen = fields.filter((f) => !/_n$/.test(f)).map((f) => ({ field: f, units: S.units(f), way: S.way(f), making: S.making(f) }));
  done({ checks, failures, log: S.log()[0], steps: S.stepsText(), fields: seen });
})().catch((e) => done({ checks: 0, failures: [`threw: ${e.message} ${e.stack}`] }));"""
out = {"checks": 0, "failures": ["did not run"]}
try:
    for _ in range(100):
        try:
            urllib.request.urlopen(f"http://127.0.0.1:{GD}/status", timeout=2); urllib.request.urlopen(f"http://127.0.0.1:{PORT}/studio.html", timeout=2)
            break
        except OSError:
            time.sleep(0.2)
    sid = call("POST", "/session", {"capabilities": {"alwaysMatch": {"browserName": "firefox", "moz:firefoxOptions": {"args": ["-headless"], "prefs": {"media.volume_scale": "0.0"}}}}})["sessionId"]
    call("POST", f"/session/{sid}/timeouts", {"script": 300000})
    call("POST", f"/session/{sid}/url", {"url": f"http://127.0.0.1:{PORT}/studio.html"})
    for _ in range(300):
        if call("POST", f"/session/{sid}/execute/sync", {"script": "return !!(window.__studio && window.__studio.ready)", "args": []}):
            break
        time.sleep(0.2)
    else:
        raise SystemExit("the studio did not get ready")
    call("POST", f"/session/{sid}/execute/sync", {"script": "localStorage.clear(); return true", "args": []})
    if A.files:
        # Opening a file asks once whether to keep it in this browser (a confirm dialog, which
        # WebDriver dismisses by aborting the script): answer it first, as test_own.js does.
        call("POST", f"/session/{sid}/execute/sync", {"script": "localStorage.setItem('sg.studio.keep', 'no'); return true", "args": []})
        files = [{"name": f.name, "text": f.read_text(encoding="utf-8")} for f in A.files]
        out = call("POST", f"/session/{sid}/execute/async", {"script": OPEN_FILES, "args": [files]})
    else:
        out = call("POST", f"/session/{sid}/execute/async", {"script": (Path(__file__).parent / "test_own.js").read_text(encoding="utf-8"), "args": []})
        # Slice 8: a reload keeps the pack, read again from the browser's copy, which the page names.
        if out.get("keptId"):
            call("POST", f"/session/{sid}/url", {"url": f"http://127.0.0.1:{PORT}/studio.html"})
            for _ in range(300):
                if call("POST", f"/session/{sid}/execute/sync", {"script": "return !!(window.__studio && window.__studio.ready)", "args": []}):
                    break
                time.sleep(0.2)
            r = call("POST", f"/session/{sid}/execute/async", {"script": """const done = arguments[1], id = arguments[0], S = window.__studio;
(async () => { const o = S.entryOptions().find(([v]) => v === id); if (!o) return done({ ok: false, why: "not in the menu" });
  const sel = document.querySelector("#entry"); sel.value = id; sel.dispatchEvent(new Event("change"));
  for (let i = 0; i < 100 && S.state().entry !== id; i++) await new Promise((r) => setTimeout(r, 100));
  await new Promise((r) => setTimeout(r, 300));
  done({ ok: S.state().entry === id && S.score().notes.length > 0 && /in this browser/.test(o[1]) && /real copy/.test(S.keptWords()), why: `${o[1]} · ${S.state().entry} · ${S.keptWords()}` }); })();""", "args": [out["keptId"]]})
            out["checks"] += 1
            if not r["ok"]:
                out["failures"].append(f"a reload keeps the pack: {r['why']}")
    call("DELETE", f"/session/{sid}")
finally:
    gd.terminate(); srv.terminate()
print(json.dumps(out, indent=1))
sys.exit(1 if out["failures"] or not out["checks"] else 0)
