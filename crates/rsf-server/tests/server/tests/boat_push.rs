//! A player walks up to a boat left on land by a server booted as the binary boots, and pushes it: ticks and the RPC only.

use std::time::Duration;

use bevy_ecs::prelude::Entity;
use rsf_net::{Payload, RpcMessage, TickStream};
use rsf_proto::generated::global::{InputMessage, ModelState, PlayerTick};

use super::boat_afloat::ROWBOAT;
use super::damage_fixture::player;
use super::harness::{A_ID, Harness};
use super::physx_player_boat::one_scene;
use crate::base::flags::RESERVED7;
use crate::deployable::ctx;
use crate::entity::Transform;
use crate::entity::player::model_flags::ON_GROUND;
use crate::math::Vec3;

const TICK: Duration = Duration::from_micros(62_500);
const RHIB: &str = "assets/content/vehicles/boats/rhib/rhib.prefab";
const KAYAK: &str = "assets/content/vehicles/boats/kayak/kayak.prefab";
const SUBMARINE: &str = "assets/content/vehicles/submarine/submarinesolo.entity.prefab";
/// Gentle ground.
const LAND: [f32; 2] = [13.0, -123.0];

fn standing(stream: &mut TickStream, at: Vec3, yaw: f32) -> Vec<u8> {
    let t = PlayerTick {
        input_state: Some(Box::new(InputMessage { aim_angles: Vec3::new(0.0, yaw, 0.0).proto(), ..Default::default() })),
        position: at.proto(),
        model_state: Some(Box::new(ModelState { flags: ON_GROUND, ..Default::default() })),
        eye_pos: Vec3::new(at.x, at.y + 1.5, at.z).proto(),
        delta_ms: 62,
        ..Default::default()
    };
    stream.encode(&t).unwrap()
}

fn calories(h: &Harness, p: Entity) -> f32 {
    h.sim.world().get::<crate::metabolism::Metabolism>(p).unwrap().calories.value
}

/// `path` left 20 s, then pushed from 3 m to its side.
fn is_pushed(path: &str, physx: bool) {
    let _lock = one_scene();
    let mut sim = super::player_water::boot_with(|c| {
        c.physx = physx;
        c.determ.start_follows = true;
    });
    let w = sim.world_mut();
    crate::determinism::start::install_free(w);
    let prefab = w.resource::<crate::truth::Prefabs>().id_of(path).unwrap();
    let ground = |w: &bevy_ecs::prelude::World, x: f32, z: f32| w.resource::<crate::world::WorldInfo>().height.height(x, z);
    let y = ground(w, LAND[0], LAND[1]) + 0.5;
    let boat = crate::entity::spawn::create_entity(w, prefab, Vec3::new(LAND[0], y, LAND[1]), Vec3::ZERO).unwrap();
    let mut h = Harness::from_sim(sim);
    for _ in 0..320 {
        h.advance(TICK);
    }
    h.join(1, A_ID);
    let p = player(&h, 1);
    let at = |h: &Harness| h.sim.world().get::<Transform>(boat).unwrap().position;
    let from = at(&h);
    let beside = Vec3::new(from.x - 3.0, ground(h.sim.world(), from.x - 3.0, from.z), from.z);
    h.sim.world_mut().get_mut::<Transform>(p).unwrap().position = beside;
    let mut stream = h.wake(1, beside).0;
    for _ in 0..16 {
        let t = standing(&mut stream, beside, 90.0);
        h.send(1, t);
        h.advance(TICK);
    }
    let still = ctx::has(h.sim.world(), boat, RESERVED7);
    let (from, before) = (at(&h), calories(&h, p));
    let name_id = h.sim.world().resource::<crate::truth::StringPool>().get("RPC_WantsPush");
    let entity = ctx::net_id(h.sim.world(), boat);
    h.send(1, RpcMessage { entity, name_id, args: vec![] }.encode().unwrap());
    let spent = before - calories(&h, p);
    for _ in 0..8 {
        h.advance(TICK);
    }
    let moved = at(&h).x - from.x;
    println!("measured {path}, physx {physx}: stationary {still}, calories {spent}, moved {moved} m");
    assert!(still, "{path}, physx {physx}: at rest without Reserved7");
    assert_eq!(spent, 3.0, "{path}, physx {physx}: the push was refused");
    assert!(!physx || moved > 0.1, "{path}: moved {moved}");
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_beached_rowboat_is_pushed() {
    is_pushed(ROWBOAT, true);
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_beached_rhib_is_pushed() {
    is_pushed(RHIB, true);
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_beached_kayak_is_pushed() {
    is_pushed(KAYAK, true);
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_beached_submarine_is_pushed() {
    is_pushed(SUBMARINE, true);
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_beached_boat_is_pushed_without_physx() {
    is_pushed(ROWBOAT, false);
    is_pushed(KAYAK, false);
    is_pushed(SUBMARINE, false);
}
