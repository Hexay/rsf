//! `DeployVolume.Check`: the construction's volumes against the colliders already there and the
//! map's Prevent_Building colliders (with their `PreventBuildingMonumentTag` monument and
//! `ColliderInfo` flags), with `CheckFlags`' entity filters. Other collider metadata vanilla reads
//! (solids' `ColliderInfo` flags and `MonumentInfo`, `DeployVolumeIgnore` / `BlockPlacement` tags)
//! is not baked: every solid counts as untagged and outside monuments.

use bevy_ecs::prelude::*;
use rsf_physics::library::PreventTag;
use rsf_physics::{Quat, Vec3, Volume, v3};

use super::defs::{Construction, DeployVolume, VolumeShape};
use super::Cx;
use super::geom::{distance, magnitude, mul, obb_sized, obb_volume, rot};
use super::vis;
use crate::entity::Networkable;

/// `ColliderInfo.Flags.OnlyEvaluatePreventBuildingInMonuments`.
const ONLY_PREVENT_IN_MONUMENTS: i32 = 0x400;
/// `ColliderInfo.Flags.OnlyBlockBuildingBlock`.
const ONLY_BLOCK_BUILDING_BLOCK: i32 = 0x20;
/// `ColliderInfo.Flags.OnlyBlockDeployables`.
const ONLY_BLOCK_DEPLOYABLES: i32 = 0x200;
/// `ColliderInfo.Flags.Monument`.
const MONUMENT: i32 = 0x40;
/// `Layers.Mask.Prevent_Building`.
const PREVENT_BUILDING: i32 = 0x2000_0000;

/// port: DeployVolume.CheckEntityList
#[crate::probe::hit]
pub fn check_entity_list(prefab: Option<u32>, list: &[u32], true_if_any_found: bool) -> bool {
    if list.is_empty() {
        return true;
    }
    let found = prefab.is_some_and(|p| list.contains(&p));
    if true_if_any_found { found } else { !found }
}

/// port: DeployVolume.ShouldApplyVolumeForEntity
#[crate::probe::hit]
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

/// `DeployVolume.LastDeployHit` of a blocking volume.
#[derive(Debug, Clone, PartialEq)]
pub enum DeployHit {
    /// A Prevent_Building trigger, with its tag's monument name ("" without one).
    PreventBuilding(String),
    /// An entity's own Prevent_Building collider, with its tag's monument name.
    EntityPrevent(Entity, String),
    Collider(vis::Hit),
    /// Another entity's volume (`DeployVolumeEntityBoundsReverse`): no collider.
    Volume,
}

/// port: DeployVolume.CheckFlags for the Prevent_Building colliders the overlap collides with
/// (`QueryTriggerInteraction.Collide`): no entity, a monument's when tagged. `building_block`:
/// `volume.IsBuildingBlock`.
#[crate::probe::hit]
fn check_triggers(cx: &Cx, v: &DeployVolume, building_block: bool, vol: &Volume, mask: i32, ignored: Ignore) -> Option<DeployHit> {
    if v.layers & mask & PREVENT_BUILDING == 0 {
        return None;
    }
    let other_kind = if building_block { ONLY_BLOCK_DEPLOYABLES } else { ONLY_BLOCK_BUILDING_BLOCK };
    let skip = |tag: &PreventTag| {
        let in_monument = !tag.monument.is_empty();
        tag.flags & (other_kind | v.ignore) != 0
            || (in_monument && v.ignore & MONUMENT != 0)
            || (!in_monument && v.ignore & ONLY_PREVENT_IN_MONUMENTS != 0)
    };
    let map = cx.phys.world.prevent_building(vol).into_iter().find_map(|tag| {
        (!skip(tag) && applies_to(v, None)).then(|| DeployHit::PreventBuilding(tag.monument.clone()))
    });
    map.or_else(|| {
        super::entity_prevent::overlapping(cx.world, vol).into_iter().find_map(|(e, tag)| {
            let prefab = cx.world.get::<Networkable>(e).map(|n| n.prefab_id);
            (!ignored.skips(cx.world, e) && !skip(&tag) && applies_to(v, prefab)).then_some(DeployHit::EntityPrevent(e, tag.monument))
        })
    })
}

/// port: ConstructionErrors.IsBuildBlockedByMonument — a 0.1 m sphere at `pos` inside a
/// Prevent_Building collider tagged with a monument.
#[crate::probe::port(ent = None, user = None)]
pub fn build_blocked_by_monument(world: &World, pos: Vec3) -> bool {
    let Some(phys) = world.get_resource::<crate::physics::Physics>() else {
        return false;
    };
    let sphere = Volume::Sphere {
        center: pos,
        radius: 0.1,
    };
    phys.world.prevent_building(&sphere).iter().any(|t| !t.monument.is_empty())
}

/// `ignoredEntity`, `ignoreChildrenOfEntity` and the type filter `Ignore` with DebrisEntity (no class derives from it).
#[derive(Debug, Clone, Copy, Default)]
pub struct Ignore {
    pub entity: Option<Entity>,
    pub children: bool,
    pub debris: bool,
}

impl Ignore {
    fn skips(&self, world: &World, e: Entity) -> bool {
        let root = || self.children.then(|| crate::entity::networkable_port::get_root_parent_entity(world, e));
        self.entity.is_some_and(|i| e == i || root() == Some(i)) || (self.debris && crate::deployable::ctx::is(world, e, "DebrisEntity"))
    }
}

/// port: DeployVolume.CheckFlags
#[crate::probe::hit]
fn check_flags(cx: &Cx, v: &DeployVolume, building_block: bool, vol: Volume, mask: i32, ignored: Ignore) -> Option<DeployHit> {
    // Gotcha: PhysX's order is unknown. The captures fit the map's triggers first (batch-1: solids
    // first turned 7 Harbor toasts into Not enough space) and players (rigidbodies) last
    // (bigmap-build2: vanilla named a box where ours named a player); between triggers and a
    // box's own Prevent_Building collider vanilla goes either way.
    if let Some(hit) = check_triggers(cx, v, building_block, &vol, mask, ignored) {
        return Some(hit);
    }
    let (players, rest): (Vec<_>, Vec<_>) = vis::colliders(cx.phys, &vol, v.layers & mask)
        .into_iter()
        .partition(|h| {
            vis::entity_of(cx.world, h.owner)
                .is_some_and(|e| cx.world.get::<crate::entity::player::Player>(e).is_some())
        });
    check_solids(cx, v, rest, ignored).or_else(|| check_solids(cx, v, players, ignored))
}

/// `CheckFlags`' loop over the colliders the overlap returned, in order.
fn check_solids(cx: &Cx, v: &DeployVolume, hits: Vec<vis::Hit>, ignored: Ignore) -> Option<DeployHit> {
    for h in hits {
        let e = vis::entity_of(cx.world, h.owner);
        if e.is_some_and(|e| ignored.skips(cx.world, e)) {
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
            return Some(DeployHit::Collider(h));
        }
    }
    None
}

/// One volume's `Check(position, rotation, mask)`.
fn check_one(cx: &Cx, c: &Construction, v: &DeployVolume, pos: Vec3, q: Quat, mask: i32, ignored: Ignore) -> Option<DeployHit> {
    let vol = match &v.shape {
        VolumeShape::Obb { center, size } => {
            let p = pos + rot(q, rot(v.rotation, *center) + v.position);
            obb_volume(&obb_sized(p, *size, mul(q, v.rotation)))
        }
        VolumeShape::Sphere { center, radius } => Volume::Sphere {
            center: pos + rot(q, rot(v.rotation, *center) + v.position),
            radius: *radius,
        },
        VolumeShape::Capsule {
            center,
            radius,
            height,
        } => {
            let p = pos + rot(q, rot(v.rotation, *center) + v.position);
            let axis = rot(mul(q, v.rotation), v3(0.0, 1.0, 0.0)) * (height * 0.5);
            Volume::Capsule {
                a: p + axis,
                b: p - axis,
                radius: *radius,
            }
        }
        VolumeShape::EntityBounds => {
            let p = pos + rot(q, c.bounds.center);
            obb_volume(&obb_sized(p, c.bounds.extents * 2.0, q))
        }
        VolumeShape::EntityBoundsReverse => {
            return reverse(cx, c, v, pos, q, mask).then_some(DeployHit::Volume);
        }
        VolumeShape::BoatBuildArea { points } => {
            let blocked = points.as_ref().is_none_or(|p| super::boat_socket::outside_build_area(cx, p, pos, q));
            return blocked.then_some(DeployHit::Volume);
        }
    };
    check_flags(cx, v, c.is_building_block, vol, mask, ignored)
}

/// port: DeployVolumeEntityBoundsReverse.Check(Vector3,Quaternion,OBB,int) — other placed entities' own volumes against
/// this construction's bounds (`Check(position, rotation, OBB test, 1 << layer)`).
#[crate::probe::hit]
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
            if reaches(ov, opos, oq, &test) {
                return true;
            }
        }
    }
    false
}

/// `DeployVolumeOBB`/`DeployVolumeSphere.Check(Vector3,Quaternion,OBB,int)` past its layer test: `v` of
/// an entity at `pos` meets `test`.
fn reaches(v: &DeployVolume, pos: Vec3, q: Quat, test: &rsf_physics::vanilla::Obb) -> bool {
    match &v.shape {
        VolumeShape::Obb { center, size } => {
            let p = pos + rot(q, rot(v.rotation, *center) + v.position);
            obb_sized(p, *size, mul(q, v.rotation)).intersects(test)
        }
        VolumeShape::Sphere { center, radius } => {
            let p = pos + rot(q, rot(v.rotation, *center) + v.position);
            distance(p, test.closest_point(p)) <= *radius
        }
        _ => false,
    }
}

/// A Prevent_Building volume of the placed `other` that applies to `placed` (not one evaluated only in
/// monuments) reaches into `test`: Workbench.IsUpgradeBlockedByClearanceZoneInternal's loop body.
pub fn prevents_building_in(world: &World, other: Entity, placed: u32, test: &rsf_physics::vanilla::Obb) -> bool {
    let (Some(n), Some(tf), Some(defs)) =
        (world.get::<Networkable>(other), world.get::<crate::entity::Transform>(other), world.get_resource::<super::BuildingDefs>())
    else {
        return false;
    };
    let q = crate::entity::bounds::rotation_of(world, other);
    defs.get(n.prefab_id).is_some_and(|c| {
        c.volumes
            .iter()
            .filter(|v| v.ignore & ONLY_PREVENT_IN_MONUMENTS == 0 && applies_to(v, Some(placed)) && v.layers & PREVENT_BUILDING != 0)
            .any(|v| reaches(v, tf.position.into(), q, test))
    })
}

/// port: DeployVolume.Check(Vector3,Quaternion,DeployVolume[],Int32) — any volume blocked.
#[crate::probe::hit]
pub fn check(cx: &Cx, c: &Construction, pos: Vec3, q: Quat, mask: i32, ignored: Option<Entity>) -> bool {
    check_hit(cx, c, pos, q, mask, ignored).is_some()
}

/// `DeployVolume.Check` with `LastDeployHit`: the first blocking volume's hit.
pub fn check_hit(cx: &Cx, c: &Construction, pos: Vec3, q: Quat, mask: i32, ignored: Option<Entity>) -> Option<DeployHit> {
    check_ignoring(cx, c, pos, q, mask, Ignore { entity: ignored, ..Default::default() })
}

pub fn check_ignoring(cx: &Cx, c: &Construction, pos: Vec3, q: Quat, mask: i32, ignored: Ignore) -> Option<DeployHit> {
    c.volumes.iter().find_map(|v| check_one(cx, c, v, pos, q, mask, ignored))
}
