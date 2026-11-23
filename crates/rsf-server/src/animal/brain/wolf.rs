//! `Wolf2FSM` on an animal brain: rsf-ai's graph (`predator::wolf`) over [`Wolf`], the animal
//! host seen through the predator kinds, and its outside triggers. Bench brains only until the
//! state bodies are wired: `super::prefab_of` keeps live wolves on their pins.

use rsf_ai::fsm::{self, Fsm, Status};
use rsf_ai::fsm::states::react::Hit;
use rsf_ai::predator::hurt::{HurtEnv, wolf_hurt};
use rsf_ai::predator::wolf::{self, WolfHandles, WolfParams};
use rsf_ai::predator::{Kind, Leaf};

use super::Host;

pub(crate) struct Graph {
    pub fsm: Fsm<Wolf>,
    pub h: WolfHandles,
}

/// `FSMPayload`: a `Trans_Triggerable_HitInfo`'s hit, or the entity an ally call passes.
#[derive(Debug, Clone, Default)]
#[expect(dead_code, reason = "read by the state bodies, not yet wired")]
pub(crate) struct Payload {
    pub hit: Option<Hit>,
    pub entity: Option<u64>,
}

/// The animal brain's host answering a `Wolf2FSM` graph.
pub(crate) struct Wolf(pub Host);

pub(super) fn build(p: &WolfParams) -> Graph {
    let (fsm, h) = wolf::build::<Wolf>(p);
    Graph { fsm, h }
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
        Leaf::TargetInRange { range, predict } if predict == 0.0 => A::TargetInRange { range, offset: [0.0; 3] },
        Leaf::HasStraightPathToTarget => A::HasStraightPathToTarget,
        Leaf::CanReachTarget => A::CanReachTarget,
        Leaf::IsHealthBelow { fraction } => A::IsHealthBelow { fraction },
        _ => return None,
    })
}

impl fsm::Host for Wolf {
    type State = Kind;
    type Leaf = Leaf;
    type Payload = Payload;

    fn now(&self) -> f64 {
        self.0.now
    }

    fn value(&mut self, site: &'static str) -> f32 {
        <Host as fsm::Host>::value(&mut self.0, site)
    }

    fn should_refresh_fast(&mut self) -> bool {
        <Host as fsm::Host>::should_refresh_fast(&mut self.0)
    }

    // TODO(exact): Wolf2's state bodies (rsf-ai fsm/states over StateEnv/AnimEnv/HuntEnv/PredatorEnv) on the server host
    fn enter(&mut self, _name: &str, _s: &mut Kind, _p: &Payload) -> Status {
        Status::NONE
    }

    fn update(&mut self, _name: &str, _s: &mut Kind, _dt: f32) -> Status {
        Status::NONE
    }

    fn exit(&mut self, _name: &str, _s: &mut Kind) {}

    fn eval(&mut self, leaf: &mut Leaf, _p: &mut Payload) -> bool {
        // TODO(exact): the wolf-only guards (food, fire, blackboard, allies, view cone, watched, in front)
        animal_leaf(leaf).is_some_and(|mut a| self.0.guard(&mut a))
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

/// `Wolf2FSM.Hurt(hitInfo)`.
pub(super) fn hurt(g: &mut Graph, env: &mut HurtFacts, hit: Hit) {
    wolf_hurt(&mut g.fsm, &g.h, env, Payload { hit: Some(hit), entity: None });
}

/// `Wolf2FSM.OnDied(hitInfo)`: `DeathTrans` with the hit; the entity is kept.
pub(super) fn on_died(g: &mut Graph, now: f64, hit: Hit) {
    rsf_ai::predator::hurt::on_died(&mut g.fsm, g.h.death, now, Payload { hit: Some(hit), entity: None });
}
