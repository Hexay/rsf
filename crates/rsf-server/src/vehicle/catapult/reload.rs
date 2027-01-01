//! The catapult's reload: `SERVER_ReloadStart` / `SERVER_CancelReload`, the `ReloadProgress`
//! invoke, `AdminReload` and its console command `catapult.reload`.

use bevy_ecs::prelude::*;

use super::{Catapult, reload_progress, set_animated_progress};
use crate::base::flags::{self, RESERVED4, RESERVED12};
use crate::console::Arg;
use crate::entity::NetworkDirty;
use crate::entity::network::send_network_update_immediate;
use crate::loot::LootInventory;
use crate::sim::SimTime;
use crate::truth::ItemDefinitions;
use crate::vehicle::siege::{alive_awake, is_waterlogged, pos};

/// `Catapult.progressTickRate`.
const RELOAD_TICK: f32 = 0.1;

/// `Catapult.reloadingPlayer` and the `ReloadProgress` invoke's next run.
#[derive(Component, Debug, Clone, Copy)]
pub struct Reloader {
    pub player: Entity,
    next: f32,
}

/// port: Catapult.SERVER_ReloadStart
/// port: Catapult.CanReload
#[crate::probe::hit]
pub fn reload_start(world: &mut World, player: Entity, target: Entity) {
    let can = !flags::has(world, target, RESERVED4)
        && !flags::has(world, target, RESERVED12)
        && reload_progress(world, target) != 1.0
        && !is_waterlogged(world, target);
    if !crate::base::door::can_interact(world, player, false) || !can {
        return;
    }
    flags::set(world, target, RESERVED4, true);
    let now = world.resource::<SimTime>().seconds();
    world.entity_mut(target).insert(Reloader { player, next: now });
}

/// port: Catapult.StopPlayerReload
#[crate::probe::hit]
pub fn stop_reload(world: &mut World, target: Entity) {
    world.entity_mut(target).remove::<Reloader>();
    flags::set(world, target, RESERVED4, false);
}

/// port: Catapult.ReloadProgress — the reloader stays within 5 m (2D), alive and awake.
#[crate::probe::hit]
fn reload_tick(world: &mut World, target: Entity, r: Reloader) {
    let d = pos(world, r.player) - pos(world, target);
    if !alive_awake(world, r.player) || (d.x * d.x + d.z * d.z).sqrt() > 5.0 {
        stop_reload(world, target);
        return;
    }
    let time = crate::vehicle::prefab(world, target).and_then(|p| p.fields.vehicle.as_ref()).map_or(6.0, |v| v.reload_time);
    let mut v = reload_progress(world, target) + RELOAD_TICK / time;
    if v >= 1.0 {
        v = 1.0;
    }
    set_animated_progress(world, target, v);
    if v >= 1.0 {
        stop_reload(world, target);
    }
    world.entity_mut(target).insert(NetworkDirty);
}

/// The due `ReloadProgress` runs.
pub(super) fn tick(world: &mut World, e: Entity, now: f32) {
    let Some(mut r) = world.get::<Reloader>(e).copied() else { return };
    while world.get::<Reloader>(e).is_some() && r.next <= now {
        r.next += RELOAD_TICK;
        world.entity_mut(e).insert(r);
        reload_tick(world, e, r);
    }
}

/// port: Catapult.AdminReload — refused while a real player rides it; `Reserved4`, progress 1,
/// the storage emptied and one item of `ammo` (1 boulder, 2 incendiary, 3 explosive, 4 bee)
/// added, then `StopPlayerReload` 0.5 s later. Ammo 5 (a bot passenger) is not modelled.
#[crate::probe::hit]
pub fn admin_reload(world: &mut World, e: Entity, ammo: i32) {
    let seats = crate::vehicle::seats_of(world, e);
    if seats.iter().any(|&s| crate::vehicle::mount::mounted_on(world, s).is_some()) {
        return;
    }
    flags::set(world, e, RESERVED4, true);
    set_animated_progress(world, e, 1.0);
    if ammo != 0 {
        fill_storage(world, e, ammo);
    }
    send_network_update_immediate(world, e);
    let at = world.resource::<SimTime>().seconds() + 0.5;
    if let Some(mut c) = world.get_mut::<Catapult>(e) {
        c.stop_reload_at = Some(at);
    }
}

/// `inventory.Clear()` then `AddItem(ammo's item, 1)`.
fn fill_storage(world: &mut World, e: Entity, ammo: i32) {
    let Some(s) = super::storage(world, e) else { return };
    let old = world.get_mut::<LootInventory>(s).map(|mut c| {
        c.0.dirty = true;
        std::mem::take(&mut c.0.items)
    });
    for item in old.into_iter().flatten() {
        crate::building::pay::remove_item(world, &item);
    }
    let name = match ammo {
        1 => "catapult.ammo.boulder",
        2 => "catapult.ammo.incendiary",
        3 => "catapult.ammo.explosive",
        4 => "catapult.ammo.bee",
        _ => return,
    };
    let Some(id) = world.resource::<ItemDefinitions>().by_name(name).map(|d| d.itemid) else { return };
    let Some(mut c) = world.get::<LootInventory>(s).map(|c| c.0.clone()) else { return };
    if let Some(item) = crate::item_create::create(world, id, 1) {
        let _ = crate::loot::move_to(world, &mut c, item);
    }
    world.entity_mut(s).insert(LootInventory(c));
}

/// port: Catapult.reload (`catapult.reload <ammo>`, default 1, clamped 0–5) — every catapult
/// within 100 m of the caller (`Util.FindAll`: net id order).
#[crate::probe::hit]
pub fn reload_command(world: &mut World, arg: &Arg) -> String {
    let Some(player) = caller(world, arg) else { return "Null player.".into() };
    let ammo = arg.args.int(0, 1).clamp(0, 5);
    let near = near_catapults(world, player);
    for &e in &near {
        admin_reload(world, e, ammo);
    }
    format!("Reloaded {} catapults.", near.len())
}

/// `arg.Player()`: the calling connection's player.
pub(in crate::vehicle) fn caller(world: &World, arg: &Arg) -> Option<Entity> {
    let conn = arg.source.connection()?;
    world.resource::<crate::entity::groups::SubscriberIndex>().0.get(&conn).copied()
}

/// Catapults within 100 m of `player`, in net id order.
pub(super) fn near_catapults(world: &mut World, player: Entity) -> Vec<Entity> {
    let at = pos(world, player);
    let mut all: Vec<(u64, Entity)> = crate::entity::net_cached::with_query::<(Entity, &crate::entity::Networkable), With<Catapult>, _>(world, |q, w| {
        q.iter(w).map(|(e, n)| (n.id.0, e)).collect()
    });
    all.sort_unstable();
    all.into_iter().map(|(_, e)| e).filter(|&e| crate::math::unity::magnitude(pos(world, e) - at) <= 100.0).collect()
}
