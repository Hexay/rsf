//! `ScarecrowBrain`'s states (its `AddStates` set: BaseIdle, Chase, Attack, Roam, BaseFlee) over
//! [`Nav`](crate::nav::Nav). Every state's think runs `BasicAIState.StateThink` (TimeInState).

use crate::base_states::{Common, Flee};
use crate::brain::{Bodies, Core};
use crate::design::AiState;
use crate::event::Status;
use crate::math::direction_2d;
use crate::nav::{Npc, Speed};
use crate::scientist::input_target;

#[derive(Debug, Clone, Default)]
pub struct Scarecrow {
    pub common: Common,
    pub attack: Attack,
    pub chase: Chase,
    /// `RoamState.status` is Error.
    pub roam_error: bool,
    pub flee: Flee,
}

#[derive(Debug, Clone, Default)]
pub struct Attack {
    pub original_stopping_distance: f32,
}

#[derive(Debug, Clone, Default)]
pub struct Chase {
    pub throw_delay_time: f32,
    pub use_bean_can: bool,
}

impl Bodies for Scarecrow {
    fn has(&self, s: AiState) -> bool {
        matches!(s, AiState::Idle | AiState::Chase | AiState::Attack | AiState::Roam | AiState::Flee)
    }

    fn aggressive(&self, s: AiState) -> bool {
        matches!(s, AiState::Chase | AiState::Attack)
    }

    fn enter(&mut self, s: AiState, core: &mut Core, h: &mut dyn Npc) {
        match s {
            AiState::Attack => self.attack_enter(core, h),
            AiState::Chase => {
                self.common.enter(s);
                h.set_reserved3(true);
                let site = "ScarecrowBrain+ChaseState.StateEnter";
                self.chase.throw_delay_time = h.time() + h.range(site, 0.2, 0.5);
                self.chase.use_bean_can = h.range_int(site, 0, 100) as f32 <= 20.0;
                if let Some(t) = input_target(core) {
                    let at = h.position(t).unwrap_or_default();
                    h.set_destination(at, Speed::Fast, 0.0);
                }
            }
            AiState::Roam => {
                self.common.enter(s);
                self.roam_error = !roam_enter(core, h);
            }
            AiState::Flee => {
                self.common.enter(s);
                self.flee.enter(core, h);
            }
            _ => self.common.enter(s),
        }
    }

    fn leave(&mut self, s: AiState, _core: &mut Core, h: &mut dyn Npc) {
        self.common.leave(s, h.time());
        match s {
            AiState::Attack => {
                h.set_reserved3(false);
                h.set_stopping_distance(self.attack.original_stopping_distance);
                h.clear_facing_override();
                h.stop();
                h.stop_attacking();
            }
            AiState::Chase => {
                h.set_reserved3(false);
                h.stop();
            }
            AiState::Roam | AiState::Flee => h.stop(),
            _ => {}
        }
    }

    fn think(&mut self, s: AiState, delta: f32, core: &mut Core, h: &mut dyn Npc) -> Status {
        self.common.time_in_state += delta;
        match s {
            AiState::Attack => attack_think(core, h),
            AiState::Chase => self.chase_think(core, h),
            AiState::Roam if self.roam_error => Status::Error,
            AiState::Roam => {
                if h.moving() {
                    Status::Running
                } else {
                    Status::Finished
                }
            }
            AiState::Flee => self.flee.think(core, h),
            _ => Status::Running,
        }
    }
}

impl Scarecrow {
    /// port: ScarecrowBrain+AttackState.StateEnter
    fn attack_enter(&mut self, core: &Core, h: &mut dyn Npc) {
        h.set_reserved3(true);
        self.attack.original_stopping_distance = h.stopping_distance();
        h.set_stopping_distance(1.0);
        self.common.enter(AiState::Attack);
        let Some(t) = input_target(core) else { return };
        let (me, at) = (h.position(core.owner).unwrap_or_default(), h.position(t).unwrap_or_default());
        h.set_facing_direction(direction_2d(at, me));
        if h.can_attack(t) {
            h.start_attacking(t);
        }
        h.set_destination(at, Speed::Fast, 0.0);
    }

    /// port: ScarecrowBrain+ChaseState.StateThink
    fn chase_think(&mut self, core: &Core, h: &mut dyn Npc) -> Status {
        let Some(t) = input_target(core) else {
            h.stop();
            return Status::Error;
        };
        if self.chase.use_bean_can
            && h.time() >= self.chase.throw_delay_time
            && h.beancans_allowed()
            && h.try_use_thrown_weapon(t, 10.0)
        {
            h.stop();
            return Status::Running;
        }
        if h.aiming() {
            return Status::Running;
        }
        let at = h.position(t).unwrap_or_default();
        if !h.set_destination(at, Speed::Fast, 0.25) {
            Status::Error
        } else if !h.moving() {
            Status::Finished
        } else {
            Status::Running
        }
    }
}

/// port: ScarecrowBrain+AttackState.StateThink
fn attack_think(core: &Core, h: &mut dyn Npc) -> Status {
    let Some(t) = input_target(core) else {
        h.clear_facing_override();
        h.stop_attacking();
        return Status::Finished;
    };
    if h.ignore_safe_zone_players() && h.combat(t).is_some_and(|c| c.is_player) && h.in_safe_zone(t) {
        return Status::Error;
    }
    let at = h.position(t).unwrap_or_default();
    if !h.set_destination(at, Speed::Fast, 0.2) {
        return Status::Error;
    }
    let me = h.position(core.owner).unwrap_or_default();
    h.set_facing_direction(direction_2d(at, me));
    if h.can_attack(t) {
        h.start_attacking(t);
    } else {
        h.stop_attacking();
    }
    Status::Running
}

/// port: ScarecrowBrain+RoamState.StateEnter
/// The anchor is `Memory.Position[4]` (home); false = `StateStatus.Error`.
fn roam_enter(core: &Core, h: &mut dyn Npc) -> bool {
    if !core.path_finder {
        return false;
    }
    let home = core.memory.position.get(4).unwrap_or_default();
    let max = h.nav_params().best_roam_point_max_distance;
    let to = if h.roam_around_home_point() {
        h.best_roam_position(home, home, 1.0, max, true)
    } else {
        let me = h.position(core.owner).unwrap_or_default();
        h.best_roam_position(me, home, 10.0, max, false)
    };
    h.set_destination(to, Speed::Slow, 0.0)
}
