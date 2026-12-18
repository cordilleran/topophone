# Getting started

Build the page and serve it ([BUILDING](../dev/BUILDING.md)) and open `studio.html`. A desktop browser works best. Firefox is the tested one.

1. Pick a pack from the list at the top. Each pack is open data with its credits.
2. Press **Space** to play and pause. Press **L** to loop.
3. Press **G** for the Guide, a walk-through tutorial. A "Try it" step makes one edit. **Undo** takes it back.

## What you see

- **Catalogue and layers:** the catalogue lists the pack's fields, and a layer is a field from the data, through its transform steps. Unload a layer and its tracks go quiet.
- **Tracks** (the lanes): each turns one layer into sound, as notes, a drone, a texture or drum hits.
- **The dock** (right): **Transform**, **Sound** and **Harmony** for the selected track.
- **Loop cards and scenes** (under the lanes): set the loop's span, then **Save as card** keeps it to loop again, and **Save mutes as scene** keeps the tracks muted now over that span. Inside a scene's span its mutes replace the tracks' own; the band above the lanes shows where each scene sits. The WAV and the roll play the scenes.
- **The bottom pane:** **EDA** (charts of the selected field), **Drums** (the step grid) and **Drones** (the held tones).

## Keys

| Key | Function |
|---|---|
| Space or P | play and pause |
| L | loop |
| Left, Right | one bar back or on (Shift: ten bars) |
| 1, 2, 3 | the dock: Transform, Sound, Harmony |
| 4, 5, 6 | the bottom pane: EDA, Drums, Drones |
| G | the Guide |
| H | values hidden, on and off |
| E | Explain: what you hear at this step |
| B | Before: hear the take as it was loaded |
| S | split the selected track at the playhead |
| Alt+Up, Alt+Down | move the selected track (or map layer) |
| D | expand the dock |
| ? | the keys, listed in the page (also the Keys button at the foot) |
| Escape | close the key list or the log |

## Values hidden

Press **H** to work by ear. The page then shows no value: no lines, no numbers and no list of the data's fields. The music keeps playing, and the words say only what is structure (labels, counts, how many sites report), to test understanding of the data before you read it.

An agent joined to the page is off until you show the values again. It can only stop the sound.

## Your own data

- **Open your data** opens source files (`sg-source-json`) from this machine as a private pack on a blank take. Nothing is sent anywhere.
- Both are also at the end of the pack menu, as **Open your data…** and **Import a table…**, so a phone can open data too.
- **Save pack…** (in the Pack menu, beside Open your data…) writes one file, `.sgpack.json`, with the sources, the takes (a draft you opened among them), the import answers and the tables they answered. That file is the real copy. The browser keeps a copy as well, so a reload keeps the pack (it is listed as "in this browser"), but a browser can clear its storage. Open a pack file with **Open your data**. **Delete from this browser** removes the pack and its drafts from this browser; a saved file is not touched.
- A take saved on your own data names its sources by their values and what they mean. Opened on other data (other units, years, places or flags), it is refused with a reason.
- **Import a table** reads CSV or TSV tables, one row per time, with an optional place column. Each table is shown first as read: a grid of its first rows, each column's header holding its role (time, place, a value, categories, codes, the time zone, or left out), what the reader took it for, and its counts. The answers each role needs are on the right: a value's name, units, what it is, and what a larger number means. Accept needs only what a conversion cannot go without: the time column and its date order, one value or category column, whether a comma is a decimal mark when the file cannot tell, and how rows that share a time combine. Units, the statistic and what a larger number means start as "not said", and the studio then says "not said which way is up" beside the field. The texts in a value column are gaps unless you name one a flag (such as a trace that counts as 0), and the source counts them ("Ice: 428 cells, kept as gaps"); you can also say whether a far-off repeated number such as -9999 means no value. **Hear** plays each value column for 8 seconds, higher for a larger number. **Accept** lists anything still unanswered and moves to it; when all is answered, each table opens as its own source. **Save source file** under Steps saves what the import made: that file is the real copy. A saved pack keeps each table as read, so later, in Sources, the source's **About and recode** card can change its units, what a larger number means or its statistic without importing again: the values stay as they are, the source keeps its id, and takes saved on it before are stamped again when you save the pack.

## Save your work

- **Save take (JSON)** saves the take: its layers, tracks and harmony. **Open a take** loads it again, on the same pack.
- **Save roll (HTML)** saves one web page that plays the take on its own, with nothing to install or fetch. It shows the values and the words, so it is not made while values are hidden.
- **Save sound (WAV)** saves what you hear as a WAV file, as loud as the page at full volume. The credits are written in the file. Press it again to stop.

The page also keeps a draft of each take you edit, the last eight of each pack, and opens on the newest. Drafts stay in this browser. The **Take** menu lists them beside the pack's own takes. **Delete drafts** is in the Composer. To keep a take, save it.

## On a phone

A narrow or short touch screen gets its own layout, with four panels. **Listen** makes the take into a sound file and plays it, so it keeps going with the screen off. The Map page and the roll are left out.
