// The studio: the Map tab. Split from studio.js.
import { project } from "./geo.js";
import { el, extent, glyph, picker, sv } from "./studio_ui.js";
import { $, barAt, COLORS, MAPST, nowT, S, say, trackColor, view } from "./studio_state.js";
import { edit, trackField } from "./studio_edits.js";
import { restoreFocus } from "./studio_render.js";
import { at as ringsAt, mapViewPicker, RINGS, ringKeys } from "./studio_rings.js";
import { seek } from "./studio_playback.js";
// ---- Map tab -------------------------------------------------------------
// Web Mercator stretches distance by 1 / cos(latitude): a kilometre on the ground is that many
// projected kilometres at the sites' middle latitude. Other projections are taken as true.
const groundScale = (crs, lats) => {
  if (crs !== "EPSG:3857" || !lats.length) return 1;
  let lo = Infinity, hi = -Infinity; for (const y of lats) { if (y < lo) lo = y; if (y > hi) hi = y; }
  return 1 / Math.cos((((lo + hi) / 2) * Math.PI) / 180);
};
function siteGroups() {
  const groups = [];
  for (const sh of S.DOC.shapers) {
    const f = S.FIELD_LIST.find((x) => x.name.startsWith(`${sh.id}.`) && x.voices != null);
    if (f) groups.push({ id: sh.id, name: `${sh.id} sites`, first: f.first_voice, n: f.voices });
  }
  return groups;
}
// The map's layers: order and style live in the take (`map`), so they are saved,
// exported and undone. Index 0 draws on top, as in QGIS. A take without `map` gets one layer per
// voiced shaper, in shaper order, each lit by the first track that reads its voices.
export function mapLayers() {
  const groups = siteGroups(), byId = new Map(groups.map((g) => [g.id, g])), saved = S.DOC.map?.layers || [];
  const out = saved.filter((l) => byId.has(l.id)).map((l) => ({ on: true, size: "value", radius: 9, shape: "circle", opacity: 1, labels: false, lit: true, ...l }));
  groups.forEach((g, k) => {
    if (out.some((l) => l.id === g.id)) return;
    const tr = S.DOC.tracks.find((t) => { const f = S.FIELD_LIST.find((x) => x.name === trackField(t)); return f && f.first_voice === g.first; });
    out.push({ id: g.id, on: true, ...(tr ? { lit_by: tr.id } : {}), size: "value", radius: 9, shape: "circle", color: k % 6, opacity: 1, labels: groups.length === 1 || g.n <= 3, lit: true });
  });
  return out;
}
function writeMap(layers, words) {
  const clean = layers.map((l) => Object.fromEntries(Object.entries(l).filter(([, v]) => v !== undefined)));
  edit([{ op: S.DOC.map ? "replace" : "add", path: S.DOC.map ? "/map/layers" : "/map", value: S.DOC.map ? clean : { layers: clean } }], words);
}
const setMapLayer = (id, patch, words) => writeMap(mapLayers().map((l) => (l.id === id ? { ...l, ...patch } : l)), words);
export function moveMapLayer(id, d) {
  const ls = mapLayers(), i = ls.findIndex((l) => l.id === id), j = i + d;
  if (i < 0 || j < 0 || j >= ls.length) return false;
  [ls[i], ls[j]] = [ls[j], ls[i]];
  writeMap(ls, `${id} sites moved ${d < 0 ? "up: drawn above" : "down: drawn below"}`);
  say(`${id} sites, layer ${j + 1} of ${ls.length}${j === 0 ? ", drawn on top" : ""}.`);
  S.focusKey = `Move ${id} sites`; restoreFocus(true);
  return true;
}
export function setupMap() {
  // A voice whose source gives no place (sg-source-json/2) is not drawn, and the map says how many.
  const crs = S.ENTRY.map?.crs || "EPSG:3857", vs = S.SCORE.voices, at = vs.flatMap((v, i) => (v.lon == null || v.lat == null ? [] : [i]));
  const [pxs, pys] = at.length ? project(at.map((i) => vs[i].lon), at.map((i) => vs[i].lat), crs) : [[0], [0]];
  const xs = vs.map(() => null), ys = vs.map(() => null); at.forEach((i, k) => { xs[i] = pxs[k]; ys[i] = pys[k]; });
  let [[x0, x1], [y0, y1]] = [extent(pxs), extent(pys)];
  const pad = Math.max(x1 - x0, y1 - y0, 2000) * 0.15; x0 -= pad; x1 += pad; y0 -= pad; y1 += pad;
  const W = 1000, H = Math.round((W * (y1 - y0)) / (x1 - x0));
  S.MAP = { W, H, px: xs.map((x) => (x == null ? null : ((x - x0) / (x1 - x0)) * W)), py: ys.map((y) => (y == null ? null : ((y1 - y) / (y1 - y0)) * H)), km: (W / (x1 - x0)) * 1000 * groundScale(crs, at.map((i) => vs[i].lat)), unplaced: vs.length - at.length };
  const ls = mapLayers();
  if (!ls.some((l) => l.id === MAPST.sel)) MAPST.sel = ls[0]?.id ?? null;
}
export function renderMapPanel() {
  const ls = mapLayers(), groups = new Map(siteGroups().map((g) => [g.id, g]));
  if (!ls.some((l) => l.id === MAPST.sel)) MAPST.sel = ls[0]?.id ?? null;
  $("maplayers").replaceChildren(...ls.map((l, k) => {
    const g = groups.get(l.id), sel = l.id === MAPST.sel;
    const cb = el("input", { type: "checkbox", checked: l.on }); cb.setAttribute("aria-label", `Show ${l.id} sites`);
    cb.addEventListener("change", () => setMapLayer(l.id, { on: cb.checked }, `${l.id} sites ${cb.checked ? "shown" : "hidden"}`));
    const grip = el("button", { type: "button", className: "grip", textContent: "⋮⋮", title: "Drag, or Up and Down, to change the drawing order" });
    grip.setAttribute("aria-label", `Move ${l.id} sites`); grip.setAttribute("aria-description", `Layer ${k + 1} of ${ls.length}${k === 0 ? ", drawn on top" : ""}`);
    grip.addEventListener("keydown", (e) => { if (e.key === "ArrowUp" || e.key === "ArrowDown") { e.preventDefault(); e.stopPropagation(); moveMapLayer(l.id, e.key === "ArrowUp" ? -1 : 1); } });
    const row = el("div", { className: `maplayer${sel ? " sel" : ""}` });
    grip.addEventListener("pointerdown", () => (row.draggable = true));
    for (const ev of ["pointerup", "pointercancel"]) grip.addEventListener(ev, () => (row.draggable = false));
    row.addEventListener("dragstart", (e) => { e.dataTransfer.setData("text/x-sg-maplayer", l.id); row.classList.add("dragging"); });
    row.addEventListener("dragend", () => { row.draggable = false; row.classList.remove("dragging"); });
    row.addEventListener("dragover", (e) => { if (e.dataTransfer.types.includes("text/x-sg-maplayer")) e.preventDefault(); });
    row.addEventListener("drop", (e) => { const id = e.dataTransfer.getData("text/x-sg-maplayer"); if (!id || id === l.id) return; e.preventDefault(); const a = ls.findIndex((x) => x.id === id), arr = ls.filter((x) => x.id !== id); arr.splice(k, 0, ls[a]); writeMap(arr, `${id} sites moved to layer ${k + 1}`); });
    const sw = el("span", { className: "sw" }); sw.style.background = COLORS[(l.color ?? k) % 6]; sw.setAttribute("aria-hidden", "true");
    const nm = el("button", { type: "button", className: "name", textContent: `${l.id} sites` }); nm.setAttribute("aria-pressed", String(sel));
    nm.addEventListener("click", () => { MAPST.sel = l.id; renderMapPanel(); });
    row.append(grip, cb, sw, nm, el("span", { className: "mute small", textContent: `${g?.n ?? 0} sites${k === 0 ? " · top" : ""}` }));
    return row;
  }));
  const l = ls.find((x) => x.id === MAPST.sel), box = $("mapstyle");
  $("mapselname").textContent = l ? `${l.id} sites` : "No place layer";
  if (!l) { box.replaceChildren(); renderMap(true); return; }
  const set = (patch, words) => setMapLayer(l.id, patch, `${l.id} sites: ${words}`);
  const compiled = new Set(S.SCORE.tracks.map((t) => t.id));
  const shapes = { circle: "20,3 30,6 34,10 30,14 20,17 10,14 6,10 10,6", square: "8,3 32,3 32,17 8,17", triangle: "20,2 34,17 6,17", diamond: "20,1 31,10 20,19 9,10" };
  const kids = [
    el("div", { className: "card" }, el("h3", { textContent: "Lit by track" }), picker(`${l.id} sites lit by`, [{ value: "", label: "None" }, ...S.DOC.tracks.filter((t) => compiled.has(t.id)).map((t, i) => ({ value: t.id, label: t.name || t.id, color: trackColor(t, i) }))], l.lit_by ?? "", (v) => set({ lit_by: v || undefined }, v ? `lit by ${v}` : "lit by no track"), { kind: "chips" })),
    el("div", { className: "card" }, el("h3", { textContent: "Colour" }), picker(`${l.id} sites colour`, COLORS.map((c, k) => ({ value: k, label: String(k + 1), color: c, aria: `colour ${k + 1}` })), l.color ?? 0, (k) => set({ color: k }, `colour ${k + 1}`), { kind: "chips" })),
    el("div", { className: "card" }, el("h3", { textContent: "Shape" }), picker(`${l.id} sites shape`, Object.entries(shapes).map(([v, pts]) => ({ value: v, label: v[0].toUpperCase() + v.slice(1), svg: glyph(pts, { fill: true }) })), l.shape, (v) => set({ shape: v }, v), { kind: "tiles" })),
  ];
  const size = el("div", { className: "card" }, el("h3", { textContent: "Size" }), picker(`${l.id} sites size`, [{ value: "value", label: "By value", hint: "Larger where the lit track's value is higher" }, { value: "fixed", label: "Fixed" }], l.size, (v) => set({ size: v }, v === "value" ? "sized by value" : "fixed size"), { kind: "seg" }));
  const rng = (label, v, lo, hi, st, words, write) => { const r = el("input", { type: "range", min: String(lo), max: String(hi), step: String(st), value: String(v) }); r.setAttribute("aria-label", `${l.id} sites ${label.toLowerCase()}`); r.setAttribute("aria-valuetext", words(v)); const o = el("output", { className: "mono", textContent: words(v) }); r.addEventListener("input", () => { o.textContent = words(Number(r.value)); r.setAttribute("aria-valuetext", o.textContent); }); r.addEventListener("change", () => write(Number(r.value))); return el("label", { className: "rng" }, el("span", { textContent: label }), o, r); };
  size.append(rng("Radius", l.radius, 2, 40, 1, (x) => `${x} px`, (x) => set({ radius: x }, `radius ${x} px`)), rng("Opacity", l.opacity, 0.1, 1, 0.05, (x) => `${Math.round(x * 100)}%`, (x) => set({ opacity: x }, `opacity ${Math.round(x * 100)}%`)));
  kids.push(size);
  const chk = (k, label) => { const c = el("input", { type: "checkbox", checked: !!l[k] }); c.addEventListener("change", () => set({ [k]: c.checked }, `${label.toLowerCase()} ${c.checked ? "on" : "off"}`)); return el("label", { className: "check" }, c, ` ${label}`); };
  kids.push(el("div", { className: "card" }, el("h3", { textContent: "Show" }), chk("labels", "Labels"), chk("lit", "Light when sounding")));
  box.replaceChildren(...kids);
  renderMap(true);
}
function shapeD(shape, x, y, r) {
  if (shape === "square") { const a = r * 0.886; return `M${x - a} ${y - a}h${2 * a}v${2 * a}h${-2 * a}Z`; }
  if (shape === "triangle") { const a = r * 1.3; return `M${x} ${y - a}L${x + a * 0.866} ${y + a / 2}L${x - a * 0.866} ${y + a / 2}Z`; }
  if (shape === "diamond") { const a = r * 1.2; return `M${x} ${y - a}L${x + a} ${y}L${x} ${y + a}L${x - a} ${y}Z`; }
  return `M${x - r} ${y}a${r} ${r} 0 1 0 ${2 * r} 0a${r} ${r} 0 1 0 ${-2 * r} 0`;
}
// Map or Rings: one figure at a time, the heading and the view picker above it.
function showView() {
  const rings = RINGS.view === "rings";
  $("mapfig").hidden = rings; $("ringfig").hidden = !rings; $("map-h").textContent = rings ? "Rings" : "Map";
  // The map's own side panels say nothing about the rings: Rings takes the whole width.
  $("panel-map").classList.toggle("ringsview", rings);
  // A new picker takes the old one's place; a keyboard on the old one stays on the chosen view.
  const box = $("mapviewbox"), had = box.contains(document.activeElement);
  box.replaceChildren(mapViewPicker(() => renderMap(true)));
  if (had) box.querySelector('[aria-checked="true"]')?.focus({ preventScroll: true });
  const cv = $("ringcv"); if (!cv.onkeydown) cv.onkeydown = (e) => ringKeys(e, seek);
}
export function renderMap(full) {
  if (full) showView();
  if (RINGS.view === "rings") { if (full && S.RINGS) S.RINGS.score = null; ringsAt(nowT()); return; }
  if (!S.MAP) return;
  const svg = $("mapsvg"), t = nowT(), i = barAt(t);
  // Per frame: no layout read, no layer lists, sizes only when the step changes,
  // and the sounding notes found by binary search in a time-sorted copy of the score.
  if (full || S.MAP.k == null) {
    // Screen pixels to map units, so text, the scale bar and symbols keep their size (rule 12).
    // The viewBox fits inside the box by its tighter side; set it before measuring, or the
    // first draw measures an empty box.
    if (svg.getAttribute("viewBox") !== `0 0 ${S.MAP.W} ${S.MAP.H}`) svg.setAttribute("viewBox", `0 0 ${S.MAP.W} ${S.MAP.H}`);
    const rb = svg.getBoundingClientRect();
    S.MAP.k = Math.max(S.MAP.W / (rb.width || S.MAP.W), S.MAP.H / (rb.height || S.MAP.H));
    svg.style.setProperty("--mapk", String(S.MAP.k));
  }
  const k = S.MAP.k;
  if (full) {
    const groups = new Map(siteGroups().map((g) => [g.id, g])), ls = mapLayers();
    svg.setAttribute("viewBox", `0 0 ${S.MAP.W} ${S.MAP.H}`);
    svg.replaceChildren();
    svg.style.setProperty("--mapk", String(k));
    // The longest round length (1, 2 or 5 times a power of ten) in a fifth of the width.
    const most = (S.MAP.W * 0.2) / S.MAP.km, p10 = 10 ** Math.floor(Math.log10(most)), km = S.MAP.km > 0 ? [5, 2, 1].map((m) => m * p10).find((x) => x <= most) : 0;
    svg.append(sv("rect", { x: 30 * k, y: S.MAP.H - 30 * k, width: (km * S.MAP.km).toFixed(1), height: 4 * k, fill: "#c9d6de" }));
    const kt = sv("text", { x: 30 * k, y: S.MAP.H - 38 * k, "font-size": 13 * k }); kt.textContent = `${+km.toPrecision(3)} km`; svg.append(kt);
    const nt = sv("text", { x: S.MAP.W - 40 * k, y: 40 * k, "text-anchor": "middle", "font-size": 13 * k }); nt.textContent = "grid N"; svg.append(nt);
    S.MAP.sites = [];
    if (S.MAP.unplaced) { const ut = sv("text", { x: 30 * k, y: 40 * k, "font-size": 13 * k }); ut.textContent = S.MAP.unplaced === S.SCORE.voices.length ? "The source gives no places: nothing to draw" : `${S.MAP.unplaced} of ${S.SCORE.voices.length} places not given in the source: not drawn`; svg.append(ut); }
    // Bottom layer first, so index 0 lands on top.
    for (const l of [...ls].reverse()) {
      const g = groups.get(l.id); if (!g || !l.on) continue;
      const gg = sv("g", { class: "maplayer-g", "data-layer": l.id, opacity: String(l.opacity) });
      const col = COLORS[(l.color ?? 0) % 6];
      for (let v = g.first; v < g.first + g.n; v++) {
        if (S.MAP.px[v] == null) continue; // no place given
        const c = sv("path", { d: shapeD(l.shape, S.MAP.px[v], S.MAP.py[v], l.radius * k), class: "site", fill: col, "stroke-width": 1.5 * k });
        const tt = sv("title"); tt.textContent = S.SCORE.voices[v].name; c.append(tt);
        gg.append(c);
        if (l.labels) { const right = S.MAP.px[v] > S.MAP.W * 0.6; const lb = sv("text", { x: (S.MAP.px[v] + (right ? -1 : 1) * (l.radius + 6) * k).toFixed(1), y: (S.MAP.py[v] + 5 * k).toFixed(1), "text-anchor": right ? "end" : "start", "font-size": 13 * k, "stroke-width": 4 * k }); lb.textContent = S.SCORE.voices[v].name; gg.append(lb); }
        S.MAP.sites.push({ v, l, c });
      }
      svg.append(gg);
    }
    svg.setAttribute("aria-label", `Map of ${ls.filter((l) => l.on && groups.get(l.id)).map((l) => `${groups.get(l.id).n} ${l.id} sites`).join(" over ")}; plain projected frame, no basemap`);
    $("mapcap").textContent = `${S.ENTRY.map?.caption || ""} Sites light as the linked track sounds there.`;
  }
  const compiled = new Map(S.SCORE.tracks.map((x, q) => [x.id, q]));
  let sounding = null;
  if (S.PLAYER?.playing) {
    if (S.MAP.byT?.score !== S.SCORE) { const ns = S.SCORE.notes.slice().sort((a, b) => a.t - b.t); S.MAP.byT = { score: S.SCORE, ns, span: ns.reduce((m, n) => Math.max(m, 0.3, n.dur * 0.5), 0.3) }; }
    const { ns, span } = S.MAP.byT; let lo = 0, hi = ns.length;
    while (lo < hi) { const mid = (lo + hi) >> 1; if (ns[mid].t < t - span) lo = mid + 1; else hi = mid; }
    sounding = new Set();
    for (let q = lo; q < ns.length && ns[q].t <= t; q++) { const n = ns[q]; if (t < n.t + Math.max(0.3, n.dur * 0.5)) sounding.add(`${n.track}:${n.voice}`); }
  }
  const resize = full || S.MAP.lastBar !== i; S.MAP.lastBar = i;
  for (const s of S.MAP.sites || []) {
    const l = s.l, tr = l.lit_by ? S.DOC.tracks.find((x) => x.id === l.lit_by) : null;
    let lit = false;
    if (tr && compiled.has(tr.id)) {
      if (resize) {
        let r = l.radius;
        if (l.size === "value") { try { const row = view(trackField(tr)).rows.find((x) => x.voice === s.v); const val = row?.values[i]; r = val == null ? l.radius * 0.55 : l.radius * (0.65 + 1.5 * Math.max(0, Math.min(1, val))); } catch (_) { /* no view */ } }
        s.c.setAttribute("d", shapeD(l.shape, S.MAP.px[s.v], S.MAP.py[s.v], r * k));
      }
      if (l.lit && sounding) lit = sounding.has(`${compiled.get(tr.id)}:${s.v}`);
    }
    s.c.classList.toggle("lit", lit);
  }
}

