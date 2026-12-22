//! The colliders of what moves itself (and of what it carries) stand where it does.

use std::sync::Arc;

use bevy_ecs::prelude::*;
use rsf_physics::library::{ColliderLibrary, Part, PartShape};
use rsf_physics::{Quat, QueryFilter, Vec3 as PVec3, layers::layer, v3};
use rsf_server::children::SpawnedBy;
use rsf_server::entity::cast_noclip::casting_owners;
use rsf_server::entity::colliders::add_colliders;
use rsf_server::entity::{NetId, Networkable, Transform};
use rsf_server::events::cargo::CargoShip;
use rsf_server::events::ch47::Ch47;
use rsf_server::events::heli::PatrolHeli;
use rsf_server::physics::Physics;
use rsf_server::weapons::world_object::Parented;

const HULL: u32 = 7;
const CRATE: u32 = 8;
const TO: PVec3 = v3(300.0, 40.0, -120.0);

fn block(layer: u8, size: f32) -> Vec<Part> {
    vec![Part { layer, exclude_layers: 0, chain: vec![], shape: PartShape::Box { center: PVec3::ZERO, size: v3(size, 2.0, size) } }]
}

fn world() -> World {
    let mut lib = ColliderLibrary::default();
    lib.insert_prefab(HULL, block(layer::WORLD, 20.0));
    lib.insert_prefab(CRATE, block(layer::DEFAULT, 1.0));
    let mut w = World::new();
    w.insert_resource(Physics { library: Arc::new(lib), ..Physics::empty() });
    w.insert_resource(rsf_server::sim::SimTime::default());
    w.insert_resource(rsf_server::truth::Prefabs::default());
    w
}

fn spawn(w: &mut World, id: u64, prefab: u32) -> Entity {
    let e = w.spawn((Networkable { id: NetId(id), prefab_id: prefab, group: None, creation_frame: 0 }, Transform::default())).id();
    add_colliders(w, e);
    e
}

/// The owner of the first collider under `at`.
fn under(w: &World, at: PVec3) -> Option<u64> {
    w.resource::<Physics>().world.raycast(at + v3(0.0, 20.0, 0.0), v3(0.0, -1.0, 0.0), 40.0, &QueryFilter::mask(-1)).map(|h| h.owner)
}

#[test]
fn the_heli_hull_flies_with_it() {
    let mut w = world();
    let e = spawn(&mut w, 1, HULL);
    let mut h = PatrolHeli::new(PVec3::ZERO, 0.0, 0.0, 1.0);
    h.pos = TO;
    rsf_server::events::heli::flight::write_pose(&mut w, e, &h);
    assert_eq!((under(&w, PVec3::ZERO), under(&w, TO)), (None, Some(1)));
}

#[test]
fn the_ch47_hull_flies_with_it() {
    let mut w = world();
    let e = spawn(&mut w, 1, HULL);
    w.entity_mut(e).insert(Ch47::new(TO, Quat::IDENTITY));
    rsf_server::events::ch47::pins::write_pose(&mut w, e);
    assert_eq!((under(&w, PVec3::ZERO), under(&w, TO)), (None, Some(1)));
}

fn ship_with_crate(w: &mut World) -> (Entity, CargoShip) {
    let ship = spawn(w, 1, HULL);
    let at = v3(5.0, 5.0, 0.0);
    let c = spawn(w, 2, CRATE);
    w.entity_mut(c).insert((Parented { parent: ship, bone: 0, local_pos: at, local_rot: Quat::IDENTITY }, SpawnedBy(ship)));
    let mut s = CargoShip::new(TO, Quat::IDENTITY, 0, 0);
    s.velocity = v3(0.0, 0.0, 8.0);
    (ship, s)
}

#[test]
fn a_crate_rides_the_ship() {
    let mut w = world();
    let (ship, s) = ship_with_crate(&mut w);
    rsf_server::events::cargo::write_pose(&mut w, ship, &s);
    assert_eq!(under(&w, TO), Some(1));
    assert_eq!(under(&w, TO + v3(5.0, 5.0, 0.0)), Some(2));
    assert_eq!(under(&w, PVec3::ZERO), None);
}

/// BaseEntity.ShouldUseCastNoClipChecks: `GetWorldVelocity().magnitude > 0`.
#[test]
fn a_sailing_ship_and_its_load_go_to_the_noclip_casts() {
    let mut w = world();
    let (ship, mut s) = ship_with_crate(&mut w);
    w.entity_mut(ship).insert(s.clone());
    let c = casting_owners(&mut w);
    assert!(c.contains(1) && c.contains(2));
    s.velocity = PVec3::ZERO;
    w.entity_mut(ship).insert(s);
    let c = casting_owners(&mut w);
    assert!(!c.contains(1) && !c.contains(2), "docked");
}

#[test]
fn a_flying_ch47_goes_to_the_noclip_casts() {
    let mut w = world();
    let e = spawn(&mut w, 1, HULL);
    let mut h = Ch47::new(TO, Quat::IDENTITY);
    h.vel = v3(0.0, 0.0, 12.0);
    w.entity_mut(e).insert(h);
    assert!(casting_owners(&mut w).contains(1));
}
