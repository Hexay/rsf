//! The predator-only `Trans_*` guards: rsf-ai's [`GuardEnv`] on [`Predator`], each leaf the
//! animal host's (guard_env.rs) unless the predator host holds the state behind it (its blackboard,
//! initial allies and the tick's [`super::predator_env::Known`] facts).

use rsf_ai::blackboard::Blackboard;
use rsf_ai::fsm::guards::{self, GuardEnv};
use rsf_ai::fsm::states::StateEnv;
use rsf_ai::fsm::states::attack::CombatEnv;
use rsf_ai::math::V3;
use rsf_ai::predator::Leaf;
use rsf_ai::senses::Stance;
use rsf_ai::vision::Status;

use super::predator::Predator;

/// `Trans_InitialAlliesNotFighting.minAllyHealthFraction`'s default.
const MIN_ALLY_HEALTH_FRACTION: f32 = 0.3;

impl Predator {
    /// A predator-only leaf (the animal ones run as the animal host's: predator.rs `animal_leaf`).
    pub(super) fn predator_guard(&mut self, leaf: &Leaf) -> bool {
        match *leaf {
            Leaf::SeesFood => guards::sees_food(self),
            Leaf::TargetIsNearFire { only_close } => guards::target_is_near_fire(self, only_close),
            Leaf::HasBlackboardBool { key } => guards::has_blackboard_bool(self, key),
            Leaf::BlackboardCounterGte { key, min } => guards::blackboard_counter_gte(self, key, min),
            Leaf::CrocHasStraightPathToTarget => guards::croc_has_straight_path_to_target(self),
            Leaf::TargetInFront { angle } => guards::target_in_front(self, angle),
            Leaf::InitialAlliesNotFighting => guards::initial_allies_not_fighting(self, MIN_ALLY_HEALTH_FRACTION),
            Leaf::IsWatchedByTarget { min_time, require_aiming, wants_watched } => guards::is_watched_by_target(self, min_time, require_aiming, wants_watched),
            Leaf::IsTargetDown => guards::is_target_down(self),
            Leaf::IsSwimming => guards::is_swimming(self),
            Leaf::IsTargetTooFarFromWater { max } => guards::is_target_too_far_from_water(self, max),
            Leaf::TooFarFromWater { max } => guards::too_far_from_water(self, max),
            Leaf::IsTargetProtectedByMount => guards::is_target_protected_by_mount(self),
            Leaf::IsInTargetViewCone { angle } => {
                let target = GuardEnv::find_target(self).and_then(|t| self.known(t)).map(|k| (k.facts.position, k.view_forward));
                rsf_ai::sense::growl::is_in_target_view_cone(self.host.transform_position, target, angle)
            }
            // TODO(exact): unported guards: TargetInRange's prediction (tiger),
            // IsTargetOnNavmesh_Slow, and SwimmingNPCFSM's NoPlayerConnectionsInRange / RecentlyHurt / LoudNoiseNearby
            _ => false,
        }
    }
}

impl GuardEnv for Predator {
    fn find_target(&mut self) -> Option<u64> {
        GuardEnv::find_target(&mut self.host)
    }

    fn find_target_position(&mut self) -> Option<V3> {
        GuardEnv::find_target_position(&mut self.host)
    }

    fn visibility_status(&mut self, id: u64) -> Option<Status> {
        CombatEnv::visibility_status(self, id)
    }

    fn is_in_water_cached(&mut self, id: u64) -> bool {
        GuardEnv::is_in_water_cached(&mut self.host, id)
    }

    fn stance_toward(&mut self, id: u64) -> Stance {
        GuardEnv::stance_toward(&mut self.host, id)
    }

    fn non_npc_player(&self, id: u64) -> bool {
        CombatEnv::non_npc_player(self, id)
    }

    fn position(&self, id: u64) -> V3 {
        StateEnv::position(self, id)
    }

    fn owner_position(&self) -> V3 {
        StateEnv::owner_position(self)
    }

    fn owner_forward(&self) -> V3 {
        CombatEnv::owner_forward(self)
    }

    fn in_safe_zone(&self, id: u64) -> bool {
        self.facts(id).is_some_and(|f| f.in_safe_zone)
    }

    fn owner_in_safe_zone(&self) -> bool {
        GuardEnv::owner_in_safe_zone(&self.host)
    }

    /// `NpcNoiseManager.HasPlayerSpokenNear(owner, player)` over the tick's world. An invoke's body
    /// has none, and reads no guard (rsf-ai dispatch.rs `invoked`).
    fn has_player_spoken_near(&self, player: u64) -> bool {
        let Some(world) = self.world.as_ref() else { return false };
        let Some(me) = world.get::<crate::entity::Networkable>(self.me).map(|n| n.id.0) else { return false };
        super::hazards::with_read(world, |m| m.noise.has_player_spoken_near(&mut super::hazards::WorldHazards(world), me, player, 16.0)).unwrap_or(false)
    }

    /// `Senses.FindFire` over the tick's world (see `has_player_spoken_near`).
    fn find_fire(&mut self) -> Option<u64> {
        let (Some(world), Some(ai)) = (self.world.as_ref(), self.ai.as_ref()) else { return None };
        let sight = super::sight::ServerSight { me: Some(self.me), ..super::sight::ServerSight::new(world, ai) };
        let mut env = super::detect::ServerDetect { sight, agent: self.host.parts.agent.as_ref(), nav: None };
        self.host.parts.detect.find_fire(&mut env)
    }

    fn find_food(&mut self) -> Option<u64> {
        rsf_ai::fsm::states::hunt_env::HuntEnv::find_food(self)
    }

    // TODO(exact): TerrainTexturing.GetCoarseDistanceToShore
    fn coarse_distance_to_shore(&self, p: V3) -> f32 {
        GuardEnv::coarse_distance_to_shore(&self.host, p)
    }

    // TODO(exact): BaseMountable.ProtectsFromAnimals of the player's mount
    fn mount_protects_from_animals(&self, player: u64) -> Option<bool> {
        GuardEnv::mount_protects_from_animals(&self.host, player)
    }

    fn is_wounded(&self, player: u64) -> bool {
        self.known(player).is_some_and(|k| k.wounded)
    }

    fn agent_can_swim(&self) -> bool {
        GuardEnv::agent_can_swim(&self.host)
    }

    fn agent_is_swimming(&self) -> bool {
        GuardEnv::agent_is_swimming(&self.host)
    }

    fn water_depth(&self, p: V3) -> f32 {
        GuardEnv::water_depth(&self.host, p)
    }

    // TODO(exact): an entity the tick holds no facts of (callers pass initial allies, which the tick knows)
    fn health_fraction(&self, id: u64) -> Option<f32> {
        self.known(id).filter(|k| k.combat).map(|k| k.health_fraction)
    }

    fn owner_health_fraction(&self) -> Option<f32> {
        GuardEnv::owner_health_fraction(&self.host)
    }

    fn initial_allies(&mut self) -> Vec<u64> {
        self.initial_allies_now()
    }

    /// The ally's `Senses.FindTarget(out _)` over the tick's world, inline: an untargetable target
    /// is cleared and forgotten in the ally's senses (host.rs `find_target`).
    fn ally_has_target(&mut self, ally: u64) -> bool {
        let (Some(world), Some(ai)) = (self.world.as_mut(), self.ai.as_ref()) else { return self.known(ally).is_some_and(|k| k.has_target) };
        super::predator_tick::ally_find_target(world, ai, ally, self.host.now)
    }

    fn agent_has_straight_path_to(&mut self, p: V3) -> bool {
        GuardEnv::agent_has_straight_path_to(&mut self.host, p)
    }

    fn agent_raycast(&mut self, p: V3) -> bool {
        StateEnv::agent_raycast(self, p)
    }

    fn agent_can_reach(&mut self, p: V3) -> bool {
        GuardEnv::agent_can_reach(&mut self.host, p)
    }

    fn blackboard(&self) -> &Blackboard {
        &self.blackboard
    }
}
