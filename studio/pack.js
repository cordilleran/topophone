// A pack of your own: one file, `sg-pack/1`, with the sources as opened,
// the takes, the import answers, the tables they answered (0.4.5 R2, optional), and `private`. The file is the real copy; the browser keeps one
// too (IndexedDB), so a reload keeps the pack, and the page says which is which. Drafts stay in
// localStorage under the pack's id, as for every pack. Nothing is sent anywhere.
import { OWN, isOwn } from "./own.js";

export const SCHEMA = "sg-pack/1";
export const MAX_TAKES = 32;

// The pack file for an opened entry: its sources (with their own ids, so the takes still name
// them), the takes given ({label, take}), and the answers of any import with the table each
// answered (`tables[k]` is the table `imports[k]` was answered on, by its source's id), so a
// source can be recoded later. A pack with no table kept leaves the key out.
export function packDoc(entry, takes, madeWith) {
  return {
    schema: SCHEMA, id: entry.id, title: entry.title, private: true, ...(madeWith ? { made_with: madeWith } : {}),
    ...(entry.credits ? { credit: entry.credits.slice(0, 1000) } : {}),
    sources: entry.docs.map((d) => ({ name: d.name, source: d.doc })),
    takes,
    ...(entry.imports?.length ? { imports: entry.imports } : {}),
    ...(entry.tables?.length ? { tables: entry.tables } : {}),
  };
}

// A pack file's text to the files ownEntry reads, the takes and the answers. Refuses in words.
export function readPack(text, name = "pack") {
  let j; try { j = typeof text === "string" ? JSON.parse(text) : text; } catch (e) { throw new Error(`${name}: not a JSON file (${String(e.message).slice(0, 80)})`); }
  if (j?.schema !== SCHEMA) throw new Error(`${name}: not a pack (${SCHEMA})`);
  if (j.private !== true) throw new Error(`${name}: a pack of your own is marked private`);
  // The pack's own id keys its drafts and its browser copy: it must be one of your own too.
  if (!isOwn(j.id) || !/^[A-Za-z0-9_.-]{1,64}$/.test(j.id)) throw new Error(`${name}: the pack has no id of your own (${OWN}…)`);
  if (!Array.isArray(j.sources) || !j.sources.length) throw new Error(`${name}: a pack has at least one source`);
  if (!Array.isArray(j.takes) || j.takes.length > MAX_TAKES) throw new Error(`${name}: takes is a list of at most ${MAX_TAKES}`);
  const files = j.sources.map((s, k) => {
    const id = s?.source?.descriptor?.id;
    // A pack's sources keep the ids they were opened under, and those are always "own.": a pack
    // can never name a starter pack's source and take its licence or links.
    if (!isOwn(id)) throw new Error(`${name}: source ${k + 1} has no id of your own (${OWN}…)`);
    return { name: String(s.name || `source ${k + 1}`).slice(0, 120), text: JSON.stringify(s.source), json: s.source, keepId: id };
  });
  const takes = j.takes.map((t, k) => {
    // A null entry or a null take is refused here, naming its place (a null take gave a raw error).
    if (!t || typeof t !== "object" || !t.take || typeof t.take !== "object" || Array.isArray(t.take)) throw new Error(`${name}: take ${k + 1} of ${j.takes.length} is not a take (an object with a take in it)`);
    return { label: String(t.label || t.take.title || `Take ${k + 1}`).replace(/[\u0000-\u001f\u007f]/g, " ").slice(0, 80), take: t.take };
  });
  // The tables kept (0.4.5 R2): each {id, name, text}, by the id of a source of this pack. A pack
  // without them (0.4.3) opens as before; its imported sources cannot be recoded.
  if (j.tables != null && !Array.isArray(j.tables)) throw new Error(`${name}: tables is a list`);
  const ids = new Set(files.map((f) => f.keepId)), had = new Set();
  const tables = (j.tables || []).map((t, k) => {
    if (!t || typeof t !== "object" || typeof t.id !== "string" || typeof t.name !== "string" || typeof t.text !== "string") throw new Error(`${name}: table ${k + 1} is not a table ({id, name, text})`);
    if (!ids.has(t.id)) throw new Error(`${name}: table ${k + 1} (${t.name.slice(0, 60)}) names no source of the pack`);
    // One table a source, so there are never more tables than sources.
    if (had.has(t.id)) throw new Error(`${name}: table ${k + 1} (${t.name.slice(0, 60)}) names a source another table names`);
    had.add(t.id);
    return { id: t.id, name: t.name.slice(0, 120), text: t.text };
  });
  return { id: j.id, title: String(j.title || name).slice(0, 80), files, takes, imports: Array.isArray(j.imports) ? j.imports : [], tables };
}

// ---- The browser's copy. Each call opens the database and closes it; any failure
// (private mode, storage refused, no IndexedDB) answers null and the page says so.
const DB = "sg.studio.packs", STORE = "packs", META = "meta";
// Two stores: the packs, and a small index of them ({id, title, at}), so listing the packs for the
// menu never reads their data (a getAll on the packs read every source into memory).
function db() {
  return new Promise((res, rej) => {
    if (!globalThis.indexedDB) { rej(new Error("no browser storage here")); return; }
    const q = indexedDB.open(DB, 2);
    q.onupgradeneeded = () => {
      const d = q.result, t = q.transaction;
      if (!d.objectStoreNames.contains(STORE)) d.createObjectStore(STORE);
      if (!d.objectStoreNames.contains(META)) {
        const m = d.createObjectStore(META);
        // A browser that kept packs before the index: index them once.
        t.objectStore(STORE).openCursor().onsuccess = (e) => { const c = e.target.result; if (c) { m.put({ id: c.key, title: c.value.doc.title, at: c.value.at }, c.key); c.continue(); } };
      }
    };
    q.onsuccess = () => res(q.result);
    q.onerror = () => rej(q.error || new Error("browser storage refused"));
  });
}
async function tx(stores, mode, f) {
  const d = await db();
  try {
    return await new Promise((res, rej) => { const t = d.transaction(stores, mode), r = f(t); t.oncomplete = () => res(r?.result); t.onerror = () => rej(t.error); t.onabort = () => rej(t.error || new Error("storage full")); });
  } finally { d.close(); }
}
// Keeps a pack in this browser: true, or the reason it could not.
export async function keepPack(doc) {
  try {
    const at = Date.now();
    await tx([STORE, META], "readwrite", (t) => { t.objectStore(META).put({ id: doc.id, title: doc.title, at }, doc.id); return t.objectStore(STORE).put({ doc, at }, doc.id); });
    return true;
  } catch (e) { return String(e?.message || e); }
}
export async function keptPacks() {
  try { return (await tx([META], "readonly", (t) => t.objectStore(META).getAll())) || []; } catch (_) { return []; }
}
export async function keptPack(id) {
  try { return (await tx([STORE], "readonly", (t) => t.objectStore(STORE).get(id)))?.doc ?? null; } catch (_) { return null; }
}
export async function dropPack(id) {
  try { await tx([STORE, META], "readwrite", (t) => { t.objectStore(META).delete(id); return t.objectStore(STORE).delete(id); }); return true; } catch (_) { return false; }
}
