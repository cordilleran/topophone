// Drafts: the takes being edited, kept in this browser so a closed or discarded tab loses nothing.
// Each is an entry of its own, so writing one never touches another. A page writes over a draft only
// while it is as that page last wrote or opened it; a draft another tab has changed is left, and the
// page starts a new one. A pack keeps MAX; past that the oldest goes, and the page says so.
export const MAX = 8;
const P = (pack) => `sg.studio.draft.${pack}.`;
const parse = (k) => { try { const d = JSON.parse(localStorage.getItem(k)); return d && d.plan && typeof d.plan === "object" ? d : null; } catch (_) { return null; } };
const tag = () => `${Date.now().toString(36)}${Math.random().toString(36).slice(2, 8)}`;
const keys = (pack) => Object.keys(localStorage).filter((k) => k.startsWith(P(pack)) && !k.slice(P(pack).length).includes("."));
// Newest first, as [{ slot: { id, v }, ...draft }].
export function drafts(pack) {
  try {
    carry(pack);
    return keys(pack).map((k) => [k.slice(P(pack).length), parse(k)]).filter(([, d]) => d).map(([id, d]) => ({ ...d, slot: { id, v: d.v } })).sort((a, b) => b.at - a.at);
  } catch (_) { return []; } // no storage here
}
export function forget(pack) { try { for (const k of keys(pack)) localStorage.removeItem(k); } catch (_) { /* no storage here */ } }
// Writes a draft into its slot, or into a new one. Gives the slot and how many old drafts went, or null.
export function keep(pack, d, slot) {
  try {
    const now = slot && parse(P(pack) + slot.id), id = now && now.v === slot.v ? slot.id : tag(), v = tag();
    // Room first, then the write: near the storage quota, writing first dropped the newest edit.
    const old = drafts(pack).filter((x) => x.slot.id !== id).slice(MAX - 1);
    for (const x of old) localStorage.removeItem(P(pack) + x.slot.id);
    localStorage.setItem(P(pack) + id, JSON.stringify({ ...d, v }));
    return { slot: { id, v }, dropped: old.length };
  } catch (_) { return null; } // private mode, or full
}
// The two slots of the first version, and the names they grew.
function carry(pack) {
  for (const k of ["now", "before"]) {
    const from = `sg.studio.draft.${k}.${pack}`, d = parse(from);
    if (!d) continue;
    d.label = String(d.label ?? "").replace(/^(?:Draft .{3,16}\d\d?:\d\d(?:\s[ap]\.?m\.?)?: )+/i, "");
    localStorage.setItem(P(pack) + tag(), JSON.stringify({ ...d, v: tag() }));
    localStorage.removeItem(from);
  }
}
export const when = (ms) => new Date(ms).toLocaleString([], { month: "short", day: "numeric", hour: "2-digit", minute: "2-digit" });
