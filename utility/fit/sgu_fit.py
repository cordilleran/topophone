"""The fitting half of `sgu reduce` components: reads the anomalies `sgu` prepared, finds the
patterns, and writes their weights for `sgu` to apply. numpy only; no network, no randomness
beyond a named, fixed seed for the bootstrap.

  python3 -I sgu_fit.py <anomalies.json> <weights.json> --method pca|kmedoids --keep K
                        [--anchor ID | --anchor LAT,LON | --anchor east|west|north|south] [--boot N]

`sgu` runs this itself when a recipe asks for components without a fitted weights file; it can
also be run by hand, and its weights reused by naming them in the recipe (`components.fitted`).

What it writes (`sg-weights/1`): per component, one weight per series (a score is the sum of
weight times prepared anomaly), its share of the variance with two intervals (North's rule, 95%: 1.96 times
lambda sqrt(2/N*), with an effective sample size from the lag-1 autocorrelation, and a bootstrap that resamples whole years),
whether it is separated from its neighbours (either interval overlapping the next one's, or the pair
turning more than 30 degrees towards each other in a tenth of the bootstrap draws), its sign rule in words, and diagnostics for the EDA
page (the correlation matrix, every eigenvalue, the groups). Beside it, the loadings as CSV and a
short markdown table. Weights are rounded to 6 decimals, which makes differences between
machines' linear algebra libraries and thread counts smaller but does not remove them; the numpy
version is named in the words.

Methods:
  pca       principal components of the prepared anomalies over the fit steps (the steps where
            every series has a value). Eigen-decomposition of the series-by-series covariance, or
            a singular value decomposition when there are more series than steps.
  kmedoids  groups of series that move together: partitioning around medoids on 1 - correlation,
            a deterministic start (BUILD) and swaps until none helps. A group's score is the mean
            of its members' prepared anomalies; each group is named by its medoid, a real series.
            It takes 2 to 6 groups and at most 2000 series, and no anchor or bootstrap (a group's
            sign is its members' mean, and its fit is not resampled).

Too few steps: a fit needs at least 30 fit steps with every series. Sites need at least three
per series as well. Grid cells move with their neighbours, so a grid has far fewer independent
series than cells, and the rule for cells is 30 complete steps alone: with at most six
components kept, the covariance of 30 steps (at most 29 patterns) holds them several times over.

Needs Python 3.10 or newer and numpy.
"""
import argparse
import csv
import json
import sys
from itertools import pairwise
from pathlib import Path

import numpy as np

SEED = 20261210
KMEDOIDS_MAX = 2000
FNV_OFFSET, FNV_PRIME = 0xCBF29CE484222325, 0x100000001B3


def fnv64(path):
    """FNV-1a 64 over a file's bytes, as `sgu`'s `fnv64_file`: the identity of the anomalies."""
    h = FNV_OFFSET
    with open(path, "rb") as f:
        while b := f.read(1 << 20):
            for c in b:
                h = ((h ^ c) * FNV_PRIME) & 0xFFFFFFFFFFFFFFFF
    return f"{h:016x}"


def refuse(msg):
    sys.exit(f"sgu_fit: {msg}")


def load(path):
    head = json.loads(Path(path).read_text())
    if head.get("schema") != "sg-anomalies/1":
        refuse("expected schema sg-anomalies/1")
    n, t = head["shape"]
    if head.get("of", "sites") not in ("sites", "cells"):
        refuse(f"the anomalies are of {head.get('of')!r}: sites or cells")
    vals = np.fromfile(Path(path).with_name(head["values_file"]), dtype="<f8")
    if vals.size != n * t:
        refuse(f"the values file holds {vals.size} numbers, not {n} by {t}")
    return head, vals.reshape(n, t)


def n_eff(r1, size):
    """Effective sample size from the lag-1 autocorrelation, between 2 and the number of steps."""
    if r1 >= 1:
        return 2.0
    if r1 <= -1:
        return float(size)
    return float(np.clip(size * (1 - r1) / (1 + r1), 2, size))


def north(share, lam, total, neff):
    """North's rule at 95%: the share plus and minus 1.96 lambda sqrt(2/N*), kept within 0 to 1."""
    err = 1.96 * lam * np.sqrt(2.0 / neff) / total
    return [min(max(share - err, 0.0), 1.0), min(max(share + err, 0.0), 1.0)]


def haversine_km(la1, lo1, la2, lo2):
    p1, p2 = np.radians(la1), np.radians(la2)
    a = np.sin((p2 - p1) / 2) ** 2 + np.cos(p1) * np.cos(p2) * np.sin(np.radians(lo2 - lo1) / 2) ** 2
    return 2 * 6371.0 * np.arcsin(np.sqrt(min(1.0, a)))


def complete_fit_steps(head, x):
    fit = np.array(head["fit"], dtype=bool)
    ok = fit & np.isfinite(x).all(axis=0)
    return fit, ok


def lag1(s, idx):
    """Lag-1 autocorrelation over consecutive complete steps only (a gap breaks the pair)."""
    pairs = np.flatnonzero(np.diff(idx) == 1)
    if pairs.size < 3:
        return 0.0
    a, b = s[pairs], s[pairs + 1]
    a, b = a - a.mean(), b - b.mean()
    d = np.sqrt((a @ a) * (b @ b))
    return float(a @ b / d) if d > 0 else 0.0


def eig(xc):
    """Eigenvalues (descending) and unit eigenvectors (series by component) of the covariance of
    the rows of xc (series by steps, each row already centred)."""
    n, t = xc.shape
    if n <= t:
        w, v = np.linalg.eigh(xc @ xc.T / (t - 1))
        o = np.argsort(w)[::-1]
        return np.clip(w[o], 0, None), v[:, o]
    u, s, _ = np.linalg.svd(xc, full_matrices=False)
    return s**2 / (t - 1), u


def years_of(head, idx):
    days = np.array(head["steps"], dtype=np.int64)[idx]
    # Civil year of a day number (days since 1970-01-01), as `sgu`'s `civil`.
    z = days + 719468
    era = np.floor_divide(z, 146097)
    doe = z - era * 146097
    yoe = (doe - doe // 1460 + doe // 36524 - doe // 146096) // 365
    doy = doe - (365 * yoe + yoe // 4 - yoe // 100)
    mp = (5 * doy + 2) // 153
    m = np.where(mp < 10, mp + 3, mp - 9)
    return yoe + era * 400 + (m <= 2)


def bootstrap(xc, years, k, draws, vec):
    """Year-block bootstrap (whole years resampled with replacement, a fixed seed): the 90%
    interval of each of the first k shares, and for each pattern j the 90th percentile of how far
    it turns towards the next pattern j+1 (degrees, from |cos| with the full-sample j+1). A pair
    that trades places in many draws is mixed, whatever the shares say."""
    if draws <= 0:
        return None, None
    rng = np.random.default_rng(SEED)
    uy = np.unique(years)
    if uy.size < 5:
        return None, None
    by = [np.flatnonzero(years == y) for y in uy]
    shares, turns = [], []
    for _ in range(draws):
        pick = np.concatenate([by[i] for i in rng.integers(0, uy.size, uy.size)])
        sub = xc[:, pick]
        sub = sub - sub.mean(axis=1, keepdims=True)
        w, v = eig(sub)
        shares.append(w[:k] / w.sum())
        # Towards the neighbour: the bootstrap pattern j against the full-sample pattern j+1, and
        # pattern j+1 against the full-sample j; the larger of the two for the pair.
        m = min(k, vec.shape[1] - 1, v.shape[1] - 1)
        tw = []
        for j in range(m):
            s1 = abs(float(v[:, j] @ vec[:, j + 1]))
            s2 = abs(float(v[:, j + 1] @ vec[:, j]))
            tw.append(np.degrees(np.arcsin(min(1.0, max(s1, s2)))))
        turns.append(tw + [0.0] * (k - m))
    shares, turns = np.array(shares), np.array(turns)
    iv = [[float(np.percentile(shares[:, j], 5)), float(np.percentile(shares[:, j], 95))] for j in range(k)]
    return iv, [float(np.percentile(turns[:, j], 90)) for j in range(k)]


TURN_LIMIT = 30.0


def anchor_sign(head, loading, anchor, lead_corr):
    """+1 or -1, and the rule in words: an anchor if named; else the weighted mean where the
    correlation is at least 0.25; else a fixed convention, said to be arbitrary."""
    series = head["series"]
    if anchor:
        a = anchor.strip()
        if a in ("east", "west", "north", "south"):
            key = "lon" if a in ("east", "west") else "lat"
            v = np.array([s.get(key, np.nan) if s.get(key) is not None else np.nan for s in series], float)
            if np.isnan(v).any():
                refuse(f"anchor {a}: every series needs a {key}")
            half = v > np.median(v) if a in ("east", "north") else v < np.median(v)
            if not half.any() or half.all():
                refuse(f"anchor {a}: the series do not split into two halves")
            c = loading[half].mean() - loading[~half].mean()
            return (1 if c >= 0 else -1), f"positive where the {a} half rises against the other half"
        if "," in a:
            try:
                la, lo = (float(p) for p in a.split(","))
            except ValueError:
                refuse(f"anchor {a}: a place is a latitude and a longitude in degrees, such as 49.1,-119.5")
            if not (-90 <= la <= 90 and -180 <= lo <= 360):
                refuse(f"anchor {a}: the latitude is -90 to 90 and the longitude -180 to 360")
            # The nearest series on the sphere; a series without both a latitude and a longitude
            # cannot be nearest.
            d = [haversine_km(s["lat"], s["lon"], la, lo) if s.get("lat") is not None and s.get("lon") is not None else np.inf
                 for s in series]
            i = int(np.argmin(d))
            if not np.isfinite(d[i]):
                refuse("anchor by place: no series has both a latitude and a longitude")
        else:
            ids = [s["id"] for s in series]
            if a not in ids:
                refuse(f"anchor {a}: no series with that id (there are {', '.join(ids[:8])}{'...' if len(ids) > 8 else ''})")
            i = ids.index(a)
        weak = abs(loading[i]) < 0.2 * np.abs(loading).max()
        return (1 if loading[i] >= 0 else -1), (f"positive when {series[i].get('name') or series[i]['id']} is above its usual"
                                                + (" (it carries little of this pattern, so the sign is weakly held)" if weak else ""))
    if abs(lead_corr) >= 0.25:
        return (1 if lead_corr >= 0 else -1), "positive with the mean of all the series"
    i = int(np.argmax(np.abs(loading)))
    return (1 if loading[i] >= 0 else -1), "the sign is arbitrary (no anchor named, and the pattern does not follow the mean of all the series)"


def pca(head, x, keep, anchor, draws):
    _, ok = complete_fit_steps(head, x)
    idx = np.flatnonzero(ok)
    n = x.shape[0]
    if keep > min(6, n):
        refuse(f"keep is at most 6 and at most the number of series ({n})")
    xf = x[:, idx]
    xc = xf - xf.mean(axis=1, keepdims=True)
    lam, vec = eig(xc)
    total = float(xc.var(axis=1, ddof=1).sum())
    share = lam / total
    years = years_of(head, idx)
    boot, turn = bootstrap(xc, years, min(keep + 1, lam.size), draws, vec)
    if draws <= 0:
        why = "no draws were asked for"
    elif boot is None:
        why = f"the fit steps span {np.unique(years).size} years, and resampling whole years needs at least 5"
    else:
        why = None
    run = {"draws": draws if boot is not None else 0, "seed": SEED, "blocks": "years"}
    if why:
        run["why_none"] = why
    mean_series = xf.mean(axis=0)
    comps = []
    for k in range(keep):
        v = vec[:, k].copy()
        s = v @ xf
        r = float(np.corrcoef(s, mean_series)[0, 1]) if mean_series.std() > 0 and s.std() > 0 else 0.0
        sgn, words = anchor_sign(head, v, anchor, r)
        v *= sgn
        s = v @ xf
        r1 = lag1(s, idx)
        neff = n_eff(r1, idx.size)
        nb = north(float(share[k]), float(lam[k]), total, neff)
        comps.append({"name": f"pc{k + 1}", "weights": [round(float(w), 6) for w in v], "share": round(float(share[k]), 6),
                      "north": [round(nb[0], 6), round(nb[1], 6)],
                      "boot": None if boot is None else [round(b, 6) for b in boot[k]],
                      "turn90": None if turn is None else round(turn[k], 2),
                      "lag1": round(r1, 6), "n_eff": round(neff, 1), "sign": words})
    # A neighbour for the separation test of the last kept component: the next one's interval.
    nxt = None
    if keep < lam.size:
        k = keep
        v = vec[:, k]
        s = v @ xf
        r1 = lag1(s, idx)
        nxt = {"name": f"pc{k + 1}", "share": float(share[k]), "north": north(float(share[k]), float(lam[k]), total, n_eff(r1, idx.size)),
               "boot": None if boot is None or len(boot) <= k else boot[k],
               "turn90": None if turn is None or len(turn) <= k else turn[k]}
    rows = comps + ([nxt] if nxt else [])
    for c in comps:
        c["not_separated_from"] = []
    for a, b in pairwise(rows):
        over = a["north"][0] <= b["north"][1]
        if a.get("boot") and b.get("boot"):
            over = over or a["boot"][0] <= b["boot"][1]
        # The pair trades places in the bootstrap: neither stands alone.
        if a.get("turn90") is not None:
            over = over or a["turn90"] > TURN_LIMIT
        if over:
            if "not_separated_from" in a:
                a["not_separated_from"].append(b["name"])
            if "not_separated_from" in b:
                b["not_separated_from"].append(a["name"])
    for c in comps:
        iv, what = (c["boot"], "90% bootstrap") if c["boot"] else (c["north"], "95% North")
        c["fit"] = (f"explains {c['share']:.1%} ({what} {iv[0]:.1%} to {iv[1]:.1%}) of the variance of the prepared anomalies over {idx.size} fit steps"
                    + (f"; not separated from {', '.join(c['not_separated_from'])}" if c["not_separated_from"] else ""))
    diag = {"eigen_shares": [round(float(s), 6) for s in share[: min(20, share.size)]],
            "correlation": np.round(np.corrcoef(xf), 4).tolist() if x.shape[0] <= 60 else None}
    return comps, diag, idx, run


def kmedoids(head, x, keep):
    _, ok = complete_fit_steps(head, x)
    idx = np.flatnonzero(ok)
    n = x.shape[0]
    if not 2 <= keep <= min(6, n - 1):
        refuse(f"k-medoids needs 2 to 6 groups and fewer groups than series ({n})")
    xf = x[:, idx]
    c = np.corrcoef(xf)
    d = 1.0 - c
    # BUILD: the first medoid is the series with least total distance; each next one the series
    # that lowers the total most. Ties to the lowest index, so the start is the same every run.
    med = [int(np.argmin(d.sum(axis=1)))]
    while len(med) < keep:
        best, gain = None, None
        cur = d[:, med].min(axis=1)
        for j in range(n):
            if j in med:
                continue
            g = (cur - np.minimum(cur, d[:, j])).sum()
            if gain is None or g > gain + 1e-12:
                best, gain = j, g
        med.append(best)
    # SWAP until no swap lowers the total distance.
    def cost(m):
        return d[:, m].min(axis=1).sum()
    while True:
        base, best = cost(med), None
        for i in range(keep):
            for j in range(n):
                if j in med:
                    continue
                trial = med[:i] + [j] + med[i + 1:]
                cst = cost(trial)
                if cst < base - 1e-12 and (best is None or cst < best[0] - 1e-12):
                    best = (cst, trial)
        if best is None:
            break
        med = best[1]
    lab = np.argmin(d[:, med], axis=1)
    names = [s.get("name") or s["id"] for s in head["series"]]
    for g in range(keep):
        if not (lab == g).any():
            refuse(f"two group centres, {names[med[g]]} and another, move exactly alike, so one group is empty: ask for fewer groups")
    # Order groups by size, then by the medoid's place in the file.
    order = sorted(range(keep), key=lambda g: (-(lab == g).sum(), med[g]))
    comps, total_var, resid = [], 0.0, 0.0
    sil = []
    for i in range(n):
        # Rousseeuw's silhouette: 0 for a series alone in its group.
        if (lab == lab[i]).sum() == 1:
            sil.append(0.0)
            continue
        a = d[i, lab == lab[i]].sum() / ((lab == lab[i]).sum() - 1)
        b = min(d[i, lab == g].mean() for g in range(keep) if g != lab[i] and (lab == g).any())
        sil.append((b - a) / max(a, b) if max(a, b) > 0 else 0.0)
    for gi, g in enumerate(order):
        mem = np.flatnonzero(lab == g)
        w = np.zeros(n)
        w[mem] = 1.0 / mem.size
        s = w @ xf
        rs = [float(np.corrcoef(xf[i], s)[0, 1]) for i in mem]
        for i in mem:
            total_var += xf[i].var()
            beta = (xf[i] @ (s - s.mean())) / max(((s - s.mean()) ** 2).sum(), 1e-300)
            resid += (xf[i] - xf[i].mean() - beta * (s - s.mean())).var()
        others = [names[i] for i in mem if i != med[g]]
        comps.append({"name": f"g{gi + 1}", "weights": [round(float(v), 6) for v in w],
                      "medoid": head["series"][med[g]]["id"], "members": [head["series"][i]["id"] for i in mem],
                      "share": None, "north": None, "boot": None, "not_separated_from": [],
                      "sign": "positive when the group's members are above their usual, on average",
                      "fit": (f"group of {mem.size} around {names[med[g]]}" + (f" (with {', '.join(others[:4])}{' and others' if len(others) > 4 else ''})" if others else "")
                              + f"; members' correlation with the group mean {min(rs):.2f} to {max(rs):.2f}"),
                      "mean_silhouette": round(float(np.mean([sil[i] for i in mem])), 4)})
    diag = {"correlation": np.round(c, 4).tolist() if n <= 60 else None, "silhouette": round(float(np.mean(sil)), 4),
            "explained_by_group_means": round(1 - resid / total_var, 6) if total_var > 0 else None}
    return comps, diag, idx, {"draws": 0, "seed": SEED, "blocks": "years", "why_none": "k-medoids groups are not bootstrapped"}


def main(argv):
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("anomalies")
    ap.add_argument("out")
    ap.add_argument("--method", choices=["pca", "kmedoids"], required=True)
    ap.add_argument("--keep", type=int, required=True)
    ap.add_argument("--anchor", default=None)
    ap.add_argument("--boot", type=int, default=-1, help="bootstrap draws (default: 500, or 100 for large inputs; 0 for none)")
    a = ap.parse_args(argv)
    if a.keep < 1:
        refuse(f"keep is 1 to 6, not {a.keep}")
    if a.method == "kmedoids" and (a.anchor is not None or a.boot >= 0):
        refuse("k-medoids takes no anchor (a group's sign is its members' mean) and no boot (groups are not bootstrapped)")
    head, x = load(a.anomalies)
    n = x.shape[0]
    names = [s.get("name") or s["id"] for s in head["series"]]
    if a.method == "kmedoids" and n > KMEDOIDS_MAX:
        refuse(f"k-medoids takes at most {KMEDOIDS_MAX} series, not {n}: use pca for a large grid")
    fit, ok = complete_fit_steps(head, x)
    k = int(ok.sum())
    if head.get("of", "sites") == "cells":
        need, rule = 30, "at least 30"
    else:
        need, rule = max(30, 3 * n), "at least 30, and three per series"
    if k < need:
        refuse(f"only {k} fit steps have every series, and a fit of {n} series needs {need} ({rule}): "
               "lengthen the period, lower the gaps, or use fewer series")
    flat = [names[i] for i in np.flatnonzero(np.ptp(x[:, ok], axis=1) == 0)]
    if flat:
        refuse(f"{', '.join(flat[:5])}{' and others' if len(flat) > 5 else ''} {'has' if len(flat) == 1 else 'have'} "
               "the same value at every fit step, so there is no pattern to share: leave it out")
    draws = a.boot if a.boot >= 0 else (500 if n * k <= 2_000_000 else 100)
    if a.method == "pca":
        comps, diag, idx, run = pca(head, x, a.keep, a.anchor, draws)
        words = f"principal components ({head['prepared']}), numpy {np.__version__}"
    else:
        comps, diag, idx, run = kmedoids(head, x, a.keep)
        words = f"k-medoids groups on 1 - correlation, k = {a.keep} ({head['prepared']}), numpy {np.__version__}"
    out = {"schema": "sg-weights/1", "method": a.method, "words": words, "anomalies": fnv64(a.anomalies),
           "prepared": head["prepared"], "series": [s["id"] for s in head["series"]],
           "fit_steps": int(idx.size), "fit_steps_possible": int(fit.sum()), "bootstrap": run,
           "components": comps, "diagnostics": diag}
    p = Path(a.out)
    try:
        text = json.dumps(out, indent=1, allow_nan=False)
    except ValueError:
        refuse("a result is not a number (NaN or infinite), so no weights were written: check the series for flat or broken stretches")
    p.write_text(text)
    with open(p.with_suffix(".loadings.csv"), "w", newline="") as f:
        w = csv.writer(f)
        w.writerow(["series", "name"] + [c["name"] for c in comps])
        for i, s in enumerate(head["series"]):
            w.writerow([s["id"], s.get("name", "")] + [c["weights"][i] for c in comps])
    md = [f"# {words}", "", f"Fit steps: {idx.size} of {int(fit.sum())} (the rest miss at least one series).", "",
          "| Series | " + " | ".join(c["name"] for c in comps) + " |", "|---|" + "---|" * len(comps)]
    for i, s in enumerate(head["series"][:60]):
        md.append(f"| {s.get('name') or s['id']} | " + " | ".join(f"{c['weights'][i]:+.3f}" for c in comps) + " |")
    md += ["", *[f"- **{c['name']}**: {c['fit']}. Sign: {c['sign']}." for c in comps], ""]
    p.with_suffix(".md").write_text("\n".join(md))
    print(json.dumps({"weights": str(p), "components": [{k: c[k] for k in ("name", "share", "fit")} for c in comps]}))


if __name__ == "__main__":
    main(sys.argv[1:])
