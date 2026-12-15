// The bench's live link, as both pages speak to it. The bench holds one setting besides the shared
// take: whether values are hidden. While they are, the agent is off (it can only stop the sound).
export const linkPost = (path, body) => fetch(path, { method: "POST", headers: { "Content-Type": "application/json", "X-SG-Link": "1" }, body: JSON.stringify(body) }).then(async (r) => { const j = await r.json(); if (!r.ok) throw new Error(j.error || r.status); return j; });
let ok = null, turn = Promise.resolve();
// true: a bench. false: a server with no bench. null: nothing answered, so nobody knows.
const ask = async () => { let r; try { r = await fetch("link/state", { cache: "no-store" }); } catch (_) { return null; } try { return (await r.json()).schema === "sg-link/1" || (r.ok ? false : null); } catch (_) { return r.status >= 500 ? null : false; } };
export const probeLink = () => (ok = ask()).then((x) => !!x);
// Tells the bench, in order; says so only when there is a bench and it did not hear.
export function tellHidden(now, say) {
  return (turn = turn.then(async () => {
    let here = await ok;
    if (!here) here = await (ok = ask()); // only a yes is remembered
    if (here === false) return;
    try { await linkPost("link/hidden", { hidden: now() }); } catch (_) { say("The bench did not answer: an agent may not follow this setting."); }
  }));
}
