//! An entity's world-space pose and bounds: `transform.rotation`, `lossyScale`,
//! `WorldSpaceBounds` and the distance helpers vanilla's RPC guards and validation measure with.

use bevy_ecs::prelude::*;
use rsf_physics::math::unity::euler;
use rsf_physics::vanilla::Obb;
use rsf_physics::{Quat, Vec3 as PVec3};

use super::player::Player;
use super::saved::Restored;
use super::{Networkable, Transform};
use crate::truth::Prefabs;

/// `transform.rotation`: a player's is its yaw alone (view angles are not its rotation).
pub fn rotation_of(world: &World, e: Entity) -> Quat {
    if let Some(p) = world.get::<Player>(e) {
        return euler(0.0, p.transform_yaw, 0.0);
    }
    world.get::<Transform>(e).map_or(Quat::IDENTITY, |t| {
        euler(t.rotation.x, t.rotation.y, t.rotation.z)
    })
}

/// `transform.localScale` set at spawn (ResourceEntity/BushEntity `InitShared`: the decor scale);
/// not networked (`networkEntityScale` is off for them).
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct EntityScale(pub PVec3);

/// `transform.lossyScale` of a root entity: its spawn scale, the saved `baseEntity.scale`, else one.
pub fn scale_of(world: &World, e: Entity) -> PVec3 {
    if let Some(EntityScale(s)) = world.get::<EntityScale>(e) {
        return *s;
    }
    world
        .get::<Restored>(e)
        .and_then(|r| r.0.base_entity.as_deref())
        .map(|b| b.scale.clone())
        .filter(|s| s.x != 0.0 || s.y != 0.0 || s.z != 0.0)
        .map_or(PVec3::ONE, |s| rsf_physics::v3(s.x, s.y, s.z))
}

/// port: BaseEntity.WorldSpaceBounds — `OBB(position, lossyScale, rotation, bounds)`; `None`
/// for a prefab the truth dump has no bounds for.
pub fn world_bounds(world: &World, e: Entity) -> Option<Obb> {
    let net = world.get::<Networkable>(e)?;
    world.get::<Transform>(e)?;
    let b = world.resource::<Prefabs>().get(net.prefab_id)?.bounds?;
    let (pos, rot) = world_frame(world, e);
    Some(Obb::new(pos, scale_of(world, e), rot, b))
}

/// The entity's parent: a slot or spawned child's, else the one its save record names.
pub fn parent_entity(world: &World, e: Entity) -> Option<Entity> {
    let id = world.get::<crate::base::slots::Child>(e).map(|c| c.parent).or_else(|| {
        world
            .get::<Restored>(e)
            .and_then(|r| r.0.parent.as_deref())
            .map(|p| super::NetId(p.uid.0))
            .filter(|p| p.0 != 0)
    })?;
    world.resource::<super::NetIndex>().0.get(&id).copied()
}

/// `transform.position` / `rotation` in world space: a parented entity's `Transform` is local to
/// its parent. Gotcha: a slot child's bone is not modelled; it sits at the parent's root frame.
pub fn world_frame(world: &World, e: Entity) -> (PVec3, Quat) {
    let local: PVec3 = world.get::<Transform>(e).map_or(PVec3::ZERO, |t| t.position.into());
    let rot = rotation_of(world, e);
    let mut frame = (local, rot);
    let mut at = e;
    for _ in 0..8 {
        let Some(p) = parent_entity(world, at).filter(|&p| p != at && world.get::<Transform>(p).is_some()) else { break };
        let (pp, pq): (PVec3, Quat) = (world.get::<Transform>(p).map_or(PVec3::ZERO, |t| t.position.into()), rotation_of(world, p));
        frame = (pp + pq.rotate(frame.0), pq.mul_native(frame.1));
        at = p;
    }
    frame
}

/// port: BaseEntity.Distance(Vector3) — to the closest point of the world bounds.
pub fn distance(world: &World, e: Entity, p: PVec3) -> f32 {
    match world_bounds(world, e) {
        Some(obb) => obb.distance(p),
        None => {
            position(world, e).map_or(f32::MAX, |c| crate::entity::tick_history::magnitude(p - c))
        }
    }
}

/// port: BaseEntity.ClosestPoint(Vector3)
pub fn closest_point(world: &World, e: Entity, p: PVec3) -> PVec3 {
    match world_bounds(world, e) {
        Some(obb) => obb.closest_point(p),
        None => position(world, e).unwrap_or(p),
    }
}

/// port: BaseEntity.CenterPoint — the world bounds' centre.
pub fn center_point(world: &World, e: Entity) -> PVec3 {
    world_bounds(world, e)
        .map(|o| o.position)
        .or_else(|| position(world, e))
        .unwrap_or_default()
}

/// port: BaseEntity.AntiHackPadding — the overrides of the types M2 simulates.
pub fn antihack_padding(world: &World, e: Entity) -> f32 {
    if let Some(p) = world.get::<Player>(e) {
        // port: BasePlayer.AntiHackPadding (no mounts yet)
        return if p.has(super::player::flags::SLEEPING) {
            0.6
        } else {
            0.1
        };
    }
    let is = |t: &str| {
        world
            .get::<Networkable>(e)
            .and_then(|n| world.resource::<Prefabs>().get(n.prefab_id))
            .is_some_and(|p| p.is(t))
    };
    if is("ResourceEntity") || is("BaseChair") || is("BuildingBlock") {
        1.0
    } else if is("Door") || is("BaseLock") {
        2.0
    } else {
        0.1
    }
}

/// port: BaseEntity.AntiHackVelocity / BasePlayer.AntiHackVelocity (`GetMaxSpeed`: running,
/// no clothing or modifiers; 0 asleep). Static entities: 0.
pub fn antihack_velocity(world: &World, e: Entity) -> f32 {
    match world.get::<Player>(e) {
        Some(p) if p.has(super::player::flags::SLEEPING) => 0.0,
        Some(_) => 5.5,
        None => 0.0,
    }
}

/// `PlayerEyes.position` (unmounted): `pos + rotation × (EyeOffset + viewOffset)`, the view
/// offset lerped to `DuckOffset` by the model's ducking.
pub fn eyes_position(world: &World, player: Entity) -> PVec3 {
    let duck = world
        .get::<Player>(player)
        .map_or(0.0, |p| p.model_state.ducking);
    let y = 1.5 + -0.6 * duck;
    let pos = position(world, player).unwrap_or_default();
    pos + rotation_of(world, player).rotate(rsf_physics::v3(0.0, y, 0.0))
}

/// `PlayerEyes.center`: `pos + up × lerp(0.9, 0.55, ducking)` (`BasePlayer.GetOffset`).
pub fn eyes_center(world: &World, player: Entity) -> PVec3 {
    let duck = world
        .get::<Player>(player)
        .map_or(0.0, |p| p.model_state.ducking);
    let y = 0.9 + (0.55 - 0.9) * duck;
    let pos = position(world, player).unwrap_or_default();
    pos + rotation_of(world, player).rotate(rsf_physics::v3(0.0, y, 0.0))
}

pub fn position(world: &World, e: Entity) -> Option<PVec3> {
    world.get::<Transform>(e).map(|t| t.position.into())
}
