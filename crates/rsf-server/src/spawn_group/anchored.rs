//! Spawn groups riding an entity (the cargo ship's layout `NPCSpawner`s, docs/server/EVENTS.md
//! § Cargo ship): their points sit on pose chains under the anchor and are placed from its pose
//! when they spawn; a spawn is parented to the anchor keeping its world pose (the anchor's
//! `TriggerParent`, taken as entered at once).

use bevy_ecs::prelude::*;
use rsf_physics::{Quat as PQuat, QueryFilter, Vec3 as PVec3, v3};

use super::data::Point;
use super::{Group, GroupSender, Live, SpawnGroups, action, tick};
use crate::entity::invoke_handler::InvokeHandler;
use crate::math::Vec3;
use crate::math::unity::transform::{Local, inverse_transform_point, local, local_for_world, store, world_position, world_rotation};
use crate::math::unity::{look_rotation, rotate};
use crate::rand;
use crate::spawn::quat::Quat;
use crate::weapons::world_object::Parented;

pub(crate) use super::data::group as parse;

#[crate::probe::hit]
/// port: SpawnGroup.Awake of the anchor's groups as they activate (`RefreshActiveLayout`): the
/// timed ones' `LocalClock.Add`, `Invoke(SpawnInitial, 1)` for a forced one. Temporary groups
/// only (SpawnHandler never ticks them). TODO: the Tier topology check (the ship's are all-tier).
pub fn awake(world: &mut World, anchor: Entity, groups: Vec<Group>) -> Vec<usize> {
    world.init_resource::<SpawnGroups>();
    let mut out = Vec::new();
    for g in groups {
        let mut clock = None;
        if g.respawn_max != f32::INFINITY {
            let (delta, variance) = ((g.respawn_max + g.respawn_min) * 0.5, (g.respawn_max - g.respawn_min) * 0.5);
            let time = crate::determinism::start::time(world) + delta + rand::unpinned_range(world, "LocalClock.Add", -variance, variance);
            clock = Some(tick::Clock { time, delta, variance });
        }
        let method = if g.type_name == "NPCSpawner" { "NPCSpawner.SpawnInitial" } else { "SpawnGroup.SpawnInitial" };
        let force = g.force_initial;
        let mut s = world.resource_mut::<SpawnGroups>();
        s.live.push(Live { clock, anchor: Some(anchor), ..Live::new(g) });
        let i = s.live.len() - 1;
        out.push(i);
        if force {
            let sender = world.spawn(GroupSender(i)).id();
            if let Some(mut h) = world.get_resource_mut::<InvokeHandler>() {
                h.queue_add(action(sender, method, 1.0, -1.0, 0.0));
            }
        }
    }
    out
}

fn anchor_root(world: &World, anchor: Entity) -> Option<Local> {
    let pos: PVec3 = crate::entity::bounds::position(world, anchor)?;
    Some(local(pos, crate::entity::bounds::rotation_of(world, anchor)))
}

#[crate::probe::hit]
/// port: GenericSpawnPoint.GetLocation on the anchor (`transform.rotation` as read, not stored),
/// DropToGround's ground ray with Unity's LookRotation. TODO: randomRot, the terrain clamp
/// (TerrainCollision.GetIgnore; the ship is at sea).
pub(super) fn location(world: &World, anchor: Entity, p: &Point) -> Option<(Vec3, Quat)> {
    let chain: Vec<Local> = std::iter::once(anchor_root(world, anchor)?).chain(p.chain.iter().copied()).collect();
    let (mut pos, mut rot) = (world_position(&chain), world_rotation(&chain));
    if p.drop_to_ground {
        let phys = world.resource::<crate::physics::Physics>();
        let origin = v3(pos.x, pos.y + 0.25, pos.z);
        if let Some(hit) = phys.world.raycast(origin, v3(0.0, -1.0, 0.0), 20.25, &QueryFilter::mask(super::spawn::GROUND_MASK)) {
            trace_ground_hit(phys, origin, &hit);
            pos = hit.point;
            rot = look_rotation(rotate(rot, v3(0.0, 0.0, 1.0)), hit.normal);
        }
    }
    Some((pos.into(), Quat { x: rot.x, y: rot.y, z: rot.z, w: rot.w }))
}

/// Debug: the collider a DropToGround ray hit.
pub(super) fn trace_ground_hit(phys: &crate::physics::Physics, origin: rsf_physics::Vec3, hit: &rsf_physics::Hit) {
    if !tracing::enabled!(target: "rsf_server::spawn_group", tracing::Level::DEBUG) {
        return;
    }
    let geom = match hit.collider {
        rsf_physics::ColliderRef::Dynamic(h) => phys.world.dynamic(h).map(|c| format!("{:?}", c.geom).chars().take(160).collect::<String>()),
        rsf_physics::ColliderRef::Static(i) => phys.world.static_collider(i).map(|c| format!("{:?}", c.geom).chars().take(160).collect::<String>()),
        _ => None,
    };
    tracing::debug!(target: "rsf_server::spawn_group", "ground drop {origin:?} hit {:?} owner {} layer {:?} tri {:?} {geom:?}", hit.point, hit.owner, hit.layer, hit.triangle);
}

/// The anchor's colliders where it stands now (the ship's move them with it; ours only here).
pub(super) fn place_colliders(world: &mut World, anchor: Entity) {
    crate::entity::colliders::move_colliders(world, anchor);
}

/// A spawn waiting for the anchor's trigger: its world pose as created (stored).
#[derive(Component, Debug, Clone, Copy)]
pub struct PendingParent {
    anchor: Entity,
    pos: PVec3,
    rot: PQuat,
}

/// The spawn enters the anchor's trigger at the next physics step ([`enter_triggers`]).
pub(super) fn parent(world: &mut World, anchor: Entity, e: Entity, pos: Vec3, rot: Quat) {
    let rot = store(PQuat { x: rot.x, y: rot.y, z: rot.z, w: rot.w });
    world.entity_mut(e).insert(PendingParent { anchor, pos: pos.into(), rot });
}

#[crate::probe::hit]
/// port: TriggerParent.OnEntityEnter → Parent → `SetParent(anchor, worldPositionStays: true)`,
/// in the physics step after the anchors' FixedUpdate moved them (call it there).
pub fn enter_triggers(world: &mut World) {
    let pending: Vec<(Entity, PendingParent)> = world.query::<(Entity, &PendingParent)>().iter(world).map(|(e, p)| (e, *p)).collect();
    for (e, p) in pending {
        world.entity_mut(e).remove::<PendingParent>();
        let Some(root) = anchor_root(world, p.anchor) else { continue };
        let local_pos = inverse_transform_point(&[root], p.pos);
        let local_rot = local_for_world(&[root, local(local_pos, p.rot)], p.rot);
        world.entity_mut(e).insert(Parented { parent: p.anchor, bone: 0, local_pos, local_rot });
    }
}
