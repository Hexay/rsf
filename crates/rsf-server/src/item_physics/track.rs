//! Pinned dropped-body poses (`rsf.pins` `item_tracks`, tools/replay `item_tracks.rs`): a dropped
//! item, bag or corpse moves as vanilla's rigidbody moved it, in place of our sphere — which
//! neither rotates nor tumbles (docs/server/METABOLISM.md § Dropped items). A saved one is found
//! by uid; a fresh one by the uid its `impacts` match recorded, else it claims the recorded spawn
//! of its prefab (≤ 1 m, ±1 s). Its position ticks are ours, sending the pinned poses.

use std::collections::VecDeque;

use bevy_ecs::prelude::*;
use serde::Deserialize;

use super::ItemBody;
use super::merge::PinnedBody;
use super::net_position::PositionTick;
use crate::entity::{NetId, NetIndex, Networkable, Transform};
use crate::gather::pins::SpawnPins;
use crate::math::Vec3;

#[derive(Debug, Clone, Copy, Deserialize)]
pub struct StepPin {
    pub t: f64,
    pub pos: [f32; 3],
    pub rot: [f32; 3],
    /// The send's frame `Time.time`, when the tap recorded it: vanilla's transform held the pose
    /// from that frame's start (its FixedUpdate), before the frame's sends.
    #[serde(default)]
    pub tt: Option<f32>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TrackPin {
    pub uid: u64,
    pub prefab: u32,
    #[serde(default)]
    pub at: Option<f64>,
    pub spawn: [f32; 3],
    /// A corpse's dead entity (`corpse.parentID`).
    #[serde(default)]
    pub parent: Option<u64>,
    pub steps: VecDeque<StepPin>,
}

/// The recorded poses still to come.
#[derive(Component, Debug, Clone, Default)]
pub struct Track(VecDeque<StepPin>);

/// The saved bodies' tracks were handed out.
#[derive(Resource)]
struct SavedClaimed;

const SPAWN_DISTANCE: f32 = 1.0;
const SPAWN_TIME: f64 = 1.0;

fn take(world: &mut World, pick: impl Fn(&TrackPin) -> bool) -> Option<TrackPin> {
    let mut pins = world.get_resource_mut::<SpawnPins>()?;
    let q = &mut pins.stream.item_tracks;
    let i = q.iter().position(pick)?;
    Some(q.swap_remove(i))
}

/// The body follows `pin` from now: our sphere no longer moves it. A saved bag or corpse gets the
/// position tick its moving rigidbody runs (`syncPosition`).
fn claim(world: &mut World, e: Entity, pin: TrackPin) {
    let mut ent = world.entity_mut(e);
    ent.remove::<ItemBody>();
    ent.insert(Track(pin.steps));
    if world.get::<PositionTick>(e).is_none() {
        super::net_position::start_with(world, e, super::net_position::RATE, false);
    }
}

/// A fresh body in a replay (after `launch`'s `impacts` match or `settle`): the recorded spawn
/// it is.
pub fn claim_fresh(world: &mut World, e: Entity) {
    if let Some(k) = take_fresh(world, e) {
        claim(world, e, k);
    }
}

/// The recorded track of fresh body `e`, taken from the pins.
pub fn take_fresh(world: &mut World, e: Entity) -> Option<TrackPin> {
    let t = crate::populate::pinned::clock(world)?;
    let (Some(n), Some(tf)) = (world.get::<Networkable>(e), world.get::<Transform>(e)) else { return None };
    let (prefab, p) = (n.prefab_id, tf.position);
    let near = |s: [f32; 3]| (rsf_physics::v3(s[0], s[1], s[2]) - rsf_physics::Vec3::from(p)).length() <= SPAWN_DISTANCE;
    // A corpse of an entity both sides share is its own, wherever ours died (livestock drift).
    let parent = world.get::<crate::entity::saved::Restored>(e).and_then(|r| r.0.corpse.as_ref()).map(|c| c.parent_id.0).filter(|&p| p != 0);
    if let Some(p) = parent
        && let Some(k) = take(world, |k| k.at.is_some() && k.prefab == prefab && k.parent == Some(p))
    {
        return Some(k);
    }
    match world.get::<PinnedBody>(e).map(|b| b.0) {
        Some(uid) => take(world, |k| k.at.is_some() && k.uid == uid),
        None => take(world, |k| k.prefab == prefab && k.at.is_some_and(|a| (a - t).abs() <= SPAWN_TIME) && near(k.spawn)),
    }
}

/// The poses `e` still had to follow; it follows them no more.
pub fn take_track(world: &mut World, e: Entity) -> Option<VecDeque<StepPin>> {
    world.entity_mut(e).take::<Track>().map(|t| t.0)
}

/// Once the pins' clock runs: the saved bodies' tracks, by uid.
fn claim_saved(world: &mut World) {
    world.insert_resource(SavedClaimed);
    let saved: Vec<TrackPin> = match world.get_resource_mut::<SpawnPins>() {
        Some(mut p) => {
            let (s, rest) = std::mem::take(&mut p.stream.item_tracks).into_iter().partition(|k| k.at.is_none());
            p.stream.item_tracks = rest;
            s
        }
        None => return,
    };
    for k in saved {
        if let Some(&e) = world.resource::<NetIndex>().0.get(&NetId(k.uid))
            && world.get::<Networkable>(e).is_some_and(|n| n.prefab_id == k.prefab)
        {
            claim(world, e, k);
        }
    }
}

/// Per tracked body (query order), how many of its leading steps are due at pins' second `t`: on
/// its send frame when the grid places it, else by stamp.
fn due_steps(world: &mut World, t: f64) -> Vec<(Entity, usize)> {
    let now = world.resource::<crate::sim::SimTime>().now;
    crate::entity::net_cached::with_query::<(Entity, &Track), (), _>(world, |q, w| {
        let grid = w.get_resource::<crate::clocks::grid::FrameGrid>();
        let due = |s: &StepPin| match s.tt.zip(grid).and_then(|(tt, g)| g.at_time(tt)) {
            Some(frame) => frame <= now,
            None => s.t <= t,
        };
        q.iter(w).map(|(e, tr)| (e, tr.0.iter().take_while(|s| due(s)).count())).filter(|&(_, n)| n > 0).collect()
    })
}

/// Each tracked body takes the last pose now due; a changed pose is `transform.hasChanged` for
/// its position tick.
pub fn run(world: &mut World) {
    let Some(t) = crate::populate::pinned::clock(world) else { return };
    if !world.contains_resource::<SavedClaimed>() {
        claim_saved(world);
    }
    let due = due_steps(world, t);
    let moved = crate::entity::net_cached::with_query::<(Entity, &mut Track, &mut Transform, Option<&mut PositionTick>), (), _>(world, |q, w| {
        let mut moved = Vec::new();
        for &(e, n) in &due {
            let Ok((e, mut tr, mut tf, tick)) = q.get_mut(w, e) else { continue };
            let Some(s) = tr.0.drain(..n).next_back() else { continue };
            let (pos, rot) = (Vec3::new(s.pos[0], s.pos[1], s.pos[2]), Vec3::new(s.rot[0], s.rot[1], s.rot[2]));
            if tf.position == pos && tf.rotation == rot {
                continue;
            }
            tf.position = pos;
            tf.rotation = rot;
            if let Some(mut tick) = tick {
                tick.changed = true;
            }
            moved.push(e);
        }
        moved
    });
    for e in moved {
        crate::entity::colliders::move_colliders(world, e);
    }
}
