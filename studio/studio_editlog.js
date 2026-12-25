// The studio: the Edits panel (every edit to the open take in words, and saving, opening and
// replaying an edit log file). Split from studio.js; draws nothing and calls no engine command
// while the panel is closed.
import { el, popoverOpen } from "./studio_ui.js";
import { $, cmd, COST, S, say, toast } from "./studio_state.js";
import { outsideEdit } from "./studio_edits.js";

const PAGE = 50;
const LINE_LIMIT = 200;
const MAX_LOG_BYTES = 32e6;
const LOG_SCHEMA = "sg-edit-log/1";

// Cached entries belong to one opening of one take (S.entryGen + S.TAKE): two packs may share a
// take name, and switching take or pack starts a fresh list and drops any opened log file.
const ST = { key: "", entries: [], byRev: new Map(), liByRev: new Map(), lastRev: 0, shown: 0, limit: PAGE, dirty: true, staged: null, reading: 0, closeOthers: null };

const takeKey = () => `${S.entryGen}:${S.TAKE ?? ""}`;
const cleanText = (s, max = 80) => String(s).replace(/[\u0000-\u001f\u007f]/g, " ").slice(0, max);

function setInfo(text, err = false) {
  const n = $("editsinfo"); if (!n) return;
  n.textContent = text;
  n.classList.toggle("err", err);
}

function clearStaged() {
  ST.staged = null; ST.reading++; // a file still being read belongs to what was open before
  const r = $("editsreplay"); if (r) r.hidden = true;
  const f = $("editsfile"); if (f) f.value = "";
  setInfo("");
}

function resetList(key) {
  ST.key = key;
  ST.entries = [];
  ST.byRev.clear();
  ST.liByRev.clear();
  ST.lastRev = 0;
  ST.shown = 0; ST.limit = PAGE;
  ST.dirty = true;
}

function parseErr(e) {
  const raw = String(e?.message ?? e);
  try { const x = JSON.parse(raw); return { message: String(x.message || raw), path: x.path ? String(x.path) : "" }; }
  catch (_) { return { message: raw, path: "" }; }
}

function renderLine(raw) {
  const s = String(raw ?? "");
  if (s.length <= LINE_LIMIT) return el("code", { className: "eline", textContent: s });
  return el("div", { className: "elinewrap" },
    el("code", { className: "eline", textContent: s.slice(0, LINE_LIMIT) }),
    el("details", { className: "emore" },
      el("summary", { textContent: `… ${s.length} characters (show rest)` }),
      el("code", { className: "elinerest", textContent: s.slice(LINE_LIMIT) }),
    ),
  );
}

async function copyEntry(e) {
  const lines = Array.isArray(e.lines) ? e.lines : [];
  const text = [String(e.text ?? ""), ...lines.map((l) => String(l ?? ""))].join("\n");
  try {
    if (!navigator.clipboard?.writeText) throw new Error("the browser does not allow clipboard access here");
    await navigator.clipboard.writeText(text);
    toast(`Copied edit ${e.rev}.`);
  } catch (err) {
    const why = err?.message ? `: ${err.message}` : "";
    const msg = `Could not copy edit ${e.rev}${why}.`;
    setInfo(msg, true);
    toast(msg, 6000);
  }
}

function buildItem(e) {
  const lines = Array.isArray(e.lines) ? e.lines : [];
  const who = e.by === "agent" ? "agent" : e.by === "person" ? "you" : String(e.by ?? "");
  const copy = el("button", { type: "button", className: "ecopy", textContent: "Copy", title: "Copy this edit and its ops to the clipboard" });
  copy.setAttribute("aria-label", `Copy edit ${e.rev}`);
  copy.addEventListener("click", () => copyEntry(e));
  const head = el("div", { className: "ehead" },
    el("span", { className: "erev mono", textContent: String(e.rev) }),
    el("span", { className: "ewho", textContent: who }),
    ...(e.undone ? [el("span", { className: "eundone", textContent: "undone" })] : []),
    el("span", { className: "etext", textContent: String(e.text ?? "") }),
    copy,
  );
  const det = el("details", { className: "elines" },
    el("summary", { textContent: `${lines.length} ${lines.length === 1 ? "op" : "ops"}` }),
    ...lines.map(renderLine),
  );
  const li = el("li", { className: e.undone ? "eitem undone" : "eitem" }, head, det);
  li.dataset.rev = String(e.rev);
  return li;
}

// Marking an earlier entry undone updates both the cache and its live row (if rendered), so
// incremental `after` reads stay accurate without refetching the whole log.
function markUndone(rev) {
  const old = ST.byRev.get(rev);
  if (old) old.undone = true;
  const li = ST.liByRev.get(rev);
  if (!li || li.querySelector(".eundone")) return;
  li.classList.add("undone");
  const who = li.querySelector(".ewho");
  const badge = el("span", { className: "eundone", textContent: "undone" });
  if (who) who.after(badge); else li.querySelector(".ehead")?.prepend(badge);
}

function updateEmptyAndMore() {
  const empty = ST.entries.length === 0;
  $("editsempty").hidden = !empty;
  $("editsl").hidden = empty;
  $("editsmore").hidden = ST.shown >= ST.entries.length;
}

function renderWindow() {
  const ol = $("editsl");
  ST.liByRev.clear();
  const n = Math.min(ST.limit, ST.entries.length);
  const frag = document.createDocumentFragment();
  for (let i = ST.entries.length - 1; i >= ST.entries.length - n; i--) {
    const e = ST.entries[i], li = buildItem(e);
    ST.liByRev.set(e.rev, li);
    frag.append(li);
  }
  ol.replaceChildren(frag);
  ST.shown = n;
  updateEmptyAndMore();
}

function showMore() {
  const ol = $("editsl");
  const end = ST.entries.length - ST.shown - 1;
  if (end < 0) return;
  const start = Math.max(0, end - PAGE + 1);
  const frag = document.createDocumentFragment();
  let first = null;
  for (let i = end; i >= start; i--) {
    const e = ST.entries[i], li = buildItem(e);
    ST.liByRev.set(e.rev, li);
    if (!first) first = li;
    frag.append(li);
  }
  ol.append(frag);
  ST.shown += end - start + 1; ST.limit = ST.shown > ST.limit ? ST.limit + PAGE : ST.limit;
  updateEmptyAndMore();
  if ($("editsmore").hidden && first) first.querySelector("button, summary")?.focus();
}

function refresh() {
  if (!S.SESS || !S.TAKE) return;
  const key = takeKey();
  if (key !== ST.key) { clearStaged(); resetList(key); }
  let reply = cmd("take.edits", { take: S.TAKE, after: ST.dirty ? 0 : ST.lastRev });
  if (!ST.dirty && reply.rev < ST.lastRev) {
    resetList(key);
    reply = cmd("take.edits", { take: S.TAKE, after: 0 });
  }
  $("editsn").textContent = String(reply.rev);
  const incoming = Array.isArray(reply.entries) ? reply.entries : [];
  if (ST.dirty) {
    ST.entries = [];
    ST.byRev.clear();
    for (const e of incoming) { ST.entries.push(e); ST.byRev.set(e.rev, e); }
    ST.lastRev = reply.rev;
    ST.dirty = false;
    renderWindow();
    return;
  }
  if (!incoming.length) return;
  const hadShown = ST.shown;
  for (const e of incoming) {
    ST.entries.push(e);
    ST.byRev.set(e.rev, e);
    if (e.undo_of != null) markUndone(e.undo_of);
  }
  ST.lastRev = reply.rev;
  if (hadShown === 0 || incoming.length > ST.limit) {
    renderWindow();
    return;
  }
  const frag = document.createDocumentFragment();
  for (let i = incoming.length - 1; i >= 0; i--) {
    const e = incoming[i], li = buildItem(e);
    ST.liByRev.set(e.rev, li);
    frag.append(li);
  }
  const ol = $("editsl"); ol.prepend(frag);
  ST.shown += incoming.length;
  // The list stays as long as was asked for: the oldest go back behind "Show 50 older".
  while (ST.shown > ST.limit && !ol.lastElementChild.contains(document.activeElement)) {
    ST.liByRev.delete(Number(ol.lastElementChild.dataset.rev)); ol.lastElementChild.remove(); ST.shown--;
  }
  updateEmptyAndMore();
}

// Called after every take render and loop edit: updates the status bar count at zero engine cost,
// drops any opened log on a take or pack switch, and updates the list only while the panel shows.
export function syncEdits(rev) {
  const n = $("editsn"); if (n && rev != null) n.textContent = String(rev);
  const key = takeKey();
  if (key !== ST.key || (rev != null && rev < ST.lastRev)) {
    clearStaged(); resetList(key);
  }
  if ($("edits") && !$("edits").hidden) refresh();
}

export function closeEdits(refocus = false) {
  const panel = $("edits"); if (!panel || panel.hidden) return;
  panel.hidden = true;
  $("editsbtn").setAttribute("aria-expanded", "false");
  if (refocus) $("editsbtn").focus();
}

export function toggleEdits(open = $("edits").hidden) {
  if (!open) { closeEdits($("edits").contains(document.activeElement)); return; }
  ST.closeOthers?.();
  $("edits").hidden = false;
  $("editsbtn").setAttribute("aria-expanded", "true");
  refresh();
  $("edits").focus();
}

function saveLog() {
  if (!S.SESS || !S.TAKE) return;
  refresh();
  if (!ST.entries.length) {
    const msg = "Nothing to save: this take has no edits yet.";
    setInfo(msg);
    toast(msg);
    return;
  }
  try {
    // Save the engine's own JSON text unchanged, so numbers and fields survive byte for byte.
    const a = performance.now();
    const text = S.SESS.run("take.export", JSON.stringify({ take: S.TAKE }));
    COST.engine["take.export"] = (COST.engine["take.export"] || 0) + performance.now() - a;
    const name = `${S.ENTRY?.id || "pack"}-${S.TAKE}-edits.json`.replace(/[\u0000-\u001f\u007f/\\]/g, "_");
    const link = el("a", { href: URL.createObjectURL(new Blob([text], { type: "application/json" })), download: name });
    document.body.append(link); link.click(); link.remove();
    setTimeout(() => URL.revokeObjectURL(link.href), 4000);
    const msg = `Saved ${name}.`;
    setInfo(msg);
    toast(msg);
  } catch (e) {
    const { message, path } = parseErr(e);
    const msg = `Not saved: ${message}${path ? ` (${path})` : ""}.`;
    setInfo(msg, true);
    toast(msg, 8000);
  }
}

function refuseOpen(msg) {
  ST.staged = null;
  $("editsreplay").hidden = true;
  setInfo(msg, true);
  toast(msg, 8000);
}

async function openFile(f) {
  if (!f) return;
  ST.staged = null;
  // Only the last file chosen, for the take it was chosen on, is taken up.
  const mine = ++ST.reading;
  $("editsreplay").hidden = true;
  if (f.size > MAX_LOG_BYTES) return refuseOpen("Not opened: the file is over 32 MB (an edit log is under 32 MB).");
  let text;
  try { text = await f.text(); }
  catch (e) { if (mine === ST.reading) refuseOpen(`Not opened: could not read the file (${e?.message || e}).`); return; }
  if (mine !== ST.reading) return;
  if (text.length > MAX_LOG_BYTES) return refuseOpen("Not opened: the file is over 32 MB (an edit log is under 32 MB).");
  let doc;
  try { doc = JSON.parse(text); }
  catch (_) { return refuseOpen("Not an edit log: the file is not valid JSON."); }
  if (!doc || typeof doc !== "object" || Array.isArray(doc))
    return refuseOpen(`Not an edit log: expected a JSON object (${LOG_SCHEMA}).`);
  if (doc.schema !== LOG_SCHEMA) {
    const got = typeof doc.schema === "string" ? cleanText(doc.schema, 60) : "";
    return refuseOpen(got ? `Not an edit log: this file is ${got}, not ${LOG_SCHEMA}.` : `Not an edit log: missing schema ${LOG_SCHEMA}.`);
  }
  if (!Array.isArray(doc.log) || doc.log.length === 0)
    return refuseOpen("Not opened: the edit log has no entries.");
  if (doc.log.some((e) => !e || typeof e !== "object" || Array.isArray(e)))
    return refuseOpen("Not an edit log: an entry is malformed.");
  if (typeof doc.take !== "string" || !doc.take)
    return refuseOpen("Not an edit log: missing take name.");
  if (doc.take !== S.TAKE) {
    const other = cleanText(doc.take);
    const opt = [...$("take").options].find((o) => o.value === doc.take && !o.value.startsWith("do."));
    const label = opt ? cleanText(opt.dataset.label || opt.textContent) : "";
    return refuseOpen(label && label !== other
      ? `This edit log is for take "${other}" (${label}), not "${S.TAKE}". Switch to that take first.`
      : `This edit log is for take "${other}", not "${S.TAKE}". Switch to that take first.`);
  }
  const n = doc.log.length;
  const agent = doc.log.filter((e) => e.by === "agent").length;
  const undone = doc.log.filter((e) => e.undone === true).length;
  ST.staged = { text, n, agent, undone };
  $("editsreplay").hidden = false;
  const msg = `${n} ${n === 1 ? "edit" : "edits"}, ${agent} by an agent, ${undone} undone. Press Replay to run them on this take.`;
  setInfo(msg); say(msg); // the line is not a live region: every other message here is a toast, which speaks
}

function replayStaged() {
  const item = ST.staged;
  if (!item) return;
  // Pressed once, runs once: drop the staged file before running.
  ST.staged = null;
  $("editsreplay").hidden = true;
  try {
    const r = outsideEdit(() => JSON.parse(S.SESS.replay(item.text)));
    const msg = `Replayed ${r.entries} ${r.entries === 1 ? "edit" : "edits"} (now at rev ${r.rev}).`;
    setInfo(msg);
    toast(msg);
    if (document.activeElement === document.body) $("edits").focus();
  } catch (e) {
    const { message, path } = parseErr(e);
    const msg = path === "log.base"
      ? `Not replayed: ${message}. Open the take or draft this log started from, with no later edits, and try again.`
      : `Not replayed: ${message}${path ? ` (${path})` : ""}.`;
    setInfo(msg, true);
    toast(msg, 8000);
    if (document.activeElement === document.body) $("edits").focus();
  }
}

export function initEditLog({ closeOthers } = {}) {
  ST.closeOthers = closeOthers || null;
  $("editsbtn").addEventListener("click", () => toggleEdits());
  $("editssave").addEventListener("click", saveLog);
  $("editsopen").addEventListener("click", () => $("editsfile").click());
  $("editsfile").addEventListener("change", () => {
    const f = $("editsfile").files?.[0];
    $("editsfile").value = "";
    openFile(f);
  });
  $("editsreplay").addEventListener("click", replayStaged);
  $("editsmore").addEventListener("click", showMore);
  $("edits").addEventListener("keydown", (e) => {
    if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); closeEdits(true); }
  });
  document.addEventListener("keydown", (e) => {
    if (e.key !== "Escape" || e.defaultPrevented || $("edits").hidden || $("import").open || popoverOpen()) return;
    e.preventDefault(); e.stopPropagation(); closeEdits(true);
  });
}
