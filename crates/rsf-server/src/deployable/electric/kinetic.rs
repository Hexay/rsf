//! WheelSwitch's RPCs and its rotator check (rsf-io `kinetic`: the wheel and the blast doors it
//! cranks).

use bevy_ecs::prelude::*;

use crate::deployable::ctx::Rpc;
use crate::entity::player::{Player, flags};
use crate::entity::rpc_server::RpcError;
use crate::entity::{NetId, NetIndex, Networkable, Transform};

/// port: WheelSwitch.BeginRotate
#[crate::probe::hit]
pub fn begin_rotate(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let (Some(id), Some(p)) = (crate::io::node_id(world, rpc.target), world.get::<Networkable>(rpc.player).map(|n| n.id.0)) else { return Ok(()) };
    crate::io::with_io(world, |io| rsf_io::kinetic::begin_rotate(io, id, p));
    Ok(())
}

/// port: WheelSwitch.CancelRotate
#[crate::probe::hit]
pub fn cancel_rotate(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if let Some(id) = crate::io::node_id(world, rpc.target) {
        crate::io::with_io(world, |io| rsf_io::kinetic::cancel_player_rotation(io, id));
    }
    Ok(())
}

/// port: WheelSwitch.RotateProgress — the rotator must be alive, awake and within 2 m (2D),
/// else the rotation is cancelled; then rsf-io's tick.
#[crate::probe::hit]
pub fn rotate_progress(world: &mut World, wheel: Entity, id: u64) {
    let rotator = match &world.resource::<crate::io::IoState>().io.n(id).kind {
        rsf_io::kind::Kind::WheelSwitch(w) => w.rotator,
        _ => return,
    };
    let at = world.get::<Transform>(wheel).map(|t| t.position);
    let player = rotator.and_then(|r| world.resource::<NetIndex>().0.get(&NetId(r)).copied());
    let ok = player.zip(at).is_some_and(|(p, at)| {
        let (Some(pl), Some(t)) = (world.get::<Player>(p), world.get::<Transform>(p)) else { return false };
        let (dx, dz) = (t.position.x - at.x, t.position.z - at.z);
        !crate::combat::state::is_dead(world, p) && pl.flags & flags::SLEEPING == 0 && (dx * dx + dz * dz).sqrt() <= 2.0
    });
    crate::io::with_io(world, |io| {
        if ok {
            rsf_io::kinetic::rotate_progress(io, id)
        } else {
            rsf_io::kinetic::cancel_player_rotation(io, id)
        }
    });
}
