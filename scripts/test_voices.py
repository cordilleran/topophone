"""Voices test: web/voices.js reads a compiled score into one lane per voice, and every note of a take
sits in exactly one lane. For each starter pack's starter take (the first take of each pack with one):
the lanes' notes equal the score's notes per track, after the notes a closed fader silences; a muted track and
a track at fader 0 have an empty lane that says why; values hidden keep the timing and drop the values;
the table has a row a lane. Synthetic scores (invented) check a score with no tracks, the made lane and a solo.
  python3 -I scripts/test_voices.py <outdir> [--packs a,b] [--web <dir>]
Exits 1 on any failed check. Stdlib only. Firefox, muted."""
import argparse, importlib.util, json, sys
from pathlib import Path

ap = argparse.ArgumentParser()
ap.add_argument("outdir", type=Path); ap.add_argument("--packs")
ap.add_argument("--web", type=Path, default=Path(__file__).resolve().parent.parent / "web")
A = ap.parse_args(); A.outdir.mkdir(parents=True, exist_ok=True)
CAT = json.loads((A.web / "data/catalogue.json").read_text(encoding="utf-8"))
TAKES = [x["id"] for x in CAT["entries"] if any(p["kind"] == "take/1" for p in x.get("plans", []))]
PACKS = A.packs.split(",") if A.packs else TAKES
if set(PACKS) - set(TAKES):
    sys.exit(f"no take in pack {sorted(set(PACKS) - set(TAKES))}; the packs are {TAKES}")
spec = importlib.util.spec_from_file_location("wd", Path(__file__).with_name("wd.py"))
wd = importlib.util.module_from_spec(spec); spec.loader.exec_module(wd)
H = wd.Harness(A.web, A.outdir, page="studio.html")
fails, res = [], {}


def need(ok, what):
    if not ok:
        fails.append(what)
    return ok


# In the page: the module's lanes against the score, for the take now open. Returns a list of problems.
CHECK = """const done = arguments[arguments.length - 1];
(async () => {
  const { Voices } = await import("./voices.js"), S = window.__studio, sc = S.score(), bad = [], out = {};
  const v = Voices.build(sc), tracks = sc.tracks || [];
  const want = tracks.map(() => ({ heard: 0, shut: 0 }));
  for (const n of sc.notes) { const w = want[n.track]; if (!w) { bad.push("a note on no track"); continue; } if ((n.gain ?? 1) > 0) w.heard++; else w.shut++; }
  tracks.forEach((t, i) => {
    const L = v.lanes[i], got = L.notes.filter((n) => n.kind === "note").length;
    if (L.id !== t.id) bad.push(`lane ${i} is ${L.id}, not ${t.id}`);
    if (got !== want[i].heard) bad.push(`${t.id}: ${got} notes in its lane, ${want[i].heard} sound in the score`);
    if (L.silencedNotes !== want[i].shut) bad.push(`${t.id}: ${L.silencedNotes} silenced, ${want[i].shut} at a closed fader`);
    if (got + L.silencedNotes !== sc.notes.filter((n) => n.track === i).length) bad.push(`${t.id}: lane does not account for score.notes`);
    if (!L.count && !L.why) bad.push(`${t.id}: an empty lane with no label`);
  });
  // Exactly one lane: the sum over lanes is the score's notes, so no note is in two.
  const total = v.lanes.reduce((a, L) => a + L.notes.filter((n) => n.kind === "note").length + L.silencedNotes, 0);
  if (total !== sc.notes.length) bad.push(`all lanes hold ${total} notes, the score has ${sc.notes.length}`);
  for (const L of v.lanes) for (const n of L.notes) if (!(n.t >= 0 && n.dur >= 0 && Number.isFinite(n.step) && Number.isFinite(n.level) && (n.pitch == null || Number.isFinite(n.pitch)))) { bad.push(`${L.id}: a note with a bad value`); break; }
  const tb = Voices.table(v); if (tb.rows.length !== v.lanes.length || tb.rows.some((r) => r.length !== tb.head.length)) bad.push("the table is not a row a lane");
  const h = Voices.build(sc, { hidden: true }), ht = Voices.table(h);
  if (h.lanes.some((L) => L.notes.some((n) => n.pitch != null || n.level != null))) bad.push("hidden lanes carry a value");
  if (h.lanes.map((L) => L.count).join() !== v.lanes.map((L) => L.count).join() || h.lanes.some((L, i) => L.notes.some((n, k) => n.t !== v.lanes[i].notes[k].t))) bad.push("hidden lanes lose their timing");
  if (ht.head.includes("Highest")) bad.push("the hidden table has value columns");
  out.lanes = v.lanes.length; out.notes = sc.notes.length; out.heard = total; out.empty = v.lanes.filter((L) => !L.count).map((L) => `${L.id}: ${L.why}`);
  // A muted track and a track at fader 0 give an empty lane that says so; then put them back.
  const ids = (S.order ? S.order() : []).filter((id) => { const i = tracks.findIndex((t) => t.id === id); return i >= 0 && sc.notes.some((n) => n.track === i); });
  if (ids.length) {
    const id = ids[0];
    S.op([{ op: "replace", path: `/tracks/@${id}/strip/mute`, value: true }], "mute for the voices test");
    let w = Voices.build(S.score()).lanes.find((L) => L.id === id);
    if (w.count || w.why !== "muted") bad.push(`${id}: muted lane is ${w.count} notes, ${JSON.stringify(w.why)}`);
    S.op([{ op: "replace", path: `/tracks/@${id}/strip/mute`, value: false }], "unmute");
    S.setLevel(id, 0);
    w = Voices.build(S.score()).lanes.find((L) => L.id === id);
    if (w.count || w.why !== "fader at zero") bad.push(`${id}: fader at zero lane is ${w.count} notes, ${JSON.stringify(w.why)}`);
    S.setLevel(id, 1);
    out.tried = id;
  }
  done({ bad, out });
})().catch((e) => done({ bad: ["threw: " + e.message], out: {} }));"""

# Synthetic scores (invented): no tracks, the made lane, a solo, a fade factor.
SYN = """const done = arguments[arguments.length - 1];
(async () => {
  const { Voices } = await import("./voices.js"), bad = [], ok = (c, w) => { if (!c) bad.push(w); };
  const bars = [0, 1, 2, 3].map((i) => ({ label: `2001-01-0${i + 1}`, t: i * 2, dur: 2 }));
  const note = (t, track, gain, vel = 0.5, midi = 60) => ({ t, dur: 1, midi, vel, pan: 0, voice: 0, bar: Math.floor(t / 2), kind: "bare", track, ...(gain == null ? {} : { gain }) });
  const tracks = [{ id: "a", name: "A", level: 1, mute: false, solo: true }, { id: "b", name: "B", level: 0.5, mute: false, solo: false }, { id: "c", name: "C", level: 1, mute: false, solo: true }];
  const sc = { bars, duration: 8, voices: [{ id: "v", name: "V" }], tracks, notes: [note(0, 0), note(2, 0), note(1, 1, 0.5), note(3, 1, 0.25), note(5, 1, 0)], drone: [{ t: 0, dur: 4, midi: 48, level: 0.3 }, { t: 0, dur: 4, midi: 55, level: 0.3, track: 0 }], texture: [], hits: [] };
  const v = Voices.build(sc), L = v.lanes;
  ok(L.length === 4 && L[3].kind === "made" && L[3].count === 1, `a made lane for the drone on no track (${L.length})`);
  ok(L[0].count === 3 && L[1].count === 2 && L[1].silencedNotes === 1, "counts per lane and a closed fader");
  ok(!L[1].notes[0].fade && Math.abs(L[1].notes[0].level - (0.35 + 0.65 * 0.5) * 0.5) < 1e-9, "level after the fader");
  ok(L[1].notes[1].fade === true, "a note at 0.25 of a track at 0.5 is under a fade");
  ok(L[2].count === 0 && L[2].why === "no notes: gated shut, or nothing in the window", `an empty lane says why (${L[2].why})`);
  const so = Voices.build({ ...sc, tracks: tracks.map((t, i) => ({ ...t, solo: i === 0 })) }).lanes;
  ok(so[1].why === "" || so[1].count > 0, "a lane with notes needs no reason");
  ok(so[2].why === "silent while another track is solo", `solo elsewhere (${so[2].why})`);
  const mu = Voices.build({ ...sc, tracks: tracks.map((t, i) => ({ ...t, mute: i === 2 })), notes: sc.notes.slice(0, 2) }).lanes;
  ok(mu[2].why === "muted", "muted");
  const old = Voices.build({ ...sc, tracks: undefined, notes: sc.notes.map((n) => ({ ...n, track: undefined })) }).lanes;
  ok(old.length === 2 && old[0].count === 4 && old[1].kind === "made", `no tracks: a lane per voice (${old.length}, ${old[0]?.count})`);
  ok(Voices.at(v, 0.5)[0].sounding.length === 2 && Voices.at(v, 2.5)[0].sounding.length === 2 && Voices.at(v, 6)[0].sounding.length === 0, "at(t) finds what sounds");
  const h = Voices.table(Voices.build(sc, { hidden: true }));
  ok(!JSON.stringify(h).match(/C4|0\\.6/), "the hidden table says no pitch and no level");
  done({ bad });
})().catch((e) => done({ bad: ["threw: " + e.message] }));"""

try:
    sid = H.session(1)
    H.call("POST", f"/session/{sid}/url", {"url": f"{H.base}/studio.html?pack={PACKS[0]}"})
    need(H.wait(sid, "window.__studio && window.__studio.ready", 120), "studio ready")
    syn = H.js(sid, SYN, asynch=True)
    need(not syn["bad"], f"synthetic scores: {syn['bad']}")
    res["synthetic"] = syn
    for pk in PACKS:
        H.call("POST", f"/session/{sid}/url", {"url": f"{H.base}/studio.html?pack={pk}"})
        if not need(H.wait(sid, "window.__studio && window.__studio.ready && document.querySelectorAll('.track').length > 0", 120), f"{pk}: opened"):
            continue
        r = H.js(sid, CHECK, asynch=True)
        need(not r["bad"], f"{pk}: {r['bad'][:4]}")
        res[pk] = r["out"]
finally:
    H.close()
print(json.dumps({"fails": fails, "results": res}, indent=1))
sys.exit(1 if fails else 0)
