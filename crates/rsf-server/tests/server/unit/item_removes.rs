use bevy_ecs::prelude::*;

use rsf_server::entity::inventory::PlayerInventory;
use rsf_server::item::container::Accept;
use rsf_server::item::removes::*;
use rsf_server::item::save::save_container;
use rsf_server::item::{Item, ItemContainer};
use rsf_server::loot::LootInventory;
use rsf_server::vehicle::engine::torpedo::use_storage_item;
use crate::entity::NetIds;

#[test]
fn a_storages_used_up_item_is_unsaved_at_once_and_listed_until_the_heartbeat() {
    let mut world = World::new();
    world.init_resource::<crate::entity::NetIndex>();
    world.init_resource::<crate::truth::ItemDefinitions>();
    let def = crate::truth::ItemDefinition { stackable: 1000, ..Default::default() };
    let mut c = ItemContainer::server_initialize(9, 6, 0, 0, Accept::Any);
    c.items = (0..2).map(|i| Item { position: i, ..Item::new(i as u64 + 1, &def, 2, 0) }).collect();
    c.dirty = false;
    let e = world.spawn(LootInventory(c)).id();
    let saved = |w: &World| save_container(&w.get::<LootInventory>(e).unwrap().0).contents.iter().map(|i| (i.uid.0, i.amount)).collect::<Vec<_>>();
    let listed = |w: &World| w.get::<LootInventory>(e).unwrap().0.items.len();
    let dirty = |w: &mut World| std::mem::take(&mut w.get_mut::<LootInventory>(e).unwrap().0.dirty);

    use_storage_item(&mut world, e, 1);
    assert_eq!(saved(&world), [(1, 1), (2, 2)]);
    assert!(dirty(&mut world), "a stack with some left is dirty");

    use_storage_item(&mut world, e, 1);
    use_storage_item(&mut world, e, 1);
    assert_eq!((saved(&world), listed(&world)), (vec![(2, 2)], 2));
    assert_eq!(world.get::<LootInventory>(e).unwrap().0.slot(0), None, "its slot is free");
    assert!(!dirty(&mut world), "Remove marks nothing");

    heartbeat(&mut world);
    assert_eq!((saved(&world), listed(&world)), (vec![(2, 2)], 1));
    assert!(dirty(&mut world));
}

#[test]
fn the_heartbeat_marks_a_removed_items_container_dirty_once() {
    let mut world = World::new();
    let mut ids = NetIds::default();
    let mut inv = PlayerInventory::server_init(&mut ids);
    for c in &mut inv.containers.0 {
        c.dirty = false;
    }
    let p = world.spawn(inv).id();
    queue(&mut world, p, 1);
    let dirty = |w: &World| w.get::<PlayerInventory>(p).unwrap().containers.0.each_ref().map(|c| c.dirty);
    assert_eq!(dirty(&world), [false; 3], "not before the heartbeat");
    heartbeat(&mut world);
    assert_eq!(dirty(&world), [false, true, false]);
    world.get_mut::<PlayerInventory>(p).unwrap().containers.0[1].dirty = false;
    heartbeat(&mut world);
    assert_eq!(dirty(&world), [false; 3], "the queue drained");
}
