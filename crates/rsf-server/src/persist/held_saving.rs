//! `Item.SetParent`'s held-entity saving: an item whose container chain has an owner with saving
//! off (a SpawnGroup's loot container, an NPC) keeps its held entity out of the save list
//! (`ForbidHeldEntitySaving`); moved anywhere else, it goes back (`RestoreHeldEntitySaving`).

use bevy_ecs::prelude::*;

use super::save_list::{SaveList, Slot, Unsaved, saves_prefab};
use crate::entity::{NetId, NetIndex, Networkable};
use crate::item::Item;
use crate::truth::Prefabs;

/// Saving turned off by [`forbid`], so [`restore`] may turn it back on (`couldSaveOriginally`).
#[derive(Component, Debug, Clone, Copy)]
pub struct SaveForbidden;

fn held(world: &World, item: &Item) -> Option<Entity> {
    (item.held_entity != 0).then(|| world.resource::<NetIndex>().0.get(&NetId(item.held_entity)).copied())?
}

fn walk(item: &Item, f: &mut impl FnMut(&Item)) {
    f(item);
    for c in item.contents.iter().flat_map(|c| c.items.iter()) {
        walk(c, f);
    }
}

/// port: Item.ForbidHeldEntitySaving — the held entities of `items` and their contents.
#[crate::probe::hit]
pub fn forbid<'a>(world: &mut World, items: impl IntoIterator<Item = &'a Item>) {
    let mut es = Vec::new();
    for i in items {
        walk(i, &mut |i| es.extend(held(world, i)));
    }
    for e in es {
        if world.get::<Unsaved>(e).is_none() {
            world.entity_mut(e).insert(SaveForbidden);
            super::save_list::disable_saving(world, e);
        }
    }
}

/// port: Item.RestoreHeldEntitySaving → BaseEntity.RestoreCanSave.
#[crate::probe::hit]
pub fn restore(world: &mut World, item: &Item) {
    let mut es = Vec::new();
    walk(item, &mut |i| es.extend(held(world, i)));
    for e in es {
        if world.entity_mut(e).take::<SaveForbidden>().is_none() {
            continue;
        }
        world.entity_mut(e).remove::<Unsaved>();
        let prefab = world.get::<Networkable>(e).map(|n| n.prefab_id);
        if prefab.is_some_and(|p| saves_prefab(world.get_resource::<Prefabs>(), p))
            && let Some(mut list) = world.get_resource_mut::<SaveList>()
            && !list.contains(e)
        {
            list.add(Slot::Live(e));
        }
    }
}

/// `Item.SetParent(container)`'s choice: forbid under an owner that does not save, else restore.
pub fn set_parent(world: &mut World, item: &Item, owner: Option<Entity>) {
    if owner.is_some_and(|o| !saves(world, o)) {
        forbid(world, [item]);
    } else {
        restore(world, item);
    }
}

/// `enableSaving` of a live entity.
pub fn saves(world: &World, e: Entity) -> bool {
    world.get::<Unsaved>(e).is_none()
        && world
            .get::<Networkable>(e)
            .is_none_or(|n| saves_prefab(world.get_resource::<Prefabs>(), n.prefab_id))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn held_item(world: &mut World, uid: u64, unsaved: bool) -> (Item, Entity) {
        let net = Networkable { id: NetId(uid), prefab_id: 1, group: None, creation_frame: 0 };
        let e = if unsaved { world.spawn((net, Unsaved)).id() } else { world.spawn(net).id() };
        world.resource_mut::<NetIndex>().0.insert(NetId(uid), e);
        let def = crate::truth::ItemDefinition { stackable: 1, ..Default::default() };
        let mut item = Item::new(uid - 1, &def, 1, 0);
        item.held_entity = uid;
        (item, e)
    }

    #[test]
    fn forbidden_held_entities_leave_the_save_list_until_restored() {
        let mut world = World::new();
        world.init_resource::<SaveList>();
        world.init_resource::<NetIndex>();
        let (item, e) = held_item(&mut world, 11, false);
        let (other, never) = held_item(&mut world, 21, true);
        assert!(world.resource::<SaveList>().contains(e));
        forbid(&mut world, [&item, &other]);
        assert!(!world.resource::<SaveList>().contains(e));
        restore(&mut world, &item);
        restore(&mut world, &other);
        assert!(world.resource::<SaveList>().contains(e));
        assert!(!world.resource::<SaveList>().contains(never), "saving off from the start stays off");
    }
}
