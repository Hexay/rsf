//! The `PostMapEntitySpawn` overrides of a fresh world's map entities besides IOEntity's `Init`
//! (`io::map_wires`): ElevatorStatic's lift and the static MicrophoneStand's IO child.

use bevy_ecs::prelude::*;
use rsf_physics::{Vec3, v3};

use super::{Networkable, Transform};
use crate::base::flags::RESERVED1;
use crate::deployable::ctx;

fn pos(world: &World, e: Entity) -> Vec3 {
    world.get::<Transform>(e).map_or(Vec3::ZERO, |t| t.position.into())
}

/// port: ElevatorStatic.Spawn — not loading a save: `UpdateFloorPositions` on each placed one
/// (a no-op below the top).
#[crate::probe::hit]
pub fn update_floor_positions(world: &mut World, placed: &[Entity]) {
    for &e in placed {
        if ctx::is(world, e, "ElevatorStatic") {
            crate::deployable::elevator::statics::update_floor_positions(world, e);
        }
    }
}

/// port: ElevatorStatic.PostMapEntitySpawn — `UpdateChildEntities(IsTop)`: the top floor's lift.
#[crate::probe::hit]
pub fn elevator_static(world: &mut World, e: Entity) {
    if ctx::is(world, e, "ElevatorStatic") {
        let top = ctx::has(world, e, RESERVED1);
        crate::deployable::elevator::update_child_entities(world, e, top);
    }
}

/// `IOSpawnPoint`'s local position in microphonestand.deployed.static (vanilla's IO child spawns
/// 0.02 m above the stand).
const IO_SPAWN_POINT: Vec3 = v3(0.0, 0.02, 0.0);

/// port: MicrophoneStand.PostMapEntitySpawn (`IsStatic`) — SpawnChildEntity: its IO sub-entity
/// parented on it. The speakers it chains are [`crate::io::map_wires`]'s.
#[crate::probe::hit]
pub fn microphone_stand(world: &mut World, e: Entity) -> Option<Entity> {
    let p = ctx::prefab(world, e).filter(|p| p.is("MicrophoneStand"))?;
    let fields = p.io.clone()?;
    if !fields.get("IsStatic").and_then(|v| v.as_bool()).unwrap_or(false) {
        return None;
    }
    let path = fields.get("IOSubEntity")?.as_str()?.to_ascii_lowercase();
    let prefab = world.resource::<crate::truth::Prefabs>().id_of(&path)?;
    let rot = super::bounds::rotation_of(world, e);
    let at = pos(world, e) + crate::building::geom::rot(rot, IO_SPAWN_POINT);
    let stored = super::bounds::StoredRotation::new(rot);
    let child = super::spawn::create_entity_scaled(world, prefab, at.into(), stored.euler, crate::math::Vec3::new(1.0, 1.0, 1.0), stored)?;
    crate::children::parenting::set_parent(world, child, Some(e), 0, true, false);
    tracing::debug!("map microphone stand {:?}: IO child {:?}", world.get::<Networkable>(e).map(|n| n.id), world.get::<Networkable>(child).map(|n| n.id));
    Some(child)
}
