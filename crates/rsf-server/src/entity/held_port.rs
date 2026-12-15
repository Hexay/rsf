//! `HeldEntity`'s owner/item lookups, flag reads and empty virtuals (HeldEntity.cs:166-640).
//! Breadth pass: unwired. The live server's owner is `Held.owner` (`held::owner_player`).

use bevy_ecs::prelude::*;

use super::held::{Held, clear_owner_player, set_owner_player};
use super::player::Player;
use super::{Networkable, state_port::has_flag};
use crate::item::Item;
use crate::net::ConnId;
use crate::truth::{Prefabs, StringPool};

/// `Flags.Reserved4`, `Flags.Reserved5`.
const RESERVED4: i32 = 0x400;
const RESERVED5: i32 = 0x800;

/// `cachedItem` (`OnItemChanged`): the item's uid.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct CachedItem(pub Option<u64>);

fn prefab_is(world: &World, e: Entity, t: &str) -> bool {
    world
        .get::<Networkable>(e)
        .and_then(|n| world.get_resource::<Prefabs>()?.get(n.prefab_id))
        .is_some_and(|p| p.is(t))
}

/// `GetParentEntity()`: ours parents a held entity through `Held.owner`.
fn parent(world: &World, e: Entity) -> Option<Entity> {
    super::hierarchy_port::get_parent_entity(world, e).or_else(|| super::held::owner_player(world, e))
}

/// A held entity's flags live in `Held.flags` (`flags::get` never reads them).
fn held_has_flag(world: &World, e: Entity, f: i32) -> bool {
    world.get::<Held>(e).map_or_else(|| has_flag(world, e, f), |h| h.flags & f == f)
}

/// port: HeldEntity.LightsOn — `Reserved5`.
#[crate::probe::hit]
pub fn lights_on(world: &World, e: Entity) -> bool {
    held_has_flag(world, e, RESERVED5)
}

/// port: HeldEntity.IsDeployed — `Reserved4`.
#[crate::probe::hit]
pub fn is_deployed(world: &World, e: Entity) -> bool {
    held_has_flag(world, e, RESERVED4)
}

/// port: HeldEntity.get_IsShield — `Shield`'s override is true.
#[crate::probe::hit]
pub fn is_shield(world: &World, e: Entity) -> bool {
    prefab_is(world, e, "Shield")
}

/// port: HeldEntity.GetOwnerPlayer — the parent when it is a live player.
// TODO(exact): `forcedOwner` (set by NPC/turret users) is not modelled.
#[crate::probe::hit]
pub fn get_owner_player(world: &World, e: Entity) -> Option<Entity> {
    let p = parent(world, e)?;
    if !super::is_valid(world, Some(p)) {
        return None;
    }
    let player = super::hierarchy_port::to_player(world, p)?;
    (!crate::combat::health_port::is_dead(world, player)).then_some(player)
}

/// port: HeldEntity.TryGetOwner — a live `BaseCombatEntity` parent.
#[crate::probe::hit]
pub fn try_get_owner(world: &World, e: Entity) -> Option<Entity> {
    let p = parent(world, e)?;
    if !super::is_valid(world, Some(p)) || !(world.get::<Player>(p).is_some() || prefab_is(world, p, "BaseCombatEntity")) {
        return None;
    }
    (!crate::combat::health_port::is_dead(world, p)).then_some(p)
}

/// port: HeldEntity.TryGetOwnerPlayer
#[crate::probe::hit]
pub fn try_get_owner_player(world: &World, e: Entity) -> Option<Entity> {
    get_owner_player(world, e)
}

/// port: HeldEntity.GetOwnerConnection — `ownerPlayer.net.connection`.
#[crate::probe::hit]
pub fn get_owner_connection(world: &World, e: Entity) -> Option<ConnId> {
    world.get::<Player>(get_owner_player(world, e)?)?.owner
}

/// port: HeldEntity.OnItemChanged
#[crate::probe::hit]
pub fn on_item_changed(world: &mut World, e: Entity, item: Option<u64>) {
    world.entity_mut(e).insert(CachedItem(item));
}

/// port: HeldEntity.GetBone — `StringPool.Get(bone)`.
#[crate::probe::hit]
pub fn get_bone(world: &World, bone: &str) -> u32 {
    world.get_resource::<StringPool>().map_or(0, |p| p.get(bone))
}

/// port: HeldEntity.GetOwnerItem(BasePlayer) — `inventory.FindItemByUID(ownerItemUID)`.
#[crate::probe::hit]
pub fn get_owner_item_of(world: &World, e: Entity, owner: Option<Entity>) -> Option<&Item> {
    let inv = world.get::<super::inventory::PlayerInventory>(owner?)?;
    inv.containers.item(world.get::<Held>(e)?.item_uid)
}

/// port: HeldEntity.GetOwnerItem()
#[crate::probe::hit]
pub fn get_owner_item(world: &World, e: Entity) -> Option<&Item> {
    get_owner_item_of(world, e, get_owner_player(world, e))
}

/// port: HeldEntity.GetItem
#[crate::probe::hit]
pub fn get_item(world: &World, e: Entity) -> Option<&Item> {
    get_owner_item(world, e)
}

/// port: HeldEntity.GetOwnerItemDefinition() — the item's `itemid`; a missing item logs.
#[crate::probe::hit]
pub fn get_owner_item_definition(world: &World, e: Entity) -> Option<i32> {
    let Some(item) = get_owner_item(world, e) else {
        tracing::warn!("GetOwnerItem - null!");
        return None;
    };
    Some(item.itemid)
}

/// port: HeldEntity.GetOwnerItemDefinition(BasePlayer)
#[crate::probe::hit]
pub fn get_owner_item_definition_of(world: &World, e: Entity, owner: Option<Entity>) -> Option<i32> {
    get_owner_item_of(world, e, owner).map(|i| i.itemid)
}

/// port: HeldEntity.HasItemAmount
#[crate::probe::hit]
pub fn has_item_amount(world: &World, e: Entity) -> bool {
    get_owner_item(world, e).is_some_and(|i| i.amount > 0)
}

/// port: HeldEntity.InitOwnerPlayer
#[crate::probe::hit]
pub fn init_owner_player(world: &mut World, e: Entity) {
    let Some(id) = world.get::<Networkable>(e).map(|n| n.id) else { return };
    match get_owner_player(world, e) {
        Some(p) => set_owner_player(world, id, p),
        None => clear_owner_player(world, id),
    }
}

/// port: HeldEntity.SetupHeldEntity
#[crate::probe::hit]
pub fn setup_held_entity(world: &mut World, e: Entity, item_uid: u64) {
    if let Some(mut h) = world.get_mut::<Held>(e) {
        h.item_uid = item_uid;
    }
    init_owner_player(world, e);
}

/// port: HeldEntity.OnHeldChanged — empty on HeldEntity. TODO(exact): subclass overrides.
#[crate::probe::hit]
pub fn on_held_changed(_world: &mut World, _e: Entity) {}

/// port: HeldEntity.ServerCommand — empty on HeldEntity. TODO(exact): subclass overrides.
#[crate::probe::hit]
pub fn server_command(_world: &mut World, _e: Entity, _item: u64, _command: &str, _player: Entity) {}

/// port: HeldEntity.ServerUse() — `ServerUse(HeldEntityServerUseParams.Default)`: empty on
/// HeldEntity. TODO(exact): subclass overrides.
#[crate::probe::hit]
pub fn server_use(_world: &mut World, _e: Entity) {}

/// port: HeldEntity.ServerTick — empty on HeldEntity. TODO(exact): Shield's override (the only one).
#[crate::probe::hit]
pub fn server_tick(_world: &mut World, _e: Entity, _by_player: Entity) {}
