use rsf_server::clocks::spoil_swap::*;
use crate::item::container::Accept;
use crate::truth::ItemDefinition;
use bevy_ecs::prelude::*;
use rsf_server::clocks::spoil::Holder;
use rsf_server::item::{Item, ItemContainer};
use rsf_server::loot::LootInventory;
use rsf_server::truth::ItemDefinitions;

#[test]
fn spoiled_food_becomes_its_spoil_item_with_the_same_amount() {
    let mut world = World::new();
    let def = |itemid, name: &str, spoil: Option<&str>| ItemDefinition {
        itemid,
        shortname: name.into(),
        stackable: 10,
        spoil_hours: spoil.map(|_| 1.0),
        spoil_item: spoil.map(Into::into),
        ..Default::default()
    };
    let apple = def(1, "apple", Some("apple.spoiled"));
    let mut c = ItemContainer::server_initialize(100, 6, 0, 0, Accept::Any);
    c.insert(Item::new(5, &apple, 3, 0)).unwrap();
    world.insert_resource(ItemDefinitions::new([apple, def(2, "apple.spoiled", None)]));
    world.insert_resource(crate::entity::NetIds::default());
    world.insert_resource(crate::entity::NetIndex::default());
    let e = world.spawn(LootInventory(c)).id();
    swap(&mut world, e, Holder::Loot, 5, 1);
    let c = &world.get::<LootInventory>(e).unwrap().0;
    assert_eq!(c.items.iter().map(|i| (i.itemid, i.amount, i.position)).collect::<Vec<_>>(), vec![(2, 3, 0)]);
}
