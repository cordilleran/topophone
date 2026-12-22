// The studio: playback, opening a pack, the Guide and checking a take from outside. Split from studio.js.
import { WasmSession } from "./pkg/sg_web.js";
import { Graph, loadAssets, Player, scoreKinds } from "./engine_b.js";
import { get, readSource, stage } from "./sources.js";
import { Guide } from "./guide.js";
import { closeListening, keepAwake, pauseListening, stale } from "./background.js";
import { drafts, when } from "./draft.js";
import { job, reading } from "./progress.js";
import { $, barAt, blind, cmd, diag, madeWith, MAPST, nowT, S, say, T, TAKE_SCHEMA, toast } from "./studio_state.js";
import { clearRedo, DRAFT_PLANS, edit, rebuild, saveDraft, SLOTS } from "./studio_edits.js";
import { MORE, renderAll, showDock } from "./studio_render.js";
import { DRUMS, showPane } from "./studio_pane.js";
import { CH, REG } from "./studio_harmony.js";
import { LB } from "./studio_transform.js";
import { loopFromTake } from "./studio_edits.js";
import { applyLoop, loopLanded, placeHeads, renderHud, renderTransport } from "./studio_tracks.js";
import { renderMap } from "./studio_map.js";
import { loadSources, SRC, srcById, stageSource } from "./studio_sources.js";
import { applyLevel, FIRST_MAKEUP, LEVEL, levelSoon, measured, measureLevel, meter, PEAK } from "./studio_level.js";
// ---- Playback ----------------------------------------------------------------------------
export async function ensureAudio() {
  if (S.AUDIO_INIT) return S.AUDIO_INIT;
  S.AUDIO_INIT = (async () => { S.CTX = new AudioContext(); const t = performance.now(); const up = job("Loading sounds"); try { S.ASSETS = await loadAssets(S.CTX, "", up); if (S.SCORE) await S.ASSETS.ensure(scoreKinds(S.SCORE)); } finally { up.end(); } T("samples_decode", t); })()
    .catch((e) => { S.AUDIO_INIT = null; S.ASSETS = null; S.CTX?.close().catch(() => {}); S.CTX = null; throw e; });
  return S.AUDIO_INIT;
}
export function makePlayer() {
  S.PLAYER?.stop(); // its timer too
  S.GRAPH?.dispose();
  S.GRAPH = new Graph(S.CTX, S.ASSETS, S.SCORE.voices.length, S.RENDER);
  S.GRAPH.setVolume(S.VOL, measured() ? LEVEL.makeup : FIRST_MAKEUP);
  S.PLAYER = new Player(S.GRAPH, S.SCORE, S.SESS);
  S.PLAYER.offset = S.idleT;
  S.PLAYER.onEnd = () => { setPlay(false); say("End of the take."); };
  S.PLAYER.onLoop = loopLanded;
  applyLoop();
  if (S.BEFORE || S.PLAIN) S.SESS.hold(S.TAKE); // the player plays the take itself again
  S.BEFORE = false; S.PLAIN = false; renderTransport();
}
function setPlay(on) { $("play").textContent = on ? "Pause" : "Play"; $("play").classList.toggle("on", on); keepAwake(on); if (on) wake(); }
document.addEventListener("visibilitychange", () => { saveDraft(); if (!document.hidden && S.PLAYER?.playing && S.CTX.state !== "running") S.CTX.resume().catch(() => {}); });
export async function togglePlay() {
  if (!S.SCORE) return;
  const gen = S.entryGen;
  // Resume inside the click: a phone may not count the click once the samples have loaded.
  if (S.CTX?.state === "suspended") S.CTX.resume().catch(() => {});
  await ensureAudio();
  const up = job("Loading sounds"); try { await S.ASSETS.ensure(scoreKinds(S.SCORE)); } finally { up.end(); }
  if (S.CTX.state === "suspended") await S.CTX.resume();
  if (gen !== S.entryGen || !window.__studio.ready) return;
  if (!S.PLAYER) makePlayer();
  // Play never waits for the level: a take not measured yet starts quiet and settles when it is.
  if (!S.PLAYER.playing) {
    if (measured()) { applyLevel(); levelSoon(); }
    else { S.GRAPH.setVolume(S.GRAPH.vol, FIRST_MAKEUP); LEVEL.settle = S.TAKE; measureLevel().catch((e) => diag.errors.push(`level: ${e.message}`)); }
  }
  if (S.PLAYER.playing) { S.PLAYER.stop(); S.idleT = S.PLAYER.offset; setPlay(false); renderHud(true); say(`Paused at ${S.SCORE.bars[barAt(S.idleT)].label}.`); }
  else { pauseListening(); S.PLAYER.start(); S.starts++; setPlay(true); }
}
export function seek(t) {
  if (S.PLAYER?.playing) { S.PLAYER.start(t); S.starts++; } else { S.idleT = t; if (S.PLAYER) S.PLAYER.offset = t; }
  renderHud(true); placeHeads(t);
}
// The draw loop runs while the take plays, and after it stops until the meter has fallen to
// nothing (its bar then reads 0.0%). Stopped, nothing on the page moves, so the loop sleeps;
// Play wakes it. A seek or an edit while stopped draws the playhead and the readout itself.
const METER_FLOOR = 2.5e-7; // sqrt(x) * 100 rounds to 0.0 below this
export function wake() { if (!S.FRAME) S.FRAME = requestAnimationFrame(frame); }
export function frame() {
  S.FRAME = 0;
  if (S.SCORE) { const t = nowT(); placeHeads(t); renderHud(false); meter(); if (!$("panel-map").hidden && S.PLAYER?.playing) renderMap(false); }
  if (S.PLAYER?.playing || PEAK.now >= METER_FLOOR) S.FRAME = requestAnimationFrame(frame);
}

// ---- Opening a pack ----------------------------------------------------------------------
export const takePlans = (e) => (e.plans || []).filter((p) => p.kind === "take/1");
export async function openEntry(entry) {
  saveDraft(); // the pack being left
  closeListening();
  const gen = ++S.entryGen;
  clearRedo();
  window.__studio.ready = false;
  const t = performance.now();
  // An opened file's sources are already read (own.js); a starter pack's are read from its files.
  const reads = entry.own ? entry.reads : await reading("Opening the pack", () => Promise.all([readSource(entry.source), ...(entry.also || []).map((s) => readSource(s))]));
  const plans = takePlans(entry);
  const bodies = await Promise.all(plans.map(async (p) => (p.blank ? null : p.url ? (await get(p.url)).json() : p.plan)));
  if (gen !== S.entryGen) return;
  S.PLAYER?.stop(); S.GRAPH?.dispose(); S.GRAPH = null; S.PLAYER = null; setPlay(false); S.idleT = 0;
  S.SESS?.free(); S.SESS = new WasmSession();
  S.ENTRY = entry; S.MAP = null; MAPST.sel = null;
  reads.forEach((r) => stage(S.SESS, r));
  SRC.staged = new Set(reads.map((r) => r.descriptor.id)); SRC.reads = new Map();
  S.PACK = reads; MORE.clear();
  cmd("render.set", { render: S.RENDER });
  cmd("session.disclosure", { mode: blind() ? "blind" : "open" });
  // A blank take (an opened file) comes from the engine, over the sources just staged.
  plans.forEach((p, k) => cmd("plan.set", { name: p.name, plan: { ...(p.blank ? cmd("take.blank", { sources: reads.map((r) => ({ id: r.descriptor.id })) }).take : bodies[k]), kind: p.kind } }));
  T("open", t);
  $("take").replaceChildren(...plans.map((p) => new Option(p.label, p.name)));
  document.title = `${entry.title} · Studio`;
  await holdTake(plans[0].name);
  listDrafts(entry);
  showPane(S.PANE);
  GUIDE.set(entry.tutorial);
  $("guidebtn").hidden = !GUIDE.has;
  if (DRAFT_PLANS.size) await openDraft([...DRAFT_PLANS.keys()][0]);
  if (gen === S.entryGen) window.__studio.ready = true;
}
// Drafts of this pack join the Take menu, and the newest opens.
function listDrafts(entry) {
  DRAFT_PLANS.clear(); SLOTS.clear();
  drafts(entry.id).forEach((d, k) => { const name = `draft_${k + 1}`; const o = new Option(`Draft ${when(d.at)}: ${String(d.label).slice(0, 60)}`, name); o.dataset.label = String(d.label).slice(0, 60); DRAFT_PLANS.set(name, d); $("take").append(o); });
  $("draftbox").hidden = !DRAFT_PLANS.size;
  takeActionsLast(); $("take").value = S.TAKE;
}
export async function openDraft(name) {
  const d = DRAFT_PLANS.get(name), back = S.TAKE, gen = S.entryGen;
  try {
    await openPlan(d.plan, name);
    if (gen !== S.entryGen) return;
    DRAFT_PLANS.delete(name);
    SLOTS.set(name, d.slot); // edits go on from this draft; the others stay as they are
    toast(`Draft from ${when(d.at)} opened. Earlier takes are in the Take menu.`, 8000);
  } catch (e) { if (gen === S.entryGen) { $("take").value = back; toast(`The draft was not opened: ${e.message}`, 8000); } }
}
// The Take menu ends with two actions: a new blank take over every source of the pack, and
// renaming the open take. Values starting "do." are actions, never takes (packTakes skips them).
export const TAKE_ACTIONS = { BLANK: "do.blank", RENAME: "do.rename" };
export const isTakeAction = (v) => String(v).startsWith("do.");
export function takeActionsLast() {
  const sel = $("take");
  for (const v of Object.values(TAKE_ACTIONS)) [...sel.options].find((o) => o.value === v)?.remove();
  sel.append(new Option("New blank take…", TAKE_ACTIONS.BLANK), new Option("Rename this take…", TAKE_ACTIONS.RENAME));
}
// A blank take: no layers, no tracks, every field of every source in the pack, at the open
// take's steps where the engine allows them (else the shortest it allows). It joins the menu
// as a take of the pack and is saved with it.
export async function newBlankTake() {
  const back = S.TAKE, sel = $("take");
  try {
    const ids = (S.PACK || []).map((r) => ({ id: r.descriptor.id }));
    const sh = S.DOC?.shapers?.find((x) => x.bucket?.by);
    let got = null;
    if (sh) try { got = cmd("take.blank", { sources: ids, by: sh.bucket.by, from: sh.from, to: sh.to }); } catch (_) { got = null; }
    got ||= cmd("take.blank", { sources: ids });
    const taken = new Set([...sel.options].map((o) => o.value));
    let k = 1; while (taken.has(`blank_${k}`)) k++;
    const name = `blank_${k}`, label = `Blank take ${k}`;
    cmd("plan.set", { name, plan: { ...got.take, kind: "take/1" } });
    sel.insertBefore(new Option(label, name), [...sel.options].find((o) => isTakeAction(o.value)) || null);
    await holdTake(name);
    const by = got.take.shapers?.[0]?.bucket?.by;
    toast(`${label}: ${ids.length} source${ids.length === 1 ? "" : "s"}${by ? `, ${got.steps} steps by ${by}` : ""}, no tracks yet. Add a field from the field list, or a variable from Sources (+ layer). Rename it from the Take menu.`, 10000);
  } catch (e) { sel.value = back; toast(`No blank take: ${e.message}`, 8000); }
}
// Renames the open take in the menu; the name is the label the pack saves it under.
export function renameTake() {
  const sel = $("take"), o = [...sel.options].find((x) => x.value === S.TAKE);
  sel.value = S.TAKE;
  if (!o) return;
  const was = (o.dataset.label || o.textContent).replace(/^Opened: /, "");
  const got = window.prompt("Name of this take", was);
  if (got == null) return;
  const name = got.replace(/[\u0000-\u001f\u007f]/g, " ").trim().slice(0, 80);
  if (!name || name === was) return;
  o.textContent = name; if (o.dataset.label) o.dataset.label = name;
  saveDraft();
  toast(`Take renamed “${name}”. Save the pack to keep the name.`);
}
export async function holdTake(name) {
  saveDraft(); stale(true);
  const was = S.PLAYER?.playing, at = nowT();
  S.TAKE = name; takeActionsLast(); $("take").value = name;
  S.MAP = null;
  rebuild();
  S.LOADED = structuredClone(S.SCORE); S.BEFORE = false; S.PLAIN = false; S.MADE = null;
  S.DRAFT.base = JSON.stringify(S.DOC);
  // Before: the take as loaded, held under its own name, so the transport's event
  // indices come from the score being played.
  try { cmd("plan.set", { name: `${name}.before`, plan: { ...structuredClone(S.DOC), kind: "take/1" } }); } catch (e) { S.LOADED = null; diag.errors.push(`before: ${e.message}`); }
  const n = S.SCORE.bars.length;
  S.loopA = Math.floor(n * 0.4); S.loopB = Math.min(n - 1, Math.max(S.loopA + 1, Math.floor(n * 0.7))); S.loopOn = false;
  loopFromTake(); // the loop kept in the take, where it was left (D200)
  $("loop").disabled = $("loopa").disabled = $("loopb").disabled = n < 2;
  S.selLayer = null; S.selTrack = null; S.lastBar = -1;
  REG.track = REG.id = null; CH.at = 0; LB.chan = LB.sel = null;
  DRUMS.track = DRUMS.focus = DRUMS.row = DRUMS.from = null;
  if (GUIDE.open) GUIDE.show(GUIDE.i); // its Try-it belongs to one take
  if (S.PLAYER) { makePlayer(); if (was) { S.PLAYER.start(Math.min(at, S.SCORE.duration - 1)); S.starts++; } }
  $("play").disabled = false; if (!S.PLAYER?.playing) setPlay(false);
  renderAll();
  // Measured here only while playing: a take opened while stopped is measured on Play.
  if (S.ASSETS && S.PLAYER?.playing) measureLevel().catch((e) => diag.errors.push(`level: ${e.message}`));
}

// The Guide's places: the dock tab, the pane or the folded card a step points into is opened first.
const DOCK_OF = { sound: "sound", harmony: "harmony", dock: "transform", pace: "transform", articulation: "sound", chords: "harmony" };
function reveal(at, node, step) {
  if (DOCK_OF[at]) showDock(DOCK_OF[at]);
  if (at === "eda") showPane("eda");
  if (at === "panes") showPane(/Drones pane/.test(step.say) ? "drones" : /Drums pane/.test(step.say) ? "drums" : S.PANE);
  const card = node?.closest("[data-fold].folded");
  card?.querySelector(".foldbtn")?.click();
}
export const GUIDE = new Guide({ box: $("guide"), say, take: () => S.TAKE, reveal, apply: (ops, label) => edit(ops, label), label: (n) => [...$("take").options].find((o) => o.value === n)?.textContent,
  opened: (on, user) => { $("guidebtn").setAttribute("aria-expanded", String(on)); if (!on && user) $("guidebtn").focus(); } });
// A take from outside (a file or a draft): checked, then set under `name` in the session.
export async function checkPlan(plan, name) {
  // Checked before anything on the page changes (13): a take document, every kind
  // one this page renders, and a score the engine builds from this pack's sources.
  if (!plan || typeof plan !== "object" || Array.isArray(plan)) throw new Error(`the file is not a take (${TAKE_SCHEMA})`);
  const fmt = /^sg-take\/(\d+)$/.exec(String(plan.schema)), mine = Number(TAKE_SCHEMA.split("/")[1]);
  if (fmt && Number(fmt[1]) > mine) throw new Error(`this take is ${plan.schema}, made by a newer version${plan.made_with ? ` (${String(plan.made_with).slice(0, 40)})` : ""}; this page is ${madeWith()} and reads ${TAKE_SCHEMA}`);
  // An older format is carried forward by the engine (plan.set).
  if (!fmt || Number(fmt[1]) < 1) throw new Error(`the file is not a take (${TAKE_SCHEMA})`);
  const kinds = new Set(Object.keys(S.RENDER.shared.kinds));
  const odd = (plan.tracks || []).filter((t) => t?.emitter?.type !== "drums").flatMap((t) => [t?.kind, ...[t?.emitter?.variants, t?.regions].flatMap((v) => (Array.isArray(v) ? v : [])).map((v) => v?.kind)]).find((k) => k != null && !kinds.has(k));
  if (odd) throw new Error(`no sound ${String(odd).slice(0, 40)} here`);
  // A take that wove in other sources (the Sources tab) reads them from the Sources file.
  await loadSources();
  for (const sh of Array.isArray(plan.shapers) ? plan.shapers : []) { const src = srcById(sh?.source); if (src && !SRC.staged.has(src.id)) await stageSource(src); }
  cmd("plan.set", { name, plan: { ...plan, kind: "take/1" } });
  try { cmd("score.build", { plan: name }); } catch (e) { throw new Error(`it does not build with this pack (${e.message})`); }
}
async function openPlan(plan, name) { await checkPlan(plan, name); await holdTake(name); }
