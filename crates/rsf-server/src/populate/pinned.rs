//! A recording's runtime world (`rsf.pins`, gather::pins) in place of the populations' rolls:
//! its population-spawned entities with their net ids, at startup or at their time; its
//! destroyed saved entities removed. Vanilla rolls them with `UnityEngine.Random`.

use bevy_ecs::prelude::*;

use super::{Env, Spawner, place};
use crate::entity::player::{Player, flags};
use crate::entity::{NetId, NetIds, NetIndex, Transform, kill};
use crate::gather::pins::{SpawnPins, WorldPin};
use crate::physics::Physics;
use crate::sim::SimTime;

/// Pins with an `at`, latest first; their clock starts when the first player is in game.
#[derive(Resource, Debug, Default)]
pub struct Delayed {
    start: Option<f32>,
    queue: Vec<WorldPin>,
}

/// Startup: the saved entities the recording had destroyed are killed, every pinned uid is
/// reserved and the ones without `at` spawned.
pub fn init(world: &mut World) {
    let pins = world.resource::<SpawnPins>().clone();
    for uid in &pins.gone {
        if let Some(e) = world.resource::<NetIndex>().0.get(&NetId(*uid)).copied() {
            kill::kill(world, e);
        }
    }
    if let Some(max) = pins.world.iter().map(|p| p.uid).max() {
        world.resource_mut::<NetIds>().register(NetId(max));
    }
    let (mut later, now): (Vec<WorldPin>, Vec<WorldPin>) =
        pins.world.iter().partition(|p| p.at.is_some());
    let placed = spawn(world, &now);
    tracing::info!(
        "pins: {placed}/{} recorded entities placed, {} later, {} saved ones removed",
        now.len(),
        later.len(),
        pins.gone.len()
    );
    later.sort_by(|a, b| b.at.unwrap_or(0.0).total_cmp(&a.at.unwrap_or(0.0)));
    world.insert_resource(Delayed { start: None, queue: later });
}

/// Each spawn tick: the delayed pins whose time has come.
pub fn tick(world: &mut World) {
    let now = world.resource::<SimTime>().seconds();
    if world.get_resource::<Delayed>().is_none_or(|d| d.queue.is_empty()) {
        return;
    }
    let start = match world.resource::<Delayed>().start {
        Some(t) => t,
        None => {
            let mut q = world.query::<&Player>();
            if !q.iter(world).any(|p| !p.has(flags::RECEIVING_SNAPSHOT)) {
                return;
            }
            world.resource_mut::<Delayed>().start = Some(now);
            now
        }
    };
    let mut due = Vec::new();
    let mut d = world.resource_mut::<Delayed>();
    while d.queue.last().is_some_and(|p| p.at.unwrap_or(0.0) as f32 <= now - start) {
        due.extend(d.queue.pop());
    }
    let placed = spawn(world, &due);
    if placed > 0 {
        tracing::debug!("pins: {placed}/{} recorded entities placed at {:.1}s", due.len(), now - start);
    }
}

/// Spawns pins whose prefab a run population has, as one of it; returns how many.
fn spawn(world: &mut World, pins: &[WorldPin]) -> usize {
    if pins.is_empty() {
        return 0;
    }
    let Some(mut s) = world.remove_resource::<Spawner>() else {
        return 0;
    };
    let phys = world.resource::<Physics>().clone();
    let layers = s.layers.clone();
    let w = Env {
        phys: &phys,
        layers: &layers,
    };
    let mut placed = 0;
    for p in pins {
        let pops = &s.handler.populations;
        let Some(i) = pops.iter().position(|q| q.prefabs.iter().any(|e| e.id == p.prefab)) else {
            continue;
        };
        if world.resource::<NetIndex>().0.contains_key(&NetId(p.uid)) {
            tracing::warn!("pins: uid {} is taken; not placed", p.uid);
            continue;
        }
        let (position, rotation) = p.pose();
        let tf = Transform { position, rotation };
        let id = pops[i].def.filename_string_id;
        if place(world, Some(NetId(p.uid)), p.prefab, tf, id, &w) {
            s.handler.add_instance(i, p.prefab, position);
            placed += 1;
        }
    }
    world.insert_resource(s);
    placed
}
