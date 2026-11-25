//! The wolf/tiger/croc hunt leaves: rsf-ai's `AnimalEnv` (the animal host's, as is: animal_env_to.rs) and
//! [`HuntEnv`] on [`Predator`]. Food writes queue as [`FoodWrite`]s.

use rsf_ai::agent::DestParams;
use rsf_ai::animal::env::Gait;
use rsf_ai::fsm::guards;
use rsf_ai::fsm::states::StateEnv;
use rsf_ai::fsm::states::attack::CombatEnv;
use rsf_ai::fsm::states::hunt_env::{FoodKind, HuntEnv};
use rsf_ai::math::V3;
use rsf_ai::sense::lock::LockHandle;

use super::predator::Predator;

/// A write `State_EatFood.OnStateUpdate` makes into a food entity. Vanilla makes them inline; the
/// tick queues them and lands them with the [`super::predator::AllyWrite`]s (same reasoning). Its
/// read-backs: the `item.amount <= 0` check right after the assignment reads the [`super::predator_env::Known`]
/// snapshot the assignment also updates; `IsDead()` after `Hurt` is a TODO(exact) (`corpse_hurt`).
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum FoodWrite {
    /// `baseCorpse.Hurt(amount)` (`Hurt(Mathf.Abs(amount), DamageType.Generic)`).
    CorpseHurt { id: u64, amount: f32 },
    /// `droppedItem.item.amount = n`.
    ItemAmount { id: u64, n: i32 },
    /// `droppedItem.item.MarkDirty()`.
    ItemDirty { id: u64 },
    /// `droppedItem.DestroyItem(); droppedItem.Kill()`.
    /// TODO(exact): vanilla's Kill runs its hooks (OnEntityKill, children) before the state's own
    /// `ClearTarget`; landing after the tick shows them the brain's post-tick target.
    DestroyItem { id: u64 },
}

super::animal_env_to::animal_env_to_host!(Predator, host);

impl Predator {
    fn agent(&mut self) -> Option<&mut rsf_ai::agent::Agent> {
        self.host.parts.agent.as_mut()
    }

    fn known_mut(&mut self, id: u64) -> Option<&mut super::predator_env::Known> {
        self.known.iter_mut().find(|k| k.facts.id == id)
    }
}

impl HuntEnv for Predator {
    fn try_set_target(&mut self, id: u64) -> bool {
        StateEnv::try_set_target(self, id)
    }

    /// `Senses.FindFood` over the tick's world (an invoke's body has none: TODO(exact), no food).
    fn find_food(&mut self) -> Option<u64> {
        let (Some(world), Some(ai)) = (self.world.as_ref(), self.ai.as_ref()) else { return None };
        let sight = super::sight::ServerSight { me: Some(self.me), ..super::sight::ServerSight::new(world, ai) };
        let mut env = super::detect::ServerDetect { sight, agent: self.host.parts.agent.as_ref(), nav: None };
        let detect = &self.host.parts.detect;
        super::hazards::with_read(world, |m| detect.find_food(&mut env, &m.food)).flatten()
    }

    fn ignore_food(&mut self, id: u64) {
        self.host.parts.detect.ignore_food(id);
    }

    fn entity_position(&mut self, id: u64) -> V3 {
        StateEnv::position(self, id)
    }

    /// `BaseEntity.WaterFactor()` (shore_drift.rs's: the ocean, no water volumes) over the tick's world.
    fn water_factor(&mut self, id: u64) -> f32 {
        let Some(world) = self.world.as_ref() else { return 0.0 };
        world.resource::<crate::entity::NetIndex>().0.get(&crate::entity::NetId(id)).map_or(0.0, |&e| crate::vehicle::shore_drift::water_factor(world, e))
    }

    fn can_reach(&mut self, p: V3) -> bool {
        rsf_ai::fsm::states::predator::PredatorEnv::can_reach(self, p, false)
    }

    fn blackboard_add(&mut self, key: &'static str) {
        CombatEnv::blackboard_add(self, key);
    }

    fn blackboard_remove(&mut self, key: &'static str) {
        self.blackboard.remove(key);
    }

    fn set_deceleration(&mut self, v: f32) {
        if let Some(a) = self.agent() {
            a.set_deceleration(v);
        }
    }

    fn reset_deceleration(&mut self) {
        if let Some(a) = self.agent() {
            a.reset_deceleration();
        }
    }

    fn set_gait(&mut self, gait: Gait) {
        if let Some(a) = self.agent() {
            a.set_gait(gait);
        }
    }

    fn set_current_deviation(&mut self, v: f32) {
        if let Some(a) = self.agent() {
            a.set_deviation(v);
        }
    }

    fn set_agent_speed(&mut self, v: f32) {
        rsf_ai::fsm::states::predator::PredatorEnv::set_agent_speed(self, v);
    }

    fn reset_swim_depth(&mut self) {
        if let Some(a) = self.agent() {
            a.ext.desired_swim_depth = a.p.desired_swim_depth;
        }
    }

    fn set_destination_swim(&mut self, p: V3, auto_braking: bool, gait: Gait, swim_depth: f32) -> bool {
        rsf_ai::animal::env::AnimalEnv::set_destination(&mut self.host, p, auto_braking, DestParams { gait: Some(gait), swim_depth: Some(swim_depth), ..DestParams::default() })
    }

    /// `timeToForgetSightings`; `Reset()` = the prefab's.
    fn set_forget_sightings(&mut self, v: Option<f32>) {
        let s = &mut self.host.parts;
        s.senses.forget_after = v.unwrap_or(s.prefab.senses.forget_after);
    }

    fn food_kind(&mut self, id: u64) -> FoodKind {
        self.known(id).and_then(|k| k.food).unwrap_or(FoodKind::Other)
    }

    // TODO(exact): `IsDead()` reads the hurt back inline: it needs Hurt's whole pipeline (protection, OnAttacked) in the tick
    fn corpse_hurt(&mut self, id: u64, amount: f32) -> bool {
        self.food_writes.push(FoodWrite::CorpseHurt { id, amount });
        false
    }

    fn item_amount(&mut self, id: u64) -> i32 {
        self.known(id).map_or(0, |k| k.item_amount)
    }

    fn set_item_amount(&mut self, id: u64, n: i32) {
        if let Some(k) = self.known_mut(id) {
            k.item_amount = n;
        }
        self.food_writes.push(FoodWrite::ItemAmount { id, n });
    }

    fn destroy_dropped_item(&mut self, id: u64) {
        self.food_writes.push(FoodWrite::DestroyItem { id });
    }

    fn mark_item_dirty(&mut self, id: u64) {
        self.food_writes.push(FoodWrite::ItemDirty { id });
    }

    fn right(&mut self) -> V3 {
        CombatEnv::owner_right(self)
    }

    // TODO(exact): TerrainTexturing.GetCoarseVectorToShore; the host holds no shore map
    fn coarse_vector_to_shore(&mut self, _p: V3) -> (V3, f32) {
        ([0.0; 3], 0.0)
    }

    // TODO(exact): TerrainMeta.HeightMap.GetHeight; the host holds no height map
    fn terrain_height(&mut self, p: V3) -> f32 {
        p[1]
    }

    fn player_mounted(&mut self, id: u64) -> Option<bool> {
        self.known(id).and_then(|k| k.mounted)
    }

    fn last_valid_path(&mut self) -> Vec<V3> {
        self.host.parts.agent.as_ref().map_or_else(Vec::new, |a| a.last_valid_path.clone())
    }

    /// port: BaseEntity.CanSee(Vector3,Vector3) — `GamePhysics.LineOfSight(from, to, 1218519041, this)`
    /// over the lend's physics (no padding: game_overloads_port `line_of_sight`).
    #[crate::probe::hit]
    fn can_see(&mut self, from: V3, to: V3) -> bool {
        let p = |v: V3| rsf_physics::v3(v[0], v[1], v[2]);
        let ignore = Some(crate::entity::colliders::owner(crate::entity::NetId(self.net_id)));
        self.physics.as_ref().is_some_and(|ph| ph.game().line_of_sight(p(from), p(to), crate::entity::guards::VISIBLE_MASK, 0.0, 0.0, ignore))
    }

    fn lock_target(&mut self) -> Option<LockHandle> {
        Some(self.host.parts.senses.lock_current_target())
    }

    fn unlock_target(&mut self, h: &mut Option<LockHandle>) {
        self.host.parts.senses.unlock_target(h);
    }

    fn target_is_near_fire(&mut self) -> bool {
        guards::target_is_near_fire(&mut self.host, false)
    }
}
