//! AutoTurret's authorization RPCs and peacekeeper mode (power: rsf-io `turret`; the list:
//! `io::turret::TurretAuth`). Guards (IsVisible 3) come from the surface.

use bevy_ecs::prelude::*;
use rsf_io::kind::Kind;
use rsf_plugins::Hook;

use super::can_build;
use crate::base::flags::{ON, RESERVED4};
use crate::deployable::ctx::{self, ReadOr, Rpc};
use crate::entity::rpc_server::RpcError;
use crate::io::turret::{TurretAuth, is_authed};
use crate::plugins::device_hooks;

fn booting(world: &World, e: Entity) -> bool {
    let Some(id) = crate::io::node_id(world, e) else { return false };
    matches!(world.resource::<crate::io::IoState>().io.nodes.get(&id).map(|n| &n.kind), Some(Kind::AutoTurret(t)) if t.booting)
}

fn authed(world: &World, rpc: &Rpc) -> bool {
    is_authed(world, rpc.target, ctx::userid(world, rpc.player))
}

fn edit_list(world: &mut World, e: Entity, f: impl FnOnce(&mut Vec<u64>)) {
    if let Some(mut a) = world.get_mut::<TurretAuth>(e) {
        f(&mut a.0);
    }
    update_max_auth_capacity(world, e);
    ctx::update(world, e);
}

/// port: AutoTurret.UpdateMaxAuthCapacity — 200 users (no game mode limits team auths).
#[crate::probe::hit]
fn update_max_auth_capacity(world: &mut World, e: Entity) {
    let n = world.get::<TurretAuth>(e).map_or(0, |a| a.0.len());
    ctx::set(world, e, RESERVED4, n >= 200);
}

/// port: AutoTurret.AddSelfAuthorize(BasePlayer) — also `OnDeployed`'s.
#[crate::probe::hit]
pub fn add_self_authorize(world: &mut World, e: Entity, player: Entity) {
    if ctx::has(world, e, ON) || !can_build(world, player) || ctx::has(world, e, RESERVED4) {
        return;
    }
    if crate::plugins::world_hooks::turret_authorize(world, e, player) {
        return;
    }
    let uid = ctx::userid(world, player);
    edit_list(world, e, |l| {
        if !l.contains(&uid) {
            l.push(uid);
        }
    });
}

#[crate::probe::hit]
/// port: AutoTurret.AddSelfAuthorize(RPCMessage)
pub fn rpc_add_self_authorize(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    add_self_authorize(world, rpc.target, rpc.player);
    Ok(())
}

/// port: AutoTurret.RemoveSelfAuthorize
#[crate::probe::hit]
pub fn remove_self_authorize(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if booting(world, rpc.target) || ctx::has(world, rpc.target, ON) || !authed(world, rpc)
        || device_hooks::pair(world, Hook::OnTurretDeauthorize, rpc.target, rpc.player)
    {
        return Ok(());
    }
    let uid = ctx::userid(world, rpc.player);
    edit_list(world, rpc.target, |l| l.retain(|&u| u != uid));
    Ok(())
}

/// port: AutoTurret.ClearList
#[crate::probe::hit]
pub fn clear_list(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if booting(world, rpc.target) || ctx::has(world, rpc.target, ON) || !can_build(world, rpc.player)
        || device_hooks::pair(world, Hook::OnTurretClearList, rpc.target, rpc.player)
    {
        return Ok(());
    }
    edit_list(world, rpc.target, Vec::clear);
    Ok(())
}

/// port: AutoTurret.AssignToFriend (CanChangeSettings: authed, CanBuild, offline)
#[crate::probe::hit]
pub fn assign_to_friend(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let e = rpc.target;
    let can_change = authed(world, rpc) && can_build(world, rpc.player) && !ctx::has(world, e, ON);
    if ctx::has(world, e, RESERVED4) || !crate::loot::pickup::can_interact(world, rpc.player) || !can_change {
        return Ok(());
    }
    let friend = rpc.read().u64().or_kick(rpc)?;
    if friend != 0 && !is_authed(world, e, friend) {
        edit_list(world, e, |l| l.push(friend));
    }
    Ok(())
}

/// port: AutoTurret.FlipAim — `LookRotation(-forward, up)`.
#[crate::probe::hit]
pub fn flip_aim(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let e = rpc.target;
    if ctx::has(world, e, ON) || !authed(world, rpc) || booting(world, e) {
        return Ok(());
    }
    use crate::math::unity::{self, native};
    let Some(mut t) = world.get_mut::<crate::entity::Transform>(e) else { return Ok(()) };
    let r = t.rotation;
    let q = unity::euler(rsf_physics::v3(r.x, r.y, r.z));
    let fwd = unity::rotate(q, unity::FORWARD);
    let up = unity::rotate(q, rsf_physics::v3(0.0, 1.0, 0.0));
    let flipped = unity::euler_angles(native::look_rotation(rsf_physics::v3(-fwd.x, -fwd.y, -fwd.z), up));
    t.rotation = crate::math::Vec3::new(flipped.x, flipped.y, flipped.z);
    ctx::update(world, e);
    Ok(())
}

fn set_peacekeeper(world: &mut World, rpc: &Rpc, on: bool) -> Result<(), RpcError> {
    if !authed(world, rpc) || device_hooks::pair(world, Hook::OnTurretModeToggle, rpc.target, rpc.player) {
        return Ok(());
    }
    if let Some(id) = crate::io::node_id(world, rpc.target) {
        crate::io::with_io(world, |io| rsf_io::turret::set_peacekeeper_mode(io, id, on));
    }
    Ok(())
}

/// port: AutoTurret.SERVER_Peacekeeper
#[crate::probe::hit]
pub fn peacekeeper(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    set_peacekeeper(world, rpc, true)
}

/// port: AutoTurret.SERVER_AttackAll
#[crate::probe::hit]
pub fn attack_all(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    set_peacekeeper(world, rpc, false)
}
