"""The player when the take's steps move in time, in headless Firefox (muted):
  python3 -I scripts/test_pace.py <outdir> [--web <dir>]
A loop near the end of the take, playing; then a pace that follows a field (drawn, where the take has none to follow), other ranges, a shorter
step, Undo and a play window. After each the loop is still on its own steps, the place is the step
it was at (or the loop's start), and the clock goes on inside the loop. The same with the loop off,
paused, and before the first Play. Then Before, whose pace is the loaded take's.
Prints a JSON result with "failures"; exits 1 on any. Stdlib only."""
import argparse
import importlib.util
import json
import sys
from pathlib import Path

ap = argparse.ArgumentParser()
ap.add_argument("outdir", type=Path)
ap.add_argument("--web", type=Path, default=Path(__file__).resolve().parent.parent / "web")
A = ap.parse_args()
A.outdir.mkdir(parents=True, exist_ok=True)
_spec = importlib.util.spec_from_file_location("page_shared", Path(__file__).with_name("page_shared.py"))
P = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(P)

RUN = r"""const done = arguments[arguments.length - 1];
(async () => {
  const G = window.__studio, { state: S, edits: E } = window.__tap, sleep = (t) => new Promise((r) => setTimeout(r, t));
  const fails = [], need = (ok, what) => { n++; if (!ok) fails.push(what); }; let n = 0;
  const stepAt = (t) => { const b = S.PLAYER ? S.PLAYER.score.bars : S.SCORE.bars; return b.findLastIndex((x) => x.t <= t + 1e-6); };
  const now = () => (S.PLAYER ? S.PLAYER.now() : S.idleT);
  // A field with one value a step, that is not the same all along.
  const field = S.FIELD_LIST.find((f) => { if (f.voices != null) return false; try { return new Set(G.fieldValues(f.name).rows[0].values.filter((x) => x != null)).size > 1; } catch (_) { return false; } })?.name;
  const drawn = (lo, hi) => { const b = S.SCORE.bars; return { drawn: { points: [[b[0].label, lo], [b[b.length - 1].label, hi]] } }; };
  const bind = (lo, hi) => { if (!field) return drawn(lo, hi); const v = G.fieldValues(field).rows[0].values.filter((x) => x != null); return { bind: { field, domain: [Math.min(...v), Math.max(...v)], range: [lo, hi] } }; };
  const pace = (lo, hi) => [{ op: S.DOC.clock.pace ? "replace" : "add", path: "/clock/pace", value: bind(lo, hi) }];
  const LABELS = S.SCORE.bars.map((b) => b.label), place = () => LABELS.indexOf((S.PLAYER ? S.PLAYER.score.bars : S.SCORE.bars)[stepAt(now())]?.label);
  const len = S.SCORE.bars.length, a = Math.floor(len * 0.88);
  // Before the first Play: the place is kept by its step.
  G.seekBar(a); const idle = stepAt(now());
  need(E.edit(pace(1.5, 2), "pace"), "a pace is set"); need(stepAt(now()) === idle, `before Play the place stays on its step: ${stepAt(now())}, was ${idle}`);
  E.undo(); need(stepAt(now()) === idle, "and through Undo");
  // In an opening (or the lead-in), and in an ending, the place is no step: an edit that moves none leaves it.
  E.edit([{ op: S.DOC.opening ? "replace" : "add", path: "/opening", value: { seconds: 6 } }], "opening");
  const lvl = (v) => E.edit([{ op: "replace", path: `/tracks/0/strip/level`, value: v }], "level"), end = S.SCORE.bars[len - 1];
  for (const [t, w] of [[0, "the start"], [3, "the opening"], [end.t + end.dur + 0.5, "past the last step"]]) { S.idleT = t; need(lvl(0.7 + t / 1000), S.lastEditError); need(Math.abs(now() - t) < 1e-6, `before Play, an edit leaves ${w}: ${now()}, was ${t}`); }
  E.undo(); E.undo(); E.undo(); E.undo(); G.seekBar(a);
  // Playing, with a loop near the end.
  const set = (id, v) => { const x = document.getElementById(id); x.value = String(v); x.dispatchEvent(new Event("change")); };
  if (!S.loopOn) document.getElementById("loop").click();
  set("loopb", len - 1); set("loopa", a);
  await E.edit([{ op: "replace", path: "/clock/step_seconds", value: S.DOC.clock.step_seconds }], "same pace");
  document.getElementById("play").click();
  for (let i = 0; i < 200 && !S.PLAYER?.playing; i++) await sleep(50);
  need(S.PLAYER?.playing, "it plays"); await sleep(700);
  const step = S.DOC.clock.step_seconds;
  const LA = LABELS[S.loopA], LZ = LABELS[S.loopB]; // a loop starts and ends on whole measures
  const moves = [["a pace that quickens", () => E.edit(pace(1.5, 2), "pace")], ["a second, shorter one", () => E.edit(pace(1.8, 2), "pace")], ["a slower one", () => E.edit(pace(0.5, 0.75), "pace")],
    ["a shorter step", () => E.edit([{ op: "replace", path: "/clock/step_seconds", value: step * 0.6 }], "step")], ["Undo", () => (E.undo(), true)], ["the calendar's pace", () => E.edit([{ op: "remove", path: "/clock/pace" }], "off")],
    ["a shorter step again", () => E.edit([{ op: "replace", path: "/clock/step_seconds", value: step * 0.6 }], "step")],
    ["a play window", () => E.edit([{ op: "play" in S.DOC.clock ? "replace" : "add", path: "/clock/play", value: [S.SCORE.bars[a - 60].label, S.SCORE.bars[len - 1].label] }], "window")], ["Undo of the window", () => (E.undo(), true)],
    ["Before", () => { const t = S.PLAYER.score.bars[len - 1].t; G.before(true); need(S.PLAYER.score.bars[len - 1].t > t * 1.2, "Before: the loaded take has a longer step"); return true; }], ["After", () => { G.before(false); return true; }]];
  for (const [what, go] of moves) {
    const was = place(); need(go(), `${what}: applied`);
    const b = S.PLAYER.score.bars, L = S.PLAYER.loop, x = b.find((y) => y.label === LA), z = b.find((y) => y.label === LZ), at = place();
    need(S.PLAYER.playing && L && Math.abs(L.a - x.t) < 1e-6 && Math.abs(L.b - z.t - z.dur) < 1e-6, `${what}: the loop is on its steps: ${JSON.stringify(L)}, want ${x.t} to ${z.t + z.dur}`);
    need(Math.abs(at - was) <= 1, `${what}: the place stays on its step: ${at}, was ${was}`);
    await sleep(350); const t0 = now(), c0 = S.CTX.currentTime; await sleep(300); const t1 = now(), moved = t1 - t0, dt = S.CTX.currentTime - c0;
    need(t1 >= L.a - 1e-6 && t1 < L.b + 0.05, `${what}: the clock is inside the loop: ${t1}`);
    if (what === "Before") { const was = S.loopA; set("loopa", a - 9); set("loopa", was); const M = S.PLAYER.loop, y = S.PLAYER.score.bars[S.loopA]; need(M && Math.abs(M.a - y.t) < 1e-6, `Before: a loop set there is on the steps heard: ${M?.a}, want ${y.t}`); }
    need(dt > 0.1 && (Math.abs(moved - dt) < 0.05 || t1 < t0), `${what}: the clock goes on: ${moved} in ${dt}`);
  }
  // A queued loop moves with its steps too, and lands there.
  S.PLAYER.start(S.PLAYER.loop.a + 0.05); // far from its wrap, which would take the queued loop at once
  const T = await G.queueLoop(a - 40, a - 30), P0 = S.PLAYER; need(P0.next && S.loopNext?.from === a - 40, `a loop is queued: ${JSON.stringify(T)}`);
  E.edit(pace(1.5, 1.9), "pace");
  const q = P0.next, y0 = S.SCORE.bars[a - 40], y1 = S.SCORE.bars[a - 30];
  need(q && Math.abs(q.a - y0.t) < 1e-6 && Math.abs(q.b - y1.t - y1.dur) < 1e-6 && S.loopNext?.from === a - 40, `a queued loop is on its steps after a new pace: ${JSON.stringify(q)}, want ${y0.t}`);
  P0.start(P0.loop.b - 0.5); P0.next = q; await sleep(1200);
  need(S.loopA === a - 40 && S.loopB === a - 30 && Math.abs(P0.loop.a - y0.t) < 1e-6, `and it lands: steps ${S.loopA} to ${S.loopB}`);
  // Keep as window drops the loop: the place stays on its step, and through Play all.
  S.loopA = a - 60; S.loopB = len - 1; document.getElementById("loopb").value = len - 1; set("loopa", a - 60); P0.start(S.SCORE.bars[a].t + 0.01); await sleep(150);
  const p0 = place(); document.getElementById("window").click();
  need(!S.loopOn && !P0.loop && Math.abs(place() - p0) <= 1, `Keep as window: the place stays on its step: ${place()}, was ${p0}`);
  document.getElementById("window").click(); need(Math.abs(place() - p0) <= 1 && P0.playing, `Play all: and again: ${place()}, was ${p0}`);
  document.getElementById("loop").click();
  // The loop off: the place alone moves with its step, and play goes on.
  document.getElementById("loop").click(); G.seekBar(a); await sleep(200);
  let was = stepAt(now()); E.edit(pace(1.5, 2), "pace"); need(S.PLAYER.playing && Math.abs(stepAt(now()) - was) <= 1, `loop off: plays on from its step: ${stepAt(now())}, was ${was}`);
  // Paused: the same, and Play starts there.
  document.getElementById("play").click(); await sleep(100); was = stepAt(now()); E.undo();
  need(!S.PLAYER.playing && stepAt(now()) === was, `paused: the place stays on its step: ${stepAt(now())}, was ${was}`);
  done({ checks: n, failures: fails, errors: G.diag.errors });
})().catch((e) => done({ checks: 0, failures: [`${e} ${e?.stack}`], errors: [] }));"""

out = {}
h = P.harness(A.web.resolve(), A.outdir.resolve(), script_timeout=90000)
try:
    sid = h.session(1)
    for pack in ("granby", "saltspring"):
        if not P.open_studio(h, sid, pack):
            out[pack] = {"checks": 0, "failures": ["the studio does not open"]}
            continue
        out[pack] = h.js(sid, RUN, asynch=True)
        out[pack]["failures"] += out[pack].pop("errors", [])
finally:
    h.close()
fails = [f"{k}: {f}" for k, v in out.items() for f in v["failures"]]
print(json.dumps({"checks": sum(v["checks"] for v in out.values()), "failures": fails}, indent=1))
sys.exit(1 if fails or not all(v["checks"] for v in out.values()) else 0)
