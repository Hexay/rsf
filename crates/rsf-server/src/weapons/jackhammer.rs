//! `Jackhammer`: its engine is only the `Reserved8` flag (sound/visuals); attacks and gathering
//! are BaseMelee's (ore hotspots: `gather::bypass`).

use bevy_ecs::prelude::*;
use rsf_net::{NetReader, RpcMessage};

use crate::base::flags::RESERVED8;
use crate::entity::held::Held;
use crate::entity::rpc_server::RpcError;
use crate::entity::{NetworkDirty, Networkable};
use crate::truth::Prefabs;

pub const SERVER_SET_ENGINE_STATUS: u32 = 1_699_910_227;

fn is_jackhammer(world: &World, w: Entity) -> bool {
    world
        .get::<Networkable>(w)
        .and_then(|n| world.resource::<Prefabs>().get(n.prefab_id))
        .is_some_and(|p| p.is("Jackhammer"))
}

/// port: Jackhammer.SetEngineStatus — `Reserved8` with `SendNetworkUpdate`.
#[crate::probe::hit]
pub fn set_engine_status(world: &mut World, w: Entity, on: bool) {
    let Some(mut h) = world.get_mut::<Held>(w) else { return };
    let flags = if on { h.flags | RESERVED8 } else { h.flags & !RESERVED8 };
    if flags != h.flags {
        h.flags = flags;
        world.entity_mut(w).insert(NetworkDirty);
    }
}

/// port: Jackhammer.Server_SetEngineStatus — no guard but a sender.
#[crate::probe::hit]
pub fn server_set_engine_status(world: &mut World, w: Entity, msg: &RpcMessage) -> Result<(), RpcError> {
    let on = NetReader::new(&msg.args).bool().map_err(|_| RpcError::InHandler("Server_SetEngineStatus"))?;
    set_engine_status(world, w, on);
    Ok(())
}

/// port: Jackhammer.SetHeld — holstering turns the engine off first.
#[crate::probe::hit]
pub fn set_held(world: &mut World, w: Entity, held: bool) {
    if !held && is_jackhammer(world, w) {
        set_engine_status(world, w, false);
    }
}
