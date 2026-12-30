//! `CompoundBowWeapon`'s serialized string numbers.

use serde_json::Value;

use super::projectile::f;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BowString {
    pub hold_duration_max: f32,
    pub bonus_damage: f32,
    pub bonus_distance: f32,
    pub bonus_velocity: f32,
    pub movement_penalty_ramp_up_time: f32,
    pub condition_loss_per_second_held: f32,
    pub condition_loss_held_delay: f32,
}

pub fn bow_string(v: &Value, chain: &[String]) -> Option<BowString> {
    chain.iter().any(|c| c == "CompoundBowWeapon").then(|| BowString {
        hold_duration_max: f(v, "stringHoldDurationMax", 3.0),
        bonus_damage: f(v, "stringBonusDamage", 1.0),
        bonus_distance: f(v, "stringBonusDistance", 0.5),
        bonus_velocity: f(v, "stringBonusVelocity", 1.0),
        movement_penalty_ramp_up_time: f(v, "movementPenaltyRampUpTime", 0.5),
        condition_loss_per_second_held: f(v, "conditionLossPerSecondHeld", 1.0),
        condition_loss_held_delay: f(v, "conditionLossHeldDelay", 3.0),
    })
}
