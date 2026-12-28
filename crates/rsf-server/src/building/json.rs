//! Lenient readers over the dump/bake JSON: missing fields are zero, bools may be 0/1 (type
//! trees store them as integers), vectors are `{x,y,z}`, poses `{pos:[…], rot:[…]}`.

use rsf_physics::{Quat, Vec3, quat, v3};
use serde_json::Value as Json;

use super::defs::Bounds;

pub fn f32_of(j: &Json, key: &str) -> f32 {
    j.get(key).and_then(Json::as_f64).unwrap_or(0.0) as f32
}

pub fn i32_of(j: &Json, key: &str) -> i32 {
    j.get(key).and_then(Json::as_i64).unwrap_or(0) as i32
}

pub fn bool_of(j: &Json, key: &str) -> bool {
    match j.get(key) {
        Some(Json::Bool(b)) => *b,
        Some(v) => v.as_i64().is_some_and(|i| i != 0),
        None => false,
    }
}

pub fn str_of(j: &Json, key: &str) -> String {
    j.get(key)
        .and_then(Json::as_str)
        .unwrap_or_default()
        .to_owned()
}

/// A float field with its C# initializer as the default.
pub fn f32_or(j: &Json, key: &str, default: f32) -> f32 {
    j.get(key)
        .and_then(Json::as_f64)
        .map_or(default, |v| v as f32)
}

/// An enum stored as its value (type trees) or its name (the truth dump); an unknown name is -1.
pub fn enum_of(j: &Json, key: &str, names: &[&str]) -> i32 {
    match j.get(key) {
        Some(Json::String(s)) => names.iter().position(|n| n == s).map_or(-1, |i| i as i32),
        v => v.and_then(Json::as_i64).unwrap_or(0) as i32,
    }
}

/// `{x,y,z}`.
pub fn vec3_of(j: &Json, key: &str) -> Vec3 {
    let o = j.get(key).unwrap_or(&Json::Null);
    v3(f32_of(o, "x"), f32_of(o, "y"), f32_of(o, "z"))
}

/// `{x,y,z,w}`; identity when missing.
/// `[x, y, z]`.
pub fn vec3_list(j: &Json) -> Vec3 {
    let c = |i: usize| j.get(i).and_then(Json::as_f64).unwrap_or(0.0) as f32;
    rsf_physics::v3(c(0), c(1), c(2))
}

pub fn quat_of(j: &Json, key: &str) -> Quat {
    match j.get(key) {
        Some(o) if o.is_object() => quat(
            f32_of(o, "x"),
            f32_of(o, "y"),
            f32_of(o, "z"),
            f32_of(o, "w"),
        ),
        _ => Quat::IDENTITY,
    }
}

fn arr(j: &Json, key: &str) -> Vec<f32> {
    j.get(key)
        .and_then(Json::as_array)
        .map(|a| a.iter().map(|v| v.as_f64().unwrap_or(0.0) as f32).collect())
        .unwrap_or_default()
}

/// A placebake pose `{pos:[x,y,z], rot:[x,y,z,w]}`.
pub fn pose(j: &Json) -> (Vec3, Quat) {
    let p = arr(j, "pos");
    let r = arr(j, "rot");
    let p = if p.len() == 3 {
        v3(p[0], p[1], p[2])
    } else {
        Vec3::ZERO
    };
    let r = if r.len() == 4 {
        quat(r[0], r[1], r[2], r[3])
    } else {
        Quat::IDENTITY
    };
    (p, r)
}

/// `Bounds` serialized as `{m_Center, m_Extent}`.
pub fn bounds_of(j: &Json) -> Bounds {
    Bounds {
        center: vec3_of(j, "m_Center"),
        extents: vec3_of(j, "m_Extent"),
    }
}

/// A `LayerMask` (`{m_Bits}`).
pub fn mask(j: &Json, key: &str) -> i32 {
    j.get(key).map_or(0, |m| i32_of(m, "m_Bits"))
}

pub fn prefab_ids(j: &Json, key: &str) -> Vec<u32> {
    j.get(key)
        .and_then(Json::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Json::as_u64)
                .map(|v| v as u32)
                .collect()
        })
        .unwrap_or_default()
}
