//! `Shield` blocking: the wanted block from the client and the per-frame block tick (power drain
//! and recharge, `Reserved6`, the owner's power readout). The owner's `modelState.blocking` and
//! hits on the shield (`ServerSideAttack`) are not ported.

use bevy_ecs::prelude::*;

use super::{Timer, timer};
use crate::deployable::ctx::{self, Args, Rpc};
use crate::entity::held::{Held, entity_flags, owner_player};
use crate::entity::inventory::PlayerInventory;
use crate::entity::rpc_server::RpcError;

/// `BaseEntity.Flags.Reserved6` (`Shield.IsBlocking`).
const BLOCKING: i32 = 0x4000;

/// `Shield`'s server state; times on the sim clock.
#[derive(Component, Debug, Clone, Default)]
pub struct ShieldState {
    wants_block: bool,
    power: f32,
    block_started: f32,
    last_block: f32,
    /// `lastLocalPlayerUpdateTick`; `None` = never (a fresh `TimeSince` reads as long ago).
    last_readout: Option<f32>,
    ticking_held: Option<u64>,
    last_tick: Option<f32>,
}

/// port: Shield.ServerToggleBlock — the wanted block; the block tick runs every frame from now
/// unless it already does.
pub fn toggle_block(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let Some(&want) = rpc.args.first() else { return Err(rpc.err()) };
    let e = rpc.target;
    let mut s = world.get::<ShieldState>(e).cloned().unwrap_or_default();
    s.wants_block = want & 1 != 0;
    world.entity_mut(e).insert(s);
    if !ctx::is_invoking(world, e, timer(Timer::ShieldTick)) {
        ctx::invoke(world, e, timer(Timer::ShieldTick), 0.0);
    }
    Ok(())
}

/// The owner's held entity (`GetHeldEntity`), by net id.
fn owner_held(world: &World, player: Entity) -> Option<u64> {
    let inv = world.get::<PlayerInventory>(player)?;
    inv.containers.item(inv.active_item).map(|i| i.held_entity).filter(|&h| h != 0)
}

/// port: Shield.ShieldBlockTick
pub fn block_tick(world: &mut World, e: Entity) {
    let Some(f) = ctx::prefab(world, e).and_then(|p| p.fields.shield) else { return };
    let now = ctx::now(world);
    let mut s = world.get::<ShieldState>(e).cloned().unwrap_or_default();
    let dt = s.last_tick.map_or(0.0, |t| now - t);
    s.last_tick = Some(now);
    let disabled = world.get::<Held>(e).is_none_or(|h| h.flags & entity_flags::DISABLED != 0);
    let Some(player) = owner_player(world, e).filter(|_| !disabled) else {
        world.entity_mut(e).insert(s);
        return ctx::invoke(world, e, timer(Timer::ShieldTick), 0.0);
    };
    let held = owner_held(world, player);
    if held != s.ticking_held {
        s.ticking_held = held;
        s.power = 0.0;
    }
    let mut blocking = ctx::has(world, e, BLOCKING);
    let was = blocking;
    if s.wants_block {
        if !blocking && s.power < f.max_block_time - f.min_block_time {
            s.block_started = now;
            blocking = true;
        }
    } else if blocking && now - s.block_started > f.min_block_time {
        blocking = false;
    }
    if blocking {
        s.last_block = now;
    }
    let recharge = now >= s.last_block + f.charge_delay;
    let target = if blocking { f.max_block_time } else if recharge { 0.0 } else { s.power };
    s.power = move_towards(s.power, target, dt);
    if s.last_readout.is_none_or(|t| now - t > 0.5) {
        let args = Args::new().f32(s.power / f.max_block_time);
        ctx::rpc_player(world, e, player, "ClientUpdateShieldPowerTime", args);
        s.last_readout = Some(now);
    }
    if blocking && s.power >= f.max_block_time {
        blocking = false;
    }
    let done = !blocking && s.power <= 0.0;
    world.entity_mut(e).insert(s);
    if blocking != was {
        ctx::set(world, e, BLOCKING, blocking);
    }
    if !done {
        ctx::invoke(world, e, timer(Timer::ShieldTick), 0.0);
    }
}

/// `Mathf.MoveTowards`.
fn move_towards(current: f32, target: f32, max_delta: f32) -> f32 {
    if (target - current).abs() <= max_delta {
        target
    } else {
        current + (target - current).signum() * max_delta
    }
}
