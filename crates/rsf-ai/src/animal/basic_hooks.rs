//! `BasicAnimalFsm`'s `Hurt` and `SetCombatMovement`, and `Boar`'s members.

use super::chase::MoveToTarget;
use super::env::Gait;
use crate::fsm::{Fsm, Host, StateId, TransId};

/// port: Rust.Ai.Gen2.BasicAnimalFsm.SetCombatMovement
/// `state` = the `State_AnimalChase` (chase or attack).
pub fn set_combat_movement(state: &mut MoveToTarget, gait: Gait, stopping_distance: f32) {
    state.gait = gait;
    state.stop_at_destination = false;
    state.stopping_distance = stopping_distance;
    state.succeed_at_destination = false;
}

/// port: Rust.Ai.Gen2.BasicAnimalFsm.Hurt
/// `can_target_initiator` = `Senses.CanTarget(hitInfo.Initiator)`; `attacked` = its `AttackedTrans`.
pub fn hurt<H: Host>(fsm: &mut Fsm<H>, now: f64, can_target_initiator: bool, attacked: TransId, dead: StateId) {
    if can_target_initiator {
        fsm.trigger(now, attacked, None);
        if fsm.current != Some(dead) {
            fsm.force_tick();
        }
    }
}

/// port: Rust.Ai.Gen2.Boar.Categorize
pub fn boar_categorize() -> &'static str {
    "Boar"
}
