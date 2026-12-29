//! Breaking into a rented shop with a master key: the intruder may open its stock and take from it for a while.

use std::sync::{Mutex, MutexGuard};

use bevy_ecs::prelude::*;
use rsf_nav::dict::Dict;

use super::{RentableShop, Timer, open, timer, vars};
use crate::base::flags::RESERVED1;
use crate::base::toast;
use crate::conn::convars;
use crate::deployable::ctx::{self, ReadOr, Rpc};
use crate::entity::inventory::PlayerInventory;
use crate::entity::rpc_server::RpcError;
use crate::loot::panel::Looting;
use crate::loot::player_loot::LootRef;
use crate::truth::ItemDefinitions;

/// `GameTip.Styles`
const STYLE_RED_NORMAL: i32 = 1;
const STYLE_BLUE_LONG: i32 = 2;
const ALREADY_AUTHED: (&str, &str) = ("vm_breakin_already_authed", "You already have access to this Store");
const UNOCCUPIED: (&str, &str) = ("vm_breakin_unoccupied", "This Store is unoccupied");
const SUCCESS: (&str, &str) = ("vm_breakin_success", "You broke into the Store and have temporary access");

/// `RPCProgressBarState`
const START: i32 = 1;
const CANCEL: i32 = 2;
const COMPLETE: i32 = 3;

/// `intruders`: by user, the game time their access ends. Locked because [`is_intruder`] drops an expired one while saving.
#[derive(Debug, Default)]
pub struct Intruders(Mutex<Dict<u64, f32>>);

impl Intruders {
    pub(super) fn lock(&self) -> MutexGuard<'_, Dict<u64, f32>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn clear(&self) {
        self.lock().clear();
    }
}

/// `d[k] = v`
fn put(d: &mut Dict<u64, f32>, k: u64, v: f32) {
    match d.get_mut(&k) {
        Some(old) => *old = v,
        None => _ = d.try_add(k, v),
    }
}

/// port: RentableShop.BreakIn
#[crate::probe::hit]
pub fn break_in(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let state = rpc.read().i32().or_kick(rpc)?;
    if !crate::loot::pickup::can_interact(world, rpc.player) {
        rpc.reject("can't interact");
        return Ok(());
    }
    let (user, now) = (ctx::userid(world, rpc.player), ctx::now(world));
    if state == COMPLETE {
        complete_break_in(world, rpc.target, rpc.player);
    } else if let Some(mut s) = world.get_mut::<RentableShop>(rpc.target) {
        match state {
            START => put(&mut s.break_in_starts, user, now),
            CANCEL => _ = s.break_in_starts.remove(&user),
            _ => {}
        }
    }
    Ok(())
}

/// port: RentableShop.CompleteBreakIn
#[crate::probe::hit]
fn complete_break_in(world: &mut World, shop: Entity, player: Entity) {
    let user = ctx::userid(world, player);
    let Some(started) = world.get_mut::<RentableShop>(shop).and_then(|mut s| s.break_in_starts.remove(&user)) else { return };
    if ctx::now(world) - started < convars::float(world, "apartment.breakinseconds", 30.0) * 0.9 {
        return;
    }
    let Some(vm) = vars::machine(world, shop) else { return };
    // VendingMachine.IsInventoryEmpty
    if ctx::has(world, vm, RESERVED1) {
        toast(world, player, STYLE_RED_NORMAL, UNOCCUPIED);
        return;
    }
    if open::is_owner(world, shop, player) {
        toast(world, player, STYLE_RED_NORMAL, ALREADY_AUTHED);
        return;
    }
    let key = world.resource::<ItemDefinitions>().by_name("apartment.master_key").map(|d| d.itemid);
    let active = world.get::<PlayerInventory>(player).and_then(|inv| inv.active());
    let Some(uid) = active.filter(|i| Some(i.itemid) == key && i.amount >= 1).map(|i| i.uid) else { return };
    crate::building::pay::use_item(world, player, uid);
    add_intruder(world, shop, user);
    toast(world, player, STYLE_BLUE_LONG, SUCCESS);
}

fn auth_seconds(world: &World) -> f32 {
    convars::float(world, "apartment.intruderauthseconds", 300.0)
}

/// port: RentableShop.AddIntruder
#[crate::probe::hit]
fn add_intruder(world: &mut World, shop: Entity, user: u64) {
    let until = ctx::now(world) + auth_seconds(world);
    let Some(s) = world.get::<RentableShop>(shop) else { return };
    put(&mut s.intruders.lock(), user, until);
    ctx::update(world, shop);
    ctx::invoke(world, shop, timer(Timer::ClearIntruder), auth_seconds(world) + 0.5);
}

/// port: RentableShop.IsIntruder — forgets one whose access has ended.
#[crate::probe::hit]
pub fn is_intruder(world: &World, shop: Entity, user: u64) -> bool {
    let Some(s) = world.get::<RentableShop>(shop) else { return false };
    let mut intruders = s.intruders.lock();
    let Some(&until) = intruders.get(&user) else { return false };
    if until - ctx::now(world) <= 0.0 {
        intruders.remove(&user);
        return false;
    }
    true
}

/// port: RentableShop.ClearIntruder
#[crate::probe::hit]
pub fn clear_intruder(world: &mut World, shop: Entity) {
    let now = ctx::now(world);
    let Some(s) = world.get::<RentableShop>(shop) else { return };
    let over: Vec<u64> = s.intruders.lock().iter().filter(|(_, until)| **until - now <= 0.0).map(|(&user, _)| user).collect();
    for user in &over {
        if let Some(s) = world.get::<RentableShop>(shop) {
            s.intruders.lock().remove(user);
        }
        let (Some(player), Some(vm)) = (crate::admin::find_by_id(world, *user), vars::machine(world, shop)) else { continue };
        if world.get::<Looting>(player).is_some_and(|l| l.containers.contains(&LootRef::Inventory(vm))) {
            crate::entity::player_lookup::end_looting(world, player);
        }
    }
    if !over.is_empty() {
        ctx::update(world, shop);
    }
}
