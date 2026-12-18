# Roadmap

This is intent only. One person builds Topophone in spare time, and the order changes as the work teaches him. Each release takes the next version number when it ships.

## Now: 0.4.5 (preview), arrangement, voices and the whole mix

- **Arrangement (0.4):** faders that read data (day length, season) or are drawn, over the length of a take; a pace that can leave the calendar, with the departure shown and said; an opening and an ending, marked as made; loops saved as cards, with a queued next loop; a bass apart from the chord; Data only, the take without its made parts; voices under the roll's chart; takes of up to 8,192 steps.
- **Weave any source into any take (0.4.1):** the Sources tab reads a source at the open take's own steps, by day, by month, week or year with a statistic you pick, or by water year for a take that steps by spring year.
- **More voices (0.4.2):** six synth voices after standard ones in Sonic Pi, Tone.js and Strudel (supersaw, acid bass, chip lead, FM bass, choir, kalimba), and a louder kick in both kits.
- **Techno and rock voices (0.4.3):** five drawn voices (hoover, chord stab, Reese bass, overdrive guitar, rock organ) and sampled hollowbody and acoustic guitars (Karoryfer's Black And Green Guitars and Shinyguitar, CC0).
- **The whole mix (0.4.5):** a filter and a space (reverb amount and tail) over the whole mix, drawn or following a field or how busy the take is; scenes, spans of the timeline that mute tracks; chords that move the short way; a statistic over a window of days for takes that step by year; an import that shows the table first, and a pack that keeps its tables so a source's meaning can be recoded later.
- **Your own data (0.3):** source files and CSV or TSV tables open as a private pack, with an import that asks only what the file cannot settle.
- `sgu`, the data utility: it checks and reduces sources, reads tables as the studio does, turns many series into a few voices (principal components or groups), writes packs, and computes the sun's altitude and day length and a river's phase from its flow. A skill for coding agents.
- The demo deck on GitHub Pages: five songs, a roll for each, and the studio.

## Next

- **0.5, a console and an inspector.** Every edit as a line you can copy, change and run again; the take as a tree and its data as a table you can sort. Then an agent that proposes lines for you to accept.
- **Recoding values (0.4.5's cut, R3b):** a kept table's texts, combine and counts read again.
- **Categories you can hear.** A column of labels (a quality code, frozen or not) changing how a track sounds.
- **More starter packs,** each with a tutorial, and wide tables (a column per station) in the import.

## Later

- **Voice engines.** A fuller sample set, voices chosen by family, your own samples, and the offline render matched to the page.
- **Presentation and export.** Presentation modes, a folder export, and a roll you can open again as a take.
- **Listening sessions** with low-vision listeners and musicians, and the changes they ask for. Then a 1.0 with a frozen take format.

## Not planned

- Accounts or a server. The studio runs in your browser, on your files.
- Fetching live data in the page. The page loads only its own files, so a stream or a query belongs in a separate tool that saves a file for you to open.
