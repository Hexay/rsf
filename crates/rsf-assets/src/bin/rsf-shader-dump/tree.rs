//! `--structure`: a Shader object's value tree, arrays shown by their first element and length.

use rsf_assets::object::Value;
use std::fmt::Write as _;

pub fn outline(v: &Value<'_>, depth: usize, max_depth: usize, out: &mut String) {
    let pad = "  ".repeat(depth);
    match v {
        Value::Map(m) if depth < max_depth => {
            for (k, child) in m {
                let _ = writeln!(out, "{pad}{k}: {}", leaf(child));
                outline(child, depth + 1, max_depth, out);
            }
        }
        Value::Array(a) if depth < max_depth => {
            if let Some(first) = a.first() {
                let _ = writeln!(out, "{pad}[0 of {}]: {}", a.len(), leaf(first));
                outline(first, depth + 1, max_depth, out);
            }
        }
        _ => {}
    }
}

fn leaf(v: &Value<'_>) -> String {
    match v {
        Value::Int(i) => i.to_string(),
        Value::Float(f) => f.to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Str(s) => format!("{:?}", s.chars().take(60).collect::<String>()),
        Value::Bytes(b) => format!("<{} bytes>", b.len()),
        Value::Array(a) => format!("array({})", a.len()),
        Value::Map(m) => format!("{{{} fields}}", m.len()),
        Value::Pptr(f, p) => format!("pptr({f},{p})"),
    }
}
