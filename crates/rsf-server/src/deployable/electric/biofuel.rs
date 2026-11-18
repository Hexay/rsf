//! BiofuelGenerator.RPC_Stir: the 10 s stir on its BiofuelStirMount child (rsf-io
//! `biofuel_process` keeps the charge).

use bevy_ecs::prelude::*;

use crate::deployable::ctx::{self, ReadOr, Rpc};
use crate::entity::rpc_server::RpcError;

/// `GamePhysics.Trace` mask of `HasStirFloor`.
const STIR_FLOOR_MASK: i32 = 1503764737;

use crate::io::biofuel::stir_mount;

/// port: BiofuelGenerator.HasStirFloor — a 0.1 m sphere 1 m down from 0.5 m over the anchor.
#[crate::probe::hit]
fn has_stir_floor(world: &World, mount: Entity, generator: u64) -> bool {
    let from = crate::vehicle::mount::anchor_position(world, mount) + rsf_physics::Vec3::UP * 0.5;
    let Some(p) = world.get_resource::<crate::physics::Physics>() else { return false };
    p.game().trace(from, -rsf_physics::Vec3::UP, 0.1, 1.0, STIR_FLOOR_MASK, Some(generator)).is_some()
}

/// port: BiofuelGenerator.CanStir — unstirred, the mount free and within its reach, a floor.
#[crate::probe::hit]
fn can_stir(world: &mut World, e: Entity, id: u64, player: Entity) -> Option<Entity> {
    let mount = stir_mount(world, e)?;
    if rsf_io::biofuel::is_stirred(&world.resource::<crate::io::IoState>().io, id) || crate::vehicle::mount::mounted_on(world, mount).is_some() {
        return None;
    }
    let reach = ctx::prefab(world, mount).and_then(|p| p.fields.vehicle.as_ref().map(|m| m.max_mount_distance)).unwrap_or(1.0);
    let at = world.get::<crate::entity::Transform>(player)?.position;
    let anchor = crate::vehicle::mount::anchor_position(world, mount);
    let d = rsf_physics::Vec3::from(at) - anchor;
    (d.length() <= reach && has_stir_floor(world, mount, id)).then_some(mount)
}

/// port: BiofuelGenerator.RPC_Stir → Stir — Start mounts the stirrer (charge updates every
/// 0.1 s), Complete within `rpc_timer_forgiveness` of 10 s stirs, Cancel unstirs; both dismount.
#[crate::probe::hit]
pub fn rpc_stir(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let state = rpc.read().i32().or_kick(rpc)?;
    let (Some(id), p) = (crate::io::node_id(world, rpc.target), ctx::net_id(world, rpc.player)) else { return Ok(()) };
    match state {
        1 => {
            if !crate::base::door::can_interact(world, rpc.player, false) {
                return Ok(());
            }
            let Some(mount) = can_stir(world, rpc.target, id, rpc.player) else {
                rpc.reject("BiofuelGenerator.Stir: CanStir");
                return Ok(());
            };
            // the stir mount skips clippingAndVisChecks: IsSeatClipping cannot throw
            _ = crate::vehicle::mount::attempt_mount(world, rpc.player, mount);
            if crate::vehicle::mount::mounted_on(world, mount) == Some(rpc.player) {
                crate::io::with_io(world, |io| rsf_io::biofuel_process::stir_started(io, id, p));
            }
        }
        2 | 3 => {
            // antihack.rpc_timer_forgiveness (default; not a convar here yet)
            let forgiveness = 1.0;
            if crate::io::with_io(world, |io| rsf_io::biofuel_process::stir_finished(io, id, p, state == 3, forgiveness))
                && let Some(mount) = stir_mount(world, rpc.target)
            {
                crate::vehicle::dismount::dismount_player(world, rpc.player, mount, None);
            }
        }
        _ => {}
    }
    Ok(())
}
