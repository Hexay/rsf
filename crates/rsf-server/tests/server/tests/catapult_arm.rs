//! A player standing in a catapult where its raised arm leaves room, as data/repro/siege-bodies.txt's does.

use std::time::Duration;

use bevy_ecs::prelude::*;
use rsf_net::{Payload, RpcMessage};

use super::car_lock_rpcs::rpc_id;
use super::damage_fixture::player;
use super::harness::Harness;
use crate::base::flags::{self, RESERVED4};
use crate::entity::Networkable;
use crate::math::Vec3;

const CATAPULT: &str = "assets/content/vehicles/siegeweapons/catapult/catapult.entity.prefab";
const FRAME: Duration = Duration::from_millis(40);

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_player_under_the_raised_arm_reloads() {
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
    // a catapult without PhysX hangs where it was made; the player would fall from it
    let step = |h: &mut Harness| {
        crate::entity::antihack::teleport(h.sim.world_mut(), me, Vec3::new(14.0, 21.185, -123.008));
        let _ = h.advance(FRAME);
    };
    let reloading = |h: &Harness, e: Entity| flags::has(h.sim.world(), e, RESERVED4);
    let entity = h.sim.world().get::<Networkable>(catapult).unwrap().id.0;
    step(&mut h);
    let _ = h.send(1, RpcMessage { entity, name_id: rpc_id("Catapult.SERVER_ReloadStart"), args: Vec::new() }.encode().unwrap());
    step(&mut h);
    assert!(reloading(&h, catapult), "nothing is between the player's eyes");
    // `catapult.reload 0`
    crate::vehicle::catapult::reload::admin_reload(h.sim.world_mut(), catapult, 0);
    step(&mut h);
    let seen = crate::entity::guards::is_visible(h.sim.world(), catapult, me, 3.0);
    assert!(!seen, "the arm came down on the player's head");
}
