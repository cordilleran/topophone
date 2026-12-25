// The in-page half of test_inspector.py: it reads what the Inspector and EDA's Table show, and drives
// their controls. It judges nothing; the Python half compares with the take and the engine.
const S = window.__studio;
const $ = (id) => document.getElementById(id);
const panel = () => $("panel-inspector");
const text = (n) => (n ? n.textContent.trim() : "");
const rows = () => [...panel().querySelectorAll("tr[data-path]")];
const row = (path) => rows().find((r) => r.dataset.path === path);
const control = (path) => row(path)?.querySelector("td.ival input, td.ival select, td.ival textarea");
const ids = (s) => (s || "").split(/\s+/).filter(Boolean).map((i) => $(i));
// The accessible name, by the ways a native control gets one.
function nameOf(c) {
  const by = ids(c.getAttribute("aria-labelledby")).map(text).join(" ");
  return by || c.getAttribute("aria-label") || [...(c.labels || [])].map(text).join(" ") || c.title || "";
}
function describe(path) {
  const r = row(path); if (!r) return null;
  const c = control(path), val = r.querySelector("td.ival"), copy = val?.cloneNode(true);
  copy?.querySelectorAll(".iwhy, .irefused, datalist, button").forEach((n) => n.remove());
  const d = r.querySelector("td.ival .irefused") || r.querySelector(".irefused");
  const th = r.querySelector("th[scope=row]");
  return {
    path: r.dataset.path, hidden: r.hidden, part: r.closest("section[data-part]")?.dataset.part ?? null,
    th: th ? text(th) : null, ipath: r.querySelector("td.ipath") ? text(r.querySelector("td.ipath")) : null,
    text: copy ? text(copy) : null, why: text(r.querySelector(".iwhy")), refused: text(d),
    summary: text(r.closest("details")?.querySelector(":scope > summary")),
    table: [...panel().querySelectorAll("table")].indexOf(r.closest("table")),
    ctl: c && {
      tag: c.tagName.toLowerCase(), type: c.type, value: c.value, checked: !!c.checked, min: c.getAttribute("min"), max: c.getAttribute("max"), step: c.getAttribute("step"),
      options: c.tagName === "SELECT" ? [...c.options].map((o) => [o.value, o.textContent]) : null,
      list: c.list ? [...c.list.options].map((o) => o.value) : null, name: nameOf(c),
      // Tied to the refusal's words when they are there.
      tied: !!d && ids(c.getAttribute("aria-describedby")).includes(d),
    },
  };
}
const openAll = (path) => { for (let n = row(path); n && n !== panel(); n = n.parentElement) if (n.tagName === "DETAILS") n.open = true; };
const frames = () => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(() => r())));
window.__ti = {
  all: () => rows().map((r) => describe(r.dataset.path)),
  one: describe,
  sections: () => [...panel().querySelectorAll("section[data-part]")].map((s) => ({ part: s.dataset.part, h3: text(s.querySelector("h3")), hidden: s.hidden,
    rows: s.querySelectorAll("tr[data-path]").length, shown: [...s.querySelectorAll("tr[data-path]")].filter((r) => !r.hidden).length })),
  heads: () => [...panel().querySelectorAll("table")].map((t) => [...t.querySelectorAll("thead th")].map(text)),
  details: () => [...panel().querySelectorAll("details")].map((d) => ({ summary: text(d.querySelector(":scope > summary")), open: d.open, hidden: d.hidden,
    rows: d.querySelectorAll("tr[data-path]").length, shown: [...d.querySelectorAll("tr[data-path]")].filter((r) => !r.hidden).length, first: d.querySelector("tr[data-path]")?.dataset.path ?? null })),
  setOpen: (k, open) => { panel().querySelectorAll("details")[k].open = open; },
  openAll,
  // Puts a value in the row's control as a person's commit does, then lets the page settle.
  set: async (path, value) => {
    const c = control(path);
    if (!c) return "no control";
    window.__ti.node = c;
    if (c.type === "checkbox") { if (c.checked !== value) c.click(); }
    else {
      if (c.tagName === "SELECT" && ![...c.options].some((o) => o.value === value)) return "no option";
      c.value = value; c.dispatchEvent(new Event("input", { bubbles: true })); c.dispatchEvent(new Event("change", { bubbles: true }));
    }
    await frames();
    return "ok";
  },
  // Was the control kept (patched), not drawn again, since set()?
  same: (path) => control(path) === window.__ti.node,
  focus: (path) => { openAll(path); const c = control(path); c.focus(); return document.activeElement === c; },
  // What Tab from the row's control should reach: the next shown, enabled, tabbable thing.
  expectNext: (path) => {
    const all = [...document.querySelectorAll("a[href], button, input, select, textarea, summary, [tabindex]")].filter((n) => !n.disabled && n.tabIndex >= 0 && n.getClientRects().length);
    window.__ti.next = all[all.indexOf(control(path)) + 1] || null;
    return !!window.__ti.next;
  },
  atNext: () => document.activeElement === window.__ti.next,
  active: () => { const a = document.activeElement; return { body: a === document.body, tag: a?.tagName, path: a?.closest("tr[data-path]")?.dataset.path ?? null, inPanel: !!panel()?.contains(a) }; },
  search: (q) => { const i = $("inspsearch"); i.value = q; i.dispatchEvent(new Event("input", { bubbles: true })); },
  // The element details of a list: its "Show in studio" buttons (each belongs to its nearest details).
  shows: () => [...panel().querySelectorAll("button")].filter((b) => text(b) === "Show in studio").map((b, k) => ({ k, path: b.closest("details")?.querySelector("tr[data-path]")?.dataset.path ?? null, summary: text(b.closest("details")?.querySelector(":scope > summary")) })),
  show: async (k) => {
    const b = [...panel().querySelectorAll("button")].filter((x) => text(x) === "Show in studio")[k];
    for (let n = b; n && n !== panel(); n = n.parentElement) if (n.tagName === "DETAILS") n.open = true;
    b.click(); await frames();
    const a = document.activeElement;
    // The focused control's name, or the words of the nearest row or card that holds it.
    let words = `${a?.getAttribute("aria-label") || ""} ${a?.title || ""} ${text(a)}`;
    for (let n = a?.parentElement, k2 = 0; n && k2 < 3 && !["tracks", "layers"].includes(n.id); n = n.parentElement, k2++) words += ` ${text(n)} ${n.getAttribute("aria-label") || ""}`;
    return { in: a?.closest("#tracks") ? "tracks" : a?.closest("#layers") ? "layers" : null, words };
  },
  // ---- EDA's Table ----
  openTable: async () => {
    document.querySelector(".popover .pclose")?.click();
    const b = $("edatable"); if (!b) return false;
    b.click(); await frames(); return !!document.querySelector(".popover table");
  },
  closeTable: () => document.querySelector(".popover .pclose")?.click(),
  table: () => {
    const t = document.querySelector(".popover table");
    return {
      heads: [...t.querySelectorAll("thead th")].map((th) => ({ scope: th.scope, button: text(th.querySelector("button.edasort")), sum: text(th.querySelector(".edasum")), sort: th.getAttribute("aria-sort"), under: !!(th.querySelector("button.edasort") && th.querySelector(".edasum") && (th.querySelector("button.edasort").compareDocumentPosition(th.querySelector(".edasum")) & Node.DOCUMENT_POSITION_FOLLOWING)) })),
      rows: [...t.querySelectorAll("tbody tr")].map((r) => [r.dataset.step ?? null, text(r.querySelector("th")), [...r.querySelectorAll("td")].map(text)]),
    };
  },
  press: async (col) => {
    const b = document.querySelectorAll(".popover table thead th")[col].querySelector("button.edasort");
    const live = $("live"); live.textContent = "";
    b.focus(); b.click();
    for (let t = 0; t < 40 && !live.textContent; t++) await new Promise((r) => setTimeout(r, 25));
    await frames();
    return { focus: document.activeElement === b && b.isConnected, said: live.textContent };
  },
  // The Table's field and the one it is measured from, by the studio's own rule, written again here.
  fieldOf: (tid) => {
    const p = S.plan(), tr = p.tracks.find((t) => t.id === tid), e = tr.emitter;
    const f = tr.layer || e.gate || e.field || (e.type === "kernel" && e.kernel === "field_noise" ? e.params?.level?.bind?.field || e.params?.bright?.bind?.field || e.params?.pan?.bind?.field : null);
    const lay = tr.layer ? (p.layers || []).find((l) => l.id === tr.layer) : null;
    return [f || null, lay && lay.of && (lay.steps || []).length ? lay.of : null];
  },
  // The field's values as the Table's columns should hold them, each with its printed form.
  columns: async (f, of) => {
    const { fmtAxis } = await import(new URL("line_chart.js", location.href).href);
    const v = S.fieldValues(f); let w = null;
    if (of) { try { w = S.fieldValues(of); } catch (_) { /* not a field */ } }
    const at = w && new Map(w.labels.map((l, k) => [l, k])), by = w && new Map(w.rows.map((r, i) => [r.voice ?? i, r]));
    const cols = [];
    v.rows.forEach((r, i) => {
      cols.push(r.values);
      if (w) { const s = by.get(r.voice ?? i) || (w.rows.length === 1 ? w.rows[0] : null); cols.push(v.labels.map((l) => { const k = at.get(l); return s && k != null ? s.values[k] : null; })); }
    });
    return { labels: v.labels, cols, printed: cols.map((c) => c.map((x) => (x == null ? "gap" : fmtAxis(x)))) };
  },
};
return true;
