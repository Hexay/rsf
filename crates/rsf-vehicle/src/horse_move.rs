//! `RidableHorse.VehicleFixedUpdate` and `MovementsUpdate` without the body: gait drops, terrain
//! and ground-normal checks (their draws), auto-avoidance's cadence, the stand, sleep. A simulated body's
//! forces are `horse_drive`'s, its water `horse_water`'s, its damage `horse_harm`'s. What the engine
//! tells the state machine comes in as a [`Body`].

use crate::Vehicle;
use crate::env::{Env, traced};
use crate::horse::{Body, CANTER, GAITS, GALLOP, update_clients, update_stamina};
use crate::horse_drive::{self, Drive};
use crate::horse_harm::{self, DROWNED, Harm};
use crate::horse_water::{self, WATER_TOPOLOGY};

pub const TERRAIN_SITE: &str = "RidableHorse.UpdateOnTerrain";
pub const GROUND_SITE: &str = "RidableHorse.MovementsUpdate";
pub const AVOID_SITE: &str = "RidableHorse.AutoAvoidObstacles";
/// `ridablehorse.groundangleupdaterate` (`throttledGroundAngleUpdate` and `autoAvoidance` on).
const GROUND_RATE: f32 = 0.05;
/// `TerrainTopology` Road | Rail: `onIdealTerrain`.
const IDEAL_TOPOLOGY: i32 = 0x80800;
/// `Flags.Reserved12` (ragdolled), `Reserved10` (double saddle), `Reserved13` (swimming),
/// `Reserved18` (sliding), `Reserved16` (led).
const LEADING: i32 = crate::flags::RESERVED16;
const TOWING: i32 = crate::flags::RESERVED14;
const RAGDOLL: i32 = 0x20_0000;
const DOUBLE_SADDLE: i32 = 0x4_0000;
const SWIMMING: i32 = 0x40_0000;
const SLIDING: i32 = 0x4000_0000;

pub(crate) fn swimming(v: &Vehicle) -> bool {
    v.flags & SWIMMING != 0
}

/// port: RidableHorse.VehicleFixedUpdate (TODO(exact): drowning and
/// collision damage only for a simulated body, else `nextCollisionDamageTime` keeps its cadence).
pub fn fixed_update(env: &mut dyn Env, v: &mut Vehicle) {
    if v.flags & RAGDOLL != 0 {
        return;
    }
    traced(env, "RidableHorse.VehicleFixedUpdate", Some(v.id), &[], |env| {
        crate::base::stationary_scope(env, v, false);
        if let Some((gallop, changed)) = env.horse_modifiers(v.id) {
            v.horse.gallop_mod = gallop;
            v.horse.modifiers_dirty |= changed;
        }
        // port: HorseModifiers.SendNetworkUpdateIfDirty
        if std::mem::take(&mut v.horse.modifiers_dirty) {
            env.send_network_update(v.id);
        }
        let body = env.horse_body(v.id);
        let dt = env.fixed_dt();
        update_stamina(env, v, dt, swimming(v));
        env.horse_dung(v.id, dt);
        let now = env.time();
        if body.rig.is_some() && horse_water::drowns(v, now) && !env.horse_harm(v, Harm::Hurt(75.0, DROWNED)) {
            return;
        }
        if now >= v.horse.next_collision_damage {
            v.horse.next_collision_damage = now + 0.33;
            let damage = std::mem::take(&mut v.horse.run.collision);
            if let Some(rig) = body.rig.as_ref().filter(|_| damage > 0.0)
                && !horse_harm::do_collision_damage(env, v, rig, damage)
            {
                return;
            }
        }
        let mounted = env.any_mounted(v.id);
        let double = v.flags & DOUBLE_SADDLE != 0;
        if (!double && !mounted && v.flags & LEADING == 0) || (double && !env.has_driver(v.id)) {
            v.horse.throttle = 0.0;
            v.horse.steer = 0.0;
        }
        if v.flags & LEADING != 0 {
            match env.end_lead_or_inputs(v.id) {
                Some(inputs) => (v.horse.throttle, v.horse.steer) = inputs,
                None => v.flags &= !LEADING,
            }
        }
        let leading = v.flags & LEADING != 0;
        // WakeUp with a rider or a leader
        let asleep = body.asleep.unwrap_or(v.horse.asleep) && !mounted && !leading;
        v.horse.asleep = asleep;
        if body.rig.is_some() {
            env.horse_awake(v.id, !asleep);
        }
        if asleep {
            v.horse.was_sleeping = true;
            return;
        }
        if v.flags & TOWING != 0 && !env.still_towing(v.id) {
            v.flags &= !TOWING;
        }
        v.horse.towing = v.flags & TOWING != 0;
        let towing = v.horse.towing;
        let speed = body.rig.map_or_else(|| env.speed(v.id), |r| crate::math::magnitude(r.velocity));
        let h = &mut v.horse;
        if h.was_sleeping || speed > 0.5 || body.angular_speed > 0.5 {
            h.last_moving = now;
        }
        if !mounted && !leading && !towing && f64::from(now) > f64::from(h.last_moving) + 5.0 {
            h.asleep = true;
            h.run.air_time = 0.0;
            if body.rig.is_some() {
                env.horse_awake(v.id, false);
            }
        } else {
            auto_avoid_obstacles(env, v, speed, &body);
            movements_update(env, v, speed, &body);
        }
        v.horse.was_sleeping = false;
    })
}

/// port: RidableHorse.AutoAvoidObstacles — the scan direction and casts are the engine's.
fn auto_avoid_obstacles(env: &mut dyn Env, v: &mut Vehicle, speed: f32, body: &Body) {
    let frac = crate::math::clamp01(speed / v.horse.top_speed());
    if !v.horse.avoiding && frac < 0.1 {
        v.horse.avoid_steer = 0;
        return;
    }
    let now = env.time();
    if !v.horse.avoiding && now < v.horse.next_avoid_check {
        return;
    }
    v.horse.next_avoid_check = now + env.random_range_at(AVOID_SITE, 0.1, 0.2);
    let h = &mut v.horse;
    if !h.avoiding {
        h.avoiding = body.obstacle;
        h.avoid_steer = 0;
    } else {
        h.avoid_steer = body.avoid_dir;
        if !body.obstacle {
            h.avoiding = false;
            h.avoid_steer = 0;
        }
    }
}

/// port: RidableHorse.UpdateOnTerrain
fn update_on_terrain(env: &mut dyn Env, v: &mut Vehicle, body: &Body) {
    let now = env.time();
    if now < v.horse.next_terrain_check {
        return;
    }
    v.horse.next_terrain_check = now + env.random_range_at(TERRAIN_SITE, 0.5, 1.0);
    v.horse.on_ideal = body.topology & IDEAL_TOPOLOGY != 0;
    v.horse.run.water.over = body.topology & WATER_TOPOLOGY != 0;
}

/// port: RidableHorse.UpdateGroundNormal — its state from the engine's rays.
fn update_ground_normal(v: &mut Vehicle, now: f32, body: &Body, swim: bool) {
    let h = &mut v.horse;
    h.grounded = body.grounded;
    if !body.last_sample_hit && h.throttle == 0.0 && !swim {
        h.throttle = 1.0;
    }
    h.normal_variation = body.normal_variation;
    if h.normal_variation > 25.0 && !h.on_ideal {
        h.last_rough = now;
    }
}

/// port: RidableHorse.CheckSpeedForRetrograde() — `speed` is `GetCurrentSpeed()`.
pub fn check_speed_for_retrograde(v: &mut Vehicle, speed: f32) {
    let h = &mut v.horse;
    if h.gait > 0 && speed < GAITS[h.gait as usize].0 {
        h.retrograde_gait();
    }
    if swimming(v) && v.horse.gait != 0 {
        v.horse.retrograde_gait();
    }
}

/// port: RidableHorse.MovementsUpdate — the forces, on a simulated body, are `horse_drive`'s.
fn movements_update(env: &mut dyn Env, v: &mut Vehicle, speed: f32, body: &Body) {
    let mut drive = Drive::default();
    let swims = swimming(v);
    if !step(env, v, speed, body, &mut drive) {
        return;
    }
    let Some(rig) = &body.rig else { return };
    if swims {
        horse_water::swim(&mut drive, &v.horse, rig, env.time(), env.fixed_dt());
    }
    horse_drive::finish(&mut drive, &mut v.horse, rig);
    if drive.skid {
        env.client_rpc(v.id, "CLIENT_Skid", None);
    }
    env.horse_drive(v.id, &drive);
    let changes = [(drive.sliding, SLIDING), (drive.swimming, SWIMMING), (drive.wading, horse_water::WADING)];
    let bits = |want| changes.iter().filter(|c| c.0 == Some(want)).fold(0, |b, c| b | c.1);
    if bits(true) | bits(false) != 0 {
        env.set_flags(v, bits(true), bits(false));
    }
}

/// False once the horse died in it.
fn step(env: &mut dyn Env, v: &mut Vehicle, speed: f32, body: &Body, drive: &mut Drive) -> bool {
    let now = env.time();
    let h = &mut v.horse;
    if (h.gait == CANTER && !h.can_canter(now)) || (h.gait == GALLOP && !h.can_gallop(now)) {
        h.retrograde_gait();
    }
    check_speed_for_retrograde(v, speed);
    update_on_terrain(env, v, body);
    let swims = swimming(v);
    if let Some(rig) = &body.rig {
        horse_water::check(env, v, drive, rig, swims);
    }
    let was_grounded = v.horse.grounded;
    if now > v.horse.next_ground_check {
        update_ground_normal(v, now, body, drive.swimming.unwrap_or(swims));
        if let Some(rig) = &body.rig {
            horse_drive::ground_normal(&mut v.horse, rig, env.fixed_dt());
        }
        v.horse.next_ground_check = now + env.random_range_at(GROUND_SITE, GROUND_RATE, GROUND_RATE + 0.1);
    }
    let dt = env.fixed_dt();
    if !(v.horse.grounded || swims) {
        if let Some(rig) = &body.rig {
            horse_drive::fall(drive, &mut v.horse, rig, dt);
            horse_harm::fell_too_long(env, v);
        }
        return true;
    }
    if let Some(rig) = &body.rig {
        if !was_grounded && !horse_harm::on_landed(env, v) {
            return false;
        }
        horse_drive::hold(drive, v, rig, v.flags & SLIDING != 0, dt);
    }
    let frac = crate::math::clamp01(speed / v.horse.top_speed());
    let stopped = v.flags & SLIDING == 0 && frac < 0.05;
    let h = &mut v.horse;
    let reversing = body.forward_speed < -0.1;
    if h.steer.abs() > 0.0 && frac < 0.3 && !reversing && !h.backward_down && !h.forward_down && !h.duck_down && !h.run.skidding && now - h.steer_down > 1.0 {
        h.throttle = 1.0;
    }
    if let Some(rig) = &body.rig {
        let sliding = drive.sliding.unwrap_or(v.flags & SLIDING != 0);
        let state = (sliding, stopped, env.any_mounted(v.id), v.flags & LEADING != 0);
        horse_drive::keys(drive, &v.horse, rig, swims, state);
    }
    let h = &mut v.horse;
    if stopped && h.duck_double_tapped && h.next_stand <= now && body.stand_clear {
        h.next_stand = now + 4.0;
        h.standing = true;
        env.client_rpc(v.id, "CLIENT_Stand", None);
    }
    let h = &mut v.horse;
    if h.standing && h.next_stand < now {
        h.standing = false;
    }
    true
}

/// port: RidableHorse.PlayerMounted — the forced `UpdateClients` (hitching, leading and the
/// stats invokes are not ported).
pub fn player_mounted(env: &mut dyn Env, v: &mut Vehicle) {
    update_clients(env, v, true);
}

/// port: RidableHorse.PlayerDismounted — the forced `UpdateClients`, `lastRiddenTime`.
pub fn player_dismounted(env: &mut dyn Env, v: &mut Vehicle) {
    update_clients(env, v, true);
    v.horse.last_ridden = env.time();
}
