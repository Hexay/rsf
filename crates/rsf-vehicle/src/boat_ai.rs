//! `BoatAI`'s sync vars, sleep and night checks and its small state glue; the brain's think,
//! avoidance and states are ported in rsf-server (`spawn_group::boat_ai`) and reach here as
//! [`BoatAiEnv`] leaves until the exact pass switches them over.

use crate::entity::EntityEnv;
use crate::math::{Quat, V3};

/// `BoatAI.AILoadMode`
pub const LOAD_AI: i32 = 0;
pub const KILL_AI: i32 = 1;
pub const KILL_BOAT: i32 = 2;

/// `BoatAI` state the ports touch.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BoatAi {
    pub ent: u64,
    /// `_boat` (`Boat` is the same entity as a `MotorRowboat`).
    pub boat: Option<u64>,
    pub group_id: i32,
    pub boat_id: u64,
    pub load_mode_sync: i32,
    pub protection_center: V3,
    pub protection_radius: f32,
    pub is_sleeping: bool,
    /// `_timeSinceSleepy` as the `Time.time` it was zeroed at.
    pub sleepy_since: f32,
    pub has_spawned_scientists: bool,
    pub driver_npc: Option<u64>,
    pub auto_fill_with_scientists: bool,
    pub setup_ran: bool,
    pub has_active_target: bool,
}

/// `BoatAI.Context`: `InterestMap` / `DangerMap` (8 slots).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Context {
    pub interest: Vec<f32>,
    pub danger: Vec<f32>,
}

/// The `BoatAI` states `SwitchState` takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Idle,
    Wander,
    Wait,
    Seek,
    DriveBy,
    Ram,
    Orbit,
}

pub trait BoatAiEnv: EntityEnv {
    /// `HumanNPC.IsAlive()`
    fn is_alive(&mut self, ent: u64) -> bool;
    /// `BaseNetworkableEx.IsValid` (not null, has a `net`).
    fn is_valid(&mut self, ent: u64) -> bool;
    /// `TOD_Sky.Instance.Cycle.Hour` (`None`: no sky).
    fn tod_hour(&mut self) -> Option<f32>;
    /// `StartCoroutine(SpawnAllScientists())`
    fn start_spawn_all_scientists(&mut self, ai: u64);
    /// `Invoke(() => SetupInternal(boat), delay)`
    fn invoke_setup_internal(&mut self, ai: u64, boat: u64, delay: f32);
    /// `BoatAI.SwitchState` (rsf-server).
    fn switch_state(&mut self, ai: u64, state: State);
    /// `BoatAI.StartEngine(boat)` (rsf-server).
    fn start_engine(&mut self, ai: u64, boat: Option<u64>);
    /// `BoatAI.EnsureHasFuel` (rsf-server).
    fn ensure_has_fuel(&mut self, ai: u64);
    /// `BaseBoat.DriverHeartbeat` on `Boat`.
    fn driver_heartbeat(&mut self, boat: Option<u64>);
    /// `BoatAI.AvoidObstacles(_bufferContext)` (rsf-server).
    fn avoid_obstacles(&mut self, ai: u64);
    /// `BoatAI.RunThink` (rsf-server).
    fn run_think(&mut self, ai: u64);
    /// `BoatAI.OnTick(Boat, delta, ref steering, ref gasPedal)` (rsf-server).
    fn ai_on_tick(&mut self, ai: u64, delta: f32);
    /// `BoatWorkQueue.Add(new BoatAIInstruction { AI, Delta })`
    fn boat_work_queue_add(&mut self, ai: u64, delta: f32);
    /// `SetMoveCommand(new PointTarget(pos, stopRadius))`
    fn set_move_command_point(&mut self, ai: u64, pos: V3, stop_radius: f32);
}

impl BoatAi {
    /// port: BoatAI.WriteSyncVar(Byte,NetWrite) — `developer > 2` only logs.
    pub fn write_sync_var(&self, id: u8, out: &mut Vec<u8>) -> bool {
        match id {
            0 => out.extend_from_slice(&self.group_id.to_le_bytes()),
            1 => out.extend_from_slice(&self.boat_id.to_le_bytes()),
            2 => out.extend_from_slice(&self.load_mode_sync.to_le_bytes()),
            _ => return false,
        }
        true
    }

    /// port: BoatAI.WriteAutoSaveSyncVars(NetWrite)
    pub fn write_auto_save_sync_vars(&self, out: &mut Vec<u8>) {
        for id in 0..3 {
            self.write_sync_var(id, out);
        }
    }

    /// port: BoatAI.AutoSaveSyncVars(SaveInfo) — `baseEntity.syncVars`; the vars are fixed width,
    /// so the `ExactArrayPool` buffer is always exactly this long.
    pub fn auto_save_sync_vars(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(16);
        self.write_auto_save_sync_vars(&mut out);
        out
    }

    /// port: BoatAI.__GetWeaverID(String)
    pub fn weaver_id(name: &str) -> u8 {
        match name {
            "GroupId" => 0,
            "BoatID" => 1,
            "LoadModeSync" => 2,
            _ => u8::MAX,
        }
    }

    /// port: BoatAI.ShouldInvalidateCache(Byte)
    pub fn should_invalidate_cache(id: u8) -> bool {
        id <= 2
    }

    /// port: BoatAI.get_InGroup()
    pub fn in_group(&self) -> bool {
        self.group_id != -1
    }

    /// port: BoatAI.get_HasProtectionArea()
    pub fn has_protection_area(&self) -> bool {
        self.protection_radius > 0.0
    }

    /// port: BoatAI.SetProtectionArea(Vector3,Single)
    pub fn set_protection_area(&mut self, center: V3, radius: f32) {
        self.protection_center = center;
        self.protection_radius = radius;
    }
}

/// port: BoatAI.IsScientistDriverDead()
pub fn is_scientist_driver_dead(env: &mut dyn BoatAiEnv, ai: &BoatAi) -> bool {
    if !ai.has_spawned_scientists {
        return false;
    }
    match ai.driver_npc {
        Some(npc) if !env.is_destroyed(npc) => !env.is_alive(npc),
        _ => true,
    }
}

/// port: BoatAI.ResetContext(Context)
pub fn reset_context(ctx: &mut Context) {
    for i in 0..ctx.interest.len() {
        ctx.interest[i] = 0.0;
        ctx.danger[i] = 0.0;
    }
}

/// port: BoatAI.RunGlobalMethods()
pub fn run_global_methods(env: &mut dyn BoatAiEnv, ai: &BoatAi) {
    env.ensure_has_fuel(ai.ent);
    env.driver_heartbeat(ai.boat);
    env.avoid_obstacles(ai.ent);
    env.run_think(ai.ent);
}

/// port: BoatAI.BoatAIWorkQueue.ShouldAdd(BoatAIInstruction)
pub fn work_queue_should_add(env: &mut dyn BoatAiEnv, ai: u64) -> bool {
    env.is_valid(ai)
}

/// port: BoatAI.BoatAIWorkQueue.RunJob(BoatAIInstruction)
pub fn work_queue_run_job(env: &mut dyn BoatAiEnv, ai: u64, delta: f32) {
    if work_queue_should_add(env, ai) {
        env.ai_on_tick(ai, delta);
    }
}

/// port: BoatAI.InputProvider.OnTick(BaseVehicle,Single,Single&,Single&)
pub fn input_provider_on_tick(env: &mut dyn BoatAiEnv, ai: u64, delta: f32) {
    env.boat_work_queue_add(ai, delta);
}

/// port: BoatAI.IdleState.Enter(BoatAI)
pub fn idle_enter(env: &mut dyn BoatAiEnv, ai: &BoatAi) {
    env.start_engine(ai.ent, ai.boat);
    env.switch_state(ai.ent, State::Wander);
}

/// port: BoatAI.SetupAI(BaseBoat)
pub fn setup_ai(env: &mut dyn BoatAiEnv, ai: &BoatAi, boat: Option<u64>) {
    if let Some(boat) = boat.filter(|&b| !env.is_destroyed(b)) {
        if !ai.setup_ran {
            env.invoke_setup_internal(ai.ent, boat, 1.0);
        }
    }
}

/// port: BoatAI.RefreshSleeping() — `allow_sleeping` / `seconds_until_sleep` are the convars.
pub fn refresh_sleeping(env: &mut dyn BoatAiEnv, ai: &mut BoatAi, allow_sleeping: bool, seconds_until_sleep: f32) {
    ai.is_sleeping = allow_sleeping && !ai.has_active_target && env.time() - ai.sleepy_since > seconds_until_sleep;
    if ai.is_sleeping && env.random_range_at("BoatAI.RefreshSleeping", 0.0, 1.0) < 0.01 {
        ai.is_sleeping = false;
        env.switch_state(ai.ent, State::Wander);
        ai.sleepy_since = env.time();
    }
}

/// port: BoatAI.NightCheck()
pub fn night_check(env: &mut dyn BoatAiEnv, ai: &BoatAi) {
    let Some(boat) = ai.boat else { return };
    let night = env.tod_hour().is_some_and(|h| h > 19.0 || h < 8.0);
    if (env.flags_of(boat) & RESERVED5 != 0) != night {
        env.set_flag_scoped(boat, RESERVED5, night);
    }
}

const RESERVED5: i32 = 0x800;

/// port: BoatAI.OnAttached()
pub fn on_attached(env: &mut dyn BoatAiEnv, ai: &BoatAi) {
    if ai.auto_fill_with_scientists {
        env.start_spawn_all_scientists(ai.ent);
    }
}

/// port: BoatAI.OrbitState.GetRandomPointOnCircle(Vector3,Single)
pub fn random_point_on_circle(env: &mut dyn BoatAiEnv, centre: V3, radius: f32) -> V3 {
    let a = env.random_range_at("BoatAI.OrbitState.GetRandomPointOnCircle", 0.0, std::f32::consts::TAU);
    let (x, z) = ((a as f64).cos() as f32 * radius, (a as f64).sin() as f32 * radius);
    [centre[0] + x, centre[1], centre[2] + z]
}

/// port: BoatAI.MoveTo(Vector3,Single,Action) — `onArrived` is unused.
pub fn move_to(env: &mut dyn BoatAiEnv, ai: u64, pos: V3, stop_radius: f32) {
    env.set_move_command_point(ai, pos, stop_radius);
}

/// port: BoatAI.Save(SaveInfo)
pub fn save(env: &mut dyn BoatAiEnv, ai: &BoatAi, for_disk: bool) {
    if !for_disk || ai.load_mode_sync != KILL_AI {
        env.base_entity_save(ai.ent, for_disk);
    }
}

/// port: BoatAI.SpawnEntityAt(String,Vector3,Quaternion)
pub fn spawn_entity_at(env: &mut dyn BoatAiEnv, path: &str, pos: V3, rot: Quat) -> Option<u64> {
    let ent = env.create_entity(path, pos, rot)?;
    env.spawn(ent);
    env.update_network_group(ent);
    Some(ent)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sync_vars_are_int_netid_int() {
        let ai = BoatAi { group_id: -1, boat_id: 7, load_mode_sync: KILL_BOAT, ..Default::default() };
        let b = ai.auto_save_sync_vars();
        assert_eq!(b.len(), 16);
        assert_eq!(&b[..4], &(-1i32).to_le_bytes());
        assert_eq!(b[4], 7);
        assert_eq!(b[12], 2);
        assert!(!ai.in_group());
        assert!(!ai.write_sync_var(3, &mut Vec::new()));
        assert_eq!(BoatAi::weaver_id("BoatID"), 1);
    }
}
