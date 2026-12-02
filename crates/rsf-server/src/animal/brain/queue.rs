//! The Gen2 FSM work queues (`FSMComponent.defaultWorkQueue`, `CritterAnimalFSM.critterWorkQueue`):
//! `RunList` stops on a wall-clock budget, so a costly tick (a wake) leaves the FSMs after it to
//! the next frame. Live, every queued FSM runs each frame; a replay skips those vanilla's run left
//! (`clock_ticks.fsm_skip`, tap FsmQueueTap). Locomotion and montages are per frame either way.
//!
//! Order: a brain joins its queue's tail at `SetFsmActive(true)` (give_brain) and leaves it by
//! swap-remove at `DestroyShared` (its kill); `RunList` starts where the last budget stop left off.
//! A live save's order is vanilla's history: the window save's recorded `workList` ([`seed`]) wins.

use bevy_ecs::prelude::*;
use bevy_ecs::world::DeferredWorld;

use super::Pass;
use crate::clocks::grid::REACH;
use crate::entity::Networkable;
use crate::gather::pins::SpawnPins;

/// `PersistentObjectWorkQueue<FSMComponent>`: `workList` (a `ListHashSet`) and `currentIndex`.
#[derive(Default)]
pub(super) struct WorkQueue {
    list: Vec<Entity>,
    current: usize,
    seeded: bool,
}

impl WorkQueue {
    /// port: PersistentObjectWorkQueue.Add
    #[crate::probe::hit]
    fn add(&mut self, e: Entity) {
        if !self.list.contains(&e) {
            self.list.push(e);
        }
    }

    /// port: PersistentObjectWorkQueue.Remove
    /// (`ListHashSet.Remove`: `RemoveUnordered` moves the last value into the hole).
    #[crate::probe::hit]
    fn remove(&mut self, i: usize) {
        self.list.swap_remove(i);
    }

    fn position(&self, e: Entity) -> Option<usize> {
        self.list.iter().position(|&x| x == e)
    }
}

/// `FSMComponent.defaultWorkQueue` and `CritterAnimalFSM.critterWorkQueue` (critters' `workQueue` override).
#[derive(Default)]
pub(super) struct Queues {
    default: WorkQueue,
    critter: WorkQueue,
}

impl Queues {
    fn of(&mut self, critter: bool) -> &mut WorkQueue {
        if critter { &mut self.critter } else { &mut self.default }
    }
}

/// port: FSMComponent.SetFsmActive — `true`: brain `e` joins its queue (live livestock: `livestock::install`).
#[crate::probe::hit]
pub(super) fn activate(world: &mut World, e: Entity, critter: bool) {
    super::pass_mut(world).queues.of(critter).add(e);
}

/// The `Networkable` remove hook: a queued brain's [`destroy_shared`], so a kill inside the run swap-removes at once.
pub fn on_kill(world: &mut DeferredWorld, e: Entity) {
    let Some(mut p) = world.get_resource_mut::<Pass>() else { return };
    let qs = &mut p.queues;
    for q in [&mut qs.default, &mut qs.critter] {
        if let Some(i) = q.position(e) {
            destroy_shared(q, i);
        }
    }
}

/// port: FSMComponent.DestroyShared — `SetFsmActive(false)`: the FSM at `i` leaves its queue.
#[crate::probe::hit]
fn destroy_shared(q: &mut WorkQueue, i: usize) {
    q.remove(i);
}

/// port: PersistentObjectWorkQueue.RunList — `job` on each slot from `currentIndex`, wrapping at the
/// run's starting count; a slot a kill emptied is skipped. `job` returns whether the FSM's
/// `RunJob` ran ([`runs`]); the first that didn't is where vanilla's budget stopped, the next start.
#[crate::probe::hit]
pub(super) fn run_list(world: &mut World, critter: bool, mut job: impl FnMut(&mut World, Entity) -> bool) {
    seed(world, critter);
    let (count, start) = {
        let mut p = super::pass_mut(world);
        let q = p.queues.of(critter);
        if q.current >= q.list.len() {
            q.current = 0;
        }
        (q.list.len(), q.current)
    };
    let mut stop = None;
    for k in 0..count {
        let i = (start + k) % count;
        let Some(e) = super::pass_mut(world).queues.of(critter).list.get(i).copied() else { continue };
        if !job(world, e) && stop.is_none() {
            stop = Some(i);
        }
    }
    if let Some(i) = stop {
        super::pass_mut(world).queues.of(critter).current = i;
    }
}

/// Once, at the first run: vanilla's window-save `workList` order and `currentIndex` (tap
/// FsmQueueTap `fsm_order`) over ours' restore/attach order; brains it lacks keep theirs, after it.
fn seed(world: &mut World, critter: bool) {
    if std::mem::replace(&mut super::pass_mut(world).queues.of(critter).seeded, true) {
        return;
    }
    let name = if critter { "critter" } else { "default" };
    let Some(order) = world.get_resource::<SpawnPins>().and_then(|p| p.clocks.fsm_order.get(name)).cloned() else { return };
    let list = std::mem::take(&mut super::pass_mut(world).queues.of(critter).list);
    let rank = |e: Entity| world.get::<Networkable>(e).and_then(|n| order.ids.iter().position(|&id| id == n.id.0)).unwrap_or(usize::MAX);
    let mut ranked: Vec<(usize, Entity)> = list.into_iter().map(|e| (rank(e), e)).collect();
    ranked.sort_by_key(|&(r, _)| r);
    // vanilla's next slot: its `currentIndex` brain, else the next recorded one ours has
    let at = if order.at >= order.ids.len() { 0 } else { order.at };
    let current = (0..order.ids.len()).map(|k| (at + k) % order.ids.len()).find_map(|v| ranked.iter().position(|&(r, _)| r == v)).unwrap_or(0);
    let mut p = super::pass_mut(world);
    let q = p.queues.of(critter);
    q.list = ranked.into_iter().map(|(_, e)| e).collect();
    q.current = current;
}

/// port: PersistentObjectWorkQueue.RunList — whether `uid`'s `TickFSMWorkQueue.RunJob` (senses
/// + FSM tick) runs in the frame at vanilla time `now`: not when vanilla's budget stopped the
/// frame's run before it.
#[crate::probe::hit]
pub(super) fn runs(world: &mut World, uid: u64, now: f64) -> bool {
    let Some(mut pins) = world.get_resource_mut::<SpawnPins>() else { return true };
    let Some(q) = pins.clocks.fsm_skip.get_mut(&uid.to_string()) else { return true };
    let reach = REACH.as_secs_f64();
    let at = |t: &crate::clocks::pins::Tick| t.tt.map(|b| f64::from(f32::from_bits(b)));
    while q.front().and_then(at).is_some_and(|t| t < now - reach) {
        q.pop_front();
    }
    q.front().and_then(at).is_none_or(|t| t > now + reach)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clocks::pins::FsmOrder;
    use crate::entity::NetId;

    /// Brains activated in `ids` order, optionally with a recorded `fsm_order`; one RunList's visits.
    fn visits(ids: &[u64], order: Option<FsmOrder>) -> Vec<u64> {
        let mut world = World::new();
        let mut pins = SpawnPins::default();
        if let Some(o) = order {
            pins.clocks.fsm_order.insert("default".into(), o);
        }
        world.insert_resource(pins);
        for &id in ids {
            let e = world.spawn(Networkable { id: NetId(id), prefab_id: 0, group: None, creation_frame: 0 }).id();
            activate(&mut world, e, false);
        }
        let mut seen = Vec::new();
        run_list(&mut world, false, |w, e| {
            seen.extend(w.get::<Networkable>(e).map(|n| n.id.0));
            true
        });
        seen
    }

    #[test]
    fn seed_takes_the_recorded_order_and_start() {
        // 99 is unrecorded (after the recorded ones); 13 is vanilla's only
        assert_eq!(visits(&[12, 99, 10, 11], Some(FsmOrder { at: 2, ids: vec![10, 11, 12, 13] })), [12, 99, 10, 11]);
        assert_eq!(visits(&[12, 10, 11], Some(FsmOrder { at: 1, ids: vec![10, 11, 12] })), [11, 12, 10]);
    }

    #[test]
    fn no_record_keeps_activation_order() {
        assert_eq!(visits(&[12, 10, 11], None), [12, 10, 11]);
    }
}
