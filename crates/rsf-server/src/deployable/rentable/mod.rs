//! `RentableShop`: the shop a player rents (`open`), its vending machine (`machine`), the rent and its end (`close`),
//! the goods kept for a past owner (`stored`), the intruders (`break_in`), its four auto-saved sync vars (`vars`).
//! `Flags.On` is "rented".

pub mod break_in;
pub mod close;
pub mod colliders;
mod fields;
pub mod machine;
pub mod open;
pub mod reconnect;
pub mod stored;
pub mod vars;

use bevy_ecs::prelude::*;
use rsf_nav::dict::Dict;
use rsf_proto::generated::protobuf::Entity as ProtoEntity;

use super::{Handler, ctx};
use crate::base::flags::LOCKED;
use crate::persist::load::SavedRecord;
use crate::stability::LoadingSave;

pub const CLASS: &str = "RentableShop";

/// Vanilla's fields of a [`CLASS`] that no sync var holds; from `ServerInit` on, never removed.
#[derive(Component, Debug, Default)]
pub struct RentableShop {
    pub number: i32,
    /// `TimeSinceShopOpened`: the game time it counts from.
    pub opened_at: f32,
    /// `lastRentCheck`: the game time it counts from.
    pub last_rent_check: f32,
    pub next_rent_due: f32,
    /// The place in `AllShops`.
    pub index: usize,
    /// `savedContent`, by owner.
    pub saved: Dict<u64, stored::Stored>,
    /// `breakInStarts`: by user, the game time it counts from.
    pub break_in_starts: Dict<u64, f32>,
    pub intruders: break_in::Intruders,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Timer {
    /// `DeductRent` (repeating)
    DeductRent,
    /// `ClearOutOldItems` (randomized)
    ClearOutOldItems,
    /// on the player
    ProcessReconnectToast,
    ClearIntruder,
}

impl Timer {
    pub const ALL: [Self; 4] = [Self::DeductRent, Self::ClearOutOldItems, Self::ProcessReconnectToast, Self::ClearIntruder];

    pub fn method(self) -> &'static str {
        match self {
            Self::DeductRent => "RentableShop.DeductRent",
            Self::ClearOutOldItems => "RentableShop.ClearOutOldItems",
            Self::ProcessReconnectToast => "BasePlayer.ProcessReconnectToast",
            Self::ClearIntruder => "RentableShop.ClearIntruder",
        }
    }
}

fn timer(t: Timer) -> super::Timer {
    super::Timer::Rentable(t)
}

pub fn run_timer(world: &mut World, e: Entity, t: Timer) {
    match t {
        Timer::DeductRent => {
            // before the run, which cancels it when the shop closes
            ctx::rearm(world, e, timer(t), close::RENT_CHECK);
            close::deduct_rent(world, e);
        }
        Timer::ClearOutOldItems => {
            stored::clear_out_old_items(world, e);
            ctx::rearm_randomized(world, e, timer(t), 60.0, (t.method(), 10.0));
        }
        Timer::ProcessReconnectToast => reconnect::process_reconnect_toast(world, e),
        Timer::ClearIntruder => break_in::clear_intruder(world, e),
    }
}

pub fn handler(key: &str) -> Option<Handler> {
    Some(match key {
        "RentableShop.Server_OpenStore" => open::open_store,
        "RentableShop.Server_CloseStore" => close::server_close_store,
        "RentableShop.Server_RetrieveAllStoredItems" => stored::retrieve,
        "RentableShop.Server_Shop" => open::shop,
        "RentableShop.BreakIn" => break_in::break_in,
        "RentableShop.Server_OpenStoreInventory" => machine::open_store_inventory,
        "RentableShop.Server_OpenVendingAdmin" => machine::open_vending_admin,
        "RentableShopVendingMachine.RPC_Broadcast" => machine::broadcast,
        "RentableShopVendingMachine.RPC_AddSellOrderRelaxedDistance" => machine::add_sell_order,
        "RentableShopVendingMachine.RPC_UpdateShopNameDistanceCheckOnly" => machine::update_shop_name,
        "RentableShopVendingMachine.RPC_BuyItem" => machine::buy_item,
        "RentableShopVendingMachine.RPC_RequestLongTermData" => machine::request_long_term_data,
        "RentableShopVendingMachine.RPC_RequestPurchaseData" => machine::request_purchase_data,
        "RentableShopVendingMachine.RPC_DeleteSellOrderDistanceCheckOnly" => machine::delete_sell_order,
        "RentableShopVendingMachine.RPC_DeleteAllSellOrdersDistanceCheckOnly" => machine::delete_all_sell_orders,
        _ => return None,
    })
}

pub fn server_init(world: &mut World, e: Entity) {
    let loading = world.contains_resource::<LoadingSave>();
    if ctx::is(world, e, CLASS) {
        shop_server_init(world, e, loading);
    } else if !loading && ctx::is(world, e, "Signage") && crate::children::parent_of(world, e).is_some_and(|p| ctx::is(world, p, CLASS)) {
        post_init_shared(world, e);
    }
}

/// port: RentableShop.PostInitShared — `ShopSignEntity.LockSign(null)`, on the sign as it spawns: ours has no sign
/// before that, and vanilla's sends nothing yet.
#[crate::probe::hit]
fn post_init_shared(world: &mut World, sign: Entity) {
    ctx::set_local(world, sign, LOCKED, true);
}

/// port: RentableShop.ServerInit
#[crate::probe::hit]
fn shop_server_init(world: &mut World, e: Entity, loading: bool) {
    vars::init(world, e);
    if !loading {
        vars::set_rent_multiplier(world, e, 1.0);
    }
    let index = world.query::<&RentableShop>().iter(world).count();
    world.entity_mut(e).insert(RentableShop { index, ..Default::default() });
    assign_shop_number_if_unset(world, e);
    if let Some(r) = world.get::<SavedRecord>(e).and_then(|r| r.0.rentable_shop.as_deref().cloned()) {
        load(world, e, &r);
    }
    ctx::invoke_randomized(world, e, timer(Timer::ClearOutOldItems), 60.0, 60.0, 10.0);
}

/// port: RentableShop.AssignShopNumberIfUnset
#[crate::probe::hit]
fn assign_shop_number_if_unset(world: &mut World, e: Entity) {
    if world.get::<RentableShop>(e).is_none_or(|s| s.number != 0) {
        return;
    }
    let highest = world.query::<&RentableShop>().iter(world).fold(0, |n, s| n.max(s.number));
    if let Some(mut s) = world.get_mut::<RentableShop>(e) {
        s.number = highest.wrapping_add(1);
    }
}

/// port: RentableShop.Load
#[crate::probe::hit]
fn load(world: &mut World, e: Entity, r: &rsf_proto::generated::protobuf::RentableShop) {
    let now = ctx::now(world);
    let rented = ctx::has(world, e, crate::base::flags::ON);
    if let Some(mut s) = world.get_mut::<RentableShop>(e) {
        s.opened_at = now - r.time_since_shop_opened;
        s.number = r.shop_number;
    }
    assign_shop_number_if_unset(world, e);
    let saved = stored::load(world, r);
    if let Some(mut s) = world.get_mut::<RentableShop>(e) {
        s.saved = saved;
        if rented {
            s.last_rent_check = now;
        }
        s.next_rent_due = r.next_rent_due;
    }
    if rented {
        ctx::invoke_repeating(world, e, timer(Timer::DeductRent), close::RENT_CHECK, close::RENT_CHECK);
    }
}

/// port: RentableShop.DoServerDestroy — `AllShops.Remove` moves the last shop into the gap.
#[crate::probe::hit]
pub fn do_server_destroy(world: &mut World, e: Entity) {
    let Some(mut s) = world.get_mut::<RentableShop>(e) else { return };
    let index = s.index;
    let mut saved = std::mem::take(&mut s.saved);
    let owners: Vec<u64> = saved.iter().map(|(&id, _)| id).collect();
    let kept = owners.iter().filter_map(|id| saved.remove(id)).collect();
    world.entity_mut(e).remove::<RentableShop>();
    if let Some(mut last) = world.query::<&mut RentableShop>().iter_mut(world).max_by_key(|s| s.index)
        && last.index > index
    {
        last.index = index;
    }
    stored::destroy(world, kept);
}

/// port: RentableShop.Save
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, info: crate::entity::save::SaveInfo, msg: &mut ProtoEntity) {
    let Some(s) = world.get::<RentableShop>(e) else { return };
    let m = msg.rentable_shop.get_or_insert_default();
    m.next_rent_due = s.next_rent_due;
    m.time_since_shop_opened = ctx::now(world) - s.opened_at;
    m.shop_number = s.number;
    if info.for_disk {
        stored::save(s, m);
        return;
    }
    let user = crate::base::viewer_userid(world, info.for_connection);
    m.has_stored_items = s.saved.get(&user).is_some();
    m.is_local_player_intruder = break_in::is_intruder(world, e, user);
}
