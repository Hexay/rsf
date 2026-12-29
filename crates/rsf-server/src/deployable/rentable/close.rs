//! The hourly rent, and a shop closing: by its owner, by a takeover (`open`), or with no scrap left for the rent.

use bevy_ecs::prelude::*;
use rsf_unity::mathf;

use super::{RentableShop, Timer, open, reconnect, stored, timer, vars};
use crate::base::flags::ON;
use crate::console::Arg;
use crate::deployable::ctx::{self, Rpc};
use crate::deployable::signs::{access, state};
use crate::entity::kill::kill;
use crate::entity::rpc_server::RpcError;
use crate::item::take::use_item;
use crate::loot::LootInventory;

pub const RENT_INTERVAL: f32 = 3600.0;
/// `InvokeRepeating(DeductRent, 60, 60)`
pub const RENT_CHECK: f32 = 60.0;
/// `GameTip.Styles.Error`
const STYLE_ERROR: i32 = 5;
pub const SHOP_CLOSED: (&str, &str) =
    ("rentable_shop_closed", "Your rented shop has been closed. Any remaining belongings can be retrieved from the shop.");

/// port: ItemContainer.UseAmount — of machine `vm`'s inventory, last item first.
#[crate::probe::hit]
fn use_amount(world: &mut World, vm: Entity, itemid: i32, mut amount: i32) {
    let Some(mut inv) = world.get_mut::<LootInventory>(vm) else { return };
    let mut used_up = Vec::new();
    for item in inv.0.items.iter_mut().rev().filter(|i| i.itemid == itemid && i.amount > 0) {
        if amount <= 0 {
            break;
        }
        let n = amount.min(item.amount);
        amount -= n;
        if use_item(item, n) {
            used_up.push(item.uid);
        }
    }
    for uid in used_up {
        crate::item::removes::queue_loot(world, vm, uid);
    }
    crate::base::oven_items::touch(world, vm);
    crate::deployable::display::on_loot_dirty(world, vm);
}

fn has_scrap(world: &World, vm: Entity, scrap: i32, amount: i32) -> bool {
    let held = world.get::<LootInventory>(vm).map_or(0, |inv| inv.0.items.iter().filter(|i| i.itemid == scrap).map(|i| i.amount).sum());
    held >= amount
}

/// port: RentableShop.DeductRent
#[crate::probe::hit]
pub fn deduct_rent(world: &mut World, shop: Entity) {
    let now = ctx::now(world);
    let Some(mut s) = world.get_mut::<RentableShop>(shop) else { return };
    s.next_rent_due -= now - s.last_rent_check;
    s.last_rent_check = now;
    if s.next_rent_due > 0.0 {
        return;
    }
    s.next_rent_due += RENT_INTERVAL;
    let amount = mathf::round_to_int(open::rent_per_hour(world) * vars::rent_multiplier(world, shop));
    if let (Some(vm), Some(scrap)) = (vars::machine(world, shop), open::scrap(world))
        && has_scrap(world, vm, scrap, amount)
    {
        use_amount(world, vm, scrap, amount);
        return;
    }
    close_store(world, shop, true);
    vars::set_rent_multiplier(world, shop, 1.0);
}

/// port: RentableShop.CloseStore
#[crate::probe::hit]
pub fn close_store(world: &mut World, shop: Entity, notify: bool) {
    ctx::set(world, shop, ON, false);
    if let Some(s) = world.get::<RentableShop>(shop) {
        s.intruders.clear();
    }
    on_shop_closed(world, shop, notify);
}

/// port: RentableShop.OnShopClosed
#[crate::probe::hit]
fn on_shop_closed(world: &mut World, shop: Entity, notify: bool) {
    if let Some(keeper) = vars::shopkeeper(world, shop) {
        kill(world, keeper);
        vars::set_shopkeeper(world, shop, 0);
    }
    if let Some(vm) = vars::machine(world, shop) {
        stored::save_contents_of_vending_machine_to_reclaim(world, shop, vm);
        kill(world, vm);
        vars::set_machine(world, shop, 0);
    }
    if let Some(sign) = open::shop_sign(world, shop) {
        access::lock_for(world, sign, 0);
        if state::edit(world, sign, |env, s| rsf_deploy::signs::clear_content(env, s)) {
            ctx::update(world, sign);
        }
    }
    if notify {
        let owner = vars::owner(world, shop);
        match crate::admin::find_by_id(world, owner) {
            Some(player) => crate::base::toast(world, player, STYLE_ERROR, SHOP_CLOSED),
            None => reconnect::record_toast(world, owner, STYLE_ERROR, SHOP_CLOSED.0),
        }
    }
    vars::set_owner(world, shop, 0);
    ctx::cancel(world, shop, timer(Timer::DeductRent));
}

/// port: RentableShop.Server_CloseStore
#[crate::probe::hit]
pub fn server_close_store(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let shop = rpc.target;
    if !open::is_owner(world, shop, rpc.player) {
        rpc.reject("not the owner");
        return Ok(());
    }
    close_store(world, shop, false);
    stored::retrieve_all_stored_items(world, shop, rpc.player);
    vars::set_rent_multiplier(world, shop, 1.0);
    Ok(())
}

/// port: RentableShop.ProcessRentTick
#[crate::probe::hit]
pub fn process_rent_tick(world: &mut World, _: &Arg) -> String {
    let mut shops: Vec<(usize, Entity)> = world.query::<(Entity, &RentableShop)>().iter(world).map(|(e, s)| (s.index, e)).collect();
    shops.sort_unstable();
    for (_, shop) in shops {
        if !ctx::has(world, shop, ON) {
            continue;
        }
        if let Some(mut s) = world.get_mut::<RentableShop>(shop) {
            s.next_rent_due = 0.0;
        }
        deduct_rent(world, shop);
    }
    String::new()
}
