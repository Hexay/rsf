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

/// `Item.UseItem` in the fog machine, the crafter and the conveyor's quick move: `MarkDirty` only while some is left.
#[test]
fn an_io_machine_that_uses_an_item_up_marks_nothing_dirty() {
    use rsf_server::io::{fog, industrial::{conveyor_move, crafter}};
    let mut world = World::new();
    world.init_resource::<crate::entity::NetIndex>();
    world.init_resource::<crate::truth::ItemDefinitions>();
    let def = crate::truth::ItemDefinition { stackable: 1000, ..Default::default() };
    let storage = |world: &mut World, uid, slot, amount| {
        let mut c = ItemContainer::server_initialize(13, 13, 0, 0, Accept::Any);
        c.items = vec![Item { position: slot, ..Item::new(uid, &def, amount, 0) }];
        c.dirty = false;
        world.spawn(LootInventory(c)).id()
    };
    let (fogger, crafts) = (storage(&mut world, 1, 0, 3), storage(&mut world, 2, 4, 3));
    let (from, to) = (storage(&mut world, 3, 0, 3), storage(&mut world, 4, 0, 1));
    let itemid = world.get::<LootInventory>(fogger).unwrap().0.items[0].itemid;
    let quick = |w: &mut World, n| {
        let key = w.get::<LootInventory>(from).unwrap().0.items[0].clone();
        let mut used_up = false;
        assert!(conveyor_move::attempt_move(w, &mut used_up, (from, to), &key, 0, n, (0, 12)).0);
        used_up
    };
    let dirty = |w: &mut World, e| std::mem::take(&mut w.get_mut::<LootInventory>(e).unwrap().0.dirty);

    fog::use_slot0(&mut world, fogger, 1);
    crafter::consume_input_ingredient(&mut world, crafts, itemid, 1.0);
    assert!(!quick(&mut world, 1));
    assert_eq!([fogger, crafts, from].map(|e| dirty(&mut world, e)), [true; 3], "some left");

    fog::use_slot0(&mut world, fogger, 2);
    crafter::consume_input_ingredient(&mut world, crafts, itemid, 2.0);
    assert!(quick(&mut world, 2));
    assert_eq!([fogger, crafts, from].map(|e| dirty(&mut world, e)), [false; 3], "used up");

    heartbeat(&mut world);
    assert_eq!([fogger, crafts, from].map(|e| dirty(&mut world, e)), [true; 3], "out of the list");
}

/// `EntityFuelSystem.TryUseFuel` and `ItemBasedFlowRestrictor.TickDestroyPassthroughItem`: both only `UseItem`.
#[test]
fn the_last_fuel_and_a_spent_fuse_fill_their_container_until_the_heartbeat() {
    use rsf_server::{io::fuse, vehicle::engine::fuel_env};
    let mut world = World::new();
    world.init_resource::<crate::entity::NetIndex>();
    world.init_resource::<crate::truth::ItemDefinitions>();
    let def = crate::truth::ItemDefinition { stackable: 1000, ..Default::default() };
    let [tank, fusebox] = [1, 2].map(|uid| {
        let mut c = ItemContainer::server_initialize(uid + 10, 1, 0, 0, Accept::Any);
        c.items = vec![Item { position: 0, ..Item::new(uid, &def, 1, 0) }];
        c.dirty = false;
        world.spawn(LootInventory(c)).id()
    });
    let vehicle = world.spawn_empty().id();
    let full = |w: &World| [tank, fusebox].map(|e| (w.get::<LootInventory>(e).unwrap().0.is_full(), w.get::<LootInventory>(e).unwrap().0.slot(0)));

    assert!(fuel_env::use_item(&mut world, vehicle, tank, 1));
    fuse::destroy_passthrough_item(&mut world, fusebox);
    assert_eq!(full(&world), [(true, None); 2]);
    assert!(!world.get::<LootInventory>(tank).unwrap().0.dirty, "Remove marks nothing");

    heartbeat(&mut world);
    assert_eq!(full(&world), [(false, None); 2]);
    assert!(world.get::<LootInventory>(tank).unwrap().0.dirty);
}

#[test]
fn the_heartbeat_marks_a_removed_items_container_dirty_once() {
    let mut world = World::new();
    world.init_resource::<crate::entity::NetIndex>();
    world.init_resource::<crate::truth::ItemDefinitions>();
    let mut ids = NetIds::default();
    let mut inv = PlayerInventory::server_init(&mut ids);
    inv.containers.0[1].items = vec![Item { position: 0, ..Item::new(1, &crate::truth::ItemDefinition::default(), 1, 0) }];
    for c in &mut inv.containers.0 {
        c.dirty = false;
    }
    let p = world.spawn(inv).id();
    remove_player_item(&mut world, p, 1);
    let dirty = |w: &World| w.get::<PlayerInventory>(p).unwrap().containers.0.each_ref().map(|c| c.dirty);
    assert_eq!(dirty(&world), [false; 3], "not before the heartbeat");
    heartbeat(&mut world);
    assert_eq!(dirty(&world), [false, true, false]);
    world.get_mut::<PlayerInventory>(p).unwrap().containers.0[1].dirty = false;
    heartbeat(&mut world);
    assert_eq!(dirty(&world), [false; 3], "the queue drained");
}
