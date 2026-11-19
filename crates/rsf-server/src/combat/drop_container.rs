//! `ItemContainer.Drop` into a `DroppedItemContainer`: `item_drop.prefab` with what a storage
//! container held when it died with more than one item (`StorageContainer.DropItems`), the
//! `item_drop_backpack.prefab` a player corpse leaves (`LootableCorpse.DropItems`); its network
//! form (`lootableCorpse` with the dead player's name and id, empty for a container's drop) and
//! `RemoveMe` after `CalculateRemovalTime`; its rigidbody settles as an `item_physics` sphere.
//! Looting it: `drop_loot`.

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, LootableCorpse as ProtoLootable};

use crate::entity::{NetIds, network};
use crate::item::container::Accept;
use crate::item::container_flags::NO_ITEM_INPUT;
use crate::item::{Item, ItemContainer};
use crate::loot::LootInventory;
use crate::math::Vec3;
use crate::truth::Prefabs;

const ITEM_DROP: &str = "assets/prefabs/misc/item drop/item_drop.prefab";
pub const ITEM_DROP_BUOYANT: &str = "assets/prefabs/misc/item drop/item_drop_buoyant.prefab";
pub const ITEM_DROP_BACKPACK: &str = "assets/prefabs/misc/item drop/item_drop_backpack.prefab";
/// `ItemContainer.Flag.DroppedItemContainer`.
const DROPPED_ITEM_CONTAINER: i32 = 0x400;
/// `DroppedItemContainer.maxItemCount`.
const MAX_ITEM_COUNT: i32 = 36;

/// A `DroppedItemContainer` (its items are its `LootInventory`): `playerName`, `playerSteamID`.
#[derive(Component, Debug, Clone, Default)]
pub struct DroppedItemContainer {
    pub player_name: Option<String>,
    pub player_steam_id: u64,
}

/// port: ItemContainer.Drop(string,Vector3,Quaternion,float) with `destroyPercent` 0 —
/// `DroppedItemContainer.TakeFrom`: a fresh container of `maxItemCount` takes every item
/// (`MoveToContainer`), then its capacity shrinks to the item count; spawned after.
#[crate::probe::hit]
pub fn drop(world: &mut World, source: ItemContainer, pos: Vec3, rot: Vec3) -> Option<Entity> {
    drop_as(world, ITEM_DROP, vec![source], (pos, rot), DroppedItemContainer::default())
}

/// `drop` of several containers into `prefab`, owned by `owner` (`LootableCorpse.DropItems` sets
/// the dead player's).
pub fn drop_as(
    world: &mut World,
    prefab: &str,
    sources: Vec<ItemContainer>,
    (pos, rot): (Vec3, Vec3),
    owner: DroppedItemContainer,
) -> Option<Entity> {
    if sources.iter().all(|c| c.items.is_empty()) {
        return None;
    }
    let prefab = world.resource::<Prefabs>().id_of(prefab)?;
    let uid = world.resource_mut::<NetIds>().take().0;
    let flags = NO_ITEM_INPUT | DROPPED_ITEM_CONTAINER;
    let volume = sources.iter().map(|c| c.volume).max().unwrap_or(0);
    let mut c = ItemContainer::server_initialize(uid, MAX_ITEM_COUNT, flags, volume, Accept::Any);
    for item in take_all(world, sources) {
        crate::loot::move_to(world, &mut c, item);
    }
    c.capacity = c.items.len() as i32;
    let e = crate::entity::spawn::create_prefab(world, prefab, pos, rot, Vec3::new(1.0, 1.0, 1.0))?;
    world.entity_mut(e).insert((owner, LootInventory(c)));
    crate::lifecycle::server_init(world, e);
    network::send_network_update_immediate(world, e);
    crate::item_physics::settle(world, e, (rsf_physics::Vec3::ZERO, rsf_physics::Vec3::ZERO), BAG,crate::item_physics::net_position::RATE);
    Some(e)
}

/// item_drop(_backpack).prefab's bounds (centre 0.257 above the pivot, half-height 0.304) as the
/// bag's sphere; its prefab Rigidbody's drag is not in the truth dump [inferred: Unity's 0].
const BAG: crate::item_physics::Shape = crate::item_physics::Shape { radius: 0.304, offset: 0.257, drag: 0.0 };

const REMOVE_FRACTION: &str = "ItemContainer.RemoveFractionOfContainer";

/// port: DroppedItemContainer.TakeFractionOfItems with `movePercent` 1 — the order the items
/// reach the drop: per source, `ItemContainer.RemoveFractionOfContainer` takes its stacks last to
/// first, then its single items in `List.Shuffle` order from one `Random.Range(0, 1e9)` seed.
#[crate::probe::hit]
fn take_all(world: &mut World, sources: Vec<ItemContainer>) -> Vec<Item> {
    let mut out = Vec::new();
    for c in sources {
        if c.items.is_empty() {
            continue;
        }
        let (mut singles, stacks): (Vec<Item>, Vec<Item>) = c.items.into_iter().rev().partition(|i| i.amount == 1);
        out.extend(stacks);
        let seed = crate::rand::range_int(world, REMOVE_FRACTION, 0, 1_000_000_000) as u32;
        shuffle(&mut singles, seed);
        out.extend(singles);
    }
    out
}

/// port: ListEx.Shuffle(List, uint) — `Count` swaps of two `SeedRandom.Range` picks.
#[crate::probe::hit]
pub(crate) fn shuffle<T>(list: &mut [T], seed: u32) {
    use crate::spawn::SpawnRng;
    let mut rng = crate::spawn::XorshiftRng(seed);
    let n = list.len() as i32;
    for _ in 0..n {
        let (a, b) = (rng.range_i(0, n), rng.range_i(0, n));
        list.swap(a as usize, b as usize);
    }
}

/// `server.itemdespawn`,`itemdespawn_quick`, `itemdespawn_container_scale`.
const ITEM_DESPAWN: f32 = 300.0;
const ITEM_DESPAWN_QUICK: f32 = 30.0;
const CONTAINER_SCALE: f32 = 2.0;

/// port: DroppedItemContainer.CalculateRemovalTime — `ItemBasedDespawn` (truth entities.json:
/// only item_drop_backpack): the longest of its items' despawn durations, at least
/// `itemdespawn_quick`; else `itemdespawn × 16 × itemdespawn_container_scale`.
#[crate::probe::hit]
pub fn removal_time(world: &World, e: Entity) -> f32 {
    let prefab = world.get::<crate::entity::Networkable>(e).and_then(|n| world.resource::<Prefabs>().get(n.prefab_id));
    if !prefab.and_then(|p| p.fields.base.dropped.as_ref()).is_some_and(|d| d.item_based_despawn) {
        return ITEM_DESPAWN * 16.0 * CONTAINER_SCALE;
    }
    let items = world.get::<LootInventory>(e).map(|l| l.0.items.clone()).unwrap_or_default();
    items.iter().map(|i| crate::entity::world_item::despawn_duration(world, i)).fold(ITEM_DESPAWN_QUICK, f32::max)
}

/// port: DroppedItemContainer.ResetRemovalTime — `RemoveMe` (`drop_loot::remove_me`) after
/// `CalculateRemovalTime` (a replay's recorded lifetime when longer).
#[crate::probe::hit]
pub fn reset_removal_time(world: &mut World, e: Entity) {
    let nominal = removal_time(world, e);
    let after = crate::populate::pinned::despawn_after(world, e, nominal);
    crate::entity::invoke::schedule(world, e, crate::entity::invoke::Invoke::DropRemoveMe, after);
}

pub fn is_drop(world: &World, e: Entity) -> bool {
    let p = world.resource::<Prefabs>();
    world.get::<crate::entity::Networkable>(e).and_then(|n| p.get(n.prefab_id)).is_some_and(|i| i.is("DroppedItemContainer"))
}

/// port: DroppedItemContainer.ServerInit — `ResetRemovalTime` over what `TakeFrom` or `Load` put
/// in it first; an `entity.spawn`ed one has no inventory, so `itemdespawn_quick` when item based
/// (a replay's `saved_despawns` pin re-arms a restored one at the pins' clock start).
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    if is_drop(world, e) {
        reset_removal_time(world, e);
    }
}

/// port: DroppedItemContainer.Load (fromDisk) — the saved `storageBox` contents (so its food
/// spoils) and the dead player's name and id.
#[crate::probe::hit]
pub fn load(world: &mut World, e: Entity, rec: &ProtoEntity) {
    if !is_drop(world, e) {
        return;
    }
    let Some(saved) = rec.storage_box.as_deref().and_then(|b| b.contents.as_deref()) else { return };
    let c = crate::persist::rehydrate::container(world, saved, Accept::Any);
    let lc = rec.lootable_corpse.as_deref();
    let owner = DroppedItemContainer { player_name: lc.and_then(|l| l.player_name.clone()), player_steam_id: lc.map_or(0, |l| l.player_id) };
    world.entity_mut(e).insert((owner, LootInventory(c)));
}

/// port: DroppedItemContainer.Save (network) — `lootableCorpse {playerName, playerID}`; the
/// contents only go to disk. `streamerName` is never set, but a pooled `LootableCorpse` comes back
/// with it reset to "" (`ResetToPool`), so vanilla's saves carry the empty string.
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, msg: &mut ProtoEntity) {
    if let Some(d) = world.get::<DroppedItemContainer>(e) {
        msg.lootable_corpse = Some(Box::new(ProtoLootable {
            player_name: d.player_name.clone(),
            player_id: d.player_steam_id,
            streamer_name: Some(String::new()),
            ..Default::default()
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn container(amounts: &[i32]) -> ItemContainer {
        let mut c = ItemContainer::server_initialize(1, 24, 0, 0, Accept::Any);
        let def = crate::truth::ItemDefinition { stackable: 1000, ..Default::default() };
        c.items = amounts.iter().enumerate().map(|(i, &n)| Item::new(i as u64 + 1, &def, n, 0)).collect();
        c
    }

    #[test]
    fn stacks_come_out_last_to_first_before_the_shuffled_singles() {
        let mut w = World::new();
        w.init_resource::<crate::rand::SimStreams>();
        let out = take_all(&mut w, vec![container(&[5, 1, 7, 1, 1, 9])]);
        let uids: Vec<u64> = out.iter().map(|i| i.uid).collect();
        assert_eq!(uids[..3], [6, 3, 1]);
        let mut singles = uids[3..].to_vec();
        singles.sort();
        assert_eq!(singles, [2, 4, 5]);
    }

    /// `SeedRandom.Range(ref seed, 0, n)` = `Xorshift(seed) % n`, two per element.
    #[test]
    fn shuffle_swaps_count_pairs_of_xorshift_picks() {
        let mut list = [0, 1, 2];
        shuffle(&mut list, 1);
        assert_eq!(list, [2, 1, 0]);
    }
}
