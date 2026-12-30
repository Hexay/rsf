//! Items dropped on a tugboat's deck in the PhysX scene: `TriggerParent` takes them, `SleepCheck` lays them down, the
//! boat's end lets them go (`item_physics::parented`, `parent::trigger`).

use bevy_ecs::prelude::*;

use super::physx_player_boat::{FIXED, boot, one_scene};
use crate::children::parent_of;
use crate::entity::Transform;
use crate::entity::world_item::drop_moving;
use crate::gather::give::create;
use crate::item_physics::parented::is_kinematic;
use crate::math::Vec3;
use crate::sim::Sim;
use crate::truth::ItemDefinitions;
use crate::world::WorldInfo;

const TUGBOAT: &str = "assets/content/vehicles/boats/tugboat/tugboat.prefab";

fn deep_water(w: &World) -> Vec3 {
    let h = &w.resource::<WorldInfo>().height;
    let spots = (-12..12i8).flat_map(|x| (-12..12i8).map(move |z| (f32::from(x) * 40.0, f32::from(z) * 40.0)));
    let (x, z) = spots.into_iter().find(|&(x, z)| h.height(x, z) < -12.0).expect("deep water");
    Vec3::new(x, 0.5, z)
}

/// A tugboat afloat and a stack of stones dropped onto its deck.
fn dropped(sim: &mut Sim) -> (Entity, Entity) {
    let w = sim.world_mut();
    let at = deep_water(w);
    let prefab = w.resource::<crate::truth::Prefabs>().id_of(TUGBOAT).unwrap();
    let one = Vec3::new(1.0, 1.0, 1.0);
    let boat = crate::entity::spawn::spawn_prefab(w, prefab, at, Vec3::ZERO, one).unwrap();
    crate::lifecycle::server_init(w, boat);
    let id = w.resource::<ItemDefinitions>().by_name("stones").map(|d| d.itemid).unwrap();
    let deck = Vec3::new(at.x, at.y + 4.0, at.z - 6.0);
    let stones = create(w, id, 100).unwrap();
    let item = drop_moving(w, stones, deck, rsf_physics::v3(0.0, -1.0, 0.0)).unwrap();
    (boat, item)
}

fn local(w: &World, e: Entity) -> rsf_physics::Vec3 {
    crate::children::parenting::local_pose_of(w, e).expect("Parented").0
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_stack_dropped_on_a_tugboat_goes_with_it_until_it_sinks() {
    let lock = one_scene();
    let mut sim = boot();
    let (boat, item) = dropped(&mut sim);
    let mut at = 0;
    let mut run = |sim: &mut Sim, steps: u32| {
        for _ in 0..steps {
            at += 1;
            sim.step(FIXED * at, Vec::new());
        }
    };
    run(&mut sim, 48);
    assert_eq!(parent_of(sim.world(), item), Some(boat), "TriggerParent.OnEntityEnter");
    assert!(!is_kinematic(sim.world(), item), "no SleepCheck before 5.5 s");
    // 5.5 s, 11 ± 1.1 s on: the second check at the latest finds it lying
    run(&mut sim, 16 * 18);
    assert!(is_kinematic(sim.world(), item), "SleepCheck: BecomeInactive");
    let lies = local(sim.world(), item);
    let w = sim.world_mut();
    w.get_mut::<Transform>(boat).unwrap().position.x += 3.0;
    crate::entity::colliders::move_colliders(w, boat);
    run(&mut sim, 4);
    let w = sim.world();
    assert_eq!(local(w, item), lies);
    let stands = crate::parent::to_world(w, boat, lies);
    let is = rsf_physics::Vec3::from(w.get::<Transform>(item).unwrap().position);
    assert!((is - stands).length() < 0.2, "carried: {is:?} against {stands:?}");
    crate::entity::kill::kill(sim.world_mut(), boat);
    run(&mut sim, 2);
    assert!(sim.world().get::<Transform>(item).is_some(), "DroppedItem.OnParentRemoved keeps it");
    assert_eq!(parent_of(sim.world(), item), None);
    drop(sim);
    drop(lock);
}
