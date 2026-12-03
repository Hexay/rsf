//! TriggerDump records, typed once at load: components.json's per entity prefab
//! (`Components::triggers`), the entity reference fields that name them, and monumenttriggers.json's
//! per monument prefab. A record holds the trigger's type, path, `interestLayers`, active state and
//! colliders in prefab space (scale rule: docs/truth/TRUTH-EXTRACTOR.md, components.json row); `raw`
//! keeps the type's own serialized fields.

use rsf_physics::{Quat, Vec3, quat, v3};
use serde_json::Value;

use super::components::Components;
use std::collections::HashMap;
use super::prefabs::{PrefabInfo, Prefabs};
use crate::Error;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Shape {
    Box { center: Vec3, rotation: Quat, size: Vec3 },
    Sphere { center: Vec3, radius: f32 },
    /// `direction`: 0 = x, 1 = y, 2 = z.
    Capsule { center: Vec3, rotation: Quat, radius: f32, height: f32, direction: u8 },
}

#[derive(Debug, Clone)]
pub struct TriggerRecord {
    pub ty: String,
    /// The GameObject's path below the prefab root.
    pub path: String,
    pub interest_layers: i32,
    /// `enabled` and no inactive GameObject on the path (`$inactiveSelf` empty). `$active` is no
    /// use: the dumped root is inactive.
    pub active: bool,
    /// Enabled trigger colliders, prefab space (each collider's dumped `lossyScale` applied to
    /// `size` / `radius`).
    pub colliders: Vec<Shape>,
    /// The trigger GameObject's layer and transform in prefab space (`$layer`, `$position`,
    /// `$rotation`, `$lossyScale`; dumps from fix-truthdata4 on, else `None`).
    pub layer: Option<i32>,
    pub position: Option<Vec3>,
    pub rotation: Option<Quat>,
    pub lossy_scale: Option<Vec3>,
    pub raw: Value,
}

fn f(v: &Value, k: &str) -> f32 {
    v.get(k).and_then(Value::as_f64).unwrap_or(0.0) as f32
}

fn vec(v: Option<&Value>) -> Vec3 {
    v.map_or(Vec3::ZERO, |v| v3(f(v, "x"), f(v, "y"), f(v, "z")))
}

fn rot(v: Option<&Value>) -> Quat {
    v.map_or(quat(0.0, 0.0, 0.0, 1.0), |v| quat(f(v, "x"), f(v, "y"), f(v, "z"), f(v, "w")))
}

fn shape(c: &Value) -> Option<Shape> {
    if c.get("enabled").and_then(Value::as_bool) == Some(false) {
        return None;
    }
    let scale = c.get("lossyScale").map_or(v3(1.0, 1.0, 1.0), |s| vec(Some(s)));
    let (center, rotation) = (vec(c.get("center")), rot(c.get("rotation")));
    let max_scale = scale.x.abs().max(scale.y.abs()).max(scale.z.abs());
    match c.get("$type")?.as_str()? {
        "BoxCollider" => Some(Shape::Box { center, rotation, size: vec(c.get("size")).mul_elem(scale) }),
        "SphereCollider" => Some(Shape::Sphere { center, radius: f(c, "radius") * max_scale }),
        "CapsuleCollider" => {
            let direction = c.get("direction").and_then(Value::as_u64).unwrap_or(1) as u8;
            Some(Shape::Capsule { center, rotation, radius: f(c, "radius") * max_scale, height: f(c, "height") * max_scale, direction })
        }
        _ => None,
    }
}

fn record(t: &Value) -> Option<TriggerRecord> {
    let inactive = t.get("$inactiveSelf").and_then(Value::as_array).is_some_and(|a| !a.is_empty());
    Some(TriggerRecord {
        ty: t.get("$type")?.as_str()?.to_owned(),
        path: t.get("$path").and_then(Value::as_str).unwrap_or_default().to_owned(),
        interest_layers: t.get("$interestLayers")?.as_i64()? as i32,
        active: t.get("$enabled").and_then(Value::as_bool).unwrap_or(true) && !inactive,
        colliders: t.get("$colliders").and_then(Value::as_array).into_iter().flatten().filter_map(shape).collect(),
        layer: t.get("$layer").and_then(Value::as_i64).map(|l| l as i32),
        position: t.get("$position").map(|v| vec(Some(v))),
        rotation: t.get("$rotation").map(|v| rot(Some(v))),
        lossy_scale: t.get("$lossyScale").map(|v| vec(Some(v))),
        raw: t.clone(),
    })
}

/// The typed records of `triggers`, in dump order.
pub fn parse(triggers: &[Value]) -> Vec<TriggerRecord> {
    triggers.iter().filter_map(record).collect()
}

impl Components {
    /// The prefab's trigger records of type `ty`, in dump order.
    pub fn of_type<'a>(&'a self, ty: &'a str) -> impl Iterator<Item = &'a TriggerRecord> + 'a {
        self.trigger_records.iter().filter(move |r| r.ty == ty)
    }
}

/// The trigger reference fields read (`entity::trigger_port::prefab_layers`).
pub const REF_FIELDS: [&str; 4] = ["targetTrigger", "myTrigger", "motionTrigger", "DescendingHurtTrigger"];

/// One prefab's non-null [`REF_FIELDS`] (entities.json `"<Type>:<GameObject>"`): (field,
/// reference, index into its `Components::trigger_records`).
#[derive(Debug, Clone, Default)]
pub struct TriggerRefs(pub Vec<(&'static str, String, usize)>);

impl TriggerRefs {
    /// From the prefab's entities.json `fields`, unresolved (index 0 until [`resolve_refs`]).
    pub fn parse(fields: &Value) -> Self {
        Self(REF_FIELDS.iter().filter_map(|&f| Some((f, fields.get(f)?.as_str()?.to_owned(), 0))).collect())
    }
}

impl PrefabInfo {
    /// The trigger record `field` references; `None` when the prefab leaves it null (no trigger).
    pub fn trigger_ref(&self, field: &str) -> Option<&TriggerRecord> {
        let &(.., i) = self.trigger_refs.0.iter().find(|(f, ..)| *f == field)?;
        self.components.trigger_records.get(i)
    }
}

/// Points every prefab's [`TriggerRefs`] at its record: the one whose path ends in the reference's
/// GameObject (and of its type, unless that is `GameObject`). A non-null reference without exactly
/// one record fails the truth load.
pub fn resolve_refs(prefabs: &mut Prefabs) -> Result<(), Error> {
    let mut missing = Vec::new();
    for info in prefabs.iter_mut() {
        let (path, records) = (&info.path, &info.components.trigger_records);
        for (field, reference, index) in &mut info.trigger_refs.0 {
            let (ty, name) = reference.split_once(':').unwrap_or(("", reference.as_str()));
            let hits: Vec<usize> = (0..records.len())
                .filter(|&i| records[i].path.rsplit('/').next() == Some(name) && (ty == "GameObject" || records[i].ty == ty))
                .collect();
            match hits[..] {
                [i] => *index = i,
                _ => missing.push(format!("{path} {field} = {reference} ({} records)", hits.len())),
            }
        }
    }
    missing.sort();
    if missing.is_empty() {
        return Ok(());
    }
    Err(format!("components.json: trigger records missing (truth predates TriggerDump?): {}", missing.join("; ")).into())
}

pub const MONUMENT_FILE: &str = "monumenttriggers.json";

/// A monument prefab's triggers (monumenttriggers.json), nested prefab instances included.
#[derive(Debug, Clone)]
pub struct MonumentPrefab {
    pub path: String,
    /// `$rootScale`: the prefab root's `localScale` (the scale rule's divisor).
    pub root_scale: Vec3,
    /// Each record's `raw` also carries `$entity`, the entity prefab it sits under, if any.
    pub triggers: Vec<TriggerRecord>,
}

#[derive(Debug, Clone, Default)]
pub struct MonumentTriggers(HashMap<u32, MonumentPrefab>);

impl MonumentTriggers {
    /// Fails on a dump whose `failed` lists a monument it couldn't load.
    pub fn from_json(text: &str) -> Result<Self, Error> {
        let j: Value = serde_json::from_str(text).map_err(|e| format!("{MONUMENT_FILE}: {e}"))?;
        if let Some(failed) = j.get("failed").and_then(Value::as_array).filter(|a| !a.is_empty()) {
            return Err(format!("{MONUMENT_FILE}: monuments not loaded: {failed:?}").into());
        }
        let mut out = HashMap::new();
        for p in j.get("prefabs").and_then(Value::as_array).into_iter().flatten() {
            let id = p.get("prefabID").and_then(Value::as_u64).ok_or_else(|| format!("{MONUMENT_FILE}: prefab without prefabID"))?;
            let triggers = p.get("triggers").and_then(Value::as_array).map_or(&[][..], Vec::as_slice);
            out.insert(id as u32, MonumentPrefab {
                path: p.get("path").and_then(Value::as_str).unwrap_or_default().to_owned(),
                root_scale: p.get("$rootScale").map_or(v3(1.0, 1.0, 1.0), |s| vec(Some(s))),
                triggers: parse(triggers),
            });
        }
        Ok(Self(out))
    }

    /// The monument prefab's triggers by its prefab id (rsf-map's prefab list).
    pub fn get(&self, prefab_id: u32) -> Option<&MonumentPrefab> {
        self.0.get(&prefab_id)
    }
}
