//! Invokes a fresh boot queues before the start frame: vanilla's start list has them all,
//! normalized as tools/tap det-invokes.txt frame 0 shows. Those queued before lockstep's start
//! list exists (the population fill, the junk piles) are held while [`open`] and carried in
//! ([`take`]); the repeats queued after it (`initial_spawn`, `create_important_entities`) are
//! phased in ([`phase_queued_repeats`]).

use std::collections::HashSet;

use bevy_ecs::prelude::*;

use crate::entity::invoke_handler::{InvokeAction, InvokeHandler, Key};
use crate::entity::invoke_sender::Sender;
use crate::entity::Networkable;
use crate::truth::Prefabs;

/// A start-list row: (canonical sort key, phase key, action).
pub type Row = (String, String, InvokeAction);

#[derive(Resource, Default)]
struct BootQueue(Vec<InvokeAction>);

/// Hold the invokes queued from now until [`take`].
pub fn open(world: &mut World) {
    world.init_resource::<BootQueue>();
}

/// Whether a fresh boot holds the invokes queued now.
pub fn is_open(world: &World) -> bool {
    world.contains_resource::<BootQueue>()
}

/// `QueueAdd` while held (a later add of its key replaces it).
pub fn hold(world: &mut World, a: InvokeAction) {
    let Some(mut q) = world.get_resource_mut::<BootQueue>() else { return };
    q.0.retain(|x| x.key != a.key);
    q.0.push(a);
}

/// `CancelInvoke` while held.
pub fn cancel(world: &mut World, sender: Sender, method: &'static str) {
    if let Some(mut q) = world.get_resource_mut::<BootQueue>() {
        q.0.retain(|x| x.key.sender != sender || x.key.method != method);
    }
}

/// The held invokes of live senders that `list` (the start list's own rows, which keep their
/// place keys) lacks, as rows; holding ends.
pub fn take(world: &mut World, list: &[Row]) -> Vec<Row> {
    let Some(q) = world.remove_resource::<BootQueue>() else { return Vec::new() };
    let have: HashSet<Key> = list.iter().map(|r| r.2.key).collect();
    q.0.into_iter().filter(|a| !have.contains(&a.key)).filter_map(|a| row(world, a).or_else(|| group_row(world, a))).collect()
}

/// A spawn group sender's held one-shot (a restored dwelling's `LateSpawn`), at its group's place.
fn group_row(world: &World, a: InvokeAction) -> Option<Row> {
    let site = crate::spawn_group::sender_site(world, a.key.sender.entity()?, a.key.method)?;
    Some((format!("{site}/{:020}", a.id), site, a))
}

/// The queued repeating adds of placed senders, out of the queue into the list at their start
/// due (`start::phase` × repeat), in canonical order. One-shots stay queued: the start frame's
/// `ApplyAdds` at time 0 already gives them `initial`, as vanilla's list has (LateSpawn's).
pub fn phase_queued_repeats(world: &mut World) {
    let taken = world.resource_scope(|world, mut h: Mut<InvokeHandler>| {
        h.take_queued(|a| a.repeat > 0.0 && a.key.sender.entity().is_some_and(|e| super::place::entity_place(world, e, a.key.method).is_some()))
    });
    let mut rows: Vec<Row> = taken.into_iter().filter_map(|a| row(world, a)).collect();
    rows.sort_by(|a, b| a.0.cmp(&b.0));
    let mut h = world.resource_mut::<InvokeHandler>();
    for (_, site, a) in rows {
        let due = super::start::phase(&site) * a.repeat;
        tracing::debug!(target: "lockstep", "start invoke {} {due} {site} {}", a.key.method, a.id);
        h.insert(a, due);
    }
    log_queued_one_shots(world);
}

/// The start-list rows the start frame's `ApplyAdds` will add, logged as the listed ones are.
fn log_queued_one_shots(world: &World) {
    if !tracing::enabled!(target: "lockstep", tracing::Level::DEBUG) {
        return;
    }
    for a in world.resource::<InvokeHandler>().queued().iter().filter(|a| a.repeat < 0.0) {
        if let Some((_, site, _)) = row(world, *a).or_else(|| group_row(world, *a)) {
            tracing::debug!(target: "lockstep", "start invoke {} {} {site} {}", a.key.method, a.initial, a.id);
        }
    }
}

pub fn row(world: &World, a: InvokeAction) -> Option<Row> {
    let sender = a.key.sender.entity()?;
    let net = world.get::<Networkable>(sender)?;
    let info = world.resource::<Prefabs>().get(net.prefab_id)?;
    let place = super::place::entity_place(world, sender, a.key.method)?;
    let site = format!("{}/{}/{place}", super::place::sender_type(&info.type_name, a.key.method), a.key.method);
    Some((format!("{site}/{:020}", a.id), site, a))
}
