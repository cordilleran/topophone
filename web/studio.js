// The studio: a take's layers, tracks and harmony edited
// while it plays. Every edit is a take op (by person) with undo; the take rebuilds in the
// engine and the player swaps it in without stopping. Everything about a data set comes
// from the catalogue or the engine: this file names no piece, source, variable or plan.
// This is the entry point the page loads: wiring, values hidden, the guide and the test hooks.
// The other sections are modules beside it (studio_*.js); the shared state is S in studio_state.js.
import { loadTerrio, projects } from "./geo.js";
import initSg, { version as sgVersion, WasmSession } from "./pkg/sg_web.js";
import { assetsFor, checkRender, renderHeard, renderOffline, scoreKinds, wavFile } from "./engine_b.js";
import { get, stage } from "./sources.js";
import "./guide.js";
import { tellHidden } from "./link.js";
import { PHONE } from "./phone_query.js";
import { awake, listen, listening, stale } from "./background.js";
import { forget } from "./draft.js";
import { isOwn, linksOf, MAX_FILES, ownEntry } from "./own.js";
import { importPane } from "./import.js";
import { keepPack, keptPack, keptPacks, packDoc, readPack } from "./pack.js";
import { job, mountProgress, progress, reading } from "./progress.js";
import { makeRoll } from "./roll.js";
import { el, popoverOpen } from "./studio_ui.js";
import { $, barAt, blind, cmd, COST, diag, layerById, layerColor, LOG, madeWith, MAPST, MODES, NOTE, nowT, PANES, presetOf, PRESETS, renderLog, S, say, T, toast, trackColor, view } from "./studio_state.js";
import { addLayer, applyPreset, DRAFT_PLANS, duplicateLayer, edit, moveTrack, rebuild, removeLayer, saveDraft, setBed, setHarmony, setLayer, SLOTS, takeLabel, undo, redo, outsideEdit } from "./studio_edits.js";
import { DOCK, DSECS, keyOf, renderAll, renderSteps, setDockWide, setSteps, showDock } from "./studio_render.js";
import { showPane } from "./studio_pane.js";
import { chordWordsAt, splitTrackAt } from "./studio_harmony.js";
import "./studio_transform.js";
import "./studio_sound.js";
import { applyLoop, barWords, directionOf, edgeStep, makingOf, queueSpan, renderHud, renderTracks, sceneAt, setBefore, setPlain, madeParts, madeWords, setWindow, snapEnd, snapStart, unitsOf } from "./studio_tracks.js";
import { mapLayers, moveMapLayer, renderMapPanel, setupMap } from "./studio_map.js";
import { ringBench, ringStats } from "./studio_rings.js";
import { loadSources, renderComposer, renderSourcesTab, SRC, stageSource } from "./studio_sources.js";
import { checkPlan, ensureAudio, GUIDE, holdTake, newBlankTake, openDraft, renameTake, TAKE_ACTIONS, openEntry, seek, takePlans, togglePlay, wake } from "./studio_playback.js";
import { deletePack, keepAllowed, NOT_KEPT, OWNS, packTakes, SAVE_ACTION, savePack } from "./studio_keep.js";
import { LEVEL, levelKey, measureLevel, PEAK } from "./studio_level.js";
import { foldState, initFolds } from "./studio_fold.js";
import { recode } from "./studio_recode.js";
// ---- Wiring ------------------------------------------------------------------------------
function showTab(name) {
  for (const n of TABS) {
    const on = n === name;
    $(`tab-${n}`).setAttribute("aria-selected", String(on)); $(`tab-${n}`).tabIndex = on ? 0 : -1;
    $(`panel-${n}`).hidden = !on;
  }
  if (name === "map") { if (!S.MAP) setupMap(); renderMapPanel(); }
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
$("loop").addEventListener("click", () => { S.loopOn = !S.loopOn; applyLoop(true); toast(S.loopOn ? `Looping ${S.SCORE.bars[S.loopA].label} to ${S.SCORE.bars[S.loopB].label}.` : "Loop off."); });
// A loop edge, snapped, kept on its own side of the other. An arrow key moves one step of the
// slider, so a move shorter than a measure goes to the next measure's edge.
function loopEdge(i, side) {
  const was = side < 0 ? S.loopA : S.loopB, edge = side < 0 ? snapStart : snapEnd, n = S.SCORE.bars.length;
  let x = edge(i);
  if (x === was && i !== was) x = edge(Math.max(0, Math.min(n - 1, was + edgeStep(Math.sign(i - was)))));
  if (side < 0) return x < S.loopB ? x : Math.min(was, S.loopB - 1);
  return x > S.loopA ? x : Math.max(was, S.loopA + 1);
}
$("loopa").addEventListener("input", () => ($("loopaout").textContent = barWords(snapStart(Number($("loopa").value)))));
$("loopb").addEventListener("input", () => ($("loopbout").textContent = barWords(snapEnd(Number($("loopb").value)))));
$("loopa").addEventListener("change", () => { S.loopA = loopEdge(Number($("loopa").value), -1); applyLoop(true); });
$("loopb").addEventListener("change", () => { S.loopB = loopEdge(Number($("loopb").value), 1); applyLoop(true); });
$("undo").addEventListener("click", undo);
$("redo").addEventListener("click", redo);
// Explain (E): the step's words in an overlay under the HUD, and the hint lines in the dock.
// Fit tracks: more lanes on one screen; a view setting, not an edit, kept for this browser.
function fitTracks(on) { if (on && document.body.classList.contains("dockwide")) setDockWide(false); document.body.classList.toggle("fit", on); $("fittracks").setAttribute("aria-pressed", String(on)); try { localStorage.setItem("sg.fit", on ? "1" : ""); } catch (_) { /* private mode */ } window.dispatchEvent(new Event("resize")); }
$("fittracks").addEventListener("click", () => fitTracks(!document.body.classList.contains("fit")));
try { if (localStorage.getItem("sg.fit")) fitTracks(true); } catch (_) { /* private mode */ }
$("explain").addEventListener("click", () => { S.explain = !S.explain; $("explain").setAttribute("aria-pressed", String(S.explain)); $("hudwords").hidden = !S.explain; document.body.classList.toggle("explain", S.explain); renderHud(true); if (S.explain) $("hudwords").scrollIntoView({ block: "nearest" }); });
$("tfprev").addEventListener("click", () => { const l = layerById(S.selLayer); if (l) applyPreset(Math.max(0, presetOf(l)) - 1, -1); });
$("tfnext").addEventListener("click", () => { const l = layerById(S.selLayer); if (l) applyPreset(presetOf(l) + 1); });

$("take").addEventListener("change", () => {
  const v = $("take").value;
  if (v === TAKE_ACTIONS.BLANK) return newBlankTake();
  if (v === TAKE_ACTIONS.RENAME) return renameTake();
  return DRAFT_PLANS.has(v) ? openDraft(v) : holdTake(v);
});
$("draftdrop").addEventListener("click", () => { forget(S.ENTRY.id); for (const n of DRAFT_PLANS.keys()) [...$("take").options].find((o) => o.value === n)?.remove(); DRAFT_PLANS.clear(); SLOTS.clear(); $("draftbox").hidden = true; toast("Drafts of this pack deleted. The next edit starts a new one."); });
window.addEventListener("pagehide", saveDraft);
// The pack menu also holds packs kept in this browser and, last, two actions (Open your data,
// Import a table), so a phone, which shows no top-row buttons, can open data too.
// Save pack… is there too while a pack of your own is open (studio_keep.js).
const ACTIONS = { "do.open": () => $("ownfile").click(), "do.import": () => IMP.show(),
  [SAVE_ACTION]: () => (S.ENTRY?.own ? savePack() : toast("Only a pack of your own is saved: a starter pack is in the page already.")) };
function entryOption(id, title) {
  if ([...$("entry").options].some((o) => o.value === id)) return;
  const first = [...$("entry").options].find((o) => o.value in ACTIONS);
  $("entry").insertBefore(new Option(title, id), first || null);
}
$("entry").addEventListener("change", async () => {
  const v = $("entry").value;
  if (v in ACTIONS) { $("entry").value = S.ENTRY?.id ?? ""; ACTIONS[v](); return; }
  try {
    if (!OWNS.has(v) && !S.CAT.entries.some((e) => e.id === v)) { // kept in this browser, read on first use
      const doc = await keptPack(v);
      if (!doc) throw new Error("this pack is no longer kept in this browser");
      await openOwnFiles([{ name: `${doc.title}.sgpack.json`, text: JSON.stringify(doc) }], { kept: true });
      return;
    }
    await openEntry(OWNS.get(v) || S.CAT.entries.find((e) => e.id === v));
  } catch (e) { if (S.ENTRY) $("entry").value = S.ENTRY.id; toast(`Could not open: ${e.message}`, 8000); }
});
// Your own data: one or more source files from this machine. Read here, sent nowhere.
const OWN_MAX_BYTES = 80e6;
$("owndata").addEventListener("click", () => $("ownfile").click());
// Import a table: the pane asks, the engine converts, Open your data's path opens.
const IMP = importPane({ run: cmd, blind: () => blind(), toast: (t) => toast(t), ctx: () => (S.IMPCTX ??= new AudioContext()), open: (files) => openOwnFiles(files),
  imported: (files) => { if (S.ENTRY) S.ENTRY.imported = files; renderSteps(); } });
$("importbtn").addEventListener("click", () => IMP.show());
$("ownfile").addEventListener("change", () => { const fs = [...$("ownfile").files]; $("ownfile").value = ""; return openOwnFiles(fs); });
// Files are File objects, or {name, text} (the test hook). True when the pack opened.
// how.max: the limit per source file (the test hook sets a small one; the page's is OWN_MAX_BYTES).
async function openOwnFiles(fs, how = {}) {
  if (!fs.length) return false;
  const max = how.max ?? OWN_MAX_BYTES, mb = (n) => `${(n / 1e6).toFixed(n < 1e6 ? 3 : 0)} MB`;
  try {
    // A pack holds up to MAX_FILES sources, each held to the limit; a file larger than all of them is
    // neither, and is refused before it is read.
    const size = (f) => f.size ?? f.text.length, huge = fs.find((f) => size(f) > max * MAX_FILES);
    if (huge) throw new Error(`${huge.name} is ${mb(size(huge))}; a source file is at most ${mb(max)}, and a pack holds at most ${MAX_FILES} of them`);
    const texts = await Promise.all(fs.map(async (f) => ({ name: f.name, text: typeof f.text === "string" ? f.text : await f.text(), answers: f.answers, table: f.table })));
    // A pack is known by its parsed schema, wherever the key falls in the file (it was looked for
    // in the first 400 characters only). A file that is not JSON is refused by ownEntry, in words.
    const parsed = texts.map((f) => { try { return JSON.parse(f.text); } catch (_) { return null; } });
    const packAt = parsed.findIndex((j) => typeof j?.schema === "string" && j.schema.startsWith("sg-pack/"));
    if (packAt >= 0 && texts.length > 1) throw new Error(`${texts[packAt].name} is a pack: open it on its own`);
    const pack = packAt >= 0 ? readPack(parsed[packAt], texts[packAt].name) : null;
    // The limit is per source file, as for a single file: in a pack, each of its sources.
    const files = pack ? pack.files : texts.map((f, k) => ({ ...f, json: parsed[k] }));
    const big = files.find((f) => size(f) > max);
    if (big) throw new Error(pack ? `${texts[packAt].name}: source ${files.indexOf(big) + 1} (${big.name}) is ${mb(size(big))}; a source file is at most ${mb(max)}` : `${big.name} is ${mb(size(big))}; a source file is at most ${mb(max)}`);
    const entry = ownEntry(files);
    entry.imports = pack ? pack.imports : texts.map((f) => f.answers).filter(Boolean);
    // The table each import answered, by its source's id (0.4.5 R2), so the pack keeps it.
    entry.tables = pack ? pack.tables : texts.flatMap((f, k) => (f.table ? [{ id: entry.reads[k].descriptor.id, name: String(f.table.name).slice(0, 120), text: f.table.text }] : []));
    const bigT = entry.tables.find((t) => t.text.length > max);
    if (bigT) throw new Error(`${bigT.name} is ${mb(bigT.text.length)}; a table is at most ${mb(max)}`);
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
  } catch (e) { if (S.ENTRY) $("entry").value = S.ENTRY.id; toast(`Not opened: ${e.message}`, 10000); return false; }
}
// Ctrl+Z undoes, Ctrl+Shift+Z (or Ctrl+Y) redoes, except while typing in a box (its own undo).
document.addEventListener("keydown", (e) => {
  if (!(e.ctrlKey || e.metaKey) || e.altKey || e.defaultPrevented || $("import").open || popoverOpen()) return;
  const k = e.key.toLowerCase(); if (k !== "z" && k !== "y") return;
  const t = e.target instanceof Element ? e.target : document.body;
  if (t.closest("textarea, input:not([type=checkbox]):not([type=radio]):not([type=range]), [contenteditable]")) return;
  e.preventDefault(); if (k === "y" || e.shiftKey) redo(); else undo();
});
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
    else if ((e.key === "ArrowUp" || e.key === "ArrowDown") && S.selTrack && !$("panel-studio").hidden) { e.preventDefault(); moveTrack(S.selTrack, up); }
    return;
  }
  if ((e.key === " " || e.key === "Enter") && control) return;
  if (/^[lghedfbsopLGHEDFBSOP123456]$/.test(e.key)) S.focusKey = null;
  if (popoverOpen()) return;
  if (e.key === " ") { e.preventDefault(); togglePlay().catch((x) => toast(x.message)); }
  else if (e.key === "l" || e.key === "L") $("loop").click();
  else if (e.key === "e" || e.key === "E") $("explain").click();
  else if (e.key === "d" || e.key === "D") $("dockwide").click();
  else if (e.key === "f" || e.key === "F") $("fittracks").click();
  else if (e.key === "b" || e.key === "B") setBefore(!S.BEFORE);
  else if (e.key === "o" || e.key === "O") setPlain(!S.PLAIN);
  else if ((e.key === "s" || e.key === "S") && S.selTrack && !$("panel-studio").hidden) splitTrackAt(barAt(nowT()));
  else if (/^[123]$/.test(e.key)) showDock(DSECS[Number(e.key) - 1]);
  else if (/^[456]$/.test(e.key)) showPane(PANES[Number(e.key) - 4]);
  else if (e.key === "p" || e.key === "P") togglePlay().catch((x) => toast(x.message));
  else if ((e.key === "g" || e.key === "G") && GUIDE.has) $("guidebtn").click();
  else if (e.key === "h" || e.key === "H") $("hide").click();
  else if (e.key === "?") toggleKeys();
  else if ((e.key === "ArrowLeft" || e.key === "ArrowRight") && S.SCORE && !arrowsOwned) {
    // Seek a bar (Shift: ten bars) by keyboard; the lanes take a click.
    e.preventDefault();
    const i = Math.max(0, Math.min(S.SCORE.bars.length - 1, barAt(nowT()) + (e.key === "ArrowRight" ? 1 : -1) * (e.shiftKey ? 10 : 1)));
    seek(S.SCORE.bars[i].t); say(S.SCORE.bars[i].label);
  }
});

// The keys, listed in the page, so they can be found without the docs. The same
// list as docs/user/getting-started.md; the handler above is the truth, and test_own checks both.
const KEYS = [
  ["Space or P", "play and pause"], ["L", "loop"], ["Left, Right", "one bar back or on (Shift: ten bars)"],
  ["1, 2, 3", "the dock: Transform, Sound, Harmony"], ["4, 5, 6", "the bottom pane: EDA, Drums, Drones"],
  ["G", "the Guide"], ["O", "Data only: the take without its made parts, on and off"], ["H", "values hidden, on and off"], ["E", "Explain: what you hear at this step"],
  ["B", "Before: hear the take as it was loaded"], ["S", "split the selected track at the playhead"], ["F", "fit the tracks: slim lanes, more on one screen"], ["Ctrl+Z, Ctrl+Shift+Z", "undo, redo"],
  ["Alt+Up, Alt+Down", "move the selected track (or map layer)"], ["D", "the console: the dock across the page (D or Escape returns)"], ["?", "this list"], ["Escape", "close this list, the log, a popover or the console"],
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
$("vol").value = String(S.VOL);
const volText = () => `${Math.round(S.VOL * 100)}%`;
$("vol").setAttribute("aria-valuetext", volText()); $("vol").setAttribute("aria-label", "Master volume");
$("vol").addEventListener("input", () => { S.VOL = Number($("vol").value); S.GRAPH?.setVolume(S.VOL); $("vol").setAttribute("aria-valuetext", volText()); });
$("vol").addEventListener("change", () => { try { localStorage.setItem("sg.studio.vol", String(S.VOL)); } catch (_) { /* private mode */ } toast(`Master volume ${volText()}.`); });

// ---- Values hidden (disclosure "blind"): the engine refuses every value read; lines, numbers and fields go
$("hide").addEventListener("change", () => {
  tellHidden(blind, say);
  cmd("session.disclosure", { mode: blind() ? "blind" : "open" });
  rebuild(); renderAll();
  say(blind() ? "Numbers hidden. Work by ear." : "Numbers shown.");
});

// ---- Guide (the pack's tutorial) and the take as a file ------------------------------------
$("guidebtn").addEventListener("click", () => { if (GUIDE.open) GUIDE.close(true); else { showTab("studio"); GUIDE.show(); } });
$("guide").addEventListener("keydown", (e) => { if (e.key === "Escape") { e.stopPropagation(); GUIDE.close(true); } });
// A saved take's file name says what it is: the day, the pack, the sounding tracks, the key, the
// pace, and the measure and chords when there are any. Structure only, so it is safe with values hidden.
function takeFileName(now = new Date()) {
  const h = S.DOC.harmony, mode = MODES.find((m) => JSON.stringify(m[1]) === JSON.stringify(h.scale)), p2 = (x) => String(x).padStart(2, "0");
  const solo = S.DOC.tracks.some((t) => t.strip?.solo), n = S.DOC.tracks.filter((t) => !t.strip?.mute && (!solo || t.strip?.solo)).length;
  const ms = S.DOC.clock.measure_steps ?? 1, ch = new Set((h.progression || []).map((c) => `${c.root_offset}/${c.scale ?? ""}`)).size;
  return [`${p2(now.getFullYear() % 100)}${p2(now.getMonth() + 1)}${p2(now.getDate())}`, S.ENTRY.id, `${n}-track${n === 1 ? "" : "s"}`,
    `${NOTE[h.root_midi % 12].replace("♭", "-flat").replace("♯", "-sharp")}-${mode ? mode[0] : "own-mode"}`, `${S.DOC.clock.step_seconds}s-steps`,
    ...(ms > 1 ? [`${ms}-step-measures`] : []), ...(ch > 1 ? [`${ch}-chords`] : [])].join("-").toLowerCase().replace(/[^a-z0-9.]+/g, "-");
}
$("exporttake").addEventListener("click", () => {
  // A take of your own data names its sources by values and meaning: opened on other
  // data it is refused in words. A starter pack's take travels as before.
  const sources = S.ENTRY?.own ? cmd("take.sources", { name: S.TAKE }).sources : undefined;
  const blob = new Blob([JSON.stringify({ ...cmd("plan.get", { name: S.TAKE }), made_with: madeWith(), ...(sources ? { sources } : {}) }, null, 1)], { type: "application/json" });
  const a = el("a", { href: URL.createObjectURL(blob), download: `${takeFileName()}.json` });
  document.body.append(a); a.click(); a.remove(); setTimeout(() => URL.revokeObjectURL(a.href), 1000);
  toast(`Saved ${a.download}.`);
});
// The take as heard, as a WAV file: the level the page plays it at with the volume at 100%. One at a
// time; the button stops it while it runs.
// Without a rate: the page's own, so no sample is decoded again, where that is a usual one.
// The made parts in words, for the WAV's comment and the roll: what is not data.
const madeLine = () => { const m = madeParts(); return m.length ? `Made parts (not data): ${m.map(madeWords).join("; ")}.` : ""; };
async function wavBytes(stop, sr = 0) {
  await ensureAudio();
  sr ||= S.CTX.sampleRate <= 48000 ? S.CTX.sampleRate : 44100;
  for (let i = 0; i < 20 && LEVEL.take !== levelKey(); i++) { if (stop()) return null; await measureLevel(); }
  const score = S.SCORE, name = takeFileName(), makeup = LEVEL.makeup, up = job("Making the WAV");
  try {
    const A = await assetsFor(new OfflineAudioContext(2, 1, sr), S.ASSETS);
    await A.ensure?.(scoreKinds(score));
    const ch = await renderHeard(score, A, S.RENDER, sr, makeup, up, stop);
    const read = ch && `Sources: ${(await sourceLinks()).sources.flatMap((x) => (x.parts.length ? x.parts.map((p) => `${p.name} (${p.licence})`) : [x.id])).join("; ")}.`;
    return ch && { name, seconds: ch[0].length / sr, bytes: wavFile(ch, sr, { INAM: name, ISFT: madeWith(), ICMT: [S.ENTRY.credits, read, madeLine()].filter(Boolean).join(" ") }) };
  } finally { up.end(); }
}
$("exportwav").addEventListener("click", async () => {
  const b = $("exportwav");
  if (S.WAV) { if (S.WAV.listen) toast("Listen is making the sound: save it after that."); else S.WAV.off = true; return; }
  if (!S.ENTRY || !S.SCORE) { toast("The pack is still opening."); return; }
  const me = (S.WAV = { off: false }), gen = S.entryGen;
  b.textContent = "Stop making the WAV";
  try {
    const w = await wavBytes(() => me.off || gen !== S.entryGen, 48000);
    if (!w) toast("No WAV: stopped.");
    else {
      const a = el("a", { href: URL.createObjectURL(new Blob([w.bytes], { type: "audio/wav" })), download: `${w.name}.wav` });
      document.body.append(a); a.click(); a.remove(); setTimeout(() => URL.revokeObjectURL(a.href), 10000);
      toast(`Saved ${a.download} (${Math.floor(w.seconds / 60)} min ${Math.round(w.seconds % 60)} s, ${(w.bytes.length / 1e6).toFixed(0)} MB).`);
    }
  } catch (e) { toast(`No WAV: ${e.message}`, 8000); }
  S.WAV = null; b.textContent = "Save sound (WAV)";
});
// Listen: the take as a sound file, played with the screen off. A press while it is made stops it.
$("listen").addEventListener("click", async () => {
  const b = $("listen");
  if (S.WAV) { if (S.WAV.listen) S.WAV.off = true; else toast("The WAV is being made: Listen after it."); return; }
  if (!S.ENTRY || !S.SCORE) { toast("The pack is still opening."); return; }
  const me = (S.WAV = { off: false, listen: true }), gen = S.entryGen, take = S.TAKE, was = JSON.stringify(S.DOC), meta = { title: takeLabel(), artist: S.ENTRY.title };
  b.setAttribute("aria-pressed", "true"); toast("Making the sound: keep the screen on until it plays. Press again to stop.", 8000);
  try {
    if (S.PLAYER?.playing) await togglePlay(); // the render needs the whole phone, and one sound at a time
    const w = await wavBytes(() => me.off || gen !== S.entryGen);
    if (!w) toast("Stopped: nothing to listen to.");
    else {
      const on = await listen(w, meta, () => { if (S.PLAYER?.playing) togglePlay(); });
      if (take !== S.TAKE || was !== JSON.stringify(S.DOC)) stale(true);
      toast(on ? "Playing. The screen can go off." : "Ready: press Play in the Listen bar.", 8000);
    }
  } catch (e) { toast(`Nothing to listen to: ${e.message}`, 8000); }
  S.WAV = null; b.setAttribute("aria-pressed", "false");
});
// What the take reads, as data/source_links.json lists it: name, licence and address of each.
// An opened source (id "own.") says its own credit and licence, from its file only: it is never
// looked up in the starter packs' list, whatever it is called (guard).
async function sourceLinks() {
  const known = await (await get("data/source_links.json")).json();
  return { code: known.code, sources: [...new Set(S.DOC.shapers.map((s) => s.source))].map((id) => (isOwn(id) ? linksOf(S.PACK.filter((r) => r.descriptor.id === id))[0] || { id, parts: [] } : { id, parts: Object.hasOwn(known.sources, id) ? known.sources[id] : [] })) };
}
// The roll charts every track's field in its own units, on the bars' time axis. A field two tracks share is charted once.
function rollSeries() {
  const out = [], seen = new Set(), byLabel = new Map(S.SCORE.bars.map((b, i) => [b.label, i]));
  for (const tr of S.DOC.tracks || []) {
    const l = (S.DOC.layers || []).find((x) => x.id === tr.layer), f = l?.of;
    if (!f || seen.has(f)) continue;
    seen.add(f);
    let v; try { v = cmd("take.fields", { take: S.TAKE, field: f }); } catch (_) { continue; }
    const at = v.labels.map((x) => byLabel.get(x));
    const rows = v.rows.map((r) => { const vals = new Array(S.SCORE.bars.length).fill(null); r.values.forEach((x, i) => { if (at[i] != null) vals[at[i]] = x ?? null; }); return { name: S.SCORE.voices[r.voice]?.name ?? "", values: vals }; });
    out.push({ name: f, track: tr.name || tr.id, units: unitsOf(f), rows });
  }
  return out;
}
async function rollHtml() {
  if (blind()) throw new Error("a roll shows the values; show them first");
  await ensureAudio();
  for (let i = 0; i < 20 && LEVEL.take !== levelKey(); i++) await measureLevel();
  const words = S.SCORE.bars.map((_, i) => cmd("score.describe", { plan: S.TAKE, bar: i }).words);
  const legend = cmd("score.describe", { plan: S.TAKE, bar: 0 }).legend_lines || [];
  const label = takeLabel(), links = await sourceLinks();
  return makeRoll({ score: S.SCORE, words, legend, render: S.RENDER, take: cmd("plan.get", { name: S.TAKE }),
    meta: { series: rollSeries(), makeup: LEVEL.makeup, title: S.ENTRY.title, lede: S.ENTRY.lede || "", version: label, credits: S.ENTRY.credits || "", ...links, made: `Made ${new Date().toISOString().slice(0, 10)} with ${madeWith()} from take ${S.TAKE}, revision ${cmd("take.log", { take: S.TAKE }).rev}.${madeLine() ? ` ${madeLine()}` : ""}` } });
}
$("exportroll").addEventListener("click", async () => {
  $("exportroll").disabled = true; toast("Making the roll…");
  try {
    const html = await rollHtml();
    const a = el("a", { href: URL.createObjectURL(new Blob([html], { type: "text/html" })), download: `${S.ENTRY.id}-${S.TAKE}-roll.html` });
    document.body.append(a); a.click(); a.remove(); setTimeout(() => URL.revokeObjectURL(a.href), 2000);
    toast(`Roll saved (${(html.length / 1e6).toFixed(1)} MB): it plays from disk in any browser.`);
  } catch (e) { toast(`No roll: ${e.message}`, 8000); }
  $("exportroll").disabled = false;
});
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

PHONE.addEventListener("change", () => { if (S.DOC && S.SCORE) { renderTracks(); renderHud(true); } });
// Keep the screen on while playing: offered where the browser allows it.
$("awakebox").hidden = !awake.can(); $("awake").checked = awake.on;
$("awake").addEventListener("change", () => awake.set($("awake").checked));

// ---- Test hooks (headless) ---------------------------------------------------------------
window.__studio = {
  measure: () => S.MEASURE,
  listening,
  pageTake: () => JSON.stringify(S.DOC),
  ready: false, diag,
  state: () => ({ entry: S.ENTRY?.id, take: S.TAKE, rev: cmd("take.log", { take: S.TAKE }).rev, playing: !!S.PLAYER?.playing, now: nowT(), starts: S.starts, loop: S.loopOn ? [S.loopA, S.loopB] : null,
    layers: (S.DOC.layers || []).map((l) => ({ id: l.id, loaded: l.loaded, preset: presetOf(l) >= 0 ? PRESETS[presetOf(l)].name : null })),
    tracks: S.SCORE.tracks.map((t) => t.id), notes: S.SCORE.notes.length, sel: { layer: S.selLayer, track: S.selTrack }, harmony: S.DOC.harmony,
    drones: S.DOC.tracks.filter((t) => t.emitter.type === "hold").map((t) => t.emitter.midi), tab: TABS.find((n) => !$(`panel-${n}`).hidden) }),
  select: (id) => { S.selLayer = id; renderAll(); },
  preset: (name) => applyPreset(PRESETS.findIndex((p) => p.name === name)),
  toggle: (id) => { const l = layerById(id); return setLayer(l, "loaded", !l.loaded, "toggle"); },
  duplicate: (id) => duplicateLayer(layerById(id)),
  remove: (id) => removeLayer(layerById(id)),
  track: (id) => S.DOC.tracks.find((t) => t.id === id),
  op: (ops, words) => edit(ops, words || "test edit"),
  // The edit log (0.5 slice 0): an engine call's JSON text as the engine wrote it, for byte
  // comparisons; an entry applied as the live link applies one (an agent's edit or undo); and an
  // edit log file replayed on the open take, all or none, then rebuilt.
  raw: (id, p) => S.SESS.run(id, JSON.stringify(p ?? {})),
  relay: (entry) => outsideEdit(() => JSON.parse(S.SESS.apply_relayed(JSON.stringify(entry)))),
  stage: async (id) => { const src = (await loadSources()).sources.find((x) => x.id === id); if (!src) throw new Error(`no source ${id} in the index`); await stageSource(src); },
  replay: (text) => outsideEdit(() => JSON.parse(S.SESS.replay(text))),
  score: () => S.SCORE,
  // The WAV, and how far its level is from one whole render in any 8 s (dB), and how far a sample lies outside its neighbours there (a start may round to the next sample).
  wav: async (sr = 48000) => {
    const w = await wavBytes(() => false, sr), h = new DataView(w.bytes.buffer), at = h.getUint32(16, true) === 16 && h.getUint8(36) === 76 ? 44 + h.getUint32(40, true) : 36, n = (w.bytes.length - at - 8) / 4;
    // A window is compared when the WAV or the page averages above -60 dBFS: in a near-silent one (a
    // breathing bed at rest), 16-bit rounding alone moves the level by tenths of a dB. One silent side
    // of a sounding window counts as 999 dB off.
    const all = await renderOffline(S.SCORE, S.ASSETS, S.RENDER, sr, LEVEL.makeup), N = [0, 1].map((c) => all.getChannelData(c)); let off = 0, offAt = null, compared = 0, apart = 0, pk = 0; const where = [];
    for (let a = 0; a < Math.floor(S.SCORE.duration * sr); a += 8 * sr) { let p = 0, q = 0, m = 0; for (let i = a; i < Math.min(a + 8 * sr, S.SCORE.duration * sr); i++) for (const c of [0, 1]) { const x = h.getInt16(at + 8 + i * 4 + c * 2, true) / 32767, y = N[c][i]; p += x * x; q += y * y; m++; const u = N[c][i - 1] ?? y, v = N[c][i + 1] ?? y, d = Math.max(0, Math.min(u, y, v) - x, x - Math.max(u, y, v)); if (d > 0.01 && where.length < 40) where.push([i / sr, x, y]); apart = Math.max(apart, d); pk = Math.max(pk, Math.abs(x)); } if (m && Math.max(p, q) / m > 1e-6) { compared++; const d = p > 0 && q > 0 ? Math.abs(10 * Math.log10(p / q)) : 999; if (d > off) { off = d; offAt = [a / sr, 10 * Math.log10(Math.max(p, q) / m)]; } } }
    return { name: w.name, seconds: n / sr, duration: S.SCORE.duration, off, offAt, compared, apart, where, peak: pk, info: new TextDecoder().decode(w.bytes.subarray(0, at)) };
  },
  roll: () => rollHtml(), fileName: (d) => takeFileName(d ? new Date(d) : undefined),
  blind: (on) => { if (blind() !== on) $("hide").click(); return blind(); },
  values: () => ({ hud: [...document.querySelectorAll("#hudrows .v")].map((x) => x.textContent).filter(Boolean).length, sparks: document.querySelectorAll(".spark path[d^='M']").length, lines: document.querySelectorAll(".lane svg path[d^='M']:not(.notemark):not(.dronemark):not(.texmark)").length, eda: document.querySelectorAll("#edaseries path").length, fields: document.querySelectorAll("#catalogue .field").length }),
  bed: (spec) => setBed(spec),
  guide: () => ({ has: GUIDE.has, open: GUIDE.open, step: GUIDE.i, text: $("guide").textContent }),
  plan: () => cmd("plan.get", { name: S.TAKE }),
  importPlan: (plan) => { const name = "opened_test"; cmd("plan.set", { name, plan: { ...plan, kind: "take/1" } }); return holdTake(name).then(() => S.TAKE); },
  add: (field, as) => addLayer(field, as),
  // A track's level (set); `level` below reads the loudness state. Two keys of one name hid this one.
  setLevel: (id, v) => edit([{ op: "replace", path: `/tracks/@${id}/strip/level`, value: v }], "level"),
  harmony: (root, mode) => setHarmony(root, mode == null ? null : MODES.find((m) => m[0] === mode)[1]),
  undo, play: () => togglePlay(), loop: (on) => { if (S.loopOn !== on) $("loop").click(); },
  // The loop queue: queue steps ia to iz (the page says what it did, or why not), and read it back.
  queueLoop: (ia, iz) => queueSpan(ia, iz), loopQueue: () => ({ loop: S.loopOn ? [S.loopA, S.loopB] : null, next: S.loopNext, player: S.PLAYER?.next ? { a: S.PLAYER.next.a, b: S.PLAYER.next.b, skip: S.PLAYER.next.skip } : null, toast: $("toast").textContent }),
  tab: (n) => showTab(n),
  folds: () => foldState(),
  imp: () => IMP,
  ruler: () => [...$("ruler").children].map((c) => c.textContent), ylines: () => document.querySelectorAll(".lane .yline").length,
  rollSeries: () => rollSeries().map((x) => ({ name: x.name, units: x.units, rows: x.rows.length, values: x.rows[0]?.values.filter((v) => v != null).length })),
  heard: () => S.SCORE.notes.map((n) => n.vel * (n.gain ?? 1)),
  scoreEquals: () => JSON.stringify(cmd("score.build", { plan: S.TAKE }).score.notes) === JSON.stringify(S.SCORE.notes),
  mapSites: () => (S.MAP?.sites || []).length,
  rings: () => ringStats(),
  ringBench: (n, pad) => ringBench(n, pad),
  fields: () => S.FIELD_LIST.map((f) => f.name),
  fieldValues: (f) => view(f),
  fieldInfo: () => S.FIELD_LIST,
  selectTrack: (id) => { S.selTrack = id; renderAll(); return $("edastats").textContent; },
  move: (id, d) => moveTrack(id, d),
  order: () => S.DOC.tracks.map((t) => t.id),
  // The cost hooks: time in engine calls (by command), in their JSON and in each section a render
  // drew, since the last reset; `reset` starts again.
  cost: (reset) => { const c = { engine: { ...COST.engine }, parse: COST.parse, render: { ...COST.render } }; if (reset) COST.reset(); return c; },
  // Whether the draw loop has a frame asked for: only while playing, and while the meter falls after.
  drawing: () => !!S.FRAME,
  peak: () => ({ ...PEAK }), level: () => ({ ...LEVEL, now: S.GRAPH?.makeup ?? null }), progress, resetPeak: () => { PEAK.max = 0; },
  volume: (v) => { $("vol").value = String(v); $("vol").dispatchEvent(new Event("input")); return S.VOL; },
  log: () => LOG.map((m) => m.text),
  chordWords: (i) => chordWordsAt(i),
  focused: () => (document.activeElement === document.body ? "body" : keyOf(document.activeElement) || document.activeElement?.tagName),
  dock: (sec, wide) => { if (sec) showDock(sec); if (wide != null) setDockWide(wide); return { sec: DOCK.sec, wide: DOCK.wide, width: $("dock").getBoundingClientRect().width, heading: $("dock-h").textContent }; },
  colors: () => ({ layers: (S.DOC.layers || []).map((l) => [l.id, layerColor(l)]), tracks: S.DOC.tracks.map((t, i) => [t.id, trackColor(t, i)]) }),
  removeLayer: (id) => removeLayer(layerById(id)),
  mapLayers: () => mapLayers(),
  mapMove: (id, d) => { MAPST.sel = id; return moveMapLayer(id, d); },
  seekBar: (i) => seek(S.SCORE.bars[i].t),
  // The transport's events in [a, b) against the notes the player's score starts there: the same when the held score is the one played.
  held: (a, b) => ({ held: JSON.parse(S.SESS.events(a, b)).notes.length, playing: S.PLAYER.score.notes.filter((n) => n.t >= a && n.t < b).length }),
  plain: (on) => { if (on != null) setPlain(on); return { on: S.PLAIN, made: madeParts(), playing: S.PLAYER?.score?.notes.length ?? null, take: S.SCORE?.notes.length ?? null }; },
  before: (on) => { if (on != null) setBefore(on); return { on: S.BEFORE, loaded: S.LOADED?.notes.length ?? null, playing: S.PLAYER?.score?.notes.length ?? null }; },
  // Click a dock control by its group's label and its own caption (as a person would).
  pick: (group, caption) => { const g = [...document.querySelectorAll("#dock [aria-label], #drumspane [aria-label], #dronespane [aria-label]")].find((x) => x.getAttribute("aria-label") === group); const b = g && [...g.querySelectorAll("button")].find((x) => x.querySelector(".cap")?.textContent === caption); if (!b || b.disabled) return false; b.click(); return true; },
  sources: () => loadSources().then((x) => x.sources.map((q) => q.id)),
  openOwn: (files, max) => openOwnFiles(files, max ? { max } : {}),
  packDoc: () => packDoc(S.ENTRY, packTakes(), madeWith()), savePack: () => savePack(), deletePack: () => deletePack(false), kept: () => keptPacks(), keptWords: () => $("keptwords")?.textContent ?? "",
  entryOptions: () => [...$("entry").options].map((o) => [o.value, o.textContent]), exportSources: () => (S.ENTRY?.own ? cmd("take.sources", { name: S.TAKE }).sources : null),
  steps: (by, from, to) => setSteps(by, from, to),
  units: (f) => unitsOf(f), way: (f) => directionOf(f), making: (f, fit = true) => makingOf(f, fit),
  stepsText: () => $("steps").textContent,
  keys: () => KEYS.map((k) => k[0]),
  sourcesTab: () => { showTab("sources"); return { file: $("srcfile").textContent, tree: [...document.querySelectorAll("#srctree [role=treeitem]")].map((b) => b.textContent), card: $("srccard").textContent, weave: $("srcweave").textContent, stations: $("srcstations").textContent }; },
  links: () => sourceLinks(),
  draftKeys: () => Object.keys(localStorage).filter((k) => k.startsWith("sg.studio.draft.")),
  sceneAt: (i) => sceneAt(i)?.name ?? null,
  recode: (id, edits) => recode(id, edits),
  srcSelect: (id, v) => { SRC.sel = id; SRC.v = v ?? null; renderSourcesTab(); },
  srcPick: (k, val) => { SRC[k] = val; renderSourcesTab(); },
  weave: () => [...document.querySelectorAll("#srcweave button")].map((b) => b.textContent),
  weaveClick: (label) => { const b = [...document.querySelectorAll("#srcweave button")].find((x) => x.textContent === label); if (!b || b.disabled) return false; b.click(); return true; },
  voices: () => S.SCORE.voices.map((v) => ({ lon: v.lon, lat: v.lat })),
  shapers: () => S.DOC.shapers.map((x) => ({ id: x.id, kind: x.kind, source: x.source, survey_days: x.survey_days })),
  // Renders the take offline (engine B) and returns its loudness at `hz` (RMS of both channels)
  // and, if asked, the audio as a 16-bit WAV in base64, for listening tests against a reference.
  offline: async (sr = 22050, hz = 8, wav = false) => {
    const buf = await renderOffline(S.SCORE, S.ASSETS, S.RENDER, sr, LEVEL.makeup || 1);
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
    S.CAT = await (await get("data/catalogue.json")).json();
    // terrio (15 MB) loads only for a map CRS geo.js does not project, or a netCDF/Zarr read.
    if (S.CAT.entries.some((e) => !projects(e.map?.crs || "EPSG:3857"))) await reading("Loading the map library", loadTerrio);
    S.RENDER = checkRender(await (await get("data/render.json")).json());
    await loadSources();
    try { S.VOICES = await (await get("data/voices.json")).json(); } catch (_) { /* labels fall back to kind names */ }
    try { S.KIT = await (await get("data/kit.json")).json(); } catch (_) { /* no kit: the Drums pane says so */ }
    const packs = S.CAT.entries.filter((e) => takePlans(e).length);
    $("entry").replaceChildren(...packs.map((e) => new Option(e.title, e.id)), new Option("Open your data…", "do.open"), new Option("Import a table…", "do.import"));
    for (const k of await keptPacks()) entryOption(k.id, `${k.title} (in this browser)`);
    const q = new URLSearchParams(location.search);
    // With no pack asked for, open the first one that needs no netCDF read, so terrio stays unloaded.
    const light = (e) => ![e.source, ...(e.also || [])].some((x) => x?.format === "netcdf");
    const first = packs.find((e) => e.id === q.get("pack")) || packs.find(light) || packs[0];
    // A starter pack whose files do not load (a checkout whose data is not built, or is older than
    // the catalogue) is passed over in words, and the next is tried; with none, the page waits on
    // Open your data, so a person's own files never depend on the starter packs.
    const order = [first, ...packs.filter((e) => e !== first && light(e)), ...packs.filter((e) => e !== first && !light(e))].filter(Boolean);
    const missed = [];
    let entry = null;
    for (const e of order) {
      try { $("entry").value = e.id; await openEntry(e); entry = e; break; } catch (x) { missed.push(e.title); diag.errors.push(`starter pack ${e.id}: ${x?.message ?? x}`); }
    }
    if (missed.length) toast(entry ? `Not opened: ${missed.join(", ")} (its data did not load). Opened ${entry.title}.` : "Not opened: no starter pack's data loaded. Open your data still works.", 10000);
    if (!entry) { $("entry").value = "do.open"; window.__studio.ready = true; }
    showDock(DOCK.sec); setDockWide(!!DOCK.wide);
    initFolds({ dock: DOCK });
    if (["map", "sources", "composer"].includes(location.hash.slice(1))) showTab(location.hash.slice(1));
    T("ready_total", t0);
    wake();
  } catch (e) {
    diag.errors.push(`${e}\n${e?.stack || ""}`);
    $("play").textContent = "Failed to load";
    toast(`Failed to load: ${e.message}`, 60000);
    throw e;
  }
}
boot();
