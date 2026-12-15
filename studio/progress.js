// What the page is waiting for, as a percentage in the status bar. A wait under 300 ms shows
// nothing. Each job is { label, done, total }; with no total yet the bar has no percentage.
const jobs = new Map();
let shown = false, timer = 0, told = "";
let box = null, sayIt = () => {};
export function mountProgress(el, say) { box = el; sayIt = say; }
function draw() {
  if (!box) return;
  const j = [...jobs.values()].pop();
  box.hidden = !j || !shown;
  if (!j) return;
  const bar = box.querySelector("progress"), txt = box.querySelector("span");
  // Never backwards: a total can grow while files are still being found.
  const pct = j.total > 0 ? (j.pct = Math.max(j.pct ?? 0, Math.min(99, Math.floor((100 * j.done) / j.total)))) : null;
  if (pct == null) bar.removeAttribute("value"); else bar.value = pct;
  bar.setAttribute("aria-label", j.label);
  txt.textContent = pct == null ? `${j.label}…` : `${j.label} ${pct}%`;
  // A screen reader hears the start of a wait, once, not every step of it.
  if (shown && told !== j.label) { told = j.label; sayIt(`${j.label}…`); }
}
// Starts a job: call the returned function with (done, total), and .end() when it is over.
export function job(label) {
  const id = Symbol(label), j = { label, done: 0, total: 0 };
  jobs.set(id, j);
  if (!timer && !shown) timer = setTimeout(() => { timer = 0; shown = jobs.size > 0; draw(); }, 300);
  const f = (done, total) => { j.done = Math.max(j.done, done); j.total = total; draw(); };
  f.end = () => { jobs.delete(id); if (!jobs.size) { shown = false; told = ""; clearTimeout(timer); timer = 0; } draw(); };
  return f;
}
export const progress = () => [...jobs.values()].map((j) => ({ ...j }));
// Bytes of the files read while a pack opens: one total over every file in flight.
let files = null;
export async function reading(label, work) {
  const up = job(label), mine = { up, done: 0, total: 0, known: true }, was = files;
  files = mine;
  try { return await work(); } finally { if (files === mine) files = was; up.end(); }
}
export function counted(r) {
  const m = files, n = Number(r.headers.get("content-length"));
  if (!m || !r.body) return r;
  if (n > 0) m.total += n; else m.known = false;
  const tell = new TransformStream({ transform(c, k) { m.done += c.byteLength; m.up(m.done, m.known ? m.total : 0); k.enqueue(c); } });
  return new Response(r.body.pipeThrough(tell), { status: r.status, headers: r.headers });
}
