"""Headless Firefox: the Figure card (an arpeggio, a strum, a struck chord, an ostinato) on a track of notes.
Checked in the Salt Spring folk take, whose guitar plays one note a season:
  1. each choice writes the figure it names, its hits sound the notes it lists, and page and engine
     have the same score after every press; the rhythm's kind can change and the figure stays;
  2. a strum: the notes of a hit follow one another by the time set, down on a cell and up on the next,
     and a struck chord sounds at once; a note pressed leaves the chord or joins it;
  3. a layer sets how many notes sound, and a month with less of it has fewer;
  4. Trace names the figure as made; None, and then Undo to the start, give the take as it was;
  5. the shipped takes with a figure open with the card showing it, and every storm month sounds.
  python3 -I scripts/test_figure.py <outdir> [--web <dir>] [--planted]
`--planted` breaks a strum's order at run time and exits 0 only if check 2 catches it. Exits 1 on any
failed check. Stdlib only."""
import argparse, json, sys, time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from wd import Harness  # noqa: E402

ap = argparse.ArgumentParser()
ap.add_argument("outdir", type=Path); ap.add_argument("--web", type=Path, default=Path(__file__).resolve().parent.parent / "web")
ap.add_argument("--planted", action="store_true")
A = ap.parse_args(); A.outdir.mkdir(parents=True, exist_ok=True)
S = "window.__studio"
h = Harness(A.web, A.outdir)
n = 0


def need(ok, what):
    global n
    n += 1
    h.need(ok, what)


try:
    sid = h.session()
    js = lambda s: h.js(sid, s)
    h.call("POST", f"/session/{sid}/url", {"url": f"{h.base}/studio.html?pack=saltspring"})
    need(h.wait(sid, f"!!({S} && {S}.ready)"), "the pack gets ready")

    def take(t):
        js(f"const s = document.getElementById('take'); s.value = '{t}'; s.dispatchEvent(new Event('change'))")
        need(h.wait(sid, f"{S}.state().take === '{t}' && {S}.score().tracks.length > 0", 30), f"{t} opens")
        time.sleep(0.3)

    # The card's controls are named by the track, so find them by the end of the name.
    group = lambda end: f"[...document.querySelectorAll('#sound [role=radiogroup]')].find((g) => g.getAttribute('aria-label').endsWith({json.dumps(end)}))"
    text = "((b) => (b.querySelector('.cap') || b).textContent.trim())"
    press = lambda end, label: js(f"const b = [...({group(end)})?.children || []].find((x) => {text}(x) === {json.dumps(label)}); b?.click(); return !!b")
    chosen = lambda end: js(f"const b = ({group(end)})?.querySelector('[aria-checked=true]'); return b ? {text}(b) : null")
    fig = lambda id: js(f"return {S}.track('{id}').sampler?.figure ?? null")
    notes = lambda id: js(f"const s = {S}.score(), i = s.tracks.findIndex((t) => t.id === '{id}'); return s.notes.filter((x) => x.track === i).map((x) => [x.t, x.midi, x.bar])")
    same = lambda what: need(js(f"return {S}.scoreEquals()"), f"{what}: page score = engine score")

    def hits(id):
        """The track's notes by hit: those less than 0.1 s after the one before, in time order."""
        out = []
        for x in sorted(notes(id)):
            if out and x[0] - out[-1][-1][0] < 0.1: out[-1].append(x)
            else: out.append([x])
        return out

    take("take_saltspring_folk")
    js(f"{S}.selectTrack('guitar')")
    shipped, plain = js(f"return JSON.stringify({S}.plan())"), notes("guitar")
    need(chosen(" figure") == "None", f"1: the guitar has no figure: {chosen(' figure')}")
    # 1. Each choice.
    edits = 0
    for label, chord in (("Arpeggio", None), ("Ostinato", None), ("Strum", True), ("Struck", True), ("Strum", True)):
        need(press(" figure", label), f"1: {label} is offered"); edits += 1
        f = fig("guitar")
        need(f and bool(f.get("chord") is not None) == bool(chord), f"1: {label} writes its figure: {f}")
        need(chosen(" figure") == label, f"1: {label} is the one chosen: {chosen(' figure')}")
        got = hits("guitar")
        need(got and len(notes("guitar")) > len(plain) and all(len(x) == (len(f["notes"]) if chord else 1) for x in got), f"1: {label} sounds its notes at each hit: {sorted({len(x) for x in got})}")
        same(f"1: {label}")
    # 2. The strum's order and its time between strings.
    gap = fig("guitar")["chord"]["gap_seconds"]
    if A.planted: js(f"for (const x of {S}.score().notes) if (x.midi % 2) x.t += 0.01")
    got, cell = hits("guitar"), js(f"return {S}.plan().clock.step_seconds") / 2
    first = min(x[0][0] for x in got)
    for x in got:
        down = round((x[0][0] - first) / cell) % 2 == 0
        order = sorted((y[1] for y in x), reverse=not down)
        if [y[1] for y in x] != order or any(abs(b[0] - a[0] - gap) > 2e-3 for a, b in zip(x, x[1:])):
            need(False, f"2: a strum at {x[0][0]:.2f} s goes {'down' if down else 'up'}, {gap} s a string: {x}"); break
    else:
        need(True, "2")
    if A.planted:
        print("caught" if h.fails else "NOT CAUGHT"); h.close(); sys.exit(0 if h.fails else 1)
    for hand, ups in (("Down", {False}), ("Up", {True})):
        need(press(" strum hand", hand), f"2: the hand {hand} is offered"); edits += 1
        need({x[0][1] > x[-1][1] for x in hits("guitar")} == ups, f"2: every strum goes {hand}")
    js("const r = [...document.querySelectorAll('#sound input[type=range]')].find((x) => x.getAttribute('aria-label').endsWith(' time between strings')); r.value = 10; r.dispatchEvent(new Event('input')); r.dispatchEvent(new Event('change'))"); edits += 1
    need(fig("guitar")["chord"]["gap_seconds"] == 0.01 and all(abs(x[1][0] - x[0][0] - 0.01) < 2e-3 for x in hits("guitar")), "2: 10 ms between strings")
    need(press(" figure", "Struck"), "2: Struck again"); edits += 1
    need(all(len({y[0] for y in x}) == 1 for x in hits("guitar")), "2: a struck chord sounds at once")
    for label in ("Three notes", "Four notes", "Fifths", "Six strings"):
        need(press(" chord notes", label), f"2: {label} is offered"); edits += 1
        f = fig("guitar"); need(all(len(x) == len(f["notes"]) for x in hits("guitar")), f"2: {label}: {f['notes']}")
    step = "[...document.querySelectorAll('#sound .figure .cellrow button')].find((b) => b.getAttribute('aria-label').startsWith('Step 9,'))"
    was = fig("guitar")["notes"]
    js(f"({step}).click()"); edits += 1
    need(fig("guitar")["notes"] == [x for x in was if x != 9], f"2: a note pressed leaves the chord: {fig('guitar')['notes']}")
    js(f"({step}).click()"); edits += 1
    need(fig("guitar")["notes"] == was, "2: pressed again, it is back")
    same("2")
    # 3. The data sets how many notes sound.
    js("const s = [...document.querySelectorAll('#sound .figure select')].find((x) => x.getAttribute('aria-label').endsWith(' figure notes sounding')); s.value = 'rain'; s.dispatchEvent(new Event('change'))"); edits += 1
    rain = js(f"return {S}.fieldValues('rain').rows[0].values")
    size = {}
    for x in hits("guitar"): size.setdefault(len(x), []).append(rain[x[0][2]])
    ks = sorted(size)
    need(len(ks) > 2 and all(max(size[a]) <= min(size[b]) for a, b in zip(ks, ks[1:])), f"3: more rain, more strings: { {k: (min(v), max(v)) for k, v in size.items()} }")
    same("3")
    # 3b. A shorter chord and a longer one keep the link, and every note of either can sound.
    for label in ("Three notes", "Six strings"):
        press(" chord notes", label); edits += 1
        f = fig("guitar"); lv = f["sounding"]["levels"]
        need(lv["base"] + len(lv["edges"]) == len(f["notes"]), f"3b: {label}: the thresholds reach every note: {lv}")
    need(max(len(x) for x in hits("guitar")) == 6, "3b: the wettest months sound all six")
    # 1b. The rhythm's kind changes under it.
    keep = fig("guitar"); need(press(" rhythm", "Spread"), "1b: Spread is offered"); edits += 1
    need(fig("guitar") == keep, "1b: the figure stays when the rhythm changes"); same("1b")
    # 4. Trace, and the way back.
    js("[...document.querySelectorAll('#edavalues button')].find((b) => b.textContent === 'Trace')?.click()")
    words = h.wait(sid, "(document.getElementById('edatrace')?.innerText || '').includes('made, not data') && document.getElementById('edatrace').innerText", 10) or ""
    here = js(f"const s = {S}.score(), i = s.tracks.findIndex((t) => t.id === 'guitar'), b = [...document.querySelectorAll('#edatrace tr')].find((r) => r.textContent.includes('Figure')); return b?.textContent ?? ''")
    need("the data sets how many sound" in here, f"4: and that the data sets how many sound: {here}")
    need("as a chord, struck" in words, f"4: Trace names the chord as made: {words[-300:]}")
    need(press(" figure", "None"), "4: None is offered"); edits += 1
    need(fig("guitar") is None, "4: None takes the figure out"); same("4")
    for _ in range(edits): js(f"{S}.undo()")
    need(js(f"return JSON.stringify({S}.plan())") == shipped, "4: Undo to the start gives the take as it was")
    storms = [i for i, x in enumerate(js(f"return {S}.fieldValues('storm').rows[0].values")) if x is not None]
    need(len(storms) == 41 and sorted({x[2] for x in notes("storm")}) == storms, f"5: the folk take's drum sounds in every storm month: {len(notes('storm'))} of {len(storms)}")
    # 5. The shipped takes.
    for t, tracks in (("take_saltspring_arpeggio", {"arp": "Arpeggio"}), ("take_saltspring_ostinato", {"rainfig": "Ostinato"}), ("take_saltspring_strum", {"strum": "Strum", "struck": "Struck"})):
        take(t)
        for id, label in tracks.items():
            js(f"{S}.selectTrack('{id}')")
            need(chosen(" figure") == label, f"5: {t}, {id} shows {label}: {chosen(' figure')}")
        same(f"5: {t}")
        need(sorted({x[2] for x in notes("storm")}) == storms, f"5: {t} plays every storm month")
finally:
    h.close()
print(json.dumps({"checks": n, "failures": h.fails}, indent=1))
sys.exit(1 if h.fails or not n else 0)
