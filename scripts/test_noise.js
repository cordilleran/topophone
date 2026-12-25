// The noise render checks, run in the page by scripts/test_noise.py: hand-made scores, rendered
// offline by engine B. Calls done({checks, failures, measured}). The `control` checks run the same
// measurements on what the engine already plays (pillow_texture, a panned drum), so a failure
// elsewhere is the engine's and not the measure's.
const done = arguments[arguments.length - 1];
(async () => {
  const E = await import("./engine_b.js"), render = await (await fetch("data/render.json")).json(), sr = 44100;
  const dry = structuredClone(render);
  for (const k of Object.values(dry.shared.kinds)) k.send = 0; // no reverb: a gap must be heard as one
  const A = await E.loadAssets(new OfflineAudioContext(1, 100, sr));
  let checks = 0; const failures = [], measured = {};
  const need = (ok, what) => { checks++; if (!ok) failures.push(what); };

  // ---- Scores (the shapes of the design's section 2, and the present pillow's) ----
  const score = (texture, more = {}) => ({ schema: "sg-score/3", voices: [], tracks: [{ id: "nz", kind: "texture" }], bars: [], notes: [], drone: [], texture, hits: [], duration: Math.max(...texture.map((x) => x.t + x.dur), 1) + 0.5, ...more });
  // Steps of `d` seconds from `t0`, one level each; `more(i)` adds bright and pan.
  const steps = (t0, d, levels, more = () => ({})) => levels.map((v, i) => ({ t: t0 + i * d, dur: d, bar: i, env: [v], track: 0, ...more(i) }));
  const whole = async (s) => E.renderDry(s, A, dry, sr);
  const heard = async (s) => { const b = await E.renderOffline(s, A, dry, sr, 1, false); return [b.getChannelData(0), b.getChannelData(1)]; };

  // ---- Measures ----
  const power = (x, a, b) => { let q = 0; const i = Math.round(a * sr), j = Math.round(b * sr); for (let k = i; k < j; k++) q += x[k] * x[k]; return q / (j - i); };
  const both = (c, a, b) => power(c[0], a, b) + power(c[1], a, b);
  const db = (p, q) => 10 * Math.log10((p + 1e-30) / (q + 1e-30));
  const fft = (re, im) => {
    const N = re.length;
    for (let i = 1, j = 0; i < N; i++) { let bit = N >> 1; for (; j & bit; bit >>= 1) j ^= bit; j ^= bit; if (i < j) { [re[i], re[j]] = [re[j], re[i]]; [im[i], im[j]] = [im[j], im[i]]; } }
    for (let len = 2; len <= N; len <<= 1) {
      const a = (-2 * Math.PI) / len, wr = Math.cos(a), wi = Math.sin(a), h = len >> 1;
      for (let i = 0; i < N; i += len) { let cr = 1, ci = 0; for (let k = 0; k < h; k++) { const p = i + k, q = p + h, vr = re[q] * cr - im[q] * ci, vi = re[q] * ci + im[q] * cr; re[q] = re[p] - vr; im[q] = im[p] - vi; re[p] += vr; im[p] += vi; const t = cr * wr - ci * wi; ci = cr * wi + ci * wr; cr = t; } }
    }
  };
  // The band's centre: the geometric mean of the two ends of where the spectrum, smoothed over a
  // third of an octave, is within 3 dB of its highest.
  const centre = (x, a, b) => {
    const N = 4096, sum = new Float64Array(N / 2);
    for (let at = Math.round(a * sr); at + N <= b * sr; at += N / 2) {
      const re = new Float64Array(N), im = new Float64Array(N);
      for (let i = 0; i < N; i++) re[i] = x[at + i] * (0.5 - 0.5 * Math.cos((2 * Math.PI * i) / N));
      fft(re, im);
      for (let k = 0; k < N / 2; k++) sum[k] += re[k] * re[k] + im[k] * im[k];
    }
    const pts = [];
    for (let f = 80; f < 16000; f *= 2 ** (1 / 24)) {
      let q = 0, n = 0;
      for (let k = Math.ceil((f * 2 ** (-1 / 6) * N) / sr); k <= (f * 2 ** (1 / 6) * N) / sr; k++) { q += sum[k]; n++; }
      pts.push([f, n ? q / n : 0]);
    }
    const top = Math.max(...pts.map((p) => p[1])), over = pts.filter((p) => p[1] >= top / 2);
    return Math.sqrt(over[0][0] * over.at(-1)[0]);
  };

  // ---- Test 7: brightness and place ----
  {
    const run = (more) => steps(0.5, 0.5, Array(12).fill(0.8), () => more);
    const at = async (more) => { const c = await whole(score(run(more))); return { rms: db(both(c, 1, 6), 1), hz: centre(c[0], 1, 6), c }; };
    // Control: the present band (render.json's band_hz) is found where it is.
    const [lo, hi] = render.shared.kinds.texture.band_hz, mid = Math.sqrt(lo * hi);
    const p = await whole(score([{ t: 0.5, dur: 6, bar: 0, env: Array(600).fill(0.8), track: 0 }]));
    const found = centre(p[0], 1, 6);
    measured.control_band_hz = [found, mid];
    need(Math.abs(Math.log2(found / mid)) < 0.25, `control: the present band's centre is measured at ${found} Hz against ${mid}`);
    const hit = async (pan) => { const c = await whole(score([], { texture: [], hits: [{ t: 0.1, drum: "kick", amp: 0.5, tune: 0, decay: 0.2, pan, bar: 0, track: 0, row: "k" }], duration: 1 })); return db(power(c[0], 0.1, 0.4), power(c[1], 0.1, 0.4)); };
    const hl = await hit(-1), hr = await hit(1);
    need(hl > 20 && hr < -20, `control: a panned drum is 20 dB to one side (${hl}, ${hr})`);

    const br = [];
    for (const b of [0, 0.25, 0.5, 0.75, 1]) br.push({ b, ...(await at({ bright: b })) });
    const rms = br.map((x) => x.rms), spread = Math.max(...rms) - Math.min(...rms);
    measured.brightness = br.map((x) => ({ bright: x.b, rms_db: x.rms, centre_hz: x.hz, spec_hz: 250 * 24 ** x.b }));
    need(spread <= 1, `7: RMS is within 1 dB across brightness (${spread.toFixed(2)} dB: ${rms.map((v) => v.toFixed(2))})`);
    // Else the check above would pass with brightness ignored.
    need(br.every((x, i) => !i || x.hz > br[i - 1].hz * 1.3), `7: each brightness puts the band higher (${br.map((x) => Math.round(x.hz))} Hz)`);
    need(Math.abs(Math.log2(br[0].hz / 250)) < 0.4 && Math.abs(Math.log2(br[4].hz / 6000)) < 0.4, `7: the band runs from 250 Hz to 6000 Hz (${Math.round(br[0].hz)}, ${Math.round(br[4].hz)})`);
    const plain = await at({});
    need(Math.abs(Math.log2(plain.hz / mid)) < 0.25, `7: with no brightness the band is the present one (${Math.round(plain.hz)} Hz)`);
    for (const [pan, sign] of [[-1, 1], [1, -1]]) {
      const c = (await at({ pan })).c, d = db(power(c[0], 1, 6), power(c[1], 1, 6));
      need(d * sign >= 20, `7: pan ${pan} puts at least 20 dB between the channels (left is ${d.toFixed(1)} dB over right)`);
    }
    for (const more of [{}, { pan: 0 }]) {
      const c = (await at(more)).c, d = db(power(c[0], 1, 6), power(c[1], 1, 6));
      need(Math.abs(d) < 1.5, `7: ${"pan" in more ? "pan 0" : "no pan"} is in the middle (left is ${d.toFixed(2)} dB over right)`);
    }
  }

  // ---- Test 8: the joins of a run of equal steps ----
  // Three measures against the middles of the steps, over 39 joins of 0.5 s steps (so the 8 s
  // parts of renderDry fall inside the run):
  //  mean  10 ms windows from -30 to +60 ms of a join, averaged over all joins: a small dip or
  //        bump at every join. Random noise averages out.
  //  each  30 ms windows around each join by itself: one bad join.
  //  step  the largest second difference within 10 ms of a join over the largest in the middles:
  //        a click.
  // Thresholds, from the same measures on the present engine: an unbroken 20 s pillow_texture
  // band (no real joins; control_long below) gives mean 0.38 dB, each 0.52 dB, step 1.01, which is
  // random noise alone. Over 12 noise seeds it ranged over mean 0.25 to 0.69, each 0.36 to 0.72,
  // step 0.95 to 1.07; the limits sit about twice the worst of these in dB (step: well clear of
  // 1.07). The same band restarted every step (control_restarted) gives mean 3.3 dB, each 2.3 dB,
  // step 1.66. A band at 250 Hz is narrower in Hz and far noisier (each up to 1.9 dB), so these
  // limits are for the present band and higher.
  const LIMIT = { mean: 1.2, each: 1.6, step: 1.4 };
  {
    const t0 = 0.5, d = 0.5, n = 40, joins = Array.from({ length: n - 1 }, (_, i) => t0 + (i + 1) * d), mids = Array.from({ length: n }, (_, i) => t0 + (i + 0.5) * d);
    const joinsOf = (c) => {
      const ref = mids.reduce((q, m) => q + both(c, m - 0.1, m + 0.1), 0) / n;
      let mean = 0, each = 0;
      for (let o = -0.03; o <= 0.0601; o += 0.005) mean = Math.max(mean, Math.abs(db(joins.reduce((q, j) => q + both(c, j + o - 0.005, j + o + 0.005), 0) / joins.length, ref)));
      for (const j of joins) for (let o = -0.03; o <= 0.0301; o += 0.005) each = Math.max(each, Math.abs(db(both(c, j + o - 0.015, j + o + 0.015), ref)));
      const jerk = (at) => { let m = 0; for (const x of c) for (const t of at) for (let i = Math.round((t - 0.01) * sr); i < (t + 0.01) * sr; i++) m = Math.max(m, Math.abs(x[i + 1] - 2 * x[i] + x[i - 1])); return m; };
      return { mean, each, step: jerk(joins) / jerk(mids.slice(1)) };
    };
    const ok = (m) => m.mean < LIMIT.mean && m.each < LIMIT.each && m.step < LIMIT.step;
    const long = joinsOf(await whole(score([{ t: t0, dur: n * d, bar: 0, env: Array(2000).fill(0.8), track: 0 }])));
    measured.control_long = long;
    need(ok(long), `control: one unbroken pillow band passes the join measures (${JSON.stringify(long)})`);
    // One rendered step laid down 40 times, each with its own start and stop. Made by hand: the
    // engine may rightly join one-value steps handed to it in a score.
    const parts = [new Float32Array((t0 + n * d + 1) * sr), new Float32Array((t0 + n * d + 1) * sr)];
    {
      const one = await whole(score([{ t: 0.1, dur: d, bar: 0, env: [0.8, 0.8], track: 0 }]));
      for (let k = 0; k < n; k++) for (let c = 0; c < 2; c++) { const at = Math.round((t0 + k * d - 0.1) * sr); for (let i = 0; i < one[c].length && at + i < parts[c].length; i++) parts[c][at + i] += one[c][i]; }
    }
    const restarted = joinsOf(parts);
    measured.control_restarted = restarted;
    need(!ok(restarted), `control: a band restarted each step is caught (${JSON.stringify(restarted)})`);
    for (const [name, more] of [["plain", {}], ["bright and placed", { bright: 0.75, pan: 0.4 }]]) {
      const s = score(steps(t0, d, Array(n).fill(0.8), () => more));
      for (const [how, f] of [["export", whole], ["offline", heard]]) {
        const m = joinsOf(await f(s));
        measured[`joins ${name} ${how}`] = m;
        need(ok(m), `8: no dip or click at the joins, ${name}, ${how} render (${JSON.stringify(m)})`);
      }
    }
  }

  // A run's ends and the gap between two runs.
  {
    const s = score([...steps(0.5, 0.5, Array(6).fill(0.8)), ...steps(4.5, 0.5, Array(6).fill(0.8))]);
    for (const [how, f] of [["export", whole], ["offline", heard]]) {
      const c = await f(s), ref = both(c, 1, 3), rel = (a, b) => db(both(c, a, b), ref);
      need(rel(3.535, 4.495) < -50 && rel(0.1, 0.499) < -50 && rel(7.535, 7.9) < -50, `8: a gap between runs is silent, ${how} (${[rel(0.1, 0.499), rel(3.535, 4.495), rel(7.535, 7.9)].map((v) => v.toFixed(1))} dB)`);
      // Not the first start of the offline render: there the output stage's compressor is still
      // settling from the render's own start (about 3 dB for some tens of milliseconds).
      for (const [a, b] of [[0.535, 0.6], [3.4, 3.465], [4.535, 4.6], [7.4, 7.465]].slice(how === "export" ? 0 : 1)) need(Math.abs(rel(a, b)) < 2, `8: a run is at its level 35 ms from its ends, ${how} (${a} s: ${rel(a, b).toFixed(1)} dB)`);
    }
  }

  // A change inside a run: it holds until the step starts and has arrived after the glide, which
  // is at most a quarter of the step and at most 0.25 s.
  for (const d of [2, 0.4]) {
    const t0 = 0.5, glide = Math.min(d / 4, 0.25), c = await whole(score(steps(t0, d, [0.2, 0.8, 0.2], (i) => ({ pan: i === 1 ? 0.6 : -0.6 }))));
    const mid = (i) => both(c, t0 + (i + 0.5) * d, t0 + (i + 0.95) * d);
    need(db(mid(1), mid(0)) > 6, `a level change is heard inside a run, ${d} s steps (${db(mid(1), mid(0)).toFixed(1)} dB)`);
    for (const i of [1, 2]) {
      const b = t0 + i * d, before = db(both(c, b - 0.08, b - 0.002), mid(i - 1)), after = db(both(c, b + glide + 0.005, b + 0.9 * d), mid(i));
      need(Math.abs(before) < 1.5, `nothing moves before its step, ${d} s steps (${before.toFixed(1)} dB at ${b} s)`);
      need(Math.abs(after) < 1.5, `the new level holds ${glide} s into the step, ${d} s steps (${after.toFixed(1)} dB at ${b} s)`);
      const side = db(power(c[0], b + glide + 0.005, b + 0.9 * d), power(c[1], b + glide + 0.005, b + 0.9 * d));
      need(i === 1 ? side < -3 : side > 3, `the new place holds after the glide, ${d} s steps (left is ${side.toFixed(1)} dB over right)`);
    }
  }

  // ---- Test 8: playing from the middle of a run ----
  // The live Player on an offline context: start(from) with a stand-in for the Session's transport,
  // its 25 ms timer stopped, so what start() itself schedules is rendered. Audio time 0.08 s is
  // song time `from`.
  {
    const levels = [0.2, 0.8, 0.2, 0.8, 0.2], pan = (i) => (i % 2 ? 0.6 : -0.6);
    const from = async (s, at) => {
      const ctx = new OfflineAudioContext(2, sr, sr), g = new E.Graph(ctx, A, 0, dry, false);
      g.master.disconnect(); g.master.connect(ctx.destination);
      const tr = { events: (a, b) => { const i = (v) => v.map((x, k) => [x, k]).filter(([x]) => x.t >= a && x.t < b).map(([, k]) => k); return JSON.stringify({ notes: [], drone: [], texture: i(s.texture), bars: [] }); } };
      const p = new E.Player(g, structuredClone(s), tr);
      p.start(at); clearInterval(p.timer);
      const b = await ctx.startRendering();
      return [b.getChannelData(0), b.getChannelData(1)];
    };
    const same = async (s, at, what) => {
      const full = await whole(s), part = await from(s, at);
      const want = [power(full[0], at + 0.04, at + 0.22), power(full[1], at + 0.04, at + 0.22)], got = [power(part[0], 0.12, 0.3), power(part[1], 0.12, 0.3)];
      const off = db(got[0] + got[1], want[0] + want[1]), side = db(got[0], got[1]) - db(want[0], want[1]);
      need(Math.abs(off) < 2 && Math.abs(side) < 3, `${what}: from ${at} s it starts at the level and place of straight play (${off.toFixed(1)} dB, place off by ${side.toFixed(1)} dB)`);
    };
    const ramp = levels.flatMap((v) => Array(100).fill(v)), pill = score([{ t: 0, dur: 5, bar: 0, env: ramp, track: 0 }]);
    await same(pill, 1.5, "control (a many-point envelope)");
    const s = score(steps(0, 1, levels, (i) => ({ pan: pan(i), bright: 0.5 })));
    await same(s, 1.5, "8");
    await same(s, 2.5, "8");
    // Every value moving at each step: in the middle of a glide, and past it.
    const m = score(steps(0, 1, levels, (i) => ({ pan: pan(i), bright: i % 2 ? 0.8 : 0.3 })));
    for (const at of [1.1, 2.12, 3.5]) await same(m, at, "8, all moving");
  }

  done({ checks, failures, measured });
})().catch((e) => done({ checks: 0, failures: ["the check itself failed: " + e.message + " " + e.stack], measured: {} }));
