//! The magazine's ammo type (`SERVER_SwitchAmmoTo`), the admin reload and its console commands
//! `ballistagun.reload` and `cannon.adminfire`.

use bevy_ecs::prelude::*;
use rsf_net::NetReader;

use super::reload::{self, site};
use super::{Gun, fire, guns_where, pose};
use crate::base::flags::{self, RESERVED5};
use crate::console::Arg;
use crate::entity::groups::SubscriberIndex;
use crate::entity::network::send_network_update_immediate;
use crate::entity::rpc_server::RpcError;
use crate::math::unity as u;
use crate::probe;
use crate::truth::ItemDefinitions;
use crate::truth::ballista_fields::GunKind;
use crate::vehicle::mount::mounted_on;

/// port: BallistaGun.SERVER_SwitchAmmoTo — the rider picks another ammo of the gun's types: a
/// loaded round goes back to the inventory (`Reserved5` off), the gun and the inventory are sent
/// at once.
#[crate::probe::hit]
pub fn switch_ammo_to(world: &mut World, player: Entity, e: Entity, args: &[u8]) -> Result<(), RpcError> {
    let _p = probe::call(world, "BallistaGun.SERVER_SwitchAmmoTo", |w| site(w, e, None, vec![]));
    let Some(g) = world.get::<Gun>(e) else { return Ok(()) };
    let (m, types) = (g.magazine, g.def.fields.magazine.ammo_types);
    if mounted_on(world, e) != Some(player) {
        return Ok(());
    }
    let itemid = NetReader::new(args).i32().map_err(|_| RpcError::InHandler("SERVER_SwitchAmmoTo"))?;
    if itemid == m.ammo_type {
        return Ok(());
    }
    let defs = world.resource::<ItemDefinitions>();
    if !defs.get(itemid).and_then(|d| d.ammo.as_deref()).is_some_and(|a| a.is_ammo(types)) {
        return Ok(());
    }
    if m.contents > 0 {
        crate::guns::ammo::give_to_player(world, player, m.ammo_type, m.contents);
        if let Some(mut g) = world.get_mut::<Gun>(e) {
            g.magazine.contents = 0;
        }
        flags::set(world, e, RESERVED5, false);
    }
    if let Some(mut g) = world.get_mut::<Gun>(e) {
        g.magazine.ammo_type = itemid;
    }
    send_network_update_immediate(world, e);
    crate::item::removes::do_removes(world);
    crate::entity::inventory::server_update(world, player);
    Ok(())
}

/// port: BallistaGun.AdminReload — loaded at once with `ammoPrefabs[ammo]`'s item (clamped).
#[crate::probe::hit]
pub fn admin_reload(world: &mut World, e: Entity, ammo: i32) {
    let _p = probe::call(world, "BallistaGun.AdminReload", |w| site(w, e, None, vec![("ammo", ammo.into())]));
    let Some(prefabs) = world.get::<Gun>(e).map(|g| g.def.fields.ammo_prefabs.clone()) else { return };
    if let Some(mut g) = world.get_mut::<Gun>(e) {
        g.reload_progress = 1.0;
    }
    reload::stop_reload(world, e);
    let Some(last) = prefabs.len().checked_sub(1) else { return };
    let name = &prefabs[(ammo.max(0) as usize).min(last)];
    let itemid = world.resource::<ItemDefinitions>().by_name(name).map_or(0, |d| d.itemid);
    flags::set_local(world, e, RESERVED5, true);
    if let Some(mut g) = world.get_mut::<Gun>(e) {
        g.magazine.ammo_type = itemid;
        g.magazine.contents = 1;
    }
    send_network_update_immediate(world, e);
}

/// `arg.Player()`: the calling connection's player.
fn caller(world: &World, arg: &Arg) -> Option<Entity> {
    let conn = arg.source.connection()?;
    world.resource::<SubscriberIndex>().0.get(&conn).copied()
}

/// port: BallistaGun.reload (`ballistagun.reload <ammo>`) — every gun within 10 m of the caller
/// (`Util.FindAll`: net id order).
#[crate::probe::hit]
pub fn reload_command(world: &mut World, arg: &Arg) -> String {
    let Some(player) = caller(world, arg) else { return "Null player.".into() };
    let ammo = arg.args.int(0, 0);
    let at = crate::entity::bounds::position(world, player).unwrap_or_default();
    let near: Vec<Entity> = guns_where(world, |_| true)
        .into_iter()
        .filter(|&e| world.get::<Gun>(e).is_some_and(|g| u::magnitude(pose::position(world, e, g, 0) - at) <= 10.0))
        .collect();
    for &e in &near {
        admin_reload(world, e, ammo);
    }
    format!("Reloaded {} ballistas.", near.len())
}

/// port: Cannon.AdminFire (`cannon.adminfire`) — every loaded Cannon (Mortars too) fires for the
/// caller; the reply counts them all.
#[crate::probe::hit]
pub fn admin_fire(world: &mut World, arg: &Arg) -> String {
    let Some(player) = caller(world, arg) else { return "Player is null".into() };
    let cannons = guns_where(world, |g| g.def.fields.kind != GunKind::Ballista);
    for &e in &cannons {
        if reload::is_loaded(world, e) {
            fire::fire(world, e, player);
        }
    }
    format!("Fired {} cannons.", cannons.len())
}
