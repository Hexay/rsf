//! An RPC's argument layout as the census names it (the `NetWrite` calls of the `ClientRPC`
//! overload, in order), and the strict generic read of one. Wire forms: docs/client/MESSAGES.md
//! § Layouts.

use rsf_net::{NetError, NetReader, NetResult};

use super::protos;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    U8,
    I8,
    Bool,
    I16,
    U16,
    I32,
    U32,
    I64,
    U64,
    F32,
    Str,
    /// `n` floats: Vector3 3, Vector4 and Color 4, Ray 6.
    Floats(usize),
    Color32,
    /// EntityID, ItemID, ItemContainerID.
    Id,
    /// A player's userid; `u64::MAX` for none.
    Player,
    /// No length of its own: see [`read`].
    Bytes,
    Proto(String),
    /// `i32` count, then that many values.
    List(Box<Kind>),
    /// A write this table has no reading for; takes the rest.
    Opaque(String),
}

impl Kind {
    pub fn parse(write: &str) -> Self {
        if let Some(inner) = write.strip_prefix("List:") {
            return Self::List(Box::new(Self::parse(inner)));
        }
        if let Some(name) = write.strip_prefix("Proto:") {
            return Self::Proto(name.to_owned());
        }
        match write {
            "UInt8" => Self::U8,
            "Int8" => Self::I8,
            "Bool" => Self::Bool,
            "Int16" => Self::I16,
            "UInt16" => Self::U16,
            "Int32" => Self::I32,
            "UInt32" => Self::U32,
            "Int64" => Self::I64,
            "UInt64" => Self::U64,
            "Float" => Self::F32,
            "String" => Self::Str,
            "Vector3" => Self::Floats(3),
            "Vector4" | "Color" | "Quaternion" => Self::Floats(4),
            "Ray" => Self::Floats(6),
            "Color32" => Self::Color32,
            "EntityID" | "ItemID" | "ItemContainerID" => Self::Id,
            "Player" => Self::Player,
            "Bytes" => Self::Bytes,
            other => Self::Opaque(other.to_owned()),
        }
    }

    /// The census spelling, for the generated table.
    pub fn label(&self) -> String {
        match self {
            Self::U8 => "u8".into(),
            Self::I8 => "i8".into(),
            Self::Bool => "bool".into(),
            Self::I16 => "i16".into(),
            Self::U16 => "u16".into(),
            Self::I32 => "i32".into(),
            Self::U32 => "u32".into(),
            Self::I64 => "i64".into(),
            Self::U64 => "u64".into(),
            Self::F32 => "f32".into(),
            Self::Str => "string".into(),
            Self::Floats(3) => "vec3".into(),
            Self::Floats(n) => format!("f32x{n}"),
            Self::Color32 => "color32".into(),
            Self::Id => "id".into(),
            Self::Player => "userid".into(),
            Self::Bytes => "bytes".into(),
            Self::Proto(name) => name.clone(),
            Self::List(inner) => format!("[{}]", inner.label()),
            Self::Opaque(write) => format!("?{write}"),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Int(i64),
    UInt(u64),
    Float(f32),
    Bool(bool),
    Str(String),
    Floats(Vec<f32>),
    Bytes(Vec<u8>),
    /// `checked`: the body decoded as the named message (`false`: no codec registered for it).
    Proto { name: String, bytes: Vec<u8>, checked: bool },
    List(Vec<Value>),
}

impl Value {
    fn as_len(&self) -> Option<usize> {
        match self {
            Self::Int(n) => usize::try_from(*n).ok(),
            Self::UInt(n) => usize::try_from(*n).ok(),
            _ => None,
        }
    }
}

/// Reads `args` by `layout`, to the last byte. `Bytes` is written bare: the last argument takes
/// the rest, any other takes as many as the integer before it says (the server passes
/// `(uint)array.Length, array`).
pub fn read(layout: &[Kind], args: &[u8]) -> NetResult<Vec<Value>> {
    let mut r = NetReader::new(args);
    let mut out: Vec<Value> = Vec::with_capacity(layout.len());
    for (i, kind) in layout.iter().enumerate() {
        let last = i + 1 == layout.len();
        let value = match kind {
            Kind::Bytes if !last => {
                let n = out.last().and_then(Value::as_len).ok_or(NetError::Rejected("bytes without a length before them"))?;
                Value::Bytes(r.take(n)?.to_vec())
            }
            Kind::Bytes | Kind::Opaque(_) => Value::Bytes(r.take(r.remaining())?.to_vec()),
            Kind::Proto(name) => {
                let bytes = r.take(r.remaining())?;
                let checked = protos::check(name, bytes).transpose()?.is_some();
                Value::Proto { name: name.clone(), bytes: bytes.to_vec(), checked }
            }
            other => read_one(other, &mut r)?,
        };
        out.push(value);
    }
    r.finish()?;
    Ok(out)
}

fn read_one(kind: &Kind, r: &mut NetReader<'_>) -> NetResult<Value> {
    Ok(match kind {
        Kind::U8 => Value::UInt(r.u8()?.into()),
        Kind::I8 => Value::Int(r.i8()?.into()),
        Kind::Bool => Value::Bool(r.bool()?),
        Kind::I16 => Value::Int(r.i16()?.into()),
        Kind::U16 => Value::UInt(r.u16()?.into()),
        Kind::I32 => Value::Int(r.i32()?.into()),
        Kind::U32 => Value::UInt(r.u32()?.into()),
        Kind::I64 => Value::Int(r.i64()?),
        Kind::U64 | Kind::Id | Kind::Player => Value::UInt(r.u64()?),
        Kind::F32 => Value::Float(r.f32()?),
        Kind::Str => Value::Str(r.string()?),
        Kind::Floats(n) => Value::Floats((0..*n).map(|_| r.f32()).collect::<NetResult<_>>()?),
        Kind::Color32 => Value::Bytes(r.take(4)?.to_vec()),
        Kind::List(inner) => {
            let count = usize::try_from(r.i32()?).map_err(|_| NetError::Rejected("negative list count"))?;
            if count > r.remaining() {
                return Err(NetError::Rejected("list count past the end"));
            }
            Value::List((0..count).map(|_| read_one(inner, r)).collect::<NetResult<_>>()?)
        }
        Kind::Bytes | Kind::Proto(_) | Kind::Opaque(_) => return Err(NetError::Rejected("unsized value inside a list")),
    })
}
