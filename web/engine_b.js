// Engine B: plays a workbench score (sg-score/3) with Web Audio, matched to engine A
// (scripts/render_a.py): the same VSCO 2 CE files and layers per event kind, and the gains, sends
// and releases of one render spec. The audio clock (ctx.currentTime) is the master; the page follows it.

// The render spec both engines read (sg-render/1, data/render.json): shared keys by event
// kind, plus engine B's declared differences. Unknown keys are refused, so a spec this engine
// cannot honour never plays silently. Engine B stays an uncalibrated preview of engine A.
import { DECK, Deck, Kit } from "./synth.js";
import { pick, schedule } from "./loop_queue.js";
import { ceiling, dropShort, lineAt, lineGlide, lineTo, mixLine, mixStage, mixWhole, openMix, resonanceQ, spaceFrom, spaceGlide, spaceLine, spaceTo, stageRest } from "./mix.js";

const KIND_KEYS = new Set(["instrument", "gain", "send", "octave_offset", "lp", "release", "band_hz"]);
// The drum bus: optional, 0.5 and dry when absent (the Brewer mixes drums dry, centred).
const B_OPT = new Set(["drum_gain", "drum_send"]);
const B_KEYS = new Set(["master_gain", "send_highpass_hz", "comp_threshold_db", "comp_ratio", "comp_attack", "comp_release", "noise_rms", "noise_seed", "drone_attack_max"]);
export function checkRender(r) {
  if (r?.schema !== "sg-render/1") throw new Error("render spec: expected sg-render/1");
  const only = (o, keys, at) => { for (const key of Object.keys(o || {})) if (!keys.includes(key)) throw new Error(`render spec: ${at}${key} is unknown to engine B`); };
  only(r, ["schema", "shared", "engine"], "");
  only(r.shared, ["kinds", "reverb", "seed"], "shared.");
  only(r.shared?.reverb, ["ir", "seconds", "bright", "wet_gain"], "shared.reverb.");
  only(r.engine, ["a", "b"], "engine.");
  // Kind names come from the score's note kinds and its drone and texture lanes; the spec names
  // them, this file does not (interface done-test 2). A kind is plain lowercase.
  for (const name of Object.keys(r.shared?.kinds || {})) if (!/^[a-z][a-z0-9_]{0,31}$/.test(name)) throw new Error(`render spec: kind ${name} is not a plain name`);
  // A synthesised kind names its voice: the synth deck's organ or one of the deck's voices
  // (web/synth.js, studio 11-28).
  for (const [name, v] of Object.entries(r.shared?.kinds || {})) if (String(v.instrument).startsWith("synth:") && v.instrument !== "synth:organ" && !DECK.includes(String(v.instrument).slice(6))) throw new Error(`render spec: shared.kinds.${name}.instrument ${v.instrument} is unknown to engine B`);
  const k = r.shared?.kinds || {};
  for (const need of ["drone", "texture"]) if (!k[need]) throw new Error(`render spec: no kind ${need}`);
  for (const [name, v] of Object.entries(k)) for (const key of Object.keys(v)) if (!KIND_KEYS.has(key)) throw new Error(`render spec: shared.kinds.${name}.${key} is unknown to engine B`);
  // Numbers must be numbers: a string or NaN would reach a gain node.
  for (const [name, v] of Object.entries(k)) for (const key of ["gain", "send", "octave_offset", "lp", "release"]) if (key in v && !Number.isFinite(v[key])) throw new Error(`render spec: shared.kinds.${name}.${key} must be a finite number`);
  for (const [name, v] of Object.entries(k)) if ("release" in v && !(v.release > 0)) throw new Error(`render spec: shared.kinds.${name}.release must be above 0`);
  const b = r.engine?.b || {};
  for (const key of Object.keys(b)) if (!B_KEYS.has(key) && !B_OPT.has(key)) throw new Error(`render spec: engine.b.${key} is unknown to engine B`);
  for (const key of B_OPT) if (key in b && !Number.isFinite(b[key])) throw new Error(`render spec: engine.b.${key} must be a finite number`);
  for (const key of B_KEYS) if (!Number.isFinite(b[key])) throw new Error(`render spec: engine.b.${key} is missing`);
  return r;
}

export async function loadAssets(ctx, base = "", onFile = null) {
  const get = async (url, init) => { const r = await fetch(base + url, init); if (!r.ok) throw new Error(`${url}: HTTP ${r.status}`); return r; };
  const man = await (await get("samples/manifest.json")).json();
  let done = 0, total = 1; // the reverb, read last
  // A sample that will not decode is fetched once more past the cache (a stored copy may be bad),
  // and a second failure names the file and the context's rate, so a report says which decode failed.
  // At most four decodes run at once: Firefox on Android refuses good files as "invalid content"
  // when many decode together, so a failed one also waits and tries again on its own.
  let busy = 0; const queue = [];
  const slot = async (f) => {
    if (busy >= 4) await new Promise((go) => queue.push(go));
    busy++;
    try { return await f(); } finally { busy--; queue.shift()?.(); }
  };
  const once = (url, init) => slot(async () => ctx.decodeAudioData(await (await get(url, init)).arrayBuffer()));
  const dec = async (url, n = 1) => {
    total += n;
    let b;
    try { b = await once(url); } catch (_) {
      await new Promise((go) => setTimeout(go, 250));
      try { b = await once(url, { cache: "reload" }); } catch (e) { throw new Error(`${url} at ${ctx.sampleRate} Hz: ${e?.message || e}`); }
    }
    onFile?.(++done, total);
    return b;
  };
  const zones = {}, loading = new Map();
  // The manifest's core kinds load now; any other sampled kind loads the first time a score
  // uses it (ensure), so the boot carries only what every take may need.
  const ensure = (kinds) => Promise.all([...new Set(kinds)].filter((k) => Array.isArray(man[k]) && !zones[k]).map((k) => {
    if (!loading.has(k)) loading.set(k, Promise.all(man[k].map(async (z) => ({ midi: z.midi, loop: z.loop, fixed: z.fixed, buf: await dec(z.url) })))
      .then((zs) => { zones[k] = zs; }, (e) => { loading.delete(k); throw e; }));
    return loading.get(k);
  }));
  // The sampled kit: drum -> layers, softest first; a layer plays up to an amplitude.
  const one = ensure;
  const kit = async () => { zones.kit ??= Promise.all(Object.entries(man.kit).map(async ([d, ls]) => [d, await Promise.all(ls.map(async (l) => ({ ...l, bufs: await Promise.all(l.urls.map((u) => dec(u))) })))])).then((x) => { zones.kit = Object.fromEntries(x); }, (e) => { delete zones.kit; throw e; }); await zones.kit; };
  const every = async (kinds) => { await Promise.all([one(kinds), kinds.includes("kit") && man.kit ? kit() : null]); };
  await ensure(man.core ?? Object.keys(man).filter((k) => Array.isArray(man[k])));
  return { zones, ensure: every, ir: await dec(man.ir.url, 0) };
}

// The sampled kinds a score plays (its notes and its drone).
export const scoreKinds = (score) => [...(score.notes ?? []).map((n) => n.kind), ...((score.drone ?? []).length ? ["drone"] : []), ...((score.hits ?? []).some((h) => h.kit) ? ["kit"] : [])];

// Re-decodes into another context's sample rate when needed (OfflineAudioContext).
export async function assetsFor(ctx, assets) {
  if (assets && Object.values(assets.zones)[0]?.[0]?.buf.sampleRate === ctx.sampleRate) return assets;
  return loadAssets(ctx);
}

// The synth deck's organ (Sound Channel Brewer dsp.js, SPECTRA.organ, our own code, copied
// 11-28): seven partials, peak-normalised, with its -1 dB trim and its "soft" envelope
// (attack up to 25 ms). Engine A sums the same partials (scripts/render_a.py, organ()).
export const ORGAN = [[1, 1], [2, 0.7], [3, 0.5], [4, 0.35], [6, 0.25], [8, 0.18], [10, 0.1]];
export const ORGAN_TRIM = 10 ** (-1 / 20);
const synthKind = (K, kind) => String(K[kind]?.instrument).startsWith("synth:");

function nearest(zones, midi) {
  let best = zones[0];
  for (const z of zones) if (Math.abs(z.midi - midi) < Math.abs(best.midi - midi)) best = z;
  return best;
}

// A bowed sample fades at its end, so looping the whole of it would drop to silence and click at
// every turn. This is a copy that loops over its steady part: from 1 s to the last moment within
// 6 dB of its median level, the last second crossfaded into the second before the loop starts.
const heldLoops = new WeakMap();
function heldLoop(ctx, buf) {
  if (heldLoops.has(buf)) return heldLoops.get(buf);
  const sr = buf.sampleRate, w = Math.round(0.1 * sr), x = buf.getChannelData(0), rms = [];
  for (let i = 0; i + w <= x.length; i += w) { let s = 0; for (let j = i; j < i + w; j++) s += x[j] * x[j]; rms.push(Math.sqrt(s / w)); }
  const body = rms.slice(Math.floor(rms.length * 0.1), Math.ceil(rms.length * 0.6)).sort((p, q) => p - q), med = body[body.length >> 1] ?? 0;
  let last = rms.length - 1;
  while (last > 0 && rms[last] < med / 2) last--;
  const b = Math.max(1, (last + 1) * w), fade = Math.round(Math.min(1, b / sr / 4) * sr), a = Math.max(fade, Math.round(Math.min(1, b / sr / 3) * sr));
  const out = ctx.createBuffer(buf.numberOfChannels, b, sr);
  for (let ch = 0; ch < buf.numberOfChannels; ch++) {
    const s = buf.getChannelData(ch), d = out.getChannelData(ch);
    d.set(s.subarray(0, b));
    for (let i = 0; i < fade; i++) { const k = (Math.PI / 2) * (i / fade); d[b - fade + i] = s[b - fade + i] * Math.cos(k) + s[a - fade + i] * Math.sin(k); }
  }
  const L = { buf: out, a: a / sr, b: b / sr };
  heldLoops.set(buf, L);
  return L;
}

export class Graph {
  constructor(ctx, assets, nVoices, render, limit = true) {
    this.ctx = ctx;
    this.assets = assets;
    const K = checkRender(render).shared.kinds, B = render.engine.b;
    this.K = K; this.B = B;
    const c = ctx;
    this.master = c.createGain();
    this.master.gain.value = B.master_gain;
    // The whole-mix stage (mix.js): the whole-mix filter, the compressor, then the soft ceiling.
    this.stage = mixStage(c, B, limit);
    this.comp = this.stage.comp; this.out = this.stage.out; if (limit) this.lim = this.stage.lim;
    this.master.connect(this.stage.input);
    this.out.connect(c.destination);
    // The output meter: a peak read at the output, for the page's meter.
    this.vol = 1; this.makeup = 1;
    this.meter = c.createAnalyser(); this.meter.fftSize = 2048; this.out.connect(this.meter);
    this.meterBuf = new Float32Array(this.meter.fftSize);
    this.reverb = c.createConvolver();
    this.reverb.buffer = assets.ir;
    const sendHp = c.createBiquadFilter(); sendHp.type = "highpass"; sendHp.frequency.value = B.send_highpass_hz;
    const wet = c.createGain(); wet.gain.value = render.shared.reverb.wet_gain; Object.assign(this.stage, { wet, wet0: wet.gain.value, send: sendHp, ret: this.master, ir: assets.ir }); // the space scales it and adds the short tail (mix.js)
    sendHp.connect(this.reverb).connect(wet).connect(this.master);
    const bus = (r) => {
      const g = c.createGain(); g.gain.value = r.gain;
      let head = g;
      if (r.lp) { const f = c.createBiquadFilter(); f.type = "lowpass"; f.frequency.value = r.lp; g.connect(f); head = f; }
      head.connect(this.master);
      const s = c.createGain(); s.gain.value = r.send; head.connect(s).connect(sendHp);
      return g;
    };
    // One bus per kind in the spec, and per note kind one gain per voice (for solo).
    this.bus = Object.fromEntries(Object.entries(K).map(([k, r]) => [k, bus(r)]));
    this.drums = bus({ gain: B.drum_gain ?? 0.5, send: B.drum_send ?? 0 });
    this.kit = new Kit(c);
    this.drone = this.bus.drone;
    this.texture = this.bus.texture;
    this.voiceOf = {};
    for (const k of Object.keys(K)) if (k !== "drone" && k !== "texture") this.voiceOf[k] = Array.from({ length: nVoices }, () => { const g = c.createGain(); g.connect(this.bus[k]); return g; });
    if (Object.values(K).some((r) => r.instrument === "synth:organ")) {
      const real = new Float32Array(11), imag = new Float32Array(11);
      for (const [h, a] of ORGAN) imag[h] = a;
      this.organ = c.createPeriodicWave(real, imag); // normalised to peak 1, as the deck's table
    }
    this.deck = new Deck(c);
    this.live = new Set();
    this.held = new Set(); // drone and texture sources, with their gains, so a swap can fade them
    const n = c.sampleRate * 2, nb = c.createBuffer(2, n, c.sampleRate);
    let seed = B.noise_seed;
    const amp = 2 * Math.sqrt(3) * B.noise_rms; // uniform noise at the spec's rms, as engine A
    for (let ch = 0; ch < 2; ch++) { const d = nb.getChannelData(ch); for (let i = 0; i < n; i++) { seed = (seed * 1664525 + 1013904223) >>> 0; d[i] = (seed / 4294967296 - 0.5) * amp; } }
    this.noise = nb;
  }

  solo(v) { for (const gs of Object.values(this.voiceOf)) gs.forEach((g, i) => g.gain.setTargetAtTime(v == null || v === i ? 1 : 0, this.ctx.currentTime, 0.02)); }

  track(src, end) { this.live.add(src); src.onended = () => this.live.delete(src); src.stop(end); }
  // A held source plays through its own fade gain, which no envelope automates, so a swap or a
  // wrap can fade it cleanly mid-curve (a ramp on the envelope's own gain threw
  // inside a texture curve and left the source playing).
  hold(src, when, out, also = []) { const f = this.ctx.createGain(); f.connect(out); const h = { src, f, when, also }; this.held.add(h); src.addEventListener("ended", () => this.held.delete(h)); return f; }

  // Fades every drone and texture source out over 60 ms from `at` (a live swap or a loop wrap),
  // so the held layers can restart from the new score without a click. Notes ring on.
  fadeHeld(at) {
    for (const h of this.held) {
      // Not yet started at `at` (in the look-ahead): silent from `at`, never heard.
      try { h.f.gain.setValueAtTime(h.when >= at ? 0 : 1, at); h.f.gain.linearRampToValueAtTime(0, at + 0.06); } catch (_) { /* context closed */ }
      for (const x of [h.src, ...h.also]) { try { x.stop(at + 0.07); } catch (_) { /* already stopped */ } }
    }
    this.held.clear();
  }

  // Stops everything with a 15 ms fade (no click), reverb tail included, then restores the level.
  stopAll() {
    const t = this.ctx.currentTime, gain = this.master.gain;
    gain.cancelScheduledValues(t); gain.setValueAtTime(gain.value, t); gain.linearRampToValueAtTime(0, t + 0.015);
    for (const s of this.live) { try { s.stop(t + 0.02); } catch (_) { /* already stopped */ } }
    this.live.clear(); this.held.clear();
    gain.setValueAtTime(0, t + 0.03); gain.linearRampToValueAtTime(this.B.master_gain * this.vol * this.makeup, t + 0.05);
  }

  // Disconnects the whole graph (version switch), so old nodes do not pile up on the destination.
  // Master volume, a multiple of the render spec's master gain (0 to 2), ramped to avoid a click.
  // The take's make-up gain (the page measures the take offline) scales the same master.
  setVolume(v, makeup = this.makeup, ramp = 0.03) {
    this.vol = Math.max(0, Math.min(2, Number(v) || 0)); this.makeup = Math.max(0.05, Math.min(12, Number(makeup) || 1));
    const g = this.master.gain, t = this.ctx.currentTime;
    g.cancelScheduledValues(t); g.setValueAtTime(g.value, t); g.linearRampToValueAtTime(this.B.master_gain * this.vol * this.makeup, t + ramp);
  }
  peak() { this.meter.getFloatTimeDomainData(this.meterBuf); let p = 0; for (const x of this.meterBuf) { const a = Math.abs(x); if (a > p) p = a; } return p; }
  dispose() { this.stopAll(); this.deck.plucks.clear(); dropShort(this.stage); this.master.disconnect(); this.stage.lp.disconnect(); this.comp.disconnect(); this.lim?.disconnect(); this.meter.disconnect(); this.reverb.disconnect(); }

  // The Brewer's brightness channel (channels.js): a low-pass corner opening in equal octave steps,
  // 300 Hz at 0 to 4.8 kHz at 1. A note or drone with no brightness passes unfiltered.
  // Under a kind whose bus already has a low-pass, the corner opens up to that bus's own corner,
  // so the whole range stays audible.
  bright(into, b, kind) {
    if (b == null || !Number.isFinite(b)) return into;
    const f = this.ctx.createBiquadFilter(); f.type = "lowpass"; f.Q.value = 0.707;
    f.frequency.value = this.corner(b, kind);
    f.connect(into);
    return f;
  }
  corner(b, kind) {
    const top = Math.max(600, Math.min(4800, this.K[kind]?.lp ?? 4800));
    return 300 * (top / 300) ** Math.max(0, Math.min(1, b));
  }

  // Follow: a carried note with a level path moves to each step's level, through one gain
  // stage scaled by the level law against the note's own velocity. The level passes through
  // each step's value at the middle of that step and moves in a straight line between.
  follow(into, e, when, skip = 0) {
    const lv = e.levels;
    if (!Array.isArray(lv) || lv.length < 2) return into;
    const law = (v) => 0.35 + 0.65 * v, base = law(e.vel), at = (t) => when + (t - e.t - skip);
    const g = this.ctx.createGain(), p = g.gain;
    // The level at the start (a seek may land mid-note): the last point at or before it.
    let k = 0;
    while (k + 1 < lv.length && lv[k + 1][0] <= e.t + skip) k++;
    p.setValueAtTime(law(lv[k][1]) / base, when);
    const mid = (j) => lv[j][0] + 0.5 * (lv[Math.min(j + 1, lv.length - 1)][0] - lv[Math.max(j - 1, 0)][0]) / (j > 0 && j + 1 < lv.length ? 2 : 1);
    p.setValueAtTime(law(lv[k][1]) / base, Math.max(when, at(mid(k))));
    for (let j = k + 1; j < lv.length; j++) p.linearRampToValueAtTime(law(lv[j][1]) / base, Math.max(when, at(mid(j))));
    g.connect(into);
    return g;
  }

  // Swell: a note with an attack rises from silence over that many seconds, through
  // one gain stage in front of its pan, so every voice (sampled, deck, organ) swells the same way.
  swell(into, e, when, skip = 0) {
    if (!(e.attack > 0)) return into;
    const g = this.ctx.createGain(), left = e.attack - skip;
    if (left <= 0) g.gain.value = 1;
    else { g.gain.setValueAtTime(Math.max(0, skip / e.attack), when); g.gain.linearRampToValueAtTime(1, when + left); }
    g.connect(into);
    return g;
  }

  note(e, when, skip = 0) {
    const c = this.ctx;
    const kind = e.kind;
    if (!this.voiceOf[kind]) throw new Error(`no voice for note kind ${kind}`);
    if ((e.gain ?? 1) <= 0) return; // a closed fader
    if (synthKind(this.K, kind)) return this.synthNote(e, when, skip);
    // A sampled kind not loaded yet: ask for it and leave this note out (the next play has it).
    if (!this.assets.zones[kind]) { this.assets.ensure?.([kind]).catch(() => {}); return; }
    const z = nearest(this.assets.zones[kind], e.midi);
    const src = c.createBufferSource();
    src.buffer = z.buf;
    // A fixed sample (a struck thing with no pitch of its own) plays at its own speed.
    src.playbackRate.value = z.fixed ? 1 : 2 ** ((e.midi - z.midi) / 12);
    // A held voice's sample loops over its crossfaded tail, so a note holds as long as it lasts.
    if (z.loop) { src.loop = true; src.loopStart = z.loop[0]; src.loopEnd = Math.min(z.loop[1], z.buf.duration); }
    const g = c.createGain();
    const lvl = (0.35 + 0.65 * e.vel) * (e.gain ?? 1); // gain: the track fader, after the law
    const rel = this.K[kind].release ?? 0;
    const end = when + e.dur - skip + rel;
    g.gain.setValueAtTime(lvl, when);
    g.gain.setValueAtTime(lvl, Math.max(when, end - rel));
    g.gain.linearRampToValueAtTime(0, end);
    const p = c.createStereoPanner(); p.pan.value = e.pan;
    const into = this.follow(this.swell(this.bright(p, e.bright, kind), e, when, skip), e, when, skip);
    src.connect(g).connect(into); p.connect(this.voiceOf[kind][e.voice]);
    src.start(when, skip * src.playbackRate.value);
    this.track(src, end + 0.05);
  }

  // The organ: the same level law as a sampled note, the deck's soft attack, a linear release.
  synthNote(e, when, skip = 0) {
    const c = this.ctx, r = this.K[e.kind];
    if (r.instrument !== "synth:organ") {
      // A deck voice: its own envelope; the pan and the per-voice gain as for any note.
      const p = c.createStereoPanner(); p.pan.value = e.pan; p.connect(this.voiceOf[e.kind][e.voice]);
      const lvl = (0.35 + 0.65 * e.vel) * (e.gain ?? 1);
      const f = 440 * 2 ** ((e.midi + 12 * (r.octave_offset ?? 0) - 69) / 12);
      const into = this.follow(this.swell(this.bright(p, e.bright, e.kind), e, when, skip), e, when, skip);
      const n = this.deck.note(r.instrument.slice(6), f, lvl, Math.max(0.03, e.dur - skip), when, r.release, into);
      // The note's nodes go when its last source ends.
      let left = n.srcs.length;
      const tail = [...n.nodes, p, ...(into === p ? [] : [into])];
      for (const s of n.srcs) { this.live.add(s); s.onended = () => { this.live.delete(s); if (--left === 0) for (const x of tail) x.disconnect(); }; }
      return;
    }
    const o = c.createOscillator();
    o.setPeriodicWave(this.organ);
    o.frequency.value = 440 * 2 ** ((e.midi + 12 * (r.octave_offset ?? 0) - 69) / 12);
    const g = c.createGain();
    const lvl = (0.35 + 0.65 * e.vel) * (e.gain ?? 1) * ORGAN_TRIM, d = Math.max(0.03, e.dur - skip), a = Math.min(0.025, d / 2), rel = r.release ?? 0.08;
    g.gain.setValueAtTime(0, when);
    g.gain.linearRampToValueAtTime(lvl, when + a);
    g.gain.setValueAtTime(lvl, when + d);
    g.gain.linearRampToValueAtTime(0, when + d + rel);
    const p = c.createStereoPanner(); p.pan.value = e.pan;
    o.connect(g).connect(this.follow(this.swell(this.bright(p, e.bright, e.kind), e, when, skip), e, when, skip)); p.connect(this.voiceOf[e.kind][e.voice]);
    o.start(when);
    this.track(o, when + d + rel + 0.02);
  }

  // A run is one held sample. Its level and brightness move along r.path inside it: each new
  // step's value is reached within a third of the step, 0.4 s at most, so nothing starts again.
  droneRun(r, when, skip = 0) {
    const c = this.ctx;
    const z = nearest(this.assets.zones.drone, r.midi), L = heldLoop(c, z.buf);
    const src = c.createBufferSource();
    src.buffer = L.buf; src.loop = true;
    src.loopStart = L.a; src.loopEnd = L.b;
    src.playbackRate.value = 2 ** ((r.midi - z.midi) / 12);
    const g = c.createGain();
    const dur = r.dur - skip, law = 0.35 + 0.65 * 0.5;
    const path = r.path ?? [{ t: r.t, dur: r.dur, level: r.level, bright: r.bright }];
    const atk = Math.min(this.B.drone_attack_max, (r.gated ? path[0].dur : dur) / 3), hold = Math.max(atk, dur - 0.1), rel = this.K.drone.release ?? 0.8;
    g.gain.setValueAtTime(0, when);
    g.gain.linearRampToValueAtTime(1, when + atk);
    g.gain.setValueAtTime(1, when + hold);
    g.gain.linearRampToValueAtTime(0, when + dur + rel);
    // Moves a parameter along the path in song time, from the point a seek lands on.
    const move = (param, val) => {
      const from = r.t + skip;
      let k = 0;
      while (k + 1 < path.length && path[k + 1].t <= from) k++;
      const glide = (j) => Math.min(this.B.drone_attack_max, path[j].dur / 3, r.gated && j ? path[j - 1].dur / 3 : Infinity), into = k ? (from - path[k].t) / glide(k) : 1;
      if (into < 1) {
        param.setValueAtTime(val(path[k - 1]) + (val(path[k]) - val(path[k - 1])) * into, when);
        param.linearRampToValueAtTime(val(path[k]), when + (1 - into) * glide(k));
      } else param.setValueAtTime(val(path[k]), when);
      for (let j = k + 1; j < path.length; j++) {
        const at = when + (path[j].t - from);
        param.setValueAtTime(val(path[j - 1]), at);
        param.linearRampToValueAtTime(val(path[j]), at + glide(j));
      }
    };
    const lv = c.createGain();
    move(lv.gain, (x) => x.level * law);
    const bright = this.bright(this.hold(src, when, this.drone), path[0].bright, "drone");
    if (path.length > 1 && path[0].bright != null && Number.isFinite(path[0].bright)) { bright.frequency.cancelScheduledValues(0); move(bright.frequency, (x) => this.corner(x.bright, "drone")); }
    // Breathing: its own gain stage in front of the envelope's output, a curve in song
    // time from the phase origin, so a swap or a loop wrap lands in phase.
    let head = g;
    if (r.sway) {
      const [per, depth, origin] = r.sway, span = dur + rel, n = Math.max(2, Math.min(4096, Math.ceil(span * 20))), t0s = r.t + skip;
      const curve = Float32Array.from({ length: n }, (_, k) => 1 - (depth * (1 - Math.cos((2 * Math.PI * (t0s + (k / (n - 1)) * span - origin)) / per))) / 2);
      const sw = c.createGain(); sw.gain.setValueCurveAtTime(curve, when, span); g.connect(sw); head = sw;
    }
    src.connect(g); head.connect(lv).connect(bright);
    src.start(when);
    this.track(src, when + dur + rel + 0.1);
  }

  // A texture track may take a synth voice instead of the noise band: its
  // envelope then shapes a held tone at its own scale note (texture.midi), else the
  // drone's pitch (or C3), through that voice's bus.
  setTextureVoices(score) {
    this.texKinds = (score.tracks || []).map((t) => t.kind);
    this.texMidi = score.drone?.find((d) => d.midi != null)?.midi ?? 48;
  }
  // One drum hit: a cached buffer through a gain and a panner into the drum bus. Hits
  // ring on through a swap or a loop wrap, as notes do.
  hit(h, when) {
    if (!(h.amp > 0) || (h.gain ?? 1) <= 0) return;
    const c = this.ctx, src = c.createBufferSource();
    if (h.kit) { const layers = this.assets.zones.kit?.[h.drum]; if (layers) this.sampledHit(h, when, src, layers); else this.assets.ensure?.(["kit"]).catch(() => {}); return; }
    src.buffer = this.kit.buffer(h.drum, h.tune || 0, h.decay);
    const g = c.createGain(); g.gain.value = h.amp * (h.gain ?? 1);
    const p = c.createStereoPanner(); p.pan.value = Math.max(-1, Math.min(1, h.pan || 0));
    src.connect(g).connect(p).connect(this.drums);
    src.start(Math.max(when, c.currentTime)); this.track(src, Math.max(when, c.currentTime) + src.buffer.duration + 0.02);
  }
  // A sampled hit: the layer its loudness asks for, one of that layer's takes by its time (the same
  // every play). Layers are levelled at prep, so loudness is the hit's alone. Under 0.15 s of decay
  // the sample is cut short in proportion; from there it rings whole.
  sampledHit(h, when, src, layers) {
    const c = this.ctx, amp = h.amp * (h.gain ?? 1), L = layers.find((l) => h.amp <= l.upto) ?? layers.at(-1);
    const n = Math.round((h.t ?? 0) * 1000) % L.bufs.length, gain = amp * L.gain[n];
    src.buffer = L.bufs[n];
    src.playbackRate.value = 2 ** ((h.tune || 0) / 12);
    const t = Math.max(when, c.currentTime), full = src.buffer.duration / src.playbackRate.value, cut = Math.min(1, (h.decay ?? 0.15) / 0.15);
    const g = c.createGain(), p = c.createStereoPanner(); g.gain.setValueAtTime(gain, t);
    const len = cut < 1 ? Math.max(0.03, full * cut * cut) : full;
    if (cut < 1) { g.gain.setValueAtTime(gain, t + len * 0.3); g.gain.linearRampToValueAtTime(0, t + len); }
    p.pan.value = Math.max(-1, Math.min(1, h.pan || 0));
    src.connect(g).connect(p).connect(this.drums);
    src.start(t); this.track(src, t + len + 0.02);
  }
  textureBar(tx, when, skip = 0) {
    const c = this.ctx;
    const pts = tx.env.map((v) => (v == null ? 0 : v));
    if (!pts.some((v) => v > 0)) return;
    const dur = tx.dur - skip;
    if (dur <= 0.05) return;
    const k0 = Math.floor((skip / tx.dur) * (pts.length - 1));
    const curve = Float32Array.from(pts.slice(k0));
    const kind = tx.track != null ? this.texKinds?.[tx.track] : null, r = kind && kind !== "texture" ? this.K[kind] : null;
    if (r && String(r.instrument).startsWith("synth:") && this.bus[kind]) {
      const f = 440 * 2 ** (((tx.midi ?? this.texMidi) - 69) / 12), g = c.createGain(), out = c.createGain();
      out.gain.value = 0.6;
      g.gain.setValueAtTime(curve[0], when);
      if (curve.length > 1) g.gain.setValueCurveAtTime(curve, when, dur);
      const oscs = [[f, "sine", 1], [f * 2, "triangle", 0.35]].map(([fr, type, amp]) => { const o = c.createOscillator(); o.type = type; o.frequency.value = fr; const a = c.createGain(); a.gain.value = amp; o.connect(a).connect(g); return o; });
      // Both oscillators are tracked and faded, so Pause and a swap stop the octave too.
      g.connect(out).connect(this.hold(oscs[0], when, this.bus[kind], oscs.slice(1)));
      for (const o of oscs) { o.start(when); this.track(o, when + dur + 0.05); }
      return;
    }
    const src = c.createBufferSource(); src.buffer = this.noise; src.loop = true;
    const bp = c.createBiquadFilter(); bp.type = "bandpass";
    const [lo, hi] = this.K.texture.band_hz; bp.frequency.value = Math.sqrt(lo * hi); bp.Q.value = Math.sqrt(lo * hi) / (hi - lo);
    const g = c.createGain(); g.gain.setValueAtTime(curve[0], when);
    if (curve.length > 1) g.gain.setValueCurveAtTime(curve, when, dur);
    src.connect(bp).connect(g).connect(this.hold(src, when, this.texture));
    src.start(when, (((tx.t ?? when) + skip) * 7.3) % 1.5); // where in the noise, by the take's time: the same on every play
    this.track(src, when + dur + 0.02);
  }
  // A field_noise run: one noise source through one bandpass filter, level, brightness
  // compensation and pan, gliding at each step change over at most a quarter step and 0.25 s.
  noiseRun(r, when, skip = 0) {
    const dur = r.dur - skip;
    if (dur <= 0.005) return;
    const c = this.ctx, src = c.createBufferSource();
    src.buffer = this.noise; src.loop = true;
    const [lo, hi] = this.K.texture.band_hz;
    const fRef = Math.sqrt(lo * hi), Q = fRef / (hi - lo), sr = c.sampleRate;
    const bp = c.createBiquadFilter(); bp.type = "bandpass"; bp.Q.value = Q;
    const path = r.path, from = r.t + skip;
    let k = 0;
    while (k + 1 < path.length && path[k + 1].t <= from) k++;
    const glide = (j) => Math.min((path[j].stepDur ?? path[j].dur) / 4, 0.25);
    const move = (param, val, exp = false) => {
      const g0 = k ? glide(k) : 0, into = g0 > 0 ? (from - path[k].t) / g0 : 1;
      if (into < 1) {
        const v0 = val(path[k - 1]), v1 = val(path[k]);
        param.setValueAtTime(exp ? v0 * (v1 / v0) ** into : v0 + (v1 - v0) * into, when);
        if (exp) param.exponentialRampToValueAtTime(v1, when + (1 - into) * g0);
        else param.linearRampToValueAtTime(v1, when + (1 - into) * g0);
      } else param.setValueAtTime(val(path[k]), when);
      for (let j = k + 1; j < path.length; j++) {
        const at = when + (path[j].t - from), gj = glide(j);
        param.setValueAtTime(val(path[j - 1]), at);
        if (gj > 0) {
          if (exp) param.exponentialRampToValueAtTime(val(path[j]), at + gj);
          else param.linearRampToValueAtTime(val(path[j]), at + gj);
        } else param.setValueAtTime(val(path[j]), at);
      }
    };
    const lv = c.createGain();
    move(lv.gain, (x) => x.level * NOISE_GAIN, false);
    const fade = Math.min(0.03, dur / 2), env = c.createGain();
    env.gain.setValueAtTime(0, when);
    env.gain.linearRampToValueAtTime(1, when + fade);
    env.gain.setValueAtTime(1, when + dur - fade);
    env.gain.linearRampToValueAtTime(0, when + dur);
    let head = bp;
    if (r.bright != null) {
      move(bp.frequency, (x) => noiseBrightHz(x.bright), true);
      const comp = c.createGain();
      move(comp.gain, (x) => noiseBandGain(noiseBrightHz(x.bright), fRef, Q, sr), true);
      head.connect(comp); head = comp;
    } else bp.frequency.value = fRef;
    head.connect(lv).connect(env);
    head = env;
    if (path.some((x) => x.pan != null)) {
      const pan = c.createStereoPanner();
      move(pan.pan, (x) => Math.max(-1, Math.min(1, x.pan ?? 0)), false);
      head.connect(pan); head = pan;
    }
    src.connect(bp);
    head.connect(this.hold(src, when, this.texture));
    src.start(when, (Math.abs(r.t + skip) * 7.3) % 1.5);
    this.track(src, when + dur + 0.02);
  }
}

// The texture voice's gain is set for a faint background, 16 dB under an ocean drum at full level. A track
// of noise may lead, so it plays 12 dB over that: about as loud as a pad at the same fader.
export const NOISE_GAIN = 4;
// Band centre (250 Hz to 6,000 Hz, spaced evenly by ear) and discrete-time bandpass loudness
// compensation so RMS stays flat across brightness at fixed octave width.
export const noiseBrightHz = (b) => 250 * 24 ** Math.max(0, Math.min(1, b));
export function noiseBandGain(fc, fRef, Q, sr) {
  const power = (f) => {
    const a = Math.sin((2 * Math.PI * Math.min(f, sr * 0.45)) / sr) / (2 * Q);
    return a / (1 + a);
  };
  return Math.sqrt(power(fRef) / power(fc));
}

// Joins consecutive single-point texture steps (field_noise) of one track into one run with one
// noise source. A gap, a mute or a silent step ends the run.
export function noiseRuns(score) {
  const runs = [], lastOf = new Map();
  for (const x of score.texture || []) {
    if (x.env?.length !== 1) continue;
    const lv = x.env[0], key = x.track ?? -1;
    if (!(lv > 0)) { lastOf.delete(key); continue; }
    const br = x.bright ?? null, pn = x.pan ?? null, last = lastOf.get(key);
    if (last && (last.bright == null) === (br == null) && Math.abs(last.t + last.dur - x.t) < 1e-6) {
      last.dur += x.dur;
      const p = last.path.at(-1);
      if (Math.abs(p.level - lv) < 1e-9 && (p.bright ?? null) === br && (p.pan ?? null) === pn) p.dur += x.dur;
      else last.path.push({ t: x.t, dur: x.dur, stepDur: x.dur, level: lv, bright: br, pan: pn });
    } else {
      const r = { t: x.t, dur: x.dur, track: x.track, bright: br, path: [{ t: x.t, dur: x.dur, stepDur: x.dur, level: lv, bright: br, pan: pn }] };
      runs.push(r); lastOf.set(key, r);
    }
  }
  return runs.sort((a, b) => a.t - b.t);
}

// Joins consecutive drone bars of one track and pitch into a run, whose path carries each change
// of level or brightness. A silent bar, a new pitch or a new breathing ends the run.
export function droneRuns(score) {
  const runs = [];
  // Per track, so two drone tracks interleaved by time still join their own bars.
  const lastOf = new Map();
  for (const d of score.drone) {
    if (d.level <= 0 && !d.shut) continue;
    const key = d.track ?? -1, last = lastOf.get(key);
    if (last && last.midi === d.midi && (last.bright == null) === (d.bright == null) && String(last.sway ?? "") === String(d.sway ?? "") && Math.abs(last.t + last.dur - d.t) < 1e-6) {
      last.dur += d.dur;
      if (d.shut) last.gated = true;
      const p = last.path.at(-1);
      if (Math.abs(p.level - d.level) < 1e-9 && (p.bright ?? null) === (d.bright ?? null)) p.dur += d.dur;
      else last.path.push({ t: d.t, dur: d.dur, level: d.level, bright: d.bright });
    } else if (!d.shut) { const r = { ...d, path: [{ t: d.t, dur: d.dur, level: d.level, bright: d.bright }] }; runs.push(r); lastOf.set(key, r); }
  }
  // A run that ends shut ends where it last sounded.
  for (const r of runs) while (r.gated && r.path.length > 1 && r.path.at(-1).level <= 0) r.dur -= r.path.pop().dur;
  return runs.sort((x, y) => x.t - y.t);
}

// Look-ahead scheduler on the workbench transport: every 25 ms, asks the Session (sg-score's
// transport, through sg-web) what starts between the last horizon and 0.3 s ahead of the audio
// clock. Drone runs are joined here, as engine A joins them.
//
// Live play: `swap(score)` takes a rebuilt score without stopping (the caller holds
// the new plan in the Session first): notes already scheduled ring on (at most the 0.3 s
// look-ahead), held layers fade and restart from the new score. `setLoop(a, b)` plays the span
// [a, b) in song seconds over and over; the wrap is scheduled ahead like any event, and the clock
// (`now()`) follows it only when the audio reaches it. `queueLoop(Q)` plays Q after the loop
// playing ends (loop_queue.js says when, and why not); `onLoop(N)` is called when a queued loop is heard.
export class Player {
  constructor(graph, score, transport) {
    this.g = graph; this.tr = transport;
    this.load(score);
    this.playing = false; this.offset = 0; this.t0 = 0; this.timer = null; this.onEnd = null;
    this.loop = null; this.next = null; this.heard = null; this.onLoop = null;
    this.clock = []; // pending clock changes: {at (audio s), t0, loop}
  }
  load(score) {
    // A note kind the render spec gives no voice is refused, never played as another kind.
    for (const k of ["notes", "drone", "texture", "hits"]) score[k] ||= []; // an empty list is left out of a score
    const odd = score.notes.find((n) => !this.g.voiceOf[n.kind]);
    if (odd) throw new Error(`the render spec has no voice for note kind ${odd.kind}`);
    this.score = score; this.runs = droneRuns(score); this.texRuns = noiseRuns(score); this.tex = score.texture; this.line = mixLine(score); this.space = spaceLine(score); if (this.g.stage) this.g.stage.lp.Q.value = resonanceQ(score.mix?.resonance);
    this.g.setTextureVoices(score);
  }
  t0Now() {
    const t = this.g.ctx.currentTime;
    while (this.clock.length && this.clock[0].at <= t) {
      const c = this.clock.shift(); this.t0c = c.t0; this.wrapped = true;
      if (c.loop !== this.heard) { this.heard = c.loop; this.onLoop?.(c.loop); } // a queued loop is heard now
    }
    return this.t0c;
  }
  // During the 80 ms pre-roll the clock would read before `from`; hold it at `from` instead.
  now() {
    if (!this.playing) return this.offset;
    const s = this.g.ctx.currentTime - this.t0Now();
    return this.wrapped ? s : Math.max(this.started, s);
  }
  // Starts the held layers already under way at song time `from`, at audio time `this.t0 + from`.
  resume(from) {
    for (const r of this.runs) if (r.t < from && r.t + r.dur > from) this.g.droneRun(r, this.t0 + from, from - r.t); // skip keeps breathing in phase
    for (const r of this.texRuns) if (r.t < from && r.t + r.dur > from) this.g.noiseRun(r, this.t0 + from, from - r.t);
    for (const x of this.tex) if (x.env?.length !== 1 && x.t < from && x.t + x.dur > from) this.g.textureBar(x, this.t0 + from, from - x.t);
    this.ri = this.runs.findIndex((r) => r.t >= from); if (this.ri < 0) this.ri = this.runs.length;
    this.tri = this.texRuns.findIndex((r) => r.t >= from); if (this.tri < 0) this.tri = this.texRuns.length;
  }
  window(a, b) {
    const w = JSON.parse(this.tr.events(a, b));
    for (const i of w.notes) { const e = this.score.notes[i]; if (e) this.g.note(e, this.t0 + e.t); }
    for (const i of w.hits || []) { const h = this.score.hits[i]; if (h) this.g.hit(h, this.t0 + h.t); }
    for (const i of w.texture) { const x = this.tex[i]; if (x && x.env?.length !== 1) this.g.textureBar(x, this.t0 + x.t); }
    while (this.ri < this.runs.length && this.runs[this.ri].t < b) { const r = this.runs[this.ri++]; this.g.droneRun(r, this.t0 + r.t); }
    while (this.tri < this.texRuns.length && this.texRuns[this.tri].t < b) { const r = this.texRuns[this.tri++]; this.g.noiseRun(r, this.t0 + r.t); }
    lineTo(this.g.stage?.lp, this.line, this.t0, a, b, this.after); spaceTo(this.g.stage, this.space, this.t0, a, b, this.after); // the whole-mix lines, as the notes
  }
  start(from = this.offset) {
    if (this.playing) this.stop();
    const ctx = this.g.ctx;
    if (this.loop && (from < this.loop.a || from >= this.loop.b)) from = this.loop.a;
    this.offset = from; this.started = from; this.t0 = ctx.currentTime + 0.08 - from; this.t0c = this.t0; this.clock = []; this.wrapped = false; this.heard = this.loop;
    // A score without a space line lets go of a short return an earlier one made, once it is silent.
    if (!this.space && this.g.stage?.short) setTimeout(() => { if (!this.space) dropShort(this.g.stage); }, 200);
    this.playing = true; this.after = lineGlide(this.g.stage?.lp, this.line, ctx.currentTime, from, lineAt(this.line, from)); spaceGlide(this.g.stage, this.space, ctx.currentTime, from, true);
    this.resume(from);
    this.h = from;
    // The look-ahead and the wrap are loop_queue.js's `schedule`, on this Player's t0, h, loop and next.
    const hooks = { window: (a, b) => this.window(a, b), resume: (a) => this.resume(a),
      wrap: (at, L, N) => { this.g.fadeHeld(at); this.after = lineGlide(this.g.stage?.lp, this.line, at, N.a); spaceGlide(this.g.stage, this.space, at, N.a); this.clock.push({ at, t0: this.t0, loop: N }); } };
    const tick = () => {
      schedule(this, ctx.currentTime, hooks);
      if (!this.loop && ctx.currentTime - this.t0 > this.score.duration) { this.stop(0); this.onEnd?.(); }
    };
    this.tick = tick;
    tick(); this.timer = setInterval(tick, 25);
  }
  // A rebuilt score, heard from the next scheduling tick on. Returns the song time of the cut.
  swap(score) {
    const was = this.line, wasSpace = this.space; this.load(score);
    if (!this.playing) return this.offset;
    // A loop shorter than the look-ahead has several wraps queued, each with its own held layers:
    // restart rather than fade only the last.
    // The loop heard is the one to restart in; a queued loop already fixed at a pending wrap goes
    // back in the queue (a newer pick, if any, stands).
    if (this.clock.length > 1) {
      const t = this.now(), fixed = this.clock.map((c) => c.loop).find((l) => l !== this.heard);
      this.loop = this.heard; if (fixed && !this.next) this.next = { ...fixed, skip: 0 };
      this.start(t); return this.offset;
    }
    const ctx = this.g.ctx, cut = ctx.currentTime + 0.05;
    // With a loop wrap already scheduled, the new frame starts at the wrap, not before it; in the
    // pre-roll it starts where play started.
    let from = this.clock.length && this.loop ? Math.max(cut - this.t0, this.loop.a) : cut - this.t0;
    if (!this.wrapped && !this.clock.length) from = Math.max(from, this.started);
    this.g.fadeHeld(cut);
    this.resume(from);
    this.h = Math.max(this.h, from);
    // The whole-mix corner moves to the new line over 40 ms, then follows it to the horizon; the
    // space too, from the spec's own gain when the score before had no space line (false, not null).
    this.after = lineGlide(this.g.stage?.lp, this.line, cut, from, lineAt(was, cut - this.t0)); lineTo(this.g.stage?.lp, this.line, this.t0, from, this.h, this.after); spaceGlide(this.g.stage, this.space, cut, from, wasSpace || false, cut - this.t0); spaceTo(this.g.stage, this.space, this.t0, from, this.h, this.after);
    // Texture bars between the cut and the horizon were scheduled from the old score: redo them.
    const w = JSON.parse(this.tr.events(from, this.h));
    for (const i of w.texture) { const x = this.tex[i]; if (x && x.env?.length !== 1) this.g.textureBar(x, this.t0 + x.t); }
    while (this.ri < this.runs.length && this.runs[this.ri].t < this.h) { const r = this.runs[this.ri++]; this.g.droneRun(r, this.t0 + r.t); }
    while (this.tri < this.texRuns.length && this.texRuns[this.tri].t < this.h) { const r = this.texRuns[this.tri++]; this.g.noiseRun(r, this.t0 + r.t); }
    return from;
  }
  // A score whose steps start at other times (another pace, another window): the place and the loops
  // are in seconds, so the caller gives them anew for this score. Playing goes on from `at`, with the
  // short break of a seek.
  move(score, at, loop, next = null) {
    const on = this.playing;
    if (on) this.stop();
    this.load(score); this.loop = loop; this.heard = loop; this.next = next; this.offset = at;
    if (on) this.start(at);
  }
  // A queued loop `Q` ({a, b} and anything the caller keeps on it) starts at the first wrap not yet
  // scheduled. Returns loop_queue.js's `pick`: the caller cuts over itself on `set`, and words it.
  queueLoop(Q) {
    const now = this.now(); // first: it lets go of the wraps the audio has reached
    const r = pick({ heard: this.playing ? this.heard : null, next: this.next, pending: this.playing ? this.clock.length : 0 }, Q, now);
    if (r.kind !== "set" && r.kind !== "short") this.next = r.next;
    return r;
  }
  // Cuts over now, and empties the queue.
  setLoop(a, b) {
    this.loop = a != null && b > a ? { a, b } : null; this.next = null; this.heard = this.loop;
    if (this.playing && this.loop) { const t = this.now(); if (t < this.loop.a || t >= this.loop.b || this.h >= this.loop.b || this.clock.length) this.start(Math.max(this.loop.a, Math.min(t, this.loop.b - 0.01))); }
  }
  stop(at = this.now()) { clearInterval(this.timer); this.timer = null; this.g.stopAll(); stageRest(this.g.stage, this.g.ctx.currentTime); this.offset = at; this.playing = false; this.clock = []; }
}

// Renders the whole score offline (the same graph, every event scheduled up front).
export async function renderOffline(score, assets, render, sampleRate = 44100, makeup = 1, limit = true) {
  const len = Math.ceil((score.duration + 4) * sampleRate);
  const ctx = new OfflineAudioContext(2, len, sampleRate);
  const A = await assetsFor(ctx, assets);
  await A.ensure?.(scoreKinds(score));
  const g = new Graph(ctx, A, score.voices.length, render, limit);
  g.master.gain.value = g.B.master_gain * makeup; // from the first sample: a ramp is for a level moved live
  g.setTextureVoices(score); mixWhole(g.stage, score, sampleRate); // a pitched texture renders as its voice offline too; the whole-mix line
  for (const e of score.notes) g.note(e, e.t);
  for (const r of droneRuns(score)) g.droneRun(r, r.t);
  for (const r of noiseRuns(score)) g.noiseRun(r, r.t);
  for (const x of score.texture) if (x.env?.length !== 1) g.textureBar(x, x.t);
  for (const h of score.hits || []) g.hit(h, h.t);
  return ctx.startRendering();
}

// The dry mix of a score, before the compressor, at a make-up of 1. The mix is linear up to there,
// so it is rendered in parts of `part` seconds and added up: a part holds only its own events and
// their tails, which is faster than one render with every event scheduled, and reports progress.
// `assets` must be at `sampleRate` (assetsFor). `stop()` true ends it early with null.
export async function renderDry(score, assets, render, sampleRate, onPart = null, stop = null, part = 8) {
  const len = Math.ceil((score.duration + 4) * sampleRate), out = [new Float32Array(len), new Float32Array(len)];
  const runs = droneRuns(score), nRuns = noiseRuns(score), parts = Math.ceil(score.duration / part), tail = assets.ir.duration + 1;
  const ring = { plucks: null, hits: null };
  const inPart = (t, k) => Math.min(parts - 1, Math.max(0, Math.floor(t / part))) === k;
  for (let k = 0; k <= parts; k++) {
    if (stop?.()) return null;
    const a = k < parts ? k * part : 0;
    // Long events share one last part over the whole take; they are few.
    const mine = (e) => (e.dur > part * 2 ? k === parts : k < parts && inPart(e.t, k));
    const N = score.notes.filter(mine), D = runs.filter(mine), X = score.texture.filter((x) => x.env?.length !== 1 && mine(x)), NX = nRuns.filter(mine), H = k < parts ? (score.hits || []).filter((h) => inPart(h.t, k)) : [];
    if (N.length + D.length + X.length + NX.length + H.length) {
      let end = 0;
      for (const e of [...N, ...D, ...X, ...NX]) end = Math.max(end, e.t + e.dur);
      for (const h of H) end = Math.max(end, h.t + 2);
      const n = Math.min(len - Math.round(a * sampleRate), Math.ceil((end - a + tail) * sampleRate));
      const ctx = new OfflineAudioContext(2, n, sampleRate), g = new Graph(ctx, assets, score.voices.length, render, false);
      g.master.disconnect(); g.master.connect(ctx.destination);
      if (ring.plucks) { g.deck.plucks = ring.plucks; g.kit.cache = ring.hits; } else { ring.plucks = g.deck.plucks; ring.hits = g.kit.cache; }
      g.setTextureVoices(score); spaceFrom(g.stage, score, a); // the space line from this part's own start
      for (const e of N) g.note(e, e.t - a);
      for (const r of D) g.droneRun(r, r.t - a);
      for (const r of NX) g.noiseRun(r, r.t - a);
      for (const x of X) g.textureBar(x, x.t - a);
      for (const h of H) g.hit(h, h.t - a);
      const buf = await ctx.startRendering(), at = Math.round(a * sampleRate);
      for (let c = 0; c < 2; c++) { const d = buf.getChannelData(c), o = out[c]; for (let i = 0; i < d.length; i++) o[at + i] += d[i]; }
    }
    onPart?.(k + 1, parts + 1);
  }
  return out;
}

// The whole-mix filter and the compressor over a dry mix at a make-up gain: what the output would be,
// before the ceiling. With `score`, its mix line over the whole buffer; without, the filter open.
export async function compressDry(dry, render, sampleRate, makeup, score = null) {
  const ctx = new OfflineAudioContext(2, dry[0].length, sampleRate), B = render.engine.b;
  const b = ctx.createBuffer(2, dry[0].length, sampleRate); b.copyToChannel(dry[0], 0); b.copyToChannel(dry[1], 1);
  const src = ctx.createBufferSource(), g = ctx.createGain(), st = mixStage(ctx, B, false);
  src.buffer = b; g.gain.value = makeup; mixWhole(st, score, sampleRate);
  // It starts at the first sound, as the live graph's does: a compressor fed silence first meets the
  // first note in another state.
  let from = 0; while (from < dry[0].length && !dry[0][from] && !dry[1][from]) from++;
  from -= from % 128;
  src.connect(g).connect(st.input); st.out.connect(ctx.destination); src.start(from / sampleRate, from / sampleRate);
  return ctx.startRendering();
}

// The take's make-up gain from its dry mix: the louder moments (the 95th percentile of 0.4 s) at
// -14 dB, and the peak at 0.9 or under. `early` hears the first answer, before the checks.
export async function levelFrom(dry, render, hz, early = null) {
  const one = async (makeup) => {
    const buf = await compressDry(dry, render, hz, makeup);
    const ch = [...Array(buf.numberOfChannels)].map((_, i) => buf.getChannelData(i)), n = buf.length, win = Math.round(0.4 * buf.sampleRate), rms = [];
    let peak = 0;
    for (let a = 0; a + win <= n; a += win) { let e = 0; for (const d of ch) for (let i = a; i < a + win; i++) { e += d[i] * d[i]; const x = Math.abs(d[i]); if (x > peak) peak = x; } rms.push(Math.sqrt(e / (win * ch.length))); }
    const loud = rms.filter((x) => x > 1e-5).sort((x, y) => x - y);
    return { peak, r95: loud.length ? loud[Math.floor(0.95 * (loud.length - 1))] : 0 };
  };
  return settleLevel(one, early);
}
// From a measure `one(makeup)` ({peak, r95} at that gain) to the make-up: the first answer, then
// the checks at the output. The full and the sampled measure share it.
async function settleLevel(one, early) {
  const m = await one(1);
  let makeup = m.r95 > 0 ? Math.max(0.05, Math.min(12, Math.min(0.2 / m.r95, 0.9 / Math.max(m.peak, 1e-6)))) : 1, passes = 1;
  early?.(makeup);
  // The compressor does less at a lower gain, so a gain below 1 is checked at the output.
  while (makeup < 1 && passes < 4) {
    const p = (await one(makeup)).peak;
    passes++;
    if (p <= 0.92) break;
    makeup = Math.max(0.05, (makeup * 0.9) / p);
  }
  return { makeup, rms95: m.r95, peak: m.peak, passes };
}

// A take longer than this has its level estimated from a sample of it; a shorter one is rendered whole.
export const SAMPLED_OVER = 240;
const SEG = 8, PRE = 4, LOUD = 6, SPREAD = 10, WIN = 0.4;
// What a score is likely to sound like in each 0.4 s: the square root of the summed squared
// strengths of what sounds then (a note for as long as it rings, up to 1.5 s, a drone run at its
// level, a hit for 0.15 s). It ranks stretches of a take against each other; it is not a level.
export function loudLook(score) {
  const n = Math.ceil((score.duration + RING) / WIN), e = new Float64Array(n);
  const add = (t0, t1, v) => { for (let k = Math.max(0, Math.floor(t0 / WIN)); k <= Math.min(n - 1, Math.floor(t1 / WIN)); k++) { const o = Math.min(t1, (k + 1) * WIN) - Math.max(t0, k * WIN); if (o > 0) e[k] += (v * o) / WIN; } };
  for (const x of score.notes) { const a = x.vel * (x.gain ?? 1); add(x.t, x.t + Math.min(Math.max(x.dur, 0.15), 1.5), a * a); }
  for (const r of droneRuns(score)) for (const p of r.path) add(p.t, p.t + p.dur, p.level * p.level);
  for (const r of noiseRuns(score)) for (const p of r.path) add(p.t, p.t + p.dur, p.level * p.level);
  for (const h of score.hits || []) add(h.t, h.t + 0.15, h.amp * h.amp);
  return Array.from(e, Math.sqrt);
}
// The stretches (SEG s each) a sampled measure renders: the loudest-looking ones, then others at
// ranks that crowd toward the loud end, each with how many stretches it stands for.
export function levelStretches(score, loud = LOUD, spread = SPREAD) {
  const look = loudLook(score), per = Math.round(SEG / WIN), n = Math.ceil(score.duration / SEG), energy = [];
  for (let k = 0; k < n; k++) { let e = 0; for (let i = k * per; i < (k + 1) * per; i++) e += (look[i] || 0) ** 2; energy.push(e / per); }
  const rank = energy.map((e, k) => [e, k]).sort((x, y) => y[0] - x[0]).map((x) => x[1]).filter((k) => energy[k] > 0);
  if (rank.length <= loud + spread) return rank.map((k) => ({ a: k * SEG, w: 1 })).sort((x, y) => x.a - y.a);
  const at = new Set([...Array(loud).keys()]);
  // The spread picks: ranks after the loud ones at squared steps, so the dense end is sampled more.
  for (let j = 1; j <= spread; j++) at.add(Math.min(rank.length - 1, loud + Math.round((rank.length - loud) * ((j - 0.5) / spread) ** 2)));
  const picks = [...at].sort((x, y) => x - y), w = picks.map(() => 0);
  // Each stretch stands in for its own rank's nearest pick.
  for (let r = 0; r < rank.length; r++) { let b = 0; for (let j = 1; j < picks.length; j++) if (Math.abs(picks[j] - r) < Math.abs(picks[b] - r)) b = j; w[b]++; }
  return picks.map((r, j) => ({ a: rank[r] * SEG, w: w[j] })).sort((x, y) => x.a - y.a);
}
// A piece of a score: what sounds from `a0` to `b`, moved to start at 0. A note held from before
// starts at 0 with what is left of it.
function scoreSlice(score, a0, b) {
  const tail = 2, cut = (x, ring) => {
    if (x.t >= b || x.t + x.dur + ring <= a0) return null;
    const t = Math.max(x.t, a0); return { ...x, t: t - a0, dur: Math.max(0.01, Math.min(x.t + x.dur, b) - t) };
  };
  const pick = (v, ring) => (v || []).map((x) => cut(x, ring)).filter(Boolean);
  return {
    ...score, duration: b - a0, bars: [], notes: pick(score.notes, tail), drone: pick(score.drone, 0), texture: pick(score.texture, 0),
    hits: (score.hits || []).filter((h) => h.t < b && h.t + 1 > a0).map((h) => ({ ...h, t: Math.max(0, h.t - a0) })),
  };
}
// The take's level from a sample of it, as levelFrom gives it from the whole: each chosen stretch is
// rendered with PRE s before it (so what rings into it is there), the stretches are laid end to end
// and put through the compressor once, and the 95th percentile of 0.4 s is taken over the stretches
// alone, each counted for the stretches it stands in for. The peak is the highest in the sample.
export async function levelSampled(score, assets, render, hz, early = null, stop = null, onPart = null) {
  const st = levelStretches(score);
  if (!st.length) return { makeup: 1, rms95: 0, peak: 0, passes: 1, sampled: 0 };
  const per = Math.round(WIN * hz), pieces = st.map((s) => ({ ...s, a0: Math.max(0, s.a - PRE) }));
  const total = pieces.reduce((t, p) => t + Math.round((Math.min(score.duration, p.a + SEG) - p.a0) * hz), 0), dry = [new Float32Array(total), new Float32Array(total)], ranges = [];
  let off = 0;
  for (let i = 0; i < pieces.length; i++) {
    if (stop?.()) return null;
    const p = pieces[i], b = Math.min(score.duration, p.a + SEG), d = await renderDry(scoreSlice(score, p.a0, b), assets, render, hz, null, stop, SEG + PRE);
    if (!d) return null;
    const len = Math.round((b - p.a0) * hz), lead = Math.round((p.a - p.a0) * hz);
    for (let c = 0; c < 2; c++) dry[c].set(d[c].subarray(0, len), off);
    ranges.push({ from: off + lead, to: off + len, w: p.w });
    off += len; onPart?.(i + 1, pieces.length);
  }
  const one = async (makeup) => {
    const buf = await compressDry(dry, render, hz, makeup), ch = [buf.getChannelData(0), buf.getChannelData(1)], rms = [];
    let peak = 0;
    for (const r of ranges) for (let a = r.from; a + per <= r.to; a += per) {
      let e = 0; for (const d of ch) for (let i = a; i < a + per; i++) { e += d[i] * d[i]; const x = Math.abs(d[i]); if (x > peak) peak = x; }
      const v = Math.sqrt(e / (per * 2)); if (v > 1e-5) rms.push([v, r.w]);
    }
    rms.sort((x, y) => x[0] - y[0]);
    // The weighted 95th percentile: with every weight 1 it is levelFrom's.
    const all = rms.reduce((t, x) => t + x[1], 0), at = 0.95 * (all - 1);
    let cum = 0, r95 = 0; for (const [v, w] of rms) { cum += w; r95 = v; if (cum > at) break; }
    return { peak, r95 };
  };
  const m = await settleLevel(one, early);
  return { ...m, sampled: st.length };
}
// The take's level, from the whole take when it is short and from a sample when it is long.
export async function levelOfScore(score, assets, render, hz, early = null, stop = null, onPart = null) {
  if ((score = openMix(score)).duration > SAMPLED_OVER) return levelSampled(score, assets, render, hz, early, stop, onPart); // measured open (D182)
  const dry = await renderDry(score, assets, render, hz, onPart, stop);
  return dry ? levelFrom(dry, render, hz, early) : null;
}

// The take as heard, as channels at `sampleRate`: the dry mix in parts, then the compressor and the
// ceiling once over the whole, so no part's edge is in it. The take's length, then up to 4 s of ring.
export const RING = 4;
export async function renderHeard(score, assets, render, sampleRate, makeup, onPart = null, stop = null) {
  let dry = await renderDry(score, assets, render, sampleRate, onPart, stop);
  if (!dry) return null;
  const buf = await compressDry(dry, render, sampleRate, makeup, score);
  dry = null; // a long take is large: one copy fewer from here, and the ceiling in place
  if (stop?.()) return null;
  const out = [0, 1].map((c) => { const d = buf.getChannelData(c); for (let i = 0; i < d.length; i++) d[i] = ceiling(d[i]); return d; }), n = out[0].length, body = Math.ceil(score.duration * sampleRate);
  let end = n;
  while (end > body && Math.abs(out[0][end - 1]) < 1e-4 && Math.abs(out[1][end - 1]) < 1e-4) end--;
  const fade = Math.min(Math.round(0.25 * sampleRate), end - body);
  for (const d of out) for (let i = 0; i < fade; i++) d[end - 1 - i] *= i / fade;
  return out.map((d) => d.subarray(0, end));
}
// 16-bit stereo WAV at the level given (no normalising), with what it is and its credits in an INFO list.
export function wavFile(chans, sampleRate, info = {}) {
  const enc = new TextEncoder(), n = chans[0].length, data = n * 4;
  const tags = Object.entries(info).filter(([, v]) => v).map(([k, v]) => { const b = enc.encode(v); return [k, b, (b.length + 2) & ~1]; });
  const list = tags.length ? 4 + tags.reduce((a, [, , m]) => a + 8 + m, 0) : 0, head = 44 + (list ? 8 + list : 0);
  const buf = new ArrayBuffer(head + data), o = new DataView(buf), w = (p, s) => [...s].forEach((c, i) => o.setUint8(p + i, c.charCodeAt(0)));
  w(0, "RIFF"); o.setUint32(4, head - 8 + data, true); w(8, "WAVEfmt "); o.setUint32(16, 16, true);
  o.setUint16(20, 1, true); o.setUint16(22, 2, true); o.setUint32(24, sampleRate, true);
  o.setUint32(28, sampleRate * 4, true); o.setUint16(32, 4, true); o.setUint16(34, 16, true);
  let p = 36;
  if (list) {
    w(p, "LIST"); o.setUint32(p + 4, list, true); w(p + 8, "INFO"); p += 12;
    for (const [k, b, m] of tags) { w(p, k); o.setUint32(p + 4, m, true); new Uint8Array(buf, p + 8, b.length).set(b); p += 8 + m; }
  }
  w(p, "data"); o.setUint32(p + 4, data, true); p += 8;
  const [L, R] = chans, s = (x) => Math.round(Math.max(-1, Math.min(1, x)) * 32767);
  for (let i = 0; i < n; i++, p += 4) { o.setInt16(p, s(L[i]), true); o.setInt16(p + 2, s(R[i]), true); }
  return new Uint8Array(buf);
}

export function wav16(buf) {
  const n = buf.length, ch = buf.numberOfChannels, out = new DataView(new ArrayBuffer(44 + n * ch * 2));
  const w = (o, s) => [...s].forEach((c, i) => out.setUint8(o + i, c.charCodeAt(0)));
  w(0, "RIFF"); out.setUint32(4, 36 + n * ch * 2, true); w(8, "WAVEfmt "); out.setUint32(16, 16, true);
  out.setUint16(20, 1, true); out.setUint16(22, ch, true); out.setUint32(24, buf.sampleRate, true);
  out.setUint32(28, buf.sampleRate * ch * 2, true); out.setUint16(32, ch * 2, true); out.setUint16(34, 16, true);
  w(36, "data"); out.setUint32(40, n * ch * 2, true);
  const chans = [...Array(ch)].map((_, i) => buf.getChannelData(i));
  let peak = 1e-9; for (const d of chans) for (let i = 0; i < n; i++) peak = Math.max(peak, Math.abs(d[i]));
  const k = 0.89 / peak;
  for (let i = 0, o = 44; i < n; i++) for (let c = 0; c < ch; c++, o += 2) out.setInt16(o, Math.max(-32768, Math.min(32767, Math.round(chans[c][i] * k * 32767))), true);
  return new Uint8Array(out.buffer);
}
