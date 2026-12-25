// The studio: measures, the ruler and tracks, the voice browser, the transport, EDA and the loop
// (the second half of the Sound section). Split from studio.js.

// ---- Sound, continued: measures, tracks, transport, EDA, loop ---------------------------
import { PHONE } from "./phone_query.js";
import { closePopover, el, fmtAxis, histChart, lineChart, midOf, picker, popover, sv } from "./studio_ui.js";
import { $, barAt, cmd, layerById, medianRow, MODES, NOTE, noteName, nowT, spoken, pathOf, S, say, toast, trackColor, tSpan, view, waits, xOf, xStep } from "./studio_state.js";
import { edit, keepLoop, moveTrack, nameFollows, trackField } from "./studio_edits.js";
import { renderAll, showDock } from "./studio_render.js";
import { DRUMS, placeDrumHead, showPane } from "./studio_pane.js";
import { laneBlocks, REG, regionCards } from "./studio_harmony.js";
import { drumWords } from "./studio_sound.js";
import { hideTrace, renderTrace, traceStep } from "./studio_trace.js";
import { edaTable } from "./studio_table.js";
import { LOOK, pickWords } from "./loop_queue.js";
import { drawPoint, paceSections, paceWords } from "./studio_fader.js";
import { renderMap } from "./studio_map.js";
import { ensureAudio, makePlayer, seek } from "./studio_playback.js";
const measureOf = (i) => Math.floor((i + S.MEASURE.off) / S.MEASURE.steps);
const measureCount = () => measureOf(S.SCORE.bars.length - 1) + 1;
const measureWords = (i) => (S.MEASURE ? `measure ${measureOf(i) + 1} of ${measureCount()}` : "");
export const snapStart = (i) => (S.MEASURE && S.SNAP ? Math.max(0, measureOf(i) * S.MEASURE.steps - S.MEASURE.off) : i);
export const snapEnd = (i) => (S.MEASURE && S.SNAP ? Math.min(S.SCORE.bars.length - 1, (measureOf(i) + 1) * S.MEASURE.steps - S.MEASURE.off - 1) : i);
export const edgeStep = (d) => (S.MEASURE && S.SNAP ? d * S.MEASURE.steps : d);
export const barWords = (i) => `${S.SCORE.bars[i].label}${S.MEASURE ? `, ${measureWords(i)}` : ""}`;
// Faint lines at the measures' starts, when they are far enough apart to read.
function measureLines(lane) {
  if (!S.MEASURE || measureCount() > 160) return;
  for (let i = S.MEASURE.off ? S.MEASURE.steps - S.MEASURE.off : S.MEASURE.steps; i < S.SCORE.bars.length; i += S.MEASURE.steps) {
    const m = el("span", { className: "mline", "aria-hidden": "true" }); m.style.left = `${xOf(S.SCORE.bars[i].t) * 100}%`; lane.append(m);
  }
}
// The time ruler and the major grid share one set of periods: months for a span of up to 40,
// then years, five years, decades and on, so a long take is never left without either: the lanes
// need a vertical line at each major step to be read against the ruler.
function majorPeriods() {
  const b = S.SCORE.bars, iso = (lab) => /^\d{4}-\d{2}/.test(lab), out = [];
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
  for (const p of majorPeriods().slice(1)) { const m = el("span", { className: "yline", "aria-hidden": "true" }); m.style.left = `${xOf(S.SCORE.bars[p.i].t) * 100}%`; lane.append(m); }
}
export function renderRuler() {
  const b = S.SCORE.bars, [t0, t1] = tSpan(), ps = majorPeriods();
  const cells = ps.map((p, k) => {
    const end = k + 1 < ps.length ? b[ps[k + 1].i].t : b[b.length - 1].t + b[b.length - 1].dur;
    return el("div", { textContent: p.label, style: `width:${((end - b[p.i].t) / (t1 - t0)) * 100}%` });
  });
  $("ruler").replaceChildren(...cells);
  $("loopa").max = $("loopb").max = String(b.length - 1);
}
function heardTrack(tr) {
  const anySolo = S.DOC.tracks.some((t) => t.strip.solo && S.SCORE.tracks.some((s) => s.id === t.id));
  return !tr.strip.mute && (!anySolo || tr.strip.solo) && tr.strip.level > 0;
}
// The last click on a track name: a second within half a second opens its name box.
const NAME_CLICK = { id: null, t: 0 };
export function renderTracks() {
  const compiled = new Map((S.SCORE.tracks || []).map((t, i) => [t.id, i]));
  // The same chord guides on every lane.
  const rows = [], guides = laneBlocks().slice(1);
  S.DOC.tracks.forEach((tr, ti) => {
    if (!compiled.has(tr.id)) return;
    const color = trackColor(tr, ti);
    const row = el("div", { className: `track${tr.id === S.selTrack ? " sel" : ""}${heardTrack(tr) ? "" : " silent"}` });
    row.dataset.id = tr.id;
    const name = el("button", { type: "button", className: "tname", textContent: tr.name || tr.id });
    name.setAttribute("aria-pressed", String(tr.id === S.selTrack));
    // A second click within half a second of the redraw renames: the click redraws the lanes, so
    // the button under the second click is a new one and no dblclick would reach it.
    name.addEventListener("click", () => {
      const again = NAME_CLICK.id === tr.id && performance.now() - NAME_CLICK.t < 500;
      NAME_CLICK.id = again ? null : tr.id;
      S.selTrack = tr.id; if (tr.layer) S.selLayer = tr.layer; REG.id = null;
      if (again) showDock("sound");
      renderAll();
      NAME_CLICK.t = performance.now(); // after the redraw: a tap queued behind it still counts
      if (again) { document.dispatchEvent(new Event("sg:renametrack")); const b = $("trackname"); if (b) { b.focus(); b.select(); } }
    });
    name.title = "Click to select; click again to rename";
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
    const vs = S.VOICES.voices || {}, kernel = tr.emitter.type === "kernel", fNoise = kernel && tr.emitter.kernel === "field_noise", held = tr.emitter.type === "hold", drums = tr.emitter.type === "drums";
    const chip = el("button", { type: "button", className: "vchip", textContent: drums ? "Kit" : held ? `Drone ${noteName(tr.emitter.midi)}` : fNoise ? "Noise" : vs[tr.kind]?.label || tr.kind, title: drums ? "5 · Open its pattern in the Drums pane" : held ? "6 · Open the Drones pane" : fNoise ? "2 · Shape this noise track in Sound" : "Choose this track's voice" });
    chip.setAttribute("aria-label", `${tr.name || tr.id} voice: ${chip.textContent}`); if (!drums && !held && !fNoise) chip.setAttribute("aria-haspopup", "dialog");
    chip.addEventListener("click", () => { if (held) { showPane("drones"); setTimeout(() => $("dronespane").querySelector("button, input")?.focus(), 0); } else if (drums) { DRUMS.track = tr.id; DRUMS.from = chip.getAttribute("aria-label"); showPane("drums"); setTimeout(() => $("drumspane").querySelector("[role=grid] button[tabindex='0']")?.focus(), 0); } else if (fNoise) { S.selTrack = tr.id; renderAll(); showDock("sound", true); } else voiceBrowser(chip, tr); });
    const ctl = el("div", { className: "ctl" }, el("div", { className: "tnamerow" }, grip, el("span", { className: "tnum mono", textContent: String(rows.length + 1) }), sw, name, chip));
    // What drives what, in one line: the selected track's always, every track's with Explain (E).
    const dw = drivesWords(tr); if (dw) ctl.append(el("p", { className: `drives small mute${tr.id === S.selTrack ? "" : " xo"}`, textContent: dw, title: `What drives this track: ${dw}` }));
    const ms = (key, label) => {
      const b = el("button", { type: "button", className: `ms ms-${key}`, textContent: label[0], title: label });
      b.setAttribute("aria-pressed", String(!!tr.strip[key])); b.setAttribute("aria-label", `${label} ${tr.name || tr.id}`);
      b.addEventListener("click", () => edit([{ op: "replace", path: `/tracks/@${tr.id}/strip/${key}`, value: !tr.strip[key] }], `${tr.name} ${tr.strip[key] ? "un" : ""}${label.toLowerCase()}${label === "Mute" ? "d" : "ed"}`));
      return b;
    };
    const db = (x) => (x <= 0 ? "−∞ dB" : `${(20 * Math.log10(x)).toFixed(1).replace("-", "−")} dB`), dbWords = (x) => (x <= 0 ? "silent" : `${Math.abs(20 * Math.log10(x)).toFixed(1)} decibels ${x < 1 ? "down" : x > 1 ? "up" : ""}`.trim());
    const lv = el("input", { type: "range", min: "0", max: "2", step: "0.05", value: String(tr.strip.level), disabled: kernel && !fNoise, title: kernel && !fNoise ? "A texture plays at level 1; mute or solo it" : "The track's fader" });
    lv.setAttribute("aria-label", `${tr.name || tr.id} level`); lv.setAttribute("aria-valuetext", dbWords(tr.strip.level));
    const out = el("output", { className: "mono", textContent: db(tr.strip.level) });
    lv.addEventListener("input", () => { out.textContent = db(Number(lv.value)); lv.setAttribute("aria-valuetext", dbWords(Number(lv.value))); });
    lv.addEventListener("change", () => edit([{ op: "replace", path: `/tracks/@${tr.id}/strip/level`, value: Number(lv.value) }], `${tr.name} level ${db(Number(lv.value))}`));
    const fader = el("span", { className: "fader" }, lv, el("span", { className: "unity", "aria-hidden": "true" }));
    ctl.append(el("div", { className: "ctlrow" }, ms("mute", "Mute"), ms("solo", "Solo"), fader, out));
    if (PHONE.matches && tr.id === S.selTrack) {
      const mv = (d, w) => { const b = el("button", { type: "button", className: `mv mv-${w}`, title: `Move this track ${w}`, textContent: w }); b.setAttribute("aria-label", `Move ${tr.name || tr.id} ${w}`); b.addEventListener("click", () => moveTrack(tr.id, d)); return b; };
      ctl.firstChild.append(mv(-1, "up"), mv(1, "down"));
    }
    const lane = el("div", { className: "lane" });
    measureLines(lane);
    majorLines(lane);
    const svg = sv("svg", { viewBox: "0 0 1000 62", preserveAspectRatio: "none", role: "img", "aria-label": `${tr.name || tr.id} over the take${heardTrack(tr) ? "" : ", silent"}` });
    try { svg.append(sv("path", { d: pathOf(medianRow(view(trackField(tr))), 1000, 62, 6), fill: "none", stroke: color, "stroke-width": "1", opacity: "0.45", "vector-effect": "non-scaling-stroke" })); } catch (_) { /* no view */ }
    const ci = compiled.get(tr.id);
    // One path a lane, not one node a note: a long take has tens of thousands.
    const marks = (S.NOTES_OF.get(ci) || []).map((n) => { const h = 46 * Math.min(1, n.vel * (n.gain ?? 1)); return `M${(xOf(n.t) * 1000).toFixed(1)} ${(54 - h).toFixed(1)}h3v${(h + 2).toFixed(1)}h-3z`; });
    if (marks.length) svg.append(sv("path", { d: marks.join(""), fill: color, class: "notemark" }));
    // A drum track: one band per row, a tick per hit, taller when louder.
    if (drums) {
      const rws = tr.emitter.rows, nr = Math.max(1, rws.length), bh = 54 / nr;
      // One path per row, not one node per hit: a dense lane stays a few nodes.
      const rix = new Map(rws.map((r, q) => [r.id, q])), d = rws.map(() => []);
      for (const h of S.SCORE.hits || []) if (h.track === ci) { const ri = rix.get(h.row) ?? 0, a = Math.min(1, h.amp * (h.gain ?? 1)), hh = bh * (0.35 + 0.65 * a) - 1; d[ri].push(`M${(xOf(h.t) * 1000 + 1).toFixed(1)} ${(4 + ri * bh + bh - 1).toFixed(1)}v${(-hh).toFixed(1)}`); }
      d.forEach((p) => { if (p.length) svg.append(sv("path", { d: p.join(""), stroke: color, "stroke-width": "2", fill: "none", class: "hitmark" })); });
    }
    const ds = S.SCORE.drone.filter((d) => d.track === ci), top = Math.max(1e-9, ...ds.map((d) => d.level));
    // A texture (a kernel's noise band) draws its envelope, bar by bar: one path a lane.
    const env = [], mine = S.SCORE.texture.filter((q) => q.track === ci), loudest = mine.reduce((m, x) => (x.env?.length === 1 ? Math.max(m, x.env[0] ?? 0) : m), 1);
    for (const x of mine) {
      const e = x.env || [], w = (xOf(x.t + x.dur) - xOf(x.t)) * 1000, x0 = xOf(x.t) * 1000;
      // One value a step (noise from a field): a step at level 0 draws nothing.
      if (e.length === 1 ? e[0] == null || !(e[0] > 0) : !e.some((v) => v > 0)) continue;
      if (e.length === 1) {
        const hh = (44 * e[0]) / loudest, bw = Math.max(1, w);
        env.push(`M${x0.toFixed(1)} ${(58 - hh).toFixed(1)}h${bw.toFixed(1)}v${hh.toFixed(1)}h-${bw.toFixed(1)}z`);
        continue;
      }
      const pts = e.map((v, k) => `${(x0 + (k / Math.max(1, e.length - 1)) * w).toFixed(1)} ${(58 - 44 * (v ?? 0)).toFixed(1)}`);
      env.push(`M${x0.toFixed(1)} 58L${pts.join("L")}L${(x0 + w).toFixed(1)} 58z`);
    }
    if (env.length) svg.append(sv("path", { d: env.join(""), fill: color, opacity: "0.5", class: "texmark" }));
    // A drone: a block a step, as tall as its level; one path a lane.
    const blocks = ds.map((d) => { const w = Math.max(1, (xOf(d.t + d.dur) - xOf(d.t)) * 1000).toFixed(1), hh = 40 * (d.level / top), h = hh.toFixed(1); return `M${(xOf(d.t) * 1000).toFixed(1)} ${(58 - hh).toFixed(1)}h${w}v${h}h-${w}z`; });
    if (blocks.length) svg.append(sv("path", { d: blocks.join(""), fill: color, opacity: "0.55", class: "dronemark" }));
    const ltip = el("div", { className: "ltip", hidden: true });
    lane.append(svg, el("div", { className: "loopband" }), el("div", { className: "head" }), ltip);
    regionCards(tr, lane);
    for (const bk of guides) { const g = el("div", { className: "cguide" }); g.style.left = `${xStep(bk.a) * 100}%`; lane.append(g); }
    // Lane readout: the step, the track's value there, and the note it plays.
    lane.addEventListener("mousemove", (e) => {
      const r = lane.getBoundingClientRect(), [a, b] = tSpan(), t = a + ((e.clientX - r.left) / r.width) * (b - a), k = barAt(t);
      const bar = S.SCORE.bars[k]; if (!bar) return;
      let v = null; try { v = medianRow(view(trackField(tr)))[k]; } catch (_) { /* no view */ }
      const nn = S.FIRST_NOTE.get(`${ci}/${k}`), dr = S.SCORE.drone.find((d) => d.track === ci && d.level > 0 && t >= d.t && t < d.t + d.dur);
      if (drums) { ltip.textContent = `${bar.label} · ${drumWords(ci, k)}`; ltip.style.left = `${Math.min(r.width - 150, Math.max(0, e.clientX - r.left + 8))}px`; ltip.hidden = false; return; }
      ltip.textContent = `${bar.label} · ${v == null ? noiseWords(ci, k) : fmtAxis(v)}${nn ? ` · ${noteName(nn.midi)}` : dr ? ` · ${noteName(dr.midi)}` : ""}`;
      ltip.style.left = `${Math.min(r.width - 150, Math.max(0, e.clientX - r.left + 8))}px`; ltip.hidden = false;
    });
    lane.addEventListener("mouseleave", () => (ltip.hidden = true));
    lane.addEventListener("click", (e) => { const r = lane.getBoundingClientRect(); const [a, b] = tSpan(), t = a + ((e.clientX - r.left) / r.width) * (b - a);
      if (S.DRAW === tr.id && tr.strip?.fade?.drawn) { drawPoint(tr, barAt(t), 1 - (e.clientY - r.top) / r.height); return; } // Draw: a click places a fade point
      seek(t); });
    row.append(ctl, lane);
    rows.push(row);
  });
  $("tracks").replaceChildren(...rows);
  placeLoop(); placeHeads(nowT());
}
// The voice browser: every voice the track can take, grouped by family. Up and
// Down move, Space hears one note at the take's root, Enter assigns, Esc cancels.
// A track with no field value at a step rests, unless it is noise held at a fixed level.
function noiseWords(ci, k) {
  const x = S.SCORE.texture.find((q) => q.track === ci && q.bar === k && q.env?.length === 1 && q.env[0] > 0);
  return x ? `noise ${fmtAxis(x.env[0])}` : "rest";
}
function voiceBrowser(anchor, tr) {
  if (tr.emitter.type === "kernel" && tr.emitter.kernel === "field_noise") return; // noise has no voice to choose
  const vs = S.VOICES.voices || {}, kinds = Object.keys(S.RENDER.shared.kinds), em = tr.emitter;
  const allowed = em.type === "kernel" ? kinds.filter((k) => vs[k]?.family === "noise" || String(S.RENDER.shared.kinds[k].instrument).startsWith("synth:")) : kinds.filter((k) => vs[k] && vs[k].family !== "noise" && k !== "drone");
  let order = (S.VOICES.families || []).flatMap((f) => allowed.filter((k) => vs[k]?.family === f.id));
  if (!order.length) order = allowed; // voices.json missing: the render kinds by name
  if (!order.length) return;
  const list = el("ul", { className: "vlist", role: "listbox", tabIndex: 0 }); list.setAttribute("aria-label", `Voices for ${tr.name || tr.id}`);
  let at = Math.max(0, order.indexOf(tr.kind));
  const items = order.map((k, i) => {
    const li = el("li", { id: `vopt-${k}`, role: "option", className: "vopt" }, el("span", { className: "vl", textContent: vs[k].label }), el("span", { className: "vh", textContent: `${(S.VOICES.families.find((f) => f.id === vs[k].family) || {}).label} · ${vs[k].hint}` }));
    li.setAttribute("aria-selected", String(k === tr.kind));
    li.addEventListener("click", () => { at = i; pickIt(); });
    li.addEventListener("mousemove", () => { at = i; mark(); });
    return li;
  });
  list.append(...items);
  const mark = () => { items.forEach((li, i) => li.classList.toggle("at", i === at)); list.setAttribute("aria-activedescendant", items[at].id); items[at].scrollIntoView({ block: "nearest" }); };
  const pickIt = () => { const k = order[at]; closePopover(true); if (k !== tr.kind) { const ops = [{ op: "replace", path: `/tracks/@${tr.id}/kind`, value: k }]; const nn = nameFollows(tr, tr.kind, k); if (nn) ops.push({ op: "replace", path: `/tracks/@${tr.id}/name`, value: nn }); if (em.type === "kernel") { const p = vs[k]?.family !== "noise", has = em.params && "degree" in em.params; if (p && !has) ops.push({ op: "add", path: `/tracks/@${tr.id}/emitter/params/degree`, value: 0 }); if (!p && has) ops.push({ op: "remove", path: `/tracks/@${tr.id}/emitter/params/degree` }); } S.focusKey = `${nn || tr.name || tr.id} voice: ${vs[k].label}`; S.focusScope = null; edit(ops, `${tr.name || tr.id} voice: ${vs[k].label}`); } };
  const hear = async () => {
    const k = order[at]; if (vs[k]?.family === "noise") return;
    try { await ensureAudio(); await S.ASSETS.ensure([k]); if (!S.GRAPH) makePlayer(); if (S.CTX.state !== "running") await S.CTX.resume(); S.GRAPH.note({ t: 0, dur: 0.6, midi: S.DOC.harmony.root_midi + 12, vel: 0.6, pan: 0, voice: 0, bar: 0, kind: k, gain: 0.8 }, S.CTX.currentTime + 0.05); } catch (e) { toast(`Not heard: ${e.message}`); }
  };
  list.addEventListener("keydown", (e) => {
    if (e.key === "ArrowDown" || e.key === "ArrowUp") { e.preventDefault(); at = (at + (e.key === "ArrowDown" ? 1 : order.length - 1)) % order.length; mark(); say(`${vs[order[at]].label}, ${at + 1} of ${order.length}`); }
    else if (e.key === "Enter") { e.preventDefault(); pickIt(); }
    else if (e.key === " ") { e.preventDefault(); hear(); }
  });
  popover(anchor, `Instrument for ${tr.name || tr.id}`, el("div", {}, el("p", { className: "mute small xo", textContent: "Up and Down to move, Space to hear, Enter to choose." }), list));
  mark(); list.focus();
}
// Transport extras: Before/After, Pace and the Key pill.
const PACES = [0.06, 0.09, 0.125, 0.18, 0.25, 0.35, 0.5, 0.75, 1, 1.25, 1.5, 2];
const MEASURES = [1, 2, 3, 4, 5, 6, 7, 8, 10, 12, 14, 16, 24, 28, 30, 31]; // 1: no measures
export function renderTransport() {
  const x = $("transport-extra"), sp = S.DOC.clock.step_seconds;
  const ba = el("button", { type: "button", id: "beforebtn", textContent: "Before", title: "B · Hold on to hear the take as it was loaded" });
  ba.setAttribute("aria-pressed", String(S.BEFORE)); ba.disabled = !S.LOADED || !S.PLAYER;
  if (!S.PLAYER) ba.title = "B · Press Play first, then hold on to hear the take as it was loaded";
  ba.addEventListener("click", () => setBefore(!S.BEFORE));
  // Data only: the take with its made parts left out (drawn faders and pace, made series), shown
  // only when the take has some.
  const made = madeParts(), dn = el("button", { type: "button", id: "plainbtn", textContent: "Data only", hidden: !made.length });
  dn.title = `O · ${S.PLAYER ? "Hear" : "Press Play first, then hear"} the take without its made parts: ${made.map(madeWords).join("; ")}`;
  dn.setAttribute("aria-pressed", String(S.PLAIN)); dn.disabled = !S.PLAYER;
  dn.addEventListener("click", () => setPlain(!S.PLAIN));
  const k = PACES.findIndex((q) => Math.abs(q - sp) < 1e-9), down = el("button", { type: "button", textContent: "−", title: "Slower: longer steps" }), up = el("button", { type: "button", textContent: "+", title: "Faster: shorter steps" });
  const near = k >= 0 ? k : (() => { const i = PACES.findIndex((q) => q > sp); return i < 0 ? PACES.length : i; })();
  down.setAttribute("aria-label", "Slower"); up.setAttribute("aria-label", "Faster");
  down.disabled = sp >= PACES[PACES.length - 1]; up.disabled = sp <= PACES[0];
  const pace = (to) => edit([{ op: "replace", path: "/clock/step_seconds", value: to }], `pace ${to} s a step`);
  down.addEventListener("click", () => pace(PACES[Math.min(PACES.length - 1, k >= 0 ? k + 1 : near)]));
  up.addEventListener("click", () => pace(PACES[Math.max(0, (k >= 0 ? k : near) - 1)]));
  const h = S.DOC.harmony, mi = MODES.findIndex((m) => JSON.stringify(m[1]) === JSON.stringify(h.scale));
  const glyphKey = sv("svg", { viewBox: "0 0 48 8", width: "48", height: "8", "aria-hidden": "true" });
  const pcs = new Set(h.scale.map((q) => q % 12));
  for (let q = 0; q < 12; q++) glyphKey.append(sv("circle", { cx: 2 + q * 4, cy: 4, r: 1.6, class: q === 0 ? "groot" : pcs.has(q) ? "gon" : "goff" }));
  const key = el("button", { type: "button", className: "keypill", title: "3 · The take's key: open Harmony" }, el("span", { textContent: `${NOTE[h.root_midi % 12]} ${mi >= 0 ? MODES[mi][0] : "own mode"}` }), glyphKey);
  key.setAttribute("aria-label", `Key ${spoken(NOTE[h.root_midi % 12])} ${mi >= 0 ? MODES[mi][0] : "own mode"}: open Harmony`);
  key.addEventListener("click", () => showDock("harmony", true));
  const ms = S.DOC.clock.measure_steps ?? 1, less = el("button", { type: "button", textContent: "−", title: "Fewer steps a measure" }), more = el("button", { type: "button", textContent: "+", title: "More steps a measure" });
  less.setAttribute("aria-label", "Fewer steps a measure"); more.setAttribute("aria-label", "More steps a measure");
  const lower = MEASURES.filter((q) => q < ms).at(-1), upper = MEASURES.find((q) => q > ms);
  less.disabled = lower == null; more.disabled = upper == null;
  const fmtS = (q) => `${Number(q.toFixed(2))} s`;
  const meas = (to) => edit([to === 1 ? { op: "remove", path: "/clock/measure_steps" } : { op: "measure_steps" in S.DOC.clock ? "replace" : "add", path: "/clock/measure_steps", value: to }], to === 1 ? "no measures: one step each" : `${to} steps a measure, ${fmtS(to * sp)}`);
  less.addEventListener("click", () => meas(lower)); more.addEventListener("click", () => meas(upper));
  const snap = el("button", { type: "button", id: "snap", textContent: "Snap", title: "Loop, region and chord edges go to measure edges", hidden: ms === 1 });
  snap.setAttribute("aria-label", "Snap to measures"); snap.setAttribute("aria-pressed", String(S.SNAP));
  snap.addEventListener("click", () => { S.SNAP = !S.SNAP; renderTransport(); toast(S.SNAP ? "Edges go to measures." : "Edges go to steps."); });
  x.replaceChildren(ba, dn, el("span", { className: "pace", role: "group", "aria-label": "Pace" }, down, el("output", { className: "mono", textContent: `${+sp.toFixed(3)} s a step` }), up),
    el("span", { className: "pace", id: "measure", role: "group", "aria-label": "Measure" }, less, el("output", { className: "mono", textContent: ms === 1 ? "no measures" : `${ms} steps, ${fmtS(ms * sp)}` }), more, snap), key);
}
// The take's made parts (take.made), kept until the take changes.
export function madeParts() {
  if (!S.TAKE) return [];
  if (!S.MADE) { try { S.MADE = cmd("take.made", { take: S.TAKE }).made; } catch (_) { S.MADE = []; } }
  return S.MADE;
}
const PART_WORDS = { opening: "an opening", ending: "an ending", pace: "the pace", filter: "the whole mix's filter", space: "the whole mix's space", scenes: "the scenes", fade: "a fade", bright: "a brightness", series: "a made series", track: "a track", field: "a field" };
export const madeWords = (p) => `${PART_WORDS[p.part] || p.part}${["pace", "opening", "ending", "filter", "space", "scenes"].includes(p.part) ? "" : ` (${p.at})`}, ${p.how}`;
export function setPlain(on) {
  if (!S.PLAYER || !madeParts().length) { S.PLAIN = false; renderTransport(); return; }
  if (on) {
    let sc; try { sc = cmd("score.build", { plan: S.TAKE, plain: true }).score; } catch (e) { toast(`Data only cannot be built: ${e.message}`); return; }
    for (const k of ["tracks", "notes", "drone", "texture", "voices"]) sc[k] ||= [];
    if (sc.voices.length !== S.SCORE.voices.length) { toast("Data only has other voices than the take: it cannot be swapped in while playing."); return; }
    // The transport gives indices into the score it holds: hold the one the player plays.
    try { S.SESS.hold_plain(S.TAKE); } catch (e) { toast(`Data only cannot be built: ${e.message}`); return; }
    playScore(sc);
  } else { S.SESS.hold(S.TAKE); playScore(S.SCORE); }
  S.PLAIN = on; S.BEFORE = false;
  say(on ? "Playing the data only: the made parts are left out" : "Playing the take with its made parts");
  toast(on ? "Data only: the made parts are left out." : "The take with its made parts.");
  renderTransport();
}
export function setBefore(on) {
  if (!S.LOADED || !S.PLAYER) { S.BEFORE = false; renderTransport(); return; }
  if (on && S.LOADED.voices.length !== S.SCORE.voices.length) { toast("The take as loaded has other voices: Before needs the same sites."); return; }
  S.BEFORE = on; S.PLAIN = false; S.SESS.hold(on ? `${S.TAKE}.before` : S.TAKE); playScore(on ? S.LOADED : S.SCORE);
  say(on ? "Playing the take as loaded" : "Playing the take as it is now");
  toast(on ? "Before: the take as loaded." : "After: the take as it is now.");
  renderTransport();
}
// What a field means (units, what a larger number means, how it was made, its statistic), from
// the engine's field.describe, kept until the take changes.
export function describeField(field) {
  if (!field || !S.TAKE) return null;
  if (!S.DESC.has(field)) {
    let d = null; try { d = cmd("field.describe", { take: S.TAKE, field }).fields[0]; } catch (_) { /* not a field of this take */ }
    S.DESC.set(field, d);
  }
  return S.DESC.get(field);
}
export const unitsOf = (field) => describeField(field)?.units || "";
export const directionOf = (field) => describeField(field)?.direction || "";
// The heading and Explain say "not said which way is up" only for data of your own, opened or
// imported (D187): a shipped pack's field says it in its describe list (directionOf) alone.
export const headWayOf = (field) => { const w = directionOf(field); return w && !S.ENTRY?.own && /^not said/.test(w) ? "" : w; };
export function makingOf(field) {
  const d = describeField(field);
  if (!d?.method) return "";
  return [`made: ${d.method}`, d.fit || "", d.sign ? `sign: ${d.sign}` : ""].filter(Boolean).join("; ");
}
// The EDA's way of looking: kept per take in this browser, not in the take or Undo.
const EDA_DEF = { scale: "linear", bins: 12, marks: "line", voices: "all", median: true, loop: true, gaps: true, values: "played" };
const edaStyle = () => { try { return { ...EDA_DEF, ...JSON.parse(localStorage.getItem(`sg.studio.eda.${S.ENTRY?.id}.${S.TAKE}`) || "{}") }; } catch (_) { return { ...EDA_DEF }; } };
const setEdaStyle = (k, v) => { const st = { ...edaStyle(), [k]: v }; try { localStorage.setItem(`sg.studio.eda.${S.ENTRY?.id}.${S.TAKE}`, JSON.stringify(st)); } catch (_) { /* private mode */ } renderEda(); };
export function renderEda() {
  const tr = S.DOC.tracks.find((t) => t.id === S.selTrack), clear = (msg) => { hideTrace(); $("edastats").replaceChildren(el("span", { textContent: msg })); $("edahist").replaceChildren(); $("edaseries").replaceChildren(); S.EDA_DATA = null; };
  if (!tr) return clear("No track selected.");
  const f = trackField(tr);
  if (!f) { $("eda-h").textContent = `EDA · ${tr.name || tr.id}`; return clear(tr.emitter.type === "drums" ? "A drum track plays its pattern; its Sound cards show the layers that set accent, decay, hit chance and tuning." : tr.emitter.kernel === "field_noise" ? "This noise follows no field: its loudness, brightness and place are fixed." : "This track reads no field: its kernel shapes the sound from the source."); }
  let v;
  try { v = view(f); } catch (e) { const mk = makingOf(f); $("eda-h").textContent = `EDA · ${tr.name || tr.id}${mk ? ` · ${mk}` : ""}`; return clear(e.message); }
  // The measured values (D208): a layer with steps also shows the field it is of, as measured,
  // so the numbers under the transforms are never out of reach.
  const lay = tr.layer ? layerById(tr.layer) : null, of = lay && lay.of && (lay.steps || []).length ? lay.of : null;
  let sv0 = null; if (of) { try { sv0 = view(of); } catch (_) { /* not a field */ } }
  const src = sv0 ? measured(v, sv0, of) : null, mode = edaStyle().values;
  if (mode === "trace") { $("eda-h").textContent = `EDA · ${tr.name || tr.id} · Trace: one step, from the measured value to the note`; $("edastats").replaceChildren(el("span", { className: "grow" }), valuesPicker(!!src)); S.EDA_DATA = null; return renderTrace(tr, f, v); }
  hideTrace();
  if (src && mode === "measured") return renderEdaMeasured(tr, f, v, src, lay);
  const st = edaStyle(), all = v.rows.flatMap((r) => r.values), fin = all.filter((x) => x != null).sort((a, b) => a - b), units = unitsOf(f);
  const qname = `${f.slice(f.indexOf(".") + 1)}${units ? ` (${units})` : ""}`;
  const way = headWayOf(f), mk = makingOf(f);
  $("eda-h").textContent = `EDA · ${tr.name || tr.id} · ${f}${lay && of ? ` · of ${of} through ${stepList(lay)}` : ""}${units ? ` · ${units}` : ""}${way ? ` · ${way}` : ""}${mk ? ` · ${mk}` : ""}`;
  // Stats as one definition line (values, gaps, lowest, median, highest), gaps always counted.
  const u = units && units !== "0 to 1" ? ` ${units}` : "";
  const dl = el("dl", { className: "edadl" });
  const put = (k, x) => dl.append(el("dt", { textContent: k }), el("dd", { className: "mono", textContent: x }));
  put(v.rows.length === 1 ? "series" : "voices", String(v.rows.length)); put("values", String(fin.length)); put("gaps", String(all.length - fin.length));
  if (fin.length) { put("lowest", `${fmtAxis(fin[0])}${u}`); put("median", `${fmtAxis(midOf(fin))}${u}`); put("highest", `${fmtAxis(fin[fin.length - 1])}${u}`); }
  const sty = el("button", { type: "button", id: "edastyle", textContent: "Style", title: "How the charts draw: scale, bins, marks, voices (kept in this browser)" }); sty.setAttribute("aria-haspopup", "dialog");
  sty.addEventListener("click", () => edaStylePopover(sty, fin));
  const tab = el("button", { type: "button", id: "edatable", textContent: "Table", title: "The same numbers as a table" }); tab.setAttribute("aria-haspopup", "dialog");
  tab.addEventListener("click", () => edaTable(tab));
  const lines = el("div", { className: "edalines" }, dl); if (src) lines.append(src.dl);
  $("edastats").replaceChildren(lines, el("span", { className: "grow" }), valuesPicker(!!src), sty, tab);
  if (!fin.length) { $("edahist").replaceChildren(); $("edaseries").replaceChildren(); return; }
  const px = (id, d) => Math.round($(id).getBoundingClientRect().width) || d;
  const now = barAt(nowT());
  // Bins: a number, or the track's pitch levels (the binding's own level edges, rule 1 of 3.11).
  const b = tr.emitter.degree?.bind?.field === f ? tr.emitter.degree.bind : null;
  let bins = st.bins === "levels" && b && b.levels >= 2 ? null : (st.bins === "levels" ? 12 : st.bins), edgeLabels = null, mark = null;
  if (bins == null) {
    const L = b.levels, edges = Array.from({ length: L + 1 }, (_, k) => { const q = Math.max(0, Math.min(1, (k - 0.5) / (L - 1))); return b.domain[0] + (b.domain[1] - b.domain[0]) * (b.flip ? 1 - q : q); }).sort((x, y) => x - y);
    edges[0] = Math.min(edges[0], fin[0]); edges[L] = Math.max(edges[L], fin[fin.length - 1]); bins = edges;
    const h = S.DOC.harmony, n = h.scale.length, dm = (d) => h.root_midi + h.scale[((d % n) + n) % n] + 12 * Math.floor(d / n);
    edgeLabels = Array.from({ length: L }, (_, k) => noteName(dm(Math.round(b.range[0] + ((b.range[1] - b.range[0]) * (b.flip ? L - 1 - k : k)) / (L - 1)))));
    const m = medianRow(v)[now]; if (m != null) mark = edges.findIndex((e, k) => k < L && m >= e && m <= edges[k + 1]);
  }
  const counts = histChart($("edahist"), { values: fin, units: qname, W: px("edahist", 300), bins, mark, median: st.median, edgeLabels, color: trackColor(tr, S.DOC.tracks.indexOf(tr)) });
  $("edahist").setAttribute("aria-label", `Distribution of ${f}${units ? ` in ${units}` : ""}: ${counts.join(", ")} steps in ${counts.length} bins from low to high`);
  const names = v.rows.map((r) => (r.voice != null ? S.SCORE.voices[r.voice]?.name : null) || "");
  const log = st.scale === "log" && fin[0] > 0;
  let rows = v.rows.map((r, i) => ({ name: names[i], values: r.values, color: v.rows.length === 1 ? trackColor(tr, S.DOC.tracks.indexOf(tr)) : null })), band = null, legend = null;
  if (st.voices === "median" || v.rows.length > 4) {
    const med = medianRow(v);
    if (v.rows.length > 1) { band = { lo: v.labels.map((_, k) => { const xs = v.rows.map((r) => r.values[k]).filter((x) => x != null); return xs.length ? Math.min(...xs) : null; }), hi: v.labels.map((_, k) => { const xs = v.rows.map((r) => r.values[k]).filter((x) => x != null); return xs.length ? Math.max(...xs) : null; }), color: trackColor(tr, S.DOC.tracks.indexOf(tr)) }; legend = `median of ${v.rows.length} voices, band lowest to highest`; }
    rows = [{ name: "median", values: med, heavy: true, color: trackColor(tr, 0) }];
  }
  lineChart($("edaseries"), { W: px("edaseries", 900), labels: v.labels, rows, units: qname, now, log, marks: st.marks, band, legend, gaps: st.gaps, span: st.loop && S.loopOn ? [S.loopA, S.loopB] : null, onStep: say, tipMore: src ? src.tip : null });
  $("edaseries").setAttribute("aria-label", `${f}${units ? ` in ${units}` : ""} over the steps played${log ? " on a log scale" : ""}${src ? `; the readout also gives ${of} as measured` : ""}, ${band ? legend : `one line per voice: ${names.filter(Boolean).join(", ") || "one series"}`}. Left and Right step through it.`);
  S.EDA_DATA = { f, v, names, units, src };
}
const STEP_NAME = { fit: "Fit", rank: "Rank", slice: "Slice", usual: "Usual", smooth: "Smooth", diff: "Diff", crowd: "Crowd", measure: "Measure" };
const stepList = (lay) => (lay.steps || []).map((x) => `${STEP_NAME[x.op] || x.op}${x.log ? " (log)" : ""}`).join(", ");
// The source field lined up with the played view by step label and voice: per-row values, the
// stats line, and the readout's extra words.
function measured(v, w, of) {
  const at = new Map(w.labels.map((lb, k) => [lb, k])), vi = new Map(w.rows.map((r, i) => [r.voice ?? i, r]));
  const rows = v.rows.map((r, i) => { const s = vi.get(r.voice ?? i) || (w.rows.length === 1 ? w.rows[0] : null); return s ? v.labels.map((lb) => { const k = at.get(lb); return k == null ? null : s.values[k]; }) : v.labels.map(() => null); });
  const units = unitsOf(of), u = units && units !== "0 to 1" ? ` ${units}` : "", fin = rows.flat().filter((x) => x != null).sort((a, b) => a - b);
  const dl = el("dl", { className: "edadl src" }), put = (k, x) => dl.append(el("dt", { textContent: k }), el("dd", { className: "mono", textContent: x }));
  put("measured", `${of}${units ? ` (${units})` : ""}`); put("gaps", String(rows.flat().length - fin.length));
  if (fin.length) { put("lowest", `${fmtAxis(fin[0])}${u}`); put("median", `${fmtAxis(midOf(fin))}${u}`); put("highest", `${fmtAxis(fin[fin.length - 1])}${u}`); }
  const tip = (k) => { const xs = rows.map((r) => r[k]).filter((x) => x != null).sort((a, b) => a - b); return xs.length ? ` · measured ${fmtAxis(midOf(xs))}${u}${rows.length > 1 ? " (median)" : ""}` : " · measured: gap"; };
  return { of, rows, units, w, dl, tip, fin };
}
function valuesPicker(hasSrc) {
  const g = picker("EDA values", [{ value: "played", label: "Played", hint: "The values after the layer's steps: what the track plays" }, { value: "measured", label: "Measured", disabled: !hasSrc, hint: hasSrc ? "The field the layer is of, as measured, before any step" : "This track reads its field with no transform steps: played and measured are the same" }, { value: "trace", label: "Trace", hint: "One step at the playhead, from the measured value through each stage to the note heard" }], edaStyle().values === "measured" && !hasSrc ? "played" : edaStyle().values, (x) => setEdaStyle("values", x), { kind: "seg" });
  g.id = "edavalues"; return g;
}
// The same EDA, drawn from the measured field the layer is of (the playhead, loop span and Table
// stay); the stats line keeps the played values beside it.
function renderEdaMeasured(tr, f, v, src, lay) {
  const st = edaStyle(), fin = src.fin, units = src.units, qname = `${src.of.slice(src.of.indexOf(".") + 1)}${units ? ` (${units})` : ""}`;
  $("eda-h").textContent = `EDA · ${tr.name || tr.id} · ${src.of} as measured${units ? ` · ${units}` : ""} · played as ${f} through ${stepList(lay)}`;
  const pv = v.rows.flatMap((r) => r.values).filter((x) => x != null).sort((a, b) => a - b), pu = unitsOf(f), u = pu && pu !== "0 to 1" ? ` ${pu}` : "";
  const dl = el("dl", { className: "edadl" }), put = (k, x) => dl.append(el("dt", { textContent: k }), el("dd", { className: "mono", textContent: x }));
  put("played", `${f}${pu ? ` (${pu})` : ""}`); if (pv.length) { put("lowest", `${fmtAxis(pv[0])}${u}`); put("median", `${fmtAxis(midOf(pv))}${u}`); put("highest", `${fmtAxis(pv[pv.length - 1])}${u}`); }
  const sty = el("button", { type: "button", id: "edastyle", textContent: "Style", title: "How the charts draw: scale, bins, marks, voices (kept in this browser)" }); sty.setAttribute("aria-haspopup", "dialog");
  sty.addEventListener("click", () => edaStylePopover(sty, fin));
  const tab = el("button", { type: "button", id: "edatable", textContent: "Table", title: "The same numbers as a table" }); tab.setAttribute("aria-haspopup", "dialog");
  tab.addEventListener("click", () => edaTable(tab));
  $("edastats").replaceChildren(el("div", { className: "edalines" }, src.dl, dl), el("span", { className: "grow" }), valuesPicker(true), sty, tab);
  const names = v.rows.map((r) => (r.voice != null ? S.SCORE.voices[r.voice]?.name : null) || "");
  S.EDA_DATA = { f, v, names, units: pu, src };
  if (!fin.length) { $("edahist").replaceChildren(); $("edaseries").replaceChildren(); return; }
  const px = (id, d) => Math.round($(id).getBoundingClientRect().width) || d, col = trackColor(tr, S.DOC.tracks.indexOf(tr));
  const counts = histChart($("edahist"), { values: fin, units: qname, W: px("edahist", 300), bins: st.bins === "levels" ? 12 : st.bins, mark: null, median: st.median, edgeLabels: null, color: col });
  $("edahist").setAttribute("aria-label", `Distribution of ${src.of} as measured${units ? ` in ${units}` : ""}: ${counts.join(", ")} steps in ${counts.length} bins from low to high`);
  const log = st.scale === "log" && fin[0] > 0, many = st.voices === "median" || src.rows.length > 4;
  const mid = v.labels.map((_, k) => { const xs = src.rows.map((r) => r[k]).filter((x) => x != null).sort((a, b) => a - b); return xs.length ? midOf(xs) : null; });
  const rows = many ? [{ name: "median", values: mid, heavy: true, color: col }] : src.rows.map((r, i) => ({ name: names[i], values: r, color: src.rows.length === 1 ? col : null }));
  const pmid = medianRow(v), tipMore = (k) => (pmid[k] == null ? " · played: gap" : ` · played ${fmtAxis(pmid[k])}${u}`);
  lineChart($("edaseries"), { W: px("edaseries", 900), labels: v.labels, rows, units: qname, now: barAt(nowT()), log, marks: st.marks, legend: many && src.rows.length > 1 ? `median of ${src.rows.length} voices` : null, gaps: st.gaps, span: st.loop && S.loopOn ? [S.loopA, S.loopB] : null, onStep: say, tipMore });
  $("edaseries").setAttribute("aria-label", `${src.of} as measured${units ? ` in ${units}` : ""} over the steps played${log ? " on a log scale" : ""}; the readout also gives the played value. Left and Right step through it.`);
}
function edaStylePopover(anchor, fin) {
  const st = edaStyle(), body = el("div", { className: "edastyle" });
  const row = (label, group) => body.append(el("p", { className: "small mute", textContent: label }), group);
  const logOk = fin.length && fin[0] > 0;
  const tr = S.DOC.tracks.find((t) => t.id === S.selTrack), lv = tr?.emitter.degree?.bind?.levels >= 2;
  // Re-opened after each pick, with focus back on the option just picked.
  const again = () => {
    const a = document.activeElement, g = a?.closest("[aria-label]")?.getAttribute("aria-label"), txt = a?.textContent;
    closePopover(false); edaStylePopover(anchor, fin);
    const grp = [...document.querySelectorAll(".popover [aria-label]")].find((x) => x.getAttribute("aria-label") === g);
    [...(grp?.querySelectorAll("button") || [])].find((b) => b.textContent === txt)?.focus();
  };
  row("Scale", picker("EDA scale", [{ value: "linear", label: "Linear" }, { value: "log", label: "Log", disabled: !logOk, hint: logOk ? "Equal ratios take equal space" : "A value at zero or below has no log" }], st.scale, (x) => { setEdaStyle("scale", x); again(); }, { kind: "seg" }));
  if (!logOk) body.append(waits("Log waits", "Log needs every value above zero."));
  row("Bins", picker("EDA bins", [8, 12, 20].map((n) => ({ value: n, label: String(n) })).concat([{ value: "levels", label: "Levels", disabled: !lv, hint: lv ? "One bin per pitch level" : "The pitch is smooth: no levels" }]), st.bins, (x) => { setEdaStyle("bins", x); again(); }, { kind: "seg" }));
  row("Marks", picker("EDA marks", [["line", "Line"], ["points", "Points"], ["both", "Both"]].map(([v, l]) => ({ value: v, label: l })), st.marks, (x) => { setEdaStyle("marks", x); again(); }, { kind: "seg" }));
  row("Voices", picker("EDA voices", [{ value: "all", label: "All" }, { value: "median", label: "Median" }], st.voices, (x) => { setEdaStyle("voices", x); again(); }, { kind: "seg" }));
  const box = (k, label) => { const c = el("input", { type: "checkbox", checked: !!st[k] }); c.addEventListener("change", () => setEdaStyle(k, c.checked)); return el("label", { className: "check" }, c, ` ${label}`); };
  body.append(el("p", { className: "small mute", textContent: "Show" }), el("div", { className: "row" }, box("median", "median"), box("loop", "loop span"), box("gaps", "gaps")));
  body.append(el("p", { className: "small mute xo", textContent: "A way of looking: kept in this browser for this take, never in the take or its Undo." }));
  popover(anchor, "EDA style", body);
}
// The played steps by label, once a score.
const STEP_AT = new WeakMap();
const stepAt = () => { let m = STEP_AT.get(S.SCORE); if (!m) STEP_AT.set(S.SCORE, (m = new Map(S.SCORE.bars.map((b, k) => [b.label, k])))); return m; };
// The scene over played step i, or null. A scene cut by the play window counts from the window's
// edge; one wholly outside it, or around it, is not found (as its band is not drawn).
export function sceneAt(i) {
  if (!S.SCORE) return null;
  const idx = stepAt(), n = S.SCORE.bars.length;
  return (S.DOC?.scenes || []).find((c) => { const a = idx.get(c.from), z = idx.get(c.to); return (a != null || z != null) && (a ?? 0) <= i && i <= (z ?? n - 1); }) || null;
}
export function renderHud(force) {
  const i = barAt(nowT());
  // A scene is named as play enters it: at the next step, a loop's wrap, a seek or the start.
  const sc = S.PLAYER?.playing ? sceneAt(i) : null, enter = sc && sc.id !== S.lastScene ? `Scene ${sc.name || sc.id}.` : "";
  S.lastScene = sc?.id ?? null;
  if (!force && i === S.lastBar) { if (enter) say(enter); return; }
  const was = S.lastBar; S.lastBar = i;
  // A pace that leaves the calendar is said where it changes, once a section.
  const words = [];
  if (S.PLAYER?.playing && was != null && i === was + 1 && S.DOC.clock.pace) { const q = paceSections().find((s) => s.k === i); if (q) words.push(paceWords(q)); }
  if (enter) words.push(enter);
  if (words.length) say(words.join(" "));
  $("hudnow").textContent = barWords(i); $("now").textContent = barWords(i);
  if (S.PANE === "eda") traceStep();
  const compiled = new Set(S.SCORE.tracks.map((t) => t.id));
  $("hudrows").replaceChildren(...S.DOC.tracks.filter((t) => compiled.has(t.id)).map((tr) => {
    let v = null; try { v = medianRow(view(trackField(tr)))[i]; } catch (_) { /* no view */ }
    // D208: a layer with steps also gives its field as measured, at the same step.
    const lay = tr.layer ? layerById(tr.layer) : null; let m = null;
    if (lay && lay.of && (lay.steps || []).length && v != null) { try { const w = view(lay.of), k = w.labels.indexOf(S.SCORE.bars[i]?.label); if (k >= 0) { const x = medianRow(w)[k]; if (x != null) m = `${fmtAxis(x)}${unitsOf(lay.of) && unitsOf(lay.of) !== "0 to 1" ? ` ${unitsOf(lay.of)}` : ""}`; } } catch (_) { /* no view */ } }
    const sw = el("span", { className: "sw" }); sw.style.background = trackColor(tr, S.DOC.tracks.indexOf(tr));
    return el("div", { className: `hudrow${tr.id === S.selTrack ? " sel" : ""}` }, sw, el("span", { textContent: `${tr.name || tr.id}${heardTrack(tr) ? "" : " (silent)"}` }), el("span", { className: "v", textContent: tr.emitter.type === "drums" ? drumWords(S.SCORE.tracks.findIndex((x) => x.id === tr.id), i) : v == null ? noiseWords(S.SCORE.tracks.findIndex((x) => x.id === tr.id), i) : `${Math.abs(v) >= 100 ? v.toFixed(0) : v.toFixed(2)}${m ? ` · ${m}` : ""}`, title: m ? `played ${v.toFixed(2)}; ${lay.of} as measured ${m}${(S.VIEWS.get(lay.of)?.rows.length || 1) > 1 ? ", the median of its voices" : ""}` : "" }));
  }));
  // Explain also says, per field heard, what a larger number means, and "not said" where the source does not.
  if (S.explain) {
    const ways = [...new Set(S.DOC.tracks.filter((t) => compiled.has(t.id)).map(trackField).filter(Boolean))].map((f) => [f, headWayOf(f)]).filter(([, w]) => w);
    $("hudwords").textContent = [cmd("score.describe", { plan: S.TAKE, bar: i }).words, ...ways.map(([f, w]) => `${f}: ${w}.`)].join(" ");
  }
  if (!$("panel-map").hidden && !S.PLAYER?.playing) renderMap(false); // playing: frame() draws it
}
export function placeHeads(t) { const x = `${(xOf(t) * 100).toFixed(2)}%`; for (const h of document.querySelectorAll(".lane .head")) h.style.left = x; if (S.PANE === "drums") placeDrumHead(t); }
// Loop cards: spans saved in the take (`loops`, at most 32). A card loops its span now, or,
// while a loop plays, is queued to play after it (one queued at a time; the dashed card is next).
function renderLoopCards() {
  const box = $("loopcards"); if (!box || !S.DOC) return;
  const bars = S.SCORE.bars, idx = new Map(bars.map((b, i) => [b.label, i])), cards = S.DOC.loops || [];
  const kids = [];
  cards.forEach((c) => {
    const ia = idx.get(c.from), iz = idx.get(c.to), name = c.name || `${c.from} to ${c.to}`;
    const here = ia != null && iz != null;
    const on = here && S.loopOn && S.loopA === ia && S.loopB === iz, next = here && S.loopNext?.from === ia && S.loopNext?.to === iz;
    const go = el("button", { type: "button", textContent: name, disabled: !here, title: here ? `Loop ${name}: now, or after the loop playing${next ? " (queued next)" : ""}` : `${name} is outside the steps this take plays: widen its window to use it` });
    go.setAttribute("aria-pressed", String(on));
    if (next) go.setAttribute("aria-description", "Queued next");
    go.addEventListener("click", () => { if (here) { queueSpan(ia, iz); renderLoopCards(); } });
    const rm = el("button", { type: "button", textContent: "×", title: `Remove the card ${name}` });
    rm.setAttribute("aria-label", `Remove the card ${name}`);
    rm.addEventListener("click", () => edit([{ op: "replace", path: "/loops", value: cards.filter((x) => x.id !== c.id) }], `loop card ${name} removed`));
    kids.push(el("span", { className: `lcard${next ? " next" : ""}` }, go, rm));
  });
  const full = cards.length >= 32, a = bars[S.loopA], z = bars[S.loopB];
  const dup = cards.some((c) => c.from === a?.label && c.to === z?.label);
  const save = el("button", { type: "button", textContent: "Save as card", disabled: !S.loopOn || full || dup, title: !S.loopOn ? "Turn the loop on (L) to save its span as a card" : full ? "A take holds at most 32 loop cards: remove one first" : dup ? "This span is a card already" : `Keep ${a.label} to ${z.label} as a card, saved with the take` });
  save.addEventListener("click", () => {
    const used = new Set(cards.map((c) => c.id)); let k = 1; while (used.has(`l${k}`)) k++;
    edit([{ op: "add", path: S.DOC.loops ? "/loops/-" : "/loops", value: S.DOC.loops ? { id: `l${k}`, from: a.label, to: z.label } : [{ id: `l${k}`, from: a.label, to: z.label }] }], `loop card ${a.label} to ${z.label}`);
  });
  box.replaceChildren(...kids, save);
}
// "pitch: flow; loudness: flow; plays while: flow": each channel and the field bound to it, or
// "fixed". A drone and a kit say what they hold.
const CHANNELS = [["degree", "pitch"], ["velocity", "loudness"], ["bright", "brightness"], ["count", "notes"], ["pan", "pan"]];
export function drivesWords(tr) {
  const em = tr.emitter || {};
  if (em.type === "drums") return "the pattern; hits as the data asks";
  if (em.type === "kernel" && em.kernel === "field_noise") {
    const p = em.params || {};
    const np = [["level", "loudness"], ["bright", "brightness"], ["pan", "place"]]
      .filter(([k]) => p[k] != null && (p[k].bind?.field || k === "level"))
      .map(([k, w]) => `${w}: ${p[k].bind?.field || "fixed"}`);
    return np.length ? `noise; ${np.join("; ")}` : "noise";
  }
  if (em.type === "hold") {
    // A drone may read a field for its loudness or brightness, follow the chords, or play their bass.
    const hp = [["level", "loudness"], ["bright", "brightness"]].filter(([k]) => em[k]?.bind?.field).map(([k, w]) => `${w}: ${em[k].bind.field}`);
    if (em.bass) hp.push("the chords' bass"); else if (em.follow) hp.push("follows the chords");
    if (typeof em.gate === "string") hp.push(`plays while: ${em.gate}`);
    return hp.length ? `a held note; ${hp.join("; ")}` : "a held note: no data";
  }
  // A channel bound to a field is named; a fixed one only for pitch and loudness (the rest go unsaid).
  const parts = CHANNELS.filter(([k]) => em[k] != null && (em[k].bind?.field || k === "degree" || k === "velocity")).map(([k, w]) => `${w}: ${em[k].bind?.field || "fixed"}`);
  if (typeof em.gate === "string") parts.push(`plays while: ${em.gate}`);
  return parts.join("; ");
}
// Scenes: the take's mutes over a span (`scenes`, at most 16, spans may not overlap). Inside a
// scene's span its mutes replace the strips'; outside every span the strips hold. A scene is saved
// over the loop's span, as a loop card is, and is drawn as a band above the lanes.
const muteWords = (c) => `mutes ${c.mute?.length ? `${c.mute.length} track${c.mute.length === 1 ? "" : "s"}` : "nothing"}`;
function renderScenes() {
  const box = $("scenecards"); if (!box || !S.DOC) return;
  const bars = S.SCORE.bars, idx = new Map(bars.map((b, i) => [b.label, i])), scs = S.DOC.scenes || [];
  const put = (list, words) => edit([{ op: S.DOC.scenes ? "replace" : "add", path: "/scenes", value: list }], words);
  const a = bars[S.loopA], z = bars[S.loopB];
  // The scene a span from step ia to iz would overlap, other than `self`.
  const clash = (ia, iz, self) => scs.find((c) => c.id !== self && idx.has(c.from) && idx.has(c.to) && ia <= idx.get(c.to) && idx.get(c.from) <= iz);
  const bands = [];
  const kids = scs.map((c) => {
    const ia = idx.get(c.from), iz = idx.get(c.to), name = c.name || c.id, span = `${c.from} to ${c.to}`;
    if (ia != null && iz != null) { const l = xStep(ia) * 100, w = Math.max(0, xStep(iz + 1) * 100 - l); bands.push(el("div", { textContent: name, style: `left:${l}%;width:${w}%`, title: `${name}: ${span}, ${muteWords(c)}` })); }
    const nm = el("input", { type: "text", value: c.name || "", maxLength: 40, placeholder: c.id });
    nm.setAttribute("aria-label", `Scene name (${span})`);
    nm.addEventListener("change", () => {
      const v = nm.value.trim();
      if (!v || v === c.name) { nm.value = c.name || ""; return; }
      put(scs.map((x) => (x.id === c.id ? { ...x, name: v } : x)), `scene ${name} renamed ${v}`);
    });
    const other = S.loopOn && clash(S.loopA, S.loopB, c.id), same = S.loopOn && a.label === c.from && z.label === c.to;
    const mv = el("button", { type: "button", textContent: "Span", disabled: !S.loopOn || !!other || same, title: !S.loopOn ? "Turn the loop on (L) and set its span to move this scene there" : other ? `The loop's span overlaps the scene ${other.name || other.id}` : same ? "The scene already has the loop's span" : `Move ${name} to the loop's span, ${a.label} to ${z.label}` });
    mv.setAttribute("aria-label", `Move the scene ${name} to the loop's span${S.loopOn ? `, ${a.label} to ${z.label}` : ""}`);
    mv.addEventListener("click", () => put(scs.map((x) => (x.id === c.id ? { ...x, from: a.label, to: z.label } : x)), `scene ${name} now ${a.label} to ${z.label}`));
    const rm = el("button", { type: "button", textContent: "×", title: `Remove the scene ${name}` });
    rm.setAttribute("aria-label", `Remove the scene ${name}`);
    rm.addEventListener("click", () => put(scs.filter((x) => x.id !== c.id), `scene ${name} removed`));
    const card = el("span", { className: "lcard" }, nm, el("span", { className: "span", textContent: `${span} · ${muteWords(c)}` }), mv, rm);
    card.setAttribute("role", "group"); card.setAttribute("aria-label", `Scene ${name}: ${span}, ${muteWords(c)}`);
    return card;
  });
  const full = scs.length >= 16, hit = S.loopOn && clash(S.loopA, S.loopB, null);
  const save = el("button", { type: "button", textContent: "Save mutes as scene", disabled: !S.loopOn || full || !!hit, title: !S.loopOn ? "Turn the loop on (L) to save the mutes as a scene over its span" : full ? "A take holds at most 16 scenes: remove one first" : hit ? `The loop's span overlaps the scene ${hit.name || hit.id}: scenes may not overlap` : `Keep the tracks muted now as a scene over ${a.label} to ${z.label}: there these mutes replace the strips'` });
  save.addEventListener("click", () => {
    const used = new Set(scs.map((c) => c.id)); let k = 1; while (used.has(`c${k}`)) k++;
    const mute = S.DOC.tracks.filter((t) => t.strip.mute).map((t) => t.id);
    put([...scs, { id: `c${k}`, name: `Scene ${k}`, mute, from: a.label, to: z.label }], `scene ${k} over ${a.label} to ${z.label}, ${muteWords({ mute })}`);
  });
  box.replaceChildren(...kids, save);
  $("scenebands")?.replaceChildren(...bands);
  // F8: the Scenes row shows once a scene exists; the loop's controls once the loop is on or a
  // loop card or scene is kept (L opens them).
  const row = document.querySelector(".scenerow"); if (row) row.style.display = scs.length ? "" : "none";
  $("loopset").style.display = S.loopOn || S.DOC.clock?.play || (S.DOC.loops || []).length || scs.length ? "" : "none";
}
function placeLoop() {
  renderLoopCards(); renderScenes();
  const b = S.SCORE.bars, a = b[S.loopA], z = b[S.loopB];
  const l = xOf(a.t) * 100, w = Math.max(0, xOf(z.t + z.dur) * 100 - l);
  for (const band of document.querySelectorAll(".loopband")) { band.hidden = !S.loopOn; band.style.left = `${l}%`; band.style.width = `${w}%`; }
  $("loopa").value = String(S.loopA); $("loopb").value = String(S.loopB);
  $("loopaout").textContent = barWords(S.loopA); $("loopbout").textContent = barWords(S.loopB);
  $("loop").setAttribute("aria-pressed", String(S.loopOn)); $("loop").textContent = S.loopOn ? `Loop ${a.label} to ${z.label}` : "Loop"; $("loop").title = `L · ${S.loopOn ? `${a.label} to ${z.label}. ` : ""}Loop the span set under the tracks`;
  // The take's play window: keep the loop's span as the take's own, or play the whole take again.
  const win = S.DOC.clock.play;
  $("window").textContent = win ? "Play all" : "Keep as window";
  $("window").setAttribute("aria-label", win ? `Play all: the take's window is ${win[0]} to ${win[1]}` : `Keep as window: ${a.label} to ${z.label}, saved with the take`);
  $("window").title = $("window").getAttribute("aria-label");
  $("window").setAttribute("aria-pressed", String(!!win));
}
export function setWindow() {
  const win = S.DOC.clock.play, b = S.SCORE.bars;
  const drop = [...(S.DOC.loop_span ? [{ op: "remove", path: "/loop_span" }] : []), ...(S.DOC.loop_on ? [{ op: "remove", path: "/loop_on" }] : [])]; // the loop goes back to the page's own, in the same edit
  if (win) { if (edit([{ op: "replace", path: "/clock/play", value: null }, ...drop], "the whole take plays")) { S.loopA = 0; S.loopB = S.SCORE.bars.length - 1; S.loopOn = false; applyLoop(); } return; }
  const a = b[Math.min(S.loopA, S.loopB)].label, z = b[Math.max(S.loopA, S.loopB)].label;
  if (edit([{ op: "play" in S.DOC.clock ? "replace" : "add", path: "/clock/play", value: [a, z] }, ...drop], `the take plays ${a} to ${z}`)) { S.loopA = 0; S.loopB = S.SCORE.bars.length - 1; S.loopOn = false; applyLoop(); }
}
// The same place in another score's steps: as far into the step sounding at `t`, into the opening
// before the first step, or past the last; the first step where that step is not played there.
export function sameStep(from, to, t) {
  if (!from.length || !to.length) return 0;
  const i = from.findLastIndex((b) => b.t <= t), x = from[Math.max(0, i)], y = to.find((b) => b.label === x.label);
  if (i < 0) return x.t > 0 ? (t / x.t) * to[0].t : t;
  if (!y) return to[0].t;
  if (i === from.length - 1 && t >= x.t + x.dur) return y.t + y.dur + (t - x.t - x.dur); // the ending
  return y.t + Math.min(0.999, (t - x.t) / x.dur) * y.dur;
}
// Steps `from` to `to` (labels) as a loop in the seconds of `bars`; null where they are not played.
const spanIn = (bars, from, to) => { const x = bars.find((b) => b.label === from), z = bars.find((b) => b.label === to); return x && z ? { a: x.t, b: z.t + z.dur } : null; };
const sameTimes = (a, b) => a.length === b.length && a.every((x, i) => x.t === b[i].t && x.dur === b[i].dur && x.label === b[i].label);
// Gives the player a score. Where its steps start at other times (a new pace or play window, Before,
// Data only), the place and the loops move with their steps: kept in seconds, a loop near the end
// of a take made shorter would play on past it, in silence.
export function playScore(sc) {
  const P = S.PLAYER, a = P.score.bars, b = sc.bars, now = S.SCORE.bars;
  if (sameTimes(a, b)) { P.swap(sc); return; }
  const at = sameStep(a, b, P.now());
  // A loop still queued, or fixed at a wrap not heard yet, stays queued.
  const q = P.next || P.clock.map((c) => c.loop).find((l) => l?.la && l !== P.heard), span = q?.la && spanIn(b, q.la, q.lz);
  const ia = span ? now.findIndex((y) => y.label === q.la) : -1, iz = span ? now.findIndex((y) => y.label === q.lz) : -1;
  const loop = S.loopOn ? spanIn(b, now[S.loopA].label, now[S.loopB].label) : null;
  const next = loop && ia >= 0 && iz >= 0 && span.b - span.a >= LOOK ? { ...q, ...span, from: ia, to: iz, skip: q.skip ?? 0 } : null; // it lands at a loop's end
  S.loopNext = next && { from: ia, to: iz, late: next.skip > 0 };
  P.move(sc, at, loop, next);
  if (P.playing) S.starts++; else S.idleT = at;
}
export function applyLoop(keep = false) {
  const b = S.SCORE.bars;
  if (keep) keepLoop();
  const L = S.loopOn && S.PLAYER ? spanIn(S.PLAYER.score.bars, b[S.loopA].label, b[S.loopB].label) : null; // Before may run at another pace
  S.PLAYER?.setLoop(L?.a ?? null, L?.b ?? null);
  S.loopNext = null; // setting the span cuts over now, and empties the queue
  placeLoop();
}
// Queues steps `ia` to `iz` to loop after the loop playing ends; with no loop playing, loops them
// now. Says what it did, or why not. Returns the pick and its words.
export function queueSpan(ia, iz) {
  const b = S.SCORE.bars, x = b[ia], z = b[iz];
  const Q = { ...(spanIn(S.PLAYER?.score.bars ?? b, x.label, z.label) || { a: x.t, b: z.t + z.dur }), from: ia, to: iz, la: x.label, lz: z.label, name: `${x.label} to ${z.label}` };
  const r = S.loopOn && S.PLAYER?.playing ? S.PLAYER.queueLoop(Q) : { kind: "set", next: null, was: null };
  const playing = `${b[S.loopA].label} to ${b[S.loopB].label}`, was = r.was ? S.loopNext : null; // a loop already fixed at a wrap is not replaced
  if (r.kind === "set") { S.loopA = ia; S.loopB = iz; S.loopOn = true; applyLoop(true); }
  else if (r.kind !== "short") S.loopNext = r.next ? { from: ia, to: iz, late: r.kind === "late" } : null;
  const words = pickWords(r.kind, Q.name, playing, was && { name: `${b[was.from].label} to ${b[was.to].label}` });
  toast(words);
  return { kind: r.kind, words };
}
// The player has reached a queued loop: it is the loop now.
export function loopLanded(N) {
  if (N.from == null) return;
  S.loopA = N.from; S.loopB = N.to;
  if (S.loopNext?.from === N.from && S.loopNext?.to === N.to) S.loopNext = null;
  keepLoop(); placeLoop(); say(`Looping ${S.SCORE.bars[N.from].label} to ${S.SCORE.bars[N.to].label}.`);
}

