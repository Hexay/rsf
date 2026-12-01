//! A replayed window's standing bonus games (`rsf.pins` `standing`, tools/replay `standing.rs`):
//! ore hotspots and tree X markers vanilla never saves, alive when its window opened, re-made with
//! their uids and linked to their nodes, with each node's bonus state and timers, so a window
//! opening mid-game (a checkpoint, docs/net/REPLAY.md § Checkpoints) plays on as vanilla's did.

use bevy_ecs::prelude::*;
use serde::Deserialize;

use super::ore::OreState;
use super::ore_spot::HotspotOwner;
use super::pins::SpawnPins;
use super::tree::TreeState;
use crate::entity::invoke::Invoke;
use crate::entity::{NetId, NetIds, spawn};
use crate::math::Vec3;
use crate::sim::SimTime;

#[derive(Deserialize, Debug, Clone, Default)]
pub struct StandingPins {
    #[serde(default)]
    standing: Standing,
}

#[derive(Deserialize, Debug, Clone, Default)]
struct Standing {
    #[serde(default)]
    spots: Vec<Spot>,
    #[serde(default)]
    nodes: Vec<Node>,
}

#[derive(Deserialize, Debug, Clone)]
struct Spot {
    uid: u64,
    node: u64,
    prefab: u32,
    pos: [f32; 3],
    rot: [f32; 3],
}

/// Pins' clock seconds (negative: before the window) for the times.
#[derive(Deserialize, Debug, Clone)]
struct Node {
    node: u64,
    #[serde(default)]
    ore_killed: i32,
    #[serde(default)]
    tree_bonus: i32,
    last_hit: Option<f64>,
    /// `StopBonusGame`, still pending when the window opened.
    stop_at: Option<f64>,
    #[serde(default)]
    birds: u32,
    next_birds: Option<f64>,
}

fn node_entity(world: &World, uid: u64) -> Option<Entity> {
    crate::entity::id_pins::pinned_entity(world, uid)
}

/// Startup (`populate::pinned::init`): the spots, linked, and the bonus counts.
pub fn place(world: &mut World) {
    let Some(s) = world.get_resource::<SpawnPins>().map(|p| p.standing.standing.clone()) else { return };
    for sp in &s.spots {
        let Some(node) = node_entity(world, sp.node) else { continue };
        world.resource_mut::<NetIds>().register(NetId(sp.uid));
        let one = Vec3::new(1.0, 1.0, 1.0);
        let [p, r] = [sp.pos, sp.rot].map(|v| Vec3::new(v[0], v[1], v[2]));
        let Some(h) = spawn::spawn_prefab_as(world, Some(NetId(sp.uid)), sp.prefab, p, r, one) else { continue };
        if let Some(mut o) = world.get_mut::<OreState>(node) {
            o.hotspot = Some(NetId(sp.uid));
            world.entity_mut(h).insert(HotspotOwner(node));
        } else if let Some(mut t) = world.get_mut::<TreeState>(node) {
            t.marker = Some(NetId(sp.uid));
        }
    }
    for n in &s.nodes {
        let Some(e) = node_entity(world, n.node) else { continue };
        if let Some(mut o) = world.get_mut::<OreState>(e) {
            o.bonuses_killed = n.ore_killed;
        }
        if let Some(mut t) = world.get_mut::<TreeState>(e) {
            t.bonus_level = n.tree_bonus;
            t.bird_cycle = n.birds;
        }
    }
    tracing::info!("standing: {} bonus spots, {} nodes from before the window", s.spots.len(), s.nodes.len());
}

/// The pins' clock starting (`populate::pinned::start_clock`): the nodes' times onto the sim clock.
pub fn start_clock(world: &mut World) {
    let Some(s) = world.get_resource::<SpawnPins>().map(|p| p.standing.standing.clone()) else { return };
    let now = world.resource::<SimTime>().seconds();
    let at = |t: f64| now + t as f32;
    let real = crate::sim::real_time(world, now);
    for n in &s.nodes {
        let Some(e) = node_entity(world, n.node) else { continue };
        if let Some(mut t) = world.get_mut::<TreeState>(e) {
            t.last_hit_time = n.last_hit.map_or(0.0, at);
            t.next_bird_time = n.next_birds.map_or(0.0, |b| real + b as f32);
            if let Some(stop) = n.stop_at {
                crate::entity::invoke_lockstep::invoke(world, e, Invoke::StopBonusGame, stop as f32);
            }
        }
    }
}
