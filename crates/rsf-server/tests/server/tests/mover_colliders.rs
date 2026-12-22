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
use crate::events::heli::PatrolHeli;
use crate::events::heli::data::HeliData;
use crate::math::Vec3;
use crate::math::unity::{self, transform};

/// `HelicopterTurret.UpdateTargetVisibility`'s and `PatrolHelicopterAI.PlayerVisible`'s mask, `FireGun`'s.
const VIS_MASK: i32 = 1_218_652_417;
const FIRE_MASK: i32 = 1_220_225_809;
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

/// `n` directions spread evenly over the sphere.
fn directions(n: u32) -> impl Iterator<Item = PVec3> {
    (0..n).map(move |i| {
        let y = 1.0 - (f64::from(i) + 0.5) * 2.0 / f64::from(n);
        let (r, a) = ((1.0 - y * y).sqrt(), f64::from(i) * 2.399_963_229_728_653);
        rsf_physics::v3((r * a.cos()) as f32, y as f32, (r * a.sin()) as f32)
    })
}

/// The heli's own traces ignore nothing (`GamePhysics.Trace` without `ignoreEntity`): how many of their
/// possible directions meet its hull, per trace.
#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn the_helis_own_traces_against_its_hull() {
    const N: u32 = 200_000;
    // HelicopterTurret's arc, and the 2° aim cone past it.
    const ARC: f32 = 82.0;
    let mut sim = super::player_water::boot();
    let w = sim.world_mut();
    let e = spawn(w, HELI, Vec3::new(0.0, 400.0, 0.0));
    let own = w.get::<crate::entity::Networkable>(e).unwrap().id.0;
    let h = w.get::<PatrolHeli>(e).unwrap();
    let game = w.resource::<crate::physics::Physics>().game();
    let hull = |from: PVec3, dir: PVec3, mask: i32| game.trace(from, dir, 0.0, 300.0, mask, None).is_some_and(|hit| hit.owner == own);
    let mid = middle(w, e).0;
    let outside = directions(1000).filter(|&d| hull(mid - d * 30.0, d, FIRE_MASK)).count();
    println!("{outside} of 1000 rays from outside at the hull's middle hit it");
    assert!(outside > 0, "no hull");
    for (gun, side) in w.resource::<HeliData>().params.guns.iter().zip([-1.0, 1.0]) {
        let mut chain = vec![transform::Local { position: h.pos, rotation: h.rot, scale: PVec3::ONE }];
        chain.extend(gun.muzzle.iter().copied());
        let muzzle = transform::world_position(&chain);
        let out = unity::rotate(h.rot, rsf_physics::v3(side, 0.0, 0.0));
        let arc: Vec<PVec3> = directions(N).filter(|&d| unity::angle_v(out, d) <= ARC).collect();
        let shots = arc.iter().filter(|&&d| hull(muzzle + d * 2.0, d, FIRE_MASK)).count();
        let sights = arc.iter().filter(|&&d| hull(muzzle + d * 6.0, d, VIS_MASK)).count();
        println!("gun {side}: of {} directions {shots} shots and {sights} sight lines meet the hull", arc.len());
    }
    let from = h.pos - PVec3::UP * 6.0;
    let blocked: Vec<PVec3> = directions(N).filter(|&d| hull(from + d * 5.0, d, VIS_MASK)).collect();
    let lowest = blocked.iter().map(|d| d.y.asin().to_degrees()).fold(90.0, f32::min);
    println!("PlayerVisible: {} of {N} directions meet the hull, the lowest {lowest:.1}° above the horizon", blocked.len());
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
