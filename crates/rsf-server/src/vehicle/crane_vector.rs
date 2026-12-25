//! The state `MagnetCrane.VehicleFixedUpdate` keeps in the engine model and no save holds, for its vectors. The inputs with a
//! `/// field:` entry are in emit/fields/vehicles.rs.

use bevy_ecs::prelude::*;
use rsf_physics::{Vec3, v3};
use rsf_vehicle::crane_port::Crane;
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
