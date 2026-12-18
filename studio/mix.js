// The whole-mix stage: everything heard passes here, after the master gain. A low-pass (the
// whole-mix filter, 0.4.5), the compressor, then the soft ceiling. The live graph, the offline
// render and the dry mix's compressor pass (the WAV) all build it here, so they cannot drift apart.

// The output's soft ceiling: unchanged up to 0.9, then bent toward 0.99.
export const ceiling = (x) => { const a = Math.abs(x); return a <= 0.9 ? x : Math.sign(x) * (0.9 + 0.09 * Math.tanh((a - 0.9) / 0.09)); };

// The filter's corner law, the page's alone (the score holds values 0 to 1, no hertz): 0 is
// 200 Hz, then equal octave steps to 20 kHz; at 0.999 and above the filter is open, its corner at
// the context's Nyquist frequency, where a low-pass passes the signal unchanged. Resonance sets
// the peak at the corner: none at 0 (Q -3 dB, the flattest), 9 dB at 1.
export const FLOOR_HZ = 200, TOP_HZ = 20000, OPEN = 0.999, GLIDE = 0.04;
export const cornerHz = (v, sr) => (v >= OPEN ? sr / 2 : Math.min(sr / 2, FLOOR_HZ * (TOP_HZ / FLOOR_HZ) ** Math.max(0, v)));
export const resonanceQ = (r = 0) => -3 + 12 * r;
// The corner in words: "open", or "darker, 800 Hz" (a law value, so the same on every device).
export const cornerWords = (v) => { if (v >= OPEN) return "open"; const f = FLOOR_HZ * (TOP_HZ / FLOOR_HZ) ** Math.max(0, v); return `darker, ${f < 1000 ? Math.round(f / 10) * 10 : Math.round(f / 100) * 100} Hz`; };

// `B` is the render spec's engine.b. Returns {input, lp, comp, out, lim}: connect a source to
// `input`, and `out` to the destination. The filter starts open. Without `limit` the stage ends at
// the compressor.
export function mixStage(c, B, limit = true) {
  const lp = c.createBiquadFilter(), comp = c.createDynamicsCompressor();
  lp.type = "lowpass"; lp.frequency.value = c.sampleRate / 2; lp.Q.value = resonanceQ(0);
  comp.threshold.value = B.comp_threshold_db; comp.ratio.value = B.comp_ratio; comp.attack.value = B.comp_attack; comp.release.value = B.comp_release;
  lp.connect(comp);
  const st = { input: lp, lp, comp, out: comp, lim: null };
  if (limit) {
    // The last stage: a soft ceiling. Up to 0.9 the signal passes unchanged; above it, it bends
    // toward 0.99 and never past it, so a loud edit distorts gently, never as a hard clip, until
    // the page has measured the level again.
    const pre = c.createGain(), lim = c.createWaveShaper(), curve = new Float32Array(16385);
    pre.gain.value = 1 / 16;
    for (let i = 0; i < curve.length; i++) curve[i] = ceiling(((i / (curve.length - 1)) * 2 - 1) * 16);
    lim.curve = curve;
    comp.connect(pre).connect(lim);
    st.out = lim; st.lim = lim;
  }
  return st;
}

// The score's mix line as knots [[t, value]], or null: each point is reached at its own time,
// gliding from the point before over the step before it (the last bar to start before it), and
// held between, so the filter holds through a gap and through steps that do not change it.
// `key` "space" reads the space line (0.4.5 P1) the same way.
export function mixLine(score, key = "filter") {
  const P = score?.mix?.[key];
  if (!P?.length) return null;
  const starts = (score.bars || []).map((b) => b.t), k = [[P[0][0], P[0][1]]];
  for (let i = 1, j = 0; i < P.length; i++) {
    const [t, v] = P[i], [tp, vp] = P[i - 1];
    while (j < starts.length && starts[j] < t) j++;
    const s = Math.max(tp, j > 0 ? starts[j - 1] : tp);
    if (s > k.at(-1)[0] && s < t) k.push([s, vp]);
    k.push([t, v]);
  }
  return k;
}
// The line's value at song time t: held before the first knot and after the last.
export function lineAt(k, t) {
  if (!k) return 1;
  if (t <= k[0][0]) return k[0][1];
  if (t >= k.at(-1)[0]) return k.at(-1)[1];
  let lo = 0, hi = k.length - 1;
  while (hi - lo > 1) { const m = (lo + hi) >> 1; if (k[m][0] <= t) lo = m; else hi = m; }
  const [a, va] = k[lo], [b, vb] = k[hi];
  return va + ((t - a) / (b - a)) * (vb - va);
}

// Puts a score's mix on a stage: its resonance, and for an offline render the whole line from
// song time 0 (an exponential ramp in hertz is a straight line in the value).
export function mixWhole(st, score, sr) {
  spaceFrom(st, score, 0);
  const k = mixLine(score), f = st.lp.frequency;
  st.lp.Q.value = resonanceQ(score?.mix?.resonance);
  if (!k) return;
  f.setValueAtTime(cornerHz(k[0][1], sr), 0);
  for (const [t, v] of k) f.exponentialRampToValueAtTime(cornerHz(v, sr), t);
}

// Live play (the Player's side). `lineTo` schedules the line for song [a, b] at audio t0 + song,
// as the look-ahead asks for each window, leaving out what falls before audio time `after` (a
// glide under way). `lineGlide` moves the corner from `from` (a value, at a swap) or from where
// it is (at a wrap) to the line's value at song time `song`, over GLIDE seconds from audio `at`;
// it returns the glide's end.
export function lineTo(lp, k, t0, a, b, after = 0) {
  if (!lp || !k) return;
  const f = lp.frequency, sr = lp.context.sampleRate;
  for (const [t, v] of k) if (t > a && t < b && t0 + t > after) f.exponentialRampToValueAtTime(cornerHz(v, sr), t0 + t);
  if (t0 + b > after) f.exponentialRampToValueAtTime(cornerHz(lineAt(k, b), sr), t0 + b);
}
export function lineGlide(lp, k, at, song, from = null) {
  if (!lp) return 0;
  const f = lp.frequency, sr = lp.context.sampleRate;
  if (from != null) { f.cancelScheduledValues(at); f.setValueAtTime(cornerHz(from, sr), at); }
  f.exponentialRampToValueAtTime(cornerHz(lineAt(k, song), sr), at + GLIDE);
  return at + GLIDE;
}

// The space (0.4.5 P1 and P2): the reverb's return, scaled from SPACE_LO (at 0) to SPACE_HI (at 1)
// times the render spec's wet gain (the amount, P1), and shared between two returns with equal
// power (the tail, P2): the hall, and a short copy of it made at load (the same samples under an
// exponential window, SHORT_S long). At 0 the short one plays alone, at 1 the hall. The short
// return is raised to carry the hall's energy where a note's weight lies (`shortIr`), so the space
// moves the tail's length and leaves the P1 amount as designed. The Graph puts its hall return on the stage as `wet`, with the
// spec's gain as `wet0`, its send as `send`, its master as `ret` and the hall as `ir`. The short
// return is made only for a score with a space line (two convolvers cost a phone); without one the
// hall's return stays at the spec's gain. The level is measured with the space at that plain amount
// and the filter open (D182): `openMix` is the score without its mix.
export const SPACE_LO = 0.3, SPACE_HI = 1.6, SHORT_S = 1.2, SHORT_DB = 60;
export const spaceGain = (v, base) => base * (SPACE_LO + (SPACE_HI - SPACE_LO) * v);
export const openMix = (score) => (score?.mix ? { ...score, mix: undefined } : score);
// The short copy of a response: its first SHORT_S seconds, falling SHORT_DB over them, and `k`, the
// gain that gives its return the hall's energy below about MATCH_HZ, where a note's weight lies (the
// window takes the long low tail, so over all frequencies the copy is brighter). The page scales
// each response to one level per sample, so each energy is counted per sample. Made once per response.
export const MATCH_HZ = 500;
const SHORT = new WeakMap();
const lowPerSample = (b, n) => {
  const a = Math.exp((-2 * Math.PI * MATCH_HZ) / b.sampleRate);
  let lo = 0, all = 0;
  for (let c = 0; c < b.numberOfChannels; c++) { const x = b.getChannelData(c); let y = 0; for (let i = 0; i < n; i++) { y = (1 - a) * x[i] + a * y; lo += y * y; all += x[i] * x[i]; } }
  return (lo / Math.max(all, 1e-30)) * n;
};
export const K_MOST = 8;
export function shortIr(ir) {
  if (SHORT.has(ir)) return SHORT.get(ir);
  const n = Math.min(ir.length, Math.round(SHORT_S * ir.sampleRate));
  if (!(n > 0)) return null; // an empty response has no short copy
  const r = ((SHORT_DB / 20) * Math.LN10) / n;
  const buffer = new AudioBuffer({ numberOfChannels: ir.numberOfChannels, length: n, sampleRate: ir.sampleRate });
  for (let c = 0; c < ir.numberOfChannels; c++) { const s = ir.getChannelData(c), d = buffer.getChannelData(c); for (let i = 0; i < n; i++) d[i] = s[i] * Math.exp(-r * i); }
  // A response silent below MATCH_HZ would give no finite gain: then 1, and never above K_MOST.
  const k = Math.sqrt(lowPerSample(ir, ir.length) / lowPerSample(buffer, n)), out = { buffer, k: Number.isFinite(k) && k > 0 ? Math.min(k, K_MOST) : 1 };
  SHORT.set(ir, out);
  return out;
}
// The stage's short return, made the first time a space line asks for it (silent until scheduled).
// Its convolver is kept on the stage (`shortConv`) so `dropShort` and the Graph's dispose can let go of it.
function shortOf(st) {
  if (st.short || !st.send || !st.ir) return st.short || null;
  const s = shortIr(st.ir);
  if (!s) return null;
  const c = st.wet.context, conv = new ConvolverNode(c, { buffer: s.buffer }), g = new GainNode(c, { gain: 0 });
  st.send.connect(conv).connect(g).connect(st.ret);
  st.short = g; st.shortConv = conv; st.shortK = s.k;
  return g;
}
// Lets go of the short return: the second convolver stops costing anything. Only where it is
// silent (a stop has glided it to 0), or at the Graph's end.
export function dropShort(st) {
  if (!st?.short) return;
  st.send?.disconnect(st.shortConv); st.shortConv.disconnect(); st.short.disconnect();
  st.short = null; st.shortConv = null; st.shortK = 0;
}
// The two returns' gains at a value of the space: [hall, short], equal power between them.
const pair = (st, v) => { const g = spaceGain(v, st.wet0), a = (v * Math.PI) / 2; return [g * Math.sin(a), g * Math.cos(a) * (st.shortK || 1)]; };
const gainsAt = (st, k, t) => (k ? pair(st, lineAt(k, t)) : [st.wet0, 0]);
const gains = (st) => [st.wet.gain, st.short?.gain];
// The space line: the score's knots, with SUB points on each straight stretch, so the equal-power
// shares (a sine and a cosine) are followed closely by straight ramps between them.
const SUB = 8;
export function spaceLine(score) {
  const k = mixLine(score, "space");
  if (!k) return null;
  const out = [k[0]];
  for (let i = 1; i < k.length; i++) {
    const [a, va] = k[i - 1], [b, vb] = k[i];
    if (va !== vb) for (let j = 1; j < SUB; j++) out.push([a + ((b - a) * j) / SUB, va + ((vb - va) * j) / SUB]);
    out.push(k[i]);
  }
  return out;
}
// An offline graph that starts at song time `from` (a part of the dry mix, or 0): the line from
// there, at audio time song - from, so each part follows the line as the whole take does.
export function spaceFrom(st, score, from = 0) {
  const k = spaceLine(score);
  if (!k || !st?.wet) return;
  shortOf(st);
  gains(st).forEach((g, i) => {
    if (!g) return;
    g.setValueAtTime(gainsAt(st, k, from)[i], 0);
    for (const [t, v] of k) if (t > from) g.linearRampToValueAtTime(pair(st, v)[i], t - from);
  });
}
// Live play: the space line for song [a, b] at audio t0 + song, as `lineTo` for the filter; and
// at a start, a wrap or a swap a move over GLIDE seconds from audio `at` to the line at song time
// `song`, from the line `was` at `wasSong` when given (true: this line), else from where it is.
// Nothing when neither line has one.
export function spaceTo(st, k, t0, a, b, after = 0) {
  if (!st?.wet || !k) return;
  gains(st).forEach((g, i) => {
    if (!g) return;
    for (const [t, v] of k) if (t > a && t < b && t0 + t > after) g.linearRampToValueAtTime(pair(st, v)[i], t0 + t);
    if (t0 + b > after) g.linearRampToValueAtTime(gainsAt(st, k, b)[i], t0 + b);
  });
}
export function spaceGlide(st, k, at, song, was = null, wasSong = song) {
  if (!st?.wet || (!k && !was)) return;
  if (k) shortOf(st);
  gains(st).forEach((g, i) => {
    if (!g) return;
    if (was !== null) { g.cancelScheduledValues(at); g.setValueAtTime(gainsAt(st, was === true ? k : was, wasSong)[i], at); }
    g.linearRampToValueAtTime(gainsAt(st, k, song)[i], at + GLIDE);
  });
}
// At a stop: the filter opens and the space goes back to the spec's gain over GLIDE, from where
// each is, so a note heard while stopped (a level's audition) or in another take passes a plain
// stage. A start, a wrap and a swap set both again.
export function stageRest(st, at) {
  if (!st?.lp) return;
  const f = st.lp.frequency;
  f.cancelScheduledValues(at); f.setValueAtTime(f.value, at); f.exponentialRampToValueAtTime(st.lp.context.sampleRate / 2, at + GLIDE);
  if (st.wet) gains(st).forEach((g, i) => { if (!g) return; g.cancelScheduledValues(at); g.setValueAtTime(g.value, at); g.linearRampToValueAtTime(i ? 0 : st.wet0, at + GLIDE); });
}
