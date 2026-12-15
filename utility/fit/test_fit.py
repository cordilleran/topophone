"""The fitter's own checks, on invented data written straight to `sg-anomalies/1` files (no `sgu`
needed). From utility/:  python3 -I fit/test_fit.py
  1. Recovery: two well-separated planted patterns come back within 5 degrees, their shares
     within 2 points of theory.
  2. Separation: a planted pair of equal variance is flagged "not separated" in at least 8 of
     10 noise seeds (sampling alone can pull a pair just apart).
  3. Sign: a symmetric east-west dipole with no anchor is said to be arbitrary; with an anchor
     its sign holds in 10 of 10 noise seeds.
  4. Groups: k-medoids finds two planted groups; a series left on its own has a silhouette of 0;
     groups record no bootstrap.
  5. Records: the words say which interval the bracket is; a bootstrap that could not run is
     recorded as 0 draws, with the reason.
  6. Refusals: too many or too few components, an unknown or malformed anchor, a values file of
     the wrong size, a flat series, too few steps for the series, k-medoids with an anchor or
     over the series cap.
  7. The effective sample size and North's interval at their edges.
Exits 1 if any check fails, after running them all."""
import importlib.util
import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

import numpy as np

HERE = Path(__file__).resolve().parent
FIT = HERE / "sgu_fit.py"


def write(d, x, series, start=11000):
    n, t = x.shape
    x.astype("<f8").tofile(d / "a.anomalies.f64")
    head = {"schema": "sg-anomalies/1", "prepared": "invented anomalies", "shape": [n, t], "values_file": "a.anomalies.f64",
            "series": series, "steps": list(range(start, start + t)), "fit": [True] * t}
    (d / "a.anomalies.json").write_text(json.dumps(head))
    return d / "a.anomalies.json"


# One thread for every linear algebra library numpy may be built on.
THREADS = {k: "1" for k in ("OPENBLAS_NUM_THREADS", "OMP_NUM_THREADS", "MKL_NUM_THREADS", "BLIS_NUM_THREADS",
                            "VECLIB_MAXIMUM_THREADS", "NUMEXPR_NUM_THREADS")}


def fit(a, *args, ok=True):
    out = a.with_name("w.json")
    out.unlink(missing_ok=True)
    r = subprocess.run([sys.executable, "-I", str(FIT), str(a), str(out), *args], capture_output=True, text=True, check=False,
                       env={**THREADS, "PATH": os.environ.get("PATH", "/usr/bin:/bin")})
    if ok and r.returncode:
        raise SystemExit(f"fitter failed: {r.stderr}")
    if not ok:
        return r
    return json.loads(out.read_text())


def angle(u, v):
    u, v = np.asarray(u), np.asarray(v)
    c = abs(u @ v) / np.linalg.norm(u) / np.linalg.norm(v)
    return np.degrees(np.arccos(min(1.0, c)))


def grid_series(nx, ny):
    return [{"id": f"c{i}_{j}", "name": f"cell {i},{j}", "lat": 49 + i * 0.5, "lon": -120 + j * 0.5} for i in range(ny) for j in range(nx)]


def planted(rng, t, patterns, sds, noise):
    x = sum(np.outer(p / np.linalg.norm(p), rng.normal(0, s, t)) for p, s in zip(patterns, sds, strict=True))
    return x + rng.normal(0, noise, (patterns[0].size, t))


fails = []


def check(cond, what):
    print(("ok   " if cond else "FAIL ") + what)
    if not cond:
        fails.append(what)


def fitter_module():
    spec = importlib.util.spec_from_file_location("sgu_fit", FIT)
    m = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(m)
    return m


def main():
    with tempfile.TemporaryDirectory() as tmp:
        checks(Path(tmp))
    edges()
    print(f"{len(fails)} failed" if fails else "all fitter checks passed")
    return 1 if fails else 0


def checks(d):
    nx, ny, t = 6, 5, 2000
    series = grid_series(nx, ny)
    lon = np.array([s["lon"] for s in series])
    lat = np.array([s["lat"] for s in series])
    mono = np.ones(nx * ny)
    dipole = np.where(lon < np.median(lon), -1.0, 1.0)
    ns = np.where(lat < np.median(lat), -1.0, 1.0)

    # 1. Recovery
    rng = np.random.default_rng(1)
    x = planted(rng, t, [mono, dipole], [4.0, 2.0], 0.5)
    w = fit(write(d, x, series), "--method", "pca", "--keep", "2", "--boot", "0")
    lam = np.array([16.0, 4.0])
    total = lam.sum() + 0.25 * nx * ny
    for k, p in enumerate([mono, dipole]):
        a = angle(w["components"][k]["weights"], p)
        check(a < 5, f"recovery pc{k + 1}: {a:.2f} degrees from the planted pattern")
        check(abs(w["components"][k]["share"] - lam[k] / total) < 0.02,
              f"recovery pc{k + 1}: share {w['components'][k]['share']:.3f} against {lam[k] / total:.3f}")
    check(w["components"][0]["not_separated_from"] == [] and w["components"][1]["not_separated_from"] == [],
          "well-separated pc1 and pc2 are not flagged (no false flags)")
    check("(95% North " in w["components"][0]["fit"], f"without a bootstrap the bracket says 95% North: {w['components'][0]['fit']}")
    check(w["bootstrap"]["draws"] == 0 and "no draws" in w["bootstrap"].get("why_none", ""),
          f"no draws asked for: recorded as 0 with the reason {w['bootstrap']}")
    check(all(0 <= b <= 1 for c in w["components"] for b in c["north"]), "North's interval within 0 to 1")

    # 2. Separation: two patterns of equal planted variance. Sampling can still pull a pair just
    # apart, so the rule is judged over seeds: flagged in at least 8 of 10.
    flagged, worded, boot_words = 0, 0, 0
    for seed in range(10):
        rng = np.random.default_rng(200 + seed)
        x = planted(rng, 1900, [dipole, ns], [2.0, 2.0], 0.5)
        w = fit(write(d, x, series), "--method", "pca", "--keep", "2", "--boot", "60")
        flagged += "pc2" in w["components"][0]["not_separated_from"] and "pc1" in w["components"][1]["not_separated_from"]
        worded += "not separated from pc2" in w["components"][0]["fit"]
        boot_words += "(90% bootstrap " in w["components"][0]["fit"] and w["bootstrap"]["draws"] == 60
    check(flagged >= 8, f"equal pair flagged not separated in {flagged} of 10 seeds")
    check(worded == flagged, "the flag is in the words whenever it is set")
    check(boot_words == 10, f"with a bootstrap the bracket says 90% bootstrap and 60 draws are recorded, in {boot_words} of 10")

    # 3. Sign of a symmetric dipole
    arbitrary, held = 0, 0
    for seed in range(10):
        rng = np.random.default_rng(100 + seed)
        x = planted(rng, 800, [mono, dipole], [4.0, 2.0], 0.5)
        a = write(d, x, series)
        w0 = fit(a, "--method", "pca", "--keep", "2", "--boot", "0")
        arbitrary += "arbitrary" in w0["components"][1]["sign"]
        w1 = fit(a, "--method", "pca", "--keep", "2", "--boot", "0", "--anchor", "east")
        held += np.dot(w1["components"][1]["weights"], dipole) > 0
    check(arbitrary == 10, f"dipole without an anchor said to be arbitrary in {arbitrary} of 10")
    check(held == 10, f"dipole with the east anchor positive in the east in {held} of 10")
    # 800 days are three calendar years: too few to resample whole years.
    w = fit(a, "--method", "pca", "--keep", "2", "--boot", "20")
    check(w["bootstrap"]["draws"] == 0 and "at least 5" in w["bootstrap"].get("why_none", ""),
          f"a bootstrap that could not run is recorded as 0 draws, with the reason: {w['bootstrap']}")
    # A place anchor, with one series that has no longitude: the nearest of the others is used.
    s_nolon = [dict(s) for s in series]
    del s_nolon[0]["lon"]
    w = fit(write(d, x, s_nolon), "--method", "pca", "--keep", "2", "--boot", "0", "--anchor=50.5,-117.5")
    check(np.dot(w["components"][1]["weights"], dipole) > 0, "a place anchor in the east, given as --anchor=lat,lon, holds the sign")

    # 4. Groups
    rng = np.random.default_rng(3)
    g = np.array([0] * 4 + [1] * 4)
    base = rng.normal(0, 1, (2, 1500))
    x = base[g] + rng.normal(0, 0.4, (8, 1500))
    s8 = [{"id": f"s{i}", "name": f"site {i}"} for i in range(8)]
    w = fit(write(d, x, s8), "--method", "kmedoids", "--keep", "2")
    found = sorted(sorted(c["members"]) for c in w["components"])
    check(found == [[f"s{i}" for i in range(4)], [f"s{i}" for i in range(4, 8)]], f"k-medoids groups {found}")
    check(all(abs(sum(c["weights"]) - 1) < 1e-6 for c in w["components"]), "a group's weights are its members' mean")
    check(w["bootstrap"]["draws"] == 0 and "not bootstrapped" in w["bootstrap"].get("why_none", ""),
          f"k-medoids records no bootstrap draws: {w['bootstrap']}")
    # A ninth series of its own noise, three groups: it is alone, and alone means a silhouette of 0.
    x9 = np.vstack([x, rng.normal(0, 1, (1, 1500))])
    s9 = s8 + [{"id": "s8", "name": "site 8"}]
    w = fit(write(d, x9, s9), "--method", "kmedoids", "--keep", "3")
    alone = [c for c in w["components"] if c["members"] == ["s8"]]
    check(len(alone) == 1 and alone[0]["mean_silhouette"] == 0, f"a group of one has a silhouette of 0: {[c['mean_silhouette'] for c in w['components']]}")

    # 6. Refusals
    a = write(d, x, s8)
    r = fit(a, "--method", "pca", "--keep", "7", ok=False)
    check(r.returncode != 0 and "at most 6" in r.stderr, "keep 7 refused")
    r = fit(a, "--method", "pca", "--keep", "0", ok=False)
    check(r.returncode != 0 and "keep is 1 to 6" in r.stderr, "keep 0 refused")
    r = fit(a, "--method", "pca", "--keep", "2", "--anchor", "nowhere", ok=False)
    check(r.returncode != 0 and "no series with that id" in r.stderr, "unknown anchor refused")
    r = fit(a, "--method", "pca", "--keep", "2", "--anchor=north,east", ok=False)
    check(r.returncode != 0 and "a place is a latitude and a longitude" in r.stderr and "Traceback" not in r.stderr,
          f"a malformed place anchor refused in words: {r.stderr.strip()}")
    r = fit(a, "--method", "pca", "--keep", "2", "--anchor=49,-119", ok=False)
    check(r.returncode != 0 and "no series has both a latitude and a longitude" in r.stderr and "Traceback" not in r.stderr,
          f"a place anchor with no placed series refused in words: {r.stderr.strip()}")
    r = fit(a, "--method", "kmedoids", "--keep", "2", "--anchor", "s0", ok=False)
    check(r.returncode != 0 and "k-medoids takes no anchor" in r.stderr, "k-medoids with an anchor refused")
    xf = x.copy()
    xf[5] = 2.5
    r = fit(write(d, xf, s8), "--method", "pca", "--keep", "2", ok=False)
    check(r.returncode != 0 and "site 5" in r.stderr and "the same value at every fit step" in r.stderr and "Traceback" not in r.stderr,
          f"a flat series refused by name: {r.stderr.strip()}")
    r = fit(write(d, rng.normal(0, 1, (20, 40)), [{"id": f"s{i}"} for i in range(20)]), "--method", "pca", "--keep", "2", ok=False)
    check(r.returncode != 0 and "needs 60" in r.stderr, f"20 series on 40 steps refused: {r.stderr.strip()}")
    big = KM_MAX + 1
    r = fit(write(d, rng.normal(0, 1, (big, 30)), [{"id": f"s{i}"} for i in range(big)]), "--method", "kmedoids", "--keep", "2", ok=False)
    check(r.returncode != 0 and "at most 2000 series" in r.stderr, "k-medoids over the series cap refused")
    a = write(d, x, s8)
    (d / "a.anomalies.f64").write_bytes(b"\0" * 16)
    r = fit(a, "--method", "pca", "--keep", "2", ok=False)
    check(r.returncode != 0 and "values file holds" in r.stderr, "a short values file refused")


KM_MAX = 2000


def edges():
    # 7. The effective sample size and North's interval at their edges.
    m = fitter_module()
    check(m.n_eff(-1.0, 100) == 100.0 and m.n_eff(1.0, 100) == 2.0 and m.n_eff(0.0, 100) == 100.0,
          "n_eff at lag-1 correlations of -1, 1 and 0")
    lo, hi = m.north(0.02, 1.0, 10.0, 2.0)
    check(lo == 0.0 and 0 < hi <= 1, f"North's interval clamped at 0: {lo}, {hi}")


if __name__ == "__main__":
    sys.exit(main())
