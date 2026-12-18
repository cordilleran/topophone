// The studio: edits (take ops with undo), drafts, layers and tracks. Split from studio.js.
import { scoreKinds } from "./engine_b.js";
import { stale } from "./background.js";
import { MAX as DRAFTS_MAX, keep } from "./draft.js";
import { $, blind, cmd, diag, freeSlot, layerById, madeWith, MODES, noteName, nowT, PRESETS, S, say, slotOf, T, toast } from "./studio_state.js";
import { renderAll, restoreFocus } from "./studio_render.js";
import { domainFor } from "./studio_sound.js";
import { makePlayer } from "./studio_playback.js";
// ---- Edits -------------------------------------------------------------------------------
// What the lanes and the readouts look up, built once a rebuild: notes by track, a track's first
// note and its hits at a step, and a step by its label.
function index() {
  S.NOTES_OF = new Map(); S.FIRST_NOTE = new Map(); S.HITS_AT = new Map(); S.BAR_AT = new Map((S.SCORE.bars || []).map((b, i) => [b.label, i]));
  const add = (m, k, x) => { const a = m.get(k); if (a) a.push(x); else m.set(k, [x]); };
  for (const n of S.SCORE.notes) { add(S.NOTES_OF, n.track, n); const k = `${n.track}/${n.bar}`; if (!S.FIRST_NOTE.has(k)) S.FIRST_NOTE.set(k, n); }
  for (const h of S.SCORE.hits || []) add(S.HITS_AT, `${h.track}/${h.bar}`, h);
}
export function rebuild() {
  const t = performance.now();
  S.DOC = cmd("plan.get", { name: S.TAKE });
  const built = cmd("score.build", { plan: S.TAKE });
  S.SCORE = built.score;
  S.MEASURE = built.measure ? { steps: built.measure.steps, off: built.measure.first_step % built.measure.steps, g0: Math.floor(built.measure.first_step / built.measure.steps) } : null;
  S.ASSETS?.ensure(scoreKinds(S.SCORE)).catch((e) => diag.errors.push(`samples: ${e.message}`)); // a newly picked sampled voice
  // Empty lists are left out of a score (every layer unloaded, no drone): the page reads them as [].
  for (const k of ["tracks", "notes", "drone", "texture", "voices"]) S.SCORE[k] ||= [];
  index();
  // A play window can shorten the bars: the loop stays inside them.
  const last = Math.max(0, (S.SCORE.bars?.length ?? 1) - 1);
  S.loopA = Math.min(S.loopA, last); S.loopB = Math.min(Math.max(S.loopB, S.loopA), last);
  // The fields (take.fields) are read again only when what makes them changes: the shapers, the
  // clock, the take's derive and layers, its sources, the take or pack, or values hidden. An edit
  // to a track, its sound or the harmony keeps them (each view is a whole-table pass in the engine).
  const key = JSON.stringify([S.entryGen, S.TAKE, blind(), S.DOC.shapers, S.DOC.clock, S.DOC.derive, S.DOC.layers, S.DOC.sources]);
  if (key !== S.VIEWS_KEY) {
    S.VIEWS = new Map(); S.VIEWS_KEY = key;
    try { S.FIELD_LIST = cmd("take.fields", { take: S.TAKE }).fields; } catch (_) { S.FIELD_LIST = []; /* blind mode */ }
  }
  S.DESC = new Map();
  S.MADE = null;
  S.SESS.hold(S.TAKE);
  T("rebuild", t);
  return performance.now() - t;
}
// No level measure here: the take's level is measured on Play and on export (studio_level.js).
function liveSwap(ms) {
  if (!S.PLAYER) return;
  if (S.BEFORE) { S.BEFORE = false; } // an edit ends Before: you hear the change
  if (S.PLAIN) { S.PLAIN = false; } // and Data only
  // A take with no pitched voices has no voiceOf key: read it guarded (it threw before).
  const k0 = S.GRAPH && Object.keys(S.GRAPH.voiceOf)[0];
  if (S.GRAPH && S.SCORE.voices.length !== (k0 ? S.GRAPH.voiceOf[k0].length : 0)) { const was = S.PLAYER.playing, at = nowT(); makePlayer(); if (was) { S.PLAYER.start(at); S.starts++; } return; }
  const t = performance.now();
  S.PLAYER.swap(S.SCORE);
  diag.swaps.push({ build_ms: Math.round(ms), swap_ms: Math.round(performance.now() - t), playing: S.PLAYER.playing });
}
export function edit(ops, words) {
  try {
    const rev = cmd("take.log", { take: S.TAKE }).rev;
    cmd("take.op", { take: S.TAKE, rev, ops });
    const ms = rebuild(); draftSoon(); stale(true);
    liveSwap(ms);
    renderAll();
    toast(S.PLAYER?.playing ? `${words}: rebuilt in ${Math.round(ms)} ms and swapped in; still playing.` : `${words}.`);
    return true;
  } catch (e) {
    diag.errors.push(String(e.message));
    toast(`Not changed: ${e.message}`, 6000);
    renderAll();
    return false;
  }
}
// The draft of this take, written a moment after each edit and when the page is hidden.
export const SLOTS = new Map(); // take name -> its draft, as this page last wrote or opened it
export const DRAFT_PLANS = new Map(); // take name -> a draft not opened yet
export function saveDraft() {
  clearTimeout(S.DRAFT.timer); S.DRAFT.timer = null;
  if (!S.ENTRY || !S.DOC || !window.__studio.ready) return;
  const text = JSON.stringify(S.DOC);
  if (text === S.DRAFT.base) return;
  const k = keep(S.ENTRY.id, { at: Date.now(), label: takeLabel(), made_with: madeWith(), plan: cmd("plan.get", { name: S.TAKE }) }, SLOTS.get(S.TAKE));
  if (!k) return;
  SLOTS.set(S.TAKE, k.slot); $("draftbox").hidden = false; S.DRAFT.base = text;
  if (k.dropped) toast(`${DRAFTS_MAX} drafts of a pack are kept: the oldest was dropped.`, 8000);
}
// The open take's name in words, without the date a draft's menu entry leads with.
export function takeLabel() { const o = [...$("take").options].find((x) => x.value === S.TAKE); return o?.dataset.label || o?.textContent || S.TAKE; }
function draftSoon() { clearTimeout(S.DRAFT.timer); S.DRAFT.timer = setTimeout(saveDraft, 400); }
export function undo() {
  try {
    const rev = cmd("take.log", { take: S.TAKE }).rev;
    cmd("take.undo", { take: S.TAKE, rev });
    const ms = rebuild(); draftSoon(); stale(true); liveSwap(ms); renderAll(); toast("Undone.");
  } catch (e) { toast(`Nothing undone: ${e.message}`); }
}
export const trackField = (tr) => tr.layer || tr.emitter.gate || tr.emitter.field;
export const uniqueId = (raw) => {
  const taken = new Set([...(S.DOC.layers || []).map((l) => l.id), ...S.DOC.tracks.map((t) => t.id), ...S.FIELD_LIST.map((f) => f.name), ...S.DOC.shapers.map((x) => x.id), ...(S.DOC.derive || []).map((d) => d.id)]);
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
export function soundFor(as, id) {
  const dom = domainFor(id), bind = (range) => ({ bind: { field: id, domain: dom, range, flip: false, round: false } });
  return as === "notes"
    ? { kind: Object.keys(S.RENDER.shared.kinds).find((k) => k !== "drone" && k !== "texture"),
        emitter: { type: "series", gate: id, register: { order: "listed", spacing_degrees: 2 }, degree: { bind: { field: id, domain: dom, range: [0, 10], flip: false, round: true } }, velocity: bind([0.25, 0.75]), count: { fixed: 1 }, sub_steps: 1, stagger: 0.25, ring_slots: 1.5, variants: [] } }
    : { kind: "drone", emitter: { type: "hold", field: id, midi: Math.max(24, S.DOC.harmony.root_midi - 12), level: bind([0.05, 0.3]), variants: [] } };
}
export function addLayer(field, as, first = [], voiced = null) {
  const f = voiced == null ? S.FIELD_LIST.find((x) => x.name === field) : { voices: voiced };
  const notes = as ? as === "notes" : f && f.voices != null;
  const id = uniqueId(field);
  const layer = { id, name: field, of: field, steps: [{ op: "fit" }], loaded: true, color: freeSlot() };
  const track = { id: uniqueId(`${id}_t`), name: field, layer: id, ...soundFor(notes ? "notes" : "drone", id), strip: { level: 1, mute: false, solo: false } };
  const ops = [...first, S.DOC.layers?.length ? { op: "add", path: "/layers/-", value: layer } : { op: "add", path: "/layers", value: [layer] }];
  ops.push({ op: "add", path: "/tracks/-", value: track });
  if (edit(ops, `${field} added as a layer and laid down`)) { S.selLayer = id; S.selTrack = track.id; renderAll(); }
}
export function duplicateLayer(l) {
  const id = uniqueId(`${l.id}_copy`);
  const ops = [{ op: "add", path: "/layers/-", value: { ...l, id, name: `${l.name || l.id} (copy)`, loaded: true, color: freeSlot() } }];
  for (const tr of S.DOC.tracks.filter((t) => t.layer === l.id)) {
    const copy = renamed(tr, l.id, id);
    ops.push({ op: "add", path: "/tracks/-", value: { ...copy, id: uniqueId(`${tr.id}_copy`), name: `${tr.name || tr.id} (copy)`, layer: id } });
  }
  if (edit(ops, `${l.name || l.id} duplicated on its own track`)) { S.selLayer = id; renderAll(); }
}
// Removes a layer and the tracks laid from it; undo brings both back. Anything else
// reading the layer's field (another layer, a gate) keeps the take from building, and the engine
// says what, so nothing is removed then.
// Track order is take state: a move is a remove and an add at the new place, one
// edit, so Undo takes it back. Moves step over tracks not on the lay-down (unloaded layers).
export function moveTrack(id, to) {
  const arr = S.DOC.tracks, i = arr.findIndex((t) => t.id === id); if (i < 0) return false;
  const compiled = new Set((S.SCORE.tracks || []).map((t) => t.id));
  const vis = arr.map((t, k) => (compiled.has(t.id) ? k : -1)).filter((k) => k >= 0);
  let target;
  if (typeof to === "number") { const pos = vis.indexOf(i) + to; if (pos < 0 || pos >= vis.length || to === 0) return false; target = vis[pos]; }
  else { target = arr.findIndex((t) => t.id === to.id); if (target < 0 || target === i) return false; if (to.after && target < i) target += 1; if (!to.after && target > i) target -= 1; if (target === i) return false; }
  const tr = arr[i], ops = [{ op: "remove", path: `/tracks/@${id}` }, { op: "add", path: `/tracks/${target}`, value: tr }];
  if (edit(ops, `${tr.name || tr.id} moved ${target < i ? "up" : "down"}`)) {
    const pos = S.DOC.tracks.filter((t) => compiled.has(t.id)).findIndex((t) => t.id === id) + 1;
    say(`${tr.name || tr.id}: track ${pos} of ${vis.length}.`);
    S.focusKey = `Move ${tr.name || tr.id}`; restoreFocus(true);
    return true;
  }
  return false;
}
// The op that takes removed tracks out of every scene's mute list, if a scene names one.
const unscene = (gone) => ((S.DOC.scenes || []).some((c) => (c.mute || []).some((m) => gone.has(m))) ? [{ op: "replace", path: "/scenes", value: S.DOC.scenes.map((c) => ({ ...c, mute: (c.mute || []).filter((m) => !gone.has(m)) })) }] : []);
export function removeLayer(l) {
  // Pin the other layers' colours first, so none shifts when this one goes.
  const pins = (S.DOC.layers || []).filter((x) => x !== l && x.color == null).map((x) => ({ op: "add", path: `/layers/@${x.id}/color`, value: slotOf(x) % 6 }));
  const ops = S.DOC.tracks.filter((t) => t.layer === l.id).map((t) => ({ op: "remove", path: `/tracks/@${t.id}` }));
  const nt = ops.length;
  ops.push({ op: "remove", path: `/layers/@${l.id}` });
  // A map layer lit by a removed track goes unlit.
  const gone = new Set(S.DOC.tracks.filter((t) => t.layer === l.id).map((t) => t.id));
  ops.push(...unscene(gone));
  if (S.DOC.map?.layers?.some((m) => gone.has(m.lit_by))) ops.push({ op: "replace", path: "/map/layers", value: S.DOC.map.layers.map((m) => { if (!gone.has(m.lit_by)) return m; const y = { ...m }; delete y.lit_by; return y; }) });
  ops.unshift(...pins);
  if (edit(ops, `${l.name || l.id} removed, with its ${nt === 1 ? "track" : `${nt} tracks`} (Undo brings it back)`)) { if (S.selLayer === l.id) S.selLayer = null; renderAll(); S.focusKey = null; document.querySelector("#layers input[type=checkbox]")?.focus(); }
}
export const setLayer = (l, key, value, words) => edit([{ op: "replace", path: `/layers/@${l.id}/${key}`, value }], words);
export function applyPreset(k, dir = 1) {
  const l = layerById(S.selLayer); if (!l) return;
  while (PRESETS[(k + PRESETS.length) % PRESETS.length].measure && !S.DOC.clock.measure_steps) k += dir;
  const p = PRESETS[(k + PRESETS.length) % PRESETS.length];
  setLayer(l, "steps", p.steps, `${l.name || l.id}: ${p.name}`);
}
// The drone bed (the Brewer's drone.js): held tracks with no field, on every step, at the root an
// octave down plus the chosen intervals. A bed track is named by its interval: bed_0, bed_7, bed_12.
export const BED = /^bed_(\d{1,2})$/;
export const BEDS = [["", "Off"], ["0", "Root"], ["0,7", "Root + 5th"], ["0,7,12", "+ Octave"]];
const bedMidi = (root, iv) => Math.max(24, root - 12) + iv;
export function setBed(spec) {
  const want = spec ? spec.split(",").map(Number) : [];
  // A new bed keeps the old one's breathing, following and brightness.
  const old = S.DOC.tracks.find((t) => BED.test(t.id))?.emitter, keep = old ? Object.fromEntries(["sway", "follow", "bright"].filter((k) => old[k] != null && old[k] !== false).map((k) => [k, old[k]])) : {};
  const ops = S.DOC.tracks.filter((t) => BED.test(t.id)).map((t) => ({ op: "remove", path: `/tracks/@${t.id}` }));
  ops.push(...unscene(new Set(S.DOC.tracks.filter((t) => BED.test(t.id) && !want.includes(Number(t.id.slice(4)))).map((t) => t.id))));
  for (const iv of want) ops.push({ op: "add", path: "/tracks/-", value: { id: `bed_${iv}`, name: `Drone bed, ${iv === 0 ? "root" : iv === 7 ? "fifth" : "octave"}`, kind: "drone",
    emitter: { type: "hold", midi: bedMidi(S.DOC.harmony.root_midi, iv), level: { fixed: 0.18 / want.length }, variants: [], ...structuredClone(keep) }, strip: { level: 1, mute: false, solo: false }, origin: { pack: null, take: null, by: "studio drone bed" } } });
  if (ops.length) edit(ops, want.length ? `Drone bed: ${BEDS.find((b) => b[0] === spec)?.[1].toLowerCase() ?? spec}` : "Drone bed off");
}
export function setHarmony(root, scale) {
  const ops = [];
  if (root !== S.DOC.harmony.root_midi) {
    ops.push({ op: "replace", path: "/harmony/root_midi", value: root });
    // Each drone moves to the nearest note of the root's pitch class (at most 6 semitones), kept
    // in 24 to 72; its variants move with it (snapping down ratcheted drones low).
    for (const tr of S.DOC.tracks) { const iv = BED.exec(tr.id); if (iv && tr.emitter.type === "hold") ops.push({ op: "replace", path: `/tracks/@${tr.id}/emitter/midi`, value: bedMidi(root, Number(iv[1])) }); }
    if (S.FOLLOW) for (const tr of S.DOC.tracks) if (tr.emitter.type === "hold" && !BED.test(tr.id)) {
      const m = tr.emitter.midi;
      let to = m + ((((root - m) % 12) + 18) % 12) - 6;
      while (to < 24) to += 12;
      while (to > 72) to -= 12;
      if (to === m) continue;
      ops.push({ op: "replace", path: `/tracks/@${tr.id}/emitter/midi`, value: to });
      (tr.emitter.variants || []).forEach((v, j) => { if (typeof v.midi === "number") ops.push({ op: "replace", path: `/tracks/@${tr.id}/emitter/variants/${j}/midi`, value: Math.max(0, Math.min(127, v.midi + to - m)) }); });
    }
  }
  if (scale && JSON.stringify(scale) !== JSON.stringify(S.DOC.harmony.scale)) ops.push({ op: "replace", path: "/harmony/scale", value: scale });
  if (ops.length) edit(ops, `Harmony: ${noteName(root)} ${MODES.find((m) => JSON.stringify(m[1]) === JSON.stringify(scale || S.DOC.harmony.scale))?.[0] ?? "own mode"}`);
}

