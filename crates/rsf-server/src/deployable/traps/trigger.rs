//! `BaseTrapTrigger`: who stands in a bear trap or on a landmine. Neither has a Rigidbody, so only
//! what has one enters: awake players, never an animal (components.json lists none on them).

use std::collections::BTreeMap;

use bevy_ecs::prelude::*;
use rsf_deploy::traps;
use rsf_physics::{QueryFilter, Volume};

use super::{kind, with_trap};
use crate::deployable::ctx;
use crate::determinism::start::StartFrame;
use crate::entity::net_cached::{net_cached, put_slot, take_slot};
use crate::entity::player::{Player, flags};
use crate::entity::trigger_frame::trigger_frame;
use crate::entity::{NetId, NetIndex, Networkable};
use crate::physics::Physics;
use crate::truth::Prefabs;

const TRIGGERS: [&str; 2] = ["BearTrapTrigger", "BaseTrapTrigger"];

/// Per trap (net id) and trigger of it: `TriggerBase.contents`, the entities' net ids.
#[derive(Default)]
struct Contents(BTreeMap<(u64, usize), Vec<u64>>);

struct Traps(Vec<(u64, Entity)>);

enum Event {
    Entered(Entity, u64),
    Empty(Entity),
}

fn all_traps(world: &mut World) -> Traps {
    let all: Vec<_> = world.query::<(Entity, &Networkable)>().iter(world).map(|(e, n)| (n.id.0, e)).collect();
    let mut found: Vec<_> = all.into_iter().filter(|&(_, e)| kind(world, e).is_some()).collect();
    found.sort_unstable();
    Traps(found)
}

/// The trap's active triggers: their collider and `interestLayers`.
fn triggers(world: &World, e: Entity) -> Vec<(Volume, i32)> {
    let Some(info) = world.get::<Networkable>(e).and_then(|n| world.resource::<Prefabs>().get(n.prefab_id)) else { return Vec::new() };
    let frame = trigger_frame(world, e);
    let records = TRIGGERS.iter().flat_map(|ty| info.components.of_type(ty)).filter(|r| r.active);
    records.filter_map(|r| Some((r.world_volumes(&frame).into_iter().next()?, r.interest_layers))).collect()
}

fn has_rigidbody(world: &World, id: u64) -> bool {
    let Some(&e) = world.resource::<NetIndex>().0.get(&NetId(id)) else { return false };
    match world.get::<Player>(e) {
        Some(p) => !p.has(flags::SLEEPING) && !crate::combat::state::is_dead(world, e),
        None => crate::entity::collider_bodies::in_dynamic_pruner(world, e),
    }
}

fn overlapping(world: &World, phys: &Physics, (volume, mask): &(Volume, i32)) -> Vec<u64> {
    let mut refs = Vec::new();
    phys.world.trigger_overlap(volume, &QueryFilter::mask(*mask), &mut refs);
    let mut now: Vec<u64> = refs.into_iter().filter_map(|c| phys.world.describe(c).map(|(_, owner)| owner)).collect();
    now.sort_unstable();
    now.dedup();
    now.retain(|&id| has_rigidbody(world, id));
    now
}

fn dispatch(world: &mut World, events: Vec<Event>) {
    for event in events {
        match event {
            Event::Entered(trap, id) => {
                let Some(&e) = world.resource::<NetIndex>().0.get(&NetId(id)) else { continue };
                let player = ctx::is(world, e, "BasePlayer").then(|| ctx::userid(world, e));
                with_trap(world, trap, |env, t| traps::object_entered(env, t, id, player));
            }
            Event::Empty(trap) => {
                with_trap(world, trap, |env, t| traps::on_empty(env, t));
            }
        }
    }
}

/// port: BaseTrapTrigger.InterestedInObject
/// port: BaseTrapTrigger.OnObjectAdded
/// port: BaseTrapTrigger.OnEmpty
/// At each physics step, `Time.time` reading the step's. TODO(exact): several entering in one step do so in
/// PhysX's pair order, ours in net id order; `ForceUpdateTriggers` (a teleport) enters before the next step.
#[crate::probe::hit]
pub fn step(world: &mut World) {
    if !crate::vehicle::hurt::physics_stepped(world) {
        return;
    }
    let list = net_cached(world, (), all_traps);
    let mut contents = take_slot::<Contents>(world);
    contents.0.retain(|(id, _), _| list.0.binary_search_by_key(id, |(t, _)| *t).is_ok());
    let phys = world.resource::<Physics>().clone();
    let mut events = Vec::new();
    for &(id, e) in &list.0 {
        for (i, trigger) in triggers(world, e).iter().enumerate() {
            let now = overlapping(world, &phys, trigger);
            let held = contents.0.entry((id, i)).or_default();
            if !held.is_empty() && !held.iter().any(|o| now.contains(o)) {
                events.push(Event::Empty(e));
            }
            events.extend(now.iter().filter(|o| !held.contains(o)).map(|&o| Event::Entered(e, o)));
            *held = now;
        }
    }
    put_slot(world, contents);
    if events.is_empty() {
        return;
    }
    let lockstep = world.contains_resource::<StartFrame>();
    let at = if lockstep { crate::clocks::fixed::fixed_time(world) } else { crate::vehicle::hurt::stepped_at(world) };
    crate::clocks::fixed::set_step(world, Some(at));
    dispatch(world, events);
    crate::clocks::fixed::set_step(world, None);
}

/// `hurt::remove_from_triggers`'s and a death's part for the traps (that fn carries the port tag).
pub fn remove_from_triggers(world: &mut World, player: Entity) {
    let me = ctx::net_id(world, player);
    let mut contents = take_slot::<Contents>(world);
    let mut empty = Vec::new();
    for ((trap, _), held) in &mut contents.0 {
        let before = held.len();
        held.retain(|&o| o != me);
        if before != 0 && held.is_empty() {
            empty.push(*trap);
        }
    }
    put_slot(world, contents);
    let index = &world.resource::<NetIndex>().0;
    let events = empty.into_iter().filter_map(|t| index.get(&NetId(t)).map(|&e| Event::Empty(e))).collect();
    dispatch(world, events);
}
