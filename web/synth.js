// The Sound Channel Brewer's synth deck in Web Audio (our own code: sonify-viz
// sound-channel-brewer/dsp.js, ported 11-28 for the studio). Engine B only: engine A renders the
// organ and the samples, and refuses these kinds (scripts/render_a.py), so a take using one
// previews in the page and is calibrated later (the voice-engines tab in the spec).
//
// Voices: wavetable (sine, soft, reed, hollow, pad), two-operator FM (bell, epiano), a struck
// bar (marimba), a Karplus-Strong string (pluck) and bowed glass (glass), each with the deck's trim in dB and its
// envelope (soft for the held voices; the struck ones ring down on their own).

export const DECK = ["sine", "soft", "reed", "hollow", "pad", "bell", "epiano", "marimba", "pluck", "glass", "drop",
  "supersaw", "acid", "chip", "fmbass", "choir", "kalimba"];
// The deck's trims, except pluck: 9 dB on a peak-normalised burst drove the compressor on every
// attack, so the string sits at +3 dB here.
const TRIM_DB = { sine: -3, soft: -2, reed: 0, hollow: -3, pad: 1, epiano: -1, marimba: -2.5, bell: 0, pluck: 3, glass: -3, drop: 0,
  supersaw: 5.5, acid: 3, chip: -0.5, fmbass: -2.5, choir: 6.5, kalimba: -1.5 };
const PLUCK_CACHE = 64;
const H = 20;
const upTo = (step = 1) => { const o = []; for (let h = 1; h <= H; h += step) o.push(h); return o; };
const SPECTRA = {
  sine: [[1, 1]],
  soft: upTo(2).map((h, k) => [h, (k % 2 ? -1 : 1) / (h * h)]),
  reed: upTo().map((h) => [h, 1 / h]),
  hollow: upTo(2).map((h) => [h, 1 / h]),
};
// A pulse a quarter of the period wide (the chip lead's wave), as cosine and sine parts.
const PULSE = upTo().map((h) => [h, Math.sin(2 * Math.PI * h * 0.25) / (h * Math.PI), (1 - Math.cos(2 * Math.PI * h * 0.25)) / (h * Math.PI)]);

// An exponential ring-down from `v0` at `t0` (time constant `tau`), then a 20 ms ramp to silence
// ending at `end`, so a source never stops while still audible.
function decayTo(param, v0, t0, tau, end) {
  const f = Math.max(t0, end - 0.02);
  param.setTargetAtTime(0, t0, tau);
  param.setValueAtTime(v0 * Math.exp(-(f - t0) / tau), f);
  param.linearRampToValueAtTime(0, end);
}

export class Deck {
  constructor(ctx) { this.ctx = ctx; this.waves = {}; this.plucks = new Map(); }
  wave(name) {
    if (!this.waves[name]) {
      const real = new Float32Array(H + 1), imag = new Float32Array(H + 1);
      if (name === "pulse") for (const [h, a, b] of PULSE) { real[h] = a; imag[h] = b; }
      else for (const [h, a] of SPECTRA[name]) imag[h] = a;
      this.waves[name] = this.ctx.createPeriodicWave(real, imag);
    }
    return this.waves[name];
  }
  // A Karplus-Strong string, rendered once per pitch (1.6 s), seeded so it is the same each time.
  pluckBuffer(freq) {
    const sr = this.ctx.sampleRate;
    freq = Math.max(20, Math.min(sr / 2.5, freq)); // the delay line stays at least two samples long
    const key = Math.round(freq * 100);
    if (this.plucks.has(key)) return this.plucks.get(key);
    const n = Math.ceil(sr * 1.6), out = new Float32Array(n);
    const D = sr / freq - 0.5;
    const at = (x) => { const j = Math.floor(x), f = x - j; return j < 0 ? 0 : out[j] + f * ((out[j + 1] ?? out[j]) - out[j]); };
    let seed = key >>> 0;
    const r = () => ((seed = (seed * 1664525 + 1013904223) >>> 0) / 4294967296);
    const burst = Math.min(n, Math.ceil(D) + 2);
    for (let i = 0; i < burst; i++) out[i] = 2 * r() - 1;
    for (let i = burst; i < n; i++) out[i] = 0.498 * (at(i - D) + at(i - D - 1));
    let peak = 0; for (const x of out) peak = Math.max(peak, Math.abs(x));
    const buf = this.ctx.createBuffer(1, n, sr);
    buf.getChannelData(0).set(out.map((x) => x / (peak || 1)));
    this.plucks.set(key, buf);
    if (this.plucks.size > PLUCK_CACHE) this.plucks.delete(this.plucks.keys().next().value); // oldest first
    return buf;
  }
  // A falling drop (sonify-viz icecover.py's drop(), our own code): a sine that starts higher and settles
  // on its note, ringing down, with a short crack of noise between 400 and 1400 Hz. Seeded by pitch.
  dropBuffer(freq) {
    const sr = this.ctx.sampleRate, key = Math.round(freq * 100), id = `drop${key}`;
    if (this.plucks.has(id)) return this.plucks.get(id);
    const n = Math.ceil(sr * 2.2), out = new Float32Array(n), r = seeded(key);
    // A band-pass biquad (constant 0 dB peak) centred between the crack's edges.
    const w = 2 * Math.PI * Math.sqrt(400 * 1400) / sr, al = Math.sin(w) * (1000 / Math.sqrt(400 * 1400)) / 2, a0 = 1 + al;
    let x1 = 0, x2 = 0, y1 = 0, y2 = 0, peak = 0;
    for (let i = 0; i < n; i++) {
      const t = i / sr, x = 2 * r() - 1, y = (al * (x - x2) + 2 * Math.cos(w) * y1 - (1 - al) * y2) / a0;
      x2 = x1; x1 = x; y2 = y1; y1 = y;
      const v = (Math.sin(2 * Math.PI * freq * (1 + 0.6 * Math.exp(-t / 0.06)) * t) * Math.exp(-t / 0.55) + y * Math.exp(-t / 0.08) * 0.2)
        * Math.min(1, i / 48) * Math.min(1, (n - i) / (0.03 * sr));
      out[i] = v; peak = Math.max(peak, Math.abs(v));
    }
    const buf = this.ctx.createBuffer(1, n, sr);
    buf.getChannelData(0).set(out.map((x) => x / (peak || 1)));
    this.plucks.set(id, buf);
    if (this.plucks.size > PLUCK_CACHE) this.plucks.delete(this.plucks.keys().next().value); // oldest first
    return buf;
  }
  // One note on `out` at `when`: level `lvl` (the level law and the fader, already applied).
  // Returns its sources and the nodes to disconnect when the last one ends.
  note(voice, freq, lvl, dur, when, release, out) {
    const c = this.ctx, g = c.createGain(), amp = lvl * 10 ** ((TRIM_DB[voice] ?? 0) / 20);
    g.connect(out);
    const d = Math.max(0.03, dur), stops = [];
    const osc = (f, wave) => { const o = c.createOscillator(); o.frequency.value = f; if (wave) o.setPeriodicWave(wave); return o; };
    if (voice in SPECTRA || voice === "pad") {
      const a = Math.min(0.025, d / 2), rel = release ?? 0.08;
      g.gain.setValueAtTime(0, when); g.gain.linearRampToValueAtTime(amp, when + a);
      g.gain.setValueAtTime(amp, when + d); g.gain.linearRampToValueAtTime(0, when + d + rel);
      const srcs = voice === "pad"
        ? [osc(freq * 2 ** (6 / 1200), this.wave("reed")), osc(freq / 2 ** (6 / 1200), this.wave("reed"))]
        : [osc(freq, this.wave(voice))];
      const mix = c.createGain(); mix.gain.value = 1 / srcs.length; mix.connect(g);
      for (const o of srcs) { o.connect(mix); o.start(when); o.stop(when + d + rel + 0.02); stops.push(o); }
      return { srcs: stops, nodes: [g, mix] };
    }
    if (voice === "glass") {
      // Bowed glass (sonify-viz icecover.py's glass(), our own code): the tone, a copy a fraction of a hertz
      // above it that beats against it, and the glass's inharmonic 2.756 partial; held like the
      // wavetable voices.
      const a = Math.min(0.025, d / 2), rel = release ?? 0.3, end = when + d + rel + 0.02, nodes = [g];
      g.gain.setValueAtTime(0, when); g.gain.linearRampToValueAtTime(amp, when + a);
      g.gain.setValueAtTime(amp, when + d); g.gain.linearRampToValueAtTime(0, when + d + rel);
      // The beat rate, 0.25 to 0.6 Hz as in the original, is set by the pitch, so voices do not beat together.
      const beat = 0.25 + 0.35 * ((freq * 0.6180339887) % 1);
      for (const [f, k] of [[freq, 1], [freq + beat, 0.6], [freq * 2.756, 0.18]]) {
        if (f >= 0.42 * c.sampleRate) continue;
        const o = osc(f), mg = c.createGain(); mg.gain.value = k / 1.78;
        o.connect(mg).connect(g); o.start(when); o.stop(end); stops.push(o); nodes.push(mg);
      }
      return { srcs: stops, nodes };
    }
    if (voice === "bell" || voice === "epiano") {
      // The index falls as the note rings: bell at an inharmonic ratio, piano at 1 and softer.
      const [ratio, i0, tau, floor] = voice === "bell" ? [3.5, 2.5, 0.4, 0.3] : [1, 1.8, 0.35, 0.25];
      const decay = voice === "bell" ? 0.5 : 0.35, end = when + Math.max(d, 6 * decay);
      const car = osc(freq), nodes = [g];
      // Modulation only while the modulator and its deviation stay inside the band.
      const top = 0.42 * c.sampleRate;
      if (freq * ratio < top) {
        const mod = osc(freq * ratio), dev = c.createGain(), cap = Math.max(0, Math.min(1, (top - freq) / ((i0 + floor) * freq * ratio)));
        dev.gain.setValueAtTime((i0 + floor) * freq * ratio * cap, when);
        dev.gain.setTargetAtTime(floor * freq * ratio * cap, when, tau);
        mod.connect(dev).connect(car.frequency);
        mod.start(when); mod.stop(end); stops.push(mod); nodes.push(dev);
      }
      g.gain.setValueAtTime(0, when); g.gain.linearRampToValueAtTime(amp, when + 0.003);
      decayTo(g.gain, amp, when + 0.003, decay, end);
      car.connect(g); car.start(when); car.stop(end); stops.push(car);
      return { srcs: stops, nodes };
    }
    if (voice === "marimba") {
      // A struck bar: three modes at bar ratios, the upper ones dying first.
      const modes = [[1, 1, 0.6], [3.93, 0.35, 0.12], [9.2, 0.12, 0.04]].filter(([m]) => m * freq < 0.42 * c.sampleRate);
      const end = when + 6 * 0.6, nodes = [g];
      g.gain.value = 1;
      for (const [m, a, dk] of modes) {
        const o = osc(freq * m), mg = c.createGain();
        mg.gain.setValueAtTime(0, when); mg.gain.linearRampToValueAtTime(a * amp, when + 0.002);
        decayTo(mg.gain, a * amp, when + 0.002, dk, end);
        o.connect(mg).connect(g); o.start(when); o.stop(end); stops.push(o); nodes.push(mg);
      }
      return { srcs: stops, nodes };
    }
    if (voice === "drop") {
      const s = c.createBufferSource(); s.buffer = this.dropBuffer(freq);
      g.gain.setValueAtTime(amp, when);
      s.connect(g); s.start(when); s.stop(when + 2.21); stops.push(s);
      return { srcs: stops, nodes: [g] };
    }
    if (voice === "pluck") {
      const s = c.createBufferSource(); s.buffer = this.pluckBuffer(freq);
      // The 30 ms fade ends inside the 1.6 s string, never after it.
      const end = when + Math.min(1.58, Math.max(d, 0.6));
      g.gain.setValueAtTime(amp, when);
      g.gain.setValueAtTime(amp, end - 0.03); g.gain.linearRampToValueAtTime(0, end);
      s.connect(g); s.start(when); s.stop(end + 0.01); stops.push(s);
      return { srcs: stops, nodes: [g] };
    }
    // The voices below follow standard voices in other open-source decks (named on each), as our
    // own code: none of their code is used.
    // A held envelope: attack `a`, hold to the note's end, release `rel`. Returns the end time.
    const held = (a, rel) => {
      a = Math.min(a, d / 2);
      g.gain.setValueAtTime(0, when); g.gain.linearRampToValueAtTime(amp, when + a);
      g.gain.setValueAtTime(amp, when + d); g.gain.linearRampToValueAtTime(0, when + d + rel);
      return when + d + rel + 0.02;
    };
    const top = 0.42 * c.sampleRate;
    if (voice === "supersaw") {
      // Seven saws spread over 44 cents (Sonic Pi's supersaw, Strudel's supersaw), under a gentle low-pass.
      const end = held(0.04, release ?? 0.25), lp = c.createBiquadFilter(), nodes = [g, lp];
      lp.type = "lowpass"; lp.frequency.value = Math.min(top, Math.max(1200, freq * 6)); lp.Q.value = 0.5; lp.connect(g);
      // Each saw starts 1 ms after the one before, so no two begin in phase.
      for (const [i, [cents, k]] of [[0, 1], [-7, 0.7], [7, 0.7], [-14, 0.55], [14, 0.55], [-22, 0.4], [22, 0.4]].entries()) {
        const o = c.createOscillator(), mg = c.createGain(); o.type = "sawtooth";
        o.frequency.value = freq * 2 ** (cents / 1200);
        mg.gain.value = k / 4.3; o.connect(mg).connect(lp); o.start(when + 0.001 * i); o.stop(end); stops.push(o); nodes.push(mg);
      }
      return { srcs: stops, nodes };
    }
    if (voice === "acid") {
      // A saw through a resonant low-pass whose cutoff falls from high to near the note (Sonic Pi's
      // tb303, Tone.js's MonoSynth).
      const end = held(0.005, release ?? 0.08), lp = c.createBiquadFilter(), o = c.createOscillator();
      o.type = "sawtooth"; o.frequency.value = freq;
      lp.type = "lowpass"; lp.Q.value = 9;
      lp.frequency.setValueAtTime(Math.min(top, freq * 10), when);
      lp.frequency.setTargetAtTime(Math.min(top, freq * 1.6), when, 0.12);
      const pre = c.createGain(); pre.gain.value = 0.5;
      o.connect(pre).connect(lp).connect(g); o.start(when); o.stop(end); stops.push(o);
      return { srcs: stops, nodes: [g, lp, pre] };
    }
    if (voice === "chip") {
      // A quarter-width pulse with a late vibrato (Sonic Pi's chiplead, the NES pulse channel).
      const end = held(0.004, release ?? 0.04), o = osc(freq, this.wave("pulse"));
      o.connect(g); o.start(when); o.stop(end); stops.push(o);
      // The vibrato comes in after 0.18 s, so a note shorter than 0.4 s plays steady.
      if (d < 0.4) return { srcs: stops, nodes: [g] };
      const lfo = c.createOscillator(), dep = c.createGain(); lfo.frequency.value = 5.5;
      dep.gain.setValueAtTime(0, when + 0.18); dep.gain.linearRampToValueAtTime(freq * 0.006, when + 0.4);
      lfo.connect(dep).connect(o.frequency); lfo.start(when); lfo.stop(end); stops.push(lfo);
      return { srcs: stops, nodes: [g, dep] };
    }
    if (voice === "fmbass") {
      // Two-operator FM at a 1:1 ratio, bright at the attack and rounder as it holds (Tone.js's
      // FMSynth, Sonic Pi's fm). No octave below: a pitch test heard that as the note an octave low.
      const end = held(0.006, release ?? 0.1), car = osc(freq), nodes = [g];
      if (freq < top / 6) {
        const mod = osc(freq), dev = c.createGain();
        dev.gain.setValueAtTime(4 * freq, when); dev.gain.setTargetAtTime(0.7 * freq, when, 0.09);
        mod.connect(dev).connect(car.frequency); mod.start(when); mod.stop(end); stops.push(mod); nodes.push(dev);
      }
      car.connect(g); car.start(when); car.stop(end); stops.push(car);
      return { srcs: stops, nodes };
    }
    if (voice === "choir") {
      // Two slightly detuned saws with a slow vibrato through the formants of an open "ah"
      // (Strudel's vowel filter).
      const end = held(0.18, release ?? 0.45), src = c.createGain(), nodes = [g, src];
      const lfo = c.createOscillator(), dep = c.createGain(); lfo.frequency.value = 4.8; dep.gain.value = freq * 0.004;
      lfo.connect(dep); lfo.start(when); lfo.stop(end); stops.push(lfo); nodes.push(dep);
      for (const cents of [-5, 5]) {
        const o = c.createOscillator(); o.type = "sawtooth"; o.frequency.value = freq * 2 ** (cents / 1200);
        dep.connect(o.frequency); o.connect(src); o.start(when); o.stop(end); stops.push(o);
      }
      // The formants move a third of the way with the note (in octaves, from middle C, within
      // a 0.6 to 1.4 shift): fixed, a low note fell under them and sounded 7 dB quieter.
      const shift = Math.min(1.4, Math.max(0.6, (freq / 261.63) ** (1 / 3)));
      // Even so, a saw's partials under the formants weaken as the note falls: a level that
      // rises as the note falls (to +6 dB at most) keeps the choir within 2 dB of the deck from A1 to C5.
      src.gain.value = 0.5 * Math.min(2, Math.max(0.6, (261.63 / freq) ** 0.65));
      for (const [f0, q, k] of [[800, 9, 1], [1150, 10, 0.5], [2900, 12, 0.3], [3900, 14, 0.12]]) {
        const f = f0 * shift;
        if (f >= top) continue;
        const bp = c.createBiquadFilter(), fg = c.createGain(); bp.type = "bandpass"; bp.frequency.value = f; bp.Q.value = q;
        fg.gain.value = k * 2.2; src.connect(bp).connect(fg).connect(g); nodes.push(bp, fg);
      }
      return { srcs: stops, nodes };
    }
    if (voice === "kalimba") {
      // A plucked metal tine: a fundamental and two inharmonic modes that die fast (Sonic Pi's
      // kalimba). Each mode stops when it has died away, not with the fundamental.
      const modes = [[1, 1, 0.9], [5.9, 0.28, 0.07], [16.2, 0.08, 0.025]].filter(([m]) => m * freq < top);
      const nodes = [g];
      g.gain.value = 1;
      for (const [m, a, dk] of modes) {
        const o = osc(freq * m), mg = c.createGain(), end = when + 6 * dk + 0.05;
        mg.gain.setValueAtTime(0, when); mg.gain.linearRampToValueAtTime(a * amp, when + 0.0015);
        decayTo(mg.gain, a * amp, when + 0.0015, dk, end);
        o.connect(mg).connect(g); o.start(when); o.stop(end); stops.push(o); nodes.push(mg);
      }
      return { srcs: stops, nodes };
    }
    throw new Error(`the synth deck has no voice ${voice}`);
  }
}

// The drum kit: the Brewer's drumHit (sound-channel-brewer/dsp.js, our own code), sample
// by sample, so the sound is the Brewer's. Each distinct hit renders once into an AudioBuffer and
// is cached (drum, tuning to a quarter semitone, decay to a 24th of an octave; 256 at most, oldest
// dropped). Noise is seeded from the hit's own key, so a buffer is the same every time it is made
// and no random number is drawn at play time.
// The kick is a low sine that small speakers (a phone, earbuds, a car door) barely play, so at the
// same RMS it sounded far under the rest: it is driven for harmonics above 100 Hz, has a
// short beater click and a second-harmonic knock in its first 50 ms, and is trimmed 6 dB up, which
// puts it about 3 dB over the snare above 120 Hz (0.4.1 had it level, and it still sounded quiet).
const KIT_TRIM_DB = { kick: 6, snare: 1, hat: 13, block: 0, shaker: 3 };
const KIT_CACHE = 256;
const KICK_NORM = 1 / Math.tanh(3.5);
function seeded(seed) { let s = seed >>> 0 || 1; return () => { s = (s + 0x6d2b79f5) >>> 0; let t = s; t = Math.imul(t ^ (t >>> 15), t | 1); t ^= t + Math.imul(t ^ (t >>> 7), t | 61); return ((t ^ (t >>> 14)) >>> 0) / 4294967296; }; }
function hashKey(s) { let h = 0x811c9dc5; for (let i = 0; i < s.length; i++) h = Math.imul(h ^ s.charCodeAt(i), 0x01000193); return h >>> 0; }
export function drumHit(kind, tune, decay, sr, r) {
  const len = Math.ceil(Math.min(1.5, decay * 7 + 0.02) * sr), out = new Float32Array(len);
  const hp = (fc) => { const a = Math.exp((-2 * Math.PI * fc) / sr); let lp = 0; return (x) => { lp = a * lp + (1 - a) * x; return x - lp; }; };
  const noise = () => 2 * r() - 1;
  let ph = 0;
  const hpA = hp(Math.min(sr / 3, (kind === "hat" ? 7000 : kind === "shaker" ? 3000 : 1800) * tune)), hpB = hp(Math.min(sr / 3, 7000 * tune));
  for (let i = 0; i < len; i++) {
    const t = i / sr, atk = Math.min(1, t / (kind === "shaker" ? 0.015 : 0.001));
    let y;
    if (kind === "kick") { ph += (2 * Math.PI * 52 * tune * (1 + 2.5 * Math.exp(-t / 0.03))) / sr; y = Math.tanh(3.5 * (Math.sin(ph) + 0.35 * Math.sin(2 * ph) * Math.exp(-t / 0.05)) * Math.exp(-t / decay)) * KICK_NORM + (t < 0.06 ? 0.35 * hpA(noise()) * Math.exp(-t / 0.004) : 0); }
    else if (kind === "snare") y = 0.55 * Math.sin(2 * Math.PI * 190 * tune * t) * Math.exp(-t / Math.min(decay, 0.08)) + 0.8 * hpA(noise()) * Math.exp(-t / decay);
    else if (kind === "hat") y = hpB(hpA(noise())) * Math.exp(-t / (0.5 * decay));
    else if (kind === "block") { const e = Math.exp(-t / (0.4 * decay)); y = (Math.sin(2 * Math.PI * 820 * tune * t) + 0.45 * Math.sin(2 * Math.PI * 820 * 2.7 * tune * t)) * e; }
    else y = hpA(noise()) * Math.exp(-t / decay);
    out[i] = atk * y;
  }
  // A long decay outlasts the 1.5 s buffer: fade its last 15 ms to zero, no click.
  const fade = Math.min(len, Math.round(0.015 * sr));
  for (let i = 0; i < fade; i++) out[len - 1 - i] *= i / fade;
  return out;
}
export class Kit {
  constructor(ctx) { this.ctx = ctx; this.cache = new Map(); }
  buffer(drum, tune, decay) {
    const qt = Math.round(tune * 4) / 4, qd = 2 ** (Math.round(Math.log2(Math.max(0.02, decay)) * 24) / 24);
    const key = `${drum}:${qt}:${qd.toFixed(5)}`;
    let b = this.cache.get(key);
    if (b) { this.cache.delete(key); this.cache.set(key, b); return b; }
    const sr = this.ctx.sampleRate, x = drumHit(drum, 2 ** (qt / 12), qd, sr, seeded(hashKey(key)));
    const g = 10 ** ((KIT_TRIM_DB[drum] ?? 0) / 20);
    b = this.ctx.createBuffer(1, x.length, sr); const d = b.getChannelData(0); for (let i = 0; i < x.length; i++) d[i] = x[i] * g;
    this.cache.set(key, b);
    if (this.cache.size > KIT_CACHE) this.cache.delete(this.cache.keys().next().value);
    return b;
  }
}
