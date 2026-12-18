// The studio's export: the roll, one HTML file that plays the current take from disk
// with nothing fetched. It fills web/roll_template.html as scripts/roll.py does (the same markers,
// the same engine preparation; keep the two in step), with the score and words this page built.
import { get } from "./sources.js";

// Every < and > escaped, so no take text can open a script-data comment.
const safeJson = (v) => JSON.stringify(v).replace(/</g, "\\u003c").replace(/>/g, "\\u003e");

function b64(buf) {
  const u = new Uint8Array(buf);
  let s = "";
  for (let i = 0; i < u.length; i += 0x8000) s += String.fromCharCode.apply(null, u.subarray(i, i + 0x8000));
  return btoa(s);
}

// engine_b.js as a plain script: the synth deck and the loop queue where they are imported, the asset loader reading
// the inlined bytes, no export keywords. Refuses an engine that still imports or fetches.
async function engineText() {
  let eng = await (await get("engine_b.js")).text();
  const imp = 'import { DECK, Deck, Kit } from "./synth.js";';
  if (eng.split(imp).length !== 2) throw new Error("engine_b.js: expected one import of the synth deck");
  eng = eng.replace(imp, () => "");
  const imq = 'import { pick, schedule } from "./loop_queue.js";'; // the loop queue, pure, goes in where it is imported
  if (eng.split(imq).length !== 2) throw new Error("engine_b.js: expected one import of the loop queue");
  const lq = await (await get("loop_queue.js")).text();
  eng = eng.replace(imq, () => lq);
  const imm = 'import { ceiling, dropShort, lineAt, lineGlide, lineTo, mixLine, mixStage, mixWhole, openMix, resonanceQ, spaceFrom, spaceGlide, spaceLine, spaceTo, stageRest } from "./mix.js";'; // the whole-mix stage, likewise
  if (eng.split(imm).length !== 2) throw new Error("engine_b.js: expected one import of the mix stage");
  eng = eng.replace(imm, () => "");
  eng = `${await (await get("mix.js")).text()}\n${eng}`;
  eng = `${await (await get("synth.js")).text()}\n${await (await get("line_chart.js")).text()}\n${await (await get("voices.js")).text()}\n${eng}`;
  const a = eng.indexOf("export async function loadAssets"), b = eng.indexOf("// Re-decodes into another context");
  if (a < 0 || b < a) throw new Error("engine_b.js: the asset loader moved");
  eng = eng.slice(0, a) + `async function loadAssets(ctx) {
  const bytes = (s) => Uint8Array.from(atob(s), (c) => c.charCodeAt(0)).buffer;
  const A = JSON.parse(document.getElementById("assets").textContent);
  const zones = {};
  // At most four decodes at once, as in the studio (Firefox on Android refuses good files when many decode together).
  let busy = 0; const queue = [];
  const dec = async (s) => {
    if (busy >= 4) await new Promise((go) => queue.push(go));
    busy++;
    try { return await ctx.decodeAudioData(bytes(s)); } finally { busy--; queue.shift()?.(); }
  };
  for (const [k, zs] of Object.entries(A.zones)) zones[k] = await Promise.all(zs.map(async (z) => ({ midi: z.midi, loop: z.loop, fixed: z.fixed, buf: await dec(z.b64) })));
  if (A.kit) zones.kit = Object.fromEntries(await Promise.all(Object.entries(A.kit).map(async ([d, ls]) => [d, await Promise.all(ls.map(async (l) => ({ ...l, b64: null, bufs: await Promise.all(l.b64.map((x) => dec(x))) })))])));
  return { zones, ir: await dec(A.ir) };
}
` + eng.slice(b);
  eng = eng.replace(/^export /gm, "");
  if (/\b(import|fetch)\b/.test(eng)) throw new Error("the engine still imports or fetches something; the roll cannot carry it");
  return eng;
}

// `o`: { score, words (one per bar), legend, render, take, meta: {title, lede, version, credits, made} }
export async function makeRoll(o) {
  const man = await (await get("samples/manifest.json")).json();
  const kinds = [...new Set([...o.score.notes.map((n) => n.kind), ...(o.score.drone.length ? ["drone"] : [])])].filter((k) => Array.isArray(man[k])).sort();
  // Only the samples this score reaches: of each kind, those nearest to some note it plays.
  const zones = {}, url64 = async (u) => b64(await (await get(u)).arrayBuffer());
  const pitches = (k) => [...new Set([...o.score.notes.filter((n) => n.kind === k).map((n) => n.midi), ...(k === "drone" ? o.score.drone.map((d) => d.midi) : [])])];
  const near = (zs, p) => zs.reduce((m, z) => (Math.abs(z.midi - p) < Math.abs(m.midi - p) ? z : m));
  for (const k of kinds) { const use = new Set(pitches(k).map((p) => near(man[k], p))); zones[k] = await Promise.all(man[k].filter((z) => use.has(z)).map(async (z) => ({ midi: z.midi, ...(z.loop ? { loop: z.loop } : {}), ...(z.fixed ? { fixed: true } : {}), b64: await url64(z.url) }))); }
  const struck = [...new Set((o.score.hits || []).filter((h) => h.kit).map((h) => h.drum))].filter((d) => man.kit?.[d]).sort(), kit = {};
  for (const d of struck) kit[d] = await Promise.all(man.kit[d].map(async ({ urls, ...l }) => ({ ...l, b64: await Promise.all(urls.map(url64)) })));
  const assets = { zones, ...(struck.length ? { kit } : {}), ir: b64(await (await get(man.ir.url)).arrayBuffer()) };
  const fill = { SCORE: safeJson(o.score), WORDS: safeJson(o.words), RENDER: safeJson(o.render), ASSETS: safeJson(assets), TAKE: safeJson(o.take), META: safeJson({ ...o.meta, legend: o.legend }), ENGINE: await engineText() };
  const tpl = await (await get("roll_template.html")).text();
  const marks = [...tpl.matchAll(/@@([A-Z]+)@@/g)].map((m) => m[1]).sort();
  if (JSON.stringify(marks) !== JSON.stringify(Object.keys(fill).sort())) throw new Error(`roll_template.html markers ${marks} do not match`);
  return tpl.replace(/@@([A-Z]+)@@/g, (_, k) => fill[k]);
}
