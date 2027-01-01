//! The shared state bodies' leaves for a predator graph: rsf-ai's [`StateEnv`], [`AnimEnv`] and
//! [`CombatEnv`] on [`Predator`], over the animal host's own (env.rs).

use rsf_ai::agent::{DestParams, Gait};
use rsf_ai::animal::env::AnimalEnv;
use rsf_ai::fsm::states::attack::CombatEnv;
use rsf_ai::fsm::states::{AnimEnv, AnimHandle, StateEnv};
use rsf_ai::math::{self, V3};
use rsf_ai::montage::Clip;
use rsf_ai::senses::Facts;
use rsf_ai::vision::Status as Seen;

use super::predator::{InvokeOp, Predator};

/// An entity a body may ask about, as the world showed it when the call began.
#[derive(Debug, Clone, Default)]
pub(crate) struct Known {
    pub facts: Facts,
    /// `is BaseCombatEntity`.
    pub combat: bool,
    /// A player's `estimatedVelocity`.
    pub velocity: V3,
    /// A player's `inferedVelocity`.
    pub infered_velocity: V3,
    /// A player's mount's `ProtectsFromAnimals`; None: not mounted.
    pub mount_protects: Option<bool>,
    /// `Owner.Distance(entity)`: from the closest point of the owner's bounds.
    pub distance: f32,
    /// A player's `modelState.sprinting`, `modelState.ducked` and `estimatedSpeed`.
    pub sprinting: bool,
    pub ducked: bool,
    pub estimated_speed: f32,
    /// A combat entity's `baseProtection.amounts` (by `DamageType`) and `health`.
    pub protection: Vec<f32>,
    pub health: f32,
    /// A food entity's kind and a `DroppedItem`'s `item.amount` (updated by the tick's own writes).
    pub food: Option<rsf_ai::fsm::states::hunt_env::FoodKind>,
    pub item_amount: i32,
    /// A player's `isMounted`; None = not a player.
    pub mounted: Option<bool>,
    /// A combat entity's `healthFraction`.
    pub health_fraction: f32,
    /// An ally's own `Senses.FindTarget` found one, as its brain last left it.
    pub has_target: bool,
    /// A player's `IsOnGround()`.
    pub on_ground: bool,
    /// A non-NPC player's `eyes.BodyForward()`, else its `transform.forward` (Trans_IsInTargetViewCone).
    pub view_forward: V3,
    /// A player's `IsWounded()`.
    pub wounded: bool,
}

/// A world write from an invoked `DoDamage` (`Owner.Invoke(DoDamageAction, delay)`, so vanilla
/// runs it in InvokeHandler.LateUpdate, not the FSM tick). The invoke's caller applies them, in
/// order, right after that `DoDamage` returns; nothing later in a `DoDamage` reads what they change.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Effect {
    /// `baseCombatEntity.OnAttacked(damage, DamageType, Owner, ignoreShield: false)`.
    /// `rotation`: the owner's `transform.rotation` at the call (the shield test's `forward`).
    Attacked { target: u64, damage: f32, damage_type: i32, rotation: [f32; 4] },
    /// `player.DoPush(force)`.
    Push { player: u64, force: V3 },
    /// `Owner.ClientRPC(RpcTarget.NetworkGroup(name))`, after the `OnAttacked` before it.
    Rpc { name: &'static str },
    /// `buildingBlock.Kill(DestroyMode.Gib)`.
    KillGib { entity: bevy_ecs::entity::Entity },
}

impl Predator {
    pub(super) fn known(&self, id: u64) -> Option<&Known> {
        self.known.iter().find(|k| k.facts.id == id)
    }

    pub(super) fn facts(&self, id: u64) -> Option<&Facts> {
        self.host.target.iter().filter(|f| f.id == id).chain(self.known(id).map(|k| &k.facts)).next()
    }

    /// `Owner.transform.rotation`.
    pub(super) fn owner_rotation(&self) -> [f32; 4] {
        self.host.parts.agent.as_ref().map_or(self.host.pose.1, |a| a.rotation)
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
        self.host.draw_range(super::host::site_name(site), min, max)
    }

    fn value(&mut self, site: &'static str) -> f32 {
        self.host.draw_value(super::host::site_name(site))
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
        self.queue_invoke(InvokeOp::Add { action, state: self.state, delay });
    }

    fn cancel_invoke(&mut self, action: &'static str) {
        self.queue_invoke(InvokeOp::Cancel { action, state: self.state });
    }

    // `AI.logIssues` (default false) only writes the console
    fn log_issues(&self) -> bool {
        false
    }

    fn log_error(&mut self, _msg: String) {}
}

impl CombatEnv for Predator {
    fn now(&self) -> f64 {
        self.host.now
    }

    fn default_interpolation_delay(&self) -> f32 {
        self.interp_delay
    }

    fn owner_forward(&self) -> V3 {
        math::rotate(self.owner_rotation(), [0.0, 0.0, 1.0])
    }

    fn owner_right(&self) -> V3 {
        math::rotate(self.owner_rotation(), [1.0, 0.0, 0.0])
    }

    fn is_combat_entity(&self, id: u64) -> bool {
        self.known(id).is_some_and(|k| k.combat)
    }

    fn non_npc_player(&self, id: u64) -> bool {
        self.facts(id).is_some_and(Facts::non_npc_player)
    }

    /// `OnAttacked` inline in a tick (State_AttackUnreachable.SetPhase); an invoke's lands after it.
    fn on_attacked(&mut self, target: u64, damage: f32, damage_type: i32) {
        let x = Effect::Attacked { target, damage, damage_type, rotation: Predator::owner_rotation(self) };
        if self.world.is_some() {
            self.inline(target, |w, e| super::predator_tick::land_effect(w, e, x));
        } else {
            self.effects.push(x);
        }
    }

    fn estimated_velocity(&self, player: u64) -> V3 {
        self.known(player).map_or([0.0; 3], |k| k.velocity)
    }

    /// `DoPush` inline in a tick (State_AttackUnreachable.SetPhase, right after its `OnAttacked`);
    /// an invoke's lands after it.
    fn do_push(&mut self, player: u64, force: V3) {
        let x = Effect::Push { player, force };
        if self.world.is_some() {
            self.inline(player, |w, e| super::predator_tick::land_effect(w, e, x));
        } else {
            self.effects.push(x);
        }
    }

    /// `Senses.GetVisibilityStatus(entity, out status)`: `CanTarget`, then the awareness entry.
    fn visibility_status(&mut self, id: u64) -> Option<Seen> {
        let (facts, now) = (self.facts(id).cloned(), self.host.now);
        if !self.host.parts.senses.can_target(facts.as_ref(), now) {
            return None;
        }
        self.host.parts.sight.memory.get(id).cloned()
    }

    /// `RootMotionPlayer.Track(target, speed, null)`: inline, a current `rmData` play's
    /// `PlayServerState.Track` turns the owner (`Time.deltaTime`).
    fn track(&mut self, at: V3, speed: f32) {
        let h = &mut self.host;
        let Some(i) = h.parts.current else { return };
        let Some(s) = h.parts.clips[i].rm.as_deref_mut().filter(|s| s.rm.is_some()) else { return };
        let (pos, rot) = h.parts.agent.as_ref().map_or(h.pose, |a| (a.position, a.rotation));
        let q = rsf_ai::agent::rotation::store_rotation(s.track(pos, at, rot, speed, h.dt));
        match &mut h.parts.agent {
            Some(a) => a.rotation = q,
            None => h.pose.1 = q,
        }
    }

    // TODO(exact): an entity the tick holds no facts of, as `position`
    fn owner_distance(&self, id: u64) -> f32 {
        self.known(id).map_or(f32::MAX, |k| k.distance)
    }

    fn health(&self) -> f32 {
        self.health
    }

    fn max_health(&self) -> f32 {
        self.max_health
    }

    /// `Blackboard.Add(value, duration = 30f)`, inline as vanilla's.
    fn blackboard_add(&mut self, key: &str) {
        self.blackboard.add(self.host.now as f32, key, rsf_ai::blackboard::FACT_DURATION);
    }
}

impl AnimEnv for Predator {
    /// `PlayServerAndTakeFromPool(clip)` (speed 1, pausing the agent); the clip's length from the
    /// prefab's records.
    fn play(&mut self, clip: Option<&str>) -> Option<AnimHandle> {
        let name = clip?;
        // every clip a predator state names sits in its InitShared record (ai-gen2-init writes each length)
        let length = self.host.parts.prefab.clip_length(name).unwrap_or(0.0);
        Some(self.host.play_montage(&Clip { name: name.to_owned(), length }, 1.0, true))
    }

    /// The asset's in-place clip from the prefab's records, its curves from truth gen2.json; the
    /// host's montage tick moves the owner along them.
    fn play_rm(&mut self, rm: Option<&str>) -> Option<AnimHandle> {
        let name = rm?;
        let p = &self.host.parts.prefab;
        let data = p.curves.data(name, p.root_motion_clip(name));
        Some(self.host.play_root_motion_data(data))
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
