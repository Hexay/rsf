//! Vanilla's `InvokeHandler` (`InvokeHandlerBase<T>`) under `+rsf.lockstep`: one list of
//! repeating invokes in registration order, swap-removed, run in `LateUpdate` with each repeat's
//! `Random.Range(-random, random)` jitter drawn from the shared stream. Holds the invokes
//! `determinism::start` registers; `entity::invoke` keeps ours' own one-shots. Actions ours has
//! not ported are cadence only: their jitter draws, nothing else. The tick: `super::invoke_tick`;
//! `InvokeHandlerFixedTime`'s list is the same type (`super::invoke_fixed`).

use std::collections::{BTreeSet, HashMap};

use bevy_ecs::prelude::*;

use super::invoke_sender::Sender;
pub use super::invoke_tick::reschedule;

/// `InvokeAction`'s identity: its sender and delegate. A named method's delegate is the method
/// (`seq` 0); each closure add is a distinct delegate (`seq` from [`invoke_closure`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Key {
    pub sender: Sender,
    pub method: &'static str,
    pub seq: u32,
}

impl Key {
    pub fn named(sender: impl Into<Sender>, method: &'static str) -> Self {
        Self { sender: sender.into(), method, seq: 0 }
    }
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
pub(super) struct ListSet {
    vals: Vec<InvokeAction>,
    idx: HashMap<Key, usize>,
}

impl ListSet {
    pub(super) fn contains(&self, k: Key) -> bool {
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
    pub(super) keys: Vec<InvokeAction>,
    pub(super) dues: Vec<f32>,
    idx: HashMap<Key, usize>,
    add: ListSet,
    pub(super) del: ListSet,
    pub(super) null_index: usize,
    last_seq: u32,
    /// Non-player senders' `NetworkPositionTick` state (`super::position_net`); lookups only.
    pub(super) npt: HashMap<Entity, super::position_net::Tick>,
    /// Senders between their `Networkable` and Spawn's tail (`super::global::spawn_finished`).
    pub(super) spawning: Vec<Entity>,
    /// Senders destroyed while this frame's invokes run (`super::invoke_tick::destroy_object`); None outside them.
    pub(super) destroyed: Option<Vec<Entity>>,
    /// The installed start rows' sort keys until the start frame's normalize (`determinism::start_list::normalize`).
    pub(crate) start_keys: Option<HashMap<Key, String>>,
    /// The methods that came due without an action (`super::invoke_actions`).
    pub unhandled: BTreeSet<&'static str>,
}

impl InvokeHandler {
    /// The entities sending `method`'s listed actions, in `curList` order.
    pub fn listed_senders<'a>(&'a self, method: &'a str) -> impl Iterator<Item = Entity> + 'a {
        self.keys.iter().filter(move |a| a.key.method == method).filter_map(|a| a.key.sender.entity())
    }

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

    /// `CancelInvoke` of `k` when `IsInvoking`: listed or queued.
    pub fn cancel_running(&mut self, k: Key) {
        if let Some(a) = self.listed_or_queued(k).filter(|_| !self.del.contains(k)) {
            self.queue_remove(a);
        }
    }

    fn listed_or_queued(&self, k: Key) -> Option<InvokeAction> {
        self.listed(k).or_else(|| self.add.idx.get(&k).map(|&i| self.add.vals[i]))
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
    pub(super) fn apply_adds(&mut self, time: f32) {
        for a in std::mem::take(&mut self.add.vals) {
            tracing::trace!(target: "rsf_server::invoke", "invoke add {} {} t {time} due {} slot {:?} of {}", a.key.method, a.id, time + a.initial, self.idx.get(&a.key), self.keys.len());
            self.insert(a, time + a.initial);
        }
        self.add.clear();
    }

    #[crate::probe::hit]
    /// port: InvokeHandlerBase.ApplyRemoves
    pub(super) fn apply_removes(&mut self) {
        for a in std::mem::take(&mut self.del.vals) {
            tracing::trace!(target: "rsf_server::invoke", "invoke remove {} {} slot {:?} of {}", a.key.method, a.id, self.idx.get(&a.key), self.keys.len());
            self.remove(a.key);
        }
        self.del.clear();
    }

    /// The queued adds `pick` selects, out of the queue; the rest keep their order.
    pub fn take_queued(&mut self, pick: impl Fn(&InvokeAction) -> bool) -> Vec<InvokeAction> {
        let (taken, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut self.add.vals).into_iter().partition(|a| pick(a));
        self.add.clear();
        kept.into_iter().for_each(|a| self.add.add(a));
        taken
    }

    /// The queued adds, in queue order.
    pub fn queued(&self) -> &[InvokeAction] {
        &self.add.vals
    }

    /// `curList` rebuilt as `order` (old indices) lists it.
    pub(crate) fn reorder(&mut self, order: &[usize]) {
        let (keys, dues): (Vec<_>, Vec<_>) = order.iter().map(|&i| (self.keys[i], self.dues[i])).unzip();
        self.idx = keys.iter().enumerate().map(|(i, a)| (a.key, i)).collect();
        (self.keys, self.dues) = (keys, dues);
    }

    pub(crate) fn due_of(&self, k: Key) -> Option<f32> {
        self.idx.get(&k).map(|&i| self.dues[i])
    }

    pub(crate) fn set_due(&mut self, k: Key, due: f32) {
        if let Some(&i) = self.idx.get(&k) {
            self.dues[i] = due;
        }
    }

    /// The listed actions, in `curList` order.
    pub(crate) fn listed_actions(&self) -> &[InvokeAction] {
        &self.keys
    }

    pub fn len(&self) -> usize {
        self.keys.len()
    }

    /// `curList` in order with each action's due time (det start-list dump).
    pub fn listed_all(&self) -> impl Iterator<Item = (InvokeAction, f32)> + '_ {
        self.keys.iter().copied().zip(self.dues.iter().copied())
    }

    /// The listed action of `k`, if any.
    pub fn listed(&self, k: Key) -> Option<InvokeAction> {
        self.idx.get(&k).map(|&i| self.keys[i])
    }

    /// port: InvokeHandler.IsInvoking — listed or queued to be, and not queued for removal.
    #[crate::probe::hit]
    pub fn is_invoking(&self, sender: Entity, method: &'static str) -> bool {
        let k = Key::named(sender, method);
        (self.idx.contains_key(&k) || self.add.contains(k)) && !self.del.contains(k)
    }

    pub fn is_empty(&self) -> bool {
        self.keys.is_empty()
    }
}

#[crate::probe::hit]
/// port: InvokeHandler.InvokeRandomized — queued on `sender`'s list under lockstep (cadence
/// only: `run` has the ported actions); nothing otherwise.
pub fn invoke_randomized(world: &mut World, sender: Entity, method: &'static str, initial: f32, repeat: f32, random: f32) {
    invoke_keyed(world, Key::named(sender, method), initial, repeat, random);
}

/// [`invoke_randomized`] under `key`: its `seq` tells a sender's delegates of one method apart.
pub fn invoke_keyed(world: &mut World, key: Key, initial: f32, repeat: f32, random: f32) {
    let Some(id) = key.sender.net_id(world) else { return };
    let a = InvokeAction { key, id, initial, repeat, random };
    match world.get_resource_mut::<InvokeHandler>() {
        Some(mut h) => h.queue_add(a),
        None => crate::determinism::boot_queue::hold(world, a),
    }
}

/// `Invoke(delegate { … }, delay)` on `sender` under lockstep: a one-shot under its own key, so
/// it never replaces another. Its `seq`, or None without the handler or a net id.
pub fn invoke_closure(world: &mut World, sender: Entity, method: &'static str, delay: f32) -> Option<u32> {
    let id = world.get::<super::Networkable>(sender)?.id.0;
    let mut h = world.get_resource_mut::<InvokeHandler>()?;
    h.last_seq = h.last_seq.checked_add(1).unwrap_or(1);
    let key = Key { sender: sender.into(), method, seq: h.last_seq };
    h.queue_add(InvokeAction { key, id, initial: delay, repeat: -1.0, random: 0.0 });
    Some(key.seq)
}

/// `CancelInvoke(method)` on `sender` (nothing without lockstep's handler).
pub fn cancel_invoke(world: &mut World, sender: impl Into<Sender>, method: &'static str) {
    let sender = sender.into();
    let Some(mut h) = world.get_resource_mut::<InvokeHandler>() else {
        return crate::determinism::boot_queue::cancel(world, sender, method);
    };
    if let Some(a) = h.listed_or_queued(Key::named(sender, method)) {
        h.queue_remove(a);
    }
}

/// `sender`'s listed `method` is due by `time` (this frame's DoTick has yet to run it).
pub fn due_by(world: &World, sender: Entity, method: &'static str, time: f32) -> bool {
    let k = Key::named(sender, method);
    world.get_resource::<InvokeHandler>().is_some_and(|h| !h.del.contains(k) && h.idx.get(&k).is_some_and(|&i| h.dues[i] <= time))
}

/// `IsInvoking(method)` on `sender` (false without lockstep's handler).
pub fn is_invoking(world: &World, sender: Entity, method: &'static str) -> bool {
    world.get_resource::<InvokeHandler>().is_some_and(|h| h.is_invoking(sender, method))
}

/// The queued adds at this frame's time (both handlers): a test step runs after the frame's
/// `late_update`, vanilla's scenario step before it.
pub fn apply_adds_now(world: &mut World) {
    let time = crate::determinism::start::time(world);
    if let Some(mut h) = world.get_resource_mut::<InvokeHandler>() {
        h.apply_adds(time);
    }
    super::invoke_fixed::apply_adds_now(world);
}
