//! `MarketTerminal`'s two RPCs: the list of shops a drone reaches, and an order.

use bevy_ecs::prelude::*;
use rsf_deploy::vending::{do_transaction, get_total_price_for_order};
use rsf_physics::v3;
use rsf_proto::Message;
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::EntityIdList;

use super::{marketplace, terminal};
use crate::base::flags::RESERVED4;
use crate::deployable::ctx::{self, Args, ReadOr, Rpc};
use crate::deployable::display::vending::Vending;
use crate::deployable::display::vending_defs::VendingDefs;
use crate::deployable::display::vending_drone;
use crate::deployable::display::vending_env::with_machine;
use crate::deployable::display::vending_marker::{VendMarker, in_unopened_deep_sea};
use crate::entity::Networkable;
use crate::entity::rpc_server::RpcError;
use crate::gather::give::{GiveReason, give_item};
use crate::loot::LootInventory;

/// `_deliveryEligible` is computed at most this often, s.
const ELIGIBLE_AGE: f32 = 5.0;
/// `VendingMachine.IsBroadcasting`
const BROADCASTING: i32 = RESERVED4;
const RED_NORMAL: i32 = 1;

/// port: MarketTerminal.Server_TryOpenMarket
#[crate::probe::hit]
pub fn try_open_market(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let e = rpc.target;
    if !terminal::can_player_interact(world, e, rpc.player) || terminal::marketplace_of(world, e).is_none() {
        return Ok(());
    }
    let entity_ids = delivery_eligible(world, e).into_iter().map(NetworkableId).collect();
    let bytes = EntityIdList { entity_ids }.to_bytes().unwrap_or_default();
    ctx::rpc_player(world, e, rpc.player, "Client_OpenMarket", Args(bytes));
    Ok(())
}

/// port: MarketTerminal.GetDeliveryEligibleVendingMachines — the static list, at most 5 s old.
#[crate::probe::hit]
fn delivery_eligible(world: &mut World, e: Entity) -> Vec<u64> {
    let now = crate::sim::realtime(world);
    let kept = world.get_resource::<VendingDefs>().and_then(|d| d.delivery_eligible.as_ref());
    if let Some((_, list)) = kept.filter(|(at, _)| now - at < ELIGIBLE_AGE) {
        return list.clone();
    }
    // `serverMapMarkers` is in InitShared order; a replay's own ids lie above the recorded ones, so the frame goes first.
    // TODO(exact): after a load that is the save's order, not the net ids'
    let mut q = world.query::<(&Networkable, &VendMarker)>();
    let mut markers: Vec<(u64, u64, u64)> = q.iter(world).filter_map(|(n, m)| Some((n.creation_frame, n.id.0, m.vm?))).collect();
    markers.sort_unstable();
    let list: Vec<u64> = markers.into_iter().map(|m| m.2).filter(|&id| is_eligible(world, e, id)).collect();
    if let Some(mut d) = world.get_resource_mut::<VendingDefs>() {
        d.delivery_eligible = Some((now, list.clone()));
    }
    list
}

fn is_eligible(world: &mut World, terminal: Entity, id: u64) -> bool {
    let Some(vm) = crate::farming::entity_of(world, id) else { return false };
    let deep = world.get::<crate::entity::Transform>(vm).map(|t| t.position.into());
    if deep.is_some_and(|p| in_unopened_deep_sea(world, p)) || ctx::is(world, vm, "RentableShopVendingMachine") {
        return false;
    }
    if ctx::is(world, vm, "NPCVendingMachine") {
        return true;
    }
    let Some(c) = vending_drone::config(world, terminal, "config") else { return false };
    ctx::has(world, vm, BROADCASTING)
        && (vending_drone::accessible(world, vm, &c, c.offset)
            || vending_drone::accessible(world, vm, &c, c.offset + v3(0.0, 0.0, c.max_distance)))
}

/// port: MarketTerminal.CanPlayerAffordOrderAndDeliveryFee
#[crate::probe::hit]
fn can_afford(world: &mut World, e: Entity, player: Entity, vm: Entity, index: usize, n: i32) -> bool {
    let (scrap, fee) = (terminal::currency(world, e), terminal::int_field(world, e, "deliveryFeeAmount"));
    let buyer = ctx::net_id(world, player);
    with_machine(world, vm, |env, m| {
        let held: i32 = env.buyer_items(buyer, scrap).iter().map(|s| s.amount).sum();
        let Some(o) = m.orders.get(index).cloned() else { return false };
        let price = get_total_price_for_order(env, o.currency_amount_per_item, o.price_multiplier).wrapping_mul(n);
        held >= fee && !(o.currency_id == scrap && !o.currency_is_bp && held < fee.wrapping_add(price))
    })
    .unwrap_or(false)
}

/// port: VendingMachine.GetSlotsRequiredForTransaction
#[crate::probe::hit]
fn slots_required(world: &World, vm: Entity, index: usize, n: i32) -> Option<i32> {
    let o = world.get::<Vending>(vm)?.m.orders.get(index)?;
    let want = o.item_to_sell_amount.wrapping_mul(n);
    let stackable = world.resource::<crate::truth::ItemDefinitions>().get(o.item_to_sell_id)?.stackable;
    Some(if stackable <= 1 { want } else { want / stackable })
}

/// port: CheckItem.CanFitSimple(ItemContainer,int)
#[crate::probe::hit]
fn can_fit_simple(world: &World, e: Entity, slots: i32) -> bool {
    let Some(LootInventory(c)) = world.get(e) else { return false };
    !c.is_full() && c.capacity - i32::try_from(c.items.len()).unwrap_or(i32::MAX) >= slots
}

/// port: MarketTerminal.Server_Purchase
#[crate::probe::hit]
pub fn purchase(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let (e, player) = (rpc.target, rpc.player);
    if !terminal::can_player_interact(world, e, player) {
        return Ok(());
    }
    let Some(market) = terminal::marketplace_of(world, e) else { return Ok(()) };
    let mut r = rpc.read();
    let (id, index, n) = (r.u64().or_kick(rpc)?, r.i32().or_kick(rpc)?, r.i32().or_kick(rpc)?);
    let Some(vm) = crate::farming::entity_of(world, id) else { return Ok(()) };
    let orders = world.get::<Vending>(vm).map_or(0, |v| v.m.orders.len());
    let Some(i) = usize::try_from(index).ok().filter(|&i| i < orders) else { return Ok(()) };
    let full = world.get::<LootInventory>(e).is_none_or(|c| c.0.is_full());
    if n <= 0 || full || !delivery_eligible(world, e).contains(&id) {
        return Ok(());
    }
    if !marketplace::can_accept_order(world, market) {
        ctx::toast(world, player, RED_NORMAL, "marketterminal.nopower", "This drone marketplace is out of power. Can't process sale.");
        return Ok(());
    }
    if !can_afford(world, e, player, vm, i, n) {
        return Ok(());
    }
    if slots_required(world, vm, i, n).is_some_and(|s| !can_fit_simple(world, e, s)) {
        ctx::toast(world, player, RED_NORMAL, "marketterminal.cantfit", "This drone marketplace is full. Can't process sale.");
        return Ok(());
    }
    let (scrap, fee) = (terminal::currency(world, e), terminal::int_field(world, e, "deliveryFeeAmount"));
    crate::building::pay::take(world, player, scrap, fee);
    show_item_notice(world, e, player, scrap, fee.wrapping_neg(), false);
    let (buyer, target) = (ctx::net_id(world, player), ctx::net_id(world, e));
    let sold = with_machine(world, vm, |env, m| {
        m.target = Some(target);
        let sold = do_transaction(env, m, buyer, index, n);
        m.target = None;
        sold
    });
    if sold == Some(true) {
        terminal::restrict_to_player(world, e, player);
        terminal::register_order(world, e, player, vm);
    } else if let Some(item) = crate::item_create::create(world, scrap, fee) {
        give_item(world, player, item, GiveReason::Generic);
    }
    Ok(())
}

/// port: MarketTerminal.OnCurrencyRemoved
/// port: MarketTerminal.OnItemPurchased
#[crate::probe::hit]
pub fn show_item_notice(world: &mut World, e: Entity, player: Entity, itemid: i32, amount: i32, bought: bool) {
    ctx::rpc_player(world, e, player, "Client_ShowItemNotice", Args::new().i32(itemid).i32(amount).bool(bought));
}
