"""The starter packs' tutorials. Each step is
words, a place on the page to point at, and optionally a "Try it" edit (take ops on the starter
take, so Undo takes it back). Written into web/data/catalogue.json as each entry's "tutorial";
the page shows them on request (Guide) and names no pack itself.
Places: play, layers, dock, sound, laydown, loop, harmony, map, eda, drums, drones, pace,
articulation, chords.
Usage: python3 -I scripts/tutorials.py"""
import json
from pathlib import Path

CAT = Path(__file__).resolve().parent.parent / "web/data/catalogue.json"


def step(say, at, try_=None):
    s = {"say": say, "at": at}
    if try_:
        s["try"] = {"label": try_[0], "ops": try_[1]}
    return s


def load(lid):
    return [{"op": "replace", "path": f"/layers/@{lid}/loaded", "value": True}]


def steps_of(lid, steps):
    return [{"op": "replace", "path": f"/layers/@{lid}/steps", "value": steps}]


T = {
    "granby": {"take": "take_granby_starter", "steps": [
        step("Press Play, or Space. Each day of the 2024 water year (October 2023 to September 2024, the year rivers are counted in) lasts a quarter of a second, and each of the two river gauges sounds one organ note a day, higher and louder as more water passes.", "play"),
        step("The Flow layer is the river's daily flow placed on a log scale, so the spring flood and the winter low both stay audible. A layer's switch loads it into Tracks or takes it out.", "layers"),
        step("With Flow selected, step through the transforms on the right while it plays. Rank places each day among the year's days, so the quiet winter spreads out and the flood flattens.", "dock",
             ("Hear Flow by rank", steps_of("flow", [{"op": "rank"}]))),
        step("Switch on the second layer. A pizzicato line now says how each day compares with the same day over the water years 2011 to 2024: it climbs when the river runs above its usual.", "layers",
             ("Load the share of the usual day", load("vs_usual"))),
        step("Select a track and open its Sound. Pick an instrument, send brightness from a layer, or snap pitch to a few levels: a handful of steps is easier to hear apart than a smooth glide.", "sound"),
        step("Set the loop around the spring snowmelt flood, April to June, with the two sliders, and turn it on with L. Every edit keeps playing, so the before and after sit side by side.", "loop"),
        step("The harmony dial (press 3) sets the root on its outer ring and the mode on its inner ring for every pitched track at once; with Drones follow the root on (in the Drones pane, press 6), drones move to the new root.", "harmony"),
    ]},
    "snow": {"take": "take_snow_starter", "steps": [
        step("Press Play, or Space. Each year from 1949 to 2025 lasts two seconds. Six snow courses (sites where snow depth is measured by hand each spring) in the Kettle uplands strike more notes when their April 1 snow is above their own median, and walk down the scale when it is below.", "play"),
        step("The first layer is each course's April 1 snow as a share of its median, read as it is; its levels set how many notes a course strikes. The second is the courses' median share, held as the drone.", "layers"),
        step("The hiss under it all is the snow pillow's winter, drawn as a band of noise that swells with the water held in the pack.", "laydown"),
        step("Switch on the third layer to hear each course's April 1 snow by its rank among the years, as a pizzicato line: the deep years ring high whatever the course's own scale.", "layers",
             ("Load the rank layer", load("apr1_rank"))),
        step("Try Root + 5th on the harmony dial's inner ring: with only two notes to choose from, the courses' counts carry the year.", "harmony"),
        step("The EDA under Tracks shows the selected track's layer: its spread of values and one line per course.", "eda"),
    ]},
    "okanagan": {"take": "take_okanagan_starter", "steps": [
        step("Press Play, or Space. Each day of the 2024 water year (October 2023 to September 2024) lasts a quarter of a second. The harp is the Okanagan River below the lake, at Penticton and near Oliver; the drone is the level of Okanagan Lake at Kelowna; the pizzicato is the air at Summerland, a week's mean.", "play"),
        step("Okanagan Lake is held by a dam at Penticton, so the river follows the dam as much as the weather. Listen in spring for the drone rising as the lake fills while the river stays steadier than a free river would.", "laydown"),
        step("The air layer is smoothed over a week. Set it to Fit 0-1 to hear the day-to-day weather instead, then Undo to go back.", "dock",
             ("Hear the air day by day", steps_of("warmth", [{"op": "fit"}]))),
        step("Switch on the share of the usual day: a second pizzicato line climbs when the river runs above its median for that day over 2011 to 2024.", "layers",
             ("Load the share of the usual day", load("vs_usual"))),
        step("Solo the lake level (S on its track) to hear the reservoir alone, then turn the solo off again.", "laydown"),
        step("The Map tab places the gauges and the climate station; the river gauges light as the river sounds there.", "map"),
    ]},
    "superior": {"take": "take_superior_starter", "steps": [
        step("Press Play, or Space. Each day from November 2025 to mid-June 2026 lasts 0.3 seconds. Each of eight regions plucks once it holds some ice, higher with more ice; the low drone swells with the whole lake's cover.", "play"),
        step("The western arm and the sheltered bays freeze first; the open centre comes last or not at all. Pan spreads the regions from west to east.", "laydown"),
        step("Switch on the cover against the usual day: a second drone, a fifth above, swells where the lake's cover runs ahead of its median day over the winters 2008/09 to 2024/25.", "layers",
             ("Load the cover against the usual", load("ahead"))),
        step("Switch on the air over the regions, a week's mean, on the harp: the cold spells that set the ice come before it.", "layers",
             ("Load the air over the regions", load("cold"))),
        step("Select Ice by region and try Top quarter: only the heaviest ice days sound, so the peak of the season stands out.", "dock",
             ("Hear only the top quarter", steps_of("region_ice", [{"op": "slice", "above": 0.75}, {"op": "fit"}]))),
        step("The Map tab places the regions; each lights as it sounds, and its size follows its ice.", "map"),
    ]},
    "midway": {"take": "take_midway_cut", "steps": [
        step("Press Play, or Space. Each month from April 2018 to October 2026 lasts half a second. A drone bed on A and a drum pattern run throughout. The well at Midway is played twice: the tuba follows each month's rank among all the months, the wine glasses its depth, and each holds while its pitch stays the same. A deeper water table plays higher.", "play"),
        step("The other voices sound only when the data turn. The cajon strikes when the river's monthly flow falls below its median; the congas when the month's highest temperature rises to its median; the triangle at a low in the month's lowest temperature; the bowed bass at a peak in snow on the ground; the violins when snow on the ground changes as much as in its largest tenth of changes.", "laydown"),
        step("The weather file ends on 10 June 2023, so the weather voices stop there. The last three years are the river, the well, the drums and the drone alone: a silence for want of measurements, not a dry sky. The well's record ends on 7 August 2026, so the tuba and the wine glasses stop for the last two months. The river's months from February 2026 on are mostly provisional and may still be revised.", "laydown"),
        step("The Map tab places the river gauge near Ferry, Washington, the Midway climate station and the well, all within about 3.5 km of each other across the border.", "map"),
    ]},
    "godbout": {"take": "take_godbout_starter", "steps": [
        step("Press Play, or Space. Each bar is six hours of a 15-day weather forecast made on 16 October 2026. Nothing here was measured: you hear what the model expected.", "play"),
        step("The sun is the pulse. Sunshine sets how hard the first drum kit hits and how many of its plain hits sound, so it swells by day and thins at night.", "laydown"),
        step("Rain or snow brings in the second kit, with ride and crash. Rain adds log drums and snow adds the glockenspiel: more of it, more hits in the bar.", "laydown"),
        step("The congas count the wind. Select them and open Sound: the number of hits follows the layer, spread as evenly as they go over 16 slots.", "sound"),
        step("The baritone saxophone falls and grows as the pressure drops. Its Rhythm is Spread; try Events, Falls past, to hear it only where the pressure crosses below its own median.", "sound",
             ("Hear the sax as the pressure falls past its median", [{"op": "replace", "path": "/tracks/@sax/sampler", "value": {"by": {"kind": "event", "on": {"falls": 0.5}}, "between": "hold"}}])),
        step("Switch on the wind at 700 hPa, about 3 km up: a pizzicato line whose hits follow it.", "layers", ("Load the wind aloft", load("wind_up"))),
        step("The catalogue lists the forecast's other variables under its source: open the list and add one as a layer.", "layers"),
    ]},
}

# Pace (it lives under Transform and was missing from the tutorial): a drawn pace on the
# pack's own step labels, slow, then fast, then the calendar's pace again. A pack whose steps are
# timestamps gets the words without a Try it.
def pace(points, when):
    return step(f"Pace, at the foot of Transform (press 1), bends the calendar: 2 makes each step twice as long, 0.5 half as long. The line in that card and the words beside it show where the take leaves the calendar. Try it draws a pace that {when}; Undo takes it back.", "pace",
                ("Draw a pace", [{"op": "add", "path": "/clock/pace", "value": {"drawn": {"points": points}}}]) if points else None)


PACE = {
    "granby": pace([["2023-10-01", 2], ["2024-01-15", 0.5], ["2024-04-01", 1]], "lingers in October, hurries through midwinter and is back on the calendar by April"),
    "okanagan": pace([["2023-10-01", 2], ["2024-01-15", 0.5], ["2024-04-01", 1]], "lingers in October, hurries through midwinter and is back on the calendar by April"),
    "snow": pace([["1949", 1], ["1990", 1], ["2025", 0.5]], "keeps the calendar to 1990, then quickens toward the recent winters"),
    "superior": pace([["2025-12-01", 2], ["2026-02-01", 0.75], ["2026-04-15", 1.5]], "slows the freeze-up, moves on through deep winter and slows again for the break-up"),
    "midway": pace([["2018-04", 1], ["2023-06", 1], ["2024-06", 1.5]], "keeps the calendar while the weather plays, then slows the last years, where only the river, the well and the drums are left"),
    "godbout": step("Pace, at the foot of Transform (press 1), bends the calendar: 2 makes each six-hour bar twice as long, 0.5 half as long. Bind it to a layer, or draw it point by point; the line in that card shows where the take leaves the clock.", "pace"),
}

# the new controls, the same four steps for every pack, after the pack's own.
R2 = [
    step("Strike, Carry and Swell in Sound (press 2) set how each note starts. Carry holds a note while its pitch stays the same, so a steady stretch becomes one long tone; Swell lets each note rise.", "articulation"),
    step("The chord lane under the ruler holds the chords. In Harmony (press 3), the Chord progression card offers starters such as I IV V I, and Loop chords by a field gives each range of a field its own loop of chords, so the data chooses the harmony. Every pitched track follows the chords; a drone follows when its Sound card Moves with is set to the chord or the bass.", "chords"),
    step("Regions let a track play only part of the take. Set the loop, then press Region from loop in Sound; select the region to give it its own key, instrument or level. S splits a track at the playhead.", "sound"),
    step("The EDA (press 4) charts the selected track's field. Played shows the values the track plays; Measured shows the data before the layer's steps, in its own units; Table lists both. Style sets how the charts draw without touching the take.", "eda"),
    step("Trace, beside Played and Measured, answers what you are hearing: it follows the step at the playhead from the measured value, through the layer's steps, the pitch and loudness mappings and the chord, to the note the score plays. Pause on a moment, then move a step at a time with Left and Right.", "eda"),
]
# the drum lane and the Drones pane, after R2's steps. The Try adds a drum track
# with the default pattern, so Undo takes it back.
DRUMS = {"id": "drums_guide", "name": "Drums", "kind": "kit", "emitter": {"type": "drums", "rows": [
    {"id": "kick", "drum": "kick", "steps": "x...x...x...x..."},
    {"id": "snare", "drum": "snare", "steps": "....X.......X..."},
    {"id": "hat", "drum": "hat", "steps": "x.x.x.x.x.x.x.x."}]},
    "strip": {"level": 1, "mute": False, "solo": False}}
R5 = [
    step("The Drums pane (press 5) holds a drum lane: a grid of cells that repeats under the take. Arrows move between cells, Enter or Space turns a hit on or off, and A marks it as an accent.", "drums",
         ("Add a drum track", [{"op": "add", "path": "/tracks/-", "value": DRUMS}])),
    step("Select the drum track and open its Sound. Hit chance can follow a layer, so the data thins the plain hits or fills them in; accents always sound. Shuffle draws again. (No drum track? Go back one step and press Add a drum track.)", "sound"),
    step("The Drones pane (press 6) holds the drone bed and every drone. Breathing makes the drones swell and ease back every few steps, on the take's own clock.", "drones"),
]
# The Rings view (0.5), last: the whole take at a glance.
R6 = [
    step("The Map tab's Rings view draws the take as a year on a clock face: a ring for each layer, October at the top, and a hand that follows the playhead. The table beside it gives each ring's played and measured value at the hand.", "map"),
]
for k, t in T.items():
    t["steps"] = t["steps"] + ([PACE[k]] if k in PACE else []) + R2 + R5 + R6

cat = json.loads(CAT.read_text(encoding="utf-8"))
for e in cat["entries"]:
    if e["id"] in T:
        e["tutorial"] = T[e["id"]]
CAT.write_text(json.dumps(cat, indent=1, ensure_ascii=False) + "\n", encoding="utf-8")
print({k: len(v["steps"]) for k, v in T.items()})
