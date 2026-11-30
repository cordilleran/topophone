"""Engine B's assets, matched to engine A (render_a.py): the same VSCO 2 CE files and dynamic
layers engine A picks at the score's velocities, as Ogg Vorbis, plus engine A's hall IR as a WAV.
Usage (with SG_SAMPLER_DIR, as render_a.py): prepare_web_assets.py <web/samples dir>"""
import json, os, re, subprocess, sys
from pathlib import Path
import numpy as np, soundfile as sf
# The sampler (dsp_core.py, sampler.py) is not in this repository: set SG_SAMPLER_DIR to its folder.
_sd = os.environ.get("SG_SAMPLER_DIR")
if not _sd:
    sys.exit("set SG_SAMPLER_DIR to the folder with the sampler (dsp_core.py, sampler.py); it is not in this repository")
sys.path.insert(0, _sd)
from sampler import VSCO, name_to_midi, make_ir  # noqa: E402
from dsp_core import SR  # noqa: E402

out = Path(sys.argv[1]); out.mkdir(parents=True, exist_ok=True)
sets = {  # kind: (folder, glob, octave_offset, seconds kept); layers = the ones engine A picks
    "course": ("Strings/Harp", "*.wav", 0, 6.0),
    "bare": ("Strings/Cello Section/pizzT", "*_v1_RR1.wav", 1, 1.5),
    "drone": ("Strings/Cello Section/susvib", "*_v3_1.wav", 1, None),
}
# Engine B's sampled voices, loaded only when a take uses one (manifest
# "core" lists the three above). VSCO 2 CE names sit an octave low, as the cello's do (checked by
# pitch, 11-29). A held voice keeps 5 s with a crossfaded loop, so a note can hold for any length.
more = {  # kind: (folder, glob, octave_offset, seconds kept, loop)
    "violins": ("Strings/Violin Section/susVib", "*_v1.wav", 1, 5.0, True),
    "flute": ("Woodwinds/Flute/susNV", "*_v1_1.wav", 1, 5.0, True),
    "tuba": ("Brass/Tuba/sus", "*_v2_rr1_Mid.wav", 1, 5.0, True),
    "mallets": ("Percussion/Marimba", "*_loud_01.wav", 1, 2.0, False),
    "glock": ("Percussion/Glock", "*.wav", 1, 3.0, False),
    "piano": ("Keys/Upright Piano", "Player_dyn2_rr1_*.wav", None, 4.0, False),
}
FADE, LOOP_AT = 0.25, 1.5  # seconds of crossfade; the loop runs from LOOP_AT to the end


def piano_midi(stem):
    # Upright Piano files are numbered; MappingChart.txt gives each number's key (000 = 21).
    mp = dict(ln.strip().split("=") for ln in (VSCO / "Keys/Upright Piano/MappingChart.txt").read_text().splitlines() if re.fullmatch(r"\d{3}=\d+", ln.strip()))
    return int(mp[stem.rsplit("_", 1)[1]])


def prepared(src, keep, loop, dst):
    # Trimmed to `keep` seconds and peak-normalised to -1 dBFS, so the voices start level with
    # each other. A held voice's last FADE seconds become a crossfade into the audio before
    # LOOP_AT, so the loop LOOP_AT..end plays without a click; a struck one fades out.
    x, sr = sf.read(str(src), always_2d=True, dtype="float32")
    x = x[: int(keep * sr)]
    c = int(FADE * sr)
    w = np.linspace(0, 1, c, dtype=np.float32)[:, None]
    if loop:
        a = int(LOOP_AT * sr)
        x[-c:] = x[-c:] * (1 - w) + x[a - c:a] * w
    else:
        x[-c:] *= 1 - w
    x *= 10 ** (-1 / 20) / max(1e-9, float(np.abs(x).max()))
    sf.write(str(dst), x, sr, subtype="PCM_16")
    return [round(LOOP_AT, 4), round(len(x) / sr, 4)] if loop else None


manifest = {"core": sorted(sets)}
# The core files are re-encoded only when missing: an Ogg encode differs run to run, and the
# shipped files are the ones engine A and B were calibrated on.
for kind, (folder, glob, oo, keep) in sets.items():
    zones = []
    for p in sorted((VSCO / folder).glob(glob)):
        midi = name_to_midi(p.stem, oo)
        if midi is None:
            continue
        name = f"{kind}_{midi}.ogg"
        if not (out / name).exists():
            args = ["ffmpeg", "-loglevel", "error", "-y", "-i", str(p)] + (["-t", str(keep)] if keep else []) + ["-c:a", "libvorbis", "-q:a", "5", str(out / name)]
            subprocess.run(args, check=True)
        zones.append({"midi": midi, "url": f"samples/{name}", "source": p.name})
    manifest[kind] = sorted(zones, key=lambda z: z["midi"])
for kind, (folder, glob, oo, keep, loop) in more.items():
    zones = []
    for p in sorted((VSCO / folder).glob(glob)):
        midi = piano_midi(p.stem) if oo is None else name_to_midi(p.stem, oo)
        if midi is None or any(z["midi"] == midi for z in zones):
            continue
        name = f"{kind}_{midi}.ogg"
        z = {"midi": midi, "url": f"samples/{name}", "source": p.name}
        tmp = out / f"_{kind}_{midi}.wav"
        lp = prepared(p, keep, loop, tmp)
        if lp:
            z["loop"] = lp
        subprocess.run(["ffmpeg", "-loglevel", "error", "-y", "-i", str(tmp), "-c:a", "libvorbis", "-q:a", "5", str(out / name)], check=True)
        tmp.unlink()
        zones.append(z)
    manifest[kind] = sorted(zones, key=lambda z: z["midi"])
ir = make_ir(3.2, bright=0.5)
sf.write(out / "hall_ir.wav", (ir / np.abs(ir).max()).astype(np.float32), SR, subtype="PCM_16")
manifest["ir"] = {"url": "samples/hall_ir.wav", "peak_normalised": True}
(out / "manifest.json").write_text(json.dumps(manifest, indent=1))
print({k: len(v) for k, v in manifest.items() if isinstance(v, list)}, sum(f.stat().st_size for f in out.iterdir()) // 1024, "KB")
