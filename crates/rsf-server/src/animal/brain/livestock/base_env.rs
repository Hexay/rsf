//! `BaseStateEnv` for the livestock host: the generic Gen2 base states the livestock overrides call.

use rsf_ai::animal::chase::{self, Flee, MoveToTarget};
use rsf_ai::animal::env::AnimalEnv;
use rsf_ai::fsm::Status;
use rsf_ai::livestock_fsm::{BaseStateEnv, Hit};
use rsf_ai::math::V3;
use rsf_ai::montage::Clip;

use super::host::Ls;

impl BaseStateEnv for Ls {
    fn move_to_target_enter(&mut self, m: &MoveToTarget, dest: &mut dyn FnMut(&mut Self) -> Option<V3>) -> Status {
        m.enter_to(self, dest)
    }
    fn move_to_target_update(&mut self, m: &MoveToTarget, dest: &mut dyn FnMut(&mut Self) -> Option<V3>) -> Status {
        m.update_to(self, dest)
    }
    fn move_to_target_exit(&mut self, m: &MoveToTarget) {
        m.exit(self);
    }
    fn flee_enter(&mut self, flee: &mut Flee) -> Status {
        flee.enter(self)
    }
    fn flee_update(&mut self, flee: &mut Flee, _dt: f32) -> Status {
        flee.update(self)
    }
    fn flee_exit(&mut self, flee: &mut Flee) {
        flee.exit(self);
    }
    fn flee_move_away_from_target(&mut self, flee: &mut Flee) -> Status {
        flee.move_away(self)
    }
    fn flee_direction(&mut self, _flee: &mut Flee, pos_ns: V3, target: V3) -> V3 {
        chase::flee_direction(pos_ns, target)
    }
    /// `State_PlayAnimation`: no face-target on the livestock ones; the montage pauses the agent.
    fn play_animation_enter(&mut self, clip: Option<&Clip>) -> Status {
        self.anim = clip.map(|c| AnimalEnv::play_montage(self, c, 1.0, true));
        Status::NONE
    }
    fn play_animation_update(&mut self, _dt: f32) -> Status {
        match self.anim {
            None => Status::FAILURE,
            Some(a) if !AnimalEnv::montage_playing(&mut self.h, a) => Status::SUCCESS,
            Some(_) => Status::NONE,
        }
    }
    fn play_animation_rm_enter(&mut self, clip: Option<&Clip>) -> Status {
        self.anim = clip.map(|c| AnimalEnv::play_root_motion(self, c));
        Status::NONE
    }
    fn hurt_should_stagger(&mut self, hit: Option<&Hit>) -> bool {
        let Some(hit) = hit else { return false };
        let ratio = self.b.as_ref().map_or(0.5, |b| b.react.stagger_ratio);
        let (w, e) = (self.world(), self.entity);
        // the hook runs before the damage: health is vanilla's pre-hit value
        let health = w.get::<crate::combat::hurt::Combat>(e).map_or(0.0, |c| c.health);
        rsf_ai::fsm::states::react::should_stagger(ratio, health, crate::combat::health_port::max_health(w, e), hit.damage_total)
    }
    /// `PlayServerAdditive`: `CL_PlayAdditiveMontage` with `Animator.StringToHash(clip.name)`.
    fn play_server_additive(&mut self, clip: &Clip) {
        self.h.sends.push(("CL_PlayAdditiveMontage", super::super::env::anim_hash(&clip.name).to_le_bytes().to_vec()));
    }
}
