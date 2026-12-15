// The loop queue: which loop plays after the wrap, and the look-ahead scheduler that applies it.
// Pure: no audio, no page. engine_b.js's Player runs `schedule` on its own state; a test runs it
// on a plain object and a clock it moves.
//
// A loop is {a, b} in song seconds, played as [a, b). The scheduler asks for events up to LOOK
// seconds ahead of the audio clock, so a wrap is fixed on the audio clock LOOK seconds before it
// is heard. A queued loop Q lands on the first wrap not yet fixed: there `t0 += L.b - Q.a`, so
// Q's first moment `t0 + Q.a` is the old loop's last `t0 + L.b`, to the sample.

export const LOOK = 0.3;

// Asks for everything due by audio time `now` + LOOK. `st` holds `t0` (audio s at song 0), `h`
// (song s asked for so far), `loop` (the loop the scheduler is in, or null) and `next` (the queued
// loop, or null; `skip` counts wraps to let pass first). `out.window(a, b)` asks for song [a, b) at
// the current `t0`; `out.wrap(at, L, N)` is told of a wrap at audio `at` from L into N, after `t0`
// has moved; `out.resume(a)` starts the held layers under way at song `a`.
export function schedule(st, now, out) {
  let horizon = now - st.t0 + LOOK;
  while (horizon > st.h) {
    const L = st.loop;
    if (L && st.h < L.b && horizon >= L.b) {
      out.window(st.h, L.b);
      const at = st.t0 + L.b; // the audio time of the wrap
      let N = L;
      if (st.next) {
        if (st.next.skip > 0) st.next = { ...st.next, skip: st.next.skip - 1 };
        else { N = st.next; st.next = null; }
      }
      st.t0 += L.b - N.a; st.loop = N; st.h = N.a;
      out.wrap(at, L, N);
      out.resume(N.a);
      horizon = now - st.t0 + LOOK;
      continue;
    }
    out.window(st.h, horizon); st.h = horizon;
  }
}

const same = (x, y) => !!x && !!y && x.a === y.a && x.b === y.b;

// A pick of loop Q while `heard` plays, at heard song time `now`, with `pending` wraps fixed but
// not yet heard. Returns {kind, next, was}: `set` (nothing loops: the caller cuts over), `short`
// (refused: Q is under LOOK long, so its own wrap would be fixed before it began), `clear` (Q is
// the loop playing: the queue empties), `queued` (Q lands at the coming wrap) or `late` (the
// coming wrap is fixed already, or falls within LOOK of now: Q lands one loop later). One loop
// is queued at a time: a pick replaces the one before (`was`).
export function pick({ heard, next = null, pending = 0 }, Q, now) {
  if (!heard) return { kind: "set", next: null, was: next };
  if (!(Q.b - Q.a >= LOOK)) return { kind: "short", next, was: null };
  if (same(Q, heard)) return { kind: "clear", next: null, was: next };
  const late = pending > 0 || heard.b - now < LOOK;
  // Pending wraps are fixed, so the first unfixed one is already one loop later; with none fixed
  // yet but the wrap within LOOK, let it pass.
  return { kind: late ? "late" : "queued", next: { ...Q, skip: late && pending === 0 ? 1 : 0 }, was: next };
}

// The words for a pick: `name` names Q, `playing` the loop heard, `was` the loop it replaces.
export function pickWords(kind, name, playing, was = null) {
  const instead = was && was.name !== name ? `, in place of ${was.name}` : "";
  if (kind === "set") return `Looping ${name}.`;
  if (kind === "short") return `${name} cannot be queued: it is shorter than ${LOOK} s, the time the player schedules ahead, so it would wrap before it was heard. Loop it on its own instead.`;
  if (kind === "clear") return `${name} is playing already; nothing is queued.`;
  if (kind === "late") return `${name} is queued${instead}, one loop later: the pick came within ${LOOK} s of the end of ${playing}, after its wrap was scheduled.`;
  return `${name} is queued${instead}: it starts when ${playing} ends.`;
}
