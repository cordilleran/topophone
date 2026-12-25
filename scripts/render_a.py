"""Engine A: render a Snow Course score (score.json from `sg shape`) with an outside
sampler (VSCO 2 CE harp, cello pizzicato, cello section; convolution hall).

The render choices both engines share live in data/render.json (sg-render/1), which engine B
(web/engine_b.js) reads too; the spec used is written beside the WAV. Usage (a Python with numpy,
soundfile and the sampler; SG_SAMPLER_DIR names the sampler's folder):
  python render_a.py <score.json> <out.wav> [render.json]
"""
import json, os, sys
from pathlib import Path

import numpy as np

# The sampler (dsp_core.py, sampler.py) is not in this repository: set SG_SAMPLER_DIR to its folder.
_sd = os.environ.get("SG_SAMPLER_DIR")
if not _sd:
    sys.exit("set SG_SAMPLER_DIR to the folder with the sampler (dsp_core.py, sampler.py); it is not in this repository")
sys.path.insert(0, _sd)
from dsp_core import SR  # noqa: E402
from sampler import Bus, Instrument, make_ir, master, pan_stereo, sustain, eq  # noqa: E402

# The render spec both engines read (sg-render/1): shared keys by event kind, plus engine A's
# declared differences. Unknown keys or versions are refused, so a spec engine A cannot honour
# never renders silently.
SPEC_DEFAULT = Path(__file__).resolve().parent.parent / "data/render.json"
KIND_KEYS = {"instrument", "gain", "send", "octave_offset", "lp", "release", "band_hz"}
A_KEYS = {"drone_attack", "noise_rms"}


def load_render(path=SPEC_DEFAULT):
    r = json.loads(Path(path).read_text(encoding="utf-8"))
    if r.get("schema") != "sg-render/1" or set(r) - {"schema", "shared", "engine"}:
        raise SystemExit(f"{path}: expected sg-render/1 with shared and engine only")
    sh = r["shared"]
    # Kinds beyond engine A's five are engine B's voices (the synth deck, web/synth.js, and the
    # sampled voices loaded when used): the spec may name them, and a note of one is refused
    # when rendered.
    extra = {k for k in sh["kinds"] if k not in {"course", "bare", "drone", "texture", "flow"}}
    if set(sh) - {"kinds", "reverb", "seed"} or any(not str(sh["kinds"][k].get("instrument", "")) for k in extra):
        raise SystemExit(f"{path}: engine A knows kinds course, bare, drone, texture, flow; others must name an engine B instrument")
    if "flow" in sh["kinds"] and sh["kinds"]["flow"]["instrument"] != "synth:organ":
        raise SystemExit(f"{path}: engine A synthesises flow as synth:organ only")
    if "flow" in sh["kinds"] and not sh["kinds"]["flow"].get("release", 0.08) > 0:
        raise SystemExit(f"{path}: shared.kinds.flow.release must be above 0")
    for k, v in sh["kinds"].items():
        if set(v) - KIND_KEYS:
            raise SystemExit(f"{path}: shared.kinds.{k}: unknown keys {sorted(set(v) - KIND_KEYS)}")
    if sh["kinds"]["texture"]["instrument"] != "noise":
        raise SystemExit(f"{path}: engine A plays texture as noise only")
    if set(sh["reverb"]) != {"ir", "seconds", "bright", "wet_gain"} or set(r["engine"]) - {"a", "b"}:
        raise SystemExit(f"{path}: reverb needs ir, seconds, bright, wet_gain; engine holds a and b only")
    a = r.get("engine", {}).get("a", {})
    if set(a) - A_KEYS:
        raise SystemExit(f"{path}: engine.a: unknown keys {sorted(set(a) - A_KEYS)}")
    return r


# The synth deck's organ: the Sound Channel Brewer's partials, peak-normalised, its -1 dB
# trim and "soft" envelope; engine B builds the same wave (web/engine_b.js, ORGAN).
ORGAN = [(1, 1.0), (2, 0.7), (3, 0.5), (4, 0.35), (6, 0.25), (8, 0.18), (10, 0.1)]
ORGAN_TRIM = 10 ** (-1 / 20)
_cycle = np.linspace(0, 2 * np.pi, 4096, endpoint=False)
ORGAN_PEAK = float(np.abs(sum(a * np.sin(h * _cycle) for h, a in ORGAN)).max())


def organ(midi, vel, dur, release, octave_offset=0):
    f = 440.0 * 2 ** ((midi + 12 * octave_offset - 69) / 12)
    d = max(0.03, dur)
    a = min(0.025, d / 2)
    t = np.arange(int((d + release) * SR)) / SR
    wave = sum(amp * np.sin(2 * np.pi * h * f * t) for h, amp in ORGAN if h * f < 0.42 * SR) / ORGAN_PEAK
    env = np.where(t < a, t / a, 1.0)
    env = np.where(t > d, np.clip(1 - (t - d) / release, 0, 1), env)
    return (0.35 + 0.65 * vel) * ORGAN_TRIM * wave * env


def render(score_path, out_wav, render_path=SPEC_DEFAULT):
    spec = load_render(render_path)
    K, rv, ea = spec["shared"]["kinds"], spec["shared"]["reverb"], spec["engine"].get("a", {})
    seed = spec["shared"]["seed"]
    s = json.loads(Path(score_path).read_text(encoding="utf-8"))
    # Drum hits are engine B only until R6: refused with a plain message.
    if s.get("hits"):
        raise SystemExit("this score has drum hits: engine A has no drum kit until R6; play it in the page (engine B)")
    # The whole mix (0.4.5: its filter and its space) is engine B only for now.
    if s.get("mix"):
        raise SystemExit("this score has a whole mix (mix: a filter or a space): engine A has no whole-mix stage yet; play it in the page (engine B)")
    # Breathing drones are engine B only too.
    if any(d.get("sway") for d in s.get("drone", [])):
        raise SystemExit("this score has breathing drones (sway): engine A holds drones steady until R6; play it in the page (engine B)")
    # A note that follows the data (Follow: a level path) is engine B only for now.
    if any(e.get("levels") for e in s["notes"]):
        raise SystemExit("this score has notes that follow the data (Follow): engine A holds a note's level steady; play it in the page (engine B)")
    # Field-driven noise (field_noise: single-point texture steps, optional bright/pan) is engine B only.
    if any(len(tx.get("env", [])) == 1 or "bright" in tx or "pan" in tx for tx in s.get("texture", [])):
        raise SystemExit("this score has field_noise texture: engine A does not render field-driven noise; play it in the page (engine B)")
    rng = np.random.default_rng(seed)
    n = int((s["duration"] + 4) * SR)
    harp = Instrument(K["course"]["instrument"], octave_offset=K["course"].get("octave_offset", 0))
    pizz = Instrument(K["bare"]["instrument"], octave_offset=K["bare"].get("octave_offset", 0))
    cello = Instrument(K["drone"]["instrument"], octave_offset=K["drone"].get("octave_offset", 0))
    def bus(k):
        return Bus(k, n, gain=K[k]["gain"], send=K[k]["send"], **({"lp": K[k]["lp"]} if "lp" in K[k] else {}))

    b_course, b_bare, b_drone, b_tex = bus("course"), bus("bare"), bus("drone"), bus("texture")
    b_flow = bus("flow") if "flow" in K else None
    for e in s["notes"]:
        if e["kind"] == "flow" and b_flow is not None:
            x = organ(e["midi"], e["vel"], e["dur"], K["flow"].get("release", 0.08), K["flow"].get("octave_offset", 0))
            if "gain" in e:  # the track fader, after the velocity law
                x = x * e["gain"]
            b_flow.add(np.column_stack([x, x]), e["t"] * SR, pan=e["pan"])
            continue
        if e["kind"] not in ("course", "bare"):
            raise SystemExit(f"note kind {e['kind']!r}: the render spec gives engine A no voice for it")
        ins, bus = (harp, b_course) if e["kind"] == "course" else (pizz, b_bare)
        x = ins.note(e["midi"], e["vel"], dur=e["dur"], release=K[e["kind"]]["release"], rng=rng)
        if "gain" in e:  # rendered even at 0, so the seeded rng sequence for later notes is unchanged
            x = x * e["gain"]
        bus.add(x, e["t"] * SR, pan=e["pan"])
    # Drone: join consecutive bars with the same pitch and level into one sustained note.
    runs = []
    for d in s["drone"]:
        if d["level"] <= 0:
            continue
        if runs and runs[-1]["midi"] == d["midi"] and abs(runs[-1]["level"] - d["level"]) < 1e-9 and abs(runs[-1]["t"] + runs[-1]["dur"] - d["t"]) < 1e-6:
            runs[-1]["dur"] += d["dur"]
        else:
            runs.append(dict(d))
    for r in runs:
        x = sustain(cello, r["midi"], 0.5, r["dur"], rng, xfade="power", attack=ea["drone_attack"], release=K["drone"]["release"])
        b_drone.add(x * r["level"], r["t"] * SR)
    # Texture: band-passed noise, envelope linear between points, silent across gaps.
    lo, hi = K["texture"]["band_hz"]
    for tx in s["texture"]:
        m = int(tx["dur"] * SR)
        env_pts = np.array([np.nan if v is None else v for v in tx["env"]], dtype=float)
        xs = np.linspace(0, m - 1, len(env_pts))
        env = np.interp(np.arange(m), xs, np.nan_to_num(env_pts, nan=0.0))
        gap = np.interp(np.arange(m), xs, np.isnan(env_pts).astype(float)) > 0.5
        env[gap] = 0.0
        noise = eq(rng.standard_normal((m, 2)) * ea["noise_rms"], hp=lo, lp=hi)
        b_tex.add(noise * env[:, None], tx["t"] * SR)
    irs = {rv["ir"]: make_ir(rv["seconds"], bright=rv["bright"])}
    master([b for b in (b_course, b_bare, b_drone, b_tex, b_flow) if b is not None], irs, out_wav, wet_gain=rv["wet_gain"])
    Path(out_wav).with_suffix(".render.json").write_text(json.dumps({"engine": "A (Python sampler)", "score": str(score_path), "render_spec": str(render_path), "render": spec}, indent=1), encoding="utf-8")


if __name__ == "__main__":
    render(sys.argv[1], sys.argv[2], *(sys.argv[3:4] or [SPEC_DEFAULT]))
    print("wrote", sys.argv[2])
