//! Script field layouts from two sources: `rsre layouts`' export of the server's managed DLLs
//! (`out/layouts/<build>/layouts.json`, format in tools/rsre/README.md § layouts) and the bundles'
//! own type trees. The tree is what the bytes follow; the export adds what a tree drops (enum
//! types and values, the declaring base class, C# element types). `check` compares the two.

mod check;
mod tree;

pub use check::mismatch;
pub use tree::{TreeField, own_fields, script_trees};

use crate::reader::bad;
use serde_json::Value as Json;
use std::collections::HashMap;
use std::io;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Prim,
    Enum,
    /// A Unity type the native serializer writes itself (Vector3, Color, AnimationCurve…).
    Builtin,
    Pptr,
    /// An inline `[Serializable]` class or struct; its fields are `Layouts::nested(ty)`.
    Struct,
    /// `[SerializeReference]`: a rid into the object's reference registry.
    Ref,
}

#[derive(Debug, Clone)]
pub struct Field {
    pub name: String,
    pub kind: Kind,
    /// C# full name of the field's (element) type.
    pub ty: String,
    /// Type-tree type name of the (element) type.
    pub tree: String,
    /// An array or `List<T>` of `ty`.
    pub seq: bool,
    /// The base class declaring it; `None` = the script itself.
    pub decl: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Script {
    pub assembly: String,
    /// Base classes, nearest first, up to (not including) MonoBehaviour / ScriptableObject.
    pub bases: Vec<String>,
    /// Serialization order: base-most class first.
    pub fields: Vec<Field>,
}

#[derive(Debug, Clone)]
pub struct EnumDef {
    /// CLR name of the underlying type (`System.Int32`).
    pub underlying: String,
    pub flags: bool,
    pub values: Vec<(String, i64)>,
}

pub struct Layouts {
    pub build: String,
    scripts: HashMap<String, Script>,
    types: HashMap<String, Vec<Field>>,
    enums: HashMap<String, EnumDef>,
}

impl Layouts {
    pub fn load(path: &Path) -> io::Result<Self> {
        Self::parse(&std::fs::read_to_string(path)?)
    }

    pub fn parse(text: &str) -> io::Result<Self> {
        let v: Json = serde_json::from_str(text).map_err(|e| bad(format!("layouts: {e}")))?;
        let map = |key: &str| v.get(key).and_then(Json::as_object).into_iter().flatten();
        Ok(Self {
            build: text_of(&v, "build"),
            scripts: map("scripts")
                .map(|(k, s)| {
                    let script = Script {
                        assembly: text_of(s, "assembly"),
                        bases: array(s, "bases")
                            .filter_map(|b| b.as_str().map(str::to_string))
                            .collect(),
                        fields: array(s, "fields").filter_map(field).collect(),
                    };
                    (k.clone(), script)
                })
                .collect(),
            types: map("types")
                .map(|(k, t)| {
                    let fields = t.as_array().into_iter().flatten();
                    (k.clone(), fields.filter_map(field).collect())
                })
                .collect(),
            enums: map("enums").map(|(k, e)| (k.clone(), enum_def(e))).collect(),
        })
    }

    /// By `Namespace.Class`, as `behaviour::script_name` spells it.
    pub fn script(&self, class: &str) -> Option<&Script> {
        self.scripts.get(class)
    }

    pub fn scripts(&self) -> impl Iterator<Item = (&str, &Script)> {
        self.scripts.iter().map(|(k, s)| (k.as_str(), s))
    }

    /// Fields of an inline type, by a `Kind::Struct` field's `ty`.
    pub fn nested(&self, ty: &str) -> Option<&[Field]> {
        self.types.get(ty).map(Vec::as_slice)
    }

    /// By a `Kind::Enum` field's `ty`.
    pub fn enum_def(&self, ty: &str) -> Option<&EnumDef> {
        self.enums.get(ty)
    }
}

fn text_of(v: &Json, key: &str) -> String {
    v.get(key).and_then(Json::as_str).unwrap_or("").to_string()
}

fn array<'v>(v: &'v Json, key: &str) -> impl Iterator<Item = &'v Json> {
    v.get(key).and_then(Json::as_array).into_iter().flatten()
}

fn field(v: &Json) -> Option<Field> {
    let kind = match v.get("kind")?.as_str()? {
        "prim" => Kind::Prim,
        "enum" => Kind::Enum,
        "builtin" => Kind::Builtin,
        "pptr" => Kind::Pptr,
        "struct" => Kind::Struct,
        "ref" => Kind::Ref,
        _ => return None,
    };
    Some(Field {
        name: v.get("name")?.as_str()?.to_string(),
        kind,
        ty: text_of(v, "type"),
        tree: text_of(v, "tree"),
        seq: v.get("seq").is_some(),
        decl: v.get("decl").and_then(Json::as_str).map(str::to_string),
    })
}

fn enum_def(v: &Json) -> EnumDef {
    let values = v.get("values").and_then(Json::as_object);
    EnumDef {
        underlying: text_of(v, "underlying"),
        flags: v.get("flags").and_then(Json::as_bool).unwrap_or(false),
        values: values
            .into_iter()
            .flatten()
            .filter_map(|(k, n)| Some((k.clone(), n.as_i64()?)))
            .collect(),
    }
}

#[cfg(test)]
mod tests;
