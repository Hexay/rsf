//! `rsf.call` / `rsf.set` / `rsf.give` on vending machines and shop fronts for `+rsf.scenario`
//! (data/scenarios/vending.txt).

use bevy_ecs::prelude::*;
use rsf_deploy::vending::{self as vend, shopfront as sf};

use super::shopfront::{Traders, with_shop};
use super::vending::Vending;
use super::vending_env::{WorldEnv, with_machine};
use crate::deployable::ctx;
use crate::entity::inventory::PlayerInventory;
use crate::loot::{CustomerInventory, LootInventory};
use crate::truth::ItemDefinitions;

fn reply(b: bool) -> String {
    if b { "True".into() } else { "False".into() }
}

/// `None`: not a vending or shop front method. `player`: the first argument's tagged entity.
pub fn call(world: &mut World, e: Entity, method: &str, args: &[String], player: Option<Entity>) -> Option<String> {
    let int = |i: usize| args.get(i).and_then(|a| a.parse::<i64>().ok()).unwrap_or(0);
    let flag = |i: usize| args.get(i).is_some_and(|a| a.eq_ignore_ascii_case("true"));
    let p = player.map(|p| ctx::net_id(world, p));
    if world.get::<CustomerInventory>(e).is_some() {
        return shop_call(world, e, method, p);
    }
    world.get::<Vending>(e)?;
    let done = String::new;
    Some(match method {
        "AddSellOrder" => {
            let (a, b, c, d) = (int(0) as i32, int(1) as i32, int(2) as i32, int(3) as i32);
            with_machine(world, e, |env, m| vend::add_sell_order(env, m, a, b, c, d, int(4) as u8, int(5) as u64, int(6) as u64));
            done()
        }
        "RefreshSellOrderStockLevel" => {
            with_machine(world, e, |env, m| vend::refresh_sell_order_stock_level(env, m, None));
            done()
        }
        "OutOfStock" => reply(with_machine(world, e, |env, m| vend::out_of_stock(env, m))?),
        "CanSellOrBuyItem" => reply(with_machine(world, e, |env, m| vend::can_sell_or_buy_item(env, m, int(0) as i32, int(1) as i32))?),
        "DoTransaction" => {
            let buyer = p?;
            reply(with_machine(world, e, |env, m| vend::do_transaction(env, m, buyer, int(1) as i32, int(2) as i32))?)
        }
        "UpdateMapMarker" => {
            with_machine(world, e, |env, m| vend::update_map_marker(env, m, false));
            done()
        }
        "ClearPendingOrder" => {
            with_machine(world, e, vend::clear_pending_order);
            done()
        }
        "UpdateEmptyFlag" => {
            with_machine(world, e, vend::update_empty_flag);
            done()
        }
        "GetMaxStock" => with_machine(world, e, |env, m| vend::get_max_stock(env, m, int(0) as i32))?.to_string(),
        "GetBPState" => with_machine(world, e, |env, m| vend::get_bp_state(env, m, flag(0), flag(1)))?.to_string(),
        "HourCheck" => {
            super::vending_load::hour_check(world, e);
            done()
        }
        _ => return None,
    })
}

fn shop_call(world: &mut World, e: Entity, method: &str, p: Option<u64>) -> Option<String> {
    let need = || p.ok_or(());
    Some(match method {
        "AcceptClicked" => {
            with_shop(world, e, |env, s| sf::accept_clicked(env, s, p));
            String::new()
        }
        "CancelClicked" => {
            with_shop(world, e, |env, s| sf::cancel_clicked(env, s, p));
            String::new()
        }
        "ResetTrade" => {
            with_shop(world, e, sf::reset_trade);
            String::new()
        }
        "IsTradingPlayer" => reply(with_shop(world, e, |env, s| sf::is_trading_player(env, s, p))?),
        "LootEligable" => reply(with_shop(world, e, |env, s| sf::loot_eligable(env, s, p))?),
        "PlayerInVendorPos" => {
            let p = need().ok()?;
            reply(with_shop(world, e, |env, s| sf::player_in_vendor_pos(env, s, p))?)
        }
        "PlayerInCustomerPos" => {
            let p = need().ok()?;
            reply(with_shop(world, e, |env, s| sf::player_in_customer_pos(env, s, p))?)
        }
        _ => return None,
    })
}

/// `rsf.set` of a shop front's trader or an NPC machine's `timeToNextSalesUpdate`.
pub fn set(world: &mut World, e: Entity, field: &str, value: &str, other: Option<Entity>) -> Option<bool> {
    match field {
        "vendorPlayer" | "customerPlayer" => {
            let id = other.map(|o| ctx::net_id(world, o));
            let mut t = world.get::<Traders>(e).copied().unwrap_or_default();
            if field == "vendorPlayer" { t.vendor = id } else { t.customer = id }
            world.entity_mut(e).insert(t);
            Some(true)
        }
        "timeToNextSalesUpdate" => {
            let v = value.parse::<f32>().ok()?;
            let mut vm = world.get_mut::<Vending>(e)?;
            vm.m.npc.as_mut()?.time_to_next_sales_update = v;
            Some(true)
        }
        _ => None,
    }
}

/// `rsf.give <tag> <shortname> <amount>`: a player's `GiveItem` or a container's
/// `MoveToContainer`; a machine's `OnInventoryDirty` follows. A shop front refuses both sides
/// (`CanAcceptVendorItem` / `CanAcceptCustomerItem`: a new item has no owner player).
pub fn give(world: &mut World, e: Entity, shortname: &str, amount: i32) -> bool {
    if world.get::<CustomerInventory>(e).is_some() {
        return false;
    }
    let Some(itemid) = world.resource::<ItemDefinitions>().by_name(shortname).map(|d| d.itemid) else { return false };
    // ItemManager.Create: held entity and contents as vanilla's give makes them
    let Some(mut item) = crate::item_create::create(world, itemid, amount) else { return false };
    if world.get::<PlayerInventory>(e).is_some() {
        return crate::gather::give::place(world, e, item, |c, defs, item| c.give(defs, item, None)).is_ok();
    }
    crate::entity::held_parent::on_entered_loot(world, &mut item, Some(e));
    let ok = world.resource_scope(|world, defs: Mut<ItemDefinitions>| {
        world.get_mut::<LootInventory>(e).is_some_and(|mut c| super::vending_items::move_into(&mut c.0, &defs, item).is_ok())
    });
    if ok && world.get::<Vending>(e).is_some() {
        let id = ctx::net_id(world, e);
        vend::on_inventory_dirty(&mut WorldEnv(world), id);
    }
    ok
}
