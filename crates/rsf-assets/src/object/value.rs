use std::collections::BTreeMap;

/// A typetree-read object. Byte arrays borrow from the serialized file (usually the mmap).
#[derive(Debug, Clone)]
pub enum Value<'a> {
    Int(i64),
    Float(f64),
    Bool(bool),
    Str(String),
    Bytes(&'a [u8]),
    Array(Vec<Value<'a>>),
    Map(BTreeMap<String, Value<'a>>),
    /// fileID and pathID.
    Pptr(i32, i64),
}

impl<'a> Value<'a> {
    pub fn get(&self, name: &str) -> Option<&Value<'a>> {
        match self {
            Value::Map(m) => m.get(name),
            _ => None,
        }
    }
    /// Follows a dotted path through maps.
    pub fn path(&self, path: &str) -> Option<&Value<'a>> {
        path.split('.').try_fold(self, |v, key| v.get(key))
    }
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::Str(s) => Some(s),
            _ => None,
        }
    }
    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Value::Int(i) => Some(*i),
            Value::Bool(b) => Some(*b as i64),
            _ => None,
        }
    }
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Value::Float(f) => Some(*f),
            Value::Int(i) => Some(*i as f64),
            _ => None,
        }
    }
    pub fn as_array(&self) -> Option<&[Value<'a>]> {
        match self {
            Value::Array(a) => Some(a),
            _ => None,
        }
    }
    pub fn as_bytes(&self) -> Option<&'a [u8]> {
        match self {
            Value::Bytes(b) => Some(b),
            _ => None,
        }
    }
    pub fn as_pptr(&self) -> Option<i64> {
        match self {
            Value::Pptr(_, id) => Some(*id),
            _ => None,
        }
    }
    /// A non-null asset reference; null PPtrs (pathID 0) are common, e.g. unused material slots.
    pub fn as_asset_ref(&self) -> Option<AssetRef> {
        match self {
            Value::Pptr(_, 0) => None,
            Value::Pptr(file_id, path_id) => Some(AssetRef {
                file_id: *file_id,
                path_id: *path_id,
            }),
            _ => None,
        }
    }
}

/// `file_id` indexes `SerializedFile::externals` 1-based; 0 means the same file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AssetRef {
    pub file_id: i32,
    pub path_id: i64,
}

impl AssetRef {
    pub fn is_null(&self) -> bool {
        self.path_id == 0
    }
}
