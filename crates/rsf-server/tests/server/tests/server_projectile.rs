//! The siege guns' projectile groundwork on the building fixture's stone wall (`explosives::base`,
//! the rocket prefab flying with a test `ServerProjectile`): `BaseMountable.FireProjectile`'s
//! launch, `CheckSpawnedInsideCollider`, and a mortar shell's lateral curve.

use bevy_ecs::prelude::{Entity, World};
use rsf_physics::{QueryFilter, Vec3, v3};

use super::building::h;
use super::building_harness::Builder;
use super::explosives::{base, entity};
use super::weapons_fixture::ROCKET;
use crate::base::flags;
use crate::combat::data::CombatData;
use crate::combat::hurt::Combat;
use crate::entity::Transform;
use crate::entity::invoke::{Invoke, due_at};
use crate::math::unity as u;
use crate::sim::SimTime;
use crate::truth::Prefabs;
use crate::vehicle::fire_projectile::fire_projectile;
use crate::weapons::data::{BodyDef, ServerProjectileDef};
use crate::weapons::explosive::{Explosive, explode_virtual, has_flag, set_flag_local};
use crate::weapons::flight::{self, Body, FIXED_DT};
use crate::weapons::server_projectile::{facing, start_lateral_curve};

const ROCKET_LIKE: ServerProjectileDef = ServerProjectileDef {
    speed: 18.0,
    gravity_modifier: 0.25,
    drag: 0.0,
    radius: 0.0,
    scan_range: 0.0,
    initial_velocity: Vec3::ZERO,
    run_spawn_hit_checks: false,
    mortar: false,
    torpedo: None,
};

fn fly_as(b: &mut Builder, sp: ServerProjectileDef) {
    let body = BodyDef { server_projectile: Some(sp), ..Default::default() };
    b.h.sim.world_mut().resource_mut::<CombatData>().explosives.insert(ROCKET, body);
}

/// Clear of the player at the origin and of the wall.
fn open_air() -> Vec3 {
    v3(-3.0, h(-3.0) + 1.5, 3.0)
}

/// Where a ray along +x at height `y` meets the wall's west face.
fn wall_face(b: &Builder, y: f32) -> f32 {
    let w = b.h.sim.world();
    let filter = QueryFilter::mask(-1);
    let hit = w.resource::<crate::physics::Physics>().world.raycast(v3(1.0, y, 0.0), v3(1.0, 0.0, 0.0), 4.0, &filter);
    1.0 + hit.expect("the wall").distance
}

fn position(w: &World, e: Entity) -> Vec3 {
    w.get::<Transform>(e).unwrap().position.into()
}

/// One fixed step of `e` now.
fn step(w: &mut World, e: Entity) -> Vec3 {
    let now = w.resource::<SimTime>().seconds();
    w.get_mut::<Body>(e).unwrap().next_step = now;
    flight::tick(w);
    w.get::<Body>(e).unwrap().velocity
}

#[test]
fn fire_projectile_spawns_a_quarter_metre_ahead_raised_to_min_speed() {
    let (mut b, _, _) = base();
    fly_as(&mut b, ROCKET_LIKE);
    let p = b.player();
    let dir = u::normalized_v(v3(-1.0, 0.2, 0.3));
    let w = b.h.sim.world_mut();
    let e = fire_projectile(w, p, ROCKET, open_air(), dir, Some(p), 0.25, 100.0).expect("spawned");
    let v18 = dir * 18.0;
    let want = v18 + dir * (0.0 - (u::dot_v(v18, dir) - 100.0));
    let body = *w.get::<Body>(e).unwrap();
    assert_eq!(body.velocity, want);
    assert!((u::magnitude(want) - 100.0).abs() < 1e-3);
    assert_eq!(body.forward, facing(want).1);
    assert_eq!(position(w, e), open_air() + dir * 0.25);
    assert_eq!(w.get::<Explosive>(e).unwrap().creator, Some(p));
    assert!(!start_lateral_curve(w, e, v3(1.0, 0.0, 0.0), 1.0), "not a mortar shell");
}

#[test]
fn a_wall_inside_the_launch_offset_pulls_the_spawn_back_short_of_it() {
    let (mut b, _, _) = base();
    fly_as(&mut b, ROCKET_LIKE);
    let y = h(2.5) + 2.5;
    let face = wall_face(&b, y);
    let p = b.player();
    let w = b.h.sim.world_mut();
    let from = v3(face - 0.2, y, 0.0);
    let e = fire_projectile(w, p, ROCKET, from, v3(1.0, 0.0, 0.0), Some(p), 0.25, 0.0).expect("spawned");
    assert!((position(w, e).x - (face - 0.1)).abs() < 1e-4, "{:?} vs face {face}", position(w, e));
}

/// 5 mm off the wall's face, flying away from it: touching it, so the spawn check traces back
/// into it and the projectile impacts where it stands.
/// The fixture, the projectile, whether it still exists, and the wall's health.
fn fire_off_the_face(spawn_checks: bool, smoke: bool) -> (Builder, Entity, bool, f32) {
    let (mut b, _, wall) = base();
    if smoke {
        b.h.sim.world_mut().resource_mut::<Prefabs>().get_mut(ROCKET).unwrap().chain.insert(0, "SmokeGrenade".to_owned());
    }
    fly_as(&mut b, ServerProjectileDef { run_spawn_hit_checks: spawn_checks, ..ROCKET_LIKE });
    let y = h(2.5) + 2.5;
    let from = v3(wall_face(&b, y) - 0.005, y, 0.0);
    let p = b.player();
    let w = b.h.sim.world_mut();
    let e = fire_projectile(w, p, ROCKET, from, v3(-1.0, 0.0, 0.0), Some(p), 0.0, 0.0).expect("created");
    let alive = w.get_entity(e).is_ok();
    let health = b.h.sim.world().get::<Combat>(entity(&b, wall).unwrap()).unwrap().health;
    (b, e, alive, health)
}

#[test]
fn run_spawn_hit_checks_blows_up_a_projectile_spawned_against_a_wall() {
    let (_, _, alive, health) = fire_off_the_face(true, false);
    assert!(!alive, "it exploded at spawn");
    assert!(health < 500.0, "the blast reached the wall: {health}");
    let (_, _, alive, health) = fire_off_the_face(false, false);
    assert!(alive, "no spawn check, no impact");
    assert_eq!(health, 500.0);
}

/// accept-silent-v1, SV_Launch of a smoke round: `ProjectileImpact` calls its own `Explode`, which burns for 45 s;
/// its fuse running out later changes nothing.
#[test]
fn a_smoke_round_burns_where_it_hits() {
    let (mut b, e, alive, health) = fire_off_the_face(true, true);
    assert_eq!((alive, health), (true, 500.0));
    assert!(has_flag(b.h.sim.world(), e, flags::ON));
    let out = |b: &Builder| due_at(b.h.sim.world(), e, Invoke::Event(crate::events::Timer::SmokeFinishUp));
    let before = out(&b);
    assert!(before.is_some());
    b.h.advance(std::time::Duration::from_secs(2));
    explode_virtual(b.h.sim.world_mut(), e);
    assert_eq!(out(&b), before);
    let w = b.h.sim.world_mut();
    set_flag_local(w, e, flags::ON, false);
    explode_virtual(w, e);
    assert!(has_flag(w, e, flags::ON) && w.get::<crate::entity::NetworkDirty>(e).is_none(), "sent at once, nothing queued");
}

#[test]
fn a_mortar_shell_takes_its_lateral_curve_while_its_time_lasts() {
    let (mut b, _, _) = base();
    fly_as(&mut b, ServerProjectileDef { speed: 15.0, gravity_modifier: 0.5, mortar: true, ..ROCKET_LIKE });
    let p = b.player();
    let w = b.h.sim.world_mut();
    let dir = u::normalized_v(v3(-1.0, 1.0, 0.0));
    let e = fire_projectile(w, p, ROCKET, open_air(), dir, Some(p), 0.25, 0.0).expect("spawned");
    let a = v3(0.0, 0.0, 3.0);
    assert!(start_lateral_curve(w, e, a, FIXED_DT * 1.5));
    let gravity = v3(0.0, -9.81, 0.0) * 0.5 * FIXED_DT;
    let v0 = w.get::<Body>(e).unwrap().velocity;
    let v1 = step(w, e);
    assert_eq!(v1, v0 + (gravity + a * FIXED_DT));
    let v2 = step(w, e);
    assert_eq!(v2, v1 + (gravity + a * FIXED_DT), "half a step left: still curving");
    assert_eq!(step(w, e), v2 + gravity, "the curve's time is up");
}
