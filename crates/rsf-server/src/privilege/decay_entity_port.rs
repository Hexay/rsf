//! `DecayEntity` leftovers (DecayEntity.cs:78-84, 225-244, 271-299, 315-360, 448-455, 473-476,
//! 552-565, 731-739). Breadth pass: unwired.

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::{DecayEntity as ProtoDecay, Entity as ProtoEntity};

use super::decay::DecayState;
use super::defs::DecayDefs;
use crate::building::block::{Block, Decay, Placed, flags};
use crate::building::manager::BuildingManager;
use crate::config::ServerConfig;
use crate::entity::Networkable;
use crate::sim::SimTime;

fn decay_kind(world: &World, e: Entity) -> Option<super::defs::DecayKind> {
    let prefab = world.get::<Networkable>(e)?.prefab_id;
    world.get_resource::<DecayDefs>()?.get(prefab)?.decay
}

/// port: DecayEntity.get_IsDemolishSupported — `canBeDemolished` (BuildingBlock's override: always).
#[crate::probe::hit]
pub fn is_demolish_supported(world: &World, e: Entity) -> bool {
    world.get::<Block>(e).is_some() || world.get::<Placed>(e).is_some_and(|p| p.construction.can_be_demolished)
}

crate::probe::inventory::submit! {
    crate::watch::Field {
        path: "canBeDemolished",
        read: |w, e| w.get::<Placed>(e).map(|p| crate::probe::V::Bool(p.construction.can_be_demolished)),
        set: None,
    }
}

/// port: DecayEntity.BypassInsideDecayMultiplier — false on the base class.
#[crate::probe::hit]
pub fn bypass_inside_decay_multiplier() -> bool {
    false
}

/// port: DecayEntity.AllowOnCargoShip — false on the base class.
#[crate::probe::hit]
pub fn allow_on_cargo_ship() -> bool {
    false
}

/// port: DecayEntity.GetEntityDecayDuration — `decay.GetDecayDuration(this)`; `None` without a `Decay`
/// attribute (vanilla: NullReferenceException).
#[crate::probe::hit]
pub fn get_entity_decay_duration(world: &World, e: Entity) -> Option<f32> {
    let cv = &world.resource::<ServerConfig>().upkeep;
    decay_kind(world, e).map(|k| k.duration(cv, world.get::<Block>(e).map(|b| b.grade)))
}

/// port: DecayEntity.GetEntityDecayDelay — `decay.GetDecayDelay(this)`.
#[crate::probe::hit]
pub fn get_entity_decay_delay(world: &World, e: Entity) -> Option<f32> {
    let cv = &world.resource::<ServerConfig>().upkeep;
    decay_kind(world, e).map(|k| k.delay(cv, world.get::<Block>(e).map(|b| b.grade)))
}

/// port: DecayEntity.StartBeingDemolishable — `Reserved2` on (network update), and
/// `Invoke(StopBeingDemolishable, demolish_seconds)` (`block::placed_timers` runs it).
#[crate::probe::hit]
pub fn start_being_demolishable(world: &mut World, e: Entity) {
    crate::base::flags::set(world, e, flags::DEMOLISH, true);
    let at = world.resource::<SimTime>().seconds() + world.resource::<ServerConfig>().decay.demolish_seconds as f32;
    if let Some(mut p) = world.get_mut::<Placed>(e) {
        p.stop_demolishable_at = Some(at);
    }
    crate::building::block::invoke_stops(world, e);
}

/// port: DecayEntity.Save — after `base.Save`: `decayEntity.buildingID`, and on disk the two timers.
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, msg: &mut ProtoEntity, for_disk: bool) {
    let mut d = ProtoDecay { building_id: world.get::<Decay>(e).map_or(0, |d| d.building_id), ..Default::default() };
    if for_disk && let Some(s) = world.get::<DecayState>(e) {
        d.decay_timer = s.decay_timer;
        d.upkeep_timer = s.upkeep_timer;
    }
    msg.decay_entity = Some(Box::new(d));
}

/// port: DecayEntity.ResetState — `base.ResetState()`, then no building, decay timer 0.
#[crate::probe::hit]
pub fn reset_state(world: &mut World, e: Entity) {
    crate::combat::health_port::reset_state(world, e);
    if let Some(mut d) = world.get_mut::<Decay>(e) {
        d.building_id = 0;
    }
    if let Some(mut s) = world.get_mut::<DecayState>(e) {
        s.decay_timer = 0.0;
    }
}

/// port: DecayEntity.GetBuilding — `BuildingManager.server.GetBuilding(buildingID)`: the id when
/// that building exists.
#[crate::probe::hit]
pub fn get_building(world: &World, e: Entity) -> Option<u32> {
    let id = world.get::<Decay>(e)?.building_id;
    world.get_resource::<BuildingManager>()?.buildings.contains_key(&id).then_some(id)
}

/// port: DecayEntity.GetPrivilege — the building's dominating cupboard (blocks' `CanReturnEmpty
/// BuildingPrivilege`: even none), else with `use_fallback_vis_entities` the nearest by bounds.
/// TODO(exact): the parent boat's `VehiclePrivilege` and boat-building stations' steering wheel.
#[crate::probe::hit]
pub fn get_privilege(world: &World, e: Entity, use_fallback_vis_entities: bool) -> Option<Entity> {
    if let Some(b) = get_building(world, e) {
        let d = super::lookup::dominating(world, b);
        if d.is_some() || world.get::<Block>(e).is_some() {
            return d;
        }
    }
    if !use_fallback_vis_entities {
        return None;
    }
    let obb = crate::entity::bounds::world_bounds(world, e)?;
    super::lookup::privilege_at(world, &obb, None)
}

/// port: DecayEntity.PostInitShared — after `base.PostInitShared()`: `QueueNavmeshRebuild`
/// (`npc::navbuild::hooks::on_spawn` is the live hook).
#[crate::probe::hit]
pub fn post_init_shared(world: &mut World, e: Entity) {
    crate::emit::live::hooks::post_init_shared(world, e);
    let mut dw: bevy_ecs::world::DeferredWorld = world.into();
    crate::npc::navbuild::hooks::on_spawn(&mut dw, e);
}

/// port: DecayEntity.ShouldUseCastNoClipChecks — placed within the last 5 s (`Time.time`).
#[crate::probe::hit]
pub fn should_use_cast_no_clip_checks(world: &World, e: Entity, time: f32) -> bool {
    world.get::<Decay>(e).is_some_and(|d| time - d.time_placed <= 5.0)
}

/// port: DecayEntity.ForceDeployableSetParent — the parent's answer; false unparented.
/// `parent_answer` is the parent's virtual `ForceDeployableSetParent`.
#[crate::probe::hit]
pub fn force_deployable_set_parent(world: &World, e: Entity, parent_answer: impl Fn(Entity) -> bool) -> bool {
    crate::entity::bounds::parent_entity(world, e).is_some_and(parent_answer)
}

fn is_decay_entity(w: &World, e: Entity) -> bool {
    w.get::<Networkable>(e)
        .and_then(|n| w.get_resource::<crate::truth::Prefabs>()?.get(n.prefab_id))
        .is_some_and(|p| p.is("DecayEntity"))
}

// a DecayEntity without ours' parts has vanilla's defaults (no building, timer 0)
crate::probe::inventory::submit! {
    crate::watch::Field {
        path: "buildingID",
        read: |w, e| is_decay_entity(w, e).then(|| crate::probe::V::from(u64::from(w.get::<Decay>(e).map_or(0, |d| d.building_id)))),
        set: None,
    }
}

crate::probe::inventory::submit! {
    crate::watch::Field {
        path: "decayTimer",
        read: |w, e| is_decay_entity(w, e).then(|| crate::probe::V::from(w.get::<DecayState>(e).map_or(0.0, |s| s.decay_timer))),
        set: None,
    }
}

crate::probe::inventory::submit! {
    crate::watch::Field {
        path: "upkeepTimer",
        read: |w, e| is_decay_entity(w, e).then(|| crate::probe::V::from(w.get::<DecayState>(e).map_or(0.0, |s| s.upkeep_timer))),
        set: None,
    }
}
