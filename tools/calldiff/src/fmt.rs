//! Calls and divergences as text.

use serde_json::Value;

use super::align::{Kind, Paired};
use super::load::Call;

/// A probe value for reading: f32/f64 hex bits as numbers.
pub fn val(v: &Value) -> String {
    match v {
        Value::String(s) if s.starts_with("0x") && s.len() == 10 => u32::from_str_radix(&s[2..], 16).map_or(s.clone(), |b| format!("{}", f32::from_bits(b))),
        Value::String(s) if s.starts_with("0x") && s.len() == 18 => u64::from_str_radix(&s[2..], 16).map_or(s.clone(), |b| format!("{}", f64::from_bits(b))),
        Value::Array(a) => format!("[{}]", a.iter().map(val).collect::<Vec<_>>().join(",")),
        v => v.to_string(),
    }
}

pub fn call(c: &Call) -> String {
    let mut s = c.f.clone();
    if let Some(e) = c.ent {
        s += &format!(" ent={e}");
    }
    if let Some(u) = c.user {
        s += &format!(" user={u}");
    }
    for (k, v) in &c.v {
        s += &format!(" {k}={}", val(v));
    }
    s
}

pub fn one_line(p: &Paired, k: &Kind) -> String {
    match k {
        Kind::Missing { v } => format!("missing on ours: {}", call(&p.v.calls[*v])),
        Kind::Extra { o } => format!("extra on ours: {}", call(&p.o.calls[*o])),
        Kind::Unequal { v, fields, .. } => format!("{} differs in {}", p.v.calls[*v].f, fields.join(",")),
    }
}
