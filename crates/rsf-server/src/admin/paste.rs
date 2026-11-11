//! `CopyPasteEntity.Paste`: an admin pastes a saved copy of entities.

use bevy_ecs::prelude::*;
use rsf_net::{NetReader, RpcMessage};
use rsf_proto::Limits;
use rsf_proto::generated::protobuf::PasteRequest;

use crate::deployable::ctx;
use crate::entity::player::{Player, flags};
use crate::entity::rpc_server::RpcError;

/// `[RPC_Server.IgnoreProtoFieldOrder]` + `[IgnoreProtoFieldOperationLimit]`.
const LIMITS: Limits = Limits { field_ops: None, validate_order: false, reject_non_finite: true, repeated_elements: None };

/// port: CopyPasteEntity.Paste — admins only; the `PasteRequest`, then one `PasteEntities` per
/// offset (none = one at zero) and "Pasted N entities" (" (G groups)" past one). No paste data
/// is `PrepareEntityProtos`' NullReferenceException, which `PasteEntities` logs: 0 entities.
/// TODO pasting real data.
#[crate::probe::hit]
pub fn on_rpc(world: &mut World, player: Entity, target: Entity, msg: &RpcMessage) -> Result<bool, RpcError> {
    if msg.name_id != ctx::pooled(world, "Paste") || !ctx::is(world, target, "CopyPasteEntity") {
        return Ok(false);
    }
    if !world.get::<Player>(player).is_some_and(|p| p.has(flags::IS_ADMIN)) {
        return Ok(true);
    }
    let request: PasteRequest = NetReader::new(&msg.args).game_proto(LIMITS)?;
    if request.paste_data.as_ref().is_some_and(|d| !d.entities.is_empty()) {
        tracing::debug!(target: "rsf_server::validate", "Paste: pasting entities is not ported");
        return Ok(true);
    }
    let groups = request.paste_offsets.len().max(1);
    let line = if groups == 1 { "Pasted 0 entities".to_owned() } else { format!("Pasted 0 entities ({groups} groups)") };
    crate::entity::rpc::raw_command(world, player, &format!("echo {line}"));
    Ok(true)
}
