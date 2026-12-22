// The one line chart and its axes: the studio draws with it, and every roll carries it.
// It imports and loads nothing, and names no piece, source or variable.
export const NS = "http://www.w3.org/2000/svg";
export const sv = (tag, attrs = {}) => { const n = document.createElementNS(NS, tag); for (const [k, v] of Object.entries(attrs)) n.setAttribute(k, v); return n; };
export const MON = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
// The series palette (passes the dataviz validator on the studio ground, worst
// adjacent CVD delta E 10.8). Read from the CSS tokens so one place holds it.
export function seriesColors() {
  const cs = getComputedStyle(document.documentElement);
  const xs = [1, 2, 3, 4, 5, 6].map((k) => cs.getPropertyValue(`--s${k}`).trim()).filter(Boolean);
  return xs.length === 6 ? xs : ["#4f9fd9", "#d8853c", "#a97fe0", "#2fae8e", "#b89a2e", "#e0709c"];
}
export const fmtAxis = (x) => (Math.abs(x) >= 100 ? x.toFixed(0) : Math.abs(x) >= 10 ? x.toFixed(1).replace(/\.0$/, "") : String(Math.round(x * 100) / 100));
// Round tick values (1, 2, 2.5 or 5 times a power of ten) covering lo to hi.
export function niceTicks(lo, hi, n) {
  if (!(hi > lo)) { lo -= 1; hi += 1; }
  const raw = (hi - lo) / n, p = 10 ** Math.floor(Math.log10(raw)), step = [1, 2, 2.5, 5, 10].map((f) => f * p).find((s) => s >= raw);
  const out = []; for (let x = Math.floor(lo / step) * step; x <= hi + step * 0.5; x += step) out.push(Math.round(x / step) * step);
  if (out[out.length - 1] < hi) out.push(out[out.length - 1] + step);
  return out;
}
// The house time axis: ISO day labels tick at each month with the year on a second line
// at the first tick and each January; times of day tick by day; a long daily record (over 800 steps) ticks by year; year
// labels tick at round years. Draws into svg between x positions given by X(k).
export function timeAxis(svg, labels, X, y0) {
  const m = labels.length, iso = /^\d{4}-\d{2}-\d{2}$/.test(labels[0] || "");
  // A label that would print on the one before, or past the edge, is left out; its tick stays.
  const edge = svg.viewBox?.baseVal?.width || Infinity;
  let end = -Infinity, end2 = -Infinity;
  const tick = (k, a, b) => {
    const x = X(k), wa = 7.8 * a.length, wb = b ? 7.8 * b.length : 0;
    svg.append(sv("line", { x1: x, x2: x, y1: y0, y2: y0 + 4, class: "grid" }));
    if (x < end + 4 || (b && x < end2 + 4) || x + 2 + Math.max(wa, wb) > edge) return false;
    end = x + 2 + wa; if (b) end2 = x + 2 + wb;
    const t1 = sv("text", { x: x + 2, y: y0 + 15 }); t1.textContent = a; svg.append(t1);
    if (b) { const t2 = sv("text", { x: x + 2, y: y0 + 28 }); t2.textContent = b; svg.append(t2); }
    return true;
  };
  if (iso && m <= 800) {
    let lastYear = null;
    for (let k = 0; k < m; k++) {
      const d = labels[k]; if (d.slice(8) !== "01" && k !== 0) continue;
      const y = d.slice(0, 4); if (tick(k, MON[Number(d.slice(5, 7)) - 1], y !== lastYear ? y : null)) lastYear = y;
    }
  } else if (iso) {
    for (let k = 0; k < m; k++) if (labels[k].slice(5) === "01-01") tick(k, labels[k].slice(0, 4));
  } else if (/^\d{4}-\d{2}-\d{2}T/.test(labels[0] || "")) {
    // Times of day: a tick at the first step of each day, its month under the first and each new one.
    let month = null;
    for (let k = 0; k < m; k++) {
      if (k && labels[k].slice(0, 10) === labels[k - 1].slice(0, 10)) continue;
      const mo = labels[k].slice(0, 7);
      if (tick(k, String(Number(labels[k].slice(8, 10))), mo !== month ? `${MON[Number(mo.slice(5)) - 1]} ${mo.slice(0, 4)}` : null)) month = mo;
    }
  } else {
    const every = Math.max(1, Math.ceil(m / 12)), nice = [1, 2, 5, 10, 20, 25, 50].find((q) => q >= every) || every;
    for (let k = 0; k < m; k++) { const n = Number(labels[k]); if (Number.isFinite(n) ? n % nice === 0 : k % nice === 0) tick(k, labels[k]); }
  }
}
// A line chart: a titled value axis with round ticks and units, the house time axis, a colour
// per series in a fixed order, gaps as breaks, an optional shaded span and playhead, and a
// crosshair readout on hover and on keyboard focus (Left and Right step).
export function lineChart(svg, { labels, rows, units = "", W = 900, H = 180, now = null, span = null, colors = seriesColors(), log = false, marks = "line", blind = false, band = null, gaps = true, legend = null, onStep = null, tipMore = null }) {
  svg.replaceChildren(); svg.classList.add("chart"); svg.setAttribute("viewBox", `0 0 ${W} ${H}`);
  const fin = rows.flatMap((r) => r.values).filter((x) => x != null && (!log || x > 0));
  if (!fin.length) return null;
  const f = log ? Math.log10 : (x) => x, inv = log ? (y) => 10 ** y : (y) => y;
  let lo = Infinity, hi = -Infinity; for (const x of fin) { const y = f(x); if (y < lo) lo = y; if (y > hi) hi = y; }
  // Log ticks: every decade, and 2 and 5 within a decade when the span is short, so the axis has
  // three or more round ticks (Math.ceil(hi) of 0 read as false).
  const yt = log ? (() => { const a = Math.floor(lo), b = Math.ceil(hi); const o = []; for (let e = a; e <= Math.max(b, a + 1); e++) { o.push(e); if (b - a < 2 && e < Math.max(b, a + 1)) o.push(e + Math.log10(2), e + Math.log10(5)); } return o; })() : niceTicks(lo, hi, 4);
  lo = Math.min(lo, yt[0]); hi = Math.max(hi, yt[yt.length - 1]);
  const endLabels = rows.length > 1 && rows.length <= 4 && rows.some((r) => r.name);
  const m = labels.length, L = 56, R = endLabels ? 116 : 10, Tp = 20, B = 34;
  const X = (k) => L + (k / Math.max(1, m - 1)) * (W - L - R), Y = (x) => Tp + (1 - (f(x) - lo) / (hi - lo || 1)) * (H - Tp - B);
  if (span) svg.append(sv("rect", { x: X(span[0]), y: Tp, width: Math.max(1, X(span[1]) - X(span[0])), height: H - Tp - B, class: "span" }));
  // Steps where no series has a value hatch the ground (rule 7: missing never looks like zero),
  // with a 45° pattern of the chart's own (the CSS named a pattern that was never drawn).
  const hid = `gh-${svg.id || "chart"}`;
  if (gaps) { const d = sv("defs"), pt = sv("pattern", { id: hid, width: 6, height: 6, patternUnits: "userSpaceOnUse", patternTransform: "rotate(45)" }); pt.append(sv("rect", { width: 6, height: 6, fill: "rgba(44, 71, 92, 0.18)" }), sv("line", { x1: 0, y1: 0, x2: 0, y2: 6, stroke: "rgba(140, 170, 190, 0.45)", "stroke-width": 2 })); d.append(pt); svg.append(d); }
  if (gaps) {
    let k = 0;
    while (k < m) {
      if (rows.every((r) => r.values[k] == null)) { const a = k; while (k < m && rows.every((r) => r.values[k] == null)) k++; svg.append(sv("rect", { x: X(Math.max(0, a - 0.5)), y: Tp, width: Math.max(2, X(Math.min(m - 1, k - 0.5)) - X(Math.max(0, a - 0.5))), height: H - Tp - B, class: "gap", fill: `url(#${hid})` })); }
      else k++;
    }
  }
  // A band from the lowest to the highest series at each step (many voices: rule 5).
  if (band) {
    let d = "", pen = false; const up = [], dn = [];
    band.lo.forEach((x, k) => { const z = band.hi[k]; if (x == null || z == null || (log && x <= 0)) { if (up.length) { d += `M${up.join("L")}L${dn.reverse().join("L")}Z`; up.length = 0; dn.length = 0; } return; } up.push(`${X(k).toFixed(1)} ${Y(z).toFixed(1)}`); dn.push(`${X(k).toFixed(1)} ${Y(x).toFixed(1)}`); });
    if (up.length) d += `M${up.join("L")}L${dn.reverse().join("L")}Z`;
    void pen; svg.append(sv("path", { d, class: "band", fill: band.color || colors[0] }));
  }
  for (const val of yt) { const v = inv(val), y = Y(v); svg.append(sv("line", { x1: L, x2: W - R, y1: y, y2: y, class: "grid" })); if (!blind) { const tx = sv("text", { x: L - 6, y: y + 4, "text-anchor": "end" }); tx.textContent = fmtAxis(v); svg.append(tx); } }
  const ut = sv("text", { x: L, y: 12, class: "title" }); ut.textContent = `${units || "value"}${log ? ", log scale" : ""}`; svg.append(ut);
  timeAxis(svg, labels, X, H - B);
  rows.forEach((r, i) => {
    let d = "", pen = false;
    const pts = [];
    r.values.forEach((x, k) => { if (x == null || (log && x <= 0)) { pen = false; return; } d += `${pen ? "L" : "M"}${X(k).toFixed(1)} ${Y(x).toFixed(1)}`; pen = true; pts.push([X(k), Y(x)]); });
    const color = r.color || colors[i % colors.length];
    if (marks !== "points") svg.append(sv("path", { d, fill: "none", stroke: color, "stroke-width": r.heavy ? "2" : "1.5", opacity: rows.length > 4 && !r.heavy ? "0.7" : "1", "vector-effect": "non-scaling-stroke", ...(r.dash ? { "stroke-dasharray": "4 3" } : {}) }));
    if (marks !== "line" && pts.length < 2000) for (const [x, y] of pts) svg.append(sv("circle", { cx: x.toFixed(1), cy: y.toFixed(1), r: "1.8", fill: color }));
  });
  // Labels at the line's end for up to four series (dataviz rule 5).
  // Labels nudge apart to 12 px so two lines ending close never print on each other.
  if (endLabels) {
    // Names that share their first words are told apart by the rest (rule 5).
    const words = rows.map((r) => (r.name || "").split(" "));
    let pre = 0; while (words.every((w) => w.length > pre + 1 && w[pre] === words[0][pre])) pre++;
    const short = (r, i) => { const n = words[i].slice(pre).join(" ") || r.name; return n.length > 14 ? `${n.slice(0, 13)}…` : n; };
    const labs = rows.map((r, i) => { const k = r.values.findLastIndex((x) => x != null); return k < 0 || !r.name ? null : { name: short(r, i), x: X(k), y: Y(r.values[k]) - 4, color: r.color || colors[i % colors.length] }; }).filter(Boolean).sort((a, b) => a.y - b.y);
    const top = Tp + 10, bot = H - B - 2;
    for (const lb of labs) lb.y = Math.max(top, Math.min(bot, lb.y + 4));
    for (let i = 1; i < labs.length; i++) labs[i].y = Math.max(labs[i].y, labs[i - 1].y + 12);
    for (let i = labs.length - 1; i >= 0; i--) labs[i].y = Math.min(labs[i].y, i === labs.length - 1 ? bot : labs[i + 1].y - 12);
    for (const lb of labs) { svg.append(sv("line", { x1: lb.x + 4, x2: lb.x + 14, y1: lb.y - 4, y2: lb.y - 4, stroke: lb.color, "stroke-width": 3 })); const t = sv("text", { x: lb.x + 18, y: lb.y, class: "endlab" }); t.textContent = lb.name; svg.append(t); }
  }
  if (legend) { const t = sv("text", { x: W - R, y: 12, "text-anchor": "end", class: "title" }); t.textContent = legend; svg.append(t); }
  if (now != null) svg.append(sv("line", { x1: X(now), x2: X(now), y1: Tp, y2: H - B, class: "now" }));
  const cross = sv("line", { y1: Tp, y2: H - B, class: "cross", visibility: "hidden" }), tip = sv("text", { y: Tp + 12, class: "tip", visibility: "hidden" });
  svg.append(cross, tip);
  let at = null;
  const show = (k) => {
    at = k; cross.setAttribute("x1", X(k)); cross.setAttribute("x2", X(k)); cross.setAttribute("visibility", "visible");
    const vals = rows.map((r) => `${r.name ? `${r.name} ` : ""}${r.values[k] == null ? "gap" : blind ? "" : fmtAxis(r.values[k])}`);
    tip.textContent = `${labels[k]}: ${vals.length > 4 ? `${vals.slice(0, 4).join(" · ")} …` : vals.join(" · ")}${units && !blind ? ` (${units})` : ""}${tipMore && !blind ? tipMore(k) : ""}`;
    // Right of the crosshair, or left of it when the words would run past the chart's edge.
    let len = 0; try { tip.setAttribute("x", 0); len = tip.getComputedTextLength(); } catch (_) { len = 420; }
    tip.setAttribute("x", X(k) + 6 + len <= W - R ? X(k) + 6 : Math.max(L, X(k) - 6 - len)); tip.setAttribute("visibility", "visible");
  };
  const hide = () => { cross.setAttribute("visibility", "hidden"); tip.setAttribute("visibility", "hidden"); };
  svg.onmousemove = (e) => { const r0 = svg.getBoundingClientRect(), px = ((e.clientX - r0.left) / r0.width) * W; show(Math.max(0, Math.min(m - 1, Math.round(((px - L) / (W - L - R)) * (m - 1))))); };
  svg.onmouseleave = hide;
  svg.tabIndex = 0; svg.dataset.roving = "";
  // Keyboard steps are spoken through the page's live region (aria-valuetext is not
  // allowed on role img).
  svg.onfocus = () => { show(at ?? (now ?? 0)); onStep?.(tip.textContent); };
  svg.onblur = hide;
  svg.onkeydown = (e) => { if (e.key !== "ArrowLeft" && e.key !== "ArrowRight") return; e.preventDefault(); e.stopPropagation(); show(Math.max(0, Math.min(m - 1, (at ?? 0) + (e.key === "ArrowRight" ? 1 : -1) * (e.shiftKey ? 10 : 1)))); onStep?.(tip.textContent); };
  return { X, Y, show };
}
