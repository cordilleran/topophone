// The studio: About and recode (0.4.5 R3a), a card for each imported source in the Sources tab.
// It edits what the source says of itself (units, what a larger number means, the statistic) in
// the import's kept answers and runs table.source again on the kept table (the pack's `tables`).
// Values do not change. The id holds (own.js keepId), so every shaper still finds its source;
// the meaning hash changes, so a take saved before is refused until it is saved again. Atomic:
// the new source and every take of the session are built in a scratch session first, and a
// refusal leaves the old source in place, in words. Values hidden: no text of the table shows.
import { WasmSession } from "./pkg/sg_web.js";
import { STATS, WAYS } from "./import.js";
import { ownEntry } from "./own.js";
import { stage } from "./sources.js";
import { el } from "./studio_ui.js";
import { $, blind, cmd, S, say, toast } from "./studio_state.js";
import { DRAFT_PLANS } from "./studio_edits.js";
import { holdTake, openEntry } from "./studio_playback.js";

export const NOT_KEPT_TABLE = "This source cannot be recoded: its table was not kept.";
export const RECODE_WARN = "This changes what the source says of itself. Takes saved on it are stamped again when you save.";
// A source an import made: its value variables carry the import's note.
export const isImported = (r) => Object.values(r?.descriptor?.variables || {}).some((v) => v.attributes?.import != null);
// The kept table and answers of an own source: tables[k] is the table imports[k] answered.
export function keptImport(entry, id) {
  const tables = entry?.tables || [], k = tables.findIndex((t) => t.id === id);
  if (k < 0 || tables.length !== (entry.imports || []).length) return null;
  return { k, table: tables[k], answers: entry.imports[k] };
}
const words = (e) => { let m = String(e?.message ?? e); try { const x = JSON.parse(m); m = x.message; } catch (_) { /* plain */ } return m; };
const KEYS = ["units", "direction", "statistic"];
// What a value's answers fix: rows combined make their own statistic, and a count of rows is in
// rows and has no "larger means" (the engine says so, import.rs). Those are said, never edited.
export const fixedKeys = (v) => (v.combine === "count" ? ["statistic", "units", "direction"] : v.combine ? ["statistic"] : []);
// Where a recode would change what is under a source, in words, or "": the time axis, the sites,
// the variables' shapes and every array (values, gaps and flags), bit for bit. A recode changes
// only what the source says of itself; a table that is not the one its answers were for is refused.
export function valuesMoved(a, b) {
  const s = JSON.stringify, da = a.descriptor, db = b.descriptor, va = da.variables || {}, vb = db.variables || {};
  if (s(da.dims) !== s(db.dims)) return "its size";
  if (s(da.sites) !== s(db.sites)) return "its sites";
  if (s(va.time) !== s(vb.time)) return "its time axis";
  const names = (o) => Object.keys(o).sort().join(" ");
  if (names(va) !== names(vb) || names(a.arrays || {}) !== names(b.arrays || {})) return "its variables";
  for (const k of Object.keys(va)) if (s(va[k].dims) !== s(vb[k].dims) || va[k].dtype !== vb[k].dtype) return `the shape of ${k}`;
  for (const k of Object.keys(a.arrays || {})) if (s(a.arrays[k]) !== s(b.arrays[k])) return k === "time" ? "its time axis" : `the values of ${k}`;
  return "";
}

// Recode the source `id` of the open pack: `edits` is {variable name: {units, direction, statistic}}
// ("" or absent: not said). Resolves to the words said; throws the refusal, with nothing changed.
export async function recode(id, edits) {
  const e = S.ENTRY, kept = keptImport(e, id);
  if (!e?.own || !kept) throw new Error(NOT_KEPT_TABLE);
  const answers = structuredClone(kept.answers);
  for (const v of answers.values || []) {
    const x = edits[v.name], fixed = fixedKeys(v);
    if (!x) continue;
    for (const k of KEYS) if (k in x && !fixed.includes(k)) { const s = String(x[k] ?? "").trim(); if (s) v[k] = s; else delete v[k]; }
  }
  let doc; try { doc = cmd("table.source", { text: kept.table.text, answers }).source; } catch (x) { throw new Error(`${kept.table.name}: ${words(x)}`); }
  const at = e.docs.findIndex((d) => d.doc.descriptor.id === id);
  // The values are as they were, or nothing changes: the kept table and its answers must make the
  // source the pack holds (a pack edited by hand can pair a table with another source's answers).
  const moved = at < 0 ? "its place in the pack" : valuesMoved(e.docs[at].doc, doc);
  if (moved) throw new Error(`${kept.table.name}: converted again, ${moved} would change, so the kept table or its answers are not the ones this source was made from`);
  // Every source keeps the id it was opened under; the recoded one too (the keepId path).
  const files = e.docs.map((d, j) => (j === at ? { name: d.name, text: JSON.stringify(doc), json: doc, keepId: id } : { name: d.name, text: JSON.stringify(d.doc), json: d.doc, keepId: d.doc.descriptor.id }));
  const next = ownEntry(files);
  // The session's takes (not the drafts waiting in the menu), without the stamp of the sources
  // they were saved on: Save pack stamps them again. Each is built on the new source first.
  const plans = [...$("take").options].filter((o) => !DRAFT_PLANS.has(o.value) && !o.value.startsWith("do.")).map((o) => {
    const plan = cmd("plan.get", { name: o.value }), kind = plan.kind || "take/1";
    delete plan.kind; delete plan.sources;
    return { name: o.value, label: o.textContent.replace(/^Opened: /, ""), kind, plan };
  });
  const probe = new WasmSession();
  try {
    next.reads.forEach((r) => stage(probe, r));
    probe.run("render.set", JSON.stringify({ render: S.RENDER }));
    for (const p of plans) {
      try { probe.run("plan.set", JSON.stringify({ name: p.name, plan: { ...p.plan, kind: p.kind } })); probe.run("score.build", JSON.stringify({ plan: p.name })); }
      catch (x) { throw new Error(`${p.label}: ${words(x)}`); }
    }
  } catch (x) { throw new Error(words(x)); } finally { probe.free(); }
  // Nothing refused: the pack takes the new source, its answers and the session's takes.
  const was = S.TAKE;
  e.reads = next.reads; e.docs = next.docs;
  e.imports = e.imports.map((a, j) => (j === kept.k ? answers : a));
  e.plans = plans.map(({ name, label, kind, plan }) => ({ name, label, kind, plan }));
  // The import's own files (Save source file): the one these answers made, found by its answers
  // (two tables of one name share an id).
  if (e.imported) e.imported = e.imported.map((f) => (f.answers === kept.answers ? { ...f, text: JSON.stringify(doc), answers } : f));
  S.DRAFT.base = JSON.stringify(S.DOC); // the edits travel in the plans, not in a draft stamped on the old source
  await openEntry(e);
  if (S.ENTRY === e && S.TAKE !== was && plans.some((p) => p.name === was)) await holdTake(was);
  const said = `${kept.table.name} recoded: its values are as they were. Save the pack to keep it.`;
  say(said);
  return said;
}

// The card, under the source's card in the Sources tab: for an imported source of your own only.
export function recodeCard(src) {
  const r = src?.own && S.PACK?.find((x) => x.descriptor.id === src.id);
  if (!r || !isImported(r)) return null;
  const kept = keptImport(S.ENTRY, src.id);
  const box = el("details", { className: "recode", id: "recode" }, el("summary", { textContent: "About and recode" }));
  if (!kept) { box.append(el("p", { className: "mute small", textContent: NOT_KEPT_TABLE })); return box; }
  const vals = kept.answers.values || [], rows = [];
  box.append(el("p", { className: "mute small", textContent: "What each value says of itself. Its values do not change." }));
  vals.forEach((v, j) => {
    const opt = (list, cur) => list.map(([val, txt]) => { const o = new Option(txt, val); o.selected = (cur || "") === val; return o; });
    // What the combine fixes is said in words, not offered: another statistic would be refused,
    // and a count's units and direction are not read.
    const fixed = fixedKeys(v), said = (list, x) => list.find(([k]) => k === x)?.[1] ?? x;
    const ctl = (k, make, label, words) => (fixed.includes(k) ? [null, el("span", { id: `rc-${k}-${j}`, className: "rc-fixed", textContent: `${label}${words}` })] : (() => { const c = make(); return [c, el("label", { htmlFor: c.id, textContent: label }), c]; })());
    const [units, ...u] = ctl("units", () => el("input", { type: "text", id: `rc-units-${j}`, value: v.units || "", size: 10, maxLength: 40, autocomplete: "off" }), "Units ", "rows (a count)");
    const [way, ...w] = ctl("direction", () => el("select", { id: `rc-way-${j}` }, ...opt(WAYS, v.direction)), " A larger number means ", "not said, for a count of rows");
    const [stat, ...st] = ctl("statistic", () => el("select", { id: `rc-stat-${j}` }, ...opt(STATS, v.statistic)), " Each value is ", `${said(STATS, v.combine)}, from the rows that share a time`);
    rows.push({ name: v.name, units, way, stat });
    box.append(el("fieldset", { className: "rc-row" }, el("legend", { textContent: v.name }), ...u, ...w, ...st));
  });
  const msg = el("p", { className: "small", id: "rc-msg", role: "status" });
  const apply = el("button", { type: "button", id: "rc-apply", textContent: "Recode" });
  apply.addEventListener("click", async () => {
    const edits = Object.fromEntries(rows.map((x) => [x.name, Object.fromEntries([["units", x.units], ["direction", x.way], ["statistic", x.stat]].filter(([, c]) => c).map(([k, c]) => [k, c.value]))]));
    apply.disabled = true; msg.textContent = "";
    try { toast(await recode(src.id, edits), 8000); }
    catch (x) { msg.textContent = `Not recoded, the source is as it was: ${words(x)}`; say(msg.textContent); apply.disabled = false; }
  });
  // The recipe is the record: the answers as JSON, for sgu. They name texts and codes read from
  // the table, so they show with the values only.
  box.append(el("p", { className: "mute small", id: "rc-warn", textContent: RECODE_WARN }), apply, msg,
    blind() ? el("p", { className: "mute small", textContent: "The recipe (the answers as JSON, for sgu) shows with the values." })
      : el("details", {}, el("summary", { textContent: "The recipe (the answers as JSON, for sgu)" }), el("pre", { className: "mono small", id: "rc-recipe", textContent: JSON.stringify(kept.answers, null, 1) })));
  return box;
}
