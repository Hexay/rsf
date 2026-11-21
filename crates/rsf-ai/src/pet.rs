//! `BasePet`'s budgeted movement queue and `BaseCombatEntity`'s noise clock.

use std::collections::VecDeque;

/// `BasePet.movementupdatebudgetms` (default 1).
pub const MOVEMENT_UPDATE_BUDGET_MS: f32 = 1.0;

pub trait PetQueueEnv {
    /// `Time.realtimeSinceStartup`.
    fn realtime(&mut self) -> f32;
    /// A queued pet still alive (`basePet != null`).
    fn exists(&mut self, pet: u64) -> bool;
    /// `DoBudgetedMoveUpdate()`, then `inQueue = false`.
    fn do_budgeted_move_update(&mut self, pet: u64);
}

/// port: BasePet.ProcessMovementQueue
pub fn process_movement_queue(env: &mut impl PetQueueEnv, queue: &mut VecDeque<u64>, budget_ms: f32) {
    let start = env.realtime();
    let budget = budget_ms / 1000.0;
    while !queue.is_empty() && f64::from(env.realtime()) < f64::from(start) + f64::from(budget) {
        let Some(p) = queue.pop_front() else { break };
        if env.exists(p) {
            env.do_budgeted_move_update(p);
        }
    }
}

/// port: BaseCombatEntity.get_TimeSinceLastNoise
pub fn time_since_last_noise(time: f32, last_noise_time: f32) -> f32 {
    time - last_noise_time
}
