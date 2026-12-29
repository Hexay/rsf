//! Renting a shop: who may, what it costs, the machine, keeper and sign it opens with; its customers' panel.

use bevy_ecs::prelude::*;
use rsf_unity::mathf;

use super::{RentableShop, Timer, close, timer, vars};
use crate::base::flags::{ON, RESERVED3};
use crate::building::pay;
use crate::children::parenting::set_parent;
use crate::conn::convars;
use crate::deployable::ctx::{self, Rpc};
use crate::deployable::display::{vending, vending_invisible, vending_items};
use crate::deployable::signs::access;
use crate::entity::bounds::StoredRotation;
use crate::entity::rpc_server::RpcError;
use crate::entity::spawn::{create_prefab_with, finish_entity};
use crate::math::Vec3;
use crate::truth::{ItemDefinitions, Prefabs};

const INITIAL_RENT_HOURS: f32 = 12.0;
const ONLY_ONE_SHOP: (&str, &str) = ("rentable_shop_one_shop_allowed", "You may only open one shop at a time.");

pub(super) fn scrap(world: &World) -> Option<i32> {
    world.resource::<ItemDefinitions>().by_name("scrap").map(|d| d.itemid)
}

pub(super) fn rent_per_hour(world: &World) -> f32 {
    convars::int(world, "rentableshop.scrapperhourrent", 10) as f32
}

fn initial_fee(world: &World) -> f32 {
    convars::int(world, "rentableshop.initialscrapfee", 100) as f32
}

/// port: RentableShop.IsOwner
#[crate::probe::hit]
pub fn is_owner(world: &World, shop: Entity, player: Entity) -> bool {
    ctx::userid(world, player) == vars::owner(world, shop)
}

/// port: RentableShop.get_IsShopRecentlyOpened
#[crate::probe::hit]
fn is_shop_recently_opened(world: &World, shop: Entity) -> bool {
    let hours = convars::float(world, "rentableshop.protectionfromtakeoverhours", 6.0);
    let opened = world.get::<RentableShop>(shop).map_or(0.0, |s| s.opened_at);
    ctx::has(world, shop, ON) && ctx::now(world) - opened < hours * 60.0 * 60.0
}

/// port: RentableShop.DoesPlayerOwnRentableShop(UInt64)
#[crate::probe::hit]
fn does_player_own_rentable_shop(world: &mut World, id: u64) -> bool {
    let shops: Vec<Entity> = world.query_filtered::<Entity, With<RentableShop>>().iter(world).collect();
    shops.into_iter().any(|s| ctx::has(world, s, ON) && vars::owner(world, s) == id)
}

/// port: RentableShop.CalculateScrapCosts — its `total`.
#[crate::probe::hit]
fn calculate_scrap_costs(world: &World, shop: Entity, player: Entity) -> i32 {
    let mut multi = vars::rent_multiplier(world, shop);
    if ctx::has(world, shop, ON) && !is_owner(world, shop, player) {
        multi += 1.0;
    }
    mathf::round_to_int((rent_per_hour(world) * INITIAL_RENT_HOURS + initial_fee(world)) * multi)
}

/// port: RentableShop.CanPlayerOpenShop
#[crate::probe::hit]
fn can_player_open_shop(world: &mut World, shop: Entity, player: Entity) -> bool {
    let refused = |why: &str| {
        tracing::debug!(target: "rsf_server::validate", "RentableShop.CanPlayerOpenShop: {why}");
        false
    };
    if is_owner(world, shop, player) {
        return refused("the owner");
    }
    if is_shop_recently_opened(world, shop) {
        return refused("IsShopRecentlyOpened");
    }
    let id = ctx::userid(world, player);
    if does_player_own_rentable_shop(world, id) {
        crate::building::errors::show_toast(world, player, ONLY_ONE_SHOP, &[]);
        return refused("owns a shop");
    }
    let amount = scrap(world).map_or(0, |s| pay::get_amount(world, player, s));
    amount >= calculate_scrap_costs(world, shop, player) || refused("not enough scrap")
}

/// port: RentableShop.Server_OpenStore
#[crate::probe::hit]
pub fn open_store(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let shop = rpc.target;
    if !can_player_open_shop(world, shop, rpc.player) {
        return Ok(());
    }
    if ctx::has(world, shop, ON) {
        let multiplier = vars::rent_multiplier(world, shop);
        vars::set_rent_multiplier(world, shop, multiplier + 1.0);
        close::close_store(world, shop, true);
    }
    ctx::set(world, shop, ON, true);
    on_shop_opened(world, shop, rpc.player);
    Ok(())
}

/// `CreateEntity(<field>.resourcePath, ShopkeeperSpawnPoint pose)` and `SetParent(this, worldPositionStays: true)`.
fn create_at_counter(world: &mut World, shop: Entity, field: &str) -> Option<Entity> {
    let path = ctx::prefab(world, shop)?.io.as_ref()?.get(field)?.as_str()?;
    let prefab = world.resource::<Prefabs>().id_of(path)?;
    let (at, turn) = ctx::field_world_pose(world, shop, "ShopkeeperSpawnPoint")?;
    let stored = StoredRotation::new(turn);
    let e = create_prefab_with(world, None, prefab, at.into(), stored.euler, Vec3::new(1.0, 1.0, 1.0), stored)?;
    set_parent(world, e, Some(shop), 0, true, false);
    Some(e)
}

/// port: RentableShop.OnShopOpened
#[crate::probe::hit]
fn on_shop_opened(world: &mut World, shop: Entity, player: Entity) {
    let now = ctx::now(world);
    if let Some(mut s) = world.get_mut::<RentableShop>(shop) {
        s.opened_at = now;
    }
    let owner = ctx::userid(world, player);
    vars::set_owner(world, shop, owner);
    let Some(machine) = create_at_counter(world, shop, "VendingMachinePrefab") else { return };
    finish_entity(world, machine);
    let id = ctx::net_id(world, machine);
    vars::set_machine(world, shop, id);
    let Some(keeper) = create_at_counter(world, shop, "ShopkeeperPrefab") else { return };
    // NPCShopKeeper.PostInitShared: `machine` is set before Spawn
    world.entity_mut(keeper).insert(crate::npc::shopkeeper::VendingRef(machine));
    vending_invisible::set_attached_npc(world, machine, keeper);
    ctx::update(world, machine);
    finish_entity(world, keeper);
    set_parent(world, keeper, Some(shop), 0, true, false);
    let id = ctx::net_id(world, keeper);
    vars::set_shopkeeper(world, shop, id);
    if let Some(sign) = shop_sign(world, shop) {
        access::lock_for(world, sign, owner);
        ctx::set(world, sign, RESERVED3, true);
    }
    if let Some(mut s) = world.get_mut::<RentableShop>(shop) {
        (s.last_rent_check, s.next_rent_due) = (now, close::RENT_INTERVAL);
    }
    ctx::invoke_repeating(world, shop, timer(Timer::DeductRent), close::RENT_CHECK, close::RENT_CHECK);
    let Some(scrap) = scrap(world) else { return };
    let multiplier = vars::rent_multiplier(world, shop);
    let fee = mathf::round_to_int(initial_fee(world) * multiplier);
    pay::use_amount(world, player, scrap, fee);
    let rent = mathf::round_to_int(rent_per_hour(world) * INITIAL_RENT_HOURS * multiplier);
    vending_items::move_items_into_container(world, player, scrap, rent, machine);
}

/// port: RentableShop.get_ShopSign — the last `Signage` child.
#[crate::probe::hit]
pub(super) fn shop_sign(world: &mut World, shop: Entity) -> Option<Entity> {
    crate::children::parented_children(world, shop).into_iter().rfind(|&c| ctx::is(world, c, "Signage"))
}

/// port: RentableShop.Server_Shop
#[crate::probe::hit]
pub fn shop(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    if let Some(machine) = vars::machine(world, rpc.target) {
        vending::open_shop(world, machine, rpc.player, vending::CUSTOMER_PANEL);
    }
    Ok(())
}
