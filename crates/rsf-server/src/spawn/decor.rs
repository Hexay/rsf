//! `DecorComponent` jitter (`DecorComponentEx.ApplyDecorComponents`), from components.json's
//! serialized component objects. Seeds come from the position, so results are deterministic.

use serde_json::Value;

use super::SpawnWorld;
use super::quat::{FORWARD, Quat, UP, add, approx_eq, cross, lerp, scale};
use crate::math::Vec3;

const ONE: Vec3 = Vec3::new(1.0, 1.0, 1.0);

#[derive(Debug, Clone, PartialEq)]
pub enum Decor {
    Scale {
        min: Vec3,
        max: Vec3,
    },
    Rotate {
        min: Vec3,
        max: Vec3,
    },
    Offset {
        min: Vec3,
        max: Vec3,
    },
    /// `true` for `FlipAxis` Y (spin about forward), `false` for X/Z (spin about up).
    Flip {
        axis_y: bool,
    },
    Transform {
        position: Vec3,
        rotation: Vec3,
        scale: Vec3,
    },
    Align {
        normal: f32,
        gradient: f32,
        slope_offset: Vec3,
        slope_scale: Vec3,
    },
    Swim,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DecorComponent {
    /// `DecorComponent.isRoot`: on the prefab's root object.
    pub is_root: bool,
    pub decor: Decor,
}

fn vec3(v: &Value, key: &str, default: Vec3) -> Vec3 {
    let Some(o) = v.get(key) else { return default };
    let c = |k: &str| o.get(k).and_then(Value::as_f64).map(|f| f as f32);
    match (c("x"), c("y"), c("z")) {
        (Some(x), Some(y), Some(z)) => Vec3::new(x, y, z),
        _ => default,
    }
}

fn float(v: &Value, key: &str, default: f32) -> f32 {
    v.get(key)
        .and_then(Value::as_f64)
        .map_or(default, |f| f as f32)
}

impl DecorComponent {
    /// `None` for a component that isn't a `DecorComponent` (or one with no position effect:
    /// `DecorPatch`, `DecorDeployable`, `DecorSocket*`, `DecorSpawn`). Missing fields take the
    /// C# initialisers. Root = empty `$path`, else a `$name` with no `/`.
    pub fn from_json(v: &Value) -> Option<Self> {
        let decor = match v.get("$type")?.as_str()? {
            "DecorScale" => Decor::Scale {
                min: vec3(v, "MinScale", ONE),
                max: vec3(v, "MaxScale", Vec3::new(2.0, 2.0, 2.0)),
            },
            "DecorRotate" => Decor::Rotate {
                min: vec3(v, "MinRotation", Vec3::new(0.0, -180.0, 0.0)),
                max: vec3(v, "MaxRotation", Vec3::new(0.0, 180.0, 0.0)),
            },
            "DecorOffset" => Decor::Offset {
                min: vec3(v, "MinOffset", Vec3::ZERO),
                max: vec3(v, "MaxOffset", Vec3::ZERO),
            },
            "DecorFlip" => Decor::Flip {
                axis_y: !matches!(v.get("FlipAxis").and_then(Value::as_str), Some("X" | "Z")),
            },
            "DecorTransform" => Decor::Transform {
                position: vec3(v, "Position", Vec3::ZERO),
                rotation: vec3(v, "Rotation", Vec3::ZERO),
                scale: vec3(v, "Scale", ONE),
            },
            "DecorAlign" => Decor::Align {
                normal: float(v, "NormalAlignment", 1.0),
                gradient: float(v, "GradientAlignment", 1.0),
                slope_offset: vec3(v, "SlopeOffset", Vec3::ZERO),
                slope_scale: vec3(v, "SlopeScale", ONE),
            },
            "DecorSwim" => Decor::Swim,
            _ => return None,
        };
        let is_root = match v.get("$path").and_then(Value::as_str) {
            Some(p) => p.is_empty(),
            None => !v
                .get("$name")
                .and_then(Value::as_str)
                .unwrap_or("")
                .contains('/'),
        };
        Some(Self { is_root, decor })
    }
}

/// port: SeedEx.Seed(Vector3,uint) — a negative sum wraps as Mono's float→uint does.
#[crate::probe::hit]
fn pos_seed(pos: Vec3, world_seed: u32) -> u32 {
    world_seed.wrapping_add(crate::math::cast::f32_u32(pos.x * 10.0 + pos.y * 100.0 + pos.z * 1000.0))
}

/// port: SeedRandom.Xorshift01(uint)
#[crate::probe::hit]
fn xorshift01(seed: &mut u32) -> f32 {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 17;
    *seed ^= *seed << 5;
    *seed as f32 * 2.328_306_4e-10
}

fn range(seed: &mut u32, min: f32, max: f32) -> f32 {
    min + xorshift01(seed) * (max - min)
}

fn mul3(a: Vec3, b: Vec3) -> Vec3 {
    Vec3::new(a.x * b.x, a.y * b.y, a.z * b.z)
}

/// port: DecorComponentEx.ApplyDecorComponents(Transform,DecorComponent[],Vector3,Quaternion,Vector3)
/// — stops at the first non-root component.
#[crate::probe::hit]
pub fn apply(
    components: &[DecorComponent],
    mut pos: Vec3,
    mut rot: Quat,
    mut scl: Vec3,
    world_seed: u32,
    world: &dyn SpawnWorld,
) -> (Vec3, Quat, Vec3) {
    for c in components.iter().take_while(|c| c.is_root) {
        match c.decor {
            Decor::Scale { min, max } => {
                let mut s = pos_seed(pos, world_seed).wrapping_add(3);
                let t = xorshift01(&mut s);
                let l = |a: f32, b: f32| a + (b - a) * t;
                scl = mul3(
                    scl,
                    Vec3::new(l(min.x, max.x), l(min.y, max.y), l(min.z, max.z)),
                );
            }
            Decor::Rotate { min, max } => {
                let mut s = pos_seed(pos, world_seed).wrapping_add(2);
                let x = range(&mut s, min.x, max.x);
                let y = range(&mut s, min.y, max.y);
                let z = range(&mut s, min.z, max.z);
                rot = Quat::euler(Vec3::new(x, y, z)) * rot;
            }
            Decor::Offset { min, max } => {
                let mut s = pos_seed(pos, world_seed).wrapping_add(1);
                pos.x += scl.x * range(&mut s, min.x, max.x);
                pos.y += scl.y * range(&mut s, min.y, max.y);
                pos.z += scl.z * range(&mut s, min.z, max.z);
            }
            Decor::Flip { axis_y } => {
                let mut s = pos_seed(pos, world_seed).wrapping_add(4);
                if xorshift01(&mut s) <= 0.5 {
                    let axis = rot * if axis_y { FORWARD } else { UP };
                    rot = Quat::angle_axis(180.0, axis) * rot;
                }
            }
            Decor::Transform {
                position,
                rotation,
                scale: s,
            } => {
                pos = add(pos, rot * mul3(scl, position));
                rot = Quat::euler(rotation) * rot;
                scl = mul3(scl, s);
            }
            Decor::Align {
                normal,
                gradient,
                slope_offset,
                slope_scale,
            } => {
                (pos, rot, scl) = align(
                    pos,
                    rot,
                    scl,
                    [normal, gradient],
                    slope_offset,
                    slope_scale,
                    world,
                );
            }
            // TODO: WaterLevel.GetWaterSurface; ocean level 0 stands in.
            Decor::Swim => pos.y = 0.0,
        }
    }
    (pos, rot, scl)
}

/// port: DecorAlign.Apply
#[crate::probe::hit]
fn align(
    mut pos: Vec3,
    rot: Quat,
    mut scl: Vec3,
    [normal_alignment, gradient_alignment]: [f32; 2],
    slope_offset: Vec3,
    slope_scale: Vec3,
    world: &dyn SpawnWorld,
) -> (Vec3, Quat, Vec3) {
    let normal = world.normal(pos.x, pos.z);
    let side = if approx_eq(normal, UP) {
        FORWARD
    } else {
        cross(normal, UP)
    };
    let downhill = cross(normal, side);
    if !approx_eq(slope_offset, Vec3::ZERO) || !approx_eq(slope_scale, ONE) {
        let slope = world.slope01(pos.x, pos.z);
        if !approx_eq(slope_offset, Vec3::ZERO) {
            let o = scale(slope_offset, slope);
            pos = add(
                add(add(pos, scale(side, o.x)), scale(normal, o.y)),
                scale(downhill, -o.z),
            );
        }
        if !approx_eq(slope_scale, ONE) {
            let local = rot.inverse() * add(slope_scale, scale(ONE, -1.0));
            scl = mul3(scl, lerp(ONE, add(ONE, local), slope));
        }
    }
    let up = lerp(rot * UP, normal, normal_alignment);
    let forward = lerp(rot * FORWARD, downhill, gradient_alignment);
    (pos, Quat::look_rotation_forced_up(forward, up), scl)
}

/// port: DecorComponentEx.ApplyDecorComponentsScaleOnly — the scale `ResourceEntity`/`BushEntity`
/// `InitShared` give a spawned entity, from its `localScale` (the prefab root's).
#[crate::probe::hit]
pub fn scale_only(
    components: &[DecorComponent],
    pos: Vec3,
    rot: Quat,
    scale: Vec3,
    world_seed: u32,
    world: &dyn SpawnWorld,
) -> Vec3 {
    apply(components, pos, rot, scale, world_seed, world).2
}
