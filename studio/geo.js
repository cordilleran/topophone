// Map projection for the studio, and terrio loaded only when a page needs it. terrio's wasm is
// 15 MB, and most packs need it only to project site points, so the common map projections
// are computed here and terrio loads on first use (a netCDF or Zarr read, or another CRS).
import { counted } from "./progress.js";
import initTerrio, * as terrio from "./vendor/terrio/terrio.js";

let ready = null, loaded = false;
export const loadTerrio = async () => {
  ready ??= fetch("vendor/terrio/terrio_bg.wasm").then((r) => { if (!r.ok) throw new Error(`terrio: HTTP ${r.status}`); return initTerrio({ module_or_path: counted(r) }); }).then(() => { loaded = true; });
  // A failed load is not kept: the next call tries again (an offline moment broke it for the visit).
  try { await ready; } catch (e) { ready = null; throw e; }
  return terrio;
};

// Albers equal-area conic on GRS80 (Snyder 1987, eqs 3-12, 14-3 to 14-6). NAD83 and WGS84 are
// taken as the same datum, as PROJ does with no grid shift. test_studio.py checks these
// against terrio for every site in the catalogue.
const GRS80 = { a: 6378137, f: 1 / 298.257222101 };
const ALBERS = {
  "EPSG:3005": { lat1: 50, lat2: 58.5, lat0: 45, lon0: -126, x0: 1000000, y0: 0 },
  "EPSG:3175": { lat1: 42.122774, lat2: 49.01518, lat0: 45.568977, lon0: -83.248627, x0: 1000000, y0: 1000000 },
};

function albers(p) {
  const { a, f } = GRS80, e2 = f * (2 - f), e = Math.sqrt(e2), r = Math.PI / 180;
  const q = (ph) => { const s = Math.sin(ph); return (1 - e2) * (s / (1 - e2 * s * s) - (1 / (2 * e)) * Math.log((1 - e * s) / (1 + e * s))); };
  const m = (ph) => Math.cos(ph) / Math.sqrt(1 - e2 * Math.sin(ph) ** 2);
  const [m1, m2, q0, q1, q2] = [m(p.lat1 * r), m(p.lat2 * r), q(p.lat0 * r), q(p.lat1 * r), q(p.lat2 * r)];
  const n = (m1 * m1 - m2 * m2) / (q2 - q1), C = m1 * m1 + n * q1, rho0 = (a * Math.sqrt(C - n * q0)) / n;
  return (lon, lat) => {
    const rho = (a * Math.sqrt(C - n * q(lat * r))) / n, th = n * (lon - p.lon0) * r;
    return [p.x0 + rho * Math.sin(th), p.y0 + rho0 - rho * Math.cos(th)];
  };
}

export const projects = (crs) => crs in ALBERS || crs === "EPSG:3857";

// Longitudes and latitudes (EPSG:4326) to the map CRS, as [Float64Array xs, Float64Array ys].
// A CRS not listed here needs terrio: the page awaits loadTerrio() first (see projects()).
export function project(lons, lats, crs) {
  const n = lons.length, xs = new Float64Array(n), ys = new Float64Array(n);
  if (crs in ALBERS) {
    const fw = albers(ALBERS[crs]);
    for (let i = 0; i < n; i++) [xs[i], ys[i]] = fw(lons[i], lats[i]);
    return [xs, ys];
  }
  if (crs === "EPSG:3857") {
    const R = 6378137, r = Math.PI / 180;
    for (let i = 0; i < n; i++) { xs[i] = R * lons[i] * r; ys[i] = R * Math.log(Math.tan(Math.PI / 4 + (lats[i] * r) / 2)); }
    return [xs, ys];
  }
  if (!loaded) throw new Error(`${crs}: terrio is not loaded`);
  return terrio.transformPoints(Float64Array.from(lons), Float64Array.from(lats), "EPSG:4326", crs, null, {});
}
