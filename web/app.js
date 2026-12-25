// The workbench interface (interface spec, I2 to I4): a shell with the sound, two tabs (Intake
// and EDA, Canvas), one Session. Everything about a data set comes from the catalogue (how to read
// it, plans, map) or from the engine (words, panel rows, charts, tables). This file names no
// piece, source, variable or plan (done-test 2; scripts/check_page_neutral.py).
import initTerrio, { openMultidim, transformPoints } from "./vendor/terrio/terrio.js";
import initSg, { WasmSession } from "./pkg/sg_web.js";
import { expressionInterpreter } from "./vendor/vega/vega-interpreter/vega-interpreter.js";
import { linkPost, probeLink as probe } from "./link.js";
import { Graph, Player, checkRender, loadAssets, renderOffline, wav16 } from "./engine_b.js";

const $ = (id) => document.getElementById(id);
const diag = { started: new Date().toISOString(), dpr: window.devicePixelRatio, ua: navigator.userAgent, timings_ms: {}, csp_violations: [] };
const T = (k, t0) => (diag.timings_ms[k] = Math.round(performance.now() - t0));
const get = async (url) => { const r = await fetch(url); if (!r.ok) throw new Error(`${url}: HTTP ${r.status}`); return r; };
window.__sg = { diag };
document.addEventListener("securitypolicyviolation", (e) => diag.csp_violations.push(`${e.violatedDirective} ${e.blockedURI}`));
const el = (tag, props = {}, ...kids) => { const n = document.createElement(tag); Object.assign(n, props); n.append(...kids); return n; };

// ---- State -------------------------------------------------------------------------------
let CATALOGUE, ENTRY, SESS, RENDER_SPEC, PLAN, SCORE, SOURCE_HASH, PLAYER, GRAPH, ASSETS, CTX, AUDIO_INIT;
let idleT = 0, lastBar = -1, solo = null, marks = [], NOTES_BY_T = [], VIEWS = [], MAP = null, entryGen = 0;
const nowT = () => (PLAYER ? PLAYER.now() : idleT);

// Every command goes through one call, so an error carries the engine's {code, path, message}.
function cmd(id, params = {}) {
  try { return JSON.parse(SESS.run(id, JSON.stringify(params))); }
  catch (e) { let m = String(e?.message ?? e); try { const x = JSON.parse(m); m = `${x.code} at ${x.path}: ${x.message}`; } catch (_) { /* plain text */ } throw new Error(`${id}: ${m}`); }
}

// ---- 1. Reading a source, as the catalogue says ------------------------------------------
async function readMultidim(src, zarr) {
  let ds;
  if (zarr) {
    const keys = await (await get(src.zarr_keys_url)).json();
    if (keys.some((k) => typeof k !== "string" || k.startsWith("/") || k.split("/").includes(".."))) throw new Error("zarr key list has an unsafe path");
    const store = {};
    await Promise.all(keys.map(async (k) => { store[k] = new Uint8Array(await (await get(`${src.zarr_url}/${k}`)).arrayBuffer()); }));
    ds = openMultidim(store);
  } else {
    ds = openMultidim(new Uint8Array(await (await get(src.url)).arrayBuffer()));
  }
  const time = ds.array(`/${src.time}`);
  const tattr = time.info().attributes;
  const offsets = Float64Array.from(time.read(), (x) => Number(x)); // Int64 arrives as BigInt64Array
  const va = ds.array(`/${src.variable}`);
  const info = va.info();
  const dims = (info.dimensions || info.dims || []).map((d) => (typeof d === "string" ? d : d?.name));
  if (dims.length !== 2 || dims[1] !== src.time) throw new Error(`${src.variable}: expected [site, ${src.time}], got [${dims}]`);
  const dtype = String(va.dtype ?? info.dtype ?? "");
  if (dtype && !/float32|f4/i.test(dtype)) throw new Error(`${src.variable} is ${dtype}, not float32`);
  const fillRaw = info.attributes._FillValue, fill = Array.isArray(fillRaw) ? fillRaw[0] : fillRaw;
  const values = Float32Array.from(va.read());
  const sites = [...(await (await get(src.sites_url)).json())].sort((a, b) => a.index - b.index)
    .map((x) => ({ id: x.id, name: x.name, lat: x.lat, lon: x.lon, elevation_m: x.elevation_m }));
  const vattrs = fill == null || fill === "" || !Number.isFinite(Number(fill)) ? {} : { _FillValue: String(fill) };
  const descriptor = { id: src.id, kind: zarr ? "zarr" : "netcdf", path_hint: zarr ? src.zarr_url : src.path_hint || src.url,
    dims: { [dims[0]]: sites.length, [src.time]: offsets.length },
    variables: { [src.time]: { dims: [src.time], dtype: "f64", units: tattr.units, attributes: { calendar: tattr.calendar || "standard" } },
      [src.variable]: { dims, dtype: "f32", units: src.units, attributes: vattrs } },
    site_dim: dims[0], sites };
  return { descriptor, arrays: { [src.time]: offsets, [src.variable]: values } };
}

// sg-source-json/1: a descriptor and arrays in one JSON file. JSON has no NaN: null is a gap, and
// it must become NaN here, never 0 (a typed array would turn null into 0).
// A file from the picker is untrusted: plain names, own keys only, numbers or null,
// and a cap on the elements; the engine checks the descriptor itself.
const MAX_ELEMENTS = 5e6;
const NAME = /^[A-Za-z][A-Za-z0-9_.-]{0,63}$/;
// A file from the picker must be sg-source-json/1; a catalogue entry's source may also be /2.
function fromSourceJson(j, id, schemas = ["sg-source-json/1"]) {
  if (!schemas.includes(j?.schema)) throw new Error(`expected schema ${schemas.join(" or ")}`);
  if (!j.descriptor || typeof j.descriptor !== "object" || !j.descriptor.variables || typeof j.descriptor.variables !== "object") throw new Error("no descriptor.variables");
  const d = { ...j.descriptor };
  if (id) d.id = id;
  const arrays = Object.create(null);
  let total = 0;
  for (const name of Object.keys(d.variables)) {
    const v = d.variables[name];
    if (!NAME.test(name)) throw new Error(`variable name ${JSON.stringify(name).slice(0, 40)} is not a plain name`);
    if (!v || !Array.isArray(v.dims)) throw new Error(`variable ${name} has no dims`);
    const raw = Object.hasOwn(j.arrays || {}, name) ? j.arrays[name] : null;
    if (!Array.isArray(raw)) throw new Error(`no array ${name}`);
    total += raw.length;
    if (total > MAX_ELEMENTS) throw new Error(`more than ${MAX_ELEMENTS} values in all`);
    const xs = raw.map((x, i) => {
      if (x === null) return NaN;
      if (typeof x !== "number") throw new Error(`${name}[${i}] is neither a number nor null`);
      return x;
    });
    arrays[name] = v.dtype === "f64" ? Float64Array.from(xs) : Float32Array.from(xs);
  }
  return { descriptor: d, arrays };
}

const CATALOGUE_SCHEMAS = ["sg-source-json/1", "sg-source-json/2"];
async function readSource(entry, zarr) {
  const src = entry.source;
  if (src.format === "netcdf") return readMultidim(src, zarr && !!src.zarr_url);
  if (CATALOGUE_SCHEMAS.includes(src.format)) { const r = fromSourceJson(await (await get(src.url)).json(), src.id, CATALOGUE_SCHEMAS); r.descriptor.path_hint = src.url; return r; }
  throw new Error(`unknown source format ${src.format}`);
}

function stage(read) {
  for (const [name, a] of Object.entries(read.arrays)) {
    if (a instanceof Float64Array) SESS.stage_f64(name, a); else SESS.stage_f32(name, a);
  }
  return JSON.parse(SESS.add_source(JSON.stringify({ source: read.descriptor })));
}

// ---- 2. Opening an entry -----------------------------------------------------------------
// Clears every value the canvas shows, so nothing from the last source stays on screen.
function clearCanvas() {
  for (const id of ["year", "cast", "nowcap", "extra", "mapcap", "seekout"]) $(id).textContent = "";
  $("now").tBodies[0].replaceChildren(); $("legend").replaceChildren(); $("overlay").replaceChildren();
  $("solo").replaceChildren(new Option("All", "")); $("seek").max = "0"; $("seek").value = "0";
}

// Opening an entry: everything that awaits (the read, the plan bodies) happens before the
// session is touched, and a newer open wins. `reader` returns the source.
let leaving = null; // what an ended share has to say, once the newest open is done or has failed
async function openEntry(entry, reader) {
  const gen = ++entryGen;
  if (resume) stopPlayer(); // the reload that owed a restart is over
  leaving = unshare(LEFT) || leaving; // a new entry ends any sharing (its take is gone)
  try { await loadEntry(entry, reader, gen); }
  finally { if (gen === entryGen && leaving) { leaving.then(tell); leaving = null; } }
}
const LEFT = "Stopped sharing: another source was chosen.";
async function loadEntry(entry, reader, gen) {
  window.__sg.ready = false;
  const read = await reader();
  // A fused take reads more than one source: the entry's own, then each it names in "also".
  const also = await Promise.all((entry.also || []).map((src) => readSource({ source: src }, false)));
  const bodies = await Promise.all((entry.plans || []).map(async (p) => (p.url ? (await get(p.url)).json() : p.plan)));
  if (gen !== entryGen) return;
  leaving = unshare(LEFT) || leaving; // shared while the new one was being read
  stopPlayer();
  GRAPH?.dispose(); GRAPH = null; PLAYER = null;
  SCORE = null; PLAN = null; MAP = null; lastBar = -1; lastCursor = null;
  clearCanvas();
  viewsGen++; mapGen++; // views and a map still on their way are the last entry's
  IO?.disconnect();
  VIEWS.forEach((v) => v.view?.finalize()); VIEWS = [];
  $("views").replaceChildren();
  SESS?.free();
  SESS = new WasmSession();
  ENTRY = entry;
  let t = performance.now();
  const added = stage(read);
  also.forEach((r) => stage(r));
  T("source_add", t);
  SOURCE_HASH = added.hash;
  diag.source = { id: added.id, hash: added.hash, coverage: added.coverage, datacat: added.datacat };
  cmd("render.set", { render: RENDER_SPEC });
  const plans = entry.plans || [];
  // A take names its sources in its shapers; a piece plan takes the entry's source.
  LOADED = {}; AB = null;
  plans.forEach((p, k) => { if (bodies[k].shapers) LOADED[p.name] = bodies[k]; });
  plans.forEach((p, k) => cmd("plan.set", { name: p.name, plan: bodies[k].shapers ? { ...bodies[k], kind: p.kind } : { ...bodies[k], kind: p.kind, source: read.descriptor.id } }));
  $("title").textContent = entry.title; document.title = `${entry.title} · Sonification workbench`;
  $("lede").textContent = entry.lede || "";
  $("credits").textContent = entry.credits || "";
  $("version").replaceChildren(...plans.map((p) => new Option(p.label, p.name)));
  $("sourcenote").textContent = plans.length ? "" : "This source has no plan template yet, so it has views but no sound.";
  $("catalogue").textContent = `${read.descriptor.id}: ${Object.keys(read.descriptor.variables).join(", ")}; ${read.descriptor.sites?.length ?? 0} sites. ${added.datacat}`;
  await setupMedia(entry);
  if (gen !== entryGen) return;
  if (plans.length) await holdPlan(plans[0].name);
  else await setupViews();
  if (gen !== entryGen) return;
  playLabel();
  window.__sg.ready = true;
}

let planGen = 0; // a newer holdPlan supersedes one still awaiting
let resume = false; // a reload stopped the sound and owes a restart; any stop cancels it
function pauseForReload() { if (PLAYER?.playing) { resume = true; PLAYER.stop(); } }
async function holdPlan(name, quiet = false) {
  const gen = entryGen, pg = ++planGen;
  const labelWas = SCORE?.bars[lastBar]?.label;
  pauseForReload();
  PLAN = name;
  const t = performance.now();
  let out;
  try { out = cmd("score.build", { plan: name }); SESS.hold(name); }
  catch (e) { stopPlayer(); throw e; }
  T(`score_build_${name}`, t);
  SCORE = out.score; MAP = null;
  // The player goes with the score at once: Play pressed while the map and charts load plays this one.
  const keep = Math.max(0, SCORE.bars.findIndex((b) => b.label === labelWas));
  idleT = SCORE.bars[keep].t; lastBar = keep;
  if (solo != null && solo >= SCORE.voices.length) solo = null;
  if (ASSETS) makePlayer();
  diag.cast_check = out.cast_check;
  NOTES_BY_T = SCORE.notes; // sg-score/3 notes are sorted by time
  $("solo").replaceChildren(new Option("All", ""), ...SCORE.voices.map((v, k) => new Option(`${k + 1}. ${v.name}`, String(k))));
  $("solo").value = solo == null ? "" : String(solo);
  $("seek").max = String(SCORE.bars.length - 1);
  $("seeklabel").textContent = "Step";
  const d = cmd("score.describe", { plan: name, bar: 0 });
  $("legend").replaceChildren(...d.legend_lines.map((l) => el("li", { textContent: l })));
  const newer = () => gen !== entryGen || pg !== planGen;
  try {
    await setupMap();
    if (newer()) return;
    await setupViews();
  } catch (e) { if (!newer()) stopPlayer(); throw e; }
  if (newer()) return;
  lastBar = -1; showBar(barAt(nowT()));
  if (resume) { resume = false; PLAYER.start(PLAYER.offset); }
  playLabel();
  if (!quiet) say(`${$("version").selectedOptions[0]?.text ?? name}. ${SCORE.bars.length} steps, from ${SCORE.bars[0].label} to ${SCORE.bars.at(-1).label}.`);
  updateShare();
  renderDesk();
}

// ---- 2b. The desk: a take's tracks, edited through take ops -----------------
// A change is a take op (by person), so it lands in the take's history and, when the take is
// shared, goes through the bench's link in order with the agent's. "Hear it as loaded" holds
// the take as the entry loaded it, at the same step, for a before and after.
let LOADED = {}, AB = null;
const abName = (take) => `${take}_as_loaded`;
function deskTake() { return AB ? AB.take : (PLAN && LOADED[PLAN] ? PLAN : null); }
function renderDesk() {
  const take = deskTake(), sec = $("desk");
  sec.hidden = !take;
  if (!take) return;
  const doc = cmd("plan.get", { name: take });
  const off = !!AB;
  const tb = $("desktable").tBodies[0];
  tb.replaceChildren(...doc.tracks.map((tr) => {
    const r = el("tr");
    const lv = el("input", { type: "range", min: "0", max: "2", step: "0.05", value: String(tr.strip?.level ?? 1), disabled: off });
    lv.setAttribute("aria-label", `${tr.name || tr.id} level`);
    const out = el("output", { textContent: (tr.strip?.level ?? 1).toFixed(2) });
    lv.addEventListener("input", () => (out.textContent = Number(lv.value).toFixed(2)));
    lv.addEventListener("change", () => deskEdit([{ op: "replace", path: `/tracks/@${tr.id}/strip/level`, value: Number(lv.value) }], `${tr.name} level ${Number(lv.value).toFixed(2)}`));
    const box = (key, label) => {
      const c = el("input", { type: "checkbox", checked: !!tr.strip?.[key], disabled: off });
      c.setAttribute("aria-label", `${label} ${tr.name || tr.id}`);
      c.addEventListener("change", () => deskEdit([{ op: "replace", path: `/tracks/@${tr.id}/strip/${key}`, value: c.checked }], `${tr.name} ${c.checked ? label.toLowerCase() + "d" : "un" + label.toLowerCase() + "d"}`));
      return c;
    };
    const th = el("th", { scope: "row", textContent: tr.name || tr.id });
    const c1 = el("td"); c1.append(lv, " ", out);
    const c2 = el("td"); c2.append(box("mute", "Mute"));
    const c3 = el("td"); c3.append(box("solo", "Solo"));
    r.append(th, c1, c2, c3);
    return r;
  }));
  $("deskundo").disabled = off;
  $("ab").setAttribute("aria-pressed", String(off));
  $("ab").textContent = off ? "Back to the take as edited" : "Hear it as loaded";
  const rev = (() => { try { return cmd("take.log", { take }).rev; } catch { return 0; } })();
  $("deskstate").textContent = off ? "Hearing the take as loaded; the desk is read-only." : `Rev ${rev}${LINK?.take === take ? ", shared" : ""}.`;
}
async function deskEdit(ops, words) {
  const take = deskTake();
  if (!take || AB) return;
  try {
    const me = LINK;
    if (me?.take === take) {
      await linkPost("link/append", { kind: "op", by: "person", epoch: me.epoch, take, rev: me.rev, ops });
      if (LINK === me) say(`Sent: ${words}.`); // the link applies it, in the bench's order
      return;
    }
    const rev = cmd("take.log", { take }).rev;
    cmd("take.op", { take, rev, ops });
    await holdPlan(take);
    say(`${words}.`);
  } catch (e) { tell(e.unsure ? "The bench did not answer: it is not known whether the change landed." : `Not changed: ${e.message}`); renderDesk(); }
}
async function deskUndo() {
  const take = deskTake();
  if (!take || AB) return;
  try {
    const me = LINK, rev = cmd("take.log", { take }).rev;
    if (me?.take === take) {
      await linkPost("link/append", { kind: "undo", by: "person", epoch: me.epoch, take, rev });
      if (LINK === me) say("Sent: undo.");
      return;
    }
    cmd("take.undo", { take, rev });
    await holdPlan(take);
    say("Undone.");
  } catch (e) { tell(e.unsure ? "The bench did not answer: it is not known whether the undo landed." : `Nothing undone: ${e.message}`); }
}
async function toggleAB() {
  if (AB) { const take = AB.take; AB = null; await holdPlan(take); say("The take as edited."); return; }
  const take = deskTake();
  if (!take) return;
  cmd("plan.set", { name: abName(take), plan: { ...LOADED[take], kind: "take/1" } });
  AB = { take };
  await holdPlan(abName(take));
  say("The take as loaded.");
}
$("deskundo").addEventListener("click", () => deskUndo());
$("ab").addEventListener("click", () => toggleAB());

// ---- 3. Charts: compiled by the engine, drawn through the reviewed rules -----------------
const REFUSE = { load: async (u) => { throw new Error(`loader refused ${u}`); }, sanitize: async (u) => { throw new Error(`loader refused ${u}`); } };
async function draw(container, vl) {
  const rt = vega.parse(vegaLite.compile(vl).spec, null, { ast: true });
  const view = new vega.View(rt, { renderer: "svg", container, loader: REFUSE, expr: expressionInterpreter, hover: true });
  await view.runAsync();
  return view;
}
const words = (c) => (c.text.values ? `${c.text.structure} ${c.text.values}` : c.text.structure);

function tableOf(t) {
  const tb = el("table");
  tb.append(el("caption", { textContent: t.caption }));
  const hr = el("tr"); t.columns.forEach((c) => hr.append(el("th", { scope: "col", textContent: c })));
  tb.append(el("thead", {}, hr));
  const body = el("tbody");
  for (const r of t.rows) { const tr = el("tr"); r.forEach((c, i) => tr.append(el(i ? "td" : "th", i ? { textContent: c } : { scope: "row", textContent: c }))); body.append(tr); }
  tb.append(body);
  const wrap = el("div", { className: "tablewrap" }, tb);
  if (t.more) wrap.append(el("p", { className: "more", textContent: `${t.more} more rows are not shown.` }));
  return wrap;
}

// Rebuilt whole on a plan change.
let IO = null, viewsGen = 0;
async function setupViews() {
  // A newer call (a version switch) wins; an older one stops at its next
  // await and finalizes what it drew.
  const vg = ++viewsGen;
  IO?.disconnect();
  VIEWS.forEach((v) => v.view?.finalize());
  VIEWS = [];
  const host = $("views"); host.replaceChildren();
  const params = { source: diag.source.id, variable: ENTRY.variable, year_start_month: ENTRY.year_start_month || 1 };
  if (PLAN) params.plan = PLAN;
  const t = performance.now();
  const out = cmd("eda.views", params);
  T("eda_views", t);
  diag.views = out.views.map((v) => ({ id: v.id, marks: v.compiled.marks, drawn: !!v.compiled.vega_lite }));
  for (const v of out.views) {
    const id = `view-${v.id}`;
    const fig = el("figure", { className: "view", id });
    const h = el("h2", { id: `${id}-h`, textContent: v.title });
    const tag = el("p", { className: "tag", textContent: v.data === "score" ? `The plan's window${v.linked ? " · follows the sound; click to go there" : ""}` : "The whole record" });
    const chart = el("div", { className: "chart" });
    const cap = el("figcaption", { id: `${id}-cap`, textContent: words(v.compiled) });
    fig.append(h, tag, chart, cap);
    if (v.compiled.table) fig.append(el("details", {}, el("summary", { textContent: "Table" }), tableOf(v.compiled.table)));
    host.append(fig);
    const rec = { id: v.id, linked: v.linked, fig, view: null, visible: false };
    if (v.compiled.vega_lite) {
      try {
        rec.view = await draw(chart, v.compiled.vega_lite);
        if (vg !== viewsGen) { rec.view.finalize(); return; } // the newer call finalized the rest
        const svg = chart.querySelector("svg");
        if (svg) { svg.setAttribute("role", "img"); svg.setAttribute("aria-labelledby", `${id}-h ${id}-cap`); }
        if (v.linked) rec.view.addEventListener("click", (_, item) => { const c = item?.datum?.col; if (c != null) seekLabel(String(c)); });
      } catch (err) { if (vg !== viewsGen) return; diag[`view_error_${v.id}`] = String(err); chart.textContent = "The chart could not be drawn; the table holds the values."; }
    }
    VIEWS.push(rec);
  }
  // Only views on screen in the visible tab follow the clock, and only the first of them.
  // When a view comes on screen it takes the cursor at once.
  IO = new IntersectionObserver((es) => {
    for (const e of es) { const r = VIEWS.find((x) => x.fig === e.target); if (r) r.visible = e.isIntersecting; }
    lastCursor = null;
    if (SCORE && lastBar >= 0) moveCursor(SCORE.bars[lastBar].label);
  });
  VIEWS.forEach((r) => IO.observe(r.fig));
  lastCursor = null;
}

let lastCursor = null;
function moveCursor(label) {
  if (label === lastCursor || $("panel-eda").hidden) return;
  lastCursor = label;
  const r = VIEWS.find((x) => x.linked && x.view && x.visible);
  if (r) r.view.signal("cursor", label).runAsync();
}

// ---- 4. Map: the source's sites in the catalogue's CRS; a basemap when there is one --------
let mapGen = 0;
async function setupMap() {
  const mg = ++mapGen; // a newer call, or a newer entry, wins
  const m = ENTRY.map || {};
  const crs = m.crs || "EPSG:3857";
  const pts = [...SCORE.voices.map((v) => ({ lon: v.lon, lat: v.lat, label: v.name, voice: true })), ...(m.marks || []).map((x) => ({ ...x, voice: false }))];
  const [xs, ys] = transformPoints(Float64Array.from(pts, (p) => p.lon), Float64Array.from(pts, (p) => p.lat), "EPSG:4326", crs, null, {});
  let ext;
  const img = $("basemap");
  if (m.basemap) {
    const bm = await (await get(m.basemap.meta)).json();
    if (mg !== mapGen) return;
    ext = [bm.xmin, bm.ymin, bm.xmax, bm.ymax];
    img.src = m.basemap.src1x; img.srcset = `${m.basemap.src1x} 1x, ${m.basemap.src2x} 2x`; img.hidden = false;
    $("map").classList.remove("plain");
    $("map").style.aspectRatio = `${bm.px[0]} / ${bm.px[1]}`;
  } else {
    // A plain frame: the points' extent with a margin, kept at 4:3.
    let [x0, x1, y0, y1] = [Math.min(...xs), Math.max(...xs), Math.min(...ys), Math.max(...ys)];
    const pad = Math.max(x1 - x0, y1 - y0, 2000) * 0.25; x0 -= pad; x1 += pad; y0 -= pad; y1 += pad;
    const w = x1 - x0, h = y1 - y0, cx = (x0 + x1) / 2, cy = (y0 + y1) / 2;
    const W = Math.max(w, (h * 4) / 3), H = (W * 3) / 4;
    ext = [cx - W / 2, cy - H / 2, cx + W / 2, cy + H / 2];
    img.hidden = true; img.removeAttribute("src"); img.removeAttribute("srcset");
    $("map").classList.add("plain"); $("map").style.aspectRatio = "4 / 3";
  }
  const W = 1000, H = Math.round((W * (ext[3] - ext[1])) / (ext[2] - ext[0]));
  const svg = $("overlay"); svg.setAttribute("viewBox", `0 0 ${W} ${H}`);
  const px = (x) => ((x - ext[0]) / (ext[2] - ext[0])) * W, py = (y) => ((ext[3] - y) / (ext[3] - ext[1])) * H;
  const ns = "http://www.w3.org/2000/svg";
  svg.replaceChildren();
  const voiceMarks = [];
  pts.forEach((p, i) => {
    const g = document.createElementNS(ns, "g");
    g.setAttribute("transform", `translate(${px(xs[i]).toFixed(1)},${py(ys[i]).toFixed(1)})`);
    const lab = document.createElementNS(ns, "text"); lab.textContent = p.label; lab.setAttribute("x", "16"); lab.setAttribute("y", "5");
    if (p.voice) {
      const halo = document.createElementNS(ns, "circle"); halo.setAttribute("class", "halo"); halo.setAttribute("r", "14");
      const dot = document.createElementNS(ns, "circle"); dot.setAttribute("class", "dot"); dot.setAttribute("r", "9");
      g.append(halo, dot, lab); voiceMarks.push({ g, dot });
    } else {
      g.setAttribute("class", "mark");
      const sq = document.createElementNS(ns, "rect"); sq.setAttribute("x", "-7"); sq.setAttribute("y", "-7"); sq.setAttribute("width", "14"); sq.setAttribute("height", "14");
      g.append(sq, lab);
    }
    svg.append(g);
  });
  $("mapcap").textContent = `Map of the ${SCORE.bar_voices ? `${SCORE.bar_voices[1]} ${SCORE.voice_noun}s and ${SCORE.voices.length - SCORE.bar_voices[1]} sites of the take's other layers` : `${SCORE.voices.length} ${SCORE.voice_noun}s`} in this version${(m.marks || []).length ? `, with ${m.marks.map((x) => x.label).join(", ")}` : ""}. ${m.caption || ""}`;
  MAP = { marks: voiceMarks };
}

// ---- 5. The step: panel, map, cursor, words ----------------------------------------------
let sayTimer = null;
let owed = ""; // told, and not yet written
function say(text) { const l = $("live"), all = owed ? `${owed} ${text}` : text; clearTimeout(sayTimer); l.textContent = ""; sayTimer = setTimeout(() => { l.textContent = all; owed = ""; }, 120); }
// For what must not be lost: words that come within the same moment join it, and do not replace it.
function tell(text) { say(text); owed = owed ? `${owed} ${text}` : text; }
function sayBar(i, why = "") { if (SCORE && i >= 0) say(why + cmd("score.describe", { plan: PLAN, bar: i }).words); }
const barAt = (t) => Math.max(0, SESS.bar_at(t));

function showBar(i) {
  if (!SCORE) return;
  const b = SCORE.bars[i];
  const d = cmd("score.describe", { plan: PLAN, bar: i });
  const p = d.panel;
  $("year").textContent = b.label;
  $("year").classList.toggle("long", b.label.length > 6); // a date, not a year: smaller, one line
  $("seek").value = String(i); $("seekout").textContent = b.label;
  $("cast").textContent = p.count_line;
  $("nowcap").textContent = p.heading;
  p.columns.forEach((c, k) => ($(`c${k}`).textContent = c));
  const tb = $("now").tBodies[0];
  if (tb.rows.length !== p.rows.length) tb.replaceChildren(...p.rows.map(() => { const r = el("tr"); r.append(el("th", { scope: "row" }), el("td"), el("td")); return r; }));
  p.rows.forEach((row, k) => {
    const r = tb.rows[k], muted = solo != null && solo !== (row.voice ?? k);
    r.classList.toggle("muted", muted);
    r.cells[0].textContent = `${row.name}${muted ? " (muted)" : ""}`;
    r.cells[1].textContent = row.value_text;
    r.cells[2].textContent = row.share_text;
  });
  $("extra").textContent = p.extra_lines.join(" ");
  MAP?.marks.forEach((m, k) => {
    // A fused take's other layer (its voices are not the bars') keeps a plain mark.
    const row = p.rows.find((x) => x.voice === k) || { state: "layer", share: null };
    m.g.classList.toggle("absent", row.state === "absent");
    m.g.classList.toggle("zero", row.state === "zero");
    m.g.classList.toggle("muted", solo != null && solo !== k);
    m.dot.setAttribute("r", row.share == null ? 9 : (6 + 10 * Math.sqrt(Math.max(0, Math.min(row.share, 2)))).toFixed(1));
  });
  moveCursor(b.label);
  if (PLAYER?.playing && i !== lastBar && lastBar >= 0) { const w = castWords(lastBar, i); if (w) say(w + d.words); }
  lastBar = i;
}

// Who is sounding changes: said when a voice joins or leaves for two steps or more.
function castWords(j, i) {
  const has = (k, x) => SCORE.bars[x].values[k] != null;
  const runFrom = (x) => x + 1 < SCORE.bars.length && SCORE.voices.every((_, k) => has(k, x) === has(k, x + 1));
  if (!runFrom(i)) return "";
  const joined = SCORE.voices.filter((_, k) => has(k, i) && !has(k, j)).map((v) => v.name);
  const left = SCORE.voices.filter((_, k) => !has(k, i) && has(k, j)).map((v) => v.name);
  if (!joined.length && !left.length) return "";
  return `Change: ${joined.length ? `joining, ${joined.join(", ")}` : ""}${joined.length && left.length ? "; " : ""}${left.length ? `leaving, ${left.join(", ")}` : ""}. `;
}

function lightNotes(t) {
  const lit = new Set();
  // Notes are time-sorted: walk back from the first note after t while within the ring window.
  let lo = 0, hi = NOTES_BY_T.length;
  while (lo < hi) { const m = (lo + hi) >> 1; if (NOTES_BY_T[m].t <= t) lo = m + 1; else hi = m; }
  for (let k = lo - 1; k >= 0 && t - NOTES_BY_T[k].t < 0.45; k--) lit.add(NOTES_BY_T[k].voice);
  MAP?.marks.forEach((m, k) => m.g.classList.toggle("lit", lit.has(k)));
}

function loop() {
  try { if (SCORE && MAP) { const t = nowT(); const i = barAt(t); if (i !== lastBar) showBar(i); lightNotes(t); } }
  catch (err) { diag.loop_error = String(err); }
  finally { requestAnimationFrame(loop); } // one bad frame never stops the page
}

// ---- 6. Sound ----------------------------------------------------------------------------
function playLabel() {
  const loading = AUDIO_INIT && !ASSETS;
  $("play").disabled = !SCORE || !!loading;
  $("play").textContent = !SCORE ? "No sound for this source" : loading ? "Loading sounds…" : PLAYER?.playing || resume ? "Pause" : "Play";
}
function ensureAudio() {
  AUDIO_INIT ??= (async () => {
    $("play").disabled = true; $("play").textContent = "Loading sounds…";
    CTX = new AudioContext({ latencyHint: "interactive" });
    const t = performance.now(); ASSETS = await loadAssets(CTX); T("samples_decode", t);
    makePlayer();
    playLabel();
  })().catch((err) => { AUDIO_INIT = null; playLabel(); if (SCORE) $("play").textContent = "Play (sounds failed; try again)"; throw err; });
  return AUDIO_INIT;
}
function makePlayer() {
  GRAPH?.dispose();
  if (!SCORE) { PLAYER = null; return; }
  GRAPH = new Graph(CTX, ASSETS, SCORE.voices.length, RENDER_SPEC);
  PLAYER = new Player(GRAPH, SCORE, SESS);
  PLAYER.offset = idleT;
  PLAYER.onEnd = () => { $("play").textContent = "Play"; say("End of the piece."); };
  GRAPH.solo(solo);
}
let stops = 0; // counts every stop, so one that comes while sounds load is kept
function stopPlayer() {
  stops++;
  if (!resume && !PLAYER?.playing) return;
  resume = false;
  if (PLAYER?.playing) PLAYER.stop();
  $("play").textContent = "Play";
}
let starting = -1; // the count of stops at a press still waiting for the sounds: a second press is the same one
async function togglePlay() {
  if (!SCORE) return;
  if (resume) return stopPlayer(); // the button still says Pause while the take reloads
  if (starting === stops) return;
  const were = starting = stops;
  try {
    await ensureAudio();
    if (CTX.state === "suspended") await CTX.resume();
  } finally { if (starting === were) starting = -1; }
  if (were !== stops) return;
  if (PLAYER.playing) { PLAYER.stop(); $("play").textContent = "Play"; }
  else { if (PLAYER.offset >= SCORE.duration - 3) PLAYER.offset = 0; PLAYER.start(); $("play").textContent = "Pause"; }
}
function seekBar(i) {
  if (!SCORE) return;
  i = Math.max(0, Math.min(SCORE.bars.length - 1, i));
  const t = SCORE.bars[i].t;
  idleT = t;
  if (PLAYER?.playing) { PLAYER.stop(); PLAYER.start(t); } else if (PLAYER) PLAYER.offset = t;
  showBar(i);
  if (!PLAYER?.playing) sayBar(i);
}
function seekLabel(label) {
  const i = SCORE?.bars.findIndex((b) => b.label === label) ?? -1;
  if (i >= 0) seekBar(i); else say(`${label} is outside this version's steps.`);
}
function setSolo(v) {
  solo = v; $("solo").value = v == null ? "" : String(v);
  GRAPH?.solo(v);
  say(v == null ? `All ${SCORE.voice_noun}s.` : `Solo: ${SCORE.voices[v].name}.`);
  showBar(lastBar < 0 ? 0 : lastBar);
}
function mark() {
  if (!SCORE) return;
  const t = nowT(), i = barAt(t), b = SCORE.bars[i];
  marks.push({ source: diag.source.id, source_hash: SOURCE_HASH, plan: PLAN, bar: i, label: b.label, t: Math.round(t * 100) / 100, at: new Date().toISOString() });
  $("marklist").textContent = marks.map((m) => `${m.label} (${m.plan})`).join(", ");
  say(`Marked ${b.label}.`);
}

// ---- 7. Tabs, keys, controls -------------------------------------------------------------
const TABS = ["eda", "canvas"];
function showTab(name, focus = false) {
  for (const n of TABS) {
    const on = n === name;
    $(`tab-${n}`).setAttribute("aria-selected", String(on)); $(`tab-${n}`).tabIndex = on ? 0 : -1;
    $(`panel-${n}`).hidden = !on;
  }
  if (focus) $(`tab-${name}`).focus();
  history.replaceState(null, "", `${location.search}#${name}`);
  lastCursor = null;
  if (SCORE && lastBar >= 0) moveCursor(SCORE.bars[lastBar].label);
}
$("tabs").addEventListener("click", (e) => { const n = e.target.id?.replace("tab-", ""); if (TABS.includes(n)) showTab(n); });
$("tabs").addEventListener("keydown", (e) => {
  const i = TABS.findIndex((n) => $(`tab-${n}`) === document.activeElement);
  if (i < 0) return;
  if (e.key === "ArrowRight" || e.key === "ArrowLeft") { e.preventDefault(); e.stopPropagation(); showTab(TABS[(i + (e.key === "ArrowRight" ? 1 : TABS.length - 1)) % TABS.length], true); }
});

// Single-key shortcuts can be turned off (WCAG 2.1.4), and never act inside a control or a tab.
const OWN_KEYS = new Set(["SELECT", "BUTTON", "SUMMARY", "AUDIO", "TEXTAREA", "A"]);
document.addEventListener("keydown", (e) => {
  if (!SCORE || !$("keys").checked || e.ctrlKey || e.metaKey || e.altKey) return;
  const tag = e.target.tagName, role = e.target.getAttribute?.("role");
  if (OWN_KEYS.has(tag) || tag === "INPUT" || role === "tab" || e.target.isContentEditable) return; // the slider keeps its own keys
  if (e.repeat && /^[ lLsS]$/.test(e.key)) { e.preventDefault(); return; }
  const i = Number($("seek").value);
  if (e.key === " ") { e.preventDefault(); togglePlay(); }
  else if (e.key === "ArrowRight" && e.target.id !== "seek") { e.preventDefault(); seekBar(i + 1); }
  else if (e.key === "ArrowLeft" && e.target.id !== "seek") { e.preventDefault(); seekBar(i - 1); }
  else if (e.key === "Home" && e.target.id !== "seek") { e.preventDefault(); seekBar(0); }
  else if (/^[0-9]$/.test(e.key)) { const k = Number(e.key); if (k === 0) setSolo(null); else if (k <= SCORE.voices.length) setSolo(k - 1); }
  else if (e.key === "s" || e.key === "S") sayBar(barAt(nowT()));
  else if (e.key === "l" || e.key === "L") mark();
});

$("play").addEventListener("click", togglePlay);
$("prev").addEventListener("click", () => seekBar(Number($("seek").value) - 1));
$("next").addEventListener("click", () => seekBar(Number($("seek").value) + 1));
$("say").addEventListener("click", () => sayBar(barAt(nowT())));
$("mark").addEventListener("click", mark);
$("seek").addEventListener("input", (e) => seekBar(Number(e.target.value)));
$("solo").addEventListener("change", (e) => setSolo(e.target.value === "" ? null : Number(e.target.value)));
$("version").addEventListener("change", (e) => { AB = null; holdPlan(e.target.value); });
$("source").addEventListener("change", async (e) => {
  const entry = CATALOGUE.entries.find((x) => x.id === e.target.value);
  if (!entry) return;
  history.replaceState(null, "", `?source=${encodeURIComponent(entry.id)}${location.hash}`);
  try { await openEntry(entry, () => readSource(entry, false)); }
  catch (err) { $("sourcenote").textContent = `That source could not be opened: ${err.message}`; diag.error = String(err); }
});
$("file").addEventListener("change", async (e) => {
  const f = e.target.files?.[0];
  if (!f) return;
  try {
    if (f.size > 64 << 20) throw new Error("the file is over 64 MB");
    const read = fromSourceJson(JSON.parse(await f.text()));
    const vars = read.descriptor.variables;
    const variable = Object.keys(vars).find((v) => vars[v].dims.length === 2 && !v.endsWith("_flag"));
    if (!variable) throw new Error("no [site, time] variable to explore");
    await openEntry({ id: `file:${f.name}`, title: f.name, lede: "A source file opened in this page (not uploaded).", source: { id: read.descriptor.id }, variable, plans: [], map: {} }, async () => read);
  } catch (err) { $("sourcenote").textContent = `That file could not be opened: ${err.message}`; }
});
$("export").addEventListener("click", () => {
  const blob = new Blob([JSON.stringify({ exported: new Date().toISOString(), marks }, null, 1)], { type: "application/json" });
  const a = el("a", { href: URL.createObjectURL(blob), download: "workbench-marks.json" }); a.click();
  setTimeout(() => URL.revokeObjectURL(a.href), 1000);
});

async function setupMedia(entry) {
  $("enginea").hidden = true; $("alist").replaceChildren();
  if (!entry.media) return;
  const list = await fetch(entry.media).then((r) => (r.ok ? r.json() : [])).catch(() => []);
  const items = list.filter((x) => typeof x.src === "string" && /^media\/[\w.-]+\.mp3$/.test(x.src)).map((x) => {
    const au = el("audio", { controls: true, preload: "none", src: x.src });
    return el("li", {}, `${x.label}: `, au);
  });
  $("alist").replaceChildren(...items); $("enginea").hidden = !items.length;
}

// ---- 8. Boot -----------------------------------------------------------------------------
async function boot() {
  const t0 = performance.now();
  const q = new URLSearchParams(location.search);
  try {
    let t = performance.now();
    await Promise.all([initTerrio({ module_or_path: "vendor/terrio/terrio_bg.wasm" }), initSg({ module_or_path: "pkg/sg_web_bg.wasm" })]);
    T("wasm_init", t);
    CATALOGUE = await (await get("data/catalogue.json")).json();
    RENDER_SPEC = checkRender(await (await get("data/render.json")).json());
    $("source").replaceChildren(...CATALOGUE.entries.map((e) => new Option(e.title, e.id)));
    const entry = CATALOGUE.entries.find((e) => e.id === q.get("source")) || CATALOGUE.entries[0];
    $("source").value = entry.id;
    t = performance.now();
    await openEntry(entry, async () => { const r = await readSource(entry, q.get("src") === "zarr"); T("read", t); return r; });
    showTab(TABS.includes(location.hash.slice(1)) ? location.hash.slice(1) : "eda");
    T("ready_total", t0);
    playLabel();
    $("diagout").textContent = JSON.stringify(diag, null, 1);
    requestAnimationFrame(loop);
    probeLink();
  } catch (err) {
    diag.error = `${err}\n${err?.stack || ""}`;
    $("diagout").textContent = JSON.stringify(diag, null, 1);
    $("play").textContent = "Failed to load";
    throw err;
  }
}

// ---- 8b. The live link: one take shared with an agent through the bench ------
// The bench orders every edit; this page and the agent's process apply them in that order
// through the same engine, so both hold the same take. Only on a bench that answers link/state.
let LINK = null, LINK_OK = false;
const isTake = (name) => { try { return cmd("plan.get", { name }).kind === "take/1"; } catch { return false; } };
async function probeLink() {
  LINK_OK = await probe();
  updateShare();
}
function updateShare() {
  const b = $("share"), st = $("linkstate");
  b.hidden = !LINK_OK;
  b.disabled = !LINK && (!PLAN || !!AB || !isTake(PLAN)); // the take as loaded is only to hear
  b.textContent = LINK ? "Stop sharing" : "Share with an agent";
  st.hidden = !LINK;
  if (LINK) st.textContent = `Shared: ${LINK.take}, rev ${LINK.rev}`;
}
// Clears the bench's copy of an ended share; returns what to say of it.
// `share` is its epoch, or its token when the bench's answer never came.
async function endShare(share, words) {
  try { await linkPost("link/end", share); return words; }
  catch (e) {
    if (!e.unsure) return `${words} The bench answered: ${e.message}.`; // it will not, so asking again is no use
    endLater(share); return `${words} The bench did not answer: it may still hold the take. This page keeps asking it to let go.`;
  }
}
async function endLater(share) {
  for (let s = 2; ; s = Math.min(2 * s, 30)) {
    await new Promise((r) => setTimeout(r, s * 1000));
    try { await linkPost("link/end", share); tell("The bench is answering again: it no longer holds the take you stopped sharing."); return; }
    catch (e) { if (!e.unsure) return; } // it answered, and will not
  }
}
// Ends the share here at once. Null when nothing is shared.
function unshare(words) {
  if (!LINK) return null;
  const { epoch, quit } = LINK;
  LINK = null; quit.abort(); updateShare();
  return endShare({ epoch }, words);
}
let sharing = false; // one share on its way at a time
async function toggleShare() {
  if (sharing || (AB && !LINK)) return;
  if (LINK) {
    const words = "Stopped sharing. The agent's edits no longer reach this page.";
    const ended = unshare(words);
    say(words);
    const last = await ended;
    if (last !== words) tell(last);
    return;
  }
  const take = PLAN, entry = ENTRY, gen = entryGen;
  const doc = cmd("plan.get", { name: take }), sent = JSON.stringify(doc);
  delete doc.kind;
  sharing = true;
  const token = Array.from(crypto.getRandomValues(new Uint32Array(3)), (x) => x.toString(36)).join("-"); // names this share if its answer is lost
  try {
    let r;
    try { r = await linkPost("link/base", { take, entry: entry.id, plan: doc, token }); }
    catch (e) {
      if (!e.unsure) throw e;
      tell(await endShare({ token }, "Not shared: the bench did not answer in time."));
      return;
    }
    // Another entry, take or edit since: what the bench holds is not this page's, so it is not taken up.
    if (gen !== entryGen || entry !== ENTRY || take !== PLAN || sent !== JSON.stringify(cmd("plan.get", { name: take }))) {
      tell(await endShare({ epoch: r.epoch }, "Not shared: the page moved on while the take was on its way."));
      return;
    }
    try { cmd("plan.set", { name: take, plan: { ...doc, kind: "take/1" } }); } // the log starts again, as the agent's will
    catch (e) { throw new Error(await endShare({ epoch: r.epoch }, e.message)); }
    LINK = { take, epoch: r.epoch, after: 0, rev: 0, gen, quit: new AbortController() };
  } finally { sharing = false; }
  updateShare();
  say(`Sharing ${take} with an agent. Its edits will be heard here.`);
  pollLink(LINK);
}
// A reload runs beside the loop, which keeps reading, so a stop is heard while one is loading.
async function pollLink(me) {
  let away = false;
  while (LINK === me && me.gen === entryGen) {
    let j;
    try {
      // The bench holds a request 20 s; after a silence, ask for an answer at once.
      const r = await fetch(`link/log?epoch=${me.epoch}&after=${me.after}&wait=${away ? 0 : 20}`, { cache: "no-store", signal: AbortSignal.any([me.quit.signal, AbortSignal.timeout(30000)]) });
      if (!r.ok) throw new Error(r.status);
      j = await r.json();
    } catch {
      if (LINK !== me) return;
      if (!away) tell("The bench is not answering.");
      away = true;
      await new Promise((r) => setTimeout(r, 2000));
      continue;
    }
    if (LINK !== me) return;
    if (j.epoch !== me.epoch) { LINK = null; updateShare(); tell(`${away ? "The bench is answering again. " : ""}The share ended or a new take was shared; this one is no longer shared.`); return; }
    let changed = false, words = away ? ["The bench is answering again."] : [];
    away = false;
    for (const e of j.entries) {
      me.after = Math.max(me.after, e.seq);
      if (e.kind === "stop") { stopPlayer(); words.push(`Stopped by the ${e.by === "agent" ? "agent" : "person"}.`); continue; }
      try { const r = JSON.parse(SESS.apply_relayed(JSON.stringify(e))); me.rev = r.rev; changed = true; words.push(`${e.by === "agent" ? "The agent" : "You"} ${e.kind === "undo" ? "undid a change" : "changed the take"}: rev ${r.rev}.`); }
      catch (err) { let why = err.message; try { why = JSON.parse(err.message).message; } catch { /* plain text */ } words.push(`An edit was refused: ${why}`); }
    }
    if (changed && PLAN === me.take) holdPlan(PLAN, true).catch((e) => tell(`The take could not be reloaded: ${e.message}`));
    if (words.length) { updateShare(); renderDesk(); tell(words.join(" ")); }
  }
}
$("share").addEventListener("click", () => toggleShare().catch((e) => tell(`Could not share: ${e.message}`)));

// ---- 9. Hooks for the headless test ------------------------------------------------------
function deepEqual(a, b, path = "", diffs = []) {
  if (diffs.length > 5) return diffs;
  if (typeof a === "number" && typeof b === "number") { if (!(a === b || (Number.isNaN(a) && Number.isNaN(b)))) diffs.push(`${path}: ${a} vs ${b}`); }
  else if (Array.isArray(a) !== Array.isArray(b)) diffs.push(`${path}: array vs object`);
  else if (Array.isArray(a) && Array.isArray(b)) { if (a.length !== b.length) diffs.push(`${path}: length ${a.length} vs ${b.length}`); else a.forEach((x, i) => deepEqual(x, b[i], `${path}[${i}]`, diffs)); }
  else if (a && b && typeof a === "object") { for (const k of new Set([...Object.keys(a), ...Object.keys(b)])) deepEqual(a[k], b[k], `${path}.${k}`, diffs); }
  else if (a !== b) diffs.push(`${path}: ${JSON.stringify(a)} vs ${JSON.stringify(b)}`);
  return diffs;
}
Object.assign(window.__sg, {
  state: () => ({ entry: ENTRY?.id, plan: PLAN, bar: lastBar, label: SCORE?.bars[lastBar]?.label, marks: marks.length, voices: SCORE?.voices.length, bar_voices: SCORE?.bar_voices ? SCORE.bar_voices[1] : SCORE?.voices.length, cursor: lastCursor, tab: TABS.find((n) => !$(`panel-${n}`).hidden) }),
  marks: () => marks.map((m) => ({ ...m })),
  views: () => VIEWS.map((v) => ({ id: v.id, linked: v.linked, svg: !!v.fig.querySelector(".chart svg"), table: !!v.fig.querySelector("table"), words: v.fig.querySelector("figcaption").textContent })),
  // Every plan's score.build here against the CLI's (web/data/cli/<entry>__<plan>.json).
  parity: async () => {
    const out = {};
    for (const p of ENTRY.plans || []) {
      const cli = await fetch(`data/cli/${ENTRY.id}__${p.name}.json`).then((r) => (r.ok ? r.json() : null)).catch(() => null);
      const here = cmd("score.build", { plan: p.name });
      out[p.name] = cli ? (deepEqual(here, cli).length ? deepEqual(here, cli) : "identical") : "no CLI score to compare";
    }
    return out;
  },
  renderOffline: async (chunk = 4 << 20) => {
    const t = performance.now();
    const buf = await renderOffline(SCORE, ASSETS, RENDER_SPEC);
    const bytes = wav16(buf);
    diag.timings_ms.offline_render = Math.round(performance.now() - t);
    const parts = [];
    for (let i = 0; i < bytes.length; i += chunk) {
      let s = ""; const sub = bytes.subarray(i, i + chunk);
      for (let j = 0; j < sub.length; j += 0x8000) s += String.fromCharCode.apply(null, sub.subarray(j, j + 0x8000));
      parts.push(btoa(s));
    }
    window.__sg.wavParts = parts;
    return parts.length;
  },
  link: () => ({ ok: LINK_OK, shared: LINK ? { take: LINK.take, rev: LINK.rev, after: LINK.after } : null, playing: !!PLAYER?.playing }),
  share: () => toggleShare(),
  notesOf: (track) => (SCORE?.notes || []).filter((n) => n.track === track).map((n) => n.vel * (n.gain ?? 1)), // heard level
  desk: (ops) => deskEdit(ops, "test edit"),
  deskUndo: () => deskUndo(),
  ab: () => toggleAB(),
  noteVels: () => (SCORE?.notes || []).map((n) => n.vel * (n.gain ?? 1)),
  scheduledKinds: () => {
    const k = {}, pv = new Map();
    for (const n of SCORE?.notes || []) { k[n.kind] = (k[n.kind] || 0) + 1; (pv.get(n.voice) || pv.set(n.voice, new Set()).get(n.voice)).add(n.pan); }
    return { kinds: k, pans: [...new Set((SCORE?.notes || []).map((n) => n.pan))].length, sounding: pv.size, one_pan: [...pv.values()].every((x) => x.size === 1) };
  },
});

boot();
