//! A gun's reload: `SERVER_ReloadStart` starts the `ReloadProgress` invoke, which loads a round
//! from the rider's inventory when it reaches 1; `StopReload` ends it. A Mortar fires the round
//! it loads (`fire`).

use bevy_ecs::prelude::*;

use super::checks::can_see_fire_point;
use super::{Gun, fire, hooks, pose};
use crate::base::flags::{self, RESERVED4, RESERVED5};
use crate::entity::network::send_network_update_immediate;
use crate::entity::player::{Player, flags as pflags, life};
use crate::entity::rpc::rpc_to_group;
use crate::guns::ammo::{find_ammo, find_items_by_itemid, use_item};
use crate::math::mathf;
use crate::probe::{self, Site, V};
use crate::sim::SimTime;
use crate::truth::StringPool;
use crate::truth::ballista_fields::GunKind;
use crate::vehicle::mount::mounted_on;

/// `progressTickRate`: the `ReloadProgress` invoke's period.
pub const TICK: f32 = 0.1;
/// `Invoke(() => SendAimDirImmediate(true), 0.5f)` after a reload.
const AIM_SYNC_DELAY: f32 = 0.5;
/// `CanSeeFirePoint`'s radius in `Mortar`.
const FIRE_POINT_RADIUS: f32 = 0.05;

fn kind(world: &World, e: Entity) -> Option<GunKind> {
    world.get::<Gun>(e).map(|g| g.def.fields.kind)
}

/// A probe site on gun `e`: the gun fields data/probes.toml may watch, plus `extra`.
pub(super) fn site(world: &World, e: Entity, user: Option<Entity>, extra: Vec<(&'static str, V)>) -> Site {
    let g = world.get::<Gun>(e);
    let mut v: Vec<(&'static str, V)> = vec![
        ("this.reloadProgress", g.map_or(V::Null, |g| g.reload_progress.into())),
        ("this.magazine.contents", g.map_or(V::Null, |g| g.magazine.contents.into())),
        ("this.magazine.ammoType.itemid", g.map_or(V::Null, |g| g.magazine.ammo_type.into())),
    ];
    v.extend(extra);
    Site { ent: probe::ent(world, e), user: user.and_then(|p| probe::user(world, p)), v }
}

/// port: BallistaGun.IsLoaded
#[crate::probe::port(this = e)]
pub fn is_loaded(world: &World, e: Entity) -> bool {
    world.get::<Gun>(e).is_some_and(|g| {
        flags::has(world, e, RESERVED5) && g.magazine.contents == g.magazine.capacity && g.reload_progress >= 0.94
    })
}

/// port: BallistaGun.GetAmmoFromPlayerInventory — the magazine's ammo type, else (ammo
/// switching) the first ammo of its types; as the item's uid and id.
#[crate::probe::hit]
pub fn ammo_from_inventory(world: &World, gun: &Gun, player: Entity) -> Option<(u64, i32)> {
    let by_id = |id: i32| find_items_by_itemid(world, player, id).first().map(|&uid| (uid, id));
    let m = &gun.def.fields.magazine;
    by_id(gun.magazine.ammo_type)
        .or_else(|| m.allow_ammo_switching.then(|| find_ammo(world, player, m.ammo_types).and_then(by_id)).flatten())
}

/// port: Cannon.UnableToStartReloadServer — no ammo for it in the inventory.
#[crate::probe::hit]
fn cannon_unable(world: &World, e: Entity, player: Entity) -> bool {
    let p = probe::call(world, "Cannon.UnableToStartReloadServer", |w| site(w, e, Some(player), vec![]));
    let none = world.get::<Gun>(e).is_none_or(|g| ammo_from_inventory(world, g, player).is_none());
    probe::ret(p, none)
}

/// port: BallistaGun.UnableToStartReloadServer (+ Cannon's, + Mortar's: or no sight of the fire
/// point)
#[crate::probe::hit]
fn unable_to_start(world: &World, e: Entity, player: Entity) -> bool {
    match kind(world, e) {
        None => true,
        Some(GunKind::Ballista) => false,
        Some(GunKind::Cannon) => cannon_unable(world, e, player),
        Some(GunKind::Mortar) => {
            let p = probe::call(world, "Mortar.UnableToStartReloadServer", |w| site(w, e, Some(player), vec![]));
            let r = cannon_unable(world, e, player) || !can_see_fire_point(world, e, player, FIRE_POINT_RADIUS);
            probe::ret(p, r)
        }
    }
}

/// port: BallistaGun.SERVER_ReloadStart (past its guards) — the rider starts reloading:
/// `Reserved4`, `CLIENT_StartReloading(rider)` to the group, the `ReloadProgress` invoke from now,
/// then `Server_OnReloadStarted` (a Cannon drops its aim to `reloadAimDirHeight` and syncs it).
/// The owner's `RefreshLastUseTime` is not modelled (vehicle decay is unported).
#[crate::probe::hit]
pub fn reload_start(world: &mut World, player: Entity, e: Entity) {
    let _p = probe::call(world, "BallistaGun.SERVER_ReloadStart", |w| site(w, e, None, vec![]));
    if mounted_on(world, e) != Some(player) || unable_to_start(world, e, player) {
        return;
    }
    let now = world.resource::<SimTime>().seconds();
    if let Some(mut g) = world.get_mut::<Gun>(e) {
        g.reloader = Some(player);
        g.next_reload = Some(now);
    }
    flags::set(world, e, RESERVED4, true);
    let id = probe::ent(world, player).unwrap_or(0);
    let name = world.resource::<StringPool>().get("CLIENT_StartReloading");
    rpc_to_group(world, e, name, id.to_le_bytes().to_vec());
    if kind(world, e) == Some(GunKind::Cannon) {
        if let Some(mut g) = world.get_mut::<Gun>(e) {
            g.aim_dir.y = g.def.fields.reload_aim_dir_height;
        }
        hooks::send_aim_dir_immediate(world, e, true);
    }
}

/// port: BallistaGun.SERVER_CancelReload (past its guards) — only the reloading player stops it.
#[crate::probe::hit]
pub fn cancel_reload(world: &mut World, player: Entity, e: Entity) {
    let _p = probe::call(world, "BallistaGun.SERVER_CancelReload", |w| site(w, e, None, vec![]));
    if world.get::<Gun>(e).is_some_and(|g| g.reloader == Some(player)) {
        stop_reload(world, e);
    }
}

fn alive_awake(world: &World, p: Entity) -> bool {
    world.get::<Player>(p).is_some_and(|p| p.lifestate == life::ALIVE && !p.has(pflags::SLEEPING))
}

/// `Vector3Ex.Distance2D(reloader, gun) <= 3`
fn within_reach(world: &World, e: Entity, gun: &Gun, p: Entity) -> bool {
    let at = pose::position(world, e, gun, 0);
    let pos = crate::entity::bounds::position(world, p).unwrap_or_default();
    let (dx, dz) = (pos.x - at.x, pos.z - at.z);
    (dx * dx + dz * dz).sqrt() <= 3.0
}

/// port: BallistaGun.ReloadProgress — one step: the reloader must still ride the gun, alive,
/// awake and within 3 m (2D); at 1 the round loads (with `syncAimDirOnReload` the aim goes out
/// again 0.5 s later) and the reload stops, else the progress goes out at once.
#[crate::probe::hit]
pub fn reload_progress(world: &mut World, e: Entity) {
    let _p = probe::call(world, "BallistaGun.ReloadProgress", |w| site(w, e, None, vec![]));
    let Some(gun) = world.get::<Gun>(e) else { return };
    let reloader = gun.reloader.filter(|&p| {
        mounted_on(world, e) == Some(p) && alive_awake(world, p) && within_reach(world, e, gun, p)
    });
    let Some(player) = reloader else {
        stop_reload(world, e);
        return;
    };
    let done = {
        let Some(mut g) = world.get_mut::<Gun>(e) else { return };
        // Gotcha: Mono evaluates the float expression in double, rounding once (probe-verified).
        g.reload_progress = (f64::from(g.reload_progress) + f64::from(TICK) / f64::from(g.def.fields.reload_time)) as f32;
        if g.reload_progress >= 1.0 {
            g.reload_progress = 1.0;
        }
        g.reload_progress >= 1.0
    };
    if !done {
        send_network_update_immediate(world, e);
        return;
    }
    load_ammo(world, e, player);
    let now = world.resource::<SimTime>().seconds();
    if let Some(mut g) = world.get_mut::<Gun>(e)
        && g.def.fields.sync_aim_dir_on_reload
    {
        g.aim_sync_at = Some(now + AIM_SYNC_DELAY);
    }
    stop_reload(world, e);
}

/// port: BallistaGun.StopReload — the invoke and reloader cleared, `Reserved4`
/// off; a Cannon's (and Mortar's) unfinished progress back to 0, sent at once.
/// port: Cannon.StopReload
#[crate::probe::hit]
pub fn stop_reload(world: &mut World, e: Entity) {
    if kind(world, e) == Some(GunKind::Ballista) {
        base_stop_reload(world, e);
        return;
    }
    let _p = probe::call(world, "Cannon.StopReload", |w| site(w, e, None, vec![]));
    base_stop_reload(world, e);
    if let Some(mut g) = world.get_mut::<Gun>(e)
        && !mathf::approximately(g.reload_progress, 1.0)
    {
        g.reload_progress = 0.0;
    }
    send_network_update_immediate(world, e);
}

fn base_stop_reload(world: &mut World, e: Entity) {
    let _p = probe::call(world, "BallistaGun.StopReload", |w| site(w, e, None, vec![]));
    if let Some(mut g) = world.get_mut::<Gun>(e) {
        g.next_reload = None;
        g.reloader = None;
    }
    flags::set(world, e, RESERVED4, false);
}

fn set_progress(world: &mut World, e: Entity, v: f32) {
    if let Some(mut g) = world.get_mut::<Gun>(e) {
        g.reload_progress = v;
    }
}

/// port: BallistaGun.LoadAmmo (it needs sight of the fire point, and fires
/// the round it loaded; not loaded, its progress goes back to 0).
/// port: Mortar.LoadAmmo
#[crate::probe::hit]
fn load_ammo(world: &mut World, e: Entity, player: Entity) {
    if kind(world, e) != Some(GunKind::Mortar) {
        base_load_ammo(world, e, player);
        return;
    }
    let _p = probe::call(world, "Mortar.LoadAmmo", |w| site(w, e, Some(player), vec![]));
    if !can_see_fire_point(world, e, player, FIRE_POINT_RADIUS) {
        set_progress(world, e, 0.0);
        return;
    }
    base_load_ammo(world, e, player);
    if !is_loaded(world, e) {
        set_progress(world, e, 0.0);
        return;
    }
    fire::fire(world, e, player);
    super::mortar::apply_server_pitch_recoil(world, e);
}

/// port: BallistaGun.LoadAmmo — the rider's ammo into an unloaded gun: `Reserved5`, the item's
/// type, one round, one item used.
#[crate::probe::hit]
fn base_load_ammo(world: &mut World, e: Entity, player: Entity) {
    let _p = probe::call(world, "BallistaGun.LoadAmmo", |w| site(w, e, Some(player), vec![]));
    if mounted_on(world, e) != Some(player) || is_loaded(world, e) {
        return;
    }
    let Some((uid, itemid)) = world.get::<Gun>(e).and_then(|g| ammo_from_inventory(world, g, player)) else {
        return;
    };
    flags::set(world, e, RESERVED5, true);
    if let Some(mut g) = world.get_mut::<Gun>(e) {
        g.magazine.ammo_type = itemid;
        g.magazine.contents = 1;
    }
    use_item(world, player, uid, 1);
}
