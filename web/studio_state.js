// The studio's shared state (S), constants, messages and the field helpers. Split from studio.js
// (the entry point); its sections start with `// ---- `.
import { version as sgVersion } from "./pkg/sg_web.js";
import { el, extent, midOf, seriesColors } from "./studio_ui.js";
export const TAKE_SCHEMA = "sg-take/4";
export const madeWith = () => `Topophone ${sgVersion()}`;

export const $ = (id) => document.getElementById(id);
export const diag = { started: new Date().toISOString(), timings_ms: {}, swaps: [], errors: [], csp_violations: [] };
export const T = (k, t0) => (diag.timings_ms[k] = Math.round(performance.now() - t0));
document.addEventListener("securitypolicyviolation", (e) => diag.csp_violations.push(`${e.violatedDirective} ${e.blockedURI}`));
// The series palette lives in the CSS tokens (--s1 to --s6, checked with the palette validator). A layer keeps its
// slot (`color`), so removing one never repaints another; a track wears its layer's.
export const COLORS = seriesColors();
export const slotOf = (l) => l?.color ?? Math.max(0, (S.DOC.layers || []).indexOf(l));
export const layerColor = (l) => COLORS[slotOf(l) % COLORS.length];
export const trackColor = (tr, ti = 0) => { const l = tr.layer ? layerById(tr.layer) : null; return COLORS[(tr.color ?? (l ? slotOf(l) : ti)) % COLORS.length]; };
export function freeSlot() { const used = new Set((S.DOC.layers || []).map(slotOf)); for (let k = 0; k < 6; k++) if (!used.has(k)) return k; return (S.DOC.layers || []).length % 6; }

// The Brewer's transforms as layer steps. Each ends on a 0 to 1 scale except "As read",
// so a track's bindings keep their domain when the transform changes.
export const PRESETS = [
  { name: "As read", hint: "The field as it is", steps: [] },
  { name: "Fit 0-1", hint: "From the lowest value to the highest", steps: [{ op: "fit" }] },
  { name: "Log", hint: "Log scale: the highest and the lowest values both stay audible", steps: [{ op: "fit", log: true }] },
  { name: "Rank", hint: "Each value by its place among the voice's values", steps: [{ op: "rank" }] },
  { name: "Top quarter", hint: "Only the highest quarter sounds; the rest rest", steps: [{ op: "slice", above: 0.75 }, { op: "fit" }] },
  { name: "Top half", hint: "Only values at or above the median sound", steps: [{ op: "slice", above: 0.5 }, { op: "fit" }] },
  { name: "Up to the median", hint: "Only values at or below the median sound", steps: [{ op: "slice", above: 0, below: 0.5 }, { op: "fit" }] },
  { name: "Middle half", hint: "Only values from the 25th to the 75th percentile sound", steps: [{ op: "slice", above: 0.25, below: 0.75 }, { op: "fit" }] },
  { name: "Share of usual", hint: "Each value over the voice's median", steps: [{ op: "usual" }, { op: "fit" }] },
  { name: "Smooth 7", hint: "A seven-step mean", steps: [{ op: "smooth", window: 7 }, { op: "fit" }] },
  { name: "Step to step", hint: "The change from the step before", steps: [{ op: "diff", lag: 1 }, { op: "fit" }] },
  { name: "Quieter in a crowd", hint: "Each voice divided by the square root of how many voices sound at that step (from 8% of the range)", steps: [{ op: "crowd", above: 0.08, exp: 0.5 }, { op: "fit" }] },
];
// One value a measure, offered when the take has measures (Transport, Measure).
for (const [stat, w] of [["mean", "mean"], ["median", "middle value"], ["min", "lowest"], ["max", "highest"]])
  PRESETS.push({ name: `Measure ${w}`, hint: `The ${w} of each measure, held through it`, steps: [{ op: "measure", stat }, { op: "fit" }], measure: true });
export const MODES = [
  ["Major pentatonic", [0, 2, 4, 7, 9]], ["Minor pentatonic", [0, 3, 5, 7, 10]], ["Major", [0, 2, 4, 5, 7, 9, 11]],
  ["Natural minor", [0, 2, 3, 5, 7, 8, 10]], ["Dorian", [0, 2, 3, 5, 7, 9, 10]], ["Mixolydian", [0, 2, 4, 5, 7, 9, 10]],
  ["Lydian", [0, 2, 4, 6, 7, 9, 11]], ["Whole tone", [0, 2, 4, 6, 8, 10]], ["Root and fifth", [0, 7]],
];
// One spelling of the twelve pitch classes across the page (the dial's: flats but F♯), so the key
// pill, the Pitch card and the dial never name one note two ways. `spoken` reads ♭ and ♯ as words.
export const NOTE = ["C", "D♭", "D", "E♭", "E", "F", "F♯", "G", "A♭", "A", "B♭", "B"];
export const spoken = (s) => s.replace(/♭/g, " flat").replace(/♯/g, " sharp");
export const noteName = (m) => `${NOTE[m % 12]}${Math.floor(m / 12) - 1}`;
export const PANES = ["eda", "drums", "drones"], PANE_EL = { eda: "eda", drums: "drumspane", drones: "dronespane" };

// ---- State -------------------------------------------------------------------------------
// The page's mutable state: one object, so every module reads and writes the same values (an
// imported binding cannot be reassigned). Each key was a module-level `let` in studio.js.
export const S = {
  VOICES: { families: [], voices: {} },
  KIT: { drums: [], default: null, starters: [] }, // data/kit.json: the page names no drum
  CAT: undefined,
  RENDER: undefined,
  ENTRY: undefined,
  SESS: undefined,
  TAKE: undefined,
  DOC: undefined,
  SCORE: undefined,
  FIELD_LIST: [],
  VIEWS: new Map(),
  FRAME: 0, // the draw loop's frame request, 0 while it sleeps
  VIEWS_KEY: null, // what the views were read for (rebuild)
  DESC: new Map(),
  CTX: undefined,
  ASSETS: undefined,
  GRAPH: undefined,
  PLAYER: undefined,
  AUDIO_INIT: undefined,
  idleT: 0,
  lastBar: -1, lastScene: null, // the step and the scene the playhead was last drawn at
  selLayer: null,
  selTrack: null,
  explain: false,
  starts: 0,
  MEASURE: null, // a take's measures: steps in one, and how far into one the first bar is
  SNAP: true, // loop, region and chord edges go to measure edges
  loopOn: false,
  loopA: 0,
  loopB: 0,
  loopNext: null, // the queued loop, {from, to} as steps, until it is heard
  entryGen: 0,
  toastTimer: null,
  sayTimer: null,
  AUDT: null,
  NOTES_OF: new Map(),
  FIRST_NOTE: new Map(),
  HITS_AT: new Map(),
  BAR_AT: new Map(),
  DRAFT: { timer: null, base: "" },
  FOLLOW: (() => { try { return localStorage.getItem("sg.studio.follow") !== "0"; } catch (_) { return true; } })(), // drones follow the root (a way of editing, not take state)
  focusKey: null,
  focusScope: null,
  PACK: [],
  resizeT: null,
  PANE: (() => { try { const p = localStorage.getItem("sg.studio.pane"); return PANES.includes(p) ? p : "eda"; } catch (_) { return "eda"; } })(),
  STRETCH: true, // kept while the range is whole, where the steps cannot say it
  OPEN_TURNS: null, // the track whose Turn each list is open, kept across redraws
  LOADED: null,
  BEFORE: false,
  PLAIN: false,
  DRAW: null,
  MADE: null,
  EDA_DATA: null,
  MAP: null,
  SRCX: null,
  OWNX: { pack: null, sources: [] },
  IMPCTX: null,
  VOL: (() => {
    try { const v = localStorage.getItem("sg.studio.vol"); return v != null && v.trim() !== "" && Number.isFinite(Number(v)) ? Math.max(0, Math.min(2, Number(v))) : 1; } catch (_) { return 1; }
  })(),
  LEVEL_RUN: null,
  LEVEL_TIMER: 0,
  MEASURE_ASSETS: null, // the samples at the measuring rate, kept between measures
  WAV: null,
};
export const MAPST = { sel: null }; // the selected map layer; order and style are the take's (map)
export const BLOCKS = { map: true, chart: true, words: true, transport: true, legend: true, credits: false };

// What the page spends its time on, for the cost hooks (__studio.cost): engine calls and the JSON
// read back from them, by command, and each section a render drew, since the last reset.
export const COST = { engine: {}, parse: 0, render: {}, reset() { this.engine = {}; this.parse = 0; this.render = {}; } };
export function timed(name, f) { const a = performance.now(); try { return f(); } finally { COST.render[name] = (COST.render[name] || 0) + performance.now() - a; } }
export function cmd(id, params = {}) {
  try {
    const a = performance.now(), text = S.SESS.run(id, JSON.stringify(params)), b = performance.now(), out = JSON.parse(text);
    COST.engine[id] = (COST.engine[id] || 0) + b - a; COST.parse += performance.now() - b;
    return out;
  }
  catch (e) { let m = String(e?.message ?? e); try { const x = JSON.parse(m); m = `${x.message} (${x.path})`; } catch (_) { /* plain */ } throw new Error(m); }
}
export function say(text) { const l = $("live"); clearTimeout(S.sayTimer); l.textContent = ""; S.sayTimer = setTimeout(() => (l.textContent = text), 100); }
// Messages go to the status bar at the foot of the window and into the log: the
// last one stays, greyed after a while, so nothing on the page moves when a message comes.
export const LOG = [];
export function toast(text, ms = 3500) {
  const t = $("toast"); t.textContent = text; t.title = text; t.classList.remove("old");
  clearTimeout(S.toastTimer); S.toastTimer = setTimeout(() => t.classList.add("old"), ms);
  LOG.unshift({ at: new Date(), text, err: /^(Not |Nothing |Could not|No roll|Failed)/.test(text) });
  if (LOG.length > 300) LOG.length = 300;
  $("logn").textContent = String(LOG.length);
  if (!$("log").hidden) renderLog();
  say(text);
}
// A choice that waits on another: a short mark where the control would be; pressed, its reason
// goes to the status bar and the Log, where every refusal is kept.
export function waits(short, why) {
  const b = el("button", { type: "button", className: "waits", textContent: short, title: why });
  b.setAttribute("aria-description", why);
  b.addEventListener("click", () => toast(why));
  return b;
}
export function renderLog() {
  $("logl").replaceChildren(...LOG.map((m) => el("li", { className: m.err ? "err" : "" }, el("span", { className: "at", textContent: m.at.toTimeString().slice(0, 8) }), el("span", { textContent: m.text }))));
}
export const nowT = () => (S.PLAYER ? S.PLAYER.now() : S.idleT);
export const barAt = (t) => (S.SCORE ? Math.max(0, Math.min(S.SCORE.bars.length - 1, S.SESS.bar_at(t))) : 0);
export const tSpan = () => { const b = S.SCORE.bars; return [b[0].t, b[b.length - 1].t + b[b.length - 1].dur]; };
export const xOf = (t) => { const [a, b] = tSpan(); return Math.max(0, Math.min(1, (t - a) / (b - a))); };
// Where step k starts across the take (0 to 1), by sounding time, so a bent pace moves it; k = steps is the end.
export const xStep = (k) => { const b = S.SCORE.bars; return k >= b.length ? 1 : xOf(b[Math.max(0, k)].t); };

// ---- Fields ------------------------------------------------------------------------------
export function view(name) {
  if (!name) throw new Error("This track reads no field (a kernel).");
  if (!S.VIEWS.has(name)) S.VIEWS.set(name, cmd("take.fields", { take: S.TAKE, field: name }));
  return S.VIEWS.get(name);
}
// Per step, the median across voices (a voice field) or the value (a step field).
// The median row, computed once per view (it ran per mousemove and per step).
const MEDIANS = new WeakMap();
export function medianRow(v) {
  if (MEDIANS.has(v)) return MEDIANS.get(v);
  const m = medianRow0(v); MEDIANS.set(v, m); return m;
}
function medianRow0(v) {
  const n = v.labels.length, out = new Array(n);
  for (let i = 0; i < n; i++) {
    const xs = v.rows.map((r) => r.values[i]).filter((x) => x != null).sort((a, b) => a - b);
    out[i] = midOf(xs);
  }
  return out;
}
export function pathOf(xs, w, h, pad = 3) {
  const fin = xs.filter((x) => x != null);
  if (!fin.length) return "";
  let [lo, hi] = extent(fin);
  if (hi - lo < 1e-12) { lo -= 1; hi += 1; }
  let d = "", pen = false;
  xs.forEach((x, i) => {
    if (x == null) { pen = false; return; }
    const X = (i / Math.max(1, xs.length - 1)) * w, Y = h - pad - ((x - lo) / (hi - lo)) * (h - 2 * pad);
    d += `${pen ? "L" : "M"}${X.toFixed(1)} ${Y.toFixed(1)}`; pen = true;
  });
  return d;
}
// The first place in an ascending list holding a value at or above x (findIndex(y >= x), in log time).
function lowerBound(a, x) { let lo = 0, hi = a.length; while (lo < hi) { const m = (lo + hi) >> 1; if (a[m] >= x) hi = m; else lo = m + 1; } return lo < a.length ? lo : -1; }
// The preset thumbnails only: the same steps in JS on one row, to show their shape.
export function preview(steps, xs0) {
  let xs = xs0.slice();
  for (const s of steps) {
    const fin = xs.filter((x) => x != null), sorted = fin.slice().sort((a, b) => a - b);
    const q = (p) => (sorted.length ? sorted[Math.floor(p * (sorted.length - 1))] : 0);
    if (s.op === "fit") { const f = s.log ? (x) => Math.log(Math.max(x, 1e-12)) : (x) => x; const lo = f(sorted[0]), hi = f(sorted[sorted.length - 1]); xs = xs.map((x) => (x == null ? null : hi > lo ? (f(x) - lo) / (hi - lo) : 0.5)); }
    else if (s.op === "rank") xs = xs.map((x) => (x == null ? null : lowerBound(sorted, x) / Math.max(1, sorted.length - 1)));
    else if (s.op === "slice") { const c = q(s.above), z = s.below == null ? Infinity : q(s.below); xs = xs.map((x) => (x != null && x >= c && x <= z ? x : null)); }
    else if (s.op === "usual") { const m = midOf(sorted) || 1; xs = xs.map((x) => (x == null ? null : x / m)); }
    else if (s.op === "smooth") xs = xs.map((_, i) => { const w = xs.slice(Math.max(0, i - s.window + 1), i + 1).filter((y) => y != null); return w.length ? w.reduce((a, b) => a + b, 0) / w.length : null; });
    else if (s.op === "diff") xs = xs.map((x, i) => (i >= s.lag && x != null && xs[i - s.lag] != null ? x - xs[i - s.lag] : null));
    else if (s.op === "measure") {
      // One value a measure: every step of a measure is within k of the others, so each step's
      // window is its measure's values, worked out once a measure.
      const k = S.MEASURE?.steps || 1, o = S.MEASURE?.off || 0, g = (i) => Math.floor((i + o) / k), at = new Map();
      xs.forEach((y, j) => { if (y == null) return; const q = at.get(g(j)); if (q) q.push(y); else at.set(g(j), [y]); });
      const val = new Map([...at].map(([q, w]) => { w.sort((a, b) => a - b); return [q, s.stat === "min" ? w[0] : s.stat === "max" ? w.at(-1) : s.stat === "median" ? midOf(w) : w.reduce((a, b) => a + b, 0) / w.length]; }));
      xs = xs.map((_, i) => val.get(g(i)) ?? null);
    }
    // crowd: counted across voices, so one row shows it unchanged
  }
  return xs;
}
const canon = (steps) => JSON.stringify((steps || []).map((s) => {
  const c = { op: s.op };
  if (s.op === "fit") { c.log = !!s.log; c.over = s.over || "all"; }
  if (s.op === "rank") c.over = s.over || "all";
  if (s.op === "slice") { c.above = s.above; if (s.below != null) c.below = s.below; }
  if (s.op === "usual") c.stat = s.stat || "median";
  if (s.op === "smooth") { c.window = s.window; c.centred = !!s.centred; }
  if (s.op === "diff") c.lag = s.lag;
  if (s.op === "measure") c.stat = s.stat;
  if (s.op === "crowd") { c.above = s.above; c.exp = s.exp ?? 0.5; }
  return c;
}));
export const presetOf = (layer) => PRESETS.findIndex((p) => canon(p.steps) === canon(layer.steps));
export const stepWords = (layer) => { const i = presetOf(layer); return i >= 0 ? PRESETS[i].name : `${(layer.steps || []).length} steps`; };

export const layerById = (id) => (S.DOC.layers || []).find((l) => l.id === id);
export const blind = () => $("hide").checked;
