//! The predator graphs' `Hurt(hitInfo)` overrides and `OnDied` (caller: hurt.rs).

use rsf_ai::fsm::states::react::Hit;
use rsf_ai::predator::hurt::{HurtEnv, croc_hurt, wolf_hurt};

use super::predator::{Graph, Payload};

/// What `Wolf2FSM.Hurt` reads of the hit `BaseNPC2.Hurt` handles.
pub(super) struct HurtFacts<'a> {
    pub now: f64,
    /// `SenseComponent.CanTarget(hitInfo.Initiator)`.
    pub can_target: bool,
    pub non_npc_player: bool,
    pub draw: &'a mut dyn FnMut() -> f32,
    /// `PlayServerAdditive(hurt.WeakHitAdditive)` was called: the caller sends it.
    pub additive: bool,
}

impl HurtEnv for HurtFacts<'_> {
    fn now(&self) -> f64 {
        self.now
    }
    fn can_target_initiator(&mut self) -> bool {
        self.can_target
    }
    fn initiator_is_non_npc_player(&mut self) -> bool {
        self.non_npc_player
    }
    fn value(&mut self, _site: &'static str) -> f32 {
        (self.draw)()
    }
    fn play_hurt_additive(&mut self) {
        self.additive = true;
    }
    // Wolf2FSM.Hurt and CrocodileFSM.Hurt call neither (TigerFSM does)
    fn blackboard_add(&mut self, _key: &'static str) {}
    fn should_stagger(&mut self) -> bool {
        false
    }
}

/// `Wolf2FSM.Hurt(hitInfo)` / `CrocodileFSM.Hurt(hitInfo)`; the sea graphs don't override `Hurt`.
pub(super) fn hurt(g: &mut Graph, env: &mut HurtFacts, hit: Hit) {
    let payload = Payload { hit: Some(hit), entity: None };
    if let Some(h) = &g.wolf {
        wolf_hurt(&mut g.fsm, h, env, payload);
    } else if let Some(h) = &g.croc {
        croc_hurt(&mut g.fsm, h, env, payload);
    }
}

/// `Wolf2FSM` / `JellyfishFSM` / `SeaTurtleFSM.OnDied(hitInfo)`: `DeathTrans` with the hit; the
/// entity is kept.
pub(super) fn on_died(g: &mut Graph, now: f64, hit: Hit) {
    rsf_ai::predator::hurt::on_died(&mut g.fsm, g.death, now, Payload { hit: Some(hit), entity: None });
}
