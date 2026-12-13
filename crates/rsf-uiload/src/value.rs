//! Type-tree values to the scenario's JSON: floats by bits, object references by index.

use std::collections::HashMap;

use rsf_assets::Value;
use serde_json::{Map, Value as Json, json};

/// What a path id of the prefab's own file names.
#[derive(Clone, Copy, Debug)]
pub enum Target {
    /// A Transform / RectTransform, by node.
    Node(usize),
    GameObject,
    /// A component: node, index in the node's full component list.
    Comp(usize, usize),
}

/// An integral value as a number, else `"0x<bits>"` (UI-PORT.md § Vectors).
pub fn float_json(f: f32) -> Json {
    let integral = f.is_finite() && f == f.trunc() && f.abs() < 16_777_216.0 && !(f == 0.0 && f.is_sign_negative());
    if integral { json!(f as i64) } else { json!(format!("0x{:08x}", f.to_bits())) }
}

pub fn float_of(v: &Json) -> Option<f32> {
    match v {
        Json::String(s) => u32::from_str_radix(s.get(2..)?, 16).ok().map(f32::from_bits),
        _ => v.as_f64().map(|f| f as f32),
    }
}

pub struct Convert<'a> {
    pub index: &'a HashMap<i64, Target>,
    /// A reference this file's index does not hold (file id, path id) → its JSON and what to count it as.
    pub outside: &'a mut dyn FnMut(i32, i64) -> (Json, String),
    pub refs: &'a mut std::collections::BTreeMap<String, usize>,
}

const RECT_OFFSET: [(&str, &str); 4] = [("m_Left", "left"), ("m_Right", "right"), ("m_Top", "top"), ("m_Bottom", "bottom")];

impl Convert<'_> {
    fn count(&mut self, what: &str) {
        *self.refs.entry(what.to_string()).or_default() += 1;
    }

    /// A component reference comes out as `{"$c": [node, index]}` until `refs::settle` gives it its slot.
    pub fn value(&mut self, v: &Value<'_>) -> Json {
        match v {
            Value::Int(i) => json!(i),
            Value::Bool(b) => json!(b),
            Value::Float(f) => float_json(*f as f32),
            Value::Str(s) => json!(s),
            Value::Bytes(_) => Json::Null,
            Value::Array(a) => a.iter().map(|v| self.value(v)).collect(),
            Value::Map(m) if m.len() == 4 && RECT_OFFSET.iter().all(|(k, _)| m.contains_key(*k)) => {
                RECT_OFFSET.iter().map(|(k, to)| (to.to_string(), m.get(*k).and_then(Value::as_i64).map_or(Json::Null, |i| json!(i)))).collect::<Map<_, _>>().into()
            }
            Value::Map(m) => m.iter().map(|(k, v)| (k.clone(), self.value(v))).collect::<Map<_, _>>().into(),
            Value::Pptr(_, 0) => {
                self.count("null");
                json!(-1)
            }
            Value::Pptr(0, id) if self.index.contains_key(id) => match self.index[id] {
                Target::Node(n) => {
                    self.count("node");
                    json!(n)
                }
                Target::Comp(n, i) => {
                    self.count("component");
                    json!({ "$c": [n, i] })
                }
                Target::GameObject => {
                    self.count("GameObject of the prefab");
                    json!(-1)
                }
            },
            Value::Pptr(file, id) => {
                let (json, what) = (self.outside)(*file, *id);
                self.count(&what);
                json
            }
        }
    }
}

fn shape(v: &Value<'_>) -> String {
    match v {
        Value::Int(_) => "int".to_string(),
        Value::Float(_) => "float".to_string(),
        Value::Bool(_) => "bool".to_string(),
        Value::Str(_) => "string".to_string(),
        Value::Bytes(_) => "bytes".to_string(),
        Value::Pptr(..) => "ref".to_string(),
        Value::Array(a) => format!("{}[]", a.first().map_or_else(|| "?".to_string(), shape)),
        Value::Map(m) => format!("{{{}}}", m.keys().map(String::as_str).collect::<Vec<_>>().join(" ")),
    }
}

/// A component's serialized fields as `name:shape`, `skip` left out.
pub fn shapes(v: &Value<'_>, skip: &[&str]) -> Vec<String> {
    let Value::Map(m) = v else { return Vec::new() };
    m.iter().filter(|(k, _)| !skip.contains(&k.as_str())).map(|(k, v)| format!("{k}:{}", shape(v))).collect()
}
