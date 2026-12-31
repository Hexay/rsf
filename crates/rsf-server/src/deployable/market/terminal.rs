//! `MarketTerminal`: customer, pending orders and claiming. The state is `Restored.market_terminal`; its two kinds of
//! `timeUntilExpiry` hold the clock time they run out at, and [`save`] writes what is left.

use bevy_ecs::prelude::*;
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, MarketTerminal, MarketTerminalPendingOrder};

use super::{Timer, marketplace, timer};
use crate::base::flags::{RESERVED1, RESERVED3, RESERVED4};
use crate::deployable::ctx::{self, Args};
use crate::deployable::display::vending_items::{move_into_gated, stock_gate};
use crate::entity::saved::Restored;
use crate::entity::save::SaveInfo;
use crate::item::Item;
use crate::item::container::Accept;
use crate::loot::LootInventory;
use crate::loot::panel::Looting;
use crate::truth::ItemDefinitions;

pub const CLASS: &str = "MarketTerminal";
/// `Flag_HasItems`: the goods can be claimed.
const HAS_ITEMS: i32 = RESERVED1;
const INVENTORY_FULL: i32 = RESERVED3;
const MARKETPLACE_HAS_POWER: i32 = RESERVED4;

pub fn state(world: &World, e: Entity) -> Option<&MarketTerminal> {
    world.get::<Restored>(e)?.0.market_terminal.as_deref()
}

pub(super) fn state_mut(world: &mut World, e: Entity) -> Option<Mut<'_, MarketTerminal>> {
    world.get_mut::<Restored>(e)?.filter_map_unchanged(|r| r.0.market_terminal.as_deref_mut())
}

pub fn int_field(world: &World, e: Entity, name: &str) -> i32 {
    let v = ctx::prefab(world, e).and_then(|p| p.io.as_ref()?.get(name)?.as_i64());
    v.and_then(|v| i32::try_from(v).ok()).unwrap_or(0)
}

/// `deliveryFeeAmount`: `dronetax`'s, else the prefab's.
pub fn fee(world: &World, e: Entity) -> i32 {
    state(world, e).map(|t| t.delivery_fee_amount).filter(|&n| n != 0).unwrap_or_else(|| int_field(world, e, "deliveryFeeAmount"))
}

/// `deliveryFeeCurrency.itemid`: `dronetax`'s, else the prefab's.
pub fn currency(world: &World, e: Entity) -> i32 {
    if let Some(set) = state(world, e).map(|t| t.delivery_fee_currency).filter(|&id| id != 0) {
        return set;
    }
    let name = ctx::prefab(world, e).and_then(|p| p.io.as_ref()?.get("deliveryFeeCurrency")?.as_str()?.strip_prefix("item:"));
    name.and_then(|n| world.resource::<ItemDefinitions>().by_name(n)).map_or(0, |d| d.itemid)
}

/// The marketplace is the parent it was spawned under (`Setup(this)`), for good.
pub fn marketplace_of(world: &World, e: Entity) -> Option<Entity> {
    crate::children::parent_of(world, e).filter(|&m| ctx::is(world, m, marketplace::CLASS))
}

/// Turns the times left of a loaded record into clock times; a spawned terminal has no customer.
/// port: MarketTerminal.Load
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    let loaded = world.get::<crate::persist::load::SavedRecord>(e).is_some();
    let now = ctx::now(world);
    if let Some(mut inv) = world.get_mut::<LootInventory>(e) {
        inv.0.accept = Accept::Never;
    }
    let Some(mut r) = world.get_mut::<Restored>(e) else { return };
    let t = r.0.market_terminal.get_or_insert_with(Default::default);
    if loaded {
        t.time_until_expiry += now;
        for o in &mut t.orders {
            o.time_until_expiry += now;
        }
        // TODO(exact): vanilla starts no expiry check at load, so a loaded order waits for the next order's or its drone's
    } else {
        // the template's record names the marketplace of the world it was dumped in
        t.marketplace_id = NetworkableId(0);
        (t.customer_steam_id, t.customer_name, t.time_until_expiry) = (0, None, 0.0);
        (t.delivery_fee_amount, t.delivery_fee_currency) = (0, 0);
        t.orders.clear();
    }
}

/// `entid dronetax`: a tax amount, or else an item's partial name, on a terminal or all of a marketplace's.
pub fn set_drone_tax(world: &mut World, e: Entity, value: &str) -> String {
    let terminals = if ctx::is(world, e, marketplace::CLASS) {
        let all = crate::children::children_of(world, e);
        all.into_iter().filter(|&t| ctx::is(world, t, CLASS)).collect()
    } else {
        vec![e]
    };
    let amount = value.trim().parse::<i32>().ok().filter(|&n| n > 0);
    let item = world.resource::<ItemDefinitions>().by_partial_name(value).map(|d| (d.itemid, d.shortname.clone()));
    let mut reply = String::new();
    for t in terminals {
        let Some(mut state) = state_mut(world, t) else { continue };
        reply = match (amount, &item) {
            (Some(n), _) => {
                state.delivery_fee_amount = n;
                format!("Set drone tax to '{n}'")
            }
            (None, Some((id, name))) => {
                state.delivery_fee_currency = *id;
                format!("Set drone tax item to '{name}'")
            }
            (None, None) => {
                reply = format!("'{value}' is not a tax amount or valid item!");
                continue;
            }
        };
        ctx::update(world, t);
    }
    reply
}

/// port: MarketTerminal.Setup
#[crate::probe::hit]
pub fn setup(world: &mut World, e: Entity, marketplace: Entity) {
    let id = NetworkableId(ctx::net_id(world, marketplace));
    if let Some(mut t) = state_mut(world, e) {
        t.marketplace_id = id;
    }
}

/// port: MarketTerminal.Save
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    let Some(t) = msg.market_terminal.as_mut() else { return };
    t.time_until_expiry -= info.time;
    for o in &mut t.orders {
        o.time_until_expiry -= info.time;
    }
    (t.delivery_fee_amount, t.delivery_fee_currency) =
        if info.for_disk { (0, 0) } else { (fee(world, e), currency(world, e)) };
}

/// port: MarketTerminal.CanPlayerInteract — no customer, an expired one, or the customer.
#[crate::probe::hit]
pub fn can_player_interact(world: &World, e: Entity, player: Entity) -> bool {
    let Some(t) = state(world, e) else { return true };
    let left = t.time_until_expiry - ctx::now(world);
    t.customer_steam_id == 0 || left <= 0.0 || ctx::userid(world, player) == t.customer_steam_id
}

/// port: MarketTerminal.Server_SetMarketplaceHasPower
#[crate::probe::hit]
pub fn set_marketplace_has_power(world: &mut World, e: Entity, power: bool) {
    ctx::set(world, e, MARKETPLACE_HAS_POWER, power);
}

/// port: MarketTerminal.HasPendingOrderFor
#[crate::probe::hit]
fn has_pending_order_for(world: &World, e: Entity, vm: u64) -> bool {
    state(world, e).is_some_and(|t| t.orders.iter().any(|o| o.vending_machine_id.0 == vm))
}

/// port: MarketTerminal.RegisterOrder
#[crate::probe::hit]
pub fn register_order(world: &mut World, e: Entity, player: Entity, vending_machine: Entity) {
    let vending_machine_id = ctx::net_id(world, vending_machine);
    if has_pending_order_for(world, e, vending_machine_id) {
        return;
    }
    let Some(market) = marketplace_of(world, e) else { return };
    let Some(drone) = marketplace::send_drone(world, market, player, e, vending_machine) else {
        tracing::error!("marketplace: failed to spawn delivery drone");
        return;
    };
    let order = MarketTerminalPendingOrder {
        vending_machine_id: NetworkableId(vending_machine_id),
        drone_id: NetworkableId(ctx::net_id(world, drone)),
        time_until_expiry: ctx::now(world) + int_field(world, e, "orderTimeout") as f32,
    };
    if let Some(mut t) = state_mut(world, e) {
        t.orders.push(order);
    }
    check_for_expired_orders(world, e);
    update_has_items(world, e, false);
    ctx::update_now(world, e);
}

/// port: MarketTerminal.CompleteOrder
#[crate::probe::hit]
pub fn complete_order(world: &mut World, e: Entity, vending_machine_id: u64) {
    let Some(mut t) = state_mut(world, e) else { return };
    let Some(i) = t.orders.iter().position(|o| o.vending_machine_id.0 == vending_machine_id) else {
        tracing::error!("Completed market order that doesn't exist?");
        return;
    };
    t.orders.remove(i);
    check_for_expired_orders(world, e);
    update_has_items(world, e, false);
    ctx::update_now(world, e);
}

/// port: MarketTerminal.CheckForExpiredOrders
#[crate::probe::hit]
pub fn check_for_expired_orders(world: &mut World, e: Entity) {
    let now = ctx::now(world);
    let orders = state(world, e).map(|t| t.orders.clone()).unwrap_or_default();
    if orders.is_empty() {
        ctx::cancel(world, e, timer(Timer::CheckForExpiredOrders));
        return;
    }
    let (expired, open): (Vec<_>, Vec<_>) = orders.into_iter().partition(|o| o.time_until_expiry - now <= 0.0);
    let next = open.iter().map(|o| o.time_until_expiry - now).reduce(f32::min);
    for o in &expired {
        let drone = crate::farming::entity_of(world, o.drone_id.0).filter(|&d| ctx::is(world, d, marketplace::DRONE));
        if let Some(d) = drone {
            crate::entity::kill::kill(world, d);
        }
    }
    if !expired.is_empty() {
        if let Some(mut t) = state_mut(world, e) {
            t.orders = open;
        }
        update_has_items(world, e, false);
        ctx::update(world, e);
    }
    if let Some(left) = next {
        ctx::invoke(world, e, timer(Timer::CheckForExpiredOrders), left);
    }
}

/// port: MarketTerminal.RestrictToPlayer
#[crate::probe::hit]
pub fn restrict_to_player(world: &mut World, e: Entity, player: Entity) {
    let user = ctx::userid(world, player);
    let expiry = ctx::now(world) + int_field(world, e, "lockToCustomerDuration") as f32;
    let name = crate::entity::player_state::display_name(world, player);
    let Some(mut t) = state_mut(world, e) else { return };
    let new = t.customer_steam_id != user;
    t.time_until_expiry = expiry;
    if new {
        (t.customer_steam_id, t.customer_name) = (user, name);
        ctx::update_now(world, e);
    } else {
        ctx::update(world, e);
    }
    ctx::rpc_group(world, e, "Client_CloseMarketUI", Args::new().u64(user));
    remove_any_looters(world, e);
}

/// port: MarketTerminal.RemoveAnyLooters
#[crate::probe::hit]
fn remove_any_looters(world: &mut World, e: Entity) {
    let mut q = world.query::<(Entity, &Looting)>();
    let looters: Vec<Entity> = q.iter(world).filter(|(_, l)| l.source == Some(e)).map(|(p, _)| p).collect();
    for p in looters {
        crate::loot::panel::clear(world, p);
    }
}

/// port: MarketTerminal.ClearRestriction
#[crate::probe::hit]
fn clear_restriction(world: &mut World, e: Entity) {
    let now = ctx::now(world);
    let Some(mut t) = state_mut(world, e).filter(|t| t.customer_steam_id != 0) else { return };
    (t.customer_steam_id, t.customer_name, t.time_until_expiry) = (0, None, now);
    ctx::update_now(world, e);
}

/// port: MarketTerminal.UpdateHasItems
#[crate::probe::hit]
fn update_has_items(world: &mut World, e: Entity, send_network_update: bool) {
    let Some(LootInventory(c)) = world.get(e) else { return };
    let (items, full) = (!c.items.is_empty(), c.is_full());
    let pending = state(world, e).is_some_and(|t| !t.orders.is_empty());
    let mut changed = ctx::set_local(world, e, HAS_ITEMS, items && !pending);
    changed |= ctx::set_local(world, e, INVENTORY_FULL, full);
    if send_network_update && changed {
        ctx::update(world, e);
    }
    if !items && !pending {
        clear_restriction(world, e);
    }
}

/// `MoveToContainer(targetContainer)` of a bought item, else its Drop: the item's amount after it (0: merged).
pub fn take_in(world: &mut World, e: Entity, item: Item) -> i32 {
    let (id, amount) = (item.uid, item.amount);
    let mut gate = stock_gate(world, e, &item);
    let moved = world.resource_scope(|world, defs: Mut<ItemDefinitions>| {
        let mut inv = world.get_mut::<LootInventory>(e)?;
        let moved = move_into_gated(&mut inv.0, &defs, item, &mut gate);
        Some((moved, inv.0.find(id).map_or(0, |i| inv.0.items[i].amount)))
    });
    match moved {
        Some((Ok(()), left)) => {
            on_item_added_or_removed(world, e);
            left
        }
        Some((Err(item), _)) => {
            let left = item.amount;
            let (p, v) = crate::loot::drop_point(world, e);
            crate::entity::world_item::drop_moving(world, item, p.into(), v);
            left
        }
        None => amount,
    }
}

/// port: MarketTerminal.OnItemAddedOrRemoved
#[crate::probe::hit]
pub fn on_item_added_or_removed(world: &mut World, e: Entity) {
    update_has_items(world, e, true);
}
