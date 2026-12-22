// The studio: a fader card (sg-take/4 `Fader`), shared by a track's fade (strip.fade), the
// take's pace (clock.pace) and the whole-mix filter (mix.filter, 0.4.5). A fader is Off, follows a field through the mapping card (with a gate
// for a fade: it opens above one level of its field and shuts below a lower one, ramping in), or
// is drawn as points, eased between. Drawn parts are made, and Data only leaves them out.
import { el, picker, sv } from "./studio_ui.js";
import { barAt, blind, layerById, layerColor, nowT, S, toast, view, waits } from "./studio_state.js";
import { edit } from "./studio_edits.js";
import { domainFor } from "./studio_sound.js";
import { cornerWords } from "./mix.js";
// A fader's domain is the field's middle 90% (5th to 95th percentile), not its extremes: the engine
// clamps beyond it, so one cold snap or flood does not squeeze the season into the middle of the
// fade (a fade over the full range was heard as faint).
export function faderDomain(field) {
  const [lo, hi] = domainFor(field);
  let xs;
  try { xs = view(field).rows.flatMap((r) => r.values).filter((x) => x != null && Number.isFinite(x)); } catch (_) { return [lo, hi]; }
  if (xs.length < 20) return [lo, hi];
  xs.sort((a, b) => a - b);
  const q = (p) => xs[Math.min(xs.length - 1, Math.floor(p * (xs.length - 1)))];
  const a = q(0.05), b = q(0.95);
  return b > a ? [a, b] : [lo, hi];
}

// What a fader is on: its card title, where it sits in the take, its range and its words.
export const FADE = {
  key: "fade", title: "Fade", lo: 0, hi: 2, step: 0.05, rest: 1, range: [0.15, 1.6],
  hint: "The track's level over the take, as a share of its trim: follow a field, or draw it.",
  words: (x) => `${Math.round(x * 100)}%`,
};
// A track's brightness over the take: its lowpass corner, 0 dark to 1 open, ramped by the
// player so no step clicks. Louder is brighter when it follows the fade, as a bow pressed harder.
export const BRIGHT = {
  key: "bright", title: "Brightness over the take", lo: 0, hi: 1, step: 0.05, rest: 0.6, range: [0.2, 1], gate: false,
  hint: "How open the track's tone is over the take: follow a field, draw it, or copy the fade so louder is brighter.",
  words: (x) => `${Math.round(x * 100)}% open`,
};
export const PACE = {
  key: "pace", title: "Pace", lo: 0.25, hi: 4, step: 0.05, rest: 1, gate: false, range: [0.5, 2],
  hint: "How long each step lasts, as a share of the calendar's step: 2 is twice as long (slower). The pace is held through a measure.",
  words: (x) => (Math.abs(x - 1) < 1e-9 ? "the calendar's pace" : x > 1 ? `${+x.toFixed(2)} times as long a step (slower)` : `${+x.toFixed(2)} of a step (faster)`),
};
// The whole-mix filter: a low-pass on everything heard, 0 dark to 1 open. Its corner in hertz is
// the player's law (mix.js); a range read from a field is said as a share, so only a drawn line
// shows hertz. The take holds it as `mix`, which goes with it when the filter is off.
export const MIX = {
  key: "mix", title: "Filter", lo: 0, hi: 1, step: 0.01, rest: 1, gate: false, range: [0.2, 1], made: true,
  hint: "A low-pass on everything you hear, drums and reverb too. Lower is darker.",
  words: cornerWords, rangeWords: (x) => (x >= 0.999 ? "open" : `${Math.round(x * 100)}% open`),
  ops: (v) => mixOps("filter", v),
};
// The space (0.4.5 P1): how much of the reverb is heard, 0 the least to 1 the most; drawn, from a
// field, or from how busy the take is (its own notes and hits, counted by the engine).
const roomWords = (x) => (x <= 0.005 ? "the least room" : x >= 0.995 ? "the most room" : `${Math.round(x * 100)}% of the most room`);
export const SPACE = {
  key: "space", title: "Space", lo: 0, hi: 1, step: 0.01, rest: 0.5, gate: false, range: [0.2, 1], made: true, density: true,
  hint: "More room when little is playing.", words: roomWords,
  ops: (v) => mixOps("space", v),
};
// One part of the take's mix written; the mix goes when neither the filter nor the space is left.
function mixOps(k, v) {
  const m = S.DOC.mix, other = k === "filter" ? "space" : "filter";
  if (v == null) return !m?.[k] ? [] : [{ op: "remove", path: m[other] ? `/mix/${k}` : "/mix" }];
  return [{ op: m ? "replace" : "add", path: "/mix", value: { ...(m || {}), [k]: v } }];
}
const EASES = [["linear", "Straight", "Straight lines between the points"], ["smooth", "Smooth", "Curves that ease in and out of each point"], ["step", "Steps", "Each point holds until the next"]];

// The fields a fader can follow: one value a step (a summary, or a field of one site).
function stepFields() {
  const ok = new Map((S.FIELD_LIST || []).filter((f) => f.voices == null || f.voices === 1).map((f) => [f.name, f]));
  const lays = (S.DOC.layers || []).filter((l) => l.loaded && ok.has(l.id)).map((l) => l.id);
  return [...new Set([...lays, ...ok.keys()])];
}

// The card. `on`: FADE or PACE; `path`: the fader's JSON pointer; `cur`: the fader or null;
// `who`: the words for what it is on.
export function faderCard(on, path, cur, who) {
  const card = el("div", { className: "card fader", "data-fold": `fader-${on.key}` }, el("h3", { textContent: on.title }), el("p", { className: "hint", textContent: on.hint }));
  const lc = on.title.toLowerCase(), labels = (S.SCORE?.bars || []).map((b) => b.label);
  const set = (v, words) => edit(on.ops ? on.ops(v) : [v == null ? (cur ? { op: "remove", path } : null) : { op: cur ? "replace" : "add", path, value: v }].filter(Boolean), `${who}: ${words}`);
  const hidden = blind(), fields = hidden ? [] : stepFields(), mode = cur?.drawn ? "drawn" : cur?.bind ? "bind" : cur?.density ? "density" : "";
  const opts = [{ value: "", label: "Off", hint: on === PACE ? "Every step at the calendar's pace" : on === BRIGHT ? "The track's fixed tone" : on === MIX ? "The mix open: no filter" : on === SPACE ? "The reverb as the render spec sets it" : "No fade: the trim alone" },
    { value: "drawn", label: "Drawn", hint: "Points you place, eased between: made, not data" },
    ...(on.density ? [{ value: "density", label: "Follows how busy the take is", hint: "More room when little is playing: the take's own notes and hits, counted at each step" }] : []),
    ...fields.map((f) => { const l = layerById(f); return { value: f, label: l?.name || f, color: l ? layerColor(l) : null, hint: `Follows ${l?.name || f}` }; })];
  const at = mode === "bind" ? cur.bind.field : mode;
  if (mode === "bind" && !opts.some((o) => o.value === at)) opts.push({ value: at, label: at, hint: `Follows ${at}` });
  card.append(picker(`${who} ${lc} from`, opts, at, (v) => {
    if (!v) return set(null, `${lc} off`);
    if (v === "density") return set({ density: { flip: true, range: on.range, smooth_steps: 4 } }, `${lc} follows how busy the take is, more when quiet`);
    if (v === "drawn") return set({ drawn: { points: [[labels[0], on.rest], [labels.at(-1), on.rest]], ease: "linear" } }, `${lc} drawn${on.made ? ", made" : ""}`);
    const range = mode === "bind" ? cur.bind.range.map((x) => Math.min(on.hi, Math.max(on.lo, x))) : on.range;
    set({ bind: { field: v, domain: faderDomain(v), range } }, `${lc} follows ${layerById(v)?.name || v}`);
  }, { kind: "chips" }));
  if (hidden) card.append(waits("Following waits", `While values are hidden, a ${lc} cannot follow a field: its range is read from the values. Show them first (H), or draw it.`));
  const slider = (label, value, lo, hi, step, words, onset) => {
    const r = el("input", { type: "range", min: String(lo), max: String(hi), step: String(step), value: String(value) });
    r.setAttribute("aria-label", `${who} ${lc} ${label.toLowerCase()}`); r.setAttribute("aria-valuetext", words(value));
    const o = el("output", { className: "mono", textContent: words(value) });
    r.addEventListener("input", () => { o.textContent = words(Number(r.value)); r.setAttribute("aria-valuetext", o.textContent); });
    r.addEventListener("change", () => onset(Number(r.value)));
    return el("label", { className: "rng" }, el("span", { textContent: label }), o, r);
  };
  if (mode === "bind") {
    const b = cur.bind, [lo, hi] = b.range, put = (nb, words) => set({ ...cur, bind: nb }, words), w = on.rangeWords || on.words;
    card.append(slider("Lowest", lo, on.lo, on.hi, on.step, w, (x) => put({ ...b, range: [x, hi] }, `${lc} from ${w(x)}`)),
      slider("Highest", hi, on.lo, on.hi, on.step, w, (x) => put({ ...b, range: [lo, x] }, `${lc} to ${w(x)}`)),
      picker(`${who} ${lc} direction`, [{ value: false, label: "Rising", hint: "High values give the highest" }, { value: true, label: "Falling", hint: "High values give the lowest" }], !!b.flip,
        (fl) => put({ ...b, flip: fl }, `${lc} ${fl ? "falling" : "rising"}`), { kind: "seg" }));
    if (on.gate !== false) {
      const g = cur.gate, pct = (u) => `${Math.round(u * 100)}% of the field's range`;
      card.append(picker(`${who} ${lc} gate`, [{ value: false, label: "Always", hint: "The fade follows the field at every step" }, { value: true, label: "Gate", hint: "Silent until the field passes a level, then in; out again only below a lower level" }], !!g,
        (v) => set(v ? { ...cur, gate: { open: 0.6, close: 0.4, ramp_seconds: 2 } } : { bind: b }, v ? `${lc} gated` : `${lc} always`), { kind: "seg" }));
      if (g) {
        card.append(slider("Opens above", g.open, 0.05, 1, 0.01, pct, (x) => set({ ...cur, gate: { ...g, open: x, close: Math.min(g.close, x - 0.01) } }, `${lc} opens above ${pct(x)}`)),
          slider("Shuts below", g.close, 0, 0.99, 0.01, pct, (x) => set({ ...cur, gate: { ...g, close: x, open: Math.max(g.open, x + 0.01) } }, `${lc} shuts below ${pct(x)}`)),
          slider("Ramp in", g.ramp_seconds ?? 0, 0, 10, 0.5, (x) => `${x} s`, (x) => set({ ...cur, gate: { ...g, ramp_seconds: x } }, `${lc} ramps in over ${x} s`)));
      }
    }
  } else if (mode === "density") {
    const d = cur.density, [lo, hi] = d.range ?? [0, 1], put = (nd, words) => set({ density: { ...d, ...nd } }, words);
    card.append(slider("Lowest", lo, on.lo, on.hi, on.step, on.words, (x) => put({ range: [x, hi] }, `${lc} from ${on.words(x)}`)),
      slider("Highest", hi, on.lo, on.hi, on.step, on.words, (x) => put({ range: [lo, x] }, `${lc} to ${on.words(x)}`)),
      picker(`${who} ${lc} direction`, [{ value: true, label: "More when quiet", hint: "Few notes and hits give the most room" }, { value: false, label: "More when busy", hint: "Many notes and hits give the most room" }], !!d.flip,
        (fl) => put({ flip: fl }, `${lc} ${fl ? "more when quiet" : "more when busy"}`), { kind: "seg" }),
      picker(`${who} ${lc} smoothing`, [0, 2, 4, 8].map((n) => ({ value: n, label: n ? `${n} steps` : "None", hint: n ? `A mean over ${n} steps each side` : "Each step's own count" })), d.smooth_steps ?? 0,
        (n) => put({ smooth_steps: n }, `${lc} smoothed over ${n} steps each side`), { kind: "seg" }), lineSignals(on, `follows how busy the take is, more when ${d.flip ? "quiet" : "busy"}`));
  } else if (mode === "drawn") {
    card.append(...pointList(on, cur, labels, who, set));
    if (on === FADE) {
      const tid = path.split("/")[2].slice(1), dr = el("button", { type: "button", textContent: "Draw on the lane", title: "Draw: a click on this track's lane places a point at that step; its height sets the value. Off again: a click seeks" });
      dr.setAttribute("aria-pressed", String(S.DRAW === tid));
      dr.addEventListener("click", () => { S.DRAW = S.DRAW === tid ? null : tid; dr.setAttribute("aria-pressed", String(S.DRAW === tid)); toast(S.DRAW ? `Draw is on: a click on ${who}'s lane places a fade point.` : "Draw is off: a click on a lane seeks."); });
      card.append(dr);
    }
  }
  if (on === PACE) card.append(...paceSignals(cur));
  if ((on === MIX || on === SPACE) && mode === "bind") card.append(lineSignals(on, "follows a field"));
  return card;
}

// A drawn fader's points as a list: each a step and a value, with Add (at the playhead's step)
// and Remove; the ease between them. The keyboard path for drawing.
function pointList(on, cur, labels, who, set) {
  const d = cur.drawn, lc = on.title.toLowerCase(), pts = d.points;
  const put = (np, words) => set({ drawn: { ...d, points: np } }, words);
  const list = el("ol", { className: "points" }); list.setAttribute("aria-label", `${who} ${lc} points`);
  pts.forEach(([lab, v], i) => {
    const sel = el("select"); sel.setAttribute("aria-label", `Point ${i + 1} step`);
    const lo = i ? labels.indexOf(pts[i - 1][0]) + 1 : 0, hi = i < pts.length - 1 ? labels.indexOf(pts[i + 1][0]) - 1 : labels.length - 1;
    labels.forEach((l, k) => { if (k >= lo && k <= hi) sel.append(el("option", { value: l, textContent: l, selected: l === lab })); });
    sel.addEventListener("change", () => put(pts.map((p, j) => (j === i ? [sel.value, p[1]] : p)), `${lc} point ${i + 1} at ${sel.value}`));
    const r = el("input", { type: "range", min: String(on.lo), max: String(on.hi), step: String(on.step), value: String(v) });
    r.setAttribute("aria-label", `Point ${i + 1} value`); r.setAttribute("aria-valuetext", on.words(v));
    const o = el("output", { className: "mono", textContent: on.words(v) });
    r.addEventListener("input", () => { o.textContent = on.words(Number(r.value)); r.setAttribute("aria-valuetext", o.textContent); });
    r.addEventListener("change", () => put(pts.map((p, j) => (j === i ? [p[0], Number(r.value)] : p)), `${lc} point ${i + 1} to ${on.words(Number(r.value))}`));
    const rm = el("button", { type: "button", textContent: "Remove", disabled: pts.length === 1, title: pts.length === 1 ? "A drawn fader keeps at least one point: choose Off to remove it" : `Remove point ${i + 1}` });
    rm.setAttribute("aria-label", `Remove point ${i + 1}`);
    rm.addEventListener("click", () => put(pts.filter((_, j) => j !== i), `${lc} point ${i + 1} removed`));
    list.append(el("li", {}, sel, el("label", { className: "rng" }, o, r), rm));
  });
  const add = el("button", { type: "button", textContent: "Add a point at the playhead" });
  add.addEventListener("click", () => {
    const k = Math.max(0, Math.min(labels.length - 1, barAt(nowT()))), lab = labels[k];
    if (pts.some((p) => p[0] === lab)) { toast(`A point is at ${lab} already: move the playhead to another step.`); return; }
    const val = valueAt(pts, labels, k, d.ease);
    const np = [...pts, [lab, val]].sort((a, b) => labels.indexOf(a[0]) - labels.indexOf(b[0]));
    put(np, `${lc} point at ${lab}, ${on.words(val)}`);
  });
  return [list, add, picker(`${who} ${lc} between points`, EASES.map(([v, l, h]) => ({ value: v, label: l, hint: h })), d.ease || "linear", (v) => set({ drawn: { ...d, ease: v } }, `${lc} ${v}`), { kind: "seg" })];
}

// The drawn value at step k, as the engine eases it (for a new point placed on the line).
export function valueAt(pts, labels, k, ease = "linear") {
  const xs = pts.map(([l, v]) => [labels.indexOf(l), v]).filter(([i]) => i >= 0);
  if (!xs.length) return 1;
  if (k <= xs[0][0]) return xs[0][1];
  if (k >= xs.at(-1)[0]) return xs.at(-1)[1];
  const j = xs.findIndex(([i]) => i > k), [a, va] = xs[j - 1], [b, vb] = xs[j];
  let u = (k - a) / (b - a);
  if (ease === "step") u = 0; else if (ease === "smooth") u = u * u * (3 - 2 * u);
  return +(va + u * (vb - va)).toFixed(3);
}

// The pace at each step as the score has it (a step's length over the calendar's), and the
// sections where it changes: [{k, label, f}], the first at the first step.
export function paceSections() {
  const bars = S.SCORE?.bars || [], st = S.DOC.clock.step_seconds, out = [];
  bars.forEach((b, k) => { const f = +(b.dur / st).toFixed(2); if (!out.length || out.at(-1).f !== f) out.push({ k, label: b.label, f }); });
  return out;
}
export const paceWords = (s) => `From ${s.label}: ${PACE.words(s.f)}`;
// The pace line: the pace over the take's steps, with the calendar's pace as a flat reference.
function paceLine(secs) {
  const n = (S.SCORE?.bars || []).length, W = 300, H = 48, y = (f) => (H - 6 - ((Math.log2(f) + 2) / 4) * (H - 12)).toFixed(1);
  const s = sv("svg", { viewBox: `0 0 ${W} ${H}`, width: String(W), height: String(H), class: "paceline", role: "img" });
  s.setAttribute("aria-label", `Pace line: ${secs.map(paceWords).join("; ")}`);
  s.append(sv("line", { x1: 0, x2: W, y1: y(1), y2: y(1), class: "calendar", "stroke-dasharray": "3 3" }));
  const pts = secs.flatMap((q, i) => { const x0 = (q.k / n) * W, x1 = ((secs[i + 1]?.k ?? n) / n) * W; return [`${x0.toFixed(1)},${y(q.f)}`, `${x1.toFixed(1)},${y(q.f)}`]; });
  s.append(sv("polyline", { points: pts.join(" "), fill: "none", stroke: "currentColor", "stroke-width": "2" }));
  return s;
}
// The pace card's signals: the line (not while values are hidden for a pace read from a field)
// and the words at each change, one line a section.
export function paceSignals(cur) {
  const secs = paceSections(), out = [];
  if (secs.length < 2) return [el("p", { className: !secs.length || secs[0].f === 1 ? "mute small xo" : "mute small", textContent: !secs.length || secs[0].f === 1 ? "Every step at the calendar's pace." : `Every step: ${PACE.words(secs[0].f)}.` })];
  // A pace read from a field, with values hidden: where it changes would show the field's shape.
  if (cur?.bind && blind()) return [el("p", { className: "mute small", textContent: `The pace follows a field and changes ${secs.length - 1} times; where is hidden while values are hidden.` })];
  out.push(paceLine(secs));
  const ul = el("ul", { className: "pacewords" }); ul.setAttribute("aria-label", "Where the pace changes");
  for (const q of secs.slice(0, 40)) ul.append(el("li", { textContent: paceWords(q) }));
  if (secs.length > 40) ul.append(el("li", { textContent: `and ${secs.length - 40} more changes` }));
  out.push(ul);
  return out;
}

// A filter or space that follows a field or the take's density: how often it changes, and that
// it holds at a gap. Where it changes would show the data's shape, so with values hidden only the
// count is said, as the pace: no step and no share.
function lineSignals(on, how) {
  const n = Math.max(0, (S.SCORE?.mix?.[on.key === "mix" ? "filter" : on.key]?.length || 1) - 1), lc = on.title.toLowerCase();
  const more = how === "follows a field" ? " It holds where the field has no value." : "";
  const times = `${n} time${n === 1 ? "" : "s"}`;
  return el("p", { className: "mute small", textContent: blind() ? `The ${lc} ${how} and changes ${times}; where is hidden while values are hidden.` : `The ${lc} ${how} and changes ${times}.${more}` });
}

// Draw mode: a click on the track's lane puts a fade point at that step, its height the
// value (the top of the lane is the most, the foot none); a point already there moves.
export function drawPoint(tr, k, up) {
  const d = tr.strip.fade.drawn, labels = S.SCORE.bars.map((b) => b.label), lab = labels[k];
  const v = +(Math.max(0, Math.min(1, up)) * (FADE.hi - FADE.lo) + FADE.lo).toFixed(2);
  const pts = [...d.points.filter((p) => p[0] !== lab), [lab, v]].sort((a, b) => labels.indexOf(a[0]) - labels.indexOf(b[0]));
  edit([{ op: "replace", path: `/tracks/@${tr.id}/strip/fade`, value: { drawn: { ...d, points: pts } } }], `${tr.name || tr.id}: fade point at ${lab}, ${FADE.words(v)}`);
}

// ---- Opening and ending --------------------------------------------------------------
// Made spans before and after the data, from the take's harmony: the opening holds the first
// chord with no pulse and no bass, and the data starts that much later; the ending slows the
// last measures to twice their length, then holds the last chord while the tail rings.
const SPAN_SECONDS = [4, 8, 15];
export function spanCard() {
  const card = el("div", { className: "card fader", "data-fold": "ends" }, el("h3", { textContent: "Opening and ending" }),
    el("p", { className: "hint", textContent: "Made from the harmony, not data: Data only (O) plays the take without them." }));
  for (const [key, title, hint] of [["opening", "Opening", "The first chord held before the data, with no pulse and no bass"], ["ending", "Ending", "The last measures slow to twice as long, then the last chord rings out"]]) {
    const cur = S.DOC[key] ?? null, path = `/${key}`;
    const opts = [{ value: "", label: "Off", hint: `No ${title.toLowerCase()}` }, ...SPAN_SECONDS.map((s) => ({ value: String(s), label: `${s} s`, hint: `${hint}, ${s} seconds` }))];
    const at = cur ? String(cur.seconds) : "";
    if (cur && !opts.some((o) => o.value === at)) opts.push({ value: at, label: `${cur.seconds} s`, hint: `${hint}, ${cur.seconds} seconds` });
    card.append(el("p", { className: "small mute", textContent: title }), picker(`Take ${title.toLowerCase()}`, opts, at, (v) => {
      if (!v) { if (cur) edit([{ op: "remove", path }], `${title.toLowerCase()} off`); return; }
      edit([{ op: cur ? "replace" : "add", path, value: { ...(cur || {}), seconds: Number(v) } }], `${title.toLowerCase()} ${v} s, made`);
    }, { kind: "chips" }));
  }
  return card;
}
