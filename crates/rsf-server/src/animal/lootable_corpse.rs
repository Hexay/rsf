//! An animal's `LootableCorpse` (a `ScientistNPC2`'s): `State_Dead.StartRagdoll` gives it one
//! container, its title and `LootSpawnSlots`. Looted, gathered, saved and removed as a player's
//! (`combat::corpse`).

use bevy_ecs::prelude::*;

use crate::combat::corpse::{PlayerCorpse, init_dispenser, reset_removal_time, take_container};
use crate::entity::{NetId, NetIds, Networkable};
use crate::item::ItemContainer;
use crate::item::container::Accept;
use crate::truth::Prefabs;

/// `State_Dead.CreateInventory`'s slots.
const SLOTS: i32 = 24;
pub const SITE: &str = "State_Dead.StartRagdoll";

pub fn drops_lootable(world: &World, animal: Entity) -> bool {
    let corpse = world.get::<Networkable>(animal).and_then(|n| *world.resource::<Prefabs>().corpses.get(&n.prefab_id)?);
    corpse.is_some_and(|c| is_lootable(world, c))
}

pub fn is_lootable(world: &World, corpse_prefab: u32) -> bool {
    world.resource::<Prefabs>().get(corpse_prefab).is_some_and(|p| p.is("LootableCorpse"))
}

/// port: Rust.Ai.Gen2.State_Dead.CreateInventory
#[crate::probe::hit]
fn create_inventory(world: &mut World) -> ItemContainer {
    let uid = world.resource_mut::<NetIds>().take().0;
    ItemContainer::server_initialize(uid, SLOTS, 0, 0, Accept::Any)
}

/// The `LootableCorpse` state before its `Spawn`: `TakeFrom` and `playerName`. Called before the
/// corpse entity is made: the containers' uids come first.
pub fn take_from(world: &mut World, animal: Entity) -> Option<PlayerCorpse> {
    let Networkable { id, prefab_id, .. } = world.get::<Networkable>(animal)?.clone();
    let source = create_inventory(world);
    let containers = vec![take_container(world, &source)];
    Some(PlayerCorpse { containers, player_name: title(world, prefab_id), streamer_name: String::new(), player_steam_id: 0, parent: NetId(id.0) })
}

/// `PrefabInformation.title.translated`, else `GetType().Name`.
fn title(world: &World, prefab: u32) -> String {
    let prefabs = world.resource::<Prefabs>();
    let title = prefabs.attributes.find_first(prefab, "PrefabInformation").and_then(|a| a.fields["title"].as_str());
    title.filter(|t| !t.is_empty()).map_or_else(|| prefabs.get(prefab).map_or_else(String::new, |p| p.type_name.clone()), str::to_owned)
}

/// `BaseCorpse.ServerInit` on the spawned corpse: its dispenser and the despawn clock.
pub fn server_init(world: &mut World, corpse: Entity) {
    init_dispenser(world, corpse, None);
    reset_removal_time(world, corpse);
}

/// `StartRagdoll`'s `LootSpawnSlots` of animal prefab `animal`, into the spawned corpse.
pub fn spawn_loot(world: &mut World, corpse: Entity, animal: u32) {
    let Some(mut c) = world.entity_mut(corpse).take::<PlayerCorpse>() else { return };
    crate::loot::apply_npc_loot(world, animal, &mut c.containers[0], SITE, false);
    world.entity_mut(corpse).insert(c);
}
