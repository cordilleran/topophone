// ---- Folds: the side columns' cards fold to a coloured headline bar -------------------------
// A card says it folds where it is made: `data-fold` (its key, stable across renders) on a box
// whose first child is its h2 or h3. This module turns that heading into a button, hides the
// rest of the card when folded, and colours the bar by family (FAM). It watches the left column
// and the dock, so a re-render of any card keeps its fold without a call from the renderer.
// Narrow dock: each card opens and folds on its own. Wide (D): the console, the dock across the
// studio with one column per family, every card open unless folded there (remembered apart).
// Phone (phone_query.js): one card open at a time in each column, since a phone has no room to
// set two side by side; opening one folds the one that was open, and its bar comes to the top.
// What is open is a way of looking, kept in this browser (sg.studio.fold), never in the take.
import { el } from "./studio_ui.js";
import { $, say } from "./studio_state.js";
import { PHONE } from "./phone_query.js";

// The family of each card, by its key: the colour of its bar and its column in the console.
const FAM = {
  play: ["voice", "held-note", "moves-with", "drone-pitch", "ch-degree", "drum-tuning", "key", "chords", "presets", "levels"],
  when: ["rhythm", "timing", "articulation", "fader-pace", "ends", "drum-decay", "drum-chance"],
  tone: ["ch-velocity", "ch-level", "ch-bright", "drum-accent", "percentiles"],
  over: ["fader-fade", "fader-bright", "fader-mix"],
  space: ["spacing", "pan"],
  scope: ["region"],
};
const FAM_OF = Object.fromEntries(Object.entries(FAM).flatMap(([f, ks]) => ks.map((k) => [k, f])));
// The console's column headings, per dock section; a region card joins the first column.
const COLS = {
  sound: [["play", "Instrument and pitch"], ["when", "Time and rhythm"], ["tone", "Each note's tone"], ["over", "Over the take"], ["space", "Space"]],
  harmony: [["play", "Key and chords"]],
  transform: [["play", "Shape and levels"], ["tone", "Which values sound"], ["when", "Pace and ends"], ["over", "The whole mix"]],
};
// Open at first, before any fold is touched: a working pair in Sound, the first card elsewhere.
const FIRST = { sound: ["voice", "ch-degree", "region"], harmony: ["key"], transform: ["presets", "levels"] };
const BOXES = { transform: "ds-transform", sound: "sound", harmony: "harmony" };

const ST = (() => {
  const base = { left: {}, narrow: {}, wide: {}, phone: {} };
  try { return { ...base, ...JSON.parse(localStorage.getItem("sg.studio.fold") || "{}") }; } catch (_) { return base; }
})();
const save = () => { try { localStorage.setItem("sg.studio.fold", JSON.stringify(ST)); } catch (_) { /* private mode */ } };
let HOST = null, BUSY = false;

// Is this card open? Phone: the one card open in its column (the first until touched). Left: open
// unless folded. Dock: the narrow set (FIRST until touched), or in the console every card unless
// folded there.
function isOpen(where, key) {
  if (PHONE.matches) return (where in ST.phone ? ST.phone[where] : where === "left" ? "catalogue" : FIRST[where][0]) === key;
  if (where === "left") return ST.left[key] !== false;
  if (HOST.dock.wide) return !(ST.wide[where] || []).includes(key);
  return (ST.narrow[where] || FIRST[where] || []).includes(key);
}
function setOpen(where, keys, open) {
  if (PHONE.matches) {
    if (open) ST.phone[where] = keys[keys.length - 1];
    else if (keys.some((k) => isOpen(where, k))) ST.phone[where] = null;
    return save();
  }
  if (where === "left") { for (const k of keys) ST.left[k] = open; return save(); }
  const wide = HOST.dock.wide, list = new Set(wide ? ST.wide[where] || [] : ST.narrow[where] || FIRST[where] || []);
  // the wide list holds folded cards, the narrow list open ones
  for (const k of keys) { if (open !== wide) list.add(k); else list.delete(k); }
  (wide ? ST.wide : ST.narrow)[where] = [...list];
  save();
}

// The folded bar's summary: the choices made in the card, as their captions say them; a picker whose
// choice another one already says (data-nosum) is left out.
const summary = (card) => {
  const caps = [...card.querySelectorAll("[role=radiogroup]:not([data-nosum]) [aria-checked=true] .cap")].map((c) => c.textContent.trim()).filter(Boolean);
  const s = caps.slice(0, 2).join(" · ");
  return s.length > 30 ? `${s.slice(0, 29)}…` : s;
};

function dress(card, where, cards) {
  const key = card.dataset.fold, head = card.querySelector(":scope > h2, :scope > h3");
  if (!head) return;
  const open = isOpen(where, key);
  card.dataset.fam = FAM_OF[key] || (where === "left" ? key : "play");
  card.classList.add("fold");
  card.classList.toggle("folded", !open);
  if (!card.id) card.id = `fold-${where}-${key}`;
  let b = head.querySelector(":scope > .foldbtn");
  if (!b) {
    const name = head.textContent;
    // The heading's words (and what the renderer put beside them, Layers' count) move into the
    // button, so the heading's text and its name stay its words: the summary and the arrow are
    // drawn by CSS from data-sum (studio.css, .foldbtn::after), not read out.
    b = el("button", { type: "button", className: "foldbtn" }, el("span", { className: "ft", textContent: name.trim() }));
    const extra = [...head.childNodes].filter((n) => n.nodeType === 1);
    if (extra.length) b.querySelector(".ft").textContent = [...head.childNodes].filter((n) => n.nodeType === 3).map((n) => n.textContent).join("").trim();
    b.append(...extra);
    head.replaceChildren(b);
    b.addEventListener("click", (e) => toggle(where, key, e));
  }
  b.setAttribute("aria-expanded", String(open));
  b.setAttribute("aria-controls", card.id);
  b.title = PHONE.matches ? "Open this card; the one open folds" : where === "left" ? "Fold or open" : "Alt+click · Open this card alone. Shift+click · Open or fold every card";
  b.dataset.sum = open ? "" : summary(card);
  return cards && cards.push(card);
}

function toggle(where, key, e) {
  const keys = where === "left" ? [key] : [...$(BOXES[where]).querySelectorAll("[data-fold]")].map((c) => c.dataset.fold);
  const open = !isOpen(where, key), bar = e.currentTarget;
  if (PHONE.matches) setOpen(where, [key], open);
  else if (where !== "left" && e.shiftKey) setOpen(where, keys, keys.some((k) => !isOpen(where, k)));
  else if (where !== "left" && e.altKey) { setOpen(where, keys, false); setOpen(where, [key], true); }
  else setOpen(where, [key], open);
  sync();
  // on a phone the opened card comes to the top, below the dock's tabs (scroll-margin, studio.css)
  if (PHONE.matches && open) bar.closest("[data-fold]").scrollIntoView({ block: "start" });
  say(`${bar.querySelector(".ft").textContent} ${isOpen(where, key) ? "opened" : "folded"}`);
}

// The console: a column per family, made from the cards the renderer laid in its box; the
// narrow dock takes them back out, in the renderer's order.
function columns(where, cards) {
  const box = $(BOXES[where]);
  for (const g of box.querySelectorAll(":scope > .foldcols")) g.replaceWith(...[...g.querySelectorAll(":scope > .foldcol > [data-fold]")].sort((a, b) => a.dataset.at - b.dataset.at));
  if (!HOST.dock.wide || PHONE.matches || !cards.length) return;
  // Five columns need room: in a console under 1,300 px wide, Over the take joins the note's tone.
  const narrow = box.closest("aside").clientWidth < 1300;
  const colOf = (c) => { const f = narrow && c.dataset.fam === "over" ? "tone" : c.dataset.fam; return COLS[where].some(([g]) => g === f) ? f : COLS[where][0][0]; };
  const used = COLS[where].filter(([f]) => cards.some((c) => colOf(c) === f)).map(([f, w]) => [f, narrow && f === "tone" && cards.some((c) => c.dataset.fam === "over") ? "Tone, and over the take" : w]);
  if (used.length < 2) return; // one family: the cards stay as they are, full width
  cards.forEach((c, i) => { c.dataset.at = i; });
  const cols = new Map(used.map(([f, words]) => [f, el("div", { className: "foldcol", "data-fam": f }, el("p", { className: "foldcolh", textContent: words }))]));
  const grid = el("div", { className: `foldcols n${used.length}` }, ...cols.values());
  cards[0].before(grid); // in place first, then the cards move into it
  for (const c of cards) cols.get(colOf(c)).append(c);
}

export function sync() {
  if (!HOST || BUSY) return;
  BUSY = true;
  try {
    document.body.classList.add("folds");
    document.body.classList.toggle("foldone", PHONE.matches);
    for (const c of document.querySelectorAll("#panel-studio aside.left > [data-fold]")) dress(c, "left");
    for (const where of Object.keys(BOXES)) {
      const box = $(BOXES[where]);
      if (!box) continue;
      // cards the renderer put directly in the box, or in last time's columns
      const found = [...box.querySelectorAll(":scope > [data-fold], :scope > .foldcols > .foldcol > [data-fold]")];
      const cards = [];
      for (const c of found) dress(c, where, cards);
      columns(where, cards);
    }
    count();
  } finally { OBS.takeRecords(); BUSY = false; }
}
// How many cards are open in the dock's section, and one button for all of them.
function count() {
  const where = HOST.dock.sec, cards = [...($(BOXES[where])?.querySelectorAll("[data-fold]") || [])];
  let bar = $("foldbar");
  if (!bar) { bar = el("div", { id: "foldbar", className: "foldbar" }); $("docktabs").after(bar); }
  bar.hidden = PHONE.matches || cards.length < 2;
  const n = cards.filter((c) => !c.classList.contains("folded")).length, all = n < cards.length;
  const b = el("button", { type: "button", textContent: all ? "Open all" : "Fold all", title: `Shift+click on a card · ${all ? "Open" : "Fold"} every card in ${where}` });
  b.addEventListener("click", () => { setOpen(where, cards.map((c) => c.dataset.fold), all); sync(); say(all ? "Every card opened" : "Every card folded"); });
  bar.replaceChildren(el("span", { className: "mute small", textContent: `${n} of ${cards.length} open` }), b);
}
const OBS = new MutationObserver(() => { if (!BUSY) queueMicrotask(sync); });

// Called once, after the first render: `host.dock` is the dock's state (its section, wide or not).
export function initFolds(host) {
  HOST = host;
  for (const id of ["dock", "lay-h", "catalogue", "layers"]) { const n = $(id); if (n) OBS.observe(n, { childList: true, subtree: true }); }
  PHONE.addEventListener("change", sync);
  // Expand (D) changes no card, so the observer does not see it: the columns follow the click.
  $("dockwide").addEventListener("click", () => queueMicrotask(sync));
  // Escape leaves the console, unless a popover, the import pane or a list is open.
  document.addEventListener("keydown", (e) => {
    if (e.key !== "Escape" || e.defaultPrevented || !HOST.dock.wide || PHONE.matches || $("panel-studio").hidden) return;
    if ($("import").open || document.querySelector(".popover") || !$("keys").hidden || !$("log").hidden || !$("edits").hidden) return;
    e.preventDefault(); $("dockwide").click(); $("dockwide").focus();
  });
  sync();
}
// The test hook: what is open where, and the console's columns.
export const foldState = () => ({ on: document.body.classList.contains("folds"), one: PHONE.matches, wide: !!HOST?.dock.wide,
  cards: Object.fromEntries([["left", "#panel-studio aside.left"], ...Object.entries(BOXES).map(([k, v]) => [k, `#${v}`])].map(([k, sel]) => [k, [...document.querySelectorAll(`${sel} [data-fold]`)].map((c) => [c.dataset.fold, !c.classList.contains("folded"), c.dataset.fam])])),
  cols: [...document.querySelectorAll(".foldcols")].map((g) => g.children.length) });
