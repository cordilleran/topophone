"""The accessibility check: axe-core (WCAG 2.2 A and AA rules) on the studio, for each pack and for
each UI state (dock sections, bottom panes, the Guide, each tab), in Chromium and
Firefox. Exits 1 on any violation. Run before a release, after scripts/build_web.sh:
  uv run --no-project --with playwright --with axe-playwright-python python scripts/axe_studio.py web out/axe.json
The test browser context bypasses the page's CSP, because axe injects its script."""
import sys, json, functools, http.server, threading, os
from pathlib import Path
from playwright.sync_api import sync_playwright
from axe_playwright_python.sync_playwright import Axe
# Browser executables: PLAYWRIGHT_CHROMIUM and PLAYWRIGHT_FIREFOX, or Playwright's own install.
EXE = {"chromium": os.environ.get("PLAYWRIGHT_CHROMIUM"), "firefox": os.environ.get("PLAYWRIGHT_FIREFOX")}
web, outp = sys.argv[1], sys.argv[2]
class Quiet(http.server.SimpleHTTPRequestHandler):
    def log_message(self, *a): pass
srv = http.server.ThreadingHTTPServer(("127.0.0.1", 0), functools.partial(Quiet, directory=web))
threading.Thread(target=srv.serve_forever, daemon=True).start(); base = f"http://127.0.0.1:{srv.server_address[1]}/"
PACKS = ["granby", "snow", "okanagan", "superior", "godbout", "models", "granby-snow", "saltspring"]
S = "window.__studio"
STATES = [("default", ""), ("dock-sound", "document.getElementById('dt-sound').click()"), ("dock-harmony", "document.getElementById('dt-harmony').click()"),
          ("pane-drums", f"{S}.state && document.dispatchEvent(new KeyboardEvent('keydown', {{key: '5', bubbles: true}}))"),
          ("pane-drones", "document.dispatchEvent(new KeyboardEvent('keydown', {key: '6', bubbles: true}))"),
          ("measure", "[...document.querySelectorAll('button')].find((b) => b.getAttribute('aria-label') === 'More steps a measure').click()"),
          ("guide", "document.getElementById('guidebtn').click()"),
          ("tab-map", "document.getElementById('tab-map').click()"), ("tab-sources", "document.getElementById('tab-sources')?.click()"),
          ("tab-composer", "document.getElementById('tab-composer')?.click()"),
          ("keys", "document.getElementById('keysbtn').click()"),
          # The Inspector with one track's details open; EDA's Table; the Edits panel after two edits.
          ("tab-inspector", "document.getElementById('tab-inspector').click(); for (let n = document.querySelector('#panel-inspector tr[data-path^=\"/tracks/@\"]'); n; n = n.parentElement) if (n.tagName === 'DETAILS') n.open = true"),
          ("eda-table", f"(() => {{ for (const t of {S}.state().tracks) {{ {S}.selectTrack(t); const b = document.getElementById('edatable'); if (b) return b.click(); }} throw new Error('no EDA Table'); }})()"),
          ("edits", f"(() => {{ const t = {S}.state().tracks[0]; {S}.setLevel(t, 0.7); {S}.setLevel(t, 0.8); document.getElementById('editsbtn').click(); }})()"),
          # The Figure card, on the first track that has one: a strum, then a drawn ostinato.
          *[(f"figure-{k.lower()}", f"(() => {{ for (const t of {S}.state().tracks) {{ {S}.selectTrack(t); const c = document.querySelector('#sound .figure'); if (!c) continue; const g = c.querySelector('[role=radiogroup]'); [...g.children].find((b) => b.textContent.includes('{k}')).click(); document.querySelector('#sound .figure .foldbtn[aria-expanded=false]')?.click(); return; }} throw new Error('no Figure card'); }})()") for k in ("Strum", "Ostinato")],
          # The import pane, open on an invented table with its questions showing.
          ("import", f"(async () => {{ const I = {S}.imp(); I.show(); await I.add('invented.csv', 'date;level;rain\\n03/04/2020;1,500;T\\n05/06/2020;2,250;1\\n07/08/2020;3,000;T\\n'); }})()")]
TAGS = ["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"]
axe = Axe(); out = {}
with sync_playwright() as p:
    for name in ("chromium", "firefox"):
        br = getattr(p, name).launch(**({"executable_path": EXE[name]} if EXE[name] else {}),   # muted: checks never play aloud
                                     **({"args": ["--mute-audio"]} if name == "chromium" else {"firefox_user_prefs": {"media.volume_scale": "0.0"}}))
        for pk in PACKS:
            for st, act in STATES:
                if pk != "granby" and st != "default": continue
                if name == "firefox" and pk != "granby": continue
                pg = br.new_context(bypass_csp=True, viewport={"width": 1280, "height": 900}).new_page()
                pg.goto(f"{base}studio.html?pack={pk}"); pg.wait_for_function(f"{S} && {S}.ready", timeout=60000); pg.wait_for_timeout(800)
                if act: pg.evaluate(act); pg.wait_for_timeout(600)
                v = axe.run(pg, options={"runOnly": {"type": "tag", "values": TAGS}}).response["violations"]
                key = f"{name}/{pk}/{st}"
                out[key] = [{"id": x["id"], "impact": x["impact"], "n": len(x["nodes"]), "help": x["help"], "targets": [n["target"] for n in x["nodes"][:6]], "summary": x["nodes"][0].get("failureSummary", "")[:300]} for x in v]
                print(key, [(x["id"], x["impact"], len(x["nodes"])) for x in v], flush=True); pg.close()
        # The phone layout: each panel, and each view of Tracks.
        for st, act in [("data", "#phnav [data-ph=data]"), ("tracks", "#phnav [data-ph=tracks]"), ("eda", "#phsub [data-sub=eda]"), ("drums", "#phsub [data-sub=drums]"), ("drones", "#phsub [data-sub=drones]"),
                        ("sound", "#phnav [data-ph=sound]"), ("more", "#phnav [data-ph=more]"),
                        ("inspector", "#phnav [data-ph=more] >> #phmore [data-tab=inspector]")]:
            pg = br.new_context(bypass_csp=True, viewport={"width": 360, "height": 700}).new_page()
            pg.goto(f"{base}studio.html?pack=granby"); pg.wait_for_function(f"{S} && {S}.ready", timeout=60000); pg.wait_for_timeout(800)
            for css in act.split(" >> "): pg.evaluate(f"document.querySelector('{css}').click()")
            pg.evaluate("document.getElementById('listenbar').hidden = document.getElementById('listenold').hidden = false"); pg.wait_for_timeout(600)
            v = axe.run(pg, options={"runOnly": {"type": "tag", "values": TAGS}}).response["violations"]
            key = f"{name}/phone/{st}"
            out[key] = [{"id": x["id"], "impact": x["impact"], "n": len(x["nodes"]), "help": x["help"], "targets": [n["target"] for n in x["nodes"][:6]], "summary": x["nodes"][0].get("failureSummary", "")[:300]} for x in v]
            print(key, [(x["id"], x["impact"], len(x["nodes"])) for x in v], flush=True); pg.close()
        br.close()
srv.shutdown()
Path(outp).parent.mkdir(parents=True, exist_ok=True)
Path(outp).write_text(json.dumps(out, indent=1), encoding="utf-8")
bad = sum(len(v) for v in out.values())
print(f"axe: {len(out)} runs, {sum(1 for v in out.values() if not v)} with no violation")
sys.exit(1 if bad else 0)
