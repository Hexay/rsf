//! A paddling pool an admin kills by command takes the pool vehicles in it along, and nothing else.

use bevy_ecs::prelude::{Entity, World};
use rsf_net::{ConsoleCommandC2S, Payload};

use super::boat_afloat::ROWBOAT;
use super::harness::{A_ID, Harness};
use super::physx_player_boat::one_scene;
use crate::deployable::ctx;
use crate::math::Vec3;
use crate::net::ConnId;

const POOL: &str = "assets/prefabs/misc/summer_dlc/abovegroundpool/abovegroundpool.deployed.prefab";
const KAYAK: &str = "assets/content/vehicles/boats/kayak/kayak.prefab";
const SUBMARINE: &str = "assets/content/vehicles/submarine/submarineduo.entity.prefab";
/// Gentle ground.
const LAND: [f32; 2] = [13.0, -123.0];

fn put(w: &mut World, path: &str, x: f32) -> Entity {
    let prefab = w.resource::<crate::truth::Prefabs>().id_of(path).unwrap();
    let y = w.resource::<crate::world::WorldInfo>().height.height(x, LAND[1]) + 0.3;
    crate::entity::spawn::create_entity(w, prefab, Vec3::new(x, y, LAND[1]), Vec3::ZERO).unwrap()
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_killed_pool_takes_its_pool_vehicles_along() {
    let _lock = one_scene();
    let mut sim = super::player_water::boot_with(|c| c.physx = false);
    let w = sim.world_mut();
    let pool = put(w, POOL, LAND[0]);
    let inside = [put(w, SUBMARINE, LAND[0]), put(w, KAYAK, LAND[0])];
    let no_pool_vehicle = put(w, ROWBOAT, LAND[0]);
    let outside = put(w, KAYAK, LAND[0] + 15.0);
    let mut h = Harness::from_sim(sim);
    h.join(1, A_ID);
    crate::conn::connection_mut(h.sim.world_mut(), ConnId(1)).unwrap().auth_level = 2;
    let there = |h: &Harness, e: Entity| h.sim.world().get::<crate::entity::Networkable>(e).is_some();
    let id = ctx::net_id(h.sim.world(), pool);
    h.send(1, ConsoleCommandC2S(format!("entid kill {id}")).encode().unwrap());
    assert!(!there(&h, pool), "the pool");
    assert_eq!(inside.map(|e| there(&h, e)), [false; 2], "submarine and kayak in the pool");
    assert!(there(&h, no_pool_vehicle), "a rowboat is no pool vehicle");
    assert!(there(&h, outside), "a kayak beside the pool");
}
