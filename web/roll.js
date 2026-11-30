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

// engine_b.js as a plain script: the synth deck where it is imported, the asset loader reading
// the inlined bytes, no export keywords. Refuses an engine that still imports or fetches.
async function engineText() {
  let eng = await (await get("engine_b.js")).text();
  const imp = 'import { DECK, Deck, Kit } from "./synth.js";';
  if (eng.split(imp).length !== 2) throw new Error("engine_b.js: expected one import of the synth deck");
  eng = eng.replace(imp, () => "");
  eng = (await (await get("synth.js")).text()) + "\n" + eng;
  const a = eng.indexOf("export async function loadAssets"), b = eng.indexOf("// Re-decodes into another context");
  if (a < 0 || b < a) throw new Error("engine_b.js: the asset loader moved");
  eng = eng.slice(0, a) + `async function loadAssets(ctx) {
  const bytes = (s) => Uint8Array.from(atob(s), (c) => c.charCodeAt(0)).buffer;
  const A = JSON.parse(document.getElementById("assets").textContent);
  const zones = {};
  for (const [k, zs] of Object.entries(A.zones)) zones[k] = await Promise.all(zs.map(async (z) => ({ midi: z.midi, loop: z.loop, buf: await ctx.decodeAudioData(bytes(z.b64)) })));
  return { zones, ir: await ctx.decodeAudioData(bytes(A.ir)) };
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
  const zones = {};
  for (const k of kinds) zones[k] = await Promise.all(man[k].map(async (z) => ({ midi: z.midi, ...(z.loop ? { loop: z.loop } : {}), b64: b64(await (await get(z.url)).arrayBuffer()) })));
  const assets = { zones, ir: b64(await (await get(man.ir.url)).arrayBuffer()) };
  const fill = { SCORE: safeJson(o.score), WORDS: safeJson(o.words), RENDER: safeJson(o.render), ASSETS: safeJson(assets), TAKE: safeJson(o.take), META: safeJson({ ...o.meta, legend: o.legend }), ENGINE: await engineText() };
  const tpl = await (await get("roll_template.html")).text();
  const marks = [...tpl.matchAll(/@@([A-Z]+)@@/g)].map((m) => m[1]).sort();
  if (JSON.stringify(marks) !== JSON.stringify(Object.keys(fill).sort())) throw new Error(`roll_template.html markers ${marks} do not match`);
  return tpl.replace(/@@([A-Z]+)@@/g, (_, k) => fill[k]);
}
