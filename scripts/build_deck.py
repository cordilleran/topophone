"""The demo deck: one static site with a front page of songs, a roll for each (it plays from the
file alone: the score, its samples and its chart), and the studio itself under studio/.

  python3 -I scripts/build_deck.py <sg binary> <built web folder> <out dir>

The built web folder is the studio as it ships in the release zip (web/ with pkg/ and the data
the build makes). The songs are the DECK list below, each a catalogue entry and one of its takes.
Writes <out>/index.html, <out>/rolls/<entry>.html, <out>/studio/ and the licences; refuses a non-empty out dir."""
import base64
import hashlib
import html
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

DECK = [  # (catalogue entry, take plan), in the order of the page
    ("midway", "take_midway_cut"),
    ("superior", "take_superior_starter"),
    ("okanagan", "take_okanagan_starter"),
    ("granby", "take_granby_starter"),
    ("snow", "take_snow_starter"),
]
ROOT = Path(__file__).resolve().parent.parent
# Left out of the studio copy, at the top of web/ only: the private folders, and the web/ files that
# scripts/release_tree.sh removes from the public tree (read from its rm line, so the lists agree).
RELEASE_DROP = set(re.findall(r'"\$OUT"/web/([^\s"]+)', (ROOT / "scripts/release_tree.sh").read_text(encoding="utf-8")))
TOP_DROP = {"try", "listen", "media"} | RELEASE_DROP


def main():
    if len(sys.argv) != 4:
        sys.exit(__doc__)
    sg, web, out = Path(sys.argv[1]).resolve(), Path(sys.argv[2]).resolve(), Path(sys.argv[3]).resolve()
    if out == web or web in out.parents:
        sys.exit(f"build_deck: {out} is inside the web folder")
    if out.exists() and (not out.is_dir() or any(out.iterdir())):
        sys.exit(f"build_deck: {out} is not an empty folder")
    for need in ("studio.html", "pkg", "data/catalogue.json"):
        if not (web / need).exists():
            sys.exit(f"build_deck: {web} has no {need}: give the built web folder")
    for eid, _ in DECK:
        if not re.fullmatch(r"[a-z0-9_-]+", eid):
            sys.exit(f"build_deck: {eid!r} is not a plain entry id")


    def drop(d, names):
        return [n for n in names if n.endswith(".map") or (Path(d) == web and n in TOP_DROP)]


    # Every song is checked against the catalogue before anything is written.
    cat = {e["id"]: e for e in json.loads((web / "data/catalogue.json").read_text(encoding="utf-8"))["entries"]}
    for eid, plan in DECK:
        if not any(p["name"] == plan for p in cat.get(eid, {}).get("plans", [])):
            sys.exit(f"build_deck: the catalogue has no {eid} with the take {plan}")
    out.mkdir(parents=True, exist_ok=True)
    shutil.copytree(web, out / "studio", ignore=drop)
    pats = [re.escape(n) for n in RELEASE_DROP if n.endswith((".html", ".js"))]
    named = re.compile("|".join(pats)) if pats else None
    left = [f for f in (out / "studio").rglob("*") if named and f.suffix in (".html", ".js") and named.search(f.read_text(encoding="utf-8", errors="replace"))]
    if left:
        sys.exit(f"build_deck: {left[0]} names a file the release leaves out")
    for f in ("LICENSE", "DATA-LICENSES.md"):
        shutil.copy2(ROOT / f, out / f)
    (out / "README.md").write_text("The demo deck of [Topophone](https://github.com/cordilleran/topophone), built by "
                                   "`scripts/build_deck.py`. Code Apache-2.0 (LICENSE); data under the licences in DATA-LICENSES.md.\n",
                                   encoding="utf-8")
    (out / "rolls").mkdir()
    cards = []
    with tempfile.TemporaryDirectory(prefix=out.name + ".work.", dir=out.parent) as wd:
        work = Path(wd)
        for eid, plan in DECK:
            e = cat[eid]
            roll = out / "rolls" / f"{eid}.html"
            env = {**os.environ, "ROLL_WORK": str(work)}
            r = subprocess.run([sys.executable, "-I", str(ROOT / "scripts/roll.py"), str(sg), eid, plan, str(roll)],
                               env=env, capture_output=True, text=True, check=False)
            if r.returncode != 0:
                sys.exit(f"build_deck: the roll for {eid} failed:\n{r.stderr[-800:]}")
            info = json.loads(r.stdout.strip().splitlines()[-1])
            mb = roll.stat().st_size / 1e6
            label = next(p["label"] for p in e["plans"] if p["name"] == plan)
            cards.append(f"""<li class="card">
  <h2>{html.escape(e["title"])}</h2>
  <p>{html.escape(e.get("lede") or "")}</p>
  <p class="go"><a href="rolls/{eid}.html">Play the roll</a> <span class="note">({html.escape(label)}; {int(info["notes"])} notes over {int(info["bars"])} steps; {mb:.1f} MB)</span>
  · <a href="studio/studio.html?pack={eid}">Open it in the studio</a></p>
  <details><summary>Data and credits</summary><p class="note">{html.escape(e.get("credits") or "")}</p></details>
</li>""")
    page = f"""<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'">
<title>Topophone: songs from geographic data</title>
<style>
:root {{ color-scheme: dark light; --bg: #0f1820; --ink: #e8edf2; --mute: #9aa8b5; --line: #2a3a48; --accent: #e8a04a; }}
@media (prefers-color-scheme: light) {{ :root {{ --bg: #fbfaf7; --ink: #1d2730; --mute: #55636f; --line: #d5dbe0; --accent: #a65f00; }} }}
body {{ background: var(--bg); color: var(--ink); font: 1.05rem/1.55 "Noto Serif", Georgia, serif; max-width: 52rem; margin: 2rem auto; padding: 0 1.2rem; }}
h1 {{ font-size: 1.9rem; line-height: 1.2; margin: 0.2rem 0 0.6rem; }}
h2 {{ font-size: 1.25rem; margin: 0 0 0.3rem; }}
.kicker {{ font: 0.78rem "DejaVu Sans Mono", monospace; color: var(--accent); }}
.note {{ color: var(--mute); font: 0.88rem/1.45 "Noto Sans", sans-serif; }}
ol {{ list-style: none; padding: 0; }}
.card {{ border-top: 1px solid var(--line); padding: 1rem 0; }}
.go {{ font: 1rem/1.6 "Noto Sans", sans-serif; }}
a {{ color: inherit; text-underline-offset: 3px; }}
a:focus-visible, summary:focus-visible {{ outline: 2px solid var(--accent); outline-offset: 2px; }}
summary {{ cursor: pointer; font: 0.88rem "Noto Sans", sans-serif; color: var(--mute); }}
</style>
</head>
<body>
<p class="kicker">Topophone</p>
<h1>Songs from geographic data</h1>
<p>Each song below is a river, a lake, a well or the snow above them, turned into sound by <a href="https://github.com/cordilleran/topophone">Topophone</a>, an open studio for data sonification in the browser. A roll is one page that plays the song, with a chart of the data and a lane for each voice under it, and says what each step holds. Open the same take in the studio to hear how it is made and change it.</p>
<p class="note">Desktop Firefox or Chrome work best; phones play too. Nothing is sent anywhere: the pages read only their own files.</p>
<ol>
{chr(10).join(cards)}
</ol>
<p class="note">Code Apache-2.0, words and examples CC BY 4.0; each data source under its own licence, listed with each song and in the repository's DATA-LICENSES.md.</p>
</body>
</html>
"""
    # The page's one style block is allowed by its hash, not by 'unsafe-inline'.
    style = re.search(r"<style>(.*?)</style>", page, re.DOTALL).group(1)
    page = page.replace("style-src 'unsafe-inline'", f"style-src 'sha256-{base64.b64encode(hashlib.sha256(style.encode()).digest()).decode()}'")
    if "'unsafe-inline'" in page:
        sys.exit("build_deck: the page's CSP still allows 'unsafe-inline'")
    (out / "index.html").write_text(page, encoding="utf-8")
    (out / ".nojekyll").write_text("", encoding="utf-8")
    print(json.dumps({"deck": str(out), "songs": len(cards)}))


if __name__ == "__main__":
    main()
