//! Native reads through terrio's multidim layer (netCDF/HDF5, Zarr), and the small JSON source
//! format for fixtures. The engine never reads a file: this module does, and hands the arrays in.
use sg_core::source::{DType, Site, SourceDescriptor, VariableDesc};
use sg_engine::{ArrayData, Arrays};
use std::collections::BTreeMap;
use terrio::DataType;
use terrio::multidim::{self, Buffer};

fn f64s(b: &Buffer) -> Result<Vec<f64>, String> {
    let w = match b.data_type {
        DataType::F64 | DataType::I64 | DataType::U64 => 8,
        DataType::F32 | DataType::I32 | DataType::U32 => 4,
        other => return Err(format!("unsupported type {other:?}")),
    };
    Ok(b.bytes
        .chunks_exact(w)
        .map(|c| match b.data_type {
            DataType::F64 => f64::from_le_bytes(c.try_into().unwrap()),
            DataType::I64 => i64::from_le_bytes(c.try_into().unwrap()) as f64,
            DataType::U64 => u64::from_le_bytes(c.try_into().unwrap()) as f64,
            DataType::F32 => f32::from_le_bytes(c.try_into().unwrap()) as f64,
            DataType::I32 => i32::from_le_bytes(c.try_into().unwrap()) as f64,
            _ => u32::from_le_bytes(c.try_into().unwrap()) as f64,
        })
        .collect())
}

pub struct Data {
    pub units: String,
    pub calendar: String,
    pub snw: Vec<Vec<f32>>,
    pub fill: Option<f32>,
}

pub fn read(path: &str) -> Result<Data, String> {
    let ds = multidim::open(path).map_err(|e| format!("terrio open {path}: {e}"))?;
    let time = ds.array("time").map_err(|e| e.to_string())?;
    let attr = |k: &str| {
        time.info
            .attributes
            .get(k)
            .and_then(|v| v.as_str())
            .map(str::to_string)
    };
    let units = attr("units").ok_or("time has no units attribute")?;
    let calendar = attr("calendar").unwrap_or_else(|| "standard".into());
    let t = f64s(&time.read().map_err(|e| e.to_string())?)?;
    let snw = ds.array("snw").map_err(|e| e.to_string())?;
    let dims: Vec<String> = snw.info.dimensions.iter().map(|d| d.name.clone()).collect();
    if dims.last().map(String::as_str) != Some("time") {
        return Err(format!("snw dims {dims:?}: expected time last"));
    }
    if snw.info.data_type != DataType::F32 {
        return Err(format!("snw is {:?}, expected Float32", snw.info.data_type));
    }
    let fill = snw
        .info
        .attributes
        .get("_FillValue")
        .and_then(|v| {
            v.as_f64()
                .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
        })
        .map(|f| f as f32);
    let buf = snw.read().map_err(|e| e.to_string())?;
    let nt = t.len();
    if nt == 0 {
        return Err("time axis is empty".into());
    }
    let all: Vec<f32> = buf
        .bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| f32::from_le_bytes(*c))
        .collect();
    if !all.len().is_multiple_of(nt) {
        return Err("snw length is not a multiple of time".into());
    }
    Ok(Data {
        units,
        calendar,
        snw: all.chunks(nt).map(<[f32]>::to_vec).collect(),
        fill,
    })
}

fn attr_string(v: &serde_json::Value) -> Option<String> {
    match v {
        serde_json::Value::String(s) => Some(s.clone()),
        serde_json::Value::Number(n) => Some(n.to_string()),
        serde_json::Value::Array(a) if a.len() == 1 => attr_string(&a[0]),
        _ => None,
    }
}

/// Station sidecar rows (the spike's `kettle2e_stations.json`), sorted into array order.
#[derive(serde::Deserialize)]
struct SidecarRow {
    index: usize,
    id: String,
    name: String,
    lat: f64,
    lon: f64,
    elevation_m: Option<f64>,
}

pub fn sites(path: &str) -> Result<Vec<Site>, String> {
    let mut rows: Vec<SidecarRow> =
        serde_json::from_str(&std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?)
            .map_err(|e| format!("{path}: {e}"))?;
    rows.sort_by_key(|r| r.index);
    if rows.iter().enumerate().any(|(i, r)| r.index != i) {
        return Err(format!(
            "{path}: station indices must run 0, 1, 2 ... without gaps"
        ));
    }
    Ok(rows
        .into_iter()
        .map(|r| Site {
            id: r.id,
            name: r.name,
            lat: Some(r.lat),
            lon: Some(r.lon),
            elevation_m: r.elevation_m,
        })
        .collect())
}

/// Reads the named variables of a netCDF or Zarr store into a descriptor and typed arrays.
pub fn read_multidim(
    path: &str,
    id: &str,
    vars: &[String],
    site_list: Vec<Site>,
) -> Result<(SourceDescriptor, Arrays), String> {
    let ds = multidim::open(path).map_err(|e| format!("terrio open {path}: {e}"))?;
    let mut dims = BTreeMap::new();
    let mut variables = BTreeMap::new();
    let mut arrays = Arrays::new();
    let mut site_dim = None;
    for name in vars {
        let a = ds.array(name).map_err(|e| format!("{name}: {e}"))?;
        let names: Vec<String> = a.info.dimensions.iter().map(|d| d.name.clone()).collect();
        for d in &a.info.dimensions {
            dims.insert(d.name.clone(), d.size);
        }
        if names.len() == 2 {
            site_dim.get_or_insert_with(|| names[0].clone());
        }
        let mut attributes = BTreeMap::new();
        if let Some(m) = a.info.attributes.as_object() {
            for (k, v) in m {
                if let Some(s) = attr_string(v) {
                    attributes.insert(k.clone(), s);
                }
            }
        }
        let units = attributes.get("units").cloned();
        let buf = a.read().map_err(|e| format!("{name}: {e}"))?;
        let (dtype, data) = if a.info.data_type == DataType::F32 {
            (
                DType::F32,
                ArrayData::F32(
                    buf.bytes
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .map(|c| f32::from_le_bytes(*c))
                        .collect(),
                ),
            )
        } else {
            (DType::F64, ArrayData::F64(f64s(&buf)?))
        };
        variables.insert(
            name.clone(),
            VariableDesc {
                dims: names,
                dtype,
                units,
                attributes,
            },
        );
        arrays.insert(name.clone(), data);
    }
    let kind = if path.trim_end_matches('/').ends_with(".zarr") {
        "zarr"
    } else {
        "netcdf"
    };
    let desc = SourceDescriptor {
        id: id.into(),
        kind: kind.into(),
        path_hint: Some(path.into()),
        dims,
        variables,
        site_dim: if site_list.is_empty() { None } else { site_dim },
        sites: site_list,
        hash: None,
    };
    Ok((desc, arrays))
}

/// `sg-source-json/1` and `/2`: `{"descriptor": {...}, "arrays": {"name": [numbers or null]}}`.
/// Null is a gap (NaN). `/2` lets a place go without lat and lon; `/1` still needs both.
pub fn read_json_source(path: &str) -> Result<(SourceDescriptor, Arrays), String> {
    let v: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?)
            .map_err(|e| format!("{path}: {e}"))?;
    let schema = v.get("schema").and_then(|s| s.as_str());
    if !matches!(schema, Some("sg-source-json/1" | "sg-source-json/2")) {
        return Err(format!(
            "{path}: expected schema sg-source-json/1 or sg-source-json/2"
        ));
    }
    let mut desc: SourceDescriptor = serde_json::from_value(v["descriptor"].clone())
        .map_err(|e| format!("{path} descriptor: {e}"))?;
    if schema == Some("sg-source-json/1")
        && desc
            .sites
            .iter()
            .any(|s| s.lat.is_none() || s.lon.is_none())
    {
        return Err(format!(
            "{path}: an sg-source-json/1 place needs lat and lon (a place may go without them in /2)"
        ));
    }
    desc.validate()
        .map_err(|e| format!("{path}: {} ({})", e.message, e.path))?;
    desc.path_hint = Some(path.into());
    let mut arrays = Arrays::new();
    for (name, vd) in &desc.variables {
        let vals = v["arrays"][name]
            .as_array()
            .ok_or_else(|| format!("{path}: no array {name}"))?;
        let xs = vals
            .iter()
            .enumerate()
            .map(|(i, x)| match x {
                serde_json::Value::Null => Ok(f64::NAN),
                // As the page reads it: only null is a gap.
                _ => x
                    .as_f64()
                    .ok_or_else(|| format!("{path}: {name}[{i}] is neither a number nor null")),
            })
            .collect::<Result<Vec<f64>, String>>()?;
        arrays.insert(
            name.clone(),
            match vd.dtype {
                DType::F32 => ArrayData::F32(xs.iter().map(|x| *x as f32).collect()),
                DType::F64 => ArrayData::F64(xs),
            },
        );
    }
    Ok((desc, arrays))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(values: &str) -> Result<Arrays, String> {
        let dir = std::env::temp_dir().join(format!("sg-io-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join(format!("{}.json", values.len()));
        std::fs::write(&p, format!(r#"{{"schema":"sg-source-json/1","descriptor":{{"id":"a","kind":"t","dims":{{"time":3}},"variables":{{"v":{{"dims":["time"],"dtype":"f64","units":"m"}}}}}},"arrays":{{"v":{values}}}}}"#)).unwrap();
        read_json_source(p.to_str().unwrap()).map(|r| r.1)
    }

    #[test]
    fn a_bad_cell_is_refused_and_null_is_a_gap() {
        let a = read("[1,null,3]").unwrap();
        assert!(
            matches!(&a["v"], ArrayData::F64(v) if v[0] == 1.0 && v[1].is_nan() && v[2] == 3.0)
        );
        for bad in [r#"[1,"NA",3]"#, "[1,true,30]", "[1,[2],300]", "[1,{},3000]"] {
            let e = read(bad).unwrap_err();
            assert!(
                e.contains("v[1] is neither a number nor null"),
                "{bad}: {e}"
            );
        }
    }

    #[test]
    fn version_2_lets_a_place_go_unknown_and_version_1_does_not() {
        let dir = std::env::temp_dir().join(format!("sg-io2-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = |schema: &str| {
            let p = dir.join(format!("{}.json", schema.replace('/', "_")));
            std::fs::write(&p, format!(r#"{{"schema":"{schema}","descriptor":{{"id":"a","kind":"t","dims":{{"site":1,"time":2}},"variables":{{"time":{{"dims":["time"],"dtype":"f64","units":"days since 2024-01-01"}},"v":{{"dims":["site","time"],"dtype":"f64","units":"m"}}}},"site_dim":"site","sites":[{{"id":"w","name":"Well"}}]}},"arrays":{{"time":[0,1],"v":[1,null]}}}}"#)).unwrap();
            read_json_source(p.to_str().unwrap())
        };
        let (d, _) = file("sg-source-json/2").unwrap();
        assert_eq!(d.sites[0].lon, None);
        let e = file("sg-source-json/1").unwrap_err();
        assert!(e.contains("needs lat and lon"), "{e}");
        let e = file("sg-source-json/3").unwrap_err();
        assert!(e.contains("expected schema"), "{e}");
    }
}
