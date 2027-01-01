//! A loot wagon's crates: a random set, shut to a player until the coaling tower has emptied the wagon. What dead cars drop.

use bevy_ecs::prelude::Entity;

use super::coaling_tower::{press, tower_at, until};
use super::train_couple::{at, wagon_of};
use super::train_drive::{Driver, in_cab};
use crate::base::flags::{BUSY, RESERVED5};
use crate::children::parented_children;
use crate::deployable::ctx;
use crate::entity::Transform;
use crate::entity::bounds::world_frame;
use crate::loot::source;

const LOOT: &str = "assets/content/vehicles/trains/wagons/trainwagonunloadableloot.entity.prefab";
const LOW_GRADE: i32 = -946369541;

fn crates(d: &mut Driver, wagon: Entity) -> Vec<Entity> {
    let w = d.h.sim.world_mut();
    parented_children(w, wagon).into_iter().filter(|&c| ctx::is(w, c, "LootContainer")).collect()
}

fn paths(d: &mut Driver, wagon: Entity) -> Vec<String> {
    let kids = crates(d, wagon);
    let w = d.h.sim.world();
    let path = |e: &Entity| {
        let id = w.get::<crate::entity::Networkable>(*e).unwrap().prefab_id;
        w.resource::<crate::truth::Prefabs>().get(id).unwrap().path.to_lowercase()
    };
    kids.iter().map(path).collect()
}

fn locked(d: &Driver, e: Entity) -> bool {
    source::get(d.h.sim.world(), None, e).expect("an inventory").is_locked()
}

/// The client opens the crate and drags its first item to its own inventory; whether it left the crate.
fn takes_from(d: &mut Driver, crated: Entity) -> bool {
    let player = d.player;
    let w = d.h.sim.world_mut();
    let beside = world_frame(w, crated).0;
    w.get_mut::<Transform>(player).unwrap().position = beside.into();
    let open = w.resource::<crate::truth::StringPool>().get("RPC_OpenLoot");
    let m = rsf_net::RpcMessage { entity: ctx::net_id(w, crated), name_id: open, args: vec![] };
    let me = ctx::net_id(w, player);
    d.h.send(1, rsf_net::Payload::encode(&m).unwrap());
    assert_eq!(crate::loot::deposit::open_loot(d.h.sim.world(), player), Some(crated), "the crate's panel");
    let uid = source::get(d.h.sim.world(), None, crated).unwrap().items.first().expect("an empty crate").uid;
    let args = [&uid.to_le_bytes()[..], &0u64.to_le_bytes(), &[u8::MAX], &0u32.to_le_bytes(), &0i32.to_le_bytes()].concat();
    let m = rsf_net::RpcMessage { entity: me, name_id: crate::entity::rpc_inventory::MOVE_ITEM, args };
    // a step puts the player back where its client says it stands
    d.h.sim.world_mut().get_mut::<Transform>(player).unwrap().position = beside.into();
    d.h.send(1, rsf_net::Payload::encode(&m).unwrap());
    assert_eq!(crate::loot::deposit::open_loot(d.h.sim.world(), player), Some(crated), "refused for the distance");
    let gone = !source::get(d.h.sim.world(), None, crated).is_some_and(|c| c.items.iter().any(|i| i.uid == uid));
    crate::loot::panel::clear(d.h.sim.world_mut(), player);
    gone
}

fn dropped(d: &mut Driver) -> usize {
    let w = d.h.sim.world_mut();
    let bags = w.query::<&crate::combat::drop_container::DroppedItemContainer>().iter(w).count();
    bags + w.query::<&crate::entity::world_item::WorldItem>().iter(w).count()
}

#[test]
#[ignore = "needs out/m2-26139947 and out/truth/26139947"]
fn a_loot_wagons_crates_open_once_the_tower_has_emptied_it() {
    let mut d = in_cab(false, 30, 5.0, true);
    let wagon = wagon_of(&mut d, LOOT, 40.0, true);
    let kids = crates(&mut d, wagon);
    assert!(kids.len() == 4 || kids.len() == 5, "{} crates", kids.len());
    assert!(kids.iter().all(|&c| locked(&d, c)), "a full wagon's crate is open");
    assert!(!takes_from(&mut d, kids[0]), "taken out of a locked crate");

    let tower = tower_at(&mut d, wagon, 0.0);
    until(&mut d, 40, "lined up", |d| ctx::has(d.h.sim.world(), tower, RESERVED5));
    press(&mut d, tower, "RPC_Unload");
    assert!(ctx::has(d.h.sim.world(), tower, BUSY), "not unloading");
    until(&mut d, 3000, "empty", |d| !ctx::has(d.h.sim.world(), tower, BUSY));
    assert!(kids.iter().all(|&c| !locked(&d, c)), "still locked");
    assert!(takes_from(&mut d, kids[0]), "nothing taken out of the open crate");

    let before = dropped(&mut d);
    crate::entity::kill::kill(d.h.sim.world_mut(), wagon);
    assert!(dropped(&mut d) > before, "open crates leave nothing");
}

/// The world's own wagons (`traincar.population`) come this way, not through a command.
#[test]
#[ignore = "needs out/m2-26139947 and out/truth/26139947"]
fn a_loot_wagon_the_spawn_handler_makes_has_its_crates() {
    let mut d = in_cab(false, 30, 5.0, true);
    let other = wagon_of(&mut d, LOOT, 40.0, true);
    let on_track = at(&d, other);
    let w = d.h.sim.world_mut();
    crate::entity::kill::kill(w, other);
    let prefab = w.resource::<crate::truth::Prefabs>().id_of(LOOT).unwrap();
    let wagon = crate::spawn_group::create_spawned(w, prefab, on_track).expect("a wagon");
    let n = crates(&mut d, wagon).len();
    assert!(n == 4 || n == 5, "{n} crates");
}

#[test]
#[ignore = "needs out/m2-26139947 and out/truth/26139947"]
fn loot_wagons_carry_different_sets_of_crates() {
    let mut d = in_cab(false, 30, 5.0, true);
    let mut seen = std::collections::BTreeSet::new();
    for _ in 0..12 {
        let wagon = wagon_of(&mut d, LOOT, 40.0, true);
        let set = paths(&mut d, wagon);
        let info = crate::truth::Prefabs::get(d.h.sim.world().resource(), d.h.sim.world().get::<crate::entity::Networkable>(wagon).unwrap().prefab_id).unwrap().clone();
        assert!(info.fields.vehicle.unwrap().loot_layouts.contains(&set), "no layout of the prefab: {set:?}");
        seen.insert(set);
        let before = dropped(&mut d);
        crate::entity::kill::kill(d.h.sim.world_mut(), wagon);
        assert_eq!(dropped(&mut d), before, "locked crates dropped something");
    }
    println!("measured sets: {}", seen.len());
    assert!(seen.len() > 1, "always the same crates");
}

#[test]
#[ignore = "needs out/m2-26139947 and out/truth/26139947"]
fn a_destroyed_workcart_drops_its_boxs_items() {
    let mut d = in_cab(false, 30, 5.0, true);
    let car = d.car;
    let w = d.h.sim.world_mut();
    let id = crate::vehicle::loot::storage_id(w, car, "itemStoragePrefab").expect("a box");
    let hold = w.resource::<crate::entity::NetIndex>().0[&crate::entity::NetId(id)];
    let item = crate::item_create::create(w, LOW_GRADE, 50).unwrap();
    crate::admin::containers::with_inventory(w, hold, |_, c| c.items.push(item));
    let (before, stood) = (dropped(&mut d), at(&d, car));
    crate::entity::kill::kill(d.h.sim.world_mut(), car);
    println!("measured workcart at {stood:?}: {} dropped", dropped(&mut d) - before);
    assert_eq!(dropped(&mut d), before + 1);
}
