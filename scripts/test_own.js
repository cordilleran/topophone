// Your own data, run in the studio by scripts/test_own.py: opened files become a
// private pack with a blank take; ids, licences and drafts stay apart from the starter packs; a
// place may be unknown; nothing is sent. Every value here is invented. Calls done({checks, failures}).
const done = arguments[arguments.length - 1];
(async () => {
  const O = await import("./own.js"), S = window.__studio, W = await import("./pkg/sg_web.js"), { stage } = await import("./sources.js");
  await W.default({ module_or_path: "pkg/sg_web_bg.wasm" }); // this copy of the module, as the page does for its own
  const { WasmSession } = W;
  let checks = 0; const failures = [];
  const need = (ok, what) => { checks++; if (!ok) failures.push(what); };
  const throws = (f, re, what) => { try { f(); need(false, `${what}: not refused`); } catch (e) { need(re.test(e.message), `${what}: ${e.message}`); } };
  const iso = (d) => new Date(d * 864e5).toISOString().slice(0, 10);
  // A source file: n steps of `every` days from `start`, sites with or without places.
  const file = ({ id = "test_src", n = 100, every = 1, start = "2001-01-01", schema = "sg-source-json/2", sites = [{ id: "a", name: "Site A", lat: 49.1, lon: -118.2 }], attrs = {}, levelAttrs = {}, flag = false, units = "days" } = {}) => {
    const per = units === "hours" ? every * 24 : every;
    const vars = { time: { dims: ["time"], dtype: "f64", units: `${units} since ${start}`, attributes: { calendar: "standard" } },
      level: { dims: ["site", "time"], dtype: "f64", units: "m", attributes: { long_name: "invented level", statistic: "mean", ...attrs, ...levelAttrs } },
      rain: { dims: ["site", "time"], dtype: "f64", units: "mm", attributes: { long_name: "invented rain", statistic: "sum", ...attrs } } };
    const arrays = { time: Array.from({ length: n }, (_, i) => i * per), level: [], rain: [] };
    for (let s = 0; s < sites.length; s++) for (let i = 0; i < n; i++) { arrays.level.push(i % 13 === 5 ? null : 3 + Math.sin(i / 9) + s); arrays.rain.push((i * 7 + s) % 5); }
    if (flag) { vars.rain_flag = { dims: ["site", "time"], dtype: "f32", attributes: { flag_values: "1 2", flag_meanings: "trace estimated" } }; arrays.rain_flag = arrays.rain.map((_, i) => i % 11 === 0 ? 1 : 0); }
    return { name: `${id}.json`, text: JSON.stringify({ schema, descriptor: { id, kind: "sg-source-json", dims: { site: sites.length, time: n }, variables: vars, site_dim: "site", sites }, arrays }) };
  };
  const entry = (opts) => O.ownEntry([file(opts)]);
  // The engine's blank take over an entry's sources, as the studio asks for it.
  const blankOf = (e) => { const s = new WasmSession(); try { e.reads.forEach((r) => stage(s, r)); return JSON.parse(s.run("take.blank", JSON.stringify({ sources: e.reads.map((r) => ({ id: r.descriptor.id })) }))).take; } finally { s.free(); } };
  const by = (e) => blankOf(e).shapers[0].bucket.by;

  // The bucket: the shortest that fits 8192 steps and is no finer than the source's own spacing.
  need(by(entry({ n: 500 })) === "day", "500 days: by day");
  need(by(entry({ n: 9000 })) === "week", "9,000 days: by week (8,192 steps at most)");
  need(by(entry({ n: 360, every: 30.4 })) === "month", "a monthly table: by month, never a day grid of rests");
  need(by(entry({ n: 120, every: 365.25 })) === "year", "a yearly table: by year");
  need(by(entry({ n: 24 * 40, every: 1 / 24, units: "hours" })) === "day", "40 days of hours: by day");
  need(blankOf(entry({ n: 10, start: "1969-12-29" })).shapers[0].from === "1969-12-29", "a date before 1970 is read");
  const blank = blankOf(entry({ flag: true }));
  need(blank.tracks.length === 0 && !blank.layers, "the blank take has no tracks and no layers");
  need(JSON.stringify(blank.shapers[0].fields.map((f) => [f.id, f.stat])) === JSON.stringify([["level", "mean"], ["rain", "sum"]]), `fields from the file's own statistic, flags not fields: ${JSON.stringify(blank.shapers[0].fields)}`);
  need(blank.shapers[0].fields[1].min_count === 1, "a daily sum by day needs its one day");
  need(blankOf(entry({ n: 9000 })).shapers[0].fields[1].min_count === 7, "a daily sum by week needs all seven days");

  // Ids: own. and a hash of the file, so no opened source is ever a starter pack's.
  const g = entry({ id: "granby", attrs: { licence: "Invented Licence 1.0", credit: "Invented Survey", address: "https://example.org/invented" } });
  need(/^own\.[0-9a-f]{8}$/.test(g.id), `pack id ${g.id}`);
  need(/^own\.[0-9a-f]{8}\.granby$/.test(g.reads[0].descriptor.id), `source id ${g.reads[0].descriptor.id}`);
  need(entry({ id: "granby", n: 101 }).id !== g.id, "another file under the same name is another pack");
  throws(() => O.ownEntry([file(), file()]), /same file twice/, "one file twice");
  throws(() => entry({ schema: "sg-source-json/1", sites: [{ id: "a", name: "A" }] }), /needs lat and lon/, "/1 with an unknown place");
  need(entry({ sites: [{ id: "a", name: "A" }] }).reads[0].descriptor.sites[0].lat == null, "/2 with an unknown place opens");
  throws(() => O.ownEntry([{ name: "x.json", text: "{not json" }]), /not a JSON file/, "not JSON");
  throws(() => blankOf(entry({ n: 0 })), /no variable|empty|time/, "no steps");

  // A median of an even count is the mean of the two middle values, as the engine's (the page
  // took the upper one): the EDA row and stats, the histogram's rule and the preset thumbnails.
  {
    const St = await import("./studio_state.js"), U = await import("./studio_ui.js");
    need(U.midOf([1, 2, 4, 10]) === 3 && U.midOf([1, 2, 4]) === 2 && U.midOf([]) === null, `the median of an even count: ${U.midOf([1, 2, 4, 10])}`);
    need(St.medianRow({ labels: ["a"], rows: [1, 2, 4, 10].map((x) => ({ values: [x] })) })[0] === 3, "the median row of four voices");
    need(St.preview([{ op: "usual" }], [1, 2, 4, 10])[3] === 10 / 3, `a thumbnail's usual: ${St.preview([{ op: "usual" }], [1, 2, 4, 10])[3]}`);
  }
  // In the page: the opened file's own licence, its own drafts, its places, nothing sent. The
  // resource list holds 250 entries by default, and then stops recording: raised, and checked
  // again at the end, after the pack and import paths.
  performance.setResourceTimingBufferSize(100000);
  const sent = performance.getEntriesByType("resource").length;
  // Kept in this browser only when the person says so (asked once): here, no.
  localStorage.setItem("sg.studio.keep", "no");
  const drafts0 = S.draftKeys().filter((k) => !k.startsWith("sg.studio.draft.own.")).sort().join(" ");
  need(await S.openOwn([file({ id: "granby", attrs: { licence: "Invented Licence 1.0", credit: "Invented Survey", address: "https://example.org/invented" }, sites: [{ id: "a", name: "Placed", lat: 49.1, lon: -118.2 }, { id: "b", name: "Unplaced" }] })]), `opened: ${S.log()[0]}`);
  const st = S.state();
  need(/^own\./.test(st.entry) && st.take === "blank" && st.tracks.length === 0 && st.notes === 0, `blank take open: ${JSON.stringify(st)}`);
  need(!(await S.kept()).some((k) => k.id === st.entry) && /keep nothing in this browser/.test(S.keptWords()) && document.querySelector("#keephere"), `not kept when the person said no: ${S.keptWords()}`);
  localStorage.setItem("sg.studio.keep", "yes");
  const fl = S.fields();
  need(fl.some((f) => /level/.test(f)) && fl.some((f) => /rain/.test(f)), `every field ready: ${fl}`);
  const links = await S.links();
  need(links.sources.length === 1 && links.sources[0].parts.length === 1 && links.sources[0].parts[0].licence === "Invented Licence 1.0" && links.sources[0].parts[0].url === "https://example.org/invented",
    `the file's own licence, not a starter pack's: ${JSON.stringify(links.sources)}`);
  // An edit writes a draft under the opened pack only.
  const lf = fl.find((f) => /level$/.test(f));
  S.add(lf, "notes");
  await new Promise((r) => setTimeout(r, 900));
  need(S.state().tracks.length === 1, `a layer added: ${JSON.stringify(S.state().tracks)}`);
  need(S.draftKeys().some((k) => k.startsWith(`sg.studio.draft.${st.entry}.`)), `a draft under ${st.entry}: ${S.draftKeys()}`);
  need(S.draftKeys().filter((k) => !k.startsWith("sg.studio.draft.own.")).sort().join(" ") === drafts0, "the starter packs' drafts are untouched");
  S.tab("map");
  await new Promise((r) => setTimeout(r, 300));
  need(S.mapSites() === 1, `the unplaced site is not drawn: ${S.mapSites()} drawn`);
  need(/1 of 2 places not given/.test(document.querySelector("#panel-map")?.textContent || ""), "the map says one place is not given");
  S.tab("studio");
  // Steps: asked of the engine, applied to the take; a step finer than the data is refused in words.
  need(/100 steps · the data are about 1 day apart/.test(S.stepsText()), `steps in words: ${S.stepsText()}`);
  need(S.steps("week", "2001-01-01", "2001-04-10"), `by week: ${S.log()[0]}`);
  const w = S.plan().shapers[0];
  need(w.bucket.by === "week" && w.fields.find((f) => f.id === "rain").min_count === 7 && S.state().tracks.length === 1, `steps applied, the layer kept: ${JSON.stringify(w.bucket)} ${JSON.stringify(w.fields)}`);
  need(/15 steps/.test(S.stepsText()), `15 weeks: ${S.stepsText()}`);
  need(S.steps("day", "2001-01-01", "2001-02-01") && S.plan().shapers[0].to === "2001-02-01", "a shorter window by day");
  need(!S.steps("day", "2001-03-01", "2001-02-01") && /before from|Not changed/.test(S.log()[0]), `to before from refused: ${S.log()[0]}`);
  need(performance.getEntriesByType("resource").slice(sent).every((r) => new URL(r.name).origin === location.origin), "nothing left the page's origin");
  need(!performance.getEntriesByType("resource").slice(sent).some((r) => /granby|invented/i.test(r.name)), "the opened file was not fetched or sent");
  // A step the data do not allow is listed with the engine's reason, not greyed out in silence.
  need(await S.openOwn([file({ id: "weekly", n: 60, every: 7 })]), "a weekly file opens");
  const opts = [...document.querySelectorAll('#steps select[aria-label="Steps by"] option')];
  need(opts.length === 4 && opts.every((o) => !o.disabled) && opts[0].textContent === "day (not allowed)", `every step listed, day marked: ${opts.map((o) => o.textContent).join(", ")}`);
  need(/By day: the sources are about 7 days apart: by day would be mostly rests; week or longer/.test(S.stepsText()), `the reason in words: ${S.stepsText()}`);
  need(!S.steps("day", "2001-01-01", "2002-01-01") && /mostly rests/.test(S.log()[0]), `choosing day says why: ${S.log()[0]}`);
  // The Sources tab lists an opened file from its own contents.
  need(await S.openOwn([file({ id: "listed", n: 40, attrs: { licence: "Invented Licence 1.0", credit: "Invented Survey" } })]), "a file to list opens");
  S.sourcesTab(); await new Promise((ok) => setTimeout(ok, 300));
  const tabNow = S.sourcesTab();
  need(/1 opened file/.test(tabNow.file) && /listed\.json \(your file\)/.test(tabNow.tree[0] || ""), `listed first: ${tabNow.file} | ${tabNow.tree[0]}`);
  need(/Invented Licence 1\.0/.test(tabNow.card) && /Site A/.test(tabNow.stations) && /open in the take/.test(tabNow.weave), `its card, stations and words: ${tabNow.card.slice(0, 160)} | ${tabNow.weave}`);
  S.tab("studio");
  // The ruler and a major grid in the lanes: years for a four-year weekly take.
  need(await S.openOwn([file({ id: "years", n: 200, every: 7 })]), "a four-year weekly file opens");
  S.add(S.fields().find((f) => /level$/.test(f)), "notes");
  need(S.ruler().join() === "2001,2002,2003,2004" && S.ylines() === 3, `years on the ruler and three year lines: ${S.ruler().join()} · ${S.ylines()}`);
  // A pack of your own: one file, the real copy; the browser keeps one too.
  let keptId = null;
  {
    const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
    need(await S.openOwn([file({ id: "packed", n: 80, attrs: { licence: "Invented Licence 1.0" } })]), "a file to pack opens");
    const pf = S.fields(); S.add(pf.find((f) => /level$/.test(f)), "notes"); S.add(pf.find((f) => /rain$/.test(f)), "notes");
    await sleep(900);
    const id = S.state().entry, notes = JSON.stringify(S.score().notes);
    need(S.score().notes.length > 0, "the packed take sounds");
    need(/Kept in this browser as well/.test(S.keptWords()) && /real copy/.test(S.keptWords()), `the page says the file is the real copy: ${S.keptWords()}`);
    need((await S.kept()).some((k) => k.id === id), "kept in this browser");
    need(S.exportSources()?.[0]?.hash?.startsWith("m1:"), "a saved take of your data names its source by values and meaning");
    const doc = S.packDoc();
    need(doc.schema === "sg-pack/1" && doc.private === true && doc.sources.length === 1 && doc.takes.length >= 1 && doc.takes.every((t) => /^m1:[0-9a-f]{16}$/.test(t.take.sources?.[0]?.hash)), `the pack file: ${JSON.stringify({ ...doc, sources: doc.sources.length })}`.slice(0, 300));
    await S.deletePack();
    need(!S.draftKeys().some((k) => k.startsWith(`sg.studio.draft.${id}.`)) && !(await S.kept()).some((k) => k.id === id) && !S.entryOptions().some(([v]) => v === id), "deleting leaves nothing behind, drafts included");
    need(await S.openOwn([{ name: "invented.sgpack.json", text: JSON.stringify(doc) }]), "the pack file opens");
    need(S.state().entry === id && JSON.stringify(S.score().notes) === notes, `it reopens to the same score (${S.state().entry} ${S.score().notes.length} notes)`);
    const plans = () => [...document.querySelectorAll("#take option")].filter((o) => !o.value.startsWith("draft_") && !o.value.startsWith("do.")).length;
    need(plans() === doc.takes.length, `a reopened pack has its saved takes and no extra blank (${plans()} for ${doc.takes.length})`);
    keptId = id;
    // The same pack with its level in feet: the take is refused, in words; the pack open stays.
    const feet = JSON.parse(JSON.stringify(doc)); feet.sources[0].source.descriptor.variables.level.units = "ft";
    need(!(await S.openOwn([{ name: "feet.sgpack.json", text: JSON.stringify(feet) }])) && /saved on other data/.test(S.log()[0]) && S.state().entry === id, `other units are refused: ${S.log()[0]}`);
    // A pack whose source claims a starter pack's id never opens as that pack.
    const claim = JSON.parse(JSON.stringify(doc)); claim.sources[0].source.descriptor.id = "granby";
    need(!(await S.openOwn([{ name: "claim.sgpack.json", text: JSON.stringify(claim) }])) && /no id of your own/.test(S.log()[0]), `a starter pack's id is refused: ${S.log()[0]}`);
    need(!(await S.openOwn([{ name: "claim2.sgpack.json", text: JSON.stringify({ ...doc, id: "granby" }) }])) && /no id of your own/.test(S.log()[0]), `a pack claiming a starter pack's id is refused: ${S.log()[0]}`);
    const notPrivate = { ...doc, private: false };
    need(!(await S.openOwn([{ name: "open.sgpack.json", text: JSON.stringify(notPrivate) }])), "a pack not marked private is refused");
    // A null take is refused in words that name its place (it gave a raw error); the pack open stays.
    const n1 = doc.takes.length + 1;
    need(!(await S.openOwn([{ name: "null.sgpack.json", text: JSON.stringify({ ...doc, takes: [...doc.takes, { label: "Invented", take: null }] }) }])) && new RegExp(`null\\.sgpack\\.json: take ${n1} of ${n1} is not a take`).test(S.log()[0]) && S.state().entry === id, `a null take is refused in words: ${S.log()[0]}`);
    need(!(await S.openOwn([{ name: "null2.sgpack.json", text: JSON.stringify({ ...doc, takes: [null] }) }])) && /take 1 of 1 is not a take/.test(S.log()[0]), `a null entry in takes is refused in words: ${S.log()[0]}`);
    // A pack is known by its parsed schema, wherever the key falls (it was looked for in the first
    // 400 characters), and the size limit holds for each source in it, as for a single file.
    const late = JSON.stringify({ note: "x".repeat(500), ...doc });
    need(late.indexOf('"schema"') > 400 && (await S.openOwn([{ name: "late.sgpack.json", text: late }])) && S.state().entry === id, `a pack with its schema late in the file opens: ${S.log()[0]}`);
    const one = JSON.stringify(doc.sources[0].source).length, whole = JSON.stringify(doc).length;
    need(whole > one + 1 && (await S.openOwn([{ name: "limit.sgpack.json", text: JSON.stringify(doc) }], one + 1)) && S.state().entry === id, `a pack larger than the limit opens when each source is within it: ${S.log()[0]}`);
    need(!(await S.openOwn([{ name: "limit2.sgpack.json", text: JSON.stringify(doc) }], one - 1)) && /limit2\.sgpack\.json: source 1 \(.*\) is .* MB; a source file is at most/.test(S.log()[0]), `a source over the limit is refused, by its place: ${S.log()[0]}`);
    need(!(await S.openOwn([{ name: "big.json", text: JSON.stringify(doc.sources[0].source) }], one - 1)) && /big\.json is .* MB; a source file is at most/.test(S.log()[0]), `a single file over the limit is refused: ${S.log()[0]}`);
    // The pack menu ends with the two actions, so a phone can open data too.
    const opts = S.entryOptions().map(([v]) => v);
    need(opts.slice(-2).join() === "do.open,do.import" && opts.indexOf(id) < opts.indexOf("do.open"), `the menu ends with the actions: ${opts}`);
    const sel = document.querySelector("#entry"); sel.value = "do.import"; sel.dispatchEvent(new Event("change"));
    await sleep(100);
    need(document.querySelector("#import").open && sel.value === id, "Import a table… in the pack menu opens the pane and keeps the pack");
    document.querySelector("#imp-cancel").click();
  }
  // Save pack… is in the pack menu whenever a pack of your own is open, even when the Steps box
  // (where it was) hides for a take with no stepped shaper; a starter pack has none.
  {
    const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
    need(await S.openOwn([file({ id: "nosteps", n: 30 })]), "a file to save opens");
    const nid = S.state().entry;
    S.op([{ op: "remove", path: `/shapers/@${S.plan().shapers[0].id}/to` }], "no window end");
    need(document.querySelector("#steps").hidden && !S.plan().shapers[0].to, `the Steps box hides for a take with no stepped shaper: ${S.log()[0]}`);
    const o = S.entryOptions().map(([v]) => v);
    need(o.slice(-3).join() === "do.save,do.open,do.import", `Save pack… beside Open your data…: ${o}`);
    const stop = (e) => { if (e.target?.download) e.preventDefault(); }; // no file written by the test
    document.addEventListener("click", stop, true);
    const sel = document.querySelector("#entry"); sel.value = "do.save"; sel.dispatchEvent(new Event("change"));
    await sleep(100);
    document.removeEventListener("click", stop, true);
    need(/^Saved .*\.sgpack\.json: 1 source and 1 take\./.test(S.log()[0]) && sel.value === nid, `Save pack… in the menu saves and keeps the pack: ${S.log()[0]} · ${sel.value}`);
    // A draft opened from the menu is saved into the pack (it was left out): reopening the file opens
    // its newest draft, and the pack then holds the draft's edit as well as the fresh take.
    S.add(S.fields().find((f) => /level$/.test(f)), "notes");
    await sleep(900);
    need(await S.openOwn([file({ id: "nosteps", n: 30 })]), "the same file again");
    need(S.state().take === "draft_1" && S.state().tracks.length === 1, `its draft opened: ${JSON.stringify(S.state())}`);
    const takes = S.packDoc().takes;
    need(takes.length === 2 && takes.some((t) => t.take.tracks?.length === 1 && !t.take.shapers[0].to), `the opened draft is saved into the pack: ${takes.map((t) => `${t.label} (${t.take.tracks?.length} tracks)`).join(", ")}`);
    await S.deletePack();
    need(!S.entryOptions().some(([v]) => v === "do.save"), "a starter pack has no Save pack…");
  }
  // Import a table: the pane asks, the engine converts, the file opens.
  {
    const I = S.imp();
    I.show();
    const csv = "date,depth_m,rain\n" + Array.from({ length: 40 }, (_, k) => `${iso(18000 + k)},${k % 9 === 4 ? -9999 : (8 + Math.sin(k / 5)).toFixed(3)},${k % 7 === 2 ? "T" : (k % 5).toString()}`).join("\n") + "\n";
    await I.add("invented_well.csv", csv);
    const st = I.state()[0];
    need(st.cols.map((c) => c.role).join() === "time,value,value" && st.form === "year-first", `roles the file settles: ${st.cols.map((c) => c.role)} ${st.form}`);
    document.body.dispatchEvent(new KeyboardEvent("keydown", { key: "?", bubbles: true }));
    need(document.querySelector("#keys").hidden, "the studio's keys stand down while the pane is open");
    // What a larger number means is not a gate (0.4.5 R1): it starts as not said.
    need(I.need().length === 0 && document.querySelector("#imp-way-1")?.value === "" && /not said/.test(document.querySelector("#imp-way-1 option:checked")?.textContent), `direction starts as not said and opens nothing: ${I.need().join(" | ")}`);
    // The role menus sit in the grid's headers, each a native select, with the reader's guess.
    const ths = [...document.querySelectorAll("#imp-body .imp-grid thead th")];
    need(ths.length === 3 && ths.every((th, j) => th.querySelector(`select#imp-role-${j}`)) && /^Column rain, .*read as a value \(an amount\).*40 numbers|^Column rain, .*read as a value/.test(ths[2].textContent), `the grid's headers hold the roles: ${ths.map((th) => th.textContent).join(" | ")}`);
    // With other texts not kept as gaps, the engine refuses an unnamed text, as in 0.4.3.
    I.set((t) => { t.cols[1].way = "down"; t.cols[2].way = "up"; t.cols[2].stat = "sum"; t.cols[1].units = "m"; t.cols[2].units = "mm"; t.licence = "Invented Licence 1.0"; t.cols[2].otherGap = false; });
    await I.accept();
    need(/"T" 6 times \(first at row 3 \(line 4\), column "rain"\)/.test(I.msg()), `an unnamed text is refused with where: ${I.msg()}`);
    I.set((t) => { t.cols[2].texts.T = { as: "flag", meaning: "trace", value: "0" }; t.cols[1].missing = [-9999]; });
    await I.accept();
    const imp = S.fields();
    need(!document.querySelector("#import").open && imp.some((f) => /depth_m$/.test(f)) && imp.some((f) => /rain$/.test(f)) && !imp.some((f) => /flag/.test(f)), `accepted and opened: ${imp.join(", ")} · ${I.msg()}`);
    need(/Save source file/.test(document.querySelector("#steps").textContent), "the imported source can be saved");
    const dp = imp.find((f) => /depth_m$/.test(f));
    need(S.units(dp) === "m" && /less/.test(S.way(dp)), `units and direction travel: ${S.units(dp)} ${S.way(dp)}`);
    // Read first (0.4.5 R1): texts in a value column and no direction said. The two answers the
    // file cannot settle (the comma, the date order) are all Accept needs; the texts are kept as
    // gaps and counted, and the field says "not said". With values hidden no cell's text shows.
    I.show();
    const iceCsv = "when;Ice\n01/02/2021;1,250\n02/02/2021;frozen\n03/02/2021;2,500\n04/02/2021;frozen\n05/02/2021;\n06/02/2021;3,750\n07/02/2021;frozen\n";
    await I.add("invented_ice.csv", iceCsv);
    S.blind(true); I.set(() => {});
    const dlg = document.querySelector("#import"), seen = dlg.textContent + [...dlg.querySelectorAll("*")].flatMap((x) => [...x.attributes].map((a) => a.value)).join(" ");
    need(!/frozen|01\/02\/2021|1,250|3,750/.test(seen) && dlg.querySelectorAll(".imp-grid thead select").length === 2 && !dlg.querySelector(".imp-grid tbody"), "with values hidden the grid shows headers, roles and counts, and no cell's text");
    need(/Column Ice, .*read as .*6 texts.*1 empty/.test(dlg.querySelector(".imp-grid thead th:nth-child(2)")?.textContent), `the header says its role and counts: ${dlg.querySelector(".imp-grid thead th:nth-child(2)")?.textContent}`);
    S.blind(false); I.set(() => {});
    const n5 = I.need().join(" | ");
    need(/decimal mark/.test(n5) && /day or month/.test(n5), `the comma and the date order are open: ${n5}`);
    const dm = document.querySelector("#imp-decimal"); dm.value = "point"; dm.dispatchEvent(new Event("change"));
    I.set((t) => { t.form = "day-first"; });
    need(I.state().at(-1).cols[1].otherGap && document.querySelector("#imp-other-1")?.checked, "other texts are gaps by default in the page");
    // The checkbox keeps the focus when the pane redraws. With values hidden and other texts not
    // gaps, Accept asks to show the values (the engine's refusal would quote the hidden texts).
    { const og = document.querySelector("#imp-other-1"); og.focus(); og.click(); }
    need(document.activeElement?.id === "imp-other-1" && !I.state().at(-1).cols[1].otherGap, `the checkbox keeps the focus: ${document.activeElement?.id}`);
    S.blind(true); I.set(() => {});
    need(I.need().some((x) => /show values \(H\) to name each text in Ice/.test(x)), `with values hidden, unnamed texts ask for the values: ${I.need().join(" | ")}`);
    await I.accept();
    need(document.querySelector("#import").open && !/frozen/.test(I.msg()) && /show values/.test(I.msg()), `and Accept quotes no hidden text: ${I.msg()}`);
    S.blind(false); I.set((t) => { t.cols[1].otherGap = true; });
    need(I.need().length === 0 && I.state().at(-1).cols[1].role === "value" && I.state().at(-1).cols[1].way === "", `two answers, and nothing else is open: ${I.need().join(" | ")}`);
    await I.accept();
    const icef = S.fields().find((f) => /invented_ice\.Ice$/.test(f));
    need(!document.querySelector("#import").open && icef, `accepted with two answers: ${I.msg()} · ${S.fields().join(", ")}`);
    if (!icef) document.querySelector("#imp-cancel").click();
    need(icef && S.way(icef) === "not said which way is up", `the field says its direction is not said: ${icef && S.way(icef)}`);
    if (icef) { S.add(icef, "notes"); S.selectTrack(S.state().tracks.at(-1)); }
    need(/not said which way is up/.test(document.querySelector("#eda-h").textContent), `the heading says not said: ${document.querySelector("#eda-h").textContent}`);
    document.querySelector("#explain").click();
    need(/Ice: not said which way is up/.test(document.querySelector("#hudwords").textContent), `Explain says not said: ${document.querySelector("#hudwords").textContent}`);
    document.querySelector("#explain").click();
    {
      const wait = (ms) => new Promise((res) => setTimeout(res, ms));
      S.sourcesTab(); await wait(500);
      [...document.querySelectorAll("#srctree [role=treeitem]")].find((b) => /invented_ice/.test(b.textContent))?.click(); await wait(300);
      [...document.querySelectorAll("#srctree .kids [role=treeitem]")].find((b) => b.firstChild?.textContent === "Ice")?.click(); await wait(300);
      need(/Ice: 3 cells, kept as gaps/.test(document.querySelector("#srccard").textContent), `the card counts the texts kept as gaps: ${document.querySelector("#srccard").textContent}`);
    }
    // R2 (0.4.5): the pack keeps the table. Saved and opened again, its text is the same, byte
    // for byte; a pack without tables (0.4.3) opens as before, and its source cannot be recoded.
    if (icef) {
      const wait = (ms) => new Promise((res) => setTimeout(res, ms));
      const pd = S.packDoc(), sid = pd.sources[0].source.descriptor.id;
      need(pd.tables?.length === 1 && pd.tables[0].text === iceCsv && pd.tables[0].id === sid && pd.tables[0].name === "invented_ice.csv" && pd.imports?.length === 1, `the pack keeps the table: ${JSON.stringify(pd.tables?.map((t) => [t.id, t.name, t.text.length]))}`);
      need(await S.openOwn([{ name: "kept.sgpack.json", text: JSON.stringify(pd) }]), `the pack with its table opens: ${S.log()[0]}`);
      const pd2 = S.packDoc();
      need(pd2.tables?.[0]?.text === iceCsv && JSON.stringify(pd2.tables) === JSON.stringify(pd.tables) && JSON.stringify(pd2.imports) === JSON.stringify(pd.imports), "saved and opened again, the table is the same, byte for byte");
      const old = { ...pd }; delete old.tables;
      need(await S.openOwn([{ name: "old.sgpack.json", text: JSON.stringify(old) }]) && !("tables" in S.packDoc()) && JSON.stringify(S.packDoc().sources) === JSON.stringify(pd.sources), `an old pack without tables opens as before: ${S.log()[0]}`);
      S.sourcesTab(); await wait(300); S.srcSelect(sid); await wait(200);
      need(/This source cannot be recoded: its table was not kept\./.test(document.querySelector("#srccard").textContent), `an imported source without its table says so: ${document.querySelector("#srccard").textContent.slice(0, 300)}`);
      const bad = { ...pd, tables: [{ id: sid, name: "x.csv", text: 5 }] };
      need(!(await S.openOwn([{ name: "bad.sgpack.json", text: JSON.stringify(bad) }])) && /bad\.sgpack\.json: table 1 is not a table/.test(S.log()[0]), `a table that is not one is refused in words: ${S.log()[0]}`);
      const twice = { ...pd, tables: [pd.tables[0], pd.tables[0]] };
      need(!(await S.openOwn([{ name: "twice.sgpack.json", text: JSON.stringify(twice) }])) && /twice\.sgpack\.json: table 2 \(invented_ice\.csv\) names a source another table names/.test(S.log()[0]), `two tables of one source are refused in words: ${S.log()[0]}`);
      // A table that is not the one the answers made the source from: recode refuses it in words,
      // and the source stays (a value moved: 2,500 is 2,600).
      need(await S.openOwn([{ name: "swapped.sgpack.json", text: JSON.stringify({ ...pd, tables: [{ ...pd.tables[0], text: iceCsv.replace("2,500", "2,600") }] }) }]), `a pack with another table opens: ${S.log()[0]}`);
      { const src0 = JSON.stringify(S.packDoc().sources); let r = ""; try { await S.recode(sid, { Ice: { units: "cm" } }); } catch (x) { r = x.message; }
        need(/converted again, the values of Ice would change/.test(r) && JSON.stringify(S.packDoc().sources) === src0, `a recode that would move a value is refused, the source as it was: ${r}`); }
      const stray = { ...pd, tables: [{ ...pd.tables[0], id: "own.0.other" }] };
      need(!(await S.openOwn([{ name: "stray.sgpack.json", text: JSON.stringify(stray) }])) && /stray\.sgpack\.json: table 1 \(invented_ice\.csv\) names no source of the pack/.test(S.log()[0]), `a table of no source is refused in words: ${S.log()[0]}`);
      need(await S.openOwn([{ name: "kept.sgpack.json", text: JSON.stringify(pd) }]), `the pack opens again: ${S.log()[0]}`);
      // R3a (0.4.5): About and recode. A recode of direction and units keeps the id, changes the
      // hash, keeps the values and the open take; a take saved before is refused in words until it
      // is saved again. The card says what it changes before it applies, shows the recipe, and with
      // values hidden no text of the table. A recode the engine refuses leaves the old source.
      {
        const icf = S.fields().find((f) => /\.Ice$/.test(f)), before = S.exportSources(), saved = { ...S.plan(), sources: before }, tr0 = S.plan().tracks.length;
        S.sourcesTab(); await wait(300); S.srcSelect(sid); await wait(200);
        const card = document.querySelector("#recode"), recipe = card?.querySelector("#rc-recipe")?.textContent || "";
        need(card && /This changes what the source says of itself\. Takes saved on it are stamped again when you save\./.test(card.textContent) && JSON.parse(recipe || "{}").values?.[0]?.name === "Ice" && document.querySelector("#rc-way-0") && document.querySelector("#rc-units-0"), `the card says what a recode changes, with the recipe: ${card?.textContent.slice(0, 300)}`);
        S.blind(true); S.srcSelect(sid); await wait(200);
        const hid = document.querySelector("#recode"), hidText = hid ? hid.textContent + [...hid.querySelectorAll("*")].flatMap((x) => [...x.attributes].map((a) => a.value)).join(" ") : "";
        need(hid && !hid.querySelector("#rc-recipe") && !/frozen|1,250|3,750|01\/02\/2021/.test(hidText), "with values hidden the card shows no text of the table");
        S.blind(false); S.srcSelect(sid); await wait(200);
        const wy = document.querySelector("#rc-way-0"), un = document.querySelector("#rc-units-0");
        wy.value = "down"; un.value = "cm";
        document.querySelector("#rc-apply").click();
        for (let i = 0; i < 100 && JSON.stringify(S.exportSources()) === JSON.stringify(before); i++) await wait(100);
        await wait(300);
        const after = S.exportSources(), pa = S.packDoc();
        need(after.length === before.length && after.every((x, i) => x.id === before[i].id) && after[0].id === sid && after[0].hash !== before[0].hash && pa.sources[0].source.descriptor.id === sid, `a recode keeps the id and changes the hash: ${JSON.stringify(before)} -> ${JSON.stringify(after)}`);
        need(S.scoreEquals() && S.score().notes.length > 0 && S.plan().tracks.length === tr0, `the open take still builds, with its tracks: ${S.plan().tracks.length} of ${tr0}`);
        need(S.way(icf) === "a larger number is less" && S.units(icf) === "cm", `the field says what the recode says: ${S.units(icf)} ${S.way(icf)}`);
        need(JSON.stringify(pa.sources[0].source.arrays) === JSON.stringify(pd.sources[0].source.arrays) && pa.tables[0].text === iceCsv, "the values and the kept table do not change");
        need(pa.imports[0].values[0].direction === "down" && pa.imports[0].values[0].units === "cm", `the pack's answers are the recoded ones: ${JSON.stringify(pa.imports[0].values[0])}`);
        let refused = ""; try { await S.importPlan(saved); } catch (e) { refused = e.message; }
        need(/saved on other data/.test(refused), `a take saved before the recode is refused in words: ${refused}`);
        const again = pa.takes.find((t) => t.take.tracks?.length === tr0)?.take;
        let opened = ""; try { opened = await S.importPlan(again); } catch (e) { opened = `refused: ${e.message}`; }
        need(again?.sources?.[0]?.hash === after[0].hash && opened === "opened_test", `saved again, it opens: ${opened}`);
        // A recode the engine refuses leaves the old source in place: the score before equals the score after.
        const sc0 = JSON.stringify(S.score()), src0 = JSON.stringify(S.exportSources()), pk0 = JSON.stringify(S.packDoc().sources);
        let r5 = ""; try { await S.recode(sid, { Ice: { direction: "sideways" } }); } catch (e) { r5 = e.message; }
        need(/direction is one of/.test(r5) && JSON.stringify(S.score()) === sc0 && JSON.stringify(S.exportSources()) === src0 && JSON.stringify(S.packDoc().sources) === pk0 && S.way(icf) === "a larger number is less", `a refused recode leaves the old source: ${r5}`);
      }
    }
    // Day or month first, and the comma: asked, never guessed.
    I.show();
    await I.add("invented_dates.csv", "when;v\n03/04/2020;1,500\n05/06/2020;2,250\n");
    const need2 = I.need().join(" | ");
    need(/decimal mark/.test(need2) && /day or month/.test(need2), `the comma and the date order are asked: ${need2}`);
    // Values hidden: the pane shows no rows.
    S.blind(true);
    I.set(() => {});
    need(!I.state()[0].read.head && !/03\/04\/2020/.test(document.querySelector("#imp-body").textContent), "with values hidden the rows do not show");
    S.blind(false);
    I.set(() => {});
    // "The comma separates thousands": 1,500 is read as 1500 and the table imports (it was refused).
    const dsel = document.querySelector("#imp-decimal"); dsel.value = "point"; dsel.dispatchEvent(new Event("change"));
    I.set((t) => { t.form = "day-first"; t.cols[1].way = "up"; });
    await I.accept();
    need(!document.querySelector("#import").open && S.fields().some((f) => /\.v$/.test(f)), `thousands, answered, import: ${I.msg()}`);
    document.querySelector("#imp-cancel").click();
    // A model's years (0, 1, 2...) with several storms a year: a table picked by
    // mistake is removed; the year is a count from a start; each value says how storms combine.
    I.show();
    await I.add("invented_wrong.csv", "a,b\n1,2\n");
    await I.add("invented_storms.csv", "year,intensity\n0,2\n0,4\n0,9\n1,3\n2,1\n2,5\n");
    I.drop(0);
    need(I.state().length === 1 && I.state()[0].name === "invented_storms.csv", `a table is removed: ${I.state().map((x) => x.name)}`);
    const ry = document.querySelector("#imp-role-0"); ry.value = "time"; ry.dispatchEvent(new Event("change"));
    const n3 = I.need().join(" | ");
    need(/counts from/.test(n3) && /share a time combine for intensity/.test(n3), `the start and the combining are asked: ${n3}`);
    I.set((t) => { t.from = "2000"; t.cols[1].way = "up"; t.cols[1].combine = "maximum"; });
    await I.accept();
    const sf = S.fields().find((f) => /storms\.intensity$/.test(f));
    need(!document.querySelector("#import").open && sf, `counted years with storms combined import: ${I.msg()} · ${S.fields().join(", ")}`);
    document.querySelector("#imp-cancel").click();
    // About and recode on a combined value: the statistic is the combine's, said in words and not
    // offered; a recode leaves it out (another would be refused).
    if (sf) {
      const wait = (ms) => new Promise((res) => setTimeout(res, ms)), id = S.packDoc().sources[0].source.descriptor.id;
      S.sourcesTab(); await wait(300); S.srcSelect(id); await wait(200);
      const st = document.querySelector("#rc-statistic-0");
      need(st && st.tagName === "SPAN" && /Each value is a highest, from the rows that share a time/.test(st.textContent) && !document.querySelector("#rc-stat-0") && document.querySelector("#rc-units-0")?.tagName === "INPUT", `a combined value's statistic is said, not offered: ${st?.outerHTML}`);
      let r = ""; try { r = await S.recode(id, { intensity: { statistic: "mean", units: "km/h" } }); } catch (x) { r = `refused: ${x.message}`; }
      const v = S.packDoc().imports[0].values[0];
      need(/recoded/.test(r) && v.units === "km/h" && !("statistic" in v), `a recode leaves the combine's statistic alone: ${r} ${JSON.stringify(v)}`);
    }
    // A USGS-style export (invented values): comment lines, a format row, and the zone
    // of each row in its own column across the autumn change. The zone column is found and its
    // zones shown; the import opens.
    I.show();
    await I.add("invented_gauge.txt", "# invented\n#\nagency\tdatetime\ttz_cd\tq\tq_cd\n5s\t20d\t6s\t14n\t10s\nX\t2026-11-01 00:30\tPDT\t305\tP\nX\t2026-11-01 00:45\tPDT\t304\tP\nX\t2026-11-01 01:00\tPST\t300\tA:e\nX\t2026-11-01 01:15\tPST\t299\tA\n");
    const g = I.state().at(-1);
    need(g.cols.map((c) => c.role).join() === "ignore,time,zone,value,ignore" && g.zones.PDT === "-420" && g.zones.PST === "-480", `the zone column and its zones: ${g.cols.map((c) => c.role)} ${JSON.stringify(g.zones)}`);
    need(/comment lines? at the top/.test(document.querySelector("#imp-body").textContent) && /width and type/.test(document.querySelector("#imp-body").textContent), "the skipped comment and format lines are said");
    // The code column as categories: labels, never a direction or a unit; named.
    const rc = document.querySelector("#imp-role-4"); rc.value = "categories"; rc.dispatchEvent(new Event("change"));
    const n4 = I.need().join(" | ");
    need(!/q_cd/.test(n4) && !document.querySelector('[aria-label="A larger number in q_cd is"]') && document.querySelector('[aria-label="What P in q_cd is called"]'), `categories ask no direction and offer names: ${n4}`);
    I.set((t) => { t.cols[3].way = "up"; t.cols[4].catNames.P = "provisional"; });
    await I.accept();
    need(!document.querySelector("#import").open && S.fields().some((f) => /invented_gauge\.q$/.test(f)) && !S.fields().some((f) => /q_cd/.test(f)), `a USGS-style export imports, the categories not a field to play: ${I.msg()} · ${S.fields().join(", ")}`);
    document.querySelector("#imp-cancel").click();
    const wait = (ms) => new Promise((res) => setTimeout(res, ms));
    S.sourcesTab(); await wait(500);
    [...document.querySelectorAll("#srctree [role=treeitem]")].find((b) => /invented_gauge/.test(b.textContent))?.click(); await wait(300);
    [...document.querySelectorAll("#srctree .kids [role=treeitem]")].find((b) => b.firstChild?.textContent === "q_cd")?.click(); await wait(500);
    const card = document.querySelector("#srccard").textContent, cap = document.querySelector("#srccap").textContent;
    need(/categories, not amounts: P provisional 2|categories, not amounts: provisional 2/.test(card) && /categories over time/.test(cap) && !document.querySelector("#srcchart polyline, #srcchart path.line"), `the categories show as labels, not a line: ${card} · ${cap} · tree ${[...document.querySelectorAll("#srctree [role=treeitem]")].map((b) => b.textContent).join(" | ")}`);
  }
  // The keys are listed in the page: ? opens the list, Escape closes it.
  document.body.dispatchEvent(new KeyboardEvent("keydown", { key: "?", bubbles: true }));
  const keyRows = [...document.querySelectorAll("#keysl tr")].map((r) => r.cells[0].textContent);
  need(!document.querySelector("#keys").hidden && keyRows.length === S.keys().length && keyRows[0] === "Space or P", `? lists the keys: ${keyRows.join(" | ")}`);
  document.querySelector("#keys").dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
  need(document.querySelector("#keys").hidden, "Escape closes the key list");
  // Words: each field in its own unit, and what a larger number means where the file says.
  need(await S.openOwn([file({ id: "units", levelAttrs: { direction: "down" } })]), "a file in two units opens");
  const uf = S.fields(), lv = uf.find((f) => /level$/.test(f)), rn = uf.find((f) => /rain$/.test(f));
  S.add(lv, "notes"); S.add(rn, "notes");
  const [t1, t2] = S.state().tracks;
  S.selectTrack(t1); const h1 = document.querySelector("#eda-h").textContent;
  S.selectTrack(t2); const h2 = document.querySelector("#eda-h").textContent;
  need(S.units(lv) === "m" && S.units(rn) === "mm", `each field in its own unit: ${S.units(lv)}, ${S.units(rn)}`);
  need(/0 to 1 · a larger number is less$/.test(h1), `the fitted level keeps its direction: ${h1}`);
  // The roll charts every track's field in its own units (before 0.3 it charted one).
  const rs = S.rollSeries();
  need(rs.length === 2 && rs.map((x) => x.units).join() === "m,mm" && rs.every((x) => x.values > 50), `the roll's charts: ${JSON.stringify(rs)}`);

  need(!/larger|bearing/.test(h2), `rain has no direction: ${h2}`);
  // A made field says how it was made; its share only while values are shown.
  need(await S.openOwn([file({ id: "made", levelAttrs: { made: "r1", method: "invented component 1 of weekly anomalies", fit: "38% of the variance", sign: "positive with the area mean" } })]), "a file with a made field opens");
  const mf = S.fields().find((f) => /level$/.test(f));
  need(/made: invented component 1.*38% of the variance.*sign: positive/.test(S.making(mf)), `the making in words: ${S.making(mf)}`);
  need(!/38%/.test(S.making(mf, false)) && /made: invented/.test(S.making(mf, false)), `no share while values are hidden: ${S.making(mf, false)}`);
  need(S.making(S.fields().find((f) => /rain$/.test(f))) === "", "a measured field has no making");
  // A file the engine refuses leaves the open pack as it was, in words.
  const before = S.state().entry;
  const bad = file({ id: "bad", levelAttrs: { statistic: "mode" } });
  need(!(await S.openOwn([bad])) && /Not opened: statistic is one of/.test(S.log()[0]), `refused in words: ${S.log()[0]}`);
  need(S.state().entry === before && S.fields().length > 0, "the pack that was open still works");
  // Markup in a file's names stays text.
  need(await S.openOwn([file({ id: "x", sites: [{ id: "a", name: "<img src=x onerror=alert(1)>", lat: 49, lon: -118 }] })]), "a file with markup in a name opens");
  need(!document.querySelector("img[src='x']"), "a name with markup is shown as text");
  // Nothing left the page on any path above: opening, the pack, import, categories.
  const all = performance.getEntriesByType("resource").slice(sent);
  need(all.length > 0 && all.every((r) => new URL(r.name).origin === location.origin), `nothing left the page's origin, at the end (${all.length} requests, all local)`);
  need(!all.some((r) => /invented|granby|sgpack/i.test(r.name)), "no opened or imported file was fetched or sent, at the end");
  done({ checks, failures, keptId });
})().catch((e) => done({ checks: 0, failures: [`threw: ${e.message}\n${e.stack}`] }));
