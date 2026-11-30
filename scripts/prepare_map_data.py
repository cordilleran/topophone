"""Map data for the Snow Course basemap. Usage: prepare_map_data.py <stations.json> <fwa_kettle.geojson> <outdir>
Writes extent.json (stations plus 14 km, 4:5 portrait, EPSG:3005) and map.gpkg (extent, streams order >= 4).
The FWA Kettle extract's CRS tag says WGS84 but its coordinates are BC Albers (memory note), so the CRS is set, not reprojected."""
import json, sys
import geopandas as gpd, shapely.geometry as sg
from pyproj import Transformer
st = json.load(open(sys.argv[1])); out = sys.argv[3].rstrip("/") + "/"
tr = Transformer.from_crs(4326, 3005, always_xy=True)
xy = [tr.transform(s["lon"], s["lat"]) for s in st]
xs = [p[0] for p in xy]; ys = [p[1] for p in xy]; m = 14000
x0, x1, y0, y1 = min(xs) - m, max(xs) + m, min(ys) - m, max(ys) + m
cx, cy = (x0 + x1) / 2, (y0 + y1) / 2; w = x1 - x0; h = y1 - y0
if w / h < 0.8: w = h * 0.8
else: h = w / 0.8
x0, x1, y0, y1 = round(cx - w / 2), round(cx + w / 2), round(cy - h / 2), round(cy + h / 2)
json.dump({"crs": "EPSG:3005", "xmin": x0, "ymin": y0, "xmax": x1, "ymax": y1}, open(out + "extent.json", "w"))
gpd.GeoDataFrame({"name": ["extent"]}, geometry=[sg.box(x0, y0, x1, y1)], crs=3005).to_file(out + "map.gpkg", layer="extent")
f = gpd.read_file(sys.argv[2]).set_crs(3005, allow_override=True)
f = f[f.STREAM_ORDER >= 4].clip(sg.box(x0, y0, x1, y1))[["STREAM_ORDER", "GNIS_NAME", "geometry"]].rename(columns={"STREAM_ORDER": "order", "GNIS_NAME": "name"})
f["geometry"] = f.geometry.force_2d()
f.to_file(out + "map.gpkg", layer="streams")
print("extent", x0, y0, x1, y1, len(f), "stream segments")
