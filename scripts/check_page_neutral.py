"""The page's code names no piece, source, variable or plan,
and holds no piece's words. Reads the workbench and studio pages (app.js, studio.js and its studio_*.js modules, sources.js, engine_b.js, their HTML and
CSS; synth.js is the synth deck's voice table, whose
voice names (pluck, bell) are instrument names the render spec picks, so these are left out). The names to refuse are taken from the catalogue, so a new entry extends the gate.
Exits 1 on any hit. --selftest plants a word and checks that the gate fails.
Usage: python3 -I scripts/check_page_neutral.py [--selftest]"""
import json, re, sys
from pathlib import Path

WEB = Path(__file__).resolve().parent.parent / "web"
FILES = ["app.js", "engine_b.js", "index.html", "workbench.css", "studio.js", "studio.html", "studio.css", "sources.js", "guide.js", "roll.js", "studio_ui.js", "line_chart.js", "voices.js", "roll_template.html", "phone.js", "phone_query.js", "background.js", "draft.js", "phone.css", "geo.js", "progress.js", "link.js", "own.js", "import.js", "pack.js", "studio_state.js", "studio_edits.js", "studio_render.js", "studio_pane.js", "studio_harmony.js", "studio_transform.js", "studio_sound.js", "studio_tracks.js", "studio_map.js", "studio_sources.js", "studio_playback.js", "studio_keep.js", "studio_level.js", "loop_queue.js", "mix.js", "studio_fader.js", "studio_fold.js", "studio_recode.js", "studio_rings.js", "studio_trace.js"]
# Piece words: Snow Course and the river pieces. Whole words, any case.
WORDS = ["winter", "winters", "course", "courses", "april", "pillow", "swe", "snow", "snowpack",
         "gauge", "gauges", "flow", "river", "ice", "freshet", "harp", "cello", "pluck", "breath", "bare"]
# Structure: fields a piece owns.
STRUCT = [r"plan_kind", r"\.piece\b", r"\[[\"']piece[\"']\]", r"snow_course", r"daily_series", r"time_series"]


def names_from_catalogue():
    cat = json.loads((WEB / "data/catalogue.json").read_text(encoding="utf-8"))
    out = set()
    for e in cat["entries"]:
        out.update([e["id"], e["source"]["id"], e["variable"]])
        out.update(p["name"] for p in e.get("plans", []))
        for p in e.get("plans", []):
            out.update((p.get("plan") or {}).get("gauges", []))
        if e["source"].get("variable"):
            out.add(e["source"]["variable"])
    # "time" is every source's axis (CF), not a piece's name: the import pane's time role names it.
    out.discard("time")
    return sorted(out)


def scan(texts):
    hits = []
    names = names_from_catalogue()
    for f, t in texts.items():
        for n, line in enumerate(t.splitlines(), 1):
            # Words inside identifiers count too: snowView, pillow_apr1, ice-days.
            spaced = re.sub(r"([a-z])([A-Z])", r"\1 \2", line)
            tokens = set(re.split(r"[^a-z0-9]+", spaced.lower()))
            for w in WORDS:
                if w in tokens:
                    hits.append(f"{f}:{n}: word {w!r}")
            for p in STRUCT:
                if re.search(p, line):
                    hits.append(f"{f}:{n}: structure {p!r}")
            for nm in names:
                if re.search(rf"[\"'`]{re.escape(nm)}[\"'`]", line):
                    hits.append(f"{f}:{n}: catalogue name {nm!r}")
    return hits


texts = {f: (WEB / f).read_text(encoding="utf-8") for f in FILES}
if "--selftest" in sys.argv:
    planted = dict(texts)
    planted["app.js"] = planted["app.js"] + "\nconst x = 'the winter';\n"
    assert scan(planted), "the gate did not catch a planted word"
    planted["app.js"] = texts["app.js"] + "\nif (s.plan_kind) {}\n"
    assert scan(planted), "the gate did not catch a planted structure"
    for plant in ["const snowView = 1;", "x.pillow_apr1 = 2;", "s['piece'].ratio", "if (id === '08NN002') {}"]:
        planted["app.js"] = texts["app.js"] + "\n" + plant + "\n"
        assert scan(planted), f"the gate did not catch {plant}"
    print("selftest ok: planted words, identifiers, structure and a site id all caught")
hits = scan(texts)
for h in hits[:40]:
    print(h)
print(f"{len(hits)} hits in {', '.join(FILES)}")
sys.exit(1 if hits else 0)
