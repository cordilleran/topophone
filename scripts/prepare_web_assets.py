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
    # The instruments of the song Godbout Outlook.
    "bass": ("Strings/Solo Contrabass/SusNV", "*_v1_rr1.wav", 1, 5.0, True),
    "basspizz": ("Strings/Solo Contrabass/Pizz", "*_v1_rr1.wav", 1, 2.5, False),
    # Karoryfer Samples' Bear Sax (a 1926 baritone saxophone), CC0 1.0: every third note of its looped sustains.
    "bearsax": ("../rockkit/karoryfer.bear-sax/Samples", "*_looped_f.wav", 1, 5.0, True),
}
# Struck things with no pitch of their own: each sample plays at its own speed, and a note picks the nearest one.
struck = {  # kind: {midi: (file, seconds kept)}
    "conga": {48: ("Conga-HitN_v2_rr1_Sum.wav", 1.5), 60: ("Quinto-HitN_v2_rr1_Sum.wav", 1.5)},
    "logdrum": {48: ("LogDrumLo_MedM_v2_rr1_Sum.wav", 1.5), 60: ("LogDrumHi_MedM_v2_rr1_Sum.wav", 1.5)},
    "tambourine": {60: ("Tamb1-Shake_v1_rr1_Sum.wav", 1.0)},
    "triangle": {60: ("Triangle3-HitM_v2_rr1_Sum.wav", 4.0)},
    "belltree": {60: ("BellTree_Stroke1_v1_Sum.wav", 5.0)},
    "crash": {60: ("cymbal-crash1_mf_rr1.wav", 4.0)},
    "timpani": {41: ("Timpani/Timpani1_Hit_v3_rr1_Sum.wav", 3.0), 45: ("Timpani/Timpani2_Hit_v3_rr1_Sum.wav", 3.0), 48: ("Timpani/Timpani3_Hit_v3_rr1_Sum.wav", 3.0)},
}
NEW = {"bass", "basspizz", "bearsax"}  # levelled between the ears; the older voices keep the sides they were heard with
FADE, LOOP_AT = 0.25, 1.5  # seconds of crossfade; the loop runs from LOOP_AT to the end


def piano_midi(stem):
    # Upright Piano files are numbered; MappingChart.txt gives each number's key (000 = 21).
    mp = dict(ln.strip().split("=") for ln in (VSCO / "Keys/Upright Piano/MappingChart.txt").read_text(encoding="utf-8").splitlines() if re.fullmatch(r"\d{3}=\d+", ln.strip()))
    return int(mp[stem.rsplit("_", 1)[1]])


def prepared(src, keep, loop, dst, centre=False):
    # Trimmed to `keep` seconds and peak-normalised to -1 dBFS, so the voices start level with
    # each other. A held voice's last FADE seconds become a crossfade into the audio before
    # LOOP_AT, so the loop LOOP_AT..end plays without a click; a struck one fades out.
    x, sr = sf.read(str(src), always_2d=True, dtype="float32")
    x = x[: int(keep * sr)]
    c = int(FADE * sr)
    w = np.linspace(0, 1, c, dtype=np.float32)[:, None]
    if centre and x.shape[1] == 2:
        # The room microphones lean one way; level the two sides so pan 0 is the middle.
        e = np.sqrt((x ** 2).mean(axis=0)); x *= np.sqrt(e.prod()) / np.maximum(e, 1e-9)
    if loop:
        a = int(LOOP_AT * sr)
        x[-c:] = x[-c:] * (1 - w) + x[a - c:a] * w
    else:
        x[-c:] *= 1 - w
    x *= 10 ** (-1 / 20) / max(1e-9, float(np.abs(x).max()))
    sf.write(str(dst), x, sr, subtype="PCM_16")
    return [round(LOOP_AT, 4), round(len(x) / sr, 4)] if loop else None


def encode(tmp, dst):
    # Only when missing: an Ogg encode differs run to run.
    if not dst.exists():
        subprocess.run(["ffmpeg", "-loglevel", "error", "-y", "-i", str(tmp), "-c:a", "libvorbis", "-q:a", "5", str(dst)], check=True)
    tmp.unlink()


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
        midi = piano_midi(p.stem) if oo is None else name_to_midi(p.stem[0].upper() + p.stem[1:].split("_")[0] if kind == "bearsax" else p.stem, oo)
        if kind == "bearsax" and midi is not None and midi % 3:
            continue
        if midi is None or any(z["midi"] == midi for z in zones):
            continue
        name = f"{kind}_{midi}.ogg"
        z = {"midi": midi, "url": f"samples/{name}", "source": p.name}
        tmp = out / f"_{kind}_{midi}.wav"
        lp = prepared(p, keep, loop, tmp, centre=kind in NEW)
        if lp:
            z["loop"] = lp
        encode(tmp, out / name)
        zones.append(z)
    manifest[kind] = sorted(zones, key=lambda z: z["midi"])
for kind, hits in struck.items():
    manifest[kind] = []
    for midi, (f, keep) in hits.items():
        tmp = out / f"_{kind}_{midi}.wav"
        prepared(VSCO / "Percussion" / f, keep, False, tmp, centre=True)
        encode(tmp, out / f"{kind}_{midi}.ogg")
        manifest[kind].append({"midi": midi, "url": f"samples/{kind}_{midi}.ogg", "source": Path(f).name, "fixed": True})
# Voices from sets beside VSCO 2 CE, all CC0 1.0: Karoryfer's Growlybass, War Tuba, Black And Green Guitars and Shinyguitar, VSCO's gong and bowed
# cymbal, and the Versilian Community Sample Library (commit c1ea7bc). Each starts at its onset (2 % of the
# peak, 5 ms kept before it) and is levelled between the ears. `midi` is the pitch measured, so a glass that
# is not on a key plays in tune. SG_VCSL_DIR names the library's folder when it is not beside VSCO 2 CE.
VCSL = Path(os.environ.get("SG_VCSL_DIR") or VSCO.parent / "vcsl")
KARO, IDIO = VSCO.parent / "rockkit", VCSL / "Idiophones"
note = lambda p, up: name_to_midi(p.stem[0].upper() + p.stem[1:].split("_")[0], up)
# The guitar files are named an octave above the pitch they sound (its sfz map puts twang_a3 on key 45, A2).
# Take them from the library's release zip: a copy from GitHub's "Code" button has its WAVs damaged by line-ending conversion.
GTR = KARO / "karoryfer.black-and-green-guitars/Samples/green/ord"
guitar = [(p, name_to_midi(p.stem.split("_")[1].capitalize(), -1)) for p in sorted(GTR.glob("twang_*_f_rr1.wav"))]
every3 = [(p, note(p, 1)) for p in sorted((KARO / "karoryfer.war-tuba/Samples").glob("*_s_vl3_rr1_cnd.wav"))]
extra = {  # kind: ([(file, midi)], seconds kept, loop, fixed)
    "growlybass": ([(p, note(p, -1)) for p in sorted((KARO / "karoryfer.growlybass/sustain").glob("*_f_rr1.wav"))], 5.0, False, False),
    "wartuba": ([(p, m) for p, m in every3 if m % 3 == 2], 1.2, False, False),
    # A green Gretsch Anniversary hollowbody, played plainly (Black And Green Guitars): every third note, rr1, forte.
    "hollowbody": ([(p, m) for p, m in guitar if m % 3 == 1], 4.0, False, False),
    # Shinyguitar's archtop through its microphone, the acoustic sound (D. Smolken, Karoryfer): every note it has (17, most a minor third apart), rr1, layer 3 of 4.
    "acoustic": ([(p, name_to_midi(p.stem.split("_")[0].capitalize(), 0)) for p in sorted((KARO / "karoryfer.shinyguitar/Samples/acoustic").glob("*_vl3_rr1_1.wav"))], 4.0, False, False),
    "gong": ([(VSCO / "Percussion/gongHit_mf.wav", 48), (VSCO / "Percussion/gongscrape_mf.wav", 60)], 9.0, False, True),
    "bowedcymbal": ([(VSCO / "Percussion/susCymb1-bow-3.wav", 48), (VSCO / "Percussion/susCymb1-bow-1.wav", 60)], 8.0, False, True),
    "vibraphone": ([(p, name_to_midi(p.stem.split("_")[2], 1)) for p in sorted((IDIO / "Struck Idiophones/Vibraphone/Soft Mallets").glob("*_v2_*.wav"))], 5.0, False, False),
    "wineglass": ([(p, m) for p, m in zip(sorted((IDIO / "Friction Idiophones/Wine Glasses/Sustains/Slow").glob("*.wav")), (75.21, 77.88, 82.48, 86.25))], 6.0, True, False),
    "framedrum": ([(VCSL / f"Membranophones/Struck Membranophones/Frame Drum/HDrum{s}_Hit_v2_rr1_Sum.wav", m) for s, m in (("L", 48), ("S", 60))], 2.0, False, True),
    "cajon": ([(IDIO / f"Struck Idiophones/Cajon/Cajon_hit{k}_f_rr1.wav", m) for k, m in ((1, 48), (2, 54), (3, 60))], 1.0, False, True),
    "oceandrum": ([(VCSL / "Membranophones/Other Membranophones/Ocean Drum/OceanDrum_Sus_1_Mid.wav", 60)], 8.0, True, True),
}
for kind, (files, keep, loop, fixed) in extra.items():
    manifest[kind] = []
    for p, midi in sorted(files, key=lambda f: f[1]):
        x, sr = sf.read(str(p), always_2d=True, dtype="float32")
        x = x[max(0, int(np.argmax(np.abs(x).max(axis=1) > 0.02 * np.abs(x).max())) - int(0.005 * sr)):]
        name = f"{kind}_{round(midi)}.ogg"
        cut, tmp = out / f"_{kind}_cut.wav", out / f"_{kind}_{round(midi)}.wav"
        sf.write(str(cut), x, sr, subtype="FLOAT")
        lp = prepared(cut, min(keep, len(x) / sr), loop, tmp, centre=True)
        cut.unlink(); encode(tmp, out / name)
        manifest[kind].append({"midi": midi, "url": f"samples/{name}", "source": p.name, **({"loop": lp} if lp else {}), **({"fixed": True} if fixed else {})})
# The sampled drum kit: Karoryfer Samples' Big Rusty Drums, CC0 1.0. A file name is in each microphone's
# folder, and the microphones are summed. Three loudness layers, spread over the set's own; each is
# levelled to the drum's target (RMS of the first 0.3 s, dB), so a hit's loudness is the take's alone.
# The snare sits 6 dB under the drawn kit (its RMS at decay 0.15 s) and the hi-hat 10 dB, because a
# recorded hit peaks far above its RMS; the rest are set by them. The kick is 6 dB over that rule,
# because RMS counts its low end, which small speakers barely play (CHANGELOG 0.4.1 and 0.4.2).
KICK, SNARE, HAT = -9.2, -17.6, -24.2
DRUMS = VSCO.parent / "rockkit/karoryfer.big-rusty-drums/Samples"
kit = {  # drum: (folder, seconds kept, takes a layer, target dB)
    "kick": ("kick_24/kick", 1.0, 2, KICK), "snare": ("snare_14/center", 1.0, 2, SNARE), "hat": ("hihat_14/cl", 0.6, 2, HAT),
    "crash": ("crash_17/cr", 3.5, 1, SNARE - 2), "ride": ("ride_22/rd", 3.0, 1, HAT), "china": ("china_18/cn", 2.5, 1, SNARE - 3), "tom": ("tom_14/center", 1.5, 1, SNARE),
}
manifest["kit"] = {}
for drum, (folder, keep, takes, target) in kit.items():
    mics = [m for m in sorted((DRUMS / folder).iterdir()) if m.is_dir()]
    by = {}
    for f in sorted(mics[0].glob("*.flac")):
        by.setdefault(int(re.search(r"vl(\d+)", f.name).group(1)), []).append(f.name)
    vls, manifest["kit"][drum] = sorted(by), []
    for k, (at, upto) in enumerate(((0.25, 0.3), (0.6, 0.65), (0.95, 2.0))):
        urls, gains, src = [], [], []
        for q, nm in enumerate(by[vls[min(len(vls) - 1, int(at * len(vls)))]][:takes]):
            parts = [sf.read(str(m / nm), always_2d=True, dtype="float32") for m in mics if (m / nm).exists()]
            sr = parts[0][1]
            x = np.zeros((max(len(p) for p, _ in parts), 2), dtype=np.float32)
            for p, _ in parts:
                x[: len(p)] += p if p.shape[1] == 2 else np.repeat(p, 2, axis=1)
            # Start at the hit (2 % of the peak, 2 ms kept before it), level the two ears, fade the end.
            at0 = max(0, int(np.argmax(np.abs(x).max(axis=1) > 0.02 * np.abs(x).max())) - int(0.002 * sr))
            x = x[at0: at0 + int(keep * sr)]
            e = np.sqrt((x ** 2).mean(axis=0)); x *= np.sqrt(e.prod()) / np.maximum(e, 1e-9)
            c = int(FADE * sr); x[-c:] *= np.linspace(1, 0, c, dtype=np.float32)[:, None]
            x *= 10 ** (-1 / 20) / max(1e-9, float(np.abs(x).max()))
            rms = float(np.sqrt((x[: int(0.3 * sr)] ** 2).mean()))
            name = f"kit_{drum}_{k}{'ab'[q]}.ogg"; tmp = out / f"_{name}.wav"
            sf.write(str(tmp), x, sr, subtype="PCM_16")
            encode(tmp, out / name)
            urls.append(f"samples/{name}"); gains.append(10 ** (target / 20) / rms); src.append(nm)
        manifest["kit"][drum].append({"upto": upto, "gain": [round(g, 4) for g in gains], "urls": urls, "source": src})
ir = make_ir(3.2, bright=0.5)
sf.write(out / "hall_ir.wav", (ir / np.abs(ir).max()).astype(np.float32), SR, subtype="PCM_16")
manifest["ir"] = {"url": "samples/hall_ir.wav", "peak_normalised": True}
(out / "manifest.json").write_text(json.dumps(manifest, indent=1), encoding="utf-8")
print({k: len(v) for k, v in manifest.items() if isinstance(v, list)}, sum(f.stat().st_size for f in out.iterdir()) // 1024, "KB")
