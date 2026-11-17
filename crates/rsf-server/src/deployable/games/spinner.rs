//! Spinner wheels and Rustige eggs.

use bevy_ecs::prelude::*;

use super::{Timer, timer};
use crate::base::flags::{OPEN, RESERVED1, RESERVED3};
use crate::deployable::ctx::{self, Args, ReadOr, Rpc};
use crate::entity::rpc_server::RpcError;

/// `SpinnerWheel.velocity` and when the server's `Update` last ran on it. The wheel's rotation is
/// not kept (the snapshot's `spinnerWheel` is not sent).
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct Spin {
    pub velocity: f32,
    last: f32,
}

fn can_interact(world: &World, player: Entity) -> bool {
    crate::base::door::can_interact(world, player, false)
}

/// port: SpinnerWheel.RPC_Spin — `AllowPlayerSpins` is false on the big wheel game.
#[crate::probe::hit]
pub fn rpc_spin(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let e = rpc.target;
    if !can_interact(world, rpc.player) || ctx::is(world, e, "BigWheelGame") {
        return Ok(());
    }
    if crate::plugins::interact_hooks::pair(world, rsf_plugins::Hook::OnSpinWheel, rpc.player, e) {
        return Ok(());
    }
    let anyone = ctx::has(world, e, RESERVED3);
    if !anyone && !crate::privilege::lookup::can_build(world, rpc.player) {
        rpc.reject("CanBuild");
        return Ok(());
    }
    let mut spin = world.get::<Spin>(e).copied().unwrap_or_default();
    if spin.velocity > 15.0 {
        return Ok(());
    }
    spin.velocity += crate::rand::range(world, "SpinnerWheel.RPC_Spin", 4.0, 7.0);
    spin.last = ctx::now(world);
    world.entity_mut(e).insert(spin);
    if !ctx::is_invoking(world, e, timer(Timer::SpinTick)) {
        ctx::invoke(world, e, timer(Timer::SpinTick), 0.0);
    }
    Ok(())
}

/// port: SpinnerWheel.Update_Server — once a frame while it turns: slow down, `SendNetworkUpdate`.
#[crate::probe::hit]
pub fn spin_tick(world: &mut World, e: Entity) {
    let now = ctx::now(world);
    let Some(mut spin) = world.get::<Spin>(e).copied() else { return };
    if spin.velocity <= 0.0 {
        return;
    }
    let dt = now - spin.last;
    spin.last = now;
    spin.velocity -= dt * (spin.velocity / 2.0).clamp(0.1, 1.0);
    if spin.velocity < 0.0 {
        spin.velocity = 0.0;
    }
    world.entity_mut(e).insert(spin);
    ctx::update(world, e);
    if spin.velocity > 0.0 {
        ctx::invoke(world, e, timer(Timer::SpinTick), 0.0);
    }
}

/// port: SpinnerWheel.RPC_AnyoneSpin — `Reserved3` (anyone may spin).
#[crate::probe::hit]
pub fn rpc_anyone_spin(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if !can_interact(world, rpc.player) {
        return Ok(());
    }
    let on = rpc.read().bool().or_kick(rpc)?;
    ctx::set(world, rpc.target, RESERVED3, on);
    Ok(())
}

/// port: RustigeEgg.RPC_Spin — empty on the server.
#[crate::probe::hit]
pub fn egg_spin(_world: &mut World, _rpc: &Rpc) -> Result<(), RpcError> {
    Ok(())
}

/// port: RustigeEgg.RPC_Open — opening faces the egg to the opener (`FaceEggPosition` to the group)
/// and closes it again in 60 s; `Open` (and spinning off) locally, then an immediate update.
#[crate::probe::hit]
pub fn egg_open(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let e = rpc.target;
    let open = rpc.read().bool().or_kick(rpc)?;
    if open == ctx::has(world, e, OPEN) {
        return Ok(());
    }
    if open {
        let eyes = crate::entity::bounds::eyes_position(world, rpc.player);
        ctx::rpc_group(world, e, "FaceEggPosition", Args::new().vec3([eyes.x, eyes.y, eyes.z]));
        ctx::invoke(world, e, timer(Timer::CloseEgg), 60.0);
    } else {
        ctx::cancel(world, e, timer(Timer::CloseEgg));
    }
    ctx::set_local(world, e, OPEN, open);
    if open && ctx::has(world, e, RESERVED1) {
        ctx::set_local(world, e, RESERVED1, false);
    }
    ctx::update_now(world, e);
    Ok(())
}

/// port: RustigeEgg.CloseEgg
#[crate::probe::hit]
pub fn close_egg(world: &mut World, e: Entity) {
    ctx::set(world, e, OPEN, false);
}
