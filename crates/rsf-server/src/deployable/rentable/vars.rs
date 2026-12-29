//! `RentableShop`'s sync vars, all auto-saved: 0 `SpawnedShopkeeperRef`, 1 `SpawnedVendingMachineRef`, 2 `ShopOwnerId`
//! (u64 each), 3 `CurrentRentMultiplier` (f32).

use std::ops::Range;

use bevy_ecs::prelude::*;

use crate::entity::saved::Restored;
use crate::entity::sync_vars;

const KEEPER: u8 = 0;
const MACHINE: u8 = 1;
const OWNER: u8 = 2;
const MULTIPLIER: u8 = 3;
const LEN: usize = 28;

fn range(id: u8) -> Range<usize> {
    let at = usize::from(id) * 8;
    at..(at + 8).min(LEN)
}

fn layout(b: &[u8]) -> Option<Vec<Range<usize>>> {
    (b.len() >= LEN).then(|| (KEEPER..=MULTIPLIER).map(range).collect())
}

/// The vars' defaults, unless the entity's record brought its own.
pub fn init(world: &mut World, e: Entity) {
    let Some(mut rec) = world.get_mut::<Restored>(e) else { return };
    let base = rec.0.base_entity.get_or_insert_default();
    if base.sync_vars.as_ref().is_none_or(|b| b.len() < LEN) {
        let mut b = vec![0; LEN];
        b[range(MULTIPLIER)].copy_from_slice(&1.0f32.to_le_bytes());
        base.sync_vars = Some(b);
    }
}

fn get<const N: usize>(world: &World, e: Entity, id: u8) -> Option<[u8; N]> {
    sync_vars::bytes(world, e)?.get(range(id))?.try_into().ok()
}

fn set(world: &mut World, e: Entity, id: u8, v: &[u8]) {
    if let Some(b) = sync_vars::bytes_mut(world, e).and_then(|b| b.get_mut(range(id))) {
        b.copy_from_slice(v);
        sync_vars::queue(world, e, id, layout);
    }
}

fn id_of(world: &World, e: Entity, id: u8) -> u64 {
    get(world, e, id).map_or(0, u64::from_le_bytes)
}

fn set_id(world: &mut World, e: Entity, id: u8, v: u64) {
    if id_of(world, e, id) != v {
        set(world, e, id, &v.to_le_bytes());
    }
}

/// `SpawnedVendingMachineRef.Get(serverside)`
pub fn machine(world: &World, e: Entity) -> Option<Entity> {
    crate::farming::entity_of(world, id_of(world, e, MACHINE))
}

/// `SpawnedShopkeeperRef.Get(serverside)`
pub fn shopkeeper(world: &World, e: Entity) -> Option<Entity> {
    crate::farming::entity_of(world, id_of(world, e, KEEPER))
}

/// port: RentableShop.set_SpawnedVendingMachineRef
#[crate::probe::hit]
pub fn set_machine(world: &mut World, e: Entity, id: u64) {
    set_id(world, e, MACHINE, id);
}

/// port: RentableShop.set_SpawnedShopkeeperRef
#[crate::probe::hit]
pub fn set_shopkeeper(world: &mut World, e: Entity, id: u64) {
    set_id(world, e, KEEPER, id);
}

pub fn owner(world: &World, e: Entity) -> u64 {
    id_of(world, e, OWNER)
}

/// port: RentableShop.set_ShopOwnerId
#[crate::probe::hit]
pub fn set_owner(world: &mut World, e: Entity, id: u64) {
    set_id(world, e, OWNER, id);
}

pub fn rent_multiplier(world: &World, e: Entity) -> f32 {
    get(world, e, MULTIPLIER).map_or(1.0, f32::from_le_bytes)
}

/// port: RentableShop.set_CurrentRentMultiplier
#[crate::probe::hit]
pub fn set_rent_multiplier(world: &mut World, e: Entity, v: f32) {
    if rent_multiplier(world, e) != v {
        set(world, e, MULTIPLIER, &v.to_le_bytes());
    }
}
