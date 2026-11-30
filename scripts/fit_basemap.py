"""Crop the RustGIS basemap to the exact map extent by fitting pixel = a*X + b to the station
markers (with_st.png minus no_st.png). Usage: fit_basemap.py <map workdir> <stations.geojson> <extent.json> <web/data>"""
import itertools, json, sys
import numpy as np
from PIL import Image
from scipy import ndimage
from pyproj import Transformer
d, gjp, exp, out = (a.rstrip("/") + "/" if i in (0, 3) else a for i, a in enumerate(sys.argv[1:5]))
a = np.asarray(Image.open(d + "with_st.png").convert("RGB")).astype(int)
b = np.asarray(Image.open(d + "no_st.png").convert("RGB")).astype(int)
diff = np.abs(a - b).sum(2) > 60
lab, n = ndimage.label(diff)
pts = [c for c, s in zip(ndimage.center_of_mass(diff, lab, range(1, n + 1)), ndimage.sum(diff, lab, range(1, n + 1))) if s > 30]
tr = Transformer.from_crs(4326, 3005, always_xy=True)
X = np.array([tr.transform(*f["geometry"]["coordinates"]) for f in json.load(open(gjp))["features"]])
P = np.array([[c[1], c[0]] for c in pts])
if len(P) != len(X): sys.exit(f"{len(P)} markers found for {len(X)} stations")
best = None
for perm in itertools.permutations(range(len(P))):
    Q = P[list(perm)]
    A = np.c_[X[:, 0], np.ones(len(X))]; ax = np.linalg.lstsq(A, Q[:, 0], rcond=None)[0]
    B = np.c_[X[:, 1], np.ones(len(X))]; ay = np.linalg.lstsq(B, Q[:, 1], rcond=None)[0]
    r = np.sqrt(((A @ ax - Q[:, 0]) ** 2 + (B @ ay - Q[:, 1]) ** 2).mean())
    if best is None or r < best[0]: best = (r, ax, ay)
r, ax, ay = best
e = json.load(open(exp))
box = (round(ax[0] * e["xmin"] + ax[1]), round(ay[0] * e["ymax"] + ay[1]), round(ax[0] * e["xmax"] + ax[1]), round(ay[0] * e["ymin"] + ay[1]))
crop = Image.open(d + "no_st.png").convert("RGB").crop(box)
crop.save(out + "basemap.png"); crop.resize((crop.width // 2, crop.height // 2), Image.LANCZOS).save(out + "basemap_1x.png")
json.dump({**e, "px": list(crop.size), "fit_rms_px_300dpi": round(float(r), 3), "m_per_px": [round(1 / ax[0], 3), round(-1 / ay[0], 3)],
           "source": "RustGIS 0.8.0 layout export, 300 dpi, cropped by a fit to the 6 station markers"}, open(out + "basemap.json", "w"))
print("rms px", round(float(r), 3), "crop", crop.size)
