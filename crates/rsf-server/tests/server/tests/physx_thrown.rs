//! `+rsf.physx.thrown 1` alone: a thrown grenade is a PhysX body, everything else stays off PhysX.

use std::time::Duration;

use bevy_ecs::prelude::*;
use rsf_physics::v3 as pv3;

use crate::entity::Transform;
use crate::item_physics::physx::{PhysxBody, Scene, thrown, thrown_only};
use crate::math::Vec3;
use crate::weapons::explosive::{self, Explosive};
use crate::weapons::flight::Body;

const F1: &str = "assets/prefabs/weapons/f1 grenade/grenade.f1.deployed.prefab";
const TICK: Duration = Duration::from_micros(62_500);

fn boot(colliders: bool) -> crate::Sim {
    boot_as(false, colliders)
}

/// `full`: `+rsf.physx 1`, all bodies; else thrown ones alone.
fn boot_as(full: bool, colliders: bool) -> crate::Sim {
    super::player_water::boot_with(|c| {
        (c.physx, c.physx_thrown) = (full, !full);
        c.combat = Some(std::path::Path::new(super::player_water::OUT).join("..").join(crate::config::DEFAULT_COMBAT));
        if !colliders {
            c.colliders = None;
        }
    })
}

/// An F1 in the air over dry land with `v` and a spin, as `DoThrowImpl` leaves it.
fn grenade(w: &mut World, v: rsf_physics::Vec3) -> Entity {
    let y = w.resource::<crate::world::WorldInfo>().height.height(0.0, 0.0);
    let id = w.resource::<crate::truth::Prefabs>().id_of(F1).expect(F1);
    let e = crate::entity::spawn::create_prefab(w, id, Vec3::new(0.0, y + 1.5, 0.0), Vec3::ZERO, Vec3::new(1.0, 1.0, 1.0)).unwrap();
    w.entity_mut(e).insert(Explosive::new(None));
    let body = Body::new(w, e, v);
    w.entity_mut(e).insert(body);
    thrown::launch(w, e, v, pv3(10.0, -20.0, 30.0));
    explosive::server_init(w, e);
    e
}

fn steps(sim: &mut crate::Sim, from: u32, n: u32) {
    for k in from + 1..=from + n {
        sim.step(TICK * k, Vec::new());
    }
}

fn physx(w: &mut World) -> usize {
    w.query::<&PhysxBody>().iter(w).count()
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_grenade_bounces_on_physx_and_a_dropped_crate_does_not_use_it() {
    let mut sim = boot(true);
    thrown_only::boot(sim.world_mut());
    assert!(sim.world().get_non_send::<Scene>().is_some(), "the scene is there before any throw");
    assert_eq!(physx(sim.world_mut()), 0, "no saved body, car or boat joined");
    let w = sim.world_mut();
    let y = w.resource::<crate::world::WorldInfo>().height.height(20.0, 0.0);
    let prefab = w.resource::<crate::truth::Prefabs>().id_of("assets/prefabs/misc/item drop/item_drop.prefab").unwrap();
    let bag = crate::entity::spawn::create_entity(w, prefab, Vec3::new(20.0, y + 2.0, 0.0), Vec3::ZERO).unwrap();
    crate::item_physics::launch(w, bag, rsf_physics::Vec3::ZERO);
    assert!(w.get::<PhysxBody>(bag).is_none(), "a dropped bag keeps the sphere");
    let e = grenade(w, pv3(6.0, 1.0, 0.0));
    steps(&mut sim, 0, 4);
    assert!(matches!(sim.world().get::<PhysxBody>(e), Some(PhysxBody::Live { .. })), "PhysX has the grenade");
    let spin = sim.world().get::<Body>(e).unwrap().angular;
    assert!(spin.length() > 1.0, "it turns: {spin:?}");
    assert_ne!(sim.world().get::<Transform>(e).unwrap().rotation, Vec3::ZERO);
    steps(&mut sim, 4, 28);
    assert_eq!(physx(sim.world_mut()), 1, "only the grenade");
    steps(&mut sim, 32, 24);
    assert!(sim.world().get_entity(e).is_err(), "its fuse ran out");
    assert_eq!(physx(sim.world_mut()), 0);
}

/// A flare asleep on a large box over dry land, `change` done to the box and 2 s more: how far the flare fell.
fn fall_after(full: bool, change: impl FnOnce(&mut World, Entity)) -> f32 {
    let mut sim = boot_as(full, true);
    thrown_only::boot(sim.world_mut());
    let w = sim.world_mut();
    let y = w.resource::<crate::world::WorldInfo>().height.height(0.0, 0.0);
    let id = |w: &World, path: &str| w.resource::<crate::truth::Prefabs>().id_of(path).expect(path);
    let bx = id(w, "assets/prefabs/deployable/large wood storage/box.wooden.large.prefab");
    let bx = crate::entity::spawn::create_entity(w, bx, Vec3::new(0.0, y, 0.0), Vec3::ZERO).unwrap();
    let flare = id(w, "assets/prefabs/tools/flareold/flare.deployed.prefab");
    let e = crate::entity::spawn::create_prefab(w, flare, Vec3::new(0.0, y + 1.2, 0.0), Vec3::ZERO, Vec3::new(1.0, 1.0, 1.0)).unwrap();
    w.entity_mut(e).insert(Explosive::new(None));
    let body = Body::new(w, e, rsf_physics::Vec3::ZERO);
    w.entity_mut(e).insert(body);
    thrown::launch(w, e, rsf_physics::Vec3::ZERO, rsf_physics::Vec3::ZERO);
    explosive::server_init(w, e);
    steps(&mut sim, 0, 160);
    assert!(matches!(sim.world().get::<PhysxBody>(e), Some(PhysxBody::Live { asleep: true, .. })), "asleep after 10 s");
    let rest = sim.world().get::<Transform>(e).unwrap().position.y;
    assert!(rest > y + 0.4, "on the box: {rest} over {y}");
    change(sim.world_mut(), bx);
    steps(&mut sim, 160, 32);
    rest - sim.world().get::<Transform>(e).unwrap().position.y
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_resting_flare_falls_when_its_box_goes() {
    box_goes(false);
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn with_all_bodies_on_physx_a_resting_flare_falls_when_its_box_goes() {
    box_goes(true);
}

fn box_goes(full: bool) {
    let gone = fall_after(full, |w, bx| {
        crate::entity::kill::kill(w, bx);
    });
    let moved = fall_after(full, |w, bx| w.get_mut::<Transform>(bx).unwrap().position.x += 6.0);
    assert!(gone > 0.3 && moved > 0.3, "fell {gone} m when the box was destroyed, {moved} m when it moved away");
    assert_eq!(fall_after(full, |_, _| {}), 0.0, "nothing happened to the box");
}

#[test]
#[ignore = "needs out/m2-26139947 and out/truth/26139947"]
fn without_colliders_the_sphere_takes_the_grenade() {
    let mut sim = boot(false);
    let e = grenade(sim.world_mut(), pv3(6.0, 1.0, 0.0));
    let from = sim.world().get::<Transform>(e).unwrap().position;
    steps(&mut sim, 0, 8);
    assert!(sim.world().get::<PhysxBody>(e).is_none());
    assert!(!sim.world().resource::<crate::ServerConfig>().physx_thrown, "switched off");
    let at = sim.world().get::<Transform>(e).unwrap().position;
    assert!(at.x > from.x + 1.0, "it flies on: {at:?}");
}
