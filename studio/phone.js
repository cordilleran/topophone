// The studio on a phone: one panel at a time, chosen from four buttons at the foot. It only shows
// and hides what studio.js draws.
import { PHONE as MQ } from "./phone_query.js";
const $ = (id) => document.getElementById(id);
const PANELS = ["data", "tracks", "sound", "more"], at = {};
let PH = "tracks", MORE = "composer", SUB = "lanes", ZOOM = 1;
const panels = document.querySelector(".panels");
function show(p) {
  if (!MQ.matches || !PANELS.includes(p)) return;
  at[PH] = panels.scrollTop; PH = p;
  document.body.dataset.ph = p;
  for (const b of $("phnav").children) b.setAttribute("aria-current", String(b.dataset.ph === p));
  $("phmore").hidden = $("phpack").hidden = p !== "more"; $("phsub").hidden = p !== "tracks"; sub(SUB, true);
  for (const b of $("phmore").children) b.setAttribute("aria-pressed", String(b.dataset.tab === MORE));
  $(`tab-${p === "more" ? MORE : "studio"}`).click();
  panels.scrollTop = at[p] || 0;
  window.dispatchEvent(new Event("resize")); // the charts take the width they now have
}
// Tracks shows the lanes or one of the bottom panes.
function sub(k, quiet) {
  SUB = k; document.body.dataset.sub = k;
  for (const b of $("phsub").children) if (b.dataset.sub) b.setAttribute("aria-pressed", String(b.dataset.sub === k));
  $("phzoom").hidden = k !== "lanes";
  if (quiet) return;
  if (k !== "lanes" && $(`pt-${k}`).getAttribute("aria-selected") !== "true") $(`pt-${k}`).click();
  panels.scrollTop = 0; window.dispatchEvent(new Event("resize"));
}
// On a phone the pack (its menu opens, saves and imports) lives in the Sources panel, not the header.
const PACK = $("packpick"), PACK_AT = PACK.nextElementSibling;
function apply() {
  $("phnav").hidden = !MQ.matches;
  if (MQ.matches) $("phpack").append(PACK); else PACK_AT.before(PACK);
  if (MQ.matches) show(PH);
  else { $("phmore").hidden = $("phpack").hidden = true; $("phsub").hidden = true; delete document.body.dataset.ph; delete document.body.dataset.sub; tipOff(); }
}
for (const b of $("phnav").children) b.addEventListener("click", () => { if (b.dataset.ph !== PH) show(b.dataset.ph); });
for (const b of $("phmore").children) b.addEventListener("click", () => { MORE = b.dataset.tab; show("more"); });
for (const b of $("phsub").children) if (b.dataset.sub) b.addEventListener("click", () => sub(b.dataset.sub));
$("phzoom").addEventListener("click", () => {
  ZOOM = { 1: 3, 3: 8, 8: 1 }[ZOOM]; $("lanes").style.setProperty("--zoom", ZOOM); $("phzoom").textContent = `${ZOOM}×`;
  $("phzoom").setAttribute("aria-label", `Zoom the lanes: ${ZOOM} times`); follow(true);
});
// Zoomed in, the lanes follow the playhead, unless a finger is on them.
let held = 0;
$("lanes").addEventListener("pointerdown", () => (held = Date.now()));
$("lanes").addEventListener("scroll", () => { if (Date.now() - held < 1500) held = Date.now(); });
function follow(now) {
  const x = parseFloat(document.querySelector(".lane .head")?.style.left), L = $("lanes");
  if (!(ZOOM > 1) || !MQ.matches || !Number.isFinite(x) || (!now && Date.now() - held < 4000)) return;
  const at = (x / 100) * L.scrollWidth;
  if (now || at < L.scrollLeft || at > L.scrollLeft + L.clientWidth * 0.9) L.scrollLeft = at - L.clientWidth * 0.1;
}
setInterval(() => { if ($("play").classList.contains("on") && PH === "tracks" && SUB === "lanes") follow(false); }, 250);
// Nothing moves the panels until a first press: the page chooses its saved pane as it opens.
let pressed = false;
for (const ev of ["click", "keydown"]) document.addEventListener(ev, (e) => { if (e.isTrusted || window.__studio?.ready) pressed = true; }, true);
// A pane opened from elsewhere (a drum or drone chip, Harmony) is shown.
new MutationObserver((l) => { if (!MQ.matches || !pressed || !window.__studio?.ready) return; for (const m of l) { const t = m.target; if (t.getAttribute("aria-selected") === "true" && m.oldValue !== "true" && !$("panel-studio").hidden) { const k = t.id.slice(3); if (PH !== "tracks") show("tracks"); if (SUB !== k) sub(k); } } })
  .observe($("panetabs"), { subtree: true, attributes: true, attributeFilter: ["aria-selected"], attributeOldValue: true });
// A chip whose pane is already the chosen one changes nothing above: show it all the same.
document.addEventListener("click", (e) => { const c = MQ.matches && e.target.closest?.(".vchip"); if (c && !c.hasAttribute("aria-haspopup")) sub(document.querySelector("#panetabs [aria-selected=true]").id.slice(3)); });
// Tips: a control's title, when a pen or a mouse rests on it, or a finger holds it.
const tip = $("phtip"); let tipT = null, swallow = false;
function tipOff() { clearTimeout(tipT); tip.hidden = true; }
function tipOn(n) {
  const words = n.title || n.getAttribute("aria-label"); if (!words) return;
  const name = n.matches("button") && n.title && !n.title.toLowerCase().startsWith((n.textContent || "").trim().toLowerCase()) ? (n.textContent || "").trim() : "";
  tip.textContent = name.length > 2 && name.length < 24 ? `${name}: ${n.title}` : words;
  tip.hidden = false;
  const r = n.getBoundingClientRect(), t = tip.getBoundingClientRect();
  tip.style.left = `${Math.max(8, Math.min(innerWidth - t.width - 8, r.left + r.width / 2 - t.width / 2))}px`;
  tip.style.top = `${r.bottom + t.height + 12 < innerHeight ? r.bottom + 6 : Math.max(8, r.top - t.height - 6)}px`;
}
const tipped = (e) => MQ.matches && e.target.closest?.("button, [title]");
document.addEventListener("pointerover", (e) => { const n = tipped(e); if (e.pointerType === "touch") return; tipOff(); if (n) tipT = setTimeout(() => tipOn(n), 400); });
document.addEventListener("pointerdown", (e) => { const n = tipped(e); tipOff(); swallow = false; if (e.pointerType === "touch" && n?.matches("button")) tipT = setTimeout(() => { swallow = true; tipOn(n); }, 550); });
for (const ev of ["pointerup", "pointercancel"]) document.addEventListener(ev, (e) => { if (e.pointerType !== "touch") return; clearTimeout(tipT); if (swallow) tipT = setTimeout(tipOff, 1800); });
document.addEventListener("scroll", tipOff, true);
// A hold that showed a tip does not also press the button.
document.addEventListener("click", (e) => { if (swallow) { swallow = false; e.preventDefault(); e.stopImmediatePropagation(); } }, true);
document.addEventListener("contextmenu", (e) => { if (MQ.matches && e.target.closest?.("button")) e.preventDefault(); });
// Controls whose result is in another panel take you there.
document.addEventListener("click", (e) => {
  if (!MQ.matches) return;
  if (e.target.closest?.(".keypill")) show("sound");
  else if (e.target.closest?.("#guidebtn") && PH !== "tracks") show("tracks");
});
// Two taps on a track's name rename it: the Sound panel, its name box focused.
document.addEventListener("sg:renametrack", () => {
  if (!MQ.matches) return;
  show("sound"); const b = $("trackname"); if (b) { b.focus(); b.select(); }
});
MQ.addEventListener("change", apply);
// studio.js starts with the pack; the panels can be chosen before it is ready.
apply();
