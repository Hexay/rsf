//! Pinned Gen2 animals after their track ends: the recording sees an animal only while it is in a
//! viewer's network range, but vanilla's HerdTap `gen2_state` records (docs/server/AI.md § Trace)
//! keep its pose at every state entry. While a puppet is hidden (before its first sighting, or
//! after it left the viewers) or once its track is spent, ours moves it silently to each entry's
//! pose at its `Time.time`, so live brains still see it where vanilla's were (a deer fleeing a
//! wolf out of the bot's view). No network traffic: no viewer had it in vanilla either.
//! One spawned inside the window starts at its recorded birth and follows its entries, group and
//! all, until its track begins: ours' groups say who sees it.

use std::collections::{HashMap, VecDeque};

use bevy_ecs::prelude::*;

use crate::entity::{Transform, colliders};
use crate::gather::pins::{SpawnPins, WorldPin};
use crate::math::Vec3;
use crate::sim::SimTime;

struct Shadow {
    tt: f64,
    uid: u64,
    pos: [u32; 3],
    rot: [u32; 3],
    /// Deactivated set (entering State_Deactivate) or cleared (leaving it).
    deactivated: Option<bool>,
    /// Leaving State_Interested (its exit clears Interested; it sets it mid-state, unrecorded).
    left_interest: bool,
}

/// A puppet's first recorded entry: as vanilla spawned it, when that was inside the window.
#[derive(Clone, Copy)]
pub struct Birth {
    pub tt: f32,
    pub pos: Vec3,
    pub rot: Vec3,
}

#[derive(Resource, Default)]
pub struct Shadows {
    due: VecDeque<Shadow>,
    births: HashMap<u64, Birth>,
}

fn vec3(a: [u32; 3]) -> Vec3 {
    Vec3::new(f32::from_bits(a[0]), f32::from_bits(a[1]), f32::from_bits(a[2]))
}

/// Startup (`puppet::init`): the puppets' recorded state entries, in time order.
pub fn init(world: &mut World, puppets: &[u64]) {
    let Some(pins) = world.get_resource::<SpawnPins>() else { return };
    let mut out: Vec<Shadow> = Vec::new();
    for (k, q) in &pins.clocks.gen2_state {
        let Some(uid) = k.parse::<u64>().ok().filter(|u| puppets.contains(u)) else { continue };
        let mut prev: Option<&str> = None;
        for r in q.iter().filter(|r| r.state.as_deref() != Some("Dead")) {
            let state = r.state.as_deref();
            let deactivated = match (prev == Some("Deactivate"), state == Some("Deactivate")) {
                (_, true) => Some(true),
                (true, false) => Some(false),
                _ => None,
            };
            let left_interest = prev == Some("Interested") && state != prev;
            prev = state.or(prev);
            if let (Some(tt), Some(pos), Some(rot)) = (r.tt, r.pos, r.rot) {
                out.push(Shadow { tt: f64::from(f32::from_bits(tt)), uid, pos, rot, deactivated, left_interest });
            }
        }
    }
    // Gotcha: gen2_state is a HashMap; ties in tt need the uid or their move order (and so the brains' table order) varies per run
    out.sort_by(|a, b| a.tt.total_cmp(&b.tt).then(a.uid.cmp(&b.uid)));
    let mut births = HashMap::new();
    for s in &out {
        births.entry(s.uid).or_insert(Birth { tt: s.tt as f32, pos: vec3(s.pos), rot: vec3(s.rot) });
    }
    world.insert_resource(Shadows { due: out.into(), births });
}

pub fn born(world: &World, uid: u64) -> Option<Birth> {
    world.get_resource::<Shadows>()?.births.get(&uid).copied()
}

/// The pose pin `p` spawns at. Gotcha: its own is its first sighting, which can be a minute and 100 m from an animal's birth.
pub fn spawn_pose(world: &World, p: &WorldPin) -> (Vec3, Vec3) {
    born(world, p.uid).filter(|_| p.at.is_some()).map_or_else(|| p.pose(), |b| (b.pos, b.rot))
}

/// Where a puppet is in its pinned track.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Track {
    /// None of its events ran yet.
    Waiting,
    Running,
    Spent,
}

/// Each frame, after the pinned events: due entries of puppets whose track is spent, or waits in a group of its own.
pub fn frame(world: &mut World, track: impl Fn(&World, u64) -> Track) {
    let now = world.resource::<SimTime>().now.as_secs_f64();
    let mut due = Vec::new();
    if let Some(mut s) = world.get_resource_mut::<Shadows>() {
        while s.due.front().is_some_and(|x| x.tt <= now) {
            due.extend(s.due.pop_front());
        }
    }
    for s in due {
        let Some(e) = crate::entity::id_pins::pinned_entity(world, s.uid) else { continue };
        state_flags(world, e, &s);
        // A hidden puppet (no viewer yet, or gone to Limbo) would otherwise wait at its first sighting.
        let hidden = world.get::<crate::entity::saved::LimitNetworking>(e).is_some();
        let track = track(world, s.uid);
        if track == Track::Running && !hidden {
            continue;
        }
        if let Some(mut tf) = world.get_mut::<Transform>(e) {
            tf.position = vec3(s.pos);
            tf.rotation = vec3(s.rot);
        }
        colliders::move_colliders(world, e);
        if track == Track::Waiting && !hidden {
            crate::entity::regroup::update_world_entity_group(world, e);
        }
    }
}

/// A state entry's FSM-set flags on a puppet, seen or not (unsent: a viewer's are its pinned
/// snapshots').
fn state_flags(world: &mut World, e: Entity, s: &Shadow) {
    use crate::base::flags::{RESERVED8, RESERVED12, set_local};
    let Some(n) = world.get::<crate::entity::Networkable>(e) else { return };
    let mask = world.resource::<crate::truth::Prefabs>().get(n.prefab_id).map_or(0, super::pins::brain_flags);
    if let Some(on) = s.deactivated.filter(|_| mask & RESERVED12 != 0) {
        set_local(world, e, RESERVED12, on);
    }
    if s.left_interest && mask & RESERVED8 != 0 {
        set_local(world, e, RESERVED8, false);
    }
}
