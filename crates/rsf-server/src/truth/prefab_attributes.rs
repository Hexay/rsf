//! `prefabattributes.json` (truth `prefabattributes`, tools/truth PrefabCompDump):
//! `PrefabAttribute.server`'s library after every entity prefab loaded — per prefabID the
//! AttributeCollection's lists keyed by indexed type (`GetIndexedType`), each in Add order, with
//! the PreProcess pose and the attribute's serialized fields.

use std::collections::{BTreeMap, HashMap};
use std::ops::Range;
use std::sync::{Arc, OnceLock};

use rsf_physics::{Quat, Vec3, quat, v3};
use serde_json::Value;
use serde_json::value::RawValue;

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
pub struct PrefabAttributes(HashMap<u32, Collection>);

impl PrefabAttributes {
    /// port: PrefabAttribute.Library.Find(UInt32,Boolean) — the prefab's collection (`None`: an
    /// empty one; the dump is the preprocessed library, so `warmup` has nothing to do).
    #[crate::probe::hit]
    pub fn collection(&self, prefab_id: u32) -> Option<&BTreeMap<String, Vec<Attr>>> {
        self.0.get(&prefab_id).map(Collection::get)
    }

    /// `Library.Find(prefabID).Find<T>()` with `T` = `indexed_type`: empty when the prefab has none.
    pub fn find(&self, prefab_id: u32, indexed_type: &str) -> &[Attr] {
        self.collection(prefab_id).map_or(&[], |c| collection_find(c, indexed_type))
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
        let file: File = serde_json::from_str(text).map_err(|e| format!("{FILE}: {e}"))?;
        let kept: Arc<str> = text.into();
        let range = |raw: &RawValue| {
            let at = raw.get().as_ptr().addr() - text.as_ptr().addr();
            at..at + raw.get().len()
        };
        let lazy = |p: Prefab| {
            let ranges = p.attributes.into_iter().map(|(ty, list)| (ty, list.into_iter().map(range).collect())).collect();
            (p.id as u32, Collection { text: kept.clone(), ranges, parsed: OnceLock::new() })
        };
        Ok(PrefabAttributes(file.prefabs.into_iter().map(lazy).collect()))
    }
}

#[derive(serde::Deserialize)]
struct File<'a> {
    #[serde(borrow)]
    prefabs: Vec<Prefab<'a>>,
}

#[derive(serde::Deserialize)]
struct Prefab<'a> {
    #[serde(rename = "prefabID")]
    id: u64,
    #[serde(borrow)]
    attributes: BTreeMap<String, Vec<&'a RawValue>>,
}

/// One prefab's collection, parsed on its first use: a run asks for few of the file's prefabs.
#[derive(Debug, Clone)]
struct Collection {
    text: Arc<str>,
    /// Each attribute's object in `text`, by indexed type.
    ranges: BTreeMap<String, Vec<Range<usize>>>,
    parsed: OnceLock<BTreeMap<String, Vec<Attr>>>,
}

impl Collection {
    fn get(&self) -> &BTreeMap<String, Vec<Attr>> {
        let parse = |r: &Range<usize>| match serde_json::from_str(&self.text[r.clone()]) {
            Ok(v) => attr(v),
            Err(e) => panic!("{FILE}: attribute at byte {}: {e}", r.start),
        };
        self.parsed.get_or_init(|| self.ranges.iter().map(|(ty, list)| (ty.clone(), list.iter().map(parse).collect())).collect())
    }
}

/// port: PrefabAttribute.AttributeCollection.Find(Type) — by the attribute's indexed type name.
#[crate::probe::hit]
pub fn collection_find<'a>(c: &'a BTreeMap<String, Vec<Attr>>, indexed_type: &str) -> &'a [Attr] {
    c.get(indexed_type).map_or(&[], Vec::as_slice)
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

fn attr(a: Value) -> Attr {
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
        fields: a,
    }
}
