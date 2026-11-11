//! The heli's damage and death: `PatrolHelicopter.Hurt` (a hit to at least its health makes it
//! critical: health 10000, the death state), the crash flight to the nearest crash-site monument,
//! the spinout, the impact check, and `OnDied`'s wreck (explosion marker, fireballs, crates
//! locked by a burning fireball). The wreck's rigidbodies are PhysX in vanilla: ours places them
//! with vanilla's rolls and lets them fall straight down (`item_physics`).

use bevy_ecs::prelude::*;
use rsf_physics::layers::{bit, layer};
use rsf_physics::{Vec3 as PVec3, v3};

use super::flight::{UP, at_destination, set_target_destination};
use super::{PatrolHeli, State, places, realtime};
use crate::combat::hit::HitInfo;
use crate::math::unity;

const ON_DIED: &str = "PatrolHelicopter.OnDied";
/// StartSpinout's `GetGroundInfo` mask.
const SPINOUT_MASK: i32 = 1237003025;

/// port: PatrolHelicopter.Hurt — critical at a hit ≥ health (health set to 10000 first), then
/// BaseCombatEntity.Hurt. No attacker: no danger zones, no weakspot bones.
#[crate::probe::hit]
pub fn hurt(world: &mut World, e: Entity, info: &mut HitInfo) {
    if info.damage_types.total() >= crate::combat::state::health(world, e) {
        crate::combat::hurt::set_health(world, e, 10000.0);
        super::with_heli(world, e, critical_damage);
    }
    if crate::combat::structure::hurt(world, e, info) == crate::combat::hurt::Outcome::Died {
        on_died(world, e, info);
    }
}

/// `Hurt(amount, Generic, null, useProtection)` (the scenario's).
pub fn hurt_generic(world: &mut World, e: Entity, amount: f32, use_protection: bool) -> bool {
    if world.get::<PatrolHeli>(e).is_none() {
        return false;
    }
    let at = crate::entity::bounds::position(world, e).unwrap_or_default();
    let mut info = HitInfo::new_damage(None, e, crate::combat::damage::GENERIC, amount, at, at);
    info.use_protection = use_protection;
    hurt(world, e, &mut info);
    true
}

/// port: PatrolHelicopterAI.CriticalDamage
#[crate::probe::hit]
pub fn critical_damage(world: &mut World, h: &mut PatrolHeli) {
    h.is_dead = true;
    super::states::exit_current_state(world, h);
    death_enter(world, h);
}

/// port: PatrolHelicopterAI.State_Death_Enter — to 50 m over the nearest crash site within
/// 1200 m, else (or already over one) the spinout here.
#[crate::probe::hit]
fn death_enter(world: &mut World, h: &mut PatrolHeli) {
    h.state = State::Death;
    let site = places::close_monument(world, h.pos, 1200.0);
    let Some(m) = site.filter(|_| !places::inside_monument(world, h.pos)) else {
        h.reached_spinout_location = true;
        return start_spinout(world, h);
    };
    h.force_terrain_pushback = true;
    let p = places::over_monument(world, m, 50.0);
    set_target_destination(world, h, p, 25.0, 30.0);
}

/// port: PatrolHelicopterAI.StartSpinout — 8× rotation, a ground point 20–60 m off, 10 s.
#[crate::probe::hit]
fn start_spinout(world: &mut World, h: &mut PatrolHeli) {
    h.force_terrain_pushback = false;
    h.max_rotation_speed *= 8.0;
    let off = places::random_offset(world, h.pos, 20.0, 60.0, 0.0, 0.0);
    let start = off - UP * 2.0;
    // this GetGroundInfo overload skips collider-less hits: never the sea
    let mask = SPINOUT_MASK & !bit(layer::WATER);
    let pos = places::ground_hit(world, start, 500.0, mask).unwrap_or(v3(start.x, start.y + 0.25, start.z));
    set_target_destination(world, h, pos, 5.0, 30.0);
    h.target_throttle_speed = 0.5;
    h.death_timeout = realtime(world) + 10.0;
}

/// port: PatrolHelicopterAI.State_Death_Think — fly to the site, then spin (aim circling the
/// door side) until an impact, the sea, or the timeout.
#[crate::probe::hit]
pub fn death_think(world: &mut World, h: &mut PatrolHeli) -> bool {
    if !h.reached_spinout_location {
        if at_destination(h) {
            h.reached_spinout_location = true;
            start_spinout(world, h);
        }
        return false;
    }
    let num = realtime(world) * 0.25;
    let arg = (f64::from(std::f32::consts::PI * 2.0) * f64::from(num)) as f32;
    let x = (f64::from(f64::from(arg).sin() as f32) * 10.0) as f32;
    let z = (f64::from(f64::from(arg).cos() as f32) * 10.0) as f32;
    if !h.movement_locking_aiming {
        h.has_aim_target = true;
        h.aim_target = h.pos + v3(x, 0.0, z);
        h.aim_door_side = true;
    }
    if h.pos.y - rsf_physics::water::OCEAN_LEVEL <= 0.0 {
        h.did_impact = true;
    }
    h.did_impact || realtime(world) > h.death_timeout
}

/// port: PatrolHelicopterAI.FixedUpdate → PhysicsDeathCheck — a 5 m overlap with
/// terrain/world/construction/water once at the spinout.
#[crate::probe::hit]
pub fn physics_death_check(world: &World, h: &mut PatrolHeli) {
    if h.state != State::Death || !h.reached_spinout_location {
        return;
    }
    let mask = bit(layer::TERRAIN) | bit(layer::WORLD) | bit(layer::CONSTRUCTION) | bit(layer::WATER);
    h.did_impact = world.get_resource::<crate::physics::Physics>().is_some_and(|p| p.world.check_sphere(h.pos, 5.0, &rsf_physics::QueryFilter::mask(mask)));
}

/// port: PatrolHelicopterAI.KillOfNaturalCauses — `Hurt(health × 2, Generic, null, false)`.
#[crate::probe::hit]
pub fn kill_of_natural_causes(world: &mut World, e: Entity) {
    let amount = crate::combat::state::health(world, e) * 2.0;
    hurt_generic(world, e, amount, false);
}

/// port: PatrolHelicopter.OnDied — explosion marker; (not decay) 8 fireballs flung out; 4 crates
/// 2–3 m out, each locked by a fireball on it; then the kill. Server gibs not ported.
#[crate::probe::hit]
fn on_died(world: &mut World, e: Entity, info: &HitInfo) {
    let Some(h) = world.get::<PatrolHeli>(e).cloned() else { return };
    let field = |w: &World, k: &str| crate::events::raw_field(w, e, k).and_then(|v| v.as_str().map(str::to_owned));
    if let Some(marker) = field(world, "debrisFieldMarker") {
        crate::events::spawn(world, &marker, h.pos.into());
    }
    let speed = h.last_move_dir * h.move_speed * 0.75;
    super::wreck::create_gibs(world, h.pos, h.rot, speed);
    let fireball = field(world, "fireBall").and_then(|p| world.resource::<crate::truth::Prefabs>().id_of(&p));
    let max_crates = crate::events::raw_field(world, e, "maxCratesToSpawn").and_then(|v| v.as_i64()).unwrap_or(4) as i32;
    if info.damage_types.majority() != crate::combat::damage::DECAY {
        for _ in 0..12 - max_crates {
            let s = sphere(world);
            let at = h.pos + v3(0.0, 1.5, 0.0) + s * crate::rand::range(world, ON_DIED, -4.0, 4.0);
            let f = fireball.and_then(|id| crate::weapons::fireball::spawn_fireball(world, id, at, None));
            let v = speed + s * crate::rand::range(world, ON_DIED, 3.0, 10.0);
            if let Some(f) = f {
                crate::item_physics::launch(world, f, v);
            }
        }
    }
    let crate_path = field(world, "crateToDrop");
    for _ in 0..max_crates {
        let s = sphere(world);
        let at = h.pos + v3(0.0, 1.5, 0.0) + s * crate::rand::range(world, ON_DIED, 2.0, 3.0);
        let rot = unity::look_rotation(s, UP);
        let c = crate_path.as_deref().and_then(|p| super::wreck::spawn_rotated(world, p, at, rot));
        let v = speed + s * crate::rand::range(world, ON_DIED, 1.0, 3.0);
        crate::rand::vector3_range(world, ON_DIED, -1.75, 1.75);
        if let Some(c) = c {
            crate::item_physics::launch(world, c, v);
            let lock = fireball.and_then(|id| crate::weapons::fireball::spawn_fireball(world, id, at, None));
            super::wreck::set_locking_ent(world, c, lock);
        }
    }
    crate::entity::kill::kill_mode(world, e, rsf_net::DestroyMode::GIB);
}

fn sphere(world: &mut World) -> PVec3 {
    let [x, y, z] = crate::rand::on_unit_sphere(world, ON_DIED);
    v3(x, y, z)
}
