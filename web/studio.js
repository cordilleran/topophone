// The studio: a take's layers, tracks and harmony edited
// while it plays. Every edit is a take op (by person) with undo; the take rebuilds in the
// engine and the player swaps it in without stopping. Everything about a data set comes
// from the catalogue or the engine: this file names no piece, source, variable or plan.
import { loadTerrio, project, projects } from "./geo.js";
import initSg, { WasmSession, version as sgVersion } from "./pkg/sg_web.js";
const TAKE_SCHEMA = "sg-take/3";
const madeWith = () => `Topophone ${sgVersion()}`;
import { Graph, Player, checkRender, assetsFor, levelFrom, loadAssets, renderDry, renderHeard, renderOffline, scoreKinds, wavFile } from "./engine_b.js";
import { get, readSource, safeRel, stage, timeLabels } from "./sources.js";
import { Guide } from "./guide.js";
import { tellHidden } from "./link.js";
import { PHONE } from "./phone_query.js";
import { awake, closeListening, keepAwake, listen, listening, pauseListening, stale } from "./background.js";
import { MAX as DRAFTS_MAX, drafts, forget, keep, when } from "./draft.js";
import { isOwn, linksOf, ownEntry } from "./own.js";
import { importPane } from "./import.js";
import { packDoc, readPack, keepPack, keptPacks, keptPack, dropPack, MAX_TAKES } from "./pack.js";
import { job, mountProgress, progress, reading } from "./progress.js";
import { makeRoll } from "./roll.js";
import { MON, closePopover, el, fmtAxis, glyph, histChart, lineChart, niceTicks, picker, popover, popoverOpen, roving, seriesColors, stepGrid, sv } from "./studio_ui.js";

const $ = (id) => document.getElementById(id);
const diag = { started: new Date().toISOString(), timings_ms: {}, swaps: [], errors: [], csp_violations: [] };
const T = (k, t0) => (diag.timings_ms[k] = Math.round(performance.now() - t0));
document.addEventListener("securitypolicyviolation", (e) => diag.csp_violations.push(`${e.violatedDirective} ${e.blockedURI}`));
// The series palette lives in the CSS tokens (--s1 to --s6, checked with the palette validator). A layer keeps its
// slot (`color`), so removing one never repaints another; a track wears its layer's.
const COLORS = seriesColors();
const slotOf = (l) => l?.color ?? Math.max(0, (DOC.layers || []).indexOf(l));
const layerColor = (l) => COLORS[slotOf(l) % COLORS.length];
const trackColor = (tr, ti = 0) => { const l = tr.layer ? layerById(tr.layer) : null; return COLORS[(tr.color ?? (l ? slotOf(l) : ti)) % COLORS.length]; };
function freeSlot() { const used = new Set((DOC.layers || []).map(slotOf)); for (let k = 0; k < 6; k++) if (!used.has(k)) return k; return (DOC.layers || []).length % 6; }

// The Brewer's transforms as layer steps. Each ends on a 0 to 1 scale except "As read",
// so a track's bindings keep their domain when the transform changes.
const PRESETS = [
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
const MODES = [
  ["Major pentatonic", [0, 2, 4, 7, 9]], ["Minor pentatonic", [0, 3, 5, 7, 10]], ["Major", [0, 2, 4, 5, 7, 9, 11]],
  ["Natural minor", [0, 2, 3, 5, 7, 8, 10]], ["Dorian", [0, 2, 3, 5, 7, 9, 10]], ["Mixolydian", [0, 2, 4, 5, 7, 9, 10]],
  ["Lydian", [0, 2, 4, 6, 7, 9, 11]], ["Whole tone", [0, 2, 4, 6, 8, 10]], ["Root and fifth", [0, 7]],
];
const NOTE = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
const noteName = (m) => `${NOTE[m % 12]}${Math.floor(m / 12) - 1}`;

// ---- State -------------------------------------------------------------------------------
let VOICES = { families: [], voices: {} };
let KIT = { drums: [], default: null, starters: [] }; // data/kit.json: the page names no drum
let CAT, RENDER, ENTRY, SESS, TAKE, DOC, SCORE, FIELD_LIST = [], VIEWS = new Map();
let CTX, ASSETS, GRAPH, PLAYER, AUDIO_INIT;
let idleT = 0, lastBar = -1, selLayer = null, selTrack = null, explain = false, starts = 0;
let MEASURE = null; // a take's measures: steps in one, and how far into one the first bar is
let SNAP = true; // loop, region and chord edges go to measure edges
let loopOn = false, loopA = 0, loopB = 0, entryGen = 0, toastTimer = null;
const MAPST = { sel: null }; // the selected map layer; order and style are the take's (map)
const BLOCKS = { map: true, chart: true, words: true, transport: true, legend: true, credits: false };

function cmd(id, params = {}) {
  try { return JSON.parse(SESS.run(id, JSON.stringify(params))); }
  catch (e) { let m = String(e?.message ?? e); try { const x = JSON.parse(m); m = `${x.message} (${x.path})`; } catch (_) { /* plain */ } throw new Error(m); }
}
let sayTimer = null;
function say(text) { const l = $("live"); clearTimeout(sayTimer); l.textContent = ""; sayTimer = setTimeout(() => (l.textContent = text), 100); }
// Messages go to the status bar at the foot of the window and into the log: the
// last one stays, greyed after a while, so nothing on the page moves when a message comes.
const LOG = [];
function toast(text, ms = 3500) {
  const t = $("toast"); t.textContent = text; t.title = text; t.classList.remove("old");
  clearTimeout(toastTimer); toastTimer = setTimeout(() => t.classList.add("old"), ms);
  LOG.unshift({ at: new Date(), text, err: /^(Not |Nothing |Could not|No roll|Failed)/.test(text) });
  if (LOG.length > 300) LOG.length = 300;
  $("logn").textContent = String(LOG.length);
  if (!$("log").hidden) renderLog();
  say(text);
}
function renderLog() {
  $("logl").replaceChildren(...LOG.map((m) => el("li", { className: m.err ? "err" : "" }, el("span", { className: "at", textContent: m.at.toTimeString().slice(0, 8) }), el("span", { textContent: m.text }))));
}
const nowT = () => (PLAYER ? PLAYER.now() : idleT);
const barAt = (t) => (SCORE ? Math.max(0, Math.min(SCORE.bars.length - 1, SESS.bar_at(t))) : 0);
const tSpan = () => { const b = SCORE.bars; return [b[0].t, b[b.length - 1].t + b[b.length - 1].dur]; };
const xOf = (t) => { const [a, b] = tSpan(); return Math.max(0, Math.min(1, (t - a) / (b - a))); };

// ---- Fields ------------------------------------------------------------------------------
function view(name) {
  if (!name) throw new Error("This track reads no field (a kernel).");
  if (!VIEWS.has(name)) VIEWS.set(name, cmd("take.fields", { take: TAKE, field: name }));
  return VIEWS.get(name);
}
// Per step, the median across voices (a voice field) or the value (a step field).
let AUDT = null;
// The median row, computed once per view (it ran per mousemove and per step).
const MEDIANS = new WeakMap();
function medianRow(v) {
  if (MEDIANS.has(v)) return MEDIANS.get(v);
  const m = medianRow0(v); MEDIANS.set(v, m); return m;
}
function medianRow0(v) {
  const n = v.labels.length, out = new Array(n);
  for (let i = 0; i < n; i++) {
    const xs = v.rows.map((r) => r.values[i]).filter((x) => x != null).sort((a, b) => a - b);
    out[i] = xs.length ? xs[Math.floor(xs.length / 2)] : null;
  }
  return out;
}
function pathOf(xs, w, h, pad = 3) {
  const fin = xs.filter((x) => x != null);
  if (!fin.length) return "";
  let lo = Math.min(...fin), hi = Math.max(...fin);
  if (hi - lo < 1e-12) { lo -= 1; hi += 1; }
  let d = "", pen = false;
  xs.forEach((x, i) => {
    if (x == null) { pen = false; return; }
    const X = (i / Math.max(1, xs.length - 1)) * w, Y = h - pad - ((x - lo) / (hi - lo)) * (h - 2 * pad);
    d += `${pen ? "L" : "M"}${X.toFixed(1)} ${Y.toFixed(1)}`; pen = true;
  });
  return d;
}
// The preset thumbnails only: the same steps in JS on one row, to show their shape.
function preview(steps, xs0) {
  let xs = xs0.slice();
  for (const s of steps) {
    const fin = xs.filter((x) => x != null), sorted = fin.slice().sort((a, b) => a - b);
    const q = (p) => (sorted.length ? sorted[Math.floor(p * (sorted.length - 1))] : 0);
    if (s.op === "fit") { const f = s.log ? (x) => Math.log(Math.max(x, 1e-12)) : (x) => x; const lo = f(sorted[0]), hi = f(sorted[sorted.length - 1]); xs = xs.map((x) => (x == null ? null : hi > lo ? (f(x) - lo) / (hi - lo) : 0.5)); }
    else if (s.op === "rank") xs = xs.map((x) => (x == null ? null : sorted.findIndex((y) => y >= x) / Math.max(1, sorted.length - 1)));
    else if (s.op === "slice") { const c = q(s.above), z = s.below == null ? Infinity : q(s.below); xs = xs.map((x) => (x != null && x >= c && x <= z ? x : null)); }
    else if (s.op === "usual") { const m = q(0.5) || 1; xs = xs.map((x) => (x == null ? null : x / m)); }
    else if (s.op === "smooth") xs = xs.map((_, i) => { const w = xs.slice(Math.max(0, i - s.window + 1), i + 1).filter((y) => y != null); return w.length ? w.reduce((a, b) => a + b, 0) / w.length : null; });
    else if (s.op === "diff") xs = xs.map((x, i) => (i >= s.lag && x != null && xs[i - s.lag] != null ? x - xs[i - s.lag] : null));
    else if (s.op === "measure") { const k = MEASURE?.steps || 1, o = MEASURE?.off || 0, g = (i) => Math.floor((i + o) / k); xs = xs.map((_, i) => { const w = xs.filter((y, j) => y != null && g(j) === g(i) && Math.abs(j - i) < k).sort((a, b) => a - b); return !w.length ? null : s.stat === "min" ? w[0] : s.stat === "max" ? w.at(-1) : s.stat === "median" ? w[Math.floor(w.length / 2)] : w.reduce((a, b) => a + b, 0) / w.length; }); }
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
const presetOf = (layer) => PRESETS.findIndex((p) => canon(p.steps) === canon(layer.steps));
const stepWords = (layer) => { const i = presetOf(layer); return i >= 0 ? PRESETS[i].name : `${(layer.steps || []).length} steps`; };

// ---- Edits -------------------------------------------------------------------------------
function rebuild() {
  const t = performance.now();
  DOC = cmd("plan.get", { name: TAKE });
  const built = cmd("score.build", { plan: TAKE });
  SCORE = built.score;
  MEASURE = built.measure ? { steps: built.measure.steps, off: built.measure.first_step % built.measure.steps, g0: Math.floor(built.measure.first_step / built.measure.steps) } : null;
  ASSETS?.ensure(scoreKinds(SCORE)).catch((e) => diag.errors.push(`samples: ${e.message}`)); // a newly picked sampled voice
  // Empty lists are left out of a score (every layer unloaded, no drone): the page reads them as [].
  for (const k of ["tracks", "notes", "drone", "texture", "voices"]) SCORE[k] ||= [];
  // A play window can shorten the bars: the loop stays inside them.
  const last = Math.max(0, (SCORE.bars?.length ?? 1) - 1);
  loopA = Math.min(loopA, last); loopB = Math.min(Math.max(loopB, loopA), last);
  VIEWS = new Map();
  try { FIELD_LIST = cmd("take.fields", { take: TAKE }).fields; } catch (_) { FIELD_LIST = []; /* blind mode */ }
  SESS.hold(TAKE);
  T("rebuild", t);
  return performance.now() - t;
}
function liveSwap(ms) {
  if (ASSETS && LEVEL.take) levelSoon();
  if (!PLAYER) return;
  if (BEFORE) { BEFORE = false; } // an edit ends Before: you hear the change
  // A take with no pitched voices has no voiceOf key: read it guarded (it threw before).
  const k0 = GRAPH && Object.keys(GRAPH.voiceOf)[0];
  if (GRAPH && SCORE.voices.length !== (k0 ? GRAPH.voiceOf[k0].length : 0)) { const was = PLAYER.playing, at = nowT(); makePlayer(); if (was) { PLAYER.start(at); starts++; } return; }
  const t = performance.now();
  PLAYER.swap(SCORE);
  diag.swaps.push({ build_ms: Math.round(ms), swap_ms: Math.round(performance.now() - t), playing: PLAYER.playing });
}
function edit(ops, words) {
  try {
    const rev = cmd("take.log", { take: TAKE }).rev;
    cmd("take.op", { take: TAKE, rev, ops });
    const ms = rebuild(); draftSoon(); stale(true);
    liveSwap(ms);
    renderAll();
    toast(PLAYER?.playing ? `${words}: rebuilt in ${Math.round(ms)} ms and swapped in; still playing.` : `${words}.`);
    return true;
  } catch (e) {
    diag.errors.push(String(e.message));
    toast(`Not changed: ${e.message}`, 6000);
    renderAll();
    return false;
  }
}
// The draft of this take, written a moment after each edit and when the page is hidden.
let DRAFT = { timer: null, base: "" };
const SLOTS = new Map(); // take name -> its draft, as this page last wrote or opened it
const DRAFT_PLANS = new Map(); // take name -> a draft not opened yet
function saveDraft() {
  clearTimeout(DRAFT.timer); DRAFT.timer = null;
  if (!ENTRY || !DOC || !window.__studio.ready) return;
  const text = JSON.stringify(DOC);
  if (text === DRAFT.base) return;
  const k = keep(ENTRY.id, { at: Date.now(), label: takeLabel(), made_with: madeWith(), plan: cmd("plan.get", { name: TAKE }) }, SLOTS.get(TAKE));
  if (!k) return;
  SLOTS.set(TAKE, k.slot); $("draftbox").hidden = false; DRAFT.base = text;
  if (k.dropped) toast(`${DRAFTS_MAX} drafts of a pack are kept: the oldest was dropped.`, 8000);
}
// The open take's name in words, without the date a draft's menu entry leads with.
function takeLabel() { const o = [...$("take").options].find((x) => x.value === TAKE); return o?.dataset.label || o?.textContent || TAKE; }
function draftSoon() { clearTimeout(DRAFT.timer); DRAFT.timer = setTimeout(saveDraft, 400); }
function undo() {
  try {
    const rev = cmd("take.log", { take: TAKE }).rev;
    cmd("take.undo", { take: TAKE, rev });
    const ms = rebuild(); draftSoon(); stale(true); liveSwap(ms); renderAll(); toast("Undone.");
  } catch (e) { toast(`Nothing undone: ${e.message}`); }
}
const layerById = (id) => (DOC.layers || []).find((l) => l.id === id);
const trackField = (tr) => tr.layer || tr.emitter.gate || tr.emitter.field;
const uniqueId = (raw) => {
  const taken = new Set([...(DOC.layers || []).map((l) => l.id), ...DOC.tracks.map((t) => t.id), ...FIELD_LIST.map((f) => f.name), ...DOC.shapers.map((x) => x.id), ...(DOC.derive || []).map((d) => d.id)]);
  const base = raw.replace(/[^A-Za-z0-9_-]/g, "_").replace(/__+/g, "_").replace(/_+$/, "").slice(0, 48) || "layer";
  let id = base, k = 2; while (taken.has(id)) id = `${base}_${k++}`; return id;
};
// A copy of a track's settings with its field references (the keys field and gate, at any depth)
// moved from one id to another; keys and other values are left alone.
function renamed(x, from, to) {
  if (Array.isArray(x)) return x.map((y) => renamed(y, from, to));
  if (x && typeof x === "object") return Object.fromEntries(Object.entries(x).map(([k, v]) => [k, (k === "field" || k === "gate") && v === from ? to : renamed(v, from, to)]));
  return x;
}

// A field is laid down as notes (a voice per site, or one centred voice for a field with one
// value per step) or as a drone (a held tone whose loudness follows the field).
// A new track's voice and emitter reading field `id` (a 0 to 1 layer): notes or a drone.
function soundFor(as, id) {
  const dom = domainFor(id), bind = (range) => ({ bind: { field: id, domain: dom, range, flip: false, round: false } });
  return as === "notes"
    ? { kind: Object.keys(RENDER.shared.kinds).find((k) => k !== "drone" && k !== "texture"),
        emitter: { type: "series", gate: id, register: { order: "listed", spacing_degrees: 2 }, degree: { bind: { field: id, domain: dom, range: [0, 10], flip: false, round: true } }, velocity: bind([0.25, 0.75]), count: { fixed: 1 }, sub_steps: 1, stagger: 0.25, ring_slots: 1.5, variants: [] } }
    : { kind: "drone", emitter: { type: "hold", field: id, midi: Math.max(24, DOC.harmony.root_midi - 12), level: bind([0.05, 0.3]), variants: [] } };
}
function addLayer(field, as, first = [], voiced = null) {
  const f = voiced == null ? FIELD_LIST.find((x) => x.name === field) : { voices: voiced };
  const notes = as ? as === "notes" : f && f.voices != null;
  const id = uniqueId(field);
  const layer = { id, name: field, of: field, steps: [{ op: "fit" }], loaded: true, color: freeSlot() };
  const track = { id: uniqueId(`${id}_t`), name: field, layer: id, ...soundFor(notes ? "notes" : "drone", id), strip: { level: 1, mute: false, solo: false } };
  const ops = [...first, DOC.layers?.length ? { op: "add", path: "/layers/-", value: layer } : { op: "add", path: "/layers", value: [layer] }];
  ops.push({ op: "add", path: "/tracks/-", value: track });
  if (edit(ops, `${field} added as a layer and laid down`)) { selLayer = id; selTrack = track.id; renderAll(); }
}
function duplicateLayer(l) {
  const id = uniqueId(`${l.id}_copy`);
  const ops = [{ op: "add", path: "/layers/-", value: { ...l, id, name: `${l.name || l.id} (copy)`, loaded: true, color: freeSlot() } }];
  for (const tr of DOC.tracks.filter((t) => t.layer === l.id)) {
    const copy = renamed(tr, l.id, id);
    ops.push({ op: "add", path: "/tracks/-", value: { ...copy, id: uniqueId(`${tr.id}_copy`), name: `${tr.name || tr.id} (copy)`, layer: id } });
  }
  if (edit(ops, `${l.name || l.id} duplicated on its own track`)) { selLayer = id; renderAll(); }
}
// Removes a layer and the tracks laid from it; undo brings both back. Anything else
// reading the layer's field (another layer, a gate) keeps the take from building, and the engine
// says what, so nothing is removed then.
// Track order is take state: a move is a remove and an add at the new place, one
// edit, so Undo takes it back. Moves step over tracks not on the lay-down (unloaded layers).
function moveTrack(id, to) {
  const arr = DOC.tracks, i = arr.findIndex((t) => t.id === id); if (i < 0) return false;
  const compiled = new Set((SCORE.tracks || []).map((t) => t.id));
  const vis = arr.map((t, k) => (compiled.has(t.id) ? k : -1)).filter((k) => k >= 0);
  let target;
  if (typeof to === "number") { const pos = vis.indexOf(i) + to; if (pos < 0 || pos >= vis.length || to === 0) return false; target = vis[pos]; }
  else { target = arr.findIndex((t) => t.id === to.id); if (target < 0 || target === i) return false; if (to.after && target < i) target += 1; if (!to.after && target > i) target -= 1; if (target === i) return false; }
  const tr = arr[i], ops = [{ op: "remove", path: `/tracks/@${id}` }, { op: "add", path: `/tracks/${target}`, value: tr }];
  if (edit(ops, `${tr.name || tr.id} moved ${target < i ? "up" : "down"}`)) {
    const pos = DOC.tracks.filter((t) => compiled.has(t.id)).findIndex((t) => t.id === id) + 1;
    say(`${tr.name || tr.id}: track ${pos} of ${vis.length}.`);
    focusKey = `Move ${tr.name || tr.id}`; restoreFocus(true);
    return true;
  }
  return false;
}
function removeLayer(l) {
  // Pin the other layers' colours first, so none shifts when this one goes.
  const pins = (DOC.layers || []).filter((x) => x !== l && x.color == null).map((x) => ({ op: "add", path: `/layers/@${x.id}/color`, value: slotOf(x) % 6 }));
  const ops = DOC.tracks.filter((t) => t.layer === l.id).map((t) => ({ op: "remove", path: `/tracks/@${t.id}` }));
  const nt = ops.length;
  ops.push({ op: "remove", path: `/layers/@${l.id}` });
  // A map layer lit by a removed track goes unlit.
  const gone = new Set(DOC.tracks.filter((t) => t.layer === l.id).map((t) => t.id));
  if (DOC.map?.layers?.some((m) => gone.has(m.lit_by))) ops.push({ op: "replace", path: "/map/layers", value: DOC.map.layers.map((m) => { if (!gone.has(m.lit_by)) return m; const y = { ...m }; delete y.lit_by; return y; }) });
  ops.unshift(...pins);
  if (edit(ops, `${l.name || l.id} removed, with its ${nt === 1 ? "track" : `${nt} tracks`} (Undo brings it back)`)) { if (selLayer === l.id) selLayer = null; renderAll(); focusKey = null; document.querySelector("#layers input[type=checkbox]")?.focus(); }
}
const setLayer = (l, key, value, words) => edit([{ op: "replace", path: `/layers/@${l.id}/${key}`, value }], words);
function applyPreset(k, dir = 1) {
  const l = layerById(selLayer); if (!l) return;
  while (PRESETS[(k + PRESETS.length) % PRESETS.length].measure && !DOC.clock.measure_steps) k += dir;
  const p = PRESETS[(k + PRESETS.length) % PRESETS.length];
  setLayer(l, "steps", p.steps, `${l.name || l.id}: ${p.name}`);
}
// The drone bed (the Brewer's drone.js): held tracks with no field, on every step, at the root an
// octave down plus the chosen intervals. A bed track is named by its interval: bed_0, bed_7, bed_12.
const BED = /^bed_(\d{1,2})$/;
const BEDS = [["", "Off"], ["0", "Root"], ["0,7", "Root + 5th"], ["0,7,12", "+ Octave"]];
let FOLLOW = (() => { try { return localStorage.getItem("sg.studio.follow") !== "0"; } catch (_) { return true; } })(); // drones follow the root (a way of editing, not take state)
const bedMidi = (root, iv) => Math.max(24, root - 12) + iv;
function setBed(spec) {
  const want = spec ? spec.split(",").map(Number) : [];
  // A new bed keeps the old one's breathing, following and brightness.
  const old = DOC.tracks.find((t) => BED.test(t.id))?.emitter, keep = old ? Object.fromEntries(["sway", "follow", "bright"].filter((k) => old[k] != null && old[k] !== false).map((k) => [k, old[k]])) : {};
  const ops = DOC.tracks.filter((t) => BED.test(t.id)).map((t) => ({ op: "remove", path: `/tracks/@${t.id}` }));
  for (const iv of want) ops.push({ op: "add", path: "/tracks/-", value: { id: `bed_${iv}`, name: `Drone bed, ${iv === 0 ? "root" : iv === 7 ? "fifth" : "octave"}`, kind: "drone",
    emitter: { type: "hold", midi: bedMidi(DOC.harmony.root_midi, iv), level: { fixed: 0.18 / want.length }, variants: [], ...structuredClone(keep) }, strip: { level: 1, mute: false, solo: false }, origin: { pack: null, take: null, by: "studio drone bed" } } });
  if (ops.length) edit(ops, want.length ? `Drone bed: ${BEDS.find((b) => b[0] === spec)?.[1].toLowerCase() ?? spec}` : "Drone bed off");
}
function setHarmony(root, scale) {
  const ops = [];
  if (root !== DOC.harmony.root_midi) {
    ops.push({ op: "replace", path: "/harmony/root_midi", value: root });
    // Each drone moves to the nearest note of the root's pitch class (at most 6 semitones), kept
    // in 24 to 72; its variants move with it (snapping down ratcheted drones low).
    for (const tr of DOC.tracks) { const iv = BED.exec(tr.id); if (iv && tr.emitter.type === "hold") ops.push({ op: "replace", path: `/tracks/@${tr.id}/emitter/midi`, value: bedMidi(root, Number(iv[1])) }); }
    if (FOLLOW) for (const tr of DOC.tracks) if (tr.emitter.type === "hold" && !BED.test(tr.id)) {
      const m = tr.emitter.midi;
      let to = m + ((((root - m) % 12) + 18) % 12) - 6;
      while (to < 24) to += 12;
      while (to > 72) to -= 12;
      if (to === m) continue;
      ops.push({ op: "replace", path: `/tracks/@${tr.id}/emitter/midi`, value: to });
      (tr.emitter.variants || []).forEach((v, j) => { if (typeof v.midi === "number") ops.push({ op: "replace", path: `/tracks/@${tr.id}/emitter/variants/${j}/midi`, value: Math.max(0, Math.min(127, v.midi + to - m)) }); });
    }
  }
  if (scale && JSON.stringify(scale) !== JSON.stringify(DOC.harmony.scale)) ops.push({ op: "replace", path: "/harmony/scale", value: scale });
  if (ops.length) edit(ops, `Harmony: ${noteName(root)} ${MODES.find((m) => JSON.stringify(m[1]) === JSON.stringify(scale || DOC.harmony.scale))?.[0] ?? "own mode"}`);
}

// ---- Rendering ---------------------------------------------------------------------------
function renderAll() {
  if (!DOC) return;
  $("rev").textContent = `rev ${cmd("take.log", { take: TAKE }).rev}`;
  if (!layerById(selLayer)) selLayer = DOC.layers?.[0]?.id ?? null;
  const compiled = new Set((SCORE.tracks || []).map((t) => t.id));
  if (!compiled.has(selTrack)) selTrack = DOC.tracks.find((t) => compiled.has(t.id))?.id ?? null;
  renderTransport(); renderSteps(); renderCatalogue(); renderLayers(); renderDock(); renderSound(); renderRuler(); renderChords(); renderTracks(); renderEda(); renderHud(true);
  if (PANE === "drums") renderDrums(); else if (PANE === "drones") renderDrones();
  if (!$("panel-map").hidden) { if (!MAP) setupMap(); renderMapPanel(); }
  if (!$("panel-composer").hidden) renderComposer();
  if (!$("panel-sources").hidden) renderSourcesTab();
  restoreFocus();
}
// Re-rendering replaces the controls; put keyboard focus back on the same one.
let focusKey = null;
const keyOf = (n) => (n?.id?.startsWith?.("dg-") ? `#${n.id}` : n?.getAttribute?.("aria-label") || (n?.id ? `#${n.id}` : null));
document.addEventListener("focusin", (e) => { const k = keyOf(e.target); if (k) focusKey = k; });
// A click on the page outside the controls means "keys to the studio": forget the last control,
// so a re-render never pulls focus back onto it.
document.addEventListener("pointerdown", (e) => { if (!e.target.closest("button, input, select, textarea, a, [tabindex]")) focusKey = null; });
function restoreFocus(force) {
  if (!focusKey || (!force && document.activeElement && document.activeElement !== document.body)) return;
  const n = focusKey.startsWith("#") ? document.getElementById(focusKey.slice(1)) : [...document.querySelectorAll("[aria-label]")].find((x) => x.getAttribute("aria-label") === focusKey);
  n?.focus();
}
// The variables of the pack's own sources that the open take does not read yet, each with the
// sites that have a value in the take's span. Adding one is one edit: a shaper cut from the
// take's own (or one more field of it), the layer, and its track.
let PACK = [];
const MORE = new Set(); // sources whose list is open
// The key under which a shaper lists its sites: the list whose every entry is a site of its source.
function sitesKey(x) { const ids = new Set(PACK.find((r) => r.descriptor.id === x.source)?.descriptor.sites.map((q) => q.id)); return Object.keys(x).find((k) => Array.isArray(x[k]) && x[k].length && x[k].every((q) => ids.has(q))); }
function moreOf(r) {
  const d = r.descriptor, mine = DOC.shapers.filter((x) => x.source === d.id), ck = clockOf();
  const tname = Object.keys(d.variables).find((k) => d.variables[k].dims?.length === 1), n = r.arrays[tname]?.length, unit = String(d.variables[tname]?.units || "");
  const list = mine.find((x) => Array.isArray(x.fields)), like = mine.find((x) => x.year != null && x.variable) || (ck.year != null && ck.variable && !mine.length && /^days since/.test(unit) ? ck : null);
  if (!n || (!list && !like)) return [];
  let k0 = 0, k1 = n;
  if (like) {
    const o = Date.parse(`${unit.split(" since ")[1]?.trim().slice(0, 10)}T00:00:00Z`) / 864e5, [a, b] = yearSpan(ck).map((x) => Date.parse(`${x}T00:00:00Z`) / 864e5 - o), t = r.arrays[tname];
    while (k0 < n && t[k0] < a) k0++;
    while (k1 > k0 && t[k1 - 1] > b) k1--;
  }
  const used = new Set(mine.flatMap((x) => (x.fields ? x.fields.map((f) => f.variable) : [x.variable])));
  // The sites the take already hears from this source come first; a variable none of them has
  // takes every site that has it.
  const heard = mine.map((x) => x[sitesKey(x)] || []).sort((x, y) => y.length - x.length)[0] || [];
  return Object.entries(d.variables).filter(([v, m]) => m.dims?.length === 2 && !m.attributes?.flag_values && !used.has(v)).map(([v, m]) => {
    const has = d.sites.map((x, i) => ({ id: x.id, n: r.arrays[v].slice(i * n + k0, i * n + k1).reduce((q, y) => q + Number.isFinite(y), 0) })).filter((x) => x.n > 0).map((x) => x.id);
    const sites = heard.filter((x) => has.includes(x)).length ? heard.filter((x) => has.includes(x)) : has;
    return { v, name: m.attributes?.long_name || v, units: m.units, sites, like, list };
  }).filter((x) => x.sites.length);
}
function addVariable(r, m) {
  const src = r.descriptor.id, id = uniqueId(m.list ? `${m.list.id}_${m.v}`.slice(0, 40) : m.v);
  if (m.list) {
    const fid = m.v;
    // A stepped list needs each field's statistic: the engine's blank take says which, from the
    // source's own attributes, so the page never decides it.
    let value = { id: fid, variable: m.v };
    if (m.list.bucket) {
      try {
        const b = cmd("take.blank", { sources: [{ id: src }], by: m.list.bucket.by, from: m.list.from, to: m.list.to });
        value = b.take.shapers.flatMap((x) => x.fields).find((f) => f.variable === m.v);
        if (!value) throw new Error(`the engine gives no statistic for ${m.v} at these steps`);
      } catch (e) {
        // Never a statistic the page made up (a mean of rain would be wrong): the engine's reason.
        toast(`${m.name || m.v} not added: ${String(e?.message || e).slice(0, 200)}`);
        return false;
      }
    }
    return addLayer(`${m.list.id}.${fid}`, "notes", [{ op: "add", path: `/shapers/@${m.list.id}/fields/-`, value }], m.list.sites.length);
  }
  // "The same day in other years" only where the source's own shaper asks for it.
  const x = { ...structuredClone(m.like), id, source: src, variable: m.v, [sitesKey(m.like)]: m.sites, derive: [], usual: m.like.source === src ? m.like.usual : "year", origin: { pack: null, take: null, by: "studio catalogue" } };
  addLayer(`${id}.value`, "notes", [{ op: "add", path: "/shapers/-", value: x }], m.sites.length);
}
function moreBox(r) {
  const ms = moreOf(r), src = r.descriptor.id; if (!ms.length) return null;
  const list = el("div", { hidden: !MORE.has(src) }), b = el("button", { type: "button", className: "more", textContent: `${ms.length} more` });
  b.title = `Variables of ${src} this take does not read yet`; b.setAttribute("aria-label", `${ms.length} more variables of ${src}`); b.setAttribute("aria-expanded", String(MORE.has(src)));
  b.addEventListener("click", () => { if (MORE.has(src)) MORE.delete(src); else MORE.add(src); list.hidden = !MORE.has(src); b.setAttribute("aria-expanded", String(!list.hidden)); });
  for (const m of ms) {
    const add = el("button", { type: "button", textContent: "+ layer", title: `${m.name} (${m.units}), ${m.sites.length} site${m.sites.length === 1 ? "" : "s"}` });
    add.setAttribute("aria-label", `Add ${src} ${m.v}, ${m.name}, as a layer`);
    add.addEventListener("click", () => addVariable(r, m));
    list.append(el("div", { className: "field" }, el("span", { textContent: m.v, title: `${m.name} (${m.units})` }), add));
  }
  return el("div", { className: "morebox" }, b, list);
}
// Steps of an opened pack's take: by day, week, month or year, and a window. The engine says
// which steps the sources allow and what a sum then needs; the page only asks. Structure only, so
// it stays while values are hidden.
const bucketed = () => DOC.shapers.length > 0 && DOC.shapers.every((x) => x.bucket && x.from && x.to);
function renderSteps() {
  const box = $("steps");
  box.hidden = !ENTRY?.own || !bucketed();
  if (box.hidden) { box.replaceChildren(); return; }
  const sh = DOC.shapers[0], ids = DOC.shapers.map((x) => ({ id: x.source }));
  let info;
  try { info = cmd("take.blank", { sources: ids, by: sh.bucket.by, from: sh.from, to: sh.to }); } catch (e) { info = { steps: null, spacing_days: null, choices: [sh.bucket.by], error: e.message }; }
  const all = (() => { try { return cmd("take.blank", { sources: ids, from: sh.from, to: sh.to }).choices; } catch (_) { return [sh.bucket.by]; } })();
  // A step the sources do not allow stays in the list with its reason in words, from the engine;
  // a greyed-out option said nothing.
  const why = new Map(["day", "week", "month", "year"].filter((b) => !all.includes(b) && b !== sh.bucket.by).map((b) => {
    try { cmd("take.blank", { sources: ids, by: b, from: sh.from, to: sh.to }); return [b, "not allowed"]; } catch (e) { return [b, e.message.replace(/ \(by\)$/, "")]; }
  }));
  const by = el("select", { "aria-label": "Steps by" }, ...["day", "week", "month", "year"].map((b) => new Option(why.has(b) ? `${b} (not allowed)` : b, b)));
  by.value = sh.bucket.by;
  const from = el("input", { type: "date", value: sh.from }), to = el("input", { type: "date", value: sh.to });
  from.setAttribute("aria-label", "Steps from"); to.setAttribute("aria-label", "Steps to");
  const apply = () => setSteps(by.value, from.value, to.value);
  by.addEventListener("change", apply); from.addEventListener("change", apply); to.addEventListener("change", apply);
  const words = info.error ? info.error : `${info.steps.toLocaleString("en")} steps · the data are about ${info.spacing_days < 1 ? `${Math.round(info.spacing_days * 24)} hours` : `${Number(info.spacing_days.toPrecision(3))} day${info.spacing_days === 1 ? "" : "s"}`} apart`;
  const refused = [...why].map(([b, m]) => el("p", { className: "mute small", textContent: `By ${b}: ${m}` }));
  // An imported table's source file is the real copy: saved on request.
  const save = ENTRY.imported ? [el("button", { type: "button", textContent: `Save source file${ENTRY.imported.length === 1 ? "" : "s"}`, title: "The sources this import made, as files: the real copy", onclick: () => {
    for (const f of ENTRY.imported) { const a = el("a", { href: URL.createObjectURL(new Blob([f.text], { type: "application/json" })), download: f.name }); document.body.append(a); a.click(); a.remove(); setTimeout(() => URL.revokeObjectURL(a.href), 4000); }
    toast(`Saved ${ENTRY.imported.map((f) => f.name).join(", ")}.`);
  } })] : [];
  // A pack of your own: the file is the real copy; the browser's is a convenience.
  const keptWords = ENTRY.kept === true ? "Kept in this browser as well. Save pack writes the file, which is the real copy." : `Not kept in this browser${typeof ENTRY.kept === "string" ? ` (${ENTRY.kept})` : ""}: save the pack to keep it.`;
  save.push(el("button", { type: "button", id: "savepack", textContent: "Save pack", title: "One file with these sources, the takes and the import answers: the real copy", onclick: () => savePack() }),
    el("button", { type: "button", id: "deletepack", textContent: "Delete from this browser", title: "Removes this pack and its drafts from this browser. A saved pack file is not touched", onclick: () => deletePack() }),
    ...(ENTRY.kept === NOT_KEPT ? [el("button", { type: "button", id: "keephere", textContent: "Keep in this browser", title: "Keeps this pack and any you open later in this browser, until you delete them", onclick: async () => { const takes = packTakes(); if (takes.length > MAX_TAKES) { toast(`A pack holds at most ${MAX_TAKES} takes; this one has ${takes.length}. Delete some first.`, 8000); return; } try { localStorage.setItem(KEEP, "yes"); } catch (_) {} const ent = ENTRY; ent.kept = await keepPack(packDoc(ent, takes, madeWith())); if (ENTRY === ent) renderSteps(); } })] : []),
    el("p", { className: "mute small", id: "keptwords", textContent: keptWords }));
  box.replaceChildren(el("div", { className: "row" }, el("label", { className: "pick" }, "Steps by ", by), el("label", { className: "pick" }, "from ", from), el("label", { className: "pick" }, "to ", to)), el("p", { className: "mute small", textContent: words }), ...refused, ...save);
}
// The engine's take for the step and window asked for; its shapers' steps replace the take's own.
function setSteps(by, from, to) {
  try {
    const got = cmd("take.blank", { sources: DOC.shapers.map((x) => ({ id: x.source })), by, from, to }), next = new Map(got.take.shapers.map((x) => [x.source, x]));
    const ops = DOC.shapers.flatMap((x) => { const n = next.get(x.source); return n ? ["bucket", "from", "to", "fields"].map((k) => ({ op: "replace", path: `/shapers/@${x.id}/${k}`, value: n[k] })) : []; });
    return edit(ops, `Steps by ${by}, ${from} to ${to} (${got.steps.toLocaleString("en")} steps)`);
  } catch (e) { toast(`Not changed: ${e.message}`, 8000); renderSteps(); return false; }
}
function renderCatalogue() {
  if (blind()) { $("catalogue").replaceChildren(el("p", { className: "mute small", textContent: "Fields are hidden while values are hidden." })); return; }
  const layerIds = new Set((DOC.layers || []).map((l) => l.id));
  const groups = DOC.shapers.map((sh) => ({ name: sh.id, kind: sh.kind, source: sh.source, hint: `${sh.kind} from source ${sh.source}`, fields: FIELD_LIST.filter((f) => f.name.startsWith(`${sh.id}.`)) }));
  groups.push({ name: "Derived", kind: "take", hint: "Fields the take derives", fields: FIELD_LIST.filter((f) => !f.name.includes(".") && !layerIds.has(f.name)) });
  const shown = groups.filter((g) => g.fields.length);
  // Each source's other variables sit under the last of its groups; a source of the pack the
  // take does not read yet has a group of its own.
  const boxes = shown.map((g) => {
    const box = el("div", { className: "group" });
    const list = el("div");
    const src = srcById(g.source);
    const head = el("button", { type: "button", title: src ? `${g.hint}: ${src.title}. ${src.provider}. ${src.licence}.` : g.hint }, el("span", { textContent: g.name }), el("span", { className: "kind", textContent: g.kind }));
    head.setAttribute("aria-expanded", "true");
    head.addEventListener("click", () => { list.hidden = !list.hidden; head.setAttribute("aria-expanded", String(!list.hidden)); });
    for (const f of g.fields) {
      const adds = (f.voices == null ? [["notes", "+ notes", "as notes: one voice, struck each step"], ["drone", "+ drone", "as a drone: a held tone that follows it"]] : [["notes", "+ layer", "as a layer, laid down on its own track"]]).map(([as, text, how]) => {
        const add = el("button", { type: "button", textContent: text, title: `Add ${how}` });
        add.setAttribute("aria-label", `Add ${f.name} ${how}`);
        add.addEventListener("click", () => addLayer(f.name, as));
        return add;
      });
      list.append(el("div", { className: "field" }, el("span", { textContent: f.name.replace(`${g.name}.`, ""), title: `${f.name}: ${f.voices == null ? "one value per step" : `${f.voices} voices`}` }), ...adds));
    }
    box.append(head);
    if (src && shown.find((x) => x.source === g.source) === g) box.append(el("p", { className: "prov", textContent: `${src.provider.split(" (")[0]} · ${src.first_date.slice(0, 4)} to ${src.last_date.slice(0, 4)} · ${src.licence}` }));
    box.append(list);
    const r = g.source && shown.findLast((x) => x.source === g.source) === g && PACK.find((x) => x.descriptor.id === g.source), more = r && moreBox(r);
    if (more) box.append(more);
    return box;
  });
  for (const r of PACK.filter((x) => !shown.some((g) => g.source === x.descriptor.id))) {
    const more = moreBox(r); if (!more) continue;
    boxes.splice(-1, 0, el("div", { className: "group" }, el("p", { className: "ghead", textContent: r.descriptor.id }), more));
  }
  $("catalogue").replaceChildren(...boxes);
}
function renderLayers() {
  const ls = DOC.layers || [];
  $("laycount").textContent = ls.length ? `${ls.filter((l) => l.loaded).length} of ${ls.length} loaded` : "";
  if (!ls.length) { $("layers").replaceChildren(el("p", { className: "mute small", textContent: "This take has no layers yet: add one from the catalogue." })); return; }
  $("layers").replaceChildren(...ls.map((l, k) => {
    const sel = l.id === selLayer, color = layerColor(l);
    const box = el("div", { className: `layer${sel ? " sel" : ""}${l.loaded ? "" : " off"}` });
    const cb = el("input", { type: "checkbox", checked: l.loaded, title: "On: loaded on the lay-down. Off: unloaded; its tracks keep their settings." });
    cb.setAttribute("aria-label", `Load ${l.name || l.id} on the lay-down`);
    cb.addEventListener("change", () => setLayer(l, "loaded", cb.checked, `${l.name || l.id} ${cb.checked ? "loaded on the lay-down" : "unloaded"}`));
    const name = el("button", { type: "button", className: "name", textContent: l.name || l.id });
    name.setAttribute("aria-pressed", String(sel));
    name.addEventListener("click", () => { selLayer = l.id; const tr = DOC.tracks.find((t) => t.layer === l.id); if (tr) selTrack = tr.id; renderAll(); });
    const sw = el("span", { className: "sw" }); sw.style.background = color; sw.setAttribute("aria-hidden", "true");
    box.append(el("div", { className: "head" }, cb, sw, name, el("span", { className: "steps", textContent: stepWords(l) })));
    try {
      const svg = sv("svg", { class: "spark", viewBox: "0 0 260 28", preserveAspectRatio: "none", role: "img", "aria-label": `${l.name || l.id} after ${stepWords(l)}` });
      svg.append(sv("path", { d: pathOf(medianRow(view(l.id)), 260, 28), fill: "none", stroke: color, "stroke-width": "1.5", "vector-effect": "non-scaling-stroke" }));
      box.append(svg);
    } catch (_) { /* a hidden field in blind mode */ }
    if (sel) {
      const dup = el("button", { type: "button", textContent: "Duplicate", title: "Copy the layer, with its tracks, to try another transform beside it" });
      dup.addEventListener("click", () => duplicateLayer(l));
      const rm = el("button", { type: "button", textContent: "Remove", title: "Take the layer and its tracks out of the take (Undo brings them back)" });
      rm.setAttribute("aria-label", `Remove ${l.name || l.id}`);
      rm.addEventListener("click", () => removeLayer(l));
      box.append(el("div", { className: "acts" }, dup, rm, el("span", { className: "mute small", textContent: l.loaded ? "on the lay-down" : "not loaded" })));
    }
    return box;
  }));
}
// The styling dock: Transform, Sound or Harmony, one at a time (keys 1, 2, 3); Expand
// (D) widens it to a third of the screen. A way of looking, kept in this browser, not the take.
const DOCK = (() => { try { return { sec: "transform", wide: false, ...JSON.parse(localStorage.getItem("sg.studio.dock") || "{}") }; } catch (_) { return { sec: "transform", wide: false }; } })();
const DSECS = ["transform", "sound", "harmony"];
function showDock(sec, focus) {
  if (!DSECS.includes(sec)) return;
  DOCK.sec = sec; try { localStorage.setItem("sg.studio.dock", JSON.stringify(DOCK)); } catch (_) { /* private mode */ }
  for (const k of DSECS) { const t = $(`dt-${k}`), on = k === sec; t.setAttribute("aria-selected", String(on)); t.tabIndex = on ? 0 : -1; $(`ds-${k}`).hidden = !on; }
  dockHeading();
  if (focus) $(`dt-${sec}`).focus();
}
function setDockWide(on) {
  DOCK.wide = on; try { localStorage.setItem("sg.studio.dock", JSON.stringify(DOCK)); } catch (_) { /* private mode */ }
  document.body.classList.toggle("dockwide", on);
  $("dockwide").setAttribute("aria-expanded", String(on)); $("dockwide").textContent = on ? "Narrow" : "Expand";
  if (DOC && SCORE) renderEda();
}
let resizeT = null;
window.addEventListener("resize", () => { clearTimeout(resizeT); resizeT = setTimeout(() => { DHEAD.j = -2; DHEAD.xs = null; if (DOC && SCORE) { renderEda(); if (MAP && !$("panel-map").hidden) renderMap(true); } }, 150); });
function dockHeading() {
  const l = layerById(selLayer), tr = DOC?.tracks.find((t) => t.id === selTrack);
  const rg = tr && REG.track === tr.id ? (tr.regions || []).find((r) => r.id === REG.id) : null;
  $("dock-h").textContent = DOCK.sec === "harmony" ? "Take harmony" : DOCK.sec === "sound" ? (rg ? `Region: ${rg.name || rg.id} on ${tr.name || tr.id}` : `Track sound${tr ? `: ${tr.name || tr.id}` : ""}`) : `Layer styling${l ? `: ${l.name || l.id}` : ""}`;
}
$("dockwide").addEventListener("click", () => { setDockWide(!DOCK.wide); say(DOCK.wide ? "Styling dock expanded" : "Styling dock narrowed"); });
for (const k of DSECS) $(`dt-${k}`).addEventListener("click", () => showDock(k));
$("docktabs").addEventListener("keydown", (e) => {
  const i = DSECS.indexOf(DOCK.sec);
  if (e.key === "ArrowRight" || e.key === "ArrowLeft") { e.preventDefault(); showDock(DSECS[(i + (e.key === "ArrowRight" ? 1 : 2)) % 3], true); }
});
// ---- The bottom pane: EDA, Drums, Drones (keys 4, 5, 6) ------------------------------
// The choice is the page's, kept in localStorage, never in the take.
const PANES = ["eda", "drums", "drones"], PANE_EL = { eda: "eda", drums: "drumspane", drones: "dronespane" };
let PANE = (() => { try { const p = localStorage.getItem("sg.studio.pane"); return PANES.includes(p) ? p : "eda"; } catch (_) { return "eda"; } })();
function showPane(p, focus) {
  if (!PANES.includes(p)) return;
  PANE = p; try { localStorage.setItem("sg.studio.pane", p); } catch (_) { /* private mode */ }
  for (const k of PANES) { const t = $(`pt-${k}`), on = k === p; t.setAttribute("aria-selected", String(on)); t.tabIndex = on ? 0 : -1; $(PANE_EL[k]).hidden = !on; }
  if (p === "eda" && DOC && SCORE) renderEda();
  if (p === "drums") renderDrums();
  if (p === "drones") renderDrones();
  if (focus) $(`pt-${p}`).focus();
}
for (const k of PANES) $(`pt-${k}`).addEventListener("click", () => showPane(k));
$("panetabs").addEventListener("keydown", (e) => {
  const i = PANES.indexOf(PANE);
  if (e.key === "ArrowRight" || e.key === "ArrowLeft") { e.preventDefault(); showPane(PANES[(i + (e.key === "ArrowRight" ? 1 : 2)) % 3], true); }
});
// The Drums pane: the selected drum track's pattern; "Add a drum track" when there is none.
// Every toggle is one op on the row's steps (one Undo); the grid names no drum (kit.json does).
const DRUMS = { track: null, focus: null, row: null, from: null };
const drumTracks = () => (DOC?.tracks || []).filter((t) => t.emitter.type === "drums");
// A drum track's kit (the first in kit.json where the take names none), and the drums that kit has.
const kitOf = (em) => em.kit ?? KIT.kits?.[0]?.id;
const drumsOf = (em) => KIT.drums.filter((d) => !d.kits || d.kits.includes(kitOf(em)));
// The kit an auditioned drum plays from: none for a drum every kit shares.
const kitFor = (em, drum) => (em?.kit && !KIT.drums.find((d) => d.id === drum)?.shared ? { kit: em.kit } : {});
const drumLabel = (r) => KIT.drums.find((x) => x.id === r.drum)?.label || r.drum;
function cellRate() {
  // The cell nearest 0.125 s at the take's pace, from 16 a step to 8 steps.
  const sp = DOC.clock.step_seconds, opts = [{ per_step: 16 }, { per_step: 8 }, { per_step: 4 }, { per_step: 2 }, { steps: 1 }, { steps: 2 }, { steps: 4 }, { steps: 8 }];
  const dur = (c) => (c.per_step ? sp / c.per_step : sp * c.steps);
  return opts.reduce((a, c) => (Math.abs(Math.log(dur(c) / 0.125)) < Math.abs(Math.log(dur(a) / 0.125)) ? c : a));
}
function addDrumTrack() {
  const d = KIT.default; if (!d) return;
  const used = new Set(DOC.tracks.map((t) => t.id)); let k = 1; while (used.has(`drums${k}`)) k++;
  const id = `drums${k}`, cell = cellRate(), em = { type: "drums", rows: structuredClone(d.rows) };
  if (d.length !== 16) em.length = d.length;
  if (!(cell.steps === 1)) em.cell = cell;
  if (edit([{ op: "add", path: "/tracks/-", value: { id, name: k > 1 ? `${d.name} ${k}` : d.name, kind: "kit", emitter: em } }], `drum track added`)) { DRUMS.track = id; selTrack = id; renderAll(); }
}
function renderDrums() {
  const box = $("drumspane"), h = el("h2", { id: "drums-h", textContent: "Drums" });
  if (!KIT.default) { box.replaceChildren(h, el("p", { className: "mute", textContent: "No drum kit is loaded." })); return; }
  const dts = drumTracks();
  if (!dts.length) {
    const add = el("button", { type: "button", className: "primary", textContent: "Add a drum track" });
    add.addEventListener("click", addDrumTrack);
    box.replaceChildren(h, el("p", { className: "mute small", textContent: "A drum pattern repeats on the take's clock; layers can then set its accent, decay, hit chance and tuning." }), add);
    return;
  }
  const tr = dts.find((t) => t.id === (selTrack && dts.some((x) => x.id === selTrack) ? selTrack : DRUMS.track)) || dts[0];
  DRUMS.track = tr.id;
  const em = tr.emitter, len = em.length ?? 16, path = `/tracks/@${tr.id}/emitter/rows`;
  // Two rows of one drum get a number, so every cell's name is its own.
  const rows = em.rows.map((r, i) => { const l = drumLabel(r), n = em.rows.filter((x) => drumLabel(x) === l).length, k = em.rows.slice(0, i + 1).filter((x) => drumLabel(x) === l).length; return { ...r, label: n > 1 ? `${l} ${k}` : l }; });
  const grid = stepGrid({
    rows, length: len, label: `${tr.name || tr.id} pattern`, focus: DRUMS.focus, color: trackColor(tr, DOC.tracks.indexOf(tr)),
    onSteps: (id, steps, words, j) => { const a = document.activeElement?.id || ""; DRUMS.focus = [id, j ?? (Number(a.split("-").pop()) || 0)]; edit([{ op: "replace", path: `${path}/@${id}/steps`, value: steps }], words); restoreGrid(); },
    onName: (id) => { const r = em.rows.find((x) => x.id === id); if (r) hearDrum(r); },
    onFocusCell: (id, j) => { DRUMS.focus = [id, j]; },
    onMute: (id) => { const r = em.rows.find((x) => x.id === id); edit([r.mute ? { op: "remove", path: `${path}/@${id}/mute` } : { op: "add", path: `${path}/@${id}/mute`, value: true }], `${drumLabel(r)} ${r.mute ? "unmuted" : "muted"}`); restoreGrid(); },
    onEsc: () => { const c = [...document.querySelectorAll(".vchip")].find((x) => x.getAttribute("aria-label") === DRUMS.from); (c || $("pt-drums")).focus(); },
    onWhere: () => { const j = drumCellAt(nowT(), tr); say(j == null ? `Step ${SCORE.bars[barAt(nowT())]?.label ?? ""}: outside the drum regions` : `Cell ${j + 1} of ${len}, beat ${Math.floor(j / 4) + 1}, step ${SCORE.bars[barAt(nowT())]?.label ?? ""}`); },
    onFocusRow: (id) => { if (DRUMS.row === id) return; DRUMS.row = id; const old = $("drumspane").querySelector(".rowstrip"); old?.replaceWith(rowStrip(tr, em)); },
  });
  const sp = DOC.clock.step_seconds, c = em.cell || { steps: 1 }, cellS = c.per_step ? sp / c.per_step : sp * c.steps;
  const ep = `/tracks/@${tr.id}/emitter`, setEm = (patch, words) => { const e2 = { ...structuredClone(em), ...patch }; if (e2.length === 16) delete e2.length; if (e2.cell && e2.cell.steps === 1) delete e2.cell; return edit([{ op: "replace", path: ep, value: e2 }], `${tr.name || tr.id}: ${words}`); };
  // Length: shortening keeps the left cells, lengthening adds rests; one edit, one Undo.
  const relen = (n) => { n = Math.max(1, Math.min(64, n)); if (n !== len) setEm({ length: n, rows: em.rows.map((r) => ({ ...r, steps: (r.steps + ".".repeat(64)).slice(0, n) })) }, `${n} cells`); };
  const lenSeg = picker(`${tr.name || tr.id} pattern length`, [8, 16, 32].map((n) => ({ value: n, label: String(n) })), [8, 16, 32].includes(len) ? len : null, relen, { kind: "seg" });
  const minus = el("button", { type: "button", textContent: "−", disabled: len <= 1 }), plus = el("button", { type: "button", textContent: "+", disabled: len >= 64 });
  minus.setAttribute("aria-label", "One cell fewer"); plus.setAttribute("aria-label", "One cell more");
  minus.addEventListener("click", () => relen(len - 1)); plus.addEventListener("click", () => relen(len + 1));
  // One cell: only rates whose cell lasts 0.05 to 1 s at the take's pace.
  const rates = [{ per_step: 16 }, { per_step: 8 }, { per_step: 4 }, { per_step: 2 }, { steps: 1 }, { steps: 2 }, { steps: 4 }, { steps: 8 }]
    .map((q) => ({ q, d: q.per_step ? sp / q.per_step : sp * q.steps })).filter((x) => x.d >= 0.05 - 1e-9 && x.d <= 1 + 1e-9);
  if (!rates.length) rates.push({ q: c, d: cellS }); // a very slow or fast clock: the cell it has
  const rk = (q) => (q.per_step ? `p${q.per_step}` : `s${q.steps}`);
  const cellSeg = picker(`${tr.name || tr.id} one cell`, rates.map(({ q, d }) => ({ value: rk(q), label: q.per_step ? `${q.per_step} a step` : q.steps === 1 ? "1 step" : `${q.steps} steps`, hint: `${d.toFixed(3).replace(/0+$/, "").replace(/\.$/, "")} s a cell` })), rk(c), (v) => { const q = rates.find((x) => rk(x.q) === v)?.q; if (q) setEm({ cell: q }, `one cell ${q.per_step ? `${q.per_step} a step` : `${q.steps} step${q.steps > 1 ? "s" : ""}`}`); }, { kind: "seg" });
  const starters = el("div", { className: "row" }, ...(KIT.starters || []).map((st) => { const b = el("button", { type: "button", textContent: st.label }); b.addEventListener("click", () => setEm({ rows: em.rows.map((r) => ({ ...r, steps: st.rows[r.drum] != null ? (st.rows[r.drum] + ".".repeat(64)).slice(0, len) : r.steps })) }, `starter ${st.label}`)); return b; }));
  const clear = el("button", { type: "button", textContent: "Clear" }); clear.addEventListener("click", () => setEm({ rows: em.rows.map((r) => ({ ...r, steps: ".".repeat(len) })) }, "pattern cleared"));
  starters.append(clear);
  const info = el("p", { className: "mute small", id: "drumsinfo", textContent: `${len} cells · ${(len * cellS).toFixed(1)} s · ${c.per_step ? `${+(len / c.per_step).toFixed(2)} steps` : `${len * c.steps} steps`} a pattern` });
  // Another kit keeps the pattern; a row whose drum it lacks takes the drum kit.json names instead.
  const setKit = (k) => {
    const has = drumsOf({ kit: k }), swap = (r) => (has.some((d) => d.id === r.drum) ? r : { ...r, drum: KIT.drums.find((d) => d.id === r.drum)?.else ?? has[0].id }), moved = em.rows.filter((r) => swap(r) !== r);
    const e2 = { ...structuredClone(em), kit: k, rows: em.rows.map(swap) }; if (k === KIT.kits[0].id) delete e2.kit;
    edit([{ op: "replace", path: ep, value: e2 }], `${tr.name || tr.id}: kit ${KIT.kits.find((x) => x.id === k).label}${moved.length ? `; ${moved.map((r) => `${drumLabel(r)} is now ${drumLabel(swap(r))}`).join(", ")}` : ""}`);
  };
  const kits = KIT.kits?.length > 1 ? [el("span", { className: "mute small", textContent: "Kit" }), picker(`${tr.name || tr.id} kit`, KIT.kits.map((k) => ({ value: k.id, label: k.label, hint: k.hint })), kitOf(em), setKit, { kind: "seg" })] : [];
  const head = el("div", { className: "drumshead" }, ...kits, el("span", { className: "mute small", textContent: "Length" }), lenSeg, minus, el("output", { className: "mono", textContent: String(len) }), plus, el("span", { className: "mute small", textContent: "One cell" }), cellSeg);
  // The playhead column: one aria-hidden marker the frame loop moves; no cell redraws.
  const scroll = el("div", { className: "sg-scroll" }, grid, el("div", { className: "sg-play", "aria-hidden": "true" }));
  box.replaceChildren(h, head, info, starters, scroll, rowStrip(tr, em));
  DHEAD.j = -2; DHEAD.xs = null; placeDrumHead(nowT());
}
// The Row strip: the row holding the grid's focus: its drum, level, pan, mute, Hear,
// Remove; and + Row.
function rowStrip(tr, em) {
  const r = em.rows.find((x) => x.id === DRUMS.row) || em.rows[0], path = `/tracks/@${tr.id}/emitter/rows`, rp = `${path}/@${r.id}`;
  const lbl = drumLabel(r), put = (key, v, def, words) => edit([v === def ? (key in r ? { op: "remove", path: `${rp}/${key}` } : null) : { op: key in r ? "replace" : "add", path: `${rp}/${key}`, value: v }].filter(Boolean), `${lbl}: ${words}`);
  const drum = picker(`${lbl} row drum`, drumsOf(em).map((d) => ({ value: d.id, label: d.label, hint: d.hint })), r.drum, (v) => edit([{ op: "replace", path: `${rp}/drum`, value: v }], `row is now ${KIT.drums.find((d) => d.id === v)?.label || v}`), { kind: "seg" });
  const rng = (label, v, lo, hi, st, words, write) => { const x = el("input", { type: "range", min: String(lo), max: String(hi), step: String(st), value: String(v) }); x.setAttribute("aria-label", `${lbl} ${label.toLowerCase()}`); x.setAttribute("aria-valuetext", words(v)); const o = el("output", { className: "mono", textContent: words(v) }); x.addEventListener("input", () => { o.textContent = words(Number(x.value)); x.setAttribute("aria-valuetext", o.textContent); }); x.addEventListener("change", () => write(Number(x.value))); return el("label", { className: "rng" }, el("span", { textContent: label }), o, x); };
  const dbw = (x) => `${x > 0 ? "+" : x < 0 ? "−" : ""}${Math.abs(x)} dB`, panw = (x) => (Math.abs(x) < 0.01 ? "centre" : `${Math.round(Math.abs(x) * 100)}% ${x < 0 ? "left" : "right"}`);
  const lvl = rng("Level", r.level_db ?? 0, -24, 6, 1, dbw, (x) => put("level_db", x, 0, `level ${dbw(x)}`));
  const pan = rng("Pan", r.pan ?? 0, -1, 1, 0.05, panw, (x) => put("pan", Math.round(x * 100) / 100, 0, `pan ${panw(x)}`));
  const mute = el("button", { type: "button", textContent: r.mute ? "Unmute" : "Mute" }); mute.setAttribute("aria-pressed", String(!!r.mute));
  mute.addEventListener("click", () => put("mute", !r.mute, false, r.mute ? "unmuted" : "muted"));
  const hear = el("button", { type: "button", textContent: "Hear" }); hear.addEventListener("click", () => hearDrum(r));
  const rm = el("button", { type: "button", textContent: "Remove", disabled: em.rows.length <= 1 });
  rm.addEventListener("click", () => { DRUMS.row = null; edit([{ op: "remove", path: rp }], `${lbl} row removed`); });
  const free = drumsOf(em).find((d) => !em.rows.some((x) => x.drum === d.id)) || drumsOf(em)[0];
  const add = el("button", { type: "button", textContent: "+ Row", disabled: em.rows.length >= 8 || !free });
  add.addEventListener("click", () => { const used = new Set(em.rows.map((x) => x.id)); let id = free.id, k = 2; while (used.has(id)) id = `${free.id}${k++}`; DRUMS.row = id; edit([{ op: "add", path: `${path}/-`, value: { id, drum: free.id, steps: ".".repeat(em.length ?? 16) } }], `${free.label} row added`); });
  return el("div", { className: "card full rowstrip" }, el("h3", { textContent: `Row: ${lbl}` }), drum, lvl, pan, el("div", { className: "row" }, mute, hear, rm, add));
}
async function hearDrum(r) {
  const em = drumTracks().find((t) => t.id === DRUMS.track)?.emitter;
  try { await ensureAudio(); if (em?.kit) await ASSETS.ensure(["kit"]); if (!GRAPH) makePlayer(); if (CTX.state !== "running") await CTX.resume(); GRAPH.hit({ drum: r.drum, ...kitFor(em, r.drum), amp: 10 ** (((r.level_db ?? 0) - 6) / 20), decay: 0.15, tune: 0, pan: r.pan ?? 0 }, CTX.currentTime + 0.03); }
  catch (e) { toast(`Not heard: ${e.message}`); }
}
// Where the playhead is in the pattern: the cell under song time t (regions ignored here: the
// marker shows the plain repeat).
function drumCellAt(t, tr) {
  const em = tr.emitter, k = barAt(t), bar = SCORE.bars[k]; if (!bar) return 0;
  // The pattern restarts where the track's region changes, as the engine does;
  // outside every region the track is silent and no cell is lit.
  let k0 = 0;
  if ((tr.regions || []).length) {
    const idx = (l) => SCORE.bars.findIndex((b) => b.label === l);
    const r = tr.regions.find((x) => { const a = idx(x.from), z = idx(x.to); return a >= 0 && a <= k && k <= z; });
    if (!r) return null;
    k0 = idx(r.from);
  }
  const len = em.length ?? 16, c = em.cell || { steps: 1 }, sp = DOC.clock.step_seconds, rel = k - k0;
  const cell = c.per_step ? rel * c.per_step + Math.min(c.per_step - 1, Math.max(0, Math.floor((t - bar.t) / (sp / c.per_step)))) : Math.floor(rel / c.steps);
  return ((cell % len) + len) % len;
}
// The column marker moves only when the cell changes; positions are read once per draw, never
// after a style write in the same frame.
const DHEAD = { j: -2, xs: null };
function placeDrumHead(t) {
  if ($("panel-studio")?.hidden) return;
  const m = document.querySelector("#drumspane .sg-play"), tr = DOC?.tracks.find((x) => x.id === DRUMS.track);
  if (!m || !tr || tr.emitter.type !== "drums") return;
  const j = drumCellAt(t, tr);
  if (j === DHEAD.j) return;
  DHEAD.j = j;
  if (j == null) { m.hidden = true; return; }
  if (!DHEAD.xs) DHEAD.xs = Array.from({ length: tr.emitter.length ?? 16 }, (_, q) => { const c = document.getElementById(`dg-${tr.emitter.rows[0].id}-${q}`); return c ? [c.offsetLeft, c.offsetWidth] : null; });
  const x = DHEAD.xs[j]; if (!x) return;
  m.hidden = false; m.style.left = `${x[0] - 2}px`; m.style.width = `${x[1] + 4}px`;
}
function restoreGrid() { setTimeout(() => { const f = document.activeElement; if (f && f !== document.body && $("drumspane").contains(f)) return; const id = DRUMS.focus ? `dg-${DRUMS.focus[0]}-${DRUMS.focus[1]}` : null; (id && document.getElementById(id))?.focus(); }, 0); }
// The Drones pane (spec 1.4 and 6): the bed (moved from Harmony), breathing, following,
// and every held track in one list. The bed strip edits every bed track in one edit.
const SWAYS = [0, 8, 16, 32, 64];
function renderDrones() {
  const box = $("dronespane"); if (!DOC) return;
  const h = DOC.harmony, kids = [el("h2", { textContent: "Drones" })];
  const bedNow = DOC.tracks.filter((t) => BED.test(t.id)).map((t) => Number(BED.exec(t.id)[1])).sort((x, y) => x - y).join(",");
  const beds = picker("Drone bed", BEDS.map(([v, l]) => ({ value: v, label: l, hint: v ? "Held tones under the whole take, at the root an octave down" : "No bed" })), bedNow, (v) => setBed(v), { kind: "seg" });
  kids.push(el("p", { className: "small mute", textContent: "Bed" }), beds);
  const bedTr = DOC.tracks.filter((t) => BED.test(t.id));
  if (bedTr.length) {
    const lvl = bedTr[0].emitter.level?.fixed ?? 0.06, br = bedTr[0].emitter.bright?.fixed ?? 1;
    const sl = (label, v, lo, hi, st, words, write) => { const r = el("input", { type: "range", min: String(lo), max: String(hi), step: String(st), value: String(v) }); r.setAttribute("aria-label", `Drone bed ${label.toLowerCase()}`); r.setAttribute("aria-valuetext", words(v)); const o = el("output", { className: "mono", textContent: words(v) }); r.addEventListener("input", () => { o.textContent = words(Number(r.value)); r.setAttribute("aria-valuetext", o.textContent); }); r.addEventListener("change", () => write(Number(r.value))); return el("label", { className: "rng" }, el("span", { textContent: label }), o, r); };
    kids.push(sl("Level", lvl, 0, 0.3, 0.01, (x) => fmtAxis(x), (x) => edit(bedTr.map((t) => ({ op: "replace", path: `/tracks/@${t.id}/emitter/level`, value: { fixed: x } })), `drone bed level ${fmtAxis(x)}`)),
      sl("Brightness", br, 0, 1, 0.05, (x) => `${Math.round(300 * 16 ** x)} Hz`, (x) => edit(bedTr.map((t) => ({ op: t.emitter.bright ? "replace" : "add", path: `/tracks/@${t.id}/emitter/bright`, value: { fixed: x } })), `drone bed brightness ${Math.round(300 * 16 ** x)} Hz`)));
  }
  const fol = el("button", { type: "button", textContent: "Drones follow the root", title: "When the root moves, other drones move to the nearest note of the new root" });
  fol.setAttribute("aria-pressed", String(FOLLOW)); fol.addEventListener("click", () => { FOLLOW = !FOLLOW; try { localStorage.setItem("sg.studio.follow", FOLLOW ? "1" : "0"); } catch (_) { /* private mode */ } renderDrones(); say(FOLLOW ? "Drones follow the root" : "Drones stay put"); });
  kids.push(el("div", { className: "row" }, fol));
  const holds = DOC.tracks.filter((t) => t.emitter.type === "hold"), all = holds.length && holds.every((t) => t.emitter.follow);
  const fc = el("button", { type: "button", textContent: "Drones follow the chords", disabled: !holds.length || !!h.changes, title: "Each drone moves with the chord's root" });
  fc.setAttribute("aria-pressed", String(!!all));
  fc.addEventListener("click", () => edit(holds.map((t) => ({ op: "follow" in t.emitter ? "replace" : "add", path: `/tracks/@${t.id}/emitter/follow`, value: !all })), all ? "drones hold their notes" : "drones follow the chords"));
  kids[kids.length - 1].append(fc);
  // Breathing: the level dips by up to the depth at mid-period, on the take's clock.
  if (holds.length) {
    const cur = holds[0].emitter.sway, same = holds.every((t) => JSON.stringify(t.emitter.sway ?? null) === JSON.stringify(cur ?? null));
    const setSway = (w, words) => edit(holds.map((t) => (w ? { op: t.emitter.sway ? "replace" : "add", path: `/tracks/@${t.id}/emitter/sway`, value: w } : t.emitter.sway ? { op: "remove", path: `/tracks/@${t.id}/emitter/sway` } : null)).filter(Boolean), words);
    kids.push(el("p", { className: "small mute", textContent: "Breathing" }),
      picker("Drone breathing", SWAYS.map((n) => ({ value: n, label: n ? `${n} steps` : "Off", hint: n ? `The level dips and returns every ${n} steps (${(n * DOC.clock.step_seconds).toFixed(1)} s)` : "Steady" })), same ? (cur ? cur.steps : 0) : -1,
        (n) => setSway(n ? { steps: n, depth: cur?.depth ?? 0.5 } : null, n ? `drones breathe every ${n} steps` : "drones steady"), { kind: "seg" }));
    if (cur && same) {
      const r = el("input", { type: "range", min: "0.05", max: "1", step: "0.05", value: String(cur.depth) }); r.setAttribute("aria-label", "Breathing depth"); r.setAttribute("aria-valuetext", `${Math.round(cur.depth * 100)} percent`);
      const o = el("output", { className: "mono", textContent: `${Math.round(cur.depth * 100)}%` });
      r.addEventListener("input", () => { o.textContent = `${Math.round(Number(r.value) * 100)}%`; r.setAttribute("aria-valuetext", `${o.textContent.replace("%", " percent")}`); });
      r.addEventListener("change", () => setSway({ steps: cur.steps, depth: Number(r.value) }, `breathing depth ${Math.round(Number(r.value) * 100)}%`));
      kids.push(el("label", { className: "rng" }, el("span", { textContent: "Depth" }), o, r));
    }
  }
  // The list: every held track, its note (− and + a semitone), what it follows and its breathing.
  const list = el("ul", { className: "dronelist", role: "list" });
  for (const t of holds) {
    const em = t.emitter, nm = t.name || t.id, words = `${nm}: ${noteName(em.midi)}, ${em.sway ? `breathing over ${em.sway.steps} steps` : "steady"}, ${em.follow ? "follows the chords" : BED.test(t.id) ? "follows the key" : FOLLOW ? "follows the key" : "stays"}`;
    const mv = (d) => { const to = Math.max(12, Math.min(96, em.midi + d)); if (to !== em.midi) edit([{ op: "replace", path: `/tracks/@${t.id}/emitter/midi`, value: to }], `${nm} to ${noteName(to)}`); };
    const dn = el("button", { type: "button", textContent: "−" }), up = el("button", { type: "button", textContent: "+" });
    dn.setAttribute("aria-label", `${nm} a semitone lower`); up.setAttribute("aria-label", `${nm} a semitone higher`);
    dn.addEventListener("click", () => mv(-1)); up.addEventListener("click", () => mv(1));
    const sw = el("span", { className: "sw" }); sw.style.background = trackColor(t, DOC.tracks.indexOf(t)); sw.setAttribute("aria-hidden", "true");
    const li = el("li", { className: "dronerow" }, sw, el("span", { className: "dname", textContent: nm }), el("span", { className: "mono", textContent: noteName(em.midi) }), dn, up, el("span", { className: "mute small", textContent: em.sway ? `${em.sway.steps} steps` : "steady" }), el("span", { className: "mute small", textContent: em.follow ? "chords" : BED.test(t.id) || FOLLOW ? "key" : "stays" }));
    li.setAttribute("aria-label", words);
    list.append(li);
  }
  kids.push(el("h3", { textContent: `Drones (${holds.length})` }), holds.length ? list : el("p", { className: "mute small", textContent: "No drones yet: pick a bed above, or add a field as a drone from the catalogue." }));
  box.replaceChildren(...kids);
}
// A layer read by the measure: what a measure with a gap in it does.
function renderMeasureGap(l) {
  const k = l ? (l.steps || []).findIndex((s) => s.op === "measure") : -1, box = $("measuregap");
  if (k < 0) { box.replaceChildren(); return; }
  const on = l.steps[k].min_count != null, path = `/layers/@${l.id}/steps/${k}/min_count`;
  box.replaceChildren(el("p", { className: "small mute", textContent: "A measure with a gap" }),
    picker(`${l.name || l.id} measure with a gap`, [{ value: "rest", label: "Rests", hint: "Every step of the measure must have a value" }, { value: "use", label: "Uses what is there", hint: "One value is enough" }], on ? "use" : "rest",
      (v) => { if ((v === "use") !== on) edit([v === "use" ? { op: "add", path, value: 1 } : { op: "remove", path }], v === "use" ? "a measure with a gap uses what is there" : "a measure with a gap rests"); }, { kind: "seg" }));
}
// Percentiles: the layer's slice, as two ends. "Stretched" puts the slice before the layer's last
// Fit or Rank, so what is kept fills the whole range; "In place" puts it last, so each kept value
// stays where it was. The whole range (0 to 100) is no slice.
function withSlice(steps, lo, hi, stretch) {
  const rest = steps.filter((s) => s.op !== "slice");
  if (lo <= 0 && hi >= 1) return rest;
  const cut = { op: "slice", above: lo, ...(hi < 1 ? { below: hi } : {}) };
  if (!stretch) return [...rest, cut];
  const k = rest.findLastIndex((s) => s.op === "fit" || s.op === "rank");
  return k < 0 ? [...rest, cut, { op: "fit" }] : [...rest.slice(0, k), cut, ...rest.slice(k)];
}
let STRETCH = true; // kept while the range is whole, where the steps cannot say it
function renderPercentiles(l) {
  const box = $("percentiles");
  if (!l) { box.replaceChildren(); return; }
  const steps = l.steps || [], k = steps.findIndex((s) => s.op === "slice"), cut = k < 0 ? { above: 0 } : steps[k], who = l.name || l.id;
  const stretch = k < 0 ? STRETCH : steps.slice(k + 1).some((s) => s.op === "fit" || s.op === "rank");
  let lo = Math.round(cut.above * 100), hi = Math.round((cut.below ?? 1) * 100);
  const ord = (p) => (p <= 0 ? "lowest" : p >= 100 ? "highest" : p === 50 ? "median" : `${p}${p % 10 === 1 && p !== 11 ? "st" : p % 10 === 2 && p !== 12 ? "nd" : p % 10 === 3 && p !== 13 ? "rd" : "th"} percentile`);
  const words = () => (lo <= 0 && hi >= 100 ? "every value sounds" : `values from the ${ord(lo)} to the ${ord(hi)} sound; the rest rest`);
  const note = el("p", { className: "small mute", textContent: `${words()[0].toUpperCase()}${words().slice(1)}.` });
  const commit = (s = stretch) => setLayer(l, "steps", withSlice(steps, lo / 100, hi / 100, s), `${who}: ${words()}`);
  const end = (label, get, put) => {
    const r = el("input", { type: "range", min: "0", max: "100", step: "1", value: String(get()) }), o = el("output", { className: "mono", textContent: String(get()) });
    r.setAttribute("aria-label", `${who} percentiles ${label.toLowerCase()}`); r.setAttribute("aria-valuetext", ord(get()));
    r.addEventListener("input", () => { put(Number(r.value)); r.value = String(get()); o.textContent = String(get()); r.setAttribute("aria-valuetext", ord(get())); note.textContent = `${words()[0].toUpperCase()}${words().slice(1)}.`; });
    r.addEventListener("change", () => commit());
    return el("label", { className: "rng" }, el("span", { textContent: label }), o, r);
  };
  box.replaceChildren(el("h2", { textContent: "Percentiles" }),
    end("From", () => lo, (x) => { lo = Math.min(x, hi); }), end("To", () => hi, (x) => { hi = Math.max(x, lo); }),
    el("p", { className: "small mute", textContent: "Values kept" }),
    picker(`${who} values kept`, [{ value: true, label: "Stretched", hint: "The values kept fill the whole range" }, { value: false, label: "In place", hint: "Each value kept stays where it was in the range" }], stretch, (s) => { STRETCH = s; if (k >= 0) commit(s); else renderPercentiles(l); }, { kind: "seg" }), note);
}
function renderDock() {
  const l = layerById(selLayer);
  dockHeading();
  $("dockname").textContent = l ? `${l.name || l.id}: ${l.of}` : "No layer selected";
  const cur = l ? presetOf(l) : -1;
  let base = [];
  try { if (l) base = medianRow(view(l.of)); } catch (_) { /* hidden */ }
  $("presets").replaceChildren(...PRESETS.map((p, k) => {
    const off = p.measure && !DOC.clock.measure_steps;
    const b = el("button", { type: "button", title: off ? "Set a measure first (Measure, beside Pace)" : p.hint, disabled: !l || off });
    b.hidden = !!off; // measure transforms show once the take has measures
    b.setAttribute("aria-pressed", String(k === cur)); b.setAttribute("aria-label", `Transform: ${p.name}`);
    const svg = sv("svg", { viewBox: "0 0 120 36", preserveAspectRatio: "none", "aria-hidden": "true" });
    svg.append(sv("path", { d: pathOf(preview(p.steps, base), 120, 36), fill: "none", stroke: k === cur ? "#e8a35c" : "#7fb2d6", "stroke-width": "1.25", "vector-effect": "non-scaling-stroke" }));
    b.append(svg, el("span", { textContent: p.name }));
    b.addEventListener("click", () => applyPreset(k));
    return b;
  }));
  $("tfprev").disabled = $("tfnext").disabled = !l;
  $("chain").textContent = l ? `Chain: ${l.of}${(l.steps || []).map((s) => ` → ${s.op}${s.log ? " (log)" : ""}${s.above != null ? ` ${s.above}` : ""}${s.below != null ? ` to ${s.below}` : ""}${s.window ? ` ${s.window}` : ""}${s.lag ? ` ${s.lag}` : ""}`).join("")} → ${l.id}` : "";
  renderMeasureGap(l);
  renderPercentiles(l);
  renderHarmony();
  renderLevelBars();

}
// ---- Harmony: the dial ------------------------------------------------------
// Outer ring: the twelve roots in fifths order (flats on the flat side). Inner ring: the modes,
// bright to dark, then the two open ones. Each ring is one tab stop: Left and Right step round
// it (Shift steps the root a semitone), Enter or Space picks. Below: a two-octave keyboard, the
// root octave, the drone bed with its level and brightness, and whether drones follow.
const FIFTHS = [0, 7, 2, 9, 4, 11, 6, 1, 8, 3, 10, 5];
const PCNAME = ["C", "D♭", "D", "E♭", "E", "F", "F♯", "G", "A♭", "A", "B♭", "B"];
const DIAL_MODES = ["Lydian", "Major", "Major pentatonic", "Mixolydian", "Dorian", "Natural minor", "Minor pentatonic", "Whole tone", "Root and fifth"];
const HFOCUS = { ring: null, k: null };
function rootFor(pc, from) { let m = from - (from % 12) + pc; if (m - from > 6) m -= 12; if (from - m > 6) m += 12; while (m < 36) m += 12; while (m > 71) m -= 12; return m; }
function scaleWords(root, scale) { return scale.map((q) => PCNAME[(root + q) % 12].replace("♯", " sharp").replace("♭", " flat")).join(", "); }
function renderHarmony() {
  const h = DOC.harmony, box = $("harmony"), wide = DOCK.wide, D = wide ? 360 : 280, c = D / 2, rO = c - 4, rM = c * 0.66, rI = c * 0.34;
  const mi = DIAL_MODES.findIndex((n) => JSON.stringify(MODES.find((m) => m[0] === n)[1]) === JSON.stringify(h.scale));
  const modeName = mi >= 0 ? DIAL_MODES[mi] : "own mode", rootPc = h.root_midi % 12, locked = !!h.changes;
  const svg = sv("svg", { viewBox: `0 0 ${D} ${D}`, class: "dial", width: String(D), height: String(D) });
  const arc = (r0, r1, a0, a1) => { const p = (r, a) => `${(c + r * Math.sin(a)).toFixed(2)} ${(c - r * Math.cos(a)).toFixed(2)}`; return `M${p(r1, a0)} A${r1} ${r1} 0 0 1 ${p(r1, a1)} L${p(r0, a1)} A${r0} ${r0} 0 0 0 ${p(r0, a0)} Z`; };
  const ring = (id, label, items, cur, pick, r0, r1, step) => {
    const g = sv("g", { role: "radiogroup", "aria-label": label, class: `ring ring-${id}` }), n = items.length, w = (2 * Math.PI) / n;
    const nodes = items.map((it, k) => {
      const on = k === cur, a0 = k * w - w / 2, a1 = a0 + w;
      const wg = sv("g", { role: "radio", "aria-checked": String(on), "aria-label": `${it.aria}${on ? ", picked" : ""}, ${k + 1} of ${n}`, tabindex: (HFOCUS.ring === id ? HFOCUS.k === k : on || (cur < 0 && k === 0)) ? "0" : "-1", class: `wedge${on ? " on" : ""}${it.near ? " near" : ""}${locked && id === "mode" ? " locked" : ""}` });
      wg.append(sv("path", { d: arc(r0, r1, a0, a1) }));
      const am = (a0 + a1) / 2, rr = (r0 + r1) / 2, t = sv("text", { x: (c + rr * Math.sin(am)).toFixed(1), y: (c - rr * Math.cos(am) + 4).toFixed(1), "text-anchor": "middle" });
      const lines = String(it.label).split("|");
      if (lines.length === 1) t.textContent = it.label;
      else { t.setAttribute("y", (c - rr * Math.cos(am) - 1).toFixed(1)); lines.forEach((ln, q) => { const ts = sv("tspan", { x: t.getAttribute("x"), dy: q ? "11" : "0" }); ts.textContent = ln; t.append(ts); }); }
      wg.append(t);
      wg.addEventListener("click", () => { HFOCUS.ring = id; HFOCUS.k = k; pick(k); });
      return wg;
    });
    g.append(...nodes);
    g.addEventListener("keydown", (e) => {
      const k = nodes.indexOf(document.activeElement); if (k < 0) return;
      let j = null;
      if (e.key === "ArrowRight" || e.key === "ArrowDown") j = step && e.shiftKey ? step(k, 1) : (k + 1) % n;
      else if (e.key === "ArrowLeft" || e.key === "ArrowUp") j = step && e.shiftKey ? step(k, -1) : (k + n - 1) % n;
      else if (e.key === "Enter" || e.key === " ") { e.preventDefault(); e.stopPropagation(); HFOCUS.ring = id; HFOCUS.k = k; pick(k); return; }
      if (j == null) return;
      e.preventDefault(); e.stopPropagation();
      nodes[k].setAttribute("tabindex", "-1"); nodes[j].setAttribute("tabindex", "0"); nodes[j].focus(); HFOCUS.ring = id; HFOCUS.k = j;
    });
    g.dataset.roving = "";
    return g;
  };
  const ri = FIFTHS.indexOf(rootPc);
  const roots = FIFTHS.map((pc, k) => ({ label: PCNAME[pc], aria: `${PCNAME[pc].replace("♯", " sharp").replace("♭", " flat")}`, near: Math.abs(((k - ri + 18) % 12) - 6) === 1 }));
  svg.append(ring("root", "Root, in fifths order", roots, ri, (k) => {
    const m = rootFor(FIFTHS[k], h.root_midi); setHarmony(m, null);
    say(`${PCNAME[FIFTHS[k]].replace("♯", " sharp").replace("♭", " flat")} ${modeName}. Notes ${scaleWords(m, h.scale)}.`);
  }, rM, rO, (k, d) => FIFTHS.indexOf((FIFTHS[k] + d + 12) % 12)));
  const short = { "Major pentatonic": "Major|pent.", "Minor pentatonic": "Minor|pent.", "Natural minor": "Minor", "Mixolydian": "Mixo-|lydian", "Whole tone": "Whole|tone", "Root and fifth": "Root|+ 5th" };
  svg.append(ring("mode", locked ? "Mode (set by the take's data)" : "Mode, bright to dark", DIAL_MODES.map((n) => ({ label: short[n] || n, aria: n })), mi, (k) => {
    if (locked) { toast("This take changes mode with a field: the mode is the data's."); return; }
    const sc = MODES.find((m) => m[0] === DIAL_MODES[k])[1]; setHarmony(h.root_midi, sc);
    say(`${PCNAME[rootPc].replace("♯", " sharp").replace("♭", " flat")} ${DIAL_MODES[k]}. Notes ${scaleWords(h.root_midi, sc)}.`);
  }, rI, rM - 2));
  const hub = sv("text", { x: c, y: c - 4, "text-anchor": "middle", class: "hubkey" }); hub.textContent = PCNAME[rootPc];
  const hub2 = sv("text", { x: c, y: c + 14, "text-anchor": "middle", class: "hubmode" }); hub2.textContent = mi >= 0 ? (short[modeName] || modeName).replace("|", " ").replace("- ", "") : "own";
  svg.append(hub, hub2);
  const hear = el("button", { type: "button", textContent: "Hear the scale", title: "The scale up and down, quietly" });
  hear.addEventListener("click", () => hearScale());
  // Keyboard: two octaves from the root's C, scale tones lit with their degree numbers.
  const kb = sv("svg", { viewBox: "0 0 280 44", class: "hkeys", "aria-hidden": "true" }), c0 = h.root_midi - rootPc, cell = 280 / 24;
  for (let k = 0; k < 24; k++) {
    const pc = (c0 + k) % 12, q = (pc - rootPc + 12) % 12, di = h.scale.indexOf(q), black = [1, 3, 6, 8, 10].includes(pc);
    kb.append(sv("rect", { x: (k * cell).toFixed(1), y: black ? 2 : 8, width: (cell - 1).toFixed(1), height: black ? 22 : 28, rx: 2, class: q === 0 ? "kroot" : di >= 0 ? "kscale" : black ? "kblack" : "kwhite" }));
    if (di >= 0) { const t = sv("text", { x: k * cell + cell / 2, y: 43, "text-anchor": "middle" }); t.textContent = String(di + 1); kb.append(t); }
  }
  const oct = Math.floor(h.root_midi / 12) - 1;
  const octs = picker("Root octave", [2, 3, 4].map((o) => ({ value: o, label: String(o), hint: `${PCNAME[rootPc]}${o}` })), oct, (o) => setHarmony(12 * (o + 1) + rootPc, null), { kind: "seg" });
  // The drone set lives in the Drones pane: Harmony keeps one button that opens it.
  const holdsH = DOC.tracks.filter((t) => t.emitter.type === "hold");
  const dbtn = el("button", { type: "button", textContent: `Drones: ${holdsH.length}${holdsH.length ? ` (${holdsH.map((t) => noteName(t.emitter.midi)).join(", ")})` : ""}`, title: "6 · The drone bed, breathing and following: the Drones pane" });
  dbtn.addEventListener("click", () => { showPane("drones"); setTimeout(() => $("dronespane").querySelector("button, input")?.focus(), 0); });
  const kids = [el("div", { className: "dialwrap" }, svg), el("div", { className: "row" }, hear, el("span", { className: "mono", textContent: `${PCNAME[rootPc]} ${modeName}` })), kb,
    el("p", { className: "small mute", textContent: "Root octave" }), octs, el("div", { className: "row" }, dbtn)];
  // The progression: starters, drones following the chords, or the data's changes.
  kids.push(el("p", { className: "small mute", textContent: "Chord progression" }));
  if (locked) {
    const sw = el("button", { type: "button", textContent: "Use my own progression", title: "Swap the data's mode changes for the same progression as blocks you can edit" });
    sw.addEventListener("click", useOwnProgression); kids.push(el("div", { className: "row" }, sw));
  } else {
    const st = progStarters(), cur = JSON.stringify((h.progression || []).map(({ from, root_offset, scale }) => [from, root_offset, scale]));
    kids.push(picker("Progression starters", st.map(([l, p]) => ({ value: l, label: l, hint: p.length ? `${p.length} chords` : "The take's key throughout" })), st.find(([, p]) => JSON.stringify(p.map(({ from, root_offset, scale }) => [from, root_offset, scale])) === cur)?.[0] ?? null,
      (l) => writeProg(st.find((x) => x[0] === l)[1], `progression: ${l}`), { kind: "seg" }));
  }
  kids.push(el("p", { className: "mute small", textContent: locked ? "This take changes mode with a field: the root moves, the modes stay the data's." : `Every pitched track follows: ${PCNAME[rootPc]} ${modeName}.` }));
  box.replaceChildren(...kids);
  // A pick rebuilds the dial; keep keyboard focus on the wedge that was picked.
  // One-shot: focus returns to the wedge just picked after its re-render, then the claim ends, so a
  // later unrelated render never pulls focus back into the dial.
  if (HFOCUS.ring && (document.activeElement === document.body || !document.activeElement)) box.querySelectorAll(`.ring-${HFOCUS.ring} .wedge`)[HFOCUS.k]?.focus();
  HFOCUS.ring = null; HFOCUS.k = null;
}
// The scale up and down at a quiet level (the hub's Hear): no op.
async function hearScale() {
  try {
    await ensureAudio(); if (!GRAPH) makePlayer(); if (CTX.state !== "running") await CTX.resume();
    const h = DOC.harmony, kind = Object.keys(GRAPH.voiceOf)[0], ns = [...h.scale, 12].map((q) => h.root_midi + 12 + q), seq = [...ns, ...ns.slice(0, -1).reverse()], t0 = CTX.currentTime + 0.05;
    seq.forEach((m, k) => GRAPH.note({ t: 0, dur: 0.22, midi: m, vel: 0.4, pan: 0, voice: 0, bar: 0, kind, gain: 0.5 }, t0 + k * 0.2));
  } catch (e) { toast(`Not heard: ${e.message}`); }
}
// ---- Regions --------------------------------------------------------------------
// A track with regions plays only inside them, as clips; each region may mute, set a level, a
// voice and its own key. Made from the loop span or by splitting at the playhead (S).
const REG = { track: null, id: null };
const regIdx = () => new Map(SCORE.bars.map((b, i) => [b.label, i]));
const regionId = (tr) => { const used = new Set((tr.regions || []).map((r) => r.id)); let k = 1; while (used.has(`r${k}`)) k++; return `r${k}`; };
function writeRegions(tr, regs, words) {
  const ix = regIdx(); regs = [...regs].sort((a, b) => (ix.get(a.from) ?? 0) - (ix.get(b.from) ?? 0));
  return edit([{ op: tr.regions ? "replace" : "add", path: `/tracks/@${tr.id}/regions`, value: regs }], `${tr.name || tr.id}: ${words}`);
}
function regionFromLoop() {
  const tr = DOC.tracks.find((t) => t.id === selTrack); if (!tr) return;
  const a = Math.min(loopA, loopB), z = Math.max(loopA, loopB), ix = regIdx();
  // A region end outside the played steps counts as the edge it lies beyond.
  const nb = SCORE.bars.length;
  if ((tr.regions || []).some((r) => { const ra = ix.get(r.from), rz = ix.get(r.to); if (ra == null && rz == null) return false; return !((rz ?? nb - 1) < a || (ra ?? 0) > z); })) { toast("That span overlaps a region on this track."); return; }
  const id = regionId(tr);
  if (writeRegions(tr, [...(tr.regions || []), { id, from: SCORE.bars[a].label, to: SCORE.bars[z].label }], `region from ${SCORE.bars[a].label} to ${SCORE.bars[z].label}`)) { REG.track = tr.id; REG.id = id; renderAll(); }
}
function splitTrackAt(i) {
  const tr = DOC.tracks.find((t) => t.id === selTrack); if (!tr || i <= 0) return;
  const bars = SCORE.bars, ix = regIdx(), regs = [...(tr.regions || [])];
  if (!regs.length) {
    writeRegions(tr, [{ id: "r1", from: bars[0].label, to: bars[i - 1].label }, { id: "r2", from: bars[i].label, to: bars[bars.length - 1].label }], `split at ${bars[i].label}`);
    return;
  }
  const k = regs.findIndex((r) => ix.get(r.from) < i && i <= ix.get(r.to));
  if (k < 0) { toast("The playhead is not inside a region of this track, or is at its start."); return; }
  const r = regs[k], id = regionId(tr);
  regs.splice(k, 1, { ...r, to: bars[i - 1].label }, { ...r, id, from: bars[i].label });
  writeRegions(tr, regs, `region split at ${bars[i].label}`);
}
function regionWords(tr, r, k, n) {
  const bits = [r.mute ? "muted" : null, r.level != null && r.level !== 1 ? `level ${fmtAxis(r.level)}` : null, r.kind ? (VOICES.voices[r.kind]?.label || r.kind) : null, r.harmony ? `${PCNAME[(DOC.harmony.root_midi + r.harmony.root_offset + 120) % 12]} ${MODES.find((m) => JSON.stringify(m[1]) === JSON.stringify(r.harmony.scale))?.[0] ?? "own mode"}` : null].filter(Boolean);
  return `Region ${k + 1} of ${n} on ${tr.name || tr.id}${r.name ? `, ${r.name}` : ""}, ${r.from} to ${r.to}${bits.length ? `, ${bits.join(", ")}` : ""}`;
}
function regionCards(tr, lane) {
  const regs = tr.regions || []; if (!regs.length) return;
  const ix = regIdx(), n = SCORE.bars.length;
  lane.classList.add("hasregions");
  regs.forEach((r, k) => {
    const a = Math.max(0, ix.get(r.from) ?? 0), z = Math.min(n - 1, ix.get(r.to) ?? n - 1);
    const sel = REG.track === tr.id && REG.id === r.id;
    const badges = [r.mute ? "M" : "", r.harmony ? "♯" : "", r.kind ? "V" : "", r.level != null && r.level !== 1 ? "L" : ""].join("");
    const b = el("button", { type: "button", className: `region${sel ? " sel" : ""}${r.mute ? " muted" : ""}` }, el("span", { className: "rname", textContent: `${r.name || r.id}${badges ? ` ${badges}` : ""}` }));
    b.style.left = `${(a / n) * 100}%`; b.style.width = `${((z - a + 1) / n) * 100}%`;
    b.setAttribute("aria-label", regionWords(tr, r, k, regs.length)); b.setAttribute("aria-pressed", String(sel));
    b.title = "Shift+arrows move the end, Alt+arrows the start; M mutes; Delete removes";
    b.addEventListener("click", (e) => { e.stopPropagation(); REG.track = tr.id; REG.id = r.id; selTrack = tr.id; if (tr.layer) selLayer = tr.layer; showDock("sound"); focusKey = b.getAttribute("aria-label"); renderAll(); restoreFocus(true); });
    b.addEventListener("keydown", (e) => {
      const regs2 = [...tr.regions], q = regs2.findIndex((x) => x.id === r.id), ra = ix.get(r.from) ?? 0, rz = ix.get(r.to) ?? n - 1;
      const lo = q > 0 ? ix.get(regs2[q - 1].to) + 1 : 0, hi = q + 1 < regs2.length ? ix.get(regs2[q + 1].from) - 1 : n - 1;
      const d = edgeStep(e.key === "ArrowRight" ? 1 : e.key === "ArrowLeft" ? -1 : 0);
      const done = (ok) => { e.preventDefault(); e.stopPropagation(); if (ok) { REG.track = tr.id; REG.id = r.id; } };
      if (d && e.shiftKey) { const to = Math.max(ra, Math.min(hi, snapEnd(Math.max(0, Math.min(n - 1, rz + d))))); done(true); if (to !== rz) writeRegions(tr, regs2.map((x) => (x.id === r.id ? { ...x, to: SCORE.bars[to].label } : x)), `region ends ${SCORE.bars[to].label}`); }
      else if (d && e.altKey) { const to = Math.max(lo, Math.min(rz, snapStart(Math.max(0, Math.min(n - 1, ra + d))))); done(true); if (to !== ra) writeRegions(tr, regs2.map((x) => (x.id === r.id ? { ...x, from: SCORE.bars[to].label } : x)), `region starts ${SCORE.bars[to].label}`); }
      else if (e.key === "m" || e.key === "M") { done(true); writeRegions(tr, regs2.map((x) => (x.id === r.id ? { ...x, mute: !x.mute } : x)), r.mute ? "region unmuted" : "region muted"); }
      else if (e.key === "Delete" || e.key === "Backspace") { done(false); REG.id = null; writeRegions(tr, regs2.filter((x) => x.id !== r.id), "region removed"); }
      else return;
      setTimeout(() => { const nb = [...document.querySelectorAll(".region")].find((x) => x.getAttribute("aria-label")?.startsWith(`Region ${q + 1} of`) && x.getAttribute("aria-label").includes(`on ${tr.name || tr.id}`)); nb?.focus(); }, 0);
    });
    lane.append(b);
  });
}
// The region card at the top of Sound when a region is selected: its scope, and Inherit for each.
function regionEditor(tr) {
  const r = (tr.regions || []).find((x) => x.id === REG.id); if (REG.track !== tr.id || !r) return null;
  const card = el("div", { className: "card full regioncard" }, el("h3", { textContent: `Region ${r.name || r.id}: ${r.from} to ${r.to}` }));
  const put = (patch, words) => writeRegions(tr, tr.regions.map((x) => { if (x.id !== r.id) return x; const y = { ...x, ...patch }; for (const [k, v] of Object.entries(patch)) if (v === undefined) delete y[k]; return y; }), words);
  card.append(picker(`Region ${r.id} sound`, [{ value: false, label: "Plays" }, { value: true, label: "Muted" }], !!r.mute, (m) => put({ mute: m || undefined }, m ? "region muted" : "region plays"), { kind: "seg" }));
  const lv = el("input", { type: "range", min: "0", max: "2", step: "0.05", value: String(r.level ?? 1) }); lv.setAttribute("aria-label", `Region ${r.id} level`);
  const lo = el("output", { className: "mono", textContent: fmtAxis(r.level ?? 1) });
  lv.addEventListener("input", () => (lo.textContent = fmtAxis(Number(lv.value))));
  lv.addEventListener("change", () => put({ level: Number(lv.value) === 1 ? undefined : Number(lv.value) }, `region level ${fmtAxis(Number(lv.value))}`));
  card.append(el("label", { className: "rng" }, el("span", { textContent: "Level" }), lo, lv));
  const em = tr.emitter;
  if (em.type === "series" || em.type === "pattern") {
    const vs = VOICES.voices || {}, ks = Object.keys(RENDER.shared.kinds).filter((k) => vs[k] && vs[k].family !== "noise" && k !== "drone");
    card.append(el("p", { className: "small mute", textContent: "Voice in this region" }), picker(`Region ${r.id} voice`, [{ value: "", label: "Inherit" }, ...ks.map((k) => ({ value: k, label: vs[k].label }))], r.kind ?? "", (k) => put({ kind: k || undefined }, k ? `region voice ${vs[k].label}` : "region voice inherited"), { kind: "chips" }));
  }
  if (em.type === "series" || em.type === "pattern" || (em.type === "hold" && em.follow)) {
    const h = DOC.harmony, curOff = r.harmony ? (r.harmony.root_offset + 12) % 12 : null, curMode = r.harmony ? MODES.findIndex((m) => JSON.stringify(m[1]) === JSON.stringify(r.harmony.scale)) : -1;
    card.append(el("p", { className: "small mute", textContent: "Key in this region" }),
      picker(`Region ${r.id} root`, [{ value: "", label: "Inherit" }, ...Array.from({ length: 12 }, (_, q) => ({ value: q, label: PCNAME[(h.root_midi + q) % 12] }))], curOff ?? "", (q) => put({ harmony: q === "" ? undefined : { root_offset: q > 6 ? q - 12 : q, scale: r.harmony?.scale || h.scale } }, q === "" ? "region key inherited" : `region root ${PCNAME[(h.root_midi + q) % 12]}`), { kind: "chips" }),
      picker(`Region ${r.id} mode`, MODES.map((m, q) => ({ value: q, label: m[0] })), curMode, (q) => put({ harmony: { root_offset: r.harmony?.root_offset ?? 0, scale: MODES[q][1] } }, `region mode ${MODES[q][0]}`), { kind: "chips" }));
  }
  const del = el("button", { type: "button", textContent: "Remove region" });
  del.addEventListener("click", () => { REG.id = null; writeRegions(tr, tr.regions.filter((x) => x.id !== r.id), "region removed"); });
  const done = el("button", { type: "button", textContent: "Back to the track" });
  done.addEventListener("click", () => { REG.id = null; renderAll(); });
  card.append(el("div", { className: "row" }, del, done));
  return card;
}
// ---- Chord lane ---------------------------------------------------------------
// Blocks run from their step to the next block's; with no progression the lane is one block,
// the take's key. Every pitched track follows the lane; a drone follows when `follow` is on.
const ROMAN = ["I", "♭II", "II", "♭III", "III", "IV", "♯IV", "V", "♭VI", "VI", "♭VII", "VII"];
const QUALS = [["key", "In key"], ["triad", "Triad"], ["seventh", "Seventh"], ["sus2", "Sus2"], ["sus4", "Sus4"], ["fifth", "Fifth"]];
const CH = { at: 0 };
const rotated = (scale, off) => scale.map((q) => (q - off + 12) % 12).sort((a, b) => a - b);
function chordScale(q, off) {
  const rot = rotated(DOC.harmony.scale, off), has = (x) => rot.includes(x);
  const third = has(4) ? 4 : has(3) ? 3 : 4, fifth = has(7) ? 7 : has(6) ? 6 : has(8) ? 8 : 7;
  return q === "key" ? rot : q === "triad" ? [0, third, fifth] : q === "seventh" ? [0, third, fifth, has(10) ? 10 : has(11) ? 11 : 10] : q === "sus2" ? [0, 2, 7] : q === "sus4" ? [0, 5, 7] : [0, 7];
}
// "In key" writes the take's scale re-centred on the chord root: the engine reads a
// missing scale as the take's scale unrotated, which on another root changes the notes.
const keyScale = (off) => ((off % 12) + 12) % 12 === 0 ? undefined : rotated(DOC.harmony.scale, ((off % 12) + 12) % 12);
function chordQual(c) { if (!c.scale) return "key"; const s = JSON.stringify(c.scale); return QUALS.map((x) => x[0]).find((q) => JSON.stringify(chordScale(q, c.root_offset || 0)) === s) || "key"; }
function chordBlocks() {
  const h = DOC.harmony, bars = SCORE.bars, idx = new Map(bars.map((b, i) => [b.label, i]));
  const prog = (h.progression || []).filter((c) => idx.has(c.from));
  const out = [];
  if (!prog.length || idx.get(prog[0].from) > 0) out.push({ key: true, a: 0, b: prog.length ? idx.get(prog[0].from) : bars.length, off: 0 });
  prog.forEach((c, i) => out.push({ c, a: idx.get(c.from), b: i + 1 < prog.length ? idx.get(prog[i + 1].from) : bars.length, off: c.root_offset || 0 }));
  return out;
}
const chordName = (bk) => `${ROMAN[(bk.off + 12) % 12]} · ${PCNAME[(DOC.harmony.root_midi + bk.off + 120) % 12]}`;
function writeProg(prog, words) { const h = DOC.harmony; edit([{ op: h.progression ? "replace" : "add", path: "/harmony/progression", value: prog }], words); }
const chordId = () => { const used = new Set((DOC.harmony.progression || []).map((c) => c.id)); let k = 1; while (used.has(`c${k}`)) k++; return `c${k}`; };
function splitAt(i) {
  const h = DOC.harmony, lab = SCORE.bars[i]?.label; if (!lab || h.changes) return;
  const prog = [...(h.progression || [])];
  if (prog.some((c) => c.from === lab) || i === 0) { toast("A chord already starts on this step."); return; }
  const before = chordBlocks().find((bk) => bk.a <= i && i < bk.b);
  prog.push({ id: chordId(), from: lab, root_offset: before?.off ?? 0, ...(before?.c?.scale ? { scale: before.c.scale } : {}) });
  const order = new Map(SCORE.bars.map((b, k) => [b.label, k])); prog.sort((x, y) => order.get(x.from) - order.get(y.from));
  writeProg(prog, `chord split at ${lab}`);
}
function renderChords() {
  const lane = $("chords"), h = DOC.harmony, bks = chordBlocks(), n = SCORE.bars.length, locked = !!h.changes;
  CH.at = Math.min(CH.at, bks.length - 1);
  lane.classList.toggle("locked", locked);
  lane.replaceChildren(...bks.map((bk, k) => {
    const d = el("div", { className: `chord${bk.key ? " key" : ""}${k === CH.at ? " at" : ""}`, id: `chord-${k}`, role: "option", textContent: locked ? "by data" : chordName(bk) });
    d.style.left = `${(bk.a / n) * 100}%`; d.style.width = `${((bk.b - bk.a) / n) * 100}%`;
    d.setAttribute("aria-selected", String(k === CH.at));
    d.setAttribute("aria-label", `Chord ${k + 1} of ${bks.length}, ${locked ? "by data, " : ""}${chordName(bk)}${bk.key ? ", the take's key" : `, ${QUALS.find((q) => q[0] === chordQual(bk.c))[1]}`}, ${SCORE.bars[bk.a].label} to ${SCORE.bars[bk.b - 1].label}, ${bk.b - bk.a} steps`);
    d.addEventListener("click", () => { CH.at = k; renderChords(); if (!locked) chordPopover(d, k); });
    return d;
  }));
  lane.setAttribute("aria-activedescendant", `chord-${CH.at}`);
  lane.setAttribute("aria-label", locked ? "Chord lane: this take changes mode with a field (by data); open Harmony to use your own progression" : "Chord lane: Left and Right move, Enter opens, S splits at the playhead, Delete merges");
}
$("chords").addEventListener("keydown", (e) => {
  if (!DOC) return;
  const bks = chordBlocks(), h = DOC.harmony, k = CH.at, bk = bks[k];
  const stop = () => { e.preventDefault(); e.stopPropagation(); };
  if (e.key === "ArrowLeft" || e.key === "ArrowRight") {
    stop();
    if (e.shiftKey && bk?.c && !h.changes) {
      const d = edgeStep((e.key === "ArrowRight" ? 1 : -1) * (e.ctrlKey ? 10 : 1)), lo = k > 0 ? bks[k - 1].a + 1 : 0, hi = bk.b - 1, to = Math.max(lo, Math.min(hi, snapStart(Math.max(0, Math.min(SCORE.bars.length - 1, bk.a + d)))));
      if (lo <= hi && to !== bk.a) writeProg(h.progression.map((c) => (c.id === bk.c.id ? { ...c, from: SCORE.bars[to].label } : c)), `chord starts ${SCORE.bars[to].label}`);
      return;
    }
    CH.at = Math.max(0, Math.min(bks.length - 1, k + (e.key === "ArrowRight" ? 1 : -1))); renderChords();
    say($(`chord-${CH.at}`)?.getAttribute("aria-label") || "");
  } else if (e.key === "Enter" && !h.changes) { stop(); chordPopover($(`chord-${CH.at}`), CH.at); }
  else if (e.key === "s" || e.key === "S") { stop(); if (h.changes) toast("This take changes mode with a field: open Harmony to use your own chords."); else splitAt(barAt(nowT())); }
  else if ((e.key === "Delete" || e.key === "Backspace") && bk?.c) { stop(); writeProg(h.progression.filter((c) => c.id !== bk.c.id), "chord merged into the one before"); CH.at = Math.max(0, k - 1); }
});
$("chordadd").addEventListener("click", () => splitAt(barAt(nowT())));
function chordPopover(anchor, k) {
  const bk = chordBlocks()[k], h = DOC.harmony; if (!bk) return;
  const body = el("div", { className: "chordpop" });
  const degs = h.scale.map((q) => ({ value: q, label: `${ROMAN[q]} ${PCNAME[(h.root_midi + q) % 12]}`, aria: `${ROMAN[q].replace("♭", "flat ").replace("♯", "sharp ")}, ${PCNAME[(h.root_midi + q) % 12]}` }));
  const setBlock = (patch, words) => {
    const prog = [...(h.progression || [])];
    if (bk.key) { const c = { id: chordId(), from: SCORE.bars[bk.a].label, root_offset: 0, ...patch }; if (c.scale === undefined) delete c.scale; prog.unshift(c); }
    else { const i = prog.findIndex((c) => c.id === bk.c.id); const c = { ...prog[i], ...patch }; if (patch.scale === undefined && "scale" in patch) delete c.scale; prog[i] = c; }
    closePopover(false); writeProg(prog, words); CH.at = k;
    setTimeout(() => { $("chords").focus(); }, 0);
  };
  const q0 = bk.key ? "key" : chordQual(bk.c);
  body.append(el("p", { className: "small mute", textContent: "Root: the key's own degrees" }), picker("Chord root", degs, (bk.off + 12) % 12, (off) => { const q = chordQual(bk.c || {}); setBlock({ root_offset: off > 6 ? off - 12 : off, scale: q === "key" ? keyScale(off) : chordScale(q, off) }, `chord on ${degs.find((d) => d.value === off).label}`); }, { kind: "chips" }));
  body.append(el("p", { className: "small mute", textContent: "Quality" }), picker("Chord quality", QUALS.map(([v, l]) => ({ value: v, label: l, hint: v === "key" ? "The take's scale re-centred on this root: the same notes" : "Chord tones only" })), q0, (q) => setBlock({ scale: q === "key" ? keyScale(bk.off) : chordScale(q, (bk.off + 12) % 12) }, `chord ${QUALS.find((x) => x[0] === q)[1].toLowerCase()}`), { kind: "seg" }));
  const hear = el("button", { type: "button", textContent: "Hear" }), split = el("button", { type: "button", textContent: "Split at playhead" }), rm = el("button", { type: "button", textContent: "Remove", disabled: !!bk.key });
  hear.addEventListener("click", () => hearChord(bk));
  split.addEventListener("click", () => { closePopover(false); splitAt(barAt(nowT())); });
  rm.addEventListener("click", () => { closePopover(false); writeProg(h.progression.filter((c) => c.id !== bk.c.id), "chord removed"); CH.at = Math.max(0, k - 1); });
  body.append(el("div", { className: "row" }, hear, split, rm));
  popover(anchor, `Chord ${k + 1}: ${chordName(bk)}`, body);
}
async function hearChord(bk) {
  try {
    await ensureAudio(); if (!GRAPH) makePlayer(); if (CTX.state !== "running") await CTX.resume();
    const h = DOC.harmony, sc = bk.c?.scale || rotated(h.scale, (bk.off + 12) % 12), tones = sc.length > 4 ? [sc[0], sc[2], sc[4]] : sc, kind = Object.keys(GRAPH.voiceOf)[0], t0 = CTX.currentTime + 0.05;
    tones.forEach((q, k) => GRAPH.note({ t: 0, dur: 1.2, midi: h.root_midi + 12 + bk.off + q, vel: 0.45, pan: 0, voice: 0, bar: 0, kind, gain: 0.5 }, t0 + k * 0.08));
  } catch (e) { toast(`Not heard: ${e.message}`); }
}
// Progression starters (computed from the take's length) and the swap from data changes.
function progStarters() {
  const n = SCORE.bars.length, lab = (f) => SCORE.bars[Math.min(n - 1, Math.floor(n * f))].label, h = DOC.harmony;
  const blk = (from, off) => ({ id: "", from, root_offset: off > 6 ? off - 12 : off, ...(h.scale.includes((off + 12) % 12) ? (keyScale(off) ? { scale: keyScale(off) } : {}) : { scale: chordScale("triad", (off + 12) % 12) }) });
  const ids = (xs) => xs.map((c, i) => ({ ...c, id: `c${i + 1}` }));
  return [
    ["One chord", []],
    ["I IV V I", ids([blk(lab(0), 0), blk(lab(0.25), 5), blk(lab(0.5), 7), blk(lab(0.75), 0)])],
    ["I vi IV V", ids([blk(lab(0), 0), blk(lab(0.25), 9), blk(lab(0.5), 5), blk(lab(0.75), 7)])],
    ["Split at the loop", loopB > loopA ? ids([blk(lab(0), 0), blk(SCORE.bars[loopA].label, 7), ...(loopB + 1 < n ? [blk(SCORE.bars[loopB + 1].label, 0)] : [])]).filter((c, i, a) => a.findIndex((d) => d.from === c.from) === i) : null],
  ].filter(([, p]) => p);
}
function useOwnProgression() {
  const h = DOC.harmony, ch = h.changes; if (!ch) return;
  let v; try { v = view(ch.field); } catch (e) { toast(`Not changed: ${e.message}`); return; }
  const row = medianRow(v), prog = [];
  let last = null;
  row.forEach((x, k) => {
    const i = x == null ? 0 : ch.edges.filter((e) => x >= e).length; if (i === last) return; last = i;
    const m = ch.modes[i]; prog.push({ id: `c${prog.length + 1}`, from: v.labels[k], root_offset: Math.max(-11, Math.min(11, m.root_offset || 0)), scale: m.scale, name: m.id });
  });
  edit([{ op: "remove", path: "/harmony/changes" }, { op: h.progression ? "replace" : "add", path: "/harmony/progression", value: prog.slice(0, 64) }], `the data's ${prog.length} mode changes are now your own progression`);
}
// ---- Transform: level bars and the transfer curve ------------------------------
// The engine's binding (sg-score take::bind): the value's place in the domain, flipped, bent by
// the curve, snapped to the levels, then the range.
function bindPlace(b, x) {
  let u = Math.max(0, Math.min(1, (x - b.domain[0]) / (b.domain[1] - b.domain[0] || 1)));
  if (b.flip) u = 1 - u;
  if (b.curve > 0) u = u ** b.curve;
  return u;
}
function bindOut(b, x) { let u = bindPlace(b, x); if (b.levels >= 2) u = Math.round(u * (b.levels - 1)) / (b.levels - 1); const v = b.range[0] + (b.range[1] - b.range[0]) * u; return b.round ? Math.round(v) : v; }
const LB = { chan: null, sel: null };
function renderLevelBars() {
  const box = $("levelbars"), l = layerById(selLayer);
  const tr = l && (DOC.tracks.find((t) => t.id === selTrack && t.layer === l.id) || DOC.tracks.find((t) => t.layer === l.id));
  if (!l || !tr) { box.replaceChildren(); return; }
  const em = tr.emitter, who = tr.name || tr.id, chans = CHANNELS.filter((c) => em[c.key]?.bind?.field === l.id);
  if (!chans.length) { box.replaceChildren(el("p", { className: "mute small", textContent: `${who} reads ${l.name || l.id} through no channel yet: bind one in Sound.` })); return; }
  if (!chans.some((c) => c.key === LB.chan)) LB.chan = chans[0].key;
  const c = chans.find((x) => x.key === LB.chan), b = em[c.key].bind, lc = c.name.toLowerCase();
  const h = DOC.harmony, nsc = h.scale.length, degMidi = (d) => h.root_midi + h.scale[((d % nsc) + nsc) % nsc] + 12 * Math.floor(d / nsc);
  const outW = (x) => (c.key === "degree" ? noteName(degMidi(Math.round(x))) : c.key === "bright" ? `${Math.round(300 * 16 ** x)} Hz` : fmtAxis(x));
  let vals = [], src = null;
  try { vals = view(l.id).rows.flatMap((r) => r.values).filter((x) => x != null); src = view(l.of); } catch (_) { /* blind */ }
  const L = b.levels >= 2 ? b.levels : 8, smooth = !(b.levels >= 2), counts = new Array(L).fill(0);
  for (const x of vals) counts[Math.min(L - 1, Math.round(bindPlace(b, x) * (L - 1)))]++;
  // The value range a level holds, in the layer's units: places (k - 0.5) to (k + 0.5) of L - 1.
  const edge = (u) => { const w = b.curve > 0 ? Math.max(0, Math.min(1, u)) ** (1 / b.curve) : u, q = b.flip ? 1 - w : w; return b.domain[0] + (b.domain[1] - b.domain[0]) * Math.max(0, Math.min(1, q)); };
  const span = (k) => { const a = edge((k - 0.5) / (L - 1)), z = edge((k + 0.5) / (L - 1)); return [Math.min(a, z), Math.max(a, z)]; };
  const out = (k) => b.range[0] + ((b.range[1] - b.range[0]) * k) / (L - 1);
  // Falling direction: lower levels are higher values, so "rest below level k" keeps values at or
  // under the bar's top edge.
  const restOp = b.flip ? "<=" : ">=", isRest = (q) => { const [qa, qz] = span(q); return restAt != null && (b.flip ? qa >= restAt - 1e-12 : qz <= restAt + 1e-12); };
  const restAt = tr.when && tr.when.field === l.id && tr.when.op === restOp ? tr.when.value : null;
  const units = unitsOf(l.id), wide = DOCK.wide, top = Math.max(1, ...counts), bh = wide ? 120 : 48;
  const kids = [el("h3", { className: "sec", textContent: "Levels heard" })];
  kids.push(picker(`${who} levels shown for`, CHANNELS.filter((x) => (em.type === "hold" ? x.held : x.notes) && (x.key !== "degree" || "degree" in em)).filter((x, i, a) => a.findIndex((y) => y.name === x.name) === i)
    .map((x) => ({ value: x.key, label: x.name, disabled: !chans.some((q) => q.key === x.key), hint: chans.some((q) => q.key === x.key) ? `The ${x.name.toLowerCase()} channel's levels` : `${x.name} does not follow this layer` })), c.key, (k) => { LB.chan = k; LB.sel = null; renderLevelBars(); }, { kind: "seg" }));
  const row = el("div", { className: "lbars", role: "group" }); row.setAttribute("aria-label", `${who} ${lc} levels: bars are how many steps fall in each; Enter hears one, R rests below it`);
  row.style.height = `${bh + 34}px`;
  const nowV = (() => { try { const i = barAt(nowT()); const m = medianRow(view(l.id))[i]; return m == null ? null : Math.min(L - 1, Math.round(bindPlace(b, m) * (L - 1))); } catch (_) { return null; } })();
  for (let k = 0; k < L; k++) {
    const [a, z] = span(k), rest = isRest(k), sel = LB.sel === k;
    const bt = el("button", { type: "button", className: `lbar${rest ? " rest" : ""}${sel ? " sel" : ""}${nowV === k ? " now" : ""}` });
    bt.dataset.item = "";
    const fill = el("span", { className: "fill" }); fill.style.height = `${Math.max(2, (counts[k] / top) * bh)}px`; fill.style.background = trackColor(tr, 0);
    bt.append(fill, el("span", { className: "olab", textContent: smooth ? "" : outW(out(k)) }));
    if (wide && !blind()) bt.append(el("span", { className: "vlab", textContent: `${fmtAxis(a)}–${fmtAxis(z)}` }));
    bt.setAttribute("aria-label", blind() ? `Level ${k + 1} of ${L}${smooth ? "" : `, ${outW(out(k))}`}${rest ? ", resting" : ""}` : `Level ${k + 1} of ${L}${smooth ? "" : `, ${outW(out(k))}`}, ${fmtAxis(a)} to ${fmtAxis(z)}${units ? ` ${units}` : ""}, ${counts[k]} values${rest ? ", resting" : ""}`);
    bt.title = "Enter hears this level; R rests the track below it";
    bt.addEventListener("click", () => { LB.sel = k; audition(tr, c, smooth ? b.range[0] + (b.range[1] - b.range[0]) * (k / (L - 1)) : out(k), degMidi); renderLevelBars(); focusKey = bt.getAttribute("aria-label"); restoreFocus(true); });
    bt.addEventListener("keydown", (e) => {
      if (e.key !== "r" && e.key !== "R") return;
      e.preventDefault(); e.stopPropagation();
      const lowest = counts.findIndex((n, q) => !isRest(q) && n >= 0);
      const path = `/tracks/@${tr.id}/when`;
      if (restAt != null && k === lowest) edit([{ op: "replace", path, value: null }], `${who} sounds at every level again`);
      else edit([{ op: tr.when != null || "when" in tr ? "replace" : "add", path, value: { field: l.id, op: restOp, value: b.flip ? z : a } }], `${who} rests below level ${k + 1}`);
    });
    row.append(bt);
  }
  kids.push(roving(row), el("p", { className: "mute small", textContent: `${smooth ? "Smooth: shown in 8 bins" : `${L} levels`} · bar height is the number of steps · ${restAt != null ? "hatched levels rest" : "R on a bar rests the levels below it"}` }));
  // The transfer curve: the source field in its units (x) against the channel's output (y), from
  // the data, the selected voice's pairs sorted by source; a faint histogram of the source.
  if (src && !blind()) kids.push(transferCurve(l, c, b, src, outW, units));
  box.replaceChildren(...kids);
}
function transferCurve(l, c, b, src, outW) {
  const W = DOCK.wide ? 560 : 290, H = DOCK.wide ? 200 : 130, svg = sv("svg", { viewBox: `0 0 ${W} ${H}`, class: "chart tcurve", role: "img" });
  let lay; try { lay = view(l.id); } catch (_) { return svg; }
  // One line per voice (each voice may have its own fit), up to four; past four, the first.
  const per = lay.rows.slice(0, lay.rows.length > 4 ? 1 : 4).map((r, v) => r.values.map((y, k) => [src.rows[v]?.values[k], y]).filter(([x, y]) => x != null && y != null).map(([x, y]) => [x, bindOut(b, y)]).sort((p, q) => p[0] - q[0]));
  const pairs = per.flat().sort((p, q) => p[0] - q[0]);
  if (pairs.length < 2) return svg;
  const xs = pairs.map((p) => p[0]), x0 = xs[0], x1 = xs[xs.length - 1] > x0 ? xs[xs.length - 1] : x0 + 1;
  const ys = pairs.map((p) => p[1]), yt = niceTicks(Math.min(...b.range, ...ys), Math.max(...b.range, ...ys), 3), y0 = yt[0], y1 = yt[yt.length - 1];
  const L = 52, R = 8, T = 18, B = 30, X = (x) => L + ((x - x0) / (x1 - x0)) * (W - L - R), Y = (y) => T + (1 - (y - y0) / (y1 - y0 || 1)) * (H - T - B);
  const bins = 24, hc = new Array(bins).fill(0); for (const x of xs) hc[Math.min(bins - 1, Math.floor(((x - x0) / (x1 - x0)) * bins))]++;
  const ht = Math.max(...hc);
  hc.forEach((n, i) => svg.append(sv("rect", { x: X(x0 + ((x1 - x0) * i) / bins), y: H - B - (n / ht) * (H - T - B) * 0.5, width: Math.max(1, (W - L - R) / bins - 1), height: (n / ht) * (H - T - B) * 0.5, class: "hbg" })));
  for (const y of yt) { svg.append(sv("line", { x1: L, x2: W - R, y1: Y(y), y2: Y(y), class: "grid" })); const t = sv("text", { x: L - 4, y: Y(y) + 4, "text-anchor": "end" }); t.textContent = outW(y); svg.append(t); }
  for (const [x, a] of [[x0, "start"], [x1, "end"]]) { const t = sv("text", { x: X(x), y: H - B + 14, "text-anchor": a }); t.textContent = fmtAxis(x); svg.append(t); }
  const su = unitsOf(l.of), xt = sv("text", { x: (L + W - R) / 2, y: H - 4, "text-anchor": "middle", class: "title" }); xt.textContent = `${l.of}${su ? ` (${su})` : ""}`; svg.append(xt);
  const yl = sv("text", { x: L, y: 11, class: "title" }); yl.textContent = `${c.name} heard`; svg.append(yl);
  per.forEach((ps, v) => {
    let d = ""; const step = Math.max(1, Math.floor(ps.length / 400));
    for (let i = 0; i < ps.length; i += step) d += `${i ? "L" : "M"}${X(ps[i][0]).toFixed(1)} ${Y(ps[i][1]).toFixed(1)}`;
    svg.append(sv("path", { d, fill: "none", stroke: v ? COLORS[(slotOf(l) + v) % COLORS.length] : layerColor(l), "stroke-width": "1.75", opacity: v ? "0.8" : "1", "vector-effect": "non-scaling-stroke" }));
  });
  svg.setAttribute("aria-label", `${stepWords(l)} transform, ${c.name.toLowerCase()} from ${outW(b.range[0])} to ${outW(b.range[1])} over ${fmtAxis(x0)} to ${fmtAxis(x1)}${su ? ` ${su}` : ""}${b.levels >= 2 ? `, ${b.levels} levels` : ", smooth"}`);
  return svg;
}
// ---- Sound (the Brewer's channels, per track) ---------------------------------------------
// Each channel a track's emitter carries: pitch (scale degree), loudness, brightness (a low-pass
// corner, 300 Hz to 4.8 kHz). A channel is at rest (a fixed value) or follows a field through a
// range, flipped or not, smooth or in the Brewer's levels (2 to 7).
const CHANNELS = [
  { key: "degree", name: "Pitch", unit: "scale degrees", lo: 0, hi: 36, step: 1, round: true, rest: 4, notes: true, hint: "Which note of the scale: higher values climb the scale." },
  { key: "velocity", name: "Loudness", unit: "0 to 1", lo: 0, hi: 1, step: 0.05, rest: 0.5, notes: true, hint: "How hard each note is struck." },
  { key: "level", name: "Loudness", unit: "0 to 1", lo: 0, hi: 1, step: 0.01, rest: 0.2, held: true, hint: "How loud the held tone is." },
  { key: "bright", name: "Brightness", unit: "0 to 1", lo: 0, hi: 1, step: 0.05, rest: null, notes: true, held: true, hint: "How dull or bright the tone is: a low-pass filter opens in equal octave steps." },
];
const SPAN = (layer) => layer && /^(fit|rank)$/.test((layer.steps || []).at(-1)?.op || "");
function domainFor(field) {
  if (SPAN(layerById(field))) return [0, 1];
  try {
    const xs = view(field).rows.flatMap((r) => r.values).filter((x) => x != null);
    // A loop, not Math.min(...xs): a long series overflows the call stack.
    let lo = Infinity, hi = -Infinity;
    for (const x of xs) { if (x < lo) lo = x; if (x > hi) hi = x; }
    if (xs.length) return hi > lo ? [lo, hi] : [lo, lo + 1];
  } catch (_) { /* hidden */ }
  return [0, 1];
}
function renderSound() {
  const tr = DOC.tracks.find((t) => t.id === selTrack), box = $("sound");
  if (!tr) { box.replaceChildren(el("p", { className: "mute small", textContent: "Select a track to shape its sound." })); return; }
  const em = tr.emitter, who = tr.name || tr.id, path = `/tracks/@${tr.id}`;
  const kids = [el("p", { className: "who", textContent: who })];
  const rc = regionEditor(tr); if (rc) kids.push(rc);
  const mk = el("button", { type: "button", textContent: "Region from loop", title: "A region over the loop span: the track then plays only inside its regions" });
  mk.addEventListener("click", regionFromLoop);
  const sp = el("button", { type: "button", textContent: "Split at playhead", title: "S · Split the track (or its region) at the playhead" });
  sp.addEventListener("click", () => splitTrackAt(barAt(nowT())));
  kids.push(el("div", { className: "row full regionrow" }, mk, sp, el("span", { className: "mute small", textContent: (tr.regions || []).length ? `${tr.regions.length} region${tr.regions.length === 1 ? "" : "s"}` : "whole take" })));
  if (em.type === "drums") { kids.push(...drumCards(tr)); box.replaceChildren(...kids); return; }
  // Voice: family tiles, then the family's voices as chips; the families
  // and their voices come from data/voices.json. A texture takes the noise band or a synth voice.
  const vs = VOICES.voices || {}, kinds = Object.keys(RENDER.shared.kinds);
  const allowed = em.type === "kernel" ? kinds.filter((k) => vs[k]?.family === "noise" || String(RENDER.shared.kinds[k].instrument).startsWith("synth:"))
    : em.type === "hold" ? [] : kinds.filter((k) => vs[k] && vs[k].family !== "noise" && k !== "drone");
  const setKind = (k) => {
    if (k === tr.kind) return;
    const ops = [{ op: "replace", path: `${path}/kind`, value: k }];
    if (em.type === "kernel") {
      const pitched = vs[k]?.family !== "noise", has = em.params && "degree" in em.params;
      if (pitched && !has) ops.push({ op: "add", path: `${path}/emitter/params/degree`, value: 0 });
      if (!pitched && has) ops.push({ op: "remove", path: `${path}/emitter/params/degree` });
    }
    edit(ops, `${who} voice: ${vs[k]?.label || k}`);
  };
  if (allowed.length) {
    const fam = vs[tr.kind]?.family, fams = (VOICES.families || []).filter((f) => allowed.some((k) => vs[k]?.family === f.id));
    const tiles = picker(`${who} voice family`, fams.map((f) => ({ value: f.id, label: f.label, svg: glyph(f.glyph), hint: allowed.filter((k) => vs[k]?.family === f.id).map((k) => vs[k].label).join(", ") })), fam,
      (fid) => setKind(allowed.find((k) => vs[k]?.family === fid)), { kind: "tiles" });
    const chipsRow = picker(`${who} voice`, allowed.filter((k) => vs[k]?.family === fam).map((k) => ({ value: k, label: vs[k].label, hint: vs[k].hint })), tr.kind, setKind, { kind: "chips" });
    kids.push(el("div", { className: "card full" }, el("h3", { textContent: "Voice" }), tiles, chipsRow, el("p", { className: "hint", textContent: vs[tr.kind]?.hint || "" })));
  }
  if (em.type === "kernel") {
    // A pitched texture holds one scale note, the root unless set (`degree`).
    if (vs[tr.kind]?.family !== "noise") {
      const h = DOC.harmony, n = h.scale.length, d0 = em.params?.degree ?? 0;
      const degs = Array.from({ length: n + 1 }, (_, d) => ({ value: d, label: noteName(h.root_midi + h.scale[d % n] + 12 * Math.floor(d / n)), aria: `degree ${d}, ${noteName(h.root_midi + h.scale[d % n] + 12 * Math.floor(d / n))}` }));
      kids.push(el("div", { className: "card full" }, el("h3", { textContent: "Held note" }), picker(`${who} held note`, degs, d0, (d) => edit([{ op: "degree" in (em.params || {}) ? "replace" : "add", path: `${path}/emitter/params/degree`, value: d }], `${who} holds ${degs[d].label}`), { kind: "seg" }),
        el("p", { className: "hint", textContent: "The texture's envelope shapes this one note of the take's scale." })));
    }
    box.replaceChildren(...kids); return;
  }
  const set = (sub, value, words) => edit([{ op: sub in em || sub.includes("/") ? "replace" : "add", path: `${path}/emitter/${sub}`, value }], `${who}: ${words}`);
  // Plays as: a track reading a step field is notes or a drone; one edit swaps its emitter.
  const fieldInfo = FIELD_LIST.find((f) => f.name === trackField(tr));
  if (fieldInfo && fieldInfo.voices == null && (em.type === "series" || em.type === "hold")) {
    kids.push(el("div", { className: "card full" }, el("h3", { textContent: "Plays as" }), picker(`${who} plays as`, [{ value: "series", label: "Notes", hint: "One voice struck each step, its pitch from the field" }, { value: "hold", label: "Drone", hint: "A held tone whose level follows the field" }], em.type, (to) => {
      const t = soundFor(to === "series" ? "notes" : "drone", trackField(tr), tr.name || tr.id);
      // A drone takes no pan, cap or region voice: cleared in the same edit.
      const extra = to === "hold" ? [
        ...(tr.strip?.pan != null ? [{ op: "remove", path: `${path}/strip/pan` }] : []),
        ...(tr.cap != null ? [{ op: "remove", path: `${path}/cap` }] : []),
        ...(tr.sampler != null ? [{ op: "remove", path: `${path}/sampler` }] : []),
        ...((tr.regions || []).some((r) => r.kind) ? [{ op: "replace", path: `${path}/regions`, value: tr.regions.map((r) => { const y = { ...r }; delete y.kind; return y; }) }] : []),
      ] : [];
      edit([{ op: "replace", path: `${path}/kind`, value: t.kind }, { op: "replace", path: `${path}/emitter`, value: t.emitter }, ...extra], `${who} plays as ${to === "series" ? "notes" : "a drone"}`);
    }, { kind: "seg" })));
  }
  if (em.type === "series" || em.type === "hold") kids.push(rhythmCard(tr, who, path));
  // Articulation (the Brewer's): Strike, Carry, Follow or Swell, and how long a note rings.
  if (em.type === "series") {
    const ring = em.ring_slots ?? 1.5, cur = em.tie ? (em.glide ? "follow" : "carry") : (em.attack ?? 0) > 0 ? "swell" : "strike";
    const want = { strike: { tie: false, glide: false, attack: 0, ring_slots: ring }, carry: { tie: true, glide: false, attack: 0, ring_slots: Math.max(ring, 1) },
      follow: { tie: true, glide: true, attack: 0, ring_slots: Math.max(ring, 1) }, swell: { tie: false, glide: false, attack: 0.5, ring_slots: Math.max(ring, 1) } };
    const art = picker(`${who} articulation`, [
      { value: "strike", label: "Strike", svg: glyph("2,18 4,3 12,12 38,18", { fill: true }), hint: "Each step strikes a note that rings for the length" },
      { value: "carry", label: "Carry", svg: glyph("2,18 4,4 36,4 38,18", { fill: true }), hint: "A note holds while its pitch stays the same; a change strikes" },
      { value: "follow", label: "Follow", svg: glyph("2,18 4,10 14,6 26,12 36,4 38,18", { fill: true }), hint: "A note holds while its pitch stays the same, and its loudness follows the data" },
      { value: "swell", label: "Swell", svg: glyph("2,18 22,4 34,4 38,18", { fill: true }), hint: "Each note rises over half its length" },
    ], cur, (a) => {
      const w = want[a], ops = [];
      for (const [k, v] of Object.entries(w)) { const now = em[k] ?? (k === "tie" || k === "glide" ? false : 0); if (now !== v) ops.push({ op: k in em ? "replace" : "add", path: `${path}/emitter/${k}`, value: v }); }
      if (ops.length) edit(ops, `${who}: ${a === "carry" ? "carried, held while the pitch stays" : a === "follow" ? "held while the pitch stays, loudness following the data" : a === "swell" ? "swelling into each note" : "struck every step"}`);
    }, { kind: "tiles" });
    const len = el("input", { type: "range", min: "0.25", max: "4", step: "0.25", value: String(ring) });
    len.setAttribute("aria-label", `${who} note length`);
    const unit = tr.sampler ? "slot" : "step", lw = (x) => `${x} ${unit}${x === 1 ? "" : "s"}`;
    len.setAttribute("aria-valuetext", lw(ring));
    const out = el("output", { className: "mono", textContent: lw(ring) });
    len.addEventListener("input", () => { out.textContent = lw(Number(len.value)); len.setAttribute("aria-valuetext", out.textContent); });
    len.addEventListener("change", () => set("ring_slots", Number(len.value), `notes ring ${lw(Number(len.value))}`));
    const rings = vs[tr.kind] && !vs[tr.kind].sustains && em.tie;
    const stg = el("input", { type: "range", min: "0", max: "1", step: "0.1", value: String(em.stagger ?? 0) });
    const sw = (x) => (x > 0 ? `${Math.round(x * 100)}% of a step` : "together");
    stg.setAttribute("aria-label", `${who} stagger`); stg.setAttribute("aria-valuetext", sw(em.stagger ?? 0));
    const so = el("output", { className: "mono", textContent: sw(em.stagger ?? 0) });
    stg.addEventListener("input", () => { so.textContent = sw(Number(stg.value)); stg.setAttribute("aria-valuetext", so.textContent); });
    stg.addEventListener("change", () => set("stagger", Number(stg.value), Number(stg.value) > 0 ? `voices staggered across ${sw(Number(stg.value))}` : "voices start together"));
    kids.push(el("div", { className: "card full" }, el("h3", { textContent: "Articulation" }), art, el("label", { className: "lenrow" }, "Length", len, out),
      voicesOf(em) > 1 ? el("label", { className: "lenrow" }, "Stagger", stg, so) : null,
      tr.sampler && (em.tie || em.glide) ? el("p", { className: "mute small", textContent: "Carry and Follow wait while a rhythm is set." }) : null,
      tr.sampler?.between === "hold" ? el("p", { className: "mute small", textContent: "Length waits while the rhythm holds between hits." }) : null,
      rings ? el("p", { className: "mute small", textContent: `${vs[tr.kind].label} rings out: a carried note fades before it ends.` }) : null,
      el("p", { className: "hint", textContent: "Strike, Carry and Swell are articulations; Follow is Carry with the loudness moving step by step. Length is how long each note rings, in steps; Stagger spreads the voices' starts across the step." })));
  }
  if (em.type === "hold") {
    const m = el("input", { type: "number", min: "12", max: "96", step: "1", value: String(em.midi) });
    m.setAttribute("aria-label", `${who} drone pitch`); m.setAttribute("aria-description", noteName(em.midi));
    m.addEventListener("change", () => {
      // An empty or odd entry is ignored; a number is held to the drone's range.
      if (m.value.trim() === "" || !Number.isFinite(Number(m.value))) { m.value = String(em.midi); return; }
      const x = Math.max(12, Math.min(96, Math.round(Number(m.value))));
      set("midi", x, `drone at ${noteName(x)}`);
    });
    kids.push(el("label", { className: "stack" }, `Drone pitch (${noteName(em.midi)})`, m));
  }
  // Only fields of a shape this track can read: a drone reads step fields; a voice
  // track reads step fields and fields of its own voices. Bound fields always stay listed.
  const own = FIELD_LIST.find((f) => f.name === trackField(tr));
  const fits = (id) => {
    const f = FIELD_LIST.find((x) => x.name === id);
    if (!f || !FIELD_LIST.length) return true; // blind mode: the engine judges
    if (f.voices == null) return true;
    return em.type !== "hold" && own && own.voices != null && f.first_voice === own.first_voice && f.voices === own.voices;
  };
  const boundNow = CHANNELS.map((c) => em[c.key]?.bind?.field).filter(Boolean);
  const fields = [...new Set([...(DOC.layers || []).filter((l) => l.loaded).map((l) => l.id).filter(fits), ...boundNow])];
  const bound = {};
  const h = DOC.harmony, nsc = h.scale.length, degMidi = (d) => h.root_midi + h.scale[((d % nsc) + nsc) % nsc] + 12 * Math.floor(d / nsc);
  const hz = (b) => 300 * 16 ** Math.max(0, Math.min(1, b));
  // A channel's output in its own terms: a note for pitch, Hz for brightness, a value for loudness.
  const outWords = (c, x) => (c.key === "degree" ? noteName(degMidi(Math.round(x))) : c.key === "bright" ? (hz(x) >= 1000 ? `${(hz(x) / 1000).toFixed(1)} kHz` : `${Math.round(hz(x))} Hz`) : fmtAxis(x));
  for (const c of CHANNELS) {
    const held = em.type === "hold";
    if (!(held ? c.held : c.notes) || (c.key === "degree" && !("degree" in em))) continue;
    const n = em[c.key], b = n?.bind, lc = c.name.toLowerCase();
    if (b) bound[c.name] = b.field;
    const card = el("div", { className: "card" });
    card.append(el("h3", { textContent: c.name }), el("p", { className: "hint", textContent: c.hint }));
    // From: Off, or any loaded layer that fits, each with its colour.
    const opts = [{ value: "", label: c.rest == null ? "Off" : "Fixed", hint: "A fixed value, the same at every step" },
      ...fields.map((f) => { const l = layerById(f); return { value: f, label: l?.name || f, color: l ? layerColor(l) : null, hint: `Follows ${l?.name || f}` }; })];
    card.append(picker(`${who} ${lc} from`, opts, b ? b.field : "", (v) => {
      if (!v) { const mid = b ? (b.range[0] + b.range[1]) / 2 : c.rest; return set(c.key, c.rest == null ? null : { fixed: c.round ? Math.round(mid) : mid }, `${lc} fixed`); }
      const range = b ? b.range : c.key === "degree" ? [0, 10] : c.key === "bright" ? [0.2, 0.9] : [c.lo + (c.hi - c.lo) * 0.25, c.lo + (c.hi - c.lo) * 0.75];
      set(c.key, { bind: { field: v, domain: domainFor(v), range, flip: b?.flip ?? false, round: !!c.round, ...(b?.levels ? { levels: b.levels } : {}), ...(b?.curve ? { curve: b.curve } : {}) } }, `${lc} follows ${layerById(v)?.name || v}`);
    }, { kind: "chips" }));
    const slider = (label, value, onset, words) => {
      const r = el("input", { type: "range", min: String(c.lo), max: String(c.hi), step: String(c.step), value: String(value) });
      r.setAttribute("aria-label", `${who} ${lc} ${label.toLowerCase()}`);
      const vt = (x) => (c.key === "degree" ? `${outWords(c, x)}, degree ${Math.round(x)}` : outWords(c, x));
      r.setAttribute("aria-valuetext", vt(value));
      const o = el("output", { className: "mono", textContent: vt(value) });
      r.addEventListener("input", () => { o.textContent = vt(Number(r.value)); r.setAttribute("aria-valuetext", o.textContent); });
      r.addEventListener("change", () => onset(Number(r.value)));
      return el("label", { className: "rng" }, el("span", { textContent: label }), o, r);
    };
    if (b) {
      const [lo, hi] = b.range;
      card.append(rangePicture(c, b, em, degMidi));
      card.append(slider("Lowest", lo, (x) => set(`${c.key}/bind/range`, [x, hi], `${lc} from ${outWords(c, x)}`)),
                  slider("Highest", hi, (x) => set(`${c.key}/bind/range`, [lo, x], `${lc} to ${outWords(c, x)}`)));
      card.append(picker(`${who} ${lc} direction`, [
        { value: false, label: "Rising", svg: glyph("2,18 38,3"), hint: "High values sound high" },
        { value: true, label: "Falling", svg: glyph("2,3 38,18"), hint: "High values sound low" }], !!b.flip,
        (fl) => set(`${c.key}/bind/flip`, fl, `${lc} ${fl ? "falling: high values low" : "rising"}`), { kind: "seg" }));
      // Curve: the value's place raised to a power before the range (engine: bind.curve).
      const CURVES = [[0, "Straight", "Each step of the data moves the sound the same amount"], [0.5, "Lift low", "Low values already sound: the curve rises fast, then levels"], [0.7, "Gentle lift", "A softer lift of the low values"],
        [1.5, "Hold low", "Low values stay quiet; the top of the data opens up"], [2, "Steep", "Only the highest values reach the top"]];
      const cv = b.curve ?? 0;
      card.append(picker(`${who} ${lc} curve`, CURVES.map(([v, l, h]) => ({ value: v, label: l, hint: h, svg: glyph(Array.from({ length: 9 }, (_, i) => `${2 + i * 4.5},${(18 - 15 * (i / 8) ** (v || 1)).toFixed(1)}`).join(" ")) })),
        CURVES.some(([v]) => v === cv) ? cv : -1,
        (v) => { const nb = { ...b }; if (v) nb.curve = v; else delete nb.curve; set(c.key, { bind: nb }, v ? `${lc} on a curve, ${CURVES.find((q) => q[0] === v)[1].toLowerCase()}` : `${lc} straight`); }, { kind: "tiles" }));
      // Levels (the Brewer's): smooth, or 2 to 12 evenly spaced steps; each chip auditions one.
      const L = b.levels || 0, setL = (k) => { const nb = { ...b }; if (k) nb.levels = Math.max(2, Math.min(12, k)); else delete nb.levels; set(c.key, { bind: nb }, k ? `${lc} in ${nb.levels} levels` : `${lc} smooth`); };
      const lvrow = el("div", { className: "row lvrow" }, picker(`${who} ${lc} levels`, [{ value: 0, label: "Smooth" }, { value: 3, label: "3" }, { value: 5, label: "5" }, { value: 7, label: "7" }], [0, 3, 5, 7].includes(L) ? L : -1, setL, { kind: "seg" }));
      const minus = el("button", { type: "button", textContent: "−", disabled: L === 2, title: "One level fewer" }); minus.setAttribute("aria-label", `${who} ${lc}: one level fewer`);
      const plus = el("button", { type: "button", textContent: "+", disabled: L === 12, title: "One level more" }); plus.setAttribute("aria-label", `${who} ${lc}: one level more`);
      minus.addEventListener("click", () => setL(L ? L - 1 : 7)); plus.addEventListener("click", () => setL(L ? L + 1 : 3));
      lvrow.append(minus, plus, el("span", { className: "mono mute small", textContent: L ? `${L} levels` : "smooth" }));
      card.append(lvrow);
      if (L) {
        const vals = Array.from({ length: L }, (_, k) => lo + ((hi - lo) * k) / (L - 1));
        const chipsRow = el("div", { className: "pick-chips lvchips", role: "group" }); chipsRow.setAttribute("aria-label", `${who} ${lc} levels, low to high`);
        vals.forEach((x, k) => {
          const bt = el("button", { type: "button", title: `Hear level ${k + 1}` });
          const d = el("span", { className: "dot" }); d.style.background = trackColor(tr, 0); d.style.opacity = String(0.3 + (0.7 * k) / Math.max(1, L - 1)); d.setAttribute("aria-hidden", "true");
          bt.append(d, el("span", { className: "cap", textContent: outWords(c, x) }));
          bt.setAttribute("aria-label", `Level ${k + 1} of ${L}, ${outWords(c, x)}: hear it`);
          bt.addEventListener("click", () => audition(tr, c, x, degMidi));
          chipsRow.append(bt);
        });
        card.append(roving(chipsRow));
      }
    } else if (n && "fixed" in n) {
      card.append(slider("Value", n.fixed, (x) => set(c.key, { fixed: x }, `${lc} at ${outWords(c, x)}`)));
    }
    kids.push(card);
  }
  if (bound.Pitch && bound.Brightness) kids.push(el("p", { className: "pairnote full", textContent: bound.Pitch === bound.Brightness ? "Pitch and brightness follow one field: each makes the other easier to hear." : "Pitch and brightness follow two fields: listeners tend to hear them as one, so the pair can blur (Brewer)." }));
  const spacing = el("div", { className: "card" }, el("h3", { textContent: "Spacing" }));
  if (em.register) {
    const n = Math.max(6, em.register.spacing_degrees);
    spacing.append(el("p", { className: "small mute", textContent: "Voices apart, in scale degrees" }),
      picker(`${who} voices apart (degrees)`, Array.from({ length: n + 1 }, (_, k) => ({ value: k, label: String(k), hint: k ? `Each voice sits ${k} scale degree${k === 1 ? "" : "s"} above the one before` : "Every voice on the same note" })), em.register.spacing_degrees,
        (k) => set("register/spacing_degrees", k, `voices ${k} degrees apart`), { kind: "seg" }));
    if (voicesOf(em) > 1) {
      const orders = [["listed", "As listed"], ["lon", "West to east"], ["lat", "South to north"], ["elevation", "Low to high"]];
      spacing.append(el("p", { className: "small mute", textContent: "Pitch order: which voice sits lowest" }),
        picker(`${who} pitch order`, orders.map(([v, l]) => ({ value: v, label: l, hint: v === "listed" ? "The order the source lists them in, lowest first" : `${l}, lowest first` })), em.register.order,
          (v) => set("register/order", v, `voices ordered ${orders.find((o) => o[0] === v)[1].toLowerCase()}`), { kind: "seg" }));
    }
  }
  if (!["hold", "kernel", "drums"].includes(em.type)) {
    const oc = tr.octave ?? 0, words = (k) => (k ? `${Math.abs(k)} octave${Math.abs(k) === 1 ? "" : "s"} ${k < 0 ? "down" : "up"}` : "as written");
    spacing.append(el("p", { className: "small mute", textContent: "Octave: the whole track, moved" }),
      picker(`${who} octave`, [-4, -3, -2, -1, 0, 1, 2, 3, 4].map((k) => ({ value: k, label: k > 0 ? `+${k}` : String(k).replace("-", "−"), hint: k ? `Every note ${words(k)}` : "Every note where the key and the chord put it" })), oc,
        (k) => edit([k === 0 ? { op: "remove", path: `${path}/octave` } : { op: "octave" in tr ? "replace" : "add", path: `${path}/octave`, value: k }], `${who}: ${words(k)}`), { kind: "seg" }));
  }
  if (em.count && "fixed" in em.count && !tr.sampler) {
    // More notes need as many sub-steps: the engine caps count at sub_steps.
    spacing.append(el("p", { className: "small mute", textContent: MEASURE ? "Notes per measure" : "Notes per step" }),
      picker(`${who} notes per ${MEASURE ? "measure" : "step"}`, (MEASURE ? [1, 2, 3, 4, 6, 8] : [1, 2, 3, 4]).map((k) => ({ value: k, label: String(k), hint: `${k} note${k === 1 ? "" : "s"} each ${MEASURE ? "measure" : "step"}, spread across it` })), em.count.fixed, (k) => {
        const ops = [{ op: "replace", path: `${path}/emitter/count`, value: { fixed: k } }];
        if ((em.sub_steps ?? 1) < k) ops.unshift({ op: "sub_steps" in em ? "replace" : "add", path: `${path}/emitter/sub_steps`, value: k });
        edit(ops, `${who}: ${k} note${k === 1 ? "" : "s"} per ${MEASURE ? "measure" : "step"}`);
      }, { kind: "seg" }));
  }
  if (spacing.children.length > 1) kids.push(spacing);
  if (em.type !== "hold") kids.push(stereoArc(tr, who, path, own));
  box.replaceChildren(...kids);
}
// Rhythm: when a track reads its data (the take's sampler). Spread places k hits over n slots of
// each measure (each step, with no measures), as evenly as they go.
function spreadSlots(k, n, rot) { return Array.from({ length: n }, (_, i) => i).filter((i) => (i * k) % n < k).map((i) => (i + rot) % n); }
const RHYTHM = [
  ["spread", "Spread", (per) => `Hits spread evenly over the slots of each ${per}`],
  ["grid", "Grid", () => "Hits where you draw them, repeating: the rhythm is yours, the pitch and loudness are the data's"],
  ["chance", "Chance", () => "Each step sounds with a probability, fixed or read from a layer; the same draw every time"],
  ["event", "Events", () => "Only where the data does something: a peak, a crossing, a jump"],
  ["every", "Every nth", () => "One step in so many"],
];
const HAPPENS = [["peak", "Peaks"], ["trough", "Troughs"], ["rises", "Rises past"], ["falls", "Falls past"], ["jumps", "Jumps"]];
const slug = (x, k) => `${x} ${k}${x === 1 ? "" : "s"}`;
function rhythmCard(tr, who, path) {
  const em = tr.emitter, s = tr.sampler, by = s?.by, per = MEASURE ? "measure" : "step", hold = em.type === "hold";
  const put = (v, words) => edit([v ? { op: s ? "replace" : "add", path: `${path}/sampler`, value: v } : { op: "remove", path: `${path}/sampler` }], `${who}: ${words}`);
  const write = (p, words) => put({ ...s, by: { ...by, ...p } }, words);
  const card = el("div", { className: "card full rhythm" }, el("h3", { textContent: "Rhythm" }));
  // What each kind starts as; a grid's cell is the one nearest an eighth of a second.
  const start = { spread: { hits: { fixed: 3 }, grid: 8 }, grid: { steps: "x..x..x.", cell: cellRate() }, chance: { chance: { fixed: 0.5 }, seed: 1 }, event: { on: "peak" }, every: { every: MEASURE?.steps || 4 } };
  const modes = [{ value: "", label: "Every step", hint: hold ? "The drone sounds all the time" : "A note at each step, as the data comes" },
    ...RHYTHM.map(([k, label, hint]) => ({ value: k, label, hint: hint(per), disabled: k === "event" && hold && !em.field }))];
  card.append(picker(`${who} rhythm`, modes, by?.kind ?? "", (m) => put(m ? { by: { kind: m, ...start[m] }, ...(s?.between ? { between: s.between } : {}) } : null, m ? `rhythm: ${RHYTHM.find((x) => x[0] === m)[1].toLowerCase()}` : "every step"), { kind: "chips" }));
  if (!s) return card;
  const range = (label, value, min, max, w, done, step = 1) => {
    const r = el("input", { type: "range", min: String(min), max: String(max), step: String(step), value: String(value) }), o = el("output", { className: "mono", textContent: w(value) });
    r.setAttribute("aria-label", `${who} ${label.toLowerCase()}`); r.setAttribute("aria-valuetext", w(value));
    r.addEventListener("input", () => { o.textContent = w(Number(r.value)); r.setAttribute("aria-valuetext", o.textContent); });
    r.addEventListener("change", () => done(Number(r.value)));
    return el("label", { className: "rng" }, el("span", { textContent: label }), o, r);
  };
  // A control that reads a layer: only the layers this track can read, as a small list.
  const own = FIELD_LIST.find((f) => f.name === trackField(tr));
  const fits = (id) => { const f = FIELD_LIST.find((x) => x.name === id); return !f || f.voices == null || (!hold && own?.voices != null && f.first_voice === own.first_voice && f.voices === own.voices); };
  const inline = (label, node) => el("div", { className: "lenrow" }, el("span", { className: "cap", textContent: label }), node);
  const from = (label, cur, pick) => {
    const sel = el("select", {}, new Option("Fixed", ""), ...(DOC.layers || []).filter((l) => (l.loaded && fits(l.id)) || l.id === cur).map((l) => new Option(l.name || l.id, l.id)));
    sel.value = cur ?? ""; sel.setAttribute("aria-label", `${who} ${label.toLowerCase()}`);
    sel.addEventListener("change", () => pick(sel.value || null));
    return el("label", { className: "lenrow" }, label, sel);
  };
  if (by.kind === "spread") {
    if (!MEASURE) card.append(el("p", { className: "mute small", textContent: "No measure is set, so the slots lie inside one step. Set a measure (beside Pace) to spread the hits over several steps." }));
    const rot = by.rotate ?? 0, lv = by.hits.levels, most = lv ? lv.base + lv.edges.length : by.hits.fixed;
    // A layer gives 1 hit at its lowest and `k` at its highest, in k equal parts of its range.
    const hits = (field, k) => { if (!field) return { fixed: k }; const [a, b] = domainFor(field); return { levels: { field, edges: Array.from({ length: k - 1 }, (_, i) => a + ((b - a) * (i + 1)) / k), base: 1 } }; };
    const W = 240, svg = sv("svg", { viewBox: `0 0 ${W} 22`, class: "spreadpic", "aria-hidden": "true" }), on = new Set(spreadSlots(Math.min(most, by.grid), by.grid, rot));
    for (let i = 0; i < by.grid; i++) svg.append(sv("circle", { cx: (((i + 0.5) / by.grid) * W).toFixed(1), cy: 11, r: Math.min(6, W / by.grid / 2.6).toFixed(1), fill: on.has(i) ? trackColor(tr, 0) : "none", stroke: trackColor(tr, 0), "stroke-width": "1.2" }));
    const hw = (x) => slug(x, "hit");
    card.append(svg, from("Number of hits", lv?.field, (f) => write({ hits: hits(f, f ? Math.max(2, most) : most) }, f ? `1 to ${Math.max(2, most)} hits, following ${layerById(f)?.name || f}` : hw(most))),
      range(lv ? "Most hits" : "Hits", most, lv ? 2 : 1, by.grid, String, (k) => write({ hits: hits(lv?.field, k) }, lv ? `1 to ${hw(k)}` : hw(k))),
      el("p", { className: "small mute", textContent: `Slots in each ${per}` }),
      picker(`${who} slots`, [...new Set([2, 3, 4, 5, 6, 7, 8, 12, 16, by.grid])].sort((a, b) => a - b).map((n) => ({ value: n, label: String(n) })), by.grid, (n) => { const k = Math.min(most, n); write({ grid: n, rotate: rot % n, hits: hits(lv?.field, k) }, `${n} slots in each ${per}`); }, { kind: "seg" }),
      range("Turn", rot, 0, by.grid - 1, (x) => (x ? `${slug(x, "slot")} later` : "not turned"), (x) => write({ rotate: x }, x ? `turned ${slug(x, "slot")} later` : "not turned")));
  } else if (by.kind === "grid") {
    const cells = [...by.steps], n = cells.length, c = by.cell || { steps: 1 }, sp = DOC.clock.step_seconds, dur = (q) => (q.per_step ? sp / q.per_step : sp * q.steps), key = (q) => (q.per_step ? `p${q.per_step}` : `s${q.steps}`);
    const g = el("div", { className: "cellrow", role: "group" }); g.setAttribute("aria-label", `${who} grid, ${slug(n, "cell")}`);
    cells.forEach((x, i) => {
      const b = el("button", { type: "button", className: i % 4 ? "" : "beat" });
      b.setAttribute("aria-pressed", String(x === "x")); b.setAttribute("aria-label", `Cell ${i + 1}`);
      b.addEventListener("click", () => { const y = [...cells]; y[i] = x === "x" ? "." : "x"; write({ steps: y.join("") }, `cell ${i + 1} ${x === "x" ? "off" : "on"}`); });
      g.append(b);
    });
    const rates = [{ per_step: 8 }, { per_step: 4 }, { per_step: 2 }, { steps: 1 }, { steps: 2 }, { steps: 4 }, { steps: 8 }].filter((q) => (dur(q) >= 0.05 && dur(q) <= 4) || key(q) === key(c));
    if (!rates.some((q) => key(q) === key(c))) rates.push(c);
    card.append(roving(g),
      inline("Cells", picker(`${who} grid length`, [...new Set([4, 8, 12, 16, 32, n])].sort((a, b) => a - b).map((k) => ({ value: k, label: String(k) })), n, (k) => write({ steps: by.steps.repeat(Math.ceil(k / n)).slice(0, k) }, slug(k, "cell")), { kind: "seg" })),
      el("p", { className: "small mute", textContent: `One cell, in steps (${dur(c).toFixed(2)} s)` }), picker(`${who} grid cell`, rates.map((q) => ({ value: key(q), label: q.per_step ? `1/${q.per_step}` : String(q.steps), aria: q.per_step ? `1/${q.per_step} step` : slug(q.steps, "step"), hint: `${dur(q).toFixed(2)} s` })), key(c), (k) => write({ cell: rates.find((q) => key(q) === k) }, `one cell ${k.startsWith("p") ? `1/${k.slice(1)} step` : slug(Number(k.slice(1)), "step")}`), { kind: "seg" }));
  } else if (by.kind === "chance") {
    const b = by.chance.bind, top = b ? b.range[1] : by.chance.fixed, pc = (x) => `${Math.round(x * 100)}%`;
    const make = (field, x) => (field ? { bind: { field, domain: domainFor(field), range: [0, x], flip: !!b?.flip, round: false } } : { fixed: x });
    card.append(from("Chance", b?.field, (f) => write({ chance: make(f, f ? Math.max(top, 0.05) : top) }, f ? `chance follows ${layerById(f)?.name || f}` : `chance ${pc(top)}`)),
      range(b ? "Highest chance" : "How likely", top, b ? 0.05 : 0, 1, pc, (x) => write({ chance: make(b?.field, x) }, `chance ${b ? "up to " : ""}${pc(x)}`), 0.05));
    if (b) card.append(picker(`${who} chance direction`, [{ value: false, label: "More where high" }, { value: true, label: "More where low" }], !!b.flip, (f) => write({ chance: { bind: { ...b, flip: f } } }, f ? "more where the layer is low" : "more where the layer is high"), { kind: "seg" }));
    const again = el("button", { type: "button", textContent: "Draw again", title: "Another draw with the same chances; a take keeps its draw" });
    again.addEventListener("click", () => write({ seed: ((by.seed ?? 0) + 1) % 4294967296 }, `draw ${(by.seed ?? 0) + 1}`));
    card.append(el("div", { className: "row" }, again, el("span", { className: "mute small", textContent: `Draw ${by.seed ?? 0}` })));
  } else if (by.kind === "event") {
    const k = typeof by.on === "string" ? by.on : Object.keys(by.on)[0], q = typeof by.on === "string" ? null : by.on[k];
    card.append(picker(`${who} events`, HAPPENS.map(([v, l]) => ({ value: v, label: l })), k, (v) => write({ on: v === "peak" || v === "trough" ? v : { [v]: q ?? (v === "jumps" ? 0.9 : 0.5) } }, `at ${HAPPENS.find((x) => x[0] === v)[1].toLowerCase()}`), { kind: "chips" }));
    if (q != null) card.append(range(k === "jumps" ? "Changes from this percentile up" : "Percentile", Math.round(q * 100), 0, 100, String, (x) => write({ on: { [k]: x / 100 } }, `percentile ${x}`)));
  } else if (by.kind === "every") {
    const off = by.offset ?? 0;
    card.append(range("Every", by.every, 1, Math.max(32, by.every), (x) => slug(x, "step"), (x) => write({ every: x, offset: Math.min(off, x - 1) }, `every ${slug(x, "step")}`)),
      range("Starting", off, 0, Math.max(1, by.every - 1), (x) => `${slug(x, "step")} in`, (x) => write({ offset: Math.min(x, by.every - 1) }, `starting ${slug(x, "step")} in`)));
  }
  card.append(inline("Between hits", picker(`${who} between hits`, [{ value: "rest", label: "Rest", hint: hold ? "The drone opens for one cell, then closes" : "Each note rings for its length" }, { value: "hold", label: "Hold", hint: hold ? "The drone keeps the hit's level until the next, or until the data rests" : "Each note lasts until the next hit, or until the data rests" }], s.between ?? "rest", (b) => put({ ...s, between: b }, b === "hold" ? "each hit held until the next" : "rests between hits"), { kind: "seg" })));
  return card;
}
// The drum channels: the Brewer's V4 channels, each fixed or following a layer
// with one value a step, with its range and levels; each level chip hears one hit.
const DRUM_CH = [
  { key: "accent", name: "Accent", hint: "How hard each hit lands", lo: -24, hi: 0, step: 1, rest: -6, def: [-18, 0], words: (x) => `${x > 0 ? "+" : x < 0 ? "−" : ""}${Math.abs(Math.round(x))} dB` },
  { key: "decay", name: "Decay", hint: "How long each hit rings", lo: 0.02, hi: 1, step: 0.01, rest: 0.15, def: [0.04, 0.45], words: (x) => `${Math.round(x * 1000)} ms` },
  { key: "chance", name: "Hit chance", hint: "How many plain hits sound; accents always do", lo: 0, hi: 1, step: 0.05, rest: 1, def: [0.2, 0.95], words: (x) => `${Math.round(x * 100)}%` },
  { key: "tuning", name: "Tuning", hint: "The drums' pitch, in semitones", lo: -12, hi: 12, step: 1, rest: 0, def: [-7, 8], words: (x) => `${x > 0 ? "+" : x < 0 ? "−" : ""}${Math.abs(Math.round(x))} st` },
];
function drumCards(tr) {
  const em = tr.emitter, who = tr.name || tr.id, ep = `/tracks/@${tr.id}/emitter`, out = [];
  const set = (key, v, words) => edit([v == null ? (key in em ? { op: "remove", path: `${ep}/${key}` } : null) : { op: key in em ? "replace" : "add", path: `${ep}/${key}`, value: v }].filter(Boolean), `${who}: ${words}`);
  // Drums read layers with one value a step; a layer of many voices is shown disabled.
  const stepOnly = (id) => { const f = FIELD_LIST.find((x) => x.name === id); return !f || f.voices == null; };
  const layers = (DOC.layers || []).filter((l) => l.loaded);
  for (const c of DRUM_CH) {
    const bf = em[c.key]?.bind?.field, lays = bf && !layers.some((l) => l.id === bf) ? [...layers, layerById(bf) || { id: bf, name: bf }] : layers; // a bound field always shows
    const n = em[c.key], b = n?.bind, lc = c.name.toLowerCase(), card = el("div", { className: "card" });
    card.append(el("h3", { textContent: c.name }), el("p", { className: "hint", textContent: c.hint }));
    const opts = [{ value: "", label: "Fixed", hint: "The same at every step" }, ...lays.map((l) => ({ value: l.id, label: l.name || l.id, color: l.of ? layerColor(l) : null, disabled: !stepOnly(l.id), hint: stepOnly(l.id) ? `Follows ${l.name || l.id}` : `${l.name || l.id} has a value for each site: use a summary layer (one value a step)` }))];
    card.append(picker(`${who} ${lc} from`, opts, b ? b.field : "", (v) => {
      if (!v) return set(c.key, null, `${lc} fixed at ${c.words(c.rest)}`);
      set(c.key, { bind: { field: v, domain: domainFor(v), range: b ? b.range : c.def, ...(b?.flip ? { flip: true } : {}), ...(b ? (b.levels ? { levels: b.levels } : {}) : { levels: 4 }) } }, `${lc} follows ${layerById(v)?.name || v}`);
    }, { kind: "chips" }));
    const slider = (label, value, onset) => { const r = el("input", { type: "range", min: String(c.lo), max: String(c.hi), step: String(c.step), value: String(value) }); r.setAttribute("aria-label", `${who} ${lc} ${label.toLowerCase()}`); r.setAttribute("aria-valuetext", c.words(value)); const o = el("output", { className: "mono", textContent: c.words(value) }); r.addEventListener("input", () => { o.textContent = c.words(Number(r.value)); r.setAttribute("aria-valuetext", o.textContent); }); r.addEventListener("change", () => onset(Number(r.value))); return el("label", { className: "rng" }, el("span", { textContent: label }), o, r); };
    if (b) {
      const [lo, hi] = b.range;
      card.append(slider("Lowest", lo, (x) => set(c.key, { bind: { ...b, range: [x, hi] } }, `${lc} from ${c.words(x)}`)), slider("Highest", hi, (x) => set(c.key, { bind: { ...b, range: [lo, x] } }, `${lc} to ${c.words(x)}`)));
      const L = b.levels || 0, setL = (k) => { const nb = { ...b }; if (k) nb.levels = Math.max(2, Math.min(12, k)); else delete nb.levels; set(c.key, { bind: nb }, k ? `${lc} in ${nb.levels} levels` : `${lc} smooth`); };
      card.append(picker(`${who} ${lc} levels`, [{ value: 0, label: "Smooth" }, { value: 2, label: "2" }, { value: 4, label: "4" }, { value: 6, label: "6" }], [0, 2, 4, 6].includes(L) ? L : -1, setL, { kind: "seg" }));
      if (L) {
        const row = el("div", { className: "pick-chips lvchips", role: "group" }); row.setAttribute("aria-label", `${who} ${lc} levels, low to high`);
        Array.from({ length: L }, (_, k) => lo + ((hi - lo) * k) / (L - 1)).forEach((x, k) => {
          const bt = el("button", { type: "button", title: `Hear level ${k + 1}` }, el("span", { className: "cap", textContent: c.words(x) }));
          bt.setAttribute("aria-label", `Level ${k + 1} of ${L}, ${c.words(x)}: hear it`);
          bt.addEventListener("click", () => hearDrumAt(tr, c.key, x));
          row.append(bt);
        });
        card.append(roving(row));
      }
    } else card.append(slider("Value", n?.fixed ?? c.rest, (x) => set(c.key, Math.abs(x - c.rest) < 1e-9 ? null : { fixed: x }, `${lc} at ${c.words(x)}`)));
    if (c.key === "chance") {
      const sh = el("button", { type: "button", textContent: "Shuffle", title: "Another draw of which plain hits sound; the pattern stays" });
      sh.addEventListener("click", () => { const nx = ((em.seed ?? 0) + 1) >>> 0; set("seed", nx || null, `shuffled (draw ${nx})`); }); // u32 wrap
      card.append(sh);
    }
    out.push(card);
  }
  return out;
}
// What a drum track plays at step k: its drums by their short names, or rest.
function drumWords(ci, k) {
  const hs = (SCORE.hits || []).filter((h) => h.track === ci && h.bar === k);
  return hs.length ? [...new Set(hs.map((h) => KIT.drums.find((d) => d.id === h.drum)?.label || h.drum))].join(", ") : "rest";
}
async function hearDrumAt(tr, key, x) {
  const r = tr.emitter.rows.find((q) => q.id === DRUMS.row) || tr.emitter.rows[0];
  const p = { accent: -6, decay: 0.15, tune: 0, [key === "tuning" ? "tune" : key]: x };
  if (key === "chance") {
    try { await ensureAudio(); if (tr.emitter.kit) await ASSETS.ensure(["kit"]); if (!GRAPH) makePlayer(); if (CTX.state !== "running") await CTX.resume();
      const n = Math.round(8 * x), on = new Set([0, 4, 2, 6, 1, 5, 3, 7].slice(0, n)), t0 = CTX.currentTime + 0.03;
      for (let q = 0; q < 8; q++) if (on.has(q)) GRAPH.hit({ drum: r.drum, ...kitFor(tr.emitter, r.drum), amp: 10 ** ((-6 + (r.level_db ?? 0)) / 20), decay: 0.12, tune: 0, pan: r.pan ?? 0 }, t0 + q * 0.125);
    } catch (e) { toast(`Not heard: ${e.message}`); }
    return;
  }
  try { await ensureAudio(); if (tr.emitter.kit) await ASSETS.ensure(["kit"]); if (!GRAPH) makePlayer(); if (CTX.state !== "running") await CTX.resume(); GRAPH.hit({ drum: r.drum, ...kitFor(tr.emitter, r.drum), amp: 10 ** (((p.accent) + (r.level_db ?? 0)) / 20), decay: p.decay, tune: Math.round(p.tune), pan: r.pan ?? 0 }, CTX.currentTime + 0.03); }
  catch (e) { toast(`Not heard: ${e.message}`); }
}
// The channel's range in a picture: for pitch, a four-octave strip from the C at or
// below the root with the scale lit and the span marked (paler past the top where voices
// spread); for loudness and brightness, a wedge with the span marked. Decorative: the sliders
// under it carry the values.
function rangePicture(c, b, em, degMidi) {
  const W = 280, H = 34, svg = sv("svg", { viewBox: `0 0 ${W} ${H}`, class: "rangepic", "aria-hidden": "true" });
  if (c.key === "degree") {
    const h = DOC.harmony, c0 = h.root_midi - (h.root_midi % 12), cell = W / 48, inScale = new Set(h.scale.map((x) => (h.root_midi + x) % 12));
    for (let k = 0; k < 48; k++) {
      const m = c0 + k, pc = m % 12, black = [1, 3, 6, 8, 10].includes(pc);
      svg.append(sv("rect", { x: (k * cell).toFixed(1), y: black ? 4 : 10, width: (cell - 1).toFixed(1), height: black ? 14 : 18, rx: 1, class: pc === h.root_midi % 12 ? "kroot" : inScale.has(pc) ? "kscale" : black ? "kblack" : "kwhite" }));
      if (pc === 0) { const t = sv("text", { x: k * cell + 1, y: H - 1 }); t.textContent = `C${Math.floor(m / 12) - 1}`; svg.append(t); }
    }
    const x = (m) => Math.max(0, Math.min(W, (m - c0) * cell));
    const lo = degMidi(Math.round(b.range[0])), hi = degMidi(Math.round(b.range[1])), spread = em.register ? (Math.max(1, voicesOf(em)) - 1) * em.register.spacing_degrees : 0;
    const top = degMidi(Math.round(b.range[1]) + spread);
    if (top > hi) svg.append(sv("rect", { x: x(hi), y: 0, width: Math.max(2, x(top + 1) - x(hi)), height: 3, class: "spanx" }));
    svg.append(sv("rect", { x: x(Math.min(lo, hi)), y: 0, width: Math.max(2, x(Math.max(lo, hi) + 1) - x(Math.min(lo, hi))), height: 3, class: "span" }));
  } else {
    const X = (v) => ((v - c.lo) / (c.hi - c.lo)) * W;
    svg.append(sv("polygon", { points: `0,${H - 4} ${W},${H - 4} ${W},4`, class: "wedge" }));
    const [a, z] = [Math.min(...b.range), Math.max(...b.range)];
    svg.append(sv("polygon", { points: `${X(a)},${H - 4} ${X(z)},${H - 4} ${X(z)},${H - 4 - (X(z) / W) * (H - 8)} ${X(a)},${H - 4 - (X(a) / W) * (H - 8)}`, class: "wedgeon" }));
  }
  return svg;
}
// How many voices a track's emitter plays (from the compiled score's track table).
function voicesOf(em) { const f = FIELD_LIST.find((x) => x.name === em.gate); return f?.voices ?? 1; }
// Hear one level (the Brewer's legend chips): three short notes at that level, with the
// take ducked under them. No op: the take is unchanged.
async function audition(tr, c, x, degMidi) {
  try {
    await ensureAudio(); if (!GRAPH) makePlayer();
    if (CTX.state !== "running") await CTX.resume();
    const kind = tr.kind === "drone" || tr.kind === "texture" ? Object.keys(GRAPH.voiceOf)[0] : tr.kind;
    await ASSETS.ensure([kind]);
    const em = tr.emitter, t0 = CTX.currentTime + 0.05;
    const midi = c.key === "degree" ? degMidi(Math.round(x)) : em.type === "hold" ? em.midi : degMidi(4);
    const vel = c.key === "velocity" || c.key === "level" ? x : 0.6, bright = c.key === "bright" ? x : undefined;
    GRAPH.setVolume(VOL * 0.2); clearTimeout(AUDT); AUDT = setTimeout(() => GRAPH?.setVolume(VOL), 1400); // one timer
    for (let k = 0; k < 3; k++) GRAPH.note({ t: 0, dur: 0.32, midi, vel, pan: 0, voice: 0, bar: 0, kind, bright, gain: 1 / 0.2 * 0.5 }, t0 + k * 0.4);
    say(`${c.name} level ${outWordsFor(c, x, degMidi)}`);
  } catch (e) { toast(`Not heard: ${e.message}`); }
}
const outWordsFor = (c, x, degMidi) => (c.key === "degree" ? noteName(degMidi(Math.round(x))) : c.key === "bright" ? `${Math.round(300 * 16 ** x)} hertz` : fmtAxis(x));
// The stereo arc: Spread or Fixed; a fan of one dot per voice at its pan.
function stereoArc(tr, who, path, own) {
  const pan = tr.strip.pan, mode = pan?.fixed != null ? "fixed" : "spread", W = 240, H = 92, cx = W / 2, cy = H - 8, r = 74;
  const card = el("div", { className: "card" }, el("h3", { textContent: "Pan" }));
  const write = (value, words) => edit([{ op: "pan" in tr.strip ? "replace" : "add", path: `${path}/strip/pan`, value }], `${who}: ${words}`);
  const svg = sv("svg", { viewBox: `0 0 ${W} ${H}`, class: "arc", "aria-hidden": "true" });
  svg.append(sv("path", { d: `M ${cx - r} ${cy} A ${r} ${r} 0 0 1 ${cx + r} ${cy}`, class: "arcline" }));
  for (const [x, t] of [[cx - r - 2, "L"], [cx + r + 2, "R"]]) { const tx = sv("text", { x, y: cy + 4, "text-anchor": x < cx ? "end" : "start" }); tx.textContent = t; svg.append(tx); }
  svg.append(sv("circle", { cx, cy, r: 4, class: "listener" }));
  const dot = (p) => { const a = Math.PI / 2 - p * (Math.PI / 2) * 0.95; svg.append(sv("circle", { cx: cx + r * Math.cos(a) * (p < 0 ? 1 : 1), cy: cy - r * Math.sin(a), r: 4, fill: trackColor(tr, 0) })); };
  const nv = own?.voices ?? 1;
  if (mode === "fixed") dot(pan.fixed);
  else { const w = pan?.spread?.width ?? 0; for (let k = 0; k < nv; k++) dot(nv === 1 ? 0 : -w + (2 * w * k) / (nv - 1)); }
  card.append(svg);
  card.append(picker(`${who} pan mode`, [{ value: "spread", label: "Spread", hint: "Voices placed across the field in an order" }, { value: "fixed", label: "Fixed", hint: "Every voice at one place" }], mode,
    (m) => write(m === "fixed" ? { fixed: 0 } : { spread: { order: "lon", width: 0.7 } }, m === "fixed" ? "every voice centred" : "spread west to east"), { kind: "seg" }));
  if (mode === "spread") {
    const w = pan?.spread?.width ?? 0, ord = pan?.spread?.order ?? "lon";
    card.append(picker(`${who} pan width`, [[0, "Centre"], [0.3, "Narrow"], [0.7, "Wide"], [1, "Full"]].map(([v, l]) => ({ value: v, label: l, hint: `${Math.round(v * 100)}% of the field` })), [0, 0.3, 0.7, 1].includes(w) ? w : -1,
      (v) => write(v > 0 ? { spread: { order: ord, width: v } } : null, v > 0 ? `spread ${Math.round(v * 100)} percent` : "centred"), { kind: "seg" }));
    const rg = el("input", { type: "range", min: "0", max: "1", step: "0.05", value: String(w) });
    rg.setAttribute("aria-label", `${who} pan spread width`); rg.setAttribute("aria-valuetext", `${Math.round(w * 100)} percent wide`);
    const o = el("output", { className: "mono", textContent: `${Math.round(w * 100)}%` });
    rg.addEventListener("input", () => { o.textContent = `${Math.round(Number(rg.value) * 100)}%`; rg.setAttribute("aria-valuetext", `${o.textContent} wide`); });
    rg.addEventListener("change", () => { const x = Number(rg.value); write(x > 0 ? { spread: { order: ord, width: x } } : null, x > 0 ? `spread ${Math.round(x * 100)} percent` : "centred"); });
    card.append(el("label", { className: "lenrow" }, "Width", rg, o));
    if (nv > 1) card.append(picker(`${who} pan order`, [["lon", "West to east"], ["lat", "South to north"], ["elevation", "Low to high"], ["listed", "As listed"]].map(([v, l]) => ({ value: v, label: l })), ord,
      (v) => write({ spread: { order: v, width: w || 0.7 } }, `spread ${v === "lon" ? "west to east" : v === "lat" ? "south to north" : v === "elevation" ? "low to high" : "as listed"}`), { kind: "seg" }));
  } else {
    const x0 = pan.fixed, rg = el("input", { type: "range", min: "-1", max: "1", step: "0.05", value: String(x0) });
    const words = (x) => (Math.abs(x) < 0.025 ? "centre" : `${Math.round(Math.abs(x) * 100)} ${x < 0 ? "left" : "right"}`);
    rg.setAttribute("aria-label", `${who} pan position`); rg.setAttribute("aria-valuetext", words(x0));
    const o = el("output", { className: "mono", textContent: words(x0) });
    rg.addEventListener("input", () => { o.textContent = words(Number(rg.value)); rg.setAttribute("aria-valuetext", o.textContent); });
    rg.addEventListener("change", () => write({ fixed: Number(rg.value) }, `at ${words(Number(rg.value))}`));
    card.append(el("label", { className: "lenrow" }, "Position", rg, o));
  }
  return card;
}

// Measures: bar i is in measure measureOf(i) (from 0, counted over the bars played). Edges snap
// to them while Snap is on: a start to its measure's first bar, an end to its last.
const measureOf = (i) => Math.floor((i + MEASURE.off) / MEASURE.steps);
const measureCount = () => measureOf(SCORE.bars.length - 1) + 1;
const measureWords = (i) => (MEASURE ? `measure ${measureOf(i) + 1} of ${measureCount()}` : "");
const snapStart = (i) => (MEASURE && SNAP ? Math.max(0, measureOf(i) * MEASURE.steps - MEASURE.off) : i);
const snapEnd = (i) => (MEASURE && SNAP ? Math.min(SCORE.bars.length - 1, (measureOf(i) + 1) * MEASURE.steps - MEASURE.off - 1) : i);
const edgeStep = (d) => (MEASURE && SNAP ? d * MEASURE.steps : d);
const barWords = (i) => `${SCORE.bars[i].label}${MEASURE ? `, ${measureWords(i)}` : ""}`;
// Faint lines at the measures' starts, when they are far enough apart to read.
function measureLines(lane) {
  if (!MEASURE || measureCount() > 160) return;
  for (let i = MEASURE.off ? MEASURE.steps - MEASURE.off : MEASURE.steps; i < SCORE.bars.length; i += MEASURE.steps) {
    const m = el("span", { className: "mline", "aria-hidden": "true" }); m.style.left = `${xOf(SCORE.bars[i].t) * 100}%`; lane.append(m);
  }
}
// The time ruler and the major grid share one set of periods: months for a span of up to 40,
// then years, five years, decades and on, so a long take is never left without either: the lanes
// need a vertical line at each major step to be read against the ruler.
function majorPeriods() {
  const b = SCORE.bars, iso = (lab) => /^\d{4}-\d{2}/.test(lab), out = [];
  if (!b.length) return out;
  const group = (key, name) => {
    const g = [];
    for (let i = 0; i < b.length; i++) if (!i || key(b[i].label) !== key(b[i - 1].label)) g.push({ i, label: name(b[i].label) });
    return g;
  };
  if (!b.every((x) => iso(x.label))) return group((l) => l.slice(0, 3), (l) => l);
  const y = (l) => Number(l.slice(0, 4)), mon = (l) => new Date(`${l.slice(0, 7)}-01T00:00:00Z`).toLocaleString("en", { month: "short", timeZone: "UTC" });
  for (const [key, name] of [
    [(l) => l.slice(0, 7), mon], [(l) => l.slice(0, 4), (l) => l.slice(0, 4)],
    [(l) => Math.floor(y(l) / 5), (l) => String(Math.floor(y(l) / 5) * 5)], [(l) => Math.floor(y(l) / 10), (l) => `${Math.floor(y(l) / 10) * 10}s`],
    [(l) => Math.floor(y(l) / 25), (l) => String(Math.floor(y(l) / 25) * 25)], [(l) => Math.floor(y(l) / 100), (l) => `${Math.floor(y(l) / 100) * 100}s`],
  ]) { const g = group(key, name); if (g.length <= 40) return g; }
  return [];
}
// Lines at the major periods' starts, a little stronger than the measures'.
function majorLines(lane) {
  for (const p of majorPeriods().slice(1)) { const m = el("span", { className: "yline", "aria-hidden": "true" }); m.style.left = `${xOf(SCORE.bars[p.i].t) * 100}%`; lane.append(m); }
}
function renderRuler() {
  const b = SCORE.bars, [t0, t1] = tSpan(), ps = majorPeriods();
  const cells = ps.map((p, k) => {
    const end = k + 1 < ps.length ? b[ps[k + 1].i].t : b[b.length - 1].t + b[b.length - 1].dur;
    return el("div", { textContent: p.label, style: `width:${((end - b[p.i].t) / (t1 - t0)) * 100}%` });
  });
  $("ruler").replaceChildren(...cells);
  $("loopa").max = $("loopb").max = String(b.length - 1);
}
function heardTrack(tr) {
  const anySolo = DOC.tracks.some((t) => t.strip.solo && SCORE.tracks.some((s) => s.id === t.id));
  return !tr.strip.mute && (!anySolo || tr.strip.solo) && tr.strip.level > 0;
}
function renderTracks() {
  const compiled = new Map((SCORE.tracks || []).map((t, i) => [t.id, i]));
  const rows = [];
  DOC.tracks.forEach((tr, ti) => {
    if (!compiled.has(tr.id)) return;
    const color = trackColor(tr, ti);
    const row = el("div", { className: `track${tr.id === selTrack ? " sel" : ""}${heardTrack(tr) ? "" : " silent"}` });
    const name = el("button", { type: "button", className: "tname", textContent: tr.name || tr.id });
    name.setAttribute("aria-pressed", String(tr.id === selTrack));
    name.addEventListener("click", () => { selTrack = tr.id; if (tr.layer) selLayer = tr.layer; REG.id = null; renderAll(); });
    const grip = el("button", { type: "button", className: "grip", textContent: "⋮⋮", title: "Drag to move this track, or Alt+Up and Alt+Down" });
    grip.setAttribute("aria-label", `Move ${tr.name || tr.id}`);
    grip.setAttribute("aria-description", "Up and Down arrows, or Alt+Up and Alt+Down anywhere, move the selected track");
    grip.addEventListener("keydown", (e) => { if (e.key === "ArrowUp" || e.key === "ArrowDown") { e.preventDefault(); e.stopPropagation(); moveTrack(tr.id, e.key === "ArrowUp" ? -1 : 1); } });
    grip.addEventListener("pointerdown", () => (row.draggable = true));
    for (const ev of ["pointerup", "pointercancel"]) grip.addEventListener(ev, () => (row.draggable = false));
    row.addEventListener("dragstart", (e) => { e.dataTransfer.setData("text/x-sg-track", tr.id); e.dataTransfer.effectAllowed = "move"; row.classList.add("dragging"); });
    row.addEventListener("dragend", () => { row.draggable = false; row.classList.remove("dragging"); });
    row.addEventListener("dragover", (e) => { if (!e.dataTransfer.types.includes("text/x-sg-track")) return; e.preventDefault(); const r = row.getBoundingClientRect(), after = e.clientY > r.top + r.height / 2; row.classList.toggle("dropafter", after); row.classList.toggle("dropbefore", !after); });
    row.addEventListener("dragleave", () => row.classList.remove("dropafter", "dropbefore"));
    row.addEventListener("drop", (e) => { const id = e.dataTransfer.getData("text/x-sg-track"); row.classList.remove("dropafter", "dropbefore"); if (!id) return; e.preventDefault(); const r = row.getBoundingClientRect(); moveTrack(id, { id: tr.id, after: e.clientY > r.top + r.height / 2 }); });
    // The desk strip: number, swatch, name and voice chip; then mute, solo and a fader
    // that reads in decibels with a tick at unity.
    const sw = el("span", { className: "sw" }); sw.style.background = color; sw.setAttribute("aria-hidden", "true");
    const vs = VOICES.voices || {}, kernel = tr.emitter.type === "kernel", held = tr.emitter.type === "hold", drums = tr.emitter.type === "drums";
    const chip = el("button", { type: "button", className: "vchip", textContent: drums ? "Kit" : held ? `Drone ${noteName(tr.emitter.midi)}` : vs[tr.kind]?.label || tr.kind, title: drums ? "5 · Open its pattern in the Drums pane" : held ? "6 · Open the Drones pane" : "Choose this track's voice" });
    chip.setAttribute("aria-label", `${tr.name || tr.id} voice: ${chip.textContent}`); if (!drums && !held) chip.setAttribute("aria-haspopup", "dialog");
    chip.addEventListener("click", () => { if (held) { showPane("drones"); setTimeout(() => $("dronespane").querySelector("button, input")?.focus(), 0); } else if (drums) { DRUMS.track = tr.id; DRUMS.from = chip.getAttribute("aria-label"); showPane("drums"); setTimeout(() => $("drumspane").querySelector("[role=grid] button[tabindex='0']")?.focus(), 0); } else voiceBrowser(chip, tr); });
    const ctl = el("div", { className: "ctl" }, el("div", { className: "tnamerow" }, grip, el("span", { className: "tnum mono", textContent: String(rows.length + 1) }), sw, name, chip));
    const ms = (key, label) => {
      const b = el("button", { type: "button", className: `ms ms-${key}`, textContent: label[0], title: label });
      b.setAttribute("aria-pressed", String(!!tr.strip[key])); b.setAttribute("aria-label", `${label} ${tr.name || tr.id}`);
      b.addEventListener("click", () => edit([{ op: "replace", path: `/tracks/@${tr.id}/strip/${key}`, value: !tr.strip[key] }], `${tr.name} ${tr.strip[key] ? "un" : ""}${label.toLowerCase()}${label === "Mute" ? "d" : "ed"}`));
      return b;
    };
    const db = (x) => (x <= 0 ? "−∞ dB" : `${(20 * Math.log10(x)).toFixed(1).replace("-", "−")} dB`), dbWords = (x) => (x <= 0 ? "silent" : `${Math.abs(20 * Math.log10(x)).toFixed(1)} decibels ${x < 1 ? "down" : x > 1 ? "up" : ""}`.trim());
    const lv = el("input", { type: "range", min: "0", max: "2", step: "0.05", value: String(tr.strip.level), disabled: kernel, title: kernel ? "A texture plays at level 1; mute or solo it" : "The track's fader" });
    lv.setAttribute("aria-label", `${tr.name || tr.id} level`); lv.setAttribute("aria-valuetext", dbWords(tr.strip.level));
    const out = el("output", { className: "mono", textContent: db(tr.strip.level) });
    lv.addEventListener("input", () => { out.textContent = db(Number(lv.value)); lv.setAttribute("aria-valuetext", dbWords(Number(lv.value))); });
    lv.addEventListener("change", () => edit([{ op: "replace", path: `/tracks/@${tr.id}/strip/level`, value: Number(lv.value) }], `${tr.name} level ${db(Number(lv.value))}`));
    const fader = el("span", { className: "fader" }, lv, el("span", { className: "unity", "aria-hidden": "true" }));
    ctl.append(el("div", { className: "ctlrow" }, ms("mute", "Mute"), ms("solo", "Solo"), fader, out));
    if (PHONE.matches && tr.id === selTrack) {
      const mv = (d, w) => { const b = el("button", { type: "button", className: `mv mv-${w}`, title: `Move this track ${w}`, textContent: w }); b.setAttribute("aria-label", `Move ${tr.name || tr.id} ${w}`); b.addEventListener("click", () => moveTrack(tr.id, d)); return b; };
      ctl.firstChild.append(mv(-1, "up"), mv(1, "down"));
    }
    const lane = el("div", { className: "lane" });
    measureLines(lane);
    majorLines(lane);
    const svg = sv("svg", { viewBox: "0 0 1000 62", preserveAspectRatio: "none", role: "img", "aria-label": `${tr.name || tr.id} over the take${heardTrack(tr) ? "" : ", silent"}` });
    try { svg.append(sv("path", { d: pathOf(medianRow(view(trackField(tr))), 1000, 62, 6), fill: "none", stroke: color, "stroke-width": "1", opacity: "0.45", "vector-effect": "non-scaling-stroke" })); } catch (_) { /* hidden */ }
    const ci = compiled.get(tr.id);
    for (const n of SCORE.notes) if (n.track === ci) svg.append(sv("rect", { x: (xOf(n.t) * 1000).toFixed(1), y: (54 - 46 * Math.min(1, n.vel * (n.gain ?? 1))).toFixed(1), width: "3", height: (46 * Math.min(1, n.vel * (n.gain ?? 1)) + 2).toFixed(1), rx: "1", fill: color }));
    // A drum track: one band per row, a tick per hit, taller when louder; nothing in blind
    // mode (hit density follows the data).
    if (drums && !blind()) {
      const rws = tr.emitter.rows, nr = Math.max(1, rws.length), bh = 54 / nr;
      // One path per row, not one node per hit: a dense lane stays a few nodes.
      const rix = new Map(rws.map((r, q) => [r.id, q])), d = rws.map(() => []);
      for (const h of SCORE.hits || []) if (h.track === ci) { const ri = rix.get(h.row) ?? 0, a = Math.min(1, h.amp * (h.gain ?? 1)), hh = bh * (0.35 + 0.65 * a) - 1; d[ri].push(`M${(xOf(h.t) * 1000 + 1).toFixed(1)} ${(4 + ri * bh + bh - 1).toFixed(1)}v${(-hh).toFixed(1)}`); }
      d.forEach((p) => { if (p.length) svg.append(sv("path", { d: p.join(""), stroke: color, "stroke-width": "2", fill: "none", class: "hitmark" })); });
    }
    const ds = SCORE.drone.filter((d) => d.track === ci), top = Math.max(1e-9, ...ds.map((d) => d.level));
    // A texture (a kernel's noise band) draws its envelope, bar by bar.
    for (const x of SCORE.texture.filter((q) => q.track === ci)) {
      const env = x.env || [], w = (xOf(x.t + x.dur) - xOf(x.t)) * 1000, x0 = xOf(x.t) * 1000;
      if (!env.some((v) => v > 0)) continue;
      const pts = env.map((v, k) => `${(x0 + (k / Math.max(1, env.length - 1)) * w).toFixed(1)},${(58 - 44 * (v ?? 0)).toFixed(1)}`);
      svg.append(sv("polygon", { points: `${x0.toFixed(1)},58 ${pts.join(" ")} ${(x0 + w).toFixed(1)},58`, fill: color, opacity: "0.5" }));
    }
    for (const d of ds) svg.append(sv("rect", { x: (xOf(d.t) * 1000).toFixed(1), y: (58 - 40 * (d.level / top)).toFixed(1), width: Math.max(1, (xOf(d.t + d.dur) - xOf(d.t)) * 1000).toFixed(1), height: (40 * (d.level / top)).toFixed(1), fill: color, opacity: "0.55" }));
    const ltip = el("div", { className: "ltip", hidden: true });
    lane.append(svg, el("div", { className: "loopband" }), el("div", { className: "head" }), ltip);
    regionCards(tr, lane);
    for (const bk of chordBlocks().slice(1)) { const g = el("div", { className: "cguide" }); g.style.left = `${(bk.a / SCORE.bars.length) * 100}%`; lane.append(g); }
    // Lane readout: the step, the track's value there, and the note it plays.
    lane.addEventListener("mousemove", (e) => {
      const r = lane.getBoundingClientRect(), [a, b] = tSpan(), t = a + ((e.clientX - r.left) / r.width) * (b - a), k = barAt(t);
      const bar = SCORE.bars[k]; if (!bar) return;
      let v = null; try { v = medianRow(view(trackField(tr)))[k]; } catch (_) { /* hidden */ }
      const nn = SCORE.notes.find((n) => n.track === ci && n.bar === k), dr = SCORE.drone.find((d) => d.track === ci && d.level > 0 && t >= d.t && t < d.t + d.dur);
      if (drums) { ltip.textContent = `${bar.label}${blind() ? "" : ` · ${drumWords(ci, k)}`}`; ltip.style.left = `${Math.min(r.width - 150, Math.max(0, e.clientX - r.left + 8))}px`; ltip.hidden = false; return; }
      ltip.textContent = `${bar.label}${blind() ? "" : ` · ${v == null ? "rest" : fmtAxis(v)}`}${nn ? ` · ${noteName(nn.midi)}` : dr ? ` · ${noteName(dr.midi)}` : ""}`;
      ltip.style.left = `${Math.min(r.width - 150, Math.max(0, e.clientX - r.left + 8))}px`; ltip.hidden = false;
    });
    lane.addEventListener("mouseleave", () => (ltip.hidden = true));
    lane.addEventListener("click", (e) => { const r = lane.getBoundingClientRect(); const [a, b] = tSpan(); seek(a + ((e.clientX - r.left) / r.width) * (b - a)); });
    row.append(ctl, lane);
    rows.push(row);
  });
  $("tracks").replaceChildren(...rows);
  placeLoop(); placeHeads(nowT());
}
// The voice browser: every voice the track can take, grouped by family. Up and
// Down move, Space hears one note at the take's root, Enter assigns, Esc cancels.
function voiceBrowser(anchor, tr) {
  const vs = VOICES.voices || {}, kinds = Object.keys(RENDER.shared.kinds), em = tr.emitter;
  const allowed = em.type === "kernel" ? kinds.filter((k) => vs[k]?.family === "noise" || String(RENDER.shared.kinds[k].instrument).startsWith("synth:")) : kinds.filter((k) => vs[k] && vs[k].family !== "noise" && k !== "drone");
  let order = (VOICES.families || []).flatMap((f) => allowed.filter((k) => vs[k]?.family === f.id));
  if (!order.length) order = allowed; // voices.json missing: the render kinds by name
  if (!order.length) return;
  const list = el("ul", { className: "vlist", role: "listbox", tabIndex: 0 }); list.setAttribute("aria-label", `Voices for ${tr.name || tr.id}`);
  let at = Math.max(0, order.indexOf(tr.kind));
  const items = order.map((k, i) => {
    const li = el("li", { id: `vopt-${k}`, role: "option", className: "vopt" }, el("span", { className: "vl", textContent: vs[k].label }), el("span", { className: "vh", textContent: `${(VOICES.families.find((f) => f.id === vs[k].family) || {}).label} · ${vs[k].hint}` }));
    li.setAttribute("aria-selected", String(k === tr.kind));
    li.addEventListener("click", () => { at = i; pickIt(); });
    li.addEventListener("mousemove", () => { at = i; mark(); });
    return li;
  });
  list.append(...items);
  const mark = () => { items.forEach((li, i) => li.classList.toggle("at", i === at)); list.setAttribute("aria-activedescendant", items[at].id); items[at].scrollIntoView({ block: "nearest" }); };
  const pickIt = () => { const k = order[at]; closePopover(true); if (k !== tr.kind) { const ops = [{ op: "replace", path: `/tracks/@${tr.id}/kind`, value: k }]; if (em.type === "kernel") { const p = vs[k]?.family !== "noise", has = em.params && "degree" in em.params; if (p && !has) ops.push({ op: "add", path: `/tracks/@${tr.id}/emitter/params/degree`, value: 0 }); if (!p && has) ops.push({ op: "remove", path: `/tracks/@${tr.id}/emitter/params/degree` }); } edit(ops, `${tr.name || tr.id} voice: ${vs[k].label}`); } };
  const hear = async () => {
    const k = order[at]; if (vs[k]?.family === "noise") return;
    try { await ensureAudio(); await ASSETS.ensure([k]); if (!GRAPH) makePlayer(); if (CTX.state !== "running") await CTX.resume(); GRAPH.note({ t: 0, dur: 0.6, midi: DOC.harmony.root_midi + 12, vel: 0.6, pan: 0, voice: 0, bar: 0, kind: k, gain: 0.8 }, CTX.currentTime + 0.05); } catch (e) { toast(`Not heard: ${e.message}`); }
  };
  list.addEventListener("keydown", (e) => {
    if (e.key === "ArrowDown" || e.key === "ArrowUp") { e.preventDefault(); at = (at + (e.key === "ArrowDown" ? 1 : order.length - 1)) % order.length; mark(); say(`${vs[order[at]].label}, ${at + 1} of ${order.length}`); }
    else if (e.key === "Enter") { e.preventDefault(); pickIt(); }
    else if (e.key === " ") { e.preventDefault(); hear(); }
  });
  popover(anchor, `Voice for ${tr.name || tr.id}`, el("div", {}, el("p", { className: "mute small", textContent: "Up and Down to move, Space to hear, Enter to choose." }), list));
  mark(); list.focus();
}
// Transport extras: Before/After, Pace and the Key pill.
let LOADED = null, BEFORE = false;
const PACES = [0.06, 0.09, 0.125, 0.18, 0.25, 0.35, 0.5, 0.75, 1, 1.25, 1.5, 2];
const MEASURES = [1, 2, 3, 4, 5, 6, 7, 8, 10, 12, 14, 16, 24, 28, 30, 31]; // 1: no measures
function renderTransport() {
  const x = $("transport-extra"), sp = DOC.clock.step_seconds;
  const ba = el("button", { type: "button", id: "beforebtn", textContent: "Before", title: "B · Hold on to hear the take as it was loaded" });
  ba.setAttribute("aria-pressed", String(BEFORE)); ba.disabled = !LOADED || !PLAYER;
  if (!PLAYER) ba.title = "B · Press Play first, then hold on to hear the take as it was loaded";
  ba.addEventListener("click", () => setBefore(!BEFORE));
  const k = PACES.findIndex((q) => Math.abs(q - sp) < 1e-9), down = el("button", { type: "button", textContent: "−", title: "Slower: longer steps" }), up = el("button", { type: "button", textContent: "+", title: "Faster: shorter steps" });
  const near = k >= 0 ? k : (() => { const i = PACES.findIndex((q) => q > sp); return i < 0 ? PACES.length : i; })();
  down.setAttribute("aria-label", "Slower"); up.setAttribute("aria-label", "Faster");
  down.disabled = sp >= PACES[PACES.length - 1]; up.disabled = sp <= PACES[0];
  const pace = (to) => edit([{ op: "replace", path: "/clock/step_seconds", value: to }], `pace ${to} s a step`);
  down.addEventListener("click", () => pace(PACES[Math.min(PACES.length - 1, k >= 0 ? k + 1 : near)]));
  up.addEventListener("click", () => pace(PACES[Math.max(0, (k >= 0 ? k : near) - 1)]));
  const h = DOC.harmony, mi = MODES.findIndex((m) => JSON.stringify(m[1]) === JSON.stringify(h.scale));
  const glyphKey = sv("svg", { viewBox: "0 0 48 8", width: "48", height: "8", "aria-hidden": "true" });
  const pcs = new Set(h.scale.map((q) => q % 12));
  for (let q = 0; q < 12; q++) glyphKey.append(sv("circle", { cx: 2 + q * 4, cy: 4, r: 1.6, class: q === 0 ? "groot" : pcs.has(q) ? "gon" : "goff" }));
  const key = el("button", { type: "button", className: "keypill", title: "3 · The take's key: open Harmony" }, el("span", { textContent: `${NOTE[h.root_midi % 12]} ${mi >= 0 ? MODES[mi][0] : "own mode"}` }), glyphKey);
  key.setAttribute("aria-label", `Key ${NOTE[h.root_midi % 12]} ${mi >= 0 ? MODES[mi][0] : "own mode"}: open Harmony`);
  key.addEventListener("click", () => showDock("harmony", true));
  const ms = DOC.clock.measure_steps ?? 1, less = el("button", { type: "button", textContent: "−", title: "Fewer steps a measure" }), more = el("button", { type: "button", textContent: "+", title: "More steps a measure" });
  less.setAttribute("aria-label", "Fewer steps a measure"); more.setAttribute("aria-label", "More steps a measure");
  const lower = MEASURES.filter((q) => q < ms).at(-1), upper = MEASURES.find((q) => q > ms);
  less.disabled = lower == null; more.disabled = upper == null;
  const fmtS = (q) => `${Number(q.toFixed(2))} s`;
  const meas = (to) => edit([to === 1 ? { op: "remove", path: "/clock/measure_steps" } : { op: "measure_steps" in DOC.clock ? "replace" : "add", path: "/clock/measure_steps", value: to }], to === 1 ? "no measures: one step each" : `${to} steps a measure, ${fmtS(to * sp)}`);
  less.addEventListener("click", () => meas(lower)); more.addEventListener("click", () => meas(upper));
  const snap = el("button", { type: "button", id: "snap", textContent: "Snap", title: "Loop, region and chord edges go to measure edges", hidden: ms === 1 });
  snap.setAttribute("aria-label", "Snap to measures"); snap.setAttribute("aria-pressed", String(SNAP));
  snap.addEventListener("click", () => { SNAP = !SNAP; renderTransport(); toast(SNAP ? "Edges go to measures." : "Edges go to steps."); });
  x.replaceChildren(ba, el("span", { className: "pace", role: "group", "aria-label": "Pace" }, down, el("output", { className: "mono", textContent: `${+sp.toFixed(3)} s a step` }), up),
    el("span", { className: "pace", id: "measure", role: "group", "aria-label": "Measure" }, less, el("output", { className: "mono", textContent: ms === 1 ? "no measures" : `${ms} steps, ${fmtS(ms * sp)}` }), more, snap), key);
}
function setBefore(on) {
  if (!LOADED || !PLAYER) { BEFORE = false; renderTransport(); return; }
  if (on && LOADED.voices.length !== SCORE.voices.length) { toast("The take as loaded has other voices: Before needs the same sites."); return; }
  BEFORE = on; SESS.hold(on ? `${TAKE}.before` : TAKE); PLAYER.swap(on ? LOADED : SCORE);
  say(on ? "Playing the take as loaded" : "Playing the take as it is now");
  toast(on ? "Before: the take as loaded." : "After: the take as it is now.");
  renderTransport();
}
// The unit a field is in, from the Sources index (a shaper's variable) and the steps that
// made it (a layer's transform, a take's derive step), for the EDA's axes.
function unitsOf(field, depth = 0) {
  if (!field || depth > 8) return "";
  const l = layerById(field);
  if (l) {
    const last = (l.steps || []).at(-1)?.op;
    if (last === "fit" || last === "rank") return "0 to 1";
    if (last === "usual") return "share of usual";
    const u = unitsOf(l.of, depth + 1);
    return last === "diff" ? (u ? `change, ${u}` : "change") : u;
  }
  const d = (DOC.derive || []).find((x) => x.id === field);
  if (d) return d.op === "ratio" ? "share" : d.op === "reduce" && d.stat === "count" ? "count" : unitsOf(d.of, depth + 1);
  const dot = field.indexOf(".");
  if (dot < 0) return "";
  const sh = DOC.shapers.find((x) => x.id === field.slice(0, dot)), name = field.slice(dot + 1);
  if (!sh) return "";
  if (/(^|_)(ratio|share)$/.test(name)) return "share";
  // A field of a shaper that lists its fields reads its own variable; a period's count is a count.
  const f = (sh.fields || []).find((x) => x.id === name || `${x.id}_n` === name);
  if (f && name === `${f.id}_n`) return "count";
  const variable = f ? f.variable : sh.variable;
  const own = PACK.find((r) => r.descriptor.id === sh.source)?.descriptor.variables[variable];
  if (own) return own.units || "";
  return srcById(sh.source)?.variables.find((q) => q.variable === variable)?.units || "";
}
// What a larger number means, as the source file says (direction): words beside the unit.
// A layer keeps its field's direction through order-keeping steps; after a difference it says none.
function directionOf(field, depth = 0) {
  if (!field || depth > 8) return "";
  const l = layerById(field);
  if (l) return (l.steps || []).some((x) => x.op === "diff") ? "" : directionOf(l.of, depth + 1);
  const dot = field.indexOf("."), sh = dot > 0 && DOC.shapers.find((x) => x.id === field.slice(0, dot));
  const f = sh && (sh.fields || []).find((x) => x.id === field.slice(dot + 1));
  const d = f && PACK.find((r) => r.descriptor.id === sh.source)?.descriptor.variables[f.variable]?.attributes?.direction;
  return d === "down" ? "a larger number is less" : d === "bearing" ? "a compass bearing: 359 and 1 are neighbours" : "";
}
// How a made field was made, as its source file says (the data utility's method and sign; the
// fit, a share of variance, only while values are shown). A layer keeps its field's making.
function makingOf(field, withFit, depth = 0) {
  if (!field || depth > 8) return "";
  const l = layerById(field);
  if (l) return makingOf(l.of, withFit, depth + 1);
  const dot = field.indexOf("."), sh = dot > 0 && DOC.shapers.find((x) => x.id === field.slice(0, dot));
  const f = sh && (sh.fields || []).find((x) => x.id === field.slice(dot + 1));
  const a = PACK.find((r) => r.descriptor.id === sh?.source)?.descriptor.variables[f ? f.variable : sh?.variable]?.attributes;
  if (!a?.method) return "";
  return [`made: ${a.method}`, withFit && a.fit ? a.fit : "", a.sign ? `sign: ${a.sign}` : ""].filter(Boolean).join("; ");
}
// The EDA's way of looking: kept per take in this browser, not in the take or Undo.
const EDA_DEF = { scale: "linear", bins: 12, marks: "line", voices: "all", median: true, loop: true, gaps: true };
const edaStyle = () => { try { return { ...EDA_DEF, ...JSON.parse(localStorage.getItem(`sg.studio.eda.${ENTRY?.id}.${TAKE}`) || "{}") }; } catch (_) { return { ...EDA_DEF }; } };
const setEdaStyle = (k, v) => { const st = { ...edaStyle(), [k]: v }; try { localStorage.setItem(`sg.studio.eda.${ENTRY?.id}.${TAKE}`, JSON.stringify(st)); } catch (_) { /* private mode */ } renderEda(); };
let EDA_DATA = null;
function renderEda() {
  const tr = DOC.tracks.find((t) => t.id === selTrack), clear = (msg) => { $("edastats").replaceChildren(el("span", { textContent: msg })); $("edahist").replaceChildren(); $("edaseries").replaceChildren(); EDA_DATA = null; };
  if (!tr) return clear("No track selected.");
  const f = trackField(tr);
  if (!f) { $("eda-h").textContent = `EDA · ${tr.name || tr.id}`; return clear(tr.emitter.type === "drums" ? "A drum track plays its pattern; its Sound cards show the layers that set accent, decay, hit chance and tuning." : "This track reads no field: its kernel shapes the sound from the source."); }
  let v;
  try { v = view(f); } catch (e) { const mk = makingOf(f, false); $("eda-h").textContent = `EDA · ${tr.name || tr.id}${mk ? ` · ${mk}` : ""}`; return clear(blind() ? "Values are hidden." : e.message); }
  const st = edaStyle(), all = v.rows.flatMap((r) => r.values), fin = all.filter((x) => x != null).sort((a, b) => a - b), units = unitsOf(f);
  const qname = `${f.slice(f.indexOf(".") + 1)}${units ? ` (${units})` : ""}`;
  const way = directionOf(f), mk = makingOf(f, !blind());
  $("eda-h").textContent = `EDA · ${tr.name || tr.id} · ${f}${units ? ` · ${units}` : ""}${way ? ` · ${way}` : ""}${mk ? ` · ${mk}` : ""}`;
  // Stats as one definition line (values, gaps, lowest, median, highest), gaps always counted.
  const u = units && units !== "0 to 1" ? ` ${units}` : "";
  const dl = el("dl", { className: "edadl" });
  const put = (k, x) => dl.append(el("dt", { textContent: k }), el("dd", { className: "mono", textContent: x }));
  put(v.rows.length === 1 ? "series" : "voices", String(v.rows.length)); put("values", String(fin.length)); put("gaps", String(all.length - fin.length));
  if (fin.length) { put("lowest", `${fmtAxis(fin[0])}${u}`); put("median", `${fmtAxis(fin[Math.floor(fin.length / 2)])}${u}`); put("highest", `${fmtAxis(fin[fin.length - 1])}${u}`); }
  const sty = el("button", { type: "button", id: "edastyle", textContent: "Style", title: "How the charts draw: scale, bins, marks, voices (kept in this browser)" }); sty.setAttribute("aria-haspopup", "dialog");
  sty.addEventListener("click", () => edaStylePopover(sty, fin));
  const tab = el("button", { type: "button", id: "edatable", textContent: "Table", title: "The same numbers as a table" }); tab.setAttribute("aria-haspopup", "dialog");
  tab.addEventListener("click", () => edaTable(tab));
  $("edastats").replaceChildren(dl, el("span", { className: "grow" }), sty, tab);
  if (!fin.length) { $("edahist").replaceChildren(); $("edaseries").replaceChildren(); return; }
  const px = (id, d) => Math.round($(id).getBoundingClientRect().width) || d;
  const now = barAt(nowT());
  // Bins: a number, or the track's pitch levels (the binding's own level edges, rule 1 of 3.11).
  const b = tr.emitter.degree?.bind?.field === f ? tr.emitter.degree.bind : null;
  let bins = st.bins === "levels" && b && b.levels >= 2 ? null : (st.bins === "levels" ? 12 : st.bins), edgeLabels = null, mark = null;
  if (bins == null) {
    const L = b.levels, edges = Array.from({ length: L + 1 }, (_, k) => { const q = Math.max(0, Math.min(1, (k - 0.5) / (L - 1))); return b.domain[0] + (b.domain[1] - b.domain[0]) * (b.flip ? 1 - q : q); }).sort((x, y) => x - y);
    edges[0] = Math.min(edges[0], fin[0]); edges[L] = Math.max(edges[L], fin[fin.length - 1]); bins = edges;
    const h = DOC.harmony, n = h.scale.length, dm = (d) => h.root_midi + h.scale[((d % n) + n) % n] + 12 * Math.floor(d / n);
    edgeLabels = Array.from({ length: L }, (_, k) => noteName(dm(Math.round(b.range[0] + ((b.range[1] - b.range[0]) * (b.flip ? L - 1 - k : k)) / (L - 1)))));
    const m = medianRow(v)[now]; if (m != null) mark = edges.findIndex((e, k) => k < L && m >= e && m <= edges[k + 1]);
  }
  const counts = histChart($("edahist"), { values: fin, units: qname, blind: blind(), W: px("edahist", 300), bins, mark, median: st.median, edgeLabels, color: trackColor(tr, DOC.tracks.indexOf(tr)) });
  $("edahist").setAttribute("aria-label", `Distribution of ${f}${units ? ` in ${units}` : ""}: ${counts.join(", ")} steps in ${counts.length} bins from low to high`);
  const names = v.rows.map((r) => (r.voice != null ? SCORE.voices[r.voice]?.name : null) || "");
  const log = st.scale === "log" && fin[0] > 0;
  let rows = v.rows.map((r, i) => ({ name: names[i], values: r.values, color: v.rows.length === 1 ? trackColor(tr, DOC.tracks.indexOf(tr)) : null })), band = null, legend = null;
  if (st.voices === "median" || v.rows.length > 4) {
    const med = medianRow(v);
    if (v.rows.length > 1) { band = { lo: v.labels.map((_, k) => { const xs = v.rows.map((r) => r.values[k]).filter((x) => x != null); return xs.length ? Math.min(...xs) : null; }), hi: v.labels.map((_, k) => { const xs = v.rows.map((r) => r.values[k]).filter((x) => x != null); return xs.length ? Math.max(...xs) : null; }), color: trackColor(tr, DOC.tracks.indexOf(tr)) }; legend = `median of ${v.rows.length} voices, band lowest to highest`; }
    rows = [{ name: "median", values: med, heavy: true, color: trackColor(tr, 0) }];
  }
  lineChart($("edaseries"), { W: px("edaseries", 900), labels: v.labels, rows, units: qname, now, blind: blind(), log, marks: st.marks, band, legend, gaps: st.gaps, span: st.loop && loopOn ? [loopA, loopB] : null, onStep: say });
  $("edaseries").setAttribute("aria-label", `${f}${units ? ` in ${units}` : ""} over the steps played${log ? " on a log scale" : ""}, ${band ? legend : `one line per voice: ${names.filter(Boolean).join(", ") || "one series"}`}. Left and Right step through it.`);
  EDA_DATA = { f, v, names, units };
}
function edaStylePopover(anchor, fin) {
  const st = edaStyle(), body = el("div", { className: "edastyle" });
  const row = (label, group) => body.append(el("p", { className: "small mute", textContent: label }), group);
  const logOk = fin.length && fin[0] > 0;
  const tr = DOC.tracks.find((t) => t.id === selTrack), lv = tr?.emitter.degree?.bind?.levels >= 2;
  // Re-opened after each pick, with focus back on the option just picked.
  const again = () => {
    const a = document.activeElement, g = a?.closest("[aria-label]")?.getAttribute("aria-label"), txt = a?.textContent;
    closePopover(false); edaStylePopover(anchor, fin);
    const grp = [...document.querySelectorAll(".popover [aria-label]")].find((x) => x.getAttribute("aria-label") === g);
    [...(grp?.querySelectorAll("button") || [])].find((b) => b.textContent === txt)?.focus();
  };
  row("Scale", picker("EDA scale", [{ value: "linear", label: "Linear" }, { value: "log", label: "Log", disabled: !logOk, hint: logOk ? "Equal ratios take equal space" : "A value at zero or below has no log" }], st.scale, (x) => { setEdaStyle("scale", x); again(); }, { kind: "seg" }));
  if (!logOk) body.append(el("p", { className: "small mute", textContent: "Log needs every value above zero." }));
  row("Bins", picker("EDA bins", [8, 12, 20].map((n) => ({ value: n, label: String(n) })).concat([{ value: "levels", label: "Levels", disabled: !lv, hint: lv ? "One bin per pitch level" : "The pitch is smooth: no levels" }]), st.bins, (x) => { setEdaStyle("bins", x); again(); }, { kind: "seg" }));
  row("Marks", picker("EDA marks", [["line", "Line"], ["points", "Points"], ["both", "Both"]].map(([v, l]) => ({ value: v, label: l })), st.marks, (x) => { setEdaStyle("marks", x); again(); }, { kind: "seg" }));
  row("Voices", picker("EDA voices", [{ value: "all", label: "All" }, { value: "median", label: "Median" }], st.voices, (x) => { setEdaStyle("voices", x); again(); }, { kind: "seg" }));
  const box = (k, label) => { const c = el("input", { type: "checkbox", checked: !!st[k] }); c.addEventListener("change", () => setEdaStyle(k, c.checked)); return el("label", { className: "check" }, c, ` ${label}`); };
  body.append(el("p", { className: "small mute", textContent: "Show" }), el("div", { className: "row" }, box("median", "median"), box("loop", "loop span"), box("gaps", "gaps")));
  body.append(el("p", { className: "small mute", textContent: "A way of looking: kept in this browser for this take, never in the take or its Undo." }));
  popover(anchor, "EDA style", body);
}
function edaTable(anchor) {
  if (!EDA_DATA) return;
  const { f, v, names, units } = EDA_DATA, hide = blind();
  const t = el("table", { className: "edatab" }), head = el("tr", {}, el("th", { scope: "col", textContent: "Step" }), ...v.rows.map((_, i) => el("th", { scope: "col", textContent: names[i] || `voice ${i + 1}` })));
  t.append(el("caption", { textContent: `${f}${units ? ` (${units})` : ""}, ${v.labels.length} steps` }), el("thead", {}, head));
  const tb = el("tbody");
  v.labels.forEach((lb, k) => tb.append(el("tr", {}, el("th", { scope: "row", textContent: lb }), ...v.rows.map((r) => el("td", { className: "mono", textContent: r.values[k] == null ? "gap" : hide ? "·" : fmtAxis(r.values[k]) })))));
  t.append(tb);
  popover(anchor, "EDA table", el("div", { className: "tabwrap", tabIndex: 0 }, t));
}
function renderHud(force) {
  const i = barAt(nowT());
  if (!force && i === lastBar) return;
  lastBar = i;
  const b = SCORE.bars[i];
  $("hudnow").textContent = barWords(i); $("now").textContent = barWords(i);
  const compiled = new Set(SCORE.tracks.map((t) => t.id));
  $("hudrows").replaceChildren(...DOC.tracks.filter((t) => compiled.has(t.id)).map((tr) => {
    let v = null; try { v = medianRow(view(trackField(tr)))[i]; } catch (_) { /* hidden */ }
    const sw = el("span", { className: "sw" }); sw.style.background = trackColor(tr, DOC.tracks.indexOf(tr));
    return el("div", { className: `hudrow${tr.id === selTrack ? " sel" : ""}` }, sw, el("span", { textContent: `${tr.name || tr.id}${heardTrack(tr) ? "" : " (silent)"}` }), el("span", { className: "v", textContent: blind() ? "" : tr.emitter.type === "drums" ? drumWords(SCORE.tracks.findIndex((x) => x.id === tr.id), i) : v == null ? "rest" : Math.abs(v) >= 100 ? v.toFixed(0) : v.toFixed(2) }));
  }));
  if (explain) $("hudwords").textContent = cmd("score.describe", { plan: TAKE, bar: i }).words;
  if (!$("panel-map").hidden && !PLAYER?.playing) renderMap(false); // playing: frame() draws it
}
function placeHeads(t) { const x = `${(xOf(t) * 100).toFixed(2)}%`; for (const h of document.querySelectorAll(".lane .head")) h.style.left = x; if (PANE === "drums") placeDrumHead(t); }
function placeLoop() {
  const b = SCORE.bars, a = b[loopA], z = b[loopB];
  const l = xOf(a.t) * 100, w = Math.max(0, xOf(z.t + z.dur) * 100 - l);
  for (const band of document.querySelectorAll(".loopband")) { band.hidden = !loopOn; band.style.left = `${l}%`; band.style.width = `${w}%`; }
  $("loopa").value = String(loopA); $("loopb").value = String(loopB);
  $("loopaout").textContent = barWords(loopA); $("loopbout").textContent = barWords(loopB);
  $("loop").setAttribute("aria-pressed", String(loopOn)); $("loop").textContent = loopOn ? `Loop ${a.label} to ${z.label}` : "Loop"; $("loop").title = `L · ${loopOn ? `${a.label} to ${z.label}. ` : ""}Loop the span set under the tracks`;
  // The take's play window: keep the loop's span as the take's own, or play the whole take again.
  const win = DOC.clock.play;
  $("window").textContent = win ? "Play all" : "Keep as window";
  $("window").setAttribute("aria-label", win ? `Play all: the take's window is ${win[0]} to ${win[1]}` : `Keep as window: ${a.label} to ${z.label}, saved with the take`);
  $("window").title = $("window").getAttribute("aria-label");
  $("window").setAttribute("aria-pressed", String(!!win));
}
function setWindow() {
  const win = DOC.clock.play, b = SCORE.bars;
  if (win) { if (edit([{ op: "replace", path: "/clock/play", value: null }], "the whole take plays")) { loopA = 0; loopB = SCORE.bars.length - 1; loopOn = false; applyLoop(); } return; }
  const a = b[Math.min(loopA, loopB)].label, z = b[Math.max(loopA, loopB)].label;
  if (edit([{ op: "play" in DOC.clock ? "replace" : "add", path: "/clock/play", value: [a, z] }], `the take plays ${a} to ${z}`)) { loopA = 0; loopB = SCORE.bars.length - 1; loopOn = false; applyLoop(); }
}
function applyLoop() {
  const b = SCORE.bars;
  PLAYER?.setLoop(loopOn ? b[loopA].t : null, loopOn ? b[loopB].t + b[loopB].dur : null);
  placeLoop();
}

// ---- Map tab -------------------------------------------------------------
let MAP = null;
function siteGroups() {
  const groups = [];
  for (const sh of DOC.shapers) {
    const f = FIELD_LIST.find((x) => x.name.startsWith(`${sh.id}.`) && x.voices != null);
    if (f) groups.push({ id: sh.id, name: `${sh.id} sites`, first: f.first_voice, n: f.voices });
  }
  return groups;
}
// The map's layers: order and style live in the take (`map`), so they are saved,
// exported and undone. Index 0 draws on top, as in QGIS. A take without `map` gets one layer per
// voiced shaper, in shaper order, each lit by the first track that reads its voices.
function mapLayers() {
  const groups = siteGroups(), byId = new Map(groups.map((g) => [g.id, g])), saved = DOC.map?.layers || [];
  const out = saved.filter((l) => byId.has(l.id)).map((l) => ({ on: true, size: "value", radius: 9, shape: "circle", opacity: 1, labels: false, lit: true, ...l }));
  groups.forEach((g, k) => {
    if (out.some((l) => l.id === g.id)) return;
    const tr = DOC.tracks.find((t) => { const f = FIELD_LIST.find((x) => x.name === trackField(t)); return f && f.first_voice === g.first; });
    out.push({ id: g.id, on: true, ...(tr ? { lit_by: tr.id } : {}), size: "value", radius: 9, shape: "circle", color: k % 6, opacity: 1, labels: groups.length === 1 || g.n <= 3, lit: true });
  });
  return out;
}
function writeMap(layers, words) {
  const clean = layers.map((l) => Object.fromEntries(Object.entries(l).filter(([, v]) => v !== undefined)));
  edit([{ op: DOC.map ? "replace" : "add", path: DOC.map ? "/map/layers" : "/map", value: DOC.map ? clean : { layers: clean } }], words);
}
const setMapLayer = (id, patch, words) => writeMap(mapLayers().map((l) => (l.id === id ? { ...l, ...patch } : l)), words);
function moveMapLayer(id, d) {
  const ls = mapLayers(), i = ls.findIndex((l) => l.id === id), j = i + d;
  if (i < 0 || j < 0 || j >= ls.length) return false;
  [ls[i], ls[j]] = [ls[j], ls[i]];
  writeMap(ls, `${id} sites moved ${d < 0 ? "up: drawn above" : "down: drawn below"}`);
  say(`${id} sites, layer ${j + 1} of ${ls.length}${j === 0 ? ", drawn on top" : ""}.`);
  focusKey = `Move ${id} sites`; restoreFocus(true);
  return true;
}
function setupMap() {
  // A voice whose source gives no place (sg-source-json/2) is not drawn, and the map says how many.
  const crs = ENTRY.map?.crs || "EPSG:3857", vs = SCORE.voices, at = vs.flatMap((v, i) => (v.lon == null || v.lat == null ? [] : [i]));
  const [pxs, pys] = at.length ? project(at.map((i) => vs[i].lon), at.map((i) => vs[i].lat), crs) : [[0], [0]];
  const xs = vs.map(() => null), ys = vs.map(() => null); at.forEach((i, k) => { xs[i] = pxs[k]; ys[i] = pys[k]; });
  let [x0, x1, y0, y1] = [Math.min(...pxs), Math.max(...pxs), Math.min(...pys), Math.max(...pys)];
  const pad = Math.max(x1 - x0, y1 - y0, 2000) * 0.15; x0 -= pad; x1 += pad; y0 -= pad; y1 += pad;
  const W = 1000, H = Math.round((W * (y1 - y0)) / (x1 - x0));
  MAP = { W, H, px: xs.map((x) => (x == null ? null : ((x - x0) / (x1 - x0)) * W)), py: ys.map((y) => (y == null ? null : ((y1 - y) / (y1 - y0)) * H)), km: (W / (x1 - x0)) * 1000, unplaced: vs.length - at.length };
  const ls = mapLayers();
  if (!ls.some((l) => l.id === MAPST.sel)) MAPST.sel = ls[0]?.id ?? null;
}
function renderMapPanel() {
  const ls = mapLayers(), groups = new Map(siteGroups().map((g) => [g.id, g]));
  if (!ls.some((l) => l.id === MAPST.sel)) MAPST.sel = ls[0]?.id ?? null;
  $("maplayers").replaceChildren(...ls.map((l, k) => {
    const g = groups.get(l.id), sel = l.id === MAPST.sel;
    const cb = el("input", { type: "checkbox", checked: l.on }); cb.setAttribute("aria-label", `Show ${l.id} sites`);
    cb.addEventListener("change", () => setMapLayer(l.id, { on: cb.checked }, `${l.id} sites ${cb.checked ? "shown" : "hidden"}`));
    const grip = el("button", { type: "button", className: "grip", textContent: "⋮⋮", title: "Drag, or Up and Down, to change the drawing order" });
    grip.setAttribute("aria-label", `Move ${l.id} sites`); grip.setAttribute("aria-description", `Layer ${k + 1} of ${ls.length}${k === 0 ? ", drawn on top" : ""}`);
    grip.addEventListener("keydown", (e) => { if (e.key === "ArrowUp" || e.key === "ArrowDown") { e.preventDefault(); e.stopPropagation(); moveMapLayer(l.id, e.key === "ArrowUp" ? -1 : 1); } });
    const row = el("div", { className: `maplayer${sel ? " sel" : ""}` });
    grip.addEventListener("pointerdown", () => (row.draggable = true));
    for (const ev of ["pointerup", "pointercancel"]) grip.addEventListener(ev, () => (row.draggable = false));
    row.addEventListener("dragstart", (e) => { e.dataTransfer.setData("text/x-sg-maplayer", l.id); row.classList.add("dragging"); });
    row.addEventListener("dragend", () => { row.draggable = false; row.classList.remove("dragging"); });
    row.addEventListener("dragover", (e) => { if (e.dataTransfer.types.includes("text/x-sg-maplayer")) e.preventDefault(); });
    row.addEventListener("drop", (e) => { const id = e.dataTransfer.getData("text/x-sg-maplayer"); if (!id || id === l.id) return; e.preventDefault(); const a = ls.findIndex((x) => x.id === id), arr = ls.filter((x) => x.id !== id); arr.splice(k, 0, ls[a]); writeMap(arr, `${id} sites moved to layer ${k + 1}`); });
    const sw = el("span", { className: "sw" }); sw.style.background = COLORS[(l.color ?? k) % 6]; sw.setAttribute("aria-hidden", "true");
    const nm = el("button", { type: "button", className: "name", textContent: `${l.id} sites` }); nm.setAttribute("aria-pressed", String(sel));
    nm.addEventListener("click", () => { MAPST.sel = l.id; renderMapPanel(); });
    row.append(grip, cb, sw, nm, el("span", { className: "mute small", textContent: `${g?.n ?? 0} sites${k === 0 ? " · top" : ""}` }));
    return row;
  }));
  const l = ls.find((x) => x.id === MAPST.sel), box = $("mapstyle");
  $("mapselname").textContent = l ? `${l.id} sites` : "No place layer";
  if (!l) { box.replaceChildren(); renderMap(true); return; }
  const set = (patch, words) => setMapLayer(l.id, patch, `${l.id} sites: ${words}`);
  const compiled = new Set(SCORE.tracks.map((t) => t.id));
  const shapes = { circle: "20,3 30,6 34,10 30,14 20,17 10,14 6,10 10,6", square: "8,3 32,3 32,17 8,17", triangle: "20,2 34,17 6,17", diamond: "20,1 31,10 20,19 9,10" };
  const kids = [
    el("div", { className: "card" }, el("h3", { textContent: "Lit by track" }), picker(`${l.id} sites lit by`, [{ value: "", label: "None" }, ...DOC.tracks.filter((t) => compiled.has(t.id)).map((t, i) => ({ value: t.id, label: t.name || t.id, color: trackColor(t, i) }))], l.lit_by ?? "", (v) => set({ lit_by: v || undefined }, v ? `lit by ${v}` : "lit by no track"), { kind: "chips" })),
    el("div", { className: "card" }, el("h3", { textContent: "Colour" }), picker(`${l.id} sites colour`, COLORS.map((c, k) => ({ value: k, label: String(k + 1), color: c, aria: `colour ${k + 1}` })), l.color ?? 0, (k) => set({ color: k }, `colour ${k + 1}`), { kind: "chips" })),
    el("div", { className: "card" }, el("h3", { textContent: "Shape" }), picker(`${l.id} sites shape`, Object.entries(shapes).map(([v, pts]) => ({ value: v, label: v[0].toUpperCase() + v.slice(1), svg: glyph(pts, { fill: true }) })), l.shape, (v) => set({ shape: v }, v), { kind: "tiles" })),
  ];
  const size = el("div", { className: "card" }, el("h3", { textContent: "Size" }), picker(`${l.id} sites size`, [{ value: "value", label: "By value", hint: "Larger where the lit track's value is higher" }, { value: "fixed", label: "Fixed" }], l.size, (v) => set({ size: v }, v === "value" ? "sized by value" : "fixed size"), { kind: "seg" }));
  const rng = (label, v, lo, hi, st, words, write) => { const r = el("input", { type: "range", min: String(lo), max: String(hi), step: String(st), value: String(v) }); r.setAttribute("aria-label", `${l.id} sites ${label.toLowerCase()}`); r.setAttribute("aria-valuetext", words(v)); const o = el("output", { className: "mono", textContent: words(v) }); r.addEventListener("input", () => { o.textContent = words(Number(r.value)); r.setAttribute("aria-valuetext", o.textContent); }); r.addEventListener("change", () => write(Number(r.value))); return el("label", { className: "rng" }, el("span", { textContent: label }), o, r); };
  size.append(rng("Radius", l.radius, 2, 40, 1, (x) => `${x} px`, (x) => set({ radius: x }, `radius ${x} px`)), rng("Opacity", l.opacity, 0.1, 1, 0.05, (x) => `${Math.round(x * 100)}%`, (x) => set({ opacity: x }, `opacity ${Math.round(x * 100)}%`)));
  kids.push(size);
  const chk = (k, label) => { const c = el("input", { type: "checkbox", checked: !!l[k] }); c.addEventListener("change", () => set({ [k]: c.checked }, `${label.toLowerCase()} ${c.checked ? "on" : "off"}`)); return el("label", { className: "check" }, c, ` ${label}`); };
  kids.push(el("div", { className: "card" }, el("h3", { textContent: "Show" }), chk("labels", "Labels"), chk("lit", "Light when sounding")));
  box.replaceChildren(...kids);
  renderMap(true);
}
function shapeD(shape, x, y, r) {
  if (shape === "square") { const a = r * 0.886; return `M${x - a} ${y - a}h${2 * a}v${2 * a}h${-2 * a}Z`; }
  if (shape === "triangle") { const a = r * 1.3; return `M${x} ${y - a}L${x + a * 0.866} ${y + a / 2}L${x - a * 0.866} ${y + a / 2}Z`; }
  if (shape === "diamond") { const a = r * 1.2; return `M${x} ${y - a}L${x + a} ${y}L${x} ${y + a}L${x - a} ${y}Z`; }
  return `M${x - r} ${y}a${r} ${r} 0 1 0 ${2 * r} 0a${r} ${r} 0 1 0 ${-2 * r} 0`;
}
function renderMap(full) {
  if (!MAP) return;
  const svg = $("mapsvg"), t = nowT(), i = barAt(t);
  // Per frame: no layout read, no layer lists, sizes only when the step changes,
  // and the sounding notes found by binary search in a time-sorted copy of the score.
  if (full || MAP.k == null) {
    // Screen pixels to map units, so text, the scale bar and symbols keep their size (rule 12).
    // The viewBox fits inside the box by its tighter side; set it before measuring, or the
    // first draw measures an empty box.
    if (svg.getAttribute("viewBox") !== `0 0 ${MAP.W} ${MAP.H}`) svg.setAttribute("viewBox", `0 0 ${MAP.W} ${MAP.H}`);
    const rb = svg.getBoundingClientRect();
    MAP.k = Math.max(MAP.W / (rb.width || MAP.W), MAP.H / (rb.height || MAP.H));
    svg.style.setProperty("--mapk", String(MAP.k));
  }
  const k = MAP.k;
  if (full) {
    const groups = new Map(siteGroups().map((g) => [g.id, g])), ls = mapLayers();
    svg.setAttribute("viewBox", `0 0 ${MAP.W} ${MAP.H}`);
    svg.replaceChildren();
    svg.style.setProperty("--mapk", String(k));
    const bar = Math.min(MAP.W * 0.2, MAP.km * 10), km = MAP.km > 0 ? Math.round(bar / MAP.km) : 0;
    svg.append(sv("rect", { x: 30 * k, y: MAP.H - 30 * k, width: (km * MAP.km).toFixed(1), height: 4 * k, fill: "#c9d6de" }));
    const kt = sv("text", { x: 30 * k, y: MAP.H - 38 * k, "font-size": 13 * k }); kt.textContent = `${km} km`; svg.append(kt);
    const nt = sv("text", { x: MAP.W - 40 * k, y: 40 * k, "text-anchor": "middle", "font-size": 13 * k }); nt.textContent = "grid N"; svg.append(nt);
    MAP.sites = [];
    if (MAP.unplaced) { const ut = sv("text", { x: 30 * k, y: 40 * k, "font-size": 13 * k }); ut.textContent = MAP.unplaced === SCORE.voices.length ? "The source gives no places: nothing to draw" : `${MAP.unplaced} of ${SCORE.voices.length} places not given in the source: not drawn`; svg.append(ut); }
    // Bottom layer first, so index 0 lands on top.
    for (const l of [...ls].reverse()) {
      const g = groups.get(l.id); if (!g || !l.on) continue;
      const gg = sv("g", { class: "maplayer-g", "data-layer": l.id, opacity: String(l.opacity) });
      const col = COLORS[(l.color ?? 0) % 6];
      for (let v = g.first; v < g.first + g.n; v++) {
        if (MAP.px[v] == null) continue; // no place given
        const c = sv("path", { d: shapeD(l.shape, MAP.px[v], MAP.py[v], l.radius * k), class: "site", fill: col, "stroke-width": 1.5 * k });
        const tt = sv("title"); tt.textContent = SCORE.voices[v].name; c.append(tt);
        gg.append(c);
        if (l.labels) { const right = MAP.px[v] > MAP.W * 0.6; const lb = sv("text", { x: (MAP.px[v] + (right ? -1 : 1) * (l.radius + 6) * k).toFixed(1), y: (MAP.py[v] + 5 * k).toFixed(1), "text-anchor": right ? "end" : "start", "font-size": 13 * k, "stroke-width": 4 * k }); lb.textContent = SCORE.voices[v].name; gg.append(lb); }
        MAP.sites.push({ v, l, c });
      }
      svg.append(gg);
    }
    svg.setAttribute("aria-label", `Map of ${ls.filter((l) => l.on && groups.get(l.id)).map((l) => `${groups.get(l.id).n} ${l.id} sites`).join(" over ")}; plain projected frame, no basemap`);
    $("mapcap").textContent = `${ENTRY.map?.caption || ""} Sites light as the linked track sounds there.`;
  }
  const compiled = new Map(SCORE.tracks.map((x, q) => [x.id, q]));
  let sounding = null;
  if (PLAYER?.playing) {
    if (MAP.byT?.score !== SCORE) { const ns = SCORE.notes.slice().sort((a, b) => a.t - b.t); MAP.byT = { score: SCORE, ns, span: ns.reduce((m, n) => Math.max(m, 0.3, n.dur * 0.5), 0.3) }; }
    const { ns, span } = MAP.byT; let lo = 0, hi = ns.length;
    while (lo < hi) { const mid = (lo + hi) >> 1; if (ns[mid].t < t - span) lo = mid + 1; else hi = mid; }
    sounding = new Set();
    for (let q = lo; q < ns.length && ns[q].t <= t; q++) { const n = ns[q]; if (t < n.t + Math.max(0.3, n.dur * 0.5)) sounding.add(`${n.track}:${n.voice}`); }
  }
  const resize = full || MAP.lastBar !== i; MAP.lastBar = i;
  for (const s of MAP.sites || []) {
    const l = s.l, tr = l.lit_by ? DOC.tracks.find((x) => x.id === l.lit_by) : null;
    let lit = false;
    if (tr && compiled.has(tr.id)) {
      if (resize) {
        let r = l.radius;
        if (l.size === "value") { try { const row = view(trackField(tr)).rows.find((x) => x.voice === s.v); const val = row?.values[i]; r = val == null ? l.radius * 0.55 : l.radius * (0.65 + 1.5 * Math.max(0, Math.min(1, val))); } catch (_) { /* hidden */ } }
        s.c.setAttribute("d", shapeD(l.shape, MAP.px[s.v], MAP.py[s.v], r * k));
      }
      if (l.lit && sounding) lit = sounding.has(`${compiled.get(tr.id)}:${s.v}`);
    }
    s.c.classList.toggle("lit", lit);
  }
}

// ---- Sources tab ------------------------------------------------------------------------
// A browser pane over the Sources file (sg-sources.gpkg, read here through its index): every
// source the starter packs draw on, its provenance, variables and stations, and a way to weave
// any of it into the open take as a new shaper, so a take is not limited to its pack's song.
// The page names no source: all of it comes from the index.
let SRCX = null;
const SRC = { sel: null, v: null, staged: new Set(), reads: new Map(), picked: {}, usual: "record_day", month: 3, day: 1 };
async function loadSources() {
  if (SRCX) return SRCX;
  try { SRCX = await (await get("data/sources_index.json")).json(); if (SRCX?.schema !== "sg-sources-index/1" || !Array.isArray(SRCX.sources)) throw new Error("not a sources index"); }
  catch (e) { SRCX = { sources: [], error: e.message }; }
  return SRCX;
}
// Opened files are listed too, from their own descriptors and values. Built once per opened pack; nothing is fetched or sent.
let OWNX = { pack: null, sources: [] };
function ownSources() {
  if (OWNX.pack === PACK) return OWNX.sources;
  const out = [];
  for (const r of PACK.filter((x) => isOwn(x.descriptor.id))) {
    const d = r.descriptor, tname = Object.keys(d.variables).find((k) => d.variables[k].dims?.length === 1), t = r.arrays[tname] || [];
    let stamps = [];
    try { stamps = timeLabels(d.variables[tname], t).map((x) => x.slice(0, 10)); } catch (_) { /* no dates: shown as none */ }
    const n = t.length, sites = d.sites || [], vars = Object.keys(d.variables).filter((k) => k !== tname && (Array.isArray(r.arrays[k]) || ArrayBuffer.isView(r.arrays[k]))); // a file opened here keeps typed arrays
    const variables = vars.map((k) => {
      const a = r.arrays[k], fin = a.filter((x) => Number.isFinite(x)), m = d.variables[k];
      // Labels, not amounts (a CF flag variable: a code a label, 0 none): counted, never ranged.
      if (m.attributes?.flag_values) {
        const codes = m.attributes.flag_values.split(/\s+/).map(Number), words = (m.attributes.flag_meanings || "").split(/\s+/).map((w) => w.replace(/_/g, " "));
        const cats = codes.map((c, i) => ({ code: c, label: words[i] || `code ${c}`, n: a.reduce((q, x) => q + (x === c), 0) }));
        return { variable: k, units: "", long_name: m.attributes?.long_name || k, n_values: a.length - a.reduce((q, x) => q + (x === 0), 0), n_gaps: a.reduce((q, x) => q + (x === 0), 0), min: null, max: null, cats };
      }
      return { variable: k, units: m.units || "", long_name: m.attributes?.long_name || k, n_values: fin.length, n_gaps: a.length - fin.length,
        min: fin.length ? fin.reduce((p, x) => Math.min(p, x), Infinity) : null, max: fin.length ? fin.reduce((p, x) => Math.max(p, x), -Infinity) : null };
    });
    const stations = sites.map((st, i) => {
      let lo = -1, hi = -1, count = 0;
      for (let k = 0; k < n; k++) if (vars.some((v) => !/_flag$/.test(v) && !d.variables[v].attributes?.flag_values && Number.isFinite(r.arrays[v][i * n + k]))) { if (lo < 0) lo = k; hi = k; count++; }
      return { id: st.id, name: st.name || st.id, elevation_m: st.elevation_m ?? null, first_date: lo < 0 ? null : stamps[lo] || null, last_date: hi < 0 ? null : stamps[hi] || null, n_values: count };
    });
    const parts = linksOf([r])[0].parts;
    out.push({ id: d.id, own: true, title: `${d.path_hint || d.id} (your file)`, kind: "your file", provider: parts.map((p) => p.name).join("; ") || "not given in the file",
      licence: parts.map((p) => p.licence).join("; ") || "no licence given in the file", citation: parts.map((p) => p.url).filter(Boolean).join(" ") || "",
      about: "Opened from this machine; nothing was sent. What it says of itself is shown as the file says it.", first_date: stamps[0] || "", last_date: stamps[stamps.length - 1] || "",
      used_by: [], variables, stations });
  }
  OWNX = { pack: PACK, sources: out };
  return out;
}
const allSources = () => [...ownSources(), ...(SRCX?.sources || [])];
const srcById = (id) => allSources().find((x) => x.id === id);
// A daily shaper's steps: the year named by its end, from its start month.
function yearSpan(sh) {
  const m = sh.start_month || 1, y0 = m === 1 ? sh.year : sh.year - 1;
  return [`${y0}-${String(m).padStart(2, "0")}-01`, new Date(Date.UTC(y0 + 1, m - 1, 0)).toISOString().slice(0, 10)];
}
const clockOf = () => DOC.shapers[0];
async function stageSource(src) {
  if (SRC.staged.has(src.id) || src.own) return; // an opened file is already in the session
  if (!safeRel(src.page.url)) throw new Error("the index names an unsafe path");
  const r = SRC.reads.get(src.id) || (await reading("Reading the source", () => readSource(src.page)));
  SRC.reads.set(src.id, r);
  stage(SESS, r);
  SRC.staged.add(src.id);
}
async function readFor(src) {
  if (src.own) return PACK.find((r) => r.descriptor.id === src.id);
  if (!safeRel(src.page.url)) throw new Error("the index names an unsafe path");
  if (!SRC.reads.has(src.id)) SRC.reads.set(src.id, await reading("Reading the source", () => readSource(src.page)));
  return SRC.reads.get(src.id);
}
function renderSourcesTab() {
  if (!SRCX) { loadSources().then(renderSourcesTab); return; }
  const own = ownSources();
  $("srcfile").textContent = `${own.length ? `${own.length} opened file${own.length === 1 ? "" : "s"} · ` : ""}${SRCX.error ? `No Sources file: ${SRCX.error}` : `${SRCX.file}: ${SRCX.sources.length} sources, ${SRCX.observations.toLocaleString("en")} values`}`;
  if (!srcById(SRC.sel)) SRC.sel = DOC.shapers.map((x) => x.source).find((id) => srcById(id)) || allSources()[0]?.id || null;
  const src = srcById(SRC.sel);
  if (src && !src.variables.some((v) => v.variable === SRC.v)) SRC.v = (src.variables.find((v) => !/_flag$/.test(v.variable)) || src.variables[0])?.variable;
  const inTake = new Set(DOC.shapers.map((x) => x.source));
  $("srctree").replaceChildren(...allSources().map((x) => {
    const on = x.id === SRC.sel, box = el("div", { className: "src" });
    const head = el("button", { type: "button", title: `${x.title} (${x.kind})` }, el("span", { textContent: x.title }), el("span", { className: "mute small", textContent: inTake.has(x.id) ? "in take" : "" }));
    head.setAttribute("role", "treeitem"); head.setAttribute("aria-selected", String(on)); head.setAttribute("aria-expanded", String(on));
    head.addEventListener("click", () => { SRC.sel = x.id; SRC.v = null; renderSourcesTab(); });
    box.append(head);
    if (on) {
      const kids = el("div", { className: "kids", role: "group" }, el("p", { className: "sub", textContent: "Variables" }));
      for (const v of x.variables) {
        const b = el("button", { type: "button", title: `${v.long_name}: ${v.n_values.toLocaleString("en")} values, ${v.n_gaps.toLocaleString("en")} gaps` }, el("span", { textContent: v.variable }), el("span", { className: "u", textContent: v.units }));
        b.setAttribute("role", "treeitem"); b.setAttribute("aria-selected", String(v.variable === SRC.v));
        b.addEventListener("click", () => { SRC.v = v.variable; renderSourcesTab(); });
        kids.append(b);
      }
      kids.append(el("p", { className: "sub", textContent: `Stations (${x.stations.length})` }), ...x.stations.map((st) => el("div", { className: "mute small", textContent: st.name, title: `${st.id}: ${st.first_date || "no values"} to ${st.last_date || ""}` })));
      box.append(kids);
    }
    return box;
  }));
  if (!src) { $("srccard").replaceChildren(); $("srcweave").replaceChildren(); return; }
  const v = src.variables.find((q) => q.variable === SRC.v);
  $("src-h").textContent = `Source · ${src.id}`;
  const fmt = (x) => (x == null ? "none" : Math.abs(x) >= 100 ? x.toFixed(0) : x.toFixed(2));
  $("srccard").replaceChildren(el("div", { className: "srccard" },
    el("h3", { textContent: src.title }),
    el("div", { className: "meta" }, el("span", {}, el("b", { textContent: src.kind })), el("span", { textContent: `${src.first_date} to ${src.last_date}` }), el("span", { textContent: `${src.stations.length} stations` }), el("span", { textContent: src.licence }), el("span", { textContent: src.used_by.length ? `in packs: ${src.used_by.join(", ")}` : "in no pack" })),
    el("details", {}, el("summary", { textContent: "Provenance" }), el("p", { textContent: src.provider }), el("p", { textContent: src.citation }), el("p", { textContent: src.about })),
    v?.cats ? el("p", { className: "mute small", textContent: `${v.variable}: ${v.long_name} · categories, not amounts: ${v.cats.map((c) => `${c.label}${blind() ? "" : ` ${c.n.toLocaleString("en")}`}`).join(", ")}${blind() ? "" : `; no label ${v.n_gaps.toLocaleString("en")}`}` })
      : v ? el("p", { className: "mute small", textContent: `${v.variable}: ${v.long_name}, ${v.units} · ${v.n_values.toLocaleString("en")} values, ${v.n_gaps.toLocaleString("en")} gaps${blind() ? "" : ` · ${fmt(v.min)} to ${fmt(v.max)}`}` }) : ""));
  const tbl = el("table", { className: "stations" }, el("thead", {}, el("tr", {}, ...["Station", "Id", "Elevation", "From", "To", "Values"].map((h) => el("th", { textContent: h })))));
  const tb = el("tbody");
  for (const st of src.stations) tb.append(el("tr", {}, el("td", { textContent: st.name }), el("td", { className: "mono", textContent: st.id }), el("td", { className: "n", textContent: st.elevation_m == null ? "" : `${Math.round(st.elevation_m)} m` }), el("td", { className: "mono", textContent: st.first_date || "" }), el("td", { className: "mono", textContent: st.last_date || "" }), el("td", { className: "n", textContent: st.n_values.toLocaleString("en") })));
  tbl.append(tb);
  $("srcstations").replaceChildren(tbl);
  drawSourceChart(src, v);
  renderWeave(src, v);
}
// The selected variable at each station over the take's year (a daily clock), or the whole
// record: one line per station, gaps as breaks, a labelled time axis and value axis.
async function drawSourceChart(src, v) {
  const svg = $("srcchart"); svg.replaceChildren(); svg.removeAttribute("height");
  if (!v) return;
  let r;
  try { r = await readFor(src); } catch (e) { $("srccap").textContent = `Not read: ${e.message}`; return; }
  if (src.id !== SRC.sel || v.variable !== SRC.v) return;
  const tname = Object.keys(r.descriptor.variables).find((k) => r.descriptor.variables[k].dims?.length === 1), arr = r.arrays[v.variable], t = r.arrays[tname];
  if (!arr || !t) { $("srccap").textContent = `${v.variable} is not in the page's reading of this source; it is in the Sources file.`; return; }
  let stamps;
  try { stamps = timeLabels(r.descriptor.variables[tname], t); } catch (e) { $("srccap").textContent = `Not drawn: ${e.message}.`; return; }
  const iso = (k) => stamps[k].slice(0, 10);
  const ck = clockOf(), daily = ck.year != null && ck.start_month != null; // a clock that steps through one year
  let [a, b] = daily ? yearSpan(ck) : [iso(0), iso(t.length - 1)];
  let k0 = 0, k1 = t.length - 1;
  while (k0 < t.length && iso(k0) < a) k0++;
  while (k1 > 0 && iso(k1) > b) k1--;
  if (k1 <= k0) { k0 = 0; k1 = t.length - 1; [a, b] = [iso(0), iso(t.length - 1)]; }
  const n = t.length, rows = r.descriptor.sites.map((_, i) => Array.from({ length: k1 - k0 + 1 }, (__, k) => { const x = arr[i * n + k0 + k]; return Number.isFinite(x) ? x : null; }));
  const fin = rows.flat().filter((x) => x != null);
  if (!fin.length) { $("srccap").textContent = `No ${v.variable} values from ${a} to ${b}.`; return; }
  const labels = stamps.slice(k0, k1 + 1);
  // Blind mode reaches the Sources chart too: no curve, only its extent in words.
  if (blind()) { svg.replaceChildren(); svg.setAttribute("aria-label", `${v.variable} from ${a} to ${b}: hidden while numbers are off`); $("srccap").textContent = `${v.variable} from ${a} to ${b}: hidden while numbers are off (H).`; return; }
  if (v.cats) { categoryStrip(svg, v, rows, r.descriptor.sites, a, b); return; }
  lineChart(svg, { labels, rows: rows.map((values, i) => ({ name: r.descriptor.sites[i].name, values })), units: `${v.variable} (${v.units})`, W: Math.round(svg.getBoundingClientRect().width) || 900, H: 220, blind: blind(), onStep: say });
  svg.setAttribute("aria-label", `${v.variable} in ${v.units} at ${rows.length} stations from ${a} to ${b}`);
  $("srccap").textContent = `${v.long_name} (${v.units}), ${a} to ${b}${daily ? ", the open take's year" : ""}: ${r.descriptor.sites.map((x) => x.name).join(", ")}. Gaps are breaks.`;
}
// Categories over time: one band a station, each run of one label in its own colour, no label
// left blank. Never a line: a label is not higher or lower than another.
function categoryStrip(svg, v, rows, sites, a, b) {
  const NS = "http://www.w3.org/2000/svg", W = Math.round(svg.getBoundingClientRect().width) || 900, lane = 18, top = 6, left = 120, n = rows[0]?.length || 1;
  const colour = (code) => { const i = v.cats.findIndex((c) => c.code === code); return i < 6 ? `var(--s${i + 1})` : "var(--mute)"; };
  const H = top + rows.length * (lane + 6) + 24;
  svg.setAttribute("viewBox", `0 0 ${W} ${H}`); svg.setAttribute("height", H);
  const add = (tag, at, text) => { const e = document.createElementNS(NS, tag); for (const [k, x] of Object.entries(at)) e.setAttribute(k, x); if (text != null) e.textContent = text; svg.append(e); return e; };
  rows.forEach((vals, s) => {
    const y = top + s * (lane + 6);
    add("text", { x: 4, y: y + lane - 5, fill: "var(--ink2)", "font-size": 11 }, (sites[s]?.name || "").slice(0, 18));
    for (let k = 0; k < n;) {
      const c = vals[k] ?? 0; let e = k + 1;
      while (e < n && (vals[e] ?? 0) === c) e++;
      if (c) add("rect", { x: left + (k / n) * (W - left - 8), y, width: Math.max(0.5, ((e - k) / n) * (W - left - 8)), height: lane, fill: colour(c) }).append(Object.assign(document.createElementNS(NS, "title"), { textContent: v.cats.find((q) => q.code === c)?.label || `code ${c}` }));
      k = e;
    }
  });
  let x = left; const ly = H - 8;
  v.cats.forEach((c, i) => { add("rect", { x, y: ly - 9, width: 10, height: 10, fill: colour(c.code) }); const t = add("text", { x: x + 14, y: ly, fill: "var(--ink2)", "font-size": 11 }, c.label); x += 24 + c.label.length * 6.5; if (i > 8) t.remove(); });
  svg.setAttribute("aria-label", `${v.variable}, categories over time from ${a} to ${b}: ${v.cats.map((c) => c.label).join(", ")}`);
  $("srccap").textContent = `${v.long_name}: categories over time, ${a} to ${b}, one band a station; blank where there is no label. ${v.cats.map((c) => `${c.label} ${c.n.toLocaleString("en")}`).join(", ")}.`;
}
// The index says how each source may be woven in (its recipes, as data); the page applies the
// first recipe that fits the open take. A recipe adds a shaper (copying the clock's year), or
// adds read days to a shaper the take has, then lays the new field down as a layer.
const fill = (t, o) => String(t || "").replace(/\{(\w+)\}/g, (_, k) => (o[k] ?? ""));
function recipeFits(w, src) {
  const ck = clockOf(), kinds = DOC.shapers.map((x) => x.kind);
  if (w.clock && ck.kind !== w.clock) return false;
  if (w.lacks && DOC.shapers.some((x) => x.kind === w.lacks && x.source === src.id)) return false;
  if (w.has && !DOC.shapers.some((x) => x.kind === w.has && (!w.same_source || x.source === src.id))) return false;
  return !w.kinds || w.kinds.every((k) => kinds.includes(k));
}
function chips(label, items, cur, on) {
  const g = el("div", { className: "chips", role: "group" }); g.setAttribute("aria-label", label);
  for (const [val, text, hint, off] of items) { const b = el("button", { type: "button", textContent: text, title: hint || "", disabled: !!off }); b.setAttribute("aria-pressed", String(cur === val)); b.addEventListener("click", () => on(val)); g.append(b); }
  return g;
}
function renderWeave(src, v) {
  if (src.own) { $("srcweave").replaceChildren(el("div", { className: "weave" }, el("p", { className: "why", textContent: "This file is open in the take: add its other variables from the field list in the Studio tab." }))); return; }
  const box = el("div", { className: "weave" }), ck = clockOf();
  const r = (src.weave || []).find((w) => recipeFits(w.when || {}, src));
  const [a, b] = ck.year != null ? yearSpan(ck) : ["", ""];
  const vars = { variable: v?.variable, units: v?.units, a, b };
  if (!r || r.action === "none") { box.append(el("p", { className: "why", textContent: r ? r.why : "This take steps differently from this source: a summary to its steps is planned with the tier 2 take." })); $("srcweave").replaceChildren(box); return; }
  if (r.fixed_variable && v && v.variable !== r.fixed_variable) box.append(el("p", { className: "why", textContent: `Woven in as ${r.fixed_variable}.` }));
  if (r.action === "add_days") {
    const sh = DOC.shapers.find((x) => x.kind === r.when.has && x.source === src.id), days = sh[r.key] || [];
    box.append(el("p", { className: "why", textContent: fill(r.why, { window: sh[r.window_key] }) }));
    for (const [k, d] of days.entries()) {
      const rm = el("button", { type: "button", textContent: "Remove" }); rm.setAttribute("aria-label", `Remove read day ${d.id}`);
      rm.addEventListener("click", () => edit([{ op: "replace", path: `/shapers/@${sh.id}/${r.key}`, value: days.filter((_, j) => j !== k) }], `Read day ${d.id} removed`));
      box.append(el("div", { className: "row" }, el("span", { textContent: `${MON[d.month - 1]} ${d.day} (${sh.id}.${d.id})` }), rm));
    }
    if (!r.months.includes(SRC.month)) SRC.month = r.months[0];
    if (!r.days.includes(SRC.day)) SRC.day = r.days[0];
    const id = `${MON[SRC.month - 1].toLowerCase()}${SRC.day}`, taken = (r.taken || []).some(([m, d]) => m === SRC.month && d === SRC.day) || days.some((d) => d.id === id);
    const add = el("button", { type: "button", className: "addbtn", textContent: fill(r.label, { mon: MON[SRC.month - 1], day: SRC.day }), disabled: taken });
    add.addEventListener("click", () => {
      const ops = [{ op: r.key in sh ? "replace" : "add", path: `/shapers/@${sh.id}/${r.key}`, value: [...days, { id, month: SRC.month, day: SRC.day }] }];
      if (edit(ops, `Read day ${MON[SRC.month - 1]} ${SRC.day} added`)) addLayer(`${sh.id}.${id}`);
    });
    box.append(el("label", { className: "stack" }, "Month", chips("Month", r.months.map((m) => [m, MON[m - 1]]), SRC.month, (m) => { SRC.month = m; renderSourcesTab(); })),
               el("label", { className: "stack" }, "Day", chips("Day of the month", r.days.map((d) => [d, String(d)]), SRC.day, (d) => { SRC.day = d; renderSourcesTab(); })), add);
    for (const x of r.extra || []) { const f = `${sh.id}.${x.field}`, bt = el("button", { type: "button", textContent: x.label, disabled: !FIELD_LIST.some((q) => q.name === f) }); bt.addEventListener("click", () => addLayer(f)); box.append(bt); }
    $("srcweave").replaceChildren(box); return;
  }
  // add_shaper: only a source with values in the take's year (a year it has no record for
  // would be all rests, and the engine refuses shapers that share no year).
  if (a && (src.last_date < a || src.first_date > b)) { box.append(el("p", { className: "why", textContent: `This source runs ${src.first_date} to ${src.last_date}: nothing in this take's year (${a} to ${b}).` })); $("srcweave").replaceChildren(box); return; }
  const pick = r.pick || {};
  let live = src.stations, key = `${src.id}.${v?.variable}`;
  if (pick.variable) {
    if (!v || (r.skip_variables_matching && new RegExp(r.skip_variables_matching).test(v.variable))) { box.append(el("p", { className: "why", textContent: "Pick a variable on the left." })); $("srcweave").replaceChildren(box); return; }
    live = src.stations.filter((st) => st.first_date && st.first_date <= b && st.last_date >= a && st.variables.includes(v.variable));
    if (!live.length) { box.append(el("p", { className: "why", textContent: fill(r.none, vars) })); $("srcweave").replaceChildren(box); return; }
  }
  box.append(el("p", { className: "why", textContent: fill(r.why, vars) }));
  if (pick.stations) {
    SRC.picked[key] ||= new Set(live.map((st) => st.id));
    const g = el("div", { className: "picks", role: "group" }); g.setAttribute("aria-label", "Stations to read");
    for (const st of live) { const cb = el("input", { type: "checkbox", checked: SRC.picked[key].has(st.id) }); cb.addEventListener("change", () => { if (cb.checked) SRC.picked[key].add(st.id); else SRC.picked[key].delete(st.id); renderSourcesTab(); }); g.append(el("label", {}, cb, st.name)); }
    box.append(g);
  }
  const usual = pick.usual ? (r.usual.some(([u]) => u === SRC.usual) ? SRC.usual : r.usual[0][0]) : null;
  if (pick.usual && r.usual.length > 1) box.append(chips("The usual day", r.usual, usual, (u) => { SRC.usual = u; renderSourcesTab(); }));
  const add = el("button", { type: "button", className: "addbtn", textContent: fill(r.label, vars), disabled: !!pick.stations && !SRC.picked[key].size });
  add.addEventListener("click", async () => {
    try { await stageSource(src); } catch (e) { toast(`Not added: ${e.message}`, 8000); return; }
    const value = { ...r.shaper, id: uniqueId(pick.variable ? v.variable : src.id), origin: { pack: null, take: null, by: "studio sources" } };
    for (const k of r.clock_keys || []) value[k] = ck[k];
    if (pick.variable) value[pick.variable] = v.variable;
    if (pick.stations) value[pick.stations] = live.filter((st) => SRC.picked[key].has(st.id)).map((st) => st.id);
    if (pick.usual) value[pick.usual] = usual;
    if (r.align_from_clock) value.align = Object.fromEntries(Object.entries(r.align_from_clock).map(([k, x]) => [k, typeof x === "string" ? ck[x] ?? 10 : x]));
    if (edit([{ op: "add", path: "/shapers/-", value }], `${src.title} woven in as ${value.id}`)) addLayer(`${value.id}.${r.lay}`);
  });
  box.append(add);
  $("srcweave").replaceChildren(box);
}

// ---- Composer tab -----------------------------------------------------------------------
function renderComposer() {
  const defs = [
    ["map", "Map", "The sites, lit as they sound.", "grid-column: span 2; grid-row: span 2"],
    ["chart", "Chart", "Each layer over the take, with the playhead.", ""],
    ["words", "Words", "What you hear now, one line per step, read on pause.", ""],
    ["transport", "Transport", "Play, seek, loop.", "grid-column: span 3"],
    ["legend", "Legend", cmd("score.describe", { plan: TAKE, bar: 0 }).legend_lines.join(" "), "grid-column: span 2"],
    ["credits", "Credits", ENTRY.credits || "", ""],
  ];
  $("blocks").replaceChildren(...defs.map(([id, name]) => {
    const cb = el("input", { type: "checkbox", checked: BLOCKS[id] });
    cb.addEventListener("change", () => { BLOCKS[id] = cb.checked; renderComposer(); });
    return el("label", { className: "check" }, cb, name);
  }));
  $("preview").replaceChildren(...defs.filter(([id]) => BLOCKS[id]).map(([, name, body, style]) => { const b = el("div", { className: "blk" }, el("h3", { textContent: name }), el("p", { textContent: body })); b.style.cssText = style; return b; }));
}

// ---- Playback ----------------------------------------------------------------------------
async function ensureAudio() {
  if (AUDIO_INIT) return AUDIO_INIT;
  AUDIO_INIT = (async () => { CTX = new AudioContext(); const t = performance.now(); const up = job("Loading sounds"); try { ASSETS = await loadAssets(CTX, "", up); if (SCORE) await ASSETS.ensure(scoreKinds(SCORE)); } finally { up.end(); } T("samples_decode", t); })()
    .catch((e) => { AUDIO_INIT = null; throw e; });
  return AUDIO_INIT;
}
function makePlayer() {
  PLAYER?.stop(); // its timer too
  GRAPH?.dispose();
  GRAPH = new Graph(CTX, ASSETS, SCORE.voices.length, RENDER);
  GRAPH.setVolume(VOL, measured() ? LEVEL.makeup : FIRST_MAKEUP);
  PLAYER = new Player(GRAPH, SCORE, SESS);
  PLAYER.offset = idleT;
  PLAYER.onEnd = () => { setPlay(false); say("End of the take."); };
  applyLoop();
  BEFORE = false; renderTransport();
}
function setPlay(on) { $("play").textContent = on ? "Pause" : "Play"; $("play").classList.toggle("on", on); keepAwake(on); }
document.addEventListener("visibilitychange", () => { saveDraft(); if (!document.hidden && PLAYER?.playing && CTX.state !== "running") CTX.resume().catch(() => {}); });
async function togglePlay() {
  if (!SCORE) return;
  const gen = entryGen;
  await ensureAudio();
  const up = job("Loading sounds"); try { await ASSETS.ensure(scoreKinds(SCORE)); } finally { up.end(); }
  if (CTX.state === "suspended") await CTX.resume();
  if (gen !== entryGen || !window.__studio.ready) return;
  if (!PLAYER) makePlayer();
  // Play never waits for the level: a take not measured yet starts quiet and settles when it is.
  if (!PLAYER.playing) {
    if (measured()) { applyLevel(); levelSoon(); }
    else { GRAPH.setVolume(GRAPH.vol, FIRST_MAKEUP); LEVEL.settle = TAKE; measureLevel().catch((e) => diag.errors.push(`level: ${e.message}`)); }
  }
  if (PLAYER.playing) { PLAYER.stop(); idleT = PLAYER.offset; setPlay(false); renderHud(true); say(`Paused at ${SCORE.bars[barAt(idleT)].label}.`); }
  else { pauseListening(); PLAYER.start(); starts++; setPlay(true); }
}
function seek(t) {
  if (PLAYER?.playing) { PLAYER.start(t); starts++; } else { idleT = t; if (PLAYER) PLAYER.offset = t; }
  renderHud(true); placeHeads(t);
}
function frame() {
  if (SCORE) { const t = nowT(); placeHeads(t); renderHud(false); meter(); if (!$("panel-map").hidden && PLAYER?.playing) renderMap(false); }
  requestAnimationFrame(frame);
}

// ---- Opening a pack ----------------------------------------------------------------------
const takePlans = (e) => (e.plans || []).filter((p) => p.kind === "take/1");
async function openEntry(entry) {
  saveDraft(); // the pack being left
  closeListening();
  const gen = ++entryGen;
  window.__studio.ready = false;
  const t = performance.now();
  // An opened file's sources are already read (own.js); a starter pack's are read from its files.
  const reads = entry.own ? entry.reads : await reading("Opening the pack", () => Promise.all([readSource(entry.source), ...(entry.also || []).map((s) => readSource(s))]));
  const plans = takePlans(entry);
  const bodies = await Promise.all(plans.map(async (p) => (p.blank ? null : p.url ? (await get(p.url)).json() : p.plan)));
  if (gen !== entryGen) return;
  PLAYER?.stop(); GRAPH?.dispose(); GRAPH = null; PLAYER = null; setPlay(false); idleT = 0;
  SESS?.free(); SESS = new WasmSession();
  ENTRY = entry; MAP = null; MAPST.sel = null;
  reads.forEach((r) => stage(SESS, r));
  SRC.staged = new Set(reads.map((r) => r.descriptor.id)); SRC.reads = new Map();
  PACK = reads; MORE.clear();
  cmd("render.set", { render: RENDER });
  cmd("session.disclosure", { mode: blind() ? "blind" : "open" });
  // A blank take (an opened file) comes from the engine, over the sources just staged.
  plans.forEach((p, k) => cmd("plan.set", { name: p.name, plan: { ...(p.blank ? cmd("take.blank", { sources: reads.map((r) => ({ id: r.descriptor.id })) }).take : bodies[k]), kind: p.kind } }));
  T("open", t);
  $("take").replaceChildren(...plans.map((p) => new Option(p.label, p.name)));
  document.title = `${entry.title} · Studio`;
  await holdTake(plans[0].name);
  listDrafts(entry);
  showPane(PANE);
  GUIDE.set(entry.tutorial);
  $("guidebtn").hidden = !GUIDE.has;
  if (DRAFT_PLANS.size) await openDraft([...DRAFT_PLANS.keys()][0]);
  if (gen === entryGen) window.__studio.ready = true;
}
// Drafts of this pack join the Take menu, and the newest opens.
function listDrafts(entry) {
  DRAFT_PLANS.clear(); SLOTS.clear();
  drafts(entry.id).forEach((d, k) => { const name = `draft_${k + 1}`; const o = new Option(`Draft ${when(d.at)}: ${String(d.label).slice(0, 60)}`, name); o.dataset.label = String(d.label).slice(0, 60); DRAFT_PLANS.set(name, d); $("take").append(o); });
  $("draftbox").hidden = !DRAFT_PLANS.size;
}
async function openDraft(name) {
  const d = DRAFT_PLANS.get(name), back = TAKE, gen = entryGen;
  try {
    await openPlan(d.plan, name);
    if (gen !== entryGen) return;
    DRAFT_PLANS.delete(name);
    SLOTS.set(name, d.slot); // edits go on from this draft; the others stay as they are
    toast(`Draft from ${when(d.at)} opened. Earlier takes are in the Take menu.`, 8000);
  } catch (e) { if (gen === entryGen) { $("take").value = back; toast(`The draft was not opened: ${e.message}`, 8000); } }
}
async function holdTake(name) {
  saveDraft(); stale(true);
  const was = PLAYER?.playing, at = nowT();
  TAKE = name; $("take").value = name;
  MAP = null;
  rebuild();
  LOADED = structuredClone(SCORE); BEFORE = false;
  DRAFT.base = JSON.stringify(DOC);
  // Before: the take as loaded, held under its own name, so the transport's event
  // indices come from the score being played.
  try { cmd("plan.set", { name: `${name}.before`, plan: { ...structuredClone(DOC), kind: "take/1" } }); } catch (e) { LOADED = null; diag.errors.push(`before: ${e.message}`); }
  const n = SCORE.bars.length;
  loopA = Math.floor(n * 0.4); loopB = Math.min(n - 1, Math.max(loopA + 1, Math.floor(n * 0.7)));
  $("loop").disabled = $("loopa").disabled = $("loopb").disabled = n < 2;
  selLayer = null; selTrack = null; lastBar = -1;
  REG.track = REG.id = null; CH.at = 0; LB.chan = LB.sel = null;
  DRUMS.track = DRUMS.focus = DRUMS.row = DRUMS.from = null;
  if (GUIDE.open) GUIDE.show(GUIDE.i); // its Try-it belongs to one take
  if (PLAYER) { makePlayer(); if (was) { PLAYER.start(Math.min(at, SCORE.duration - 1)); starts++; } }
  $("play").disabled = false; if (!PLAYER?.playing) setPlay(false);
  renderAll();
  if (ASSETS) measureLevel().catch((e) => diag.errors.push(`level: ${e.message}`));
}

// ---- Wiring ------------------------------------------------------------------------------
function showTab(name) {
  for (const n of TABS) {
    const on = n === name;
    $(`tab-${n}`).setAttribute("aria-selected", String(on)); $(`tab-${n}`).tabIndex = on ? 0 : -1;
    $(`panel-${n}`).hidden = !on;
  }
  if (name === "map") { if (!MAP) setupMap(); renderMapPanel(); }
  if (name === "composer") renderComposer();
  if (name === "sources") renderSourcesTab();
}
const TABS = ["studio", "map", "sources", "composer"];
for (const n of TABS) $(`tab-${n}`).addEventListener("click", () => showTab(n));
document.querySelector(".tabs").addEventListener("keydown", (e) => {
  const names = TABS, N = names.length, cur = names.findIndex((n) => $(`tab-${n}`).getAttribute("aria-selected") === "true");
  if (e.key === "Home" || e.key === "End") { const n = names[e.key === "Home" ? 0 : N - 1]; showTab(n); $(`tab-${n}`).focus(); e.preventDefault(); }
  if (e.key === "ArrowRight" || e.key === "ArrowLeft") { const n = names[(cur + (e.key === "ArrowRight" ? 1 : N - 1)) % N]; showTab(n); $(`tab-${n}`).focus(); e.preventDefault(); }
});
$("play").addEventListener("click", () => togglePlay().catch((e) => toast(`Could not play: ${e.message}`)));
$("window").addEventListener("click", setWindow);
$("loop").addEventListener("click", () => { loopOn = !loopOn; applyLoop(); toast(loopOn ? `Looping ${SCORE.bars[loopA].label} to ${SCORE.bars[loopB].label}.` : "Loop off."); });
// A loop edge, snapped, kept on its own side of the other. An arrow key moves one step of the
// slider, so a move shorter than a measure goes to the next measure's edge.
function loopEdge(i, side) {
  const was = side < 0 ? loopA : loopB, edge = side < 0 ? snapStart : snapEnd, n = SCORE.bars.length;
  let x = edge(i);
  if (x === was && i !== was) x = edge(Math.max(0, Math.min(n - 1, was + edgeStep(Math.sign(i - was)))));
  if (side < 0) return x < loopB ? x : Math.min(was, loopB - 1);
  return x > loopA ? x : Math.max(was, loopA + 1);
}
$("loopa").addEventListener("input", () => ($("loopaout").textContent = barWords(snapStart(Number($("loopa").value)))));
$("loopb").addEventListener("input", () => ($("loopbout").textContent = barWords(snapEnd(Number($("loopb").value)))));
$("loopa").addEventListener("change", () => { loopA = loopEdge(Number($("loopa").value), -1); applyLoop(); });
$("loopb").addEventListener("change", () => { loopB = loopEdge(Number($("loopb").value), 1); applyLoop(); });
$("undo").addEventListener("click", undo);
// Explain (E): the step's words in an overlay under the HUD, and the hint lines in the dock.
$("explain").addEventListener("click", () => { explain = !explain; $("explain").setAttribute("aria-pressed", String(explain)); $("hudwords").hidden = !explain; document.body.classList.toggle("explain", explain); renderHud(true); });
$("tfprev").addEventListener("click", () => { const l = layerById(selLayer); if (l) applyPreset(Math.max(0, presetOf(l)) - 1, -1); });
$("tfnext").addEventListener("click", () => { const l = layerById(selLayer); if (l) applyPreset(presetOf(l) + 1); });

$("take").addEventListener("change", () => { const v = $("take").value; return DRAFT_PLANS.has(v) ? openDraft(v) : holdTake(v); });
$("draftdrop").addEventListener("click", () => { forget(ENTRY.id); for (const n of DRAFT_PLANS.keys()) [...$("take").options].find((o) => o.value === n)?.remove(); DRAFT_PLANS.clear(); SLOTS.clear(); $("draftbox").hidden = true; toast("Drafts of this pack deleted. The next edit starts a new one."); });
window.addEventListener("pagehide", saveDraft);
const OWNS = new Map(); // packs made from opened files, this visit only (the browser's copy is in pack.js)
// The pack menu also holds packs kept in this browser and, last, two actions (Open your data,
// Import a table), so a phone, which shows no top-row buttons, can open data too.
const ACTIONS = { "do.open": () => $("ownfile").click(), "do.import": () => IMP.show() };
function entryOption(id, title) {
  if ([...$("entry").options].some((o) => o.value === id)) return;
  const first = [...$("entry").options].find((o) => o.value in ACTIONS);
  $("entry").insertBefore(new Option(title, id), first || null);
}
$("entry").addEventListener("change", async () => {
  const v = $("entry").value;
  if (v in ACTIONS) { $("entry").value = ENTRY?.id ?? ""; ACTIONS[v](); return; }
  try {
    if (!OWNS.has(v) && !CAT.entries.some((e) => e.id === v)) { // kept in this browser, read on first use
      const doc = await keptPack(v);
      if (!doc) throw new Error("this pack is no longer kept in this browser");
      await openOwnFiles([{ name: `${doc.title}.sgpack.json`, text: JSON.stringify(doc) }], { kept: true });
      return;
    }
    await openEntry(OWNS.get(v) || CAT.entries.find((e) => e.id === v));
  } catch (e) { if (ENTRY) $("entry").value = ENTRY.id; toast(`Could not open: ${e.message}`, 8000); }
});
// Your own data: one or more source files from this machine. Read here, sent nowhere.
const OWN_MAX_BYTES = 80e6;
$("owndata").addEventListener("click", () => $("ownfile").click());
// Import a table: the pane asks, the engine converts, Open your data's path opens.
let IMPCTX = null;
const IMP = importPane({ run: cmd, blind: () => blind(), toast: (t) => toast(t), ctx: () => (IMPCTX ??= new AudioContext()), open: (files) => openOwnFiles(files),
  imported: (files) => { if (ENTRY) ENTRY.imported = files; renderSteps(); } });
// Whether your data is kept in this browser as well as in the saved file: asked once per
// browser, since on a shared computer a private table would otherwise stay until deleted.
const KEEP = "sg.studio.keep";
const NOT_KEPT = "you chose to keep nothing in this browser";
function keepAllowed() {
  let v = null; try { v = localStorage.getItem(KEEP); } catch (_) { return "this browser's storage is not available"; }
  if (v === "yes" || v === "no") return v === "yes";
  const yes = window.confirm("Keep your data in this browser as well, so a reload keeps it?\n\nOK: kept here until you delete it. Cancel: your data is not kept here (only the take you are editing, as a draft), and Save pack still writes the file. On a shared computer, choose Cancel.\n\nAsked once in this browser.");
  try { localStorage.setItem(KEEP, yes ? "yes" : "no"); } catch (_) {}
  return yes;
}
// Save pack and Delete, under Steps for a pack of your own.
function packTakes() {
  return [...$("take").options].filter((o) => !o.value.startsWith("draft_")).flatMap((o) => {
    try { const t = cmd("plan.get", { name: o.value }); delete t.kind; return [{ label: o.textContent.replace(/^Opened: /, "").slice(0, 80), take: { ...t, sources: cmd("take.sources", { name: o.value }).sources, made_with: madeWith() } }]; } catch (_) { return []; }
  });
}
function savePack() {
  const takes = packTakes();
  // Never cut in silence: the file is the real copy.
  if (takes.length > MAX_TAKES) { toast(`A pack holds at most ${MAX_TAKES} takes; this one has ${takes.length}. Delete some, then save.`, 8000); return null; }
  const doc = packDoc(ENTRY, takes, madeWith());
  const a = el("a", { href: URL.createObjectURL(new Blob([JSON.stringify(doc)], { type: "application/json" })), download: `${String(ENTRY.title).replace(/^Your data: /, "").replace(/[^A-Za-z0-9._-]+/g, "-").slice(0, 60)}.sgpack.json` });
  document.body.append(a); a.click(); a.remove(); setTimeout(() => URL.revokeObjectURL(a.href), 4000);
  const ent = ENTRY; // the pack saved, even if another opens before storage answers
  if (keepAllowed() === true) keepPack(doc).then((k) => { ent.kept = k; if (ENTRY === ent) renderSteps(); }).catch(() => {});
  toast(`Saved ${a.download}: ${doc.sources.length} source${doc.sources.length === 1 ? "" : "s"} and ${doc.takes.length} take${doc.takes.length === 1 ? "" : "s"}. That file is the real copy.`, 8000);
  return doc;
}
async function deletePack(ask = true) {
  const e = ENTRY;
  if (!e?.own) return false;
  if (ask && !window.confirm(`Delete ${e.title} from this browser, with its drafts? A saved pack file is not touched.`)) return false;
  forget(e.id); await dropPack(e.id); OWNS.delete(e.id);
  [...$("entry").options].find((o) => o.value === e.id)?.remove();
  const next = CAT.entries.find((x) => takePlans(x).length);
  $("entry").value = next.id; await openEntry(next);
  // Again after the switch (opening the next pack saves the last draft of this one), and the
  // view settings, whose keys hold the pack's id.
  forget(e.id);
  try { for (const k of Object.keys(localStorage)) if (k.startsWith(`sg.studio.eda.${e.id}.`)) localStorage.removeItem(k); } catch (_) {}
  toast(`Deleted ${e.title} from this browser, with its drafts.`);
  return true;
}
$("importbtn").addEventListener("click", () => IMP.show());
$("ownfile").addEventListener("change", () => { const fs = [...$("ownfile").files]; $("ownfile").value = ""; return openOwnFiles(fs); });
// Files are File objects, or {name, text} (the test hook). True when the pack opened.
async function openOwnFiles(fs, how = {}) {
  if (!fs.length) return false;
  try {
    const big = fs.find((f) => (f.size ?? f.text.length) > OWN_MAX_BYTES);
    if (big) throw new Error(`${big.name} is ${((big.size ?? big.text.length) / 1e6).toFixed(0)} MB; a source file is at most ${OWN_MAX_BYTES / 1e6} MB`);
    const texts = await Promise.all(fs.map(async (f) => ({ name: f.name, text: typeof f.text === "string" ? f.text : await f.text(), answers: f.answers })));
    // A pack file opens on its own: its sources, its takes, its import answers.
    const packAt = texts.findIndex((f) => /"schema"\s*:\s*"sg-pack\//.test(f.text.slice(0, 400)));
    if (packAt >= 0 && texts.length > 1) throw new Error(`${texts[packAt].name} is a pack: open it on its own`);
    const pack = packAt >= 0 ? readPack(texts[0].text, texts[0].name) : null;
    const entry = ownEntry(pack ? pack.files : texts);
    entry.imports = pack ? pack.imports : texts.map((f) => f.answers).filter(Boolean);
    if (pack) {
      entry.title = pack.title;
      entry.saved = pack.takes;
      // The saved takes only: the blank take was saved with them, so adding a fresh one at each
      // reopen made one more "Blank take" every save and reopen.
      const saved = pack.takes.map((t, k) => ({ name: `saved_${k + 1}`, kind: "take/1", label: t.label, plan: t.take }));
      if (saved.length) entry.plans = saved;
    }
    // Tried in a scratch session first: a file the engine refuses must not tear down the pack
    // that is open (openEntry replaces the session before it stages).
    const probe = new WasmSession();
    try {
      entry.reads.forEach((r) => stage(probe, r));
      probe.run("take.blank", JSON.stringify({ sources: entry.reads.map((r) => ({ id: r.descriptor.id })) }));
      // A pack's takes are tried too: one saved on other data is refused here, in words.
      for (const p of entry.plans) if (p.plan) {
        try { probe.run("plan.set", JSON.stringify({ name: p.name, plan: { ...p.plan, kind: p.kind } })); }
        catch (e) { let m = String(e?.message ?? e); try { m = JSON.parse(m).message; } catch (_) { /* plain */ } throw new Error(`${p.label}: ${m}`); }
      }
    } catch (e) {
      let m = String(e?.message ?? e); try { const x = JSON.parse(m); m = `${x.message} (${x.path})`; } catch (_) { /* plain */ }
      throw new Error(m);
    } finally { probe.free(); }
    OWNS.set(entry.id, entry);
    entryOption(entry.id, entry.title);
    $("entry").value = entry.id;
    // The browser keeps a copy; the file stays the real one, and the page says so.
    const may = how.kept || keepAllowed();
    entry.kept = how.kept ? true : may === true ? await keepPack(packDoc(entry, entry.saved || [], madeWith())) : may === false ? NOT_KEPT : may;
    await openEntry(entry);
    const n = entry.reads.length, t = entry.saved?.length || 0;
    toast(`${entry.title}: ${n} source${n === 1 ? "" : "s"}, ${t ? `${t} saved take${t === 1 ? "" : "s"}` : "a blank take"}. ${entry.kept === true ? "Kept in this browser too; the file is the real copy." : `Not kept in this browser (${entry.kept}): save the pack to keep it.`} Nothing left this machine.`, 9000);
    return true;
  } catch (e) { if (ENTRY) $("entry").value = ENTRY.id; toast(`Not opened: ${e.message}`, 10000); return false; }
}
// The studio's keys answer wherever focus is, except while typing in a box or a list (
// after the Guide or Values hidden, keys needed a click on the page first). On a button or a
// checkbox, Space and Enter keep their own meaning; arrows stay with sliders and tabs.
document.addEventListener("keydown", (e) => {
  if (e.ctrlKey || e.metaKey || e.defaultPrevented) return;
  if ($("import").open) return; // the import pane is modal: the studio's keys stand down
  const t = e.target instanceof Element ? e.target : document.body;
  const typing = t.closest("textarea, select, input:not([type=checkbox]):not([type=radio]):not([type=range])");
  const control = t.closest("button, input, [role=tab], a, summary");
  const arrowsOwned = t.closest("input[type=range], [role=tab], [role=slider], [role=radiogroup], [data-roving], [role=listbox], [role=grid]");
  if (typing) return;
  if (e.altKey) {
    if (popoverOpen()) return;
    const up = e.key === "ArrowUp" ? -1 : 1;
    if ((e.key === "ArrowUp" || e.key === "ArrowDown") && !$("panel-map").hidden && MAPST.sel) { e.preventDefault(); moveMapLayer(MAPST.sel, up); }
    else if ((e.key === "ArrowUp" || e.key === "ArrowDown") && selTrack && !$("panel-studio").hidden) { e.preventDefault(); moveTrack(selTrack, up); }
    return;
  }
  if ((e.key === " " || e.key === "Enter") && control) return;
  if (/^[lghedbspLGHEDBSP123456]$/.test(e.key)) focusKey = null;
  if (popoverOpen()) return;
  if (e.key === " ") { e.preventDefault(); togglePlay().catch((x) => toast(x.message)); }
  else if (e.key === "l" || e.key === "L") $("loop").click();
  else if (e.key === "e" || e.key === "E") $("explain").click();
  else if (e.key === "d" || e.key === "D") $("dockwide").click();
  else if (e.key === "b" || e.key === "B") setBefore(!BEFORE);
  else if ((e.key === "s" || e.key === "S") && selTrack && !$("panel-studio").hidden) splitTrackAt(barAt(nowT()));
  else if (/^[123]$/.test(e.key)) showDock(DSECS[Number(e.key) - 1]);
  else if (/^[456]$/.test(e.key)) showPane(PANES[Number(e.key) - 4]);
  else if (e.key === "p" || e.key === "P") togglePlay().catch((x) => toast(x.message));
  else if ((e.key === "g" || e.key === "G") && GUIDE.has) $("guidebtn").click();
  else if (e.key === "h" || e.key === "H") $("hide").click();
  else if (e.key === "?") toggleKeys();
  else if ((e.key === "ArrowLeft" || e.key === "ArrowRight") && SCORE && !arrowsOwned) {
    // Seek a bar (Shift: ten bars) by keyboard; the lanes take a click.
    e.preventDefault();
    const i = Math.max(0, Math.min(SCORE.bars.length - 1, barAt(nowT()) + (e.key === "ArrowRight" ? 1 : -1) * (e.shiftKey ? 10 : 1)));
    seek(SCORE.bars[i].t); say(SCORE.bars[i].label);
  }
});

// The keys, listed in the page, so they can be found without the docs. The same
// list as docs/user/getting-started.md; the handler above is the truth, and test_own checks both.
const KEYS = [
  ["Space or P", "play and pause"], ["L", "loop"], ["Left, Right", "one bar back or on (Shift: ten bars)"],
  ["1, 2, 3", "the dock: Transform, Sound, Harmony"], ["4, 5, 6", "the bottom pane: EDA, Drums, Drones"],
  ["G", "the Guide"], ["H", "values hidden, on and off"], ["E", "Explain: what you hear at this step"],
  ["B", "Before: hear the take as it was loaded"], ["S", "split the selected track at the playhead"],
  ["Alt+Up, Alt+Down", "move the selected track (or map layer)"], ["D", "expand the dock"], ["?", "this list"], ["Escape", "close this list or the log"],
];
function toggleKeys(open = $("keys").hidden) {
  $("keys").hidden = !open; $("keysbtn").setAttribute("aria-expanded", String(open));
  if (open) { $("keysl").replaceChildren(...KEYS.map(([k, w]) => el("tr", {}, el("td", { textContent: k }), el("td", { textContent: w })))); $("keys").focus(); }
}
$("keysbtn").addEventListener("click", () => toggleKeys());
$("keys").addEventListener("keydown", (e) => { if (e.key === "Escape") { toggleKeys(false); $("keysbtn").focus(); } });
$("logbtn").addEventListener("click", () => { const open = $("log").hidden; $("log").hidden = !open; $("logbtn").setAttribute("aria-expanded", String(open)); if (open) renderLog(); });
$("log").addEventListener("keydown", (e) => { if (e.key === "Escape") { $("log").hidden = true; $("logbtn").setAttribute("aria-expanded", "false"); $("logbtn").focus(); } });
// Master volume: the whole mix after the tracks' levels, kept between visits.
let VOL = (() => {
  try { const v = localStorage.getItem("sg.studio.vol"); return v != null && v.trim() !== "" && Number.isFinite(Number(v)) ? Math.max(0, Math.min(2, Number(v))) : 1; } catch (_) { return 1; }
})();
$("vol").value = String(VOL);
const volText = () => `${Math.round(VOL * 100)}%`;
$("vol").setAttribute("aria-valuetext", volText()); $("vol").setAttribute("aria-label", "Master volume");
$("vol").addEventListener("input", () => { VOL = Number($("vol").value); GRAPH?.setVolume(VOL); $("vol").setAttribute("aria-valuetext", volText()); });
$("vol").addEventListener("change", () => { try { localStorage.setItem("sg.studio.vol", String(VOL)); } catch (_) { /* private mode */ } toast(`Master volume ${volText()}.`); });
// A take is measured offline when it is first played, and again after each edit (the quiet packs
// needed the volume turned well up). Its loud passages (the 95th percentile of 0.4 s RMS) are
// brought to -14 dBFS, with the peak kept under 0.9 at the output. The take's own dynamics are
// kept: this is one gain for the whole take, never a leveller that rides the data. After an edit
// the gain goes down at once and up only while stopped, so playing never jumps louder.
const FIRST_MAKEUP = 0.35; // until a take has been measured
const LEVEL = { settle: null, take: null, makeup: 1, rms95: null, peak: null, ms: null, passes: 0 };
let LEVEL_RUN = null, LEVEL_TIMER = 0;
const levelKey = () => `${TAKE}@${cmd("take.log", { take: TAKE }).rev}`;
const MEASURE_HZ = 22050;
const measured = () => !!LEVEL.take?.startsWith(`${TAKE}@`);
function applyLevel() {
  if (!GRAPH) return;
  // The one time the level rises while playing: a take that started before it was measured.
  if (LEVEL.settle === TAKE) { LEVEL.settle = null; GRAPH.setVolume(GRAPH.vol, LEVEL.makeup, PLAYER?.playing ? 1.5 : 0.03); return; }
  if (!PLAYER?.playing || LEVEL.makeup < GRAPH.makeup) GRAPH.setVolume(GRAPH.vol, LEVEL.makeup);
}
let MEASURE_ASSETS = null; // the samples at the measuring rate, kept between measures
async function levelOf(score, early, stop) {
  const up = job("Measuring the level");
  let dry;
  try {
    MEASURE_ASSETS ??= assetsFor(new OfflineAudioContext(2, 1, MEASURE_HZ), ASSETS).catch((e) => { MEASURE_ASSETS = null; throw e; });
    const A = await MEASURE_ASSETS;
    await A.ensure?.(scoreKinds(score));
    dry = await renderDry(score, A, RENDER, MEASURE_HZ, up, stop);
  } finally { up.end(); }
  if (!dry) return null;
  return levelFrom(dry, RENDER, MEASURE_HZ, early);
}
async function measureLevel() {
  if (!ASSETS || !SCORE || LEVEL.take === levelKey()) return applyLevel();
  if (LEVEL_RUN) { await LEVEL_RUN; return measureLevel(); }
  const key = levelKey(), t = performance.now(), gen = entryGen, score = SCORE, take = TAKE;
  // What is too loud comes down after the first pass, before the check passes finish.
  LEVEL_RUN = levelOf(score, (k) => { if (gen === entryGen && GRAPH && k < GRAPH.makeup) GRAPH.setVolume(GRAPH.vol, k); }, () => gen !== entryGen || TAKE !== take);
  let m;
  try { m = await LEVEL_RUN; } finally { LEVEL_RUN = null; }
  if (!m || gen !== entryGen || TAKE !== take) { if (gen === entryGen && TAKE !== take && ASSETS) levelSoon(); return; }
  // An edit made meanwhile has its own measure coming; this one still lowers what is too loud.
  Object.assign(LEVEL, { take: key, ...m, ms: Math.round(performance.now() - t) });
  if (key === levelKey()) applyLevel();
  else { if (GRAPH && m.makeup < GRAPH.makeup) GRAPH.setVolume(GRAPH.vol, m.makeup); levelSoon(); }
}
// After an edit, once a burst of edits has settled.
function levelSoon() {
  clearTimeout(LEVEL_TIMER);
  LEVEL_TIMER = setTimeout(() => { measureLevel().catch((e) => diag.errors.push(`level: ${e.message}`)); }, 400);
}
const PEAK = { max: 0, now: 0 };
function meter() {
  const p = GRAPH && PLAYER?.playing ? GRAPH.peak() : 0;
  PEAK.now = Math.max(p, PEAK.now * 0.92); PEAK.max = Math.max(PEAK.max, p);
  $("meter").firstElementChild.style.width = `${Math.min(100, Math.sqrt(PEAK.now) * 100).toFixed(1)}%`;
}

// ---- Values hidden (disclosure "blind"): the engine refuses every value read; lines, numbers and fields go
const blind = () => $("hide").checked;
$("hide").addEventListener("change", () => {
  tellHidden(blind, say);
  cmd("session.disclosure", { mode: blind() ? "blind" : "open" });
  rebuild(); renderAll();
  say(blind() ? "Numbers hidden. Work by ear." : "Numbers shown.");
});

// ---- Guide (the pack's tutorial) and the take as a file ------------------------------------
const GUIDE = new Guide({ box: $("guide"), say, take: () => TAKE, apply: (ops, label) => edit(ops, label),
  opened: (on, user) => { $("guidebtn").setAttribute("aria-expanded", String(on)); if (!on && user) $("guidebtn").focus(); } });
$("guidebtn").addEventListener("click", () => { if (GUIDE.open) GUIDE.close(true); else { showTab("studio"); GUIDE.show(); } });
$("guide").addEventListener("keydown", (e) => { if (e.key === "Escape") { e.stopPropagation(); GUIDE.close(true); } });
// A saved take's file name says what it is: the day, the pack, the sounding tracks, the key, the
// pace, and the measure and chords when there are any. Structure only, so it is safe with values hidden.
function takeFileName(now = new Date()) {
  const h = DOC.harmony, mode = MODES.find((m) => JSON.stringify(m[1]) === JSON.stringify(h.scale)), p2 = (x) => String(x).padStart(2, "0");
  const solo = DOC.tracks.some((t) => t.strip?.solo), n = DOC.tracks.filter((t) => !t.strip?.mute && (!solo || t.strip?.solo)).length;
  const ms = DOC.clock.measure_steps ?? 1, ch = new Set((h.progression || []).map((c) => `${c.root_offset}/${c.scale ?? ""}`)).size;
  return [`${p2(now.getFullYear() % 100)}${p2(now.getMonth() + 1)}${p2(now.getDate())}`, ENTRY.id, `${n}-track${n === 1 ? "" : "s"}`,
    `${NOTE[h.root_midi % 12].replace("#", "-sharp")}-${mode ? mode[0] : "own-mode"}`, `${DOC.clock.step_seconds}s-steps`,
    ...(ms > 1 ? [`${ms}-step-measures`] : []), ...(ch > 1 ? [`${ch}-chords`] : [])].join("-").toLowerCase().replace(/[^a-z0-9.]+/g, "-");
}
$("exporttake").addEventListener("click", () => {
  // A take of your own data names its sources by values and meaning: opened on other
  // data it is refused in words. A starter pack's take travels as before.
  const sources = ENTRY?.own ? cmd("take.sources", { name: TAKE }).sources : undefined;
  const blob = new Blob([JSON.stringify({ ...cmd("plan.get", { name: TAKE }), made_with: madeWith(), ...(sources ? { sources } : {}) }, null, 1)], { type: "application/json" });
  const a = el("a", { href: URL.createObjectURL(blob), download: `${takeFileName()}.json` });
  document.body.append(a); a.click(); a.remove(); setTimeout(() => URL.revokeObjectURL(a.href), 1000);
  toast(`Saved ${a.download}.`);
});
// The take as heard, as a WAV file: the level the page plays it at with the volume at 100%. One at a
// time; the button stops it while it runs.
let WAV = null;
// Without a rate: the page's own, so no sample is decoded again, where that is a usual one.
async function wavBytes(stop, sr = 0) {
  await ensureAudio();
  sr ||= CTX.sampleRate <= 48000 ? CTX.sampleRate : 44100;
  for (let i = 0; i < 20 && LEVEL.take !== levelKey(); i++) { if (stop()) return null; await measureLevel(); }
  const score = SCORE, name = takeFileName(), makeup = LEVEL.makeup, up = job("Making the WAV");
  try {
    const A = await assetsFor(new OfflineAudioContext(2, 1, sr), ASSETS);
    await A.ensure?.(scoreKinds(score));
    const ch = await renderHeard(score, A, RENDER, sr, makeup, up, stop);
    const read = ch && `Sources: ${(await sourceLinks()).sources.flatMap((x) => (x.parts.length ? x.parts.map((p) => `${p.name} (${p.licence})`) : [x.id])).join("; ")}.`;
    return ch && { name, seconds: ch[0].length / sr, bytes: wavFile(ch, sr, { INAM: name, ISFT: madeWith(), ICMT: [ENTRY.credits, read].filter(Boolean).join(" ") }) };
  } finally { up.end(); }
}
$("exportwav").addEventListener("click", async () => {
  const b = $("exportwav");
  if (WAV) { if (WAV.listen) toast("Listen is making the sound: save it after that."); else WAV.off = true; return; }
  if (!ENTRY || !SCORE) { toast("The pack is still opening."); return; }
  const me = (WAV = { off: false }), gen = entryGen;
  b.textContent = "Stop making the WAV";
  try {
    const w = await wavBytes(() => me.off || gen !== entryGen, 48000);
    if (!w) toast("No WAV: stopped.");
    else {
      const a = el("a", { href: URL.createObjectURL(new Blob([w.bytes], { type: "audio/wav" })), download: `${w.name}.wav` });
      document.body.append(a); a.click(); a.remove(); setTimeout(() => URL.revokeObjectURL(a.href), 10000);
      toast(`Saved ${a.download} (${Math.floor(w.seconds / 60)} min ${Math.round(w.seconds % 60)} s, ${(w.bytes.length / 1e6).toFixed(0)} MB).`);
    }
  } catch (e) { toast(`No WAV: ${e.message}`, 8000); }
  WAV = null; b.textContent = "Save sound (WAV)";
});
// Listen: the take as a sound file, played with the screen off. A press while it is made stops it.
$("listen").addEventListener("click", async () => {
  const b = $("listen");
  if (WAV) { if (WAV.listen) WAV.off = true; else toast("The WAV is being made: Listen after it."); return; }
  if (!ENTRY || !SCORE) { toast("The pack is still opening."); return; }
  const me = (WAV = { off: false, listen: true }), gen = entryGen, take = TAKE, was = JSON.stringify(DOC), meta = { title: takeLabel(), artist: ENTRY.title };
  b.setAttribute("aria-pressed", "true"); toast("Making the sound: keep the screen on until it plays. Press again to stop.", 8000);
  try {
    if (PLAYER?.playing) await togglePlay(); // the render needs the whole phone, and one sound at a time
    const w = await wavBytes(() => me.off || gen !== entryGen);
    if (!w) toast("Stopped: nothing to listen to.");
    else {
      const on = await listen(w, meta, () => { if (PLAYER?.playing) togglePlay(); });
      if (take !== TAKE || was !== JSON.stringify(DOC)) stale(true);
      toast(on ? "Playing. The screen can go off." : "Ready: press Play in the Listen bar.", 8000);
    }
  } catch (e) { toast(`Nothing to listen to: ${e.message}`, 8000); }
  WAV = null; b.setAttribute("aria-pressed", "false");
});
// What the take reads, as data/source_links.json lists it: name, licence and address of each.
// An opened source (id "own.") says its own credit and licence, from its file only: it is never
// looked up in the starter packs' list, whatever it is called (guard).
async function sourceLinks() {
  const known = await (await get("data/source_links.json")).json();
  return { code: known.code, sources: [...new Set(DOC.shapers.map((s) => s.source))].map((id) => (isOwn(id) ? linksOf(PACK.filter((r) => r.descriptor.id === id))[0] || { id, parts: [] } : { id, parts: Object.hasOwn(known.sources, id) ? known.sources[id] : [] })) };
}
// The roll charts every track's field in its own units, on the bars' time axis. A field two tracks share is charted once.
function rollSeries() {
  const out = [], seen = new Set(), byLabel = new Map(SCORE.bars.map((b, i) => [b.label, i]));
  for (const tr of DOC.tracks || []) {
    const l = (DOC.layers || []).find((x) => x.id === tr.layer), f = l?.of;
    if (!f || seen.has(f)) continue;
    seen.add(f);
    let v; try { v = cmd("take.fields", { take: TAKE, field: f }); } catch (_) { continue; }
    const at = v.labels.map((x) => byLabel.get(x));
    const rows = v.rows.map((r) => { const vals = new Array(SCORE.bars.length).fill(null); r.values.forEach((x, i) => { if (at[i] != null) vals[at[i]] = x ?? null; }); return { name: SCORE.voices[r.voice]?.name ?? "", values: vals }; });
    out.push({ name: f, track: tr.name || tr.id, units: unitsOf(f), rows });
  }
  return out;
}
async function rollHtml() {
  if (blind()) throw new Error("a roll shows the values; show them first");
  await ensureAudio();
  for (let i = 0; i < 20 && LEVEL.take !== levelKey(); i++) await measureLevel();
  const words = SCORE.bars.map((_, i) => cmd("score.describe", { plan: TAKE, bar: i }).words);
  const legend = cmd("score.describe", { plan: TAKE, bar: 0 }).legend_lines || [];
  const label = takeLabel(), links = await sourceLinks();
  return makeRoll({ score: SCORE, words, legend, render: RENDER, take: cmd("plan.get", { name: TAKE }),
    meta: { series: rollSeries(), makeup: LEVEL.makeup, title: ENTRY.title, lede: ENTRY.lede || "", version: label, credits: ENTRY.credits || "", ...links, made: `Made ${new Date().toISOString().slice(0, 10)} with ${madeWith()} from take ${TAKE}, revision ${cmd("take.log", { take: TAKE }).rev}.` } });
}
$("exportroll").addEventListener("click", async () => {
  $("exportroll").disabled = true; toast("Making the roll…");
  try {
    const html = await rollHtml();
    const a = el("a", { href: URL.createObjectURL(new Blob([html], { type: "text/html" })), download: `${ENTRY.id}-${TAKE}-roll.html` });
    document.body.append(a); a.click(); a.remove(); setTimeout(() => URL.revokeObjectURL(a.href), 2000);
    toast(`Roll saved (${(html.length / 1e6).toFixed(1)} MB): it plays from disk in any browser.`);
  } catch (e) { toast(`No roll: ${e.message}`, 8000); }
  $("exportroll").disabled = false;
});
// A take from outside (a file or a draft): checked, then set under `name` in the session.
async function checkPlan(plan, name) {
  // Checked before anything on the page changes (13): a take document, every kind
  // one this page renders, and a score the engine builds from this pack's sources.
  if (!plan || typeof plan !== "object" || Array.isArray(plan)) throw new Error(`the file is not a take (${TAKE_SCHEMA})`);
  const fmt = /^sg-take\/(\d+)$/.exec(String(plan.schema)), mine = Number(TAKE_SCHEMA.split("/")[1]);
  if (fmt && Number(fmt[1]) > mine) throw new Error(`this take is ${plan.schema}, made by a newer version${plan.made_with ? ` (${String(plan.made_with).slice(0, 40)})` : ""}; this page is ${madeWith()} and reads ${TAKE_SCHEMA}`);
  // An older format is carried forward by the engine (plan.set).
  if (!fmt || Number(fmt[1]) < 1) throw new Error(`the file is not a take (${TAKE_SCHEMA})`);
  const kinds = new Set(Object.keys(RENDER.shared.kinds));
  const odd = (plan.tracks || []).filter((t) => t?.emitter?.type !== "drums").flatMap((t) => [t?.kind, ...[t?.emitter?.variants, t?.regions].flatMap((v) => (Array.isArray(v) ? v : [])).map((v) => v?.kind)]).find((k) => k != null && !kinds.has(k));
  if (odd) throw new Error(`no sound ${String(odd).slice(0, 40)} here`);
  // A take that wove in other sources (the Sources tab) reads them from the Sources file.
  await loadSources();
  for (const sh of Array.isArray(plan.shapers) ? plan.shapers : []) { const src = srcById(sh?.source); if (src && !SRC.staged.has(src.id)) await stageSource(src); }
  cmd("plan.set", { name, plan: { ...plan, kind: "take/1" } });
  try { cmd("score.build", { plan: name }); } catch (e) { throw new Error(`it does not build with this pack (${e.message})`); }
}
async function openPlan(plan, name) { await checkPlan(plan, name); await holdTake(name); }
$("importtake").addEventListener("change", async () => {
  const f = $("importtake").files[0]; if (!f) return;
  try {
    if (f.size > 4e6) throw new Error("a take file is under 4 MB");
    const plan = JSON.parse(await f.text());
    const base = `t${String(plan?.id || "take").replace(/[^A-Za-z0-9_-]/g, "_").slice(0, 40)}_opened`, taken = new Set([...$("take").options].map((o) => o.value));
    let name = base; for (let k = 2; taken.has(name); k++) name = `${base}_${k}`;
    await checkPlan(plan, name);
    const title = String(f.name.replace(/\.json$/i, "") || plan.title || name).replace(/[\u0000-\u001f\u007f]/g, " ").slice(0, 80);
    $("take").append(new Option(`Opened: ${title}`, name));
    await holdTake(name);
    showTab("studio"); $("tracks")?.focus?.();
    toast(`Opened ${f.name} as a take of this pack.`);
  } catch (e) { toast(`Not opened: ${e.message}`, 8000); }
  $("importtake").value = "";
});

PHONE.addEventListener("change", () => { if (DOC && SCORE) { renderTracks(); renderHud(true); } });
// Keep the screen on while playing: offered where the browser allows it.
$("awakebox").hidden = !awake.can(); $("awake").checked = awake.on;
$("awake").addEventListener("change", () => awake.set($("awake").checked));

// ---- Test hooks (headless) ---------------------------------------------------------------
window.__studio = {
  measure: () => MEASURE,
  listening,
  pageTake: () => JSON.stringify(DOC),
  ready: false, diag,
  state: () => ({ entry: ENTRY?.id, take: TAKE, rev: cmd("take.log", { take: TAKE }).rev, playing: !!PLAYER?.playing, now: nowT(), starts, loop: loopOn ? [loopA, loopB] : null,
    layers: (DOC.layers || []).map((l) => ({ id: l.id, loaded: l.loaded, preset: presetOf(l) >= 0 ? PRESETS[presetOf(l)].name : null })),
    tracks: SCORE.tracks.map((t) => t.id), notes: SCORE.notes.length, sel: { layer: selLayer, track: selTrack }, harmony: DOC.harmony,
    drones: DOC.tracks.filter((t) => t.emitter.type === "hold").map((t) => t.emitter.midi), tab: TABS.find((n) => !$(`panel-${n}`).hidden) }),
  select: (id) => { selLayer = id; renderAll(); },
  preset: (name) => applyPreset(PRESETS.findIndex((p) => p.name === name)),
  toggle: (id) => { const l = layerById(id); return setLayer(l, "loaded", !l.loaded, "toggle"); },
  duplicate: (id) => duplicateLayer(layerById(id)),
  remove: (id) => removeLayer(layerById(id)),
  track: (id) => DOC.tracks.find((t) => t.id === id),
  op: (ops, words) => edit(ops, words || "test edit"),
  score: () => SCORE,
  // The WAV, and how far its level is from one whole render in any 8 s (dB), and how far a sample lies outside its neighbours there (a start may round to the next sample).
  wav: async (sr = 48000) => {
    const w = await wavBytes(() => false, sr), h = new DataView(w.bytes.buffer), at = h.getUint32(16, true) === 16 && h.getUint8(36) === 76 ? 44 + h.getUint32(40, true) : 36, n = (w.bytes.length - at - 8) / 4;
    const all = await renderOffline(SCORE, ASSETS, RENDER, sr, LEVEL.makeup), N = [0, 1].map((c) => all.getChannelData(c)); let off = 0, apart = 0, pk = 0; const where = [];
    for (let a = 0; a < Math.floor(SCORE.duration * sr); a += 8 * sr) { let p = 0, q = 0; for (let i = a; i < Math.min(a + 8 * sr, SCORE.duration * sr); i++) for (const c of [0, 1]) { const x = h.getInt16(at + 8 + i * 4 + c * 2, true) / 32767, y = N[c][i]; p += x * x; q += y * y; const u = N[c][i - 1] ?? y, v = N[c][i + 1] ?? y, d = Math.max(0, Math.min(u, y, v) - x, x - Math.max(u, y, v)); if (d > 0.01 && where.length < 40) where.push([i / sr, x, y]); apart = Math.max(apart, d); pk = Math.max(pk, Math.abs(x)); } if (q > 1e-4) off = Math.max(off, Math.abs(10 * Math.log10(p / q))); }
    return { name: w.name, seconds: n / sr, duration: SCORE.duration, off, apart, where, peak: pk, info: new TextDecoder().decode(w.bytes.subarray(0, at)) };
  },
  roll: () => rollHtml(), fileName: (d) => takeFileName(d ? new Date(d) : undefined),
  blind: (on) => { if (blind() !== on) $("hide").click(); return blind(); },
  values: () => ({ hud: [...document.querySelectorAll("#hudrows .v")].map((x) => x.textContent).filter(Boolean).length, sparks: document.querySelectorAll(".spark path[d^='M']").length, lines: document.querySelectorAll(".lane svg path[d^='M']").length, eda: document.querySelectorAll("#edaseries path").length, fields: document.querySelectorAll("#catalogue .field").length }),
  bed: (spec) => setBed(spec),
  guide: () => ({ has: GUIDE.has, open: GUIDE.open, step: GUIDE.i, text: $("guide").textContent }),
  plan: () => cmd("plan.get", { name: TAKE }),
  importPlan: (plan) => { const name = "opened_test"; cmd("plan.set", { name, plan: { ...plan, kind: "take/1" } }); return holdTake(name).then(() => TAKE); },
  add: (field, as) => addLayer(field, as),
  // A track's level (set); `level` below reads the loudness state. Two keys of one name hid this one.
  setLevel: (id, v) => edit([{ op: "replace", path: `/tracks/@${id}/strip/level`, value: v }], "level"),
  harmony: (root, mode) => setHarmony(root, mode == null ? null : MODES.find((m) => m[0] === mode)[1]),
  undo, play: () => togglePlay(), loop: (on) => { if (loopOn !== on) $("loop").click(); },
  tab: (n) => showTab(n),
  imp: () => IMP,
  ruler: () => [...$("ruler").children].map((c) => c.textContent), ylines: () => document.querySelectorAll(".lane .yline").length,
  rollSeries: () => rollSeries().map((x) => ({ name: x.name, units: x.units, rows: x.rows.length, values: x.rows[0]?.values.filter((v) => v != null).length })),
  heard: () => SCORE.notes.map((n) => n.vel * (n.gain ?? 1)),
  scoreEquals: () => JSON.stringify(cmd("score.build", { plan: TAKE }).score.notes) === JSON.stringify(SCORE.notes),
  mapSites: () => (MAP?.sites || []).length,
  fields: () => FIELD_LIST.map((f) => f.name),
  fieldValues: (f) => view(f),
  fieldInfo: () => FIELD_LIST,
  selectTrack: (id) => { selTrack = id; renderAll(); return $("edastats").textContent; },
  move: (id, d) => moveTrack(id, d),
  order: () => DOC.tracks.map((t) => t.id),
  peak: () => ({ ...PEAK }), level: () => ({ ...LEVEL, now: GRAPH?.makeup ?? null }), progress, resetPeak: () => { PEAK.max = 0; },
  volume: (v) => { $("vol").value = String(v); $("vol").dispatchEvent(new Event("input")); return VOL; },
  log: () => LOG.map((m) => m.text),
  focused: () => (document.activeElement === document.body ? "body" : keyOf(document.activeElement) || document.activeElement?.tagName),
  dock: (sec, wide) => { if (sec) showDock(sec); if (wide != null) setDockWide(wide); return { sec: DOCK.sec, wide: DOCK.wide, width: $("dock").getBoundingClientRect().width, heading: $("dock-h").textContent }; },
  colors: () => ({ layers: (DOC.layers || []).map((l) => [l.id, layerColor(l)]), tracks: DOC.tracks.map((t, i) => [t.id, trackColor(t, i)]) }),
  removeLayer: (id) => removeLayer(layerById(id)),
  mapLayers: () => mapLayers(),
  mapMove: (id, d) => { MAPST.sel = id; return moveMapLayer(id, d); },
  before: (on) => { if (on != null) setBefore(on); return { on: BEFORE, loaded: LOADED?.notes.length ?? null, playing: PLAYER?.score?.notes.length ?? null }; },
  // Click a dock control by its group's label and its own caption (as a person would).
  pick: (group, caption) => { const g = [...document.querySelectorAll("#dock [aria-label], #drumspane [aria-label], #dronespane [aria-label]")].find((x) => x.getAttribute("aria-label") === group); const b = g && [...g.querySelectorAll("button")].find((x) => x.querySelector(".cap")?.textContent === caption); if (!b || b.disabled) return false; b.click(); return true; },
  sources: () => loadSources().then((x) => x.sources.map((q) => q.id)),
  openOwn: (files) => openOwnFiles(files),
  packDoc: () => packDoc(ENTRY, packTakes(), madeWith()), savePack: () => savePack(), deletePack: () => deletePack(false), kept: () => keptPacks(), keptWords: () => $("keptwords")?.textContent ?? "",
  entryOptions: () => [...$("entry").options].map((o) => [o.value, o.textContent]), exportSources: () => (ENTRY?.own ? cmd("take.sources", { name: TAKE }).sources : null),
  steps: (by, from, to) => setSteps(by, from, to),
  units: (f) => unitsOf(f), way: (f) => directionOf(f), making: (f, fit = true) => makingOf(f, fit),
  stepsText: () => $("steps").textContent,
  keys: () => KEYS.map((k) => k[0]),
  sourcesTab: () => { showTab("sources"); return { file: $("srcfile").textContent, tree: [...document.querySelectorAll("#srctree [role=treeitem]")].map((b) => b.textContent), card: $("srccard").textContent, weave: $("srcweave").textContent, stations: $("srcstations").textContent }; },
  links: () => sourceLinks(),
  draftKeys: () => Object.keys(localStorage).filter((k) => k.startsWith("sg.studio.draft.")),
  srcSelect: (id, v) => { SRC.sel = id; SRC.v = v ?? null; renderSourcesTab(); },
  srcPick: (k, val) => { SRC[k] = val; renderSourcesTab(); },
  weave: () => [...document.querySelectorAll("#srcweave button")].map((b) => b.textContent),
  weaveClick: (label) => { const b = [...document.querySelectorAll("#srcweave button")].find((x) => x.textContent === label); if (!b || b.disabled) return false; b.click(); return true; },
  voices: () => SCORE.voices.map((v) => ({ lon: v.lon, lat: v.lat })),
  shapers: () => DOC.shapers.map((x) => ({ id: x.id, kind: x.kind, source: x.source, survey_days: x.survey_days })),
  // Renders the take offline (engine B) and returns its loudness at `hz` (RMS of both channels)
  // and, if asked, the audio as a 16-bit WAV in base64, for listening tests against a reference.
  offline: async (sr = 22050, hz = 8, wav = false) => {
    const buf = await renderOffline(SCORE, ASSETS, RENDER, sr, LEVEL.makeup || 1);
    const L = buf.getChannelData(0), R = buf.getChannelData(buf.numberOfChannels > 1 ? 1 : 0), step = Math.floor(sr / hz), env = [];
    for (let i = 0; i + step <= L.length; i += step) { let q = 0; for (let j = i; j < i + step; j++) q += (L[j] * L[j] + R[j] * R[j]) / 2; env.push(Math.sqrt(q / step)); }
    let peak = 0; for (const d of [L, R]) for (const x of d) { const a = Math.abs(x); if (a > peak) peak = a; }
    if (!wav) return { env, sr, seconds: L.length / sr, peak };
    const n = L.length, b = new DataView(new ArrayBuffer(44 + n * 4)), w = (o, t) => [...t].forEach((c, k) => b.setUint8(o + k, c.charCodeAt(0)));
    w(0, "RIFF"); b.setUint32(4, 36 + n * 4, true); w(8, "WAVEfmt "); b.setUint32(16, 16, true); b.setUint16(20, 1, true); b.setUint16(22, 2, true);
    b.setUint32(24, sr, true); b.setUint32(28, sr * 4, true); b.setUint16(32, 4, true); b.setUint16(34, 16, true); w(36, "data"); b.setUint32(40, n * 4, true);
    for (let i = 0; i < n; i++) { b.setInt16(44 + i * 4, Math.max(-1, Math.min(1, L[i])) * 32767, true); b.setInt16(46 + i * 4, Math.max(-1, Math.min(1, R[i])) * 32767, true); }
    const u = new Uint8Array(b.buffer); let bin = ""; for (let i = 0; i < u.length; i += 0x8000) bin += String.fromCharCode(...u.subarray(i, i + 0x8000));
    return { env, sr, seconds: n / sr, wav: btoa(bin) };
  },
  openPack: (id) => { $("entry").value = id; $("entry").dispatchEvent(new Event("change")); },
};

async function boot() {
  mountProgress($("busy"), say);
  const t0 = performance.now();
  try {
    await initSg({ module_or_path: "pkg/sg_web_bg.wasm" });
    T("wasm_init", t0);
    $("ver").textContent = sgVersion();
    CAT = await (await get("data/catalogue.json")).json();
    // terrio (15 MB) loads only for a map CRS geo.js does not project, or a netCDF/Zarr read.
    if (CAT.entries.some((e) => !projects(e.map?.crs || "EPSG:3857"))) await reading("Loading the map library", loadTerrio);
    RENDER = checkRender(await (await get("data/render.json")).json());
    await loadSources();
    try { VOICES = await (await get("data/voices.json")).json(); } catch (_) { /* labels fall back to kind names */ }
    try { KIT = await (await get("data/kit.json")).json(); } catch (_) { /* no kit: the Drums pane says so */ }
    const packs = CAT.entries.filter((e) => takePlans(e).length);
    $("entry").replaceChildren(...packs.map((e) => new Option(e.title, e.id)), new Option("Open your data…", "do.open"), new Option("Import a table…", "do.import"));
    for (const k of await keptPacks()) entryOption(k.id, `${k.title} (in this browser)`);
    const q = new URLSearchParams(location.search);
    // With no pack asked for, open the first one that needs no netCDF read, so terrio stays unloaded.
    const light = (e) => ![e.source, ...(e.also || [])].some((x) => x?.format === "netcdf");
    const entry = packs.find((e) => e.id === q.get("pack")) || packs.find(light) || packs[0];
    $("entry").value = entry.id;
    await openEntry(entry);
    showDock(DOCK.sec); setDockWide(!!DOCK.wide);
    if (["map", "sources", "composer"].includes(location.hash.slice(1))) showTab(location.hash.slice(1));
    T("ready_total", t0);
    requestAnimationFrame(frame);
  } catch (e) {
    diag.errors.push(`${e}\n${e?.stack || ""}`);
    $("play").textContent = "Failed to load";
    toast(`Failed to load: ${e.message}`, 60000);
    throw e;
  }
}
boot();
