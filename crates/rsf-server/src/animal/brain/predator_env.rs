//! The shared state bodies' leaves for a predator graph: rsf-ai's [`StateEnv`] and [`AnimEnv`] on
//! [`Predator`], over the animal host's own (env.rs).

use rsf_ai::agent::{DestParams, Gait};
use rsf_ai::animal::env::AnimalEnv;
use rsf_ai::fsm::states::{AnimEnv, AnimHandle, StateEnv};
use rsf_ai::math::V3;
use rsf_ai::montage::Clip;
use rsf_ai::senses::Facts;

use super::predator::Predator;

impl Predator {
    fn facts(&self, id: u64) -> Option<&Facts> {
        self.host.target.iter().chain(&self.known).find(|f| f.id == id)
    }

    fn clip(&self, h: AnimHandle) -> Option<&rsf_ai::montage::Montage> {
        self.host.parts.clips.get(h as usize).map(|c| &c.m)
    }
}

impl StateEnv for Predator {
    fn try_set_target(&mut self, id: u64) -> bool {
        // `TrySetTarget(BaseEntity newTarget, bool bypassCooldown = true)`
        let (facts, now) = (self.facts(id).cloned(), self.host.now);
        self.host.parts.senses.try_set_target(facts.as_ref(), true, now)
    }

    fn find_target(&mut self) -> Option<u64> {
        AnimalEnv::find_target(&mut self.host)
    }

    fn find_target_position(&mut self) -> Option<V3> {
        AnimalEnv::find_target_position(&mut self.host)
    }

    // TODO(exact): an entity the tick holds no facts of (every caller passes the found target)
    fn position(&self, id: u64) -> V3 {
        self.facts(id).map_or([0.0; 3], |f| f.position)
    }

    fn owner_position(&self) -> V3 {
        self.host.parts.agent.as_ref().map_or(self.host.pose.0, |a| a.position)
    }

    fn set_owner_rotation(&mut self, q: [f32; 4]) {
        AnimalEnv::set_rotation(&mut self.host, q);
    }

    fn range(&mut self, site: &'static str, min: f32, max: f32) -> f32 {
        self.host.draw_range(site, min, max)
    }

    fn value(&mut self, site: &'static str) -> f32 {
        self.host.draw_value(site)
    }

    fn agent_reset_path(&mut self) {
        self.host.reset_path();
    }

    // every predator owner has an agent; without one the line counts as blocked, as a failed
    // `SetDestination` fails the caller
    fn agent_raycast(&mut self, p: V3) -> bool {
        let (Some(a), Some(nav)) = (self.host.parts.agent.as_ref(), self.host.nav.as_ref()) else { return true };
        a.raycast_hits(nav, p)
    }

    fn agent_set_destination(&mut self, p: V3, auto_braking: bool, speed: Option<Gait>, deviation: Option<f32>) -> bool {
        self.host.set_destination(p, auto_braking, DestParams { gait: speed, deviation, ..DestParams::default() })
    }

    fn agent_set_speed_ratio(&mut self, ratio: f32, min: Gait, max: Gait, offset: i32) {
        if let Some(a) = &mut self.host.parts.agent {
            a.set_speed_ratio_offset(ratio, min, max, offset);
        }
    }

    fn invoke(&mut self, action: &'static str, delay: f32) {
        self.invokes.push((action, self.host.now + f64::from(delay)));
    }

    fn cancel_invoke(&mut self, action: &'static str) {
        self.invokes.retain(|(a, _)| *a != action);
    }

    // `AI.logIssues` (default false) only writes the console
    fn log_issues(&self) -> bool {
        false
    }

    fn log_error(&mut self, _msg: String) {}
}

impl AnimEnv for Predator {
    /// `PlayServerAndTakeFromPool(clip)` (speed 1, pausing the agent); the clip's length from the
    /// prefab's records. TODO(exact): a `RootMotionData`'s root motion (the body stays put).
    fn play(&mut self, clip: Option<&str>) -> Option<AnimHandle> {
        let name = clip?;
        // every clip a predator state names sits in its InitShared record (ai-gen2-init writes each length)
        let length = self.host.parts.prefab.clip_length(name).unwrap_or(0.0);
        Some(self.host.play_montage(&Clip { name: name.to_owned(), length }, 1.0, true))
    }

    fn is_playing(&self, h: AnimHandle) -> bool {
        self.clip(h).is_some_and(|m| m.playing)
    }

    fn anim_length(&self, h: AnimHandle) -> f32 {
        self.clip(h).map_or(0.0, |m| m.length)
    }

    fn elapsed(&self, h: AnimHandle) -> f32 {
        self.clip(h).map_or(0.0, |m| m.elapsed)
    }

    fn stop(&mut self, h: &mut Option<AnimHandle>, interrupt: bool) {
        if let Some(id) = h.take() {
            self.host.stop_montage(id, interrupt);
        }
    }
}
