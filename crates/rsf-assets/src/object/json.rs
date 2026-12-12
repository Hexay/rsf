//! A [`Value`] as JSON, walked beside its type tree (the tree knows float from double and a map's
//! value type). Floats are bit-exact strings: `0x` + 8 hex digits of the f32, `0xd` + 16 of a
//! double. PPtrs go through the caller's resolver.

use super::{AssetRef, Value, children_table};
use crate::typetree::Node;
use serde_json::Value as Json;

pub fn float_hex(f: f32) -> String {
    format!("0x{:08x}", f.to_bits())
}

pub fn double_hex(f: f64) -> String {
    format!("0xd{:016x}", f.to_bits())
}

/// `v` must have been read with `nodes`; pruned fields are left out.
pub fn to_json(nodes: &[Node], v: &Value<'_>, pptr: &mut dyn FnMut(AssetRef) -> Json) -> Json {
    let w = Walk {
        nodes,
        kids: children_table(nodes),
    };
    w.node(0, v, pptr)
}

struct Walk<'n> {
    nodes: &'n [Node],
    kids: Vec<Vec<usize>>,
}

impl Walk<'_> {
    /// The element template under an array-like node's `Array` child.
    fn element(&self, at: usize) -> Option<usize> {
        let array = *self.kids.get(at)?.first()?;
        self.kids[array].get(1).copied()
    }

    fn node(&self, at: usize, v: &Value<'_>, pptr: &mut dyn FnMut(AssetRef) -> Json) -> Json {
        let ty = self.nodes.get(at).map_or("", |n| n.type_name.as_str());
        match v {
            Value::Int(i) if matches!(ty, "UInt64" | "unsigned long long") => (*i as u64).into(),
            Value::Int(i) => (*i).into(),
            Value::Bool(b) => (*b).into(),
            Value::Str(s) => s.as_str().into(),
            Value::Float(f) if ty == "double" => double_hex(*f).into(),
            Value::Float(f) => float_hex(*f as f32).into(),
            Value::Bytes(b) => b.iter().map(|&x| Json::from(x)).collect(),
            Value::Pptr(file_id, path_id) => pptr(AssetRef {
                file_id: *file_id,
                path_id: *path_id,
            }),
            Value::Array(a) => match self.element(at) {
                Some(e) => a.iter().map(|x| self.node(e, x, pptr)).collect(),
                None => Json::Null,
            },
            Value::Map(m) if ty == "map" => {
                let second = self.element(at).and_then(|pair| self.kids[pair].get(1));
                let Some(&second) = second else {
                    return Json::Null;
                };
                m.iter()
                    .map(|(k, x)| (k.clone(), self.node(second, x, pptr)))
                    .collect::<serde_json::Map<_, _>>()
                    .into()
            }
            Value::Map(m) => self.kids[at]
                .iter()
                .filter_map(|&k| {
                    let name = &self.nodes[k].name;
                    Some((name.clone(), self.node(k, m.get(name)?, pptr)))
                })
                .collect::<serde_json::Map<_, _>>()
                .into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{double_hex, float_hex, to_json};
    use crate::object::Value;
    use crate::typetree::Node;
    use serde_json::{Value as Json, json};
    use std::collections::BTreeMap;

    fn node(level: u8, type_name: &str, name: &str) -> Node {
        Node {
            type_name: type_name.to_string(),
            name: name.to_string(),
            level,
            byte_size: 0,
            meta_flag: 0,
        }
    }

    #[test]
    fn floats_are_bit_strings_and_pptrs_go_through_the_resolver() {
        let nodes = vec![
            node(0, "MonoBehaviour", "Base"),
            node(1, "float", "scale"),
            node(1, "double", "wide"),
            node(1, "vector", "sizes"),
            node(2, "Array", "Array"),
            node(3, "int", "size"),
            node(3, "float", "data"),
            node(1, "PPtr<Material>", "material"),
            node(2, "int", "m_FileID"),
            node(2, "SInt64", "m_PathID"),
            node(1, "int", "pruned"),
        ];
        let v = Value::Map(BTreeMap::from([
            ("scale".to_string(), Value::Float(1.0)),
            ("wide".to_string(), Value::Float(1.0)),
            ("sizes".to_string(), Value::Array(vec![Value::Float(-0.5)])),
            ("material".to_string(), Value::Pptr(0, 7)),
        ]));
        let out = to_json(&nodes, &v, &mut |r| Json::from(r.path_id));
        assert_eq!(
            out,
            json!({
                "scale": float_hex(1.0),
                "wide": double_hex(1.0),
                "sizes": [float_hex(-0.5)],
                "material": 7,
            })
        );
        assert_eq!(float_hex(1.0), "0x3f800000");
        assert_eq!(double_hex(1.0), "0xd3ff0000000000000");
    }
}
