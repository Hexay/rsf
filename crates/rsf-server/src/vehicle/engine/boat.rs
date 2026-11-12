//! Boat engines (`rsf-vehicle` `boat`): the engine toggle RPC and BoatAI's calls.

use bevy_ecs::prelude::*;
use rsf_vehicle::Kind;

use super::{Engine, with_engine};
use crate::base::flags;

/// `MotorRowboat.EngineToggle` on `e`; `false` when it has no boat engine.
pub fn boat_engine_toggle(world: &mut World, e: Entity, wants_on: bool) -> bool {
    with_engine(world, e, |env, v| rsf_vehicle::boat::engine_toggle(env, v, wants_on)).is_some()
}

/// port: MotorRowboat.RPC_EngineToggle — the driver's wanted state (off in a dry dock: parented)
/// when it differs from `On`; `false` for another RPC.
#[crate::probe::hit]
pub fn on_rpc(world: &mut World, player: Entity, target: Entity, msg: &rsf_net::RpcMessage) -> Result<bool, crate::entity::rpc_server::RpcError> {
    if msg.name_id != world.resource::<crate::truth::StringPool>().get("RPC_EngineToggle")
        || !world.get::<Engine>(target).is_some_and(|en| matches!(en.0.kind, Kind::Rowboat | Kind::Rhib))
    {
        return Ok(false);
    }
    let wants = rsf_net::NetReader::new(&msg.args).bool()? && crate::vehicle::parent_of(world, target).is_none();
    if crate::vehicle::loot::driver_of(world, target) == Some(player) && wants != flags::has(world, target, flags::ON) {
        boat_engine_toggle(world, target, wants);
    }
    Ok(true)
}

/// `BoatAI.OnTick`'s heartbeat and engine start on `e`'s boat engine.
pub fn boat_ai_tick(world: &mut World, e: Entity) {
    with_engine(world, e, |env, v| rsf_vehicle::boat::ai_tick(env, v));
}
