// The studio: Trace, the EDA's third view (D211). One step of the selected track, followed from
// the measured value through the layer's steps, each bound channel (domain, flip, curve, levels,
// range) and the chord, to the note the score plays there. It follows the playhead.
import { el, fmtAxis } from "./studio_ui.js";
import { $, barAt, layerById, noteName, nowT, S, view } from "./studio_state.js";
import { bindOut, bindPlace } from "./studio_transform.js";
import { CHANNELS, NOISE_CHANNELS } from "./studio_sound.js";
import { unitsOf } from "./studio_tracks.js";
import { chordWordsAt } from "./studio_harmony.js";
import { figureAt, soundingAt } from "./studio_figure.js";

const STEP_NAME = { fit: "Fit", rank: "Rank", slice: "Slice", usual: "Usual", smooth: "Smooth", diff: "Diff", crowd: "Crowd", measure: "Measure" };
const MAXV = 4;
const u = (f) => { const x = unitsOf(f); return x && x !== "0 to 1" ? ` ${x}` : ""; };
// A field's value at step label lb for one voice (or the median row when the field has one row).
function valueAt(field, lb, voice) {
  const w = view(field), k = w.labels.indexOf(lb); if (k < 0) return null;
  const r = w.rows.find((x) => x.voice === voice) || (w.rows.length === 1 ? w.rows[0] : null);
  return r ? r.values[k] : null;
}
const TR = { on: false };
// A scale degree's note name against the take's key (before a voice's spread and the chord).
const degName = (d) => { const h = S.DOC.harmony, L = h.scale.length; return noteName(h.root_midi + h.scale[((d % L) + L) % L] + 12 * Math.floor(d / L)).replace(/-?\d+$/, ""); };
export function renderTrace(tr, f, v) {
  TR.on = true; TR.tr = tr; TR.f = f; TR.v = v;
  $("edafigs").hidden = true; $("edatrace").hidden = false;
  drawTrace();
  if (!TR.shown) { TR.shown = true; $("edatrace").scrollIntoView({ block: "nearest" }); }
}
export function hideTrace() { TR.on = false; TR.shown = false; $("edafigs").hidden = false; $("edatrace").hidden = true; }
// Called as the playhead crosses a step while Trace shows.
export function traceStep() { if (TR.on && !$("edatrace").hidden && S.SCORE) drawTrace(); }

function drawTrace() {
  const box = $("edatrace"), tr = TR.tr, f = TR.f, v = TR.v, i = barAt(nowT()), bar = S.SCORE.bars[i];
  const lay = tr.layer ? layerById(tr.layer) : null, of = lay && (lay.steps || []).length ? lay.of : null, em = tr.emitter;
  const rows = v.rows.slice(0, MAXV), ci = S.SCORE.tracks.findIndex((x) => x.id === tr.id);
  const name = (r, c) => (r.voice != null ? S.SCORE.voices[r.voice]?.name : null) || (v.rows.length === 1 ? "the series" : `voice ${c + 1}`);
  const t = el("table", { className: "edatab tracetab" });
  t.append(el("caption", { textContent: `${tr.name || tr.id} at ${bar.label}: from the measured value to the note${v.rows.length > MAXV ? ` (the first ${MAXV} of ${v.rows.length} voices)` : ""}` }));
  t.append(el("thead", {}, el("tr", {}, el("th", { scope: "col", textContent: "Stage" }), ...rows.map((r, c) => el("th", { scope: "col", textContent: name(r, c) })))));
  const tb = el("tbody"), row = (stage, cells, note) => tb.append(el("tr", {}, el("th", { scope: "row" }, stage, ...(note ? [el("span", { className: "small mute", textContent: ` ${note}` })] : [])), ...cells.map((x) => el("td", { className: "mono", textContent: x }))));
  const fmt = (x, field) => (x == null ? "gap" : `${fmtAxis(x)}${u(field)}`);
  // 1 and 2: the measured value, and the value after the layer's steps (what the track reads).
  if (of) {
    row("1 Measured", rows.map((r) => fmt(valueAt(of, bar.label, r.voice), of)), of);
    row("2 After the steps", rows.map((r) => fmt(r.values[i], f)), (lay.steps || []).map((x) => `${STEP_NAME[x.op] || x.op}${x.log ? " (log)" : ""}`).join(", "));
  } else row("1 Measured", rows.map((r) => fmt(r.values[i], f)), `${f}${lay ? ", a layer with no steps" : ""}`);
  // 3: each channel bound to a field: the place in its domain, the level, the output.
  const fNoise = em.type === "kernel" && em.kernel === "field_noise";
  let n = of ? 3 : 2;
  for (const c of fNoise ? NOISE_CHANNELS : CHANNELS) {
    const b = (fNoise ? em.params?.[c.key] : em[c.key])?.bind; if (!b?.field) continue;
    const how = `${b.field}: ${fmtAxis(b.domain[0])} to ${fmtAxis(b.domain[1])}${b.flip ? ", flipped" : ""}${b.curve > 0 ? `, curve ${b.curve}` : ""}${b.levels >= 2 ? `, ${b.levels} levels` : ""}, out ${fmtAxis(b.range[0])} to ${fmtAxis(b.range[1])}`;
    row(`${n++} ${c.name}`, rows.map((r) => {
      let x = null; try { x = valueAt(b.field, bar.label, r.voice); } catch (_) { /* not a field */ }
      if (x == null) return fNoise ? "gap: silent" : "gap: no note";
      const p = bindPlace(b, x), out = bindOut(b, x), lv = b.levels >= 2 ? `, level ${Math.round(p * (b.levels - 1)) + 1} of ${b.levels}` : "";
      return `${Math.round(p * 100)}% of the way${lv} → ${c.key === "degree" ? `degree ${out} (${degName(out)})` : fmtAxis(out)}`;
    }), `${how}${c.key === "degree" ? "; degrees count up the scale from the root, 0" : c.key === "velocity" || c.key === "level" ? "; 0 silent to 1 full" : ""}`);
  }
  const sp = em.register?.spacing_degrees;
  if (sp && v.rows.length > 1) row(`${n++} Voices spread`, rows.map((_, c) => (em.register.order === "listed" ? `+${c * sp} degrees` : `+${sp} a place in the order`)), `${sp} degrees between voices, order: ${em.register.order}`);
  if (!fNoise) row(`${n++} Chord`, rows.map(() => chordWordsAt(i)), "the chord lane at this step");
  const fig = tr.sampler?.figure;
  if (fig) {
    // A chord is its lowest notes, as many as sound; one after another, a hit past the count rests.
    const at = figureAt(tr.sampler, i), k = fig.sounding, plus = (js) => js.map((j) => `+${fig.notes[j]}`).join(", ");
    row(`${n++} Figure`, rows.map((r) => {
      if (at && !at.length) return "no hit here";
      const few = soundingAt(fig, (id) => { try { return valueAt(id, bar.label, r.voice); } catch (_) { return null; } }), first = [...fig.notes.keys()].slice(0, few);
      if (!few) return "none sound";
      if (fig.chord) return `${at ? `${at.length / fig.notes.length} × ` : ""}${plus(first)}`;
      return at ? at.map((j) => (j < few ? plus([j]) : "rest")).join(", ") : plus(first);
    }), `made, not data: scale steps added to the pitch${fig.chord ? `, as a chord, ${fig.chord.gap_seconds ? "strummed" : "struck"}` : at ? "" : ", in turn"}${k?.levels ? "; the data sets how many sound" : k ? `; the first ${k.fixed} sound` : ""}`);
  }
  // Last: what the score plays at this step for each voice (the truth the stages lead to).
  const notes = (S.NOTES_OF.get(ci) || []).filter((x) => x.bar === i);
  const heard = (r) => {
    const ns = notes.filter((x) => r.voice == null || x.voice === r.voice);
    if (ns.length) return ns.slice(0, fig ? 12 : 2).map((x) => `${noteName(x.midi)} (MIDI ${x.midi}), loudness ${fmtAxis(x.vel * (x.gain ?? 1))}, ${fmtAxis(x.dur)} s`).join("; ");
    const d = S.SCORE.drone.find((x) => x.track === ci && x.level > 0 && bar.t >= x.t && bar.t < x.t + x.dur);
    if (d) return `held ${noteName(d.midi)}, level ${fmtAxis(d.level)}`;
    const tx = S.SCORE.texture.find((x) => x.track === ci && x.bar === i && (x.env || []).some((q) => q > 0));
    if (tx) {
      if (!fNoise) return `${tx.midi != null ? `held ${noteName(tx.midi)}` : "noise"}, level up to ${fmtAxis(Math.max(...tx.env.map((q) => q ?? 0)))}`;
      const parts = [`noise, level ${fmtAxis(tx.env[0])}`];
      if (tx.bright != null) parts.push(`${Math.round(250 * 24 ** Math.max(0, Math.min(1, tx.bright)))} Hz`);
      if (tx.pan != null) parts.push(Math.abs(tx.pan) < 0.025 ? "centre" : `${Math.round(Math.abs(tx.pan) * 100)} ${tx.pan < 0 ? "left" : "right"}`);
      return parts.join(", ");
    }
    return tr.strip?.mute ? "silent: the track is muted" : tr.when ? "a rest: the track's rest rule" : "a rest";
  };
  const lvl = tr.strip?.level ?? 1;
  row(`${n} Heard`, rows.map(heard), `the score's note; ${tr.strip?.mute ? "the track is muted, " : ""}track fader ${lvl <= 0 ? "off" : `${(20 * Math.log10(lvl)).toFixed(1)} dB`}`);
  t.append(tb);
  box.replaceChildren(el("p", { className: "small mute", textContent: "Trace follows the playhead: play, or move it with Left and Right, to follow another step. Each stage is what the next one reads." }), el("div", { className: "tabwrap", tabIndex: 0, role: "region", "aria-label": "Trace table" }, t));
}
