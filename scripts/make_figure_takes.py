"""The three figure takes on the Salt Spring year (an arpeggio, an ostinato and strummed chords), made
from the folk take: the same data, chords and seasons, with its guitar replaced by figures.
Usage: python3 -I scripts/make_figure_takes.py"""
import copy, json
from pathlib import Path

DATA = Path(__file__).resolve().parent.parent / "data"
folk = json.loads((DATA / "take_saltspring_folk.json").read_text(encoding="utf-8"))
T = {t["id"]: t for t in folk["tracks"]}


def bind(field, dom, rng, rnd=False):
    return {"bind": {"domain": dom, "field": field, "flip": False, "range": rng, "round": rnd}}


def figure(tid, name, kind, field, notes, steps, per, *, vel, degree=None, octave=0, level=0.7, pan=0.0, ring=2.0, bright=None, sounding=None, chord=None):
    """A note track whose rhythm walks a figure; the field gates it and sets what is bound to it."""
    fig = {"notes": notes}
    if sounding:
        fig["sounding"] = {"levels": {"field": field, "edges": sounding[1], "base": sounding[0]}}
    if chord is not None:
        fig["chord"] = chord
    tr = {"id": tid, "name": name, "kind": kind, "layer": field, "when": None, "cap": None,
          "emitter": {"type": "series", "gate": field, "register": {"order": "listed", "spacing_degrees": 2},
                      "degree": degree or {"fixed": 0}, "velocity": vel, "count": {"fixed": 1}, "sub_steps": 1,
                      "stagger": 0, "ring_slots": ring, "bright": bright, "variants": [], "walk_down_when": None},
          "sampler": {"by": {"kind": "grid", "steps": steps, "cell": {"per_step": per} if per > 1 else {"steps": 1}}, "figure": fig},
          "strip": {"level": level, "mute": False, "solo": False, "pan": {"fixed": pan}}}
    if octave:
        tr["octave"] = octave
    return tr


def keep(tid, **strip):
    t = copy.deepcopy(T[tid]); t["strip"].update(strip)
    if tid == "storm":  # a shorter stroke than the folk take's, under the busier figures
        t["emitter"]["ring_slots"] = 1.5
    return t


def write(name, title, step, tracks):
    t = copy.deepcopy(folk)
    t.update(id=name, title=title, made_with="Topophone 0.5.1 (Claude Code)", tracks=tracks)
    t["clock"]["step_seconds"] = step
    for d in (DATA, DATA.parent / "web/data"):  # the page reads its own copy
        (d / f"{name}.json").write_text(json.dumps(t, indent=1, ensure_ascii=False) + "\n", encoding="utf-8")


def main():
    # Six notes a season, two a month: up the chord and back. A dry month thins it to its first notes.
    write("take_saltspring_arpeggio", "Salt Spring: The Island Year (arpeggio)", 0.42, [
        figure("arp", "Rain, an arpeggio (acoustic guitar)", "acoustic", "rain", [0, 2, 4, 7, 4, 2], "x", 2,
               vel=bind("rain", [0, 260], [0.35, 0.8]), level=0.8, pan=-0.2, ring=3.0, sounding=[2, [20, 45, 80, 120]]),
        figure("answer", "Wet months, a three-note answer (kalimba)", "kalimba", "wet", [4, 2, 0], "x", 1,
               vel=bind("wet", [25, 260], [0.25, 0.6]), octave=1, level=0.5, pan=0.25, ring=2.0),
        keep("fiddle", level=0.5), keep("bass"), keep("flute"), keep("year"), keep("storm"), keep("bed"),
    ])
    # Two figures of unlike length over seasons of twelve cells: eight cells with rests (rain, fuller in
    # winter) and five without (air temperature, fuller and higher in summer).
    write("take_saltspring_ostinato", "Salt Spring: The Island Year (ostinato)", 0.6, [
        figure("rainfig", "Rain, eight cells (marimba)", "marimba", "rain", [0, 4, 7, 4, 9, 4], "x.xx.xxx", 4,
               vel=bind("rain", [0, 260], [0.35, 0.8]), level=0.8, pan=-0.35, ring=2.0, sounding=[2, [20, 45, 80, 120]]),
        figure("airfig", "Air temperature, five cells (vibraphone)", "vibraphone", "t_season", [7, 4, 9, 4, 8], "x", 4,
               vel=bind("t_season", [1, 18.5], [0.25, 0.55]), degree=bind("t_season", [1, 18.5], [0, 2], True),
               octave=1, level=0.45, pan=0.35, ring=2.5, sounding=[2, [5, 9, 14]]),
        keep("bass"), keep("flute", level=0.5), keep("year"), keep("storm"), keep("bed"),
    ])
    # Six strings strummed over a season's six half-months, down and up: a dry month sounds only the low
    # strings. Wet months add struck piano chords.
    write("take_saltspring_strum", "Salt Spring: The Island Year (strummed)", 0.42, [
        figure("strum", "Rain, strummed chords (acoustic guitar)", "acoustic", "rain", [0, 4, 7, 9, 11, 14], "x.xxxx", 2,
               vel=bind("rain", [0, 260], [0.35, 0.85]), octave=-1, level=0.9, pan=-0.2, ring=3.0, sounding=[2, [20, 45, 80, 120]],
               chord={"gap_seconds": 0.018, "stroke": "both"}),
        figure("struck", "Wet months, struck chords (piano)", "piano", "wet", [0, 2, 4, 7], "x", 1,
               vel=bind("wet", [25, 260], [0.25, 0.6]), level=0.6, pan=0.25, ring=2.0, chord={}),
        keep("fiddle", level=0.5), keep("bass"), keep("flute"), keep("year"), keep("storm"), keep("bed"),
    ])


if __name__ == "__main__":
    main()
