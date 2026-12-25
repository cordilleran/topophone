// The bench's live link, as the page speaks to it. No request waits for ever.
const PATIENCE = 5000;
// A refusal carries the bench's words. No reply is marked `unsure`: the post may have landed.
export async function linkPost(path, body) {
  let r, j;
  try {
    r = await fetch(path, { method: "POST", headers: { "Content-Type": "application/json", "X-SG-Link": "1" }, body: JSON.stringify(body), signal: AbortSignal.timeout(PATIENCE) });
    j = await r.json().catch((e) => { if (r.ok) throw e; }); // a refusal may have no JSON
  } catch (_) { throw Object.assign(new Error("the bench did not answer"), { unsure: true }); }
  if (!r.ok) throw new Error(j?.error || `the bench answered ${r.status}`);
  return j;
}
export async function probeLink() {
  try { return (await (await fetch("link/state", { cache: "no-store", signal: AbortSignal.timeout(PATIENCE) })).json()).schema === "sg-link/1"; } catch (_) { return false; }
}
