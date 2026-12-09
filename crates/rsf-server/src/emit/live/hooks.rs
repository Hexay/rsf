//! Empty base virtuals the hand ports' overrides and dispatchers call (`base.X()`).

use bevy_ecs::prelude::{Entity, World};

use crate::emit::bind::{EcsCx, H};
use crate::emit::emitted as e;

/// port: PatrolHelicopterAI.State_Idle_Leave — emitted
#[crate::probe::hit]
pub fn heli_idle_leave(world: &World) {
    e::emit_PatrolHelicopterAI__State_Idle_Leave(&mut EcsCx::shared(world), H::Null)
}

/// port: PatrolHelicopterAI.State_Patrol_Leave — emitted
#[crate::probe::hit]
pub fn heli_patrol_leave(world: &World) {
    e::emit_PatrolHelicopterAI__State_Patrol_Leave(&mut EcsCx::shared(world), H::Null)
}

/// port: BaseNetworkable.PostInitShared — emitted
#[crate::probe::hit]
pub fn post_init_shared(world: &mut World, ent: Entity) {
    e::emit_BaseNetworkable__PostInitShared(&mut EcsCx::new(world), H::Ent(ent))
}

/// port: BaseNetworkable.ResetSyncVars — emitted
#[crate::probe::hit]
pub fn reset_sync_vars(world: &mut World, ent: Entity) {
    e::emit_BaseNetworkable__ResetSyncVars(&mut EcsCx::new(world), H::Ent(ent))
}

/// port: BaseVehicleModule.PostConditionalRefresh — emitted
#[crate::probe::hit]
pub fn module_post_conditional_refresh(world: &mut World, module: Entity) {
    e::emit_BaseVehicleModule__PostConditionalRefresh(&mut EcsCx::new(world), H::Ent(module))
}
