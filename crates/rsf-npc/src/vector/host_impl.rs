//! [`Host`] over the [`Oracle`]: node fields for entity facts, recorded callees for every engine
//! leaf (vanilla's `Type.Method` and parameter names; the owner's `IAIAttack` class picks them).

use rsf_ai::math::V3;
use serde_json::Value;

use super::oracle::{Oracle, UNRECORDED};
use super::value::{f, opt_id};
use crate::host::{Combat, Host};
use crate::nav::Speed;

pub(super) fn unrecorded(what: &str) -> ! {
    std::panic::panic_any(format!("{UNRECORDED}{what}"))
}

pub(super) fn speed_val(s: Speed) -> Value {
    Value::from(s as i32)
}

impl Oracle<'_> {
    pub(super) fn this_f(&self, k: &str) -> f32 {
        self.this_v(k).map_or(0.0, f)
    }

    pub(super) fn this_b(&self, k: &str) -> bool {
        self.this_v(k).and_then(Value::as_bool).unwrap_or(false)
    }

    fn ret_id(v: &Value) -> Option<u64> {
        v.as_u64()
    }

    /// The name a `overrides = true` probe recorded: the first of `names` the vector called.
    pub(super) fn pick(&self, names: &[&'static str]) -> &'static str {
        names.iter().copied().find(|n| self.v.calls.iter().any(|c| c.f == *n)).unwrap_or(names[0])
    }

    /// The owner's `IAIAttack` method: `HumanNPC.<m>` or `ScarecrowNPC.<m>`.
    fn attack_fn(&self, human: &'static str, scarecrow: &'static str) -> &'static str {
        if self.scarecrow { scarecrow } else { human }
    }
}

impl Host for Oracle<'_> {
    fn time(&self) -> f32 {
        self.v.pre.time().unwrap_or_else(|| unrecorded("clock"))
    }

    /// Unity's wall clock when recorded (`rrt`), else the det frame clock.
    fn realtime(&self) -> f32 {
        let rrt = self.v.pre.rrt.as_ref().and_then(rsf_vectors::format::f32_of);
        rrt.or_else(|| self.v.pre.realtime()).unwrap_or_else(|| unrecorded("clock"))
    }

    fn range(&mut self, _site: &'static str, min: f32, max: f32) -> f32 {
        self.rng.range(min, max)
    }

    fn range_int(&mut self, _site: &'static str, min: i32, max: i32) -> i32 {
        self.rng.range_int(min, max)
    }

    fn position(&mut self, id: u64) -> Option<V3> {
        self.position_of(id)
    }

    fn combat(&mut self, id: u64) -> Option<Combat> {
        let n = self.node(id)?;
        let g = |k: &str| n.v.get(k).map_or(0.0, f);
        let id_of = |k: &str| n.v.get(k).and_then(Value::as_u64);
        Some(Combat {
            last_attacked_time: g("lastAttackedTime"),
            last_attacker: id_of("lastAttacker"),
            last_dealt_damage_time: g("lastDealtDamageTime"),
            last_dealt_damage_to: id_of("lastDealtDamageTo"),
            health: g("_health"),
            health_fraction: g("healthFraction"),
            is_player: n.v.get("playerFlags").is_some_and(|x| !x.is_null()),
            is_dead: n.v.get("lifestate").and_then(Value::as_i64) == Some(1),
        })
    }

    fn layer(&mut self, _id: u64) -> i32 {
        unrecorded("gameObject.layer")
    }

    fn is_reloading(&mut self, id: u64) -> Option<bool> {
        self.leaf("NPCPlayer.IsReloading", Some(id), &[]).as_bool()
    }

    fn is_mounted(&mut self, _id: u64) -> Option<bool> {
        unrecorded("IAIMounted.IsMounted")
    }

    fn owner_attacks(&self) -> bool {
        true
    }

    fn ammo_fraction(&mut self) -> Option<f32> {
        let name = self.attack_fn("HumanNPC.GetAmmoFraction", "ScarecrowNPC.GetAmmoFraction");
        Some(f(&self.leaf(name, Some(self.owner), &[])))
    }

    fn best_target(&mut self) -> Option<Option<u64>> {
        let name = self.attack_fn("HumanNPC.GetBestTarget", "ScarecrowNPC.GetBestTarget");
        Some(Self::ret_id(&self.leaf(name, Some(self.owner), &[])))
    }

    fn is_target_in_range(&mut self, target: u64) -> Option<bool> {
        let name = self.attack_fn("HumanNPC.IsTargetInRange", "ScarecrowNPC.IsTargetInRange");
        self.leaf(name, Some(self.owner), &[("entity", Value::from(target))]).as_bool()
    }

    fn attack_tick(&mut self, delta: f32, target: Option<u64>, los: bool) {
        let args = [("delta", Oracle::f_arg(delta)), ("target", opt_id(target)), ("targetIsLOS", Value::from(los))];
        let name = self.attack_fn("HumanNPC.AttackTick", "ScarecrowNPC.AttackTick");
        self.leaf(name, Some(self.owner), &args);
    }

    fn senses_update(&mut self) {
        self.act("AIBrainSenses.Update", &[]);
    }

    fn nearest_player(&mut self, range: f32) -> Option<u64> {
        Self::ret_id(&self.leaf("AIBrainSenses.GetNearestPlayer", Some(self.owner), &[("rangeFraction", Oracle::f_arg(range))]))
    }

    fn nearest_threat(&mut self, range: f32) -> Option<u64> {
        Self::ret_id(&self.leaf("AIBrainSenses.GetNearestThreat", Some(self.owner), &[("rangeFraction", Oracle::f_arg(range))]))
    }

    fn nearest_target(&mut self, range: f32) -> Option<u64> {
        Self::ret_id(&self.leaf("AIBrainSenses.GetNearestTarget", Some(self.owner), &[("rangeFraction", Oracle::f_arg(range))]))
    }

    fn is_los(&mut self, id: Option<u64>) -> bool {
        self.leaf("Rust.Ai.SimpleAIMemory.IsLOS", None, &[("ent", opt_id(id))]).as_bool().unwrap_or(false)
    }

    fn time_since_threat(&mut self) -> f32 {
        self.realtime() - self.this_f("Brain.Senses.LastThreatTimestamp")
    }

    fn target_lost_range(&self) -> f32 {
        self.this_f("Brain.Senses.TargetLostRange")
    }

    fn ignore_safe_zone_players(&self) -> bool {
        self.this_b("Brain.Senses.ignoreSafeZonePlayers")
    }

    fn in_safe_zone(&mut self, id: u64) -> bool {
        self.leaf("BasePlayer.InSafeZone", Some(id), &[]).as_bool().unwrap_or(false)
    }

    fn blinded(&mut self) -> bool {
        self.time() < self.this_f("Brain.unblindTime")
    }
}
