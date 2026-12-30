//! Thin items dropped on the real terrain in the PhysX scene stay on it (`item_physics::valid_position`).

use super::physx_player_boat::{FIXED, boot, one_scene};
use crate::entity::Transform;
use crate::entity::world_item::drop_moving;
use crate::gather::give::create;
use crate::math::Vec3;
use crate::truth::ItemDefinitions;
use crate::world::WorldInfo;

/// How many of 100 of `item`, 2 m apart, are under the ground 10 s after their drop.
fn sunk(item: &str) -> usize {
    let lock = one_scene();
    let mut sim = boot();
    let w = sim.world_mut();
    let id = w.resource::<ItemDefinitions>().by_name(item).map(|d| d.itemid).unwrap();
    let ground = |w: &bevy_ecs::prelude::World, x: f32, z: f32| w.resource::<WorldInfo>().height.height(x, z);
    let mut drops = Vec::new();
    for i in 0..100u8 {
        let (x, z) = (-270.0 + f32::from(i % 10) * 2.0, 430.0 + f32::from(i / 10) * 2.0);
        let (it, y) = (create(w, id, 1).unwrap(), ground(w, x, z) + 1.5);
        drops.push(drop_moving(w, it, Vec3::new(x, y, z), rsf_physics::v3(1.0, -2.0, 0.5)).unwrap());
    }
    for i in 1..=160 {
        sim.step(FIXED * i, Vec::new());
    }
    let w = sim.world();
    let above = |p: Vec3| p.y - ground(w, p.x, p.z);
    let left: Vec<f32> = drops.iter().filter_map(|&e| w.get::<Transform>(e)).map(|t| above(t.position)).collect();
    assert!(left.iter().any(|&h| h < 0.2), "none has fallen: {left:?}");
    let n = drops.len() - left.iter().filter(|&&h| h > -0.2).count();
    drop(sim);
    drop(lock);
    n
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_laid_egg_does_not_roll() {
    let lock = one_scene();
    let mut sim = boot();
    let w = sim.world_mut();
    let id = w.resource::<ItemDefinitions>().by_name("egg").map(|d| d.itemid).unwrap();
    let egg = create(w, id, 1).unwrap();
    let y = w.resource::<WorldInfo>().height.height(-270.0, 430.0);
    let e = crate::entity::world_item::drop_at_rest(w, egg, Vec3::new(-270.0, y + 1.0, 430.0), None).unwrap();
    let laid = w.get::<Transform>(e).unwrap().position;
    assert!(laid.y < y + 0.5, "settled on the ground");
    for i in 1..=80 {
        sim.step(FIXED * i, Vec::new());
    }
    let after = sim.world().get::<Transform>(e).unwrap().position;
    drop(sim);
    drop(lock);
    assert_eq!(after, laid);
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn thin_items_stay_on_the_ground() {
    assert_eq!([sunk("cassette"), sunk("mushroom")], [0, 0], "cassettes and mushrooms under the ground");
}
