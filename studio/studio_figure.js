// The studio: the Figure card (an arpeggio, a chord strummed or struck, or an ostinato). A track's
// rhythm says when a hit lands;
// the figure says which note of a repeating shape it plays, in scale steps above the data's own
// pitch. The shape is made by hand; where it sits, how loud it is and how much of it sounds can be
// the data's.
import { el, picker, roving } from "./studio_ui.js";
import { layerById, noteName, S, trackColor } from "./studio_state.js";
import { edit, trackField } from "./studio_edits.js";

const SHAPES = [["up", "Up", "Each chord note in turn, low to high"], ["down", "Down", "High to low"], ["updown", "Up and down", "Up, then back down"], ["broken", "Broken", "Low, high, middle, high"]];
// A figure's own pace to start from: the cell nearest a fifth of a second.
const pace = () => { const sp = S.DOC.clock.step_seconds, qs = [{ per_step: 8 }, { per_step: 4 }, { per_step: 2 }, { steps: 1 }], len = (q) => (q.per_step ? sp / q.per_step : sp); return qs.reduce((a, b) => (Math.abs(Math.log(len(b) / 0.2)) < Math.abs(Math.log(len(a) / 0.2)) ? b : a)); };
// The cell a track's drawn rhythm has now, or a figure's own pace.
const cellOf = (s) => (s?.by?.kind === "grid" ? s.by.cell ?? { steps: 1 } : pace());
// The count that sounds, for a figure of n notes: a shorter one drops the thresholds past its last
// note, a longer one has them set again over the field's range, so every note can sound.
const spread = (field, low, n, [a, b]) => ({ levels: { field, edges: Array.from({ length: n - low }, (_, i) => a + ((b - a) * (i + 1)) / (n - low + 1)), base: low } });
function fitted(k, n, domainFor) {
  if (!k || n < 2) return undefined;
  if (!k.levels) return k.fixed < n ? k : undefined;
  const { field, edges, base = 1 } = k.levels, low = Math.min(base, n - 1);
  if (edges.length >= n - low) return { levels: { ...k.levels, base: low, edges: edges.slice(0, n - low) } };
  return spread(field, low, n, domainFor(field));
}
const plural = (x, k) => `${x} ${k}${x === 1 ? "" : "s"}`;
// The chord's third and fifth as places in the take's scale, by their distance from the root, so a
// scale of five tones or seven gives its own chord.
function chordSteps(scale) {
  const near = (want, d) => want.map((q) => scale.indexOf(q)).find((k) => k > 0) ?? Math.min(d, scale.length - 1);
  return [...new Set([0, near([4, 3, 5], 1), near([7, 6, 8], 2)])].sort((a, b) => a - b);
}
export function arpeggio(shape, octaves, scale) {
  const c = chordSteps(scale), L = scale.length, up = [...Array.from({ length: octaves }, (_, o) => c.map((d) => d + o * L)).flat(), octaves * L];
  if (shape === "down") return [...up].reverse();
  if (shape === "updown") return [...up, ...up.slice(1, -1).reverse()];
  if (shape === "broken") return Array.from({ length: octaves }, (_, o) => [c[0], c.at(-1), c[1] ?? c[0], c.at(-1)].map((d) => d + o * L)).flat();
  return up;
}
// A chord's own shapes, from the bass up: a data-set number of notes keeps the lowest.
const VOICINGS = [["three", "Three notes", "Root, third and fifth, close together"], ["four", "Four notes", "The three with the octave on top"], ["open", "Six strings", "Spread as a guitar's barre chord: root, fifth, octave, third, fifth, octave"], ["fifth", "Fifths", "Root, fifth and octave: no third, so neither major nor minor"]];
export function voicing(k, scale) {
  const c = chordSteps(scale), L = scale.length, five = c.at(-1);
  return { three: c, four: [...c, L], open: [...new Set([0, five, L, L + (c[1] ?? 0), L + five, 2 * L])], fifth: [0, five, L] }[k];
}
// A strumming hand's rhythm to start from, over the cells of a measure (eight where there is none).
function strokes(cell, struck) {
  const m = (S.MEASURE?.steps || 0) * (cell.per_step || 1 / cell.steps), n = m >= 4 && m <= 16 && m % 2 === 0 ? m : 8;
  if (struck) return Array.from({ length: n }, (_, i) => (i % (n % 3 ? 4 : 3) ? "." : "x")).join("");
  return n === 8 ? "x.xx.xxx" : Array.from({ length: n }, (_, i) => (i === 1 ? "." : "x")).join("");
}
const same = (a, b) => a.length === b.length && a.every((x, i) => x === b[i]);
function shapeOf(notes, scale) {
  for (const o of [1, 2]) for (const [k] of SHAPES) if (same(notes, arpeggio(k, o, scale))) return { shape: k, octaves: o };
  return null;
}
// The drawn grid's columns: with one figure note a hit, the rhythm's cells (a rest is null); over an
// even pulse, or a rhythm of another length, the figure's own notes. A shape in step with its
// rhythm (one note a hit, or an even pulse) can hold rests, which are written to the rhythm.
const even = (s) => s.by.kind === "grid" && !s.by.steps.includes(".");
const locked = (s) => even(s) || (s.by.kind === "grid" && [...s.by.steps].filter((c) => c === "x").length === s.figure.notes.length);
function columns(s) {
  if (even(s) || !locked(s)) return [...s.figure.notes];
  let k = 0; return [...s.by.steps].map((c) => (c === "x" ? s.figure.notes[k++] : null));
}
// How many of a figure's notes sound at a value of its field, as the engine counts them.
export function soundingAt(f, valueOf) {
  const k = f.sounding, n = f.notes.length; if (!k) return n;
  if (!k.levels) return k.fixed;
  const x = valueOf(k.levels.field); return x == null ? 0 : (k.levels.base ?? 1) + k.levels.edges.filter((e) => x >= e).length;
}
// Which figure notes a step holds, for Trace: known where the hits are a drawn grid.
export function figureAt(s, i) {
  const c = s.by.cell || { steps: 1 };
  if (s.figure.restart || s.by.kind !== "grid") return null;
  const len = s.by.steps.length, per = [...s.by.steps].filter((x) => x === "x").length, out = [];
  const from = c.per_step ? i * c.per_step : Math.ceil(i / c.steps), to = c.per_step ? from + c.per_step : Math.floor(i / c.steps) + 1;
  for (let q = from; q < to; q++) if (s.by.steps[q % len] === "x") {
    const hit = Math.floor(q / len) * per + [...s.by.steps.slice(0, q % len)].filter((x) => x === "x").length;
    if (s.figure.chord) out.push(...s.figure.notes.keys()); else out.push(hit % s.figure.notes.length);
  }
  return out;
}
const degreeName = (d, scale) => noteName(S.DOC.harmony.root_midi + scale[d % scale.length] + 12 * Math.floor(d / scale.length));
export function figureCard(tr, who, path, { keepLength, domainFor }) {
  const em = tr.emitter, s = tr.sampler, f = s?.figure, scale = S.DOC.harmony.scale, L = scale.length;
  const card = el("div", { className: "card full figure", "data-fold": "figure" }, el("h3", { textContent: "Figure" }));
  const write = (v, words) => edit([{ op: s ? "replace" : "add", path: `${path}/sampler`, value: v }, ...(s && v.by === s.by ? [] : keepLength(em, path, s?.by, v.by))], `${who}: ${words}`);
  const fresh = () => ({ kind: "grid", steps: "xxxxxxxx", cell: pace() });
  const put = (p, words) => write({ ...s, figure: { ...f, ...p } }, words);
  const reshape = (notes, words) => put({ notes, sounding: fitted(f.sounding, notes.length, domainFor) }, words);
  const is = f && shapeOf(f.notes, scale), kind = !f ? "" : f.chord ? (f.chord.gap_seconds ? "strum" : "struck") : is ? "arp" : "own";
  card.append(picker(`${who} figure`, [
    { value: "", label: "None", hint: "Each hit plays the data's own note" },
    { value: "arp", label: "Arpeggio", hint: "The chord's notes one after another, following the chords" },
    { value: "strum", label: "Strum", hint: "The whole chord at each hit, one string after another" },
    { value: "struck", label: "Struck", hint: "The whole chord at each hit, all at once, as on a piano or mallets" },
    { value: "own", label: "Ostinato", hint: "A short shape you draw, repeating" },
  ], kind, (k) => {
    if (!k) { const y = { ...s }; delete y.figure; return write(y, "no figure"); }
    if (k === "strum" || k === "struck") {
      const chord = k === "strum" ? { gap_seconds: 0.018, stroke: "both" } : {};
      if (f?.chord) return put({ chord }, k === "strum" ? "chords strummed" : "chords struck");
      const cell = cellOf(s), notes = voicing(k === "strum" ? "open" : "four", scale);
      const by = !s || even(s) ? { kind: "grid", steps: strokes(cell, k === "struck"), cell } : s.by;
      return write({ ...s, by, figure: { notes, chord, sounding: fitted(f?.sounding, notes.length, domainFor) } }, k === "strum" ? "chords, strummed" : "chords, struck");
    }
    const up = arpeggio("updown", 1, scale);
    if (k === "arp") return write({ ...s, by: s?.by ?? fresh(), figure: { ...f, notes: up, sounding: fitted(f?.sounding, up.length, domainFor), chord: undefined } }, "arpeggio, up and down");
    const c = chordSteps(scale), n = [0, c.at(-1), L, c.at(-1), L + (c[1] ?? 0), c.at(-1)];
    return write({ ...s, by: { kind: "grid", steps: "x.xx.xxx", cell: cellOf(s) }, figure: { ...f, notes: n, sounding: fitted(f?.sounding, n.length, domainFor), chord: undefined } }, "ostinato");
  }, { kind: "seg" }));
  if (!f) return card.append(el("p", { className: "hint", textContent: "A repeating shape of notes laid over the data's pitch. The shape is yours; the data still moves it up and down and sets how loud it is." })), card;
  if (f.chord) chordRows(card, { who, f, scale, put, reshape, color: trackColor(tr, 0) });
  else drawnRows(card, { who, f, s, is, scale, put, write, reshape, domainFor, color: trackColor(tr, 0) });
  // How much of it sounds: all of it, or from two notes to all as a layer rises.
  const own = S.FIELD_LIST.find((x) => x.name === trackField(tr));
  const fits = (id) => { const x = S.FIELD_LIST.find((q) => q.name === id); return !x || x.voices == null || (own?.voices != null && x.first_voice === own.first_voice && x.voices === own.voices); };
  const lv = f.sounding?.levels, n = f.notes.length;
  if (n > 1) {
    const sel = el("select", {}, new Option("All of them", ""), ...(f.sounding?.fixed != null ? [new Option(`The first ${f.sounding.fixed}`, "=")] : []), ...(S.DOC.layers || []).filter((l) => (l.loaded && fits(l.id)) || l.id === lv?.field).map((l) => new Option(`More as ${l.name || l.id} rises`, l.id)));
    sel.value = lv?.field ?? (f.sounding ? "=" : ""); sel.setAttribute("aria-label", `${who} figure notes sounding`);
    sel.addEventListener("change", () => {
      if (!sel.value) return put({ sounding: undefined }, "the whole figure sounds");
      if (sel.value === "=") return;
      const low = Math.min(2, n - 1);
      put({ sounding: spread(sel.value, low, n, domainFor(sel.value)) }, `figure grows from ${low} to ${plural(n, "note")} with ${layerById(sel.value)?.name || sel.value}`);
    });
    card.append(el("label", { className: "lenrow" }, "Notes sounding", sel));
  }
  return card;
}
// An arpeggio's or an ostinato's rows: the shape, its grid and where it starts again.
function drawnRows(card, { who, f, s, is, scale, put, write, reshape, domainFor, color }) {
  const L = scale.length;
  if (is) {
    card.append(el("p", { className: "small mute", textContent: "Shape" }), picker(`${who} arpeggio shape`, SHAPES.map(([value, label, hint]) => ({ value, label, hint })), is.shape, (k) => reshape(arpeggio(k, is.octaves, scale), `arpeggio, ${SHAPES.find((x) => x[0] === k)[1].toLowerCase()}`), { kind: "seg" }),
      el("p", { className: "small mute", textContent: "Span" }), picker(`${who} arpeggio span`, [1, 2].map((o) => ({ value: o, label: plural(o, "octave") })), is.octaves, (o) => reshape(arpeggio(is.shape, o, scale), `arpeggio over ${plural(o, "octave")}`), { kind: "seg" }));
  }
  // The grid: a column a cell, a row a scale step. One note a column; the note again is a rest.
  const cols = columns(s), lock = locked(s), top = Math.min(28, Math.max(L + 2, ...f.notes));
  const save = (next, words) => {
    const notes = next.filter((x) => x != null); if (!notes.length) return;
    const fig = { ...f, notes, sounding: fitted(f.sounding, notes.length, domainFor) };
    write({ ...s, figure: fig, ...(lock ? { by: { ...s.by, steps: next.map((x) => (x == null ? "." : "x")).join("") } } : {}) }, words);
  };
  const wrap = el("div", { className: "figwrap", role: "group" }); wrap.setAttribute("aria-label", `${who} figure grid, ${plural(cols.length, "cell")}, scale steps 0 to ${top}`);
  for (let d = top; d >= 0; d--) {
    const row = el("div", { className: `figrow${d % L === 0 ? " root" : ""}`, role: "group" }); row.setAttribute("aria-label", `Step ${d}, ${degreeName(d, scale)}`);
    row.append(el("span", { className: "mono small mute", "aria-hidden": "true", textContent: String(d) }));
    cols.forEach((x, i) => {
      const on = x === d, b = el("button", { type: "button", className: i % 4 ? "" : "beat" });
      b.setAttribute("aria-pressed", String(on)); b.setAttribute("aria-label", `Cell ${i + 1}, step ${d}`);
      if (on) b.style.background = color;
      b.addEventListener("click", () => {
        if (on && !lock) return; // a figure apart from its rhythm holds no rests of its own
        const y = [...cols]; y[i] = on ? null : d; save(y, on ? `figure cell ${i + 1} rests` : `figure cell ${i + 1} at step ${d}`);
      });
      row.append(b);
    });
    wrap.append(roving(row) || row);
  }
  const sizes = [...new Set([3, 4, 5, 6, 7, 8, 12, 16, cols.length])].sort((a, b) => a - b);
  card.append(wrap, el("div", { className: "lenrow" }, el("span", { className: "cap", textContent: "Cells" }), picker(`${who} figure length`, sizes.map((n) => ({ value: n, label: String(n) })), cols.length, (n) => {
    const y = Array.from({ length: n }, (_, i) => cols[i % cols.length]); if (y.every((x) => x == null)) y[0] = 0; save(y, `figure of ${plural(n, "cell")}`);
  }, { kind: "seg" })),
  el("p", { className: "hint", textContent: lock ? "Numbers are scale steps above the note the data gives. Press a note again for a rest." : "This shape and the rhythm have different lengths, so it moves against the beat. Rests are drawn in the Rhythm card." }));
  if (S.MEASURE) card.append(el("p", { className: "small mute", textContent: "Starts again" }), picker(`${who} figure restart`, [{ value: false, label: "At its end", hint: "It keeps going, so an odd length drifts across the measures" }, { value: true, label: "Each measure", hint: "Back to its first note at every measure" }], !!f.restart, (r) => put({ restart: r || undefined }, r ? "figure starts again each measure" : "figure keeps going"), { kind: "seg" }));
}
// A chord's rows: its notes (a shape, or picked one by one), and for a strum its hand.
function chordRows(card, { who, f, scale, put, reshape, color }) {
  const L = scale.length, top = Math.min(28, Math.max(2 * L, ...f.notes)), now = VOICINGS.find(([k]) => same(voicing(k, scale), f.notes))?.[0];
  card.append(el("p", { className: "small mute", textContent: "Notes" }), picker(`${who} chord notes`, VOICINGS.map(([value, label, hint]) => ({ value, label, hint })), now, (k) => reshape(voicing(k, scale), `chord of ${plural(voicing(k, scale).length, "note")}`), { kind: "seg" }));
  const row = el("div", { className: "cellrow", role: "group" }); row.setAttribute("aria-label", `${who} chord, scale steps 0 to ${top}`);
  for (let d = 0; d <= top; d++) {
    const on = f.notes.includes(d), b = el("button", { type: "button", className: d % L ? "" : "beat", textContent: String(d) });
    b.setAttribute("aria-pressed", String(on)); b.setAttribute("aria-label", `Step ${d}, ${degreeName(d, scale)}`);
    if (on) Object.assign(b.style, { background: color, color: "#0b1a24" });
    b.addEventListener("click", () => {
      const y = (on ? f.notes.filter((x) => x !== d) : [...f.notes, d]).sort((x, z) => x - z);
      if (y.length) reshape(y, on ? `chord without step ${d}` : `chord with step ${d}`);
    });
    row.append(b);
  }
  card.append(roving(row) || row, el("p", { className: "hint", textContent: "Numbers are scale steps above the note the data gives. The chord sounds at every hit of the Rhythm card and follows the chords." }));
  if (!f.chord.gap_seconds) return;
  const g = el("input", { type: "range", min: "1", max: "150", step: "1", value: String(Math.round(f.chord.gap_seconds * 1000)) }), out = el("output", { textContent: `${g.value} ms` });
  g.setAttribute("aria-label", `${who} time between strings`); g.setAttribute("aria-valuetext", `${g.value} milliseconds`);
  g.addEventListener("input", () => { out.textContent = `${g.value} ms`; g.setAttribute("aria-valuetext", `${g.value} milliseconds`); });
  g.addEventListener("change", () => put({ chord: { ...f.chord, gap_seconds: Number(g.value) / 1000 } }, `strum, ${g.value} ms between strings`));
  const hands = [["down", "Down", "Lowest string first"], ["up", "Up", "Highest string first"], ["both", "Down and up", "The hand swings with the cells: down on the first, up on the next, whether or not it strikes"]];
  card.append(el("p", { className: "small mute", textContent: "Hand" }), picker(`${who} strum hand`, hands.map(([value, label, hint]) => ({ value, label, hint })), f.chord.stroke ?? "down", (k) => put({ chord: { ...f.chord, stroke: k } }, `strum ${hands.find((x) => x[0] === k)[1].toLowerCase()}`), { kind: "seg" }),
    el("label", { className: "lenrow" }, "Between strings", g, out));
}
