//! `prefabattributes.json` (truth `prefabattributes`, tools/truth PrefabCompDump):
//! `PrefabAttribute.server`'s library after every entity prefab loaded — per prefabID the
//! AttributeCollection's lists keyed by indexed type (`GetIndexedType`), each in Add order, with
//! the PreProcess pose and the attribute's serialized fields.

use std::collections::{BTreeMap, HashMap};

use rsf_physics::{Quat, Vec3, quat, v3};
use serde_json::Value;

use crate::Error;

pub const FILE: &str = "prefabattributes.json";

/// One `PrefabAttribute` as PreProcess left it.
#[derive(Debug, Clone, PartialEq)]
pub struct Attr {
    /// Runtime type (a subclass of the indexed type it is listed under).
    pub type_name: String,
    pub hierachy_name: String,
    pub local_name: String,
    pub world_position: Vec3,
    pub world_rotation: Quat,
    pub world_forward: Vec3,
    pub local_position: Vec3,
    pub local_rotation: Quat,
    pub local_scale: Vec3,
    /// Serialized fields (Ser rules, docs/truth/TRUTH-EXTRACTOR.md § Serializer), `$`-keys included.
    pub fields: Value,
}

#[derive(bevy_ecs::prelude::Resource, Debug, Clone, Default)]
pub struct PrefabAttributes(HashMap<u32, BTreeMap<String, Vec<Attr>>>);

impl PrefabAttributes {
    /// `Library.Find(prefabID).Find<T>()` with `T` = `indexed_type`: empty when the prefab has none.
    pub fn find(&self, prefab_id: u32, indexed_type: &str) -> &[Attr] {
        self.0.get(&prefab_id).and_then(|m| m.get(indexed_type)).map_or(&[], Vec::as_slice)
    }

    /// `Library.Find<T>(prefabID)`: the first, or `None`.
    pub fn find_first(&self, prefab_id: u32, indexed_type: &str) -> Option<&Attr> {
        self.find(prefab_id, indexed_type).first()
    }

    /// Prefabs with at least one attribute.
    pub fn prefab_ids(&self) -> impl Iterator<Item = u32> + '_ {
        self.0.keys().copied()
    }

    pub fn from_json(text: &str) -> Result<Self, Error> {
        let bad = |m: &str| format!("{FILE}: {m}");
        let v: Value = serde_json::from_str(text).map_err(|e| bad(&e.to_string()))?;
        let mut out = HashMap::new();
        for p in v["prefabs"].as_array().ok_or_else(|| bad("no prefabs"))? {
            let id = p["prefabID"].as_u64().ok_or_else(|| bad("prefab without prefabID"))? as u32;
            let mut by_type = BTreeMap::new();
            for (ty, list) in p["attributes"].as_object().ok_or_else(|| bad(&format!("{id}: no attributes")))? {
                let attrs = list.as_array().ok_or_else(|| bad(&format!("{id}.{ty}: not a list")))?.iter().map(attr).collect();
                by_type.insert(ty.clone(), attrs);
            }
            out.insert(id, by_type);
        }
        Ok(PrefabAttributes(out))
    }
}

fn f(v: &Value, k: &str) -> f32 {
    v[k].as_f64().unwrap_or(0.0) as f32
}

fn vec(v: &Value) -> Vec3 {
    v3(f(v, "x"), f(v, "y"), f(v, "z"))
}

fn rot(v: &Value) -> Quat {
    if v.is_null() {
        return quat(0.0, 0.0, 0.0, 1.0);
    }
    quat(f(v, "x"), f(v, "y"), f(v, "z"), f(v, "w"))
}

fn attr(a: &Value) -> Attr {
    let s = |k: &str| a[k].as_str().unwrap_or_default().to_owned();
    Attr {
        type_name: s("$type"),
        hierachy_name: s("$hierachyName"),
        local_name: s("$localName"),
        world_position: vec(&a["$worldPosition"]),
        world_rotation: rot(&a["$worldRotation"]),
        world_forward: vec(&a["$worldForward"]),
        local_position: vec(&a["$localPosition"]),
        local_rotation: rot(&a["$localRotation"]),
        local_scale: vec(&a["$localScale"]),
        fields: a.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const JSON: &str = r#"{"prefabs":[{"path":"assets/a.prefab","prefabID":42,"attributes":{
        "Socket_Base":[
          {"$type":"Socket_Specific","$hierachyName":"root/s1","$localName":"s1","$localPosition":{"x":1.5,"y":0.0,"z":-0.0},
           "$localRotation":{"x":0.0,"y":0.0,"z":0.0,"w":1.0},"$localScale":{"x":1.0,"y":1.0,"z":1.0},
           "$worldPosition":{"x":1.5,"y":0.0,"z":0.0},"$worldRotation":{"x":0.0,"y":0.7071068,"z":0.0,"w":0.7071068},
           "$worldForward":{"x":1.0,"y":0.0,"z":0.0},"female":true},
          {"$type":"Socket_Base","$hierachyName":"root/s2","$localName":"s2"}],
        "Construction":[{"$type":"Construction","$hierachyName":"root","$localName":"root"}]}}]}"#;

    #[test]
    fn find_by_indexed_type_in_order() {
        let t = PrefabAttributes::from_json(JSON).unwrap();
        let s = t.find(42, "Socket_Base");
        assert_eq!(s.len(), 2);
        assert_eq!(s[0].type_name, "Socket_Specific");
        assert_eq!(s[0].hierachy_name, "root/s1");
        assert_eq!(s[0].local_position, v3(1.5, 0.0, -0.0));
        assert_eq!(s[0].world_rotation.y, 0.707_106_8);
        assert_eq!(s[0].fields["female"], Value::Bool(true));
        assert_eq!(s[1].local_name, "s2");
        assert_eq!(s[1].world_rotation, quat(0.0, 0.0, 0.0, 1.0));
        assert_eq!(t.find_first(42, "Construction").unwrap().hierachy_name, "root");
        assert!(t.find(42, "DecorComponent").is_empty());
        assert!(t.find(43, "Socket_Base").is_empty());
        assert_eq!(t.prefab_ids().collect::<Vec<_>>(), [42]);
    }
}
