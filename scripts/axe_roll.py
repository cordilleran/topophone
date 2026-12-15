"""The accessibility check on an exported roll: axe-core (WCAG 2.2 A and AA) on the roll file, light and
dark, in Chromium (muted) and Firefox (volume 0). Exits 1 on any violation.
  uv run --no-project --with playwright --with axe-playwright-python python scripts/axe_roll.py <roll.html> <out.json>
The test browser context bypasses the page's CSP, because axe injects its script."""
import json, os, sys
from pathlib import Path
from playwright.sync_api import sync_playwright
from axe_playwright_python.sync_playwright import Axe

EXE = {"chromium": os.environ.get("PLAYWRIGHT_CHROMIUM"), "firefox": os.environ.get("PLAYWRIGHT_FIREFOX")}
roll, outp = Path(sys.argv[1]).resolve(), sys.argv[2]
TAGS = ["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"]
axe, out, bad = Axe(), {}, 0
with sync_playwright() as p:
    for name in ("chromium", "firefox"):
        opts = {"executable_path": EXE[name]} if EXE[name] else {}
        opts.update({"args": ["--mute-audio"]} if name == "chromium" else {"firefox_user_prefs": {"media.volume_scale": "0.0"}})
        br = getattr(p, name).launch(**opts)
        for scheme in ("light", "dark"):
            pg = br.new_context(bypass_csp=True, color_scheme=scheme, viewport={"width": 1100, "height": 900}).new_page()
            pg.goto(roll.as_uri()); pg.wait_for_function("window.__roll", timeout=30000); pg.wait_for_timeout(500)
            pg.evaluate("document.getElementById('voicestable').open = true")
            r = axe.run(pg, options={"runOnly": {"type": "tag", "values": TAGS}})
            v = [{"id": x["id"], "impact": x["impact"], "nodes": [n["target"] for n in x["nodes"][:3]]} for x in r.response["violations"]]
            out[f"{name}-{scheme}"] = v; bad += len(v)
        br.close()
Path(outp).write_text(json.dumps(out, indent=1), encoding="utf-8")
print(f"axe on the roll: {len(out)} runs, {sum(1 for v in out.values() if not v)} with no violation")
for k, v in out.items():
    for x in v:
        print(k, x)
sys.exit(1 if bad else 0)
