// The sound checks, run in the page by scripts/test_sound.py: what engine B renders and what its
// scheduler asks for, against the score. Calls done({checks, failures}).
const done = arguments[arguments.length - 1];
(async () => {
  const E = await import("./engine_b.js"), Q = await import("./loop_queue.js"), render = await (await fetch("data/render.json")).json(), sr = 22050;
  const dry = structuredClone(render);
  for (const k of Object.values(dry.shared.kinds)) k.send = 0;
  const kinds = Object.keys(render.shared.kinds).filter((k) => k !== "drone" && k !== "texture");
  const A = await E.loadAssets(new OfflineAudioContext(1, 100, sr));
  await A.ensure(kinds);
  let checks = 0; const failures = [];
  const need = (ok, what) => { checks++; if (!ok) failures.push(what); };
  const graph = (secs) => { const c = new OfflineAudioContext(2, Math.ceil(secs * sr), sr), g = new E.Graph(c, A, 1, dry, false); g.master.disconnect(); g.master.connect(c.destination); return [c, g]; };
  const play = async (secs, f) => { const [c, g] = graph(secs); f(g); const b = await c.startRendering(); return [b.getChannelData(0), b.getChannelData(1)]; };
  const rms = (x, a = 0, b = x.length / sr) => { let q = 0; const i = Math.round(a * sr), j = Math.round(b * sr); for (let k = i; k < j; k++) q += x[k] * x[k]; return Math.sqrt(q / (j - i)); };
  const peak = (x) => x.reduce((m, v) => Math.max(m, Math.abs(v)), 0);
  const near = (a, b, tol) => Math.abs(a / b - 1) < tol;
  const note = (kind, more = {}) => ({ t: 0, dur: 0.8, midi: 60, vel: 0.5, kind, voice: 0, pan: 0, ...more });
  const one = (e) => play(1.6, (g) => g.note(e, 0));
  // Energy at f, by one Goertzel bin over 0.2 to 0.7 s.
  const at = (x, f) => { const w = 2 * Math.cos((2 * Math.PI * f) / sr); let s1 = 0, s2 = 0; for (let i = Math.round(0.2 * sr); i < 0.7 * sr; i++) { const s0 = x[i] + w * s1 - s2; s2 = s1; s1 = s0; } return s1 * s1 + s2 * s2 - w * s1 * s2; };
  const band = (x, f) => { let m = 0; for (let c = -40; c <= 40; c += 10) m = Math.max(m, at(x, f * 2 ** (c / 1200))); return m; };
  const hz = (m) => 440 * 2 ** ((m - 69) / 12);
  // A note track can pick every voice: each has a family the page offers.
  const V = await (await fetch("data/voices.json")).json();
  for (const k of kinds) need(V.voices[k] && V.voices[k].family !== "noise" && V.families.some((f) => f.id === V.voices[k].family), `${k}: a note track can pick it`);
  for (const k of kinds) {
    const [l, r] = await one(note(k));
    need(peak(l) > 0.002, `${k}: a note sounds (${peak(l)})`);
    // The level law 0.35 + 0.65 v, then the fader.
    need(near(rms((await one(note(k, { vel: 1 })))[0]) / rms(l), 1 / 0.675, 0.02), `${k}: velocity follows the level law`);
    need(near(rms((await one(note(k, { gain: 0.5 })))[0]) / rms(l), 0.5, 0.02), `${k}: the fader halves the level`);
    need(rms(l) < 3.2 * rms(r) && rms(r) < 3.2 * rms(l), `${k}: a centred note is in both ears (${rms(l)}, ${rms(r)})`);
    const [hl, hr] = await one(note(k, { pan: 1 })), [gl, gr] = await one(note(k, { pan: -1 }));
    need(rms(hl) < rms(hr) / 50 && rms(gr) < rms(gl) / 50, `${k}: pan moves a note to one ear`);
    const dark = (await one(note(k, { bright: 0, midi: 72 })))[0], open = (await one(note(k, { midi: 72 })))[0];
    const diff = (x) => x.map((v, i) => v - (x[i - 1] ?? 0)), edge = (x) => rms(diff(diff(diff(x))));
    need(edge(dark) < edge(open) * 0.9, `${k}: low brightness takes the high sound out (${edge(dark)}, ${edge(open)})`);
    const soft = (await one(note(k, { attack: 0.5 })))[0];
    need(rms(soft, 0, 0.1) < rms(l, 0, 0.1) * 0.5, `${k}: an attack rises from silence`);
    if (A.zones[k]?.some((z) => z.fixed)) {
      const [a1] = await one(note(k, { midi: 72 })), [a2] = await one(note(k, { midi: 79 }));
      need(rms(a1.map((v, i) => v - a2[i])) < 1e-6, `${k}: a fixed sample plays at its own speed`);
      continue;
    }
    // Pitch: at each of three notes, the note's own harmonics hold more than those of the notes beside it.
    for (const m of [48, 55, 67]) {
      const x = (await one(note(k, { midi: m })))[0];
      const sum = (mm) => [1, 2, 3].reduce((q, h) => Math.max(q, hz(mm) * h < 3000 ? band(x, hz(mm) * h) : 0), 0);
      const own = sum(m);
      need([-3, -2, -1, 1, 2, 3].every((d) => own > sum(m + d)), `${k}: MIDI ${m} sounds at its pitch`);
      // A sample named an octave off would sound an octave low: nothing of it is there.
      need(band(x, hz(m - 12)) < own * 0.3, `${k}: MIDI ${m} is not an octave low (${band(x, hz(m - 12)) / own})`);
    }
  }
  // Octave: for the plain tone, the fundamental itself.
  for (const m of [48, 60, 72]) { const x = (await one(note("sine", { midi: m })))[0]; need(band(x, hz(m)) > 10 * band(x, hz(m - 12)) && band(x, hz(m)) > 10 * band(x, hz(m + 12)), `sine: MIDI ${m} is in its octave`); }
  // Follow: a carried note moves to each level.
  { const lv = [[0, 0.1], [1, 0.9], [2, 0.9]], x = (await play(3, (g) => g.note({ ...note("sine", { dur: 3, vel: 0.1 }), levels: lv }, 0)))[0]; need(near(rms(x, 2, 2.5) / rms(x, 0.05, 0.4), (0.35 + 0.65 * 0.9) / (0.35 + 0.065), 0.06), "a note that follows reaches its step's level"); }
  // Drums: level, fader and pan.
  const kit = await (await fetch("data/kit.json")).json();
  for (const d of kit.drums.filter((q) => !q.kits)) {
    const h = (more) => play(1.5, (g) => g.hit({ drum: d.id, amp: 0.4, tune: 0, decay: 0.2, pan: 0, ...more }, 0));
    const [l, r] = await h({});
    need(peak(l) > 0.002, `drum ${d.id} sounds`);
    need(near(rms((await h({ amp: 0.8 }))[0]) / rms(l), 2, 0.01) && near(rms((await h({ gain: 0.5 }))[0]) / rms(l), 0.5, 0.01), `drum ${d.id}: accent and fader set its level`);
    const [pl, pr] = await h({ pan: 1 }); need(rms(pl) < rms(pr) / 50, `drum ${d.id}: pan`);
  }
  // The sampled kit: every layer sounds, at its own loudness, on time, tuned, cut short by decay.
  {
    await A.ensure(["kit"]);
    const energy = (x) => rms(x, 0, 0.3);
    for (const d of kit.drums.filter((q) => !q.shared)) {
      const h = (more) => play(4, (g) => g.hit({ t: 0, kit: "sampled", drum: d.id, amp: 0.5, tune: 0, decay: 0.15, pan: 0, ...more }, 0));
      const [l, r] = await h({}), ls = A.zones.kit[d.id];
      need(ls.length === 3 && ls.every((q) => q.bufs.length === q.gain.length), `kit ${d.id}: three layers, each take with its level`);
      need(peak(l) > 0.02 && Math.abs(20 * Math.log10(rms(l) / rms(r))) < 1.5, `kit ${d.id} sounds in both ears (${peak(l)}, ${rms(l) / rms(r)})`);
      for (const a of [0.1, 0.25, 0.4, 0.9]) { const q = 20 * Math.log10(energy((await h({ amp: a }))[0]) / energy(l) / (a / 0.5)); need(Math.abs(q) < 2, `kit ${d.id}: loudness follows the hit across layers (${a}: ${q} dB)`); }
      need(near(rms((await h({ gain: 0.5 }))[0]) / rms(l), 0.5, 0.01), `kit ${d.id}: the fader halves it`);
      const [pl, pr] = await h({ pan: 1 }); need(rms(pl) < rms(pr) / 50, `kit ${d.id}: pan`);
      const on = l.findIndex((v) => Math.abs(v) > 0.02 * peak(l)) / sr; need(on < 0.015, `kit ${d.id}: starts on time (${on})`);
      const short = (await h({ decay: 0.04 }))[0]; need(rms(short, 0.5, 1) < 1e-4 && energy(short) > 0.001, `kit ${d.id}: a short decay cuts it (${energy(short)})`);
      const loudOne = (await h({ amp: 0.9 }))[0], softOne = (await h({ amp: 0.1 }))[0]; need(rms(loudOne.map((v, i) => v / 9 - softOne[i])) > 0.1 * rms(softOne), `kit ${d.id}: a hard hit is another recording`);
      const end = short.findLastIndex((v) => Math.abs(v) > 1e-5) / sr, tail = (x) => rms(x, end * 0.9, end); need(tail(short) < tail(l) * 0.25, `kit ${d.id}: the cut fades (${tail(short) / tail(l)})`);
      const up = (await h({ tune: 12 }))[0]; need(rms(up.map((v, i) => v - l[i])) > 0.05 * rms(l), `kit ${d.id}: tuning moves it`);
    }
    need(!E.scoreKinds({ hits: [{ drum: "kick" }] }).includes("kit") && E.scoreKinds({ hits: [{ drum: "kick", kit: "sampled" }] }).includes("kit"), "only a take with sampled hits asks for the kit");
  }
  // Texture: its curve is its level.
  { const x = (await play(4, (g) => { g.setTextureVoices({ tracks: [], drone: [] }); g.textureBar({ t: 0, dur: 4, env: [0, 0, 1, 1] }, 0); }))[0]; need(rms(x, 3, 3.9) > 0.005 && rms(x, 0.1, 1) < rms(x, 3, 3.9) / 20, "a texture follows its curve"); }
  // A drone whose level moves is one held sample: one start, each step's own level, from the start
  // and from a seek; a steady one never fades out where its sample loops.
  {
    const n = 366, want = (i) => 0.4 + 0.3 * Math.sin(i / 9), mk = (f, b) => ({ drone: Array.from({ length: n }, (_, i) => ({ t: i / 2, dur: 0.5, midi: 47, level: f(i), bright: b?.(i), track: 0 })) });
    const go = async (f, skip = 0, b = null) => { const runs = E.droneRuns(mk(f, b)); return [(await play(n / 2, (g) => { for (const r of runs) g.droneRun(r, 0, skip); }))[0], runs.length]; };
    const [x, runs] = await go(want), [u] = await go(() => 1), [y] = await go(want, 60.3), [v] = await go(() => 1, 60.3);
    const mid = (z, t) => rms(z, t, t + 0.15);
    let err = 0, errSeek = 0; const lv = [];
    for (let i = 2; i < n - 3; i++) { err = Math.max(err, Math.abs(mid(x, i / 2 + 0.3) / mid(u, i / 2 + 0.3) - want(i))); if (i > 4) lv.push(mid(u, i / 2)); }
    for (let i = 124; i < n - 3; i++) { const t = i / 2 + 0.3 - 60.3; errSeek = Math.max(errSeek, Math.abs(mid(y, t) / mid(v, t) - want(i))); }
    lv.sort((a, b) => a - b);
    // A sampler opens and shuts the drone: one held sample, silent where shut, each open cell at its level.
    {
      const sh = (ds) => E.droneRuns({ drone: ds }), cell = (i, on, len = 0.25) => ({ t: i * len, dur: len, midi: 47, level: on ? 0.6 : 0, track: 0, ...(on ? {} : { shut: true }) });
      const ds = Array.from({ length: 80 }, (_, i) => cell(i, i % 4 === 0)), rs = sh(ds);
      const [z] = await play(24, (g) => { for (const r of rs) g.droneRun(r, 0); }), [st] = await play(24, (g) => { for (const r of sh([{ t: 0, dur: 20, midi: 47, level: 0.6, track: 0 }])) g.droneRun(r, 0); });
      let op = 0, shut = 0;
      for (let i = 4; i < 76; i++) { const q = (w) => rms(w, i / 4 + 0.12, i / 4 + 0.24); if (i % 4 === 0) op = Math.max(op, Math.abs(q(z) / q(st) - 1)); else shut = Math.max(shut, q(z) / q(st)); }
      need(rs.length === 1 && op < 0.02 && shut < 1e-3, `a shut drone is silent and the same sample opens again (${rs.length} runs, ${op}, ${shut})`);
      need(Math.abs(rs[0].dur - 19.25) < 1e-9, `a run that ends shut ends where it last sounded (${rs[0].dur})`);
      need(sh(Array.from({ length: 8 }, (_, i) => cell(i, false))).length === 0, "a drone shut throughout starts nothing");
      need(rms(z, 0.1, 0.2) > rms(st, 4.1, 4.2) * 0.8, "the first cell is at its level, however short");
    }
    need(runs === 1 && err < 1e-3, `a moving drone is one held sample at each step's level (${runs} runs, error ${err})`);
    need(errSeek < 1e-3, `a seek into a drone lands on the step's level (${errSeek})`);
    need(20 * Math.log10(lv[0] / lv[lv.length >> 1]) > -6, `a steady drone stays up where its sample loops (${20 * Math.log10(lv[0] / lv[lv.length >> 1])} dB)`);
    const [bx, bruns] = await go(() => 1, 0, (i) => (i < n / 2 ? 1 : 0));
    need(bruns === 1 && rms(bx, 150, 180) < rms(bx, 10, 40) * 0.95, "a drone's brightness moves inside the run");
    const gap = mk(want); gap.drone[100].level = 0; need(E.droneRuns(gap).length === 2, "a silent step ends a drone's run");
  }
  // The whole-mix filter (0.4.5): white noise offline through the stage, the filter set by a mix
  // line at 0.2 and at 1. Above 4 kHz the noise falls by 24 dB or more at 0.2, by under 0.5 dB open.
  {
    const M = await import("./mix.js"), fs = 44100, n = 1 << 16, N = 4096;
    const fft = (re, im) => {
      for (let i = 1, j = 0; i < N; i++) { let bit = N >> 1; for (; j & bit; bit >>= 1) j ^= bit; j ^= bit; if (i < j) { [re[i], re[j]] = [re[j], re[i]]; [im[i], im[j]] = [im[j], im[i]]; } }
      for (let len = 2; len <= N; len <<= 1) {
        const a = (-2 * Math.PI) / len, wr = Math.cos(a), wi = Math.sin(a), h = len >> 1;
        for (let i = 0; i < N; i += len) { let cr = 1, ci = 0; for (let k = 0; k < h; k++) { const p = i + k, q = p + h, vr = re[q] * cr - im[q] * ci, vi = re[q] * ci + im[q] * cr; re[q] = re[p] - vr; im[q] = im[p] - vi; re[p] += vr; im[p] += vi; const t = cr * wr - ci * wi; ci = cr * wi + ci * wr; cr = t; } }
      }
    };
    // The power above f0, summed over Hann-windowed frames (the first frame left out: the filter settles).
    const above = (x, f0) => { let e = 0; const k0 = Math.ceil((f0 * N) / fs); for (let a = N; a + N <= x.length; a += N) { const re = new Float64Array(N), im = new Float64Array(N); for (let i = 0; i < N; i++) re[i] = x[a + i] * (0.5 - 0.5 * Math.cos((2 * Math.PI * i) / N)); fft(re, im); for (let k = k0; k < N / 2; k++) e += re[k] * re[k] + im[k] * im[k]; } return e; };
    const noise = new Float32Array(n); let seed = 5; for (let i = 0; i < n; i++) { seed = (seed * 1664525 + 1013904223) >>> 0; noise[i] = (seed / 4294967296 - 0.5) * 0.2; }
    const through = async (v) => {
      const c = new OfflineAudioContext(1, n, fs), b = c.createBuffer(1, n, fs), src = c.createBufferSource(), st = M.mixStage(c, render.engine.b, false);
      b.copyToChannel(noise, 0); src.buffer = b; M.mixWhole(st, { bars: [], mix: { filter: [[0, v]] } }, fs);
      // The filter is the stage's input: read at its own output, so the compressor's gain is not in the measure.
      src.connect(st.input); st.lp.connect(c.destination); src.start(0);
      return (await c.startRendering()).getChannelData(0);
    };
    const fall = async (v) => 10 * Math.log10(above(await through(v), 4000) / above(noise, 4000));
    const dark = await fall(0.2), open = await fall(1);
    need(dark <= -24, `the whole-mix filter at 0.2 takes 24 dB or more off the noise above 4 kHz (${dark.toFixed(1)} dB)`);
    need(Math.abs(open) < 0.5, `the whole-mix filter open leaves the noise above 4 kHz within 0.5 dB (${open.toFixed(3)} dB)`);
    // The line: each point reached at its time, gliding over the step before it, held through a gap.
    const k = M.mixLine({ bars: [0, 1, 2, 3, 4, 5].map((t) => ({ t })), mix: { filter: [[0, 0.2], [2, 0.6], [5, 1]] } });
    need(JSON.stringify(k) === "[[0,0.2],[1,0.2],[2,0.6],[4,0.6],[5,1]]" && M.lineAt(k, 0.5) === 0.2 && Math.abs(M.lineAt(k, 4.5) - 0.8) < 1e-12 && M.lineAt(k, 9) === 1, `the mix line glides over the step before each point and holds between (${JSON.stringify(k)})`);
    need(M.cornerHz(0, 48000) === 200 && Math.abs(M.cornerHz(0.5, 48000) - 2000) < 1e-6 && M.cornerHz(0.999, 48000) === 24000 && M.cornerWords(1) === "open" && M.cornerWords(0.3) === "darker, 800 Hz", "the corner law: 200 Hz at 0, equal octaves, open at 0.999");
  }
  // The ceiling: a mix driven far too hard stays under 0.991, and the make-up gain acts below it.
  {
    const loud = (mk, n = 8) => E.renderOffline({ duration: 1, voices: [{}], notes: Array.from({ length: n }, (_, i) => note("sine", { midi: 48 + 3 * i, vel: 1 })), drone: [], texture: [], tracks: [] }, A, render, sr, mk);
    const a = peak((await loud(12)).getChannelData(0)), q = rms((await loud(0.06, 1)).getChannelData(0), 0.2, 0.7), q2 = rms((await loud(0.12, 1)).getChannelData(0), 0.2, 0.7);
    need(a < 0.991 && a > 0.8, `the output stays under the ceiling (${a})`);
    need(near(q2 / q, 2, 0.02), `the make-up gain sets the level (${q2 / q})`);
  }
  // renderDry, which measures the level, adds up to the whole.
  {
    const s = { duration: 20, voices: [{}], tracks: [], notes: Array.from({ length: 40 }, (_, i) => note("marimba", { t: i / 2 })), drone: Array.from({ length: 40 }, (_, i) => ({ t: i / 2, dur: 0.5, midi: 47, level: 0.5, track: 0 })), texture: [], hits: [{ t: 9, drum: kit.drums[0].id, amp: 0.5, tune: 0, decay: 0.2, pan: 0 }] };
    const parts = await E.renderDry(s, A, dry, sr), whole = (await play(24, (g) => { g.setTextureVoices(s); for (const e of s.notes) g.note(e, e.t); for (const r of E.droneRuns(s)) g.droneRun(r, r.t); for (const h of s.hits) g.hit(h, h.t); }))[0];
    need(rms(parts[0].map((v, i) => v - (whole[i] ?? 0))) < rms(whole) * 1e-3, "the level is measured on the whole take");
  }
  // The space (0.4.5 P1): the wet energy of one struck note, through renderDry (the WAV's dry mix),
  // at space 0 and at 1, differs by the designed ratio (1.6 / 0.3 of the spec's wet gain) within
  // 1 dB. The wet part is the dry mix less the same score with no send.
  {
    const M = await import("./mix.js"), one = (v) => ({ duration: 6, voices: [{}], tracks: [], bars: [{ t: 0 }], notes: [note("marimba", { t: 0.5 })], drone: [], texture: [], hits: [], ...(v == null ? {} : { mix: { space: [[0, v]] } }) });
    const noSend = await E.renderDry(one(null), A, dry, sr), wetE = async (v) => { const d = await E.renderDry(one(v), A, render, sr); let e = 0; for (let c = 0; c < 2; c++) for (let i = 0; i < d[c].length; i++) e += (d[c][i] - noSend[c][i]) ** 2; return e; };
    const got = 10 * Math.log10((await wetE(1)) / (await wetE(0))), want = 20 * Math.log10(M.SPACE_HI / M.SPACE_LO);
    need(Math.abs(got - want) < 1, `the space at 1 against 0 is the designed ratio of wet energy within 1 dB (${got.toFixed(2)} dB, ${want.toFixed(2)} dB)`);
    need(M.spaceGain(0, 0.35) === 0.35 * 0.3 && Math.abs(M.spaceGain(1, 0.35) - 0.56) < 1e-12 && M.openMix({ mix: { space: [[0, 1]] }, duration: 1 }).mix === undefined, "the space's gain law and the level's open mix");
    // The tail (0.4.5 P2): the space shares the return between the hall and its short copy with
    // equal power. An impulse into the reverb's send, offline: the time for its tail to fall 30 dB
    // (in 20 ms windows, from the loudest) is under 1.5 s at space 0, and at 1 the hall's own, at
    // least twice as long. (The spec's "over 2.5 s at 1" cannot hold: the shipped 3.2 s hall's own
    // impulse falls 30 dB in about 1 s, its highs first; a struck note's low tail takes 2.7 s.) The
    // two returns' energies below MATCH_HZ are matched in shortIr; the P1 check above holds with them.
    const tail = async (v) => {
      const c = new OfflineAudioContext(2, Math.ceil(5 * sr), sr), g = new E.Graph(c, A, 1, render, false);
      g.master.disconnect(); g.master.connect(c.destination);
      const b = new AudioBuffer({ length: 1, sampleRate: sr, numberOfChannels: 1 }); b.getChannelData(0)[0] = 1;
      const src = new AudioBufferSourceNode(c, { buffer: b }); src.connect(g.stage.send); src.start(0.1);
      if (v != null) M.spaceFrom(g.stage, { bars: [{ t: 0 }], mix: { space: [[0, v]] } }, 0);
      const out = await c.startRendering(), d = [0, 1].map((k) => out.getChannelData(k)), n = Math.round(0.02 * sr), e = [];
      for (let i = 0; i + n <= d[0].length; i += n) { let q = 0; for (const x of d) for (let j = i; j < i + n; j++) q += x[j] ** 2; e.push(q); }
      let p = 0; e.forEach((x, i) => { if (x > e[p]) p = i; });
      const k = e.findIndex((x, i) => i > p && x < e[p] / 1000);
      return { t30: k < 0 ? Infinity : (k - p) * 0.02 };
    };
    const [s0, s1, hall] = [await tail(0), await tail(1), await tail(null)];
    need(s0.t30 < 1.5 && Math.abs(s1.t30 - hall.t30) <= 0.04 && s1.t30 >= 2 * s0.t30, `the tail falls 30 dB in ${s0.t30.toFixed(2)} s at space 0 and ${s1.t30.toFixed(2)} s at 1 (the hall alone ${hall.t30.toFixed(2)} s)`);
    need(M.shortIr(A.ir).buffer.duration <= M.SHORT_S + 1 / sr && M.spaceLine({ bars: [{ t: 0 }, { t: 1 }], mix: { space: [[0, 0], [1, 1]] } }).length === 9, "the short copy and the space line's points");
    // The short return's gain is finite and bounded: the shipped hall's is under the bound (so the
    // bound changes nothing heard); a response silent below MATCH_HZ gets 1, an empty one no copy.
    const quiet = new AudioBuffer({ length: sr, sampleRate: sr, numberOfChannels: 1 }), kq = M.shortIr(quiet).k, k0 = M.shortIr(A.ir).k;
    need(k0 > 0 && k0 < M.K_MOST && kq === 1 && M.shortIr(new AudioBuffer({ length: 1, sampleRate: sr, numberOfChannels: 1 })).buffer.length === 1, `the short return's gain: the hall's ${k0.toFixed(3)} under ${M.K_MOST}, a silent response's ${kq}`);
  }
  // A WAV is what the page plays: same level in every 8 s, no click where the parts join, the take's
  // length and its ring, at the level given (not normalised), with its words in the file.
  {
    const S = (extra) => ({ duration: 30, voices: [{}], tracks: [], notes: Array.from({ length: 75 }, (_, i) => note(i % 3 ? "marimba" : "sine", { t: i * 0.4, dur: 1.5, vel: 0.9 })), drone: Array.from({ length: 60 }, (_, i) => ({ t: i / 2, dur: 0.5, midi: 47, level: 0.5, track: 0 })), texture: [], hits: Array.from({ length: 30 }, (_, i) => ({ t: i + 0.02, drum: kit.drums[0].id, amp: 0.7, tune: 0, decay: 0.2, pan: 0 })), ...extra });
    const hz = 48000, s = S({}), AH = await E.assetsFor(new OfflineAudioContext(2, 1, hz), A), render48 = render;
    await AH.ensure?.(E.scoreKinds(s));
    for (const mk of [0.5, 9]) {
      const w = await E.renderHeard(s, AH, render48, hz, mk), whole = await E.renderOffline(s, AH, render48, hz, mk), N = [0, 1].map((c) => whole.getChannelData(c));
      let off = 0, most = 0;
      for (let t = 0; t + 8 <= 32; t += 8) for (const c of [0, 1]) off = Math.max(off, Math.abs(20 * Math.log10(rms(w[c].subarray(t * hz, Math.min(30, t + 8) * hz)) / rms(N[c].subarray(t * hz, Math.min(30, t + 8) * hz)))));
      for (const c of [0, 1]) for (let i = 0; i < 30 * hz; i++) most = Math.max(most, Math.abs(w[c][i] - N[c][i]));
      need(off < 0.1, `a WAV is at the level heard in every 8 s, make-up ${mk} (${off} dB)`);
      need(most < 0.01, `a WAV's parts join without a click, make-up ${mk} (${most})`);
      need(w[0].length >= 30 * hz && w[0].length <= 34 * hz && Math.abs(w[0].at(-1)) < 1e-6 && Math.abs(w[1].at(-1)) < 1e-6, `a WAV holds the take and its ring, and ends at silence (${w[0].length / hz})`);
      if (mk === 9) need(Math.max(peak(w[0]), peak(w[1])) > 0.9 && Math.max(peak(w[0]), peak(w[1])) < 0.991, "a WAV passes the same ceiling");
      if (mk === 0.5) {
        const f = E.wavFile(w, hz, { INAM: "a name", ISFT: "", ICMT: "Cr\u00e9dits: odd" }), v = new DataView(f.buffer), txt = new TextDecoder("latin1").decode(f.subarray(0, 300)), at = txt.indexOf("data");
        const dec = await new OfflineAudioContext(2, 1, hz).decodeAudioData(f.slice().buffer);
        let d = 0; for (const c of [0, 1]) { const q = dec.getChannelData(c); for (let i = 0; i < q.length; i += 7) d = Math.max(d, Math.abs(q[i] - w[c][i])); }
        need(d < 1e-4 && dec.length === w[0].length && dec.sampleRate === hz, `a WAV reads back as the samples given (${d})`);
        need(v.getUint32(4, true) === f.length - 8 && v.getUint32(at + 4, true) === w[0].length * 4 && at % 2 === 0, "a WAV's sizes are right");
        need(new TextDecoder().decode(f.subarray(0, at)).includes("Cr\u00e9dits: odd") && txt.includes("INAM") && !txt.includes("ISFT"), "a WAV carries its name and credits, and no empty tag");
      }
    }
    {
      const late = S({ notes: s.notes.filter((e) => e.t > 1).map((e) => ({ ...e, t: e.t + 0.013 })), drone: [], hits: [] }), w = await E.renderHeard(late, AH, render48, hz, 1), whole = await E.renderOffline(late, AH, render48, hz, 1), N = whole.getChannelData(0);
      let most = 0; for (let i = 0; i < 5 * hz; i++) most = Math.max(most, Math.abs(w[0][i] - N[i]));
      need(most < 1e-3, `the first sound after a lead-in is as heard (${most})`);
    }
    // With a whole-mix line: the WAV (the line over the whole dry mix, then the compressor) is the
    // live graph's render (the filter before the compressor), and the line darkens it.
    {
      const m = S({ mix: { filter: [[2, 0.15], [12, 0.8], [22, 0.3]], resonance: 0.3 } }), w = await E.renderHeard(m, AH, render48, hz, 9), whole = await E.renderOffline(m, AH, render48, hz, 9), N = [0, 1].map((c) => whole.getChannelData(c));
      let off = 0, most = 0;
      for (let t = 0; t + 8 <= 32; t += 8) for (const c of [0, 1]) off = Math.max(off, Math.abs(20 * Math.log10(rms(w[c].subarray(t * hz, Math.min(30, t + 8) * hz)) / rms(N[c].subarray(t * hz, Math.min(30, t + 8) * hz)))));
      for (const c of [0, 1]) for (let i = 0; i < 30 * hz; i++) most = Math.max(most, Math.abs(w[c][i] - N[c][i]));
      need(off < 0.1 && most < 0.01, `with a whole-mix line, a WAV is the live graph's render (${off} dB, ${most})`);
      const plain = await E.renderOffline(s, AH, render48, hz, 9), df = (x) => x.map((v, i, a) => v - (a[i - 1] ?? 0)), d = (x) => rms(df(df(df(x.subarray(3 * hz, 6 * hz)))));
      need(d(N[0]) < d(plain.getChannelData(0)) * 0.5, `a dark mix line takes the high sound out (${d(N[0])}, ${d(plain.getChannelData(0))})`);
    }
    // With a space line that moves through the take: the WAV, whose 8 s parts each follow the line
    // from their own start, is the one-piece render within 0.1 dB in every 8 s; and the line moves
    // the sound (against the take with no space).
    {
      const m = S({ mix: { space: [[0, 0], [5, 1], [11, 0.05], [19, 1], [26, 0.2]] }, bars: Array.from({ length: 30 }, (_, i) => ({ t: i })) }), w = await E.renderHeard(m, AH, render48, hz, 1), whole = await E.renderOffline(m, AH, render48, hz, 1), N = [0, 1].map((c) => whole.getChannelData(c));
      const plain = (await E.renderOffline(s, AH, render48, hz, 1)).getChannelData(0);
      let off = 0, most = 0, moved = 0;
      for (let t = 0; t + 8 <= 32; t += 8) for (const c of [0, 1]) off = Math.max(off, Math.abs(20 * Math.log10(rms(w[c].subarray(t * hz, Math.min(30, t + 8) * hz)) / rms(N[c].subarray(t * hz, Math.min(30, t + 8) * hz)))));
      for (const c of [0, 1]) for (let i = 0; i < 30 * hz; i++) most = Math.max(most, Math.abs(w[c][i] - N[c][i]));
      for (let t = 0; t + 2 <= 30; t += 2) moved = Math.max(moved, rms(N[0].subarray(t * hz, (t + 2) * hz).map((v, i) => v - plain[t * hz + i])) / rms(plain.subarray(t * hz, (t + 2) * hz)));
      // The same on what the space changes alone (each render less its take with no space line), where
      // a part that follows the line from the wrong start shows in dB.
      const wh = await E.renderHeard(s, AH, render48, hz, 1);
      let offWet = 0;
      for (let t = 0; t + 8 <= 32; t += 8) { const e = Math.min(30, t + 8) * hz, d = (x, y) => x.subarray(t * hz, e).map((v, i) => v - y[t * hz + i]); offWet = Math.max(offWet, Math.abs(20 * Math.log10(rms(d(w[0], wh[0])) / rms(d(N[0], plain))))); }
      need(off < 0.1 && most < 0.01 && offWet < 0.1, `with a moving space line, a WAV is the one-piece render (${off} dB, ${most}; what the space changes, ${offWet} dB)`);
      need(moved > 0.02, `a space line moves the sound (the change is ${moved} of the sound at most)`);
    }
    need((await E.renderHeard(s, AH, render48, hz, 1, null, () => true)) === null, "a WAV can be stopped");
    const loudEnd = await E.renderHeard(S({ duration: 29.9 }), AH, render48, hz, 1); need(Math.abs(loudEnd[0].at(-1)) < 1e-6, "a WAV ends at silence");
  }
  // The scheduler, on a clock the test moves: every event is asked for once, at its own time, from
  // the start, from a seek, over a loop's wraps and across a swap.
  {
    const score = { duration: 40, voices: [{}], tracks: [], notes: [], hits: [], texture: [], drone: [] };
    for (let i = 0; i < 80; i++) { score.notes.push(note("sine", { t: i / 2, dur: 0.2 })); score.hits.push({ t: i / 2 + 0.25, drum: "x", amp: 1 }); }
    for (let i = 0; i < 20; i++) { score.texture.push({ t: i * 2, dur: 2, env: [1, 1] }); score.drone.push({ t: i * 2, dur: 2, midi: 47 + (i % 2), level: 1, track: 0 }); }
    const tr = { events: (a, b) => JSON.stringify(Object.fromEntries(["notes", "hits", "texture"].map((k) => [k, score[k].map((e, i) => [e.t, i]).filter(([t]) => t >= a && t < b).map(([, i]) => i)]))) };
    const run = (loop, from, upTo, swapAt = null) => {
      const ctx = { currentTime: 100 }, log = [];
      const g = { ctx, voiceOf: { sine: [1] }, setTextureVoices() {}, stopAll() {}, note: (e, w) => log.push(["notes", e.t, w]), hit: (e, w) => log.push(["hits", e.t, w]), textureBar: (e, w, s = 0) => log.push(["texture", e.t + s, w, s]), droneRun: (e, w, s = 0) => log.push(["drone", e.t + s, w, s]), fadeHeld: (w) => log.push(["fade", null, w]) };
      const p = new E.Player(g, score, tr); if (loop) p.loop = { a: loop[0], b: loop[1] };
      p.start(from); clearInterval(p.timer);
      let swapped = false;
      while (p.playing && ctx.currentTime < 100 + upTo) { ctx.currentTime += 0.025; if (swapAt && !swapped && ctx.currentTime > 100 + swapAt) { swapped = true; p.swap(score); } p.tick(); }
      clearInterval(p.timer);
      return log;
    };
    const onTime = (log, kind, from) => log.filter((x) => x[0] === kind && !x[3]).every((x) => Math.abs(x[2] - (100.08 + x[1] - from)) < 1e-6);
    const count = (log, kind) => log.filter((x) => x[0] === kind && !x[3]).length;
    const all = run(null, 0, 45);
    for (const [k, n] of [["notes", 80], ["hits", 80], ["texture", 20], ["drone", 20]]) need(count(all, k) === n && onTime(all, k, 0), `live: every ${k} event once, on time (${count(all, k)} of ${n})`);
    const seek = run(null, 11, 45);
    for (const [k, n] of [["notes", 58], ["hits", 58], ["texture", 14], ["drone", 14]]) need(count(seek, k) === n && onTime(seek, k, 11), `seek: every ${k} event once, on time (${count(seek, k)} of ${n})`);
    need(["texture", "drone"].every((k) => seek.some((x) => x[0] === k && x[3] === 1)), "seek: the layers under way are joined part way");
    const lp = run([10, 14], 10, 40), wraps = lp.filter((x) => x[0] === "fade").map((x) => x[2]);
    need(wraps.length >= 9 && wraps.every((w, i) => Math.abs(w - (100.08 + 4 * (i + 1))) < 1e-6), `loop: the held layers fade at each wrap (${wraps.length})`);
    for (const k of ["notes", "hits"]) { const ts = lp.filter((x) => x[0] === k).map((x) => x[2]), gap = ts.slice(1).map((t, i) => t - ts[i]); need(ts.length >= 72 && gap.every((d) => Math.abs(d - 0.5) < 1e-6), `loop: ${k} run on evenly through the wraps (${ts.length})`); }
    for (const k of ["texture", "drone"]) need(lp.filter((x) => x[0] === k && x[1] === 10).length >= 9, `loop: ${k} starts again at each wrap`);
    const sw = run(null, 0, 45, 11.3), f = sw.filter((x) => x[0] === "fade");
    need(f.length === 1 && sw.some((x) => x[0] === "drone" && x[3] > 0 && Math.abs(x[2] - f[0][2]) < 1e-6), "swap: the held layers fade once and come back at the cut");
    need(count(sw, "notes") === 80 && count(sw, "hits") === 80, `swap: no note or hit lost or doubled (${count(sw, "notes")}, ${count(sw, "hits")})`);
    // The whole-mix line in live play: every event lies on the line at its own time, every point is
    // reached, and at each wrap the corner glides to the loop's start over 40 ms.
    {
      const M = await import("./mix.js"), sc = { ...score, bars: Array.from({ length: 40 }, (_, i) => ({ t: i })), mix: { filter: [[0, 0.2], [5, 0.9], [12, 0.4], [30, 1]] } }, k = M.mixLine(sc), hzAt = (t) => M.cornerHz(M.lineAt(k, t), 48000);
      const lineRun = (loop, from, upTo) => {
        const ctx = { currentTime: 100 }, log = [], f = { setValueAtTime: (v, t) => log.push(["set", t, v]), exponentialRampToValueAtTime: (v, t) => log.push(["ramp", t, v]), cancelScheduledValues: (t) => log.push(["cancel", t]) };
        const g = { ctx, stage: { lp: { frequency: f, Q: {}, context: { sampleRate: 48000 } } }, voiceOf: { sine: [1] }, setTextureVoices() {}, stopAll() {}, note() {}, hit() {}, textureBar() {}, droneRun() {}, fadeHeld() {} };
        const p = new E.Player(g, sc, tr); if (loop) p.loop = { a: loop[0], b: loop[1] };
        p.start(from); clearInterval(p.timer);
        while (p.playing && ctx.currentTime < 100 + upTo) { ctx.currentTime += 0.025; p.tick(); }
        clearInterval(p.timer);
        return log.filter((x) => x[0] !== "cancel");
      };
      const near = (a, b) => Math.abs(a / b - 1) < 1e-9, all = lineRun(null, 0, 35), ramps = all.filter((x) => x[0] === "ramp" && x[1] >= 100.08);
      need(ramps.every((x) => near(x[2], hzAt(x[1] - 100.08))) && all.every((x, i) => i === 0 || x[1] >= all[i - 1][1] - 1e-12), "live: the whole-mix line is scheduled on the line, in time order");
      need(k.filter(([t]) => t > 0).every(([t, v]) => ramps.some((x) => Math.abs(x[1] - 100.08 - t) < 1e-9 && near(x[2], M.cornerHz(v, 48000)))), "live: every point of the whole-mix line is reached at its time");
      const lp = lineRun([10, 14], 10, 13), wraps = [1, 2].map((i) => 100.08 + 4 * i);
      need(wraps.every((at) => lp.some((x) => x[0] === "ramp" && Math.abs(x[1] - at - 0.04) < 1e-9 && near(x[2], hzAt(10))) && !lp.some((x) => x[1] > at + 1e-9 && x[1] < at + 0.04 - 1e-9)), "loop: at each wrap the whole-mix corner glides to the loop's start over 40 ms");
      // A space line gained by an edit in play: the hall's return holds the spec's gain to the cut,
      // then glides to the new line over 40 ms (it ramped from the start of play, a jump at once).
      // At a stop the filter opens and the space goes back to the spec's gain over 40 ms.
      {
        const ctx = { currentTime: 100 }, log = [], P = (n) => ({ value: 1, setValueAtTime: (v, t) => log.push([n, "set", t, v]), linearRampToValueAtTime: (v, t) => log.push([n, "ramp", t, v]), exponentialRampToValueAtTime: (v, t) => log.push([n, "ramp", t, v]), cancelScheduledValues: (t) => log.push([n, "cancel", t]) });
        const stage = { lp: { frequency: P("lp"), Q: {}, context: { sampleRate: 48000 } }, wet: { gain: P("wet") }, wet0: 0.35 };
        const g = { ctx, stage, voiceOf: { sine: [1] }, setTextureVoices() {}, stopAll() {}, note() {}, hit() {}, textureBar() {}, droneRun() {}, fadeHeld() {} };
        const plain = { ...score, bars: Array.from({ length: 40 }, (_, i) => ({ t: i })) }, spaced = { ...plain, mix: { space: [[0, 1]] } };
        const p = new E.Player(g, plain, tr); p.start(0); clearInterval(p.timer);
        while (ctx.currentTime < 105) { ctx.currentTime += 0.025; p.tick(); }
        const cut = ctx.currentTime + 0.05, n0 = log.length; p.swap(spaced);
        const w = log.slice(n0).filter((x) => x[0] === "wet"), hi = M.spaceGain(1, 0.35);
        need(w[0]?.[1] === "cancel" && Math.abs(w[0][2] - cut) < 1e-9 && w[1]?.[1] === "set" && Math.abs(w[1][2] - cut) < 1e-9 && w[1][3] === 0.35 && w.some((x) => x[1] === "ramp" && Math.abs(x[2] - cut - 0.04) < 1e-9 && Math.abs(x[3] - hi) < 1e-9), `swap: a space line gained in play glides from the spec's gain at the cut (${JSON.stringify(w.slice(0, 3))})`);
        const n1 = log.length, at = ctx.currentTime; p.stop(); clearInterval(p.timer);
        const r = log.slice(n1), rest = (n, v) => r.some((x) => x[0] === n && x[1] === "ramp" && Math.abs(x[2] - at - 0.04) < 1e-9 && x[3] === v);
        need(rest("lp", 24000) && rest("wet", 0.35), `stop: the filter opens and the space goes back to the spec's gain (${JSON.stringify(r)})`);
      }
    }
    // The loop queue in the Player: a queued loop is heard at the wrap, its notes start there and
    // none of the old loop's after it, and an edit between the pick and the wrap keeps it.
    for (const edit of [false, true]) {
      const ctx = { currentTime: 100 }, log = [], landed = [], w = edit ? "with an edit" : "";
      const g = { ctx, voiceOf: { sine: [1] }, setTextureVoices() {}, stopAll() {}, note: (e, at) => log.push(["notes", e.t, at]), hit() {}, textureBar() {}, droneRun() {}, fadeHeld: (at) => log.push(["fade", null, at]) };
      const p = new E.Player(g, score, tr); p.loop = { a: 10, b: 14 }; p.onLoop = (N) => landed.push([N, ctx.currentTime]);
      p.start(10); clearInterval(p.timer);
      let r = null;
      while (ctx.currentTime < 108) {
        ctx.currentTime += 0.025; p.now();
        if (!r && ctx.currentTime > 101.08) r = p.queueLoop({ a: 20, b: 22, from: 40, to: 43 });
        if (edit && ctx.currentTime > 102.08 && ctx.currentTime < 102.11) p.swap(score);
        p.tick();
      }
      need(r.kind === "queued", `queue ${w}: a pick 3 s before the wrap is queued (${r.kind})`);
      need(landed.length === 1 && landed[0][0].a === 20 && landed[0][1] >= 104.08 && landed[0][1] < 104.08 + 0.026, `queue ${w}: the page hears of it once, at the wrap (${JSON.stringify(landed)})`);
      const after = log.filter((x) => x[0] === "notes" && x[2] >= 104.08 - 1e-9);
      need(after.length > 0 && after.every((x) => { const d = (x[2] - 104.08 - (x[1] - 20)) / 2; return x[1] >= 20 && x[1] < 22 && Math.abs(d - Math.round(d)) < 1e-6; }), `queue ${w}: after the wrap only the queued loop's notes, on time`);
      need(log.filter((x) => x[0] === "notes" && x[1] >= 10 && x[1] < 14).every((x) => x[2] < 104.08 - 1e-9), `queue ${w}: none of the old loop's notes after the wrap`);
    }
    // The queue's own scheduler (loop_queue.js), driven on invented times at 48 kHz: 50 picks, each
    // heard within one audio frame (128 samples) of its wrap, at the first wrap after it; a late pick
    // and a short loop never schedule two loops over one stretch of time.
    {
      const sr = 48000, frame = 128 / sr;
      let seed = 7; const rnd = () => ((seed = (seed * 1103515245 + 12345) % 2147483648) / 2147483648);
      const sim = (loop, from) => {
        const st = { t0: 100.08 - from, h: from, loop, next: null }, clock = [], spans = [], wraps = [];
        const S = { st, spans, wraps, now: 100, t0h: st.t0, heard: loop };
        const out = { window: (a, b) => { if (b > a) spans.push([st.t0 + a, st.t0 + b, st.loop]); }, resume() {},
          wrap: (at, L, N) => { wraps.push({ at, L, N, t0: st.t0 }); clock.push({ at, t0: st.t0, loop: N }); } };
        S.step = (dt, tick = true) => { S.now += dt; while (clock.length && clock[0].at <= S.now) { const c = clock.shift(); S.t0h = c.t0; S.heard = c.loop; } if (tick) Q.schedule(st, S.now, out); };
        S.heardNow = () => S.now - S.t0h; S.pending = () => clock.length;
        S.pick = (q) => { const r = Q.pick({ heard: S.heard, next: st.next, pending: clock.length }, q, S.heardNow()); if (r.kind !== "short") st.next = r.next; return r; };
        S.apart = () => { const z = [...spans].sort((x, y) => x[0] - y[0]); return z.every((x, i) => i === 0 || x[0] >= z[i - 1][1] - 1e-9); };
        S.step(0);
        return S;
      };
      const dt = () => 0.018 + rnd() * 0.02; // a timer that runs early and late
      const m = sim({ a: 2, b: 6 }, 2);
      let ok = 0; const bad = [];
      for (let i = 0; i < 50; i++) {
        const L = m.heard, len = 1 + rnd() * 3, a = Math.round(rnd() * 3000) / 100, q = { a, b: a + len, i };
        const at = L.a + 0.5 + rnd() * (L.b - L.a - 0.85); // 0.5 s in to 0.35 s before the end
        while (m.heard !== L || m.heardNow() < at) m.step(dt());
        const r = m.pick(q), n0 = m.wraps.length;
        while (m.heard === L) m.step(dt());
        const wr = m.wraps.find((x) => x.N.i === i), first = m.spans.find((x) => x[2].i === i), last = m.spans.filter((x) => x[2] === L).at(-1);
        const good = r.kind === "queued" && wr && m.wraps.indexOf(wr) === n0 && Math.abs(wr.t0 + q.a - wr.at) < frame && Math.abs(first[0] - wr.at) < frame && Math.abs(last[1] - wr.at) < frame && m.heard.i === i;
        if (good) ok++; else bad.push([i, r.kind, wr && wr.t0 + q.a - wr.at]);
      }
      need(ok === 50, `queue: 50 picks each start within one audio frame of the wrap after them (${ok} of 50; ${JSON.stringify(bad.slice(0, 3))})`);
      need(m.apart(), "queue: over 50 picks, no two loops scheduled over one stretch of time");
      // A late pick, with the wrap fixed already and with the wrap not yet fixed: one loop later.
      for (const fixed of [true, false]) {
        const s2 = sim({ a: 2, b: 6 }, 2), L = s2.heard;
        while (s2.heardNow() < 5.68) s2.step(0.01);
        if (fixed) s2.step(0.1); else s2.step(0.1, false); // a tick, or a late timer
        const pend = s2.pending(), r = s2.pick({ a: 8, b: 10, i: "late" });
        while (s2.now < 100.08 + 12) s2.step(dt());
        const wr = s2.wraps.find((x) => x.N.i === "late");
        need(r.kind === "late" && pend === (fixed ? 1 : 0) && wr && Math.abs(wr.at - (100.08 + 8)) < frame && s2.wraps.indexOf(wr) === 1 && s2.wraps[0].N === L, `queue: a pick in the last 0.3 s lands one loop later (${fixed ? "wrap fixed" : "wrap not yet fixed"}: ${r.kind}, ${wr && wr.at})`);
        need(s2.apart(), `queue: a late pick never schedules both loops at once (${fixed ? "wrap fixed" : "wrap not yet fixed"})`);
        need(/one loop later/.test(Q.pickWords(r.kind, "B", "A")), "queue: a late pick is said");
      }
      // A loop under 0.3 s cannot be queued, and says why; a short loop playing takes a queued loop at
      // its first wrap not yet fixed.
      const s3 = sim({ a: 2, b: 6 }, 2);
      for (let k = 0; k < 40; k++) s3.step(dt());
      const r3 = s3.pick({ a: 8, b: 8.2, i: "short" });
      while (s3.now < 100.08 + 10) s3.step(dt());
      need(r3.kind === "short" && !s3.spans.some((x) => x[2].i === "short") && s3.apart(), `queue: a loop under 0.3 s is refused (${r3.kind})`);
      need(/cannot be queued: it is shorter than 0.3 s/.test(Q.pickWords(r3.kind, "B", "A")), "queue: the refusal says why");
      const s4 = sim({ a: 0, b: 0.2 }, 0);
      for (let k = 0; k < 7; k++) s4.step(dt());
      const pend = s4.pending(), r4 = s4.pick({ a: 8, b: 10, i: "after" });
      while (s4.now < 103) s4.step(dt());
      const w4 = s4.wraps.find((x) => x.N.i === "after");
      need(pend > 0 && r4.kind === "late" && w4 && Math.abs(w4.t0 + 8 - w4.at) < frame && s4.apart(), `queue: under a short loop, the queued loop lands at a wrap not yet fixed, alone (${pend} fixed, ${r4.kind})`);
      // One loop queued at a time: a second pick replaces the first; picking the loop playing clears it.
      const s5 = sim({ a: 2, b: 6 }, 2);
      s5.step(0.5); s5.pick({ a: 8, b: 10, i: "one" }); s5.step(0.5); const r5 = s5.pick({ a: 12, b: 14, i: "two" });
      while (s5.now < 100.08 + 6) s5.step(dt());
      need(r5.was?.i === "one" && s5.heard.i === "two" && !s5.spans.some((x) => x[2].i === "one"), "queue: a new pick replaces the one queued");
      const s6 = sim({ a: 2, b: 6 }, 2), L6 = s6.heard;
      s6.step(0.5); s6.pick({ a: 8, b: 10 }); const r6 = s6.pick({ a: 2, b: 6 });
      while (s6.now < 100.08 + 6) s6.step(dt());
      need(r6.kind === "clear" && s6.heard === L6, "queue: picking the loop playing clears the queue");
    }
  }
  // Fading held layers leaves silence.
  { const [c, g] = graph(3); for (const r of E.droneRuns({ drone: [{ t: 0, dur: 3, midi: 47, level: 1, track: 0 }] })) g.droneRun(r, 0); g.fadeHeld(1.5); const x = (await c.startRendering()).getChannelData(0); need(rms(x, 1.7, 2.9) < 1e-6 && rms(x, 0.6, 1.4) > 0.005, "a faded drone is silent"); }
  // A sample that will not decode is fetched once more past the cache; failing again, the error
  // names the file and the context's rate.
  {
    const real = window.fetch, asked = [], bad = "samples/hall_ir.wav";
    let failAlways = false;
    // The bad copy is three bytes; the fake decoder refuses exactly those.
    window.fetch = (u, init) => { const c = init?.cache || "default"; if (String(u).endsWith(bad)) { asked.push(c); if (failAlways || c !== "reload") return Promise.resolve(new Response(new Uint8Array([1, 2, 3]))); } return real(u, init); };
    const ctx = { sampleRate: 12345, decodeAudioData: async (buf) => { if (buf.byteLength === 3) throw new Error("invalid content"); return { sampleRate: 12345, length: 1, duration: 1, numberOfChannels: 1, getChannelData: () => new Float32Array(1) }; } };
    try {
      await E.loadAssets(ctx);
      need(asked.join() === "default,reload", `a bad cached sample is fetched again past the cache (${asked})`);
      asked.length = 0; failAlways = true;
      const e = await E.loadAssets(ctx).then(() => null, (x) => x);
      need(e && e.message.includes(bad) && e.message.includes("12345 Hz") && e.message.includes("invalid content"), `a sample that will not decode is named with the rate (${e?.message})`);
    } finally { window.fetch = real; }
  }
  done({ checks, failures });
})().catch((e) => done({ checks: 0, failures: [`threw: ${e} ${e?.stack ?? ""}`] }));
