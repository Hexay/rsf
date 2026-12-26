//! `DirectionProperties`: a construction's extra protection against hits from its hard side
//! (BaseCombatEntity.Hurt applies each one whose weak spot the hit does not come through),
//! with `WeakpointProperties` gating the weak side by line of sight.

use bevy_ecs::prelude::*;
use rsf_physics::vanilla::{Bounds, Obb};
use rsf_physics::{Vec3, v3};

use super::data::{CombatData, DirectionProp};
use super::hit::HitInfo;
use crate::building::Block;
use crate::building::geom::dot_degrees;
use crate::building::socket_def::SocketKind;
use crate::entity::bounds::{eyes_position, rotation_of};
use crate::entity::guards::visible_from;
use crate::entity::player::Player;
use crate::entity::{Networkable, Transform};
use crate::stability::Links;
use crate::truth::{Prefabs, Protections};

fn short_prefab_name(world: &World, e: Entity) -> String {
    let path = world
        .get::<Networkable>(e)
        .and_then(|n| world.resource::<Prefabs>().get(n.prefab_id))
        .map(|p| p.path.to_ascii_lowercase())
        .unwrap_or_default();
    let file = path.rsplit('/').next().unwrap_or_default();
    file.strip_suffix(".prefab").unwrap_or(file).to_owned()
}

/// port: DirectionProperties.CheckWeakpointRoof — no roof on a `NeighbourSocket` link.
#[crate::probe::hit]
fn check_weakpoint_roof(world: &mut World, e: Entity) -> bool {
    crate::stability::links::entity_links(world, e, true);
    let Some(links) = world.get::<Links>(e).cloned() else {
        return true;
    };
    for (i, link) in links.links.iter().enumerate() {
        if !matches!(links.def.sockets[i].kind, SocketKind::Neighbour) {
            continue;
        }
        for &(other, _) in &link.connections {
            let name = short_prefab_name(world, other);
            if world.get::<Block>(other).is_some() && (name == "roof" || name == "roof.triangle") {
                return false;
            }
        }
    }
    true
}

/// port: DirectionProperties.IsWeakspot — `tx` is the hit entity's transform (position, rotation).
#[crate::probe::hit]
fn is_weakspot(world: &mut World, e: Entity, d: &DirectionProp, info: &HitInfo) -> bool {
    if d.extents == Vec3::ZERO {
        return false;
    }
    let Some(initiator) = info.initiator.filter(|&p| world.get::<Player>(p).is_some()) else {
        return false;
    };
    let Some(pos) = world.get::<Transform>(e).map(|t| t.position.into()) else {
        return false;
    };
    let rot = rotation_of(world, e);
    let local = |p: Vec3| rot.rotate_inv(p - pos);
    let world_point = |p: Vec3| pos + rot.rotate(p);
    let b = local(info.point_start) - d.position;
    let forward = d.rotation.rotate(v3(0.0, 0.0, 1.0));
    let num = dot_degrees(forward, b);
    let target = local(info.hit_position_world);
    let bounds = Bounds {
        center: d.center,
        extents: d.extents,
    };
    let obb = Obb::new(d.position, Vec3::ONE, d.rotation, bounds);
    let eyes = eyes_position(world, initiator);
    let prefab = world.get::<Networkable>(e).map_or(0, |n| n.prefab_id);
    let weakpoints = world
        .get_resource::<CombatData>()
        .and_then(|c| c.weakpoints.get(&prefab).cloned())
        .unwrap_or_default();
    if !weakpoints.is_empty() {
        let mut seen = false;
        for w in weakpoints {
            if (!w.block_when_roof_attached || check_weakpoint_roof(world, e))
                && visible_from(world, e, eyes, world_point(w.position), f32::INFINITY)
            {
                seen = true;
                break;
            }
        }
        if !seen {
            return false;
        }
    } else if !visible_from(world, e, eyes, world_point(obb.position), f32::INFINITY) {
        return false;
    }
    num > 100.0 && obb.contains(target)
}

/// Any `propDirection` whose weak spot the hit comes through (BuildingBlock.Hurt's wallpaper side).
pub fn any_weakspot(world: &mut World, e: Entity, info: &HitInfo) -> bool {
    let prefab = world.get::<Networkable>(e).map_or(0, |n| n.prefab_id);
    let dirs = world.get_resource::<CombatData>().and_then(|c| c.directions.get(&prefab).cloned()).unwrap_or_default();
    dirs.iter().any(|d| is_weakspot(world, e, d, info))
}

/// The `propDirection` loop of BaseCombatEntity.Hurt (`PointStart` set): each direction's extra
/// protection scales the damage unless the hit comes through its weak spot.
pub fn scale(world: &mut World, e: Entity, info: &mut HitInfo) {
    let prefab = world.get::<Networkable>(e).map_or(0, |n| n.prefab_id);
    let dirs = world
        .get_resource::<CombatData>()
        .and_then(|c| c.directions.get(&prefab).cloned())
        .unwrap_or_default();
    for d in dirs {
        let Some(p) = world
            .resource::<Protections>()
            .get(&d.extra_protection)
            .copied()
        else {
            continue;
        };
        if !is_weakspot(world, e, &d, info) {
            super::protection::scale(&p.0, info);
        }
    }
}
