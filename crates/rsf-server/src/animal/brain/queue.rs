//! The Gen2 FSM work queues (`FSMComponent.defaultWorkQueue`, `CritterAnimalFSM.critterWorkQueue`):
//! `RunList` stops on a wall-clock budget, so a costly tick (a wake) leaves the FSMs after it to
//! the next frame. Live, every queued FSM runs each frame; a replay skips those vanilla's run left
//! (`clock_ticks.fsm_skip`, tap FsmQueueTap). Locomotion and montages are per frame either way.
//!
//! Order: a brain joins its queue's tail at `SetFsmActive(true)` (give_brain) and leaves it by
//! swap-remove at `DestroyShared` (its kill); `RunList` starts where the last budget stop left off.
//! A live save's order is vanilla's history: the window save's recorded `workList` ([`seed`]) wins.

use std::collections::HashSet;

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
    /// `RustNavMeshAgent.enabledComponents` (the same `ListHashSet`).
    agents: WorkQueue,
    /// The brains whose agent is due this frame (agents.rs).
    stepping: Vec<Entity>,
    /// The scientists whose `NpcShootingComponent.Update` is due this frame.
    shooting: Vec<Entity>,
}

impl Queues {
    fn of(&mut self, critter: bool) -> &mut WorkQueue {
        if critter { &mut self.critter } else { &mut self.default }
    }

    fn leave(&mut self, e: Entity) {
        for q in [&mut self.default, &mut self.critter] {
            if let Some(i) = q.position(e) {
                q.remove(i);
            }
        }
    }

    fn disable_agent(&mut self, e: Entity) {
        if let Some(i) = self.agents.position(e) {
            self.agents.remove(i);
        }
    }
}

/// port: FSMComponent.SetFsmActive — `true`: brain `e` joins its queue (live livestock: `livestock::install`).
#[crate::probe::hit]
pub fn activate(world: &mut World, e: Entity, critter: bool) {
    super::pass_mut(world).queues.of(critter).add(e);
}

/// port: FSMComponent.SetFsmActive — `false`: brain `e` leaves its queue.
#[crate::probe::hit]
pub fn deactivate(world: &mut World, e: Entity) {
    super::pass_mut(world).queues.leave(e);
}

/// `RustNavMeshAgent.OnEnable`'s `enabledComponents.TryAdd`.
pub fn enable_agent(world: &mut World, e: Entity) {
    super::pass_mut(world).queues.agents.add(e);
}

/// `RustNavMeshAgent.OnDisable`'s `enabledComponents.Remove`.
pub fn disable_agent(world: &mut World, e: Entity) {
    super::pass_mut(world).queues.disable_agent(e);
}

/// Brain `e`'s agent ticks in this frame's agent pass.
pub fn agent_due(world: &mut World, e: Entity) {
    super::pass_mut(world).queues.stepping.push(e);
}

/// Scientist `e`'s gun updates this frame.
pub fn gun_due(world: &mut World, e: Entity) {
    super::pass_mut(world).queues.shooting.push(e);
}

/// The due agents, last enabled first (`TickEnabledComponents`), and none due any more.
pub(super) fn take_agents(world: &mut World) -> Vec<Entity> {
    let mut p = super::pass_mut(world);
    let due: HashSet<Entity> = std::mem::take(&mut p.queues.stepping).into_iter().collect();
    p.queues.agents.list.iter().rev().copied().filter(|e| due.contains(e)).collect()
}

/// The due guns in the FSMs' order (measured: both lists are the components' enable order).
pub fn take_guns(world: &mut World) -> Vec<Entity> {
    let mut p = super::pass_mut(world);
    let due: HashSet<Entity> = std::mem::take(&mut p.queues.shooting).into_iter().collect();
    p.queues.default.list.iter().copied().filter(|e| due.contains(e)).collect()
}

/// How many brains `defaultWorkQueue` and the agent list hold ([`sort_new`]'s marks).
pub fn queued(world: &mut World) -> [usize; 2] {
    let p = super::pass_mut(world);
    [p.queues.default.list.len(), p.queues.agents.list.len()]
}

/// The brains that joined the two lists since they held `marks`, in spawn order (net id): the
/// frame's animals and scientists attach in two passes, vanilla's lists have them as they spawned.
pub fn sort_new(world: &mut World, marks: [usize; 2]) {
    let lists: [fn(&mut Queues) -> &mut WorkQueue; 2] = [|q| &mut q.default, |q| &mut q.agents];
    for (list, mark) in lists.into_iter().zip(marks) {
        let mut new = list(&mut super::pass_mut(world).queues).list.split_off(mark);
        new.sort_by_key(|&e| world.get::<Networkable>(e).map(|n| n.id.0));
        list(&mut super::pass_mut(world).queues).list.extend(new);
    }
}

/// The `Networkable` remove hook: a queued brain's [`destroy_shared`] and its agent's OnDisable, so
/// a kill inside the run swap-removes at once.
pub fn on_kill(world: &mut DeferredWorld, e: Entity) {
    let Some(mut p) = world.get_resource_mut::<Pass>() else { return };
    destroy_shared(&mut p.queues, e);
    p.queues.disable_agent(e);
}

/// port: FSMComponent.DestroyShared — `SetFsmActive(false)`: brain `e` leaves its queue.
#[crate::probe::hit]
fn destroy_shared(qs: &mut Queues, e: Entity) {
    qs.leave(e);
}

/// port: PersistentObjectWorkQueue.RunList — `job` on each slot from `currentIndex`, wrapping at the
/// run's starting count; a slot a kill emptied is skipped. `job` returns whether the FSM's
/// `RunJob` ran ([`runs`]); the first that didn't is where vanilla's budget stopped, the next start.
#[crate::probe::hit]
pub fn run_list(world: &mut World, critter: bool, mut job: impl FnMut(&mut World, Entity) -> bool) {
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
pub(crate) fn runs(world: &mut World, uid: u64, now: f64) -> bool {
    let Some(mut pins) = world.get_resource_mut::<SpawnPins>() else { return true };
    let Some(q) = pins.clocks.fsm_skip.get_mut(&uid.to_string()) else { return true };
    let reach = REACH.as_secs_f64();
    let at = |t: &crate::clocks::pins::Tick| t.tt.map(|b| f64::from(f32::from_bits(b)));
    while q.front().and_then(at).is_some_and(|t| t < now - reach) {
        q.pop_front();
    }
    q.front().and_then(at).is_none_or(|t| t > now + reach)
}
