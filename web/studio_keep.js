// The studio: packs of your own data kept in this browser, saved and deleted. Split from studio.js (Wiring).
import { forget } from "./draft.js";
import { dropPack, keepPack, MAX_TAKES, packDoc } from "./pack.js";
import { el } from "./studio_ui.js";
import { $, cmd, madeWith, S, toast } from "./studio_state.js";
import { renderSteps } from "./studio_render.js";
import { openEntry, takePlans } from "./studio_playback.js";
import { DRAFT_PLANS } from "./studio_edits.js";
export const OWNS = new Map(); // packs made from opened files, this visit only (the browser's copy is in pack.js)
// Whether your data is kept in this browser as well as in the saved file: asked once per
// browser, since on a shared computer a private table would otherwise stay until deleted.
export const KEEP = "sg.studio.keep";
export const NOT_KEPT = "you chose to keep nothing in this browser";
export function keepAllowed() {
  let v = null; try { v = localStorage.getItem(KEEP); } catch (_) { return "this browser's storage is not available"; }
  if (v === "yes" || v === "no") return v === "yes";
  const yes = window.confirm("Keep your data in this browser as well, so a reload keeps it?\n\nOK: kept here until you delete it. Cancel: your data is not kept here (only the take you are editing, as a draft), and Save pack still writes the file. On a shared computer, choose Cancel.\n\nAsked once in this browser.");
  try { localStorage.setItem(KEEP, yes ? "yes" : "no"); } catch (_) {}
  return yes;
}
// Save pack… in the pack menu, beside Open your data…, whenever a pack of your own is open (it was
// in the Steps box, which hides for a take with no stepped shaper).
export const SAVE_ACTION = "do.save";
export function renderPackMenu() {
  const sel = $("entry"), o = [...sel.options].find((x) => x.value === SAVE_ACTION);
  if (!S.ENTRY?.own) { o?.remove(); return; }
  if (!o) sel.insertBefore(new Option("Save pack…", SAVE_ACTION), [...sel.options].find((x) => x.value === "do.open") || null);
}
// The takes a pack saves: each take in the menu, and each draft opened from it (its edits are in
// the session under the draft's name); a draft not opened is only in this browser.
// A take that cannot be read is named in `failed`, never left out in silence.
export function packTakes(failed = []) {
  return [...$("take").options].filter((o) => !DRAFT_PLANS.has(o.value) && !o.value.startsWith("do.")).flatMap((o) => {
    const label = (o.value.startsWith("draft_") ? o.dataset.label || o.textContent : o.textContent.replace(/^Opened: /, "")).slice(0, 80);
    try { const t = cmd("plan.get", { name: o.value }); delete t.kind; return [{ label, take: { ...t, sources: cmd("take.sources", { name: o.value }).sources, made_with: madeWith() } }]; } catch (e) { failed.push(`${label} (${String(e?.message || e).slice(0, 80)})`); return []; }
  });
}
export function savePack() {
  const failed = [], takes = packTakes(failed);
  if (failed.length) { toast(`Not saved: ${failed.length === 1 ? "a take" : `${failed.length} takes`} could not be read: ${failed.join("; ")}.`, 10000); return null; }
  // Never cut in silence: the file is the real copy.
  if (takes.length > MAX_TAKES) { toast(`A pack holds at most ${MAX_TAKES} takes; this one has ${takes.length}. Delete some, then save.`, 8000); return null; }
  const doc = packDoc(S.ENTRY, takes, madeWith());
  const a = el("a", { href: URL.createObjectURL(new Blob([JSON.stringify(doc)], { type: "application/json" })), download: `${String(S.ENTRY.title).replace(/^Your data: /, "").replace(/[^A-Za-z0-9._-]+/g, "-").slice(0, 60)}.sgpack.json` });
  document.body.append(a); a.click(); a.remove(); setTimeout(() => URL.revokeObjectURL(a.href), 4000);
  const ent = S.ENTRY; // the pack saved, even if another opens before storage answers
  if (keepAllowed() === true) keepPack(doc).then((k) => { ent.kept = k; if (S.ENTRY === ent) renderSteps(); }).catch((e) => toast(`Saved to the file, but this browser could not keep a copy: ${String(e?.message || e).slice(0, 120)}`, 8000));
  toast(`Saved ${a.download}: ${doc.sources.length} source${doc.sources.length === 1 ? "" : "s"} and ${doc.takes.length} take${doc.takes.length === 1 ? "" : "s"}. That file is the real copy.`, 8000);
  return doc;
}
export async function deletePack(ask = true) {
  const e = S.ENTRY;
  if (!e?.own) return false;
  if (ask && !window.confirm(`Delete ${e.title} from this browser, with its drafts? A saved pack file is not touched.`)) return false;
  forget(e.id); await dropPack(e.id); OWNS.delete(e.id);
  [...$("entry").options].find((o) => o.value === e.id)?.remove();
  const next = S.CAT.entries.find((x) => takePlans(x).length);
  $("entry").value = next.id; await openEntry(next);
  // Again after the switch (opening the next pack saves the last draft of this one), and the
  // view settings, whose keys hold the pack's id.
  forget(e.id);
  try { for (const k of Object.keys(localStorage)) if (k.startsWith(`sg.studio.eda.${e.id}.`)) localStorage.removeItem(k); } catch (_) {}
  toast(`Deleted ${e.title} from this browser, with its drafts.`);
  return true;
}
