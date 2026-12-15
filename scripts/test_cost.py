"""Headless Firefox check of the studio's page cost on a long take (an invented source: 6,000 daily
steps at five sites, laid down as two note layers). What a long take must not pay for:
  - the draw loop runs while playing, and sleeps once stopped and the meter has fallen;
  - an edit draws the shown bottom pane only (and no hidden tab); a hidden pane is drawn when shown;
  - an edit to a track reads no field again (take.fields); an edit to a layer's steps does;
  - the level is measured on Play, not after an edit;
  - a fader drag previews in words without an engine call, and commits once, on release;
  - each lane draws its notes as one path.
It prints the edit time and the drag's frame rate (measured, not checked: the profile is
docs/dev/page-cost-profile.md). Every value is invented.
  python3 -I scripts/test_cost.py <outdir> [--web <dir>] [--dpr 1]
Exits 1 on any failed check. Stdlib only."""
import argparse
import importlib.util
import json
import sys
from pathlib import Path

# The shared harness beside this script (python -I puts no script folder on the path).
_spec = importlib.util.spec_from_file_location("wd", Path(__file__).with_name("wd.py"))
wd = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(wd)
Harness = wd.Harness

ap = argparse.ArgumentParser()
ap.add_argument("outdir", type=Path)
ap.add_argument("--web", type=Path, default=Path(__file__).resolve().parent.parent / "web")
ap.add_argument("--dpr", type=int, default=1)
A = ap.parse_args()
A.outdir.mkdir(parents=True, exist_ok=True)

JS = r"""const done = arguments[arguments.length - 1];
(async () => {
  const S = window.__studio, failures = [], info = {}; let checks = 0;
  const need = (ok, what) => { checks++; if (!ok) failures.push(what); };
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  const paint = () => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));
  const until = async (f, ms) => { for (let t = 0; t < ms; t += 50) { if (f()) return true; await sleep(50); } return f(); };
  for (let i = 0; i < 300 && !(S.ready && S.state().take); i++) await sleep(100);
  window.confirm = () => false; localStorage.setItem("sg.studio.keep", "no");
  // The draw loop: asleep once the page is open and nothing plays.
  need(await until(() => !S.drawing(), 6000), "the draw loop sleeps while stopped, after loading");
  // An invented long source: 6,000 days at five sites, a level and a rain.
  const n = 6000, sites = ["a", "b", "c", "d", "e"].map((id, k) => ({ id, name: `Site ${id}`, lat: 49 + k / 10, lon: -118 }));
  const arrays = { time: Array.from({ length: n }, (_, i) => i), level: [], rain: [] };
  for (let s = 0; s < sites.length; s++) for (let i = 0; i < n; i++) { arrays.level.push(i % 13 === 5 ? null : 3 + Math.sin(i / 9 + s)); arrays.rain.push((i * 7 + s) % 5); }
  const vars = { time: { dims: ["time"], dtype: "f64", units: "days since 2001-01-01", attributes: { calendar: "standard" } },
    level: { dims: ["site", "time"], dtype: "f64", units: "m", attributes: { long_name: "invented level", statistic: "mean", licence: "Invented Licence 1.0" } },
    rain: { dims: ["site", "time"], dtype: "f64", units: "mm", attributes: { long_name: "invented rain", statistic: "sum", licence: "Invented Licence 1.0" } } };
  const text = JSON.stringify({ schema: "sg-source-json/2", descriptor: { id: "long", kind: "sg-source-json", dims: { site: sites.length, time: n }, variables: vars, site_dim: "site", sites }, arrays });
  need(await S.openOwn([{ name: "long.json", text }]), `the long source opens: ${S.log()[0]}`);
  // By day: more steps than a take of 0.3 held (2,000), as a take of 0.4 may hold (8,192).
  const plan = S.plan();
  for (const x of plan.shapers) { x.bucket = { ...x.bucket, by: "day" }; x.to = "2017-06-01"; for (const f of x.fields || []) if (f.min_count != null) f.min_count = 1; }
  await S.importPlan(plan);
  const fl = S.fields();
  S.add(fl.find((f) => /level$/.test(f)), "notes"); S.add(fl.find((f) => /rain$/.test(f)), "notes");
  const st = S.state(); info.steps = S.score().bars.length; info.notes = st.notes; info.tracks = st.tracks.length;
  need(info.steps > 5000 && st.notes > 20000 && st.tracks.length === 2, `a long take: ${JSON.stringify(info)}`);
  await paint();
  need(await until(() => !S.drawing(), 6000), "the draw loop sleeps after edits while stopped");
  // One path a lane for the notes.
  const lanes = [...document.querySelectorAll(".track .lane svg")].map((s) => s.querySelectorAll(".notemark").length);
  need(lanes.length === 2 && lanes.every((k) => k === 1), `one note path a lane: ${lanes}`);
  // An edit to a track: the open dock section and the shown pane only, and no field read again.
  S.dock("transform"); S.selectTrack(st.tracks[0]);
  const tid = st.tracks[0], name = S.track(tid).name || tid;
  const times = [];
  for (let k = 0; k < 5; k++) {
    S.cost(true);
    const a = performance.now();
    need(S.op([{ op: "replace", path: `/tracks/@${tid}/strip/mute`, value: k % 2 === 0 }], "mute"), `mute edit ${k}`);
    await paint(); times.push(performance.now() - a);
    const c = S.cost(true);
    if (k === 2) info.cost = { engine: Object.fromEntries(Object.entries(c.engine).map(([x, v]) => [x, Math.round(v)])), parse: Math.round(c.parse), render: Object.fromEntries(Object.entries(c.render).map(([x, v]) => [x, Math.round(v)])) };
    if (k === 0) {
      const drawn = Object.keys(c.render);
      need(drawn.includes("tracks") && drawn.includes("eda"), `the lanes and the shown pane are drawn: ${drawn}`);
      need(!["drums", "drones", "map", "composer", "sources"].some((x) => drawn.includes(x)), `no hidden pane or tab is drawn: ${drawn}`);
      need(!c.engine["take.fields"], `an edit to a track reads no field again: ${JSON.stringify(c.engine)}`);
    }
  }
  const ts = times.slice(1).sort((x, y) => x - y), mid = ts.length >> 1; // the first edit warms up; the median of the rest
  info.edit_ms = Math.round(ts.length % 2 ? ts[mid] : (ts[mid - 1] + ts[mid]) / 2);
  // With the Drones pane shown, an edit leaves the EDA pane alone; shown again, it is drawn then.
  document.getElementById("pt-drones").click();
  S.cost(true); S.op([{ op: "replace", path: `/tracks/@${tid}/strip/mute`, value: false }], "mute");
  const hid = Object.keys(S.cost(true).render);
  need(hid.includes("drones") && !hid.includes("eda"), `a hidden EDA pane is not drawn: ${hid}`);
  document.getElementById("pt-eda").click();
  need(!!S.cost(true).render.eda, "the EDA pane is drawn when shown");
  // An edit to a layer's steps reads its fields again.
  S.cost(true);
  S.select(S.state().layers[0].id); S.preset("Rank");
  need(!!S.cost(true).engine["take.fields"], "an edit to a layer's steps reads the fields again");
  // A fader drag previews in words, with no engine call, and commits on release.
  const fader = document.querySelector(`input[aria-label="${name} level"]`), out = fader.parentElement.nextElementSibling;
  await sleep(600); // the last edit's draft is written
  const rev = S.state().rev, stamps = [];
  S.cost(true);
  for (let k = 0; k < 31; k++) await new Promise((r) => requestAnimationFrame((ts) => { stamps.push(ts); fader.value = String(0.5 + k / 40); fader.dispatchEvent(new Event("input", { bubbles: true })); r(); }));
  const c = S.cost(true), gaps = stamps.slice(1).map((x, i) => x - stamps[i]).sort((x, y) => x - y);
  info.drag_fps = Math.round(1000 / gaps[gaps.length >> 1]);
  need(S.state().rev === rev && !Object.keys(c.engine).some((k) => k !== "take.log"), `a drag makes no engine call before release: ${JSON.stringify(c.engine)}`);
  need(/dB/.test(out?.textContent || ""), `the drag previews the level in words: ${out?.textContent}`);
  fader.dispatchEvent(new Event("change", { bubbles: true }));
  need(S.state().rev === rev + 1, `the release commits one edit: ${rev} to ${S.state().rev}`);
  // Play: the draw loop runs, and the level is measured; paused, the loop sleeps again, and an edit
  // measures nothing.
  await S.play();
  need(S.state().playing && S.drawing(), "the draw loop runs while playing");
  need(await until(() => !!S.level().take, 120000), "the level is measured on Play");
  await S.play();
  need(!S.state().playing && await until(() => !S.drawing(), 6000), "the draw loop sleeps once paused and the meter has fallen");
  const lk = S.level().take;
  S.op([{ op: "replace", path: `/tracks/@${tid}/strip/level`, value: 0.8 }], "level");
  await sleep(1500);
  need(S.level().take === lk, `an edit measures no level: ${lk} then ${S.level().take}`);
  need(S.diag.errors.length === 0, `no page errors: ${S.diag.errors.slice(0, 3)}`);
  done({ checks, failures, info });
})().catch((e) => done({ checks: 0, failures: [`threw: ${e.message} ${e.stack}`] }));"""

h = Harness(A.web, A.outdir)
out = {"checks": 0, "failures": ["did not run"]}
try:
    sid = h.session(dpr=A.dpr)
    h.call("POST", f"/session/{sid}/url", {"url": f"{h.base}/studio.html"})
    out = h.js(sid, JS, asynch=True, timeout=600) or out
    h.call("DELETE", f"/session/{sid}")
finally:
    h.close()
print(json.dumps(out, indent=1))
(A.outdir / "cost.json").write_text(json.dumps(out, indent=1), encoding="utf-8")
sys.exit(1 if out["failures"] or not out["checks"] else 0)
