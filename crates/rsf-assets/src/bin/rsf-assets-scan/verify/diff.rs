//! Field-by-field comparison of two `Value` trees; floats compare bitwise, byte runs must be
//! the same slice of the same file.

use rsf_assets::Value;

/// Stops collecting after this many differences per object.
const MAX_DIFFS: usize = 4;

fn kind(v: &Value<'_>) -> &'static str {
    match v {
        Value::Int(_) => "int",
        Value::Float(_) => "float",
        Value::Bool(_) => "bool",
        Value::Str(_) => "string",
        Value::Bytes(_) => "bytes",
        Value::Array(_) => "array",
        Value::Map(_) => "map",
        Value::Pptr(..) => "pptr",
    }
}

/// Appends a line per difference between `typed` (the mirror) and `generic` under `path`.
pub fn diff(path: &str, typed: &Value<'_>, generic: &Value<'_>, out: &mut Vec<String>) {
    if out.len() >= MAX_DIFFS {
        return;
    }
    let same = match (typed, generic) {
        (Value::Int(a), Value::Int(b)) => a == b,
        (Value::Float(a), Value::Float(b)) => a.to_bits() == b.to_bits(),
        (Value::Bool(a), Value::Bool(b)) => a == b,
        (Value::Str(a), Value::Str(b)) => a == b,
        (Value::Pptr(f, p), Value::Pptr(g, q)) => f == g && p == q,
        (Value::Bytes(a), Value::Bytes(b)) => a.as_ptr() == b.as_ptr() && a.len() == b.len(),
        (Value::Array(a), Value::Array(b)) => {
            if a.len() != b.len() {
                out.push(format!("{path}: {} vs {} elements", a.len(), b.len()));
                return;
            }
            for (i, (x, y)) in a.iter().zip(b).enumerate() {
                diff(&format!("{path}[{i}]"), x, y, out);
            }
            true
        }
        (Value::Map(a), Value::Map(b)) => {
            for k in a.keys().filter(|k| !b.contains_key(*k)) {
                out.push(format!("{path}.{k}: only in typed"));
            }
            for k in b.keys().filter(|k| !a.contains_key(*k)) {
                out.push(format!("{path}.{k}: not decoded by typed"));
            }
            for (k, x) in a {
                if let Some(y) = b.get(k) {
                    diff(&format!("{path}.{k}"), x, y, out);
                }
            }
            true
        }
        _ => {
            out.push(format!("{path}: {} vs {}", kind(typed), kind(generic)));
            return;
        }
    };
    if !same {
        out.push(format!("{path}: {} vs {}", short(typed), short(generic)));
    }
}

fn short(v: &Value<'_>) -> String {
    match v {
        Value::Bytes(b) => format!("{} bytes at {:p}", b.len(), b.as_ptr()),
        Value::Float(f) => format!("{f} ({:#018x})", f.to_bits()),
        other => format!("{other:?}"),
    }
}
