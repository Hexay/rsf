//! Deployable and electrical `[RPC_Server]` families (switches, lights, signs, phones, media,
//! games, farming, shops, displays): the call resolves to its declaring class through
//! surface.json, that declaration's guards run as the generated `OnRpcMessage` runs them, then
//! the family's port. Status and what is not ported: docs/server/DEPLOYABLES.md.

pub mod ctx;
pub mod guards;
pub mod surface;

pub mod display;
pub mod electric;
pub mod farm;
pub mod games;
pub mod media;
pub mod misc;
pub mod signs;

use bevy_ecs::prelude::*;
use rsf_net::RpcMessage;
use rsf_proto::generated::protobuf::Entity as ProtoEntity;

use crate::entity::rpc_server::RpcError;
use crate::entity::save::SaveInfo;
use ctx::Rpc;

pub type Handler = fn(&mut World, &Rpc) -> Result<(), RpcError>;

/// The family ports, by `Class.Method`.
fn handler(key: &str) -> Option<Handler> {
    electric::handler(key)
        .or_else(|| signs::handler(key))
        .or_else(|| media::handler(key))
        .or_else(|| games::handler(key))
        .or_else(|| farm::handler(key))
        .or_else(|| display::handler(key))
        .or_else(|| misc::handler(key))
}

/// Delayed calls of the families (`Invoke` targets).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Timer {
    Electric(electric::Timer),
    Signs(signs::Timer),
    Media(media::Timer),
    Games(games::Timer),
    Farm(farm::Timer),
    Display(display::Timer),
    Misc(misc::Timer),
}

/// Runs a due [`Timer`].
pub fn run_timer(world: &mut World, e: Entity, timer: Timer) {
    match timer {
        Timer::Electric(t) => electric::run_timer(world, e, t),
        Timer::Signs(t) => signs::run_timer(world, e, t),
        Timer::Media(t) => media::run_timer(world, e, t),
        Timer::Games(t) => games::run_timer(world, e, t),
        Timer::Farm(t) => farm::run_timer(world, e, t),
        Timer::Display(t) => display::run_timer(world, e, t),
        Timer::Misc(t) => misc::run_timer(world, e, t),
    }
}

/// `ServerInit` of the families' entities (spawned, placed or restored).
pub fn server_init(world: &mut World, e: Entity) {
    if world.get::<crate::entity::Networkable>(e).is_none() {
        return;
    }
    electric::server_init(world, e);
    signs::server_init(world, e);
    media::server_init(world, e);
    games::server_init(world, e);
    farm::server_init(world, e);
    display::server_init(world, e);
}

/// `DoServerDestroy` of the families' entities (from `entity::kill`, before the destroy goes out).
pub fn on_destroy(world: &mut World, e: Entity) {
    media::on_destroy(world, e);
}

/// `PlayerStoppedLooting` overrides of the families (from `loot::panel::clear`).
pub fn player_stopped_looting(world: &mut World, e: Entity, player: Entity) {
    display::player_stopped_looting(world, e, player);
}

/// The families' part of `Save` (network or disk).
pub fn save(world: &World, e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    electric::save(world, e, info, msg);
    signs::save(world, e, info, msg);
    media::save(world, e, info, msg);
    games::save(world, e, info, msg);
    farm::save(world, e, info, msg);
    display::save(world, e, info, msg);
}

/// A client RPC on a world or held entity; `false` when no family ports it.
pub fn on_rpc(world: &mut World, player: Entity, target: Entity, msg: &RpcMessage) -> Result<bool, RpcError> {
    let Some(chain) = ctx::prefab(world, target).map(|p| p.chain.clone()) else {
        return Ok(false);
    };
    let Some(decl) = surface::resolve(msg.name_id, &chain) else {
        return Ok(false);
    };
    let Some(run) = handler(decl.key) else {
        return Ok(false);
    };
    let rpc = Rpc { player, target, key: decl.key, args: &msg.args };
    if let Some(failed) = guards::first_failed(world, &rpc, msg.name_id, &decl.guards) {
        rpc.reject(&format!("{failed:?}"));
        return Ok(true);
    }
    run(world, &rpc)?;
    Ok(true)
}
