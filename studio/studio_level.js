// The studio: the take's level, measured offline, and the meter. Split from studio.js (Wiring).
import { assetsFor, levelFrom, levelSampled, renderDry, SAMPLED_OVER, scoreKinds } from "./engine_b.js";
import { job } from "./progress.js";
import { openMix } from "./mix.js";
import { $, cmd, diag, S } from "./studio_state.js";
// A take is measured offline on Play and on export, never after an edit: a measure renders the
// whole take, and on a long take that ran for seconds after every edit (the quiet packs needed the
// volume turned well up). Its loud passages (the 95th percentile of 0.4 s RMS) are brought to
// -14 dBFS, with the peak kept under 0.9 at the output. The take's own dynamics are kept: this is
// one gain for the whole take, never a leveller that rides the data. Play after an edit measures
// the take as it is then; the gain goes down at once and up only while stopped, so playing never
// jumps louder. A take over SAMPLED_OVER seconds is measured from a sample of it (levelSampled in
// engine_b.js: the loudest-looking stretches and others spread through it), not rendered whole.
export const FIRST_MAKEUP = 0.35; // until a take has been measured
export const LEVEL = { settle: null, take: null, makeup: 1, rms95: null, peak: null, ms: null, passes: 0, sampled: 0 };
export const levelKey = () => `${S.TAKE}@${cmd("take.log", { take: S.TAKE }).rev}`;
const MEASURE_HZ = 22050;
export const measured = () => !!LEVEL.take?.startsWith(`${S.TAKE}@`);
export function applyLevel() {
  if (!S.GRAPH) return;
  // The one time the level rises while playing: a take that started before it was measured.
  if (LEVEL.settle === S.TAKE) { LEVEL.settle = null; S.GRAPH.setVolume(S.GRAPH.vol, LEVEL.makeup, S.PLAYER?.playing ? 1.5 : 0.03); return; }
  if (!S.PLAYER?.playing || LEVEL.makeup < S.GRAPH.makeup) S.GRAPH.setVolume(S.GRAPH.vol, LEVEL.makeup);
}
async function levelOf(score, early, stop) {
  score = openMix(score); // the filter open and the space at its plain amount (D182)
  const long = score.duration > SAMPLED_OVER, up = job(long ? "Measuring the level from a sample of the take" : "Measuring the level");
  let dry;
  try {
    S.MEASURE_ASSETS ??= assetsFor(new OfflineAudioContext(2, 1, MEASURE_HZ), S.ASSETS).catch((e) => { S.MEASURE_ASSETS = null; throw e; });
    const A = await S.MEASURE_ASSETS;
    await A.ensure?.(scoreKinds(score));
    if (long) return await levelSampled(score, A, S.RENDER, MEASURE_HZ, early, stop, up);
    dry = await renderDry(score, A, S.RENDER, MEASURE_HZ, up, stop);
  } finally { up.end(); }
  if (!dry) return null;
  return levelFrom(dry, S.RENDER, MEASURE_HZ, early);
}
export async function measureLevel() {
  if (!S.ASSETS || !S.SCORE || LEVEL.take === levelKey()) return applyLevel();
  if (S.LEVEL_RUN) { await S.LEVEL_RUN; return measureLevel(); }
  const key = levelKey(), t = performance.now(), gen = S.entryGen, score = S.SCORE, take = S.TAKE;
  // What is too loud comes down after the first pass, before the check passes finish.
  S.LEVEL_RUN = levelOf(score, (k) => { if (gen === S.entryGen && S.GRAPH && k < S.GRAPH.makeup) S.GRAPH.setVolume(S.GRAPH.vol, k); }, () => gen !== S.entryGen || S.TAKE !== take);
  let m;
  try { m = await S.LEVEL_RUN; } finally { S.LEVEL_RUN = null; }
  if (!m || gen !== S.entryGen || S.TAKE !== take) { if (gen === S.entryGen && S.TAKE !== take && S.ASSETS && S.PLAYER?.playing) levelSoon(); return; }
  // An edit made meanwhile: this measure still lowers what is too loud. The take is measured again
  // only when Play's first measure has not settled yet (the next Play or an export measures it).
  Object.assign(LEVEL, { take: key, sampled: 0, ...m, ms: Math.round(performance.now() - t) });
  if (key === levelKey()) applyLevel();
  else { if (S.GRAPH && m.makeup < S.GRAPH.makeup) S.GRAPH.setVolume(S.GRAPH.vol, m.makeup); if (LEVEL.settle === S.TAKE && S.PLAYER?.playing) levelSoon(); }
}
// On Play, a moment after the press (a burst of presses measures once).
export function levelSoon() {
  clearTimeout(S.LEVEL_TIMER);
  S.LEVEL_TIMER = setTimeout(() => { measureLevel().catch((e) => diag.errors.push(`level: ${e.message}`)); }, 400);
}
export const PEAK = { max: 0, now: 0 };
export function meter() {
  const p = S.GRAPH && S.PLAYER?.playing ? S.GRAPH.peak() : 0;
  PEAK.now = Math.max(p, PEAK.now * 0.92); PEAK.max = Math.max(PEAK.max, p);
  $("meter").firstElementChild.style.width = `${Math.min(100, Math.sqrt(PEAK.now) * 100).toFixed(1)}%`;
}
