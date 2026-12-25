//! The state `MagnetCrane.VehicleFixedUpdate` keeps in the engine model and no save holds, for its vectors. The inputs with a
//! `/// field:` entry are in emit/fields/vehicles.rs.

use bevy_ecs::prelude::*;
use rsf_physics::{Vec3, v3};
use rsf_vehicle::crane_port::Crane;
use rsf_vehicle::terrain::Surface;
use serde_json::Value;

use super::engine::Engine;
use crate::probe::{V, inventory};
use crate::vector::{Leaf, fields::UNMODELLED};
use crate::watch::Field;

fn read<T: Leaf>(w: &World, e: Entity, f: fn(&Crane) -> T) -> Option<V> {
    let v = &w.get::<Engine>(e)?.0;
    (v.kind == rsf_vehicle::Kind::Crane).then(|| f(&v.crane).to_v(w))
}

fn set<T: Leaf>(w: &mut World, e: Entity, j: &Value, f: fn(&mut Crane, T)) -> Result<(), String> {
    let x = T::from_json(j, w)?;
    let mut en = w.get_mut::<Engine>(e).filter(|en| en.0.kind == rsf_vehicle::Kind::Crane).ok_or(UNMODELLED)?;
    f(&mut en.0.crane, x);
    Ok(())
}

macro_rules! floats {
    ($($path:literal $field:ident),* $(,)?) => {$(
        inventory::submit! {
            Field { path: $path, read: |w, e| read(w, e, |c| c.$field), set: Some(|w, e, j| set(w, e, j, |c, x: f32| c.$field = x)) }
        }
    )*};
}

floats! {
    "throttleInput" throttle_input,
    "steerInput" steer_input,
    "extensionMove" extension_move,
    "yawMove" yaw_move,
    "raiseArmMove" raise_arm_move,
    "extensionArmState" extension_arm_state,
    "yawState" yaw_state,
    "raiseArmState" raise_arm_state,
    "lastFixedUpdateTime" last_fixed_update_time,
    "nextSelfHealTime" next_self_heal_time,
    "nextToggleTime" next_toggle_time,
    "nextCollisionDamageTime" next_collision_damage_time,
}

/// Fields of the whole model, for a crane only.
macro_rules! model {
    ($($path:literal: $ty:ty, |$v:ident| $get:expr, |$m:ident, $x:ident| $put:expr;)*) => {$(
        inventory::submit! {
            Field {
                path: $path,
                read: |w, e| {
                    let $v = &w.get::<Engine>(e).filter(|en| en.0.kind == rsf_vehicle::Kind::Crane)?.0;
                    let x: Option<$ty> = $get;
                    x.map(|x| x.to_v(w))
                },
                set: Some(|w, e, j| {
                    let $x = <$ty as Leaf>::from_json(j, w)?;
                    let mut en = w.get_mut::<Engine>(e).filter(|en| en.0.kind == rsf_vehicle::Kind::Crane).ok_or(UNMODELLED)?;
                    let $m = &mut en.0;
                    $put;
                    Ok(())
                }),
            }
        }
    )*};
}

fn physics(v: &mut rsf_vehicle::Vehicle) -> &mut rsf_vehicle::car_physics::State {
    v.car.physics.get_or_insert_with(|| rsf_vehicle::car_physics::State { was_sleeping: true, ..Default::default() })
}

model! {
    "magnetDamage.damageEnabled": bool, |v| Some(v.crane.magnet_damage_enabled), |v, x| v.crane.magnet_damage_enabled = x;
    "damageSinceLastTick.Count": i32, |v| Some(v.crane.damage_queued), |v, x| v.crane.damage_queued = x;
    "prevSleeping": bool, |v| Some(v.crane.prev_sleeping), |v, x| v.crane.prev_sleeping = x;
    "rigidBody.isKinematic": bool, |v| Some(v.crane.body.kinematic), |v, x| v.crane.body.kinematic = x;
    "carPhysics.lastMovingTime": f32, |v| v.car.physics.as_ref().map(|p| p.last_moving_time), |v, x| physics(v).last_moving_time = x;
    "carPhysics.wasSleeping": bool, |v| v.car.physics.as_ref().map(|p| p.was_sleeping), |v, x| physics(v).was_sleeping = x;
    "carPhysics.<TankThrottleLeft>k__BackingField": f32, |v| v.car.physics.as_ref().map(|p| p.tank_throttle_left), |v, x| physics(v).tank_throttle_left = x;
    "carPhysics.<TankThrottleRight>k__BackingField": f32, |v| v.car.physics.as_ref().map(|p| p.tank_throttle_right), |v, x| physics(v).tank_throttle_right = x;
    "engineController.FuelSystem.pendingFuel": f32, |v| Some(v.fuel.pending_fuel), |v, x| v.fuel.pending_fuel = x;
    "engineController.FuelSystem.nextFuelCheckTime": f32, |v| Some(v.fuel.next_fuel_check_time), |v, x| v.fuel.next_fuel_check_time = x;
    "engineController.FuelSystem.cachedHasFuel": bool, |v| Some(v.fuel.cached_has_fuel), |v, x| v.fuel.cached_has_fuel = x;
    "serverTerrainHandler.CurGroundPhysicsMatName": Option<String>, |v| Some(v.terrain.material.clone()), |v, x| v.terrain.material = x;
    "serverTerrainHandler.IsGrounded": bool, |v| Some(v.terrain.grounded), |v, x| v.terrain.grounded = x;
    "serverTerrainHandler.OnSurface": i32, |v| Some(v.terrain.surface as i32), |v, x| v.terrain.surface = surface(x)?;
    "serverTerrainHandler.timeSinceTerrainCheck": f32, |v| Some(v.terrain.check), |v, x| v.terrain.check = x;
}

fn surface(i: i32) -> Result<Surface, String> {
    usize::try_from(i).ok().and_then(|i| Surface::ALL.get(i).copied()).ok_or_else(|| format!("no surface {i}"))
}

inventory::submit! {
    Field {
        path: "rigidBody.IsSleeping()",
        read: |w, e| super::crane_unsimulated::asleep(w, e, &w.get::<Engine>(e).filter(|en| en.0.kind == rsf_vehicle::Kind::Crane)?.0.crane).map(V::Bool),
        set: Some(|w, e, j| set(w, e, j, |c, x: bool| c.body.asleep = Some(x))),
    }
}

// a simulated one's: car_px_watch
inventory::submit! {
    Field {
        path: "rigidBody.angularVelocity",
        read: |w, e| {
            #[cfg(feature = "physx")]
            if crate::item_physics::physx::cars::state(w, e).is_some() {
                return None;
            }
            read(w, e, |c| v3(c.body.angular_velocity[0], c.body.angular_velocity[1], c.body.angular_velocity[2]))
        },
        set: Some(|w, e, j| set(w, e, j, |c, p: Vec3| c.body.angular_velocity = [p.x, p.y, p.z])),
    }
}

inventory::submit! {
    Field {
        path: "<Velocity>k__BackingField",
        read: |w, e| read(w, e, |c| v3(c.velocity[0], c.velocity[1], c.velocity[2])),
        set: Some(|w, e, j| set(w, e, j, |c, p: Vec3| c.velocity = [p.x, p.y, p.z])),
    }
}

inventory::submit! {
    Field {
        path: "lastDamagePos",
        read: |w, e| read(w, e, |c| v3(c.last_damage_pos[0], c.last_damage_pos[1], c.last_damage_pos[2])),
        set: Some(|w, e, j| set(w, e, j, |c, p: Vec3| c.last_damage_pos = [p.x, p.y, p.z])),
    }
}

/// `spawnOrigin`, a path TrainCar's entry shares.
pub fn spawn_origin(w: &World, e: Entity) -> Option<V> {
    read(w, e, |c| v3(c.spawn_origin[0], c.spawn_origin[1], c.spawn_origin[2]))
}

pub fn set_spawn_origin(w: &mut World, e: Entity, j: &Value) -> Result<(), String> {
    set(w, e, j, |c, p: Vec3| c.spawn_origin = [p.x, p.y, p.z])
}
