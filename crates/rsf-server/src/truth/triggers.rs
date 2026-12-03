//! components.json's TriggerDump records (`Components::triggers`), typed once at load: the trigger's
//! type, path, `interestLayers`, active state and colliders in prefab space. `raw` keeps the
//! type's own serialized fields. Owned by fix-truth-extract from here on (trigger_refs, transforms).

use rsf_physics::{Quat, Vec3, quat, v3};
use serde_json::Value;

use super::components::Components;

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
