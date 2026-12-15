// Reading a catalogue entry's source as the catalogue says (netCDF or Zarr through terrio, or
// sg-source-json/1), and staging it in a Session. Shared by the studio; the workbench page keeps
// its own copy of the same code until it moves here. Names no piece or source.
import { loadTerrio } from "./geo.js";
import { counted } from "./progress.js";

// Catalogue paths are plain relative paths under the page: no scheme, no leading slash, no dot
// segments, no query, fragment, backslash or percent escapes.
const SEG = /^(?!\.\.?$)[A-Za-z0-9_.][A-Za-z0-9_.-]*$/;
export const safeRel = (u) => typeof u === "string" && u.length < 512 && u.split("/").every((x) => SEG.test(x));
export const get = async (url) => { if (!safeRel(url)) throw new Error(`refused path ${String(url).slice(0, 80)}`); const r = await fetch(url); if (!r.ok) throw new Error(`${url}: HTTP ${r.status}`); return counted(r); };

async function readMultidim(src, zarr) {
  const { openMultidim } = await loadTerrio();
  let ds;
  if (zarr) {
    const keys = await (await get(src.zarr_keys_url)).json();
    if (!Array.isArray(keys) || keys.length > 4096 || keys.some((k) => !safeRel(k) || k === "__proto__")) throw new Error("zarr key list has an unsafe path");
    const store = Object.create(null);
    await Promise.all(keys.map(async (k) => { store[k] = new Uint8Array(await (await get(`${src.zarr_url}/${k}`)).arrayBuffer()); }));
    ds = openMultidim(store);
  } else {
    ds = openMultidim(new Uint8Array(await (await get(src.url)).arrayBuffer()));
  }
  const time = ds.array(`/${src.time}`);
  const tattr = time.info().attributes;
  const offsets = Float64Array.from(time.read(), (x) => Number(x));
  const va = ds.array(`/${src.variable}`);
  const info = va.info();
  const dims = (info.dimensions || info.dims || []).map((d) => (typeof d === "string" ? d : d?.name));
  if (dims.length !== 2 || dims[1] !== src.time) throw new Error(`${src.variable}: expected [site, ${src.time}], got [${dims}]`);
  const dtype = String(va.dtype ?? info.dtype ?? "");
  if (dtype && !/float32|f4/i.test(dtype)) throw new Error(`${src.variable} is ${dtype}, not float32`);
  const fillRaw = info.attributes._FillValue, fill = Array.isArray(fillRaw) ? fillRaw[0] : fillRaw;
  const values = Float32Array.from(va.read());
  const sites = [...(await (await get(src.sites_url)).json())].sort((a, b) => a.index - b.index)
    .map((x) => ({ id: x.id, name: x.name, lat: x.lat, lon: x.lon, elevation_m: x.elevation_m }));
  const vattrs = fill == null || fill === "" || !Number.isFinite(Number(fill)) ? {} : { _FillValue: String(fill) };
  const descriptor = { id: src.id, kind: zarr ? "zarr" : "netcdf", path_hint: zarr ? src.zarr_url : src.path_hint || src.url,
    dims: { [dims[0]]: sites.length, [src.time]: offsets.length },
    variables: { [src.time]: { dims: [src.time], dtype: "f64", units: tattr.units, attributes: { calendar: tattr.calendar || "standard" } },
      [src.variable]: { dims, dtype: "f32", units: src.units, attributes: vattrs } },
    site_dim: dims[0], sites };
  return { descriptor, arrays: { [src.time]: offsets, [src.variable]: values } };
}

// JSON has no NaN: null is a gap and becomes NaN, never 0. Plain names, own keys, a size cap.
const MAX_ELEMENTS = 5e6;
const NAME = /^[A-Za-z][A-Za-z0-9_.-]{0,63}$/;
// /2 lets a place go without lat and lon (never a made-up point); /1 still needs both. The engine
// checks the rest on add (agreed attribute names, ranges, flags), as it does for the command line.
export const SOURCE_SCHEMAS = ["sg-source-json/1", "sg-source-json/2"];
export function fromSourceJson(j, id) {
  if (!SOURCE_SCHEMAS.includes(j?.schema)) throw new Error(`expected schema ${SOURCE_SCHEMAS.join(" or ")}`);
  if (!j.descriptor || typeof j.descriptor !== "object" || !j.descriptor.variables || typeof j.descriptor.variables !== "object") throw new Error("no descriptor.variables");
  if (j.schema === "sg-source-json/1" && (j.descriptor.sites || []).some((x) => x?.lat == null || x?.lon == null)) throw new Error("an sg-source-json/1 place needs lat and lon (a place may go without them in /2)");
  const d = { ...j.descriptor };
  if (id) d.id = id;
  const arrays = Object.create(null);
  let total = 0;
  for (const name of Object.keys(d.variables)) {
    const v = d.variables[name];
    if (!NAME.test(name)) throw new Error(`variable name ${JSON.stringify(name).slice(0, 40)} is not a plain name`);
    if (!v || !Array.isArray(v.dims)) throw new Error(`variable ${name} has no dims`);
    const raw = Object.hasOwn(j.arrays || {}, name) ? j.arrays[name] : null;
    if (!Array.isArray(raw)) throw new Error(`no array ${name}`);
    total += raw.length;
    if (total > MAX_ELEMENTS) throw new Error(`more than ${MAX_ELEMENTS} values in all`);
    const xs = raw.map((x, i) => {
      if (x === null) return NaN;
      if (typeof x !== "number") throw new Error(`${name}[${i}] is neither a number nor null`);
      return x;
    });
    arrays[name] = v.dtype === "f64" ? Float64Array.from(xs) : Float32Array.from(xs);
  }
  return { descriptor: d, arrays };
}

export async function readSource(src, zarr = false) {
  if (src.format === "netcdf") return readMultidim(src, zarr && !!src.zarr_url);
  if (SOURCE_SCHEMAS.includes(src.format)) { const r = fromSourceJson(await (await get(src.url)).json(), src.id); r.descriptor.path_hint = src.url; return r; }
  throw new Error(`unknown source format ${src.format}`);
}

export function stage(sess, read) {
  for (const [name, a] of Object.entries(read.arrays)) {
    if (a instanceof Float64Array) sess.stage_f64(name, a); else sess.stage_f32(name, a);
  }
  return JSON.parse(sess.add_source(JSON.stringify({ source: read.descriptor })));
}

// A time axis as labels: dates when every step is at midnight, otherwise to the minute, in UTC. A
// unit or a calendar it does not know is refused, never read as days.
const SECONDS = { day: 86400, d: 86400, hour: 3600, hr: 3600, h: 3600, minute: 60, min: 60, second: 1, sec: 1, s: 1 };
export function timeLabels(v, t) {
  const m = /^\s*([a-z]+)\s+since\s+(\d{4}-\d{2}-\d{2})(?:[T ]\s*(\d{2}):(\d{2})(?::(\d{2})(?:\.0+)?)?)?\s*(?:Z|UTC|\+00:?00)?\s*$/i.exec(v?.units || "");
  const u = (m?.[1] || "").toLowerCase(), per = Object.hasOwn(SECONDS, u) ? SECONDS[u] : Object.hasOwn(SECONDS, u.slice(0, -1)) && u.endsWith("s") ? SECONDS[u.slice(0, -1)] : null;
  if (!per) throw new Error(`the time unit "${String(v?.units || "").slice(0, 40)}" is not one the chart reads`);
  const cal = String(v.attributes?.calendar || "standard").toLowerCase();
  if (!["standard", "gregorian", "proleptic_gregorian"].includes(cal)) throw new Error(`the ${cal.slice(0, 20)} calendar is not one the chart reads`);
  const o = Date.parse(`${m[2]}T${m[3] || "00"}:${m[4] || "00"}:${m[5] || "00"}Z`);
  const iso = Array.from(t, (x) => { const d = new Date(Math.round((o + x * per * 1000) / 60000) * 60000); if (Number.isNaN(d.getTime())) throw new Error("a time step is not a date"); return d.toISOString(); });
  return iso.every((d) => d.slice(11, 16) === "00:00") ? iso.map((d) => d.slice(0, 10)) : iso.map((d) => `${d.slice(0, 16)}Z`);
}
