use bevy_ecs::prelude::{Entity, World};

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

/// port: BasePlayer.GetRadius — emitted
#[crate::probe::hit]
pub fn player_radius(world: &World) -> f32 {
    e::emit_BasePlayer__GetRadius(&mut EcsCx::shared(world))
}
