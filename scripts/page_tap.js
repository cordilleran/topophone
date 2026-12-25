// What a page test must do in the page's own realm (a WebDriver script runs apart from it, and a
// module it imports is another copy). page_shared.py's server serves this as /__tap.js beside web/,
// and open_studio loads it: no file of the page is changed. It records; its two flags are the
// planted faults.
import { WasmSession } from "./pkg/sg_web.js";
import { S as STATE } from "./studio_state.js";
import * as EDITS from "./studio_edits.js";
const T = (window.__tap = {
  state: STATE, edits: EDITS, // the page's own, for what its hooks do not give
  calls: [], downloads: [], blobs: [], copied: [], refuseClipboard: false, neighbour: false, dropEntry: false, session: false,
  reset() { this.calls.length = 0; this.downloads.length = 0; this.blobs.length = 0; this.copied.length = 0; },
  // Chooses a file in a file input, as the chooser would (a snap Firefox cannot read every folder,
  // so the text is handed over rather than a path).
  give(input, name, text, pad = 0) {
    const d = new DataTransfer();
    d.items.add(new File([pad ? text + " ".repeat(pad) : text], name, { type: "application/json" }));
    input.files = d.files; input.dispatchEvent(new Event("change", { bubbles: true }));
  },
  // The text of the last file the page offered to save.
  saved() { const b = this.blobs[this.blobs.length - 1]; return b ? b.text() : Promise.resolve(null); },
});
const P = WasmSession.prototype, run = P.run;
// Planted: each replace lands on a neighbouring key that takes the same kind of value.
function sideways(params, call) {
  const p = JSON.parse(params), doc = JSON.parse(call("plan.get", JSON.stringify({ name: p.take })));
  for (const o of p.ops) {
    const segs = o.path.split("/").slice(1), last = segs.pop();
    let at = doc;
    for (const s of segs) at = Array.isArray(at) ? (s[0] === "@" ? at.find((x) => x.id === s.slice(1)) : at[s]) : at[s];
    const next = Object.keys(at).find((k) => k !== last && typeof at[k] === typeof o.value);
    if (next) o.path = `/${[...segs, next].join("/")}`;
  }
  return JSON.stringify(p);
}
P.run = function (id, params) {
  T.session = true;
  if (id === "take.op" && T.neighbour) params = sideways(params, (i, p) => run.call(this, i, p));
  T.calls.push([id, params]);
  return run.call(this, id, params);
};
// Planted: an edit log is saved with one entry dropped (from the middle).
const B = window.Blob;
window.Blob = class extends B {
  constructor(parts = [], options) {
    if (T.dropEntry) {
      parts = [...parts].map((x) => {
        if (typeof x !== "string" || !x.includes("sg-edit-log/1")) return x;
        const j = JSON.parse(x); j.log.splice(j.log.length >> 1, 1); return JSON.stringify(j);
      });
    }
    super(parts, options);
  }
};
// A file offered for saving is kept here and not downloaded.
const offer = URL.createObjectURL.bind(URL);
URL.createObjectURL = (b) => { T.blobs.push(b); return offer(b); };
document.addEventListener("click", (e) => { const a = e.target.closest?.("a[download]"); if (a) { T.downloads.push(a.download); e.preventDefault(); } }, true);
const press = HTMLAnchorElement.prototype.click;
HTMLAnchorElement.prototype.click = function () {
  if (this.download && !this.isConnected) { T.downloads.push(this.download); return; }
  press.call(this);
};
Object.defineProperty(navigator.clipboard, "writeText", { configurable: true, value: (text) => (T.refuseClipboard ? Promise.reject(new DOMException("denied", "NotAllowedError")) : (T.copied.push(text), Promise.resolve())) });
