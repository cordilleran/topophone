# Getting started

## Open it

Open the demo page, or serve the page yourself ([BUILDING](../dev/BUILDING.md)) and open `studio.html`. A desktop browser works best. Firefox is the tested one.

## Hear a pack

1. Pick a pack from the list at the top. Each pack is open data from a real place, with its credits.
2. Press **Space** to play and pause. Press **L** to loop.
3. Press **G** for the Guide: the pack's tutorial, one step at a time. A "Try it" step makes one edit. **Undo** takes it back.

## What you see

- **Catalogue and layers:** the catalogue lists the pack's fields, and a layer is a field from the data, through its transform steps. Unload a layer and its tracks go quiet.
- **Tracks** (the lanes): each turns one layer into sound, as notes, a drone, a texture or drum hits.
- **The dock** (right): **Transform**, **Sound** and **Harmony** for the selected track.
- **The bottom pane:** **EDA** (charts of the selected field), **Drums** (the step grid) and **Drones** (the held tones).

## Keys

| Key | What it does |
|---|---|
| Space or P | play and pause |
| L | loop |
| Left, Right | one bar back or on (Shift: ten bars) |
| 1, 2, 3 | the dock: Transform, Sound, Harmony |
| 4, 5, 6 | the bottom pane: EDA, Drums, Drones |
| G | the Guide |
| H | values hidden, on and off |
| E | Explain: what you hear at this step, in words |
| B | Before: hear the take as it was loaded |
| S | split the selected track at the playhead |
| Alt+Up, Alt+Down | move the selected track (or map layer) |
| D | expand the dock |

## Values hidden

Press **H** to work by ear. The page then shows no value: no lines, no numbers and no list of the data's fields. (An agent connected over MCP is not bound by this setting.) The music keeps playing, and the words say only what is structure (labels, counts, how many sites report). Use it to test whether you hear what the data does before you read it.

## Save your work

- **Save take (JSON)** saves the take: its layers, tracks and harmony. **Open a take** loads it again, on the same pack.

## Music for map makers (a start)

A few words the studio uses, for readers who know maps better than music:

- **Pitch** is how high a note is. A higher value can play a higher note, much as a darker colour can mean more on a map.
- **A scale** is the set of notes a piece uses, like a classed colour ramp: the data snaps to its steps. The **mode** (major, minor, Dorian and others) is which ramp.
- **A drone** is a held note under the rest, like a base layer.
- **A chord** is notes heard together. The **root** is the note a chord is named for.
- **Velocity** is how hard a note is struck: its loudness.

This page grows as the project does.
