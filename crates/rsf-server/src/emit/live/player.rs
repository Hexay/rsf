use bevy_ecs::prelude::{Entity, World};
use rsf_physics::Vec3;

use crate::combat::hit::HitInfo;
use crate::emit::bind::{EcsCx, H};
use crate::emit::emitted as e;

/// port: BasePlayer.get_TimeSinceWoundedStarted — emitted
#[crate::probe::hit]
pub fn time_since_wounded_started(world: &World, player: Entity) -> f32 {
    e::emit_BasePlayer__get_TimeSinceWoundedStarted(&mut EcsCx::shared(world), H::Ent(player))
}

/// port: BasePlayer.ApplyWoundedStartTime — emitted
#[crate::probe::hit]
pub fn apply_wounded_start_time(world: &mut World, player: Entity) {
    e::emit_BasePlayer__ApplyWoundedStartTime(&mut EcsCx::new(world), H::Ent(player))
}

/// port: BasePlayer.WoundInsteadOfDying — emitted
#[crate::probe::hit]
pub fn wound_instead_of_dying(world: &mut World, player: Entity, info: &HitInfo) -> bool {
    let mut cx = EcsCx::new(world);
    let info = cx.hold_hit(info.clone());
    e::emit_BasePlayer__WoundInsteadOfDying(&mut cx, H::Ent(player), info)
}

/// port: BasePlayer.get_estimatedVelocity — emitted
#[crate::probe::hit]
pub fn estimated_velocity(world: &World, player: Entity) -> Vec3 {
    e::emit_BasePlayer__get_estimatedVelocity(&mut EcsCx::shared(world), H::Ent(player))
}

/// port: BasePlayer.get_estimatedSpeed — emitted
#[crate::probe::hit]
pub fn estimated_speed(world: &World, player: Entity) -> f32 {
    e::emit_BasePlayer__get_estimatedSpeed(&mut EcsCx::shared(world), H::Ent(player))
}

/// port: BasePlayer.get_estimatedSpeed2D — emitted
#[crate::probe::hit]
pub fn estimated_speed_2d(world: &World, player: Entity) -> f32 {
    e::emit_BasePlayer__get_estimatedSpeed2D(&mut EcsCx::shared(world), H::Ent(player))
}

/// port: BasePlayer.set_estimatedVelocity — emitted
#[crate::probe::hit]
pub fn set_estimated_velocity(world: &mut World, player: Entity, v: Vec3) {
    e::emit_BasePlayer__set_estimatedVelocity(&mut EcsCx::new(world), H::Ent(player), v)
}

/// port: BasePlayer.set_estimatedSpeed — emitted
#[crate::probe::hit]
pub fn set_estimated_speed(world: &mut World, player: Entity, v: f32) {
    e::emit_BasePlayer__set_estimatedSpeed(&mut EcsCx::new(world), H::Ent(player), v)
}

/// port: BasePlayer.set_estimatedSpeed2D — emitted
#[crate::probe::hit]
pub fn set_estimated_speed_2d(world: &mut World, player: Entity, v: f32) {
    e::emit_BasePlayer__set_estimatedSpeed2D(&mut EcsCx::new(world), H::Ent(player), v)
}

crate::probe::inventory::submit! {
    crate::watch::Field {
        path: "metabolism.owner",
        read: |w, e| w.get::<crate::entity::player::Player>(e).map(|_| crate::probe::V::ent(w, e)),
        set: None,
    }
}

/// port: PlayerMetabolism.UpdateWorkbenchFlags — emitted; the metabolism is the player's
/// `metabolism` part (`owner` by the field above)
#[crate::probe::hit]
pub fn update_workbench_flags(world: &mut World, player: Entity) {
    e::emit_PlayerMetabolism__UpdateWorkbenchFlags(&mut EcsCx::new(world), H::Part(player, "metabolism"))
}
