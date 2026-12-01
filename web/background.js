// Playing on with the phone locked. A locked phone stops a page's live sound (Web Audio) within
// seconds (heard on an S25 in Firefox, with the mix sent through an audio element too), and leaves a
// media file playing. So Listen renders the take to a WAV, the same one Save sound writes, and plays it.
import { PHONE } from "./phone_query.js";
const $ = (id) => document.getElementById(id);
let url = null, lock = null, wanted = false, settling = null;
const au = () => $("listenau");
export const awake = {
  can: () => PHONE.matches && !!navigator.wakeLock, // needs a secure page (https or localhost)
  on: (() => { try { return localStorage.getItem("sg.studio.awake") === "1"; } catch (_) { return false; } })(),
  set(v) { this.on = v; try { localStorage.setItem("sg.studio.awake", v ? "1" : "0"); } catch (_) { /* private mode */ } keepAwake(wanted); },
};
// One request or release at a time, until the lock is as wanted: none is lost to a second request.
export function keepAwake(on) { wanted = on; settling ??= settle(); }
async function settle() {
  await null;
  try {
    for (;;) {
      const want = wanted && awake.on;
      if (want && !lock && !document.hidden && navigator.wakeLock) { const l = await navigator.wakeLock.request("screen"); lock = l; l.addEventListener("release", () => { if (lock === l) lock = null; }); }
      else if (!want && lock) { const l = lock; lock = null; await l.release(); }
      else break;
    }
  } catch (_) { /* refused: the screen goes off as usual */ } finally { settling = null; }
}
document.addEventListener("visibilitychange", () => { if (!document.hidden && wanted) keepAwake(true); });
export const listening = () => !!url && !au().paused;
export function pauseListening() { if (listening()) au().pause(); }
export function stale(on) { if (url) $("listenold").hidden = !on; }
export function closeListening() {
  au().pause(); au().removeAttribute("src"); au().load(); if (url) URL.revokeObjectURL(url); url = null;
  $("listenbar").hidden = true; if (navigator.mediaSession) navigator.mediaSession.metadata = null;
}
// Plays a WAV's bytes under its name. `onplay` runs whenever it starts, from the page or the lock screen.
export async function listen(w, meta, onplay) {
  if (url) URL.revokeObjectURL(url);
  url = URL.createObjectURL(new Blob([w.bytes], { type: "audio/wav" }));
  const a = au(); a.src = url; a.onplay = onplay; $("listenname").textContent = meta.title;
  $("listenbar").hidden = false; $("listenold").hidden = true;
  if (navigator.mediaSession && window.MediaMetadata) {
    navigator.mediaSession.metadata = new MediaMetadata({ ...meta, album: "Topophone" });
    try { navigator.mediaSession.setActionHandler("previoustrack", () => { a.currentTime = 0; }); } catch (_) { /* not offered here */ }
  }
  try { await a.play(); return true; } catch (_) { return false; } // the press that asked is too long ago: its own Play button
}
$("listenclose").addEventListener("click", closeListening);
$("listenloop").addEventListener("click", () => { au().loop = !au().loop; $("listenloop").setAttribute("aria-pressed", String(au().loop)); });
