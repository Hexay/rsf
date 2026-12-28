//! A delivery drone on the dumped map with vanilla's own prefabs, on PhysX's body and on the free one.

use std::time::Duration;

use bevy_ecs::prelude::*;

use crate::children::parented_children;
use crate::deployable::ctx;
use crate::deployable::market::terminal;
use crate::entity::saved::Restored;
use crate::entity::spawn::create_entity;
use crate::math::Vec3;

const OUT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../out");
const STEP: Duration = Duration::from_micros(62_500);

fn errand(physx: bool, dt: Duration) {
    let mut sim = super::player_water::boot_with(|c| {
        c.map = std::path::Path::new(OUT).join("m2-26139947-2000/proceduralmap.2000.2026.289.map");
        c.physx = physx;
    });
    sim.step(Duration::from_millis(62), Vec::new());
    let w = sim.world_mut();
    let mut put = |path: &str, x: f32, z: f32| {
        let y = w.resource::<crate::world::WorldInfo>().height.height(x, z);
        let prefab = w.resource::<crate::truth::Prefabs>().id_of(path).unwrap();
        create_entity(w, prefab, Vec3::new(x, y, z), Vec3::ZERO).unwrap()
    };
    let market = put("assets/prefabs/misc/marketplace/marketplace.prefab", -243.0, 444.0);
    let machine = put("assets/prefabs/deployable/vendingmachine/vendingmachine.deployed.prefab", -183.0, 444.0);
    let t = parented_children(w, market).into_iter().find(|&t| ctx::is(w, t, terminal::CLASS)).expect("the prefab's terminals");
    terminal::register_order(w, t, market, machine);
    let orders = |w: &World| w.get::<Restored>(t).unwrap().0.market_terminal.as_ref().unwrap().orders.clone();
    let id = orders(w)[0].drone_id.0;
    let mut states = Vec::new();
    let mut frame = 0u32;
    while let Some(d) = crate::farming::entity_of(sim.world(), id) {
        let at = sim.world().get::<crate::entity::Transform>(d).unwrap().position;
        let state = sim.world().get::<Restored>(d).unwrap().0.delivery_drone.as_ref().unwrap().state;
        if states.last() != Some(&state) {
            states.push(state);
            println!("state {state} at {:.1} s, {at:?}", (dt * frame).as_secs_f32());
        }
        frame += 1;
        assert!(dt * frame < Duration::from_secs(60), "still in state {state} at {at:?}");
        sim.step(Duration::from_micros(62_500) + dt * frame, Vec::new());
    }
    assert_eq!(states, [1, 2, 3, 4, 5, 6, 7]);
    assert!(orders(sim.world()).is_empty(), "the order ended");
}

#[test]
#[ignore = "needs out/m2-26139947-2000, out/truth/26139947 and out/physics/26139947"]
fn a_drone_does_its_errand_on_the_free_body() {
    errand(false, STEP);
}

#[test]
#[ignore = "needs out/m2-26139947-2000, out/truth/26139947 and out/physics/26139947"]
fn a_drone_does_its_errand_with_many_frames_to_a_step() {
    errand(false, STEP / 5);
}

#[cfg(feature = "physx")]
#[test]
#[ignore = "needs out/m2-26139947-2000, out/truth/26139947 and out/physics/26139947"]
fn a_drone_does_its_errand_in_the_scene() {
    errand(true, STEP);
}
