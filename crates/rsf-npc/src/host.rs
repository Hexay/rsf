//! What the decision layer asks the engine: clock, Random, entity facts, the owner's
//! `IAIAttack` side and its senses. The server answers from the world, the vector harness from
//! the recorded callees.

use rsf_ai::math::V3;

/// `BaseCombatEntity` / `BasePlayer` facts an event reads off a remembered entity.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Combat {
    pub last_attacked_time: f32,
    pub last_attacker: Option<u64>,
    pub last_dealt_damage_time: f32,
    pub last_dealt_damage_to: Option<u64>,
    pub health: f32,
    pub health_fraction: f32,
    /// `BasePlayer` (NPCs included).
    pub is_player: bool,
    pub is_dead: bool,
}

pub trait Host {
    /// `Time.time`.
    fn time(&self) -> f32;
    /// `Time.realtimeSinceStartup`.
    fn realtime(&self) -> f32;
    /// `UnityEngine.Random.Range(min, max)` drawn at `site` (vanilla's `Type.Method`).
    fn range(&mut self, site: &'static str, min: f32, max: f32) -> f32;
    /// `UnityEngine.Random.Range(int, int)`.
    fn range_int(&mut self, site: &'static str, min: i32, max: i32) -> i32;
    /// `AI.think`.
    fn ai_think(&self) -> bool {
        true
    }

    /// `transform.position` of a live entity.
    fn position(&mut self, id: u64) -> Option<V3>;
    /// `as BaseCombatEntity`: None when the entity is gone or not combat.
    fn combat(&mut self, id: u64) -> Option<Combat>;
    /// `gameObject.layer`.
    fn layer(&mut self, id: u64) -> i32;
    /// `NPCPlayer.IsReloading` (None: not an NPCPlayer).
    fn is_reloading(&mut self, id: u64) -> Option<bool>;
    /// `IAIMounted.IsMounted` (None: not an IAIMounted).
    fn is_mounted(&mut self, id: u64) -> Option<bool>;

    /// `Owner is IAIAttack`; the four below answer None when it is not.
    fn owner_attacks(&self) -> bool;
    fn ammo_fraction(&mut self) -> Option<f32>;
    fn best_target(&mut self) -> Option<Option<u64>>;
    fn is_target_in_range(&mut self, target: u64) -> Option<bool>;
    fn attack_tick(&mut self, delta: f32, target: Option<u64>, los: bool);
    /// `IAIHungerAbove` / `IAITirednessAbove` on the owner (pets only).
    fn hunger_above(&mut self, _value: f32) -> Option<bool> {
        None
    }
    fn tiredness_above(&mut self, _value: f32) -> Option<bool> {
        None
    }

    /// `AIBrainSenses.Update` (each think, before the state).
    fn senses_update(&mut self);
    /// `AIBrainSenses` queries.
    fn nearest_player(&mut self, range: f32) -> Option<u64>;
    fn nearest_threat(&mut self, range: f32) -> Option<u64>;
    fn nearest_target(&mut self, range: f32) -> Option<u64>;
    fn is_los(&mut self, id: Option<u64>) -> bool;
    fn time_since_threat(&mut self) -> f32;
    fn target_lost_range(&self) -> f32;
    fn ignore_safe_zone_players(&self) -> bool;
    /// `BasePlayer.InSafeZone` (a player).
    fn in_safe_zone(&mut self, id: u64) -> bool;
    /// `BaseAIBrain.Blinded`.
    fn blinded(&mut self) -> bool;
}
