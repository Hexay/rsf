//! Dismounting (`BaseMountable.DismountPlayer`): on request, and when the seat is destroyed.

use bevy_ecs::prelude::*;

use super::mount::{Mounted, Rider, mounted_on, move_position, seat_position, update_mount_flags};
use super::pins::{Outcome, outcome};
use crate::entity::antihack::FORCE_POSITION_TO;
use crate::entity::network::send_network_update_immediate;
use crate::entity::player::Player;
use crate::entity::rpc::{client_rpc, rpc_to_group, vector_arg};
use crate::entity::{NetworkDirty, Networkable};
use crate::math::Vec3;
use crate::net::Outbox;
use crate::truth::StringPool;

/// port: BaseMountable.RPC_WantsDismount + AttemptDismount — `HasValidDismountPosition` is the
/// recording's call.
pub(super) fn rpc_wants_dismount(world: &mut World, player: Entity, seat: Entity) {
    if world.get::<Mounted>(player).is_none_or(|m| m.seat != seat) {
        return;
    }
    let userid = world.get::<Player>(player).map_or(0, |p| p.userid);
    let res = match outcome(world, userid, false) {
        Outcome::Reject => {
            tracing::debug!(target: "rsf_server::validate", "RPC_WantsDismount: no valid dismount position in the recording");
            return;
        }
        Outcome::Accept { pos, .. } => Some(Vec3::new(pos[0], pos[1], pos[2])),
        Outcome::Unpinned => None,
    };
    dismount_player(world, player, seat, res);
}

/// port: BaseMountable.DoServerDestroy / OnDied → DismountAllPlayers — the rider is put off at
/// the dismount point vanilla used (unpinned or unrecorded: the default point).
pub fn on_destroy(world: &mut World, seat: Entity) {
    let Some(player) = mounted_on(world, seat) else { return };
    let userid = world.get::<Player>(player).map_or(0, |p| p.userid);
    let res = match outcome(world, userid, false) {
        Outcome::Accept { pos, .. } => Some(Vec3::new(pos[0], pos[1], pos[2])),
        Outcome::Reject | Outcome::Unpinned => None,
    };
    dismount_player(world, player, seat, res);
}

/// port: BaseMountable.DismountPlayer — to the dismount point (unpinned: a metre and a half to
/// the seat's side), an immediate update, `ForcePositionTo` the owner and `ForceResetRotation` its
/// group, then the mount flags.
pub fn dismount_player(world: &mut World, player: Entity, seat: Entity, res: Option<Vec3>) {
    let res = res.unwrap_or_else(|| {
        let s = seat_position(world, seat);
        Vec3::new(s.x + 1.5, s.y, s.z)
    });
    world.entity_mut(player).remove::<Mounted>();
    if let Ok(mut s) = world.get_entity_mut(seat) {
        s.remove::<Rider>();
    }
    world.entity_mut(player).insert(NetworkDirty);
    if let Some(mut p) = world.get_mut::<Player>(player) {
        p.view_angles = Vec3::ZERO;
    }
    move_position(world, player, res);
    send_network_update_immediate(world, player);
    let (Some(conn), Some(id)) = (
        world.get::<Player>(player).and_then(|p| p.owner),
        world.get::<Networkable>(player).map(|n| n.id),
    ) else {
        return;
    };
    client_rpc(&mut world.resource_mut::<Outbox>(), conn, id, FORCE_POSITION_TO, vector_arg(res));
    let reset = world.resource::<StringPool>().get("ForceResetRotation");
    rpc_to_group(world, player, reset, Vec::new());
    update_mount_flags(world, seat);
    world.entity_mut(seat).insert(NetworkDirty);
}
