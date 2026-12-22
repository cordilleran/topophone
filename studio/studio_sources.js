// The studio: the Sources and Composer tabs. Split from studio.js.
import { get, readSource, safeRel, stage, timeLabels } from "./sources.js";
import { isOwn, linksOf } from "./own.js";
import { reading } from "./progress.js";
import { el, lineChart, MON } from "./studio_ui.js";
import { $, blind, BLOCKS, cmd, S, say, toast } from "./studio_state.js";
import { addLayer, edit, uniqueId } from "./studio_edits.js";
import { recodeCard } from "./studio_recode.js";
import { catalogueBoxes } from "./studio_render.js";
// ---- Sources tab ------------------------------------------------------------------------
// A browser pane over the Sources file (sg-sources.gpkg, read here through its index): every
// source the starter packs draw on, its provenance, variables and stations, and a way to weave
// any of it into the open take as a new shaper, so a take is not limited to its pack's song.
// The page names no source: all of it comes from the index.
export const SRC = { sel: null, v: null, staged: new Set(), reads: new Map(), picked: {}, stat: {}, told: new Set(), usual: "record_day", month: 3, day: 1, recipe: null, win: null };
export async function loadSources() {
  if (S.SRCX) return S.SRCX;
  try { S.SRCX = await (await get("data/sources_index.json")).json(); if (S.SRCX?.schema !== "sg-sources-index/1" || !Array.isArray(S.SRCX.sources)) throw new Error("not a sources index"); }
  catch (e) { S.SRCX = { sources: [], error: e.message }; }
  return S.SRCX;
}
// Opened files are listed too, from their own descriptors and values. Built once per opened pack; nothing is fetched or sent.
function ownSources() {
  if (S.OWNX.pack === S.PACK) return S.OWNX.sources;
  const out = [];
  for (const r of S.PACK.filter((x) => isOwn(x.descriptor.id))) {
    const d = r.descriptor, tname = Object.keys(d.variables).find((k) => d.variables[k].dims?.length === 1), t = r.arrays[tname] || [];
    let stamps = [];
    try { stamps = timeLabels(d.variables[tname], t).map((x) => x.slice(0, 10)); } catch (_) { /* no dates: shown as none */ }
    const n = t.length, sites = d.sites || [], vars = Object.keys(d.variables).filter((k) => k !== tname && (Array.isArray(r.arrays[k]) || ArrayBuffer.isView(r.arrays[k]))); // a file opened here keeps typed arrays
    const variables = vars.map((k) => {
      const a = r.arrays[k], fin = a.filter((x) => Number.isFinite(x)), m = d.variables[k];
      // Labels, not amounts (a CF flag variable: a code a label, 0 none): counted, never ranged.
      if (m.attributes?.flag_values) {
        const codes = (Array.isArray(m.attributes.flag_values) ? m.attributes.flag_values : String(m.attributes.flag_values).trim().split(/\s+/)).map(Number), words = (m.attributes.flag_meanings || "").split(/\s+/).map((w) => w.replace(/_/g, " "));
        const cats = codes.map((c, i) => ({ code: c, label: words[i] || `code ${c}`, n: a.reduce((q, x) => q + (x === c), 0) }));
        // A gap is no label: a null (no value that day) or code 0.
        const gaps = a.reduce((q, x) => q + (x == null || x === 0 || Number.isNaN(x)), 0);
        return { variable: k, units: "", long_name: m.attributes?.long_name || k, n_values: a.length - gaps, n_gaps: gaps, min: null, max: null, cats };
      }
      // Texts an import kept as gaps (texts_as_gaps), counted on the card.
      return { variable: k, units: m.units || "", long_name: m.attributes?.long_name || k, n_values: fin.length, n_gaps: a.length - fin.length, kept: Number(m.attributes?.texts_as_gaps) || 0,
        min: fin.length ? fin.reduce((p, x) => Math.min(p, x), Infinity) : null, max: fin.length ? fin.reduce((p, x) => Math.max(p, x), -Infinity) : null };
    });
    const stations = sites.map((st, i) => {
      let lo = -1, hi = -1, count = 0;
      for (let k = 0; k < n; k++) if (vars.some((v) => !/_flag$/.test(v) && !d.variables[v].attributes?.flag_values && Number.isFinite(r.arrays[v][i * n + k]))) { if (lo < 0) lo = k; hi = k; count++; }
      return { id: st.id, name: st.name || st.id, elevation_m: st.elevation_m ?? null, first_date: lo < 0 ? null : stamps[lo] || null, last_date: hi < 0 ? null : stamps[hi] || null, n_values: count };
    });
    const parts = linksOf([r])[0].parts;
    out.push({ id: d.id, own: true, title: `${d.path_hint || d.id} (your file)`, kind: "your file", provider: parts.map((p) => p.name).join("; ") || "not given in the file",
      licence: parts.map((p) => p.licence).join("; ") || "no licence given in the file", citation: parts.map((p) => p.url).filter(Boolean).join(" ") || "",
      about: "Opened from this machine; nothing was sent. What it says of itself is shown as the file says it.", first_date: stamps[0] || "", last_date: stamps[stamps.length - 1] || "",
      used_by: [], variables, stations });
  }
  S.OWNX = { pack: S.PACK, sources: out };
  return out;
}
const allSources = () => [...ownSources(), ...(S.SRCX?.sources || [])];
export const srcById = (id) => allSources().find((x) => x.id === id);
// A daily shaper's steps: the year named by its end, from its start month.
export function yearSpan(sh) {
  const m = sh.start_month || 1, y0 = m === 1 ? sh.year : sh.year - 1;
  return [`${y0}-${String(m).padStart(2, "0")}-01`, new Date(Date.UTC(y0 + 1, m - 1, 0)).toISOString().slice(0, 10)];
}
export const clockOf = () => S.DOC.shapers[0];
// The dates a clock steps through: one year (a daily clock), or from and to (a clock by period).
// A clock by spring year spans its record and play years, as the engine's labels do,
// read as water years: October before the first spring to September of the last.
function springSpan(ck) {
  const p = (Array.isArray(S.DOC.clock?.play) ? S.DOC.clock.play : []).filter((x) => x != null && x !== "").map(Number).filter(Number.isFinite);
  const lo = Math.min(ck.record_first_year, ...p), hi = Math.max(ck.record_last_year, ...p);
  return [`${lo - 1}-10-01`, `${hi}-09-30`];
}
export const clockSpan = (ck) => (ck.year != null ? yearSpan(ck) : ck.record_first_year != null && ck.record_last_year != null ? springSpan(ck) : [ck.from || "", ck.to || ""]);
export async function stageSource(src) {
  if (SRC.staged.has(src.id) || src.own) return; // an opened file is already in the session
  if (!safeRel(src.page.url)) throw new Error("the index names an unsafe path");
  const r = SRC.reads.get(src.id) || (await reading("Reading the source", () => readSource(src.page)));
  SRC.reads.set(src.id, r);
  stage(S.SESS, r);
  SRC.staged.add(src.id);
}
async function readFor(src) {
  if (src.own) return S.PACK.find((r) => r.descriptor.id === src.id);
  if (!safeRel(src.page.url)) throw new Error("the index names an unsafe path");
  if (!SRC.reads.has(src.id)) SRC.reads.set(src.id, await reading("Reading the source", () => readSource(src.page)));
  return SRC.reads.get(src.id);
}
export function renderSourcesTab() {
  if (!S.SRCX) { loadSources().then(renderSourcesTab); return; }
  const own = ownSources();
  $("srcfile").textContent = `${own.length ? `${own.length} opened file${own.length === 1 ? "" : "s"} · ` : ""}${S.SRCX.error ? `No Sources file: ${S.SRCX.error}` : `${S.SRCX.file}: ${S.SRCX.sources.length} sources, ${S.SRCX.observations.toLocaleString("en")} values`}`;
  if (!srcById(SRC.sel)) SRC.sel = S.DOC.shapers.map((x) => x.source).find((id) => srcById(id)) || allSources()[0]?.id || null;
  const src = srcById(SRC.sel);
  if (src && !src.variables.some((v) => v.variable === SRC.v)) SRC.v = (src.variables.find((v) => !/_flag$/.test(v.variable)) || src.variables[0])?.variable;
  const inTake = new Set(S.DOC.shapers.map((x) => x.source));
  $("srctree").replaceChildren(...allSources().map((x) => {
    const on = x.id === SRC.sel, box = el("div", { className: "src" });
    const head = el("button", { type: "button", title: `${x.title} (${x.kind})` }, el("span", { textContent: x.title }), el("span", { className: "mute small", textContent: inTake.has(x.id) ? "in take" : "" }));
    head.setAttribute("role", "treeitem"); head.setAttribute("aria-selected", String(on)); head.setAttribute("aria-expanded", String(on));
    head.addEventListener("click", () => { SRC.sel = x.id; SRC.v = null; renderSourcesTab(); });
    box.append(head);
    if (on) {
      const kids = el("div", { className: "kids", role: "group" }, el("p", { className: "sub", textContent: "Variables" }));
      for (const v of x.variables) {
        const b = el("button", { type: "button", title: `${v.long_name}: ${v.n_values.toLocaleString("en")} values, ${v.n_gaps.toLocaleString("en")} gaps` }, el("span", { textContent: v.variable }), el("span", { className: "u", textContent: v.units }));
        b.setAttribute("role", "treeitem"); b.setAttribute("aria-selected", String(v.variable === SRC.v));
        b.addEventListener("click", () => { SRC.v = v.variable; renderSourcesTab(); });
        kids.append(b);
      }
      kids.append(el("p", { className: "sub", textContent: `Stations (${x.stations.length})` }), ...x.stations.map((st) => el("div", { className: "mute small", textContent: st.name, title: `${st.id}: ${st.first_date || "no values"} to ${st.last_date || ""}` })));
      box.append(kids);
    }
    return box;
  }));
  if (!src) { $("srccard").replaceChildren(); $("srcweave").replaceChildren(); return; }
  const v = src.variables.find((q) => q.variable === SRC.v);
  $("src-h").textContent = `Source · ${src.id}`;
  const fmt = (x) => (x == null ? "none" : Math.abs(x) >= 100 ? x.toFixed(0) : x.toFixed(2));
  $("srccard").replaceChildren(el("div", { className: "srccard" },
    el("h3", { textContent: src.title }),
    el("div", { className: "meta" }, el("span", {}, el("b", { textContent: src.kind })), el("span", { textContent: `${src.first_date} to ${src.last_date}` }), el("span", { textContent: `${src.stations.length} stations` }), el("span", { textContent: src.licence }), el("span", { textContent: src.used_by.length ? `in packs: ${src.used_by.join(", ")}` : "in no pack" })),
    el("details", {}, el("summary", { textContent: "Provenance" }), el("p", { textContent: src.provider }), el("p", { textContent: src.citation }), el("p", { textContent: src.about })),
    v?.cats ? el("p", { className: "mute small", textContent: `${v.variable}: ${v.long_name} · categories, not amounts: ${v.cats.map((c) => `${c.label}${blind() ? "" : ` ${c.n.toLocaleString("en")}`}`).join(", ")}${blind() ? "" : `; no label ${v.n_gaps.toLocaleString("en")}`}` })
      : v ? el("p", { className: "mute small", textContent: `${v.variable}: ${v.long_name}, ${v.units} · ${v.n_values.toLocaleString("en")} values, ${v.n_gaps.toLocaleString("en")} gaps${v.kept ? ` · ${v.long_name}: ${v.kept.toLocaleString("en")} cells, kept as gaps` : ""}${blind() ? "" : ` · ${fmt(v.min)} to ${fmt(v.max)}`}` }) : ""));
  const rc = recodeCard(src); // an imported source of your own: About and recode
  if (rc) $("srccard").append(rc);
  const tbl = el("table", { className: "stations" }, el("thead", {}, el("tr", {}, ...["Station", "Id", "Elevation", "From", "To", "Values"].map((h) => el("th", { textContent: h })))));
  const tb = el("tbody");
  for (const st of src.stations) tb.append(el("tr", {}, el("td", { textContent: st.name }), el("td", { className: "mono", textContent: st.id }), el("td", { className: "n", textContent: st.elevation_m == null ? "" : `${Math.round(st.elevation_m)} m` }), el("td", { className: "mono", textContent: st.first_date || "" }), el("td", { className: "mono", textContent: st.last_date || "" }), el("td", { className: "n", textContent: st.n_values.toLocaleString("en") })));
  tbl.append(tb);
  $("srcstations").replaceChildren(tbl);
  drawSourceChart(src, v);
  renderWeave(src, v);
}
// The selected variable at each station over the take's year (a daily clock), or the whole
// record: one line per station, gaps as breaks, a labelled time axis and value axis.
async function drawSourceChart(src, v) {
  const svg = $("srcchart"); svg.replaceChildren(); svg.removeAttribute("height");
  if (!v) return;
  let r;
  try { r = await readFor(src); } catch (e) { $("srccap").textContent = `Not read: ${e.message}`; return; }
  if (src.id !== SRC.sel || v.variable !== SRC.v) return;
  const tname = Object.keys(r.descriptor.variables).find((k) => r.descriptor.variables[k].dims?.length === 1), arr = r.arrays[v.variable], t = r.arrays[tname];
  if (!arr || !t) { $("srccap").textContent = `${v.variable} is not in the page's reading of this source; it is in the Sources file.`; return; }
  let stamps;
  try { stamps = timeLabels(r.descriptor.variables[tname], t); } catch (e) { $("srccap").textContent = `Not drawn: ${e.message}.`; return; }
  const iso = (k) => stamps[k].slice(0, 10);
  const ck = clockOf(), daily = ck.year != null && ck.start_month != null; // a clock that steps through one year
  let [a, b] = daily ? yearSpan(ck) : [iso(0), iso(t.length - 1)];
  let k0 = 0, k1 = t.length - 1;
  while (k0 < t.length && iso(k0) < a) k0++;
  while (k1 > 0 && iso(k1) > b) k1--;
  if (k1 <= k0) { k0 = 0; k1 = t.length - 1; [a, b] = [iso(0), iso(t.length - 1)]; }
  const n = t.length, rows = r.descriptor.sites.map((_, i) => Array.from({ length: k1 - k0 + 1 }, (__, k) => { const x = arr[i * n + k0 + k]; return Number.isFinite(x) ? x : null; }));
  const fin = rows.flat().filter((x) => x != null);
  if (!fin.length) { $("srccap").textContent = `No ${v.variable} values from ${a} to ${b}.`; return; }
  const labels = stamps.slice(k0, k1 + 1);
  // Blind mode reaches the Sources chart too: no curve, only its extent in words.
  if (blind()) { svg.replaceChildren(); svg.setAttribute("aria-label", `${v.variable} from ${a} to ${b}: hidden while numbers are off`); $("srccap").textContent = `${v.variable} from ${a} to ${b}: hidden while numbers are off (H).`; return; }
  if (v.cats) { categoryStrip(svg, v, rows, r.descriptor.sites, a, b); return; }
  lineChart(svg, { labels, rows: rows.map((values, i) => ({ name: r.descriptor.sites[i].name, values })), units: `${v.variable} (${v.units})`, W: Math.round(svg.getBoundingClientRect().width) || 900, H: 220, blind: blind(), onStep: say });
  svg.setAttribute("aria-label", `${v.variable} in ${v.units} at ${rows.length} stations from ${a} to ${b}`);
  $("srccap").textContent = `${v.long_name} (${v.units}), ${a} to ${b}${daily ? ", the open take's year" : ""}: ${r.descriptor.sites.map((x) => x.name).join(", ")}. Gaps are breaks.`;
}
// Categories over time: one band a station, each run of one label in its own colour, no label
// left blank. Never a line: a label is not higher or lower than another.
function categoryStrip(svg, v, rows, sites, a, b) {
  const NS = "http://www.w3.org/2000/svg", W = Math.round(svg.getBoundingClientRect().width) || 900, lane = 18, top = 6, left = 120, n = rows[0]?.length || 1;
  const colour = (code) => { const i = v.cats.findIndex((c) => c.code === code); return i >= 0 && i < 6 ? `var(--s${i + 1})` : "var(--mute)"; };
  const H = top + rows.length * (lane + 6) + 24;
  svg.setAttribute("viewBox", `0 0 ${W} ${H}`); svg.setAttribute("height", H);
  const add = (tag, at, text) => { const e = document.createElementNS(NS, tag); for (const [k, x] of Object.entries(at)) e.setAttribute(k, x); if (text != null) e.textContent = text; svg.append(e); return e; };
  rows.forEach((vals, s) => {
    const y = top + s * (lane + 6);
    add("text", { x: 4, y: y + lane - 5, fill: "var(--ink2)", "font-size": 11 }, (sites[s]?.name || "").slice(0, 18));
    for (let k = 0; k < n;) {
      const c = vals[k] ?? 0; let e = k + 1;
      while (e < n && (vals[e] ?? 0) === c) e++;
      if (c) add("rect", { x: left + (k / n) * (W - left - 8), y, width: Math.max(0.5, ((e - k) / n) * (W - left - 8)), height: lane, fill: colour(c) }).append(Object.assign(document.createElementNS(NS, "title"), { textContent: v.cats.find((q) => q.code === c)?.label || `code ${c}` }));
      k = e;
    }
  });
  let x = left; const ly = H - 8;
  // Six colours, each with its label; any more share one grey swatch, named as a count (the
  // caption below lists every label).
  const key = v.cats.length > 6 ? [...v.cats.slice(0, 6), { code: null, label: `${v.cats.length - 6} more, in grey` }] : v.cats;
  key.forEach((c) => { add("rect", { x, y: ly - 9, width: 10, height: 10, fill: c.code == null ? "var(--mute)" : colour(c.code) }); add("text", { x: x + 14, y: ly, fill: "var(--ink2)", "font-size": 11 }, c.label); x += 24 + c.label.length * 6.5; });
  svg.setAttribute("aria-label", `${v.variable}, categories over time from ${a} to ${b}: ${v.cats.map((c) => c.label).join(", ")}`);
  $("srccap").textContent = `${v.long_name}: categories over time, ${a} to ${b}, one band a station; blank where there is no label. ${v.cats.map((c) => `${c.label} ${c.n.toLocaleString("en")}`).join(", ")}.`;
}
// The index says how each source may be woven in (its recipes, as data); the page applies the
// first recipe that fits the open take. A recipe adds a shaper (copying the clock's year), or
// adds read days to a shaper the take has, then lays the new field down as a layer.
const fill = (t, o) => String(t || "").replace(/\{(\w+)\}/g, (_, k) => (o[k] ?? ""));
function recipeFits(w, src) {
  const ck = clockOf(), kinds = S.DOC.shapers.map((x) => x.kind);
  if (w.clock && ck.kind !== w.clock) return false;
  if (w.bucket && !ck.bucket) return false;
  if (w.lacks && S.DOC.shapers.some((x) => x.kind === w.lacks && x.source === src.id)) return false;
  if (w.has && !S.DOC.shapers.some((x) => x.kind === w.has && (!w.same_source || x.source === src.id))) return false;
  return !w.kinds || w.kinds.every((k) => kinds.includes(k));
}
function chips(label, items, cur, on) {
  const g = el("div", { className: "chips", role: "group" }); g.setAttribute("aria-label", label);
  for (const [val, text, hint, off] of items) { const b = el("button", { type: "button", textContent: text, title: hint || "", disabled: !!off }); b.setAttribute("aria-pressed", String(cur === val)); b.addEventListener("click", () => on(val)); g.append(b); }
  return g;
}
function renderWeave(src, v) {
  const side = $("srcweave").closest("aside");
  if (side) side.hidden = false;
  if (src.own) {
    // An opened file is already in the take: its fields, and its variables the take does not read
    // yet, are added here as in the catalogue (Studio tab; Data on a phone).
    const boxes = blind() ? [] : catalogueBoxes(src.id);
    const why = boxes.length ? "This file is open in the take. Add any of its variables as a layer: + notes or + drone for a field the take reads, + layer under \u201cmore\u201d for one it does not read yet."
      : "This file is open in the take. Its variables are listed in the catalogue (the Studio tab; Data on a phone).";
    $("srcweave").replaceChildren(el("div", { className: "weave" }, el("p", { className: "why", textContent: why }), ...boxes));
    return;
  }
  const box = el("div", { className: "weave" }), ck = clockOf();
  // Recipes that fit and carry a name are a choice ("Read as"); the first that fits is the default.
  const fits = (src.weave || []).filter((w) => recipeFits(w.when || {}, src)), named = fits.filter((w) => w.name);
  const r = (named.length > 1 && named.find((w) => w.name === SRC.recipe)) || fits[0];
  const [a, b] = clockSpan(ck);
  const vars = { variable: v?.variable, units: v?.units, a, b };
  // Nothing to weave: the panel folds away and the reason goes to the status bar and the Log,
  // once per source and take, so a narrow screen does not end on an empty panel.
  if (!r || r.action === "none") {
    $("srcweave").replaceChildren();
    if (side) side.hidden = true;
    const told = `${src.id}|${S.DOC.id}|${ck.kind}`;
    if (!SRC.told.has(told)) { SRC.told.add(told); toast(`${src.title}: ${r ? r.why : "this take steps differently from this source, and reading it at the take's steps is not built yet."}`); }
    return;
  }
  if (r.fixed_variable && v && v.variable !== r.fixed_variable) box.append(el("p", { className: "why", textContent: `Woven in as ${r.fixed_variable}.` }));
  if (r.action === "add_days") {
    const sh = S.DOC.shapers.find((x) => x.kind === r.when.has && x.source === src.id);
    if (!sh) { box.append(el("p", { className: "why", textContent: `This take reads no ${r.when.has.replace(/_/g, " ")} from ${src.title || src.id}, so there are no read days to add to.` })); $("srcweave").replaceChildren(box); return; }
    const days = sh[r.key] || [];
    box.append(el("p", { className: "why", textContent: fill(r.why, { window: sh[r.window_key] }) }));
    for (const [k, d] of days.entries()) {
      const rm = el("button", { type: "button", textContent: "Remove" }); rm.setAttribute("aria-label", `Remove read day ${d.id}`);
      rm.addEventListener("click", () => edit([{ op: "replace", path: `/shapers/@${sh.id}/${r.key}`, value: days.filter((_, j) => j !== k) }], `Read day ${d.id} removed`));
      box.append(el("div", { className: "row" }, el("span", { textContent: `${MON[d.month - 1]} ${d.day} (${sh.id}.${d.id})` }), rm));
    }
    if (!r.months.includes(SRC.month)) SRC.month = r.months[0];
    if (!r.days.includes(SRC.day)) SRC.day = r.days[0];
    const id = `${MON[SRC.month - 1].toLowerCase()}${SRC.day}`, taken = (r.taken || []).some(([m, d]) => m === SRC.month && d === SRC.day) || days.some((d) => d.id === id);
    const add = el("button", { type: "button", className: "addbtn", textContent: fill(r.label, { mon: MON[SRC.month - 1], day: SRC.day }), disabled: taken });
    add.addEventListener("click", () => {
      const ops = [{ op: r.key in sh ? "replace" : "add", path: `/shapers/@${sh.id}/${r.key}`, value: [...days, { id, month: SRC.month, day: SRC.day }] }];
      if (edit(ops, `Read day ${MON[SRC.month - 1]} ${SRC.day} added`)) addLayer(`${sh.id}.${id}`);
    });
    box.append(el("div", { className: "stack" }, "Month", chips("Month", r.months.map((m) => [m, MON[m - 1]]), SRC.month, (m) => { SRC.month = m; renderSourcesTab(); })),
               el("div", { className: "stack" }, "Day", chips("Day of the month", r.days.map((d) => [d, String(d)]), SRC.day, (d) => { SRC.day = d; renderSourcesTab(); })), add);
    for (const x of r.extra || []) { const f = `${sh.id}.${x.field}`, bt = el("button", { type: "button", textContent: x.label, disabled: !S.FIELD_LIST.some((q) => q.name === f) }); bt.addEventListener("click", () => addLayer(f)); box.append(bt); }
    $("srcweave").replaceChildren(box); return;
  }
  // add_shaper: only a source with values in the take's year (a year it has no record for
  // would be all rests, and the engine refuses shapers that share no year).
  if (a && (src.last_date < a || src.first_date > b)) { box.append(el("p", { className: "why", textContent: `This source runs ${src.first_date} to ${src.last_date}: nothing in this take's year (${a} to ${b}).` })); $("srcweave").replaceChildren(box); return; }
  const pick = r.pick || {};
  let live = src.stations, key = `${src.id}.${v?.variable}`;
  if (pick.variable || pick.fields) {
    if (!v || (r.skip_variables_matching && new RegExp(r.skip_variables_matching).test(v.variable))) { box.append(el("p", { className: "why", textContent: "Pick a variable on the left." })); $("srcweave").replaceChildren(box); return; }
    live = src.stations.filter((st) => st.first_date && (!b || st.first_date <= b) && (!a || st.last_date >= a) && st.variables.includes(v.variable));
    if (!live.length) { box.append(el("p", { className: "why", textContent: fill(r.none, vars) })); $("srcweave").replaceChildren(box); return; }
  }
  if (named.length > 1) box.append(el("div", { className: "stack" }, "Read as", chips("Read as", named.map((w) => [w.name, w.name]), r.name, (n) => { SRC.recipe = n; renderSourcesTab(); })));
  const whyP = el("p", { className: "why" });
  box.append(whyP);
  if (pick.stations) {
    SRC.picked[key] ||= new Set(live.map((st) => st.id));
    const g = el("div", { className: "picks", role: "group" }); g.setAttribute("aria-label", "Stations to read");
    for (const st of live) { const cb = el("input", { type: "checkbox", checked: SRC.picked[key].has(st.id) }); cb.addEventListener("change", () => { if (cb.checked) SRC.picked[key].add(st.id); else SRC.picked[key].delete(st.id); renderSourcesTab(); }); g.append(el("label", {}, cb, st.name)); }
    box.append(g);
  }
  const usual = pick.usual ? (r.usual.some(([u]) => u === SRC.usual) ? SRC.usual : r.usual[0][0]) : null;
  if (pick.usual && r.usual.length > 1) box.append(chips("The usual day", r.usual, usual, (u) => { SRC.usual = u; renderSourcesTab(); }));
  // A clock by period: each step's value is a statistic of the source's values in it.
  const stat = pick.stat ? (r.stats.some(([q]) => q === SRC.stat[key]) ? SRC.stat[key] : r.stat_default?.[v.variable] || r.stats[0][0]) : null;
  if (pick.stat) box.append(el("div", { className: "stack" }, "Each step's value", chips("Each step's value", r.stats, stat, (q) => { SRC.stat[key] = q; renderSourcesTab(); })));
  // A window of days in each year: its centre, reach and the values it needs, all choices (no value from the data).
  const w = pick.around ? windowChoice(r.around, box) : null;
  if (w) Object.assign(vars, { mon: r.around.month_names[w.month - 1], day: w.day, give: w.give, span: 2 * w.give + 1, stat: r.stat_words?.[stat] || stat, least: w.n, rest: fill(w.n > 1 ? r.rest : r.rest_one, { least: w.n }) });
  whyP.textContent = fill(w && !w.give ? r.why_day : r.why, vars);
  const add = el("button", { type: "button", className: "addbtn", textContent: fill(r.label, vars), disabled: !!pick.stations && !SRC.picked[key].size });
  add.addEventListener("click", async () => {
    try { await stageSource(src); } catch (e) { toast(`Not added: ${e.message}`, 8000); return; }
    const value = { ...r.shaper, id: uniqueId(pick.variable ? v.variable : src.id), origin: { pack: null, take: null, by: "studio sources" } };
    for (const k of r.clock_keys || []) if (ck[k] != null) value[k] = ck[k];
    if (r.span_keys) [value[r.span_keys[0]], value[r.span_keys[1]]] = [a, b];
    const by = (value.bucket || ck.bucket)?.by;
    if (pick.variable) value[pick.variable] = v.variable;
    if (pick.fields) value[pick.fields] = [{ id: v.variable, variable: v.variable, stat, ...(w ? { min_count: w.n } : stat === "sum" ? { min_count: r.min_count[by] ?? 1 } : {}) }];
    if (w) value.bucket = { ...value.bucket, around: { month: w.month, day: w.day, days: w.give } };
    if (pick.stations) value[pick.stations] = live.filter((st) => SRC.picked[key].has(st.id)).map((st) => st.id);
    if (pick.usual) value[pick.usual] = usual;
    if (r.align_from_clock) value.align = Object.fromEntries(Object.entries(r.align_from_clock).map(([k, x]) => [k, typeof x === "string" ? ck[x] ?? 10 : x]));
    if (edit([{ op: "add", path: "/shapers/-", value }], `${src.title} woven in as ${value.id}`)) addLayer(`${value.id}.${fill(r.lay, vars)}`);
  });
  box.append(add);
  $("srcweave").replaceChildren(box);
}

// The window's chips (Month, Day, Give or take, At least), kept across sources; returns the
// choice and the least count it needs: any value 1, half the days, or every day of the window.
function windowChoice(o, box) {
  const w = (SRC.win ||= { month: o.month, day: o.day, give: o.give_default, least: o.least_default });
  if (!o.months.includes(w.month)) w.month = o.month;
  if (!o.days.includes(w.day)) w.day = o.days[0];
  if (!o.give.includes(w.give)) w.give = o.give_default;
  const set = (k) => (x) => { w[k] = x; renderSourcesTab(); };
  box.append(el("div", { className: "stack" }, "Month", chips("Month", o.months.map((m) => [m, MON[m - 1], o.month_names[m - 1]]), w.month, set("month"))),
             el("div", { className: "stack" }, "Day", chips("Day", o.days.map((d) => [d, String(d)]), w.day, set("day"))),
             el("div", { className: "stack" }, "Give or take", chips("Give or take", o.give.map((g) => [g, `${g} days`, `${g} days each side`]), w.give, set("give"))),
             el("div", { className: "stack" }, "At least", chips("At least", o.least, w.least, set("least"))));
  const span = 2 * w.give + 1;
  return { ...w, n: w.least === "every" ? span : w.least === "half" ? Math.ceil(span / 2) : 1 };
}

// ---- Composer tab -----------------------------------------------------------------------
export function renderComposer() {
  const defs = [
    ["map", "Map", "The sites, lit as they sound.", "grid-column: span 2; grid-row: span 2"],
    ["chart", "Chart", "Each layer over the take, with the playhead.", ""],
    ["words", "Words", "What you hear now, one line per step, read on pause.", ""],
    ["transport", "Transport", "Play, seek, loop.", "grid-column: span 3"],
    ["legend", "Legend", cmd("score.describe", { plan: S.TAKE, bar: 0 }).legend_lines.join(" "), "grid-column: span 2"],
    ["credits", "Credits", S.ENTRY.credits || "", ""],
  ];
  $("blocks").replaceChildren(...defs.map(([id, name]) => {
    const cb = el("input", { type: "checkbox", checked: BLOCKS[id] });
    cb.addEventListener("change", () => { BLOCKS[id] = cb.checked; renderComposer(); });
    return el("label", { className: "check" }, cb, name);
  }));
  $("preview").replaceChildren(...defs.filter(([id]) => BLOCKS[id]).map(([, name, body, style]) => { const b = el("div", { className: "blk" }, el("h3", { textContent: name }), el("p", { textContent: body })); b.style.cssText = style; return b; }));
}

