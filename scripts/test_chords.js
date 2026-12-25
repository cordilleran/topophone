// Chord loop features (C1 equal shares, C2 by usual, C3 multi-site reduce, C5 who chose)
// and planted-fault checks, run in the studio by scripts/test_chords.py. Every value is invented.
// Calls done({checks, failures}).
const done = arguments[arguments.length - 1];
(async () => {
  const S = window.__studio;
  let checks = 0;
  const failures = [];
  const need = (ok, what) => { checks++; if (!ok) failures.push(what); };
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  const clickText = (sel, text) => {
    const b = [...document.querySelectorAll(sel)].find((x) => x.textContent.trim() === text);
    if (!b || b.disabled) return false;
    b.click();
    return true;
  };
  const openChordsCard = () => {
    S.dock("harmony");
    const card = document.querySelector('#harmony [data-fold="chords"]');
    if (card && card.classList.contains("folded")) card.querySelector(".foldbtn")?.click();
  };
  const makeSource = ({ id, n = 120, sites, vars, arrays }) => ({
    name: `${id}.json`,
    text: JSON.stringify({
      schema: "sg-source-json/2",
      descriptor: {
        id,
        kind: "sg-source-json",
        dims: { site: sites.length, time: n },
        variables: {
          time: { dims: ["time"], dtype: "f64", units: "days since 2020-01-01", attributes: { calendar: "standard" } },
          ...vars,
        },
        site_dim: "site",
        sites,
      },
      arrays: { time: Array.from({ length: n }, (_, i) => i), ...arrays },
    }),
  });

  localStorage.setItem("sg.studio.keep", "no");

  // 1. Single-site invented source covering smooth values, heavy ties, % of usual, tight % of usual, and integer codes.
  const N = 120;
  const single = makeSource({
    id: "chords_src",
    n: N,
    sites: [{ id: "a", name: "Site A", lat: 49.1, lon: -118.2 }],
    vars: {
      smooth_val: { dims: ["site", "time"], dtype: "f64", units: "mm", attributes: { long_name: "smooth values", statistic: "mean" } },
      tied_val: { dims: ["site", "time"], dtype: "f64", units: "mm", attributes: { long_name: "mostly zero values", statistic: "sum" } },
      pct_usual: { dims: ["site", "time"], dtype: "f64", units: "% of usual", attributes: { long_name: "share of usual percent", statistic: "mean" } },
      tight_usual: { dims: ["site", "time"], dtype: "f64", units: "% of usual", attributes: { long_name: "tight usual percent", statistic: "mean" } },
      codes_val: { dims: ["site", "time"], dtype: "f64", units: "1", attributes: { long_name: "three state codes", statistic: "mean" } },
    },
    arrays: {
      smooth_val: Array.from({ length: N }, (_, i) => Number((10 + i * 0.5 + Math.sin(i / 5) * 3).toFixed(4))),
      tied_val: Array.from({ length: N }, (_, i) => (i < 100 ? 0 : i - 99)),
      pct_usual: Array.from({ length: N }, (_, i) => Number((60 + (i / (N - 1)) * 85).toFixed(2))),
      tight_usual: Array.from({ length: N }, (_, i) => 92 + (i % 17)),
      codes_val: Array.from({ length: N }, (_, i) => i % 3),
    },
  });

  need(await S.openOwn([single]), `single-site source opens: ${S.log()[0]}`);
  const fOf = (tail) => S.fields().find((f) => f.endsWith(`.${tail}`));
  const fSmooth = fOf("smooth_val"), fTied = fOf("tied_val"), fPct = fOf("pct_usual"), fTight = fOf("tight_usual"), fCodes = fOf("codes_val");
  need(Boolean(fSmooth && fTied && fPct && fTight && fCodes), `all invented fields present: ${S.fields().join(", ")}`);

  // C5: who chose for key-only and hand progression.
  openChordsCard();
  await sleep(100);
  const whoText = () => document.querySelector("#harmony .who-chose")?.textContent || "";
  const laneTitle = () => document.querySelector("#chords")?.title || "";
  const laneTag = () => document.querySelector(".chordhead .chordwho")?.textContent || "";
  need(whoText() === "One chord, the key; yours.", `C5 key-only line: ${whoText()}`);
  need(laneTitle() === "One chord, the key; yours." && laneTag() === "key · yours", `C5 key-only lane: ${laneTitle()} | ${laneTag()}`);

  need(S.pick("Progression starters", "I IV V I"), "pick I IV V I starter");
  await sleep(100);
  need(whoText() === "Every chord here is yours.", `C5 progression line: ${whoText()}`);
  need(laneTitle() === "Every chord here is yours." && laneTag() === "yours", `C5 progression lane: ${laneTitle()} | ${laneTag()}`);

  // Start chord loop and pick smooth_val.
  need(clickText("#harmony button", "Loop chords by a field"), "click Loop chords by a field");
  await sleep(150);
  need(S.pick("Loop follows", fSmooth), `pick ${fSmooth} in Loop follows`);
  await sleep(150);

  // Set custom degrees on the first two loops to verify C1 keeps user degrees when changing split count.
  const inp0 = document.getElementById("loopchords-0"), inp1 = document.getElementById("loopchords-1");
  need(Boolean(inp0 && inp1), "loop degree inputs present");
  const isSeven = S.plan().harmony.scale.length === 7;
  if (!isSeven) { S.harmony(S.plan().harmony.root_midi, "Major"); await sleep(150); }
  const i0 = document.getElementById("loopchords-0"); i0.value = "I IV V I"; i0.dispatchEvent(new Event("change")); await sleep(100);
  const i1 = document.getElementById("loopchords-1"); i1.value = "vi IV I V"; i1.dispatchEvent(new Event("change")); await sleep(100);
  need(JSON.stringify(S.plan().harmony.loop.loops[0].degrees) === "[0,3,4,0]", `custom loop 0 saved: ${JSON.stringify(S.plan().harmony.loop.loops[0])}`);
  need(JSON.stringify(S.plan().harmony.loop.loops[1].degrees) === "[5,3,0,4]", `custom loop 1 saved: ${JSON.stringify(S.plan().harmony.loop.loops[1])}`);

  // C1 + Planted-fault (3): terciles (3), quartiles (4), quintiles (5) keep user degrees, use ids q1..qk,
  // and put every loop within 10 percentage points of an equal share (on played values AND engine loop steps).
  const smoothVals = S.fieldValues(fSmooth).rows[0].values.filter((x) => x != null);
  for (const k of [3, 4, 5]) {
    need(S.pick("Loop split", `${k} shares`), `C1 pick ${k} shares`);
    await sleep(150);
    const lp = S.plan().harmony.loop;
    const wantIds = Array.from({ length: k }, (_, j) => `q${j + 1}`);
    need(lp.loops.length === k && lp.edges.length === k - 1 && JSON.stringify(lp.loops.map((l) => l.id)) === JSON.stringify(wantIds),
      `C1 ${k} shares ids and count: ${JSON.stringify(lp.loops.map((l) => l.id))}`);
    need(JSON.stringify(lp.loops[0].degrees) === "[0,3,4,0]" && JSON.stringify(lp.loops[1].degrees) === "[5,3,0,4]",
      `C1 ${k} shares keeps user degrees: ${JSON.stringify(lp.loops.slice(0, 2))}`);
    // Planted-fault (3): check value distribution across ranges.
    const counts = new Array(k).fill(0);
    for (const x of smoothVals) counts[lp.edges.filter((e) => x >= e).length]++;
    const shares = counts.map((c) => c / smoothVals.length);
    const maxDiff = Math.max(...shares.map((s) => Math.abs(s - 1 / k)));
    need(maxDiff <= 0.10, `PF3 (${k} shares) values within 10 pp of ${(100 / k).toFixed(1)}%: ${shares.map((s) => (s * 100).toFixed(1) + "%").join(", ")}`);
    // Also check built.loop played steps from the engine!
    const built = JSON.parse(S.raw("score.build", { plan: S.state().take }));
    const playedCounts = new Array(k).fill(0);
    let playedTotal = 0;
    for (const x of built.loop || []) { if (x) { playedCounts[x[0]]++; playedTotal++; } }
    const playedShares = playedCounts.map((c) => c / Math.max(1, playedTotal));
    const maxPlayedDiff = Math.max(...playedShares.map((s) => Math.abs(s - 1 / k)));
    need(maxPlayedDiff <= 0.10, `PF3 (${k} shares) played loop steps within 10 pp: ${playedShares.map((s) => (s * 100).toFixed(1) + "%").join(", ")}`);
    need(S.scoreEquals(), `C1 ${k} shares builds cleanly`);
  }

  // C5 on equal shares.
  const wantEqualWho = `The data picks which loop plays (${fSmooth}, by equal shares); the loops' chords are yours.`;
  need(whoText() === wantEqualWho, `C5 equal-share line: ${whoText()}`);
  need(laneTitle() === wantEqualWho && laneTag() === "data + yours", `C5 equal-share lane: ${laneTitle()} | ${laneTag()}`);

  // Planted-fault (4): "By usual" refused on a plain field with a reason, button listed and not disabled.
  const usualBtn = [...document.querySelectorAll('#harmony [aria-label="Loop split"] button')].find((b) => b.querySelector(".cap")?.textContent === "By usual");
  need(Boolean(usualBtn) && !usualBtn.disabled, "PF4 By usual button is listed and not disabled");
  const beforeUsualRefusal = JSON.stringify(S.plan().harmony.loop);
  need(S.pick("Loop split", "By usual"), "PF4 click By usual on plain field");
  await sleep(100);
  need(JSON.stringify(S.plan().harmony.loop) === beforeUsualRefusal, "PF4 plain field loop unchanged after refusal");
  need(/Not changed:.*usual.*rank/i.test(S.log()[0]) && /mm/.test(S.log()[0]), `PF4 refusal toast names reason and units: ${S.log()[0]}`);

  // Planted-fault (1a): equal-share split that leaves a loop empty on heavy-tie field is refused in words, not silently kept.
  need(S.pick("Loop follows", fTied), `pick ${fTied}`);
  await sleep(150);
  const beforeTied = JSON.stringify(S.plan().harmony.loop);
  need(S.pick("Loop split", "4 shares"), "PF1a click 4 shares on tied field");
  await sleep(100);
  need(JSON.stringify(S.plan().harmony.loop) === beforeTied, "PF1a empty-loop split not silently kept");
  need(/Not changed:.*empty/i.test(S.log()[0]), `PF1a empty-loop refusal named in words: ${S.log()[0]}`);

  // Planted-fault (1b): "By usual" split that leaves below/above empty on tight_usual is refused in words, not silently kept.
  need(S.pick("Loop follows", fTight), `pick ${fTight}`);
  await sleep(150);
  const beforeTight = JSON.stringify(S.plan().harmony.loop);
  need(S.pick("Loop split", "By usual"), "PF1b click By usual on tight % of usual");
  await sleep(100);
  need(JSON.stringify(S.plan().harmony.loop) === beforeTight, "PF1b empty usual split not silently kept");
  need(/Not changed:.*below.*above.*empty/i.test(S.log()[0]), `PF1b refusal names empty loops below, above: ${S.log()[0]}`);

  // Planted-fault (1c): an existing loop with an unreachable range is named in words in the loop editor.
  need(S.op([{ op: "replace", path: "/harmony/loop", value: { field: fSmooth, edges: [30, 9999], loops: [{ id: "q1", degrees: [0, 3] }, { id: "q2", degrees: [4, 0] }, { id: "q3", degrees: [5, 3] }], measures: 2 } }], "plant empty q3"), "PF1c plant loop with empty q3");
  await sleep(150);
  const emptyWarn = document.querySelector("#harmony .loopempty")?.textContent || "";
  need(/q3.*empty/i.test(emptyWarn), `PF1c editor names empty loop q3: ${emptyWarn}`);

  // PF1e: the field is read only where the chord changes. A loop whose steps all fall between two changes has
  // played steps in its range and still never plays: the editor says so, and does not call it empty.
  {
    const v = S.fieldValues(fSmooth).rows[0].values, lp = { field: fSmooth, edges: [v[3], v[6]], loops: [{ id: "q1", degrees: [0] }, { id: "q2", degrees: [4] }, { id: "q3", degrees: [5] }], measures: 8 };
    need(v.slice(3, 6).every((x) => x >= v[3] && x < v[6]) && S.op([{ op: "replace", path: "/harmony/loop", value: lp }], "plant silent q2"), "PF1e plant a loop between two chord changes");
    await sleep(150);
    const w = () => document.querySelector("#harmony .loopempty")?.textContent || "";
    need(/^Loop q2 does not play: .*every 8 steps/.test(w()) && !/empty|no played step/.test(w()), `PF1e says why q2 is silent: ${w()}`);
    need(S.op([{ op: "replace", path: "/harmony/loop/measures", value: 1 }], "a chord a step"), "PF1e shorter chords");
    await sleep(150);
    need(w() === "", `PF1e with a chord a step, q2 plays and nothing is said: ${w()}`);
    // A split that leaves loops silent is taken, and said at once.
    const b = S.score().bars, play = S.plan().clock.play ?? null;
    need(S.op([{ op: "replace", path: "/harmony/loop/measures", value: 8 }, { op: "clock" in S.plan() && "play" in S.plan().clock ? "replace" : "add", path: "/clock/play", value: [b[0].label, b[11].label] }], "twelve steps"), "PF1e a window of 12 steps");
    await sleep(150);
    need(S.pick("Loop split", "5 shares"), "PF1e click 5 shares");
    await sleep(150);
    need(S.plan().harmony.loop.loops.length === 5 && /do not play: .*every 8 steps/.test(S.log()[0]), `PF1e the split is taken and its silent loops named: ${S.log()[0]}`);
    need(S.op([{ op: "replace", path: "/clock/play", value: play }], "the whole take"), "PF1e the whole take again");
    await sleep(150);
  }

  // C2: "By usual" works on % of usual field ([85, 115], ids below/usual/above).
  need(S.pick("Loop follows", fPct), `pick ${fPct}`);
  await sleep(150);
  need(S.pick("Loop split", "By usual"), "C2 click By usual on % of usual field");
  await sleep(150);
  const lpPct = S.plan().harmony.loop;
  need(JSON.stringify(lpPct.edges) === "[85,115]" && JSON.stringify(lpPct.loops.map((l) => l.id)) === '["below","usual","above"]',
    `C2 % of usual edges & ids: ${JSON.stringify(lpPct)}`);
  need(whoText() === `The data picks which loop plays (${fPct}, by usual); the loops' chords are yours.`, `C5 by usual line: ${whoText()}`);

  // C2: "By usual" works on a Rank layer ([0.25, 0.75], ids below/usual/above).
  S.add(fSmooth, "notes");
  await sleep(200);
  const rankId = S.state().layers.at(-1).id;
  S.select(rankId);
  S.preset("Rank");
  await sleep(200);
  openChordsCard();
  need(S.pick("Loop follows", rankId), `pick rank layer ${rankId}`);
  await sleep(150);
  need(S.pick("Loop split", "By usual"), "C2 click By usual on Rank layer");
  await sleep(150);
  const lpRank = S.plan().harmony.loop;
  need(JSON.stringify(lpRank.edges) === "[0.25,0.75]" && JSON.stringify(lpRank.loops.map((l) => l.id)) === '["below","usual","above"]',
    `C2 Rank edges & ids: ${JSON.stringify(lpRank)}`);

  // C2: "By usual" works on an unfitted Usual layer ([0.85, 1.15]), and refuses a Usual+Fit layer with a reason.
  need(S.op([{ op: "add", path: "/layers/-", value: { id: "smooth_usual", name: "smooth_usual", of: fSmooth, steps: [{ op: "usual" }], loaded: true } }], "add unfitted usual layer"), "add unfitted usual layer");
  await sleep(150);
  openChordsCard();
  need(S.pick("Loop follows", "smooth_usual"), "pick smooth_usual layer");
  await sleep(150);
  need(S.pick("Loop split", "By usual"), "C2 click By usual on unfitted Usual layer");
  await sleep(150);
  const lpUsual = S.plan().harmony.loop;
  need(JSON.stringify(lpUsual.edges) === "[0.85,1.15]" && JSON.stringify(lpUsual.loops.map((l) => l.id)) === '["below","usual","above"]',
    `C2 unfitted Usual edges & ids: ${JSON.stringify(lpUsual)}`);

  need(S.op([{ op: "add", path: "/layers/-", value: { id: "smooth_ufit", name: "smooth_ufit", of: fSmooth, steps: [{ op: "usual" }, { op: "fit" }], loaded: true } }], "add fitted usual layer"), "add fitted usual layer");
  await sleep(150);
  openChordsCard();
  need(S.pick("Loop follows", "smooth_ufit"), "pick smooth_ufit layer");
  await sleep(150);
  const beforeUfit = JSON.stringify(S.plan().harmony.loop);
  need(S.pick("Loop split", "By usual"), "click By usual on fitted Usual layer");
  await sleep(100);
  need(JSON.stringify(S.plan().harmony.loop) === beforeUfit && /fitted to 0 to 1/i.test(S.log()[0]),
    `C2 fitted Usual refused with reason: ${S.log()[0]}`);

  // C1 on a five-tone scale (STARTS_SHORT): 4 shares uses valid degrees < 5 and builds cleanly.
  S.harmony(S.plan().harmony.root_midi, "Major pentatonic");
  await sleep(150);
  need(S.pick("Loop split", "4 shares"), "C1 4 shares on 5-tone scale");
  await sleep(150);
  const lpShort = S.plan().harmony.loop;
  need(lpShort.loops.length === 4 && lpShort.loops.every((l) => l.degrees.every((d) => d < 5)) && S.scoreEquals(),
    `C1 STARTS_SHORT degrees valid on 5-tone scale: ${JSON.stringify(lpShort.loops)}`);
  S.harmony(S.plan().harmony.root_midi, "Major");
  await sleep(150);

  // Auto codes still produce at0, at1, at2 and C5 says "by code".
  need(S.pick("Loop follows", fCodes), `pick ${fCodes}`);
  await sleep(150);
  need(JSON.stringify(S.plan().harmony.loop.loops.map((l) => l.id)) === '["at0","at1","at2"]',
    `auto codes preserved: ${JSON.stringify(S.plan().harmony.loop.loops.map((l) => l.id))}`);
  need(whoText() === `The data picks which loop plays (${fCodes}, by code); the loops' chords are yours.`, `C5 by code: ${whoText()}`);

  // 2. C3 + Planted-fault (2): Multi-site invented source (3 sites, skewed so median != mean).
  const multi = makeSource({
    id: "multi_src",
    n: N,
    sites: [
      { id: "s1", name: "Site 1", lat: 49.0, lon: -118.0 },
      { id: "s2", name: "Site 2", lat: 49.5, lon: -118.5 },
      { id: "s3", name: "Site 3", lat: 50.0, lon: -119.0 },
    ],
    vars: {
      multi_val: { dims: ["site", "time"], dtype: "f64", units: "m", attributes: { long_name: "three site values", statistic: "mean" } },
    },
    arrays: {
      multi_val: [
        ...Array.from({ length: N }, (_, i) => Number((1 + i * 0.1).toFixed(3))),
        ...Array.from({ length: N }, (_, i) => Number((2 + i * 0.1).toFixed(3))),
        ...Array.from({ length: N }, (_, i) => Number((30 + i * 0.6).toFixed(3))),
      ],
    },
  });

  need(await S.openOwn([multi]), `multi-site source opens: ${S.log()[0]}`);
  const fMulti = S.fields().find((f) => f.endsWith(".multi_val"));
  need(Boolean(fMulti), `multi-site field present: ${S.fields().join(", ")}`);

  // Planted-fault (2) part 1: raw multi-site field refused by the engine as harmony.loop.field.
  const rawOk = S.op([{ op: "add", path: "/harmony/loop", value: { field: fMulti, edges: [5], loops: [{ id: "low", degrees: [0, 3] }, { id: "high", degrees: [4, 0] }], measures: 2 } }], "raw multi-site loop");
  need(!rawOk && !S.plan().harmony.loop, "PF2 unreduced multi-site field refused by engine");
  need(/per voice; this needs one value per step/i.test(S.log()[0]), `PF2 engine refusal message checked: ${S.log()[0]}`);

  // Planted-fault (2) part 2 + C3: UI offers "(3 sites)", adds Derive::Reduce (median) + loop in ONE edit,
  // supports switching to mean in ONE edit, and Undo removes both derive and loop in ONE step.
  openChordsCard();
  await sleep(100);
  const rev0 = S.state().rev;
  need(clickText("#harmony button", "Loop chords by a field"), "C3 Loop chords by a field enabled on multi-site-only take");
  await sleep(150);
  const planMed = S.plan();
  const redMed = (planMed.derive || []).find((d) => d.op === "reduce" && d.of === fMulti && d.stat === "median");
  need(S.state().rev === rev0 + 1, `C3 median derive + loop is ONE edit (rev ${rev0} -> ${S.state().rev})`);
  need(Boolean(redMed) && /_median$/.test(redMed.id), `C3 median derive added with _median id: ${JSON.stringify(planMed.derive)}`);
  need(planMed.harmony.loop?.field === redMed?.id && S.scoreEquals(), `PF2 reduced field accepted by engine: ${JSON.stringify(planMed.harmony.loop)}`);
  const multiChip = [...document.querySelectorAll('#harmony [aria-label="Loop follows"] .cap')].find((c) => c.textContent === `${fMulti} (3 sites)`);
  need(Boolean(multiChip), `C3 multi-site field marked "(3 sites)" in Loop follows`);

  // Switch Across sites to Mean (ONE edit, edge changes because site 3 is much larger than sites 1 & 2).
  const medEdge = planMed.harmony.loop.edges[0];
  const rev1 = S.state().rev;
  need(S.pick("Across sites", "Mean"), "C3 switch Across sites to Mean");
  await sleep(150);
  const planMean = S.plan();
  const redMean = (planMean.derive || []).find((d) => d.op === "reduce" && d.of === fMulti && d.stat === "mean");
  need(S.state().rev === rev1 + 1, `C3 switch to mean is ONE edit (rev ${rev1} -> ${S.state().rev})`);
  need(Boolean(redMean) && /_mean$/.test(redMean.id), `C3 mean derive present with _mean id: ${JSON.stringify(planMean.derive)}`);
  need(planMean.harmony.loop?.field === redMean?.id && S.scoreEquals(), "C3 loop points to mean derive and builds");
  const meanEdge = planMean.harmony.loop.edges[0];
  need(meanEdge > medEdge + 5, `C3 mean edge (${meanEdge}) differs from median edge (${medEdge}) on skewed sites`);

  // Undo twice: first returns to median, second removes BOTH loop and derive in one undo step.
  S.undo();
  await sleep(150);
  need(S.plan().harmony.loop?.field === redMed.id && S.plan().derive.some((d) => d.id === redMed.id && d.stat === "median"),
    `C3 first undo restores median derive and loop: ${JSON.stringify(S.plan().derive)}`);
  S.undo();
  await sleep(150);
  need(!S.plan().harmony.loop && (S.plan().derive || []).length === 0,
    `C3 second undo removes BOTH loop and reduce derive in one step: loop=${JSON.stringify(S.plan().harmony.loop)} derive=${JSON.stringify(S.plan().derive)}`);

  // Remove the loop takes the reduce derive the loop made with it, in the one edit; Undo brings
  // both back. A derive something else reads stays.
  const reduces = () => (S.plan().derive || []).filter((d) => d.op === "reduce" && d.of === fMulti);
  openChordsCard();
  await sleep(100);
  need(clickText("#harmony button", "Loop chords by a field"), "loop again on the multi-site take");
  await sleep(150);
  const revRm = S.state().rev;
  need(clickText("#harmony button", "Remove the loop"), "Remove the loop");
  await sleep(150);
  need(S.state().rev === revRm + 1 && !S.plan().harmony.loop && reduces().length === 0,
    `Remove the loop leaves no reduce derive behind: ${JSON.stringify(S.plan().derive)}`);
  S.undo();
  await sleep(150);
  need(S.plan().harmony.loop?.field === reduces()[0]?.id && reduces().length === 1, `undo of Remove restores loop and derive: ${JSON.stringify(S.plan().derive)}`);
  need(S.op([{ op: "add", path: "/derive/-", value: { op: "baseline", id: "m_read", of: reduces()[0].id, stat: "median" } }], "read the reduce derive"), "read the reduce derive");
  await sleep(150);
  openChordsCard();
  await sleep(100);
  need(clickText("#harmony button", "Remove the loop"), "Remove the loop, derive read elsewhere");
  await sleep(150);
  need(!S.plan().harmony.loop && reduces().length === 1, `a reduce derive read elsewhere stays: ${JSON.stringify(S.plan().derive)}`);
  openChordsCard();
  await sleep(100);
  need(clickText("#harmony button", "Loop chords by a field"), "loop again with the derive kept");
  await sleep(150);
  need(reduces().length === 1 && S.plan().harmony.loop?.field === reduces()[0].id, `the kept derive is used again, not added: ${JSON.stringify(S.plan().derive)}`);

  // The site chip of the field the loop already follows changes nothing, so a split into shares stays.
  const chip = `${fMulti} (3 sites)`;
  need(S.pick("Loop split", "3 shares"), "3 shares on the kept derive");
  await sleep(150);
  const shares = JSON.stringify(S.plan());
  need(S.pick("Loop follows", chip), `pick ${chip}, which the loop follows`);
  await sleep(150);
  need(S.plan().harmony.loop.loops.length === 3 && JSON.stringify(S.plan()) === shares, `picking the field again keeps the split: ${JSON.stringify(S.plan().harmony.loop)}`);
  // From another field, the site chip takes the derive the take has.
  const by = (field) => ({ op: "replace", path: "/harmony/loop", value: { field, edges: [1], loops: [{ id: "low", degrees: [0] }, { id: "high", degrees: [4] }], measures: 1 } });
  need(S.op([by("m_read")], "loop by the baseline"), "loop by another field");
  await sleep(150);
  need(S.pick("Loop follows", chip), `pick ${chip} from another field`);
  await sleep(150);
  need(reduces().length === 1 && S.plan().harmony.loop.field === reduces()[0].id, `the site chip reuses the take's derive: ${JSON.stringify(S.plan().derive)}`);
  // A statistic this card does not add is the take's own: the loop leaves and it stays.
  need(S.op([{ op: "add", path: "/derive/-", value: { op: "reduce", id: "own_max", of: fMulti, stat: "max" } }, by("own_max")], "loop by a maximum"), "loop by the take's own maximum");
  await sleep(150);
  openChordsCard();
  need(clickText("#harmony button", "Remove the loop"), "Remove the loop by a maximum");
  await sleep(150);
  need(!S.plan().harmony.loop && S.plan().derive.some((d) => d.id === "own_max"), `a maximum written in the take stays: ${JSON.stringify(S.plan().derive)}`);

  // C3 + C2 together: a combined pack with a single-site field and a multi-site field; start loop on
  // single-site, then click the "(3 sites)" chip in Loop follows (ONE edit), and verify a ratio derive
  // reduced across sites supports "By usual" ([0.85, 1.15]).
  need(await S.openOwn([single, multi]), `two-source pack opens: ${S.log()[0]}`);
  const fS = S.fields().find((f) => f.endsWith(".smooth_val"));
  const fM = S.fields().find((f) => f.endsWith(".multi_val"));
  openChordsCard();
  await sleep(100);
  need(clickText("#harmony button", "Loop chords by a field"), "start loop on single-site field in combined pack");
  await sleep(150);
  need(S.pick("Loop follows", fS), `follow single-site ${fS}`);
  await sleep(150);
  const revPick = S.state().rev;
  need(S.pick("Loop follows", `${fM} (3 sites)`), `C3 click ${fM} (3 sites) in Loop follows`);
  await sleep(150);
  const redPick = (S.plan().derive || []).find((d) => d.op === "reduce" && d.of === fM && d.stat === "median");
  need(S.state().rev === revPick + 1 && Boolean(redPick) && S.plan().harmony.loop?.field === redPick?.id,
    `C3 clicking "(3 sites)" chip reduces and points loop in ONE edit (rev ${revPick} -> ${S.state().rev})`);
  // Picking another field and back adds no second derive, and moving off drops the unread one.
  const revBlock = S.state().rev;
  openChordsCard();
  await sleep(100);
  need(S.pick("Loop follows", fS), "off the (3 sites) field");
  await sleep(150);
  need(!(S.plan().derive || []).some((d) => d.op === "reduce"), `moving off a (3 sites) field drops its derive: ${JSON.stringify(S.plan().derive)}`);
  openChordsCard();
  await sleep(100);
  need(S.pick("Loop follows", `${fM} (3 sites)`), "back to the (3 sites) field");
  await sleep(150);
  need((S.plan().derive || []).filter((d) => d.op === "reduce").length === 1, `one derive after clicking back: ${JSON.stringify(S.plan().derive)}`);
  openChordsCard();
  await sleep(100);
  need(S.pick("Loop follows", `${fM} (3 sites)`), "the (3 sites) chip clicked while the loop follows its median");
  await sleep(150);
  need((S.plan().derive || []).filter((d) => d.op === "reduce").length === 1, `a click on the field already followed adds no derive: ${JSON.stringify(S.plan().derive)}`);
  for (let k = S.state().rev - revBlock; k > 0; k--) { S.undo(); await sleep(150); }
  need(S.plan().harmony.loop?.field === redPick?.id, "undo returns to the first pick of (3 sites)");
  S.undo();
  await sleep(150);
  need(S.plan().harmony.loop?.field === fS && !(S.plan().derive || []).some((d) => d.id === redPick.id),
    "C3 undo after picking (3 sites) restores prior single-site loop and removes derive");

  // Ratio derive reduced via C3 supports C2 ("By usual" -> [0.85, 1.15]).
  need(S.op([
    { op: "add", path: "/derive/-", value: { op: "baseline", id: "m_base", of: fM, stat: "median" } },
    { op: "add", path: "/derive/-", value: { op: "ratio", id: "m_share", of: fM, to: "m_base" } },
  ], "add multi-site ratio derive"), "add multi-site ratio derive");
  await sleep(150);
  openChordsCard();
  need(S.pick("Loop follows", "m_share (3 sites)"), "C3 pick multi-site ratio m_share (3 sites)");
  await sleep(150);
  need(S.pick("Loop split", "By usual"), "C2+C3 By usual on reduced multi-site ratio");
  await sleep(150);
  const lpMR = S.plan().harmony.loop;
  need(JSON.stringify(lpMR.edges) === "[0.85,1.15]" && JSON.stringify(lpMR.loops.map((l) => l.id)) === '["below","usual","above"]',
    `C2+C3 reduced ratio edges & ids: ${JSON.stringify(lpMR)}`);

  // Undo names a loop edit by what changed: the handles moved with the loop off is "loop moved",
  // not "loop off"; turning it on is "loop on".
  const lA = document.getElementById("loopa"), lB = document.getElementById("loopb");
  if (S.state().loop) { document.getElementById("loop").click(); await sleep(100); }
  lB.value = String(Math.max(2, Number(lB.max || 4) - 1)); lB.dispatchEvent(new Event("change")); await sleep(100);
  lA.value = "1"; lA.dispatchEvent(new Event("change")); await sleep(100);
  S.undo(); await sleep(100);
  need(S.log()[0] === "Undone: loop moved.", `loop handles moved with the loop off: ${S.log()[0]}`);
  const revOn = S.state().rev; document.getElementById("loop").click(); await sleep(100);
  need(S.state().rev === revOn + 1, `turning the loop on is one edit (rev ${revOn} -> ${S.state().rev})`);
  S.undo(); await sleep(100);
  need(S.log()[0] === "Undone: loop on.", `loop turned on: ${S.log()[0]}`);

  done({ checks, failures });
})().catch((e) => done({ checks: 0, failures: [`threw: ${e.message}\n${e.stack}`] }));
