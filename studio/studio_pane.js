// The studio: the bottom pane (EDA, Drums, Drones). Split from studio.js.
import { el, fmtAxis, picker, stepGrid, sv } from "./studio_ui.js";
import { $, barAt, layerById, medianRow, noteName, nowT, PANE_EL, PANES, pathOf, presetOf, PRESETS, preview, S, say, timed, toast, trackColor, view } from "./studio_state.js";
import { applyPreset, BED, BEDS, edit, setBed, setLayer } from "./studio_edits.js";
import { renderAll } from "./studio_render.js";
import { renderLevelBars } from "./studio_transform.js";
import { faderCard, MIX, PACE, SPACE, spanCard } from "./studio_fader.js";
import { renderEda } from "./studio_tracks.js";
import { ensureAudio, makePlayer } from "./studio_playback.js";
// ---- The bottom pane: EDA, Drums, Drones (keys 4, 5, 6) ------------------------------
// The choice is the page's, kept in localStorage, never in the take.
export function showPane(p, focus) {
  if (!PANES.includes(p)) return;
  S.PANE = p; try { localStorage.setItem("sg.studio.pane", p); } catch (_) { /* private mode */ }
  for (const k of PANES) { const t = $(`pt-${k}`), on = k === p; t.setAttribute("aria-selected", String(on)); t.tabIndex = on ? 0 : -1; $(PANE_EL[k]).hidden = !on; }
  if (p === "eda" && S.DOC && S.SCORE) timed("eda", renderEda);
  if (p === "drums") renderDrums();
  if (p === "drones") renderDrones();
  if (focus) $(`pt-${p}`).focus();
}
for (const k of PANES) $(`pt-${k}`).addEventListener("click", () => showPane(k));
$("panetabs").addEventListener("keydown", (e) => {
  const i = PANES.indexOf(S.PANE);
  if (e.key === "ArrowRight" || e.key === "ArrowLeft") { e.preventDefault(); showPane(PANES[(i + (e.key === "ArrowRight" ? 1 : 2)) % 3], true); }
});
// The Drums pane: the selected drum track's pattern; "Add a drum track" when there is none.
// Every toggle is one op on the row's steps (one Undo); the grid names no drum (kit.json does).
export const DRUMS = { track: null, focus: null, row: null, from: null };
const drumTracks = () => (S.DOC?.tracks || []).filter((t) => t.emitter.type === "drums");
// A drum track's kit (the first in kit.json where the take names none), and the drums that kit has.
const kitOf = (em) => em.kit ?? S.KIT.kits?.[0]?.id;
const drumsOf = (em) => S.KIT.drums.filter((d) => !d.kits || d.kits.includes(kitOf(em)));
// The kit an auditioned drum plays from: none for a drum every kit shares.
export const kitFor = (em, drum) => (em?.kit && !S.KIT.drums.find((d) => d.id === drum)?.shared ? { kit: em.kit } : {});
const drumLabel = (r) => S.KIT.drums.find((x) => x.id === r.drum)?.label || r.drum;
export function cellRate() {
  // The cell nearest 0.125 s at the take's pace, from 16 a step to 8 steps.
  const sp = S.DOC.clock.step_seconds, opts = [{ per_step: 16 }, { per_step: 8 }, { per_step: 4 }, { per_step: 2 }, { steps: 1 }, { steps: 2 }, { steps: 4 }, { steps: 8 }];
  const dur = (c) => (c.per_step ? sp / c.per_step : sp * c.steps);
  return opts.reduce((a, c) => (Math.abs(Math.log(dur(c) / 0.125)) < Math.abs(Math.log(dur(a) / 0.125)) ? c : a));
}
function addDrumTrack() {
  const d = S.KIT.default; if (!d) return;
  const used = new Set(S.DOC.tracks.map((t) => t.id)); let k = 1; while (used.has(`drums${k}`)) k++;
  const id = `drums${k}`, cell = cellRate(), em = { type: "drums", rows: structuredClone(d.rows) };
  if (d.length !== 16) em.length = d.length;
  if (!(cell.steps === 1)) em.cell = cell;
  if (edit([{ op: "add", path: "/tracks/-", value: { id, name: k > 1 ? `${d.name} ${k}` : d.name, kind: "kit", emitter: em } }], `drum track added`)) { DRUMS.track = id; S.selTrack = id; renderAll(); }
}
export function renderDrums() {
  const box = $("drumspane"), h = el("h2", { id: "drums-h", textContent: "Drums" });
  if (!S.KIT.default) { box.replaceChildren(h, el("p", { className: "mute", textContent: "No drum kit is loaded." })); return; }
  const dts = drumTracks();
  if (!dts.length) {
    const add = el("button", { type: "button", className: "primary", textContent: "Add a drum track" });
    add.addEventListener("click", addDrumTrack);
    box.replaceChildren(h, el("p", { className: "mute small xo", textContent: "A drum pattern repeats on the take's clock; layers can then set its accent, decay, hit chance and tuning." }), add);
    return;
  }
  const tr = dts.find((t) => t.id === (S.selTrack && dts.some((x) => x.id === S.selTrack) ? S.selTrack : DRUMS.track)) || dts[0];
  DRUMS.track = tr.id;
  const em = tr.emitter, len = em.length ?? 16, path = `/tracks/@${tr.id}/emitter/rows`;
  // Two rows of one drum get a number, so every cell's name is its own.
  const rows = em.rows.map((r, i) => { const l = drumLabel(r), n = em.rows.filter((x) => drumLabel(x) === l).length, k = em.rows.slice(0, i + 1).filter((x) => drumLabel(x) === l).length; return { ...r, label: n > 1 ? `${l} ${k}` : l }; });
  const grid = stepGrid({
    rows, length: len, label: `${tr.name || tr.id} pattern`, focus: DRUMS.focus, color: trackColor(tr, S.DOC.tracks.indexOf(tr)),
    onSteps: (id, steps, words, j) => { const a = document.activeElement?.id || ""; DRUMS.focus = [id, j ?? (Number(a.split("-").pop()) || 0)]; edit([{ op: "replace", path: `${path}/@${id}/steps`, value: steps }], words); restoreGrid(); },
    onName: (id) => { const r = em.rows.find((x) => x.id === id); if (r) hearDrum(r); },
    onFocusCell: (id, j) => { DRUMS.focus = [id, j]; },
    onMute: (id) => { const r = em.rows.find((x) => x.id === id); edit([r.mute ? { op: "remove", path: `${path}/@${id}/mute` } : { op: "add", path: `${path}/@${id}/mute`, value: true }], `${drumLabel(r)} ${r.mute ? "unmuted" : "muted"}`); restoreGrid(); },
    onEsc: () => { const c = [...document.querySelectorAll(".vchip")].find((x) => x.getAttribute("aria-label") === DRUMS.from); (c || $("pt-drums")).focus(); },
    onWhere: () => { const j = drumCellAt(nowT(), tr); say(j == null ? `Step ${S.SCORE.bars[barAt(nowT())]?.label ?? ""}: outside the drum regions` : `Cell ${j + 1} of ${len}, beat ${Math.floor(j / 4) + 1}, step ${S.SCORE.bars[barAt(nowT())]?.label ?? ""}`); },
    onFocusRow: (id) => { if (DRUMS.row === id) return; DRUMS.row = id; const old = $("drumspane").querySelector(".rowstrip"); old?.replaceWith(rowStrip(tr, em)); },
  });
  const sp = S.DOC.clock.step_seconds, c = em.cell || { steps: 1 }, cellS = c.per_step ? sp / c.per_step : sp * c.steps;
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
  const starters = el("div", { className: "row" }, ...(S.KIT.starters || []).map((st) => { const b = el("button", { type: "button", textContent: st.label }); b.addEventListener("click", () => setEm({ rows: em.rows.map((r) => ({ ...r, steps: st.rows[r.drum] != null ? (st.rows[r.drum] + ".".repeat(64)).slice(0, len) : r.steps })) }, `starter ${st.label}`)); return b; }));
  const clear = el("button", { type: "button", textContent: "Clear" }); clear.addEventListener("click", () => setEm({ rows: em.rows.map((r) => ({ ...r, steps: ".".repeat(len) })) }, "pattern cleared"));
  starters.append(clear);
  const info = el("p", { className: "mute small", id: "drumsinfo", textContent: `${len} cells · ${(len * cellS).toFixed(1)} s · ${c.per_step ? `${+(len / c.per_step).toFixed(2)} steps` : `${len * c.steps} steps`} a pattern` });
  // Another kit keeps the pattern; a row whose drum it lacks takes the drum kit.json names instead.
  const setKit = (k) => {
    const has = drumsOf({ kit: k }), swap = (r) => (has.some((d) => d.id === r.drum) ? r : { ...r, drum: S.KIT.drums.find((d) => d.id === r.drum)?.else ?? has[0].id }), moved = em.rows.filter((r) => swap(r) !== r);
    const e2 = { ...structuredClone(em), kit: k, rows: em.rows.map(swap) }; if (k === S.KIT.kits[0].id) delete e2.kit;
    edit([{ op: "replace", path: ep, value: e2 }], `${tr.name || tr.id}: kit ${S.KIT.kits.find((x) => x.id === k).label}${moved.length ? `; ${moved.map((r) => `${drumLabel(r)} is now ${drumLabel(swap(r))}`).join(", ")}` : ""}`);
  };
  const kits = S.KIT.kits?.length > 1 ? [el("span", { className: "mute small", textContent: "Kit" }), picker(`${tr.name || tr.id} kit`, S.KIT.kits.map((k) => ({ value: k.id, label: k.label, hint: k.hint })), kitOf(em), setKit, { kind: "seg" })] : [];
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
  const drum = picker(`${lbl} row drum`, drumsOf(em).map((d) => ({ value: d.id, label: d.label, hint: d.hint })), r.drum, (v) => edit([{ op: "replace", path: `${rp}/drum`, value: v }], `row is now ${S.KIT.drums.find((d) => d.id === v)?.label || v}`), { kind: "seg" });
  const rng = (label, v, lo, hi, st, words, write) => { const x = el("input", { type: "range", min: String(lo), max: String(hi), step: String(st), value: String(v) }); x.setAttribute("aria-label", `${lbl} ${label.toLowerCase()}`); x.setAttribute("aria-valuetext", words(v)); const o = el("output", { className: "mono", textContent: words(v) }); x.addEventListener("input", () => { o.textContent = words(Number(x.value)); x.setAttribute("aria-valuetext", o.textContent); }); x.addEventListener("change", () => write(Number(x.value))); return el("label", { className: "rng" }, el("span", { textContent: label }), o, x); };
  const dbw = (x) => `${x > 0 ? "+" : x < 0 ? "−" : ""}${Math.abs(x)} dB`, panw = (x) => (Math.abs(x) < 0.01 ? "centre" : `${Math.round(Math.abs(x) * 100)}% ${x < 0 ? "left" : "right"}`);
  const lvl = rng("Level", r.level_db ?? 0, -24, 12, 1, dbw, (x) => put("level_db", x, 0, `level ${dbw(x)}`));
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
  try { await ensureAudio(); if (em?.kit) await S.ASSETS.ensure(["kit"]); if (!S.GRAPH) makePlayer(); if (S.CTX.state !== "running") await S.CTX.resume(); S.GRAPH.hit({ drum: r.drum, ...kitFor(em, r.drum), amp: 10 ** (((r.level_db ?? 0) - 6) / 20), decay: 0.15, tune: 0, pan: r.pan ?? 0 }, S.CTX.currentTime + 0.03); }
  catch (e) { toast(`Not heard: ${e.message}`); }
}
// Where the playhead is in the pattern: the cell under song time t (regions ignored here: the
// marker shows the plain repeat).
function drumCellAt(t, tr) {
  const em = tr.emitter, k = barAt(t), bar = S.SCORE.bars[k]; if (!bar) return 0;
  // The pattern restarts where the track's region changes, as the engine does;
  // outside every region the track is silent and no cell is lit.
  let k0 = 0;
  if ((tr.regions || []).length) {
    const idx = (l) => S.BAR_AT.get(l) ?? -1;
    const r = tr.regions.find((x) => { const a = idx(x.from), z = idx(x.to); return a >= 0 && a <= k && k <= z; });
    if (!r) return null;
    k0 = idx(r.from);
  }
  const len = em.length ?? 16, c = em.cell || { steps: 1 }, sp = S.DOC.clock.step_seconds, rel = k - k0;
  const cell = c.per_step ? rel * c.per_step + Math.min(c.per_step - 1, Math.max(0, Math.floor((t - bar.t) / (sp / c.per_step)))) : Math.floor(rel / c.steps);
  return ((cell % len) + len) % len;
}
// The column marker moves only when the cell changes; positions are read once per draw, never
// after a style write in the same frame.
export const DHEAD = { j: -2, xs: null };
export function placeDrumHead(t) {
  if ($("panel-studio")?.hidden) return;
  const m = document.querySelector("#drumspane .sg-play"), tr = S.DOC?.tracks.find((x) => x.id === DRUMS.track);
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
export function renderDrones() {
  const box = $("dronespane"); if (!S.DOC) return;
  const h = S.DOC.harmony, kids = [el("h2", { textContent: "Drones" })];
  const bedNow = S.DOC.tracks.filter((t) => BED.test(t.id)).map((t) => Number(BED.exec(t.id)[1])).sort((x, y) => x - y).join(",");
  const beds = picker("Drone bed", BEDS.map(([v, l]) => ({ value: v, label: l, hint: v ? "Held tones under the whole take, at the root an octave down" : "No bed" })), bedNow, (v) => setBed(v), { kind: "seg" });
  kids.push(el("p", { className: "small mute", textContent: "Bed" }), beds);
  const bedTr = S.DOC.tracks.filter((t) => BED.test(t.id));
  if (bedTr.length) {
    const lvl = bedTr[0].emitter.level?.fixed ?? 0.06, br = bedTr[0].emitter.bright?.fixed ?? 1;
    const sl = (label, v, lo, hi, st, words, write) => { const r = el("input", { type: "range", min: String(lo), max: String(hi), step: String(st), value: String(v) }); r.setAttribute("aria-label", `Drone bed ${label.toLowerCase()}`); r.setAttribute("aria-valuetext", words(v)); const o = el("output", { className: "mono", textContent: words(v) }); r.addEventListener("input", () => { o.textContent = words(Number(r.value)); r.setAttribute("aria-valuetext", o.textContent); }); r.addEventListener("change", () => write(Number(r.value))); return el("label", { className: "rng" }, el("span", { textContent: label }), o, r); };
    kids.push(sl("Level", lvl, 0, 0.3, 0.01, (x) => fmtAxis(x), (x) => edit(bedTr.map((t) => ({ op: "replace", path: `/tracks/@${t.id}/emitter/level`, value: { fixed: x } })), `drone bed level ${fmtAxis(x)}`)),
      sl("Brightness", br, 0, 1, 0.05, (x) => `${Math.round(300 * 16 ** x)} Hz`, (x) => edit(bedTr.map((t) => ({ op: t.emitter.bright ? "replace" : "add", path: `/tracks/@${t.id}/emitter/bright`, value: { fixed: x } })), `drone bed brightness ${Math.round(300 * 16 ** x)} Hz`)));
  }
  const fol = el("button", { type: "button", textContent: "Drones follow the root", title: "When the root moves, other drones move to the nearest note of the new root" });
  fol.setAttribute("aria-pressed", String(S.FOLLOW)); fol.addEventListener("click", () => { S.FOLLOW = !S.FOLLOW; try { localStorage.setItem("sg.studio.follow", S.FOLLOW ? "1" : "0"); } catch (_) { /* private mode */ } renderDrones(); say(S.FOLLOW ? "Drones follow the root" : "Drones stay put"); });
  kids.push(el("div", { className: "row" }, fol));
  const holds = S.DOC.tracks.filter((t) => t.emitter.type === "hold"), all = holds.length && holds.every((t) => t.emitter.follow);
  const fc = el("button", { type: "button", textContent: "Drones follow the chords", disabled: !holds.length || !!h.changes, title: "Each drone moves with the chord's root" });
  fc.setAttribute("aria-pressed", String(!!all));
  fc.addEventListener("click", () => edit(holds.map((t) => ({ op: "follow" in t.emitter ? "replace" : "add", path: `/tracks/@${t.id}/emitter/follow`, value: !all })), all ? "drones hold their notes" : "drones follow the chords"));
  kids[kids.length - 1].append(fc);
  // Breathing: the level dips by up to the depth at mid-period, on the take's clock.
  if (holds.length) {
    const cur = holds[0].emitter.sway, same = holds.every((t) => JSON.stringify(t.emitter.sway ?? null) === JSON.stringify(cur ?? null));
    const setSway = (w, words) => edit(holds.map((t) => (w ? { op: t.emitter.sway ? "replace" : "add", path: `/tracks/@${t.id}/emitter/sway`, value: w } : t.emitter.sway ? { op: "remove", path: `/tracks/@${t.id}/emitter/sway` } : null)).filter(Boolean), words);
    kids.push(el("p", { className: "small mute", textContent: "Breathing" }),
      picker("Drone breathing", SWAYS.map((n) => ({ value: n, label: n ? `${n} steps` : "Off", hint: n ? `The level dips and returns every ${n} steps (${(n * S.DOC.clock.step_seconds).toFixed(1)} s)` : "Steady" })), same ? (cur ? cur.steps : 0) : -1,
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
    const em = t.emitter, nm = t.name || t.id, words = `${nm}: ${noteName(em.midi)}, ${em.sway ? `breathing over ${em.sway.steps} steps` : "steady"}, ${em.follow ? "follows the chords" : BED.test(t.id) ? "follows the key" : S.FOLLOW ? "follows the key" : "stays"}`;
    const mv = (d) => { const to = Math.max(12, Math.min(96, em.midi + d)); if (to !== em.midi) edit([{ op: "replace", path: `/tracks/@${t.id}/emitter/midi`, value: to }], `${nm} to ${noteName(to)}`); };
    const dn = el("button", { type: "button", textContent: "−" }), up = el("button", { type: "button", textContent: "+" });
    dn.setAttribute("aria-label", `${nm} a semitone lower`); up.setAttribute("aria-label", `${nm} a semitone higher`);
    dn.addEventListener("click", () => mv(-1)); up.addEventListener("click", () => mv(1));
    const sw = el("span", { className: "sw" }); sw.style.background = trackColor(t, S.DOC.tracks.indexOf(t)); sw.setAttribute("aria-hidden", "true");
    const li = el("li", { className: "dronerow" }, sw, el("span", { className: "dname", textContent: nm }), el("span", { className: "mono", textContent: noteName(em.midi) }), dn, up, el("span", { className: "mute small", textContent: em.sway ? `${em.sway.steps} steps` : "steady" }), el("span", { className: "mute small", textContent: em.follow ? "chords" : BED.test(t.id) || S.FOLLOW ? "key" : "stays" }));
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
function renderPercentiles(l) {
  const box = $("percentiles");
  if (!l) { box.replaceChildren(); return; }
  const steps = l.steps || [], k = steps.findIndex((s) => s.op === "slice"), cut = k < 0 ? { above: 0 } : steps[k], who = l.name || l.id;
  const stretch = k < 0 ? S.STRETCH : steps.slice(k + 1).some((s) => s.op === "fit" || s.op === "rank");
  let lo = Math.round(cut.above * 100), hi = Math.round((cut.below ?? 1) * 100);
  const ord = (p) => (p <= 0 ? "lowest" : p >= 100 ? "highest" : p === 50 ? "median" : `${p}${p % 10 === 1 && p !== 11 ? "st" : p % 10 === 2 && p !== 12 ? "nd" : p % 10 === 3 && p !== 13 ? "rd" : "th"} percentile`);
  const words = () => (lo <= 0 && hi >= 100 ? "every value sounds" : `values from the ${ord(lo)} to the ${ord(hi)} sound; the rest rest`);
  const note = el("p", { className: "small mute xo", textContent: `${words()[0].toUpperCase()}${words().slice(1)}.` });
  const commit = (s = stretch) => setLayer(l, "steps", withSlice(steps, lo / 100, hi / 100, s), `${who}: ${words()}`);
  const end = (label, get, put) => {
    const r = el("input", { type: "range", min: "0", max: "100", step: "1", value: String(get()) }), o = el("output", { className: "mono", textContent: String(get()) });
    r.setAttribute("aria-label", `${who} percentiles ${label.toLowerCase()}`); r.setAttribute("aria-valuetext", ord(get()));
    r.addEventListener("input", () => { put(Number(r.value)); r.value = String(get()); o.textContent = String(get()); r.setAttribute("aria-valuetext", ord(get())); note.textContent = `${words()[0].toUpperCase()}${words().slice(1)}.`; });
    r.addEventListener("change", () => commit());
    return el("label", { className: "rng" }, el("span", { textContent: label }), o, r);
  };
  box.replaceChildren(el("h3", { textContent: "Percentiles" }),
    end("From", () => lo, (x) => { lo = Math.min(x, hi); }), end("To", () => hi, (x) => { hi = Math.max(x, lo); }),
    el("p", { className: "small mute", textContent: "Values kept" }),
    picker(`${who} values kept`, [{ value: true, label: "Stretched", hint: "The values kept fill the whole range" }, { value: false, label: "In place", hint: "Each value kept stays where it was in the range" }], stretch, (s) => { S.STRETCH = s; if (k >= 0) commit(s); else renderPercentiles(l); }, { kind: "seg" }), note);
}
// A preset's thumbnail path over a layer's row, kept while the row is (the views outlive an edit
// that does not change the fields; a measure preset also keys on the measure).
const THUMBS = new WeakMap();
function thumb(base, k) {
  let m = THUMBS.get(base); if (!m) THUMBS.set(base, (m = new Map()));
  const key = PRESETS[k].measure ? `${k}/${S.MEASURE?.steps}/${S.MEASURE?.off}` : String(k);
  if (!m.has(key)) m.set(key, pathOf(preview(PRESETS[k].steps, base), 120, 36));
  return m.get(key);
}
// The dock's Transform section (its heading and name are drawn by drawDock, studio_render.js).
export function renderDock() {
  const l = layerById(S.selLayer);
  const cur = l ? presetOf(l) : -1;
  let base = [];
  try { if (l) base = medianRow(view(l.of)); } catch (_) { /* no view */ }
  $("presets").replaceChildren(...PRESETS.map((p, k) => {
    const off = p.measure && !S.DOC.clock.measure_steps;
    const b = el("button", { type: "button", title: off ? "Set a measure first (Measure, beside Pace)" : p.hint, disabled: !l || off });
    b.hidden = !!off; // measure transforms show once the take has measures
    b.setAttribute("aria-pressed", String(k === cur)); b.setAttribute("aria-label", `Transform: ${p.name}`);
    const svg = sv("svg", { viewBox: "0 0 120 36", preserveAspectRatio: "none", "aria-hidden": "true" });
    svg.append(sv("path", { d: thumb(base, k), fill: "none", stroke: k === cur ? "#e8a35c" : "#7fb2d6", "stroke-width": "1.25", "vector-effect": "non-scaling-stroke" }));
    b.append(svg, el("span", { textContent: p.name }));
    b.addEventListener("click", () => applyPreset(k));
    return b;
  }));
  $("tfprev").disabled = $("tfnext").disabled = !l;
  $("chain").textContent = l ? `Chain: ${l.of}${(l.steps || []).map((s) => ` → ${s.op}${s.log ? " (log)" : ""}${s.above != null ? ` ${s.above}` : ""}${s.below != null ? ` to ${s.below}` : ""}${s.window ? ` ${s.window}` : ""}${s.lag ? ` ${s.lag}` : ""}`).join("")} → ${l.id}` : "";
  renderMeasureGap(l);
  renderPercentiles(l);
  renderLevelBars();
  renderTakeShape();
}
// The take's pace (drawn, or following a field; the calendar's pace when Off), its made opening
// and ending, and the whole mix (its filter), at the foot of Transform (they shape the whole take, so they sit with the
// transforms, not with the key). Take-wide: shown with or without a layer. Each card replaces last
// render's in place, so it keeps its place in the console's columns.
function renderTakeShape() {
  const box = $("ds-transform");
  const pc = faderCard(PACE, "/clock/pace", S.DOC.clock.pace ?? null, "Take");
  pc.id = "takepace"; // the Guide's Pace step points here
  // The whole mix: one card headed so, holding the filter's fader.
  const mc = faderCard(MIX, "/mix/filter", S.DOC.mix?.filter ?? null, "Whole mix");
  mc.id = "takemix"; mc.querySelector("h3").replaceWith(el("h3", { textContent: "Whole mix" }), el("h4", { textContent: MIX.title }));
  // The space beside it, inside the same card: its own heading, no fold of its own.
  const spc = faderCard(SPACE, "/mix/space", S.DOC.mix?.space ?? null, "Whole mix");
  spc.querySelector("h3").replaceWith(el("h4", { textContent: SPACE.title })); spc.removeAttribute("data-fold"); spc.className = "fader"; mc.append(spc);
  for (const card of [pc, spanCard(), mc]) {
    const old = box.querySelector(`[data-fold="${card.dataset.fold}"]`);
    if (!old) { box.append(card); continue; }
    if (old.dataset.at != null) card.dataset.at = old.dataset.at;
    old.replaceWith(card);
  }
}
