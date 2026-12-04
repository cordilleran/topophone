//! The SourceStore: arrays held by the session, keyed by content hash, outside the
//! project file, undo and history. Typed buffers in, slices out; one copy per array.
use sg_core::Error;
use sg_core::source::{DType, SourceDescriptor};
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq)]
pub enum ArrayData {
    F32(Vec<f32>),
    F64(Vec<f64>),
}

impl ArrayData {
    pub fn len(&self) -> usize {
        match self {
            ArrayData::F32(v) => v.len(),
            ArrayData::F64(v) => v.len(),
        }
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    pub fn dtype(&self) -> DType {
        match self {
            ArrayData::F32(_) => DType::F32,
            ArrayData::F64(_) => DType::F64,
        }
    }
    pub fn get(&self, i: usize) -> f64 {
        match self {
            ArrayData::F32(v) => f64::from(v[i]),
            ArrayData::F64(v) => v[i],
        }
    }
    /// As f64; f32 values by their shortest decimal (`sg_core::score::f32_dec`), so a value
    /// shown or scored prints as it was stored.
    pub fn to_f64(&self) -> Vec<f64> {
        match self {
            ArrayData::F32(v) => v.iter().map(|x| sg_core::score::f32_dec(*x)).collect(),
            ArrayData::F64(v) => v.clone(),
        }
    }
}

/// FNV-1a, 64 bit: a content id for re-attaching the same arrays after `project.load`. Not a
/// security check; the engine never trusts a file, only what a surface hands in.
pub struct Fnv(u64);
impl Fnv {
    pub fn new() -> Self {
        Fnv(0xcbf2_9ce4_8422_2325)
    }
    pub fn eat(&mut self, b: &[u8]) {
        for x in b {
            self.0 ^= u64::from(*x);
            self.0 = self.0.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    pub fn hex(&self) -> String {
        format!("fnv1a64:{:016x}", self.0)
    }
}
impl Default for Fnv {
    fn default() -> Self {
        Self::new()
    }
}

pub type Arrays = BTreeMap<String, ArrayData>;

pub fn hash(desc: &SourceDescriptor, arrays: &Arrays) -> String {
    let mut h = Fnv::new();
    for (name, a) in arrays {
        h.eat(name.as_bytes());
        h.eat(&[0]);
        for d in desc.shape(name).unwrap_or_default() {
            h.eat(&(d as u64).to_le_bytes());
        }
        match a {
            // Every NaN hashes alike: a file's NaN payload and the one JavaScript makes on a copy
            // can differ in bits but mean the same gap.
            ArrayData::F32(v) => {
                h.eat(b"f32");
                v.iter().for_each(|x| {
                    h.eat(
                        &(if x.is_nan() { f32::NAN } else { *x })
                            .to_bits()
                            .to_le_bytes(),
                    )
                });
            }
            ArrayData::F64(v) => {
                h.eat(b"f64");
                v.iter().for_each(|x| {
                    h.eat(
                        &(if x.is_nan() { f64::NAN } else { *x })
                            .to_bits()
                            .to_le_bytes(),
                    )
                });
            }
        }
    }
    h.hex()
}

/// The attributes that change what a number means (a take refuses data whose meaning moved),
/// including those that decide whether a number is a gap (`_FillValue`, `valid_min`).
/// Provenance (licence, credit, address, long name, import note) is left out: a corrected credit
/// line is the same data.
pub const MEANING_ATTRS: &[&str] = &[
    "_FillValue",
    "calendar",
    "cell_methods",
    "direction",
    "flag_meanings",
    "flag_values",
    "missing_value",
    "standard_name",
    "statistic",
    "stamp",
    "valid_max",
    "valid_min",
];

/// A source's identity for a take (`m1:<hex>`): its values and what they mean.
/// Values are read as the engine reads them (an f32 by its shortest decimal, so an f32 file and
/// its f64 copy agree), every NaN alike and minus zero
/// as zero; meaning is each variable's dims, units and the MEANING_ATTRS, and each site's id and
/// place. A content id against accidents, not a security check. The store's own hash (values
/// only, `hash`) is unchanged, so scores and goldens do not move.
pub fn meaning_hash(desc: &SourceDescriptor, arrays: &Arrays) -> String {
    let mut h = Fnv::new();
    h.eat(b"m1");
    let num = |h: &mut Fnv, x: f64| {
        let x = if x.is_nan() {
            f64::NAN
        } else if x == 0.0 {
            0.0
        } else {
            x
        };
        h.eat(&x.to_bits().to_le_bytes());
    };
    for (name, v) in &desc.variables {
        h.eat(name.as_bytes());
        h.eat(&[0]);
        for d in &v.dims {
            h.eat(d.as_bytes());
            h.eat(&[1]);
        }
        for d in desc.shape(name).unwrap_or_default() {
            h.eat(&(d as u64).to_le_bytes());
        }
        h.eat(v.units.as_deref().unwrap_or("").as_bytes());
        h.eat(&[2]);
        for k in MEANING_ATTRS {
            if let Some(a) = v.attributes.get(*k) {
                h.eat(k.as_bytes());
                h.eat(&[3]);
                h.eat(a.as_bytes());
                h.eat(&[4]);
            }
        }
        match arrays.get(name) {
            Some(ArrayData::F32(a)) => a
                .iter()
                .for_each(|&x| num(&mut h, sg_core::score::f32_dec(x))),
            Some(ArrayData::F64(a)) => a.iter().for_each(|&x| num(&mut h, x)),
            None => h.eat(b"absent"),
        }
    }
    h.eat(desc.site_dim.as_deref().unwrap_or("").as_bytes());
    for st in &desc.sites {
        h.eat(st.id.as_bytes());
        h.eat(&[5]);
        for x in [st.lat, st.lon, st.elevation_m] {
            match x {
                Some(x) => num(&mut h, x),
                None => h.eat(b"none"),
            }
        }
    }
    format!("m1:{:016x}", h.0)
}

/// Checks that the arrays are exactly the descriptor's variables, types and shapes.
pub fn check(desc: &SourceDescriptor, arrays: &Arrays) -> Result<(), Error> {
    for name in desc.variables.keys() {
        if !arrays.contains_key(name) {
            return Err(Error::new(
                "missing_param",
                format!("arrays.{name}"),
                "the descriptor names a variable with no array",
            ));
        }
    }
    for (name, a) in arrays {
        let v = desc.variables.get(name).ok_or_else(|| {
            Error::new(
                "unknown_param",
                format!("arrays.{name}"),
                "an array the descriptor does not name",
            )
        })?;
        if v.dtype != a.dtype() {
            return Err(Error::new(
                "bad_type",
                format!("arrays.{name}"),
                format!("descriptor says {:?}, array is {:?}", v.dtype, a.dtype()),
            ));
        }
        // checked: on wasm32 a usize is 32 bits, and 65536 x 65536 would wrap to 0.
        let n = desc
            .shape(name)?
            .iter()
            .try_fold(1usize, |acc, d| acc.checked_mul(*d))
            .ok_or_else(|| {
                Error::new(
                    "out_of_bounds",
                    format!("arrays.{name}"),
                    "the shape is too large",
                )
            })?;
        if n != a.len() {
            return Err(Error::invalid(
                format!("arrays.{name}"),
                format!("{} values for a shape of {n}", a.len()),
            ));
        }
    }
    Ok(())
}

#[derive(Debug, Default)]
pub struct SourceStore {
    by_hash: BTreeMap<String, Arrays>,
}

impl SourceStore {
    pub fn insert(&mut self, h: String, arrays: Arrays) {
        self.by_hash.insert(h, arrays);
    }
    pub fn get(&self, h: &str) -> Option<&Arrays> {
        self.by_hash.get(h)
    }
    pub fn remove(&mut self, h: &str) {
        self.by_hash.remove(h);
    }
    pub fn retain(&mut self, keep: impl Fn(&str) -> bool) {
        self.by_hash.retain(|h, _| keep(h));
    }
    pub fn contains(&self, h: &str) -> bool {
        self.by_hash.contains_key(h)
    }
    pub fn len(&self) -> usize {
        self.by_hash.len()
    }
    pub fn is_empty(&self) -> bool {
        self.by_hash.is_empty()
    }
}
