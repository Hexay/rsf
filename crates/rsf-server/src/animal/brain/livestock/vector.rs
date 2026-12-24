//! Vector invokers of the owner's feeding members: the bench gives a pre animal an FSM ([`attach`]), and the
//! call goes through the leaf the FSM itself asks.

use bevy_ecs::prelude::*;
use rsf_ai::fsm::{Status, TransKind};
use rsf_ai::livestock_fsm::LivestockFsmEnv;

use super::super::vector::dead::{Entered, Recorded, traced};
use super::host::Ls;
use super::{SHADOW, fresh, give_back, lend};
use crate::combat::hit::HitInfo;
use crate::combat::hurt::Combat;
use crate::entity::NetId;
use crate::livestock::feed;
use crate::probe::{V, invoker};
use crate::vector::answers;

/// An FSM on `e` that no queue ticks; whether it is livestock. A dead one gets its FSM too: vanilla's
/// outlives the death.
pub fn attach(world: &mut World, e: Entity) -> bool {
    let dead = world.get_mut::<Combat>(e).is_some_and(|mut c| std::mem::take(&mut c.dead));
    let built = fresh::build(world, e).is_some();
    if dead && let Some(mut c) = world.get_mut::<Combat>(e) {
        c.dead = true;
    }
    built
}

/// Whether [`attach`] gave `e` an FSM.
pub fn hosts(world: &World, e: Entity) -> bool {
    super::with_owner(world, e, |_| ()).is_some()
}

/// `State_Dead.OnStateEnter` on `e`'s host with the recorded agent and hit; `seen` gets what it
/// left, then it lands as a tick's (the agent's pose aside).
pub fn enter_dead(world: &mut World, e: Entity, agent: &Recorded, hit: Option<&HitInfo>, seen: fn(&World, Entity, &Entered)) -> Result<Status, String> {
    let (status, mut w) = with_host(world, e, |ls| {
        agent.onto(&mut ls.h.parts, hit)?;
        let status = super::death::enter(ls);
        Ok::<_, String>((status, super::live::take(ls, None, Vec::new())))
    })?;
    w.pose = None;
    seen(world, e, &Entered { status, sends: w.sends.clone(), wait: w.ragdoll.filter(|t| *t > 0.0), now: w.ragdoll == Some(0.0) });
    super::live::apply(world, e, w);
    Ok(status)
}

const ON_DIED: &str = "Rust.Ai.Gen2.LivestockAnimalFSM.OnDied";
const TRIGGER: &str = "Rust.Ai.Gen2.Trans_Triggerable_HitInfo.Trigger";

/// Reports `DeathTrans.Trigger` when the FSM holds it triggered after the call.
#[invoker("Rust.Ai.Gen2.LivestockAnimalFSM.OnDied")]
fn on_died(world: &mut World, this: Entity, hit_info: Option<HitInfo>) -> bool {
    let mut out = None;
    super::with_animal(world, this, |fsm, ls, _, _| {
        let ret = super::death::trigger(fsm, ls, hit_info.as_ref());
        let triggered = matches!(fsm.trans[ls.handles.death_trans.0 as usize].kind, TransKind::Triggerable { triggered: true, param: Some(()) });
        out = Some((ret, triggered, ls.h.parts.death_hit.is_none()));
    });
    let Some((ret, triggered, null)) = out else { panic!("the bench gives `this` a started FSM") };
    if triggered {
        // the port keeps two values of the hit, not vanilla's object: only a null one is reported
        let v = if null { vec![("originalHitInfo", V::Null)] } else { Vec::new() };
        let id = crate::probe::ent(world, this);
        let _rec = traced(ON_DIED, |s| s.ent = id);
        drop(traced(TRIGGER, |s| (s.ent, s.v) = (id, v)));
    }
    ret
}

/// The bench's animals gone (scope restore).
pub fn release(world: &World) {
    SHADOW.with_borrow_mut(|s| {
        if let Some((_, sh)) = s.as_mut().filter(|(id, _)| *id == world.id()) {
            sh.animals.clear();
        }
    });
}

/// `f` on `e`'s host with the world lent; the writes it queued are dropped.
fn with_host<R>(world: &World, e: Entity, f: impl FnOnce(&mut Ls) -> R) -> R {
    SHADOW.with_borrow_mut(|s| {
        let Some((_, sh)) = s.as_mut().filter(|(id, _)| *id == world.id()) else { panic!("the bench opens the livestock host") };
        let Some(i) = sh.animals.iter().position(|a| a.ls.entity == e) else { panic!("the bench gives `this` an FSM") };
        let mut a = sh.animals.remove(i);
        let now = crate::clocks::vanilla::time(world);
        lend(world, sh, &mut a, now, 0.0);
        let r = f(&mut a.ls);
        give_back(sh, &mut a, None, Vec::new(), now);
        sh.animals.insert(i, a);
        r
    })
}

#[invoker("Rust.Ai.Gen2.LivestockAnimal.FindFoodTroughs")]
fn find_food_troughs(world: &mut World, this: Entity) {
    let found = with_host(world, this, LivestockFsmEnv::find_food_troughs);
    answers::put_out("results", V::Json(found.into()));
}

#[invoker("Rust.Ai.Gen2.LivestockAnimal.FindDrinkBarrels")]
fn find_drink_barrels(world: &mut World, this: Entity) {
    let found = with_host(world, this, LivestockFsmEnv::find_drink_barrels);
    answers::put_out("results", V::Json(found.into()));
}

#[invoker("Rust.Ai.Gen2.LivestockAnimal.CanEatFrom")]
fn can_eat_from(world: &mut World, this: Entity, trough: NetId) -> bool {
    let (can, item) = with_host(world, this, |ls| (ls.can_eat_from(trough.0), feed::can_eat_from(world, this, trough.0, &ls.own.params)));
    answers::put_out("foundItem", item.map_or(V::Null, |(uid, _)| V::Json(serde_json::json!({ "item": uid }))));
    can
}

#[invoker("Rust.Ai.Gen2.LivestockAnimal.CanDrinkFrom")]
fn can_drink_from(world: &mut World, this: Entity, container: NetId) -> bool {
    with_host(world, this, |ls| ls.can_drink_from(container.0))
}

#[invoker("Rust.Ai.Gen2.LivestockAnimal.ConsumeFromBarrel")]
fn consume_from_barrel(world: &mut World, this: Entity, container: NetId) {
    let drinks = with_host(world, this, |ls| {
        ls.consume_from_barrel(container.0);
        std::mem::take(&mut ls.drinks)
    });
    for (barrel, drink) in drinks {
        feed::consume_from_barrel(world, this, barrel, drink);
    }
}

#[invoker("Rust.Ai.Gen2.LivestockAnimal.IsDrinkableShore")]
pub fn is_drinkable_shore(world: &mut World, this: Entity, position: rsf_physics::Vec3) -> bool {
    with_host(world, this, |ls| ls.is_drinkable_shore([position.x, position.y, position.z]))
}

#[invoker("Rust.Ai.Gen2.LivestockAnimal.ConsumeFromTrough")]
fn consume_from_trough(world: &mut World, this: Entity, trough: NetId) -> bool {
    let (p, mut stored) = with_host(world, this, |ls| (ls.own.params, ls.own.trough_fullness_stored));
    let ate = feed::consume_from_trough(world, this, trough.0, &p, &mut stored);
    super::needs::store_trough_fullness(world, this, stored);
    ate
}

#[invoker("Rust.Ai.Gen2.LivestockAnimal.TakeTroughFullness")]
fn take_trough_fullness(world: &mut World, this: Entity, wanted: f32) -> f32 {
    let (p, trough, mut stored) = with_host(world, this, |ls| (ls.own.params, ls.own.grazing_trough, ls.own.trough_fullness_stored));
    let taken = feed::take_trough_fullness(world, this, trough.unwrap_or(0), &p, &mut stored, wanted);
    super::needs::store_trough_fullness(world, this, stored);
    taken
}
