"""The Inspector tab and EDA's sortable Table (0.5.1 slices 3, 4 and 5), in headless Firefox:
  python3 -I scripts/test_inspector.py <outdir> [--packs a,b] [--web <dir>] [--planted]
Written from the design (ids, classes and attributes are its contract), not from the page's code.
Slice 3, every take of every pack: the leaves of plan.get, worked out here, are the rows both ways,
and each row's path read here gives the value shown; sections, column heads, names, controls by
kind, selects against the schema; search, Show in studio, the tab's keys and #inspector, no engine
call or drawing while the tab is hidden, changes made elsewhere, a hostile name.
Slice 4: for each row of take.schema with an editable leaf in the takes, one change through its own
control: one entry, one replace at the row's path with that value and JSON type, Undo restores the
bytes. Where the engine refuses, the refusal contract is checked, and rows never accepted are
printed. Refusals in the page, focus after Tab, rows added and removed under the reader, the loop.
Slice 5: every cell against the field, counts and range counted here, each sort, on every distinct
field and on an invented source with gaps, ties and a column of gaps.
--planted puts each fault in at run time (a row left out; a cell that writes to its neighbour's
path; gaps sorted as zero) and fails unless the checks catch every one.
Prints a JSON result with "failures"; exits 1 on any. Stdlib only."""
import argparse, datetime, importlib.util, json, re, statistics, sys, time
from pathlib import Path

ap = argparse.ArgumentParser()
ap.add_argument("outdir", type=Path); ap.add_argument("--packs")
ap.add_argument("--web", type=Path, default=Path(__file__).resolve().parent.parent / "web")
ap.add_argument("--planted", action="store_true")
A = ap.parse_args()
OUT, WEB = A.outdir.resolve(), A.web.resolve(); OUT.mkdir(parents=True, exist_ok=True)
_spec = importlib.util.spec_from_file_location("page_shared", Path(__file__).with_name("page_shared.py"))
P = importlib.util.module_from_spec(_spec); _spec.loader.exec_module(P)
TAKES = P.catalogue(WEB)
PACKS = A.packs.split(",") if A.packs else list(TAKES)
TI = Path(__file__).with_name("test_inspector.js").read_text(encoding="utf-8")
S = P.S
TAB, CTRL = "\ue004", "\ue009"
fails, info = [], {"never_accepted": {}, "rows_tried": 0, "takes": 0, "columns": 0, "gap_columns": 0}


def need(ok, what):
    if not ok and what not in fails:
        fails.append(what); print("FAIL", what, file=sys.stderr, flush=True)
    return bool(ok)


h = P.harness(WEB, OUT, script_timeout=120000)
js = h.js
sid = None


def open_studio(pack, hash_=""):
    ok = P.open_studio(h, sid, pack, hash_)
    if ok:
        js(sid, TI)
    return need(ok, f"{pack}: the studio opens")


def ti(call, *args):
    return js(sid, f"return window.__ti.{call}", list(args))


def raw(cmd, params=None):
    return P.raw(h, sid, cmd, params)


def state():
    return js(sid, f"return {S}.state()")


def plan_text():
    return raw("plan.get", {"name": state()["take"]})


def log_texts():
    return js(sid, f"return {S}.log()")


def logged(before, after):
    """How many messages came between two reads of the log (newest first)."""
    for k in range(len(after) + 1):
        if after[k:] == before[:len(after) - k]:
            return k
    return len(after)


def click(css):
    return js(sid, "const n = document.querySelector(arguments[0]); if (n) n.click(); return !!n;", [css])


def key_to(k):
    h.keys(sid, k)


# ---- The take, read independently -------------------------------------------------------
def plain(v):
    return not isinstance(v, (dict, list))


def leaves(v, path="", chain=()):
    """(pointer, value, the list elements above it) for each leaf, by the design's rule."""
    if isinstance(v, dict) and v:
        for k, c in v.items():
            yield from leaves(c, f"{path}/{k.replace('~', '~0').replace('/', '~1')}", chain)
    elif isinstance(v, list) and v and not all(plain(x) for x in v):
        by_id = all(isinstance(x, dict) and "id" in x for x in v)
        for i, c in enumerate(v):
            seg = "@" + str(c["id"]).replace("~", "~0").replace("/", "~1") if by_id else str(i)
            yield from leaves(c, f"{path}/{seg}", (*chain, c) if isinstance(c, dict) else chain)
    else:
        yield path, v, chain


def read_at(doc, path):
    """The test's own reader of a JSON pointer with @id."""
    at = doc
    for seg in path.split("/")[1:]:
        seg = seg.replace("~1", "/").replace("~0", "~")
        if isinstance(at, list):
            at = next(x for x in at if x.get("id") == seg[1:]) if seg.startswith("@") else at[int(seg)]
        else:
            at = at[seg]
    return at


class Schema:
    def __init__(self, text):
        d = json.loads(text)
        self.parts, self.rows = d["parts"], d["rows"]
        self.split = [r["path"].split("/") for r in self.rows]

    def index(self, path):
        p = path.split("/")
        return next((k for k, q in enumerate(self.split) if len(q) == len(p) and all(a == "*" or a == b for a, b in zip(q, p))), None)

    def row(self, path):
        k = self.index(path)
        return None if k is None else self.rows[k]


def num(s):
    try:
        return float(s)
    except (TypeError, ValueError):
        return None


def item_is(x, shown):
    if isinstance(x, bool):
        return shown.lower() in (("true", "on", "yes") if x else ("false", "off", "no"))
    if isinstance(x, (int, float)):
        return num(shown) == x
    if x is None:
        return shown.lower() in ("none", "null")
    return shown == x


def shows(v, r):
    """Whether what a row shows is the value v."""
    c = r["ctl"]
    if c:
        if c["type"] == "checkbox":
            return c["checked"] is v
        if isinstance(v, list):
            got = [t for t in re.split(r"[\s,]+", c["value"].strip()) if t]
            return len(got) == len(v) and all(item_is(x, t) for x, t in zip(v, got))
        return item_is(v, c["value"])
    t = (r["text"] or "").strip()
    if v is None:
        return t.lower() in ("none", "null", "")
    if v == [] or v == {}:
        return t == "none"
    if isinstance(v, list):
        got = t.split()
        return len(got) == len(v) and all(item_is(x, s) for x, s in zip(v, got))
    if v == "":
        return t in ("", "none")
    return item_is(v, t) if not isinstance(v, str) else t == v.strip()


# ---- Slice 3 ----------------------------------------------------------------------------
def check_rows(where, schema, ctx=None):
    """Every leaf one row, no row extra, the value at each row's path the one shown."""
    plan = json.loads(plan_text())
    want = {p: (v, chain) for p, v, chain in leaves(plan)}
    got = ti("all()")
    paths = [r["path"] for r in got]
    twice = sorted({p for p in paths if paths.count(p) > 1})
    need(not twice, f"{where}: a path on more than one row: {twice[:3]}")
    missing, extra = sorted(set(want) - set(paths)), sorted(set(paths) - set(want))
    need(not missing, f"{where}: {len(missing)} leaves have no row, such as {missing[:3]}")
    need(not extra, f"{where}: {len(extra)} rows are no leaf of the take, such as {extra[:3]}")
    bad = []
    for r in got:
        try:
            v = read_at(plan, r["path"])
        except (KeyError, IndexError, StopIteration, ValueError, TypeError):
            bad.append((r["path"], "the path does not resolve")); continue
        if not shows(v, r):
            bad.append((r["path"], f"take {v!r}, shown {(r['ctl'] or {}).get('value', r['text'])!r}"))
    need(not bad, f"{where}: {len(bad)} rows do not show the take's value, such as {bad[:3]}")
    return plan, want, got


def check_shape(where, schema, plan, want, got, ctx):
    parts = [p for p in schema.parts if p in plan]
    secs = ti("sections()")
    need([s["part"] for s in secs] == parts, f"{where}: sections are the take's parts in the schema's order: {[s['part'] for s in secs]} against {parts}")
    need(all(s["h3"] for s in secs), f"{where}: every section has an h3")
    heads = ti("heads()")
    need(heads and all(x == ["Name", "Value", "Path"] for x in heads), f"{where}: every table has the heads Name, Value, Path: {[x for x in heads if x != ['Name', 'Value', 'Path']][:2]}")
    order, bad = {}, {"name": [], "ipath": [], "part": [], "summary": [], "order": [], "ctl": [], "select": [], "why": [], "acc": []}
    for r in got:
        p = r["path"]
        if p not in want:
            continue
        v, chain = want[p]
        k = schema.index(p)
        if k is None:
            continue
        row = schema.rows[k]
        # A field under a name of its own (`/exhibit/ratio`) carries that name: "field, ratio".
        free = row["path"].endswith("/*") and not p.split("/")[-1].startswith("@") and not p.split("/")[-1].isdigit()
        if not (r["th"] or "").lower().endswith((f"{row['label']}, {p.split('/')[-1]}" if free else row["label"]).lower()):
            bad["name"].append((p, r["th"], row["label"]))
        if r["ipath"] != p:
            bad["ipath"].append((p, r["ipath"]))
        if r["part"] != p.split("/")[1]:
            bad["part"].append((p, r["part"]))
        if "/@" in p:
            el = chain[-1]
            if not (str(el.get("id", "")) in r["summary"] and str(el.get("name", "")) in r["summary"]):
                bad["summary"].append((p, r["summary"]))
        if r["table"] >= 0:
            if k < order.get(r["table"], -1):
                bad["order"].append((p, row["path"]))
            order[r["table"]] = k
        c = r["ctl"]
        none = "read_only" in row or v is None or v == [] or v == {}
        if none:
            if c:
                bad["ctl"].append((p, "a control on a read-only, null or empty row"))
            if "read_only" in row and row["read_only"] not in r["why"]:
                bad["why"].append((p, r["why"], row["read_only"]))
            continue
        if not c:
            bad["ctl"].append((p, "no control")); continue
        seg = p.split("/")[-1]
        whole_list = isinstance(v, list)
        kind = row["kind"]
        if whole_list:
            ok = c["tag"] == "input" and c["type"] == "text"
        elif kind == "switch":
            ok = c["type"] == "checkbox"
        elif kind == "choice":
            ok = c["tag"] == "select"
            if ok and [o[0] for o in c["options"]] != row["choices"]:
                bad["select"].append((p, [o[0] for o in c["options"]], row["choices"]))
        elif kind in ("number", "whole"):
            lo_hi = row.get("range")
            ok = c["type"] == "number" and c["step"] == ("1" if kind == "whole" else "any") and (lo_hi is None or (num(c["min"]), num(c["max"])) == tuple(lo_hi))
        elif re.fullmatch(r"/shapers/\*/(fields/\*/)?(time_)?variable|/shapers/\*/source", row["path"]):
            # The source's own variables, or the pack's sources: the engine takes them; the value now is one of them.
            vals = [o[0] for o in c["options"]]
            ok = (c["tag"] == "select" and v in vals) or c["tag"] == "input"
        elif kind == "field" or (seg == "kind" and row["label"] == "instrument") or (seg == "layer" and kind == "id"):
            ok = c["tag"] == "select"
            if ok:
                vals = [o[0] for o in c["options"]]
                if kind == "field":
                    have = set(ctx["fields"]); exact = have <= set(vals) <= have | {v}
                elif row["label"] == "instrument":
                    exact = set(ctx["voices"]) <= set(vals) <= set(ctx["voices"]) | {v} and all(t.strip() for _, t in c["options"])
                else:
                    have = {x["id"] for x in plan.get("layers", [])}; exact = have <= set(vals) <= have | {v, ""}
                if not exact or len(vals) != len(set(vals)):
                    bad["select"].append((p, vals[:6]))
        elif kind == "step":
            ok = c["tag"] == "input" and c["type"] == "text" and bool(c["list"]) and set(ctx["steps"]) <= set(c["list"])
        else:
            ok = c["tag"] == "input" and c["type"] == "text"
        if not ok:
            bad["ctl"].append((p, kind, c["tag"], c["type"], c["step"], c["min"], c["max"]))
        name = c["name"].lower()
        if row["label"].lower() not in name or (chain and not any(str(e.get(k2) or "\0").lower() in name for e in chain for k2 in ("name", "id"))):
            bad["acc"].append((p, c["name"]))
    words = {"name": "the name is not the schema's label", "ipath": "td.ipath is not the path", "part": "the row is in another part's section",
             "summary": "the details' summary does not hold the element's name and id", "order": "rows are not in the schema's order",
             "ctl": "the control is not the one for the row's kind", "select": "a select's choices are not the ones the design names",
             "why": "a read-only row does not give the schema's reason", "acc": "a control's name lacks the element or the label"}
    for k, v in bad.items():
        need(not v, f"{where}: {words[k]} ({len(v)} rows), such as {v[:2]}")


def context():
    d = json.loads(raw("render.get"))
    return {"fields": js(sid, f"return {S}.fields()"), "voices": list((d.get("render", d))["shared"]["kinds"]),
            "steps": js(sid, f"return {S}.score().bars.map((b) => b.label)")}


def inspect_tab():
    click("#tab-inspector")
    return bool(h.wait(sid, "!document.getElementById('panel-inspector').hidden && document.querySelector('#panel-inspector tr[data-path]')", 10))


def hit(words, hay):
    return all(any(w in x for x in hay) for w in words)


def search(pack, plan, want):
    got = ti("all()")
    total = len(got)
    top = next((t for t in plan["tracks"] if t.get("name")), plan["tracks"][0])
    queries = ["level", (top.get("name") or top["id"]).split()[0], "STRIP pan", "tracks fixed", "zzqxv"]
    opened = [d["open"] for d in ti("details()")]
    if opened:
        ti("setOpen(arguments[0], arguments[1])", 0, True)
    before = [d["open"] for d in ti("details()")]
    for q in queries:
        words = q.lower().split()
        must, may = set(), set()
        for r in got:
            chain = want.get(r["path"], (None, ()))[1]
            inner = str(chain[-1].get("name", "")).lower() if chain else ""
            base = [(r["th"] or "").lower(), r["path"].lower()]
            if hit(words, base + [inner]):
                must.add(r["path"])
            if hit(words, base + [str(e.get("name", "")).lower() for e in chain]):
                may.add(r["path"])
        ti("search(arguments[0])", q)
        seen = {}

        def settled():
            seen["shown"] = {r["path"] for r in ti("all()") if not r["hidden"]}
            seen["count"] = js(sid, "return document.getElementById('inspcount')?.textContent ?? ''").strip()
            return must <= seen["shown"] <= may and seen["count"] == f"{len(seen['shown'])} of {total} fields"
        t = time.time()
        while not settled() and time.time() - t < 3:
            time.sleep(0.05)
        need(must <= seen["shown"] <= may, f"{pack}: search {q!r} leaves the matching rows ({len(seen['shown'])} shown; {len(must - seen['shown'])} missing, {len(seen['shown'] - may)} extra)")
        need(seen["count"] == f"{len(seen['shown'])} of {total} fields", f"{pack}: search {q!r}: #inspcount says {seen['count']!r}, {len(seen['shown'])} of {total} rows shown")
        ds = ti("details()")
        need(all(d["hidden"] == (d["shown"] == 0) for d in ds if d["rows"]), f"{pack}: search {q!r}: a details is hidden exactly when none of its rows match")
        need(all(d["open"] for d in ds if d["shown"]), f"{pack}: search {q!r}: a details with a match is open")
        need(all(s["hidden"] == (s["shown"] == 0) for s in ti("sections()")), f"{pack}: search {q!r}: a section is hidden exactly when none of its rows match")
    restored = lambda what: need([d["open"] for d in ti("details()")] == before and not any(r["hidden"] for r in ti("all()")) and not any(s["hidden"] for s in ti("sections()")),
                                 f"{pack}: {what} shows every row again and puts the details back as they were")
    ti("search(arguments[0])", ""); time.sleep(0.1); restored("clearing the search")
    ti("search(arguments[0])", "level")
    js(sid, "document.getElementById('inspsearch').focus()"); key_to("\ue00c"); time.sleep(0.1)
    need(js(sid, "return document.getElementById('inspsearch').value") == "", f"{pack}: Escape clears the search")
    restored("Escape")
    need(js(sid, "const i = document.getElementById('inspsearch'); return i.type === 'search' && [...(i.labels || [])].map((l) => l.textContent).concat(i.getAttribute('aria-label') || '').join(' ').includes('Find a field')"),
         f"{pack}: #inspsearch is a search box labelled Find a field")


def show_in_studio(pack, plan):
    n = 0
    buttons = ti("shows()")
    els = {f"/{part}/@{e['id']}": (part, e) for part in ("tracks", "layers") for e in plan.get(part, [])}
    owner = {}
    for b in buttons:
        m = re.match(r"(/(?:tracks|layers)/@[^/]+)/", b["path"] or "")
        if need(m and m.group(1) in els, f"{pack}: each Show in studio button is in a track's or a layer's details ({b['path']})"):
            need(m.group(1) not in owner, f"{pack}: one Show in studio button an element ({m.group(1)})")
            owner[m.group(1)] = b["k"]
    need(set(owner) == set(els), f"{pack}: every layer and track has Show in studio; missing {sorted(set(els) - set(owner))[:4]}")
    compiled = set(state()["tracks"])
    for path, k in owner.items():
        part, e = els[path]
        if part == "tracks" and e["id"] not in compiled:
            continue
        inspect_tab()
        got = ti("show(arguments[0])", k)
        st = state()
        sel = st["sel"]["track" if part == "tracks" else "layer"]
        need(st["tab"] == "studio", f"{pack}: Show in studio opens the Studio tab ({path}: {st['tab']})")
        need(sel == e["id"], f"{pack}: Show in studio selects the element ({path}: selected {sel})")
        need(got["in"] == part and (e.get("name") or e["id"]).lower() in got["words"].lower(), f"{pack}: Show in studio focuses the element's own control under {part} ({path}: focus in {got['in']})")
        n += 1
    info["shown_in_studio"] = info.get("shown_in_studio", 0) + n
    inspect_tab()


def tab_keys(pack):
    sel = lambda t: js(sid, "const t = document.getElementById('tab-' + arguments[0]); return t.getAttribute('aria-selected') === 'true' && !document.getElementById('panel-' + arguments[0]).hidden && document.activeElement === t;", [t])
    need(js(sid, """const t = document.getElementById('tab-inspector'), p = document.getElementById('panel-inspector');
        return t.textContent.trim() === 'Inspector' && t.getAttribute('role') === 'tab' && p.getAttribute('role') === 'tabpanel' && t.previousElementSibling?.id === 'tab-composer';"""),
         f"{pack}: the Inspector tab, its words, roles and place after Composer")
    js(sid, "document.getElementById('tab-composer').click(); document.getElementById('tab-composer').focus()")
    key_to("\ue014"); need(sel("inspector"), f"{pack}: Right from Composer reaches the Inspector tab")
    key_to("\ue014"); need(sel("studio"), f"{pack}: Right from Inspector wraps to Studio")
    key_to("\ue012"); need(sel("inspector"), f"{pack}: Left from Studio wraps to Inspector")
    key_to("\ue011"); key_to("\ue010"); need(sel("inspector"), f"{pack}: End reaches the Inspector tab")
    need(js(sid, "const b = document.querySelector('#phmore button[data-tab=inspector]'); return !!b && b.textContent.trim() === 'Inspector';"), f"{pack}: #phmore holds an Inspector button")


def hidden_costs(pack):
    """No engine call of the Inspector's, and no drawing, while its tab is hidden."""
    if not open_studio(pack):
        return
    tid = state()["tracks"][0]
    edit = """const T = window.__tap, p = document.getElementById('panel-inspector'); let n = 0;
        const o = new MutationObserver((l) => (n += l.length)); o.observe(p, { subtree: true, childList: true, attributes: true, characterData: true });
        T.reset(); window.__studio.setLevel(arguments[0], 0.61); const calls = [...T.calls].map((c) => c[0]).sort(); const k = n + o.takeRecords().length; o.disconnect(); return [calls, k];"""
    never, n1 = js(sid, edit, [tid]); js(sid, f"{S}.undo()")
    inspect_tab(); click("#tab-studio")
    closed, n2 = js(sid, edit, [tid]); js(sid, f"{S}.undo()")
    need("take.schema" not in never + closed, f"{pack}: take.schema is not asked while the Inspector is hidden: {never} {closed}")
    need(never == closed, f"{pack}: an edit makes the same engine calls with the Inspector hidden as before it was opened: {closed} against {never}")
    need(n1 == 0 and n2 == 0, f"{pack}: a hidden Inspector is not drawn ({n1}, {n2} changes to its panel)")


def elsewhere(pack):
    inspect_tab()
    tid = state()["tracks"][0]
    p = f"/tracks/@{tid}/strip/level"
    was = read_at(json.loads(plan_text()), p)
    at = lambda v: h.wait(sid, f"Number(window.__ti.one({json.dumps(p)})?.ctl?.value) === {v}", 5)
    js(sid, f"{S}.setLevel(arguments[0], 0.63)", [tid]); need(at(0.63), f"{pack}: an edit made elsewhere shows in the open Inspector")
    click("#undo"); need(at(was), f"{pack}: Undo shows in the open Inspector")
    rev = state()["rev"]
    js(sid, f"return {S}.relay(arguments[0])", [{"kind": "op", "by": "agent", "take": state()["take"], "rev": rev, "ops": [{"op": "replace", "path": p, "value": 0.57}]}])
    need(at(0.57), f"{pack}: an agent's edit shows in the open Inspector")
    click("#undo")


HOSTILE = '<img src=x onerror="window.__pwned=1"> "] \' \\'


def hostile(pack):
    plan = json.loads(plan_text())
    plan["title"] = HOSTILE
    tid = plan["tracks"][0]["id"]
    plan["tracks"][0]["name"] = HOSTILE
    if plan.get("layers"):
        plan["layers"][0]["name"] = HOSTILE
    js(sid, f"return {S}.importPlan(arguments[0])", [plan])
    if not need(h.wait(sid, f"{S}.state().take === 'opened_test'", 20), f"{pack}: the take with a hostile name opens"):
        return
    inspect_tab()
    r = ti("one(arguments[0])", f"/tracks/@{tid}/name")
    need(r and r["ctl"] and r["ctl"]["value"] == HOSTILE and HOSTILE in r["summary"], f"{pack}: a hostile name shows as text in the row and the summary")
    t = ti("one(arguments[0])", "/title")
    need(t and t["ctl"] and t["ctl"]["value"] == HOSTILE, f"{pack}: a hostile title shows as text")
    ti("search(arguments[0])", '"]'); time.sleep(0.2)
    need(any(not r["hidden"] for r in ti("all()")), f'{pack}: searching for "] finds the hostile name')
    ti("search(arguments[0])", "")
    rev = state()["rev"]
    ti("set(arguments[0], arguments[1])", f"/tracks/@{tid}/strip/mute", True)
    need(state()["rev"] == rev + 1, f"{pack}: a row of the hostile-named track still edits")
    need(js(sid, "return !window.__pwned && !document.querySelector('#panel-inspector img')"), f"{pack}: no markup from a take's text")
    need(not js(sid, f"return {S}.diag.errors"), f"{pack}: no page errors with a hostile name: {js(sid, f'return {S}.diag.errors')[:2]}")


# ---- Slice 4 ----------------------------------------------------------------------------
def candidates(v, row, r, plan, schema, path, steps):
    c, kind = r["ctl"], row["kind"]
    lo, hi = row.get("range", (None, None))
    inside = lambda x: (lo is None or x >= lo) and (hi is None or x <= hi)
    if isinstance(v, list):
        item = schema.row(path + "/0") or {}
        ik = item.get("kind")
        out = []
        if v and all(isinstance(x, (int, float)) and not isinstance(x, bool) for x in v):
            whole = ik == "whole" or all(isinstance(x, int) for x in v)
            step = 1 if whole else 0.05
            for x in (v[-1] + step, v[-1] - step, v[0] + step):
                x = int(x) if whole else round(x, 4)
                out.append(v[:-1] + [x])
            out += [v[:-1], list(reversed(v))]
        elif ik == "step":
            labels = c["list"] or steps
            for d in (1, -1):
                if all(x in labels and 0 <= labels.index(x) + d < len(labels) for x in v):
                    out.append([labels[labels.index(x) + d] for x in v])
            out.append([labels[1], labels[-2]] if len(labels) > 3 else v[::-1])
        else:
            out += [v[:-1], list(reversed(v))]
        return [x for x in out if x and x != v][:4]
    if kind == "switch":
        return [not v]
    if c["tag"] == "select":
        return [o[0] for o in c["options"] if o[0] != str(v) and o[0] != ""][:8]
    if kind in ("number", "whole"):
        if kind == "whole":
            xs = [int(v) + 1, int(v) - 1, int(v) + 2, int(v) * 2, int(v) // 2, int(lo if lo is not None else 0), int(hi if hi is not None else v + 10)]
        else:
            xs = [round(v * 0.9, 4), round(v + 0.05, 4), round(v - 0.05, 4)] + ([round((lo + hi) / 2, 4), lo, hi] if lo is not None else [round(v + 1, 4)])
        out = []
        for x in xs:
            if inside(x) and x != v and x not in out:
                out.append(x)
        return out[:6]
    if isinstance(v, str) and re.fullmatch(r"\d{4}-\d\d-\d\d", v):
        return [str(datetime.date.fromisoformat(v) + datetime.timedelta(days=d)) for d in (1, -1)]
    if kind == "step":
        labels = c["list"] or []
        k = labels.index(v) if v in labels else 0
        return [labels[j] for j in (k + 1, k - 1, k + 2) if 0 <= j < len(labels) and labels[j] != v]
    if path.endswith("/texture_station"):
        return [s for x in plan["shapers"] for y in x.get("voices", []) for s in y.get("stations", []) if s != v][:2] + [f"{v}x"]
    if path.endswith("/steps"):
        # An even pulse turned by a cell is itself, which is no edit to try.
        return [t for t in (v[1:] + v[:1], v.replace("x", ".", 1), v.replace(".", "x", 1)) if t != v]
    return [f"{v} x"]


def same(a, b, whole):
    """Equal, with the same JSON type (a whole row writes a whole number)."""
    if isinstance(a, list) or isinstance(b, list):
        return isinstance(a, list) and isinstance(b, list) and len(a) == len(b) and all(same(x, y, whole) for x, y in zip(a, b))
    if isinstance(a, bool) or isinstance(b, bool):
        return a is b
    if isinstance(a, (int, float)) and isinstance(b, (int, float)):
        return a == b and (not whole or isinstance(a, int))
    return type(a) is type(b) and a == b


def typed(v):
    if isinstance(v, bool):
        return v
    if isinstance(v, list):
        return (", " if len(v) % 2 else " ").join(str(x) for x in v)
    return str(v)


def undo_to(where, before):
    click("#undo")
    return need(plan_text() == before, f"{where}: Undo gives the same plan bytes")


def refusal(where, path, before, rev, log0, value_was):
    """No edit, the reason in the row and tied to the control, one Log line, the take's value back."""
    log1 = log_texts()
    r = ti("one(arguments[0])", path)
    need(state()["rev"] == rev and plan_text() == before, f"{where}: a refused value makes no edit")
    need(logged(log0, log1) == 1, f"{where}: a refusal goes to the Log once ({logged(log0, log1)} messages)")
    if need(r and r["ctl"], f"{where}: the row and its control are still there after a refusal"):
        need(r["refused"], f"{where}: the reason is in the row's .irefused")
        need(r["ctl"]["tied"], f"{where}: .irefused is tied to the control with aria-describedby")
        need(shows(value_was, r), f"{where}: the control goes back to the take's value ({r['ctl']['value']!r}, take {value_was!r})")
    return r["refused"] if r else ""


def one_edit(where, path, row, plan, schema):
    """One change through the row's control. True when the engine accepted one."""
    before = plan_text()
    v = read_at(plan, path)
    r = ti("one(arguments[0])", path)
    if not need(r and r["ctl"], f"{where}: the row has a control"):
        return None
    cands, reason = candidates(v, row, r, plan, schema, path, context()["steps"] if isinstance(v, list) else []), "no other value to choose"
    for new in cands:
        take, rev, log0 = state()["take"], state()["rev"], log_texts()
        got = ti("set(arguments[0], arguments[1])", path, typed(new))
        if got != "ok":
            need(False, f"{where}: {got} for {new!r}"); continue
        rev1 = state()["rev"]
        if rev1 == rev:
            reason = refusal(where, path, before, rev, log0, v)
            continue
        entry = json.loads(raw("take.log", {"take": take, "after": rev}))["log"]
        need(rev1 == rev + 1 and len(entry) == 1, f"{where}: one new log entry ({rev1 - rev})")
        ops = entry[-1]["ops"]
        whole = row["kind"] == "whole" or (isinstance(v, list) and (schema.row(path + "/0") or {}).get("kind") == "whole")
        need(len(ops) == 1 and ops[0]["op"] == "replace" and ops[0]["path"] == path and same(ops[0].get("value"), new, whole),
             f"{where}: one op, replace {path} {new!r}; got {[(o['op'], o['path'], o.get('value')) for o in ops]}")
        need(logged(log0, log_texts()) == 1, f"{where}: an edit is said once ({logged(log0, log_texts())} messages)")
        after = ti("one(arguments[0])", path)
        if after:  # an engine may leave a default out of the take, and the row then goes
            need(shows(read_at(json.loads(plan_text()), path), after), f"{where}: the row shows the new value")
            need(ti("same(arguments[0])", path), f"{where}: the page is patched, not redrawn (the control was replaced)")
            need(not after["refused"], f"{where}: a good edit clears the row's refusal")
        undo_to(where, before)
        back = ti("one(arguments[0])", path)
        need(back and shows(v, back), f"{where}: after Undo the row shows the old value")
        return True
    return reason or "refused with no reason"


def edits(pack, take, schema, done):
    plan = json.loads(plan_text())
    for path, v, _ in leaves(plan):
        k = schema.index(path)
        if k is None or k in done:
            continue
        row = schema.rows[k]
        if "read_only" in row or v is None or v == [] or v == {}:
            continue
        where = f"{pack}/{take} {row['path']}"
        got = one_edit(where, path, row, plan, schema)
        info["rows_tried"] += 1
        if got is True:
            done.add(k); info["never_accepted"].pop(row["path"], None)
        elif got is not None:
            info["never_accepted"][row["path"]] = f"{pack}/{take} {path}: {got}"
        if A.planted:
            return


def refusals(pack, plan, schema):
    """Values the page refuses before the engine is asked."""
    picks = {}
    for path, v, _ in leaves(plan):
        row = schema.row(path)
        if row and "range" in row and "read_only" not in row and isinstance(v, (int, float)) and not isinstance(v, bool) and row["kind"] in ("number", "whole") and ti("one(arguments[0])", path):
            picks.setdefault(row["kind"], (path, row, v))
    need("number" in picks and "whole" in picks, f"{pack}: a number row and a whole-number row with a range to refuse on ({list(picks)})")
    for kind, (path, row, v) in picks.items():
        lo, hi = row["range"]
        cases = [("above the range", str(hi + 1)), ("below the range", str(lo - 1)), ("an empty box", ""), ("not a number", None)]
        if kind == "whole":
            cases.append(("a fraction", str(lo + 0.5)))
        for what, val in cases:
            where = f"{pack} {path}, {what}"
            before, rev, log0 = plan_text(), state()["rev"], log_texts()
            js(sid, "window.__tap.reset()")
            if val is None:  # a number box takes no letters by script: they are typed
                if not need(ti("focus(arguments[0])", path), f"{where}: the control takes focus"):
                    continue
                h.chord(sid, CTRL, "a"); key_to("abc"); key_to(TAB)
            else:
                ti("set(arguments[0], arguments[1])", path, val)
            asked = js(sid, "return [...window.__tap.calls].filter((c) => c[0] === 'take.op').length")
            need(asked == 0, f"{where}: refused in the page, the engine not asked ({asked} take.op)")
            refusal(where, path, before, rev, log0, v)
        good = v + 1 if v + 1 <= hi else v - 1
        before = plan_text()
        ti("set(arguments[0], arguments[1])", path, str(good))
        r = ti("one(arguments[0])", path)
        need(r and not r["refused"], f"{pack} {path}: the next good edit clears the refusal")
        undo_to(f"{pack} {path}", before)


def focus_and_commit(pack, plan):
    tid = state()["tracks"][0]
    for path, what in ((f"/tracks/@{tid}/strip/level", "a number"), (f"/tracks/@{tid}/strip/mute", "a switch")):
        where = f"{pack} {path}"
        before, rev = plan_text(), state()["rev"]
        if not need(ti("focus(arguments[0])", path), f"{where}: the control takes focus"):
            continue
        need(ti("expectNext(arguments[0])", path), f"{where}: something follows the control")
        if what == "a number":
            h.chord(sid, CTRL, "a"); key_to("0.73")
            need(state()["rev"] == rev, f"{where}: typing alone commits nothing")
            key_to(TAB)
        else:
            key_to(" "); key_to(TAB)
        time.sleep(0.1)
        need(state()["rev"] == rev + 1, f"{where}: {what} commits one edit ({state()['rev'] - rev})")
        need(ti("atNext()"), f"{where}: after the change and Tab, focus is on the next control: {ti('active()')}")
        ti("set(arguments[0], arguments[1])", path, ti("one(arguments[0])", path)["ctl"]["checked"] if what != "a number" else ti("one(arguments[0])", path)["ctl"]["value"])
        need(state()["rev"] == rev + 1, f"{where}: an unchanged value makes no edit")
        undo_to(where, before)


def rows_change(pack, schema, plan):
    """A track added and removed with the Inspector open: details, search and focus are kept."""
    tid = state()["tracks"][0]
    path = f"/tracks/@{tid}/strip/level"
    used = {x["id"] for x in plan.get("layers", [])}
    field = next((f for f in js(sid, f"return {S}.fields()") if f not in used and not re.search(r"_n$|_flag$", f)), None)
    if field is None:
        info.setdefault("no_free_field", []).append(pack); return
    ti("openAll(arguments[0])", path); ti("focus(arguments[0])", path)
    opened = lambda: {d["first"] for d in ti("details()") if d["open"]}
    was, top = opened(), js(sid, "return document.activeElement.getBoundingClientRect().top")
    rev = state()["rev"]
    js(sid, f"{S}.add(arguments[0], 'notes')", [field])
    if not need(state()["rev"] == rev + 1, f"{pack}: a track is added from {field}"):
        return
    time.sleep(0.2)
    for when in ("a track added", "Undo of the added track"):
        check_rows(f"{pack} after {when}", schema)
        need(was <= opened(), f"{pack}: after {when}, open details stay open")
        a = ti("active()")
        need(a["path"] == path, f"{pack}: after {when}, focus is on the same row's control ({a})")
        need(abs(js(sid, "return document.activeElement.getBoundingClientRect().top") - top) < 60, f"{pack}: after {when}, the scroll place is kept")
        if when == "a track added":
            js(sid, f"{S}.undo()"); time.sleep(0.2)
    ti("search(arguments[0])", "level")
    js(sid, f"{S}.add(arguments[0], 'notes')", [field]); time.sleep(0.2)
    hay = {r["path"]: r["hidden"] for r in ti("all()")}
    need(js(sid, "return document.getElementById('inspsearch').value") == "level" and any(hay.values()), f"{pack}: the search is kept when the rows change")
    js(sid, f"{S}.undo()"); ti("search(arguments[0])", "")


def loop_edits(pack, schema):
    js(sid, f"{S}.loop(true)")
    inspect_tab()
    plan = json.loads(plan_text())
    if not need(plan.get("loop_span") and plan.get("loop_on") is True, f"{pack}: a loop turned on is in the take"):
        return
    check_rows(f"{pack} with a loop", schema)
    bars = js(sid, f"return {S}.score().bars.map((b) => b.label)")
    a, b = (bars.index(x) for x in plan["loop_span"])
    na, nb = (a + 1, b) if b - a > 2 else (a, b + 1) if b + 1 < len(bars) else (a - 1, b)
    ti("set(arguments[0], arguments[1])", "/loop_span", f"{bars[na]} {bars[nb]}")
    got = js(sid, f"return [{S}.state().loop, Number(document.getElementById('loopa').value), Number(document.getElementById('loopb').value)]")
    need(got == [[na, nb], na, nb], f"{pack}: an edit to /loop_span reaches the player and the loop controls ({got}, want {[na, nb]})")
    ti("set(arguments[0], arguments[1])", "/loop_on", False)
    got = js(sid, f"return [{S}.state().loop, document.getElementById('loop').getAttribute('aria-pressed')]")
    need(got == [None, "false"], f"{pack}: unchecking /loop_on turns the loop off ({got})")


# ---- Slice 5 ----------------------------------------------------------------------------
SUM = re.compile(r"(-?\d[\d.]*(?:e[+-]?\d+)?)(?:\s*[^\d,]*?)\s+to\s+(-?\d[\d.]*(?:e[+-]?\d+)?)[^,]*?,?\s*median\s+(-?\d[\d.]*(?:e[+-]?\d+)?)")


def near(shown, x):
    """A printed number is x, to the digits it prints and fmtAxis's own (0, 1 or 2 places)."""
    places = len(shown.split(".")[1]) if "." in shown and "e" not in shown else 0
    fm = 0.5 if abs(x) >= 100 else 0.05 if abs(x) >= 10 else 0.005
    return abs(float(shown) - x) <= max(fm, 0.5 * 10 ** -places if places else 0) + 1e-9


def check_table(where, tid, plant=False):
    """The open Table against the field: cells, counts, then each column's sort."""
    f, of = ti("fieldOf(arguments[0])", tid)
    want = ti("columns(arguments[0], arguments[1])", f, of)
    t = ti("table()")
    n, cols = len(want["labels"]), want["cols"]
    heads = t["heads"]
    if not need(len(heads) == len(cols) + 1, f"{where}: a Step column and {len(cols)} value columns ({len(heads)} heads)"):
        return
    need(all(x["scope"] == "col" and x["button"] for x in heads), f"{where}: each column head is th[scope=col] with a button.edasort holding its name")
    rows = t["rows"]
    need(len(rows) == n and [r[0] for r in rows] == [str(k) for k in range(n)] and [r[1] for r in rows] == want["labels"], f"{where}: {n} rows with data-step in step order")
    bad = [(k, c) for c in range(len(cols)) for k in range(min(n, len(rows))) if rows[k][2][c] != want["printed"][c][k]]
    need(not bad, f"{where}: {len(bad)} cells are not the field's value, first (step, column) {bad[:3]}")
    for c, col in enumerate(cols):
        fin = sorted(x for x in col if x is not None)
        gaps, got = n - len(fin), heads[c + 1]["sum"]
        info["columns"] += 1; info["gap_columns"] += bool(gaps)
        need(heads[c + 1]["under"], f"{where}: .edasum is under the column's button")
        if not fin:
            need(re.search(rf"no values,\s*{gaps} gaps?", got), f"{where} column {c + 1}: a column of gaps says 'no values, {gaps} gaps' ({got!r})")
            continue
        m = re.search(r"(\d+) values?,\s*(\d+) gaps?", got)
        need(m and (int(m[1]), int(m[2])) == (len(fin), gaps), f"{where} column {c + 1}: {len(fin)} values, {gaps} gaps ({got!r})")
        m = SUM.search(got[m.end():] if m else got)
        med = statistics.median(fin)
        need(m and near(m[1], fin[0]) and near(m[2], fin[-1]) and near(m[3], med), f"{where} column {c + 1}: {fin[0]} to {fin[-1]}, median {med} ({got!r})")
    before, rev = plan_text(), state()["rev"]
    gappy = [c for c, col in enumerate(cols) if any(x is None for x in col) and any(x is not None for x in col)]
    tied = [c for c, col in enumerate(cols) if len(set(col)) < len(col)]
    pick = sorted({0, 1} | {c + 1 for c in gappy[:2]} | {c + 1 for c in tied[:1]})
    for c in pick:
        if c > len(cols):
            continue
        for press, sort in enumerate(("ascending", "descending", None), 1):
            if c == 0:
                order = list(range(n))[::-1] if press == 2 else list(range(n))
            elif sort is None:
                order = list(range(n))
            else:
                x, sign = cols[c - 1], 1 if sort == "ascending" else -1
                order = sorted(range(n), key=lambda k: (x[k] is None, 0 if x[k] is None else sign * x[k], k))
            got = ti("press(arguments[0])", c)
            t2 = ti("table()")
            seen = [int(r[0]) for r in t2["rows"] if r[0] is not None]
            what = f"{where} column {c}, press {press}"
            if not need(seen == order, f"{what}: rows {'in step order' if not sort else sort + ', gaps last, ties in step order'} (first wrong at {next((i for i, (a, b) in enumerate(zip(seen, order)) if a != b), len(seen))})"):
                return
            sorts = [x["sort"] for x in t2["heads"]]
            need((sorts[c] == sort if sort else sorts[c] in (None, "none")) and all(s in (None, "none") for i, s in enumerate(sorts) if i != c), f"{what}: aria-sort {sorts}")
            need(got["focus"], f"{what}: focus stays on the pressed button")
            need(0 < len(got["said"].split()) <= 8, f"{what}: the change of order is said in at most eight words ({got['said']!r})")
    need(plan_text() == before and state()["rev"] == rev, f"{where}: sorting leaves plan.get the same bytes and makes no edit")


def has_table(tid):
    js(sid, f"{S}.selectTrack(arguments[0])", [tid])
    return ti("openTable()")


def tables(pack, seen):
    click("#tab-studio")
    for tid in state()["tracks"]:
        key = tuple(ti("fieldOf(arguments[0])", tid))
        if not key[0] or key in seen or not has_table(tid):
            continue
        seen.add(key)
        check_table(f"{pack} table {key[0]}", tid)
        ti("closeTable()")


def invented():
    """40 days at three places: ties and gaps, only gaps, and negative values with gaps."""
    n = 40
    sites = [{"id": i, "name": f"Site {i}", "lat": 49 + k / 10, "lon": -118} for k, i in enumerate("abc")]
    level = [None if i % 7 == 3 else float(3 + i % 5) for i in range(n)] + [None] * n + [None if i % 9 == 2 else float((i * 7) % 11 - 5) for i in range(n)]
    v = {"time": {"dims": ["time"], "dtype": "f64", "units": "days since 2001-01-01", "attributes": {"calendar": "standard"}},
         "level": {"dims": ["site", "time"], "dtype": "f64", "units": "m", "attributes": {"long_name": "invented level", "statistic": "mean", "licence": "Invented Licence 1.0"}}}
    return json.dumps({"schema": "sg-source-json/2", "descriptor": {"id": "gappy", "kind": "sg-source-json", "dims": {"site": 3, "time": n}, "variables": v, "site_dim": "site", "sites": sites},
                       "arrays": {"time": list(range(n)), "level": level}})


def invented_table():
    ok = js(sid, f"return {S}.openOwn([{{ name: 'gappy.json', text: arguments[0] }}])", [invented()])
    if not need(ok, f"invented source: it opens ({log_texts()[:1]})"):
        return
    field = next(f for f in js(sid, f"return {S}.fields()") if f.endswith("level"))
    if not state()["tracks"]:
        js(sid, f"{S}.add(arguments[0], 'notes')", [field])
    for tid in state()["tracks"]:
        if ti("fieldOf(arguments[0])", tid)[0] and has_table(tid):
            check_table("invented table", tid); return
    need(False, "invented source: no track with a Table")


# ---- The run ------------------------------------------------------------------------------
def planted():
    """Each fault the design names, put in at run time: the check must pass without it and fail with it."""
    pack, caught = PACKS[0], {}

    def trial(name, plant, check):
        fails.clear()
        open_studio(pack); plant_off = list(fails); check(None); clean = list(fails)
        fails.clear()
        open_studio(pack); unopened = list(fails); fails.clear(); check(plant); got = list(fails)
        fails.clear()
        if clean or plant_off or unopened:
            need(False, f"planted {name}: the check does not pass without the fault: {(plant_off + clean + unopened)[:2]}")
        elif not got:
            need(False, f"planted {name}: not caught")
        else:
            caught[name] = got[0]
        return list(fails)

    out = []

    def leaf_out(plant):
        inspect_tab()
        if plant:
            js(sid, """const p = document.getElementById('panel-inspector'), gone = () => p.querySelector('tr[data-path^="/tracks/"]')?.remove();
                const path = p.querySelector('tr[data-path^="/tracks/"]').dataset.path, drop = () => [...p.querySelectorAll('tr[data-path]')].filter((r) => r.dataset.path === path).forEach((r) => r.remove());
                drop(); new MutationObserver(drop).observe(p, { subtree: true, childList: true });""")
        check_rows("rows", Schema(raw("take.schema")))

    def neighbour(plant):
        inspect_tab()
        if plant:  # every replace from here lands on a sibling key (page_tap.js)
            js(sid, "window.__tap.neighbour = true")
        schema, plan = Schema(raw("take.schema")), json.loads(plan_text())
        path = "/clock/step_seconds"  # its neighbour, the lead-in, takes the same kind of value
        need(path in {p for p, _, _ in leaves(plan)} and "lead_in_seconds" in plan["clock"], f"planted: {pack} has a step length with a lead-in beside it")
        one_edit(f"planted {path}", path, schema.row(path), plan, schema)

    def gaps_zero(plant):
        if plant:  # after the page's own sort, the rows are sorted again with gaps as zero
            js(sid, """document.addEventListener('click', (e) => {
                const b = e.target.closest?.('button.edasort'); if (!b) return;
                const th = b.closest('th'), sort = th.getAttribute('aria-sort'), col = [...th.parentElement.children].indexOf(th), body = th.closest('table').tBodies[0];
                if (!col || !['ascending', 'descending'].includes(sort)) return;
                const sign = sort === 'ascending' ? 1 : -1, val = (r) => { const t = r.cells[col].textContent; return t === 'gap' ? 0 : Number(t); };
                body.append(...[...body.rows].sort((x, y) => sign * (val(x) - val(y)) || x.dataset.step - y.dataset.step));
              });""")
        invented_table()

    for name, fn in (("a leaf left out", leaf_out), ("a cell writes to a neighbour's path", neighbour), ("gaps sorted as zero", gaps_zero)):
        if not info["has_sort" if fn is gaps_zero else "has_inspector"]:
            out.append(f"planted {name}: not run, the slice is not in this page")
            continue
        out += trial(name, True, fn)
    info["caught"] = caught
    fails.clear(); fails.extend(out)


t0 = time.time()
try:
    sid = h.session(1)
    open_studio(PACKS[0])
    info["has_inspector"] = js(sid, "return !!(document.getElementById('tab-inspector') && document.getElementById('panel-inspector'))")
    need(info["has_inspector"], "no Inspector tab (#tab-inspector, #panel-inspector): slices 3 and 4 are not in this page")
    info["has_sort"] = False
    for tid in state()["tracks"]:
        if has_table(tid):
            info["has_sort"] = js(sid, "return !!document.querySelector('.popover table thead button.edasort')")
            ti("closeTable()"); break
    need(info["has_sort"], "the EDA Table has no sort buttons (button.edasort): slice 5 is not in this page")
    if A.planted:
        missing = list(fails); planted(); fails[:0] = missing
    elif info["has_inspector"] or info["has_sort"]:
        done, seen, schema = set(), set(), None
        for k, pack in enumerate(PACKS):
            start = time.time()
            if not open_studio(pack):
                continue
            schema = Schema(raw("take.schema"))
            for i, take in enumerate(TAKES[pack]):
                if not need(P.open_take(h, sid, take), f"{pack}: take {take} opens"):
                    continue
                info["takes"] += 1
                if info["has_sort"]:
                    tables(pack, seen)
                if not info["has_inspector"] or not need(inspect_tab(), f"{pack}/{take}: the Inspector opens with rows"):
                    continue
                plan, want, got = check_rows(f"{pack}/{take}", schema)
                check_shape(f"{pack}/{take}", schema, plan, want, got, context())
                if i == 0:
                    search(pack, plan, want)
                    show_in_studio(pack, plan)
                edits(pack, take, schema, done)
            if info["has_inspector"]:
                if need(open_studio(pack), f"{pack}: opens again") and need(inspect_tab(), f"{pack}: the Inspector opens"):
                    plan = json.loads(plan_text())
                    refusals(pack, plan, schema)
                    focus_and_commit(pack, plan)
                    elsewhere(pack)
                    rows_change(pack, schema, plan)
                    loop_edits(pack, schema)
                    if k == 0:
                        tab_keys(pack)
                        hostile(pack)
                        hidden_costs(pack)
                        need(open_studio(pack, "#inspector") and h.wait(sid, "document.getElementById('tab-inspector').getAttribute('aria-selected') === 'true' && !document.getElementById('panel-inspector').hidden && !!document.querySelector('#panel-inspector tr[data-path]')", 10),
                             f"{pack}: #inspector in the address opens the tab")
            need(not js(sid, f"return {S}.diag.errors.filter((e) => !/samples/.test(e) && !/refused|range|must/i.test(e))"),
                 f"{pack}: no page errors: {js(sid, f'return {S}.diag.errors')[:3]}")
            print(f"{pack}: {time.time() - start:.0f} s, {len(fails)} failures so far", file=sys.stderr, flush=True)
        if info["has_sort"]:
            open_studio(PACKS[0]); invented_table()
        if info["has_inspector"] and schema:
            # The phone layout: the third button of the Sources panel opens the tab.
            h.call("DELETE", f"/session/{sid}"); sid = h.session(1, size=(500, 900)); open_studio(PACKS[0])
            click("#phnav [data-ph=more]")
            need(click("#phmore button[data-tab=inspector]") and h.wait(sid, "!document.getElementById('panel-inspector').hidden", 5), "phone: the Inspector button in #phmore opens the tab")
            need(js(sid, "return document.documentElement.scrollWidth <= innerWidth + 1"), "phone: the Inspector does not scroll the page sideways")
except (RuntimeError, OSError) as e:
    need(False, f"stopped: {str(e)[:600]}")
finally:
    h.close()
if info["never_accepted"]:
    print("rows the engine never accepted a new value for:", file=sys.stderr)
    for k, v in sorted(info["never_accepted"].items()):
        print(f"  {k}: {v}", file=sys.stderr)
info["seconds"] = round(time.time() - t0)
result = {"failures": fails, **info}
(OUT / "inspector.json").write_text(json.dumps(result, indent=1), encoding="utf-8")
print(json.dumps(result, indent=1))
sys.exit(1 if fails else 0)
