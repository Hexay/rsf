//! Pool tables: `Pooltable`'s RPCs, timers, init and save over the breadth ports (pool_*_port),
//! through [`pool_host::Host`]. `PooltableMountable` seats the player; its dismount kills it.

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::Entity as ProtoEntity;

use super::pool_host::{Host, Pool, flush, pool_timer};
use super::pool_table_port::{self as table, PoolConVars, PoolTimer, PooltableParams, PooltableState};
use super::pool_table_rpc_port as rpcs;
use crate::deployable::ctx::{self, ReadOr, Rpc};
use crate::entity::rpc_server::RpcError;
use crate::entity::save::SaveInfo;

fn params(world: &World, e: Entity) -> PooltableParams {
    ctx::prefab(world, e).and_then(|p| p.io.as_deref()).map_or_else(PooltableParams::default, PooltableParams::from_fields)
}

/// Runs `f` on the table's state with a host, then stores the state and runs the host's ops.
fn with_pool<R>(world: &mut World, e: Entity, f: impl FnOnce(&mut PooltableState, &mut Host) -> R) -> R {
    let params = params(world, e);
    let mut s = match world.get::<Pool>(e) {
        Some(p) => p.s.clone(),
        None => PooltableState { params, ..Default::default() },
    };
    let mut host = Host { world, e, params, ops: Vec::new() };
    let r = f(&mut s, &mut host);
    let ops = std::mem::take(&mut host.ops);
    match world.get_mut::<Pool>(e) {
        Some(mut p) => p.s = s,
        None => {
            world.entity_mut(e).insert(Pool { s, mountables: Vec::new() });
        }
    }
    flush(world, e, ops);
    r
}

/// A table's `InitShared` then `ServerInit` (pool_table_port): the engine, rack and controller,
/// `PhysicsTick` and `UpdateIdleResettable`.
pub fn server_init(world: &mut World, e: Entity) {
    if !ctx::is(world, e, "Pooltable") {
        return;
    }
    let cv = PoolConVars::default();
    with_pool(world, e, |s, h| {
        table::init_shared(s, &cv, h);
        table::server_init(h);
    });
}

pub fn save(world: &World, e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    if let Some(p) = world.get::<Pool>(e) {
        msg.pooltable = table::save(&p.s, info.for_disk).map(Box::new);
    }
}

/// `InvokeRepeating(PhysicsTick)`'s run: re-armed first, as a repeating invoke stays pending while
/// it runs (see `invoke_lockstep::invoke_repeating`).
pub fn physics_tick(world: &mut World, e: Entity) {
    let cv = PoolConVars::default();
    ctx::rearm(world, e, pool_timer(PoolTimer::PhysicsTick), table::physics_rate(&cv));
    with_pool(world, e, |s, h| table::physics_tick(s, &cv, h));
}

/// `InvokeRepeating(UpdateIdleResettable, 1, 1)`'s run, re-armed as [`physics_tick`].
pub fn update_idle_resettable(world: &mut World, e: Entity) {
    let cv = PoolConVars::default();
    ctx::rearm(world, e, pool_timer(PoolTimer::UpdateIdleResettable), 1.0);
    with_pool(world, e, |s, h| table::update_idle_resettable(s, &cv, h));
}

pub fn dismount_all_timer(world: &mut World, e: Entity) {
    super::pool_host::dismount_all(world, e);
}

pub fn update_now_timer(world: &mut World, e: Entity) {
    ctx::update_now(world, e);
}

fn can_interact(world: &World, player: Entity) -> bool {
    crate::loot::pickup::can_interact(world, player)
}

pub fn start_single(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    begin(world, rpc, true)
}

pub fn start_multi(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    begin(world, rpc, false)
}

fn begin(world: &mut World, rpc: &Rpc, solo: bool) -> Result<(), RpcError> {
    if can_interact(world, rpc.player) {
        let userid = ctx::userid(world, rpc.player);
        with_pool(world, rpc.target, |s, h| rpcs::begin_game(s, h, userid, solo));
    }
    Ok(())
}

pub fn join_game(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if can_interact(world, rpc.player) {
        let userid = ctx::userid(world, rpc.player);
        with_pool(world, rpc.target, |s, h| rpcs::rpc_join_game(s, h, userid));
    }
    Ok(())
}

pub fn request_mount(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if can_interact(world, rpc.player) {
        let userid = ctx::userid(world, rpc.player);
        with_pool(world, rpc.target, |s, h| rpcs::rpc_request_mount(s, h, userid));
    }
    Ok(())
}

pub fn request_shoot(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let userid = ctx::userid(world, rpc.player);
    let allowed = with_pool(world, rpc.target, |s, h| {
        use super::pool_table_port::{PoolTimer, PooltableHost};
        !h.is_invoking(PoolTimer::DismountAllSeatedPlayers) && s.game_controller.as_ref().is_some_and(|g| g.can_shoot(h, userid))
    });
    if !allowed {
        return Ok(());
    }
    let mut r = rpc.read();
    let dir = r.vector3().or_kick(rpc)?;
    let force = r.f32().or_kick(rpc)?;
    with_pool(world, rpc.target, |s, h| rpcs::rpc_request_shoot(s, h, userid, rsf_physics::v3(dir.x, dir.y, dir.z), force));
    Ok(())
}

pub fn request_reset(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let userid = ctx::userid(world, rpc.player);
    with_pool(world, rpc.target, |s, h| rpcs::rpc_request_reset_game(s, h, userid));
    Ok(())
}

pub fn request_cancel(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let userid = ctx::userid(world, rpc.player);
    with_pool(world, rpc.target, |s, h| rpcs::rpc_request_cancel_game(s, h, userid));
    Ok(())
}

/// port: PooltableMountable.OnPlayerDismounted (after base: `vehicle::dismount`)
/// port: Pooltable.OnMountablePlayerLeft — the player's mountable leaves the table's list and is killed.
#[crate::probe::hit]
pub fn on_player_dismounted(world: &mut World, seat: Entity, player: Entity) {
    if !ctx::is(world, seat, "PooltableMountable") {
        return;
    }
    let Some(table) = crate::entity::bounds::parent_entity(world, seat).filter(|t| ctx::is(world, *t, "Pooltable")) else { return };
    let userid = ctx::userid(world, player);
    let Some(mut p) = world.get_mut::<Pool>(table) else { return };
    let Some(i) = p.mountables.iter().position(|m| m.0 == userid) else { return };
    let (_, m) = p.mountables.remove(i);
    if world.get_entity(m).is_ok() {
        crate::entity::kill::kill(world, m);
    }
}
