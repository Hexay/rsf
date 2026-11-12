//! Vanilla's `InvokeHandler` (`InvokeHandlerBase<T>`) under `+rsf.lockstep`: one list of
//! repeating invokes in registration order, swap-removed, run in `LateUpdate` with each repeat's
//! `Random.Range(-random, random)` jitter drawn from the shared stream. Holds the invokes
//! `determinism::start` registers; `entity::invoke` keeps ours' own one-shots. Actions ours has
//! not ported are cadence only: their jitter draws, nothing else.

use std::collections::HashMap;

use bevy_ecs::prelude::*;

use crate::determinism::census::{DO_TICK, InvokeOrder, jitter_key};

/// `InvokeAction`'s identity: its sender and method (vanilla `Type.Method`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Key {
    pub sender: Entity,
    pub method: &'static str,
}

#[derive(Debug, Clone, Copy)]
pub struct InvokeAction {
    pub key: Key,
    /// The sender's owner net id (the census keys jitter draws by it).
    pub id: u64,
    pub initial: f32,
    pub repeat: f32,
    pub random: f32,
}

/// `ListHashSet<InvokeAction>`: insertion order, swap-remove.
#[derive(Debug, Default)]
struct ListSet {
    vals: Vec<InvokeAction>,
    idx: HashMap<Key, usize>,
}

impl ListSet {
    fn contains(&self, k: Key) -> bool {
        self.idx.contains_key(&k)
    }

    fn add(&mut self, a: InvokeAction) {
        if !self.idx.contains_key(&a.key) {
            self.idx.insert(a.key, self.vals.len());
            self.vals.push(a);
        }
    }

    fn remove(&mut self, k: Key) {
        let Some(i) = self.idx.remove(&k) else { return };
        self.vals.swap_remove(i);
        if let Some(moved) = self.vals.get(i) {
            self.idx.insert(moved.key, i);
        }
    }

    fn clear(&mut self) {
        self.vals.clear();
        self.idx.clear();
    }
}

#[derive(Resource, Debug, Default)]
pub struct InvokeHandler {
    /// `curList`: the actions and their due times, index-aligned.
    keys: Vec<InvokeAction>,
    dues: Vec<f32>,
    idx: HashMap<Key, usize>,
    add: ListSet,
    del: ListSet,
    null_index: usize,
}

impl InvokeHandler {
    /// `curList.Add`, bypassing the queue: `determinism::start`'s normalized boot list.
    pub fn insert(&mut self, a: InvokeAction, due: f32) {
        self.remove(a.key);
        self.idx.insert(a.key, self.keys.len());
        self.keys.push(a);
        self.dues.push(due);
    }

    /// `ListDictionary.Remove`: the last entry takes the removed one's slot.
    fn remove(&mut self, k: Key) {
        let Some(i) = self.idx.remove(&k) else { return };
        self.keys.swap_remove(i);
        self.dues.swap_remove(i);
        if let Some(moved) = self.keys.get(i) {
            self.idx.insert(moved.key, i);
        }
    }

    #[crate::probe::hit]
    /// port: InvokeHandlerBase.QueueAdd
    pub fn queue_add(&mut self, a: InvokeAction) {
        self.del.remove(a.key);
        self.add.remove(a.key);
        self.add.add(a);
    }

    #[crate::probe::hit]
    /// port: InvokeHandlerBase.QueueRemove
    pub fn queue_remove(&mut self, a: InvokeAction) {
        self.del.remove(a.key);
        self.add.remove(a.key);
        self.del.add(a);
    }

    #[crate::probe::hit]
    /// port: InvokeHandlerBase.ApplyAdds
    fn apply_adds(&mut self, time: f32) {
        for a in std::mem::take(&mut self.add.vals) {
            self.insert(a, time + a.initial);
        }
        self.add.clear();
    }

    #[crate::probe::hit]
    /// port: InvokeHandlerBase.ApplyRemoves
    fn apply_removes(&mut self) {
        for a in std::mem::take(&mut self.del.vals) {
            self.remove(a.key);
        }
        self.del.clear();
    }

    pub fn len(&self) -> usize {
        self.keys.len()
    }

    /// port: InvokeHandlerBase.IsInvoking — listed or queued to be, and not queued for removal.
    #[crate::probe::hit]
    pub fn is_invoking(&self, sender: Entity, method: &'static str) -> bool {
        let k = Key { sender, method };
        (self.idx.contains_key(&k) || self.add.contains(k)) && !self.del.contains(k)
    }

    pub fn is_empty(&self) -> bool {
        self.keys.is_empty()
    }
}

#[crate::probe::hit]
/// port: MonoBehaviourEx.InvokeRandomized — queued on `sender`'s list under lockstep (cadence
/// only: `run` has the ported actions); nothing otherwise.
pub fn invoke_randomized(world: &mut World, sender: Entity, method: &'static str, initial: f32, repeat: f32, random: f32) {
    let Some(id) = world.get::<super::Networkable>(sender).map(|n| n.id.0) else { return };
    if let Some(mut h) = world.get_resource_mut::<InvokeHandler>() {
        h.queue_add(InvokeAction { key: Key { sender, method }, id, initial, repeat, random });
    }
}

/// `CancelInvoke(method)` on `sender` (nothing without lockstep's handler).
pub fn cancel_invoke(world: &mut World, sender: Entity, method: &'static str) {
    let Some(mut h) = world.get_resource_mut::<InvokeHandler>() else { return };
    if let Some(a) = h.idx.get(&Key { sender, method }).map(|&i| h.keys[i]) {
        h.queue_remove(a);
    }
}

/// `IsInvoking(method)` on `sender` (false without lockstep's handler).
pub fn is_invoking(world: &World, sender: Entity, method: &'static str) -> bool {
    world.get_resource::<InvokeHandler>().is_some_and(|h| h.is_invoking(sender, method))
}

/// The queued adds at this frame's time: a test step runs after the frame's `late_update`,
/// vanilla's scenario step before it.
#[cfg(test)]
pub fn apply_adds_now(world: &mut World) {
    let time = crate::determinism::start::time(world);
    if let Some(mut h) = world.get_resource_mut::<InvokeHandler>() {
        h.apply_adds(time);
    }
}

#[crate::probe::hit]
/// port: InvokeHandlerBase.LateUpdate
pub fn late_update(world: &mut World) {
    if !world.contains_resource::<InvokeHandler>() {
        return;
    }
    let time = crate::determinism::start::time(world);
    let mut h = world.resource_mut::<InvokeHandler>();
    h.apply_removes();
    h.apply_adds(time);
    do_tick(world, time);
    remove_expired(world);
    let mut h = world.resource_mut::<InvokeHandler>();
    h.apply_removes();
    h.apply_adds(time);
}

#[crate::probe::hit]
/// port: InvokeHandlerBase.DoTick — adds and removes are queued meanwhile, so the list holds.
fn do_tick(world: &mut World, time: f32) {
    for i in visit_order(world) {
        let h = world.resource::<InvokeHandler>();
        let (a, due) = (h.keys[i], h.dues[i]);
        // NaN due (a NaN initial or a 0 repeat) runs every frame
        if time < due {
            continue;
        }
        let alive = world.get_entity(a.key.sender).is_ok();
        if !alive || world.resource::<InvokeHandler>().del.contains(a.key) {
            world.resource_mut::<InvokeHandler>().queue_remove(a);
            continue;
        }
        if a.repeat >= 0.0 {
            let mut next = reschedule(time, due, a.repeat);
            if a.random > 0.0 {
                next += crate::rand::keyed_range(world, DO_TICK, &jitter_key(a.key.method, a.id), -a.random, a.random);
            }
            world.resource_mut::<InvokeHandler>().dues[i] = next;
        } else {
            world.resource_mut::<InvokeHandler>().queue_remove(a);
        }
        run(world, a);
    }
}

/// The list in order; with a census [`InvokeOrder`], the slots of the invokes vanilla ran this
/// frame take them in vanilla's list order (ours' list lacks vanilla's other invokes, so its
/// swap-removes differ).
fn visit_order(world: &World) -> Vec<usize> {
    let h = world.resource::<InvokeHandler>();
    let mut order: Vec<usize> = (0..h.len()).collect();
    let (Some(o), Some(s)) = (world.get_resource::<InvokeOrder>(), world.get_resource::<crate::rand::shared::Shared>()) else { return order };
    let f = world.resource::<crate::sim::SimTime>().frame as i64 - s.start as i64;
    let Some(pos) = o.0.get(&f) else { return order };
    let at = |i: usize| pos.get(&jitter_key(h.keys[i].key.method, h.keys[i].id)).copied();
    let slots: Vec<usize> = order.iter().copied().filter(|&i| at(i).is_some()).collect();
    let mut known = slots.clone();
    known.sort_by_key(|&i| at(i));
    for (slot, i) in slots.into_iter().zip(known) {
        order[slot] = i;
    }
    order
}

/// DoTick's next due before the jitter: `time + repeat - (time - due) % repeat`. Gotcha: vanilla's
/// Mono evaluates that sum in double and rounds once (checked against det-invokes dues).
pub fn reschedule(time: f32, due: f32, repeat: f32) -> f32 {
    let late = time - due;
    (f64::from(time) + f64::from(repeat) - f64::from(late % repeat)) as f32
}

#[crate::probe::hit]
/// port: InvokeHandlerBase.RemoveExpired — 50 senders a frame checked for death.
fn remove_expired(world: &mut World) {
    let h = world.resource::<InvokeHandler>();
    let count = h.len();
    let mut at = if h.null_index >= count { 0 } else { h.null_index };
    let end = (at + 50).min(count);
    let mut dead = Vec::new();
    while at < end {
        let a = world.resource::<InvokeHandler>().keys[at];
        if world.get_entity(a.key.sender).is_err() {
            dead.push(a);
        }
        at += 1;
    }
    let mut h = world.resource_mut::<InvokeHandler>();
    h.null_index = at;
    for a in dead {
        h.queue_remove(a);
    }
}

/// The action: ours' port where there is one; the rest are cadence only (`determinism::start`).
fn run(world: &mut World, a: InvokeAction) {
    let e = a.key.sender;
    if crate::spawn_group::run(world, a.key.method, e) || crate::events::cargo::run_method(world, e, a.key.method) {
        return;
    }
    match a.key.method {
        "ItemBasedFlowRestrictor.TickPassthroughItemDecay" => crate::io::fuse::tick_decay(world, e),
        "NPCShopKeeper.DelayedSleepEnd" => npc_end_sleeping(world, a),
        "PatrolHelicopterAI.UpdateWind" => crate::events::heli::update_wind(world, e),
        crate::vehicle::engine::train::HAZARDS => crate::vehicle::engine::train::check_for_hazards(world, e),
        crate::vehicle::update::HELI_UPDATE => crate::vehicle::update::heli_update_invoke(world, e),
        "MetalDetectorSource.SpawnSources" => crate::metal_detector_source::spawn_sources(world, e),
        "MetalDetectorSource.Timeout" => super::kill::kill(world, e),
        "NPCVendingMachine.InstallFromVendingOrders" => crate::deployable::display::lockstep_install(world, e),
        "BasePlayer.TeamUpdate" if world.get::<super::player::Player>(e).is_some() => {
            crate::teams::update::team_update(world, e, false);
        }
        "NPCVendingMachine.Refill" | "NPCVendingMachine.HourCheck" => crate::deployable::display::run_npc_invoke(world, e, a.key.method),
        m => {
            crate::autoturret::run_invoke(world, e, m);
        }
    }
}

/// The invoke side of NPCShopKeeper.DelayedSleepEnd → BasePlayer.EndSleeping: its invokes, the
/// forced collider refresh, and `RunOfflineMetabolism(false)` cancels the offline metabolism tick.
fn npc_end_sleeping(world: &mut World, a: InvokeAction) {
    super::player::end_sleeping_invokes(world, a.key.sender);
    super::colliders::refresh_due(world, a.key.sender, true);
    super::bot_colliders::add(world, a.key.sender);
    cancel_invoke(world, a.key.sender, "BasePlayer.OfflineMetabolism");
}
