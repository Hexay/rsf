//! The rsf-ai `predator` graphs on an animal brain (`Wolf2FSM`, `CrocodileFSM`, `JellyfishFSM`, `SeaTurtleFSM`)
//! over [`Predator`], the animal host seen through the predator kinds, and their outside
//! triggers. The sea graphs' env: predator_swim.rs.

use rsf_ai::fsm::states::react::Hit;
use rsf_ai::fsm::{self, Fsm, StateId, Status, TransId};
use rsf_ai::predator::croc::{self, CrocHandles};
use rsf_ai::predator::hurt::{HurtEnv, croc_hurt, wolf_hurt};
use rsf_ai::predator::wolf::{self, WolfHandles};
use rsf_ai::predator::bodies::Bodies;
use rsf_ai::predator::dispatch::BodyEnv;
use rsf_ai::predator::{Kind, Leaf, sea};
use rsf_ai::prefab::{Prefab, Sea};

use super::Host;

pub(crate) struct Graph {
    pub fsm: Fsm<Predator>,
    pub death: TransId,
    pub dead: StateId,
    /// `Wolf2FSM`'s handles: its `Hurt` override.
    pub wolf: Option<WolfHandles>,
    /// `CrocodileFSM`'s handles: its `Hurt` override.
    pub croc: Option<CrocHandles>,
    /// The owner's `BlackboardComponent` (lent to [`Predator`] for a tick).
    pub blackboard: rsf_ai::blackboard::Blackboard,
    /// The states' bodies (lent to [`Predator`] for a tick, like the blackboard).
    pub bodies: Bodies,
    /// The owner's invokes waiting (predator_invoke.rs).
    pub pending: Vec<Pending>,
    /// `Host::state_pause` between ticks.
    pub state_pause: bool,
    /// The state `InitShared` sets first (`rsf_ai::predator::start`).
    pub first: StateId,
}

/// A write a body makes into another predator's brain. Vanilla makes them inline:
/// `item.GetComponent<BlackboardComponent>().Add(key)` (State_Bark/State_Howl.OnStateEnter) and
/// `Wolf2FSM.Intimidate/Bark/Howl` → `Trans_Triggerable.Trigger`, which only sets `Triggered` and
/// `Parameter`. Only the ally's own FSM tick reads either (the writer's guards read an ally's senses
/// target and health, not these), so the tick queues them and [`apply_ally`] lands them as soon as
/// its brain is put back, before any other brain ticks: every read sees what vanilla's would.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum AllyWrite {
    Blackboard { ally: u64, key: &'static str },
    /// `Wolf2FSM.<action>(target)`: Intimidate, Bark or Howl.
    Call { ally: u64, action: &'static str, target: u64 },
}

/// An `Owner.Invoke` / `Owner.CancelInvoke` a body made, in call order. `state` = the body's index
/// in [`Graph::bodies`]: a named action's delegate (`DoDamageAction`) is its state's field.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum InvokeOp {
    Add { action: &'static str, state: usize, delay: f32 },
    /// `Owner.Invoke(() => otherWolf.<call>(target), delay)`: each closure is its own delegate, so
    /// no `CancelInvoke(action)` matches it.
    Closure { call: AllyWrite, delay: f32 },
    Cancel { action: &'static str, state: usize },
    /// The clip player's `InvokeRepeating` (true) / `CancelInvoke` (false) of `PlayServerTick`.
    Montage(bool),
}

/// An invoke on [`Graph::pending`]: without lockstep, every invoke with its due time; under
/// lockstep (the `InvokeHandler` keeps the time), a closure's call by its `seq`.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Pending {
    pub action: &'static str,
    pub state: usize,
    pub due: f64,
    pub call: Option<AllyWrite>,
    pub seq: u32,
}

/// `FSMPayload`: a `Trans_Triggerable_HitInfo`'s hit, or the entity an ally call passes.
#[derive(Debug, Clone, Default)]
pub(crate) struct Payload {
    pub hit: Option<Hit>,
    pub entity: Option<u64>,
}

/// The animal brain's host answering a predator graph (its state leaves: predator_env.rs).
pub(crate) struct Predator {
    pub host: Host,
    /// The invokes and cancels the bodies made, landed with the brain back (predator_invoke.rs).
    pub invokes: Vec<InvokeOp>,
    /// The body running: its index in `bodies` ([`InvokeOp`]).
    pub state: usize,
    /// What the tick knows of the entities a body may ask about (the target, a payload's entity).
    pub known: Vec<super::predator_env::Known>,
    /// The world writes an invoked `DoDamage` makes, applied after its call (predator_env.rs).
    pub effects: Vec<super::predator_env::Effect>,
    /// Writes into allies' brains, in order ([`AllyWrite`]).
    pub ally_writes: Vec<AllyWrite>,
    /// [`Graph::blackboard`], taken out for the tick.
    pub blackboard: rsf_ai::blackboard::Blackboard,
    /// [`Graph::bodies`], taken out for the tick.
    pub bodies: Bodies,
    /// The allies `GetInitialAllies` drops (invalid or dead) as the call began. No write inside a
    /// tick kills one (`DoDamage` is an invoke), so each call drops these, as vanilla's would.
    pub gone_allies: Vec<u64>,
    /// `AI.defaultInterpolationDelay`.
    pub interp_delay: f32,
    /// The owner's `health` and `MaxHealth()` (`host.health` is `healthFraction`).
    pub health: f32,
    pub max_health: f32,
    /// The world's physics (two `Arc`s), for the agent's ground traces (predator_ground.rs).
    pub physics: Option<crate::physics::Physics>,
    /// The brain's entity and its net id (the `BaseEntity` a physics query ignores).
    pub me: bevy_ecs::entity::Entity,
    pub net_id: u64,
    /// The whole world and the brains' `Ai`, moved in for an FSM tick (predator_inline.rs); None
    /// in an invoke, whose world writes land after it.
    pub world: Option<bevy_ecs::world::World>,
    pub ai: Option<super::Ai>,
}

/// Whether `p`'s FSM is a predator graph (`Wolf2FSM.InitShared`, `JellyfishFSM.InitShared` …).
pub(super) fn is_predator(p: &Prefab) -> bool {
    p.wolf.is_some() || p.croc.is_some() || p.sea.is_some()
}

/// The class's `InitShared` graph, if it is a predator's; its `SetState`/`SetFsmActive` run at the
/// first tick, as the animal graphs' do (predator_tick.rs).
pub(super) fn build(p: &Prefab) -> Option<Graph> {
    let graph = |fsm: Fsm<Predator>, bodies, death, dead, first| Graph { fsm, death, dead, first, wolf: None, croc: None, blackboard: Default::default(), bodies, pending: Vec::new(), state_pause: false };
    if let Some(w) = &p.wolf {
        let (fsm, h) = wolf::build::<Predator>(w);
        let bodies = bodies_of(&fsm, |n| p.states.get(&w.record_name(n)));
        return Some(Graph { wolf: Some(h), ..graph(fsm, bodies, h.death, h.dead, h.wait) });
    }
    if let Some(c) = &p.croc {
        let (fsm, h) = croc::build::<Predator>(c);
        let bodies = bodies_of(&fsm, |n| p.states.get(n));
        return Some(Graph { croc: Some(h), ..graph(fsm, bodies, h.death, h.dead, h.wait) });
    }
    let (fsm, h) = match p.sea? {
        Sea::Jellyfish => sea::build_jellyfish::<Predator>(),
        Sea::SeaTurtle => sea::build_sea_turtle::<Predator>(),
    };
    let bodies = bodies_of(&fsm, |n| p.states.get(n));
    Some(graph(fsm, bodies, h.death, h.dead, h.spawning))
}

fn bodies_of<'a>(fsm: &'a Fsm<Predator>, rec: impl Fn(&str) -> Option<&'a rsf_ai::life::record::Rec>) -> Bodies {
    Bodies::build(fsm.states.iter().map(|s| (s.name.as_str(), &s.data)), rec)
}

/// Lands `w` on the ally's graph `g` ([`AllyWrite`]).
pub(super) fn apply_ally(g: &mut Graph, now: f64, w: &AllyWrite) {
    match *w {
        AllyWrite::Blackboard { key, .. } => g.blackboard.add(now as f32, key, rsf_ai::blackboard::FACT_DURATION),
        AllyWrite::Call { action, target, .. } => {
            // TODO(exact): a non-wolf ally: vanilla's `GetComponent<Wolf2FSM>()` is null and the call throws
            let Some(h) = &g.wolf else { return };
            let p = Payload { hit: None, entity: Some(target) };
            match action {
                "Intimidate" => rsf_ai::predator::hurt::wolf_intimidate(&mut g.fsm, h, now, p),
                "Bark" => rsf_ai::predator::hurt::wolf_bark(&mut g.fsm, h, now, p),
                "Howl" => rsf_ai::predator::hurt::wolf_howl(&mut g.fsm, h, now, p),
                _ => unreachable!("PredatorEnv.ally_call names Intimidate, Bark or Howl"),
            }
        }
    }
}

/// The animal guard of the same class (none of the wolf graph's `TargetInRange`s predicts).
fn animal_leaf(l: &Leaf) -> Option<rsf_ai::animal::Leaf> {
    use rsf_ai::animal::Leaf as A;
    Some(match *l {
        Leaf::IsNavmeshReady => A::IsNavmeshReady,
        Leaf::HasTarget => A::HasTarget,
        Leaf::IsInWater { min_depth } => A::IsInWater { min_depth },
        Leaf::IsTargetInWater => A::IsTargetInWater,
        Leaf::TargetIsInSafeZone => A::TargetIsInSafeZone,
        Leaf::TargetInRange { range, predict: 0.0 } => A::TargetInRange { range, offset: [0.0; 3] },
        Leaf::HasStraightPathToTarget => A::HasStraightPathToTarget,
        Leaf::CanReachTarget => A::CanReachTarget,
        Leaf::IsHealthBelow { fraction } => A::IsHealthBelow { fraction },
        _ => return None,
    })
}

impl fsm::Host for Predator {
    type State = Kind;
    type Leaf = Leaf;
    type Payload = Payload;

    fn now(&self) -> f64 {
        self.host.now
    }

    fn value(&mut self, site: &'static str) -> f32 {
        <Host as fsm::Host>::value(&mut self.host, site)
    }

    fn should_refresh_fast(&mut self) -> bool {
        <Host as fsm::Host>::should_refresh_fast(&mut self.host)
    }

    fn set_state_begin(&mut self, name: &str) {
        self.host.entry_begin(name);
    }

    fn set_state_end(&mut self) {
        self.host.entry_end();
    }

    fn enter(&mut self, name: &str, s: &mut Kind, p: &Payload) -> Status {
        self.with_body(name, |b, e| b.enter(e, name, s, p.hit.as_ref(), p.entity))
    }

    fn update(&mut self, name: &str, s: &mut Kind, dt: f32) -> Status {
        self.with_body(name, |b, e| b.update(e, name, s, dt))
    }

    fn exit(&mut self, name: &str, s: &mut Kind) {
        self.with_body(name, |b, e| b.exit(e, name, s));
    }

    fn eval(&mut self, leaf: &mut Leaf, _p: &mut Payload) -> bool {
        if let Some(b) = self.sea_guard(leaf) {
            return b;
        }
        match animal_leaf(leaf) {
            Some(mut a) => self.host.guard(&mut a),
            None => self.predator_guard(leaf),
        }
    }

    fn leaf_class(leaf: &Leaf) -> &'static str {
        leaf.class()
    }
}

impl Predator {
    /// `f` over the bodies (taken out for the call) with [`Predator::state`] set to `name`'s.
    pub(super) fn with_body<R>(&mut self, name: &str, f: impl FnOnce(&mut Bodies, &mut Self) -> R) -> R {
        let mut b = std::mem::take(&mut self.bodies);
        if let Some(i) = b.by_name.iter().position(|(n, _)| n == name) {
            self.state = i;
        }
        let r = f(&mut b, self);
        self.bodies = b;
        r
    }

    /// `Senses.GetInitialAllies`: its drops land on the senses' allies.
    pub(super) fn initial_allies_now(&mut self) -> Vec<u64> {
        let mut out = Vec::new();
        let (gone, sight) = (&self.gone_allies, &mut self.host.parts.sight);
        sight.allies.initial(|id| !gone.contains(&id), sight.params.max_refresh, &mut out);
        out
    }
}

/// The owner's blackboard, inline as vanilla's (only this brain reads it in its tick).
impl BodyEnv for Predator {
    fn blackboard_clear(&mut self) {
        self.blackboard.clear();
    }

    fn blackboard_increment(&mut self, key: &'static str) {
        self.blackboard.increment(self.host.now as f32, key, rsf_ai::blackboard::FACT_DURATION);
    }
}

/// The owner's health over the tick's world (`State_Roam` enters only in a tick).
impl rsf_ai::fsm::states::generic::HealEnv for Predator {
    fn combat_health(&mut self) -> Option<(f32, f32)> {
        let w = self.world.as_ref()?;
        Some((crate::combat::health_port::health_fraction(w, self.me), crate::combat::hurt::seconds_since_attacked(w, self.me)))
    }

    fn max_health(&mut self) -> f32 {
        self.max_health
    }

    /// `BaseCombatEntity.SetHealth` inline; the tick's own health snapshot follows it.
    fn set_health(&mut self, v: f32) {
        let Some(w) = self.world.as_mut() else { return };
        crate::combat::health_port::set_health_and_send(w, self.me, v);
        self.health = crate::combat::state::health(w, self.me);
        self.host.health = crate::combat::health_port::health_fraction(w, self.me);
    }
}

/// What `Wolf2FSM.Hurt` reads of the hit `BaseNPC2.Hurt` handles.
pub(super) struct HurtFacts<'a> {
    pub now: f64,
    /// `SenseComponent.CanTarget(hitInfo.Initiator)`.
    pub can_target: bool,
    pub non_npc_player: bool,
    pub draw: &'a mut dyn FnMut() -> f32,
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
    // TODO(exact): CrocodileFSM.Hurt's RootMotionPlayer.PlayServerAdditive(hurt.WeakHitAdditive) (Wolf2FSM.Hurt has none)
    fn play_hurt_additive(&mut self) {}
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
