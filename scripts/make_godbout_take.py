"""Writes data/take_godbout_counts.json: the hit counts of the song Godbout Outlook, read from the
forecast by take settings alone (four Euclidean patterns, and the mode by temperature).
Usage: python3 -I scripts/make_godbout_take.py"""
import json
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
FIELDS = {"temp": "t2m", "pressure": "mslp", "rain": "rain", "snow": "snow", "wind": "wind10", "wind_up": "wind700", "cloud": "cloud", "precip": "precip"}


def pattern(tid, name, kind, field, base, edges, degree, vel, above=None, rotate=0, pan=0.0):
    return {"id": tid, "name": name, "kind": kind,
            "emitter": {"type": "pattern", "gate": f"fc.{field}", "register": {"order": "listed", "spacing_degrees": 0}, "degree": {"fixed": degree},
                        "velocity": {"fixed": vel}, "hits": {"levels": {"field": f"fc.{field}", "edges": edges, "base": base}}, "grid": 16, "rotate": rotate, "ring_slots": 1.5},
            "strip": {"level": 1.0, "pan": {"fixed": pan}, "mute": False, "solo": False},
            "when": {"field": f"fc.{field}", "op": ">", "value": above} if above is not None else None}


def edges(lo, hi, a, b):
    """The values at which round(interp(x, [a, b], [lo, hi])) steps up."""
    return [round(a + (k + 0.5) * (b - a) / (hi - lo), 6) for k in range(hi - lo)]


third = [round((k + 0.5) / 1.5, 6) for k in range(6)]
take = {
    "schema": "sg-take/2", "id": "take_godbout_counts", "title": "Godbout Outlook: the counts",
    "shapers": [{"kind": "time_series", "id": "fc", "source": "godbout", "sites": ["village"], "step_minutes": 360, "utc_offset_minutes": -300,
                 "fields": [{"id": k, "variable": v} for k, v in FIELDS.items()]}],
    "clock": {"step_seconds": 1.904762, "lead_in_seconds": 0.0},
    "harmony": {"root_midi": 50, "scale": [0, 2, 3, 5, 7, 9, 10],
                "changes": {"field": "temp_step", "edges": [3.0], "modes": [{"id": "aeolian", "scale": [0, 2, 3, 5, 7, 8, 10]}, {"id": "dorian", "scale": [0, 2, 3, 5, 7, 9, 10]}]}},
    "derive": [{"op": "reduce", "id": "temp_step", "of": "fc.temp", "stat": "median"}],
    "tracks": [
        pattern("congas", "Surface wind", "conga", "wind", 3, edges(3, 9, 0, 40), 0, 0.45, pan=0.1),
        pattern("logs", "Rain", "logdrum", "rain", 3, third, 7, 0.5, above=0.1, rotate=3, pan=-0.3),
        pattern("glock", "Snow", "glock", "snow", 3, [0.5, 1.5, 2.5, 3.5], 14, 0.4, above=0.1, rotate=5, pan=0.35),
        pattern("pizz", "Wind aloft", "bare", "wind_up", 2, [17.5, 32.5, 47.5, 62.5, 77.5, 92.5], 0, 0.5, rotate=2, pan=-0.1),
    ],
    "bars": {"values": "fc.temp", "coverage": "fc.temp"},
}
out = ROOT / "data/take_godbout_counts.json"
out.write_text(json.dumps(take, indent=1) + "\n", encoding="utf-8")
print(f"wrote {out}")
