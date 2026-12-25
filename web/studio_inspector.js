// The Inspector tab: every field of the open take in schema-ordered tables, searchable and
// edited in place via edit(). Does nothing while #panel-inspector is hidden; fetches
// take.schema once; patches rows in place so Tab focus never jumps during change.
import { PHONE } from "./phone_query.js";
import { el } from "./studio_ui.js";
import { $, cmd, S, say, toast } from "./studio_state.js";
import { edit } from "./studio_edits.js";
import { renderAll } from "./studio_render.js";

// ---- Schema cache ------------------------------------------------------------------------
let SCHEMA = null;
function getSchema() {
  if (SCHEMA) return SCHEMA;
  const raw = cmd("take.schema", {}), root = { row: null, children: new Map(), wild: null };
  for (let i = 0; i < raw.rows.length; i++) {
    const r = raw.rows[i];
    let cur = root;
    for (const seg of r.path.slice(1).split("/")) {
      if (seg === "*") cur = (cur.wild ||= { row: null, children: new Map(), wild: null });
      else {
        let next = cur.children.get(seg);
        if (!next) { next = { row: null, children: new Map(), wild: null }; cur.children.set(seg, next); }
        cur = next;
      }
    }
    cur.row = { ...r, order: i };
  }
  return (SCHEMA = { parts: raw.parts, root });
}

// ---- Model: walk plan.get in schema order ------------------------------------------------
const isPlain = (v) => v === null || typeof v !== "object";
const isPlainList = (v) => Array.isArray(v) && (v.length === 0 || v.every(isPlain));
const isEmptyObj = (v) => v !== null && typeof v === "object" && !Array.isArray(v) && Object.keys(v).length === 0;
const isLeaf = (v) => isPlain(v) || isPlainList(v) || isEmptyObj(v);
const escPtr = (s) => String(s).replace(/~/g, "~0").replace(/\//g, "~1");
const cap = (s) => (s ? s[0].toUpperCase() + s.slice(1) : "");

function sameVal(a, b) {
  if (Object.is(a, b)) return true;
  if (Array.isArray(a) && Array.isArray(b)) return a.length === b.length && a.every((x, i) => Object.is(x, b[i]));
  return isEmptyObj(a) && isEmptyObj(b);
}

function hasDistinctIds(arr) {
  const seen = new Set();
  for (const x of arr) {
    if (!x || typeof x !== "object" || Array.isArray(x) || typeof x.id !== "string" || !x.id || seen.has(x.id)) return false;
    seen.add(x.id);
  }
  return arr.length > 0;
}

function keysInOrder(obj, node) {
  const out = [], seen = new Set();
  if (node) for (const k of node.children.keys()) if (Object.hasOwn(obj, k)) { out.push(k); seen.add(k); }
  for (const k of Object.keys(obj)) if (!seen.has(k)) out.push(k);
  return out;
}

function summaryFor(item, idx, itemLabel, nested) {
  const name = typeof item.name === "string" && item.name ? item.name : "";
  const id = typeof item.id === "string" && item.id ? item.id : "";
  const op = typeof item.op === "string" && item.op ? item.op : "";
  const base = name && id && name !== id ? `${name} (${id})`
    : name || id || `${cap(itemLabel || "item")} ${idx + 1}${op ? `: ${op}` : ""}`;
  return nested && (name || id) && itemLabel ? `${cap(itemLabel)}: ${base}` : base;
}

// A list reads "0 2 4 7 9". Where a value holds a space itself (a step label with a time of day),
// commas alone separate the values, on the page and when it is read back.
const spaced = (list) => list.some((x) => typeof x === "string" && /\s/.test(x));
function formatText(val) {
  if (val === null) return "none";
  if (Array.isArray(val)) return val.length ? val.map((x) => (x === null ? "none" : String(x))).join(spaced(val) ? ", " : " ") : "none";
  return typeof val === "object" ? "none" : String(val);
}

// A shaper reads its source's own variables, which are not the take's fields.
const SHAPER_VAR = /^\/shapers\/\*\/(fields\/\*\/)?(time_)?variable$/;
const shaperOf = (path) => { const k = path.split("/")[2], xs = S.DOC?.shapers || []; return k?.[0] === "@" ? xs.find((x) => `@${escPtr(x.id)}` === k) : xs[Number(k)]; };
const sourceOf = (x) => (S.PACK || []).find((q) => q.descriptor.id === x?.source)?.descriptor;

function controlKindOf(val, r, path) {
  if (r?.read_only) return "ro";
  if (val === null || isEmptyObj(val)) return "empty";
  // A list that a line of text cannot carry back whole (a null, an empty text, a comma) is shown only.
  if (Array.isArray(val)) return val.length && !val.some((x) => x === null || x === "" || String(x).includes(",")) ? "list" : "empty";
  const k = r?.kind;
  if (SHAPER_VAR.test(r?.path) && sourceOf(shaperOf(path))) return "variable";
  if (r?.path === "/shapers/*/source") return "source";
  if (k === "choice" || k === "switch" || k === "number" || k === "whole" || k === "field" || k === "step") return k;
  if (k === "id" && r.label === "instrument" && r.path.endsWith("/kind")) return "instrument";
  if (k === "id" && r.label === "layer" && r.path === "/tracks/*/layer") return "layer";
  return "text";
}

function makeRowSpec(path, val, node, row, label, elName, elText) {
  const ariaLabel = !elName || elName.toLowerCase() === label.toLowerCase() ? cap(label) : `${elName}, ${label}`;
  return { path, val, node, row, label, elName, ariaLabel, hay: `${label} ${path} ${elName} ${elText}`.toLowerCase(), ckind: controlKindOf(val, row, path) };
}

function walkKeys(obj, basePath, node, prefix, scopeNames, elText, rows, groups, nested) {
  for (const k of keysInOrder(obj, node)) {
    const childNode = node?.children.get(k) || node?.wild || null;
    const isWildKey = !node?.children.has(k) && !!node?.wild;
    const childPath = `${basePath}/${escPtr(k)}`, childVal = obj[k];
    if (isWildKey && isLeaf(childVal)) {
      const cr = childNode?.row || null;
      const base = cr?.label ? `${cr.label}, ${k}` : k;
      const label = prefix.length ? `${prefix.join(", ")}, ${base}` : base;
      rows.push(makeRowSpec(childPath, childVal, childNode, cr, label, scopeNames.join(", "), elText));
    } else {
      collectInto(childVal, childPath, childNode, prefix, scopeNames, elText, rows, groups, nested);
    }
  }
}

// Plain leaves go into `rows`, elements of object lists into `groups`, both in schema order.
function collectInto(val, path, node, prefix, scopeNames, elText, rows, groups, nested) {
  if (isLeaf(val)) {
    const r = node?.row || null, leaf = r?.label || path.slice(path.lastIndexOf("/") + 1);
    rows.push(makeRowSpec(path, val, node, r, prefix.length ? `${prefix.join(", ")}, ${leaf}` : leaf, scopeNames.join(", "), elText));
    return;
  }
  if (Array.isArray(val)) {
    const itemNode = node?.wild || null, itemLabel = itemNode?.row?.label || "";
    if (val.every((x) => x !== null && typeof x === "object" && !Array.isArray(x))) {
      const byId = hasDistinctIds(val);
      for (let i = 0; i < val.length; i++) {
        const item = val[i], itemPath = `${path}/${byId ? `@${escPtr(item.id)}` : i}`;
        const who = (typeof item.name === "string" && item.name) || (typeof item.id === "string" && item.id) || `${itemLabel || "item"} ${i + 1}`;
        const gRows = [], gGroups = [];
        walkKeys(item, itemPath, itemNode, [], [...scopeNames, who], `${elText} ${who} ${typeof item.id === "string" ? item.id : ""}`.trim(), gRows, gGroups, true);
        groups.push({ path: itemPath, summary: summaryFor(item, i, itemLabel, nested), item, kind: path === "/layers" ? "layer" : path === "/tracks" ? "track" : null, rows: gRows, groups: gGroups });
      }
      return;
    }
    // List of plain lists (e.g. drawn points [step, value]): each element is one leaf row.
    const nextPrefix = node?.row?.label ? [...prefix, node.row.label] : prefix;
    for (let i = 0; i < val.length; i++) {
      const r = itemNode?.row || null, leaf = `${r?.label || "item"} ${i + 1}`;
      rows.push(makeRowSpec(`${path}/${i}`, val[i], itemNode, r, nextPrefix.length ? `${nextPrefix.join(", ")}, ${leaf}` : leaf, scopeNames.join(", "), elText));
    }
    return;
  }
  const nextPrefix = node?.row?.label ? [...prefix, node.row.label] : prefix;
  walkKeys(val, path, node, nextPrefix, scopeNames, elText, rows, groups, nested);
}

function buildModel(doc, sch) {
  const parts = [];
  for (const part of [...sch.parts, ...Object.keys(doc).filter((k) => !sch.parts.includes(k))]) {
    if (!Object.hasOwn(doc, part)) continue;
    const node = sch.root.children.get(part) || null, title = cap(node?.row?.label || part);
    const val = doc[part], rows = [], groups = [], partPath = `/${escPtr(part)}`;
    if (isLeaf(val)) collectInto(val, partPath, node, [], [title], part, rows, groups, false);
    else if (Array.isArray(val)) collectInto(val, partPath, node, [], [], part, rows, groups, false);
    else walkKeys(val, partPath, node, [], [title], part, rows, groups, true);
    parts.push({ part, title, rows, groups });
  }
  return parts;
}

function flattenModel(parts) {
  const rows = [], groups = [], sig = [];
  const walk = (g) => {
    groups.push(g); sig.push(`G:${g.path}`);
    for (const r of g.rows) { rows.push(r); sig.push(`R:${r.path}:${r.ckind}`); }
    for (const sub of g.groups) walk(sub);
  };
  for (const p of parts) {
    sig.push(`P:${p.part}`);
    for (const r of p.rows) { rows.push(r); sig.push(`R:${r.path}:${r.ckind}`); }
    for (const g of p.groups) walk(g);
  }
  return { rows, groups, sig: sig.join("\n") };
}

// ---- Parsing & validation ----------------------------------------------------------------
function parseNumber(raw, badInput, kind, range) {
  if (badInput) return { error: "Not a number." };
  const s = String(raw).trim();
  if (!s) return { error: "Enter a number." };
  const n = Number(s);
  if (!Number.isFinite(n)) return { error: "Not a number." };
  if (kind === "whole" && !Number.isInteger(n)) return { error: "Must be a whole number." };
  if (range && (n < range[0] || n > range[1])) return { error: `Must be between ${range[0]} and ${range[1]}.` };
  return { value: Object.is(n, -0) ? 0 : n };
}

function parseList(raw, node, was) {
  // Numbers part at a space or a comma. Words part at commas alone where there is one: a word may hold a space.
  const words = !["number", "whole"].includes((node?.wild || node?.children.get("0"))?.row?.kind);
  const tokens = raw.split(spaced(was) || (words && raw.includes(",")) ? "," : /[\s,]+/).map((t) => t.trim()).filter(Boolean), out = [];
  for (let i = 0; i < tokens.length; i++) {
    const tok = tokens[i], itemRow = node?.wild?.row || node?.children.get(String(i))?.row || null, k = itemRow?.kind;
    if (k === "number" || k === "whole") {
      const p = parseNumber(tok, false, k, itemRow.range);
      if (p.error) return { error: `${tok}: ${p.error[0].toLowerCase()}${p.error.slice(1)}` };
      out.push(p.value);
    } else if (k === "switch") {
      if (tok === "true" || tok === "false") out.push(tok === "true");
      else return { error: `${tok}: must be true or false.` };
    } else if (k === "choice" && itemRow.choices?.length) {
      if (!itemRow.choices.includes(tok)) return { error: `${tok}: must be one of ${itemRow.choices.join(", ")}.` };
      out.push(tok);
    } else out.push(tok);
  }
  return { value: out };
}

// ---- Show in studio ----------------------------------------------------------------------
function openStudioFor(phPanel, needLeft) {
  if (PHONE.matches) {
    document.querySelector(`#phnav [data-ph="${phPanel}"]`)?.click();
    if (phPanel === "tracks" && document.body.dataset.sub !== "lanes") document.querySelector('#phsub [data-sub="lanes"]')?.click();
  } else {
    if (document.body.classList.contains("dockwide")) $("dockwide")?.click();
    if (needLeft && document.body.classList.contains("fit")) $("fittracks")?.click();
    $("tab-studio")?.click();
  }
}

function focusSelectedLayer() {
  $("layers")?.closest("[data-fold].folded")?.querySelector(".foldbtn")?.click();
  const btn = document.querySelector("#layers .layer.sel button.name");
  btn?.scrollIntoView({ block: "nearest" });
  btn?.focus();
}

function showInStudio(kind, item) {
  const id = item?.id;
  if (!id) return;
  if (kind === "layer") {
    S.selLayer = id;
    const tr = (S.DOC.tracks || []).find((t) => t.layer === id);
    if (tr) S.selTrack = tr.id;
    openStudioFor("data", true);
    renderAll();
    focusSelectedLayer();
  } else if (kind === "track") {
    if (new Set((S.SCORE?.tracks || []).map((t) => t.id)).has(id)) {
      S.selTrack = id;
      if (item.layer) S.selLayer = item.layer;
      openStudioFor("tracks", false);
      renderAll();
      const btn = [...($("tracks")?.querySelectorAll(".track") || [])].find((r) => r.dataset.id === id)?.querySelector("button.tname");
      btn?.scrollIntoView({ block: "nearest" });
      btn?.focus();
    } else if (item.layer) {
      S.selLayer = item.layer;
      openStudioFor("data", true);
      renderAll();
      focusSelectedLayer();
      toast(`${item.name || id} is not in Tracks because its layer is unloaded.`);
    } else {
      openStudioFor("tracks", false);
      toast(`${item.name || id} is not in Tracks.`);
    }
  }
}

// ---- Option builders & shared datalist ---------------------------------------------------
function fillSelect(sel, opts, cur, labels = {}) {
  sel.replaceChildren(...opts.map(([v, label]) => new Option(label, v)));
  if (cur != null && !opts.some(([v]) => v === String(cur))) {
    sel.append(new Option(labels[cur]?.label || String(cur), String(cur)));
  }
  sel.value = cur == null ? "" : String(cur);
}

// A select's [value, label] pairs, and whether to draw it again: only when they or its value changed.
function optionsOf(spec, opts) {
  const k = spec.ckind;
  if (k === "choice") return (spec.row?.choices || []).map((c) => [c, c]);
  if (k === "variable") {
    const dims = spec.path.endsWith("/time_variable") ? 1 : 2;
    return Object.entries(sourceOf(shaperOf(spec.path))?.variables || {}).filter(([, m]) => m.dims?.length === dims).map(([v]) => [v, v]);
  }
  return opts[k];
}
const SELECTS = new Set(["choice", "field", "layer", "instrument", "variable", "source"]);
function syncSelect(it, opts) {
  const list = optionsOf(it.spec, opts), sig = `${it.spec.val}\n${list.map(([v, l]) => `${v}=${l}`).join("\n")}`;
  if (sig === it.osig) { syncControlValue(it); return; }
  it.osig = sig;
  fillSelect(it.ctrl, list, it.spec.val, it.spec.ckind === "instrument" ? S.VOICES?.voices : {});
}
const fieldOptions = () => (S.FIELD_LIST || []).map((f) => [f.name, f.name]);
const layerOptions = () => (S.DOC?.layers || []).map((l) => [l.id, l.name && l.name !== l.id ? `${l.name} (${l.id})` : l.id]);
const instrumentOptions = () => { const vs = S.VOICES?.voices || {}; return Object.keys(S.RENDER?.shared?.kinds || {}).map((k) => [k, vs[k]?.label || k]); };

function syncStepsDatalist() {
  const dl = $("inspsteps"), bars = S.SCORE?.bars || [];
  const bsig = `${S.entryGen}:${S.TAKE}:${bars.length}:${bars[0]?.label || ""}:${bars.at(-1)?.label || ""}`;
  if (!dl || bsig === ST.barsSig) return;
  ST.barsSig = bsig;
  const frag = document.createDocumentFragment();
  for (const b of bars) { const o = document.createElement("option"); o.value = b.label; frag.append(o); }
  dl.replaceChildren(frag);
}

// ---- State, search & refusals ------------------------------------------------------------
const ST = {
  built: false, takeKey: "", sig: "", barsSig: "", refSeq: 0,
  openGroups: new Set(), preSearchOpen: null, searching: false,
  items: [], rowMap: new Map(), groupMap: new Map(), tables: [], details: [], sections: [],
};

function ensureShell() {
  if (ST.built) return;
  ST.built = true;
  const search = el("input", { id: "inspsearch", type: "search", autocomplete: "off", spellcheck: false });
  const bar = el("div", { className: "inspbar" },
    el("h2", { id: "insp-h", textContent: "Inspector" }),
    el("label", { htmlFor: "inspsearch", textContent: "Find a field" }),
    search, el("span", { id: "inspcount", className: "mute small" }));
  $("panel-inspector").replaceChildren(bar, el("datalist", { id: "inspsteps" }), el("div", { id: "inspbody", className: "inspbody" }));
  // Said once typing stops, not at each letter.
  let sayT = 0;
  search.addEventListener("input", () => { applySearch(); clearTimeout(sayT); if (search.value.trim()) sayT = setTimeout(() => say($("inspcount").textContent), 700); });
  search.addEventListener("search", applySearch);
  search.addEventListener("keydown", (e) => {
    if (e.key === "Escape" && search.value) { e.preventDefault(); e.stopPropagation(); search.value = ""; applySearch(); }
  });
}

function applySearch() {
  const search = $("inspsearch"), count = $("inspcount");
  if (!search || !count) return;
  const words = search.value.trim().toLowerCase().split(/\s+/).filter(Boolean), total = ST.items.length;
  if (!words.length) {
    if (ST.searching) {
      ST.searching = false;
      for (const it of ST.items) it.tr.hidden = false;
      for (const t of ST.tables) t.hidden = false;
      for (const s of ST.sections) s.hidden = false;
      for (const d of ST.details) { d.hidden = false; d.open = (ST.preSearchOpen || ST.openGroups).has(d.dataset.group); }
      ST.preSearchOpen = null;
    }
    count.textContent = `${total} ${total === 1 ? "field" : "fields"}`;
    return;
  }
  if (!ST.searching) {
    ST.searching = true;
    ST.preSearchOpen ||= new Set(ST.details.filter((d) => d.open).map((d) => d.dataset.group));
  }
  let shown = 0;
  const visT = new Set(), visD = new Set(), visS = new Set();
  for (const it of ST.items) {
    const ok = words.every((w) => it.spec.hay.includes(w));
    it.tr.hidden = !ok;
    if (ok) { shown++; visT.add(it.table); visS.add(it.section); for (const d of it.details) visD.add(d); }
  }
  for (const t of ST.tables) t.hidden = !visT.has(t);
  for (const d of ST.details) { const ok = visD.has(d); d.hidden = !ok; if (ok) d.open = true; }
  for (const s of ST.sections) s.hidden = !visS.has(s);
  count.textContent = `${shown} of ${total} ${total === 1 ? "field" : "fields"}`;
}

function clearRefusal(it) {
  if (!it.refEl) return;
  it.refEl.remove(); it.refEl = null;
  it.ctrl?.removeAttribute("aria-describedby");
  it.ctrl?.removeAttribute("aria-invalid");
}

function syncControlValue(it) {
  const { ctrl, spec } = it;
  if (!ctrl) return;
  if (spec.ckind === "switch") { const want = Boolean(spec.val); if (ctrl.checked !== want) ctrl.checked = want; }
  else {
    const want = spec.ckind === "list" ? formatText(spec.val) : String(spec.val);
    if (ctrl.value !== want || ctrl.validity?.badInput) ctrl.value = want;
  }
}

function showRefusal(it, reason, logIt) {
  const msg = String(reason || "Not changed.");
  if (!it.refEl) { it.refEl = el("span", { id: `insp-ref-${++ST.refSeq}`, className: "irefused", textContent: msg }); it.ival.append(it.refEl); }
  else it.refEl.textContent = msg;
  if (it.ctrl) { it.ctrl.setAttribute("aria-describedby", it.refEl.id); it.ctrl.setAttribute("aria-invalid", "true"); }
  syncControlValue(it);
  if (logIt) toast(`Not changed: ${msg}`, 6000);
}

function commitItem(it) {
  if (ST.rowMap.get(it.spec.path) !== it) return; // a cell of an earlier drawing: another take may be open
  const { ctrl, spec } = it;
  let next;
  if (spec.ckind === "switch") next = ctrl.checked;
  else if (spec.ckind === "number" || spec.ckind === "whole") {
    const p = parseNumber(ctrl.value, !!ctrl.validity?.badInput, spec.ckind, spec.row?.range);
    if (p.error) { showRefusal(it, p.error, true); return; }
    next = p.value;
  } else if (spec.ckind === "list") {
    const p = parseList(ctrl.value, spec.node, spec.val);
    if (p.error) { showRefusal(it, p.error, true); return; }
    next = p.value;
  } else next = ctrl.value;
  if (sameVal(next, spec.val)) { clearRefusal(it); syncControlValue(it); return; }
  const display = typeof next === "boolean" ? (next ? "on" : "off") : formatText(next);
  const ok = edit([{ op: "replace", path: spec.path, value: next }], `${spec.ariaLabel}: ${display}`);
  const live = ST.rowMap.get(spec.path) || it;
  if (ok) clearRefusal(live);
  else showRefusal(live, S.lastEditError || "Not changed.", false);
}

// ---- Controls, tables & groups -----------------------------------------------------------
function buildControl(spec) {
  const k = spec.ckind;
  let ctrl;
  if (SELECTS.has(k)) ctrl = el("select"); // filled by syncSelect
  else if (k === "switch") {
    ctrl = el("input", { type: "checkbox", checked: Boolean(spec.val) });
  } else if (k === "number" || k === "whole") {
    ctrl = el("input", { type: "number", step: k === "whole" ? "1" : "any", value: String(spec.val) });
    if (spec.row?.range) { ctrl.min = String(spec.row.range[0]); ctrl.max = String(spec.row.range[1]); }
  } else {
    ctrl = el("input", { type: "text", value: k === "list" ? formatText(spec.val) : String(spec.val), autocomplete: "off", spellcheck: false });
    if (k === "step") ctrl.setAttribute("list", "inspsteps");
  }
  ctrl.setAttribute("aria-label", spec.ariaLabel);
  return ctrl;
}

function makeTable(rows, section, detailsChain, opts) {
  const tbody = el("tbody");
  const table = el("table", { className: "insptab" },
    el("thead", {}, el("tr", {}, el("th", { scope: "col", textContent: "Name" }), el("th", { scope: "col", textContent: "Value" }), el("th", { scope: "col", textContent: "Path" }))),
    tbody);
  ST.tables.push(table);
  for (const spec of rows) {
    const ival = el("td", { className: "ival" });
    let ctrl = null, textEl = null;
    if (spec.ckind === "ro" || spec.ckind === "empty") {
      textEl = el("span", { className: "itext", textContent: formatText(spec.val) });
      ival.append(textEl);
      if (spec.ckind === "ro" && spec.row?.read_only) ival.append(el("span", { className: "iwhy", textContent: spec.row.read_only }));
    } else ival.append((ctrl = buildControl(spec)));
    const tr = el("tr", { "data-path": spec.path }, el("th", { scope: "row", textContent: spec.label }), ival, el("td", { className: "ipath mono", textContent: spec.path }));
    tbody.append(tr);
    const it = { tr, ival, ctrl, textEl, refEl: null, spec, table, details: detailsChain, section };
    if (ctrl) {
      if (SELECTS.has(spec.ckind)) syncSelect(it, opts);
      ctrl.addEventListener("change", () => commitItem(it));
      if (ctrl.tagName === "INPUT" && ctrl.type !== "checkbox") ctrl.addEventListener("keydown", (e) => { if (e.key === "Enter") { e.preventDefault(); commitItem(it); } });
    }
    ST.items.push(it); ST.rowMap.set(spec.path, it);
  }
  return table;
}

function makeGroup(g, section, detailsChain, openSet, opts) {
  const d = el("details", { className: "inspgrp", "data-group": g.path, open: openSet.has(g.path) });
  const sum = el("summary", { textContent: g.summary });
  d.append(sum);
  d.addEventListener("toggle", () => { if (!ST.searching) { if (d.open) ST.openGroups.add(g.path); else ST.openGroups.delete(g.path); } });
  ST.details.push(d);
  const gRec = { details: d, summaryEl: sum, item: g.item, showBtn: null };
  ST.groupMap.set(g.path, gRec);
  if (g.kind === "layer" || g.kind === "track") {
    const btn = el("button", { type: "button", className: "ishow", textContent: "Show in studio", title: `Show ${g.summary} in the Studio tab` });
    btn.setAttribute("aria-label", `Show in studio: ${g.summary}`);
    btn.addEventListener("click", () => showInStudio(g.kind, gRec.item));
    gRec.showBtn = btn;
    d.append(el("div", { className: "iacts" }, btn));
  }
  const chain = [...detailsChain, d];
  if (g.rows.length) d.append(makeTable(g.rows, section, chain, opts));
  for (const sub of g.groups) d.append(makeGroup(sub, section, chain, openSet, opts));
  return d;
}

// ---- Patch vs rebuild --------------------------------------------------------------------
function captureFocus() {
  const body = $("inspbody"), a = document.activeElement;
  if (!body || !a || !body.contains(a)) return null;
  const tr = a.closest("tr[data-path]");
  if (tr) return { type: "row", path: tr.dataset.path };
  const d = a.closest("details[data-group]");
  if (d && a.tagName === "SUMMARY") return { type: "summary", group: d.dataset.group };
  if (d && a.classList.contains("ishow")) return { type: "show", group: d.dataset.group };
  return null;
}

function restoreInspectorFocus(f) {
  if (!f) return;
  const target = f.type === "row" ? ST.rowMap.get(f.path)?.ctrl : f.type === "summary" ? ST.groupMap.get(f.group)?.summaryEl : ST.groupMap.get(f.group)?.showBtn;
  target?.focus({ preventScroll: true });
}

function patchInPlace(flat, opts) {
  for (const g of flat.groups) {
    const rec = ST.groupMap.get(g.path);
    if (!rec) continue;
    rec.item = g.item;
    if (rec.summaryEl.textContent !== g.summary) rec.summaryEl.textContent = g.summary;
    if (rec.showBtn) { rec.showBtn.title = `Show ${g.summary} in the Studio tab`; rec.showBtn.setAttribute("aria-label", `Show in studio: ${g.summary}`); }
  }
  let hayChanged = false;
  for (const spec of flat.rows) {
    const it = ST.rowMap.get(spec.path);
    if (!it) continue;
    const prev = it.spec; it.spec = spec;
    if (prev.hay !== spec.hay) hayChanged = true;
    if (it.ctrl) {
      if (prev.ariaLabel !== spec.ariaLabel) it.ctrl.setAttribute("aria-label", spec.ariaLabel);
      if (SELECTS.has(spec.ckind)) syncSelect(it, opts);
      else syncControlValue(it);
      if (!sameVal(prev.val, spec.val)) clearRefusal(it);
    } else if (it.textEl) {
      const txt = formatText(spec.val);
      if (it.textEl.textContent !== txt) it.textEl.textContent = txt;
    }
  }
  if (ST.searching && hayChanged) applySearch();
}

export function renderInspector() {
  if (!S.DOC) return;
  ensureShell();
  syncStepsDatalist();
  const key = `${S.entryGen}:${S.TAKE}`, takeChanged = key !== ST.takeKey;
  if (takeChanged) {
    ST.takeKey = key; ST.sig = ""; ST.openGroups.clear(); ST.preSearchOpen = null; ST.searching = false;
    const s = $("inspsearch"); if (s) s.value = "";
  }
  const parts = buildModel(S.DOC, getSchema()), flat = flattenModel(parts);
  const opts = { field: fieldOptions(), layer: layerOptions(), instrument: instrumentOptions(), source: (S.PACK || []).map((q) => [q.descriptor.id, q.descriptor.id]) };

  // Patch in place when the set of rows and control kinds is unchanged, so Tab focus never jumps.
  if (!takeChanged && flat.sig === ST.sig) { patchInPlace(flat, opts); return; }

  // Full rebuild: keep open details, search, scroll place, and focus on the same data-path.
  const panel = $("panel-inspector"), panels = document.querySelector(".panels");
  const scrollPanel = panel.scrollTop, scrollPanels = panels?.scrollTop || 0, scrollWin = window.scrollY;
  const focus = takeChanged ? null : captureFocus();
  if (!takeChanged && !ST.searching) ST.openGroups = new Set(ST.details.filter((d) => d.open).map((d) => d.dataset.group));
  const openSet = ST.searching && ST.preSearchOpen ? ST.preSearchOpen : ST.openGroups;

  ST.sig = flat.sig;
  ST.items = []; ST.rowMap = new Map(); ST.groupMap = new Map(); ST.tables = []; ST.details = []; ST.sections = [];

  const frag = document.createDocumentFragment();
  for (const p of parts) {
    const sec = el("section", { className: "inspsec", "data-part": p.part }, el("h3", { textContent: p.title }));
    ST.sections.push(sec);
    if (p.rows.length) sec.append(makeTable(p.rows, sec, [], opts));
    for (const g of p.groups) sec.append(makeGroup(g, sec, [], openSet, opts));
    frag.append(sec);
  }
  $("inspbody").replaceChildren(frag);
  if (ST.searching) { ST.searching = false; applySearch(); } else applySearch();
  panel.scrollTop = scrollPanel;
  if (panels) panels.scrollTop = scrollPanels;
  if (scrollWin) window.scrollTo(0, scrollWin);
  restoreInspectorFocus(focus);
}
