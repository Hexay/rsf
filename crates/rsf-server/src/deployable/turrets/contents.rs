//! Gun trap prefab geometry and its `TargetTrigger.entityContents`: the players whose collider
//! overlaps the trap's instantiated trigger collider (layer 18, interest mask Player_Server).
//! Locals from data/scenarios/turret-geom.txt (vanilla capture, research/deploy-handover.md).

use bevy_ecs::prelude::*;
use rsf_deploy::turrets::Occupant;
use rsf_physics::{Geom, TriggerRef, Vec3 as PVec3, Volume};

use crate::entity::colliders::{EntityColliders, EntityTriggers};
use crate::entity::player::Player;
use crate::physics::Physics;

/// `eyeTransform.localPosition`
const GUN_TRAP_EYE: [f32; 3] = [0.0, 0.914, 0.0];
/// A flame turret's `eyeTransform.localPosition`.
const FLAME_EYE: [f32; 3] = [0.0, 0.971, 0.0];
/// `muzzlePos.localPosition` (`localRotation` identity).
const GUN_TRAP_MUZZLE: [f32; 3] = [0.0, 0.906, 0.652];
/// `TargetTrigger.gameObject.layer`
const TRIGGER_LAYER: u8 = 18;

fn local_to_world(world: &World, e: Entity, local: [f32; 3]) -> PVec3 {
    let at = crate::entity::bounds::position(world, e).unwrap_or_default();
    let rot = crate::entity::bounds::rotation_of(world, e);
    at + rot.rotate(rsf_physics::v3(local[0], local[1], local[2]))
}

/// `eyeTransform.position` (a flame turret's: `GetEyePosition`).
pub fn eye(world: &World, e: Entity) -> PVec3 {
    let local = if super::flame::is_flame(world, e) { FLAME_EYE } else { GUN_TRAP_EYE };
    local_to_world(world, e, local)
}

/// `muzzlePos` (position, forward).
pub fn muzzle(world: &World, e: Entity) -> (PVec3, PVec3) {
    let rot = crate::entity::bounds::rotation_of(world, e);
    (local_to_world(world, e, GUN_TRAP_MUZZLE), rot.rotate(rsf_physics::v3(0.0, 0.0, 1.0)))
}

/// A Player_Server capsule (players and NPC players alike) as an overlap volume.
fn volume(world: &World, phys: &Physics, p: Entity) -> Option<Volume> {
    let h = *world.get::<EntityColliders>(p)?.0.first()?;
    let c = phys.world.dynamic(h)?;
    match c.geom {
        Geom::Capsule { a, b, radius, .. } if c.layer == rsf_physics::layers::layer::PLAYER_SERVER => Some(Volume::Capsule { a, b, radius }),
        _ => None,
    }
}

/// The players a `TargetTrigger` held at the last physics step (OnTriggerEnter/Exit), net ids.
#[derive(Component, Debug, Clone, Default)]
pub struct TargetContents(Vec<u64>);

/// port: TriggerBase.OnEntityEnter — a turret's `TargetTrigger` at each physics step (vanilla's
/// 1/16 s step: a player spawned between steps enters at the next one).
/// port: TriggerBase.OnEntityLeave
#[crate::probe::hit]
pub fn step(world: &mut World) {
    if !crate::vehicle::hurt::physics_stepped(world) {
        return;
    }
    let hosts: Vec<Entity> = world.query_filtered::<Entity, With<TargetContents>>().iter(world).collect();
    for e in hosts {
        let ids = overlapping(world, e).unwrap_or_default().into_iter().map(|(id, _)| id).collect();
        world.entity_mut(e).insert(TargetContents(ids));
    }
}

/// The players whose collider overlaps `e`'s trigger now, in net id order.
fn overlapping(world: &mut World, e: Entity) -> Option<Vec<(u64, Entity)>> {
    let phys = world.get_resource::<Physics>()?.clone();
    let triggers: Vec<_> = world
        .get::<EntityTriggers>(e)?
        .0
        .iter()
        .filter_map(|&h| phys.world.trigger(TriggerRef::Dynamic(h)))
        .filter(|c| c.layer == TRIGGER_LAYER)
        .collect();
    let mut players: Vec<(u64, Entity)> = world
        .query_filtered::<(Entity, &crate::entity::Networkable), Or<(With<Player>, With<crate::npc::Npc>)>>()
        .iter(world)
        .map(|(p, n)| (n.id.0, p))
        .collect();
    players.sort_unstable();
    Some(players.into_iter().filter(|&(_, p)| volume(world, &phys, p).is_some_and(|v| triggers.iter().any(|t| t.geom.overlaps(&v)))).collect())
}

/// `trigger.entityContents`, in net id order (vanilla's HashSet order is not modelled): the last
/// step's, less those whose collider is gone since (a death's `OnTriggerExit` is immediate).
pub fn trigger_contents(world: &mut World, e: Entity) -> Option<Vec<Option<Occupant>>> {
    let ids = world.get::<TargetContents>(e)?.0.clone();
    let inside = ids
        .into_iter()
        .filter_map(|id| crate::farming::entity_of(world, id).map(|p| (id, p)))
        // OnDied's DisablePlayerCollider → RemoveFromTriggers: an NPC keeps ours' colliders to its corpse
        .filter(|&(_, p)| world.get::<EntityColliders>(p).is_some() && !crate::combat::state::is_dead(world, p));
    let out = inside
        .map(|(id, p)| {
            let pos = crate::entity::bounds::position(world, p).unwrap_or_default();
            let eyes = crate::entity::player_eyes::eyes_position(world, p);
            Some(Occupant {
                id,
                sleeping: crate::entity::player_flags::is_sleeping(world, p),
                alive: crate::clocks::sentry::scan::alive(world, p),
                pos: [pos.x, pos.y, pos.z],
                eyes: [eyes.x, eyes.y, eyes.z],
            })
        })
        .collect();
    Some(out)
}
