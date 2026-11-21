//! `BoatAI`'s sync-var setters, `OnAdd` and the orbit / wander state hooks (see `boat_ai`).

use crate::boat_ai::{BoatAi, BoatAiEnv, State, random_point_on_circle, setup_ai};
use crate::math::V3;

pub trait BoatAiStateEnv: BoatAiEnv {
    /// `BaseEntity.QueueSyncVar(nameID)` (rsf-server).
    fn queue_sync_var(&mut self, ent: u64, name_id: u8);
    /// `vehicle as BaseBoat` (`None`: not a boat).
    fn as_base_boat(&mut self, vehicle: u64) -> Option<u64>;
}

fn queue(env: &mut dyn BoatAiStateEnv, ent: u64, name: &str) {
    env.queue_sync_var(ent, BoatAi::weaver_id(name));
}

/// port: BoatAI.set_GroupId(Int32)
pub fn set_group_id(env: &mut dyn BoatAiStateEnv, ai: &mut BoatAi, value: i32) {
    if ai.group_id != value {
        ai.group_id = value;
        queue(env, ai.ent, "GroupId");
    }
}

/// port: BoatAI.set_BoatID(NetworkableId)
pub fn set_boat_id(env: &mut dyn BoatAiStateEnv, ai: &mut BoatAi, value: u64) {
    if ai.boat_id != value {
        ai.boat_id = value;
        queue(env, ai.ent, "BoatID");
    }
}

/// port: BoatAI.set_LoadModeSync(Int32)
pub fn set_load_mode_sync(env: &mut dyn BoatAiStateEnv, ai: &mut BoatAi, value: i32) {
    if ai.load_mode_sync != value {
        ai.load_mode_sync = value;
        queue(env, ai.ent, "LoadModeSync");
    }
}

/// port: BoatAI.OnAdd(BaseVehicle)
pub fn on_add(env: &mut dyn BoatAiStateEnv, ai: &BoatAi, vehicle: u64) {
    let boat = env.as_base_boat(vehicle);
    setup_ai(env, ai, boat);
}

/// `BoatAI.OrbitState`'s fields.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Orbit {
    pub percent: f32,
    pub target_point: V3,
}

/// port: BoatAI.OrbitState.Enter(BoatAI)
pub fn orbit_enter(env: &mut dyn BoatAiStateEnv, ai: &BoatAi, o: &mut Orbit) {
    o.percent = 0.0;
    o.target_point = random_point_on_circle(env, ai.protection_center, 80.0);
}

/// port: BoatAI.WanderState.CheckLeaveState(BoatAI) — `entered` is `_timeSinceEntered`'s origin.
pub fn wander_check_leave_state(env: &mut dyn BoatAiStateEnv, ai: &BoatAi, entered: f32, time_to_wait: f32) {
    if env.time() - entered >= time_to_wait {
        env.switch_state(ai.ent, State::Wait);
    }
    if ai.has_protection_area() {
        env.switch_state(ai.ent, State::Orbit);
    }
}
