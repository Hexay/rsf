//! `InvokeHandlerBase.DoTick`: a call due in the same tick as the one that cancels or restarts it.

use bevy_ecs::prelude::*;

use super::harness::Harness;
use crate::deployable::games::Timer::{CardEndRound, CardNewRound};
use crate::entity::invoke::{Invoke, begin, cancel, due_at, schedule, take_due};
use crate::entity::invoke_lockstep::{invoke_repeating, rearm};

const A: Invoke = Invoke::Deployable(crate::deployable::Timer::Games(CardEndRound));
const B: Invoke = Invoke::Deployable(crate::deployable::Timer::Games(CardNewRound));
const C: Invoke = Invoke::Deployable(crate::deployable::Timer::HiveUpdateTick);

/// `A` then `B` due in one tick, `A` running.
fn tick() -> (Harness, Entity) {
    let mut h = Harness::new();
    let w = h.sim.world_mut();
    let networkable = crate::entity::Networkable { id: crate::entity::NetId(900_000), prefab_id: 0, group: None, creation_frame: 0 };
    let e = w.spawn(networkable).id();
    schedule(w, e, A, 0.0);
    schedule(w, e, B, 0.0);
    let due: Vec<Invoke> = take_due(w).into_iter().filter(|d| d.1 == e).map(|d| d.2).collect();
    assert_eq!(due, [A, B]);
    assert!(begin(w, e, A));
    (h, e)
}

#[test]
fn a_call_cancelled_by_an_earlier_one_of_its_tick_does_not_run() {
    let (mut h, e) = tick();
    cancel(h.sim.world_mut(), e, B);
    assert!(!begin(h.sim.world_mut(), e, B));
}

/// `QueueAdd` takes it off the `delList`; its own run's `QueueRemove` then takes it off the `addList`.
#[test]
fn a_call_cancelled_and_started_again_runs_now_and_not_later() {
    let (mut h, e) = tick();
    let w = h.sim.world_mut();
    cancel(w, e, B);
    schedule(w, e, B, 5.0);
    assert!(begin(w, e, B));
    assert_eq!(due_at(w, e, B), None);
}

/// `A` then `C` (repeating every 2 s) due in one tick, `A` running.
fn tick_with_repeating() -> (Harness, Entity) {
    let (mut h, e) = tick();
    let w = h.sim.world_mut();
    schedule(w, e, A, 0.0);
    invoke_repeating(w, e, C, 0.0, 2.0);
    assert_eq!(take_due(w).into_iter().filter(|d| d.1 == e).map(|d| d.2).collect::<Vec<_>>(), [A, C]);
    assert!(begin(w, e, A));
    (h, e)
}

/// `DoTick` moves a repeating call's due time without a `QueueRemove`, so `ApplyAdds` still finds the new start.
#[test]
fn a_repeating_call_cancelled_and_started_again_runs_now_and_keeps_its_new_start() {
    let (mut h, e) = tick_with_repeating();
    let w = h.sim.world_mut();
    let now = w.resource::<crate::sim::SimTime>().seconds();
    cancel(w, e, C);
    invoke_repeating(w, e, C, 5.0, 2.0);
    assert!(begin(w, e, C));
    rearm(w, e, C, 2.0);
    assert_eq!(due_at(w, e, C), Some(now + 5.0));
}

/// `Chandelier.StartServerTick`: the repeat started before the one-shot that stops it runs first in their shared tick.
#[test]
fn a_repeating_call_keeps_its_place_before_a_later_one_shot() {
    let mut h = Harness::new();
    let w = h.sim.world_mut();
    let networkable = crate::entity::Networkable { id: crate::entity::NetId(900_000), prefab_id: 0, group: None, creation_frame: 0 };
    let e = w.spawn(networkable).id();
    let due = |w: &mut World| take_due(w).into_iter().filter(|d| d.1 == e).map(|d| d.2).collect::<Vec<_>>();
    invoke_repeating(w, e, C, 0.0, 0.0);
    schedule(w, e, A, 0.0);
    for _ in 0..2 {
        assert_eq!(due(w), [C, A]);
        assert!(begin(w, e, C));
        rearm(w, e, C, 0.0);
        assert!(begin(w, e, A));
        schedule(w, e, A, 0.0);
    }
}

#[test]
fn a_repeating_call_goes_on_unless_its_own_run_cancels_it() {
    for cancelled in [false, true] {
        let (mut h, e) = tick_with_repeating();
        let w = h.sim.world_mut();
        let now = w.resource::<crate::sim::SimTime>().seconds();
        assert!(begin(w, e, C));
        if cancelled {
            cancel(w, e, C);
        }
        rearm(w, e, C, 2.0);
        assert_eq!(due_at(w, e, C), (!cancelled).then_some(now + 2.0));
    }
}

#[test]
fn a_call_that_ran_can_be_started_again() {
    let (mut h, e) = tick();
    let w = h.sim.world_mut();
    assert!(begin(w, e, B));
    schedule(w, e, A, 5.0);
    schedule(w, e, B, 5.0);
    assert!(due_at(w, e, A).is_some() && due_at(w, e, B).is_some());
}
