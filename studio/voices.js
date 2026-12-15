// Voices: what each voice of a take actually plays, read from the compiled score. Pure: it reads
// nothing and loads nothing, so the roll can carry it as it carries the line chart, and a Voices chart in the
// Map and charts tab can call the same three functions later.
//   Voices.build(score, { hidden })  one lane per track (per voice, for a score with no tracks), each with the
//                                    notes that sound: onset, duration, pitch, level after the faders and gates
//   Voices.at(v, t)                  what sounds at song time t, one entry per lane
//   Voices.table(v)                  the same as a table of words: head and rows of text, for a screen reader
// With `hidden` (values hidden) a note keeps its place in time and nothing else: no pitch, no level.
// A made part (the opening and the ending, which sit on no track) is drawn from its own lane; a note
// under a fade or a gate's ramp has its fader factor away from the track's own level, and says so.

// The level the player gives a note (engine_b.js: the velocity law, then the track fader).
const voiceLevel = (vel, gain) => (0.35 + 0.65 * vel) * gain;
const PITCH = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
const pitchName = (m) => `${PITCH[m % 12]}${Math.floor(m / 12) - 1}`;

// The step a song time falls in, as a fraction (bar i starts at i): clamped to the bars.
function stepOf(bars, t) {
  let a = 0, b = bars.length - 1;
  while (a < b) { const m = (a + b + 1) >> 1; if (bars[m].t <= t) a = m; else b = m - 1; }
  const k = bars[a];
  return Math.max(0, Math.min(bars.length - 1, a + (k.dur > 0 ? (t - k.t) / k.dur : 0)));
}

function voicesBuild(score, { hidden = false } = {}) {
  const bars = score.bars || [], tracks = score.tracks || [];
  const solo = tracks.some((x) => x.solo);
  // A take's lanes are its tracks; an older score has no tracks and its lanes are its voices.
  const heads = tracks.length ? tracks.map((x) => ({ id: x.id, name: x.name, kind: x.kind, level: x.level, muted: !!x.mute, soloElsewhere: solo && !x.solo, own: x.level }))
    : (score.voices || []).map((x) => ({ id: x.id, name: x.name, kind: "", level: 1, muted: false, soloElsewhere: false, own: 1 }));
  const lanes = heads.map((h) => ({ ...h, notes: [], silenced: 0, silencedNotes: 0 }));
  const made = { id: "", name: "Made parts", kind: "made", level: 1, muted: false, soloElsewhere: false, own: 1, notes: [], silenced: 0, silencedNotes: 0 };
  const lane = (n, byVoice) => (byVoice ? lanes[n.voice] ?? made : n.track == null ? made : lanes[n.track]);
  const put = (L, n, item) => {
    if (!L) return;
    if (item.level <= 0) { L.silenced++; if (item.kind === "note") L.silencedNotes++; return; }
    const factor = L.own > 0 ? item.gain / L.own : 1;
    const fade = item.kind !== "drone" && Math.abs(factor - 1) > 1e-9;
    const out = { t: item.t, dur: item.dur, step: stepOf(bars, item.t), end: stepOf(bars, item.t + item.dur), pitch: item.pitch, level: item.level, kind: item.kind, made: L === made, fade, label: item.label };
    if (hidden) { out.pitch = null; out.level = null; }
    L.notes.push(out);
  };
  const byVoice = !tracks.length;
  for (const n of score.notes || []) { const g = n.gain ?? 1; put(lane(n, byVoice), n, { t: n.t, dur: n.dur, pitch: n.midi, level: voiceLevel(n.vel, g), gain: g, kind: "note" }); }
  for (const d of score.drone || []) { const L = lane(d, byVoice); put(L, d, { t: d.t, dur: d.dur, pitch: d.midi, level: d.shut ? 0 : d.level, gain: 1, kind: "drone" }); }
  for (const x of score.texture || []) { const env = (x.env || []).filter((v) => v != null); put(lane(x, byVoice), x, { t: x.t, dur: x.dur, pitch: x.midi ?? null, level: env.length ? Math.max(...env) : 0, gain: 1, kind: "texture" }); }
  for (const h of score.hits || []) { const g = h.gain ?? 1; put(lane(h, byVoice), h, { t: h.t, dur: 0, pitch: null, level: h.amp * g, gain: g, kind: "hit", label: h.drum }); }
  const all = made.notes.length ? [...lanes, made] : lanes;
  for (const L of all) {
    L.notes.sort((a, b) => a.t - b.t);
    L.count = L.notes.length;
    // Why a lane has nothing, in the order a person would look: the mute, the solo, the fader, the rest.
    L.why = L.count ? "" : L.muted ? "muted" : L.soloElsewhere ? "silent while another track is solo" : L.silenced ? "fader at zero" : "no notes: gated shut, or nothing in the window";
  }
  return { duration: score.duration, steps: bars.length, labels: bars.map((b) => b.label), hidden, lanes: all };
}

// What sounds at song time t: per lane, its sounding notes (a hit sounds for 0.1 s).
function voicesAt(v, t) {
  return v.lanes.map((L) => ({ name: L.name, sounding: L.notes.filter((n) => n.t <= t && t < n.t + Math.max(n.dur, 0.1)) }));
}

// The lanes in words: one row a lane. Values (pitch, level) only when they are not hidden.
function voicesTable(v) {
  const at = (s) => v.labels[Math.min(v.labels.length - 1, Math.floor(s))] ?? "";
  const head = ["Voice", "State", "Notes", "First", "Last"].concat(v.hidden ? [] : ["Lowest", "Highest", "Loudest"]);
  const rows = v.lanes.map((L) => {
    const base = [L.name, L.why || (L.kind === "made" ? "made part" : "sounds"), String(L.count), L.count ? at(L.notes[0].step) : "", L.count ? at(L.notes[L.count - 1].step) : ""];
    if (v.hidden) return base;
    const p = L.notes.map((n) => n.pitch).filter((x) => x != null), lv = L.notes.map((n) => n.level);
    return base.concat(p.length ? [pitchName(Math.min(...p)), pitchName(Math.max(...p))] : ["", ""], [lv.length ? String(Math.round(Math.max(...lv) * 100) / 100) : ""]);
  });
  return { head, rows };
}

export const Voices = { build: voicesBuild, at: voicesAt, table: voicesTable, pitchName };
