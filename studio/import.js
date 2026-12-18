// Import a table, read first: a two-column modal pane. Left, the first rows as a grid, each
// column's header holding its role menu, the reader's guess ("read as") and its profile; right,
// the answers each role needs, then the reader's questions, place and licence. The engine converts
// (table.source); the page asks and shows. Nothing is guessed, and only what a conversion needs
// is a gate: a time column and its form, a value or category column, the decimal mark when the
// file cannot settle it, and how rows that share a time combine. What a larger number means,
// units and the statistic start as "not said", and the studio says so. Texts in a value column
// are gaps unless named (said in the answers as other_texts), and counted.
// Nothing is sent: the text goes from the file picker to the engine in this page.
import { el, extent } from "./studio_ui.js";

const ROLES = [["value", "a value (an amount)"], ["categories", "categories (labels, not amounts)"], ["time", "time"], ["zone", "the time zone of each row"], ["place", "place"], ["codes", "codes for a value"], ["ignore", "left out"]];
// Zone names as North American and UTC exports write them (USGS tz_cd), in minutes east of UTC.
// Offered, shown and changeable; a name not here must be answered.
const KNOWN_ZONES = { UTC: 0, GMT: 0, Z: 0, NST: -210, NDT: -150, AST: -240, ADT: -180, EST: -300, EDT: -240, CST: -360, CDT: -300, MST: -420, MDT: -360, PST: -480, PDT: -420, AKST: -540, AKDT: -480, HST: -600 };
export const STATS = [["", "not said"], ["point", "a reading"], ["mean", "a mean"], ["median", "a median"], ["sum", "a total"], ["minimum", "a lowest"], ["maximum", "a highest"], ["count", "a count"]];
export const WAYS = [["", "not said"], ["up", "more"], ["down", "less (as depth to water)"], ["bearing", "a compass bearing"]];
const STAMPS = [["", "not said"], ["start", "the start of its period"], ["end", "the end of its period"], ["instant", "an instant"]];
const ZONES = [["", "as written"], ...Array.from({ length: 27 }, (_, k) => k - 12).map((h) => [String(h * 60), h === 0 ? "UTC" : `UTC${h < 0 ? "−" : "+"}${Math.abs(h)}`])];
const UNITS = [["year", "years"], ["month", "months"], ["day", "days"]];
const COMBINE = [["", "choose"], ["sum", "a sum"], ["mean", "a mean"], ["maximum", "the highest"], ["minimum", "the lowest"], ["count", "a count of readings"]];
const FORMS = { "year-first": "year first (2026-12-02)", "day-first": "day first (02/12/2026)", "month-first": "month first (12/02/2026)", "year-month": "year and month (2026-12)", year: "year (2026)" };
const plain = (s) => { let x = String(s).replace(/[^A-Za-z0-9_]+/g, "_").replace(/^_+|_+$/g, "").slice(0, 48); if (!/^[A-Za-z]/.test(x)) x = `v_${x}`; return x || "value"; };
const sel = (label, opts, value, on) => {
  const s = el("select", { "aria-label": label }, ...opts.map(([v, t]) => new Option(t, v)));
  s.value = value ?? ""; s.addEventListener("change", () => on(s.value)); return s;
};
const box = (label, value, on, attrs = {}) => {
  const i = el("input", { type: "text", value: value ?? "", "aria-label": label, ...attrs });
  i.addEventListener("change", () => on(i.value)); return i;
};

// deps: run(id, params) -> JSON (the engine, throws in words), blind() -> bool, toast(text),
// open(files) -> Promise<bool> (Open your data's path), ctx() -> AudioContext.
export function importPane(deps) {
  const D = document.getElementById("import");
  let T = [], cur = 0;
  const msg = (t) => { D.querySelector("#imp-msg").textContent = t; };

  function readTable(t) {
    t.read = deps.run("table.read", { text: t.text, ...(t.decimal ? { decimal: t.decimal } : {}) });
    t.readBlind = deps.blind(); // read once; again only when values are hidden or shown
    const cols = t.read.columns;
    // Roles the file itself settles: a column whose every cell is a date in one form is time
    // (the first such); a column of numbers is a value; anything else is left out until said.
    const firstDate = cols.findIndex((c) => c.date_forms.length > 0);
    // A column of zone names only (PST, PDT) beside the dates: the zone of each row.
    const zoneCol = firstDate < 0 ? -1 : cols.findIndex((c) => !c.numbers && !c.date_forms.length && c.common_texts.length > 0 && c.distinct <= 10 && c.common_texts.every(([k]) => k in KNOWN_ZONES));
    // A role the file set is set again on each read (answering the decimal mark can turn a column
    // of text into numbers); a role the person chose stays.
    t.cols = cols.map((c, j) => {
      const old = t.cols?.[j];
      const role = j === firstDate ? "time" : j === zoneCol ? "zone" : c.date_forms.length ? "ignore" : c.numbers > 0 && c.numbers >= c.texts ? "value" : "ignore";
      if (old) return old.auto ? { ...old, role } : old;
      return { role, auto: true, name: plain(c.name), units: "", stat: "", way: "", texts: {}, otherGap: true, missing: [], codesFor: "", combine: "", catNames: {}, catCount: false };
    });
    t.form ??= cols[firstDate]?.date_forms.length === 1 ? cols[firstDate].date_forms[0] : "";
    t.zones ??= {};
    for (const c of cols) for (const [k] of c.common_texts) if (k in KNOWN_ZONES && !(k in t.zones)) t.zones[k] = String(KNOWN_ZONES[k]);
  }

  async function addFiles(files) {
    for (const f of files) {
      if (f.size > 80e6) { msg(`${f.name} is ${(f.size / 1e6).toFixed(0)} MB; a table is at most 80 MB.`); continue; }
      const t = { name: f.name, text: await f.text(), id: plain(f.name.replace(/\.[^.]*$/, "")), place: { mode: "one", name: "", lat: "", lon: "", column: "" }, licence: "", credit: "", address: "", stamp: "", zone: "", unit: "year", from: "" };
      try { readTable(t); T.push(t); } catch (e) { msg(`${f.name}: ${e.message}`); }
    }
    cur = Math.max(0, T.length - 1);
    render();
  }

  // A time column of numbers that are not dates is a count from a start (a model's year 0 to 149).
  const timeCol = (t) => t.cols.findIndex((c) => c.role === "time");
  const counted = (t, j = timeCol(t)) => j >= 0 && !t.read.columns[j].date_forms.length && t.read.columns[j].numbers > 0;
  // Several rows share a time (storms in a year, or several places): each value says how they combine.
  const repeats = (t, j = timeCol(t)) => { const c = t.read.columns[j]; return j >= 0 && c.distinct < c.numbers + c.texts; };

  // ---- What still needs an answer, in words; the first one's control id to focus.
  function open(t) {
    const need = [], at = (id, words) => need.push({ id, words: `${t.name}: ${words}` });
    if (!t.read.decimal) at("imp-decimal", "say whether the comma is a decimal mark");
    const time = t.cols.findIndex((c) => c.role === "time");
    if (time < 0) at("imp-role-0", "choose the time column");
    else if (counted(t)) { if (!/^-?\d{1,4}$/.test(String(t.from).trim())) at("imp-from", `say the year ${t.read.header[time]} counts from`); }
    else if (!t.form) at(`imp-form`, "say which comes first in the dates, day or month");
    const zc = t.cols.findIndex((c) => c.role === "zone");
    if (zc >= 0) for (const [k] of t.read.columns[zc].common_texts) if ((t.zones[k] ?? "") === "") at(`imp-zone-${zc}`, `say what zone ${k} is`);
    const vals = t.cols.map((c, j) => [c, j]).filter(([c]) => c.role === "value");
    const cats = t.cols.map((c, j) => [c, j]).filter(([c]) => c.role === "categories");
    if (!vals.length && !cats.length) at("imp-role-0", "choose at least one value or category column");
    for (const [, j] of cats) if (!t.read.columns[j].labels.length) at(`imp-role-${j}`, `${t.read.header[j]} has more than 16 different labels: it is not categories (a value, or left out)`);
    if (repeats(t) && t.place.mode === "one") for (const [c, j] of vals) if (!c.combine) at(`imp-comb-${j}`, `say how rows that share a time combine for ${t.read.header[j]}`);
    if (t.place.mode === "column" && !t.place.column) at("imp-placecol", "choose the place column");
    const ll = [t.place.lat, t.place.lon].filter((x) => String(x).trim() !== "");
    if (ll.length === 1) at("imp-lat", "give both latitude and longitude, or neither");
    // A number, in range: "49,5" or "49.5N" would otherwise become no place at all, in silence.
    const num = (x) => /^\s*[+-]?(\d+\.?\d*|\.\d+)([eE][+-]?\d+)?\s*$/.test(String(x)) && Number.isFinite(Number(x));
    const deg = (x, lim) => num(x) && Math.abs(Number(x)) <= lim;
    if (t.place.mode !== "column" && ll.length === 2 && !(deg(t.place.lat, 90) && deg(t.place.lon, 180))) at("imp-lat", "latitude is a number from -90 to 90, longitude from -180 to 180, in decimal degrees with a point");
    // With values hidden the texts are not named (no cell's text shows), and the engine's refusal
    // of an unnamed text would quote them: keep other texts as gaps, or show the values first.
    if (deps.blind()) for (const [c, j] of vals) if (!c.otherGap && t.read.columns[j].texts) at(`imp-other-${j}`, `show values (H) to name each text in ${t.read.header[j]}, or keep other texts as gaps`);
    for (const [c, j] of vals) for (const [k, x] of Object.entries(c.texts)) {
      if (x.as === "flag" && String(x.value ?? "").trim() !== "" && !num(x.value)) at(`imp-role-${j}`, `the value ${k} stands for in ${t.read.header[j]} is a number, or left empty`);
    }
    return need;
  }

  function answers(t) {
    const h = t.read.header, time = t.cols.findIndex((c) => c.role === "time"), zc = t.cols.findIndex((c) => c.role === "zone");
    const a = { id: t.id, name: t.name, time: { column: h[time], ...(counted(t) ? { count: { unit: t.unit, from: Number(t.from) } } : { form: t.form }), ...(t.stamp ? { stamp: t.stamp } : {}), ...(zc >= 0 ? { zone_column: h[zc], zones: Object.fromEntries(t.read.columns[zc].common_texts.map(([k]) => [k, Number(t.zones[k])])) } : t.zone !== "" ? { zone: Number(t.zone) } : {}) }, values: [] };
    if (t.read.decimal) a.decimal = t.read.decimal;
    if (t.place.mode === "column") a.place = { column: t.place.column };
    else {
      const s = { id: t.id, ...(t.place.name ? { name: t.place.name } : {}) };
      if (String(t.place.lat).trim() !== "" && String(t.place.lon).trim() !== "") { s.lat = Number(t.place.lat); s.lon = Number(t.place.lon); }
      a.place = { sites: [s] };
    }
    t.cols.forEach((c, j) => {
      if (c.role !== "value") return;
      const v = { column: h[j], name: c.name, long_name: h[j], ...(c.units ? { units: c.units } : {}), ...(c.stat && !c.combine ? { statistic: c.stat } : {}), ...(c.way ? { direction: c.way } : {}), ...(c.combine ? { combine: c.combine } : {}), texts: {}, missing: c.missing };
      for (const [k, x] of Object.entries(c.texts)) if (x.as === "gap") v.texts[k] = { as: "gap" }; else if (x.as === "flag") v.texts[k] = { as: "flag", meaning: x.meaning || k, ...(String(x.value ?? "").trim() !== "" ? { value: Number(x.value) } : {}) };
      if (c.otherGap && t.read.columns[j].texts) v.other_texts = "gap";
      const codes = t.cols.findIndex((y) => y.role === "codes" && y.codesFor === h[j]);
      if (codes >= 0) v.flag_column = h[codes];
      a.values.push(v);
    });
    a.categories = t.cols.map((c, j) => [c, j]).filter(([c]) => c.role === "categories").map(([c, j]) => ({
      column: h[j], name: c.name, long_name: h[j], labels: Object.fromEntries(Object.entries(c.catNames).filter(([, v]) => v.trim())), ...(c.catCount ? { combine: "count" } : {}) }));
    for (const k of ["licence", "credit", "address"]) if (t[k].trim()) a[k] = t[k].trim();
    return a;
  }

  // ---- Left: the table as read, as a grid. Each header: the column's name, its role menu, the
  // reader's guess while the role is the file's, and the profile (counts and forms; ranges and
  // common texts only while values show, as the engine reads them). Values hidden: no row.
  const roleWords = Object.fromEntries(ROLES);
  function profile(c, blind) {
    const bits = [];
    if (c.date_forms.length) bits.push(`dates: ${c.date_forms.map((f) => FORMS[f] || f).join(" or ")}${c.has_time ? ", with times" : ""}${c.has_zone ? ", some with a zone" : ""}`);
    else {
      if (c.numbers) bits.push(`${c.numbers.toLocaleString("en")} number${c.numbers === 1 ? "" : "s"}${!blind && c.lowest != null ? ` from ${c.lowest} to ${c.highest}` : ""}`);
      if (c.texts) bits.push(`${c.texts.toLocaleString("en")} text${c.texts === 1 ? "" : "s"}${!blind && c.common_texts.length ? ` (${c.common_texts.map(([k, n]) => `${k} ${n}`).join(", ")})` : ""}`);
    }
    if (c.empty) bits.push(`${c.empty.toLocaleString("en")} empty`);
    if (c.distinct < c.numbers + c.texts) bits.push(`${c.distinct.toLocaleString("en")} different`);
    return bits.join("; ");
  }
  function left(t) {
    const r = t.read, blind = deps.blind(), dl = { ",": "comma", "\t": "tab", ";": "semicolon" }[r.delimiter] || r.delimiter;
    const kids = [el("p", { className: "small", textContent: `${t.name}: ${r.rows.toLocaleString("en")} rows, ${dl}-separated, decimal mark ${r.decimal ?? "not known (asked)"}.` })];
    const heads = r.columns.map((c, j) => {
      const h = r.header[j], col = t.cols[j];
      const role = sel(`Role of ${h}`, ROLES, col.role, (v) => setRole(t, j, v)); role.id = `imp-role-${j}`;
      const th = el("th", { scope: "col", className: "imp-head" }, el("span", { className: "sr", textContent: `Column ${h}, ` }), el("b", { textContent: h, "aria-hidden": "true" }), role,
        el("span", { className: "small mute imp-guess", textContent: col.auto ? `read as ${roleWords[col.role]}` : "" }), el("span", { className: "small imp-prof", textContent: profile(c, blind) }));
      if (!blind && r.numbers && c.numbers > 1 && !c.date_forms.length) th.append(strip(r.numbers[j], `${h}: ${c.numbers} numbers in row order`));
      return th;
    });
    const tbl = el("table", { className: "imp-rows imp-grid" }, el("caption", { className: "sr", textContent: blind ? "The columns as read; rows hidden while values are hidden" : "The first rows as read, with each column's role" }), el("thead", {}, el("tr", {}, ...heads)));
    if (!blind && r.head) tbl.append(el("tbody", {}, ...r.head.map((row) => el("tr", {}, ...row.map((c) => el("td", { textContent: c == null ? "" : String(c) }))))));
    kids.push(el("div", { className: "imp-scroll" }, tbl));
    if (blind || !r.head) kids.push(el("p", { className: "mute small", textContent: "The rows are hidden while values are hidden; counts and forms show." }));
    for (const n of r.notes) kids.push(el("p", { className: "mute small", textContent: n }));
    return el("section", { className: "imp-left", "aria-label": "The table as read" }, ...kids);
  }
  function setRole(t, j, v) {
    const c = t.cols[j], h = t.read.header;
    c.auto = false; if (v === "time" || v === "zone") t.cols.forEach((x) => { if (x.role === v) x.role = "ignore"; });
    if (v === "place") t.place = { ...t.place, mode: "column", column: h[j] };
    c.role = v; if (v === "time") t.form = t.read.columns[j].date_forms.length === 1 ? t.read.columns[j].date_forms[0] : "";
    render(); document.getElementById(`imp-role-${j}`)?.focus();
  }
  function strip(vals, label) {
    const NS = "http://www.w3.org/2000/svg", W = 320, H = 36, got = vals.filter((v) => v != null);
    const [lo, hi] = extent(got), step = Math.max(1, Math.floor(vals.length / W));
    const pts = [];
    for (let i = 0; i < vals.length; i += step) if (vals[i] != null) pts.push(`${((i / Math.max(1, vals.length - 1)) * W).toFixed(1)},${(H - 2 - ((vals[i] - lo) / (hi - lo || 1)) * (H - 4)).toFixed(1)}`);
    const svg = document.createElementNS(NS, "svg"); svg.setAttribute("viewBox", `0 0 ${W} ${H}`); svg.setAttribute("class", "imp-strip"); svg.setAttribute("role", "img"); svg.setAttribute("aria-label", label);
    const pl = document.createElementNS(NS, "polyline"); pl.setAttribute("points", pts.join(" ")); svg.append(pl); return svg;
  }

  // ---- Right: the answers.
  function right(t) {
    const r = t.read, h = r.header, kids = [];
    if (!r.decimal) kids.push(el("fieldset", {}, el("legend", { textContent: "The decimal mark" }), sel("The comma in the numbers", [["", "choose"], ["comma", "the comma is the decimal mark (2,5)"], ["point", "the comma separates thousands (1,500)"]], "", (v) => { if (v) { t.decimal = v; readTable(t); render(); } })));
    if (!r.decimal) kids[0].querySelector("select").id = "imp-decimal";
    const cols = el("fieldset", {}, el("legend", { textContent: "Columns" }));
    t.cols.forEach((c, j) => {
      // The role is chosen in the grid's header; here, what that role needs.
      if (c.role === "ignore" || c.role === "place") return;
      const row = el("div", { className: "imp-ans" }, el("span", { className: "imp-name", textContent: `${h[j]}, ${roleWords[c.role]}` }));
      if (c.role === "time") {
        const forms = r.columns[j].date_forms;
        if (forms.length > 1) { const f = sel(`Date form of ${h[j]}`, [["", "which comes first?"], ...forms.map((x) => [x, FORMS[x] || x])], t.form, (v) => { t.form = v; render(); }); f.id = "imp-form"; row.append(f); }
        else if (forms.length === 1) row.append(el("span", { className: "small mute", textContent: FORMS[forms[0]] || forms[0] }));
        else if (counted(t, j)) {
          const from = box(`The year ${h[j]} counts from`, t.from, (v) => { t.from = v.trim(); }, { placeholder: "start year", id: "imp-from", inputMode: "numeric" });
          row.append(el("label", { className: "small" }, "a count of ", sel(`What ${h[j]} counts`, UNITS, t.unit, (v) => { t.unit = v; }), " from ", from),
            el("span", { className: "small mute", textContent: `${h[j]} 0 is 1 January of that year; the piece's labels show those years` }));
        }
        else row.append(el("span", { className: "small", textContent: "not dates or numbers: choose another column" }));
        row.append(sel(`What a time in ${h[j]} marks`, STAMPS, t.stamp, (v) => (t.stamp = v)));
        if (r.columns[j].has_time && !t.cols.some((x) => x.role === "zone")) row.append(sel(`Time zone for times in ${h[j]} written without one`, ZONES, t.zone, (v) => (t.zone = v)));
      }
      if (c.role === "zone") {
        r.columns[j].common_texts.forEach(([k, n], i) => {
          const opts = [["", "which zone?"], ...ZONES.slice(1)];
          if (t.zones[k] && !opts.some(([v]) => v === t.zones[k])) opts.push([t.zones[k], `UTC${Number(t.zones[k]) < 0 ? "−" : "+"}${Math.abs(Number(t.zones[k])) / 60}`]);
          const z = sel(`Zone ${k} in ${h[j]}`, opts, t.zones[k] ?? "", (v) => { t.zones[k] = v; }); if (i === 0) z.id = `imp-zone-${j}`;
          row.append(el("label", { className: "small" }, `${k} (${n}×) is `, z));
        });
      }
      if (c.role === "categories") {
        // Labels, not amounts: no direction, units or statistic. Each label can be named.
        row.append(box(`Name for ${h[j]}`, c.name, (v) => (c.name = plain(v))));
        const labels = r.columns[j].labels;
        if (!labels.length) row.append(el("span", { className: "small", textContent: "more than 16 different labels: not categories" }));
        for (const [k, n] of labels) row.append(el("div", { className: "imp-text" }, el("span", { className: "small", textContent: `${JSON.stringify(k)} ${n}×` }),
          box(`What ${k} in ${h[j]} is called`, c.catNames[k] ?? "", (v) => (c.catNames[k] = v), { placeholder: `called ${k}` })));
        if (r.columns[j].empty) row.append(el("span", { className: "small mute", textContent: `${r.columns[j].empty} empty: no label` }));
        if (repeats(t)) row.append(el("label", { className: "small" }, "rows that share a time ", sel(`Rows that share a time: ${h[j]}`, [["", "must have one label"], ["count", "become a count of each label"]], c.catCount ? "count" : "", (v) => { c.catCount = v === "count"; })));
      }
      if (c.role === "codes") row.append(sel(`The value ${h[j]} gives codes for`, [["", "which value?"], ...t.cols.map((x, k) => [x, k]).filter(([x]) => x.role === "value").map(([, k]) => [h[k], h[k]])], c.codesFor, (v) => (c.codesFor = v)));
      if (c.role === "value") {
        const way = sel(`A larger number in ${h[j]} is`, WAYS, c.way, (v) => { c.way = v; render(); }); way.id = `imp-way-${j}`;
        row.append(box(`Name for ${h[j]}`, c.name, (v) => (c.name = plain(v))), box(`Units of ${h[j]}`, c.units, (v) => (c.units = v.trim()), { placeholder: "units" }),
          ...(c.combine ? [] : [sel(`What each value in ${h[j]} is`, STATS, c.stat, (v) => (c.stat = v))]), el("label", { className: "small" }, "a larger number is ", way));
        if (repeats(t)) {
          const cb = sel(`Rows that share a time: ${h[j]} as`, t.place.mode === "one" ? COMBINE : [["", "not combined"], ...COMBINE.slice(1)], c.combine, (v) => { c.combine = v; render(); }); cb.id = `imp-comb-${j}`;
          row.append(el("label", { className: "small" }, "rows that share a time become ", cb));
        }
        const pc = r.columns[j];
        // Texts in a value column: gaps unless named a flag, and counted in the source.
        if (pc.texts) {
          const og = el("input", { type: "checkbox", checked: c.otherGap }); og.id = `imp-other-${j}`;
          og.addEventListener("change", () => { c.otherGap = og.checked; render(); });
          row.append(el("label", { className: "small" }, og, ` Other texts are gaps (${pc.texts.toLocaleString("en")} text${pc.texts === 1 ? "" : "s"} in ${h[j]})`));
        }
        // While values are hidden no cell's text shows: the texts are named once values show (H).
        if (deps.blind() && pc.texts && !c.otherGap) row.append(el("span", { className: "small", textContent: `Show values (H) to name each text in ${h[j]}, or keep other texts as gaps.` }));
        for (const [k, n] of deps.blind() ? [] : pc.common_texts) {
          const x = (c.texts[k] ??= { as: "", meaning: "", value: "" });
          const line = el("div", { className: "imp-text" }, el("span", { className: "small", textContent: `${JSON.stringify(k)} ${n}×` }),
            sel(`What ${k} in ${h[j]} is`, [["", c.otherGap ? "a gap, as other texts" : "choose: a gap or a flag"], ["gap", "a gap"], ["flag", "a flag"]], x.as, (v) => { x.as = v; render(); }));
          if (x.as === "flag") line.append(box(`Meaning of ${k}`, x.meaning, (v) => (x.meaning = v), { placeholder: "meaning (trace)" }), box(`Value ${k} stands for`, x.value, (v) => (x.value = v), { placeholder: "value, or none" }));
          row.append(line);
        }
        for (const code of pc.codes || []) {
          const on = c.missing.includes(code);
          const cb = el("input", { type: "checkbox", checked: on }); cb.addEventListener("change", () => { c.missing = cb.checked ? [...c.missing, code] : c.missing.filter((y) => y !== code); });
          row.append(el("label", { className: "small" }, cb, ` ${code} means no value`));
        }
      }
      cols.append(row);
    });
    kids.push(cols);
    const qs = r.questions.filter((q) => !/decimal mark|day first or month first/.test(q));
    if (qs.length) kids.push(el("section", { "aria-label": "Questions" }, el("h3", { textContent: "The reader asks" }), el("ul", {}, ...qs.map((q) => el("li", { className: "small", textContent: q })))));
    const pl = el("fieldset", {}, el("legend", { textContent: "Place" }),
      sel("Place", [["one", "one place for the table"], ["column", "a place column"]], t.place.mode, (v) => { t.place.mode = v; render(); }));
    if (t.place.mode === "column") { const s = sel("The place column", [["", "which column?"], ...h.map((x) => [x, x])], t.place.column, (v) => { t.place.column = v; const j = h.indexOf(v); if (j >= 0) t.cols[j].role = "place"; render(); }); s.id = "imp-placecol"; pl.append(s); }
    else pl.append(box("Place name", t.place.name, (v) => (t.place.name = v), { placeholder: "name, or not given" }), box("Latitude", t.place.lat, (v) => (t.place.lat = v), { placeholder: "lat", id: "imp-lat", inputMode: "decimal" }), box("Longitude", t.place.lon, (v) => (t.place.lon = v), { placeholder: "lon (west is minus)", inputMode: "decimal" }));
    kids.push(pl, el("fieldset", {}, el("legend", { textContent: "Licence and credit" }),
      box("Licence", t.licence, (v) => (t.licence = v), { placeholder: "not stated" }), box("Credit", t.credit, (v) => (t.credit = v), { placeholder: "who made the data" }), box("Address", t.address, (v) => (t.address = v), { placeholder: "a link, if any" }),
      el("p", { className: "mute small", textContent: "Not stated is allowed: the roll and the WAV then say no licence was given." })));
    return el("section", { className: "imp-right", "aria-label": "Your answers" }, ...kids);
  }

  function render() {
    // A control that redraws the pane (a checkbox, a menu) keeps the focus: found again by its id.
    const fid = D.contains(document.activeElement) ? document.activeElement.id : "";
    const body = D.querySelector("#imp-body"), tabs = D.querySelector("#imp-tabs");
    tabs.replaceChildren(...T.map((t, k) => {
      const b = el("button", { type: "button", textContent: t.name, "aria-pressed": String(k === cur) }); b.addEventListener("click", () => { cur = k; render(); });
      // A table picked by mistake, or replaced by a better copy: removed here, nothing else changes.
      const x = el("button", { type: "button", className: "imp-drop", textContent: "×", "aria-label": `Remove ${t.name}`, title: `Remove ${t.name} from this import` });
      x.addEventListener("click", () => { T.splice(k, 1); cur = Math.min(cur, Math.max(0, T.length - 1)); msg(`${t.name} removed.`); render(); });
      return el("span", { className: "imp-tab" }, b, x);
    }));
    if (!T.length) { body.replaceChildren(el("p", { className: "mute", textContent: "Pick one or more CSV or TSV tables. Each becomes its own source; nothing leaves this machine." })); return; }
    const t = T[cur];
    // Values hidden or shown since it was read: read again, so the engine decides what shows.
    if (t.readBlind !== deps.blind()) { readTable(t); t.readBlind = deps.blind(); }
    body.replaceChildren(left(t), right(t));
    D.querySelector("#imp-hear").disabled = false;
    if (fid && !D.contains(document.activeElement)) D.querySelector(`#${CSS.escape(fid)}`)?.focus();
  }

  // ---- Hear: each value column, plain, the whole record pressed into 8 seconds.
  let hearing = null;
  async function hear() {
    if (hearing) { hearing.stop(); return; }
    const t = T[cur];
    if (!t) return;
    if (deps.blind() || !t.read.numbers) { msg("Hearing needs the values: show them (H), then Hear."); return; }
    const cols = t.cols.map((c, j) => [c, j]).filter(([c]) => c.role === "value");
    if (!cols.length) { msg("Choose a value column to hear."); return; }
    const ctx = deps.ctx(), g = ctx.createGain(); g.gain.value = 0; g.connect(ctx.destination);
    const o = ctx.createOscillator(); o.type = "sine"; o.connect(g); let t0 = ctx.currentTime + 0.1;
    const said = [];
    for (const [c, j] of cols) {
      const v = t.read.numbers[j], got = v.filter((x) => x != null), [lo, hi] = extent(got), n = Math.min(v.length, 200), dt = 8 / n;
      const flip = c.way === "down" ? -1 : 1;
      for (let k = 0; k < n; k++) {
        const x = v[Math.floor((k / n) * v.length)], at = t0 + k * dt;
        if (x == null) { g.gain.setValueAtTime(0, at); continue; }
        const f = (x - lo) / (hi - lo || 1), u = flip > 0 ? f : 1 - f;
        o.frequency.setValueAtTime(440 * 2 ** ((48 + u * 36 - 69) / 12), at); g.gain.setValueAtTime(0.12, at);
      }
      g.gain.setValueAtTime(0, t0 + 8); said.push(`${t.read.header[j]}${c.way === "down" ? " (higher pitch is less)" : ""}`); t0 += 8.5;
    }
    o.start(); o.stop(t0);
    const btn = D.querySelector("#imp-hear"); btn.textContent = "Stop"; btn.setAttribute("aria-pressed", "true");
    msg(`Hearing ${said.join(", then ")}: 8 seconds each, higher pitch for a larger number.`);
    hearing = { stop: () => { try { o.stop(); } catch (_) { /* stopped */ } } };
    o.onended = () => { hearing = null; btn.textContent = "Hear"; btn.setAttribute("aria-pressed", "false"); };
  }

  // ---- Accept: every question answered, then the engine converts each table, then they open.
  async function accept() {
    msg("");
    if (!T.length) { msg("Pick a table first."); return; }
    const need = T.flatMap((t) => open(t));
    if (need.length) {
      const first = need[0], k = T.findIndex((t) => first.words.startsWith(`${t.name}:`));
      if (k !== cur) { cur = k; render(); }
      msg(`Still to answer (${need.length}): ${need.map((x) => x.words).join("; ")}.`);
      D.querySelector(`#${first.id}`)?.focus();
      return;
    }
    const files = [];
    for (const t of T) {
      try { const a = answers(t); files.push({ name: `${t.id}.src.json`, text: JSON.stringify(deps.run("table.source", { text: t.text, answers: a }).source), answers: a, table: { name: t.name, text: t.text } }); }
      catch (e) { if (T[cur] !== t) { cur = T.indexOf(t); render(); } msg(`${t.name}: ${e.message}`); return; }
    }
    if (await deps.open(files)) { D.close(); T = []; deps.imported(files); }
    else msg("Not opened: the message at the foot of the page says why.");
  }

  D.querySelector("#imp-file").addEventListener("change", (e) => { addFiles([...e.target.files]); e.target.value = ""; });
  D.querySelector("#imp-add").addEventListener("click", () => D.querySelector("#imp-file").click());
  D.querySelector("#imp-hear").addEventListener("click", () => hear());
  D.querySelector("#imp-accept").addEventListener("click", () => accept());
  D.querySelector("#imp-cancel").addEventListener("click", () => D.close());
  D.addEventListener("close", () => hearing?.stop());
  return {
    show: () => { msg(""); render(); D.showModal(); },
    // Test hooks: the same paths a person takes.
    add: (name, text) => addFiles([{ name, size: text.length, text: async () => text }]),
    drop: (k) => D.querySelectorAll(".imp-drop")[k]?.click(),
    state: () => T.map((t) => ({ name: t.name, cols: t.cols, form: t.form, unit: t.unit, from: t.from, zones: t.zones, read: { decimal: t.read.decimal, questions: t.read.questions, header: t.read.header, head: !!t.read.head } })),
    set: (fn) => { fn(T[cur]); render(); },
    need: () => T.flatMap((t) => open(t)).map((x) => x.words),
    accept, msg: () => D.querySelector("#imp-msg").textContent,
  };
}
