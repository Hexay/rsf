//! `LootContainer.FirstLooterId`: whoever opens a loot container first owns its items. Never saved, so a
//! restart forgets it.

use bevy_ecs::prelude::*;
use bevy_ecs::world::DeferredWorld;

use super::LootInventory;
use super::fill::LootFills;
use crate::deployable::ctx;
use crate::truth::Prefabs;

/// `ItemOwnershipPhrases.LootedPhrase`.
const LOOTED: &str = "ownership.looted";

/// port: LootContainer.OnStartBeingLooted — then BaseEntity's (`true`). Ours has no invisible players.
// TODO(exact): a replayed window doesn't know who had opened a container before it; `stats.Add(STAT_LOOT_*)`
// (Steam only); LootContainerAchievement's GiveAchievement.
#[crate::probe::hit]
pub fn on_start_being_looted(world: &mut World, e: Entity, player: Entity) -> bool {
    let Some(prefab) = ctx::prefab(world, e).filter(|p| p.is("LootContainer")) else { return true };
    let elite = prefab.fields.storage.as_ref().is_some_and(|s| s.scores_elite_crate);
    let userid = ctx::userid(world, player);
    let Some(mut fills) = world.get_resource_mut::<LootFills>() else { return true };
    if fills.1.contains_key(&e) {
        return true;
    }
    fills.1.insert(e, userid);
    if elite {
        crate::clans::score::add_clan_score(world, player, crate::clans::score::LOOTED_ELITE_CRATE);
    }
    own_items(world, e, player);
    true
}

/// Each item's `SetItemOwnership(player, LootedPhrase)`, in list order.
pub(super) fn own_items(world: &mut World, e: Entity, player: Entity) {
    let Some(mut items) = world.get_mut::<LootInventory>(e).map(|mut l| std::mem::take(&mut l.0.items)) else { return };
    for item in &mut items {
        crate::item_create::set_ownership_by(world, item, player, LOOTED);
    }
    if let Some(mut l) = world.get_mut::<LootInventory>(e) {
        l.0.items = items;
    }
}

/// `FirstLooterId = 0` (PopulateLoot).
pub(super) fn clear(world: &mut World, e: Entity) {
    if let Some(mut fills) = world.get_resource_mut::<LootFills>() {
        fills.1.remove(&e);
    }
}

/// The entity is gone (ResetState).
pub(crate) fn on_removed(world: &mut DeferredWorld, e: Entity) {
    if let Some(mut fills) = world.get_resource_mut::<LootFills>() {
        fills.1.remove(&e);
    }
}
