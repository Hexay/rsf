//! `DeployVolume.Check`: the construction's volumes against the colliders already there, with
//! `CheckFlags`' entity filters. Collider metadata vanilla reads (`ColliderInfo` flags,
//! `DeployVolumeIgnore` / `BlockPlacement` tags, `MonumentInfo`) is not baked: every collider
//! counts as untagged and outside monuments.

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3, Volume, v3};

use super::Cx;
use super::defs::{Construction, DeployVolume, VolumeShape};
use super::geom::{distance, magnitude, mul, obb_sized, obb_volume, rot};
use super::vis;
use crate::entity::Networkable;

/// `ColliderInfo.Flags.OnlyEvaluatePreventBuildingInMonuments`.
const ONLY_PREVENT_IN_MONUMENTS: i32 = 0x400;
/// `Layers.Mask.Prevent_Building`.
const PREVENT_BUILDING: i32 = 0x2000_0000;

/// port: DeployVolume.CheckEntityList
pub fn check_entity_list(prefab: Option<u32>, list: &[u32], true_if_any_found: bool) -> bool {
    if list.is_empty() {
        return true;
    }
    let found = prefab.is_some_and(|p| list.contains(&p));
    if true_if_any_found { found } else { !found }
}

/// port: DeployVolume.ShouldApplyVolumeForEntity
pub fn applies_to(v: &DeployVolume, prefab: Option<u32>) -> bool {
    if v.entity_list.is_empty() && v.entity_groups.is_empty() {
        return true;
    }
    v.entity_groups
        .iter()
        .filter(|g| !g.is_empty())
        .any(|g| check_entity_list(prefab, g, v.include_list))
        || (!v.entity_list.is_empty() && check_entity_list(prefab, &v.entity_list, v.include_list))
}

/// port: DeployVolume.CheckFlags (no type filter; `ignored` is `ignoredEntity`).
fn check_flags(cx: &Cx, v: &DeployVolume, hits: &[vis::Hit], ignored: Option<Entity>) -> bool {
    for h in hits {
        let e = vis::entity_of(cx.world, h.owner);
        if ignored.is_some() && e == ignored {
            continue;
        }
        if e.is_none()
            && v.layers & PREVENT_BUILDING != 0
            && v.ignore & ONLY_PREVENT_IN_MONUMENTS != 0
        {
            continue;
        }
        let prefab = e
            .and_then(|e| cx.world.get::<Networkable>(e))
            .map(|n| n.prefab_id);
        if applies_to(v, prefab) {
            return true;
        }
    }
    false
}

/// One volume's `Check(position, rotation, mask)`.
fn check_one(
    cx: &Cx,
    c: &Construction,
    v: &DeployVolume,
    pos: Vec3,
    q: Quat,
    mask: i32,
    ignored: Option<Entity>,
) -> bool {
    let layers = v.layers & mask;
    let hits = |vol: Volume| vis::colliders(cx.phys, &vol, layers);
    match &v.shape {
        VolumeShape::Obb { center, size } => {
            let p = pos + rot(q, rot(v.rotation, *center) + v.position);
            let o = obb_sized(p, *size, mul(q, v.rotation));
            check_flags(cx, v, &hits(obb_volume(&o)), ignored)
        }
        VolumeShape::Sphere { center, radius } => {
            let p = pos + rot(q, rot(v.rotation, *center) + v.position);
            check_flags(
                cx,
                v,
                &hits(Volume::Sphere {
                    center: p,
                    radius: *radius,
                }),
                ignored,
            )
        }
        VolumeShape::Capsule {
            center,
            radius,
            height,
        } => {
            let p = pos + rot(q, rot(v.rotation, *center) + v.position);
            let axis = rot(mul(q, v.rotation), v3(0.0, 1.0, 0.0)) * (height * 0.5);
            let vol = Volume::Capsule {
                a: p + axis,
                b: p - axis,
                radius: *radius,
            };
            check_flags(cx, v, &hits(vol), ignored)
        }
        VolumeShape::EntityBounds => {
            let p = pos + rot(q, c.bounds.center);
            let o = obb_sized(p, c.bounds.extents * 2.0, q);
            check_flags(cx, v, &hits(obb_volume(&o)), ignored)
        }
        VolumeShape::EntityBoundsReverse => reverse(cx, c, v, pos, q, mask),
    }
}

/// port: DeployVolumeEntityBoundsReverse.Check — other placed entities' own volumes against
/// this construction's bounds (`Check(position, rotation, OBB test, 1 << layer)`).
fn reverse(cx: &Cx, c: &Construction, v: &DeployVolume, pos: Vec3, q: Quat, mask: i32) -> bool {
    let p = pos + rot(q, c.bounds.center);
    let test = obb_sized(p, c.bounds.extents * 2.0, q);
    let layer_bit = 1i32 << c.layer;
    for e in vis::entities(
        cx.world,
        cx.phys,
        p,
        magnitude(test.extents),
        v.layers & mask,
    ) {
        let (Some(n), Some(tf)) = (
            cx.world.get::<Networkable>(e),
            cx.world.get::<crate::entity::Transform>(e),
        ) else {
            continue;
        };
        let Some(other) = cx.defs.get(n.prefab_id) else {
            continue;
        };
        let opos: Vec3 = tf.position.into();
        let oq = crate::entity::bounds::rotation_of(cx.world, e);
        for ov in other
            .volumes
            .iter()
            .filter(|ov| applies_to(ov, Some(n.prefab_id)))
        {
            if ov.layers & layer_bit == 0 {
                continue;
            }
            let hit = match &ov.shape {
                VolumeShape::Obb { center, size } => {
                    let op = opos + rot(oq, rot(ov.rotation, *center) + ov.position);
                    crate::stability::socket::intersects(
                        &obb_sized(op, *size, mul(oq, ov.rotation)),
                        &test,
                    )
                }
                VolumeShape::Sphere { center, radius } => {
                    let op = opos + rot(oq, rot(ov.rotation, *center) + ov.position);
                    distance(op, test.closest_point(op)) <= *radius
                }
                _ => false,
            };
            if hit {
                return true;
            }
        }
    }
    false
}

/// port: DeployVolume.Check(position, rotation, volumes, mask) — any volume blocked.
pub fn check(
    cx: &Cx,
    c: &Construction,
    pos: Vec3,
    q: Quat,
    mask: i32,
    ignored: Option<Entity>,
) -> bool {
    c.volumes
        .iter()
        .any(|v| check_one(cx, c, v, pos, q, mask, ignored))
}
