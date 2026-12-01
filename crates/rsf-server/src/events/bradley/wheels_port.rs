//! BradleyAPC's WheelCollider writers, `GetFinalDestination` and the scientist prefab cache.
//! Breadth pass: unwired; `drive::do_physics_move` keeps the decisions and replays pin the wheels.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3 as PVec3;

use super::Bradley;
use crate::math::mathf::clamp;

/// One `WheelCollider`'s fields the Bradley writes, plus whether `GetGroundHit` hits.
#[derive(Debug, Clone, Copy, Default)]
pub struct Wheel {
    pub motor_torque: f32,
    pub brake_torque: f32,
    pub sideways_stiffness: f32,
    // TODO(exact): WheelCollider.GetGroundHit comes from the PhysX vehicle sim; supplied here.
    pub grounded: bool,
}

/// `leftWheels` / `rightWheels`.
#[derive(Debug, Clone, Default)]
pub struct Wheels {
    pub left: Vec<Wheel>,
    pub right: Vec<Wheel>,
}

impl Wheels {
    fn side_mut(&mut self, right_side: bool) -> &mut Vec<Wheel> {
        if right_side { &mut self.right } else { &mut self.left }
    }
}

/// port: BradleyAPC.ApplyBrakes
#[crate::probe::hit]
pub fn apply_brakes(w: &mut Wheels, brake_force: f32, amount: f32) {
    apply_brake_torque(w, brake_force, amount, true);
    apply_brake_torque(w, brake_force, amount, false);
}

/// port: BradleyAPC.ApplyBrakeTorque
#[crate::probe::hit]
pub fn apply_brake_torque(w: &mut Wheels, brake_force: f32, amount: f32, right_side: bool) {
    for wheel in w.side_mut(right_side) {
        wheel.brake_torque = brake_force * amount;
    }
}

/// port: BradleyAPC.ScaleSidewaysFriction
#[crate::probe::hit]
pub fn scale_sideways_friction(w: &mut Wheels, scale: f32) {
    let stiffness = 0.75 + 0.75 * scale;
    for wheel in &mut w.right {
        wheel.sideways_stiffness = stiffness;
    }
    for wheel in &mut w.left {
        wheel.sideways_stiffness = stiffness;
    }
}

/// port: BradleyAPC.SetMotorTorque — the grounded share is C#'s integer `num2 / num3`.
#[crate::probe::hit]
pub fn set_motor_torque(w: &mut Wheels, new_throttle: f32, right_side: bool, torque_amount: f32) {
    let new_throttle = clamp(new_throttle, -1.0, 1.0);
    let num = torque_amount * new_throttle;
    let side = w.side_mut(right_side);
    let num2 = side.len() as i32;
    let num3 = side.iter().filter(|x| x.grounded).count() as i32;
    let mut num4 = 1.0f32;
    if num3 > 0 {
        num4 = (num2 / num3) as f32;
    }
    for wheel in side {
        wheel.motor_torque = if wheel.grounded { num * num4 } else { num };
    }
}

/// port: BradleyAPC.GetFinalDestination
#[crate::probe::hit]
pub fn get_final_destination(b: &Bradley) -> PVec3 {
    if !super::movement::has_path(b) {
        return b.pos;
    }
    b.final_destination
}

/// port: BradleyAPC.CacheSpawnPrefabIDS — `scientistPrefabLookUp`: prefab id → path, first wins,
/// in `ScientistSpawns` then `SpawnPrefabs` order.
#[crate::probe::hit]
pub fn cache_spawn_prefab_ids(world: &World) -> Vec<(u32, String)> {
    let mut lookup: Vec<(u32, String)> = Vec::new();
    let Some(data) = world.get_resource::<super::data::BradleyData>() else { return lookup };
    let prefabs = world.get_resource::<crate::truth::Prefabs>();
    for (_, group) in &data.crew.groups {
        for path in group {
            // TODO(exact): GameObjectRef.GetEntity() on a path truth doesn't know throws (NRE) in vanilla
            let Some(key) = prefabs.and_then(|p| p.get_entity(path)).map(|e| e.prefab_id) else { continue };
            if !lookup.iter().any(|(k, _)| *k == key) {
                lookup.push((key, path.clone()));
            }
        }
    }
    lookup
}
