//! Where a given item lands with a full main inventory and a worn backpack
//! (`GiveItemOptions.BackpackOverflow`).

use std::collections::HashMap;

use bevy_ecs::prelude::{Entity, World};
use rsf_net::{Payload, RpcMessage};

use super::gather::{CLOTH, Player, WOOD, player};
use super::harness::*;
use crate::entity::inventory::PlayerInventory;
use crate::entity::{NetId, NetIndex};
use crate::gather::give::{GiveReason, create, give_item};
use crate::item::Item;
use crate::item::moves::{BELT, MAIN, WEAR};
use crate::loot::pickup::PICKUP;
use crate::math::Vec3;
use crate::testing::synthetic::{HEMP, PINE};
use crate::truth::ItemDefinitions;

pub(super) const SCRAP: i32 = -932_201_673;
pub(super) const BAG: i32 = 2_068_884_361;
const FILLER: i32 = 77_001;

/// items.json's smallbackpack (26139947), and an unstackable filler.
const ITEMS: &str = r#"[{"itemid":2068884361,"shortname":"smallbackpack","stackable":1,"flags":"Backpack","itemType":"Generic","category":"Attire","condition":{"enabled":false,"max":0.0},
 "itemModOrder":["ItemModWearable","ItemModContainerRads","ItemModBackpack"],"components":[
  {"$type":"ItemModBackpack","DropWhenDowned":true,"containerVolumeWhenFilled":2},
  {"$type":"ItemModContainerRads","availableSlots":[],"canLootInWorld":true,"capacity":12,"containerFlags":"0","containerVolume":1,"defaultContents":[],"maxStackSize":0,"onlyAllowedContents":"Generic","onlyAllowedItemType":null,"pickupInWorldDelay":3.5,"validItemWhitelist":[]},
  {"$type":"ItemModWearable","equipOnPickup":true,"equipOnRightClick":true}]},
 {"itemid":77001,"shortname":"filler","stackable":1,"flags":"0","itemType":"Generic","condition":{"enabled":false,"max":0.0},"components":[]}]"#;

pub(super) fn add_items(w: &mut World) {
    let extra = ItemDefinitions::from_json(ITEMS, w.resource(), &HashMap::new()).unwrap();
    let defs: Vec<_> = w.resource::<ItemDefinitions>().iter().chain(extra.iter()).cloned().collect();
    w.insert_resource(ItemDefinitions::new(defs));
}

pub(super) fn with_items() -> Player {
    let mut p = player();
    add_items(p.h.sim.world_mut());
    p
}

/// A backpack with 1 cloth in it.
pub(super) fn filled_backpack(w: &mut World) -> Item {
    let (mut bag, cloth) = (create(w, BAG, 1).unwrap(), create(w, CLOTH, 1).unwrap());
    bag.contents.as_mut().unwrap().insert(cloth).unwrap();
    bag
}

pub(super) fn me(w: &World) -> Entity {
    w.resource::<NetIndex>().0[&NetId(A_ID)]
}

pub(super) fn put(p: &mut Player, container: usize, mut item: Item, slot: i32) {
    item.position = slot;
    let w = p.h.sim.world_mut();
    let e = me(w);
    w.get_mut::<PlayerInventory>(e).unwrap().containers.0[container].insert(item).unwrap();
}

pub(super) fn wear_backpack(p: &mut Player) {
    let bag = create(p.h.sim.world_mut(), BAG, 1).unwrap();
    assert_eq!(bag.contents.as_ref().unwrap().capacity, 12);
    put(p, WEAR, bag, 7);
}

pub(super) fn fill(p: &mut Player, container: usize) {
    while !inv(p).containers.0[container].is_full() {
        let item = create(p.h.sim.world_mut(), FILLER, 1).unwrap();
        put(p, container, item, -1);
    }
}

pub(super) fn inv(p: &Player) -> &PlayerInventory {
    let w = p.h.sim.world();
    w.get::<PlayerInventory>(me(w)).unwrap()
}

/// A worn backpack and a full main inventory; the belt keeps its free slots.
pub(super) fn overflowing() -> Player {
    let mut p = with_items();
    wear_backpack(&mut p);
    fill(&mut p, MAIN);
    assert!(!inv(&p).containers.0[BELT].is_full());
    p
}

fn of<'a>(items: impl IntoIterator<Item = &'a Item>, itemid: i32) -> i32 {
    items.into_iter().filter(|i| i.itemid == itemid).map(|i| i.amount).sum()
}

pub(super) fn in_backpack(p: &Player, itemid: i32) -> i32 {
    let wear = &inv(p).containers.0[WEAR];
    wear.slot(7).and_then(|i| wear.items[i].contents.as_deref()).map_or(0, |c| of(&c.items, itemid))
}

pub(super) fn in_container(p: &Player, container: usize, itemid: i32) -> i32 {
    of(&inv(p).containers.0[container].items, itemid)
}

pub(super) fn rpc(p: &mut Player, entity: u64, name_id: u32) {
    p.h.send(1, RpcMessage { entity, name_id, args: Vec::new() }.encode().unwrap());
}

#[test]
fn a_collectible_overflows_into_the_worn_backpack() {
    let mut p = overflowing();
    let hemp = p.spawn(HEMP, Vec3::new(1.0, 0.0, 0.0));
    rpc(&mut p, hemp, PICKUP);
    assert_eq!((in_backpack(&p, CLOTH), in_container(&p, BELT, CLOTH)), (10, 0));
}

/// `ItemModEntity.playerOnlyEntity` (a seed's planner): the contents of a worn backpack have no owner player.
#[test]
fn a_planner_gets_its_entity_in_main_and_none_in_the_worn_backpack() {
    const PLANNER: i32 = 77_002;
    let held = |mut p: Player| {
        let w = p.h.sim.world_mut();
        let mut def = w.resource::<ItemDefinitions>().get(FILLER).unwrap().clone();
        (def.itemid, def.player_only_entity, def.held_entity) = (PLANNER, true, Some(1));
        let defs: Vec<_> = w.resource::<ItemDefinitions>().iter().cloned().chain([def]).collect();
        w.insert_resource(ItemDefinitions::new(defs));
        let at = w.get::<crate::entity::Transform>(me(w)).unwrap().position;
        let item = create(w, PLANNER, 1).unwrap();
        let id = super::pickup_timer::drop_visible(w, item, Vec3::new(at.x + 1.0, at.y + 1.0, at.z));
        rpc(&mut p, id, PICKUP);
        let [main, wear] = [MAIN, WEAR].map(|c| inv(&p).containers.0[c].items.clone());
        let bags = wear.iter().filter_map(|i| i.contents.as_deref()).flat_map(|c| &c.items);
        main.iter().chain(bags).find(|i| i.itemid == PLANNER).map(|i| i.held_entity != 0)
    };
    assert_eq!((held(with_items()), held(overflowing())), (Some(true), Some(false)));
}

#[test]
fn a_gathered_resource_overflows_into_the_worn_backpack() {
    let mut p = overflowing();
    let tree = p.spawn(PINE, Vec3::new(1.0, 0.0, 0.0));
    p.swing(tree, rsf_physics::v3(-0.3, 2.5, 0.0));
    assert_eq!((in_backpack(&p, WOOD), in_container(&p, BELT, WOOD)), (5, 0));
}

#[test]
fn a_plants_fruit_overflows_into_the_worn_backpack() {
    let mut p = overflowing();
    let w = p.h.sim.world_mut();
    let to = me(w).to_bits();
    let fruit = rsf_farm::model::Effect::Give { from: 0, player: Some(to), item: "cloth".into(), amount: 4, genes: None, condition: None };
    crate::farming::install_plants(w, Default::default());
    crate::farming::with_farm(w, |farm, _| farm.effects.push(fruit)).unwrap();
    assert_eq!((in_backpack(&p, CLOTH), in_container(&p, BELT, CLOTH)), (4, 0));
}

#[test]
fn a_give_without_the_option_goes_to_the_belt() {
    let mut p = overflowing();
    let w = p.h.sim.world_mut();
    let (e, item) = (me(w), create(w, SCRAP, 2).unwrap());
    give_item(w, e, item, GiveReason::PickedUp);
    assert_eq!((in_backpack(&p, SCRAP), in_container(&p, BELT, SCRAP)), (0, 2));
}
