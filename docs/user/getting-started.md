# Getting started

Open the [demo deck](https://cordilleran.github.io/topophone/) and click through to the studio, or unzip a release and follow its `START.md` (it needs Python 3 to serve the files; nothing to build). To build from source, see [BUILDING](../dev/BUILDING.md). A desktop browser works best; Firefox is the tested one.

1. Pick a pack from the list at the top. Each pack is open data with its credits.
2. Press **Space** to play and pause. Press **L** to loop.
3. Press **G** for the Guide, a walk-through tutorial. A "Try it" step makes one edit. **Undo** takes it back.

## Five minutes, first time

If you know sonification but not this tool, this is the shortest path to "I see how this works". It is parameter-mapping sonification: each data value sets a note's pitch and loudness.

1. The studio opens on **Granby River at Grand Forks**. Press **Space**. Each day of one year, October 2023 to September 2024, lasts a quarter of a second. (Rivers are counted in water years, October to September, so the winter low comes first and the spring snowmelt flood sits in the middle.) Two river gauges each play one organ note a day: higher and louder when more water passes. The flood is the climb from April to June.
2. Click a lane around **May** to move the playhead there, and press **Space** to pause. Press **4** for the data pane under the lanes, then **Trace**. Read down its table: the flow as measured, the same value after the layer's steps (a log scale squeezed to 0 to 1), its place in the pitch and loudness mappings, the scale degree, the chord, and the note the score plays. **Left** and **Right** move one day (**Shift**: ten days); the table follows.
3. Press **1** for **Transform** on the right and pick **Rank** instead of **Log**. The Trace numbers change at once. Press **Space** to hear it: each day is now placed among the year's days, so the quiet winter spreads out and the flood flattens. **Undo** puts Log back.
4. Open the **Map** tab and choose **Rings**: the same year as a clock face, October at the top, with a hand at the playhead.

## Words this page uses

| Word | Meaning | In sonification terms |
|---|---|---|
| Pack | Open data from one place, with its credits and one or more starter takes. | a dataset |
| Take | One way of turning the pack into sound, kept as a JSON file. Every edit is an edit to the take, and Undo reverses it. | a mapping design, saved |
| Step | The take's unit of time: a day, week, month or year of data, played for a fraction of a second. **Measures** group steps for chords and loops. | the time scale |
| Field | One variable of the data at each step, such as a river's flow. A field of several sites has one series for each site. | a data column |
| Layer | A field through **transform steps** (Fit, Log, Rank, Smooth and others), ready to be played. **Measured** is the field before the steps; **played** is after. | a normalised or transformed series |
| Track | Turns a layer into sound: notes, a held drone, a noise texture or drum hits. The **Tracks** area holds the tracks' lanes (it was called the lay-down before 0.5). | an auditory stream |
| Channel | What a layer drives on a track: **Pitch** (a scale degree), **Loudness** or **Brightness**. Its mapping has a **domain** (the values that span it), may be **flipped** (higher value, lower note) or **curved**, and may be snapped to a few **levels**. | a parameter mapping |
| Instrument | The card on a track's Sound that picks how it sounds (organ, harp, a synth). | timbre |
| Voice | In the data, a field of several sites plays one voice for each site. | one stream per site |
| EDA | The data pane under the lanes (exploratory data analysis): charts of the selected track's field, **Table**, and **Trace**. | |
| Trace | One step followed from the measured value to the note heard. | the mapping, shown step by step |
| Before | **B** plays the take as it was loaded, to compare with your edits. | A/B |
| Made | A part that is not read from the data: a line you drew, a scene (tracks muted over a span), an opening or ending, or a field derived by a rule. **Data only** (O) plays the take without them. | arrangement, kept apart from the data |
| Roll | One HTML file that plays the take on its own, offline. | a standalone player |

## What you see

The tabs at the top: **Studio** (the lanes and the dock, below), **Map** (the sites, or the take as rings), **Sources** (weave another source into the take), **Composer** (the page you publish, and saving) and **Inspector** (every field of the open take in tables, searchable and edited in place).

- **Catalogue and layers:** the catalogue lists the pack's fields, and a layer is a field from the data, through its transform steps. Unload a layer and its tracks go quiet.
- **Tracks** (the lanes): each turns one layer into sound, as notes, a drone, a texture or drum hits.
- **The dock** (right): **Transform**, **Sound** and **Harmony** for the selected track.
- **Loop cards and scenes** (under the lanes): set the loop's span, then **Save as card** keeps it to loop again, and **Save mutes as scene** keeps the tracks muted now over that span. Inside a scene's span its mutes replace the tracks' own; the band above the lanes shows where each scene sits. The WAV and the roll play the scenes.
- **The bottom pane:** **EDA** (charts of the selected field), **Drums** (the step grid) and **Drones** (the held tones).
- **The dock's cards** fold to a coloured bar: click a bar to open or fold its card; **Open all** opens every card. **D** spreads the dock across the page as a console; **D** or **Escape** returns.
- **At the foot:** **Log** lists every message and refusal from this session, **Edits** (**T**) lists every edit to the open take in words (newest first, with the ops behind each one), and **Keys** (**?**) lists the keyboard shortcuts.

## Played and measured values

A layer's steps (Fit, Log, Rank, Smooth and the rest) change the numbers a track plays, often to a 0 to 1 scale. The page keeps the measured values in reach:

- The EDA heading names the field a layer is of and its steps, for example "of river.value through Fit (log)".
- Under the played values' line (lowest, median, highest), a second line gives the measured field's, in its own units.
- The chart's readout (hover, or focus the chart and press Left and Right) gives the measured value at each step beside the played one.
- **Played | Measured** above the charts redraws them from the measured field. It is a way of looking, kept in this browser; it changes nothing in the take.
- **Table** lists both, a played and a measured column for each voice. Under each column head it counts the values and gaps and gives the range and median; press a head to sort low to high, again for high to low, and a third time for step order (gaps stay last, and the take does not change).
- The readout over the lanes gives both: "0.15 · 1.62 m3/s". With more than one voice the measured value is their median.

## Noise, figures, and how often a track plays

All three are on the selected track's Sound section (2).

- **Plays as: Noise**, on the Instrument card, turns a track that plays a field into a band of noise. Its loudness follows the field; its brightness and its place from left to right can each be fixed or follow another field. A step with a gap is silent.
- **Figure**, beside the Rhythm card, lays a repeating shape over the pitch the data gives: an **arpeggio** through the chord, an **ostinato** you draw on a grid, or the whole chord at each hit, **strummed** or **struck**. The Rhythm card says when each hit lands. **Notes sounding** can follow a layer, so a dry month plays fewer of them. Salt Spring's arpeggio, ostinato and strummed takes each use one.
- **How often**, on the Rhythm card of a take with measures, picks which steps a track reads: once a measure, every step, or the measure's divisions between. The card says how many of the track's values are heard. A note keeps its length.

## Harmony and the chord loop

Harmony (3) sets the key and mode on the dial, and the chords: a progression drawn on the chord lane, chords by a field (**changes**, a mode for each range of a field), or a **chord loop**.

- **Loop chords by a field** lets the data choose which chords play: **Auto** splits a few whole-number codes into a loop each or splits other fields at the median, **3 / 4 / 5 shares** splits at the terciles, quartiles or quintiles so each loop plays about as often as the others, and **By usual** splits a share-of-usual or rank field into below usual, about usual and above usual (refused with a reason on other fields). A split that would leave a loop empty is refused with a reason, and any loop that never plays is named in words. Fields that change slowly are offered first (their names end in `_bar`), so the chords do not change every step.
- **Several sites together:** a field with several sites is marked `(N sites)`. Picking one adds a step-level reduction (median across sites, with a switch to mean) and points the loop at it in one edit, so **Undo** removes both.
- **Who chose:** Harmony and the chord lane say which choices are the data's and which are yours (for example, the data picks which loop plays while the loops' chords are yours, or every chord is yours).
- Type each loop's chords as roman numerals against the key (`i VI iv v`; on a scale that is not seven tones, numerals of its degrees, `I IV II V`). The chord names are echoed beside them. Changing the split keeps your existing loops' chords where the count allows.
- **A chord lasts** 1, 2, 4 or 8 measures. Chords change on that grid, counted from the take's first step. When the field moves to a new range, that range's loop starts again from its first chord; a gap in the field holds the chord.
- **Diminished chords:** **As written** plays every degree as typed. **Guarded** plays a diminished chord as the chord a third below, so no diminished chord sounds; the echo shows each swap ("Bdim → G"). The guard works on seven-tone scales only.
- Making a loop over a progression is one edit: **Undo** brings the progression back.
- The chord lane shows the chords the loop plays; a loop of many short chords shows one block for each run of a loop. A drone moves with the loop's chord or its bass when its Sound card **Moves with** says so.

## Rings

In the **Map** tab, **Map | Rings** switches the figure. Rings shows the take as a water year: one ring for each loaded layer (from the middle out), then any field a track reads without a layer, then the chord loop's field. October is at the top and the year runs clockwise; the hand follows the playhead, and the year it has passed lights up. A take of many years shows the year under the hand. A ring's height is its value against its own lowest and highest over the take; a dashed ring reads a made field. Beside it are the step, the water year, the chord playing, and a table of each ring's played and measured value. Focus the chart, then Left and Right move a step, Shift a measure, Home and End to the ends. Under 600 pixels wide at most 8 rings are drawn; the rest are listed in the table.

## Keys

| Key | Function |
|---|---|
| Space or P | play and pause |
| L | loop |
| Left, Right | one step back or on (Shift: ten steps); click a lane to jump there |
| 1, 2, 3 | the dock: Transform, Sound, Harmony |
| 4, 5, 6 | the bottom pane: EDA, Drums, Drones |
| G | the Guide |
| O | Data only: the take without its made parts (drawn lines, scenes, an opening and ending), on and off |
| E | Explain: notes across the page (data credits, each layer's chain) and a sentence about the data at this step |
| B | Before: hear the take as it was loaded |
| S | split the selected track at the playhead |
| F | fit the tracks: slim lanes, more on one screen |
| Ctrl+Z, Ctrl+Shift+Z | undo, redo |
| Alt+Up, Alt+Down | move the selected track (or map layer) |
| D | the console: the dock across the page (D or Escape returns) |
| T | the Edits panel: every edit to this take, save and replay |
| ? | the keys, listed in the page (also the Keys button at the foot) |
| Escape | close the key list, the log, the edits panel, a popover or the console |

## Your own data

- **Open your data** opens source files (`sg-source-json`) from this machine as a private pack on a blank take: up to 16 files, each up to 80 MB and 5 million values, and 20 million values in all. Nothing is sent anywhere.
- Both are also at the end of the pack menu, as **Open your data…** and **Import a table…**, so a phone can open data too.
- **Save pack…** (in the Pack menu, beside Open your data…) writes one file, `.sgpack.json`, with the sources, the takes (a draft you opened among them), the import answers and the tables they answered. That file is the real copy. The browser keeps a copy as well, so a reload keeps the pack (it is listed as "in this browser"), but a browser can clear its storage. Open a pack file with **Open your data**. **Delete from this browser** removes the pack and its drafts from this browser; a saved file is not touched.
- A take saved on your own data names its sources by their values and what they mean. Opened on other data (other units, years, places or flags), it is refused with a reason.
- **Import a table** reads a CSV or TSV file with one row for each time (and, if you have several sites, a place column). Places and coordinates are optional: any time series will do.
  1. The table is shown first, as read. Each column's header holds its role: time, place, a value, categories, codes, the time zone, or left out.
  2. Answer only what the file cannot settle, on the right: which column is the time and its date order, at least one value column, whether a comma is a decimal mark, and how rows that share a time combine. Units and what a larger number means can stay "not said".
  3. Text in a value column (such as "Ice") becomes a gap, a rest, and is counted. You can name a text as a value instead (a trace of rain as 0), or mark a repeated number such as -9999 as no value.
  4. **Hear** plays a value column for 8 seconds. **Accept** opens the table as a source in the studio.
  5. **Save pack…** in the Pack menu keeps everything in one file. Later, in **Sources**, the source's **About and recode** card can change its units or what a larger number means without importing again.

## Save your work

- **Save take (JSON)** saves the take: its layers, tracks and harmony. **Open a take** loads it again, on the same pack.
- **Save roll (HTML)** saves one web page that plays the take on its own, with nothing to install or fetch. It shows the values and the words.
- **Save sound (WAV)** saves what you hear as a WAV file, as loud as the page at full volume. The credits are written in the file. Press it again to stop.
- **Save edit log** and **Open edit log** (in the **Edits** panel, **T**) save and inspect the open take's edit history as a JSON file (`sg-edit-log/1`). Opening a log checks it and counts its edits without running anything; **Replay** runs every entry in order or none at all, against the take it started from. A log saved from a reopened draft starts from that draft, not from the shipped take.

The **Take** menu ends with two actions. **New blank take…** starts a take with no tracks over every source of the pack, at the steps of the take you had open: add fields from the field list, or variables from **Sources** (+ layer). **Rename this take…** sets the name the pack saves it under.

To rename a track, click its name twice, or type in the name box at the top of its Sound. When you change a track's instrument, its name changes with it where it names the old one ("Warm sea (wine glasses)" becomes "Warm sea (flute)"); a name you wrote without an instrument stays.

**Undo** (Ctrl+Z) says which edit it undid; **Redo** (Ctrl+Shift+Z) plays it again, until you make a new edit. **Fit tracks** (F) slims the lanes and puts the side panels away, so more tracks show at once; the selected track keeps its full lane and a lit edge. Under each selected track's name one line says what drives it ("pitch: flow; loudness: flow"); **Explain** (E) shows that line for every track, and its words for the step sit under the ruler.

The page also keeps a draft of each take you edit, the last eight of each pack, and opens on the newest. Drafts stay in this browser. The **Take** menu lists them beside the pack's own takes. **Delete drafts** is in the Composer. To keep a take, save it.

## On a phone

A narrow or short touch screen gets its own layout, with four panels: Data, Tracks, Sound and **Sources**. Sources holds the pack menu (open, save or import a pack, or your own data), the take file, the source files and the Inspector. **Listen** makes the take into a sound file and plays it, so it keeps going with the screen off. The Map page and the roll are left out.
