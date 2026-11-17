//! port: BaseEntity.SV_RPCMessage → the generated `OnRpcMessage` — which declaration a call on
//! a target reaches, and for a handler not ported here, what vanilla's dispatch still does: its
//! conditionals (with their side effects), then the call, whose exceptions kick "RPC Error in
//! <method>" — here, a read past the end of the arguments.

use bevy_ecs::prelude::*;
use rsf_net::RpcMessage;

use super::{RpcDecl, guards, prologue, reads, resolve};
use crate::entity::rpc_server::RpcError;

/// The declaration `id` reaches on `target`: its class chain, then (for a player) the
/// `EntityComponent`s `SV_RPCMessage` offers the call to when the entity's own did not take it.
pub fn decl_for(world: &World, target: Entity, id: u32) -> Option<&'static RpcDecl> {
    let info = crate::deployable::ctx::prefab(world, target)?;
    // BasePlayer's components with `[RPC_Server]` methods (BaseAIBrain and ResourceContainer sit
    // on NPCs and gather sources, not ported here).
    resolve(id, &info.chain).or_else(|| resolve(id, &["PlayerInventory", "SteamInventory"]).filter(|_| info.is("BasePlayer")))
}

/// `msg`'s conditionals on `target`; `Ok(false)` when one fails (logged as the call's reject).
pub fn conditions(world: &mut World, player: Entity, target: Entity, decl: &RpcDecl, msg: &RpcMessage) -> Result<bool, RpcError> {
    match guards::first_failed(world, player, target, msg.name_id, decl.method, &decl.guards, &msg.args)? {
        Some(g) => {
            tracing::debug!(target: "rsf_server::validate", "{}: {g:?}", decl.key);
            Ok(false)
        }
        None => Ok(true),
    }
}

/// A call no port took: its conditionals, then its handler's leading reads. `Ok(true)` when a
/// conditional rejected it; a read that throws in C# is the handler's kick (an `async` handler's
/// exception is only logged). Reads a return may come before count only with that handler's
/// `prologue` ported. The handler's own effects are not ported.
pub fn unported(world: &mut World, player: Entity, target: Entity, msg: &RpcMessage) -> Result<bool, RpcError> {
    let Some(decl) = decl_for(world, target, msg.name_id) else {
        return Ok(false);
    };
    if !conditions(world, player, target, decl, msg)? {
        return Ok(true);
    }
    let reads = match prologue::of(decl.key) {
        Some(proceeds) if !proceeds(world, player, target) => return Ok(false),
        Some(_) => &decl.reads[..],
        None => &decl.reads[..decl.unguarded],
    };
    if !decl.is_async && reads::throws(reads, &msg.args) {
        return Err(RpcError::InHandler(decl.method));
    }
    Ok(false)
}
