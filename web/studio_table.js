// The EDA pane's Table: the pane's numbers in a popover, each column head a button that sorts.
// Split from studio_tracks.js.

// ---- EDA table ---------------------------------------------------------------------------
import { el, fmtAxis, midOf, popover } from "./studio_ui.js";
import { say, S } from "./studio_state.js";

// What a column holds, under its head: how many of the table's rows have a value, then the range
// and middle of those. A newline, so the two lines stay apart in the text as on the page.
function summary(xs) {
  const fin = xs.filter((x) => x != null).sort((a, b) => a - b), gaps = xs.length - fin.length;
  const g = `${gaps} ${gaps === 1 ? "gap" : "gaps"}`;
  if (!fin.length) return `no values, ${g}`;
  return `${fin.length} ${fin.length === 1 ? "value" : "values"}, ${g}\n${fmtAxis(fin[0])} to ${fmtAxis(fin[fin.length - 1])}, median ${fmtAxis(midOf(fin))}`;
}

// The order of the rows: dir 1 low to high, -1 high to low, 0 as the steps come. xs null is the
// Step column. Gaps stay last whichever way the values run, and ties stay in step order.
function order(n, xs, dir) {
  const idx = Array.from({ length: n }, (_, k) => k);
  if (!dir) return idx;
  if (!xs) return dir > 0 ? idx : idx.reverse();
  return idx.sort((a, b) => {
    const x = xs[a], y = xs[b];
    if (x == null || y == null) return (x == null) - (y == null) || a - b;
    return dir * (x - y) || a - b;
  });
}

export function edaTable(anchor) {
  if (!S.EDA_DATA) return;
  const { f, v, names, units, src } = S.EDA_DATA, nm = (i) => names[i] || (v.rows.length === 1 ? "played" : `voice ${i + 1}`);
  // A lone series with no name of its own heads its two columns "played" and "measured".
  const measured = (i) => (!names[i] && v.rows.length === 1 ? "measured" : `${nm(i)}, measured`);
  // With a layer's source, each voice gets two columns: played, then measured.
  const cols = v.rows.flatMap((r, i) => [{ name: nm(i), xs: r.values }, ...(src ? [{ name: measured(i), xs: src.rows[i] }] : [])]);
  const t = el("table", { className: "edatab" }), tb = el("tbody"), rows = [], heads = [];
  let by = null, dir = 0;
  // The rows are moved, never rebuilt: a long take has thousands of them.
  const sort = (th, xs) => {
    dir = by !== th ? 1 : dir === 1 ? -1 : 0; by = dir ? th : null;
    for (const h of heads) h.setAttribute("aria-sort", h !== by ? "none" : dir > 0 ? "ascending" : "descending");
    const moved = document.createDocumentFragment();
    for (const k of order(rows.length, xs, dir)) moved.append(rows[k]);
    tb.append(moved);
    say(dir > 0 ? "Sorted low to high." : dir < 0 ? "Sorted high to low." : "Back in step order.");
  };
  // The head is named by its button alone, so a cell's column is not read out with its summary.
  const head = (name, xs) => {
    const n = heads.length, b = el("button", { type: "button", className: "edasort", id: `edasort${n}`, textContent: name });
    const th = el("th", { scope: "col", "aria-sort": "none", "aria-labelledby": b.id }, b);
    if (xs) { const s = el("div", { className: "edasum", id: `edasum${n}`, textContent: summary(v.labels.map((_, k) => xs[k])) }); b.setAttribute("aria-describedby", s.id); th.append(s); }
    b.addEventListener("click", () => sort(th, xs));
    heads.push(th); return th;
  };
  const cell = (x) => el("td", { className: "mono", textContent: x == null ? "gap" : fmtAxis(x) });
  t.append(el("caption", { textContent: `${f}${units ? ` (${units})` : ""}${src ? `, and ${src.of}${src.units ? ` (${src.units})` : ""} as measured` : ""}, ${v.labels.length} steps` }),
    el("thead", {}, el("tr", {}, head("Step", null), ...cols.map((c) => head(c.name, c.xs)))), tb);
  v.labels.forEach((lb, k) => { const tr = el("tr", { "data-step": String(k) }, el("th", { scope: "row", textContent: lb }), ...cols.map((c) => cell(c.xs[k]))); rows.push(tr); tb.append(tr); });
  popover(anchor, "EDA table", el("div", { className: "tabwrap", tabIndex: 0 }, t));
}
