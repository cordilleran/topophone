// The studio: rendering the take's panels, and the styling dock. Split from studio.js.
import { keepPack, MAX_TAKES, packDoc } from "./pack.js";
import { el, sv } from "./studio_ui.js";
import { $, blind, cmd, layerById, layerColor, madeWith, medianRow, pathOf, S, say, stepWords, timed, toast, view } from "./studio_state.js";
import { addLayer, duplicateLayer, edit, removeLayer, setLayer, uniqueId } from "./studio_edits.js";
import { DHEAD, renderDock, renderDrones, renderDrums } from "./studio_pane.js";
import { REG, renderChords, renderHarmony } from "./studio_harmony.js";
import { renderSound } from "./studio_sound.js";
import { renderEda, renderHud, renderRuler, renderTracks, renderTransport } from "./studio_tracks.js";
import { renderMap, renderMapPanel, setupMap } from "./studio_map.js";
import { clockOf, renderComposer, renderSourcesTab, srcById, yearSpan } from "./studio_sources.js";
import { deletePack, KEEP, NOT_KEPT, packTakes, renderPackMenu } from "./studio_keep.js";
// ---- Rendering ---------------------------------------------------------------------------
export function renderAll() {
  if (!S.DOC) return;
  $("rev").textContent = `rev ${cmd("take.log", { take: S.TAKE }).rev}`;
  if (!layerById(S.selLayer)) S.selLayer = S.DOC.layers?.[0]?.id ?? null;
  const compiled = new Set((S.SCORE.tracks || []).map((t) => t.id));
  if (!compiled.has(S.selTrack)) S.selTrack = S.DOC.tracks.find((t) => compiled.has(t.id))?.id ?? null;
  for (const [name, f] of [["transport", renderTransport], ["steps", renderSteps], ["catalogue", renderCatalogue], ["layers", renderLayers], ["dock", drawDock], ["ruler", renderRuler], ["chords", renderChords], ["tracks", renderTracks], ["hud", () => renderHud(true)]]) timed(name, f);
  // Only the pane that shows is drawn; showPane draws one when it is shown.
  // A pane not shown keeps no numbers while values are hidden (its DOM is still read by tools).
  if (S.PANE !== "eda" && blind() && S.DOC && S.SCORE) renderEda();
  if (S.PANE === "eda") timed("eda", renderEda); else if (S.PANE === "drums") timed("drums", renderDrums); else if (S.PANE === "drones") timed("drones", renderDrones);
  if (!$("panel-map").hidden) timed("map", () => { if (!S.MAP) setupMap(); renderMapPanel(); });
  if (!$("panel-composer").hidden) timed("composer", renderComposer);
  if (!$("panel-sources").hidden) timed("sources", renderSourcesTab);
  restoreFocus();
}
// Re-rendering replaces the controls; put keyboard focus back on the same one.
export const keyOf = (n) => (n?.id?.startsWith?.("dg-") ? `#${n.id}` : n?.getAttribute?.("aria-label") || (n?.id ? `#${n.id}` : null));
// The same label can sit in several cards (Pitch, Loudness and Brightness each list the series),
// so the card the control sat in is kept too, and the search looks there first.
const scopeOf = (n) => { const f = n?.closest?.("[data-fold]"); return f ? `${f.dataset.fold}@${f.parentElement?.closest("[id]")?.id ?? ""}` : null; };
document.addEventListener("focusin", (e) => { const k = keyOf(e.target); if (k) { S.focusKey = k; S.focusScope = scopeOf(e.target); } });
// A click on the page outside the controls means "keys to the studio": forget the last control,
// so a re-render never pulls focus back onto it.
document.addEventListener("pointerdown", (e) => { if (!e.target.closest("button, input, select, textarea, a, [tabindex]")) S.focusKey = null; });
export function restoreFocus(force) {
  if (!S.focusKey || (!force && document.activeElement && document.activeElement !== document.body)) return;
  const same = S.focusKey.startsWith("#") ? [document.getElementById(S.focusKey.slice(1))].filter(Boolean) : [...document.querySelectorAll("[aria-label]")].filter((x) => x.getAttribute("aria-label") === S.focusKey);
  // A forced restore names its control by hand (a moved track, a chosen cell), so the scope of an
  // earlier focus does not apply to it.
  const scope = force ? null : S.focusScope;
  const n = same.find((x) => scope && scopeOf(x) === scope) || same[0];
  // The control is back where it was drawn, so focus must not scroll: a scroll here moved the dock
  // away from the card being worked in (12-15, GW: "the area jumps").
  n?.focus(force ? undefined : { preventScroll: true });
}
// The variables of the pack's own sources that the open take does not read yet, each with the
// sites that have a value in the take's span. Adding one is one edit: a shaper cut from the
// take's own (or one more field of it), the layer, and its track.
export const MORE = new Set(); // sources whose list is open
// The key under which a shaper lists its sites: the list whose every entry is a site of its source.
function sitesKey(x) { const ids = new Set(S.PACK.find((r) => r.descriptor.id === x.source)?.descriptor.sites.map((q) => q.id)); return Object.keys(x).find((k) => Array.isArray(x[k]) && x[k].length && x[k].every((q) => ids.has(q))); }
function moreOf(r) {
  const d = r.descriptor, mine = S.DOC.shapers.filter((x) => x.source === d.id), ck = clockOf();
  const tname = Object.keys(d.variables).find((k) => d.variables[k].dims?.length === 1), n = r.arrays[tname]?.length, unit = String(d.variables[tname]?.units || "");
  const list = mine.find((x) => Array.isArray(x.fields)), like = mine.find((x) => x.year != null && x.variable) || (ck.year != null && ck.variable && !mine.length && /^days since/.test(unit) ? ck : null);
  // A source of the pack the take does not read yet, in a take stepped by day, week, month or
  // year: its variables come in on a shaper of their own at the take's steps (GW 12-20: the Salt
  // Spring take could not weave in its tides, sea or ERA5 files).
  const fresh = !mine.length && !list && !like && bucketed() ? S.DOC.shapers[0] : null;
  if (!n || (!list && !like && !fresh)) return [];
  let k0 = 0, k1 = n;
  if ((like || fresh) && /^days since/.test(unit)) {
    const o = Date.parse(`${unit.split(" since ")[1]?.trim().slice(0, 10)}T00:00:00Z`) / 864e5, [a, b] = (fresh ? [fresh.from, fresh.to] : yearSpan(ck)).map((x) => Date.parse(`${x}T00:00:00Z`) / 864e5 - o), t = r.arrays[tname];
    while (k0 < n && t[k0] < a) k0++;
    while (k1 > k0 && t[k1 - 1] > b) k1--;
  }
  const used = new Set(mine.flatMap((x) => (x.fields ? x.fields.map((f) => f.variable) : [x.variable])));
  // The sites the take already hears from this source come first; a variable none of them has
  // takes every site that has it.
  const heard = mine.map((x) => x[sitesKey(x)] || []).sort((x, y) => y.length - x.length)[0] || [];
  return Object.entries(d.variables).filter(([v, m]) => m.dims?.length === 2 && !m.attributes?.flag_values && !used.has(v)).map(([v, m]) => {
    const has = d.sites.map((x, i) => ({ id: x.id, n: r.arrays[v].slice(i * n + k0, i * n + k1).reduce((q, y) => q + Number.isFinite(y), 0) })).filter((x) => x.n > 0).map((x) => x.id);
    const sites = heard.filter((x) => has.includes(x)).length ? heard.filter((x) => has.includes(x)) : has;
    return { v, name: m.attributes?.long_name || v, units: m.units, sites, like, list, fresh };
  }).filter((x) => x.sites.length);
}
function addVariable(r, m) {
  const src = r.descriptor.id, id = uniqueId(m.list ? `${m.list.id}_${m.v}`.slice(0, 40) : m.v);
  if (m.list) {
    const fid = m.v;
    // A stepped list needs each field's statistic: the engine's blank take says which, from the
    // source's own attributes, so the page never decides it.
    let value = { id: fid, variable: m.v };
    if (m.list.bucket) {
      try {
        const b = cmd("take.blank", { sources: [{ id: src }], by: m.list.bucket.by, from: m.list.from, to: m.list.to });
        value = b.take.shapers.flatMap((x) => x.fields).find((f) => f.variable === m.v);
        if (!value) throw new Error(`the engine gives no statistic for ${m.v} at these steps`);
      } catch (e) {
        // Never a statistic the page made up (a mean of rain would be wrong): the engine's reason.
        toast(`${m.name || m.v} not added: ${String(e?.message || e).slice(0, 200)}`);
        return false;
      }
    }
    return addLayer(`${m.list.id}.${fid}`, "notes", [{ op: "add", path: `/shapers/@${m.list.id}/fields/-`, value }], m.list.sites.length);
  }
  if (m.fresh) {
    // The engine's blank take for this source at the take's steps names each field's statistic.
    try {
      const b = cmd("take.blank", { sources: [{ id: src }], by: m.fresh.bucket.by, from: m.fresh.from, to: m.fresh.to });
      const sh = b.take.shapers.find((x) => x.source === src) || b.take.shapers[0], f = sh?.fields?.find((q) => q.variable === m.v);
      if (!f) throw new Error(`the engine gives no statistic for ${m.v} at these steps`);
      const sid = uniqueId(src.replace(/^own\.[0-9a-f]+\./, "").slice(0, 24));
      const value = { ...sh, id: sid, fields: [f], origin: { pack: null, take: null, by: "studio catalogue" } };
      return addLayer(`${sid}.${f.id}`, "notes", [{ op: "add", path: "/shapers/-", value }], m.sites.length);
    } catch (e) {
      toast(`${m.name || m.v} not added: ${String(e?.message || e).slice(0, 200)}`);
      return false;
    }
  }
  // "The same day in other years" only where the source's own shaper asks for it.
  const x = { ...structuredClone(m.like), id, source: src, variable: m.v, [sitesKey(m.like)]: m.sites, derive: [], usual: m.like.source === src ? m.like.usual : "year", origin: { pack: null, take: null, by: "studio catalogue" } };
  addLayer(`${id}.value`, "notes", [{ op: "add", path: "/shapers/-", value: x }], m.sites.length);
}
function moreBox(r) {
  const ms = moreOf(r), src = r.descriptor.id; if (!ms.length) return null;
  const list = el("div", { hidden: !MORE.has(src) }), b = el("button", { type: "button", className: "more", textContent: `${ms.length} more` });
  b.title = `Variables of ${src} this take does not read yet`; b.setAttribute("aria-label", `${ms.length} more variables of ${src}`); b.setAttribute("aria-expanded", String(MORE.has(src)));
  b.addEventListener("click", () => { if (MORE.has(src)) MORE.delete(src); else MORE.add(src); list.hidden = !MORE.has(src); b.setAttribute("aria-expanded", String(!list.hidden)); });
  for (const m of ms) {
    const add = el("button", { type: "button", textContent: "+ layer", title: `${m.name} (${m.units}), ${m.sites.length} site${m.sites.length === 1 ? "" : "s"}` });
    add.setAttribute("aria-label", `Add ${src} ${m.v}, ${m.name}, as a layer`);
    add.addEventListener("click", () => addVariable(r, m));
    list.append(el("div", { className: "field" }, el("span", { textContent: m.v, title: `${m.name} (${m.units})` }), add));
  }
  return el("div", { className: "morebox" }, b, list);
}
// Steps of an opened pack's take: by day, week, month or year, and a window. The engine says
// which steps the sources allow and what a sum then needs; the page only asks. Structure only, so
// it stays while values are hidden.
const bucketed = () => S.DOC.shapers.length > 0 && S.DOC.shapers.every((x) => x.bucket && x.from && x.to);
export function renderSteps() {
  renderPackMenu();
  const box = $("steps");
  box.hidden = !S.ENTRY?.own || !bucketed();
  if (box.hidden) { box.replaceChildren(); return; }
  const sh = S.DOC.shapers[0], ids = S.DOC.shapers.map((x) => ({ id: x.source }));
  let info;
  try { info = cmd("take.blank", { sources: ids, by: sh.bucket.by, from: sh.from, to: sh.to }); } catch (e) { info = { steps: null, spacing_days: null, choices: [sh.bucket.by], error: e.message }; }
  const all = (() => { try { return cmd("take.blank", { sources: ids, from: sh.from, to: sh.to }).choices; } catch (_) { return [sh.bucket.by]; } })();
  // A step the sources do not allow stays in the list with its reason in words, from the engine;
  // a greyed-out option said nothing.
  const why = new Map(["day", "week", "month", "year"].filter((b) => !all.includes(b) && b !== sh.bucket.by).map((b) => {
    try { cmd("take.blank", { sources: ids, by: b, from: sh.from, to: sh.to }); return [b, "not allowed"]; } catch (e) { return [b, e.message.replace(/ \(by\)$/, "")]; }
  }));
  const by = el("select", { "aria-label": "Steps by" }, ...["day", "week", "month", "year"].map((b) => new Option(why.has(b) ? `${b} (not allowed)` : b, b)));
  by.value = sh.bucket.by;
  const from = el("input", { type: "date", value: sh.from }), to = el("input", { type: "date", value: sh.to });
  from.setAttribute("aria-label", "Steps from"); to.setAttribute("aria-label", "Steps to");
  const apply = () => setSteps(by.value, from.value, to.value);
  by.addEventListener("change", apply); from.addEventListener("change", apply); to.addEventListener("change", apply);
  const words = info.error ? info.error : `${info.steps.toLocaleString("en")} steps · the data are about ${info.spacing_days < 1 ? `${Math.round(info.spacing_days * 24)} hours` : `${Number(info.spacing_days.toPrecision(3))} day${info.spacing_days === 1 ? "" : "s"}`} apart`;
  const refused = [...why].map(([b, m]) => el("p", { className: "mute small", textContent: `By ${b}: ${m}` }));
  // An imported table's source file is the real copy: saved on request.
  const save = S.ENTRY.imported ? [el("button", { type: "button", textContent: `Save source file${S.ENTRY.imported.length === 1 ? "" : "s"}`, title: "The sources this import made, as files: the real copy", onclick: () => {
    for (const f of S.ENTRY.imported) { const a = el("a", { href: URL.createObjectURL(new Blob([f.text], { type: "application/json" })), download: f.name }); document.body.append(a); a.click(); a.remove(); setTimeout(() => URL.revokeObjectURL(a.href), 4000); }
    toast(`Saved ${S.ENTRY.imported.map((f) => f.name).join(", ")}.`);
  } })] : [];
  // A pack of your own: the file is the real copy; the browser's is a convenience.
  const keptWords = S.ENTRY.kept === true ? "Kept in this browser as well. Save pack… in the Pack menu writes the file, which is the real copy." : `Not kept in this browser${typeof S.ENTRY.kept === "string" ? ` (${S.ENTRY.kept})` : ""}: save the pack to keep it.`;
  save.push(el("button", { type: "button", id: "deletepack", textContent: "Delete from this browser", title: "Removes this pack and its drafts from this browser. A saved pack file is not touched", onclick: () => deletePack() }),
    ...(S.ENTRY.kept === NOT_KEPT ? [el("button", { type: "button", id: "keephere", textContent: "Keep in this browser", title: "Keeps this pack and any you open later in this browser, until you delete them", onclick: async () => { const failed = [], takes = packTakes(failed); if (failed.length) { toast(`Not kept: ${failed.join("; ")} could not be read.`, 10000); return; } if (takes.length > MAX_TAKES) { toast(`A pack holds at most ${MAX_TAKES} takes; this one has ${takes.length}. Delete some first.`, 8000); return; } try { localStorage.setItem(KEEP, "yes"); } catch (_) { /* private mode: kept for this visit only, and the pack is still kept below */ } const ent = S.ENTRY; ent.kept = await keepPack(packDoc(ent, takes, madeWith())); if (S.ENTRY === ent) renderSteps(); } })] : []),
    el("p", { className: "mute small", id: "keptwords", textContent: keptWords }));
  box.replaceChildren(el("div", { className: "row" }, el("label", { className: "pick" }, "Steps by ", by), el("label", { className: "pick" }, "from ", from), el("label", { className: "pick" }, "to ", to)), el("p", { className: "mute small", textContent: words }), ...refused, ...save);
}
// The engine's take for the step and window asked for; its shapers' steps replace the take's own.
export function setSteps(by, from, to) {
  try {
    const got = cmd("take.blank", { sources: S.DOC.shapers.map((x) => ({ id: x.source })), by, from, to }), next = new Map(got.take.shapers.map((x) => [x.source, x]));
    const ops = S.DOC.shapers.flatMap((x) => { const n = next.get(x.source); return n ? ["bucket", "from", "to", "fields"].map((k) => ({ op: "replace", path: `/shapers/@${x.id}/${k}`, value: n[k] })) : []; });
    return edit(ops, `Steps by ${by}, ${from} to ${to} (${got.steps.toLocaleString("en")} steps)`);
  } catch (e) { toast(`Not changed: ${e.message}`, 8000); renderSteps(); return false; }
}
function renderCatalogue() {
  if (blind()) { $("catalogue").replaceChildren(el("p", { className: "mute small", textContent: "Fields are hidden while values are hidden." })); return; }
  $("catalogue").replaceChildren(...catalogueBoxes());
}
// The catalogue's groups, each field with its add buttons. With a source id, only that source's
// groups: the Sources tab's weave pane shows them beside an opened file (GW 12-20, on a phone,
// could not find "the field list in the Studio tab"; the phone calls that panel Data).
export function catalogueBoxes(only) {
  const layerIds = new Set((S.DOC.layers || []).map((l) => l.id));
  const groups = S.DOC.shapers.map((sh) => ({ name: sh.id, kind: sh.kind, source: sh.source, hint: `${sh.kind} from source ${sh.source}`, fields: S.FIELD_LIST.filter((f) => f.name.startsWith(`${sh.id}.`)) }));
  groups.push({ name: "Derived", kind: "take", hint: "Fields the take derives", fields: S.FIELD_LIST.filter((f) => !f.name.includes(".") && !layerIds.has(f.name)) });
  const shown = groups.filter((g) => g.fields.length && (!only || g.source === only));
  // Each source's other variables sit under the last of its groups; a source of the pack the
  // take does not read yet has a group of its own.
  const boxes = shown.map((g) => {
    const box = el("div", { className: "group" });
    const list = el("div");
    const src = srcById(g.source);
    const head = el("button", { type: "button", title: src ? `${g.hint}: ${src.title}. ${src.provider}. ${src.licence}.` : g.hint }, el("span", { textContent: g.name }), el("span", { className: "kind", textContent: g.kind }));
    head.setAttribute("aria-expanded", "true");
    head.addEventListener("click", () => { list.hidden = !list.hidden; head.setAttribute("aria-expanded", String(!list.hidden)); });
    for (const f of g.fields) {
      const adds = (f.voices == null ? [["notes", "+ notes", "as notes: one voice, struck each step"], ["drone", "+ drone", "as a drone: a held tone that follows it"]] : [["notes", "+ layer", "as a layer, laid down on its own track"]]).map(([as, text, how]) => {
        const add = el("button", { type: "button", textContent: text, title: `Add ${how}` });
        add.setAttribute("aria-label", `Add ${f.name} ${how}`);
        add.addEventListener("click", () => addLayer(f.name, as));
        return add;
      });
      list.append(el("div", { className: "field" }, el("span", { textContent: f.name.replace(`${g.name}.`, ""), title: `${f.name}: ${f.voices == null ? "one value per step" : `${f.voices} voices`}` }), ...adds));
    }
    box.append(head);
    if (src && shown.find((x) => x.source === g.source) === g) box.append(el("p", { className: "prov xo", textContent: `${src.provider.split(" (")[0]} · ${src.first_date.slice(0, 4)} to ${src.last_date.slice(0, 4)} · ${src.licence}` }));
    box.append(list);
    const r = g.source && shown.findLast((x) => x.source === g.source) === g && S.PACK.find((x) => x.descriptor.id === g.source), more = r && moreBox(r);
    if (more) box.append(more);
    return box;
  });
  for (const r of S.PACK.filter((x) => !shown.some((g) => g.source === x.descriptor.id))) {
    const more = moreBox(r); if (!more) continue;
    const box = el("div", { className: "group" }, el("p", { className: "ghead", textContent: r.descriptor.id }), more);
    if (only) { if (r.descriptor.id === only) boxes.push(box); } else boxes.splice(-1, 0, box);
  }
  return boxes;
}
function renderLayers() {
  const ls = S.DOC.layers || [];
  $("laycount").textContent = ls.length ? `${ls.filter((l) => l.loaded).length} of ${ls.length} loaded` : "";
  if (!ls.length) { $("layers").replaceChildren(el("p", { className: "mute small", textContent: "This take has no layers yet: add one from the catalogue." })); return; }
  $("layers").replaceChildren(...ls.map((l, k) => {
    const sel = l.id === S.selLayer, color = layerColor(l);
    const box = el("div", { className: `layer${sel ? " sel" : ""}${l.loaded ? "" : " off"}` });
    const cb = el("input", { type: "checkbox", checked: l.loaded, title: "On: its tracks play in Tracks. Off: unloaded; its tracks keep their settings." });
    cb.setAttribute("aria-label", `Load ${l.name || l.id} into Tracks`);
    cb.addEventListener("change", () => setLayer(l, "loaded", cb.checked, `${l.name || l.id} ${cb.checked ? "loaded into Tracks" : "unloaded"}`));
    const name = el("button", { type: "button", className: "name", textContent: l.name || l.id });
    name.setAttribute("aria-pressed", String(sel));
    name.addEventListener("click", () => { S.selLayer = l.id; const tr = S.DOC.tracks.find((t) => t.layer === l.id); if (tr) S.selTrack = tr.id; renderAll(); });
    const sw = el("span", { className: "sw" }); sw.style.background = color; sw.setAttribute("aria-hidden", "true");
    box.append(el("div", { className: "head" }, cb, sw, name, el("span", { className: "steps", textContent: stepWords(l) })));
    try {
      const svg = sv("svg", { class: "spark", viewBox: "0 0 260 28", preserveAspectRatio: "none", role: "img", "aria-label": `${l.name || l.id} after ${stepWords(l)}` });
      svg.append(sv("path", { d: pathOf(medianRow(view(l.id)), 260, 28), fill: "none", stroke: color, "stroke-width": "1.5", "vector-effect": "non-scaling-stroke" }));
      box.append(svg);
    } catch (_) { /* a hidden field in blind mode */ }
    if (sel) {
      const dup = el("button", { type: "button", textContent: "Duplicate", title: "Copy the layer, with its tracks, to try another transform beside it" });
      dup.addEventListener("click", () => duplicateLayer(l));
      const rm = el("button", { type: "button", textContent: "Remove", title: "Take the layer and its tracks out of the take (Undo brings them back)" });
      rm.setAttribute("aria-label", `Remove ${l.name || l.id}`);
      rm.addEventListener("click", () => removeLayer(l));
      box.append(el("div", { className: "acts" }, dup, rm, el("span", { className: "mute small xo", textContent: l.loaded ? "in Tracks" : "not loaded" })));
    }
    return box;
  }));
}
// The styling dock: Transform, Sound or Harmony, one at a time (keys 1, 2, 3); Expand
// (D) widens it to a third of the screen. A way of looking, kept in this browser, not the take.
export const DOCK = (() => { try { return { sec: "transform", wide: false, ...JSON.parse(localStorage.getItem("sg.studio.dock") || "{}") }; } catch (_) { return { sec: "transform", wide: false }; } })();
export const DSECS = ["transform", "sound", "harmony"];
// The dock: its heading, then each of its three sections (the hidden two as well: their controls
// stay current for the keys and the hooks that reach them; each costs a few ms, the Transform
// thumbnails being kept a layer's row).
const DOCK_DRAW = { transform: renderDock, sound: renderSound, harmony: renderHarmony };
function drawDock() {
  const l = layerById(S.selLayer);
  dockHeading();
  $("dockname").textContent = l ? `${l.name || l.id}: ${l.of}` : "No layer selected";
  for (const k of DSECS) timed(k, DOCK_DRAW[k]);
}
export function showDock(sec, focus) {
  if (!DSECS.includes(sec)) return;
  DOCK.sec = sec; try { localStorage.setItem("sg.studio.dock", JSON.stringify(DOCK)); } catch (_) { /* private mode */ }
  for (const k of DSECS) { const t = $(`dt-${k}`), on = k === sec; t.setAttribute("aria-selected", String(on)); t.tabIndex = on ? 0 : -1; $(`ds-${k}`).hidden = !on; }
  dockHeading();
  if (focus) $(`dt-${sec}`).focus();
}
export function setDockWide(on) {
  DOCK.wide = on; try { localStorage.setItem("sg.studio.dock", JSON.stringify(DOCK)); } catch (_) { /* private mode */ }
  document.body.classList.toggle("dockwide", on);
  if (on && document.body.classList.contains("fit")) $("fittracks").click(); // the wide dock and Fit tracks exclude each other: both together hid every column
  $("dockwide").setAttribute("aria-expanded", String(on)); $("dockwide").textContent = on ? "Narrow" : "Expand";
  if (S.DOC && S.SCORE) renderEda();
}
window.addEventListener("resize", () => { clearTimeout(S.resizeT); S.resizeT = setTimeout(() => { DHEAD.j = -2; DHEAD.xs = null; if (S.DOC && S.SCORE) { renderEda(); if (S.MAP && !$("panel-map").hidden) renderMap(true); } }, 150); });
export function dockHeading() {
  const l = layerById(S.selLayer), tr = S.DOC?.tracks.find((t) => t.id === S.selTrack);
  const rg = tr && REG.track === tr.id ? (tr.regions || []).find((r) => r.id === REG.id) : null;
  $("dock-h").textContent = DOCK.sec === "harmony" ? "Take harmony" : DOCK.sec === "sound" ? (rg ? `Region: ${rg.name || rg.id} on ${tr.name || tr.id}` : `Track sound${tr ? `: ${tr.name || tr.id}` : ""}`) : `Layer styling${l ? `: ${l.name || l.id}` : ""}`;
}
$("dockwide").addEventListener("click", () => { setDockWide(!DOCK.wide); say(DOCK.wide ? "Styling dock expanded" : "Styling dock narrowed"); });
for (const k of DSECS) $(`dt-${k}`).addEventListener("click", () => showDock(k));
$("docktabs").addEventListener("keydown", (e) => {
  const i = DSECS.indexOf(DOCK.sec);
  if (e.key === "ArrowRight" || e.key === "ArrowLeft") { e.preventDefault(); showDock(DSECS[(i + (e.key === "ArrowRight" ? 1 : 2)) % 3], true); }
});
