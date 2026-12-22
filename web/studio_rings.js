// The studio: the Rings chart in the Map tab (0.5 rings R4). Split from studio_map.js.
// One ring a layer (its voices as their median, as its lane's summary), then any field a track
// reads with no layer, then the chord loop's field. The water year runs clockwise from October at
// the top; a take of many years shows the year under the hand and redraws at each new year.
// Two copies of the year, dim and lit, are drawn once per build with their ticks and labels; a
// frame draws the dim copy, the lit copy clipped to the hand's sweep, and the hand.
import { el, fmtAxis, picker } from "./studio_ui.js";
import { $, barAt, blind, COLORS, layerColor, medianRow, nowT, S, say, view } from "./studio_state.js";
import { trackField } from "./studio_edits.js";
import { describeField, unitsOf } from "./studio_tracks.js";
import { chordWordsAt } from "./studio_harmony.js";

const MON = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
const DAY = 86400000, MAX_RINGS = 18, SMALL = 600, SMALL_RINGS = 8;
export const RINGS = { view: (() => { try { return localStorage.getItem("sg.studio.mapview") === "rings" ? "rings" : "map"; } catch (_) { return "map"; } })(), key: null, ms: { build: 0, frame: 0 } };

// The view picker above the figure: Map or Rings, a way of looking kept in this browser.
export function mapViewPicker(onPick) {
  const g = picker("Map view", [{ value: "map", label: "Map", hint: "The sites, lit as their tracks sound" }, { value: "rings", label: "Rings", hint: "The water year as rings: one a layer, the hand at the playhead" }], RINGS.view, (v) => { RINGS.view = v; try { localStorage.setItem("sg.studio.mapview", v); } catch (_) { /* private mode */ } onPick(v); }, { kind: "seg" });
  g.id = "mapview"; return g;
}

// A step's day (ms, UTC) from its label, or null when the label is not a date.
const dayOf = (lab) => { const m = /^(\d{4})-(\d{2})(?:-(\d{2}))?/.exec(lab || ""); return m ? Date.UTC(+m[1], +m[2] - 1, +(m[3] || 1)) : null; };
const wyOf = (d) => { const x = new Date(d); return x.getUTCFullYear() + (x.getUTCMonth() >= 9 ? 1 : 0); };
const wyStart = (wy) => Date.UTC(wy - 1, 9, 1);

// The rings' rows: what each ring reads, its colour, its values a step, and the measured field
// under a layer with steps. Values hidden: the shapes come from what the lanes already hold.
function ringRows() {
  const out = [], seen = new Set(), compiled = new Set(S.SCORE.tracks.map((t) => t.id));
  const add = (r) => { if (seen.has(r.field)) return; seen.add(r.field); let v = null; try { v = view(r.field); } catch (_) { /* hidden */ } out.push({ ...r, v, row: v ? medianRow(v) : null, made: !!describeField(r.field)?.method }); };
  for (const l of S.DOC.layers || []) if (l.loaded !== false) add({ id: l.id, name: l.name || l.id, field: l.id, color: layerColor(l), of: l.of && (l.steps || []).length ? l.of : null });
  S.DOC.tracks.filter((t) => compiled.has(t.id) && !t.layer).forEach((t, k) => { const f = trackField(t); if (f) add({ id: f, name: f, field: f, color: COLORS[(out.length + k) % COLORS.length], of: null }); });
  const lf = S.DOC.harmony.loop?.field; if (lf) add({ id: lf, name: `chord loop: ${lf}`, field: lf, color: COLORS[out.length % COLORS.length], of: null, loop: true });
  for (let q = 0, n0 = out.length; RINGS.pad && n0 && out.length < RINGS.pad; q++) out.push({ ...out[q % n0], id: `${out[q % n0].id}#${q}`, name: `${out[q % n0].name} (bench copy)` });
  // F9: six colours serve up to 18 rings. A colour's second ring is lighter, its third darker, so
  // no two rings share a shade; the first keeps its lane's colour.
  const used = new Map();
  for (const r of out) { const n = used.get(r.color) || 0; used.set(r.color, n + 1); if (n) r.color = shade(r.color, n % 2 ? 0.45 : -0.4); }
  for (const r of out) {
    const fin = (r.row || []).filter((x) => x != null); let lo = Infinity, hi = -Infinity; for (const x of fin) { if (x < lo) lo = x; if (x > hi) hi = x; }
    r.lo = fin.length ? lo : 0; r.hi = fin.length ? hi : 1;
    if (r.of) { try { const w = view(r.of), at = new Map(w.labels.map((lb, k) => [lb, k])), m = medianRow(w); r.src = S.SCORE.bars.map((b) => { const k = at.get(b.label); return k == null ? null : m[k]; }); } catch (_) { r.src = null; } }
  }
  return out;
}

// A hex colour toward white (f > 0) or black (f < 0) by the share f.
function shade(hex, f) {
  const m = /^#?([0-9a-f]{6})$/i.exec(String(hex).trim()); if (!m) return hex;
  const n = parseInt(m[1], 16), ch = (k) => { const c = (n >> k) & 255; return Math.round(f > 0 ? c + (255 - c) * f : c * (1 + f)); };
  return `#${[16, 8, 0].map((k) => ch(k).toString(16).padStart(2, "0")).join("")}`;
}
// The steps' days and the year under step i: its start and length in ms, or the whole take as one
// turn when the labels are not dates.
function yearOf(i) {
  const bars = S.SCORE.bars, d = dayOf(bars[i]?.label);
  if (d == null || bars.some((b, k) => k < 3 && dayOf(b.label) == null)) return { wy: null, a: 0, len: bars.length, at: (k, f) => k + f };
  const wy = wyOf(d), a = wyStart(wy), len = wyStart(wy + 1) - a;
  const D = S.RINGDAYS?.bars === bars ? S.RINGDAYS.days : (S.RINGDAYS = { bars, days: bars.map((b) => dayOf(b.label)) }).days;
  // A step's place: its day, and part way to the next step's day (or one step on, at the end).
  const at = (k, f) => { const d0 = D[k] ?? a, d1 = D[k + 1] ?? d0 + (k > 0 && D[k - 1] != null ? d0 - D[k - 1] : DAY); return d0 + f * (d1 - d0); };
  return { wy, a, len, at };
}

// Build: the rings for the year under step i into the two copies, at the figure's size.
export function build(i) {
  const t0 = performance.now(), cv = $("ringcv"), fig = $("ringfig");
  // The table keeps 300 px beside the chart while the chart can stay 360 px or more; else it goes below.
  const fw = Math.round(fig.getBoundingClientRect().width || 480), css = Math.max(240, fw >= 876 ? 560 : fw - 316 >= 360 ? fw - 316 : Math.min(560, fw - 8));
  const dpr = Math.min(window.devicePixelRatio || 1, 2), RS = Math.round(css * dpr);
  const rows = ringRows(), Y = yearOf(i), n = fw < SMALL ? SMALL_RINGS : MAX_RINGS, drawn = rows.slice(0, n);
  cv.width = cv.height = RS; cv.style.width = cv.style.height = `${css}px`;
  const CX = RS / 2, R0 = RS * 0.16, R1 = RS * 0.42, ang = (x) => -Math.PI / 2 + ((x - Y.a) / Y.len) * Math.PI * 2;
  const cs = getComputedStyle(fig), ink = cs.color, mute = cs.getPropertyValue("--mute").trim() || ink, line = cs.getPropertyValue("--line").trim() || mute;
  const bars = S.SCORE.bars, steps = []; for (let k = 0; k < bars.length; k++) { const x = Y.at(k, 0); if (Y.wy == null || (x >= Y.a && x < Y.a + Y.len)) steps.push(k); }
  const copy = (alpha) => {
    const c = document.createElement("canvas"); c.width = c.height = RS; const g = c.getContext("2d"), band = (R1 - R0) / Math.max(1, drawn.length);
    drawn.forEach((r, q) => {
      const base = R0 + q * band + band * 0.1, h = band * 0.8;
      g.fillStyle = r.color; g.globalAlpha = alpha * 0.14; g.beginPath(); g.arc(CX, CX, base + h, 0, Math.PI * 2); g.arc(CX, CX, base, 0, Math.PI * 2, true); g.fill();
      g.globalAlpha = alpha;
      if (r.row) for (const k of steps) {
        const x = r.row[k]; if (x == null) continue;
        const u = r.hi > r.lo ? (x - r.lo) / (r.hi - r.lo) : 0.5, a0 = ang(Y.at(k, 0)), a1 = ang(Y.at(k, 1)) + 0.002;
        g.beginPath(); g.arc(CX, CX, base + Math.max(0.04, u) * h, a0, a1); g.arc(CX, CX, base, a1, a0, true); g.closePath(); g.fill();
      }
      if (r.made) { g.globalAlpha = alpha * 0.8; g.strokeStyle = r.color; g.lineWidth = Math.max(1, dpr); g.setLineDash([4 * dpr, 3 * dpr]); g.beginPath(); g.arc(CX, CX, base + h, 0, Math.PI * 2); g.stroke(); g.setLineDash([]); }
    });
    // Ticks and month names (dates), or quarters of the take; and the year in the middle.
    g.globalAlpha = 1; g.strokeStyle = line; g.fillStyle = mute; g.lineWidth = Math.max(1, dpr); g.textAlign = "center"; g.textBaseline = "middle"; g.font = `${Math.round(12 * dpr)}px system-ui, sans-serif`;
    const tick = (x, label) => { const a = ang(x); g.beginPath(); g.moveTo(CX + Math.cos(a) * (R1 + 3 * dpr), CX + Math.sin(a) * (R1 + 3 * dpr)); g.lineTo(CX + Math.cos(a) * (R1 + 9 * dpr), CX + Math.sin(a) * (R1 + 9 * dpr)); g.stroke(); return a; };
    if (Y.wy != null) for (let m = 0; m < 12; m++) { const d0 = Date.UTC(Y.wy - 1, 9 + m, 1), d1 = Date.UTC(Y.wy - 1, 10 + m, 1); tick(d0); const a = ang((d0 + d1) / 2); g.fillText(MON[(9 + m) % 12], CX + Math.cos(a) * (R1 + 22 * dpr), CX + Math.sin(a) * (R1 + 22 * dpr)); }
    else for (let q = 0; q < 4; q++) { const x = (q * Y.len) / 4, a = tick(x); g.fillText(bars[Math.min(bars.length - 1, Math.round(x))]?.label || "", CX + Math.cos(a) * (R1 + 26 * dpr), CX + Math.sin(a) * (R1 + 26 * dpr)); }
    g.fillStyle = ink; g.font = `600 ${Math.round(18 * dpr)}px system-ui, sans-serif`; g.fillText(Y.wy != null ? `Water year ${Y.wy}` : "the take", CX, CX - 4 * dpr);
    g.fillStyle = mute; g.font = `${Math.round(11 * dpr)}px system-ui, sans-serif`; g.fillText(Y.wy != null ? `Oct ${Y.wy - 1} to Sep ${Y.wy}` : `${drawn.length} ring${drawn.length === 1 ? "" : "s"}`, CX, CX + 14 * dpr);
    return c;
  };
  S.RINGS = { RS, CX, R1, dpr, Y, rows, drawn, ang, dim: copy(0.25), lit: copy(1), ink, i: -1 };
  RINGS.key = keyOf(i); RINGS.ms.build = performance.now() - t0;
  cv.setAttribute("aria-label", `Rings for ${Y.wy != null ? `water year ${Y.wy}, October at the top, clockwise` : "the whole take, clockwise from the top"}: ${drawn.map((r) => r.name).join(", ")}${rows.length > drawn.length ? `; ${rows.length - drawn.length} more in the table` : ""}. Left and Right step, Shift a measure, Home and End.`);
  $("ringcap").textContent = rows.length ? `One ring a layer, from the middle out; a ring's height is its value against its own lowest and highest over the take.${rows.some((r) => r.made) ? " A dashed ring reads a made field." : ""}${rows.length > drawn.length ? ` ${rows.length - drawn.length} more in the table: the rings narrow under ${SMALL} px.` : ""}` : "This take plays no field: no rings.";
  return S.RINGS;
}
const keyOf = (i) => `${yearOf(i).wy}|${Math.round($("ringfig").getBoundingClientRect().width)}|${blind()}|${S.DOC.layers?.length}|${RINGS.pad || 0}`;

// A frame at time t: rebuild on a new year, a new score or a new size; then the copies and the hand.
export function at(t) {
  if (!S.SCORE || $("ringfig").hidden) return;
  const t0 = performance.now(), bars = S.SCORE.bars, i = barAt(t);
  if (!S.RINGS || S.RINGS.score !== S.SCORE || RINGS.key !== keyOf(i)) { build(i); S.RINGS.score = S.SCORE; }
  const R = S.RINGS, b = bars[i], f = t <= b.t ? 0 : Math.min(1, (t - b.t) / (b.dur || 1));
  const a = R.ang(R.Y.at(i, f)), g = $("ringcv").getContext("2d");
  g.clearRect(0, 0, R.RS, R.RS); g.drawImage(R.dim, 0, 0);
  g.save(); g.beginPath(); g.moveTo(R.CX, R.CX); g.arc(R.CX, R.CX, R.R1 + 4 * R.dpr, -Math.PI / 2, Math.max(a, -Math.PI / 2 + 1e-4)); g.closePath(); g.clip(); g.drawImage(R.lit, 0, 0); g.restore();
  g.strokeStyle = R.ink; g.lineWidth = Math.max(1.5, 2 * R.dpr); g.beginPath(); g.moveTo(R.CX + Math.cos(a) * R.RS * 0.12, R.CX + Math.sin(a) * R.RS * 0.12); g.lineTo(R.CX + Math.cos(a) * (R.R1 + 6 * R.dpr), R.CX + Math.sin(a) * (R.R1 + 6 * R.dpr)); g.stroke();
  if (R.i !== i) { R.i = i; table(i); }
  RINGS.ms.frame = performance.now() - t0;
}

// The values table at step i: each ring's value as played, and as measured under a layer's steps.
// Values hidden empties the numbers; the names, the made marks and the chord stay.
export function table(i) {
  const R = S.RINGS; if (!R) return;
  const hide = blind(), bar = S.SCORE.bars[i], fmt = (x, u) => (x == null ? "gap" : hide ? "·" : `${fmtAxis(x)}${u && u !== "0 to 1" ? ` ${u}` : ""}`);
  $("ringnow").textContent = `${bar.label}${R.Y.wy != null ? ` · water year ${R.Y.wy}` : ""} · ${chordWordsAt(i)}`;
  const t = el("table", { className: "ringtab" });
  t.append(el("caption", { textContent: `The rings at ${bar.label}` }), el("thead", {}, el("tr", {}, ...["Ring", "Played", "Measured"].map((x) => el("th", { scope: "col", textContent: x })))));
  const tb = el("tbody");
  R.rows.forEach((r, q) => {
    const sw = el("span", { className: "sw" }); sw.style.background = r.color; sw.setAttribute("aria-hidden", "true");
    const nm = el("th", { scope: "row" }, sw, `${r.name}${r.made ? " (made)" : ""}${q >= R.drawn.length ? " (table only)" : ""}`);
    tb.append(el("tr", {}, nm, el("td", { className: "mono", textContent: r.row ? fmt(r.row[i], unitsOf(r.field)) : hide ? "·" : "gap" }), el("td", { className: "mono", textContent: r.of ? (r.src ? `${fmt(r.src[i], unitsOf(r.of))}` : hide ? "·" : "gap") : "as played" })));
  });
  t.append(tb); $("ringtab").replaceChildren(t);
}

// Keys on the chart: Left and Right a step, Shift a measure (or 10 steps), Home and End.
export function ringKeys(e, seek) {
  const n = S.SCORE.bars.length, i = barAt(nowT()), m = S.MEASURE?.steps || 10;
  const j = e.key === "ArrowRight" ? i + (e.shiftKey ? m : 1) : e.key === "ArrowLeft" ? i - (e.shiftKey ? m : 1) : e.key === "Home" ? 0 : e.key === "End" ? n - 1 : null;
  if (j == null) return;
  e.preventDefault(); e.stopPropagation();
  const k = Math.max(0, Math.min(n - 1, j)); seek(S.SCORE.bars[k].t); at(S.SCORE.bars[k].t);
  const R = S.RINGS, hide = blind();
  say(`${S.SCORE.bars[k].label}, ${chordWordsAt(k)}. ${R.rows.slice(0, 4).map((r) => `${r.name} ${hide ? "" : r.row?.[k] == null ? "gap" : fmtAxis(r.row[k])}`).join("; ")}.`);
}
export const ringStats = () => ({ rings: S.RINGS?.rows.length ?? 0, drawn: S.RINGS?.drawn.length ?? 0, wy: S.RINGS?.Y.wy ?? null, build: RINGS.ms.build, frame: RINGS.ms.frame, rows: [...document.querySelectorAll("#ringtab tbody tr")].map((tr) => [...tr.children].map((c) => c.textContent)) });
// The cost check: n frames across the take timed together (Firefox rounds each reading to a
// millisecond), and 5 rebuilds; `pad` repeats the rings to that many, for the 18-ring measure.
export function ringBench(n = 120, pad = 0) {
  RINGS.pad = pad; S.RINGS = null;
  const bars = S.SCORE.bars, ts = Array.from({ length: n }, (_, q) => { const b = bars[Math.floor((q / n) * bars.length)]; return b.t + b.dur / 2; });
  // The year changes across the take (each a rebuild), then frames timed within one year alone.
  let builds = 0; at(ts[0]); for (const t of ts) { const k0 = RINGS.key; at(t); if (RINGS.key !== k0) builds++; }
  at(ts[0]); const k1 = RINGS.key, one = ts.filter((t) => keyOf(barAt(t)) === k1), fs = Array.from({ length: n }, (_, q) => one[q % one.length]);
  let t0 = performance.now(); for (const t of fs) at(t);
  const frame = (performance.now() - t0) / n;
  t0 = performance.now(); for (let q = 0; q < 5; q++) build(barAt(ts[Math.floor((q / 5) * n)])); const rebuild = (performance.now() - t0) / 5;
  const out = { frame_mean: frame, rebuild_mean: rebuild, year_changes: builds, dpr: S.RINGS?.dpr, rings: S.RINGS?.drawn.length, px: S.RINGS?.RS };
  RINGS.pad = 0; S.RINGS = null; at(nowT()); return out;
}
