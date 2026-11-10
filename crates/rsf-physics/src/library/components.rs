//! Unity component class ids and the serialized fields of the colliders and transforms we read.

use rsf_assets::Value;
use rsf_assets::transform::{xyz, xyzw};

use super::{PartShape, Trs};
use crate::math::{Vec3, quat, v3};

pub(super) const CLASS_GAMEOBJECT: i32 = 1;
pub(super) const CLASS_TRANSFORM: i32 = 4;
pub(super) const CLASS_MESH_COLLIDER: i32 = 64;
pub(super) const CLASS_MONOBEHAVIOUR: i32 = 114;
pub(super) const CLASS_BOX_COLLIDER: i32 = 65;
pub(super) const CLASS_SPHERE_COLLIDER: i32 = 135;
pub(super) const CLASS_CAPSULE_COLLIDER: i32 = 136;
pub(super) const CLASS_RECT_TRANSFORM: i32 = 224;
pub(super) const CLASS_PHYSICS_MATERIAL: i32 = 134;

/// A Box/Sphere/CapsuleCollider's shape; `None` for any other class (a MeshCollider).
pub(super) fn primitive(class: i32, v: &Value<'_>) -> Option<PartShape> {
    let center = vec3(v.get("m_Center"));
    let float = |k: &str| v.get(k).and_then(Value::as_f64).unwrap_or(0.0) as f32;
    match class {
        CLASS_BOX_COLLIDER => Some(PartShape::Box {
            center,
            size: vec3(v.get("m_Size")),
        }),
        CLASS_SPHERE_COLLIDER => Some(PartShape::Sphere {
            center,
            radius: float("m_Radius"),
        }),
        CLASS_CAPSULE_COLLIDER => Some(PartShape::Capsule {
            center,
            radius: float("m_Radius"),
            height: float("m_Height"),
            direction: v.get("m_Direction").and_then(Value::as_i64).unwrap_or(1) as u8,
        }),
        _ => None,
    }
}

pub(super) fn vec3(v: Option<&Value<'_>>) -> Vec3 {
    let [x, y, z] = xyz(v);
    v3(x, y, z)
}

pub(super) fn trs(v: &Value<'_>) -> Trs {
    let [qx, qy, qz, qw] = xyzw(v.get("m_LocalRotation"));
    Trs {
        position: vec3(v.get("m_LocalPosition")),
        rotation: quat(qx, qy, qz, qw),
        scale: vec3(v.get("m_LocalScale")),
    }
}
