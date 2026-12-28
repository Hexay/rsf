//! `RentableShop`: the shop a player rents (`open`), its vending machine (`machine`), its four auto-saved sync vars
//! (`vars`). `Flags.On` is "rented".

pub mod machine;
pub mod open;
pub mod vars;

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::Entity as ProtoEntity;

use super::{Handler, ctx};
use crate::base::flags::LOCKED;
use crate::persist::load::SavedRecord;
use crate::stability::LoadingSave;

pub const CLASS: &str = "RentableShop";

/// Vanilla's fields of a [`CLASS`] that no sync var holds; from `ServerInit` on, never removed.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct RentableShop {
    pub number: i32,
    /// `TimeSinceShopOpened`: the game time it counts from.
    pub opened_at: f32,
    /// `lastRentCheck`: the game time it counts from.
    pub last_rent_check: f32,
    pub next_rent_due: f32,
}

pub fn handler(key: &str) -> Option<Handler> {
    Some(match key {
        "RentableShop.Server_OpenStore" => open::open_store,
        "RentableShop.Server_Shop" => open::shop,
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
// TODO(exact): `InvokeRandomized(ClearOutOldItems, 60, 60, 10)`, with the goods kept for past owners.
#[crate::probe::hit]
fn shop_server_init(world: &mut World, e: Entity, loading: bool) {
    vars::init(world, e);
    if !loading {
        vars::set_rent_multiplier(world, e, 1.0);
    }
    world.entity_mut(e).insert(RentableShop::default());
    assign_shop_number_if_unset(world, e);
    if let Some(r) = world.get::<SavedRecord>(e).and_then(|r| r.0.rentable_shop.as_deref().cloned()) {
        load(world, e, &r);
    }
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
// TODO(exact): `savedContent` (the record keeps the stored goods) and a rented shop's `InvokeRepeating(DeductRent, 60, 60)`.
#[crate::probe::hit]
fn load(world: &mut World, e: Entity, r: &rsf_proto::generated::protobuf::RentableShop) {
    let now = ctx::now(world);
    let rented = ctx::has(world, e, crate::base::flags::ON);
    if let Some(mut s) = world.get_mut::<RentableShop>(e) {
        s.opened_at = now - r.time_since_shop_opened;
        s.number = r.shop_number;
    }
    assign_shop_number_if_unset(world, e);
    if let Some(mut s) = world.get_mut::<RentableShop>(e) {
        if rented {
            s.last_rent_check = now;
        }
        s.next_rent_due = r.next_rent_due;
    }
}

/// port: RentableShop.Save — the stored goods stay in the record; `entity::save_secrets` answers for the viewer.
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, msg: &mut ProtoEntity) {
    let Some(s) = world.get::<RentableShop>(e) else { return };
    let m = msg.rentable_shop.get_or_insert_default();
    m.next_rent_due = s.next_rent_due;
    m.time_since_shop_opened = ctx::now(world) - s.opened_at;
    m.shop_number = s.number;
}
