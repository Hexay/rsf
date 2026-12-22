//! What moves its own transform takes its colliders along, on the server's own clock and the real map:
//! the patrol helicopter and the CH47 in flight; and what the excavator arm's cost a fixed step.

use std::time::{Duration, Instant};

use bevy_ecs::entity::Entity;
use bevy_ecs::world::World;
use rsf_physics::{ColliderRef, Vec3 as PVec3};

use crate::Sim;
use crate::deployable::ctx;
use crate::deployable::excavator::{Arm, arm};
use crate::entity::colliders::EntityColliders;
use crate::math::Vec3;

const HELI: &str = "assets/prefabs/npc/patrol helicopter/patrolhelicopter.prefab";
const CH47: &str = "assets/prefabs/npc/ch47/ch47scientists.entity.prefab";
const ARM: &str = "assets/content/structures/excavator/prefabs/excavator_yaw.prefab";
const FRAME: Duration = Duration::from_millis(16);

fn spawn(w: &mut World, path: &str, at: Vec3) -> Entity {
    let prefab = w.resource::<crate::truth::Prefabs>().id_of(path).unwrap();
    crate::entity::spawn::create_entity(w, prefab, at, Vec3::ZERO).unwrap()
}

/// The middle of the box around `e`'s colliders, and `e`'s position.
fn middle(w: &World, e: Entity) -> (PVec3, PVec3) {
    let phys = w.resource::<crate::physics::Physics>();
    let parts = &w.get::<EntityColliders>(e).expect("colliders").0;
    let all = parts.iter().map(|&h| phys.world.dynamic_bounds(ColliderRef::Dynamic(h)).unwrap()).reduce(|a, b| a.union(b)).unwrap();
    ((all.min + all.max) * 0.5, crate::entity::bounds::world_frame(w, e).0)
}

/// Flies `path` for `secs`; (metres flown from the spawn, furthest its colliders were from it).
fn fly(sim: &mut Sim, now: &mut Duration, path: &str, secs: u64) -> (f32, f32) {
    let e = spawn(sim.world_mut(), path, Vec3::new(0.0, 100.0, 0.0));
    let (mut from, mut flown, mut off) = (None, 0f32, 0f32);
    let end = *now + Duration::from_secs(secs);
    while *now < end {
        *now += FRAME;
        sim.step(*now, Vec::new());
        let (mid, pos) = middle(sim.world(), e);
        let start = *from.get_or_insert(pos);
        flown = flown.max((pos - start).length());
        off = off.max((mid - pos).length());
    }
    (flown, off)
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn the_helicopters_fly_with_their_colliders() {
    let mut sim = super::player_water::boot();
    crate::determinism::start::install_free(sim.world_mut());
    let mut now = Duration::ZERO;
    for path in [HELI, CH47] {
        let (flown, off) = fly(&mut sim, &mut now, path, 30);
        println!("{path}: flew {flown:.1} m, colliders within {off:.1} m");
        assert!(flown > 50.0 && off < 10.0, "{path}: {flown} m, {off} m");
    }
}

#[test]
#[ignore = "a timing (release); needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_swinging_arm_per_step() {
    const STEPS: u32 = 20_000;
    let mut sim = super::player_water::boot();
    let w = sim.world_mut();
    let e = spawn(w, ARM, Vec3::new(0.0, 60.0, 0.0));
    ctx::set(w, e, crate::base::flags::ON, true);
    ctx::set(w, e, crate::base::flags::RESERVED8, true);
    let parts = w.get::<EntityColliders>(e).map_or(0, |c| c.0.len());
    let yaw = w.get::<Arm>(e).unwrap().last_move_yaw;
    let start = Instant::now();
    for _ in 0..STEPS {
        arm::fixed_update(w, e, 0.0625);
    }
    let per = start.elapsed() / STEPS;
    assert_ne!(w.get::<Arm>(e).unwrap().last_move_yaw, yaw);
    println!("{parts} colliders: {per:?} a step");
}
