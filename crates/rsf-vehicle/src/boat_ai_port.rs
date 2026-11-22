//! `BoatAI` property accessors, the state cache, scientist brain toggles and `InputProvider.OnAdd`
//! (BoatAI.cs). Breadth pass: unwired. The states' `Update`s are rsf-server's (`spawn_group::boat_ai`).

use std::collections::HashMap;

use crate::boat_ai::{BoatAi, KILL_AI, KILL_BOAT, LOAD_AI};
use crate::math::V3;

/// port: BoatAI.get_Boat
pub fn get_boat(ai: &BoatAi) -> Option<u64> {
    ai.boat
}

/// port: BoatAI.set_Boat
pub fn set_boat(ai: &mut BoatAi, boat: Option<u64>) {
    ai.boat = boat;
}

/// port: BoatAI.get_ActiveTarget — whether one is set (the target object lives in rsf-server).
pub fn get_active_target(ai: &BoatAi) -> bool {
    ai.has_active_target
}

/// port: BoatAI.get_ProtectionCenter
pub fn get_protection_center(ai: &BoatAi) -> V3 {
    ai.protection_center
}

/// port: BoatAI.get_ProtectionRadius
pub fn get_protection_radius(ai: &BoatAi) -> f32 {
    ai.protection_radius
}

/// port: BoatAI.get_GroupId
pub fn get_group_id(ai: &BoatAi) -> i32 {
    ai.group_id
}

/// port: BoatAI.get_LoadModeSync
pub fn get_load_mode_sync(ai: &BoatAi) -> i32 {
    ai.load_mode_sync
}

/// `BoatAI.AILoadMode`
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoadMode {
    LoadAi,
    KillAi,
    KillBoat,
    /// An out-of-range cast keeps its value.
    Other(i32),
}

impl LoadMode {
    pub fn from_i32(v: i32) -> Self {
        match v {
            LOAD_AI => LoadMode::LoadAi,
            KILL_AI => LoadMode::KillAi,
            KILL_BOAT => LoadMode::KillBoat,
            o => LoadMode::Other(o),
        }
    }

    pub fn to_i32(self) -> i32 {
        match self {
            LoadMode::LoadAi => LOAD_AI,
            LoadMode::KillAi => KILL_AI,
            LoadMode::KillBoat => KILL_BOAT,
            LoadMode::Other(o) => o,
        }
    }
}

/// port: BoatAI.get_LoadMode
pub fn get_load_mode(ai: &BoatAi) -> LoadMode {
    LoadMode::from_i32(get_load_mode_sync(ai))
}

/// port: BoatAI.set_LoadMode — `set_load_mode_sync` is `boat_ai_states::set_load_mode_sync`.
pub fn set_load_mode(value: LoadMode, set_load_mode_sync: &mut dyn FnMut(i32)) {
    set_load_mode_sync(value.to_i32());
}

/// port: BoatAI.OnGroupChanged — `set_group_id` is `boat_ai_states::set_group_id`.
pub fn on_group_changed(group_id: i32, set_group_id: &mut dyn FnMut(i32)) {
    set_group_id(group_id);
}

/// port: BoatAI.SetOilRigManager
pub fn set_oil_rig_manager(oilrig_manager: &mut Option<u64>, manager: Option<u64>) {
    *oilrig_manager = manager;
}

/// port: BoatAI+BoatAIWorkQueue.IsValidToRun — every queued instruction runs.
pub fn work_queue_is_valid_to_run(_ai: u64) -> bool {
    true
}

/// `BoatAI`'s cached state objects (`_idleState` … `_orbitState`); `true` once built.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct StateCache {
    pub idle: bool,
    pub wander: bool,
    pub wait: bool,
    pub seek: bool,
    pub drive_by: bool,
    pub ram: bool,
    pub orbit: bool,
}

/// port: BoatAI.SetupStateCache — builds each state once (a built one keeps its fields).
pub fn setup_state_cache(c: &mut StateCache) {
    for s in [&mut c.idle, &mut c.wander, &mut c.wait, &mut c.seek, &mut c.drive_by, &mut c.ram, &mut c.orbit] {
        if !*s {
            *s = true;
        }
    }
}

/// `AIThinkMode`
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThinkMode {
    None,
    Interval,
}

pub trait BoatCrewEnv {
    /// `_boat.mountPoints[i].mountable` (`None`: a null mountable), in order.
    fn mount_point_mountables(&mut self, boat: u64) -> Vec<Option<u64>>;
    /// `mountable.GetMounted()` when it is a `HumanNPC`.
    fn mounted_human_npc(&mut self, mountable: u64) -> Option<u64>;
    /// `humanNPC.Brain.SetThinkMode(mode)`
    fn set_think_mode(&mut self, npc: u64, mode: ThinkMode);
    /// `Debug.LogError(msg)`
    fn log_error(&mut self, _msg: &str) {}
}

/// port: BoatAI.EnableScientistBrains
pub fn enable_scientist_brains(env: &mut dyn BoatCrewEnv, boat: u64) {
    for m in env.mount_point_mountables(boat) {
        let Some(m) = m else {
            env.log_error("Mountable was null, skipping enabling boat scientist brain");
            continue;
        };
        if let Some(npc) = env.mounted_human_npc(m) {
            env.set_think_mode(npc, ThinkMode::Interval);
        }
    }
}

/// port: BoatAI.DisableScientistBrains — a null mountable throws in vanilla; here it is skipped.
pub fn disable_scientist_brains(env: &mut dyn BoatCrewEnv, boat: u64) {
    for m in env.mount_point_mountables(boat) {
        // TODO(exact): vanilla NREs on a null mountable (aborting the loop); skipped here.
        let Some(m) = m else { continue };
        if let Some(npc) = env.mounted_human_npc(m) {
            env.set_think_mode(npc, ThinkMode::None);
        }
    }
}

/// What `InputProvider.OnAdd` does to the vehicle, in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OnAddStep {
    /// `_boatAI.OnAdd(vehicle)` (`boat_ai_states::on_add`).
    AiOnAdd,
    /// `vehicle.BeenAttacked += _boatAI.BoatAttacked`
    SubscribeBeenAttacked,
    /// `vehicle.Died += _boatAI.BoatDied`
    SubscribeDied,
    /// `vehicle.OnDismountAll += _boatAI.KillAllRemainingScientists`
    SubscribeOnDismountAll,
    /// `_boatAI.OnAttached()` (`boat_ai::on_attached`).
    OnAttached,
}

/// port: BoatAI+InputProvider.OnAdd
pub fn input_provider_on_add() -> [OnAddStep; 5] {
    [OnAddStep::AiOnAdd, OnAddStep::SubscribeBeenAttacked, OnAddStep::SubscribeDied, OnAddStep::SubscribeOnDismountAll, OnAddStep::OnAttached]
}

/// port: BoatAICoordination.GetGroupMembers — `None` for an unknown group.
pub fn get_group_members(groups: &HashMap<i32, Vec<u64>>, group_id: i32) -> Option<&Vec<u64>> {
    groups.get(&group_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct E {
        mounts: Vec<Option<u64>>,
        modes: Vec<(u64, ThinkMode)>,
        errors: usize,
    }

    impl BoatCrewEnv for E {
        fn mount_point_mountables(&mut self, _: u64) -> Vec<Option<u64>> { self.mounts.clone() }
        fn mounted_human_npc(&mut self, m: u64) -> Option<u64> { (m != 3).then_some(m + 100) }
        fn set_think_mode(&mut self, npc: u64, mode: ThinkMode) { self.modes.push((npc, mode)) }
        fn log_error(&mut self, _: &str) { self.errors += 1 }
    }

    #[test]
    fn brains_toggle_mounted_npcs_only() {
        let mut e = E { mounts: vec![Some(1), None, Some(3)], modes: vec![], errors: 0 };
        enable_scientist_brains(&mut e, 9);
        assert_eq!(e.modes, vec![(101, ThinkMode::Interval)]);
        assert_eq!(e.errors, 1);
        disable_scientist_brains(&mut e, 9);
        assert_eq!(e.modes[1], (101, ThinkMode::None));
    }

    #[test]
    fn load_mode_round_trips_and_cache_builds() {
        let ai = BoatAi { load_mode_sync: 2, ..Default::default() };
        assert_eq!(get_load_mode(&ai), LoadMode::KillBoat);
        let mut got = 0;
        set_load_mode(LoadMode::KillAi, &mut |v| got = v);
        assert_eq!(got, 1);
        let mut c = StateCache::default();
        setup_state_cache(&mut c);
        assert!(c.idle && c.orbit);
        assert!(get_group_members(&HashMap::new(), 4).is_none());
    }
}
