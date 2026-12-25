# Roadmap

This is intent only. One person builds Topophone in spare time, and the order changes as the work teaches him. Each release takes the next version number when it ships.

## Now: 0.5.1 (preview), the console

- **The console (0.5.1):** every edit to a take as a line you can save, open and replay (the Edits panel); the Inspector, every field of a take in reach; noise that any field can drive; the Figure card (arpeggios, ostinatos, strummed and struck chords); and the scripts that rebuild the Salt Spring pack.
- **The Water Year Rings (0.5):** the Rings chart (a year as a circle, one ring per site); Trace, which shows each note's path from the data value to the sound; chords the data chooses (a chord loop picked by a river's or lake's phase); an edit log under the page that the engine exports and `sg replay` plays back to the same bytes; and the Salt Spring pack, an island's climate and sea over fifty-four years. Songs: Water Year Rings, Granby and Okanagan, and The Island Year.
- **Arrangement (0.4):** faders that read data (day length, season) or are drawn, over the length of a take; a pace that can leave the calendar, with the departure shown and said; an opening and an ending, marked as made; loops saved as cards, with a queued next loop; a bass apart from the chord; Data only, the take without its made parts; voices under the roll's chart; takes of up to 8,192 steps.
- **Weave any source into any take (0.4.1):** the Sources tab reads a source at the open take's own steps, by day, by month, week or year with a statistic you pick, or by water year for a take that steps by spring year.
- **More voices (0.4.2):** six synth voices after standard ones in Sonic Pi, Tone.js and Strudel (supersaw, acid bass, chip lead, FM bass, choir, kalimba), and a louder kick in both kits.
- **Techno and rock voices (0.4.3):** five drawn voices (hoover, chord stab, Reese bass, overdrive guitar, rock organ) and sampled hollowbody and acoustic guitars (Karoryfer's Black And Green Guitars and Shinyguitar, CC0).
- **The whole mix (0.4.5):** a filter and a space (reverb amount and tail) over the whole mix, drawn or following a field or how busy the take is; scenes, spans of the timeline that mute tracks; chords that move the short way; a statistic over a window of days for takes that step by year; an import that shows the table first, and a pack that keeps its tables so a source's meaning can be recoded later.
- **Your own data (0.3):** source files and CSV or TSV tables open as a private pack, with an import that asks only what the file cannot settle.
- `sgu`, the data utility: it checks and reduces sources, reads tables as the studio does, turns many series into a few voices (principal components or groups), writes packs, and computes the sun's altitude and day length and a river's phase from its flow. A skill for coding agents.
- The demo deck on GitHub Pages: five songs, a roll for each, and the studio.

## Next

Each release from here carries one or two songs and the one capability they need.

- **0.6, many years in one take.** One step cap, and Spiral and Stripes charts. Songs: The Wheel and The thinning line.
- **0.7, cycles and events at a distance.** A cycle length for each track, swing, and events that sound farther away. Songs: Flow Regimes and Superior Ice.
- **0.8, records of unequal length on one clock.** A computed source (the sun's altitude by latitude and hour) and a said rule for gaps. Songs: Climate Pair and Meridian Chorus.
- **0.9, pitch in cents and events in space.** A change to the take format, the last before it freezes. Songs: Highland storm season and 2424/461.
- Along the way: recoding a kept table's values, categories you can hear (a quality code changing how a track sounds), more starter packs with tutorials, and wide tables in the import.

## Later

- **Voice engines.** A fuller sample set, voices chosen by family, your own samples, and the offline render matched to the page.
- **Presentation and export.** Presentation modes, a folder export, and a roll you can open again as a take.
- **1.0: listening sessions** with low-vision listeners and musicians, and the changes they ask for; every chart and the roll read by a screen reader; a frozen take format.

## After 1.0

- **Two studios, one engine.** The web studio stays light, for listening, sharing a take and opening a small pack on a phone. A desktop studio holds the full features: the engine runs natively behind the same page (Tauri), so packs are not held to the browser's memory, files are read where they are, netCDF and Zarr read without loading a library into the page, the MCP server runs in the app, and the offline render, once it plays every voice the page plays, makes the final audio. A take made in either opens in the other, within the web studio's limits.

## Not planned

- Accounts or a server. The studio runs in your browser or on your computer, on your files.
- Fetching live data in the page. The page loads only its own files, so a stream or a query belongs in a separate tool that saves a file for you to open.
