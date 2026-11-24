//! The croc and predator state bodies' leaves: rsf-ai's [`CrocEnv`] and [`PredatorEnv`] on
//! [`Predator`] (the shared ones: predator_env.rs).

use rsf_ai::fsm::guards::GuardEnv;
use rsf_ai::fsm::states::croc::CrocEnv;
use rsf_ai::fsm::states::predator::PredatorEnv;
use rsf_ai::vision::status::WaterInfo;

use super::predator::{AllyWrite, Invoke, Predator};
use super::predator_env::Effect;

impl CrocEnv for Predator {
    fn agent_is_swimming(&self) -> bool {
        GuardEnv::agent_is_swimming(&self.host)
    }

    fn agent_can_swim(&self) -> bool {
        GuardEnv::agent_can_swim(&self.host)
    }

    fn set_acceleration(&mut self, a: f32) {
        if let Some(ag) = &mut self.host.parts.agent {
            ag.set_acceleration_field(a);
        }
    }

    /// `Owner.healthFraction`.
    fn owner_health_fraction(&self) -> f32 {
        self.host.health
    }

    fn last_attacked_time(&self) -> f32 {
        self.host.last_attacked
    }

    fn time(&self) -> f32 {
        self.host.now as f32
    }

    fn remaining_distance(&self) -> f32 {
        self.host.parts.agent.as_ref().map_or(0.0, |a| a.remaining_distance())
    }

    fn sprinting(&self, player: u64) -> bool {
        self.known(player).is_some_and(|k| k.sprinting)
    }

    // TODO(exact): VisibilityStatus.isInWaterCached / lastWaterInfo (the 1 s water cache); only State_CrocCharge reads it
    fn water_cached(&mut self, _id: u64) -> Option<WaterInfo> {
        None
    }

    /// `Agent.desiredSwimDepth.DefaultValue`: the prefab's.
    fn desired_swim_depth_default(&self) -> f32 {
        self.host.parts.agent.as_ref().map_or(0.0, |a| a.p.desired_swim_depth)
    }

    fn set_desired_swim_depth(&mut self, d: f32) {
        if let Some(a) = &mut self.host.parts.agent {
            a.ext.desired_swim_depth = d;
        }
    }
}

impl PredatorEnv for Predator {
    /// `Agent.speed = s` (`_desiredSpeed`; `AI.useUnityNavmesh` is off on the server).
    fn set_agent_speed(&mut self, s: f32) {
        if let Some(a) = &mut self.host.parts.agent {
            a.desired = s;
        }
    }

    fn set_deceleration(&mut self, d: f32) {
        if let Some(a) = &mut self.host.parts.agent {
            a.set_deceleration(d);
        }
    }

    fn ducked(&self, player: u64) -> bool {
        self.known(player).is_some_and(|k| k.ducked)
    }

    fn estimated_speed(&self, player: u64) -> f32 {
        self.known(player).map_or(0.0, |k| k.estimated_speed)
    }

    // TODO(exact): an entity the tick holds no facts of, as `position` (the caller passes the found combat target)
    fn base_protection(&self, id: u64, damage_type: i32) -> f32 {
        self.known(id).and_then(|k| k.protection.get(damage_type as usize).copied()).unwrap_or(0.0)
    }

    fn target_health(&self, id: u64) -> f32 {
        self.known(id).map_or(0.0, |k| k.health)
    }

    /// Only `State_DeadlyAttack.DoDamage` (an invoke) sends one, after its `OnAttacked`.
    fn client_rpc(&mut self, name: &'static str) {
        self.effects.push(Effect::Rpc { name });
    }

    // `AI.logIssues` only: the console
    fn log_warning(&mut self, _msg: String) {}

    fn initial_allies(&mut self) -> Vec<u64> {
        self.initial_allies.clone()
    }

    fn ally_blackboard_add(&mut self, ally: u64, key: &'static str) {
        self.ally_writes.push(AllyWrite::Blackboard { ally, key });
    }

    fn ally_call(&mut self, ally: u64, action: &'static str, target: u64, delay: Option<f32>) {
        let w = AllyWrite::Call { ally, action, target };
        match delay {
            None => self.ally_writes.push(w),
            Some(d) => self.invokes.push(Invoke { action, due: self.host.now + f64::from(d), ally: Some(w) }),
        }
    }

    fn can_reach(&mut self, p: [f32; 3], update_last_valid_path: bool) -> bool {
        match (&mut self.host.parts.agent, &self.host.nav) {
            (Some(a), Some(nav)) => a.can_reach(nav, p, update_last_valid_path),
            _ => false,
        }
    }

    /// `Animation.length`: the clip's InitShared record.
    fn clip_length(&self, clip: Option<&str>) -> f32 {
        // every named clip has a record: see predator_env.rs `AnimEnv::play`
        clip.and_then(|c| self.host.parts.prefab.clip_length(c)).unwrap_or(0.0)
    }
}
