//! The predator FSMs' outside triggers: `Hurt`, `OnDied` and the wolf pack calls, over
//! [`HurtEnv`] (the hit being handled) and the graph's handles.

use super::croc::CrocHandles;
use super::tiger::TigerHandles;
use super::wolf::WolfHandles;
use super::{Kind, Leaf};
use crate::fsm::states::movers::HIT_DURING_CHARGE;
use crate::fsm::{Fsm, Host, TransId};

/// What `Hurt` reads about the hit it is handed, and the owner calls it makes.
pub trait HurtEnv {
    /// `Time.timeAsDouble`.
    fn now(&self) -> f64;
    /// `GetComponent<SenseComponent>().CanTarget(hitInfo.Initiator)`.
    fn can_target_initiator(&mut self) -> bool;
    /// `hitInfo.Initiator.IsNonNpcPlayer()`.
    fn initiator_is_non_npc_player(&mut self) -> bool;
    /// `Random.value`, drawn at `site`.
    fn value(&mut self, site: &'static str) -> f32;
    /// `GetComponent<RootMotionPlayer>().PlayServerAdditive(hurt.WeakHitAdditive)`.
    fn play_hurt_additive(&mut self);
    /// `GetComponent<BlackboardComponent>().Add(key)`.
    fn blackboard_add(&mut self, key: &'static str);
    /// `hurt.ShouldStagger(baseEntity, hitInfo)` (`fsm::states::react`).
    fn should_stagger(&mut self) -> bool;
}

/// port: Rust.Ai.Gen2.Wolf2FSM.Hurt
pub fn wolf_hurt<H: Host<State = Kind, Leaf = Leaf>>(f: &mut Fsm<H>, h: &WolfHandles, env: &mut impl HurtEnv, hit: H::Payload) {
    if env.can_target_initiator() && (env.initiator_is_non_npc_player() || env.value("Wolf2FSM.Hurt") <= 0.5) {
        f.trigger(env.now(), h.hurt, Some(hit));
        if f.current != Some(h.hurt_state) && f.current != Some(h.dead) {
            f.force_tick();
        }
    }
}

/// port: Rust.Ai.Gen2.Wolf2FSM.Intimidate
/// `payload` = `new FSMPayload { entity = target }`.
pub fn wolf_intimidate<H: Host<State = Kind, Leaf = Leaf>>(f: &mut Fsm<H>, h: &WolfHandles, now: f64, payload: H::Payload) {
    f.trigger(now, h.ally_hurt_nearby, Some(payload));
}

/// port: Rust.Ai.Gen2.Wolf2FSM.Howl
pub fn wolf_howl<H: Host<State = Kind, Leaf = Leaf>>(f: &mut Fsm<H>, h: &WolfHandles, now: f64, payload: H::Payload) {
    f.trigger(now, h.howl, Some(payload));
}

/// port: Rust.Ai.Gen2.Wolf2FSM.Bark
pub fn wolf_bark<H: Host<State = Kind, Leaf = Leaf>>(f: &mut Fsm<H>, h: &WolfHandles, now: f64, payload: H::Payload) {
    f.trigger(now, h.bark, Some(payload));
}

/// port: Rust.Ai.Gen2.TigerFSM.Hurt
/// (its `roar` comparison never holds: that state is not in the graph.)
pub fn tiger_hurt<H: Host<State = Kind, Leaf = Leaf>>(f: &mut Fsm<H>, h: &TigerHandles, env: &mut impl HurtEnv, hit: H::Payload) {
    if !env.can_target_initiator() {
        return;
    }
    env.play_hurt_additive();
    if [h.charge, h.attack, h.attack_unreachable].iter().any(|&s| f.current == Some(s)) {
        env.blackboard_add(HIT_DURING_CHARGE);
    }
    let now = env.now();
    f.trigger(now, h.hurt, Some(hit.clone()));
    if env.should_stagger() {
        f.trigger(now, h.stagger, Some(hit));
        if f.current != Some(h.hurt_state) && f.current != Some(h.dead) {
            f.force_tick();
        }
    }
}

/// port: Rust.Ai.Gen2.CrocodileFSM.Hurt
/// (its `approach` comparison never holds: that state is not in the graph.)
pub fn croc_hurt<H: Host<State = Kind, Leaf = Leaf>>(f: &mut Fsm<H>, h: &CrocHandles, env: &mut impl HurtEnv, hit: H::Payload) {
    if !env.can_target_initiator() {
        return;
    }
    env.play_hurt_additive();
    f.trigger(env.now(), h.hurt, Some(hit));
    if [h.approach_food, h.bring_food, h.intimidate].iter().any(|&s| f.current == Some(s)) {
        f.force_tick();
    }
}

/// port: Rust.Ai.Gen2.Wolf2FSM.OnDied
/// port: Rust.Ai.Gen2.TigerFSM.OnDied
/// port: Rust.Ai.Gen2.CrocodileFSM.OnDied
/// port: Rust.Ai.Gen2.JellyfishFSM.OnDied
/// port: Rust.Ai.Gen2.SeaTurtleFSM.OnDied
/// `DeathTrans.Trigger(hitInfo)`; false = the entity is not killed here.
pub fn on_died<H: Host>(f: &mut Fsm<H>, death: TransId, now: f64, hit: H::Payload) -> bool {
    f.trigger(now, death, Some(hit));
    false
}
