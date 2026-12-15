"""The studio's starter takes: each pack opens on a take built from layers, so a
beginner meets layers, transforms and tracks at once. Snow Course and Granby are their lifted
takes with each track's field turned into a layer read "as read" (the same values, so the same
sound), plus one layer left unloaded to switch on. Okanagan and Superior are new packs.
Writes web/data/take_*_starter.json and data/take_*_starter.json (the same bytes).
Usage: python3 -I scripts/make_starter_takes.py"""
import copy, json
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
WEB, DATA = ROOT / "web/data", ROOT / "data"
ORIGIN = {"pack": None, "take": None, "by": "studio S6 starter"}
STRIP = {"level": 1.0, "mute": False, "solo": False}


def load(name):
    return json.loads((WEB / name).read_text(encoding="utf-8"))


def bind(field, rng, domain=(0.0, 1.0), flip=False, rnd=False):
    return {"bind": {"field": field, "domain": list(domain), "range": list(rng), "flip": flip, "round": rnd}}


def renamed(x, frm, to):
    """Field references (the keys field and gate, at any depth) moved from one id to another."""
    if isinstance(x, list):
        return [renamed(y, frm, to) for y in x]
    if isinstance(x, dict):
        return {k: (to if k in ("field", "gate") and v == frm else renamed(v, frm, to)) for k, v in x.items()}
    return x


def layer_up(take, track_id, field, lid, name, steps=()):
    """Turn a track's field into a layer read through `steps` ("as read" by default)."""
    take.setdefault("layers", []).append({"id": lid, "name": name, "of": field, "steps": list(steps), "loaded": True})
    for i, tr in enumerate(take["tracks"]):
        if tr["id"] == track_id:
            tr = renamed(tr, field, lid)
            tr["layer"] = lid
            take["tracks"][i] = tr


def series(gate, degree, velocity, spacing=2, count=None, sub_steps=1.0, stagger=0.25, ring=1.5, bright=None):
    return {"type": "series", "gate": gate, "register": {"order": "listed", "spacing_degrees": spacing},
            "degree": degree, "velocity": velocity, "count": count or {"fixed": 1}, "walk_down_when": None,
            "sub_steps": sub_steps, "stagger": stagger, "ring_slots": ring, "bright": bright, "variants": []}


def track(tid, name, kind, emitter, layer=None, when=None, level=1.0, pan=None):
    t = {"id": tid, "name": name, "kind": kind, "emitter": emitter, "strip": {**STRIP, "level": level}, "when": when, "cap": None, "origin": ORIGIN}
    if pan:
        t["strip"]["pan"] = pan
    if layer:
        t["layer"] = layer
    return t


def daily(sid, source, variable, gauges, year, start_month=10, usual="record_day"):
    return {"kind": "daily_series", "id": sid, "source": source, "variable": variable, "time_variable": "time", "gauges": gauges,
            "year": year, "start_month": start_month, "min_valid": None, "usual": usual, "derive": []}


def snow():
    t = load("take_plan.json")
    t.update(id="take_snow_starter", title="Snow Course, in layers (starter)", origin=ORIGIN)
    layer_up(t, "courses", "ratio", "share", "April 1 snow, share of the median")
    layer_up(t, "drone", "basin", "basin_share", "Basin, the courses' median share")
    # Switch on to hear each course's April 1 snow by rank instead of by share (a pizzicato line).
    t["layers"].append({"id": "apr1_rank", "name": "April 1 snow, by rank", "of": "snow.apr1", "steps": [{"op": "rank"}], "loaded": False})
    t["tracks"].append(track("rank", "April 1 snow, by rank", "bare",
                             series("apr1_rank", bind("apr1_rank", (0, 8), rnd=True), bind("apr1_rank", (0.3, 0.8)), spacing=1, ring=1.2), layer="apr1_rank", level=0.8))
    return t


def granby():
    t = load("take_wy2024.json")
    t.update(id="take_granby_starter", title="Granby WY2024, in layers (starter)", origin=ORIGIN)
    # The lifted take's "placed" is a log rescale over the water year: the layer's Log transform.
    t["derive"] = [d for d in t["derive"] if d["id"] != "placed"]
    t["exhibit"] = {"usual_by_bar": "river.usual"}
    t["layers"] = [{"id": "flow", "name": "Flow", "of": "river.value", "steps": [{"op": "fit", "log": True}], "loaded": True}]
    # The track reads and is gated by the layer: the same gaps as river.value.
    t["tracks"] = [renamed(renamed(x, "placed", "flow"), "river.value", "flow") | {"layer": "flow"} for x in t["tracks"]]
    t["layers"].append({"id": "vs_usual", "name": "Flow, share of the usual day", "of": "share", "steps": [{"op": "fit", "log": True}], "loaded": False})
    t["tracks"].append(track("vs_usual", "Share of usual", "bare",
                             series("vs_usual", bind("vs_usual", (0, 8), rnd=True), bind("vs_usual", (0.25, 0.7)), spacing=2), layer="vs_usual", level=0.8))
    return t


def granby_drums():
    # the Granby water year with a drum lane. Flow (the gauges' median) thins the
    # hats through hit chance; the share of the usual day sets the accent. Kick and snare are
    # accented, so they hold; the hats fill in through the freshet.
    t = granby()
    t.update(id="take_granby_drums", title="Granby WY2024 with a drum lane (starter)", origin=ORIGIN)
    t["derive"].append({"op": "reduce", "id": "flow_step", "of": "river.value", "stat": "median"})
    t["layers"] += [
        {"id": "pulse", "name": "Flow, one value a day (for the drums)", "of": "flow_step", "steps": [{"op": "fit", "log": True}], "loaded": True},
        {"id": "pulse_usual", "name": "Share of the usual day, one value a day (for the drums)", "of": "summary", "steps": [{"op": "fit", "log": True}], "loaded": True},
    ]
    t["tracks"].append(track("drums", "Drums", "kit", {"type": "drums", "cell": {"per_step": 2}, "rows": [
        {"id": "kick", "drum": "kick", "steps": "X...X...X...X..."},
        {"id": "snare", "drum": "snare", "steps": "....X.......X..."},
        {"id": "hat", "drum": "hat", "steps": "x.x.x.x.x.x.x.x.", "level_db": -4, "pan": 0.2}],
        "accent": {"bind": {"field": "pulse_usual", "domain": [0.0, 1.0], "range": [-18.0, 0.0], "levels": 4}},
        "chance": {"bind": {"field": "pulse", "domain": [0.0, 1.0], "range": [0.2, 0.95], "levels": 4}},
        "seed": 3}, level=0.8))
    return t


def okanagan():
    return {
        "schema": "sg-take/2", "id": "take_okanagan_starter", "title": "Okanagan WY2024, in layers (starter)", "origin": ORIGIN,
        "shapers": [daily("river", "okanagan", "discharge", ["08NM050", "08NM085"], 2024),
                    daily("lake", "okanagan", "level", ["08NM083"], 2024),
                    daily("air", "summerland", "tmean", ["112G8L1"], 2024, usual="year")],
        "clock": {"step_seconds": 0.25, "lead_in_seconds": 1.0, "play": None},
        "harmony": {"root_midi": 50, "scale": [0, 2, 4, 7, 9]},
        "derive": [{"op": "reduce", "id": "lake_level", "of": "lake.value", "stat": "median"},
                   {"op": "ratio", "id": "share", "of": "river.value", "to": "river.usual", "on_zero": None},
                   {"op": "reduce", "id": "summary", "of": "share", "stat": "median"},
                   {"op": "baseline", "id": "year_median", "of": "river.value", "stat": "median", "over": "all"}],
        "layers": [
            {"id": "flow", "name": "River flow, Penticton and Oliver", "of": "river.value", "steps": [{"op": "fit", "log": True}], "loaded": True},
            {"id": "level", "name": "Okanagan Lake level", "of": "lake_level", "steps": [{"op": "fit"}], "loaded": True},
            {"id": "warmth", "name": "Air at Summerland, a week's mean", "of": "air.value", "steps": [{"op": "smooth", "window": 7}, {"op": "fit"}], "loaded": True},
            {"id": "vs_usual", "name": "Flow, share of the usual day", "of": "share", "steps": [{"op": "fit", "log": True}], "loaded": False},
        ],
        "tracks": [
            track("flow", "River flow", "course", series("flow", bind("flow", (0, 10), rnd=True), bind("flow", (0.25, 0.75)), spacing=3),
                  layer="flow", pan={"spread": {"order": "lon", "width": 0.6}}),
            track("level", "Lake level", "drone", {"type": "hold", "field": "level", "midi": 38, "level": bind("level", (0.05, 0.3)), "variants": []}, layer="level"),
            track("warmth", "Air temperature", "bare", series("warmth", bind("warmth", (0, 7), rnd=True), bind("warmth", (0.2, 0.55)), spacing=1, ring=1.0),
                  layer="warmth", level=0.7),
            track("vs_usual", "Share of usual", "bare", series("vs_usual", bind("vs_usual", (0, 8), rnd=True), bind("vs_usual", (0.25, 0.7))), layer="vs_usual", level=0.8),
        ],
        "bars": {"values": "river.value", "coverage": "river.value", "summary": "summary", "baselines": "year_median"},
        "exhibit": {"usual_by_bar": "river.usual"},
    }


def superior():
    regions = ["west", "nshore", "keweenaw", "royale", "thunder", "central", "northeast", "whitefish"]
    return {
        "schema": "sg-take/2", "id": "take_superior_starter", "title": "Superior's ice year, in layers (starter)", "origin": ORIGIN,
        "shapers": [daily("ice", "superior", "ice", regions, 2026, start_month=11, usual="year"),
                    daily("lake", "superior", "ice", ["lake"], 2026, start_month=11, usual="year"),
                    daily("usual", "superior", "ice_median", ["lake"], 2026, start_month=11, usual="year"),
                    daily("air", "superior", "tmean", regions, 2026, start_month=11, usual="year")],
        "clock": {"step_seconds": 0.3, "lead_in_seconds": 1.0, "play": ["2025-11-01", "2026-06-15"]},
        "harmony": {"root_midi": 45, "scale": [0, 3, 5, 7, 10]},
        "derive": [{"op": "reduce", "id": "cover", "of": "lake.value", "stat": "median"},
                   {"op": "reduce", "id": "usual_cover", "of": "usual.value", "stat": "median"},
                   {"op": "ratio", "id": "vs_usual", "of": "cover", "to": "usual_cover", "on_zero": None},
                   {"op": "baseline", "id": "year_median", "of": "ice.value", "stat": "median", "over": "all"}],
        "layers": [
            {"id": "region_ice", "name": "Ice by region", "of": "ice.value", "steps": [{"op": "fit"}], "loaded": True},
            {"id": "lake_cover", "name": "Lake cover", "of": "cover", "steps": [{"op": "fit"}], "loaded": True},
            {"id": "cold", "name": "Air over the regions, a week's mean", "of": "air.value", "steps": [{"op": "smooth", "window": 7}, {"op": "fit"}], "loaded": False},
            {"id": "ahead", "name": "Cover against the usual day", "of": "vs_usual", "steps": [{"op": "fit"}], "loaded": False},
        ],
        "tracks": [
            # A region sounds once it holds some ice (above 1 percent): pizzicato, higher with more ice.
            track("region_ice", "Ice by region", "bare", series("region_ice", bind("region_ice", (0, 9), rnd=True), bind("region_ice", (0.3, 0.8)), spacing=1, ring=1.2),
                  layer="region_ice", when={"field": "ice.value", "op": ">", "value": 1.0}, pan={"spread": {"order": "lon", "width": 0.9}}),
            track("lake_cover", "Lake cover", "drone", {"type": "hold", "field": "lake_cover", "midi": 33, "level": bind("lake_cover", (0.03, 0.3)), "variants": []}, layer="lake_cover"),
            track("cold", "Air temperature", "course", series("cold", bind("cold", (0, 8), rnd=True), bind("cold", (0.2, 0.5)), spacing=1, ring=1.0),
                  layer="cold", level=0.7, pan={"spread": {"order": "lon", "width": 0.9}}),
            # A second drone, a fifth above the first, swells where the cover runs ahead of the usual day.
            track("ahead", "Against the usual", "drone", {"type": "hold", "field": "ahead", "midi": 40, "level": bind("ahead", (0.0, 0.25)), "variants": []}, layer="ahead"),
        ],
        # The words' share: the whole lake's cover against its median day over 17 winters (a
        # region's own-year median is near zero, so a share of it means nothing).
        "bars": {"values": "ice.value", "coverage": "ice.value", "summary": "vs_usual", "baselines": "year_median"},
        "exhibit": {"usual_by_bar": "ice.usual"},
    }


def godbout():
    # A six-hour forecast step is one bar of 16 slots at 126 beats a minute. The counts (congas, log
    # drums, glockenspiel, pizzicato) are the song's own rules, from take_godbout_counts.json.
    c = json.loads((DATA / "take_godbout_counts.json").read_text(encoding="utf-8"))
    keep = {"congas": "wind", "logs": "rain", "glock": "snow", "pizz": "wind_up"}
    tracks = []
    for t in c["tracks"]:
        lid = keep[t["id"]]
        tracks.append(renamed(t, f"fc.{lid}", lid) | {"layer": lid, "cap": None, "origin": ORIGIN})
    beat = lambda i, d, s, **k: {"id": i, "drum": d, "steps": s, **k}  # noqa: E731
    tracks += [
        track("air", "Air temperature", "flute", {**series("air", bind("air", (0, 9), rnd=True), bind("air", (0.25, 0.55)), ring=2.0)}, layer="air", level=0.8),
        track("sax", "Pressure", "bearsax", series("pressure", bind("pressure", (0, 7), rnd=True, flip=True), bind("pressure", (0.35, 0.7), flip=True), ring=3.0), layer="pressure", level=0.8, pan={"fixed": 0.2})
        | {"octave": -2, "sampler": {"by": {"kind": "spread", "hits": {"fixed": 3}, "grid": 16}}},
        # The sun is the pulse: it sets the accent and how many plain hits sound.
        track("sun_kit", "Sun", "kit", {"type": "drums", "cell": {"per_step": 16}, "kit": "sampled", "rows": [
            beat("kick", "kick", "X...x...X...x..."), beat("snare", "snare", "....x.......x..."), beat("hat", "hat", "..x.x.x...x.x.x.", pan=0.15)],
            "accent": bind("sun_step", (-20, -5)), "chance": bind("sun_step", (0.1, 1.0)), "seed": 1}, layer="sun_step"),
        # Rain or snow brings in the rest of the kit.
        track("wet_kit", "Rain and snow", "kit", {"type": "drums", "cell": {"per_step": 16}, "kit": "sampled", "rows": [
            beat("kick", "kick", "X...x.x.X...x..."), beat("snare", "snare", "....X.......X.x."), beat("ride", "ride", "x.x.x.x.x.x.x.x.", pan=-0.2, level_db=-6), beat("crash", "crash", "X...............", pan=0.3, level_db=-8)],
            "accent": bind("wet_step", (-16, -4)), "seed": 2}, layer="wet_step", when={"field": "precip_step", "op": ">", "value": 0.1}),
        track("cloud", "Cloud", "drone", {"type": "hold", "field": "cloud", "midi": 38, "level": bind("cloud", (0.02, 0.18)), "variants": [], "follow": True}, layer="cloud"),
    ]
    lay = lambda i, n, of, steps=(), loaded=True: {"id": i, "name": n, "of": of, "steps": list(steps), "loaded": loaded}  # noqa: E731
    fc = dict(c["shapers"][0]); fc["fields"] = [*fc["fields"], {"id": "sun", "variable": "sw"}]
    red = lambda i, f: {"op": "reduce", "id": i, "of": f"fc.{f}", "stat": "median"}  # noqa: E731
    return c | {
        "id": "take_godbout_starter", "title": "Godbout Outlook, in layers (starter)", "origin": ORIGIN, "shapers": [fc], "tracks": tracks,
        "derive": [*c["derive"], red("sun_now", "sun"), red("precip_step", "precip"), red("cloud_now", "cloud")],
        "layers": [lay("air", "Air temperature, a forecast", "fc.temp", [{"op": "fit"}]), lay("sun_step", "Sun, a forecast", "sun_now", [{"op": "fit"}]), lay("wet_step", "Rain and snow, a forecast", "precip_step", [{"op": "fit"}]),
                   lay("wind", "Wind at 10 m, a forecast", "fc.wind"), lay("rain", "Rain, a forecast", "fc.rain"), lay("snow", "Snow, a forecast", "fc.snow"),
                   lay("pressure", "Pressure, a forecast", "fc.pressure", [{"op": "fit"}]), lay("cloud", "Cloud, a forecast", "cloud_now", [{"op": "fit"}]), lay("wind_up", "Wind at 700 hPa, a forecast", "fc.wind_up", (), False)],
    }


for name, t in [("godbout", godbout()), ("snow", snow()), ("granby", granby()), ("okanagan", okanagan()), ("superior", superior()), ("granby_drums", granby_drums())]:
    body = json.dumps(t, indent=1, ensure_ascii=False) + "\n"
    fn = f"take_{name}.json" if name == "granby_drums" else f"take_{name}_starter.json"
    for d in (WEB, DATA):
        (d / fn).write_text(body, encoding="utf-8")
    print(f"{fn}: {len(t.get('layers', []))} layers, {len(t['tracks'])} tracks")
