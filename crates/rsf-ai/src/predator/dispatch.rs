//! A predator graph's `OnStateEnter` / `OnStateUpdate` / `OnStateExit`: each state [`Kind`] to
//! its rsf-ai state body ([`super::bodies`]), over one host implementing every leaf trait.

use super::Kind;
use super::bodies::{Bodies, Body};
use crate::fsm::Status;
use crate::fsm::states::attack::DO_DAMAGE;
use crate::fsm::states::circle::{END_BURST, UPDATE_ANGLE, UPDATE_BURST};
use crate::fsm::states::croc::{REALLOW, RESET_SURPRISE, SURPRISE};
use crate::fsm::states::croc_prey::{self, BreakEnv, PreyEnv};
use crate::fsm::states::fire::{self, ALREADY_GROWLED};
use crate::fsm::states::hunt_env::HuntEnv;
use crate::fsm::states::movers::take_payload;
use crate::fsm::states::predator::{PredatorEnv, bark_enter, howl_enter, wolf_hurt_enter};
use crate::fsm::states::react::Hit;
use crate::fsm::states::AnimEnv;
use crate::fsm::states::generic::{HEALS_WHEN_UNDISTURBED, HealEnv, roam_heal};
use crate::fsm::states::unreachable::UnreachableEnv;
use crate::animal::sea_states::TurtleEnv;
use crate::animal::swimming_fsm::{self as swim, SwimToPoint};

/// The leaves a predator body reads, plus the owner's blackboard and health writes no leaf trait has.
pub trait BodyEnv: PredatorEnv + HuntEnv + AnimEnv + UnreachableEnv + HealEnv + TurtleEnv + PreyEnv + BreakEnv {
    /// `Blackboard.Clear()` (`State_Roam.Reset`).
    fn blackboard_clear(&mut self);
    /// `Blackboard.Increment(key)` (duration 30).
    fn blackboard_increment(&mut self, key: &'static str);
}

impl Bodies {
    /// `State_Roam.Reset`'s blackboard clear and heal (`Senses.ClearTarget` is the roam body's own
    /// `roam_reset`; it reads neither, so running it after them is the same).
    fn roam_reset_blackboard_heal(e: &mut impl BodyEnv) {
        e.blackboard_clear();
        roam_heal(e, HEALS_WHEN_UNDISTURBED);
    }

    /// `OnStateEnter(payload)` of state `name`; `hit`/`entity` = the payload's.
    pub fn enter(&mut self, e: &mut impl BodyEnv, name: &str, kind: &Kind, hit: Option<&Hit>, entity: Option<u64>) -> Status {
        let Some(b) = self.get_mut(name) else { return Status::NONE };
        match (kind, b) {
            (Kind::Howl, Body::Play(p)) => howl_enter(p, e),
            (Kind::Bark, Body::Play(p)) => bark_enter(p, e),
            (Kind::Growl, Body::Play(p)) => fire::growl_enter(p, e, |e| e.blackboard_increment(ALREADY_GROWLED)),
            (Kind::Intimidated, Body::Play(p)) => fire::intimidated_enter(p, e),
            (_, Body::Play(p)) => p.enter(e),
            (_, Body::Random(p)) => p.enter(e),
            (_, Body::Loop(l)) => l.enter(e),
            (_, Body::Roam(r)) => {
                Self::roam_reset_blackboard_heal(e);
                r.enter(e)
            }
            (_, Body::Circle(c)) => c.enter(e, entity),
            (Kind::ApproachFire, Body::Dynamic(c)) => fire::approach_fire_enter(c, e, entity),
            (_, Body::Dynamic(c)) => c.enter(e, entity),
            (_, Body::Move(m)) => {
                take_payload(e, entity);
                m.enter(e)
            }
            (_, Body::Attack(a)) => a.enter(e),
            (_, Body::Hurt(h)) => wolf_hurt_enter(h, e, hit, name),
            (_, Body::Flee(f)) => fire::flee_enter(f, e),
            (_, Body::FleeFire(f)) => f.enter(e),
            (_, Body::Dead(d)) => d.enter(e),
            (_, Body::ApproachFood(a)) => a.enter(e, entity),
            (_, Body::EatFood(f)) => f.enter(e),
            (_, Body::Reachable(r)) => r.enter(e, entity),
            (_, Body::Unreachable(u)) => u.enter(e),
            (_, Body::Tracking(a)) => a.enter(e),
            (_, Body::Charge(c)) => c.enter(e, entity),
            (_, Body::Intimidate(i)) => i.enter(e),
            (_, Body::Turn(t)) => t.enter(e),
            (_, Body::Drift(d)) => d.enter(e),
            (_, Body::RoamWater(r)) => r.enter(e),
            (_, Body::Deactivate) => swim::deactivate_enter(e),
            (_, Body::TurtleFlee(f)) => f.enter(e),
            (_, Body::GoBackToWater(g)) => g.enter(e, entity),
            (_, Body::BringFood(b)) => b.enter(e, entity),
            (_, Body::DiveRoam(d)) => d.enter(e),
            (_, Body::MoveToFoundation) => croc_prey::move_to_foundation_enter(e),
            (_, Body::BreakFoundation(a)) => a.enter(e),
            (k, Body::None) => unported(k),
        }
    }

    /// `OnStateUpdate(dt)`.
    pub fn update(&mut self, e: &mut impl BodyEnv, name: &str, kind: &Kind, dt: f32) -> Status {
        let Some(b) = self.get_mut(name) else { return Status::NONE };
        match b {
            Body::Play(p) => p.base.update(e, name),
            Body::Random(p) => p.base.update(e, name),
            Body::Loop(l) => l.update(e, dt, name),
            Body::Roam(r) => r.update(e),
            Body::Circle(c) => c.update(e),
            Body::Dynamic(c) => c.update(e),
            Body::Move(m) => m.update(e, dt),
            Body::Attack(a) => a.play.base.update(e, name),
            Body::Hurt(h) => h.play.base.update(e, name),
            Body::Flee(f) => f.update(e),
            Body::FleeFire(f) => f.update(e),
            Body::Dead(_) => Status::NONE,
            Body::ApproachFood(a) => a.update(e),
            Body::EatFood(f) => f.update(e),
            Body::Reachable(r) => r.update(e),
            Body::Unreachable(u) => {
                let length = e.clip_length(u.clip.as_deref());
                u.update(e, dt, length)
            }
            Body::Tracking(a) => a.update(e, name),
            Body::Charge(c) => c.update(e, dt),
            Body::Intimidate(i) => i.update(dt),
            Body::Turn(t) => t.play.base.update(e, name),
            Body::Drift(d) => d.update(e),
            Body::RoamWater(r) => r.update(e),
            Body::Deactivate => swim::deactivate_update(),
            Body::TurtleFlee(f) => f.update(e),
            Body::GoBackToWater(g) => g.update(e),
            Body::BringFood(b) => b.update(e),
            Body::DiveRoam(d) => d.update(e),
            Body::MoveToFoundation => croc_prey::move_to_foundation_update(e),
            Body::BreakFoundation(a) => a.update(e, name),
            Body::None => unported(kind),
        }
    }

    /// `OnStateExit()`.
    pub fn exit(&mut self, e: &mut impl BodyEnv, name: &str, kind: &Kind) {
        let Some(b) = self.get_mut(name) else { return };
        match (kind, b) {
            (_, Body::Play(p)) => p.base.exit(e),
            (_, Body::Random(p)) => p.base.exit(e),
            (_, Body::Loop(l)) => l.base.exit(e),
            (_, Body::Roam(r)) => r.exit(e),
            (_, Body::Circle(c)) => c.exit(e),
            (Kind::ApproachFire, Body::Dynamic(c)) => fire::approach_fire_exit(c, e),
            (_, Body::Dynamic(c)) => c.exit(e),
            (_, Body::Move(m)) => m.exit(e),
            (_, Body::Attack(a)) => a.exit(e),
            (_, Body::Hurt(h)) => h.play.base.exit(e),
            (_, Body::Flee(f)) => f.exit(e),
            (_, Body::FleeFire(f)) => f.flee.exit(e),
            (_, Body::Dead(d)) => d.exit(e),
            (_, Body::ApproachFood(a)) => a.exit(e),
            (_, Body::EatFood(f)) => f.exit(e),
            (_, Body::Reachable(r)) => r.exit(e),
            (_, Body::Unreachable(u)) => u.exit(e),
            (_, Body::Tracking(a)) => a.exit(e),
            (_, Body::Charge(c)) => c.exit(e),
            (_, Body::Intimidate(_)) => {}
            (_, Body::Turn(t)) => t.play.base.exit(e),
            (_, Body::Drift(_)) => {}
            (_, Body::RoamWater(r)) => r.exit(e),
            (_, Body::Deactivate) => swim::deactivate_exit(e),
            (_, Body::TurtleFlee(f)) => f.exit(e),
            (_, Body::GoBackToWater(g)) => g.exit(e),
            (_, Body::BringFood(b)) => b.exit(e),
            (_, Body::DiveRoam(d)) => d.exit(e),
            (_, Body::MoveToFoundation) => {}
            (_, Body::BreakFoundation(a)) => a.exit(e),
            (k, Body::None) => {
                unported(k);
            }
        }
    }

    /// A due `Owner.Invoke(action, delay)` the body of state `name` queued; false = no such
    /// action on that body.
    pub fn invoked(&mut self, e: &mut impl BodyEnv, name: &str, action: &str) -> bool {
        let Some(b) = self.get_mut(name) else { return false };
        match (b, action) {
            (Body::Attack(a), DO_DAMAGE) => a.do_damage(e),
            (Body::Dynamic(c), UPDATE_BURST) => c.update_burst(e),
            (Body::Dynamic(c), END_BURST) => c.end_burst(e),
            (Body::Dynamic(c), UPDATE_ANGLE) => c.update_angle(e),
            (Body::Tracking(a), DO_DAMAGE) => a.do_damage(e),
            (Body::BreakFoundation(a), DO_DAMAGE) => croc_prey::break_foundation(a, e),
            (Body::Charge(c), SURPRISE) => c.surprise(e),
            (Body::Charge(c), RESET_SURPRISE) => c.reset_surprise(e),
            (Body::Charge(c), REALLOW) => c.reset_stamina(),
            _ => return false,
        }
        true
    }
}

/// A body with no rsf-ai port behind it: containers do nothing (`FSMStateBase`'s virtuals).
fn unported(k: &Kind) -> Status {
    match k {
        Kind::Nothing => Status::NONE,
        // TODO(exact): DebugMoveTo; the tiger kinds have no server graph yet
        _ => Status::NONE,
    }
}
