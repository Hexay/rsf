//! A player standing in a catapult where its raised arm leaves room, as data/repro/siege-bodies.txt's does.

use std::time::Duration;

use bevy_ecs::prelude::*;
use rsf_net::{Payload, RpcMessage};

use super::car_lock_rpcs::rpc_id;
use super::damage_fixture::player;
use super::gun_mods::move_item;
use super::harness::Harness;
use super::metabolism_fixture::give;
use crate::base::flags::{self, RESERVED4};
use crate::entity::Networkable;
use crate::loot::{LootInventory, player_loot};
use crate::math::Vec3;
use crate::weapons::world_object::Parented;

const CATAPULT: &str = "assets/content/vehicles/siegeweapons/catapult/catapult.entity.prefab";
const FRAME: Duration = Duration::from_millis(40);

fn awake_with_catapult() -> (Harness, Entity, Entity) {
    let mut h = Harness::from_sim(super::player_water::boot_with(|c| c.physx = false));
    h.join(1, 7);
    let me = player(&h, 1);
    let start = crate::entity::bounds::position(h.sim.world(), me).unwrap();
    h.wake(1, Vec3::new(start.x, start.y, start.z));
    let w = h.sim.world_mut();
    let id = w.resource::<crate::truth::Prefabs>().id_of(CATAPULT).unwrap();
    let catapult = crate::entity::spawn::create_entity(w, id, Vec3::new(13.0, 21.0, -123.0), Vec3::ZERO).unwrap();
    // as the recording's stands on its slope
    let held = crate::entity::bounds::StoredRotation::new(rsf_physics::quat(0.013_377_77, -0.710_955, 0.119_239_14, 0.692_925_7));
    w.entity_mut(catapult).insert((crate::entity::Transform { position: Vec3::new(13.0, 21.0, -123.0), rotation: held.euler }, held));
    crate::entity::colliders::move_colliders(w, catapult);
    for _ in 0..10 {
        let _ = h.advance(FRAME);
    }
    (h, me, catapult)
}

/// Gotcha: a catapult without PhysX hangs where it was made; the player would fall from it.
fn stand(h: &mut Harness, me: Entity) {
    crate::entity::antihack::teleport(h.sim.world_mut(), me, Vec3::new(14.0, 21.185, -123.008));
    let _ = h.advance(FRAME);
}

fn call(h: &mut Harness, e: Entity, name: &str) {
    let entity = h.sim.world().get::<Networkable>(e).unwrap().id.0;
    let _ = h.send(1, RpcMessage { entity, name_id: rpc_id(name), args: Vec::new() }.encode().unwrap());
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_player_loads_the_bee_bomb() {
    let (mut h, me, catapult) = awake_with_catapult();
    let w = h.sim.world_mut();
    let boxes: Vec<_> = w.query::<(Entity, &Parented, &LootInventory)>().iter(w).filter(|(_, p, _)| p.parent == catapult).map(|(e, ..)| e).collect();
    let [storage] = boxes[..] else { panic!("{} storages", boxes.len()) };
    let itemid = |w: &World, n: &str| w.resource::<crate::truth::ItemDefinitions>().by_name(n).unwrap().itemid;
    let (bee, boulder, wood) = (itemid(w, "catapult.ammo.bee"), itemid(w, "catapult.ammo.boulder"), itemid(w, "wood"));
    let container = w.get::<LootInventory>(storage).unwrap().0.uid;
    let loaded = |h: &Harness| h.sim.world().get::<LootInventory>(storage).unwrap().0.items.iter().map(|i| i.itemid).collect::<Vec<_>>();
    for (item, taken) in [(wood, vec![]), (boulder, vec![boulder]), (bee, vec![bee])] {
        h.sim.world_mut().get_mut::<LootInventory>(storage).unwrap().0.items.clear();
        let uid = give(&mut h, 1, item, 1).0;
        stand(&mut h, me);
        call(&mut h, catapult, "Catapult.SERVER_OpenAmmo");
        assert!(player_loot::is_looting(h.sim.world(), me));
        let _ = move_item(&mut h, uid, container, 0);
        assert_eq!(loaded(&h), taken, "item {item}");
    }
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_player_under_the_raised_arm_reloads() {
    let (mut h, me, catapult) = awake_with_catapult();
    let reloading = |h: &Harness, e: Entity| flags::has(h.sim.world(), e, RESERVED4);
    stand(&mut h, me);
    call(&mut h, catapult, "Catapult.SERVER_ReloadStart");
    stand(&mut h, me);
    assert!(reloading(&h, catapult), "nothing is between the player's eyes");
    // `catapult.reload 0`
    crate::vehicle::catapult::reload::admin_reload(h.sim.world_mut(), catapult, 0);
    stand(&mut h, me);
    let seen = crate::entity::guards::is_visible(h.sim.world(), catapult, me, 3.0);
    assert!(!seen, "the arm came down on the player's head");
}
