//! A `ProtoBuf.Entity` record as typed leaves, walked off the wire with the build's
//! `data/schema/<build>/schema.json`: C# field names, f32/f64 kept as bits, id wrappers
//! (`NetworkableId`, `ItemId`, `ItemContainerId`) tagged so they can be translated through an idmap.
//! Shared by `replay statediff` (re-exported there) and the per-function save compare (`save`).

use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use serde::{Deserialize, Serialize};

pub const ENTITY: &str = "ProtoBuf.Entity";
pub const DEFAULT_SCHEMA: &str = "data/schema/26139947/schema.json";
const ITEM: &str = "ProtoBuf.Item";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
pub enum IdKind {
    Net,
    Item,
    Container,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Val {
    U(u64),
    I(i64),
    Bool(bool),
    F32(u32),
    F64(u64),
    Str(String),
    Bytes(Vec<u8>),
    Id(IdKind, u64),
    /// A sub-message present with every field at its default.
    Empty,
}

impl Val {
    pub fn show(&self) -> String {
        match self {
            Self::U(v) => v.to_string(),
            Self::I(v) => v.to_string(),
            Self::Bool(v) => v.to_string(),
            Self::F32(b) => format!("{:?} (0x{b:08x})", f32::from_bits(*b)),
            Self::F64(b) => format!("{:?} (0x{b:016x})", f64::from_bits(*b)),
            Self::Str(s) => format!("{s:?}"),
            Self::Bytes(b) => format!("{} bytes {}", b.len(), blake3::hash(b).to_hex().get(..12).unwrap_or_default()),
            Self::Id(k, v) => format!("{k:?}({v})"),
            Self::Empty => "{}".into(),
        }
    }
}

/// Path → value. Repeated messages are indexed `[n]`; items by slot, `[@slot]`.
pub type Leaves = BTreeMap<String, Val>;

#[derive(Deserialize)]
struct File {
    messages: Vec<MsgDef>,
}

#[derive(Deserialize)]
struct MsgDef {
    name: String,
    fields: Vec<FieldDef>,
}

#[derive(Deserialize)]
struct FieldDef {
    no: u32,
    name: String,
    #[serde(rename = "type")]
    ty: String,
    #[serde(rename = "ref")]
    msg: Option<String>,
    repeated: bool,
    wrapper: Option<String>,
}

pub struct Schema {
    msgs: HashMap<String, HashMap<u32, FieldDef>>,
}

enum Raw<'a> {
    Var(u64),
    F64(u64),
    Len(&'a [u8]),
    F32(u32),
}

struct Wire<'a> {
    b: &'a [u8],
    i: usize,
}

impl<'a> Wire<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        let s = self.b.get(self.i..self.i + n).ok_or("truncated")?;
        self.i += n;
        Ok(s)
    }

    fn varint(&mut self) -> Result<u64, String> {
        let mut v = 0u64;
        for shift in (0..70).step_by(7) {
            let b = self.take(1)?[0];
            v |= u64::from(b & 0x7f).checked_shl(shift).unwrap_or(0);
            if b & 0x80 == 0 {
                return Ok(v);
            }
        }
        Err("varint too long".into())
    }

    fn value(&mut self, wt: u64) -> Result<Raw<'a>, String> {
        Ok(match wt {
            0 => Raw::Var(self.varint()?),
            1 => Raw::F64(u64::from_le_bytes(self.take(8)?.try_into().map_err(|_| "f64")?)),
            2 => {
                let n = usize::try_from(self.varint()?).map_err(|e| e.to_string())?;
                Raw::Len(self.take(n)?)
            }
            5 => Raw::F32(u32::from_le_bytes(self.take(4)?.try_into().map_err(|_| "f32")?)),
            w => return Err(format!("wire type {w}")),
        })
    }
}

impl Schema {
    pub fn load(path: &Path) -> Result<Self, String> {
        let s = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let f: File = serde_json::from_str(&s).map_err(|e| format!("{}: {e}", path.display()))?;
        let msgs = f.messages.into_iter().map(|m| (m.name, m.fields.into_iter().map(|f| (f.no, f)).collect())).collect();
        Ok(Self { msgs })
    }

    /// An encoded `msg` as leaves.
    pub fn leaves(&self, msg: &str, bytes: &[u8]) -> Result<Leaves, String> {
        let mut out = Leaves::new();
        self.walk(msg, bytes, "", &mut out)?;
        Ok(out)
    }

    fn walk(&self, msg: &str, bytes: &[u8], prefix: &str, out: &mut Leaves) -> Result<(), String> {
        let fields = self.msgs.get(msg).ok_or_else(|| format!("schema has no {msg}"))?;
        let (before, mut index) = (out.len(), HashMap::<u32, usize>::new());
        let mut w = Wire { b: bytes, i: 0 };
        while w.i < bytes.len() {
            let key = w.varint()?;
            let (no, wt) = ((key >> 3) as u32, key & 7);
            let raw = w.value(wt).map_err(|e| format!("{msg} field {no}: {e}"))?;
            let Some(f) = fields.get(&no) else {
                out.insert(join(prefix, &format!("#{no}")), raw_val(&raw));
                continue;
            };
            let name = join(prefix, &f.name);
            let mut next = || {
                let n = index.entry(no).or_insert(0);
                *n += 1;
                *n - 1
            };
            match (&f.msg, raw) {
                (Some(m), Raw::Len(b)) => {
                    let path = match (f.repeated, m == ITEM) {
                        (false, _) => name,
                        (true, true) => format!("{name}[@{}]", self.int(m, b, "slot")),
                        (true, false) => format!("{name}[{}]", next()),
                    };
                    self.walk(m, b, &path, out)?;
                }
                (None, Raw::Len(b)) if f.repeated && !matches!(f.ty.as_str(), "string" | "bytes" | "pooledBytes") => {
                    let mut p = Wire { b, i: 0 };
                    while p.i < b.len() {
                        let v = if f.ty == "float" { Raw::F32(p.value(5).map(f32_bits)?) } else { Raw::Var(p.varint()?) };
                        out.insert(format!("{name}[{}]", next()), scalar(f, &v));
                    }
                }
                (_, raw) => {
                    let path = if f.repeated { format!("{name}[{}]", next()) } else { name };
                    out.insert(path, scalar(f, &raw));
                }
            }
        }
        if out.len() == before && !prefix.is_empty() {
            out.insert(prefix.to_owned(), Val::Empty);
        }
        Ok(())
    }

    /// An integer field of an encoded `msg` (0 when absent: proto default).
    fn int(&self, msg: &str, bytes: &[u8], field: &str) -> i64 {
        let Some(no) = self.msgs.get(msg).and_then(|m| m.values().find(|f| f.name == field)).map(|f| f.no) else {
            return 0;
        };
        let mut w = Wire { b: bytes, i: 0 };
        let mut v = 0;
        while w.i < bytes.len() {
            let Ok(key) = w.varint() else { break };
            match w.value(key & 7) {
                Ok(Raw::Var(x)) if (key >> 3) as u32 == no => v = x as i64,
                Ok(_) => {}
                Err(_) => break,
            }
        }
        v
    }
}

fn f32_bits(r: Raw) -> u32 {
    if let Raw::F32(b) = r { b } else { 0 }
}

fn join(prefix: &str, name: &str) -> String {
    if prefix.is_empty() { name.to_owned() } else { format!("{prefix}.{name}") }
}

fn raw_val(r: &Raw) -> Val {
    match r {
        Raw::Var(v) => Val::U(*v),
        Raw::F64(b) => Val::F64(*b),
        Raw::Len(b) => Val::Bytes(b.to_vec()),
        Raw::F32(b) => Val::F32(*b),
    }
}

fn scalar(f: &FieldDef, r: &Raw) -> Val {
    let id = match f.wrapper.as_deref() {
        Some("NetworkableId") => Some(IdKind::Net),
        Some("ItemId") => Some(IdKind::Item),
        Some("ItemContainerId") => Some(IdKind::Container),
        _ => None,
    };
    if let (Raw::Var(v), Some(k)) = (r, id) {
        return Val::Id(k, *v);
    }
    match (r, f.ty.as_str()) {
        (Raw::Var(v), "int32" | "enum") => Val::I(i64::from(*v as i32)),
        (Raw::Var(v), "int64") => Val::I(*v as i64),
        (Raw::Var(v), "sint32" | "sint64") => Val::I((*v >> 1) as i64 ^ -((*v & 1) as i64)),
        (Raw::Var(v), "bool") => Val::Bool(*v != 0),
        (Raw::Len(b), "string") => Val::Str(String::from_utf8_lossy(b).into_owned()),
        (r, _) => raw_val(r),
    }
}

/// Distance in representable values; ±0 are 0 apart.
pub fn ulps(a: &Val, b: &Val) -> Option<u64> {
    let ord32 = |x: u32| if x >> 31 == 1 { -i64::from(x & 0x7fff_ffff) } else { i64::from(x) };
    let ord64 = |x: u64| if x >> 63 == 1 { -i128::from(x & !(1 << 63)) } else { i128::from(x) };
    match (a, b) {
        (Val::F32(x), Val::F32(y)) => Some(ord32(*x).abs_diff(ord32(*y))),
        (Val::F64(x), Val::F64(y)) => Some(u64::try_from(ord64(*x).abs_diff(ord64(*y))).unwrap_or(u64::MAX)),
        _ => None,
    }
}

/// `a.b[3].c[@2].d` → `a.b[].c[].d`: the path differences group under.
pub fn group_path(p: &str) -> String {
    let mut out = String::with_capacity(p.len());
    let mut skip = false;
    for c in p.chars() {
        match c {
            '[' => {
                skip = true;
                out.push_str("[]");
            }
            ']' => skip = false,
            _ if !skip => out.push(c),
            _ => {}
        }
    }
    out
}
