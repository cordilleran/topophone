"""Invented fixtures for the derive steps (river phase; lake phase and held flat below) (no real data): a daily river with a
winter bump, a freshet, ice-flag days and planted gaps, and the phase of each day and bar the test
expects, computed here with numpy (an implementation separate from the Rust one; the rule is the
song's, `pilot_granby_wy2024.py`, with the gaps kept). Needs numpy. From utility/:
  python3 -I scripts/make_phase_fixtures.py tests/fixtures"""
import datetime as dt
import json
import sys
from pathlib import Path

import numpy as np


def phase_bars(phase_day, min_run=6, per=3):                # harmony.phase_bars, verbatim in effect
    n_bars = -(-len(phase_day) // per)
    raw = []
    for b in range(n_bars):
        v, c = np.unique(phase_day[b * per:(b + 1) * per], return_counts=True)
        raw.append(v[np.argmax(c)])
    runs, i = [], 0
    while i < n_bars:
        j = i
        while j < n_bars and raw[j] == raw[i]: j += 1
        runs.append([raw[i], i, j]); i = j
    merged = []
    for r in runs:
        if merged and (r[2] - r[1] < min_run or merged[-1][0] == r[0]): merged[-1][2] = r[2]
        else: merged.append(r)
    return [ph for ph, s, e in merged for _ in range(s, e)]


def main(out: Path) -> None:
    out.mkdir(parents=True, exist_ok=True)
    start = dt.date(2001, 9, 15); n = 396                       # 2001-09-15 to 2002-10-14
    days = [start + dt.timedelta(i) for i in range(n)]
    t = np.arange(n)
    fresh = 180 * np.exp(-0.5 * ((t - 255) / 22.0) ** 2)         # a freshet near 2002-05-27
    bump = 22 * np.exp(-0.5 * ((t - 150) / 4.0) ** 2)           # a winter bump near 2002-02-11
    q = 8 + 3 * np.sin(t / 30.0) + fresh + bump + (t * 37 % 11) / 10
    q = np.round(q, 3)
    flag = np.zeros(n); flag[40:75] = 1; flag[300:304] = 2      # ice conditions, then estimated
    q[200:203] = np.nan                                         # a gap in the recession
    q[20] = np.nan                                              # a gap in the window's first weeks
    vals = [None if np.isnan(x) else float(x) for x in q]
    src = {"schema": "sg-source-json/2", "descriptor": {"id": "invented_river", "kind": "sg-source-json", "dims": {"site": 1, "time": n},
           "variables": {"time": {"dims": ["time"], "dtype": "f64", "units": "days since 2001-09-15", "attributes": {"calendar": "standard"}},
                         "discharge": {"dims": ["site", "time"], "dtype": "f64", "units": "m3/s", "attributes": {"long_name": "invented discharge", "licence": "Invented Licence 1.0", "credit": "Invented Survey"}},
                         "discharge_flag": {"dims": ["site", "time"], "dtype": "f64", "units": "1", "attributes": {"flag_values": "1 2 3", "flag_meanings": "ice_conditions estimated partial_day"}}},
           "site_dim": "site", "sites": [{"id": "X1", "name": "Invented River"}]},
           "arrays": {"time": list(range(n)), "discharge": vals, "discharge_flag": [float(x) for x in flag]}}
    (out / "river.src.json").write_text(json.dumps(src))

    # Window 2001-10-01 to 2002-09-30.
    a = (dt.date(2001, 10, 1) - start).days; z = (dt.date(2002, 9, 30) - start).days + 1
    w = q[a:z]; ice = flag[a:z] == 1
    doy = np.array([d.timetuple().tm_yday for d in days[a:z]])
    top = np.nanmax(w); k = np.ones(9) / 9
    xp = np.concatenate([np.full(9, (w / top)[0]), w / top, np.full(9, (w / top)[-1])])
    sm = np.convolve(xp, k, mode="same")[9:-9]                  # NaN spreads over the nine days around a gap
    dq = np.gradient(sm)
    NAMES = ["dormant", "rising", "peak", "recession", "low"]
    day = []
    for i in range(len(w)):
        if ice[i]: day.append("dormant")
        elif np.isnan(sm[i]): day.append(None)
        elif sm[i] < 0.1 and (doy[i] > 300 or doy[i] < 60): day.append("dormant")
        elif sm[i] > 0.5: day.append("peak")
        elif np.isnan(dq[i]): day.append("low" if sm[i] <= 0.1 else None)   # low needs no slope
        elif dq[i] > 0.004 and sm[i] > 0.1: day.append("rising")
        elif dq[i] < -0.003 and sm[i] > 0.15: day.append("recession")
        else: day.append("low")

    nb = -(-len(day) // 3); bars = [None] * nb
    gap_bar = [any(d is None for d in day[b * 3:(b + 1) * 3]) for b in range(nb)]
    b = 0
    while b < nb:
        if gap_bar[b]: b += 1; continue
        e = b
        while e < nb and not gap_bar[e]: e += 1
        seg = np.array([d for bb in range(b, e) for d in day[bb * 3:(bb + 1) * 3]])
        for bb, ph in zip(range(b, e), phase_bars(seg), strict=True): bars[bb] = ph
        b = e
    code = lambda p: None if p is None else NAMES.index(p) + 1
    exp = {"day": [code(p) for p in day], "bar": [code(p) for p in bars], "bar_days": 3}
    (out / "river_phase_expected.json").write_text(json.dumps(exp))
    print("gap days", sum(p is None for p in day), "gap bars", sum(p is None for p in bars), sorted(set(p for p in day if p)))


def lake(out: Path) -> None:
    """An invented lake and the dam below it (no real data): a level in metres that sits, fills,
    stays full and is drawn down, and an outflow held flat for stretches, each with a planted gap.
    The phase and held flag of each day and bar the test expects, computed here with numpy after the
    Okanagan song (`pilot_okanagan_wy2024.py`: 7-day mean, gradient in cm a day; 15-day range over
    mean under 0.06), with the gaps kept."""
    start = dt.date(2001, 10, 1); n = 365
    t = np.arange(n)
    level = 340.0 + 0.6 / (1 + np.exp(-(t - 200) / 9.0)) - 0.5 / (1 + np.exp(-(t - 300) / 12.0)) + 0.002 * np.sin(t / 5.0)
    level = np.round(level, 4)
    level[120:122] = np.nan                                     # a gap in the winter
    flow = 20 + 0.3 * np.sin(t / 9.0)                           # held: under 3% either way
    flow[150:240] = 20 + 60 * np.exp(-0.5 * ((t[150:240] - 195) / 15.0) ** 2)   # released, moving
    flow[300:330] = 12.0                                        # held hard
    flow = np.round(flow, 3)
    flow[260] = np.nan                                          # a gap
    to = lambda v: [None if np.isnan(x) else float(x) for x in v]
    src = {"schema": "sg-source-json/2", "descriptor": {"id": "invented_lake", "kind": "sg-source-json", "dims": {"site": 2, "time": n},
           "variables": {"time": {"dims": ["time"], "dtype": "f64", "units": "days since 2001-10-01", "attributes": {"calendar": "standard"}},
                         "level": {"dims": ["site", "time"], "dtype": "f64", "units": "m", "attributes": {"long_name": "invented lake level", "licence": "Invented Licence 1.0", "credit": "Invented Survey"}},
                         "discharge": {"dims": ["site", "time"], "dtype": "f64", "units": "m3/s", "attributes": {"long_name": "invented outflow", "licence": "Invented Licence 1.0", "credit": "Invented Survey"}}},
           "site_dim": "site", "sites": [{"id": "L1", "name": "Invented Lake"}, {"id": "D1", "name": "Invented Dam"}]},
           "arrays": {"time": list(range(n)), "level": to(level) + [None] * n, "discharge": [None] * n + to(flow)}}
    (out / "lake.src.json").write_text(json.dumps(src))

    NAMES = ["winter", "filling", "full", "drawdown"]
    k = np.ones(7) / 7
    xp = np.concatenate([np.full(7, level[0]), level, np.full(7, level[-1])])
    ls = np.convolve(xp, k, mode="same")[7:-7]                  # NaN spreads over the days around a gap
    dl = np.gradient(ls) * 100
    fill = (level - np.nanmin(level)) / (np.nanmax(level) - np.nanmin(level) + 1e-12)
    day = []
    for i in range(n):
        if np.isnan(dl[i]) or np.isnan(fill[i]): day.append(None)
        elif dl[i] > 0.4: day.append("filling")
        elif fill[i] > 0.85: day.append("full")
        elif dl[i] < -0.25: day.append("drawdown")
        else: day.append("winter")
    nb = -(-n // 3); bars = [None] * nb
    gap_bar = [any(d is None for d in day[b * 3:(b + 1) * 3]) for b in range(nb)]
    b = 0
    while b < nb:
        if gap_bar[b]: b += 1; continue
        e = b
        while e < nb and not gap_bar[e]: e += 1
        seg = np.array([d for bb in range(b, e) for d in day[bb * 3:(bb + 1) * 3]])
        for bb, ph in zip(range(b, e), phase_bars(seg, min_run=8), strict=True): bars[bb] = ph
        b = e
    code = lambda p: None if p is None else NAMES.index(p) + 1
    (out / "lake_phase_expected.json").write_text(json.dumps({"day": [code(p) for p in day], "bar": [code(p) for p in bars]}))

    held = []
    for i in range(n):
        w = flow[max(0, i - 7):i + 8]
        held.append(None if np.isnan(w).any() or w.mean() <= 0 else int(np.ptp(w) / w.mean() < 0.06))
    hb = [None if any(h is None for h in held[b * 3:(b + 1) * 3]) else int(np.mean(held[b * 3:(b + 1) * 3]) > 0.5) for b in range(nb)]
    (out / "held_flat_expected.json").write_text(json.dumps({"day": held, "bar": hb}))
    print("lake days", {p: day.count(p) for p in NAMES + [None]}, "held days", {h: held.count(h) for h in (0, 1, None)})


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit("usage: python3 -I scripts/make_phase_fixtures.py <out folder>")
    main(Path(sys.argv[1]))
    lake(Path(sys.argv[1]))
