# Page cost: the profile

Measured on 3 December 2026 in headless Firefox 161 (geckodriver 0.37.1), at device pixel ratio 1 and 2, window 1440 × 1000, on a 24-thread Linux desktop. A phone or a Surface will be slower: these numbers rank the costs, they do not promise a time on another machine.

**The take.** The 48-year take: 6,144 steps of 0.125 s (768 s), 36 tracks, 30,995 notes, two sources. It is private data, opened through the page's own-data path by a profiling script kept outside the repository; neither the data nor the script is in the repo. The repo's check, `scripts/test_cost.py`, uses an invented take of the same kind (5,996 daily steps at five sites, two note layers, about 57,700 notes).

**How.** The studio's test hook `__studio.cost()` reports the time spent in each engine command, in reading their JSON, and in each section a render drew. An edit is a track's mute, run seven times; the first is dropped, the figure is the median of the other six. "To paint" runs from the edit to two animation frames later. The draw loop is counted by wrapping `requestAnimationFrame` for 2 s. The drag is 60 `input` events on a track fader, one a frame.

## Before and after

| Measure | Before, DPR 1 | Before, DPR 2 | After, DPR 1 | After, DPR 2 |
|---|---|---|---|---|
| An edit, to paint | 850 ms | 938 ms | **230 ms** | **232 ms** |
| of which engine calls | 657 ms | 710 ms | 146 ms | 152 ms |
| … `take.fields` (36 views, each a whole-table pass) | 442 ms | 419 ms | 0 | 0 |
| … `score.build` | 149 ms | 143 ms | 107 ms | 128 ms |
| … `take.op` | 42 ms | 50 ms | 52 ms | 36 ms |
| of which JSON read back | 18 ms | 22 ms | 7 ms | 7 ms |
| of which page script (outside engine calls) | 160 ms | 201 ms | 63 ms | 68 ms |
| of which layout and paint | 11 ms | 14 ms | 4 ms | 4 ms |
| The lanes' render (`renderTracks`, with its field reads) | 570 ms | 533 ms | 44 ms | 42 ms |
| The EDA pane | 17 ms | 16 ms | 10 ms | 10 ms |
| An edit while playing, to paint | 906 ms | 647 ms | 240 ms | 225 ms |
| Level measure after an edit | yes: 25.8 s of offline render | yes: 16.0 s | none | none |
| Level measure on Play (once) | 22.8 s | 23.3 s | 13.8 s | 14.1 s |
| Draw loop while stopped | 60 frames/s, 13 ms/s | 60 frames/s, 25 ms/s | 0 | 0 |
| Draw loop while playing | 60 frames/s, 27 ms/s | 60 frames/s, 26 ms/s | 60 frames/s, 14 ms/s | 60 frames/s, 20 ms/s |
| A fader drag's preview | 58.6 frames/s, no engine call | 58.6 frames/s | 58.6 frames/s, no engine call | 58.6 frames/s |
| Opening the take | 936 ms | 900 ms | 702 ms | 690 ms |

The level measure's own code did not change; the gap between 23 s and 14 s on Play is run-to-run variation and the before-run's other work, not a gain claimed here.

## What was found, and what was done

1. **Fields read again after every edit (442 ms).** Each lane draws its field's median line, and the views were thrown away on every rebuild; each `take.fields` call shapes the sources and computes the whole table again. Now the views are kept until what makes them changes: the shapers, clock, derive, layers or sources, the take or pack, or values hidden. A mute, level, voice or harmony edit reads none.
2. **The level measured after every edit (16 to 26 s of offline rendering).** This is what heated the laptop. The level is now measured on Play and on export only. A take made louder while it plays is levelled at the next Play; the WAV and the roll still measure the take as it is first.
3. **The draw loop ran while stopped (60 frames a second).** It now runs while the take plays, and after it stops until the meter has fallen to 0.0%, then sleeps; Play wakes it.
4. **Hidden panes drawn on every edit.** The bottom pane (EDA, Drums, Drones) is drawn only when shown, as the Map, Composer and Sources tabs already were. The dock's three sections are still all drawn: together they cost 1 to 2 ms here, and the page tests reach controls in hidden sections.
5. **One path a lane.** Notes already drew as one path a lane. Drones (a rectangle a step) and textures (a polygon a step) now draw as one path a lane each.
6. **Preset thumbnails that grow with the square of the steps.** Not on the 48-year take (it has no layers), but on the invented take the Transform section took 1.8 s an edit: Rank and the measure presets worked out each step against every other. The same values now come from a binary search and one pass a measure, and the thumbnails are kept while the layer's row is: 7 ms.
7. **Drags.** Every slider already previewed in words on `input` and committed one edit on `change` (release). The drag keeps the frame rate (58.6 frames a second, the headless frame clock) and makes no engine call; `test_cost.py` checks both.

## Targets and what limits them

| Target | Set | Now | Met |
|---|---|---|---|
| An edit on the 48-year take, to paint | under 300 ms | 230 ms (DPR 1), 232 ms (DPR 2) | yes |
| A drag preview | 30 frames a second or better | 58.6 frames a second | yes |
| No level measure after an edit | none | none | yes |
| Draw loop while stopped | no frames | none | yes |

What is left in an edit is mostly the engine: `score.build` (107 to 128 ms, of which the score's JSON is a part) and `take.op` (36 to 52 ms). Neither changes without a Rust change, which this change did not make. The lanes' render (about 43 ms) is the 30,995 notes written as path text. On a machine three times slower the edit would be near 700 ms; the next steps would be a binary score buffer in place of JSON, and a `take.op` that does not validate the whole take.

## Not checked

- Not listened to. Moving the level measure from the edit to Play changes when the gain settles, not what a measured take sounds like.
- A real phone and the Surface were not tried; nor Chromium for the timings.
- The Map tab while playing on a long take was not profiled.
