// The studio: the Sound section, per track (channels, timing, rhythm, drums, range, stereo). Split from studio.js.
import { el, fmtAxis, glyph, picker, roving, sv } from "./studio_ui.js";
import { $, barAt, layerById, layerColor, noteName, nowT, S, say, toast, trackColor, view, waits } from "./studio_state.js";
import { edit, nameFollows, renameTrack, soundFor, trackField } from "./studio_edits.js";
import { cellRate, DRUMS, kitFor } from "./studio_pane.js";
import { regionEditor, regionFromLoop, splitTrackAt } from "./studio_harmony.js";
import { ensureAudio, makePlayer } from "./studio_playback.js";
import { BRIGHT, FADE, faderCard } from "./studio_fader.js";
import { figureCard } from "./studio_figure.js";
// ---- Sound (the Brewer's channels, per track) ---------------------------------------------
// Each channel a track's emitter carries: pitch (scale degree), loudness, brightness (a low-pass
// corner, 300 Hz to 4.8 kHz). A channel is at rest (a fixed value) or follows a field through a
// range, flipped or not, smooth or in the Brewer's levels (2 to 7).
export const CHANNELS = [
  { key: "degree", name: "Pitch", unit: "scale degrees", lo: 0, hi: 36, step: 1, round: true, rest: 4, notes: true, hint: "Which note of the scale: higher values climb the scale." },
  { key: "velocity", name: "Loudness", unit: "0 to 1", lo: 0, hi: 1, step: 0.05, rest: 0.5, notes: true, hint: "How hard each note is struck." },
  { key: "level", name: "Loudness", unit: "0 to 1", lo: 0, hi: 1, step: 0.01, rest: 0.2, held: true, hint: "How loud the held tone is." },
  { key: "bright", name: "Brightness", unit: "0 to 1", lo: 0, hi: 1, step: 0.05, rest: null, notes: true, held: true, hint: "How dull or bright the tone is: a low-pass filter opens in equal octave steps." },
];
export const NOISE_CHANNELS = [
  { key: "level", name: "Loudness", unit: "0 to 1", lo: 0, hi: 1, step: 0.05, rest: 0.5, noise: true, hint: "How loud the noise band is." },
  { key: "bright", name: "Brightness", unit: "0 to 1", lo: 0, hi: 1, step: 0.05, rest: null, fixedDef: 0.5, noise: true, hint: "The band's centre, 250 Hz to 6 kHz, spaced evenly by ear." },
  { key: "pan", name: "Place", unit: "-1 to 1", lo: -1, hi: 1, step: 0.05, rest: 0, optZero: true, noise: true, hint: "Left to right across the stereo field." },
];
const isFieldNoise = (em) => em?.type === "kernel" && em.kernel === "field_noise";
const SPAN = (layer) => layer && /^(fit|rank)$/.test((layer.steps || []).at(-1)?.op || "");
export function domainFor(field) {
  if (SPAN(layerById(field))) return [0, 1];
  try {
    const xs = view(field).rows.flatMap((r) => r.values).filter((x) => x != null);
    // A loop, not Math.min(...xs): a long series overflows the call stack.
    let lo = Infinity, hi = -Infinity;
    for (const x of xs) { if (x < lo) lo = x; if (x > hi) hi = x; }
    if (xs.length) return hi > lo ? [lo, hi] : [lo, lo + 1];
  } catch (_) { /* no view */ }
  return [0, 1];
}
// A drone's note: it stays, moves with each chord's root, or plays the bass, which a chord
// block may set apart from its root (Harmony, Chord bass). No data pitch moves either way.
function movesCard(tr, who, path) {
  const em = tr.emitter, h = S.DOC.harmony, chords = (h.progression || []).length > 0 || !!h.changes || !!h.loop;
  const cur = em.bass ? "bass" : em.follow ? "chord" : "stay";
  const why = "The take has no chords to move with: add a progression in Harmony (3) first";
  const opts = [{ value: "stay", label: "Stays", hint: "The drone holds its own note throughout" },
    { value: "chord", label: "The chord", hint: chords ? "The note moves with each chord's root" : why, disabled: !chords },
    { value: "bass", label: "The bass", hint: chords ? "The note plays each chord's bass, which may sit apart from its root" : why, disabled: !chords }];
  return el("div", { className: "card", "data-fold": "moves-with" }, el("h3", { textContent: "Moves with" }), picker(`${who} moves with`, opts, cur, (v) => {
    if (v !== "stay" && !chords) { toast(why); return; }
    const ops = [];
    const put = (k, on) => { if (on && !em[k]) ops.push({ op: "add", path: `${path}/emitter/${k}`, value: true }); else if (!on && em[k] != null) ops.push({ op: "remove", path: `${path}/emitter/${k}` }); };
    put("follow", v === "chord"); put("bass", v === "bass");
    if (ops.length) edit(ops, `${who} ${v === "stay" ? "stays on its note" : v === "chord" ? "moves with the chord" : "plays the bass"}`);
  }, { kind: "seg" }));
}
// Brightness: the fader card on strip.bright, and "Same as the fade": the fade's points or
// binding at half its value (the fade runs 0 to 2, brightness 0 to 1), so louder is brighter.
function brightCard(tr, who, path) {
  const card = faderCard(BRIGHT, `${path}/strip/bright`, tr.strip?.bright ?? null, who), f = tr.strip?.fade;
  const same = el("button", { type: "button", textContent: "Same as the fade", disabled: !f, title: f ? "Brightness follows the fade: louder is brighter" : "The track has no fade to follow: set a fade above first" });
  same.addEventListener("click", () => {
    if (!f) return;
    const half = (x) => Math.min(1, Math.max(0, x / 2));
    const v = f.drawn ? { drawn: { ...f.drawn, points: f.drawn.points.map(([l, x]) => [l, half(x)]) } } : { bind: { ...f.bind, range: f.bind.range.map(half) } };
    edit([{ op: tr.strip?.bright ? "replace" : "add", path: `${path}/strip/bright`, value: v }], `${who}: brightness follows the fade`);
  });
  card.append(el("div", { className: "row" }, same));
  return card;
}
export function renderSound() {
  const tr = S.DOC.tracks.find((t) => t.id === S.selTrack), box = $("sound");
  if (!tr) { box.replaceChildren(el("p", { className: "mute small", textContent: "Select a track to shape its sound." })); return; }
  const em = tr.emitter, who = tr.name || tr.id, path = `/tracks/@${tr.id}`;
  const nm = el("input", { type: "text", id: "trackname", className: "who", value: tr.name || "", maxLength: 120, placeholder: tr.id, autocomplete: "off", spellcheck: false });
  nm.setAttribute("aria-label", "Track name");
  nm.title = "The track's name: Enter to keep it. It follows a change of instrument where it names the old one";
  const keepName = () => { if (!renameTrack(tr, nm.value)) nm.value = tr.name || ""; };
  nm.addEventListener("change", keepName);
  nm.addEventListener("keydown", (e) => { if (e.key === "Enter") { e.preventDefault(); nm.blur(); } else if (e.key === "Escape") { nm.value = tr.name || ""; nm.blur(); } e.stopPropagation(); });
  const kids = [nm];
  const rc = regionEditor(tr); if (rc) kids.push(rc);
  const mk = el("button", { type: "button", textContent: "Region from loop", title: "A region over the loop span: the track then plays only inside its regions" });
  mk.addEventListener("click", regionFromLoop);
  const sp = el("button", { type: "button", textContent: "Split at playhead", title: "S · Split the track (or its region) at the playhead" });
  sp.addEventListener("click", () => splitTrackAt(barAt(nowT())));
  kids.push(el("div", { className: "row full regionrow" }, mk, sp, el("span", { className: "mute small", textContent: (tr.regions || []).length ? `${tr.regions.length} region${tr.regions.length === 1 ? "" : "s"}` : "whole take" })));
  const fade = em.type === "kernel" ? null : faderCard(FADE, `${path}/strip/fade`, tr.strip?.fade ?? null, who);
  if (em.type === "drums") { kids.push(...drumCards(tr), fade, timingCard(tr, who, path)); box.replaceChildren(...kids); return; }
  // Voice: family tiles, then the family's voices as chips; the families
  // and their voices come from data/voices.json. A texture takes the noise band or a synth voice.
  const vs = S.VOICES.voices || {}, kinds = Object.keys(S.RENDER.shared.kinds), fNoise = isFieldNoise(em);
  const allowed = em.type === "kernel" ? (fNoise ? [] : kinds.filter((k) => vs[k]?.family === "noise" || String(S.RENDER.shared.kinds[k].instrument).startsWith("synth:")))
    : em.type === "hold" ? [] : kinds.filter((k) => vs[k] && vs[k].family !== "noise" && k !== "drone");
  const setKind = (k) => {
    if (k === tr.kind) return;
    const ops = [{ op: "replace", path: `${path}/kind`, value: k }];
    const nn = nameFollows(tr, tr.kind, k); if (nn) ops.push({ op: "replace", path: `${path}/name`, value: nn });
    if (em.type === "kernel") {
      const pitched = vs[k]?.family !== "noise", has = em.params && "degree" in em.params;
      if (pitched && !has) ops.push({ op: "add", path: `${path}/emitter/params/degree`, value: 0 });
      if (!pitched && has) ops.push({ op: "remove", path: `${path}/emitter/params/degree` });
    }
    edit(ops, `${who} voice: ${vs[k]?.label || k}`);
  };
  // Plays as, first in the Instrument card: a track that plays a field is notes, a drone or noise; one
  // edit swaps its emitter. Noise needs one value a step: a step field, or a
  // field of one voice. A drone reads step fields only.
  let playsAs = null;
  const fieldInfo = S.FIELD_LIST.find((f) => f.name === trackField(tr));
  if (fNoise || (fieldInfo && (em.type === "series" || em.type === "hold"))) {
    // Noise with every control fixed follows no field, so there is nothing for notes or a drone to read.
    const curAs = fNoise ? "field_noise" : em.type, none = !fieldInfo, first = "Needs a field: let Loudness follow one first";
    const many = fieldInfo?.voices > 1, one = many ? `Needs one value a step; this field has ${fieldInfo.voices} voices` : null;
    const single = fieldInfo?.voices === 1, bed = many ? one : single ? "A drone reads a field of the whole take; this one belongs to a voice" : null;
    playsAs = picker(`${who} plays as`, [
      { value: "series", label: "Notes", disabled: none, hint: none ? first : "One voice struck each step, its pitch from the field" },
      { value: "hold", label: "Drone", disabled: none || many || single, hint: none ? first : bed || "A held tone whose level follows the field" },
      { value: "field_noise", label: "Noise", disabled: many, hint: one || "A band of noise whose loudness follows the field" },
    ], curAs, (to) => {
      const t = soundFor(to === "series" ? "notes" : to === "field_noise" ? "noise" : "drone", trackField(tr), tr.name || tr.id);
      // Disallowed strip, cap, timing, sampler or region fields are cleared in the same edit.
      const extra = to === "hold" ? [
        ...(tr.jitter != null ? [{ op: "remove", path: `${path}/jitter` }] : []),
        ...(tr.strip?.pan != null ? [{ op: "remove", path: `${path}/strip/pan` }] : []),
        ...(tr.cap != null ? [{ op: "remove", path: `${path}/cap` }] : []),
        ...(tr.sampler != null ? [{ op: "remove", path: `${path}/sampler` }] : []),
        ...(tr.octave ? [{ op: "remove", path: `${path}/octave` }] : []),
        ...((tr.regions || []).some((r) => r.kind || r.octave) ? [{ op: "replace", path: `${path}/regions`, value: tr.regions.map((r) => { const y = { ...r }; delete y.kind; delete y.octave; return y; }) }] : []),
      ] : to === "field_noise" ? [
        ...(tr.jitter != null ? [{ op: "remove", path: `${path}/jitter` }] : []),
        ...(tr.strip?.pan != null ? [{ op: "remove", path: `${path}/strip/pan` }] : []),
        ...(tr.strip?.fade != null ? [{ op: "remove", path: `${path}/strip/fade` }] : []),
        ...(tr.strip?.bright != null ? [{ op: "remove", path: `${path}/strip/bright` }] : []),
        ...((tr.strip?.level ?? 1) > 2 ? [{ op: "replace", path: `${path}/strip/level`, value: 2 }] : []),
        ...(tr.cap != null ? [{ op: "remove", path: `${path}/cap` }] : []),
        ...(tr.sampler != null ? [{ op: "remove", path: `${path}/sampler` }] : []),
        ...(tr.octave ? [{ op: "remove", path: `${path}/octave` }] : []),
        ...((tr.regions || []).some((r) => r.kind || r.harmony || r.octave) ? [{ op: "replace", path: `${path}/regions`, value: tr.regions.map((r) => { const y = { ...r }; delete y.kind; delete y.harmony; delete y.octave; return y; }) }] : []),
      ] : [];
      edit([{ op: "replace", path: `${path}/kind`, value: t.kind }, { op: "replace", path: `${path}/emitter`, value: t.emitter }, ...extra], `${who} plays as ${to === "series" ? "notes" : to === "field_noise" ? "noise" : "a drone"}`);
    }, { kind: "seg" });
  }
  // The row's caption, and the row; left out of the folded bar's summary where a voice says more.
  const asRow = playsAs ? [el("p", { className: "small mute", textContent: "Plays as" }), playsAs] : [];
  if (playsAs && allowed.length) playsAs.dataset.nosum = "";
  if (asRow.length && !allowed.length) kids.push(el("div", { className: "card full", "data-fold": "voice" }, el("h3", { textContent: "Instrument" }), ...asRow));
  if (allowed.length) {
    const fam = vs[tr.kind]?.family, fams = (S.VOICES.families || []).filter((f) => allowed.some((k) => vs[k]?.family === f.id));
    const tiles = picker(`${who} voice family`, fams.map((f) => ({ value: f.id, label: f.label, svg: glyph(f.glyph), hint: allowed.filter((k) => vs[k]?.family === f.id).map((k) => vs[k].label).join(", ") })), fam,
      (fid) => setKind(allowed.find((k) => vs[k]?.family === fid)), { kind: "tiles" });
    const chipsRow = picker(`${who} voice`, allowed.filter((k) => vs[k]?.family === fam).map((k) => ({ value: k, label: vs[k].label, hint: vs[k].hint })), tr.kind, setKind, { kind: "chips" });
    kids.push(el("div", { className: "card full", "data-fold": "voice" }, el("h3", { textContent: "Instrument" }), ...asRow, tiles, chipsRow, el("p", { className: "hint", textContent: vs[tr.kind]?.hint || "" })));
  }
  if (em.type === "kernel" && !fNoise) {
    // A pitched texture holds one scale note, the root unless set (`degree`).
    if (vs[tr.kind]?.family !== "noise") {
      const h = S.DOC.harmony, n = h.scale.length, d0 = em.params?.degree ?? 0;
      const degs = Array.from({ length: n + 1 }, (_, d) => ({ value: d, label: noteName(h.root_midi + h.scale[d % n] + 12 * Math.floor(d / n)), aria: `degree ${d}, ${noteName(h.root_midi + h.scale[d % n] + 12 * Math.floor(d / n))}` }));
      kids.push(el("div", { className: "card full", "data-fold": "held-note" }, el("h3", { textContent: "Held note" }), picker(`${who} held note`, degs, d0, (d) => edit([{ op: "degree" in (em.params || {}) ? "replace" : "add", path: `${path}/emitter/params/degree`, value: d }], `${who} holds ${degs[d].label}`), { kind: "seg" }),
        el("p", { className: "hint", textContent: "The texture's envelope shapes this one note of the take's scale." })));
    }
    box.replaceChildren(...kids); return;
  }
  const set = (sub, value, words) => edit([{ op: sub in em || sub.includes("/") ? "replace" : "add", path: `${path}/emitter/${sub}`, value }], `${who}: ${words}`);
  const setParam = (sub, value, words) => {
    const ps = em.params || {};
    if (value == null) { if (sub in ps) edit([{ op: "remove", path: `${path}/emitter/params/${sub}` }], `${who}: ${words}`); return; }
    edit([{ op: sub in ps || sub.includes("/") ? "replace" : "add", path: `${path}/emitter/params/${sub}`, value }], `${who}: ${words}`);
  };
  if (em.type === "series" || em.type === "hold") kids.push(rhythmCard(tr, who, path));
  if (em.type === "series") kids.push(figureCard(tr, who, path, { keepLength, domainFor }));
  if (em.type === "hold") kids.push(movesCard(tr, who, path));
  if (em.type === "series" || em.type === "pattern") kids.push(timingCard(tr, who, path));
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
    const fine = ring < 0.25 || (ring * 4) % 1 !== 0; // a length between the quarters keeps its place on the slider
    const len = el("input", { type: "range", min: fine ? "0.01" : "0.25", max: String(Math.max(4, Math.ceil(ring))), step: fine ? "0.01" : "0.25", value: String(ring) });
    len.setAttribute("aria-label", `${who} note length`);
    const unit = tr.sampler ? "slot" : "step", lw = (x) => `${x} ${unit}${x === 1 ? "" : "s"}`;
    len.setAttribute("aria-valuetext", lw(ring));
    const out = el("output", { className: "mono", textContent: lw(ring) });
    len.addEventListener("input", () => { out.textContent = lw(Number(len.value)); len.setAttribute("aria-valuetext", out.textContent); });
    len.addEventListener("change", () => { LONG.delete(`${S.entryGen}:${S.TAKE}:${path}`); set("ring_slots", Number(len.value), `notes ring ${lw(Number(len.value))}`); });
    const rings = vs[tr.kind] && !vs[tr.kind].sustains && em.tie;
    const stg = el("input", { type: "range", min: "0", max: "1", step: "0.1", value: String(em.stagger ?? 0) });
    const sw = (x) => (x > 0 ? `${Math.round(x * 100)}% of a step` : "together");
    stg.setAttribute("aria-label", `${who} stagger`); stg.setAttribute("aria-valuetext", sw(em.stagger ?? 0));
    const so = el("output", { className: "mono", textContent: sw(em.stagger ?? 0) });
    stg.addEventListener("input", () => { so.textContent = sw(Number(stg.value)); stg.setAttribute("aria-valuetext", so.textContent); });
    stg.addEventListener("change", () => set("stagger", Number(stg.value), Number(stg.value) > 0 ? `voices staggered across ${sw(Number(stg.value))}` : "voices start together"));
    kids.push(el("div", { className: "card full", "data-fold": "articulation" }, el("h3", { textContent: "Articulation" }), art, el("label", { className: "lenrow" }, "Length", len, out),
      voicesOf(em) > 1 ? el("label", { className: "lenrow" }, "Stagger", stg, so) : null,
      tr.sampler && (em.tie || em.glide) ? waits("Carry and Follow wait", "Carry and Follow wait while a rhythm is set.") : null,
      tr.sampler?.between === "hold" ? waits("Length waits", "Length waits while the rhythm holds between hits.") : null,
      rings ? el("p", { className: "mute small xo", textContent: `${vs[tr.kind].label} rings out: a carried note fades before it ends.` }) : null,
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
    kids.push(el("div", { className: "card", "data-fold": "drone-pitch" }, el("h3", { textContent: "Drone pitch" }), el("label", { className: "stack" }, `Held at ${noteName(em.midi)}`, m)));
  }
  // Only fields of a shape this track can read: a drone or noise reads step fields; a voice
  // track reads step fields and fields of its own voices. Bound fields always stay listed.
  const own = S.FIELD_LIST.find((f) => f.name === trackField(tr));
  const fits = (id) => {
    const f = S.FIELD_LIST.find((x) => x.name === id);
    if (!f || !S.FIELD_LIST.length) return true; // not listed: the engine judges
    if (f.voices == null) return true;
    if (fNoise) return f.voices === 1;
    return em.type !== "hold" && own && own.voices != null && f.first_voice === own.first_voice && f.voices === own.voices;
  };
  const chList = fNoise ? NOISE_CHANNELS : CHANNELS;
  const readCh = (key) => (fNoise ? em.params?.[key] : em[key]);
  const writeCh = fNoise ? setParam : set;
  const boundNow = chList.map((c) => readCh(c.key)?.bind?.field).filter(Boolean);
  const fields = [...new Set([...(S.DOC.layers || []).filter((l) => l.loaded).map((l) => l.id).filter(fits), ...boundNow])];
  const bound = {};
  const h = S.DOC.harmony, nsc = h.scale.length, degMidi = (d) => h.root_midi + h.scale[((d % nsc) + nsc) % nsc] + 12 * Math.floor(d / nsc);
  const hz = (b, noise) => (noise ? 250 * 24 ** Math.max(0, Math.min(1, b)) : 300 * 16 ** Math.max(0, Math.min(1, b)));
  const panW = (x) => (Math.abs(x) < 0.025 ? "centre" : `${Math.round(Math.abs(x) * 100)} ${x < 0 ? "left" : "right"}`);
  // A channel's output in its own terms: a note for pitch, Hz for brightness, place, or loudness.
  const outWords = (c, x) => (c.key === "degree" ? noteName(degMidi(Math.round(x))) : c.key === "bright" ? (hz(x, c.noise) >= 1000 ? `${(hz(x, c.noise) / 1000).toFixed(1)} kHz` : `${Math.round(hz(x, c.noise))} Hz`) : c.key === "pan" ? panW(x) : fmtAxis(x));
  for (const c of chList) {
    if (!fNoise) {
      const held = em.type === "hold";
      if (!(held ? c.held : c.notes) || (c.key === "degree" && !("degree" in em))) continue;
    }
    const n = readCh(c.key), b = n?.bind, lc = c.name.toLowerCase();
    if (b) bound[c.name] = b.field;
    const card = el("div", { className: "card", "data-fold": `ch-${c.key}` });
    card.append(el("h3", { textContent: c.name }), el("p", { className: "hint", textContent: c.hint }));
    // From: Off/Default, Fixed (when separate from Off), or any loaded layer that fits.
    const opts = [
      { value: "", label: c.rest == null ? (c.fixedDef != null ? "Default" : "Off") : "Fixed", hint: c.rest == null && c.fixedDef != null ? "The default band, unchanged" : "A fixed value, the same at every step" },
      ...(c.fixedDef != null ? [{ value: "_fixed", label: "Fixed", hint: "One fixed centre frequency at every step" }] : []),
      ...fields.map((f) => { const l = layerById(f); return { value: f, label: l?.name || f, color: l ? layerColor(l) : null, hint: `Follows ${l?.name || f}` }; }),
    ];
    const fromVal = b ? b.field : c.fixedDef != null && n && "fixed" in n ? "_fixed" : "";
    card.append(picker(`${who} ${lc} from`, opts, fromVal, (v) => {
      if (!v) {
        if (c.rest == null || c.optZero) return writeCh(c.key, null, c.optZero ? `${lc} centred` : `${lc} default`);
        const mid = b ? (b.range[0] + b.range[1]) / 2 : c.rest;
        return writeCh(c.key, { fixed: c.round ? Math.round(mid) : mid }, `${lc} fixed`);
      }
      if (v === "_fixed") {
        const mid = b ? (b.range[0] + b.range[1]) / 2 : c.fixedDef;
        return writeCh(c.key, { fixed: mid }, `${lc} fixed at ${outWords(c, mid)}`);
      }
      const range = b ? b.range : c.key === "degree" ? [0, 10] : c.key === "bright" ? [0.2, 0.9] : c.key === "pan" ? [-0.8, 0.8] : [c.lo + (c.hi - c.lo) * 0.25, c.lo + (c.hi - c.lo) * 0.75];
      writeCh(c.key, { bind: { field: v, domain: domainFor(v), range, flip: b?.flip ?? false, round: !!c.round, ...(b?.levels ? { levels: b.levels } : {}), ...(b?.curve ? { curve: b.curve } : {}) } }, `${lc} follows ${layerById(v)?.name || v}`);
    }, { kind: "chips" }));
    const slider = (label, value, onset) => {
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
      card.append(slider("Lowest", lo, (x) => writeCh(`${c.key}/bind/range`, [x, hi], `${lc} from ${outWords(c, x)}`)),
                  slider("Highest", hi, (x) => writeCh(`${c.key}/bind/range`, [lo, x], `${lc} to ${outWords(c, x)}`)));
      card.append(picker(`${who} ${lc} direction`, [
        { value: false, label: "Rising", svg: glyph("2,18 38,3"), hint: "High values sound high" },
        { value: true, label: "Falling", svg: glyph("2,3 38,18"), hint: "High values sound low" }], !!b.flip,
        (fl) => writeCh(`${c.key}/bind/flip`, fl, `${lc} ${fl ? "falling: high values low" : "rising"}`), { kind: "seg" }));
      // Curve: the value's place raised to a power before the range (engine: bind.curve).
      const CURVES = [[0, "Straight", "Each step of the data moves the sound the same amount"], [0.5, "Lift low", "Low values already sound: the curve rises fast, then levels"], [0.7, "Gentle lift", "A softer lift of the low values"],
        [1.5, "Hold low", "Low values stay quiet; the top of the data opens up"], [2, "Steep", "Only the highest values reach the top"]];
      const cv = b.curve ?? 0;
      card.append(picker(`${who} ${lc} curve`, CURVES.map(([v, l, h]) => ({ value: v, label: l, hint: h, svg: glyph(Array.from({ length: 9 }, (_, i) => `${2 + i * 4.5},${(18 - 15 * (i / 8) ** (v || 1)).toFixed(1)}`).join(" ")) })),
        CURVES.some(([v]) => v === cv) ? cv : -1,
        (v) => { const nb = { ...b }; if (v) nb.curve = v; else delete nb.curve; writeCh(c.key, { bind: nb }, v ? `${lc} on a curve, ${CURVES.find((q) => q[0] === v)[1].toLowerCase()}` : `${lc} straight`); }, { kind: "tiles" }));
      // Levels (the Brewer's): smooth, or 2 to 12 evenly spaced steps; each chip auditions one.
      const L = b.levels || 0, setL = (k) => { const nb = { ...b }; if (k) nb.levels = Math.max(2, Math.min(12, k)); else delete nb.levels; writeCh(c.key, { bind: nb }, k ? `${lc} in ${nb.levels} levels` : `${lc} smooth`); };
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
    } else if ((n && "fixed" in n) || c.optZero) {
      const val = n && "fixed" in n ? n.fixed : c.rest;
      card.append(slider("Value", val, (x) => writeCh(c.key, c.optZero && Math.abs(x) < 1e-9 ? null : { fixed: x }, `${lc} at ${outWords(c, x)}`)));
    }
    kids.push(card);
  }
  if (fade) kids.push(fade);
  if (fade) kids.push(brightCard(tr, who, path));
  if (bound.Pitch && bound.Brightness) kids.push(el("p", { className: "pairnote full", textContent: bound.Pitch === bound.Brightness ? "Pitch and brightness follow one field: each makes the other easier to hear." : "Pitch and brightness follow two fields: listeners tend to hear them as one, so the pair can blur (Brewer)." }));
  const spacing = el("div", { className: "card", "data-fold": "spacing" }, el("h3", { textContent: "Spacing" }));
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
    spacing.append(el("p", { className: "small mute", textContent: S.MEASURE ? "Notes per measure" : "Notes per step" }),
      picker(`${who} notes per ${S.MEASURE ? "measure" : "step"}`, (S.MEASURE ? [1, 2, 3, 4, 6, 8] : [1, 2, 3, 4]).map((k) => ({ value: k, label: String(k), hint: `${k} note${k === 1 ? "" : "s"} each ${S.MEASURE ? "measure" : "step"}, spread across it` })), em.count.fixed, (k) => {
        const ops = [{ op: "replace", path: `${path}/emitter/count`, value: { fixed: k } }];
        if ((em.sub_steps ?? 1) < k) ops.unshift({ op: "sub_steps" in em ? "replace" : "add", path: `${path}/emitter/sub_steps`, value: k });
        edit(ops, `${who}: ${k} note${k === 1 ? "" : "s"} per ${S.MEASURE ? "measure" : "step"}`);
      }, { kind: "seg" }));
  }
  if (spacing.children.length > 1) kids.push(spacing);
  if (em.type !== "hold" && !fNoise) kids.push(stereoArc(tr, who, path, own));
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
// Timing: the take's jitter. Scatter is the furthest a note moves, fixed or read from a layer.
function timingCard(tr, who, path) {
  const j = tr.jitter, s = j?.seconds, b = s?.bind, em = tr.emitter, card = el("div", { className: "card full timing", "data-fold": "timing" }, el("h3", { textContent: "Timing" }));
  const ms = (x) => Math.round(x * 1000), up = (x) => (x ? `up to ${ms(x)} milliseconds` : "on the beat"), lw = (x) => (x ? `${Math.abs(ms(x))} milliseconds ${x > 0 ? "late" : "early"}` : "on the beat");
  card.append(el("p", { className: "hint", textContent: "Scatter moves each note a little off its slot, early or late. The draw is fixed, so every play is the same. Following a layer, the playing loosens as the layer rises, and rests where the layer has no value. Lean puts the whole track ahead of the beat or behind it. Shuffle makes another draw." }));
  if (em.type === "series" && !tr.sampler && em.tie) return card.append(waits("Scatter waits", "Scatter waits while notes are carried.")), card;
  if (tr.sampler?.between === "hold") return card.append(waits("Scatter waits", "Scatter waits while the rhythm holds between hits.")), card;
  const put = (v, words) => { const none = v.seconds.fixed === 0 && !v.bias_seconds; if (none && !j) return; edit([none ? { op: "remove", path: `${path}/jitter` } : { op: j ? "replace" : "add", path: `${path}/jitter`, value: v }], `${who}: ${words}`); };
  const base = { seconds: { fixed: 0 }, ...j };
  const own = S.FIELD_LIST.find((f) => f.name === trackField(tr));
  const fits = (id) => { const f = S.FIELD_LIST.find((x) => x.name === id); return !f || f.voices == null || (em.type !== "drums" && own?.voices != null && f.first_voice === own.first_voice && f.voices === own.voices); };
  const lays = (S.DOC.layers || []).filter((l) => l.loaded || l.id === b?.field);
  const from = picker(`${who} scatter from`, [{ value: "", label: "Fixed", hint: "The same bound at every step" }, ...lays.map((l) => ({ value: l.id, label: l.name || l.id, color: l.of ? layerColor(l) : null, disabled: !fits(l.id), hint: fits(l.id) ? `Loosens as ${l.name || l.id} rises` : `${l.name || l.id} has other voices than this track` }))], b?.field ?? "", (f) => { if (!f) return put({ ...base, seconds: { fixed: b.range[1] } }, `scatter up to ${ms(b.range[1])} ms`); const hi = Math.max(0.05, s?.fixed ?? 0.05); put({ ...base, seconds: { bind: { field: f, domain: domainFor(f), range: [0.005, hi] } } }, `scatter follows ${layerById(f)?.name || f}, 5 to ${ms(hi)} ms`); }, { kind: "chips" });
  const range = (label, value, lo, hi, w, done) => { const r = el("input", { type: "range", min: String(lo), max: String(hi), step: "0.001", value: String(value) }), o = el("output", { className: "mono", textContent: w(value) }); r.setAttribute("aria-label", `${who} ${label.toLowerCase()}`); r.setAttribute("aria-valuetext", w(value)); r.addEventListener("input", () => { o.textContent = w(Number(r.value)); r.setAttribute("aria-valuetext", o.textContent); }); r.addEventListener("change", () => done(Number(r.value))); return el("label", { className: "rng" }, el("span", { textContent: label }), o, r); };
  card.append(el("p", { className: "small mute", textContent: "Scatter from" }), from);
  if (b) card.append(range("Lowest scatter", b.range[0], 0, 0.25, up, (x) => put({ ...base, seconds: { bind: { ...b, range: [x, b.range[1]] } } }, `scatter from ${ms(x)} ms`)), range("Highest scatter", b.range[1], 0, 0.25, up, (x) => put({ ...base, seconds: { bind: { ...b, range: [b.range[0], x] } } }, `scatter up to ${ms(x)} ms`)));
  else card.append(range("Scatter", s?.fixed ?? 0, 0, 0.25, up, (x) => put({ ...base, seconds: { fixed: x } }, x ? `scatter up to ${ms(x)} ms` : "scatter off")));
  card.append(range("Lean", j?.bias_seconds ?? 0, -0.1, 0.1, lw, (x) => put({ ...base, bias_seconds: x }, x ? `leans ${Math.abs(ms(x))} ms ${x > 0 ? "late" : "early"}` : "on the beat")));
  const sh = el("button", { type: "button", textContent: "Shuffle", title: "Another draw of the scatter", disabled: !j });
  sh.setAttribute("aria-label", `${who} shuffle scatter`);
  sh.addEventListener("click", () => { const n = ((j?.seed ?? 0) + 1) % 4294967296; put({ ...base, seed: n }, `shuffled (draw ${n})`); });
  card.append(sh);
  return card;
}
// A note's length is kept in slots, and a slot is as long as the rhythm makes it: these are its
// steps under `by` (none: the measure, or the step, in its own parts).
const slotSteps = (by, em) => {
  const ms = S.MEASURE?.steps || 1;
  if (!by) return ms / Math.max(1, em.sub_steps ?? 1);
  if (by.kind === "spread") return ms / (by.grid ?? 8);
  if (by.kind === "grid") return by.cell?.per_step ? 1 / by.cell.per_step : by.cell?.steps ?? 1;
  return 1;
};
// The ops that keep a track's notes as long in seconds when its rhythm goes from `by` to `to`, as
// far as the 0.01 to 16 slots a note may have. A length those limits cut is remembered in steps
// (LONG, until the page closes), so the next rhythm gives it back.
const LONG = new Map();
function keepLength(em, path, by, to) {
  const f = slotSteps(by, em) / slotSteps(to, em), ops = [];
  if (em.type !== "series" || Math.abs(f - 1) < 1e-9) return ops;
  const old = slotSteps(by, em), neu = slotSteps(to, em), key = `${S.entryGen}:${S.TAKE}:${path}`, was = LONG.get(key) || new Map(), cut = new Map();
  const ring = (x, of = "") => { // `of`: which variant's, so two cut to one number keep their own
    const steps = was.get(`${of}:${x}@${old}`) ?? x * old, y = Math.min(16, Math.max(0.01, steps / neu)), r = Math.round(y * 1000) / 1000;
    const got = Math.abs(y - r) < 1e-4 ? r : Math.round(y * 1e6) / 1e6;
    if (Math.abs(y * neu - steps) > 1e-9) cut.set(`${of}:${got}@${neu}`, steps);
    return got;
  };
  ops.push({ op: "ring_slots" in em ? "replace" : "add", path: `${path}/emitter/ring_slots`, value: ring(em.ring_slots ?? 1.5) });
  if ((em.variants || []).some((v) => v.ring_slots != null)) ops.push({ op: "replace", path: `${path}/emitter/variants`, value: em.variants.map((v, i) => (v.ring_slots == null ? v : { ...v, ring_slots: ring(v.ring_slots, i) })) });
  LONG.set(key, new Map([...was, ...cut])); // the older ones too: Undo may go back to one
  return ops;
}
// How often: a take with measures strikes a track once a measure and reads its data only there, so a
// value inside a measure (a storm in March) is not heard. These set the Every nth rhythm at the
// measure's own divisions, and keep a note as long in seconds as it was.
function howOften(tr, who, path) {
  const em = tr.emitter, s = tr.sampler, by = s?.by, ms = S.MEASURE.steps, mod = (x, n) => ((x % n) + n) % n;
  const at = (n) => mod(-S.MEASURE.off, n); // from the first step played to the first on the measure's beat
  const cur = !s ? 0 : by.kind === "every" && ms % by.every === 0 && by.every < ms && (by.offset ?? 0) === at(by.every) ? by.every : null;
  const ns = Array.from({ length: ms - 1 }, (_, i) => ms - 1 - i).filter((n) => ms % n === 0);
  const row = picker(`${who} how often`, [{ value: 0, label: "Once a measure", hint: `One step in ${ms} is read` },
    ...ns.map((n) => ({ value: n, label: n === 1 ? "Every step" : `Every ${n} steps`, hint: n === 1 ? "Each step with a value sounds" : `One step in ${n} is read` }))], cur, (n) => {
    const by2 = n ? { kind: "every", every: n, ...(at(n) ? { offset: at(n) } : {}) } : null;
    const ops = [n ? { op: s ? "replace" : "add", path: `${path}/sampler`, value: { ...s, by: by2 } } : { op: "remove", path: `${path}/sampler` }];
    edit([...ops, ...keepLength(em, path, by, by2)], `${who}: ${n ? (n === 1 ? "every step" : `every ${n} steps`) : "once a measure"}`);
  }, { kind: "chips" });
  const out = [el("p", { className: "small mute", textContent: "How often" }), row];
  let v = null;
  if (!em.tie || s) try { v = view(em.gate); } catch (_) { /* no view */ }
  if (v) {
    const have = v.rows.reduce((n, r) => n + r.values.filter((x) => x != null).length, 0);
    const heard = new Set((S.NOTES_OF.get(S.SCORE.tracks.findIndex((t) => t.id === tr.id)) || []).map((n) => `${n.voice}/${n.bar}`)).size;
    out.push(el("p", { className: "small mute oftenwords", textContent: `${have} ${have === 1 ? "value" : "values"} in the steps played; ${heard} ${heard === 1 ? "is" : "are"} heard.` }));
  }
  if (em.count && em.count.fixed !== 1) out.push(el("p", { className: "small mute", textContent: "Its run of notes plays only once a measure; the other choices strike one note." }));
  out.push(el("p", { className: "small mute", textContent: "Or in a pattern" }));
  return out;
}
function rhythmCard(tr, who, path) {
  const em = tr.emitter, s = tr.sampler, by = s?.by, per = S.MEASURE ? "measure" : "step", hold = em.type === "hold";
  const put = (v, words, also = []) => edit([v ? { op: s ? "replace" : "add", path: `${path}/sampler`, value: v } : { op: "remove", path: `${path}/sampler` }, ...also], `${who}: ${words}`);
  const write = (p, words) => { const by2 = { ...by, ...p }; put({ ...s, by: by2 }, words, keepLength(em, path, by, by2)); };
  const card = el("div", { className: "card full rhythm", "data-fold": "rhythm" }, el("h3", { textContent: "Rhythm" }));
  // What each kind starts as; a grid's cell is the one nearest an eighth of a second.
  const start = { spread: { hits: { fixed: 3 }, grid: 8 }, grid: { steps: "x..x..x.", cell: cellRate() }, chance: { chance: { fixed: 0.5 }, seed: 1 }, event: { on: "peak" }, every: { every: S.MEASURE?.steps || 4 } };
  const measured = S.MEASURE && !hold;
  const modes = [{ value: "", label: measured ? "Each measure" : "Every step", hint: hold ? "The drone sounds all the time" : measured ? "The track's own notes, laid over each measure" : "A note at each step, as the data comes" },
    ...RHYTHM.map(([k, label, hint]) => ({ value: k, label, hint: hint(per), disabled: k === "event" && hold && !em.field }))];
  const kinds = picker(`${who} rhythm`, modes, by?.kind ?? "", (m) => put(m ? { by: { kind: m, ...start[m] }, ...(s?.between ? { between: s.between } : {}), ...(s?.figure ? { figure: s.figure } : {}) } : null, m ? `rhythm: ${RHYTHM.find((x) => x[0] === m)[1].toLowerCase()}` : measured ? "each measure" : "every step", keepLength(em, path, by, m ? { kind: m, ...start[m] } : null)), { kind: "chips" });
  card.append(kinds);
  if (measured && S.MEASURE.steps > 1) {
    const often = howOften(tr, who, path);
    card.firstChild.after(...often);
    if (often[1].querySelector("[aria-checked=true]")) kinds.dataset.nosum = "";
  }
  if (!s) return card;
  const range = (label, value, min, max, w, done, step = 1) => {
    const r = el("input", { type: "range", min: String(min), max: String(max), step: String(step), value: String(value) }), o = el("output", { className: "mono", textContent: w(value) });
    r.setAttribute("aria-label", `${who} ${label.toLowerCase()}`); r.setAttribute("aria-valuetext", w(value));
    r.addEventListener("input", () => { o.textContent = w(Number(r.value)); r.setAttribute("aria-valuetext", o.textContent); });
    r.addEventListener("change", () => done(Number(r.value)));
    return el("label", { className: "rng" }, el("span", { textContent: label }), o, r);
  };
  // A control that reads a layer: only the layers this track can read, as a small list.
  const own = S.FIELD_LIST.find((f) => f.name === trackField(tr));
  const fits = (id) => { const f = S.FIELD_LIST.find((x) => x.name === id); return !f || f.voices == null || (!hold && own?.voices != null && f.first_voice === own.first_voice && f.voices === own.voices); };
  const inline = (label, node) => el("div", { className: "lenrow" }, el("span", { className: "cap", textContent: label }), node);
  const from = (label, cur, pick) => {
    const sel = el("select", {}, new Option("Fixed", ""), ...(S.DOC.layers || []).filter((l) => (l.loaded && fits(l.id)) || l.id === cur).map((l) => new Option(l.name || l.id, l.id)));
    sel.value = cur ?? ""; sel.setAttribute("aria-label", `${who} ${label.toLowerCase()}`);
    sel.addEventListener("change", () => pick(sel.value || null));
    return el("label", { className: "lenrow" }, label, sel);
  };
  if (by.kind === "spread") {
    if (!S.MEASURE) card.append(el("p", { className: "mute small xo", textContent: "No measure is set, so the slots lie inside one step. Set a measure (beside Pace) to spread the hits over several steps." }));
    const rot = by.rotate ?? 0, lv = by.hits.levels, most = lv ? lv.base + lv.edges.length : by.hits.fixed;
    // A layer gives 1 hit at its lowest and `k` at its highest, in k equal parts of its range.
    const hits = (field, k) => { if (!field) return { fixed: k }; const [a, b] = domainFor(field); return { levels: { field, edges: Array.from({ length: k - 1 }, (_, i) => a + ((b - a) * (i + 1)) / k), base: 1 } }; };
    const W = 240, svg = sv("svg", { viewBox: `0 0 ${W} 22`, class: "spreadpic", "aria-hidden": "true" }), on = new Set(spreadSlots(Math.min(most, by.grid), by.grid, rot));
    for (let i = 0; i < by.grid; i++) svg.append(sv("circle", { cx: (((i + 0.5) / by.grid) * W).toFixed(1), cy: 11, r: Math.min(6, W / by.grid / 2.6).toFixed(1), fill: on.has(i) ? trackColor(tr, 0) : "none", stroke: trackColor(tr, 0), "stroke-width": "1.2" }));
    const hw = (x) => slug(x, "hit");
    card.append(svg, from("Number of hits", lv?.field, (f) => write({ hits: hits(f, f ? Math.max(2, most) : most) }, f ? `1 to ${Math.max(2, most)} hits, following ${layerById(f)?.name || f}` : hw(most))),
      range(lv ? "Most hits" : "Hits", most, lv ? 2 : 1, by.grid, String, (k) => write({ hits: hits(lv?.field, k) }, lv ? `1 to ${hw(k)}` : hw(k))),
      el("p", { className: "small mute", textContent: `Slots in each ${per}` }),
      picker(`${who} slots`, [...new Set([2, 3, 4, 5, 6, 7, 8, 12, 16, by.grid])].sort((a, b) => a - b).map((n) => ({ value: n, label: String(n) })), by.grid, (n) => { const k = Math.min(most, n); write({ grid: n, rotate: rot % n, ...(by.rotate_by ? { rotate_by: Object.fromEntries(Object.entries(by.rotate_by).map(([v, r]) => [v, r % n])) } : {}), hits: hits(lv?.field, k) }, `${n} slots in each ${per}`); }, { kind: "seg" }),
      range("Turn", rot, 0, by.grid - 1, (x) => (x ? `${slug(x, "slot")} later` : "not turned"), (x) => write({ rotate: x, ...(by.rotate_by ? { rotate_by: Object.fromEntries(Object.entries(by.rotate_by).map(([v, r]) => [v, (r + x - rot + by.grid) % by.grid])) } : {}) }, x ? `turned ${slug(x, "slot")} later` : "not turned")));
    // Each voice's own turn, by its site id; Fan sets them a fixed number of slots apart.
    const vs = !hold && own?.voices > 1 ? S.SCORE.voices.slice(own.first_voice, own.first_voice + own.voices) : [];
    if (vs.length) {
      const turns = by.rotate_by || {}, at = (v) => turns[v.id] ?? rot, gap = (at(vs[1]) - at(vs[0]) + by.grid) % by.grid;
      const fan = vs.every((v, i) => at(v) === (rot + i * gap) % by.grid) ? gap : 0;
      const puts = (m, words) => { const b = { ...by }; if (Object.keys(m).length) b.rotate_by = m; else delete b.rotate_by; put({ ...s, by: b }, words); };
      const fw = (x) => (x ? `each voice ${slug(x, "slot")} after the one before` : "voices together");
      const tw = (x) => (x ? `${slug(x, "slot")} later` : "not turned");
      const each = el("details", { className: "turneach" }, el("summary", { textContent: "Turn each" }), ...vs.map((v) => range(`${v.name || v.id} turn`, at(v), 0, by.grid - 1, tw, (x) => puts({ ...turns, [v.id]: x }, `${v.name || v.id} turned ${slug(x, "slot")}`))));
      each.open = S.OPEN_TURNS === tr.id; each.addEventListener("toggle", () => { if (each.open) S.OPEN_TURNS = tr.id; else if (S.OPEN_TURNS === tr.id) S.OPEN_TURNS = null; });
      card.append(range("Fan", fan, 0, by.grid - 1, fw, (x) => puts(x ? Object.fromEntries(vs.map((v, i) => [v.id, (rot + i * x) % by.grid])) : {}, x ? `fanned by ${slug(x, "slot")}` : "voices together")), each,
        el("p", { className: "hint", textContent: "Each voice can have its own turn, so voices with the same number of hits do not all land together. Fan sets them a fixed number of slots apart." }));
    }
    if (lv && S.MEASURE) card.append(inline("Hits read", picker(`${who} hits read`, [{ value: "measure", label: "Each measure", hint: "One number of hits for the whole measure" }, { value: "slot", label: "Each slot", hint: "The number is asked again at every slot, so a pattern can thin or fill inside a measure" }], by.hits_read ?? "measure", (r) => { const b = { ...by }; if (r === "slot") b.hits_read = r; else delete b.hits_read; put({ ...s, by: b }, `hits read at each ${r}`); }, { kind: "seg" })));
  } else if (by.kind === "grid") {
    const cells = [...by.steps], n = cells.length, c = by.cell || { steps: 1 }, sp = S.DOC.clock.step_seconds, dur = (q) => (q.per_step ? sp / q.per_step : sp * q.steps), key = (q) => (q.per_step ? `p${q.per_step}` : `s${q.steps}`);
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
  const stepOnly = (id) => { const f = S.FIELD_LIST.find((x) => x.name === id); return !f || f.voices == null; };
  const layers = (S.DOC.layers || []).filter((l) => l.loaded);
  for (const c of DRUM_CH) {
    const bf = em[c.key]?.bind?.field, lays = bf && !layers.some((l) => l.id === bf) ? [...layers, layerById(bf) || { id: bf, name: bf }] : layers; // a bound field always shows
    const n = em[c.key], b = n?.bind, lc = c.name.toLowerCase(), card = el("div", { className: "card", "data-fold": `drum-${c.key}` });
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
export function drumWords(ci, k) {
  const hs = S.HITS_AT.get(`${ci}/${k}`) || [];
  return hs.length ? [...new Set(hs.map((h) => S.KIT.drums.find((d) => d.id === h.drum)?.label || h.drum))].join(", ") : "rest";
}
async function hearDrumAt(tr, key, x) {
  const r = tr.emitter.rows.find((q) => q.id === DRUMS.row) || tr.emitter.rows[0];
  const p = { accent: -6, decay: 0.15, tune: 0, [key === "tuning" ? "tune" : key]: x };
  if (key === "chance") {
    try { await ensureAudio(); if (tr.emitter.kit) await S.ASSETS.ensure(["kit"]); if (!S.GRAPH) makePlayer(); if (S.CTX.state !== "running") await S.CTX.resume();
      const n = Math.round(8 * x), on = new Set([0, 4, 2, 6, 1, 5, 3, 7].slice(0, n)), t0 = S.CTX.currentTime + 0.03;
      for (let q = 0; q < 8; q++) if (on.has(q)) S.GRAPH.hit({ drum: r.drum, ...kitFor(tr.emitter, r.drum), amp: 10 ** ((-6 + (r.level_db ?? 0)) / 20), decay: 0.12, tune: 0, pan: r.pan ?? 0 }, t0 + q * 0.125);
    } catch (e) { toast(`Not heard: ${e.message}`); }
    return;
  }
  try { await ensureAudio(); if (tr.emitter.kit) await S.ASSETS.ensure(["kit"]); if (!S.GRAPH) makePlayer(); if (S.CTX.state !== "running") await S.CTX.resume(); S.GRAPH.hit({ drum: r.drum, ...kitFor(tr.emitter, r.drum), amp: 10 ** (((p.accent) + (r.level_db ?? 0)) / 20), decay: p.decay, tune: Math.round(p.tune), pan: r.pan ?? 0 }, S.CTX.currentTime + 0.03); }
  catch (e) { toast(`Not heard: ${e.message}`); }
}
// The channel's range in a picture: for pitch, a four-octave strip from the C at or
// below the root with the scale lit and the span marked (paler past the top where voices
// spread); for loudness and brightness, a wedge with the span marked. Decorative: the sliders
// under it carry the values.
function rangePicture(c, b, em, degMidi) {
  const W = 280, H = 34, svg = sv("svg", { viewBox: `0 0 ${W} ${H}`, class: "rangepic", "aria-hidden": "true" });
  if (c.key === "degree") {
    const h = S.DOC.harmony, c0 = h.root_midi - (h.root_midi % 12), cell = W / 48, inScale = new Set(h.scale.map((x) => (h.root_midi + x) % 12));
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
function voicesOf(em) { const f = S.FIELD_LIST.find((x) => x.name === em.gate); return f?.voices ?? 1; }
// Hear one level (the Brewer's legend chips): three short notes at that level, with the
// take ducked under them. No op: the take is unchanged.
export async function audition(tr, c, x, degMidi) {
  try {
    await ensureAudio(); if (!S.GRAPH) makePlayer();
    if (S.CTX.state !== "running") await S.CTX.resume();
    const em = tr.emitter, t0 = S.CTX.currentTime + 0.05;
    if (isFieldNoise(em) || c.noise) {
      const level = c.key === "level" ? x : 0.6, bright = c.key === "bright" ? x : em.params?.bright?.fixed ?? null, pan = c.key === "pan" ? x : em.params?.pan?.fixed ?? null;
      S.GRAPH.setVolume(S.VOL * 0.2); clearTimeout(S.AUDT); S.AUDT = setTimeout(() => S.GRAPH?.setVolume(S.VOL), 1400);
      for (let k = 0; k < 3; k++) S.GRAPH.noiseRun({ t: 0, dur: 0.32, track: 0, bright, path: [{ t: 0, dur: 0.32, stepDur: 0.32, level: level / 0.2 * 0.5, bright, pan }] }, t0 + k * 0.4);
      say(`${c.name} level ${outWordsFor(c, x, degMidi)}`);
      return;
    }
    const kind = tr.kind === "drone" || tr.kind === "texture" ? Object.keys(S.GRAPH.voiceOf)[0] : tr.kind;
    await S.ASSETS.ensure([kind]);
    const midi = c.key === "degree" ? degMidi(Math.round(x)) : em.type === "hold" ? em.midi : degMidi(4);
    const vel = c.key === "velocity" || c.key === "level" ? x : 0.6, bright = c.key === "bright" ? x : undefined;
    S.GRAPH.setVolume(S.VOL * 0.2); clearTimeout(S.AUDT); S.AUDT = setTimeout(() => S.GRAPH?.setVolume(S.VOL), 1400); // one timer
    for (let k = 0; k < 3; k++) S.GRAPH.note({ t: 0, dur: 0.32, midi, vel, pan: 0, voice: 0, bar: 0, kind, bright, gain: 1 / 0.2 * 0.5 }, t0 + k * 0.4);
    say(`${c.name} level ${outWordsFor(c, x, degMidi)}`);
  } catch (e) { toast(`Not heard: ${e.message}`); }
}
const outWordsFor = (c, x, degMidi) => (c.key === "degree" ? noteName(degMidi(Math.round(x))) : c.key === "bright" ? `${Math.round(c.noise ? 250 * 24 ** x : 300 * 16 ** x)} hertz` : c.key === "pan" ? (Math.abs(x) < 0.025 ? "centre" : `${Math.round(Math.abs(x) * 100)} ${x < 0 ? "left" : "right"}`) : fmtAxis(x));
// The stereo arc: Spread or Fixed; a fan of one dot per voice at its pan.
function stereoArc(tr, who, path, own) {
  const pan = tr.strip.pan, mode = pan?.fixed != null ? "fixed" : "spread", W = 240, H = 92, cx = W / 2, cy = H - 8, r = 74;
  const card = el("div", { className: "card", "data-fold": "pan" }, el("h3", { textContent: "Pan" }));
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
