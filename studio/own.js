// Your own data (0.3): source files opened from disk become a private pack. Nothing is sent; the
// page names no source. Ids get the prefix "own." and a hash of the file, so an opened source can
// never take a starter pack's licence, links or drafts. Its take is the engine's blank take
// (take.blank): every field, no song. The page names no shaper kind.
import { fromSourceJson } from "./sources.js";

export const OWN = "own.";
export const isOwn = (id) => typeof id === "string" && id.startsWith(OWN);
export const MAX_FILES = 16;
// Values in all the files of a pack (each file is held to sources.js MAX_ELEMENTS on its own).
export const MAX_PACK_VALUES = 2e7;

// FNV-1a 32: an id for the content, not a security check (crypto.subtle is missing on plain http).
export function fnv(text) {
  let h = 0x811c9dc5;
  for (let i = 0; i < text.length; i++) { h ^= text.charCodeAt(i); h = Math.imul(h, 0x01000193) >>> 0; }
  return h.toString(16).padStart(8, "0");
}
const plain = (s, n = 40) => String(s).replace(/[^A-Za-z0-9_-]/g, "_").slice(0, n) || "source";

// What each opened source says of itself: credit, licence and address, from its own variables only.
export function linksOf(reads) {
  return reads.map((r) => {
    const seen = new Map();
    for (const m of Object.values(r.descriptor.variables)) {
      const a = m.attributes || {};
      if (!a.credit && !a.licence && !a.address) continue;
      const p = { name: a.credit || r.descriptor.id, licence: a.licence || "no licence given in the file", ...(a.address ? { url: a.address } : {}) };
      seen.set(JSON.stringify(p), p);
    }
    return { id: r.descriptor.id, parts: [...seen.values()] };
  });
}

// Files ({name, text}, and json when the caller parsed text already) to a pack entry with its
// reads and a blank take. Refuses in words.
export function ownEntry(files) {
  if (!files.length) throw new Error("no file");
  if (files.length > MAX_FILES) throw new Error(`at most ${MAX_FILES} files at once`);
  const reads = [], docs = [], seen = new Set();
  for (const f of files) {
    let j; try { j = f.json && typeof f.json === "object" ? f.json : JSON.parse(f.text); } catch (e) { throw new Error(`${f.name}: not a JSON file (${String(e.message).slice(0, 80)})`); }
    let r; try { r = fromSourceJson(j); } catch (e) { throw new Error(`${f.name}: ${e.message}`); }
    // A file opened from disk gets an id from its content; a pack's source keeps the "own." id it
    // was opened under (pack.js checks the prefix), so the pack's takes still name it.
    const id = f.keepId && isOwn(f.keepId) && /^[A-Za-z0-9_.-]{1,64}$/.test(f.keepId) ? f.keepId : `${OWN}${fnv(f.text)}.${plain(r.descriptor.id)}`.slice(0, 64);
    if (seen.has(id)) throw new Error(`${f.name}: the same file twice`);
    seen.add(id);
    r.descriptor = { ...r.descriptor, id, kind: "sg-source-json", path_hint: String(f.name).slice(0, 120) };
    reads.push(r);
    const values = reads.reduce((n, x) => n + Object.values(x.arrays).reduce((m, a) => m + a.length, 0), 0);
    if (values > MAX_PACK_VALUES) throw new Error(`${f.name}: more than ${MAX_PACK_VALUES} values in all the files together; open fewer files, or a shorter window or longer step`);
    docs.push({ name: String(f.name).slice(0, 120), doc: { ...j, descriptor: { ...j.descriptor, id } } });
  }
  const names = files.map((f) => String(f.name).slice(0, 60));
  return { id: `${OWN}${fnv([...seen].sort().join(" "))}`, own: true, reads, docs, title: `Your data: ${names.length === 1 ? names[0] : `${names.length} files`}`,
    credits: linksOf(reads).flatMap((s) => s.parts.map((p) => `${p.name} (${p.licence})`)).join("; "),
    plans: [{ name: "blank", kind: "take/1", label: "Blank take", blank: true }] };
}
