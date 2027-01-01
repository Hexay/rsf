//! Building blocks in the PhysX scene: their colliders are their skin's (`BuildingBlock.ChangeSkin`), not their prefab's.

use bevy_ecs::prelude::*;

use super::physx_player_boat::{FIXED, boot, one_scene};
use crate::entity::Transform;
use crate::entity::world_item::drop_moving;
use crate::gather::give::create;
use crate::math::Vec3;
use crate::truth::{ItemDefinitions, Prefabs};
use crate::world::WorldInfo;

const FOUNDATION: &str = "assets/prefabs/building core/foundation/foundation.prefab";
const MINICOPTER: &str = "assets/content/vehicles/minicopter/minicopter.entity.prefab";
const X: f32 = -270.0;
const Z: f32 = 430.0;

fn height(w: &World, e: Entity) -> f32 {
    w.get::<Transform>(e).expect("the item is gone").position.y
}

/// Some wood falling from 1.5 m above `floor`.
fn dropped(w: &mut World, floor: f32) -> Entity {
    let wood = w.resource::<ItemDefinitions>().by_name("wood").map(|d| d.itemid).unwrap();
    let item = create(w, wood, 1).unwrap();
    drop_moving(w, item, Vec3::new(X, floor + 1.5, Z), rsf_physics::v3(0.0, -1.0, 0.0)).unwrap()
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947, out/building/26139947 and out/physics/26139947"]
fn an_item_lies_on_a_floor_and_falls_when_it_goes() {
    let _lock = one_scene();
    let mut sim = boot();
    let w = sim.world_mut();
    let floor = w.resource::<WorldInfo>().height.height(X, Z) + 6.0;
    let prefab = w.resource::<Prefabs>().id_of(FOUNDATION).unwrap();
    let block = crate::entity::spawn::create_entity_rotated(w, prefab, Vec3::new(X, floor, Z), rsf_physics::quat(0.0, 0.0, 0.0, 1.0)).unwrap();
    let bag = dropped(w, floor);
    (1..=48).for_each(|i| drop(sim.step(FIXED * i, Vec::new())));
    // the scene itself: an item's own position guard (`valid_position`) asks other colliders
    let below = |w: &World| w.get_non_send::<crate::item_physics::physx::Scene>().unwrap().world.raycast([X + 1.0, floor + 2.0, Z + 1.0], [0.0, -1.0, 0.0], 3.0).map(|h| h.distance);
    println!("\nhorse: the scene's floor is {:?} m below 2 m", below(sim.world()));
    assert!(below(sim.world()).is_some_and(|d| (1.7..2.3).contains(&d)), "no floor in the scene");
    let lies = height(sim.world(), bag) - floor;
    println!("\nhorse: lies {lies:.2} m above the floor's pivot");
    assert!((-0.1..0.6).contains(&lies), "{lies} m from the floor");
    crate::entity::kill::kill(sim.world_mut(), block);
    let bag = dropped(sim.world_mut(), floor);
    (49..=96).for_each(|i| drop(sim.step(FIXED * i, Vec::new())));
    let fell = height(sim.world(), bag) - floor;
    assert!(fell < -5.0, "hangs {fell} m from where the floor was");
}

/// Where some wood dropped onto a minicopter ends, over the floor both are on, and how high the helicopter reaches there.
fn dropped_onto_a_minicopter(rides: bool) -> (f32, f32) {
    let mut sim = boot();
    let w = sim.world_mut();
    w.resource_mut::<crate::config::ServerConfig>().physx_rides = rides;
    let floor = w.resource::<WorldInfo>().height.height(X, Z) + 6.0;
    for (path, up) in [(FOUNDATION, 0.0), (MINICOPTER, 0.3)] {
        let prefab = w.resource::<Prefabs>().id_of(path).unwrap();
        crate::entity::spawn::create_entity(w, prefab, Vec3::new(X, floor + up, Z), Vec3::ZERO).unwrap();
    }
    (1..=32).for_each(|i| drop(sim.step(FIXED * i, Vec::new())));
    let w = sim.world_mut();
    let hit = w.get_non_send::<crate::item_physics::physx::Scene>().unwrap().world.raycast([X, floor + 4.0, Z], [0.0, -1.0, 0.0], 8.0);
    let bag = dropped(w, floor + 2.0);
    (33..=96).for_each(|i| drop(sim.step(FIXED * i, Vec::new())));
    (height(sim.world(), bag) - floor, hit.map_or(f32::MIN, |h| 4.0 - h.distance))
}

/// Every collider of a minicopter has `excludeLayers` 0x80000200: ragdolls and dropped items.
#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947, out/building/26139947 and out/physics/26139947"]
fn an_item_falls_through_a_helicopters_hull() {
    let _lock = one_scene();
    for rides in [false, true] {
        let (lies, hull) = dropped_onto_a_minicopter(rides);
        println!("\nhull: rides {rides}: the hull is at {hull:.2} m, the wood at {lies:.2} m");
        assert!(hull > 1.5, "no helicopter in the scene: {hull}");
        // the fuel storage's own small box, half a metre up, excludes nothing
        assert!((-0.1..0.7).contains(&lies), "rides {rides}: {lies} m from the floor");
    }
}
