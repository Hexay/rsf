use bevy_ecs::prelude::{Entity, World};
use rsf_physics::Vec3;

use crate::emit::bind::{EcsCx, H};
use crate::emit::emitted as e;

/// port: IOEntity.IsPowered — emitted; SamSite's override is `deployable::sam::scan::is_powered`
#[crate::probe::hit]
pub fn io_is_powered(world: &World, io: Entity) -> bool {
    e::emit_IOEntity__IsPowered(&mut EcsCx::shared(world), H::Ent(io))
}

/// port: Elevator.get_IsTop — emitted
#[crate::probe::hit]
pub fn elevator_is_top(world: &World, elevator: Entity) -> bool {
    e::emit_Elevator__get_IsTop(&mut EcsCx::shared(world), H::Ent(elevator))
}

/// port: RidableHorse.get_IsForSale — emitted
#[crate::probe::hit]
pub fn horse_is_for_sale(world: &World, horse: Entity) -> bool {
    e::emit_RidableHorse__get_IsForSale(&mut EcsCx::shared(world), H::Ent(horse))
}

/// port: RidableHorse.get_HasDoubleSaddle — emitted
#[crate::probe::hit]
pub fn horse_has_double_saddle(world: &World, horse: Entity) -> bool {
    e::emit_RidableHorse__get_HasDoubleSaddle(&mut EcsCx::shared(world), H::Ent(horse))
}

/// port: RidableHorse.get_IsLeading — emitted
#[crate::probe::hit]
pub fn horse_is_leading(world: &World, horse: Entity) -> bool {
    e::emit_RidableHorse__get_IsLeading(&mut EcsCx::shared(world), H::Ent(horse))
}

/// port: OvergrazedArea.get_Radius — emitted; `Livestock.overgrazedAreaRadius`, so no `this`
#[crate::probe::hit]
pub fn overgrazed_radius(world: &World) -> f32 {
    e::emit_OvergrazedArea__get_Radius(&mut EcsCx::shared(world), H::Null)
}

/// port: OvergrazedArea.get_DurationMinutes — emitted; `Livestock.overgrazedAreaCooldownMinutes`, so no `this`
#[crate::probe::hit]
pub fn overgrazed_duration_minutes(world: &World) -> f32 {
    e::emit_OvergrazedArea__get_DurationMinutes(&mut EcsCx::shared(world), H::Null)
}

/// port: NPCVendingMachine.get_CurrentEraRestriction — emitted (`EraRestriction` as its int)
#[crate::probe::hit]
pub fn npc_vending_current_era_restriction(world: &World, machine: Entity) -> i32 {
    e::emit_NPCVendingMachine__get_CurrentEraRestriction(&mut EcsCx::shared(world), H::Ent(machine))
}

/// port: World.get_Procedural — emitted
#[crate::probe::hit]
pub fn world_procedural(world: &World) -> bool {
    e::emit_World__get_Procedural(&mut EcsCx::shared(world))
}

/// port: NPCMissionProvider.ProviderID — emitted (the provider's own net id)
#[crate::probe::hit]
pub fn mission_provider_id(world: &World, provider: Entity) -> Option<Entity> {
    match e::emit_NPCMissionProvider__ProviderID(&mut EcsCx::shared(world), H::Ent(provider)) {
        H::Ent(x) => Some(x),
        _ => None,
    }
}

/// port: NPCMissionProvider.ProviderPosition — emitted
#[crate::probe::hit]
pub fn mission_provider_position(world: &World, provider: Entity) -> Vec3 {
    e::emit_NPCMissionProvider__ProviderPosition(&mut EcsCx::shared(world), H::Ent(provider))
}

/// port: NPCSimpleMissionProvider.ProviderID — emitted
#[crate::probe::hit]
pub fn simple_mission_provider_id(world: &World, provider: Entity) -> Option<Entity> {
    match e::emit_NPCSimpleMissionProvider__ProviderID(&mut EcsCx::shared(world), H::Ent(provider)) {
        H::Ent(x) => Some(x),
        _ => None,
    }
}

/// port: NPCSimpleMissionProvider.ProviderPosition — emitted
#[crate::probe::hit]
pub fn simple_mission_provider_position(world: &World, provider: Entity) -> Vec3 {
    e::emit_NPCSimpleMissionProvider__ProviderPosition(&mut EcsCx::shared(world), H::Ent(provider))
}

/// port: BasePlayer.GetRadius — emitted
#[crate::probe::hit]
pub fn player_radius(world: &World) -> f32 {
    e::emit_BasePlayer__GetRadius(&mut EcsCx::shared(world))
}

/// port: BaseGameMode.TryGetActiveGameMode — emitted; `game_mode` is vanilla's `out` param
#[crate::probe::hit]
pub fn try_get_active_game_mode(world: &World, serverside: bool, game_mode: &mut Option<Entity>) -> bool {
    let mut out = H::Null;
    let found = e::emit_BaseGameMode__TryGetActiveGameMode(&mut EcsCx::shared(world), serverside, &mut out);
    *game_mode = match out {
        H::Ent(g) => Some(g),
        _ => None,
    };
    found
}
