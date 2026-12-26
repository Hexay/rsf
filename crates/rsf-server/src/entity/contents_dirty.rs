//! `ItemContainer.MarkDirty` → `InvalidateNetworkCache`: every container on an entity has it as
//! `entityOwner` (or `playerOwner`), and its own `onDirty` handler (`OnInventoryDirty`,
//! `OnContentsDirty`) repeats the call. Ours' item code sets `dirty` on plain data; the owner's
//! caches are dropped before anything reads or fills them ([`apply`], [`pending`]).

use bevy_ecs::prelude::*;

use super::inventory::PlayerInventory;
use crate::base::mailbox::MailboxInput;
use crate::combat::corpse::PlayerCorpse;
use crate::deployable::quarry::Quarry;
use crate::item::ItemContainer;
use crate::loot::{CustomerInventory, LootInventory};
use crate::vehicle::horse_inventory::HorseInventories;
use crate::vehicle::modular_car::ModularInventory;

/// `dirty` of `c` or a container nested in it (its `MarkDirty` climbs through the `parent` item).
pub(crate) fn deep(c: &ItemContainer) -> bool {
    c.dirty || c.items.iter().filter_map(|i| i.contents.as_deref()).any(deep)
}

fn settle(c: &mut ItemContainer) {
    c.unsent |= std::mem::take(&mut c.dirty);
    c.items.iter_mut().filter_map(|i| i.contents.as_deref_mut()).for_each(settle);
}

fn own(world: &World, e: Entity) -> bool {
    let Ok(e) = world.get_entity(e) else { return false };
    e.get::<LootInventory>().is_some_and(|c| deep(&c.0))
        || e.get::<PlayerInventory>().is_some_and(|c| c.containers.0.iter().any(deep))
        || e.get::<PlayerCorpse>().is_some_and(|c| c.containers.iter().any(deep))
        || e.get::<CustomerInventory>().is_some_and(|c| deep(&c.0))
        || e.get::<MailboxInput>().is_some_and(|c| deep(&c.0))
        || e.get::<HorseInventories>().is_some_and(|c| deep(&c.0) || deep(&c.1))
        || e.get::<ModularInventory>().is_some_and(|c| deep(&c.modules) || deep(&c.chassis))
}

fn settle_in<C: Component<Mutability = bevy_ecs::component::Mutable>>(world: &mut World, e: Entity, f: impl FnOnce(&mut C)) {
    if let Some(mut c) = world.get_mut::<C>(e) {
        f(c.bypass_change_detection());
    }
}

/// A quarry also hears its fuel storage's and hopper's `onDirty` (MiningQuarry.ServerInit).
fn heard(world: &World, e: Entity) -> [Option<Entity>; 2] {
    world.get::<Quarry>(e).map_or([None; 2], |q| [q.fuel_storage, q.hopper])
}

/// Whether a `MarkDirty` since the last [`apply`] left `e`'s caches stale.
pub fn pending(world: &World, e: Entity) -> bool {
    own(world, e) || heard(world, e).into_iter().flatten().any(|c| own(world, c))
}

/// The `InvalidateNetworkCache` of `e`'s pending `MarkDirty`s, on the quarry above it too.
pub fn apply(world: &mut World, e: Entity) {
    for c in heard(world, e).into_iter().flatten() {
        apply(world, c);
    }
    if !own(world, e) {
        return;
    }
    settle_in::<LootInventory>(world, e, |c| settle(&mut c.0));
    settle_in::<PlayerInventory>(world, e, |c| c.containers.0.iter_mut().for_each(settle));
    settle_in::<PlayerCorpse>(world, e, |c| c.containers.iter_mut().for_each(settle));
    settle_in::<CustomerInventory>(world, e, |c| settle(&mut c.0));
    settle_in::<MailboxInput>(world, e, |c| settle(&mut c.0));
    settle_in::<HorseInventories>(world, e, |c| {
        settle(&mut c.0);
        settle(&mut c.1);
    });
    settle_in::<ModularInventory>(world, e, |c| {
        settle(&mut c.modules);
        settle(&mut c.chassis);
    });
    super::net_cache::invalidate(world, e);
    if let Some(p) = crate::children::parent_of(world, e).filter(|&p| heard(world, p).contains(&Some(e))) {
        super::net_cache::invalidate(world, p);
    }
}
