"""The Edits panel (0.5.1 slice 6), in headless Firefox:
  python3 -I scripts/test_edits_panel.py <outdir> [--packs a,b] [--web <dir>] [--no-long] [--planted]
Written from the design (ids, classes and attributes are its contract), not from the page's code.
For each pack with a take: the button, its key and its place; the empty list; edits through the
page's own controls (test_replay.py's families, an agent's edit and undo, the loop) with the panel
open, the list against take.edits; 50 at a time; Copy; T, Escape and focus; Log and Keys closing;
Save, the file caught; in a fresh browser, Open (nothing runs), then Replay, and plan.get and
score.build give the same bytes. Refusals (not JSON, not a log, too big, another take's log, one
entry dropped, a wrong base) leave the plan, the log and Undo as they were. On the invented 48-year
take, an edit with the panel open stays under 300 ms (--no-long skips it).
--planted saves a log with one entry dropped (page_tap.js, at run time) and fails unless the round
trip catches it. Prints a JSON result with "failures"; exits 1 on any. Stdlib only."""
import argparse, importlib.util, json, re, statistics, sys, time
from pathlib import Path

ap = argparse.ArgumentParser()
ap.add_argument("outdir", type=Path); ap.add_argument("--packs")
ap.add_argument("--web", type=Path, default=Path(__file__).resolve().parent.parent / "web")
ap.add_argument("--no-long", action="store_true"); ap.add_argument("--planted", action="store_true")
A = ap.parse_args()
OUT, WEB = A.outdir.resolve(), A.web.resolve(); OUT.mkdir(parents=True, exist_ok=True)
_spec = importlib.util.spec_from_file_location("page_shared", Path(__file__).with_name("page_shared.py"))
P = importlib.util.module_from_spec(_spec); _spec.loader.exec_module(P)
TAKES = P.catalogue(WEB)
PACKS = A.packs.split(",") if A.packs else list(TAKES)
CAT = json.loads((WEB / "data/catalogue.json").read_text(encoding="utf-8"))
IDX = json.loads((WEB / "data/sources_index.json").read_text(encoding="utf-8"))
S = P.S
ESC = "\ue00c"
EMPTY = "No edits yet. Change something and it is listed here."
TITLE = "T · Every edit to this take, in words, newest first"
fails, info = [], {"packs": {}}


def need(ok, what):
    if not ok and what not in fails:
        fails.append(what); print("FAIL", what, file=sys.stderr, flush=True)
    return bool(ok)


h = P.harness(WEB, OUT, script_timeout=180000)
js = h.js
sid = None


def fresh():
    """A new browser: nothing kept from before (drafts, the loop, a chosen pane)."""
    global sid
    if sid:
        h.call("DELETE", f"/session/{sid}")
    sid = h.session(1)


def open_studio(pack):
    ok = P.open_studio(h, sid, pack)
    if ok:
        js(sid, P.FAMILIES)
    return need(ok, f"{pack}: the studio opens")


def raw(cmd, params=None):
    return P.raw(h, sid, cmd, params)


def state():
    return js(sid, f"return {S}.state()")


def bytes_now():
    take = state()["take"]
    return raw("plan.get", {"name": take}), raw("score.build", {"plan": take})


def engine_log():
    return raw("take.log", {"take": state()["take"]})


def entries():
    return json.loads(raw("take.edits", {"take": state()["take"]}))["entries"]


def messages():
    return js(sid, f"return {S}.log()")


def click(css):
    return js(sid, "const n = document.querySelector(arguments[0]); if (n) n.click(); return !!n;", [css])


def poll(cond, limit=10):
    return h.wait(sid, cond, limit)


def shown(css):
    return js(sid, "const n = document.querySelector(arguments[0]); return !!n && !n.closest('[hidden]') && n.getClientRects().length > 0;", [css])


def panel(open_):
    if shown("#edits") != open_:
        click("#editsbtn")
    return need(poll(f"document.getElementById('edits').hidden === {json.dumps(not open_)}", 5), f"the Edits button {'opens' if open_ else 'closes'} the panel")


READ = r"""return [...document.querySelectorAll('#editsl > li')].map((li) => {
  const t = (c) => li.querySelector(c)?.textContent ?? null, d = li.querySelector('details');
  const lines = d ? [...d.querySelectorAll('code.eline')].filter((c) => c.closest('details') === d) : [];
  return { rev: li.dataset.rev, erev: t('.erev'), ewho: t('.ewho'), etext: t('.etext'), undone: t('.eundone'), summary: d?.querySelector(':scope > summary')?.textContent ?? null,
    lines: lines.map((c) => c.textContent), all: d?.textContent ?? '', further: d ? d.querySelectorAll('details').length : 0, copy: !!li.querySelector('button.ecopy') };
});"""


def count_in_button():
    m = re.search(r"\d+", js(sid, "return document.getElementById('editsbtn').textContent"))
    return int(m[0]) if m else 0


def check_list(where, limit=50):
    """The list against take.edits: the newest `limit`, newest first, each part as the design says."""
    want = entries()[::-1]
    n = min(limit, len(want))
    if want:
        poll(f"document.querySelector('#editsl > li')?.dataset.rev === '{want[0]['rev']}' && document.querySelectorAll('#editsl > li').length === {n}", 5)
    got = js(sid, READ)
    if not need([g["rev"] for g in got] == [str(e["rev"]) for e in want[:n]], f"{where}: the newest {n} entries, newest first ({[g['rev'] for g in got][:5]}..., {len(got)} of {len(want)})"):
        return
    bad = []
    for g, e in zip(got, want):
        r = e["rev"]
        if (g["erev"] or "").strip() != str(r): bad.append((r, ".erev", g["erev"]))
        if (g["ewho"] or "").strip() != ("agent" if e["by"] == "agent" else "you"): bad.append((r, ".ewho", g["ewho"]))
        if g["etext"] != e["text"]: bad.append((r, ".etext", g["etext"], e["text"]))
        if ((g["undone"] or "").strip() == "undone") != bool(e.get("undone")): bad.append((r, ".eundone", g["undone"], e.get("undone")))
        k = len(e["lines"])
        if (g["summary"] or "").strip() != f"{k} op{'' if k == 1 else 's'}": bad.append((r, "summary", g["summary"], k))
        if len(g["lines"]) != k: bad.append((r, "code.eline count", len(g["lines"]), k)); continue
        for line, have in zip(e["lines"], g["lines"]):
            if len(line) <= 200:
                if have != line: bad.append((r, "line", have[:80], line[:80]))
            else:
                if not (have.startswith(line[:200]) or line[:200] in g["all"]) or line[:201] in have: bad.append((r, "a long line shows its first 200", len(have)))
                if str(len(line)) not in g["all"].replace(",", "").replace("\u202f", ""): bad.append((r, "a long line gives its length", len(line)))
                if line[200:] not in g["all"] or not g["further"]: bad.append((r, "a long line's rest is in a further details", len(line)))
        if not g["copy"]: bad.append((r, "no button.ecopy"))
    need(not bad, f"{where}: {len(bad)} parts of entries differ from take.edits, such as {bad[:3]}")
    need(poll(f"Number((document.getElementById('editsbtn').textContent.match(/\\d+/) || [0])[0]) === {len(want)}", 5), f"{where}: the button counts {len(want)} edits ({count_in_button()})")


def furniture(pack):
    """The button, the panel, the key and what closes what."""
    got = js(sid, """const b = document.getElementById('editsbtn'), l = document.getElementById('logbtn'), p = document.getElementById('edits');
        let live = false; for (let n = document.getElementById('editsl'); n; n = n.parentElement) live ||= n.hasAttribute('aria-live') || n.getAttribute('role') === 'log';
        return { words: b.textContent.trim(), title: b.title, after: !!(l.compareDocumentPosition(b) & 4) && !!b.closest('footer.status'), tag: p.tagName, label: p.getAttribute('aria-label'), live };""")
    need(re.fullmatch(r"Edits(\s*\d+)?", got["words"]), f"{pack}: the button says Edits and a count ({got['words']!r})")
    need(got["title"] == TITLE, f"{pack}: the button's tooltip ({got['title']!r})")
    need(got["after"], f"{pack}: the button is in the status bar after Log")
    need(got["tag"] == "SECTION" and got["label"] == "Edits", f"{pack}: the panel is a section labelled Edits ({got['tag']}, {got['label']})")
    need(not got["live"], f"{pack}: the list is not a live region")
    need("T" in js(sid, f"return {S}.keys()"), f"{pack}: T is in the Keys list")
    for tab in js(sid, "return [...document.querySelectorAll('.tabs [role=tab]')].map((t) => t.id)"):
        click(f"#{tab}"); h.blur(sid); h.keys(sid, "t")
        if not need(poll("!document.getElementById('edits').hidden", 3), f"{pack}: T opens Edits from {tab}"):
            continue
        need(shown("#edits"), f"{pack}: Edits shows from {tab}")
        js(sid, "const p = document.getElementById('edits'); const f = p.querySelector('button, summary, [tabindex]'); if (f) f.focus(); else { p.tabIndex = -1; p.focus(); }")
        h.keys(sid, ESC)
        need(poll("document.getElementById('edits').hidden && document.activeElement === document.getElementById('editsbtn')", 3), f"{pack}: Escape closes Edits and returns focus to its button ({tab})")
    click("#tab-studio")
    for btn, box in (("#logbtn", "log"), ("#keysbtn", "keys")):
        panel(False); click(btn); poll(f"!document.getElementById('{box}').hidden", 3)
        click("#editsbtn")
        need(poll(f"!document.getElementById('edits').hidden && document.getElementById('{box}').hidden && document.querySelector('{btn}').getAttribute('aria-expanded') === 'false'", 3), f"{pack}: opening Edits closes {box}")
        click(btn)
        need(poll(f"document.getElementById('edits').hidden && !document.getElementById('{box}').hidden", 3), f"{pack}: opening {box} closes Edits")
        click(btn)


def relayed(t0, other):
    """As the live link relays them: an agent's edit, a person's, the agent's undo, a person's undo."""
    take, rev = state()["take"], state()["rev"]
    js(sid, f"return {S}.relay(arguments[0])", [{"kind": "op", "by": "agent", "take": take, "rev": rev, "ops": [{"op": "replace", "path": f"/tracks/@{t0}/strip/level", "value": 0.55}]}])
    js(sid, f"return {S}.setLevel(arguments[0], 0.45)", [other])
    js(sid, f"return {S}.relay(arguments[0])", [{"kind": "undo", "by": "agent", "take": take, "rev": rev + 2}])
    click("#undo")


def families(pack):
    base = json.loads(raw("plan.get", {"name": state()["take"]}))
    tr = js(sid, f"return {S}.plan().tracks.map((t) => [t.id, t.emitter.type])")
    ctx = {"t0": tr[0][0], "ser": next((t for t, k in tr if k == "series"), tr[0][0]), "layer": (base.get("layers") or [{}])[0].get("id"), "idx": IDX["sources"], "own": None}
    made = []
    for fam in P.ORDER:
        r0 = state()["rev"]
        note, ctx = js(sid, f"""const done = arguments[arguments.length - 1];
          window.__fam[{json.dumps(fam)}](arguments[0]).then((x) => done([x, arguments[0]]), (e) => done(['error: ' + e.message, arguments[0]]));""", [ctx], asynch=True)
        time.sleep(0.3)  # the family's own waits are done; the loop's edit is kept just after
        if state()["rev"] > r0:
            made.append(fam)
            if fam.startswith("loop"):
                check_list(f"{pack} after {fam} (no redraw of the page)")
    relayed(ctx["t0"], ctx["ser"])
    return made


def long_and_more(pack):
    """A line over 200 characters, Copy, a hostile name, fetching after the last, 50 at a time."""
    check_list(f"{pack} after the families")
    es = entries()
    need(any(len(x) > 200 for e in es for x in e["lines"]), f"{pack}: the edits include a line over 200 characters")
    need(any(e.get("undone") for e in es) and any(e["by"] == "agent" for e in es), f"{pack}: the edits include an undone one and an agent's")
    tid = state()["tracks"][0]
    before = state()["rev"]
    js(sid, "window.__tap.reset()")
    js(sid, f"return {S}.setLevel(arguments[0], 0.71)", [tid])
    check_list(f"{pack} after one more edit")
    calls = [json.loads(p) for c, p in js(sid, "return [...window.__tap.calls].map((c) => [c[0], c[1]])") if c == "take.edits"]
    # The test's own reads in check_list carry no `after`: the page's must.
    need(any(a.get("after", 0) >= 1 and a["after"] <= before for a in calls), f"{pack}: new entries are fetched with `after` ({calls})")
    click("#undo"); check_list(f"{pack} after Undo, the older entry marked")
    name = '<img src=x onerror="window.__pwned=1"> "]'
    js(sid, f"return {S}.op([{{ op: 'replace', path: '/tracks/@' + arguments[0] + '/name', value: arguments[1] }}], 'name')", [tid, name])
    check_list(f"{pack} after a hostile name")
    need(js(sid, "return !window.__pwned && !document.querySelector('#edits img')"), f"{pack}: a hostile name is text in the list")
    click("#undo")
    # Copy: the entry with the longest line, whole.
    es = entries()
    big = max(es[-50:], key=lambda e: max(map(len, e["lines"])))
    css = f"#editsl > li[data-rev='{big['rev']}'] button.ecopy"
    js(sid, "window.__tap.reset()"); click(css)
    text = poll("window.__tap.copied[window.__tap.copied.length - 1]", 3) or ""
    need(big["text"] in text and all(x in text for x in big["lines"]), f"{pack}: Copy puts the sentence and its whole lines on the clipboard ({len(text)} characters)")
    log0 = messages()
    js(sid, "window.__tap.refuseClipboard = true"); click(css)
    need(poll(f"JSON.stringify({S}.log()) !== {json.dumps(json.dumps(log0, separators=(',', ':'), ensure_ascii=False))}", 3), f"{pack}: a refused clipboard is said")
    js(sid, "window.__tap.refuseClipboard = false")
    # 50 at a time.
    n = max(0, 108 - len(entries()))
    js(sid, f"for (let k = 0; k < arguments[1]; k++) {S}.setLevel(arguments[0], 0.5 + (k % 10) / 40);", [tid, n])
    total = len(entries())
    panel(False); panel(True)
    check_list(f"{pack} with {total} edits")
    for limit in (100, 150):
        if limit - 50 >= total:
            break
        need(js(sid, "return document.getElementById('editsmore')?.textContent.trim()") == "Show 50 older" and shown("#editsmore"), f"{pack}: #editsmore 'Show 50 older' shows with more to show")
        click("#editsmore"); check_list(f"{pack} after Show 50 older", limit)
    need(not shown("#editsmore"), f"{pack}: #editsmore goes when all are shown")


def give(file, pad=0):
    """Chooses a file (name, text) in #editsfile and waits for the panel to answer."""
    js(sid, "const i = document.getElementById('editsinfo'); if (i) i.textContent = '';")
    js(sid, "window.__tap.give(document.getElementById('editsfile'), arguments[0], arguments[1], arguments[2])", [*file, pad])
    return (poll("document.getElementById('editsinfo')?.textContent.trim()", 20) or "")


def write(name, text):
    """A file to open: (name, text), and a copy in the out folder to look at."""
    text = text if isinstance(text, str) else json.dumps(text)
    (OUT / name).write_text(text, encoding="utf-8")
    return name, text


def unchanged(where, plan0, log0):
    need((bytes_now()[0], engine_log()) == (plan0, log0), f"{where}: the plan and the log are as they were")


def undo_says_nothing(where, plan0, log0):
    click("#undo")
    unchanged(f"{where}, after Undo with nothing to undo", plan0, log0)


def refused_replay(where, path, plan0, log0):
    """Opens (Replay offered or not), and if offered, presses it: the engine refuses."""
    said = give(path)
    need(said, f"{where}: #editsinfo answers")
    unchanged(f"{where}, opened", plan0, log0)
    if shown("#editsreplay"):
        before, msgs = said, messages()
        click("#editsreplay")
        need(poll(f"document.getElementById('editsinfo').textContent.trim() !== {json.dumps(before)}", 20), f"{where}: the refusal is shown in #editsinfo")
        need(messages() != msgs, f"{where}: the refusal is in the Log")
    unchanged(where, plan0, log0)


def save(pack):
    """Save, the file caught. Returns (the file, the engine's log)."""
    take = state()["take"]
    export = raw("take.export", {"take": take})
    js(sid, "window.__tap.reset()"); click("#editssave")
    name = poll("window.__tap.downloads[window.__tap.downloads.length - 1]", 5)
    need(name == f"{pack}-{take}-edits.json", f"{pack}: the log saves as {pack}-{take}-edits.json ({name})")
    text = js(sid, "return window.__tap.saved()")
    if not need(text, f"{pack}: Save offers a file"):
        return None, json.loads(export)
    canon = lambda t: json.dumps(json.loads(t, parse_float=str, parse_int=str), sort_keys=True)
    need(canon(text) == canon(export), f"{pack}: the saved file is take.export, unchanged ({len(json.loads(text).get('log', []))} entries against {len(json.loads(export)['log'])})")
    return write(f"{pack}_edits.json", text), json.loads(export)


def stage(pack, staged):
    own = next(x for x in CAT["entries"] if x["id"] == pack)
    have = {own["source"]["id"], *[a["id"] for a in own.get("also") or []]}
    for s in sorted(set(staged) - have):
        ok = js(sid, f"""const done = arguments[arguments.length - 1];
          {S}.stage(arguments[0]).then(() => done(true), (e) => done(String(e)));""", [s], asynch=True)
        need(ok is True, f"{pack}: the woven source {s} stages on the fresh page ({ok})")


def replay(pack, file, log, want, loop, staged):
    """In the fresh page: open, nothing runs; Replay, the same bytes."""
    es, n = log["log"], len(log["log"])
    agent, undone = sum(e["by"] == "agent" for e in es), sum(bool(e.get("undone")) for e in es)
    plan0, log0 = bytes_now()[0], engine_log()
    said = give(file)
    need(re.search(rf"(?<!\d){n} edits?, {agent} by an agent, {undone} undone\. Press Replay to run them on this take\.", said), f"{pack}: #editsinfo says what the log holds ({said!r}; {n}, {agent}, {undone})")
    unchanged(f"{pack}: opening a log runs nothing", plan0, log0)
    if not need(shown("#editsreplay"), f"{pack}: Replay shows once a log is open"):
        return
    click("#editsreplay")
    poll(f"{S}.state().rev === {log['rev']}", 60)
    got = bytes_now()
    need(got[0] == want[0], f"{pack}: replay gives the same plan.get bytes (rev {state()['rev']} of {log['rev']}; {js(sid, 'return document.getElementById(`editsinfo`).textContent')[:200]!r})")
    need(got[1] == want[1], f"{pack}: replay gives the same score.build bytes")
    need(state()["loop"] == loop and js(sid, f"return {S}.scoreEquals()"), f"{pack}: the player and the loop have the new take ({state()['loop']} against {loop})")
    check_list(f"{pack} after Replay")
    rev = state()["rev"]
    if shown("#editsreplay"):
        click("#editsreplay"); time.sleep(0.5)
    need(state()["rev"] == rev, f"{pack}: Replay runs once")


def round_trip(pack):
    """Save here, open and replay in a fresh browser."""
    file, log = save(pack)
    want, loop = bytes_now(), state()["loop"]
    staged = list(json.loads(raw("project.save")).get("sources", {}))
    return file, log, want, loop, staged


def pack_run(pack):
    fresh()
    if not open_studio(pack):
        return
    take1 = state()["take"]
    furniture(pack)
    panel(True)
    need(js(sid, "return document.getElementById('edits').textContent.includes(arguments[0])", [EMPTY]) and not js(sid, READ), f"{pack}: with no edits the panel says so")
    msgs = messages(); js(sid, "window.__tap.reset()"); click("#editssave")
    need(poll(f"{S}.log().length > {len(msgs)}", 3) and not js(sid, "return window.__tap.downloads.length"), f"{pack}: with no edits, Save says why and saves nothing")
    # Closed, the panel costs nothing.
    panel(False)
    n = js(sid, f"""const p = document.getElementById('edits'), T = window.__tap; let n = 0;
        const o = new MutationObserver((l) => (n += l.length)); o.observe(p, {{ subtree: true, childList: true, characterData: true }});
        T.reset(); {S}.setLevel({S}.state().tracks[0], 0.66); const k = n + o.takeRecords().length; o.disconnect(); return [k, [...T.calls].filter((c) => c[0] === 'take.edits').length];""")
    need(n == [0, 0], f"{pack}: a closed panel is not drawn and asks the engine nothing ({n})")
    click("#undo")
    panel(True)
    made = families(pack)
    long_and_more(pack)
    file, log, want, loop, staged = round_trip(pack)
    info["packs"][pack] = {"entries": len(log["log"]), "families": made}
    # Another take's log, made here (a second take of the pack, or else the name changed).
    others = [t for t in TAKES[pack] if t != take1]
    other = dict(log, take="another_take")
    if others and P.open_take(h, sid, others[0]):
        panel(True)
        need(not js(sid, READ) and count_in_button() == 0, f"{pack}: a new take starts a new list")
        js(sid, f"return {S}.setLevel({S}.state().tracks[0], 0.6)")
        check_list(f"{pack} on the second take")
        other = json.loads(raw("take.export", {"take": others[0]}))
    if file is None:
        return
    fresh()
    if not open_studio(pack) or not need(state()["take"] == take1 or P.open_take(h, sid, take1), f"{pack}: the fresh page opens {take1}"):
        return
    stage(pack, staged)
    panel(True)
    js(sid, "window.__opened = 0; document.getElementById('editsfile').click = () => window.__opened++;")
    click("#editsopen")
    need(js(sid, "return window.__opened") == 1, f"{pack}: Open edit log opens #editsfile")
    need(not shown("#editsreplay"), f"{pack}: no Replay before a log is open")
    plan0, log0 = bytes_now()[0], engine_log()
    for what, path in (("not JSON", write("bad.json", "not json {")), ("not an edit log", write("other.json", {"a": 1})),
                       ("too big", ("too_big.json", json.dumps(dict(log, take=take1)))), ("another take's log", write("another.json", other))):
        where = f"{pack}: {what}"
        # Too big: the good log padded past 32 MB, so only its size is wrong.
        said = give(path, 33 * 1024 * 1024 if what == "too big" else 0)
        need(said, f"{where}: #editsinfo says why")
        need(not shown("#editsreplay"), f"{where}: Replay stays hidden")
        unchanged(where, plan0, log0)
        if what == "another take's log":
            label = js(sid, "return [...document.getElementById('take').options].find((o) => o.value === arguments[0])?.textContent ?? ''", [other["take"]])
            need(other["take"] in said or (label and label.split(": ")[-1] in said), f"{where}: the words name that take ({said!r})")
    k = len(log["log"]) // 2
    refused_replay(f"{pack}: one entry dropped", write("dropped.json", dict(log, log=log["log"][:k] + log["log"][k + 1:])), plan0, log0)
    refused_replay(f"{pack}: a wrong base", write("base.json", dict(log, base="0" * len(log["base"]))), plan0, log0)
    undo_says_nothing(f"{pack}: after the refused replays", plan0, log0)
    # A take that has moved on: the good log no longer starts from it, and Undo still undoes.
    js(sid, f"return {S}.setLevel({S}.state().tracks[0], 0.62)")
    plan1, log1 = bytes_now()[0], engine_log()
    refused_replay(f"{pack}: the open take has changed", file, plan1, log1)
    click("#undo")
    need(bytes_now()[0] == plan0, f"{pack}: Undo after a refused replay undoes the edit before it")
    # Opening another take drops an opened log; then the replay proper, on an untouched take.
    give(file)
    if others and P.open_take(h, sid, others[0]):
        panel(True)
        need(not shown("#editsreplay"), f"{pack}: opening another take drops the opened log")
    fresh()
    if not open_studio(pack) or not need(state()["take"] == take1 or P.open_take(h, sid, take1), f"{pack}: the fresh page opens {take1} for the replay"):
        return
    stage(pack, staged)
    panel(True)
    replay(pack, file, log, want, loop, staged)


def long_take():
    fresh()
    if not open_studio(PACKS[0]):
        return
    r = js(sid, P.LONG, ["open", False], asynch=True)
    if not need(r and r.get("ok"), f"long: the 48-year source opens ({r and (r.get('log') or r.get('error'))})"):
        return
    js(sid, f"""const done = arguments[arguments.length - 1];
      Promise.resolve({S}.steps('week', '1977-01-01', '2024-12-31')).then(() => done(true), (e) => done(String(e)));""", asynch=True)
    for suffix in ("level", "rain"):
        f = next((x for x in js(sid, f"return {S}.fields()") if x.endswith(suffix)), None)
        if f:
            js(sid, f"return {S}.add(arguments[0], 'notes')", [f])
    steps, tracks = js(sid, f"return {S}.score().bars.length"), state()["tracks"]
    need(steps > 2400 and len(tracks) >= 2, f"long: a 48-year weekly take with two tracks ({steps} steps, {len(tracks)} tracks)")
    js(sid, f"for (let k = 0; k < 120; k++) {S}.setLevel(arguments[0], 0.5 + (k % 10) / 20);", [tracks[0]])
    panel(True)
    times = js(sid, f"""const done = arguments[arguments.length - 1], tid = arguments[0];
      (async () => {{ const out = [], frame = () => new Promise((r) => requestAnimationFrame(r));
        for (let k = 0; k < 8; k++) {{ await frame(); const a = performance.now(); {S}.setLevel(tid, 0.3 + k / 40); const rev = String({S}.state().rev);
          for (let i = 0; i < 200 && document.querySelector('#editsl > li')?.dataset.rev !== rev; i++) await frame();
          await frame(); out.push(document.querySelector('#editsl > li')?.dataset.rev === rev ? performance.now() - a : -1); }}
        done(out); }})();""", [tracks[0]], asynch=True)
    ok = need(all(t >= 0 for t in times), f"long: each edit is listed ({times})")
    if ok:
        mid = statistics.median(times[1:])
        info["long"] = {"steps": steps, "edit_ms": [round(t) for t in times], "median_ms": round(mid)}
        need(mid < 300, f"long: an edit with the panel open stays under 300 ms (median {mid:.0f} ms of {[round(t) for t in times]})")


def planted():
    """A saved log with one entry dropped: the round trip must pass without the fault and fail with it."""
    pack, out = PACKS[0], {}
    for plant in (False, True):
        fails.clear()
        fresh()
        if not open_studio(pack):
            break
        tid = state()["tracks"][0]
        for k in range(5):
            js(sid, f"return {S}.setLevel(arguments[0], arguments[1])", [tid, 0.5 + k / 20])
        panel(True)
        js(sid, "window.__tap.dropEntry = arguments[0]", [plant])
        file, log, want, loop, staged = round_trip(pack)
        if file:
            fresh(); open_studio(pack); panel(True)
            replay(pack, file, log, want, loop, staged)
        out[plant] = list(fails)
    fails.clear()
    if out.get(False) != []:
        need(False, f"planted: the round trip does not pass without the fault: {(out.get(False) or ['did not run'])[:2]}")
    elif not out.get(True):
        need(False, "planted a saved log with one entry dropped: not caught")
    else:
        info["caught"] = {"a saved log with one entry dropped": out[True][:3]}


t0 = time.time()
try:
    fresh()
    open_studio(PACKS[0])
    there = js(sid, "return !!(document.getElementById('editsbtn') && document.getElementById('edits'))")
    if not there:
        need(False, "no Edits panel (#editsbtn, #edits): slice 6 is not in this page")
    elif A.planted:
        planted()
    else:
        for pack in PACKS:
            start = time.time()
            try:
                pack_run(pack)
            except (RuntimeError, OSError) as e:
                need(False, f"{pack}: stopped: {str(e)[:500]}")
            print(f"{pack}: {time.time() - start:.0f} s, {len(fails)} failures so far", file=sys.stderr, flush=True)
        if not A.no_long:
            long_take()
except (RuntimeError, OSError) as e:
    need(False, f"stopped: {str(e)[:600]}")
finally:
    h.close()
info["seconds"] = round(time.time() - t0)
result = {"failures": fails, **info}
(OUT / "edits_panel.json").write_text(json.dumps(result, indent=1), encoding="utf-8")
print(json.dumps(result, indent=1))
sys.exit(1 if fails else 0)
