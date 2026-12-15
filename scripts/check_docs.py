"""The docs check: every relative link in the repo's Markdown resolves, and every example take in
docs/examples compiles through the engine (with the sg binary, when one is given or built).
Usage: python3 -I scripts/check_docs.py [path to sg]"""
import os, re, shutil, subprocess, sys, tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
bad = []
md = subprocess.run(["git", "-C", str(ROOT), "ls-files", "--cached", "--others", "--exclude-standard", "*.md"], capture_output=True, text=True).stdout.split()
md = md or [str(p.relative_to(ROOT)) for p in ROOT.rglob("*.md") if "target" not in p.parts]
for f in md:
    text = (ROOT / f).read_text(encoding="utf-8")
    text = re.sub(r"```.*?```", "", text, flags=re.S)  # code blocks hold commands, not links
    for link in re.findall(r"\]\(([^)\s]+)\)", text):
        if re.match(r"^[a-z]+:|^#|^mailto:", link) or link == "DEMO-URL":
            continue
        target = (ROOT / f).parent / link.split("#")[0]
        if not target.exists():
            bad.append(f"{f}: broken link {link}")
print(f"links: {len(md)} files checked")

T = os.environ.get("CARGO_TARGET_DIR") or ("/target" if Path("/target").is_dir() else str(ROOT / "target"))
sg = sys.argv[1] if len(sys.argv) > 1 else str(Path(T) / "release" / "sg")
if Path(sg).exists():
    out = Path(tempfile.mkdtemp(prefix="docs-"))
    r = subprocess.run([sg, "batch", str(ROOT / "docs/examples/batch.json"), str(out)], capture_output=True, text=True)
    built = sorted(p.name for p in out.glob("*_score.json"))
    examples = sorted(p.stem for p in (ROOT / "docs/examples").glob("take_*.json"))
    if r.returncode != 0 or len(built) != len(examples):
        bad.append(f"examples: {len(built)} of {len(examples)} built ({r.stderr.strip()[-300:]})")
    print(f"examples: {len(built)} of {len(examples)} compiled")
    shutil.rmtree(out, ignore_errors=True)
else:
    print(f"examples: skipped, no sg at {sg} (run scripts/check_workbench.sh first)")
for b in bad:
    print("FAIL", b)
sys.exit(1 if bad else 0)
