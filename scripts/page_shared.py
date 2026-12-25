"""What the page tests of more than one script share: test_replay.py's edit families and its
invented 48-year source (both used by test_edits_panel.py too), a tap on the engine's calls, and
opening the studio on a pack or a take. Run as a script with a port, it is those tests' page server:
the current directory, and page_tap.js beside it as /__tap.js. Not a test. Stdlib only."""
import functools
import http.server
import importlib.util
import json
import sys
from pathlib import Path

_spec = importlib.util.spec_from_file_location("wd", Path(__file__).with_name("wd.py"))
wd = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(wd)

S = "window.__studio"

# Each family drives the page's own controls (a dock chip, a button, a hook that calls the same
# handler) and returns a short note. Whether it made an edit is read from the take's rev, not
# trusted from the note. `c` holds what earlier families found (a series track, a layer, a field).
FAMILIES = r"""
const S = window.__studio, sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const tracks = () => S.plan().tracks, who = (id) => { const t = S.track(id); return t.name || t.id; };
const clickText = (sel, text) => { const b = [...document.querySelectorAll(sel)].find((x) => x.textContent === text && !x.disabled); if (!b) return false; b.click(); return true; };
const chips = (group) => { const g = [...document.querySelectorAll("[aria-label]")].find((x) => x.getAttribute("aria-label") === group); return g ? [...g.querySelectorAll("button")].filter((b) => !b.disabled).map((b) => (b.querySelector(".cap") || b).textContent) : []; };
window.__fam = {
  level: async (c) => S.setLevel(c.t0, 0.7),
  voice: async (c) => { S.selectTrack(c.ser); S.dock("sound"); await sleep(200); return S.pick(`${who(c.ser)} voice family`, "Struck") || S.pick(`${who(c.ser)} voice family`, "Held"); },
  field: async (c) => { S.selectTrack(c.ser); S.dock("sound"); await sleep(200); const f = chips(`${who(c.ser)} fade from`).find((x) => !["Drawn", "Off", "None"].includes(x)); return f ? S.pick(`${who(c.ser)} fade from`, f) : "no field chip"; },
  transform: async (c) => { if (!c.layer) return "no layer"; S.select(c.layer); return S.preset("Rank"); },
  add_layer: async (c) => { const used = new Set((S.plan().layers || []).map((l) => l.id)); const f = S.fields().find((x) => !used.has(x) && !/_n$|_flag$/.test(x)); return f ? S.add(f, "notes") : "no free field"; },
  duplicate: async (c) => { if (!c.layer) return "no layer"; const n = (S.plan().layers || []).length; S.duplicate(c.layer); const L = S.plan().layers || []; c.dup = L.length > n ? L[L.length - 1].id : null; return !!c.dup; },
  remove: async (c) => (c.dup ? S.removeLayer(c.dup) : "nothing duplicated"),
  move_track: async (c) => { const t = tracks(); return t.length > 1 ? S.move(t[t.length - 1].id, -1) : "one track"; },
  key: async (c) => S.harmony((S.plan().harmony.root_midi || 50) + 2, null),
  split_chord: async (c) => { S.loop(true); S.dock("harmony"); await sleep(200); return clickText('[aria-label="Progression starters"] button', "Split at the loop") || clickText('[aria-label="Progression starters"] button', "I IV V I"); },
  chord_loop: async (c) => { S.dock("harmony"); await sleep(200); if (!clickText("#harmony button", "Loop chords by a field")) return "no step field"; await sleep(300); const i = document.getElementById("loopchords-0"); if (!i) return "no loop editor"; i.value = "I IV V I"; i.dispatchEvent(new Event("change")); await sleep(300); return S.pick("Loop guard", "Guarded"); },
  region: async (c) => { S.selectTrack(c.ser); S.dock("sound"); S.loop(true); await sleep(200); return clickText("#ds-sound button", "Region from loop"); },
  drums: async (c) => { document.getElementById("pt-drums")?.click(); await sleep(200); const b = document.querySelector("#drumspane button.primary"); if (b) { b.click(); await sleep(400); } return S.pick("Drums pattern length", "8"); },
  drone: async (c) => { document.getElementById("pt-drones")?.click(); await sleep(200); return S.pick("Drone bed", "Root + 5th"); },
  fade: async (c) => { S.selectTrack(c.ser); S.dock("sound"); await sleep(200); return S.pick(`${who(c.ser)} fade from`, "Drawn"); },
  brightness: async (c) => { S.selectTrack(c.ser); S.dock("sound"); await sleep(200); return clickText("#ds-sound button", "Same as the fade"); },
  pace: async (c) => { S.dock("transform"); await sleep(200); return S.pick("Take pace from", "Drawn"); },
  opening: async (c) => { S.dock("transform"); await sleep(200); return S.pick("Take opening", "4 s"); },
  loop_card: async (c) => { S.tab("studio"); S.loop(true); await sleep(200); return clickText("#loopcards button", "Save as card"); },
  loop_span: async (c) => { S.tab("studio"); S.loop(true); await sleep(100); const a = document.getElementById("loopa"); a.value = String(Math.max(0, Number(a.value) - 2)); a.dispatchEvent(new Event("change")); await sleep(100); return true; },
  steps: async (c) => (c.own ? S.steps("week", c.own[0], c.own[1]) : "not opened data"),
  weave: async (c) => {
    S.tab("sources"); await sleep(400);
    for (const s of c.idx) { const v = s.variables.find((q) => !q.variable.endsWith("_flag")); if (!v) continue; S.srcSelect(s.id, v.variable); await sleep(400);
      const l = S.weave().find((x) => x.startsWith("Add ") || x.startsWith("Fuse ")); if (l && S.weaveClick(l)) { await sleep(1500); c.woven = s.id; S.tab("studio"); return true; } }
    S.tab("studio"); return "nothing to weave";
  },
};
"""
ORDER = ["level", "voice", "field", "transform", "add_layer", "duplicate", "remove", "move_track", "key", "split_chord", "chord_loop", "region", "drums", "drone", "fade", "brightness", "pace", "opening", "loop_card", "loop_span", "steps", "weave"]


LONG = r"""const done = arguments[arguments.length - 1];
(async () => {
  const S = window.__studio, sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  window.confirm = () => false; localStorage.setItem("sg.studio.keep", "no");
  // An invented source: 48 years of days (1977 to 2024) at five sites, a level and a rain.
  const n = 17532, sites = ["a", "b", "c", "d", "e"].map((id, k) => ({ id, name: `Site ${id}`, lat: 49 + k / 10, lon: -118 }));
  const arrays = { time: Array.from({ length: n }, (_, i) => i), level: [], rain: [] };
  for (let s = 0; s < sites.length; s++) for (let i = 0; i < n; i++) { arrays.level.push(i % 13 === 5 ? null : 3 + Math.sin(i / 9 + s)); arrays.rain.push((i * 7 + s) % 5); }
  const vars = { time: { dims: ["time"], dtype: "f64", units: "days since 1977-01-01", attributes: { calendar: "standard" } },
    level: { dims: ["site", "time"], dtype: "f64", units: "m", attributes: { long_name: "invented level", statistic: "mean", licence: "Invented Licence 1.0" } },
    rain: { dims: ["site", "time"], dtype: "f64", units: "mm", attributes: { long_name: "invented rain", statistic: "sum", licence: "Invented Licence 1.0" } } };
  const text = JSON.stringify({ schema: "sg-source-json/2", descriptor: { id: "long", kind: "sg-source-json", dims: { site: sites.length, time: n }, variables: vars, site_dim: "site", sites }, arrays });
  if (arguments[0] === "open") { const ok = await S.openOwn([{ name: "long.json", text }]); return done({ ok, text: arguments[1] ? text : null, take: S.state().take, log: S.log()[0] }); }
  done(null);
})().catch((e) => done({ error: String(e) }));"""


def catalogue(web):
    """{pack: [take names]} for every catalogue entry with a take."""
    cat = json.loads((web / "data/catalogue.json").read_text(encoding="utf-8"))
    out = {x["id"]: [p["name"] for p in x.get("plans", []) if p["kind"] == "take/1"] for x in cat["entries"]}
    return {k: v for k, v in out.items() if v}


def harness(web, out, **kw):
    """wd's Harness on the studio, served with page_tap.js."""
    return wd.Harness(web, out, page="studio.html", server=[sys.executable, "-I", str(Path(__file__).resolve())], **kw)


def open_studio(h, sid, pack, hash_="", limit=60):
    """Opens the studio on a pack with its drafts off and engine calls tapped. True when ready."""
    h.call("POST", f"/session/{sid}/url", {"url": "about:blank"})
    h.call("POST", f"/session/{sid}/url", {"url": f"{h.base}/studio.html?pack={pack}{hash_}"})
    ok = h.wait(sid, f"{S} && {S}.ready && document.querySelectorAll('.track').length > 0", limit)
    if ok:
        h.js(sid, "window.confirm = () => false; localStorage.setItem('sg.studio.keep', 'no');")
        h.js(sid, "const s = document.createElement('script'); s.type = 'module'; s.src = '__tap.js'; document.head.append(s);")
        ok = h.wait(sid, "!!window.__tap", 10)
    return bool(ok)


def open_take(h, sid, name):
    """Chooses a take in the header's menu, as a person would. True when the page holds it."""
    h.js(sid, "const s = document.getElementById('take'); if (s.value !== arguments[0]) { s.value = arguments[0]; s.dispatchEvent(new Event('change')); }", [name])
    return bool(h.wait(sid, f"{S}.state().take === {json.dumps(name)} && {S}.score() && document.querySelectorAll('.track').length > 0", 30))


def raw(h, sid, cmd, params=None):
    """An engine call's JSON text, as the engine wrote it."""
    return h.js(sid, f"return {S}.raw(arguments[0], arguments[1])", [cmd, params or {}])


class _Server(http.server.SimpleHTTPRequestHandler):
    def translate_path(self, path):
        if path.split("?")[0] == "/__tap.js":
            return str(Path(__file__).with_name("page_tap.js").resolve())
        return super().translate_path(path)

    def log_message(self, *args):
        pass


if __name__ == "__main__":
    http.server.ThreadingHTTPServer(("127.0.0.1", int(sys.argv[-1])), functools.partial(_Server, directory=".")).serve_forever()
