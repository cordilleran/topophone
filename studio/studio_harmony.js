// The studio: harmony (the dial), regions and the chord lane. Split from studio.js.
import { closePopover, el, fmtAxis, picker, popover, sv } from "./studio_ui.js";
import { $, barAt, layerById, medianRow, MODES, NOTE, noteName, nowT, S, say, toast, view, xStep } from "./studio_state.js";
import { edit, setHarmony, uniqueId } from "./studio_edits.js";
import { DOCK, renderAll, restoreFocus, showDock } from "./studio_render.js";
import { showPane } from "./studio_pane.js";
import { edgeStep, snapEnd, snapStart, unitsOf } from "./studio_tracks.js";
import { ensureAudio, makePlayer } from "./studio_playback.js";
// ---- Harmony: the dial ------------------------------------------------------
// Outer ring: the twelve roots in fifths order (flats on the flat side). Inner ring: the modes,
// bright to dark, then the two open ones. Each ring is one tab stop: Left and Right step round
// it (Shift steps the root a semitone), Enter or Space picks. Below: a two-octave keyboard, the
// root octave, the drone bed with its level and brightness, and whether drones follow.
const FIFTHS = [0, 7, 2, 9, 4, 11, 6, 1, 8, 3, 10, 5];
const PCNAME = NOTE; // one spelling (studio_state.js)
const DIAL_MODES = ["Lydian", "Major", "Major pentatonic", "Mixolydian", "Dorian", "Natural minor", "Minor pentatonic", "Whole tone", "Root and fifth"];
const HFOCUS = { ring: null, k: null };
function rootFor(pc, from) { let m = from - (from % 12) + pc; if (m - from > 6) m -= 12; if (from - m > 6) m += 12; while (m < 36) m += 12; while (m > 71) m -= 12; return m; }
function scaleWords(root, scale) { return scale.map((q) => PCNAME[(root + q) % 12].replace("♯", " sharp").replace("♭", " flat")).join(", "); }
export function renderHarmony() {
  const h = S.DOC.harmony, box = $("harmony"), wide = DOCK.wide, D = wide ? 360 : 280, c = D / 2, rO = c - 4, rM = c * 0.66, rI = c * 0.34;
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
  const holdsH = S.DOC.tracks.filter((t) => t.emitter.type === "hold");
  const dbtn = el("button", { type: "button", textContent: `Drones: ${holdsH.length}${holdsH.length ? ` (${holdsH.map((t) => noteName(t.emitter.midi)).join(", ")})` : ""}`, title: "6 · The drone bed, breathing and following: the Drones pane" });
  dbtn.addEventListener("click", () => { showPane("drones"); setTimeout(() => $("dronespane").querySelector("button, input")?.focus(), 0); });
  const key = [el("h3", { textContent: "Key and scale" }), el("div", { className: "dialwrap" }, svg), el("div", { className: "row" }, hear, el("span", { className: "mono", textContent: `${PCNAME[rootPc]} ${modeName}` })), kb,
    el("p", { className: "small mute", textContent: "Root octave" }), octs, el("div", { className: "row" }, dbtn)];
  // The progression: starters, drones following the chords, or the data's changes.
  const prog = [el("h3", { textContent: "Chord progression" })];
  if (h.loop) prog.push(...loopEditor());
  else {
    prog.push(el("p", { className: "small mute who-chose", textContent: whoChose() }));
    if (locked) {
      const sw = el("button", { type: "button", textContent: "Use my own progression", title: "Swap the data's mode changes for the same progression as blocks you can edit" });
      sw.addEventListener("click", useOwnProgression); prog.push(el("div", { className: "row" }, sw));
    } else {
      const st = progStarters(), cur = JSON.stringify((h.progression || []).map(({ from, root_offset, scale }) => [from, root_offset, scale]));
      prog.push(picker("Progression starters", st.map(([l, p]) => ({ value: l, label: l, hint: p.length ? `${p.length} chords` : "The take's key throughout" })), st.find(([, p]) => JSON.stringify(p.map(({ from, root_offset, scale }) => [from, root_offset, scale])) === cur)?.[0] ?? null,
        (l) => writeProg(st.find((x) => x[0] === l)[1], `progression: ${l}`), { kind: "seg" }));
    }
  }
  // How the chords move (harmony.lead, 0.4.5): by root, or the short way. Only where chords change.
  if (!h.loop) prog.push(el("div", { className: "row" }, loopButton()));
  if (locked || h.loop || h.progression?.length) {
    const near = h.lead === "nearest", LEAD = [["root", "By root", "every note jumps with the chord"], ["nearest", "The short way", "the chord's root moves up or down, whichever is nearer"]];
    prog.push(el("p", { className: "small mute", textContent: "Chords move" }), picker("Chords move", LEAD.map(([v, l, w]) => ({ value: v, label: l, aria: `${l} (${w})`, hint: w[0].toUpperCase() + w.slice(1) })), near ? "nearest" : "root",
      (v) => edit([v === "nearest" ? { op: h.lead ? "replace" : "add", path: "/harmony/lead", value: "nearest" } : { op: "remove", path: "/harmony/lead" }], `chords move ${v === "nearest" ? "the short way" : "by root"}`), { kind: "seg" }));
    if (near) prog.push(el("p", { className: "mute small", textContent: "The bass, the drones that follow the chords, the opening and the ending keep each chord's own root. A region with its own key moves by root." }));
  }
  prog.push(el("p", { className: locked ? "mute small" : "mute small xo", textContent: locked ? "This take changes mode with a field: the root moves, the modes stay the data's." : `Every pitched track follows: ${PCNAME[rootPc]} ${modeName}.` }));
  const kids = [el("div", { className: "card", "data-fold": "key" }, ...key), el("div", { className: "card", "data-fold": "chords" }, ...prog)];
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
    await ensureAudio(); if (!S.GRAPH) makePlayer(); if (S.CTX.state !== "running") await S.CTX.resume();
    const h = S.DOC.harmony, kind = Object.keys(S.GRAPH.voiceOf)[0], ns = [...h.scale, 12].map((q) => h.root_midi + 12 + q), seq = [...ns, ...ns.slice(0, -1).reverse()], t0 = S.CTX.currentTime + 0.05;
    seq.forEach((m, k) => S.GRAPH.note({ t: 0, dur: 0.22, midi: m, vel: 0.4, pan: 0, voice: 0, bar: 0, kind, gain: 0.5 }, t0 + k * 0.2));
  } catch (e) { toast(`Not heard: ${e.message}`); }
}
// ---- Regions --------------------------------------------------------------------
// A track with regions plays only inside them, as clips; each region may mute, set a level, a
// voice and its own key. Made from the loop span or by splitting at the playhead (S).
export const REG = { track: null, id: null };
const regIdx = () => new Map(S.SCORE.bars.map((b, i) => [b.label, i]));
const regionId = (tr) => { const used = new Set((tr.regions || []).map((r) => r.id)); let k = 1; while (used.has(`r${k}`)) k++; return `r${k}`; };
function writeRegions(tr, regs, words) {
  const ix = regIdx(); regs = [...regs].sort((a, b) => (ix.get(a.from) ?? 0) - (ix.get(b.from) ?? 0));
  return edit([{ op: tr.regions ? "replace" : "add", path: `/tracks/@${tr.id}/regions`, value: regs }], `${tr.name || tr.id}: ${words}`);
}
export function regionFromLoop() {
  const tr = S.DOC.tracks.find((t) => t.id === S.selTrack); if (!tr) return;
  const a = Math.min(S.loopA, S.loopB), z = Math.max(S.loopA, S.loopB), ix = regIdx();
  // A region end outside the played steps counts as the edge it lies beyond.
  const nb = S.SCORE.bars.length;
  if ((tr.regions || []).some((r) => { const ra = ix.get(r.from), rz = ix.get(r.to); if (ra == null && rz == null) return false; return !((rz ?? nb - 1) < a || (ra ?? 0) > z); })) { toast("That span overlaps a region on this track."); return; }
  const id = regionId(tr);
  if (writeRegions(tr, [...(tr.regions || []), { id, from: S.SCORE.bars[a].label, to: S.SCORE.bars[z].label }], `region from ${S.SCORE.bars[a].label} to ${S.SCORE.bars[z].label}`)) { REG.track = tr.id; REG.id = id; renderAll(); }
}
export function splitTrackAt(i) {
  const tr = S.DOC.tracks.find((t) => t.id === S.selTrack); if (!tr || i <= 0) return;
  const bars = S.SCORE.bars, ix = regIdx(), regs = [...(tr.regions || [])];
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
  const bits = [r.mute ? "muted" : null, r.level != null && r.level !== 1 ? `level ${fmtAxis(r.level)}` : null, r.kind ? (S.VOICES.voices[r.kind]?.label || r.kind) : null, r.harmony ? `${PCNAME[(S.DOC.harmony.root_midi + r.harmony.root_offset + 120) % 12]} ${MODES.find((m) => JSON.stringify(m[1]) === JSON.stringify(r.harmony.scale))?.[0] ?? "own mode"}` : null].filter(Boolean);
  return `Region ${k + 1} of ${n} on ${tr.name || tr.id}${r.name ? `, ${r.name}` : ""}, ${r.from} to ${r.to}${bits.length ? `, ${bits.join(", ")}` : ""}`;
}
export function regionCards(tr, lane) {
  const regs = tr.regions || []; if (!regs.length) return;
  const ix = regIdx(), n = S.SCORE.bars.length;
  lane.classList.add("hasregions");
  regs.forEach((r, k) => {
    const a = Math.max(0, ix.get(r.from) ?? 0), z = Math.min(n - 1, ix.get(r.to) ?? n - 1);
    const sel = REG.track === tr.id && REG.id === r.id;
    const badges = [r.mute ? "M" : "", r.harmony ? "♯" : "", r.kind ? "V" : "", r.level != null && r.level !== 1 ? "L" : ""].join("");
    const b = el("button", { type: "button", className: `region${sel ? " sel" : ""}${r.mute ? " muted" : ""}` }, el("span", { className: "rname", textContent: `${r.name || r.id}${badges ? ` ${badges}` : ""}` }));
    b.style.left = `${xStep(a) * 100}%`; b.style.width = `${(xStep(z + 1) - xStep(a)) * 100}%`;
    b.setAttribute("aria-label", regionWords(tr, r, k, regs.length)); b.setAttribute("aria-pressed", String(sel));
    b.title = "Shift+arrows move the end, Alt+arrows the start; M mutes; Delete removes";
    b.addEventListener("click", (e) => { e.stopPropagation(); REG.track = tr.id; REG.id = r.id; S.selTrack = tr.id; if (tr.layer) S.selLayer = tr.layer; showDock("sound"); S.focusKey = b.getAttribute("aria-label"); renderAll(); restoreFocus(true); });
    b.addEventListener("keydown", (e) => {
      const regs2 = [...tr.regions], q = regs2.findIndex((x) => x.id === r.id), ra = ix.get(r.from) ?? 0, rz = ix.get(r.to) ?? n - 1;
      const lo = q > 0 ? ix.get(regs2[q - 1].to) + 1 : 0, hi = q + 1 < regs2.length ? ix.get(regs2[q + 1].from) - 1 : n - 1;
      const d = edgeStep(e.key === "ArrowRight" ? 1 : e.key === "ArrowLeft" ? -1 : 0);
      const done = (ok) => { e.preventDefault(); e.stopPropagation(); if (ok) { REG.track = tr.id; REG.id = r.id; } };
      if (d && e.shiftKey) { const to = Math.max(ra, Math.min(hi, snapEnd(Math.max(0, Math.min(n - 1, rz + d))))); done(true); if (to !== rz) writeRegions(tr, regs2.map((x) => (x.id === r.id ? { ...x, to: S.SCORE.bars[to].label } : x)), `region ends ${S.SCORE.bars[to].label}`); }
      else if (d && e.altKey) { const to = Math.max(lo, Math.min(rz, snapStart(Math.max(0, Math.min(n - 1, ra + d))))); done(true); if (to !== ra) writeRegions(tr, regs2.map((x) => (x.id === r.id ? { ...x, from: S.SCORE.bars[to].label } : x)), `region starts ${S.SCORE.bars[to].label}`); }
      else if (e.key === "m" || e.key === "M") { done(true); writeRegions(tr, regs2.map((x) => (x.id === r.id ? { ...x, mute: !x.mute } : x)), r.mute ? "region unmuted" : "region muted"); }
      else if (e.key === "Delete" || e.key === "Backspace") { done(false); REG.id = null; writeRegions(tr, regs2.filter((x) => x.id !== r.id), "region removed"); }
      else return;
      setTimeout(() => { const nb = [...document.querySelectorAll(".region")].find((x) => x.getAttribute("aria-label")?.startsWith(`Region ${q + 1} of`) && x.getAttribute("aria-label").includes(`on ${tr.name || tr.id}`)); nb?.focus(); }, 0);
    });
    lane.append(b);
  });
}
// The region card at the top of Sound when a region is selected: its scope, and Inherit for each.
export function regionEditor(tr) {
  const r = (tr.regions || []).find((x) => x.id === REG.id); if (REG.track !== tr.id || !r) return null;
  const card = el("div", { className: "card full regioncard", "data-fold": "region" }, el("h3", { textContent: `Region ${r.name || r.id}: ${r.from} to ${r.to}` }));
  const put = (patch, words) => writeRegions(tr, tr.regions.map((x) => { if (x.id !== r.id) return x; const y = { ...x, ...patch }; for (const [k, v] of Object.entries(patch)) if (v === undefined) delete y[k]; return y; }), words);
  card.append(picker(`Region ${r.id} sound`, [{ value: false, label: "Plays" }, { value: true, label: "Muted" }], !!r.mute, (m) => put({ mute: m || undefined }, m ? "region muted" : "region plays"), { kind: "seg" }));
  const lv = el("input", { type: "range", min: "0", max: "2", step: "0.05", value: String(r.level ?? 1) }); lv.setAttribute("aria-label", `Region ${r.id} level`);
  const lo = el("output", { className: "mono", textContent: fmtAxis(r.level ?? 1) });
  lv.addEventListener("input", () => (lo.textContent = fmtAxis(Number(lv.value))));
  lv.addEventListener("change", () => put({ level: Number(lv.value) === 1 ? undefined : Number(lv.value) }, `region level ${fmtAxis(Number(lv.value))}`));
  card.append(el("label", { className: "rng" }, el("span", { textContent: "Level" }), lo, lv));
  const em = tr.emitter;
  if (em.type === "series" || em.type === "pattern") {
    const vs = S.VOICES.voices || {}, ks = Object.keys(S.RENDER.shared.kinds).filter((k) => vs[k] && vs[k].family !== "noise" && k !== "drone");
    card.append(el("p", { className: "small mute", textContent: "Instrument in this region" }), picker(`Region ${r.id} instrument`, [{ value: "", label: "Inherit" }, ...ks.map((k) => ({ value: k, label: vs[k].label }))], r.kind ?? "", (k) => put({ kind: k || undefined }, k ? `region instrument ${vs[k].label}` : "region instrument inherited"), { kind: "chips" }));
  }
  // Octave over a span: every note in the region moves by whole octaves; others stay. Notes
  // and patterns only, and not with Carry, which the engine refuses (a carried note crosses the edge).
  if (em.type === "series" || em.type === "pattern") {
    const tied = em.type === "series" && em.tie, why = "A region's octave and Carry do not go together yet: a carried note crosses the region's edge. Choose Strike or Swell first (Sound, Articulation).";
    const octs = [-2, -1, 0, 1, 2].map((o) => ({ value: o, label: o === 0 ? "Same" : `${o > 0 ? "+" : "−"}${Math.abs(o)}`, hint: tied && o !== 0 ? why : o === 0 ? "The track's own octave" : `Every note in the region ${Math.abs(o)} octave${Math.abs(o) === 1 ? "" : "s"} ${o > 0 ? "up" : "down"}`, aria: o === 0 ? "Same octave" : `${Math.abs(o)} octave${Math.abs(o) === 1 ? "" : "s"} ${o > 0 ? "up" : "down"}`, disabled: tied && o !== 0 }));
    card.append(el("p", { className: "small mute", textContent: tied ? "Octave: not with Carry" : "Octave in this region" }), picker(`Region ${r.id} octave`, octs, r.octave ?? 0, (o) => {
      if (tied && o !== 0) { toast(why); return; }
      put({ octave: o === 0 ? undefined : o }, o === 0 ? "region at the track's octave" : `region ${Math.abs(o)} octave${Math.abs(o) === 1 ? "" : "s"} ${o > 0 ? "up" : "down"}`);
    }, { kind: "seg" }));
  }
  if (em.type === "series" || em.type === "pattern" || (em.type === "hold" && em.follow)) {
    const h = S.DOC.harmony, curOff = r.harmony ? (r.harmony.root_offset + 12) % 12 : null, curMode = r.harmony ? MODES.findIndex((m) => JSON.stringify(m[1]) === JSON.stringify(r.harmony.scale)) : -1;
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
// ---- The chord loop (0.5, harmony.loop) ------------------------------------------
// Each range of a step field owns a loop of chords, typed as roman numerals against the key
// (degree numbers on a scale that is not seven tones). The engine walks them; the lane shows
// what it played (built.loop).
const NUMERALS = ["I", "II", "III", "IV", "V", "VI", "VII"];
const STARTS = [[0, 5, 3, 4], [0, 3, 4, 0], [5, 3, 0, 4], [0, 6, 5, 3], [0, 3, 0, 5], [0, 2, 3, 4], [5, 2, 6, 0], [0, 6, 5, 4]];
// On a scale of fewer tones the starts use its own degrees, with no tonic twice in a row.
const STARTS_SHORT = [[0, 3, 1, 4], [0, 2, 3, 0], [3, 1, 0, 4], [0, 4, 3, 2], [0, 2, 0, 3], [1, 2, 3, 4], [3, 2, 4, 0], [0, 4, 2, 3]];
// The guard (7-tone scales): a degree whose fifth is diminished plays the degree a third below.
const guardOf = (d) => { const sc = S.DOC.harmony.scale; return sc.length === 7 && (sc[(d + 4) % 7] - sc[d] + 12) % 12 === 6 ? (d + 5) % 7 : d; };
// A degree's chord against the take's scale: its numeral (lower case minor, ° diminished) and name.
function degreeChord(d) {
  const sc = S.DOC.harmony.scale, L = sc.length, r = S.DOC.harmony.root_midi;
  // Other scales: the degree as a numeral too (typed numerals stay numerals), no quality marked.
  if (L !== 7) return { num: NUMERALS[d % L] || String(d + 1), name: PCNAME[(r + sc[d % L]) % 12] };
  const t = (k) => (sc[(d + k) % 7] - sc[d] + 12) % 12, minor = t(2) === 3, dim = minor && t(4) === 6;
  return { num: `${minor ? NUMERALS[d].toLowerCase() : NUMERALS[d]}${dim ? "°" : ""}`, name: `${PCNAME[(r + sc[d]) % 12]}${dim ? "dim" : minor ? "m" : ""}` };
}
// Typed chords to degrees: numerals (any case, ° or o ignored) or degree numbers from 1.
function parseDegrees(text) {
  const L = S.DOC.harmony.scale.length, toks = text.trim().split(/[\s,–-]+/).filter(Boolean);
  if (!toks.length || toks.length > 8) throw new Error("a loop holds 1 to 8 chords");
  return toks.map((tk) => {
    const w = tk.replace(/[°o]$/i, "").toUpperCase(), i = NUMERALS.indexOf(w), n = /^\d+$/.test(tk) ? Number(tk) - 1 : i;
    if (n < 0 || n >= L) throw new Error(`${tk} is not a chord of this ${L}-tone scale`);
    return n;
  });
}
// Fields a loop can follow: single-value step fields first (bar fields first, since a day field
// changes too often), then multi-site fields that take.derive can reduce across sites (not layers,
// because take.derive runs before take.layers).
function loopFields() {
  const lay = new Set((S.DOC.layers || []).map((l) => l.id));
  const one = (S.FIELD_LIST || []).filter((f) => f.voices == null || f.voices === 1);
  const many = (S.FIELD_LIST || []).filter((f) => f.voices > 1 && !lay.has(f.name));
  const ord = (xs) => [...xs.filter((f) => f.name.endsWith("_bar")), ...xs.filter((f) => !f.name.endsWith("_bar"))];
  return [...ord(one), ...ord(many)];
}
function reduceRow(v, stat = "median") {
  if (stat !== "mean") return medianRow(v);
  return v.labels.map((_, i) => {
    const xs = v.rows.map((r) => r.values[i]).filter((x) => x != null);
    return xs.length ? xs.reduce((a, b) => a + b, 0) / xs.length : null;
  });
}
function usualSpec(field, depth = 0) {
  if (!field || depth > 8) return null;
  const lay = layerById(field);
  if (lay) {
    let spec = usualSpec(lay.of, depth + 1);
    for (const s of lay.steps || []) {
      if (s.op === "usual") spec = { kind: "share", edges: [0.85, 1.15] };
      else if (s.op === "rank") spec = { kind: "rank", edges: [0.25, 0.75] };
      else if (s.op === "fit" || s.op === "diff" || s.op === "crowd") spec = null;
    }
    return spec;
  }
  const der = (S.DOC.derive || []).find((d) => d.id === field);
  if (der) {
    if (der.op === "ratio") return { kind: "share", edges: [0.85, 1.15] };
    if (der.op === "rank") return { kind: "rank", edges: [0.25, 0.75] };
    if (der.op === "reduce") return der.stat === "count" ? null : usualSpec(der.of, depth + 1);
    if (der.op === "smooth" || der.op === "measure" || der.op === "slice") return usualSpec(der.of, depth + 1);
    if (der.op === "affine" && der.mul === 100 && !der.add && usualSpec(der.of, depth + 1)?.kind === "share") return { kind: "pct", edges: [85, 115] };
    return null;
  }
  const u = unitsOf(field).trim().toLowerCase();
  if (/%\s*of\s*usual|percent\s+of\s+usual/.test(u)) return { kind: "pct", edges: [85, 115] };
  if (u === "share of usual" || u === "share") return { kind: "share", edges: [0.85, 1.15] };
  return null;
}
function usualRefusal(field) {
  const lay = layerById(field);
  if (lay && (lay.steps || []).some((s) => s.op === "usual") && (lay.steps || []).some((s) => s.op === "fit"))
    return `splitting by usual needs a share-of-usual or rank field; ${field} is fitted to 0 to 1 after share of usual`;
  const u = unitsOf(field);
  return `splitting by usual needs a share-of-usual field or a rank; ${field}${u ? ` is in ${u}` : " is neither"}`;
}
function quantileEdges(sorted, k) {
  const n = sorted.length, out = [];
  for (let j = 1; j < k; j++) {
    const idx = Math.max(1, Math.min(n - 1, Math.round((j * n) / k))), a = sorted[idx - 1], b = sorted[idx];
    let e = a < b ? (a + b) / 2 : b;
    if (a < b) { const r = Number(e.toPrecision(12)); if (r > a && r <= b) e = r; }
    out.push(e);
  }
  return out;
}
function loopCounts(vals, edges) {
  const c = new Array(edges.length + 1).fill(0);
  for (const x of vals) c[edges.filter((e) => x >= e).length]++;
  return c;
}
function splitKind(lp) {
  if (!lp?.loops?.length) return null;
  const ids = lp.loops.map((l) => l.id);
  if (ids.length === 3 && ids.join() === "below,usual,above") return "usual";
  if (ids.length >= 3 && ids.length <= 5 && ids.every((id, i) => id === `q${i + 1}`)) return String(ids.length);
  if (ids.length >= 2 && ids.every((id) => /^at/.test(id))) return "auto";
  if (ids.length === 2 && ids[0] === "low" && ids[1] === "high") return "auto";
  return null;
}
function whoChose() {
  const h = S.DOC.harmony;
  if (h.loop) {
    const lp = h.loop, k = splitKind(lp);
    const how = k === "usual" ? "by usual" : k === "3" || k === "4" || k === "5" ? "by equal shares"
      : k === "auto" ? (lp.loops.every((l) => /^at/.test(l.id)) ? "by code" : "at the median") : "";
    const detail = how ? `${lp.field}, ${how}` : lp.field;
    return h.changes ? `The data picks the mode and which loop plays (${detail}); the loops' chords are yours.`
      : `The data picks which loop plays (${detail}); the loops' chords are yours.`;
  }
  if (h.changes) return `The data picks the mode (${h.changes.field}); the root is yours.`;
  if (h.progression?.length) return "Every chord here is yours.";
  return "One chord, the key; yours.";
}
function loopFor(field, split = "auto", { prev = null, vals = null, usual = undefined } = {}) {
  let raw = vals;
  if (!raw) {
    try { raw = medianRow(view(field)); } catch (_) { raw = []; }
  }
  const sorted = raw.filter((x) => x != null && Number.isFinite(x)).sort((a, b) => a - b);
  if (!sorted.length) return { error: `${field} has no played values` };
  let edges, ids;
  if (split === "usual") {
    const spec = usual !== undefined ? usual : usualSpec(field);
    if (!spec) return { error: usualRefusal(field) };
    edges = spec.edges.slice();
    ids = ["below", "usual", "above"];
  } else if (split === "3" || split === "4" || split === "5") {
    const k = Number(split);
    if (sorted.length < k) return { error: `${field} has only ${sorted.length} played value${sorted.length === 1 ? "" : "s"}, too few for ${k} equal shares` };
    edges = quantileEdges(sorted, k);
    if (edges.some((e, i) => !Number.isFinite(e) || (i > 0 && e <= edges[i - 1])))
      return { error: `too many equal values in ${field} to split into ${k} equal shares without leaving a loop empty` };
    ids = Array.from({ length: k }, (_, i) => `q${i + 1}`);
  } else {
    const uniq = [...new Set(sorted)];
    if (uniq.length < 2) return { error: `${field} has only one value, so a split leaves a loop empty` };
    const codes = uniq.length <= 8 && uniq.every((x) => Number.isInteger(x));
    if (codes) {
      edges = uniq.slice(1).map((x, k) => (uniq[k] + x) / 2);
      ids = uniq.map((x) => `at${String(x).replace(/[^\w]/g, "_")}`);
    } else {
      edges = quantileEdges(sorted, 2);
      if (loopCounts(sorted, edges).some((c) => c === 0)) { const m = Math.floor(uniq.length / 2); edges = [(uniq[m - 1] + uniq[m]) / 2]; }
      ids = ["low", "high"];
    }
  }
  const counts = loopCounts(sorted, edges), empty = ids.filter((_, i) => counts[i] === 0);
  if (empty.length) return { error: `that split leaves ${empty.length === 1 ? `loop ${empty[0]}` : `loops ${empty.join(", ")}`} empty (no played steps fall there)` };
  const L = S.DOC.harmony.scale.length, starts = L === 7 ? STARTS : STARTS_SHORT, old = prev?.loops || [];
  const loops = ids.map((id, k) => ({
    id,
    degrees: old[k]?.degrees?.length && old[k].degrees.every((d) => d < L) ? old[k].degrees.slice() : starts[k % starts.length].map((d) => d % L),
  }));
  const loop = { field, edges, loops, measures: prev?.measures ?? 2 };
  if (prev?.guard) loop.guard = true;
  return { loop };
}
function deriveOp(d) {
  return Array.isArray(S.DOC.derive) ? { op: "add", path: "/derive/-", value: d } : { op: "add", path: "/derive", value: [d] };
}
function deriveUnusedElsewhere(id) {
  const doc = { ...S.DOC, derive: (S.DOC.derive || []).filter((d) => d.id !== id), harmony: { ...S.DOC.harmony, loop: null } };
  const has = (x) => (Array.isArray(x) ? x.some(has) : x && typeof x === "object" ? Object.values(x).some(has) : x === id);
  return !has(doc);
}
// The take's reduce derive of these, if it has one: a field picked again is not reduced twice.
const reducedBy = (of, stat) => (S.DOC.derive || []).find((d) => d.op === "reduce" && d.of === of && d.stat === stat);
// The op that drops the loop's reduce derive as the loop leaves it for `next`, if nothing else reads it.
// Only a median or a mean, which this card adds; any other statistic is the take's own and stays.
function dropReduce(next) {
  const d = (S.DOC.derive || []).find((x) => x.op === "reduce" && (x.stat === "median" || x.stat === "mean") && x.id === S.DOC.harmony.loop?.field);
  return d && d.id !== next && deriveUnusedElsewhere(d.id) ? [{ op: "remove", path: `/derive/@${d.id}` }] : [];
}
function applyLoopField(f, split = "auto", prev = null, stat = "median") {
  const h = S.DOC.harmony, baseOps = !prev && h.progression ? [{ op: "remove", path: "/harmony/progression" }] : [];
  if (f.voices > 1) {
    const red = reducedBy(f.name, stat), id = red?.id ?? uniqueId(`${f.name}_${stat}`);
    let vals = [];
    try { vals = reduceRow(view(f.name), stat); } catch (_) { /* no view */ }
    const res = loopFor(id, split, { prev, vals, usual: usualSpec(f.name) });
    if (res.error) { toast(`Not changed: ${res.error}.`, 6000); return false; }
    return edit([...baseOps, ...(red ? [] : [deriveOp({ op: "reduce", id, of: f.name, stat })]), { op: prev ? "replace" : "add", path: "/harmony/loop", value: res.loop }, ...dropReduce(id)], `chords loop by ${id} (${stat} of ${f.name})`);
  }
  const res = loopFor(f.name, split, { prev });
  if (res.error) { toast(`Not changed: ${res.error}.`, 6000); return false; }
  return edit([...baseOps, { op: prev ? "replace" : "add", path: "/harmony/loop", value: res.loop }, ...dropReduce(f.name)], `chords loop by ${f.name}`);
}
function switchReduceStat(red, stat) {
  const lp = S.DOC.harmony.loop;
  if (!lp || stat === red.stat) return;
  let vals = [];
  try { vals = reduceRow(view(red.of), stat); } catch (_) { /* no view */ }
  const kept = reducedBy(red.of, stat), id = kept?.id ?? uniqueId(`${red.of}_${stat}`), d = { op: "reduce", id, of: red.of, stat };
  const res = loopFor(id, splitKind(lp) || "auto", { prev: lp, vals, usual: usualSpec(red.of) });
  if (res.error) { toast(`Not changed: ${res.error}.`, 6000); return; }
  const dOps = kept ? dropReduce(id) : [deriveUnusedElsewhere(red.id) ? { op: "replace", path: `/derive/@${red.id}`, value: d } : deriveOp(d)];
  edit([...dOps, { op: "replace", path: "/harmony/loop", value: res.loop }], `chords loop by ${id} (${stat} of ${red.of})`);
}
function loopButton() {
  const fs = loopFields(), h = S.DOC.harmony;
  const title = fs.length ? `Each range of a field (${fs[0].name} first) plays its own loop of chords${h.progression?.length ? "; your progression is replaced, and Undo brings it back" : ""}`
      : "This take has no field to follow";
  const b = el("button", { type: "button", textContent: "Loop chords by a field", title, disabled: !fs.length });
  b.addEventListener("click", () => {
    let lastErr = null;
    for (const f of fs) {
      let vals = [];
      try { vals = f.voices > 1 ? reduceRow(view(f.name), "median") : medianRow(view(f.name)); } catch (_) { /* no view */ }
      const probe = loopFor(f.name, "auto", { vals, usual: usualSpec(f.name) });
      if (!probe.error) { applyLoopField(f, "auto", null, "median"); return; }
      lastErr ||= probe.error;
    }
    toast(`Not changed: ${lastErr || "no field can be split into loops"}.`, 6000);
  });
  return b;
}
// The loops that never play, and why. The field is read only where the chord changes, so a loop can
// have played steps in its range and still not sound. The engine says which loops played (S.LOOP).
function silentLoops() {
  const lp = S.DOC.harmony.loop; if (!lp) return "";
  const played = new Set((S.LOOP || []).filter(Boolean).map((x) => x[0]));
  let counts = null; try { counts = loopCounts(medianRow(view(lp.field)).filter((x) => x != null && Number.isFinite(x)), lp.edges); } catch (_) { /* no view */ }
  const none = [], between = [];
  lp.loops.forEach((l, i) => { if (!played.has(i)) (counts?.[i] ? between : none).push(l.id); });
  const list = (ids) => `${ids.length === 1 ? "Loop" : "Loops"} ${ids.join(", ")}`, own = (ids) => (ids.length === 1 ? "its range" : "their ranges"), n = lp.measures * (S.MEASURE?.steps || 1);
  return [none.length ? `${list(none)} ${none.length === 1 ? "is" : "are"} empty: no played step lands in ${own(none)}.` : "",
    between.length ? `${list(between)} ${between.length === 1 ? "does" : "do"} not play: the field is read where the chord changes, every ${n} steps, and never lands in ${own(between)} there. A shorter chord, or fewer loops, may bring ${between.length === 1 ? "it" : "them"} in.` : ""].filter(Boolean).join(" ");
}
function loopEditor() {
  const h = S.DOC.harmony, lp = h.loop, out = [];
  const put = (v, words) => edit(v ? [{ op: "replace", path: "/harmony/loop", value: v }] : [{ op: "remove", path: "/harmony/loop" }, ...dropReduce()], words);
  out.push(el("p", { className: "small mute who-chose", textContent: whoChose() }));
  const fields = loopFields();
  out.push(el("p", { className: "small mute", textContent: "Follows" }), picker("Loop follows", fields.map((f) => ({
    value: f.name,
    label: f.voices > 1 ? `${f.name} (${f.voices} sites)` : f.name,
    hint: f.voices > 1 ? `Several sites (${f.voices}): adds their median per step and loops by it` : `${f.name}: one value per step`,
  })), lp.field, (name) => { const f = fields.find((x) => x.name === name); if (f && !(f.voices > 1 && reducedBy(f.name, "median")?.id === lp.field)) applyLoopField(f, "auto", lp, "median"); }, { kind: "chips" }));
  const red = (S.DOC.derive || []).find((d) => d.id === lp.field && d.op === "reduce" && (d.stat === "median" || d.stat === "mean"));
  if (red) {
    out.push(el("p", { className: "small mute", textContent: `Across sites (${red.of})` }), picker("Across sites", [
      { value: "median", label: "Median", hint: "The middle site at each step" },
      { value: "mean", label: "Mean", hint: "The average across sites at each step" },
    ], red.stat, (stat) => switchReduceStat(red, stat), { kind: "seg" }));
  }
  const uSpec = usualSpec(lp.field), SPLIT = [
    ["auto", "Auto", "Codes for a few whole numbers, else two loops at the median"],
    ["3", "3 shares", "Terciles: three loops that play about as often as each other"],
    ["4", "4 shares", "Quartiles: four loops that play about as often as each other"],
    ["5", "5 shares", "Quintiles: five loops that play about as often as each other"],
    ["usual", "By usual", uSpec ? "Below usual, about usual, and above usual" : usualRefusal(lp.field)],
  ];
  out.push(el("p", { className: "small mute", textContent: "Split" }), picker("Loop split", SPLIT.map(([value, label, hint]) => ({ value, label, hint })), splitKind(lp), (sp) => {
    const res = loopFor(lp.field, sp, { prev: lp });
    if (res.error) { toast(`Not changed: ${res.error}.`, 6000); return; }
    const words = sp === "usual" ? "split by usual" : sp === "auto" ? "automatic split" : `split into ${sp} equal shares`;
    if (put(res.loop, `${lp.field}: ${words}`) && silentLoops()) toast(silentLoops(), 8000);
  }, { kind: "seg" }));
  const silent = silentLoops();
  if (silent) out.push(el("p", { className: "small pairnote loopempty", role: "status", textContent: silent }));
  lp.loops.forEach((l, i) => {
    const u = unitsOf(lp.field), e = (x) => `${fmtAxis(x)}${u && u !== "0 to 1" ? ` ${u}` : ""}`;
    const range = i === 0 ? (lp.edges.length ? `below ${e(lp.edges[0])}` : "any value") : i === lp.loops.length - 1 ? `${e(lp.edges[i - 1])} and over` : `${e(lp.edges[i - 1])} to ${e(lp.edges[i])}`;
    const inp = el("input", { type: "text", id: `loopchords-${i}`, value: l.degrees.map((d) => degreeChord(d).num).join(" "), spellcheck: false, autocomplete: "off" });
    inp.setAttribute("aria-label", `Loop ${l.id} (${range}): chords as numerals`);
    // The echo names the chords that play: with the guard on, a swapped chord shows as "Bdim → G".
    const echo = el("span", { className: "mono small", textContent: l.degrees.map((d) => { const g = lp.guard ? guardOf(d) : d; return g === d ? degreeChord(d).name : `${degreeChord(d).name} → ${degreeChord(g).name}`; }).join(" · ") });
    inp.addEventListener("change", () => {
      let degs; try { degs = parseDegrees(inp.value); } catch (e) { toast(`Not changed: ${e.message}.`); inp.value = l.degrees.map((d) => degreeChord(d).num).join(" "); return; }
      put({ ...lp, loops: lp.loops.map((x, k) => (k === i ? { ...x, degrees: degs } : x)) }, `loop ${l.id}: ${degs.map((d) => degreeChord(d).num).join(" ")}`);
    });
    out.push(el("label", { className: "rng" }, el("span", { textContent: `${l.id}, ${range}` }), inp), echo);
  });
  out.push(el("p", { className: "small mute", textContent: "A chord lasts" }), picker("Loop chord length", [1, 2, 4, 8].map((m) => ({ value: m, label: `${m} measure${m > 1 ? "s" : ""}` })), lp.measures, (m) => put({ ...lp, measures: m }, `loop chords last ${m} measure${m > 1 ? "s" : ""}`), { kind: "seg" }));
  out.push(el("p", { className: "small mute", textContent: "Diminished chords" }), picker("Loop guard", [{ value: false, label: "As written", hint: "Every degree plays as written" }, { value: true, label: "Guarded", disabled: h.scale.length !== 7 && !lp.guard, hint: h.scale.length !== 7 ? "The guard works on seven-tone scales: this scale has no diminished chord" : `A diminished chord plays as the chord a third below, as the song does${(() => { const n = lp.loops.reduce((a, l) => a + l.degrees.filter((d) => guardOf(d) !== d).length, 0); return n ? `: ${n} chord${n === 1 ? "" : "s"} in these loops` : ": none in these loops"; })()}` }], !!lp.guard, (g) => { const v = { ...lp }; if (g) v.guard = true; else delete v.guard; put(v, g ? "loop guards diminished chords" : "loop plays chords as written"); }, { kind: "seg" }));
  const rm = el("button", { type: "button", textContent: "Remove the loop" });
  rm.addEventListener("click", () => put(null, "chord loop removed"));
  out.push(el("div", { className: "row" }, rm));
  return out;
}
// The loop's chords as lane blocks: runs of one loop and degree over the played steps.
function loopBlocks() {
  const lp = S.DOC.harmony.loop, out = [];
  (S.LOOP || []).forEach((x, i) => {
    const last = out[out.length - 1], key = x ? `${x[0]}/${x[1]}` : "key";
    if (last && last.k === key) last.b = i + 1;
    else out.push({ k: key, a: i, b: i + 1, x, loop: true, key: !x, off: x ? S.DOC.harmony.scale[x[1]] || 0 : 0, id: x ? lp.loops[x[0]]?.id : null });
  });
  return out.length ? out : [{ key: true, a: 0, b: S.SCORE.bars.length, off: 0, loop: true }];
}

// ---- Chord lane ---------------------------------------------------------------
// Blocks run from their step to the next block's; with no progression the lane is one block,
// the take's key. Every pitched track follows the lane; a drone follows when `follow` is on.
const ROMAN = ["I", "♭II", "II", "♭III", "III", "IV", "♯IV", "V", "♭VI", "VI", "♭VII", "VII"];
const QUALS = [["key", "In key"], ["triad", "Triad"], ["seventh", "Seventh"], ["sus2", "Sus2"], ["sus4", "Sus4"], ["fifth", "Fifth"]];
export const CH = { at: 0 };
const rotated = (scale, off) => scale.map((q) => (q - off + 12) % 12).sort((a, b) => a - b);
function chordScale(q, off) {
  const rot = rotated(S.DOC.harmony.scale, off), has = (x) => rot.includes(x);
  const third = has(4) ? 4 : has(3) ? 3 : 4, fifth = has(7) ? 7 : has(6) ? 6 : has(8) ? 8 : 7;
  return q === "key" ? rot : q === "triad" ? [0, third, fifth] : q === "seventh" ? [0, third, fifth, has(10) ? 10 : has(11) ? 11 : 10] : q === "sus2" ? [0, 2, 7] : q === "sus4" ? [0, 5, 7] : [0, 7];
}
// "In key" writes the take's scale re-centred on the chord root: the engine reads a
// missing scale as the take's scale unrotated, which on another root changes the notes.
const keyScale = (off) => ((off % 12) + 12) % 12 === 0 ? undefined : rotated(S.DOC.harmony.scale, ((off % 12) + 12) % 12);
function chordQual(c) { if (!c.scale) return "key"; const s = JSON.stringify(c.scale); return QUALS.map((x) => x[0]).find((q) => JSON.stringify(chordScale(q, c.root_offset || 0)) === s) || "key"; }
export function chordBlocks() {
  if (S.DOC.harmony.loop && S.LOOP) return loopBlocks();
  const h = S.DOC.harmony, bars = S.SCORE.bars, idx = new Map(bars.map((b, i) => [b.label, i]));
  const prog = (h.progression || []).filter((c) => idx.has(c.from));
  const out = [];
  if (!prog.length || idx.get(prog[0].from) > 0) out.push({ key: true, a: 0, b: prog.length ? idx.get(prog[0].from) : bars.length, off: 0 });
  prog.forEach((c, i) => out.push({ c, a: idx.get(c.from), b: i + 1 < prog.length ? idx.get(prog[i + 1].from) : bars.length, off: c.root_offset || 0 }));
  return out;
}
// A block with a bass of its own is named over its bass, as a slash chord: "V · G / B".
const chordName = (bk) => { const b = bk.c?.bass_offset, r = S.DOC.harmony.root_midi; return `${ROMAN[(bk.off + 12) % 12]} · ${PCNAME[(r + bk.off + 120) % 12]}${b == null ? "" : ` / ${PCNAME[(r + b + 120) % 12]}`}`; };
function writeProg(prog, words) { const h = S.DOC.harmony; edit([{ op: h.progression ? "replace" : "add", path: "/harmony/progression", value: prog }], words); }
const chordId = () => { const used = new Set((S.DOC.harmony.progression || []).map((c) => c.id)); let k = 1; while (used.has(`c${k}`)) k++; return `c${k}`; };
function splitAt(i) {
  const h = S.DOC.harmony, lab = S.SCORE.bars[i]?.label; if (!lab || h.changes || h.loop) return;
  const prog = [...(h.progression || [])];
  if (prog.some((c) => c.from === lab) || i === 0) { toast("A chord already starts on this step."); return; }
  const before = chordBlocks().find((bk) => bk.a <= i && i < bk.b);
  prog.push({ id: chordId(), from: lab, root_offset: before?.off ?? 0, ...(before?.c?.bass_offset != null ? { bass_offset: before.c.bass_offset } : {}), ...(before?.c?.scale ? { scale: before.c.scale } : {}) });
  const order = new Map(S.SCORE.bars.map((b, k) => [b.label, k])); prog.sort((x, y) => order.get(x.from) - order.get(y.from));
  writeProg(prog, `chord split at ${lab}`);
}
// The chord at step i in words, for the Rings readout: "loop wet · iv · Em", or the block's name.
export function chordWordsAt(i) {
  const h = S.DOC.harmony, bk = chordBlocks().find((b) => b.a <= i && i < b.b);
  if (!bk) return "";
  if (h.loop && S.LOOP) { if (!bk.x) return `before the loop field: ${ROMAN[0]} · ${PCNAME[h.root_midi % 12]}`; const c = degreeChord(bk.x[1]); return `loop ${bk.id ?? bk.x[0] + 1} · ${c.num} · ${c.name}`; }
  return h.changes ? "chords by data" : chordName(bk);
}
// What the lane draws: the chord blocks; a loop of more than 24 blocks as one block a run of one loop, so a
// daily take is not a barcode of 3 px chords.
export function laneBlocks() {
  const h = S.DOC.harmony, bks = chordBlocks();
  if (!(h.loop && S.LOOP) || bks.length <= 24) return bks;
  const out = [];
  for (const bk of bks) { const last = out[out.length - 1], id = bk.x ? bk.x[0] : -1; if (last && last.run === id) { last.b = bk.b; last.n++; } else out.push({ ...bk, run: id, n: 1 }); }
  return out.map((r) => ({ ...r, group: true }));
}
export function renderChords() {
  const lane = $("chords"), h = S.DOC.harmony, bks = laneBlocks(), n = S.SCORE.bars.length, locked = !!h.changes || !!h.loop;
  const runWords = (bk) => { if (!bk.x) return `${ROMAN[0]} · ${PCNAME[h.root_midi % 12]}`; const l = h.loop.loops[bk.x[0]]; return `${l.id}: ${l.degrees.map((d) => degreeChord(h.loop.guard ? guardOf(d) : d).num).join(" ")}`; };
  const nameOf = (bk) => (bk.loop ? (bk.x ? `${degreeChord(bk.x[1]).num} · ${degreeChord(bk.x[1]).name}` : `${ROMAN[0]} · ${PCNAME[h.root_midi % 12]}`) : chordName(bk));
  CH.at = Math.min(CH.at, bks.length - 1);
  lane.classList.toggle("locked", locked);
  const add = $("chordadd"); add.disabled = locked; add.title = h.loop ? "The chords loop by a field: change the loops in Harmony" : h.changes ? "This take changes mode with a field: open Harmony to use your own chords" : "S on the lane · Split the chord under the playhead";
  lane.replaceChildren(...bks.map((bk, k) => {
    const d = el("div", { className: `chord${bk.key ? " key" : ""}${k === CH.at ? " at" : ""}`, id: `chord-${k}`, role: "option", textContent: bk.group ? runWords(bk) : h.loop && S.LOOP ? nameOf(bk) : locked ? "by data" : chordName(bk) });
    d.style.left = `${xStep(bk.a) * 100}%`; d.style.width = `${(xStep(bk.b) - xStep(bk.a)) * 100}%`;
    d.setAttribute("aria-selected", String(k === CH.at));
    d.setAttribute("aria-label", bk.group ? `Run ${k + 1} of ${bks.length}, ${bk.x ? `loop ${runWords(bk)}` : "before the loop, the take's key"}, ${S.SCORE.bars[bk.a].label} to ${S.SCORE.bars[bk.b - 1].label}, ${bk.n} chords` : bk.loop ? `Chord ${k + 1} of ${bks.length}, ${bk.id ? `loop ${bk.id}, ${nameOf(bk)}` : "before the loop, the take's key"}, ${S.SCORE.bars[bk.a].label} to ${S.SCORE.bars[bk.b - 1].label}, ${bk.b - bk.a} steps`
      : `Chord ${k + 1} of ${bks.length}, ${locked ? "by data, " : ""}${chordName(bk)}${bk.key ? ", the take's key" : `, ${QUALS.find((q) => q[0] === chordQual(bk.c))[1]}`}, ${S.SCORE.bars[bk.a].label} to ${S.SCORE.bars[bk.b - 1].label}, ${bk.b - bk.a} steps`);
    d.addEventListener("click", () => { CH.at = k; renderChords(); if (!locked) chordPopover(d, k); });
    return d;
  }));
  lane.setAttribute("aria-activedescendant", `chord-${CH.at}`);
  const who = whoChose();
  lane.title = who;
  const head = lane.previousElementSibling;
  if (head) {
    head.title = who;
    let tag = head.querySelector(".chordwho");
    if (!tag) { tag = el("span", { className: "chordwho" }); head.insertBefore(tag, add); }
    tag.textContent = h.loop ? "data + yours" : h.changes ? "by data" : h.progression?.length ? "yours" : "key · yours";
  }
  lane.setAttribute("aria-label", h.loop ? `Chord lane: ${who} Open Harmony to change the loops` : locked ? `Chord lane: ${who} Open Harmony to use your own progression` : `Chord lane: ${who} Left and Right move, Enter opens, S splits at the playhead, Delete merges`);
}
$("chords").addEventListener("keydown", (e) => {
  if (!S.DOC) return;
  const bks = laneBlocks(), h = S.DOC.harmony, k = CH.at, bk = bks[k];
  const stop = () => { e.preventDefault(); e.stopPropagation(); };
  if (e.key === "ArrowLeft" || e.key === "ArrowRight") {
    stop();
    if (e.shiftKey && bk?.c && !h.changes && !h.loop) {
      const d = edgeStep((e.key === "ArrowRight" ? 1 : -1) * (e.ctrlKey ? 10 : 1)), lo = k > 0 ? bks[k - 1].a + 1 : 0, hi = bk.b - 1, to = Math.max(lo, Math.min(hi, snapStart(Math.max(0, Math.min(S.SCORE.bars.length - 1, bk.a + d)))));
      if (lo <= hi && to !== bk.a) writeProg(h.progression.map((c) => (c.id === bk.c.id ? { ...c, from: S.SCORE.bars[to].label } : c)), `chord starts ${S.SCORE.bars[to].label}`);
      return;
    }
    CH.at = Math.max(0, Math.min(bks.length - 1, k + (e.key === "ArrowRight" ? 1 : -1))); renderChords();
    say($(`chord-${CH.at}`)?.getAttribute("aria-label") || "");
  } else if (e.key === "Enter" && !h.changes && !h.loop) { stop(); chordPopover($(`chord-${CH.at}`), CH.at); }
  else if (e.key === "s" || e.key === "S") { stop(); if (h.loop) toast("The chords loop by a field: change the loops in Harmony."); else if (h.changes) toast("This take changes mode with a field: open Harmony to use your own chords."); else splitAt(barAt(nowT())); }
  else if ((e.key === "Delete" || e.key === "Backspace") && bk?.c) { stop(); writeProg(h.progression.filter((c) => c.id !== bk.c.id), "chord merged into the one before"); CH.at = Math.max(0, k - 1); }
});
$("chordadd").addEventListener("click", () => splitAt(barAt(nowT())));
function chordPopover(anchor, k) {
  const bk = chordBlocks()[k], h = S.DOC.harmony; if (!bk) return;
  const body = el("div", { className: "chordpop" });
  const degs = h.scale.map((q) => ({ value: q, label: `${ROMAN[q]} ${PCNAME[(h.root_midi + q) % 12]}`, aria: `${ROMAN[q].replace("♭", "flat ").replace("♯", "sharp ")}, ${PCNAME[(h.root_midi + q) % 12]}` }));
  const setBlock = (patch, words) => {
    const prog = [...(h.progression || [])];
    if (bk.key) { const c = { id: chordId(), from: S.SCORE.bars[bk.a].label, root_offset: 0, ...patch }; for (const k of Object.keys(c)) if (c[k] === undefined) delete c[k]; prog.unshift(c); }
    else { const i = prog.findIndex((c) => c.id === bk.c.id); const c = { ...prog[i], ...patch }; for (const k of Object.keys(patch)) if (patch[k] === undefined) delete c[k]; prog[i] = c; }
    closePopover(false); writeProg(prog, words); CH.at = k;
    setTimeout(() => { $("chords").focus(); }, 0);
  };
  const q0 = bk.key ? "key" : chordQual(bk.c);
  body.append(el("p", { className: "small mute", textContent: "Root: the key's own degrees" }), picker("Chord root", degs, (bk.off + 12) % 12, (off) => { const q = chordQual(bk.c || {}); setBlock({ root_offset: off > 6 ? off - 12 : off, scale: q === "key" ? keyScale(off) : chordScale(q, off) }, `chord on ${degs.find((d) => d.value === off).label}`); }, { kind: "chips" }));
  body.append(el("p", { className: "small mute", textContent: "Quality" }), picker("Chord quality", QUALS.map(([v, l]) => ({ value: v, label: l, hint: v === "key" ? "The take's scale re-centred on this root: the same notes" : "Chord tones only" })), q0, (q) => setBlock({ scale: q === "key" ? keyScale(bk.off) : chordScale(q, (bk.off + 12) % 12) }, `chord ${QUALS.find((x) => x[0] === q)[1].toLowerCase()}`), { kind: "seg" }));
  // The bass: with the chord's root, or on another degree of the key; a drone set to play
  // the bass (Sound, Moves with) follows it, and no data pitch moves.
  const bassOpts = [{ value: "", label: "With the chord", hint: "The bass on the chord's own root" }, ...degs.map((d) => ({ ...d, hint: `The bass on ${d.label}, under the chord` }))];
  const b0 = bk.c?.bass_offset == null ? "" : (bk.c.bass_offset + 120) % 12;
  body.append(el("p", { className: "small mute", textContent: "Bass: heard on a drone that moves with the bass" }), picker("Chord bass", bassOpts, b0, (off) => {
    if (off === "") return setBlock({ bass_offset: undefined }, "bass with the chord");
    setBlock({ bass_offset: off > 6 ? off - 12 : off }, `bass on ${degs.find((d) => d.value === off).label}`);
  }, { kind: "chips" }));
  const hear = el("button", { type: "button", textContent: "Hear" }), split = el("button", { type: "button", textContent: "Split at playhead" }), rm = el("button", { type: "button", textContent: "Remove", disabled: !!bk.key });
  hear.addEventListener("click", () => hearChord(bk));
  split.addEventListener("click", () => { closePopover(false); splitAt(barAt(nowT())); });
  rm.addEventListener("click", () => { closePopover(false); writeProg(h.progression.filter((c) => c.id !== bk.c.id), "chord removed"); CH.at = Math.max(0, k - 1); });
  body.append(el("div", { className: "row" }, hear, split, rm));
  popover(anchor, `Chord ${k + 1}: ${chordName(bk)}`, body);
}
async function hearChord(bk) {
  try {
    await ensureAudio(); if (!S.GRAPH) makePlayer(); if (S.CTX.state !== "running") await S.CTX.resume();
    const h = S.DOC.harmony, sc = bk.c?.scale || rotated(h.scale, (bk.off + 12) % 12), tones = sc.length > 4 ? [sc[0], sc[2], sc[4]] : sc, kind = Object.keys(S.GRAPH.voiceOf)[0], t0 = S.CTX.currentTime + 0.05;
    tones.forEach((q, k) => S.GRAPH.note({ t: 0, dur: 1.2, midi: h.root_midi + 12 + bk.off + q, vel: 0.45, pan: 0, voice: 0, bar: 0, kind, gain: 0.5 }, t0 + k * 0.08));
  } catch (e) { toast(`Not heard: ${e.message}`); }
}
// Progression starters (computed from the take's length) and the swap from data changes.
function progStarters() {
  const n = S.SCORE.bars.length, lab = (f) => S.SCORE.bars[Math.min(n - 1, Math.floor(n * f))].label, h = S.DOC.harmony;
  const blk = (from, off) => ({ id: "", from, root_offset: off > 6 ? off - 12 : off, ...(h.scale.includes((off + 12) % 12) ? (keyScale(off) ? { scale: keyScale(off) } : {}) : { scale: chordScale("triad", (off + 12) % 12) }) });
  const ids = (xs) => xs.map((c, i) => ({ ...c, id: `c${i + 1}` }));
  return [
    ["One chord", []],
    ["I IV V I", ids([blk(lab(0), 0), blk(lab(0.25), 5), blk(lab(0.5), 7), blk(lab(0.75), 0)])],
    ["I vi IV V", ids([blk(lab(0), 0), blk(lab(0.25), 9), blk(lab(0.5), 5), blk(lab(0.75), 7)])],
    ["Split at the loop", S.loopB > S.loopA ? ids([blk(lab(0), 0), blk(S.SCORE.bars[S.loopA].label, 7), ...(S.loopB + 1 < n ? [blk(S.SCORE.bars[S.loopB + 1].label, 0)] : [])]).filter((c, i, a) => a.findIndex((d) => d.from === c.from) === i) : null],
  ].filter(([, p]) => p);
}
function useOwnProgression() {
  const h = S.DOC.harmony, ch = h.changes; if (!ch) return;
  let v; try { v = view(ch.field); } catch (e) { toast(`Not changed: ${e.message}`); return; }
  const row = medianRow(v), prog = [];
  let last = null;
  row.forEach((x, k) => {
    const i = x == null ? 0 : ch.edges.filter((e) => x >= e).length; if (i === last) return; last = i;
    // A block's root is -11 to 11 (a mode's is -24 to 24): the same note name an octave nearer, with
    // the mode's bass kept where it was, so the bass does not move.
    const m = ch.modes[i], r = m.root_offset || 0; let root = r;
    while (root > 11) root -= 12;
    while (root < -11) root += 12;
    const bass = m.bass_offset ?? (root !== r ? r : null);
    prog.push({ id: `c${prog.length + 1}`, from: v.labels[k], root_offset: root, ...(bass != null ? { bass_offset: bass } : {}), scale: m.scale, name: m.id });
  });
  if (prog.length > 64) { toast(`Not changed: the data changes mode ${prog.length} times, and a progression holds at most 64 chords.`); return; }
  edit([{ op: "remove", path: "/harmony/changes" }, { op: h.progression ? "replace" : "add", path: "/harmony/progression", value: prog }], `the data's ${prog.length} mode changes are now your own progression`);
}
