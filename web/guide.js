// The pack's tutorial: steps from the catalogue entry's "tutorial", shown on request.
// Each step points at a place on the page and may offer a "Try it" edit (take ops, so Undo takes
// it back). Names no pack: the words and the edits are the catalogue's.

const PLACES = { play: "play", layers: "layers", dock: "presets", sound: "sound", laydown: "tracks", loop: "loopset", harmony: "harmony", map: "tab-map", eda: "eda", panes: "panetabs", pace: "takepace" };

export class Guide {
  // `ui`: { box, say(text), apply(ops, label) -> bool, take() -> current take name }
  constructor(ui) { this.ui = ui; this.t = null; this.i = 0; }
  set(tutorial) { this.t = tutorial && Array.isArray(tutorial.steps) && tutorial.steps.length ? tutorial : null; this.i = 0; this.close(); }
  get has() { return !!this.t; }
  get open() { return !this.ui.box.hidden; }
  show(i = this.i, keep = "next") {
    if (!this.t) return;
    this.i = Math.max(0, Math.min(this.t.steps.length - 1, i));
    const s = this.t.steps[this.i], box = this.ui.box, el = (tag, p = {}, ...k) => { const n = document.createElement(tag); Object.assign(n, p); n.append(...k); return n; };
    const kids = [el("p", { className: "gstep mono", textContent: `${this.i + 1} of ${this.t.steps.length}` }), el("p", { className: "gsay", textContent: s.say })];
    const row = el("div", { className: "grow-row" });
    const back = el("button", { type: "button", textContent: "Back", disabled: this.i === 0 }); back.addEventListener("click", () => this.show(this.i - 1, "back"));
    const next = el("button", { type: "button", textContent: this.i === this.t.steps.length - 1 ? "Done" : "Next" });
    next.addEventListener("click", () => (this.i === this.t.steps.length - 1 ? this.close(true) : this.show(this.i + 1)));
    row.append(back, next);
    if (s.try && this.t.take === this.ui.take()) {
      const tr = el("button", { type: "button", className: "gtry", textContent: s.try.label });
      // Focus moves on before the button is disabled, so it never drops to the page.
      tr.addEventListener("click", () => { if (this.ui.apply(s.try.ops, s.try.label)) { next.focus(); tr.disabled = true; } });
      row.append(tr);
    } else if (s.try) {
      // On another take than the tutorial's, Try it is hidden and the step says where it works.
      kids.push(el("p", { className: "gwhy", textContent: `Try it works on the ${this.ui.label?.(this.t.take) || this.t.take} take: choose it in the take menu.` }));
    }
    const close = el("button", { type: "button", textContent: "Close", className: "gclose" }); close.addEventListener("click", () => this.close(true));
    row.append(close);
    kids.push(row);
    box.replaceChildren(...kids);
    box.hidden = false;
    this.point(PLACES[s.at]);
    this.ui.say(`Step ${this.i + 1} of ${this.t.steps.length}. ${s.say}`);
    (keep === "back" && !back.disabled ? back : next).focus();
    this.ui.opened?.(true);
  }
  point(id) {
    for (const n of document.querySelectorAll(".gpoint")) n.classList.remove("gpoint");
    const n = id && document.getElementById(id);
    const still = window.matchMedia?.("(prefers-reduced-motion: reduce)").matches;
    if (n) { n.classList.add("gpoint"); n.scrollIntoView({ block: "nearest", behavior: still ? "auto" : "smooth" }); }
  }
  // `user`: closed by the reader, so focus goes back to what opened the Guide.
  close(user = false) {
    const was = !this.ui.box.hidden;
    this.ui.box.hidden = true; this.point(null);
    if (was) this.ui.opened?.(false, user);
  }
}
