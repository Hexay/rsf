//! Pinned Gen2 animals after their track ends: the recording sees an animal only while it is in a
//! viewer's network range, but vanilla's HerdTap `gen2_state` records (docs/server/AI.md § Trace)
//! keep its pose at every state entry. While a puppet is hidden (before its first sighting, or
//! after it left the viewers) or once its track is spent, ours moves it silently to each entry's
//! pose at its `Time.time`, so live brains still see it where vanilla's were (a deer fleeing a
//! wolf out of the bot's view). No network traffic: no viewer had it in vanilla either.

use std::collections::VecDeque;

use bevy_ecs::prelude::*;

use crate::entity::{Transform, colliders};
use crate::gather::pins::SpawnPins;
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

#[derive(Resource, Default)]
pub struct Shadows(VecDeque<Shadow>);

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
    world.insert_resource(Shadows(out.into()));
}

/// Where puppet `uid`, created now, was in vanilla: its first recorded state's place.
pub fn born(world: &World, uid: u64) -> Option<Vec3> {
    world.get_resource::<Shadows>()?.0.iter().find(|s| s.uid == uid).map(|s| vec3(s.pos))
}

/// Each frame, after the pinned events: due entries of puppets whose track is spent.
pub fn frame(world: &mut World, tracked: impl Fn(&World, u64) -> bool) {
    let now = world.resource::<SimTime>().now.as_secs_f64();
    let mut due = Vec::new();
    if let Some(mut s) = world.get_resource_mut::<Shadows>() {
        while s.0.front().is_some_and(|x| x.tt <= now) {
            due.extend(s.0.pop_front());
        }
    }
    for s in due {
        let Some(e) = crate::entity::id_pins::pinned_entity(world, s.uid) else { continue };
        state_flags(world, e, &s);
        // A hidden puppet (no viewer yet, or gone to Limbo) would otherwise wait at its first sighting.
        if tracked(world, s.uid) && world.get::<crate::entity::saved::LimitNetworking>(e).is_none() {
            continue;
        }
        if let Some(mut tf) = world.get_mut::<Transform>(e) {
            tf.position = vec3(s.pos);
            tf.rotation = vec3(s.rot);
        }
        colliders::move_colliders(world, e);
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
