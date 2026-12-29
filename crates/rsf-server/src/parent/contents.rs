//! `TrainCar.platformParentTrigger.entityContents`: the players whose `Player::parent_triggers` hold
//! that trigger. Gotcha: being inside is not being parented (`ShouldParent` may refuse).

use bevy_ecs::prelude::*;
use serde_json::Value as Json;

use super::trigger::{Contact, triggers};
use crate::entity::Networkable;
use crate::entity::net_cached::with_query;
use crate::entity::player::{Player, flags};
use crate::probe::V;
use crate::truth::Prefabs;

/// The serialized reference's target (fieldposes.json) as an index into the car's parenting
/// triggers; its ladder volumes are others.
fn platform_trigger(world: &World, car: Entity) -> Option<usize> {
    let prefab = world.get::<Networkable>(car)?.prefab_id;
    let field = world.resource::<Prefabs>().field_poses.get(prefab, "platformParentTrigger")?;
    triggers(world, car).iter().position(|t| t.path == field.path)
}

fn holds(p: &Player, host: Entity, trigger: usize) -> bool {
    p.parent_triggers.inside.iter().any(|c| c.host == host && c.trigger == trigger)
}

/// Whether the contents hold a `ToPlayer()`, parented or not. An NPCPlayer never enters them
/// (`TriggerParent.OnEntityEnter`, `ParentNPCPlayers` off) and has no [`Player`] here. A sleeper is out: StartSleeping's
/// `RemovePlayerRigidbody` empties its triggers and vanilla's were still empty 10 frames on (veh-traindecay, car `slp`).
/// TODO(exact): `parent_triggers` itself still holds sleepers; whether a moving or dynamic host re-enters them isn't settled
pub(crate) fn platform_has_player(world: &mut World, car: Entity) -> bool {
    let Some(i) = platform_trigger(world, car) else { return false };
    with_query::<&Player, (), _>(world, |q, world| q.iter(world).any(|p| !p.has(flags::SLEEPING) && holds(p, car, i)))
}

/// By net id (vanilla's set order is not modelled); null when empty (`TriggerBase.OnEmpty`).
fn read_platform(world: &World, car: Entity) -> Option<V> {
    let i = platform_trigger(world, car)?;
    let mut ids: Vec<u64> = world.try_query::<(&Networkable, &Player)>()?.iter(world).filter(|(_, p)| holds(p, car, i)).map(|(n, _)| n.id.0).collect();
    ids.sort_unstable();
    Some(if ids.is_empty() { V::Null } else { V::Json(Json::Array(ids.into_iter().map(|id| V::Id(id).json()).collect())) })
}

fn set_platform(world: &mut World, car: Entity, v: &Json) -> Result<(), String> {
    let i = platform_trigger(world, car).ok_or("no platformParentTrigger")?;
    let ids = if v.is_null() { &[][..] } else { v.as_array().ok_or_else(|| format!("entityContents: not a list: {v}"))? };
    let inside = ids.iter().map(|id| crate::vector::net_entity(world, id)?.ok_or_else(|| "entityContents: null".to_owned())).collect::<Result<Vec<_>, _>>()?;
    let last_pos = super::moved::last_trigger_pos(world, car, i);
    let mut players = world.query::<(Entity, &mut Player)>();
    for (e, mut p) in players.iter_mut(world) {
        p.parent_triggers.inside.retain(|c| !(c.host == car && c.trigger == i));
        if inside.contains(&e) {
            p.parent_triggers.inside.push(Contact { host: car, trigger: i, left: None, entered: 0.0, last_pos });
        }
    }
    Ok(())
}

crate::probe::inventory::submit! {
    crate::watch::Field { path: "platformParentTrigger.entityContents", read: read_platform, set: Some(set_platform) }
}
