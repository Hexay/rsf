//! `ScientistBrain`'s states (its `AddStates` set) over [`Nav`]. FollowPath/MoveTowards/Mounted
//! bodies are the `BaseAIBrain` ones (`crate::base_states`).

use rsf_ai::math::{add, distance, V3};

use crate::base_states::{self as base, Common};
use crate::brain::{Bodies, Core};
use crate::design::AiState;
use crate::event::Status;
use crate::nav::{Npc, Speed};
use crate::scientist_move::{dismounted_enter, roam_enter};

#[derive(Debug, Clone, Default)]
pub struct Scientist {
    pub common: Common,
    pub chase: Chase,
    pub combat: Combat,
    pub take_cover: base::Flag,
    pub roam: Roam,
    pub dismounted: base::Flag,
    pub navigate_home: base::Flag,
    pub follow_path: base::FollowPath,
}

#[derive(Debug, Clone, Default)]
pub struct Chase {
    pub error: bool,
    pub next_position_update_time: f32,
}

#[derive(Debug, Clone, Default)]
pub struct Combat {
    pub next_action_time: f32,
    pub start: V3,
}

#[derive(Debug, Clone, Default)]
pub struct Roam {
    pub error: bool,
    pub point: Option<u64>,
    pub base: base::Roam,
}

impl Bodies for Scientist {
    fn has(&self, s: AiState) -> bool {
        use AiState::*;
        matches!(
            s,
            Idle | Roam | Chase | Combat | TakeCover | Cover | Mounted | Dismounted | FollowPath | NavigateHome
                | CombatStationary | MoveTowards | MoveToVector3 | Blinded | KillSelf | MountAPC
        )
    }

    fn aggressive(&self, s: AiState) -> bool {
        matches!(s, AiState::Chase | AiState::Combat | AiState::CombatStationary)
    }

    /// port: ScientistBrain.OnStateChanged
    fn on_state_changed(&mut self, s: AiState, h: &mut dyn Npc) {
        use AiState::*;
        h.set_relaxed(matches!(s, Idle | Roam | Patrol | FollowPath | Cooldown));
    }

    fn enter(&mut self, s: AiState, core: &mut Core, h: &mut dyn Npc) {
        self.common.enter(s);
        let pos = h.position(core.owner).unwrap_or_default();
        match s {
            AiState::Blinded => {
                h.set_ducked(false);
                h.start_gesture(235_662_700);
                let to = h.random_position_around(pos, 1.0, 2.5);
                h.set_destination(to, Speed::Slowest, 0.0);
            }
            AiState::Chase => self.chase = Chase { error: !core.path_finder, next_position_update_time: 0.0 },
            AiState::Combat => {
                self.combat.start = pos;
                face_target(core, h);
            }
            AiState::Cover => cover_enter(core, h),
            AiState::Dismounted => self.dismounted.error = !dismounted_enter(core, h, pos),
            AiState::KillSelf => h.kill(),
            AiState::MountAPC => h.mount_apc(core.memory.entity.get(7)),
            AiState::Mounted => h.stop(),
            AiState::MoveToVector3 | AiState::MoveTowards | AiState::Idle | AiState::CombatStationary => {}
            AiState::Roam => roam_enter(&mut self.roam, core, h, pos),
            AiState::TakeCover => self.take_cover.error = !take_cover_start(core, h, pos),
            AiState::NavigateHome => {
                let home = core.memory.position.get(4).unwrap_or_default();
                self.navigate_home.error = !h.set_destination(home, Speed::Normal, 0.0);
            }
            AiState::FollowPath => self.follow_path.enter(core, h),
            _ => {}
        }
    }

    fn leave(&mut self, s: AiState, core: &mut Core, h: &mut dyn Npc) {
        self.common.leave(s, h.time());
        match s {
            AiState::Blinded => {
                h.clear_facing_override();
                h.cancel_gesture();
            }
            AiState::Chase | AiState::MoveToVector3 => {
                h.stop();
                h.clear_facing_override();
            }
            AiState::Combat => {
                h.set_ducked(false);
                h.clear_facing_override();
            }
            AiState::CombatStationary => h.clear_facing_override(),
            AiState::Cover => {
                h.set_ducked(false);
                h.clear_facing_override();
                if let Some(p) = core.memory.ai_point.get(4) {
                    h.clear_if_used_by(p);
                }
            }
            AiState::Roam => {
                h.stop();
                if let Some(p) = self.roam.point.take() {
                    h.clear_if_used_by(p);
                }
            }
            AiState::TakeCover => {
                h.clear_facing_override();
                if let Some(p) = core.memory.ai_point.get(4) {
                    h.clear_if_used_by(p);
                }
            }
            AiState::MoveTowards | AiState::NavigateHome => h.stop(),
            AiState::FollowPath => {
                h.clear_facing_override();
                h.set_braking(true);
            }
            _ => {}
        }
    }

    fn think(&mut self, s: AiState, delta: f32, core: &mut Core, h: &mut dyn Npc) -> Status {
        if s != AiState::Roam {
            self.common.time_in_state += delta;
        }
        match s {
            AiState::Chase => self.chase_think(core, h),
            AiState::Combat => self.combat_think(core, h),
            AiState::CombatStationary => {
                face_target(core, h);
                Status::Running
            }
            AiState::Cover => cover_think(core, h),
            AiState::MoveToVector3 => {
                let to = core.memory.position.get(7).unwrap_or_default();
                if !h.set_destination(to, Speed::Fast, 0.5) {
                    Status::Error
                } else if !h.moving() {
                    Status::Finished
                } else {
                    Status::Running
                }
            }
            AiState::Roam => {
                if self.roam.error {
                    Status::Error
                } else if h.moving() {
                    Status::Running
                } else {
                    Status::Finished
                }
            }
            AiState::TakeCover => {
                face_cover_from(core, h);
                base::moving_status(self.take_cover.error, h)
            }
            AiState::Dismounted => base::moving_status(self.dismounted.error, h),
            AiState::NavigateHome => base::moving_status(self.navigate_home.error, h),
            AiState::MoveTowards => base::move_towards_think(core, h),
            AiState::FollowPath => self.follow_path.think(delta, core, h),
            _ => Status::Running,
        }
    }
}

/// `brain.Events.Memory.Entity.Get(brain.Events.CurrentInputMemorySlot)`.
pub fn input_target(core: &Core) -> Option<u64> {
    let slot = core.events_of.map_or(-1, |ci| core.design.containers[ci].input_memory_slot);
    core.memory.entity.get(slot)
}

/// port: ScientistBrain+CombatState.FaceTarget
/// Also CombatStationaryState's think (the same body).
fn face_target(core: &Core, h: &mut dyn Npc) {
    match input_target(core) {
        Some(t) => h.set_facing_entity(t),
        None => h.clear_facing_override(),
    }
}

/// port: ScientistBrain+TakeCoverState.FaceCoverFromEntity
fn face_cover_from(core: &Core, h: &mut dyn Npc) {
    if let Some(t) = input_target(core) {
        h.set_facing_entity(t);
    }
}

/// port: ScientistBrain+TakeCoverState.StartMovingToCover
fn take_cover_start(core: &mut Core, h: &mut dyn Npc, pos: V3) -> bool {
    let from = input_target(core);
    let hide_from = match from.and_then(|t| h.position(t)) {
        Some(p) => p,
        None => {
            let d = h.last_attacked_dir();
            add(pos, [d[0] * 30.0, d[1] * 30.0, d[2] * 30.0])
        }
    };
    let Some(zone) = h.information_zone(pos) else { return false };
    let min = if h.seconds_since_attacked() < 2.0 { 2.0 } else { 0.0 };
    let max = h.nav_params().best_cover_point_max_distance;
    let Some(point) = h.best_cover_point(zone, pos, hide_from, min, max) else { return false };
    let at = h.point_position(point);
    if !h.set_destination(at, Speed::Normal, 0.0) {
        return false;
    }
    face_cover_from(core, h);
    core.memory.ai_point.set(Some(point), 4, h.realtime());
    h.set_used_by(point, None);
    true
}

/// port: ScientistBrain+CoverState.StateEnter
fn cover_enter(core: &mut Core, h: &mut dyn Npc) {
    h.set_ducked(true);
    if let Some(p) = core.memory.ai_point.get(4) {
        h.set_used_by(p, None);
    }
    let (heal_below, heal_chance) = (core.heal_below_health_fraction, core.heal_chance);
    let heal = h.health_fraction() <= heal_below && h.range("ScientistBrain+CoverState.StateEnter", 0.0, 1.0) <= heal_chance;
    if !heal {
        return;
    }
    if !h.has_healing_item() {
        return;
    }
    let target = input_target(core);
    let ok = match target {
        None => true,
        Some(t) => {
            let me = h.position(core.owner).unwrap_or_default();
            let them = h.position(t).unwrap_or_default();
            !h.is_los(Some(t)) && distance(me, them) >= 5.0
        }
    };
    if ok {
        h.use_healing_item();
    }
}

/// port: ScientistBrain+CoverState.StateThink
fn cover_think(core: &Core, h: &mut dyn Npc) -> Status {
    let target = input_target(core);
    let ammo = h.ammo_fraction_remaining();
    if ammo == 0.0 || (target.is_some() && !h.is_los(target) && ammo < 0.25) {
        h.attempt_reload();
    }
    if let Some(t) = target {
        h.set_facing_entity(t);
    }
    Status::Running
}

