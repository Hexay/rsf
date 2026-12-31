//! `AttemptMount` overrides that refuse a player: `Bike`'s clear way to the saddle, the AI Chinook's NPCs and admins only.

use bevy_ecs::prelude::*;

use super::harness::{A_ID, Harness};
use super::physx_heli::flat;
use super::physx_player_boat::{boot, one_scene};
use crate::deployable::ctx;
use crate::entity::Transform;
use crate::entity::player::flags::IS_ADMIN;
use crate::math::Vec3;
use crate::vehicle::mount::RPC_WANTS_MOUNT;

const PEDAL_BIKE: &str = "assets/content/vehicles/bikes/pedalbike.prefab";
const MOTORBIKE: &str = "assets/content/vehicles/bikes/motorbike.prefab";
const CHINOOK: &str = "assets/prefabs/npc/ch47/ch47scientists.entity.prefab";
const WALL: &str = "assets/prefabs/building core/wall/wall.prefab";

fn spawn(w: &mut World, path: &str, at: Vec3) -> Entity {
    let id = w.resource::<crate::truth::Prefabs>().id_of(path).expect(path);
    crate::entity::spawn::create_entity(w, id, at, Vec3::ZERO).unwrap()
}

/// Whether a player standing `side` m to the right of a new `path` gets a seat by the RPC; `wall`: one across x beside the
/// line from the player to the mount anchor.
fn boards(path: &str, side: f32, physx: bool, admin: bool, wall: bool) -> bool {
    let _lock = one_scene();
    let mut sim = boot();
    let w = sim.world_mut();
    w.resource_mut::<crate::config::ServerConfig>().physx_rides = physx;
    let at = flat(w);
    let mut h = Harness::from_sim(sim);
    h.join(1, A_ID);
    h.wake(1, Vec3::new(at.x + side, at.y, at.z));
    let w = h.sim.world_mut();
    let player = w.resource::<crate::entity::groups::SubscriberIndex>().0[&crate::net::ConnId(1)];
    crate::entity::sash::set_player_flag(w, player, IS_ADMIN, admin);
    let vehicle = spawn(w, path, Vec3::new(at.x, at.y + 0.5, at.z));
    let anchor = crate::vehicle::mount::anchor_position(w, vehicle);
    w.get_mut::<Transform>(player).unwrap().position = Vec3::new(at.x + side, at.y, anchor.z);
    if wall {
        // a wall's length runs along its z
        let id = w.resource::<crate::truth::Prefabs>().id_of(WALL).expect(WALL);
        let by = Vec3::new(at.x + 2.6, at.y, anchor.z - 0.3);
        crate::entity::spawn::create_entity(w, id, by, Vec3::new(0.0, 90.0, 0.0)).unwrap();
    }
    let entity = ctx::net_id(w, vehicle);
    let ask = rsf_net::RpcMessage { entity, name_id: RPC_WANTS_MOUNT, args: vec![] };
    h.send(1, rsf_net::Payload::encode(&ask).unwrap());
    crate::vehicle::base_vehicle::player_is_mounted(h.sim.world(), vehicle, player)
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947, out/building/26139947 and out/physics/26139947"]
fn a_wall_beside_the_way_to_the_saddle_refuses_a_bike() {
    for physx in [false, true] {
        for bike in [PEDAL_BIKE, MOTORBIKE] {
            assert!(boards(bike, 1.6, physx, false, false), "{bike}: no seat in the open, physx {physx}");
            assert!(!boards(bike, 1.6, physx, false, true), "{bike}: mounted past the wall, physx {physx}");
        }
    }
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn only_an_admin_boards_the_scientists_chinook() {
    for physx in [false, true] {
        assert!(boards(CHINOOK, 3.0, physx, true, false), "an admin gets no seat, physx {physx}");
        assert!(!boards(CHINOOK, 3.0, physx, false, false), "a player got a seat, physx {physx}");
    }
}
