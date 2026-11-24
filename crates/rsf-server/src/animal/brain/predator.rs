//! The rsf-ai `predator` graphs on an animal brain (`Wolf2FSM`, `JellyfishFSM`, `SeaTurtleFSM`)
//! over [`Predator`], the animal host seen through the predator kinds, and their outside
//! triggers. Bench brains only until the state bodies are wired: `super::prefab_of` keeps these
//! classes on their pins.

use rsf_ai::fsm::states::react::Hit;
use rsf_ai::fsm::{self, Fsm, StateId, Status, TransId};
use rsf_ai::predator::hurt::{HurtEnv, wolf_hurt};
use rsf_ai::predator::wolf::{self, WolfHandles};
use rsf_ai::predator::{Kind, Leaf, sea};
use rsf_ai::prefab::{Prefab, Sea};

use super::Host;

pub(crate) struct Graph {
    pub fsm: Fsm<Predator>,
    pub death: TransId,
    pub dead: StateId,
    /// `Wolf2FSM`'s handles: its `Hurt` override.
    pub wolf: Option<WolfHandles>,
}

/// `FSMPayload`: a `Trans_Triggerable_HitInfo`'s hit, or the entity an ally call passes.
#[derive(Debug, Clone, Default)]
#[expect(dead_code, reason = "read by the state bodies, not yet wired")]
pub(crate) struct Payload {
    pub hit: Option<Hit>,
    pub entity: Option<u64>,
}

/// The animal brain's host answering a predator graph (its state leaves: predator_env.rs).
pub(crate) struct Predator {
    pub host: Host,
    /// `Owner.Invoke(action, delay)`s pending: (action, due time). TODO(exact): on lockstep's
    /// `InvokeHandler` (its order among other invokes), like the bite's `DoDamage`.
    pub invokes: Vec<(&'static str, f64)>,
    /// What the tick knows of the entities a body may ask about (the target, a payload's entity).
    pub known: Vec<super::predator_env::Known>,
    /// The world writes an invoked `DoDamage` makes, applied after its call (predator_env.rs).
    pub effects: Vec<super::predator_env::Effect>,
    /// The owner's `BlackboardComponent`.
    pub blackboard: rsf_ai::blackboard::Blackboard,
    /// `AI.defaultInterpolationDelay`.
    pub interp_delay: f32,
    /// The owner's `MaxHealth()`.
    pub max_health: f32,
}

/// Whether `p`'s FSM is a predator graph (`Wolf2FSM.InitShared`, `JellyfishFSM.InitShared` …).
pub(super) fn is_predator(p: &Prefab) -> bool {
    p.wolf.is_some() || p.sea.is_some()
}

/// The class's `InitShared` graph, if it is a predator's. TODO(exact): `InitShared`'s `SetState`
/// and `SetFsmActive` (`predator::start`), with the host tick.
pub(super) fn build(p: &Prefab) -> Option<Graph> {
    if let Some(w) = &p.wolf {
        let (fsm, h) = wolf::build::<Predator>(w);
        return Some(Graph { fsm, death: h.death, dead: h.dead, wolf: Some(h) });
    }
    let (fsm, h) = match p.sea? {
        Sea::Jellyfish => sea::build_jellyfish::<Predator>(),
        Sea::SeaTurtle => sea::build_sea_turtle::<Predator>(),
    };
    Some(Graph { fsm, death: h.death, dead: h.dead, wolf: None })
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

    // TODO(exact): the predator state bodies (rsf-ai fsm/states over StateEnv/AnimEnv/HuntEnv/PredatorEnv) on the server host
    fn enter(&mut self, _name: &str, _s: &mut Kind, _p: &Payload) -> Status {
        Status::NONE
    }

    fn update(&mut self, _name: &str, _s: &mut Kind, _dt: f32) -> Status {
        Status::NONE
    }

    fn exit(&mut self, _name: &str, _s: &mut Kind) {}

    fn eval(&mut self, leaf: &mut Leaf, _p: &mut Payload) -> bool {
        // TODO(exact): the predator-only guards (food, fire, blackboard, allies, view cone, watched, in front, sea)
        animal_leaf(leaf).is_some_and(|mut a| self.host.guard(&mut a))
    }

    fn leaf_class(leaf: &Leaf) -> &'static str {
        leaf.class()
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
    // Wolf2FSM.Hurt calls none of these (TigerFSM/CrocodileFSM do)
    fn play_hurt_additive(&mut self) {}
    fn blackboard_add(&mut self, _key: &'static str) {}
    fn should_stagger(&mut self) -> bool {
        false
    }
}

/// `Wolf2FSM.Hurt(hitInfo)`; the sea graphs don't override `Hurt`.
pub(super) fn hurt(g: &mut Graph, env: &mut HurtFacts, hit: Hit) {
    if let Some(h) = &g.wolf {
        wolf_hurt(&mut g.fsm, h, env, Payload { hit: Some(hit), entity: None });
    }
}

/// `Wolf2FSM` / `JellyfishFSM` / `SeaTurtleFSM.OnDied(hitInfo)`: `DeathTrans` with the hit; the
/// entity is kept.
pub(super) fn on_died(g: &mut Graph, now: f64, hit: Hit) {
    rsf_ai::predator::hurt::on_died(&mut g.fsm, g.death, now, Payload { hit: Some(hit), entity: None });
}
