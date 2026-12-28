//! What ends a parachute's flight, and the flight itself on the real map in the default configuration.

use std::time::Duration;

use bevy_ecs::prelude::*;
use rsf_physics::{Vec3, v3};

use super::parachute_deploy::{canopies, chutes, deploy};
use crate::combat::health_port::get_health;
use crate::entity::Transform;
use crate::item_physics::ItemBody;
use crate::sim::Sim;
use crate::vehicle::Mounted;
use crate::vehicle::parachute::{Collision, Parachute, on_collision};

fn hit(impulse: f32) -> Collision {
    Collision { impulse: Some(v3(0.0, impulse, 0.0)), point: Some(Vec3::ZERO), normal: Some(v3(0.0, 1.0, 0.0)) }
}

/// The health a rider loses to `hit`, `after` s into the flight; off the chute, the chute gone, its canopy there.
fn land(after: f32, hit: &Collision) -> f32 {
    let (mut h, me) = deploy(60.0, 40.0);
    h.advance(Duration::from_secs_f32(after));
    let chute = chutes(&mut h)[0];
    let before = get_health(h.sim.world(), me);
    on_collision(h.sim.world_mut(), chute, None, hit);
    h.advance(Duration::from_millis(100));
    let w = h.sim.world();
    assert!(w.get::<Mounted>(me).is_none(), "off the chute");
    let lost = before - get_health(w, me);
    assert!(chutes(&mut h).is_empty());
    assert_eq!(canopies(&mut h).len(), 1);
    lost
}

#[test]
fn a_soft_landing_hurts_nobody() {
    assert_eq!(land(4.0, &hit(50.0)), 0.0);
}

#[test]
fn a_hard_landing_hurts_by_its_impulse() {
    assert!((land(4.0, &hit(225.0)) - 27.5).abs() < 0.01);
}

#[test]
fn an_unknown_impulse_hurts_nobody() {
    assert_eq!(land(4.0, &Collision::default()), 0.0);
}

#[test]
fn a_hit_as_it_opens_hurts_by_its_age_alone() {
    let lost = land(0.5, &Collision::default());
    assert!((45.0..=53.4).contains(&lost), "{lost}");
}

const OUT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../out");

/// An open chute `up` m above the ground at the map's middle land point, `physx` or not.
fn over_land(physx: bool, up: f32) -> (Sim, Entity, f32) {
    let mut sim = super::player_water::boot_with(|c| {
        c.map = std::path::Path::new(OUT).join("m2-26139947-2000/proceduralmap.2000.2026.289.map");
        c.physx = physx;
    });
    sim.step(Duration::from_millis(62), Vec::new());
    let w = sim.world_mut();
    let ground = w.resource::<crate::world::WorldInfo>().height.height(-243.0, 444.0);
    let prefab = w.resource::<crate::truth::Prefabs>().id_of("assets/prefabs/misc/parachute/parachute.prefab").unwrap();
    let at = crate::math::Vec3::new(-243.0, ground + up, 444.0);
    let e = crate::entity::spawn::create_entity(w, prefab, at, crate::math::Vec3::ZERO).unwrap();
    (sim, e, ground)
}

/// `n` fixed steps from the `from`th.
fn fly(sim: &mut Sim, from: u32, n: u32) {
    for i in from..from + n {
        for late in [0, 1] {
            sim.step(Duration::from_micros(62_500) * i + Duration::from_millis(late), Vec::new());
        }
    }
}

fn steers_and_lands(physx: bool) {
    let (mut sim, e, ground) = over_land(physx, 25.0);
    sim.world_mut().get_mut::<Parachute>(e).unwrap().lerped_input = [1.0, 0.0];
    fly(&mut sim, 2, 32);
    let t = *sim.world().get::<Transform>(e).unwrap();
    assert!((20.0..180.0).contains(&t.rotation.y), "turned right: {t:?}");
    assert!(t.position.x > -243.0 && t.position.y < ground + 25.0, "{t:?}");
    fly(&mut sim, 34, 400);
    let w = sim.world();
    let p = w.get::<Parachute>(e).unwrap();
    let hit = p.collision.expect("landed");
    assert_eq!((hit.impulse.is_some(), hit.normal.is_some()), (physx, physx), "only the contact solver knows them");
    let at = w.get::<Transform>(e).unwrap().position;
    let below = w.resource::<crate::world::WorldInfo>().height.height(at.x, at.z);
    assert!(at.y > below - 0.5, "not through the ground: {at:?} over {below}");
}

#[test]
#[ignore = "needs out/m2-26139947-2000, out/truth/26139947 and out/physics/26139947"]
fn a_chute_steers_and_lands_without_physx() {
    steers_and_lands(false);
}

#[cfg(feature = "physx")]
#[test]
#[ignore = "needs out/m2-26139947-2000, out/truth/26139947 and out/physics/26139947"]
fn a_chute_steers_and_lands_in_the_scene() {
    steers_and_lands(true);
}

/// `transform.forward` pushes the chute: the quaternion of the last physics step, not its euler angles' round trip.
#[cfg(feature = "physx")]
#[test]
#[ignore = "needs out/m2-26139947-2000, out/truth/26139947 and out/physics/26139947"]
fn a_chute_in_the_scene_keeps_the_steps_quaternion() {
    let (mut sim, e, _) = over_land(true, 25.0);
    sim.world_mut().get_mut::<Parachute>(e).unwrap().lerped_input = [1.0, 0.0];
    fly(&mut sim, 2, 5);
    assert!(sim.world().get::<Transform>(e).unwrap().rotation.y > 0.0, "it turns");
    assert!(crate::entity::bounds::held_rotation(sim.world(), e).is_some());
}

/// The canopy falls as other dropped bodies.
#[test]
#[ignore = "needs out/m2-26139947-2000, out/truth/26139947 and out/physics/26139947"]
fn the_dropped_canopy_falls_to_the_ground() {
    let (mut sim, e, ground) = over_land(false, 20.0);
    crate::vehicle::parachute_end::player_dismounted(sim.world_mut(), e, Entity::PLACEHOLDER);
    let w = sim.world_mut();
    let id = w.resource::<crate::truth::Prefabs>().id_of("assets/prefabs/misc/parachute/parachuteunpacked.prefab").unwrap();
    let all: Vec<Entity> = w.query::<(Entity, &crate::entity::Networkable)>().iter(w).filter(|x| x.1.prefab_id == id).map(|x| x.0).collect();
    assert_eq!(all.len(), 1);
    assert!(w.get::<ItemBody>(all[0]).is_some());
    fly(&mut sim, 2, 320);
    let y = sim.world().get::<Transform>(all[0]).unwrap().position.y;
    assert!(y < ground + 5.0 && y > ground - 5.0, "{y} over {ground}");
}
