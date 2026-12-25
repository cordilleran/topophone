// The studio: the Transform section (level bars and the transfer curve). Split from studio.js.
import { el, extent, fmtAxis, niceTicks, picker, roving, sv } from "./studio_ui.js";
import { $, barAt, COLORS, layerById, layerColor, medianRow, noteName, nowT, S, slotOf, stepWords, trackColor, view } from "./studio_state.js";
import { edit } from "./studio_edits.js";
import { DOCK, restoreFocus } from "./studio_render.js";
import { audition, CHANNELS, NOISE_CHANNELS } from "./studio_sound.js";
import { unitsOf } from "./studio_tracks.js";
// ---- Transform: level bars and the transfer curve ------------------------------
// The engine's binding (sg-score take::bind): the value's place in the domain, flipped, bent by
// the curve, snapped to the levels, then the range.
export function bindPlace(b, x) {
  let u = Math.max(0, Math.min(1, (x - b.domain[0]) / (b.domain[1] - b.domain[0] || 1)));
  if (b.flip) u = 1 - u;
  if (b.curve > 0) u = u ** b.curve;
  return u;
}
export function bindOut(b, x) { let u = bindPlace(b, x); if (b.levels >= 2) u = Math.round(u * (b.levels - 1)) / (b.levels - 1); const v = b.range[0] + (b.range[1] - b.range[0]) * u; return b.round ? Math.round(v) : v; }
export const LB = { chan: null, sel: null };
export function renderLevelBars() {
  const box = $("levelbars"), l = layerById(S.selLayer);
  const tr = l && (S.DOC.tracks.find((t) => t.id === S.selTrack && t.layer === l.id) || S.DOC.tracks.find((t) => t.layer === l.id));
  if (!l || !tr) { box.replaceChildren(); return; }
  const em = tr.emitter, who = tr.name || tr.id, fNoise = em.type === "kernel" && em.kernel === "field_noise";
  const allCh = fNoise ? NOISE_CHANNELS : CHANNELS;
  const readCh = (k) => (fNoise ? em.params?.[k] : em[k]);
  const chans = allCh.filter((c) => readCh(c.key)?.bind?.field === l.id);
  if (!chans.length) { box.replaceChildren(el("p", { className: "mute small", textContent: `${who} reads ${l.name || l.id} through no channel yet: bind one in Sound.` })); return; }
  if (!chans.some((c) => c.key === LB.chan)) LB.chan = chans[0].key;
  const c = chans.find((x) => x.key === LB.chan), b = readCh(c.key).bind, lc = c.name.toLowerCase();
  const h = S.DOC.harmony, nsc = h.scale.length, degMidi = (d) => h.root_midi + h.scale[((d % nsc) + nsc) % nsc] + 12 * Math.floor(d / nsc);
  const outW = (x) => (c.key === "degree" ? noteName(degMidi(Math.round(x))) : c.key === "bright" ? `${Math.round(c.noise ? 250 * 24 ** Math.max(0, Math.min(1, x)) : 300 * 16 ** x)} Hz` : c.key === "pan" ? (Math.abs(x) < 0.025 ? "centre" : `${Math.round(Math.abs(x) * 100)} ${x < 0 ? "L" : "R"}`) : fmtAxis(x));
  let vals = [], src = null;
  try { vals = view(l.id).rows.flatMap((r) => r.values).filter((x) => x != null); src = view(l.of); } catch (_) { /* no view */ }
  const L = b.levels >= 2 ? b.levels : 8, smooth = !(b.levels >= 2), counts = new Array(L).fill(0);
  for (const x of vals) counts[Math.min(L - 1, Math.round(bindPlace(b, x) * (L - 1)))]++;
  // The value range a level holds, in the layer's units: places (k - 0.5) to (k + 0.5) of L - 1.
  const edge = (u) => { const w = b.curve > 0 ? Math.max(0, Math.min(1, u)) ** (1 / b.curve) : u, q = b.flip ? 1 - w : w; return b.domain[0] + (b.domain[1] - b.domain[0]) * Math.max(0, Math.min(1, q)); };
  const span = (k) => { const a = edge((k - 0.5) / (L - 1)), z = edge((k + 0.5) / (L - 1)); return [Math.min(a, z), Math.max(a, z)]; };
  const out = (k) => b.range[0] + ((b.range[1] - b.range[0]) * k) / (L - 1);
  // Falling direction: lower levels are higher values, so "rest below level k" keeps values at or
  // under the bar's top edge.
  const restOp = b.flip ? "<=" : ">=", isRest = (q) => { const [qa, qz] = span(q); return restAt != null && (b.flip ? qa >= restAt - 1e-12 : qz <= restAt + 1e-12); };
  const restAt = tr.when && tr.when.field === l.id && tr.when.op === restOp ? tr.when.value : null;
  const units = unitsOf(l.id), wide = DOCK.wide, top = Math.max(1, ...counts), bh = wide ? 120 : 48;
  const kids = [el("h3", { className: "sec", textContent: "Levels heard" })];
  kids.push(picker(`${who} levels shown for`, allCh.filter((x) => fNoise || ((em.type === "hold" ? x.held : x.notes) && (x.key !== "degree" || "degree" in em))).filter((x, i, a) => a.findIndex((y) => y.name === x.name) === i)
    .map((x) => ({ value: x.key, label: x.name, disabled: !chans.some((q) => q.key === x.key), hint: chans.some((q) => q.key === x.key) ? `The ${x.name.toLowerCase()} channel's levels` : `${x.name} does not follow this layer` })), c.key, (k) => { LB.chan = k; LB.sel = null; renderLevelBars(); }, { kind: "seg" }));
  const row = el("div", { className: "lbars", role: "group" }); row.setAttribute("aria-label", `${who} ${lc} levels: bars are how many steps fall in each; Enter hears one, R rests below it`);
  row.style.height = `${bh + 34}px`;
  const nowV = (() => { try { const i = barAt(nowT()); const m = medianRow(view(l.id))[i]; return m == null ? null : Math.min(L - 1, Math.round(bindPlace(b, m) * (L - 1))); } catch (_) { return null; } })();
  for (let k = 0; k < L; k++) {
    const [a, z] = span(k), rest = isRest(k), sel = LB.sel === k;
    const bt = el("button", { type: "button", className: `lbar${rest ? " rest" : ""}${sel ? " sel" : ""}${nowV === k ? " now" : ""}` });
    bt.dataset.item = "";
    const fill = el("span", { className: "fill" }); fill.style.height = `${Math.max(2, (counts[k] / top) * bh)}px`; fill.style.background = trackColor(tr, 0);
    bt.append(fill, el("span", { className: "olab", textContent: smooth ? "" : outW(out(k)) }));
    if (wide) bt.append(el("span", { className: "vlab", textContent: `${fmtAxis(a)}–${fmtAxis(z)}` }));
    bt.setAttribute("aria-label", `Level ${k + 1} of ${L}${smooth ? "" : `, ${outW(out(k))}`}, ${fmtAxis(a)} to ${fmtAxis(z)}${units ? ` ${units}` : ""}, ${counts[k]} values${rest ? ", resting" : ""}`);
    bt.title = "Enter hears this level; R rests the track below it";
    bt.addEventListener("click", () => { LB.sel = k; audition(tr, c, smooth ? b.range[0] + (b.range[1] - b.range[0]) * (k / (L - 1)) : out(k), degMidi); renderLevelBars(); S.focusKey = bt.getAttribute("aria-label"); restoreFocus(true); });
    bt.addEventListener("keydown", (e) => {
      if (e.key !== "r" && e.key !== "R") return;
      e.preventDefault(); e.stopPropagation();
      const lowest = counts.findIndex((n, q) => !isRest(q) && n >= 0);
      const path = `/tracks/@${tr.id}/when`;
      if (restAt != null && k === lowest) edit([{ op: "replace", path, value: null }], `${who} sounds at every level again`);
      else edit([{ op: tr.when != null || "when" in tr ? "replace" : "add", path, value: { field: l.id, op: restOp, value: b.flip ? z : a } }], `${who} rests below level ${k + 1}`);
    });
    row.append(bt);
  }
  kids.push(roving(row), el("p", { className: "mute small xo", textContent: `${smooth ? "Smooth: shown in 8 bins" : `${L} levels`} · bar height is the number of steps · ${restAt != null ? "hatched levels rest" : "R on a bar rests the levels below it"}` }));
  // The transfer curve: the source field in its units (x) against the channel's output (y), from
  // the data, the selected voice's pairs sorted by source; a faint histogram of the source.
  if (src) kids.push(transferCurve(l, c, b, src, outW, units));
  box.replaceChildren(...kids);
}
function transferCurve(l, c, b, src, outW) {
  const W = DOCK.wide ? 560 : 290, H = DOCK.wide ? 200 : 130, svg = sv("svg", { viewBox: `0 0 ${W} ${H}`, class: "chart tcurve", role: "img" });
  let lay; try { lay = view(l.id); } catch (_) { return svg; }
  // One line per voice (each voice may have its own fit), up to four; past four, the first.
  const per = lay.rows.slice(0, lay.rows.length > 4 ? 1 : 4).map((r, v) => r.values.map((y, k) => [src.rows[v]?.values[k], y]).filter(([x, y]) => x != null && y != null).map(([x, y]) => [x, bindOut(b, y)]).sort((p, q) => p[0] - q[0]));
  const pairs = per.flat().sort((p, q) => p[0] - q[0]);
  if (pairs.length < 2) return svg;
  const xs = pairs.map((p) => p[0]), x0 = xs[0], x1 = xs[xs.length - 1] > x0 ? xs[xs.length - 1] : x0 + 1;
  const ys = pairs.map((p) => p[1]), [ylo, yhi] = extent([...b.range, ...extent(ys)]), yt = niceTicks(ylo, yhi, 3), y0 = yt[0], y1 = yt[yt.length - 1];
  const L = 52, R = 8, T = 18, B = 30, X = (x) => L + ((x - x0) / (x1 - x0)) * (W - L - R), Y = (y) => T + (1 - (y - y0) / (y1 - y0 || 1)) * (H - T - B);
  const bins = 24, hc = new Array(bins).fill(0); for (const x of xs) hc[Math.min(bins - 1, Math.floor(((x - x0) / (x1 - x0)) * bins))]++;
  const ht = extent(hc)[1];
  hc.forEach((n, i) => svg.append(sv("rect", { x: X(x0 + ((x1 - x0) * i) / bins), y: H - B - (n / ht) * (H - T - B) * 0.5, width: Math.max(1, (W - L - R) / bins - 1), height: (n / ht) * (H - T - B) * 0.5, class: "hbg" })));
  for (const y of yt) { svg.append(sv("line", { x1: L, x2: W - R, y1: Y(y), y2: Y(y), class: "grid" })); const t = sv("text", { x: L - 4, y: Y(y) + 4, "text-anchor": "end" }); t.textContent = outW(y); svg.append(t); }
  for (const [x, a] of [[x0, "start"], [x1, "end"]]) { const t = sv("text", { x: X(x), y: H - B + 14, "text-anchor": a }); t.textContent = fmtAxis(x); svg.append(t); }
  const su = unitsOf(l.of), xt = sv("text", { x: (L + W - R) / 2, y: H - 4, "text-anchor": "middle", class: "title" }); xt.textContent = `${l.of}${su ? ` (${su})` : ""}`; svg.append(xt);
  const yl = sv("text", { x: L, y: 11, class: "title" }); yl.textContent = `${c.name} heard`; svg.append(yl);
  per.forEach((ps, v) => {
    let d = ""; const step = Math.max(1, Math.floor(ps.length / 400));
    for (let i = 0; i < ps.length; i += step) d += `${i ? "L" : "M"}${X(ps[i][0]).toFixed(1)} ${Y(ps[i][1]).toFixed(1)}`;
    svg.append(sv("path", { d, fill: "none", stroke: v ? COLORS[(slotOf(l) + v) % COLORS.length] : layerColor(l), "stroke-width": "1.75", opacity: v ? "0.8" : "1", "vector-effect": "non-scaling-stroke" }));
  });
  svg.setAttribute("aria-label", `${stepWords(l)} transform, ${c.name.toLowerCase()} from ${outW(b.range[0])} to ${outW(b.range[1])} over ${fmtAxis(x0)} to ${fmtAxis(x1)}${su ? ` ${su}` : ""}${b.levels >= 2 ? `, ${b.levels} levels` : ", smooth"}`);
  return svg;
}
