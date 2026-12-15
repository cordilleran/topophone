// The studio's controls and charts (R2 design spec S0): the Brewer's diagram pickers
// (tiles, segmented rows, chips) with roving focus, a non-modal popover, and the one line chart
// and histogram every studio chart draws with (the dataviz audit, section 6). Names no piece,
// source or variable: everything it shows is handed in.
import { MON, NS, fmtAxis, lineChart, niceTicks, seriesColors, sv, timeAxis } from "./line_chart.js";
export { MON, NS, fmtAxis, lineChart, niceTicks, seriesColors, sv, timeAxis };
// The median of sorted numbers: of an even count, the mean of the two middle values (the
// engine's rule; the page took the upper one). Null when there are none.
export const midOf = (s) => (!s.length ? null : s.length % 2 ? s[(s.length - 1) / 2] : (s[s.length / 2 - 1] + s[s.length / 2]) / 2);
// The least and greatest of numbers, by a loop: Math.min(...xs) overflows the call stack on a
// long series. [Infinity, -Infinity] when there are none.
export const extent = (xs) => { let lo = Infinity, hi = -Infinity; for (const x of xs) { if (x < lo) lo = x; if (x > hi) hi = x; } return [lo, hi]; };
// Hyphenated keys (aria-*, data-*) are attributes, the rest DOM properties.
export const el = (tag, props = {}, ...kids) => { const n = document.createElement(tag); for (const [k, v] of Object.entries(props)) { if (k.includes("-")) n.setAttribute(k, v); else n[k] = v; } n.append(...kids.filter((k) => k != null && k !== false)); return n; };


// Roving focus over a group's buttons: arrows move focus (they never pick), Home and End jump,
// Enter or Space picks (the button's own click). The studio's keys stand down inside it.
export function roving(group, vertical = false) {
  group.dataset.roving = "";
  const items = () => [...group.querySelectorAll(":scope > button, :scope > .tile, :scope [data-item]")].filter((b) => !b.disabled);
  const cur = items().find((b) => b.getAttribute("aria-pressed") === "true" || b.getAttribute("aria-checked") === "true") || items()[0];
  for (const b of items()) b.tabIndex = b === cur ? 0 : -1;
  group.addEventListener("keydown", (e) => {
    if (e.altKey || e.ctrlKey || e.metaKey) return; // Alt+arrows reorder tracks and map layers
    const xs = items(), i = xs.indexOf(document.activeElement);
    if (i < 0) return;
    const fwd = vertical ? "ArrowDown" : "ArrowRight", back = vertical ? "ArrowUp" : "ArrowLeft";
    let j = null;
    if (e.key === fwd || e.key === (vertical ? "ArrowRight" : "ArrowDown")) j = (i + 1) % xs.length;
    else if (e.key === back || e.key === (vertical ? "ArrowLeft" : "ArrowUp")) j = (i - 1 + xs.length) % xs.length;
    else if (e.key === "Home") j = 0;
    else if (e.key === "End") j = xs.length - 1;
    if (j == null) return;
    e.preventDefault(); e.stopPropagation();
    xs[i].tabIndex = -1; xs[j].tabIndex = 0; xs[j].focus();
  });
  return group;
}

// A row of choices. kind: "seg" (joined text buttons), "chips" (pills, with an optional dot
// colour), "tiles" (a picture and a caption). items: [{value, label, hint, svg, color, disabled}].
export function picker(label, items, current, onPick, { kind = "seg", key = null, radio = true } = {}) {
  const g = el("div", { className: `pick-${kind}`, role: radio ? "radiogroup" : "group" });
  g.setAttribute("aria-label", label);
  items.forEach((it, k) => {
    const on = it.value === current || (Array.isArray(current) && current.includes(it.value));
    const b = el("button", { type: "button", className: kind === "tiles" ? "tile" : "", title: it.hint || "", disabled: !!it.disabled });
    if (radio) { b.setAttribute("role", "radio"); b.setAttribute("aria-checked", String(on)); } else b.setAttribute("aria-pressed", String(on));
    b.setAttribute("aria-label", `${it.aria || it.label}${items.length > 1 ? `, ${k + 1} of ${items.length}` : ""}`);
    if (it.hint) b.setAttribute("aria-description", it.hint);
    if (it.svg) b.append(it.svg);
    if (it.color) { const d = el("span", { className: "dot" }); d.style.background = it.color; d.setAttribute("aria-hidden", "true"); b.append(d); }
    b.append(el("span", { className: "cap", textContent: it.label }));
    if (key) b.dataset.key = `${key}:${it.value}`;
    b.addEventListener("click", () => { if (!on || !radio) onPick(it.value); });
    g.append(b);
  });
  return roving(g);
}

// A small picture for a tile: polyline points in a 40 x 20 box.
export function glyph(points, { fill = false } = {}) {
  const s = sv("svg", { viewBox: "0 0 40 20", width: "40", height: "20", "aria-hidden": "true", class: "glyph" });
  s.append(sv(fill ? "polygon" : "polyline", { points, fill: fill ? "currentColor" : "none", "fill-opacity": fill ? "0.25" : "0", stroke: "currentColor", "stroke-width": "1.6", "stroke-linejoin": "round" }));
  return s;
}

// A non-modal popover anchored under a control: Esc or a click outside closes it and returns
// focus to the anchor. Only one is open at a time.
let OPEN = null;
export function popover(anchor, title, body, { onClose } = {}) {
  closePopover();
  const box = el("div", { className: "popover", role: "dialog" });
  box.setAttribute("aria-label", title);
  const close = el("button", { type: "button", className: "pclose", textContent: "Close" });
  close.addEventListener("click", () => closePopover(true));
  box.append(el("div", { className: "phead" }, el("h3", { textContent: title }), close), body);
  document.body.append(box);
  const r = anchor.getBoundingClientRect(), w = Math.min(420, window.innerWidth - 16);
  box.style.width = `${w}px`;
  box.style.left = `${Math.max(8, Math.min(window.innerWidth - w - 8, r.left))}px`;
  const below = r.bottom + 6, h = box.offsetHeight;
  box.style.top = `${below + h < window.innerHeight - 36 ? below : Math.max(8, r.top - h - 6)}px`;
  const onKey = (e) => { if (e.key === "Escape") { e.stopPropagation(); closePopover(true); } };
  const onDown = (e) => { if (!box.contains(e.target) && e.target !== anchor) closePopover(false); };
  box.addEventListener("keydown", onKey);
  setTimeout(() => document.addEventListener("pointerdown", onDown), 0);
  OPEN = { box, anchor, onDown, onClose };
  (box.querySelector("[autofocus], button:not(.pclose), input, select, [tabindex='0']") || close).focus();
  return box;
}
export function closePopover(refocus) {
  if (!OPEN) return;
  const { box, anchor, onDown, onClose } = OPEN; OPEN = null;
  document.removeEventListener("pointerdown", onDown); box.remove(); onClose?.();
  if (refocus && anchor.isConnected) anchor.focus();
}
export const popoverOpen = () => !!OPEN;

// ---- Charts -----------------------------------------------------------------------------
// A histogram: bars from zero with a 2 px gap, a count axis, the value axis's ends and units, a
// median rule, and a per-bar tooltip. bins: a number, or explicit edges [e0, e1, ...].
export function histChart(svg, { values, units = "", bins = 12, W = 300, H = 180, mark = null, blind = false, median = true, edgeLabels = null, color = null }) {
  svg.replaceChildren(); svg.classList.add("chart"); svg.setAttribute("viewBox", `0 0 ${W} ${H}`);
  if (!values.length) return [];
  const xs = values.slice().sort((a, b) => a - b), lo = xs[0], hi = xs[xs.length - 1] > lo ? xs[xs.length - 1] : lo + 1;
  const edges = Array.isArray(bins) ? bins : Array.from({ length: bins + 1 }, (_, i) => lo + ((hi - lo) * i) / bins), n = edges.length - 1, c = new Array(n).fill(0);
  for (const x of xs) { let i = edges.findIndex((e, j) => j < n && x >= e && (x < edges[j + 1] || j === n - 1)); if (i < 0) i = x < edges[0] ? 0 : n - 1; c[i]++; }
  const top = Math.max(1, ...c), L = 40, R = 6, Tp = 20, B = 30, bw = (W - L - R) / n, yt = niceTicks(0, top, 3);
  const Y = (k) => Tp + (1 - k / yt[yt.length - 1]) * (H - Tp - B), XV = (v) => L + ((v - edges[0]) / (edges[n] - edges[0] || 1)) * (W - L - R);
  for (const k of yt) { svg.append(sv("line", { x1: L, x2: W - R, y1: Y(k), y2: Y(k), class: "grid" })); if (blind) continue; const t = sv("text", { x: L - 5, y: Y(k) + 4, "text-anchor": "end" }); t.textContent = String(k); svg.append(t); }
  const col = color || seriesColors()[0];
  c.forEach((k, i) => { const r = sv("rect", { x: (L + i * bw + 1).toFixed(1), y: Y(k).toFixed(1), width: Math.max(1, bw - 2).toFixed(1), height: (Y(0) - Y(k)).toFixed(1), rx: "2", fill: col, class: i === mark ? "marked" : "" }); const tt = sv("title"); tt.textContent = blind ? `bin ${i + 1}: ${k} steps` : `${fmtAxis(edges[i])} to ${fmtAxis(edges[i + 1])}: ${k} steps`; r.append(tt); svg.append(r); });
  if (edgeLabels) edgeLabels.forEach((lb, i) => { if (!lb || (n > 8 && i % 2)) return; const t = sv("text", { x: L + (i + 0.5) * bw, y: H - B + 15, "text-anchor": "middle" }); t.textContent = lb; svg.append(t); });
  else if (!blind) for (const [x, v, a] of [[L, edges[0], "start"], [W - R, edges[n], "end"]]) { const t = sv("text", { x, y: H - B + 15, "text-anchor": a }); t.textContent = fmtAxis(v); svg.append(t); }
  const med = midOf(xs);
  if (!blind && median) svg.append(sv("line", { x1: XV(med), x2: XV(med), y1: Tp, y2: H - B, class: "median" }));
  const ut = sv("text", { x: L, y: 12, class: "title" }); ut.textContent = `steps by ${units || "value"}`; svg.append(ut);
  return c;
}

// A step grid: role grid, one tab stop, a button per cell whose name is its
// place ("<row>, cell 5") and whose state is aria-pressed plus a described-by text, so focus can
// be restored by name after a redraw. The grid writes nothing itself: each key or click calls
// back with the row's new steps string (one edit, one Undo). `rows`: [{id, label, steps, mute}],
// steps a string of "." rest, "x" hit, "X" accent. `focus`: [rowId, cell] to give the tab stop.
export function stepGrid({ rows, length, beat = 4, label = "Pattern", focus = null, color = null, onSteps, onMute, onName, onEsc, onWhere, onFocusRow, onFocusCell }) {
  const g = el("div", { className: "stepgrid", role: "grid" });
  g.setAttribute("aria-label", `${label}: ${rows.length} rows, ${length} cells`);
  g.setAttribute("aria-rowcount", String(rows.length + 1)); g.setAttribute("aria-colcount", String(length + 1));
  g.dataset.roving = "";
  if (color) g.style.setProperty("--sg-hit", color);
  const hr = el("div", { role: "row", className: "sg-head" }); hr.setAttribute("aria-rowindex", "1");
  const corner = el("span", { role: "columnheader", className: "sg-name", textContent: "" }); corner.setAttribute("aria-colindex", "1"); corner.setAttribute("aria-label", "Drum"); hr.append(corner);
  for (let j = 0; j < length; j++) {
    const h = el("span", { role: "columnheader", className: `sg-col${j % beat === 0 ? " beat" : ""}`, textContent: j % beat === 0 ? String(j / beat + 1) : "" });
    h.setAttribute("aria-colindex", String(j + 2)); h.setAttribute("aria-label", `Cell ${j + 1}, beat ${Math.floor(j / beat) + 1}`); hr.append(h);
  }
  g.append(hr);
  // The focus cell clamps into the pattern, so a shorter pattern keeps one tab stop.
  const [fr, fc0] = focus && rows.some((r) => r.id === focus[0]) ? focus : [rows[0]?.id, 0];
  const fc = fc0 === -1 ? -1 : Math.max(0, Math.min(length - 1, Number(fc0) || 0));
  const word = (c, j) => `beat ${Math.floor(j / beat) + 1}${c === "X" ? ", accented" : c === "x" ? "" : ", rest"}`;
  rows.forEach((r, ri) => {
    const row = el("div", { role: "row", className: `sg-row${r.mute ? " muted" : ""}` }); row.setAttribute("aria-rowindex", String(ri + 2));
    const rh = el("div", { role: "rowheader", className: "sg-name" }); rh.setAttribute("aria-colindex", "1");
    const nb = el("button", { type: "button", id: `dg-${r.id}-h`, tabIndex: r.id === fr && fc === -1 ? 0 : -1, textContent: r.label });
    nb.setAttribute("aria-label", `${r.label}${r.mute ? ", muted" : ""}: hear it`);
    nb.addEventListener("click", () => onName?.(r.id));
    rh.append(nb); row.append(rh);
    for (let j = 0; j < length; j++) {
      const c = r.steps[j] || ".", cell = el("div", { role: "gridcell", className: `sg-cell${j % beat === 0 ? " beat" : ""}` });
      cell.setAttribute("aria-colindex", String(j + 2));
      const b = el("button", { type: "button", id: `dg-${r.id}-${j}`, className: c === "X" ? "on acc" : c === "x" ? "on" : "", tabIndex: r.id === fr && j === fc ? 0 : -1 });
      b.setAttribute("aria-label", `${r.label}, cell ${j + 1}`); b.setAttribute("aria-pressed", String(c !== "."));
      const d = el("span", { id: `dg-${r.id}-${j}-d`, className: "sr", textContent: word(c, j) }); b.setAttribute("aria-describedby", d.id);
      b.addEventListener("click", (e) => onSteps?.(r.id, set(r.steps, j, e.shiftKey ? (c === "X" ? "x" : "X") : c === "." ? "x" : "."), `${r.label}, cell ${j + 1}, ${e.shiftKey ? (c === "X" ? "accent off" : "accent") : c === "." ? "on" : "off"}`, j));
      cell.append(b, d); row.append(cell);
    }
    g.append(row);
  });
  const set = (s, j, ch) => s.slice(0, j) + ch + s.slice(j + 1);
  const at = (n) => { const m = /^dg-(.+)-(h|\d+)$/.exec(n?.id || ""); return m ? [rows.findIndex((r) => r.id === m[1]), m[2] === "h" ? -1 : Number(m[2])] : null; };
  const go = (ri, j) => {
    ri = Math.max(0, Math.min(rows.length - 1, ri)); j = Math.max(-1, Math.min(length - 1, j));
    const n = document.getElementById(`dg-${rows[ri].id}-${j < 0 ? "h" : j}`); if (!n) return;
    for (const x of g.querySelectorAll("button[tabindex='0']")) x.tabIndex = -1;
    n.tabIndex = 0; n.focus(); n.scrollIntoView?.({ block: "nearest", inline: "nearest" });
    onFocusRow?.(rows[ri].id);
  };
  // Any focus (keys, a click, a restore) moves the one tab stop and reports the cell.
  g.addEventListener("focusin", (e) => {
    const p = at(e.target); if (!p || p[0] < 0) return;
    for (const x of g.querySelectorAll("button[tabindex='0']")) if (x !== e.target) x.tabIndex = -1;
    e.target.tabIndex = 0; onFocusCell?.(rows[p[0]].id, p[1]); onFocusRow?.(rows[p[0]].id);
  });
  g.addEventListener("keydown", (e) => {
    const p = at(document.activeElement); if (!p) return;
    const [ri, j] = p, r = rows[ri], c = j >= 0 ? r.steps[j] || "." : null, k = e.key;
    if (e.altKey || e.metaKey || (e.ctrlKey && k !== "Home" && k !== "End")) return; // the browser's and the page's own
    const own = () => { e.preventDefault(); e.stopPropagation(); };
    if ((k === "ArrowLeft" || k === "ArrowRight") && e.shiftKey && j >= 0) { own(); const s = k === "ArrowRight" ? r.steps.slice(-1) + r.steps.slice(0, -1) : r.steps.slice(1) + r.steps[0]; onSteps?.(r.id, s, `${r.label} turned ${k === "ArrowRight" ? "right" : "left"}`); return; }
    if (k === "ArrowLeft") { own(); go(ri, j - 1); } else if (k === "ArrowRight") { own(); go(ri, j + 1); }
    else if (k === "ArrowUp") { own(); go(ri - 1, j); } else if (k === "ArrowDown") { own(); go(ri + 1, j); }
    else if (k === "Home") { own(); go(e.ctrlKey ? 0 : ri, 0); } else if (k === "End") { own(); go(e.ctrlKey ? rows.length - 1 : ri, length - 1); }
    else if (k === "PageUp") { own(); go(ri, Math.max(0, j - beat)); } else if (k === "PageDown") { own(); go(ri, Math.min(length - 1, j + beat)); }
    else if ((k === "Enter" || k === " ") && j >= 0) { own(); onSteps?.(r.id, set(r.steps, j, c === "." ? "x" : "."), `${r.label}, cell ${j + 1}, ${c === "." ? "on" : "off"}`, j); }
    else if ((k === "a" || k === "A") && j >= 0) { own(); onSteps?.(r.id, set(r.steps, j, c === "X" ? "x" : "X"), `${r.label}, cell ${j + 1}, ${c === "X" ? "accent off" : "accent"}`, j); }
    else if ((k === "Delete" || k === "Backspace") && j >= 0) { own(); if (c !== ".") onSteps?.(r.id, set(r.steps, j, "."), `${r.label}, cell ${j + 1}, off`, j); }
    else if (k === "m" || k === "M") { own(); onMute?.(r.id); }
    else if (k === "w" || k === "W") { own(); onWhere?.(); }
    else if (k === "Escape") { own(); onEsc?.(); }
    else if (/^[a-zA-Z]$/.test(k) && k.toLowerCase() !== "p") { own(); } // the grid's letters stay in the grid; P plays, digits switch panes
  });
  return g;
}
