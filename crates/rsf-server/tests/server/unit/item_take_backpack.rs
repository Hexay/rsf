use crate::item::container::Accept;
use crate::truth::ItemDefinition;
use rsf_server::item::moves::{Containers, WEAR};
use rsf_server::item::take::{any_backpack, backpack_with_inventory, player_amount};
use rsf_server::item::{Item, ItemContainer};
use rsf_server::truth::ItemDefinitions;

const WOOD: i32 = 1;
const PACK: i32 = 2;

fn def(itemid: i32, name: &str) -> ItemDefinition {
    ItemDefinition { itemid, shortname: name.into(), stackable: 1000, ..Default::default() }
}

fn containers(pack_contents: Option<ItemContainer>) -> (Containers, ItemDefinitions) {
    let (wood, pack) = (def(WOOD, "wood"), def(PACK, "smallbackpack"));
    let new = || ItemContainer::server_initialize(100, 24, 0, 0, Accept::Any);
    let mut c = Containers([new(), new(), new()]);
    c.0[0].insert(Item::new(10, &wood, 30, 0)).unwrap();
    let mut b = Item::new(11, &pack, 1, 0);
    b.position = 7;
    b.contents = pack_contents.map(Box::new);
    c.0[WEAR].items.push(b);
    (c, ItemDefinitions::new([wood, pack]))
}

#[test]
fn the_backpack_counts_only_when_asked_and_only_with_contents() {
    let wood = def(WOOD, "wood");
    let mut inner = ItemContainer::server_initialize(101, 6, 0, 0, Accept::Any);
    inner.insert(Item::new(12, &wood, 20, 0)).unwrap();
    let (c, defs) = containers(Some(inner));
    assert_eq!(any_backpack(&c).map(|b| b.uid), Some(11));
    assert_eq!(player_amount(&c, &defs, WOOD, false, false), 30, "the defaults skip the backpack");
    assert_eq!(player_amount(&c, &defs, WOOD, true, false), 50);
    assert_eq!(player_amount(&c, &defs, 0, true, false), 0, "itemid 0");

    let (c, defs) = containers(None);
    assert!(any_backpack(&c).is_some() && backpack_with_inventory(&c).is_none());
    assert_eq!(player_amount(&c, &defs, WOOD, true, false), 30);
}
