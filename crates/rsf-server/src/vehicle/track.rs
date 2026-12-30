//! Pinned rigid-body poses (`rsf.pins` `vehicle_tracks`, tools/replay `vehicle_tracks.rs`): a
//! vehicle, hackable crate or other body moves as vanilla's rigidbody moved it. A saved (or
//! pinned-world) one is found by uid; a fresh one claims the recorded spawn of its prefab at its
//! own spawn (≤ 1 m, ±1 s). What the moves cause (group switches, the riders carried) is ours.

use std::collections::VecDeque;

use bevy_ecs::prelude::*;
use serde::Deserialize;

use crate::entity::groups::switch_group;
use crate::entity::net_cached::with_query;
use crate::entity::network::{send_network_group_change, send_network_update_position};
use crate::entity::{NetId, NetIndex, Networkable, Transform, colliders};
use crate::gather::pins::SpawnPins;
use crate::math::Vec3;

/// How long after a physics step its poses are stamped, at most (pins' clock).
pub(super) const STEP_STAMP_LAG: f64 = 0.010;

#[derive(Debug, Clone, Copy, Deserialize)]
pub struct StepPin {
    pub t: f64,
    pub pos: [f32; 3],
    pub rot: [f32; 3],
    #[serde(default)]
    pub group: Option<u32>,
    /// A snapshot's recipient (userid; 0: several, or unknown).
    #[serde(default)]
    pub viewer: u64,
}

impl StepPin {
    /// Its position and rotation.
    pub(super) fn pose(&self) -> (Vec3, Vec3) {
        let v = |a: [f32; 3]| Vec3::new(a[0], a[1], a[2]);
        (v(self.pos), v(self.rot))
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct TrackPin {
    pub uid: u64,
    pub prefab: u32,
    #[serde(default)]
    pub at: Option<f64>,
    pub spawn: [f32; 3],
    pub steps: VecDeque<StepPin>,
    /// Pins'-clock times of vanilla's `UpdateClients` RPCs.
    #[serde(default)]
    pub updates: VecDeque<f64>,
    /// A Ballista's riderless gun ticks: `(pins'-clock time, dt f32 bits)`.
    #[serde(default)]
    pub gun_ticks: VecDeque<(f64, u32)>,
    /// Its rigidbody's `PhysImpact` signals: no collision of ours stands for them.
    #[serde(default)]
    pub impacts: VecDeque<(f64, String)>,
    /// Its `Reserved7` flips (`track_pins::StationaryPins`).
    #[serde(default)]
    pub stationary: VecDeque<(f64, bool)>,
    /// Its last pose lands within `REST_QUIET` of the end save (tools/replay `vehicle_tracks`).
    #[serde(default)]
    pub moving_at_save: bool,
    /// Its `GetSpeed` per fixed step (`track_pins::SpeedPins`).
    #[serde(default)]
    pub speeds: VecDeque<(f64, f32)>,
    /// A temp ragdoll's joint states and end (`ragdoll::Pins`).
    #[serde(default)]
    pub joints: VecDeque<super::ragdoll::JointPin>,
    #[serde(default)]
    pub ends: Option<f64>,
    #[serde(default)]
    pub spawn_rot: Option<[f32; 3]>,
}

pub use super::track_pins::{GunTicks, UpdatePins, due_updates};

fn claim(world: &mut World, e: Entity, k: TrackPin) {
    // A fresh body's first pose moves it from its spawn: that fall is its first velocity.
    let spawn = k.at.map(|t| StepPin { t, pos: k.spawn, rot: [0.0; 3], group: None, viewer: 0 });
    let last_step = (!k.moving_at_save).then(|| k.steps.back().map(|s| s.t));
    let mut ent = world.entity_mut(e);
    let ragdoll = super::ragdoll::Pins::new(k.joints, k.ends);
    ent.insert((Track(k.steps, None, spawn, None, Default::default(), ragdoll, None), super::track_sends::OwnSend::default()));
    if !k.updates.is_empty() {
        ent.insert(UpdatePins(k.updates));
    }
    if !k.gun_ticks.is_empty() {
        ent.insert(GunTicks(k.gun_ticks));
    }
    if !k.speeds.is_empty() {
        ent.insert(super::track_pins::SpeedPins(k.speeds));
    }
    if !k.impacts.is_empty() {
        ent.insert(crate::item_physics::effects::PinnedImpacts(k.impacts));
    }
    super::track_pins::claim_stationary(world, e, k.stationary, last_step);
}

/// The poses still to come; the last one applied (pins' clock), the velocity it implies, and a
/// helicopter body's sleep (`engine::pinned_wake`; kept here: no component insert mid-replay), a
/// temp ragdoll's pins, the body's other pose during a frame (`track_step`).
#[derive(Component, Debug, Clone, Default)]
pub struct Track(
    VecDeque<StepPin>,
    Option<f64>,
    Option<StepPin>,
    pub(super) Option<rsf_physics::Vec3>,
    pub rsf_vehicle::body_sleep::BodySleep,
    pub(super) super::ragdoll::Pins,
    pub(super) Option<(Vec3, Vec3)>,
);

impl Track {
    /// The body's velocity while it moves (`None` at rest): the `linearVelocity` the next
    /// FixedUpdate sees, the last step's move / dt.
    pub fn velocity(&self) -> Option<rsf_physics::Vec3> {
        self.3
    }

    /// Unseen after a recorded pose: its velocity expired.
    pub fn unobserved(&self) -> bool { self.3.is_none() && self.1.is_some() }

    /// A snapshot step (a `SendNetworkUpdate`) still to come at exactly `t`.
    pub(super) fn snapshot_at(&self, t: f64) -> bool {
        self.0.iter().any(|s| s.t == t && s.group.is_some())
    }

    /// The last pose still to come by `t`.
    pub(super) fn last_due(&self, t: f64) -> Option<StepPin> {
        self.0.iter().take_while(|s| s.t <= t).last().copied()
    }
}

/// A pinned body whose last pose came this recently is moving (vanilla's rigidbody sends
/// `EntityPosition` every network tick while awake, none once asleep).
const MOVING_WINDOW: f64 = 0.25;

/// port: BaseEntity.ShouldUseCastNoClipChecks' base rule (`GetWorldVelocity().magnitude > 0`)
/// for pinned bodies: the ones moved within [`MOVING_WINDOW`].
#[crate::probe::hit]
pub fn moving(world: &mut World) -> Vec<NetId> {
    let Some(t) = crate::populate::pinned::clock(world) else { return Vec::new() };
    with_query::<(&Networkable, &Track), (), _>(world, |q, world| {
        q.iter(world).filter(|(_, tr)| tr.1.is_some_and(|m| t - m <= MOVING_WINDOW)).map(|(n, _)| n.id).collect()
    })
}

/// The saved vehicles' tracks were handed out.
#[derive(Resource)]
struct SavedClaimed;

const SPAWN_DISTANCE: f32 = 1.0;
const SPAWN_TIME: f64 = 1.0;

fn take(world: &mut World, pick: impl Fn(&TrackPin) -> bool) -> Option<TrackPin> {
    let mut pins = world.get_resource_mut::<SpawnPins>()?;
    let q = &mut pins.vehicles.vehicle_tracks;
    let i = q.iter().position(pick)?;
    Some(q.remove(i))
}

/// The spawn pose of a fresh body [`claim_fresh`] already moved to its later sighting: vanilla's
/// `OnParentSpawning` children were parented before that fall.
pub fn spawn_pose(world: &World, e: Entity) -> Option<(Vec3, rsf_physics::Quat)> {
    let at = world.get::<Pending>(e)?.at;
    let q = world.get::<crate::entity::bounds::StoredRotation>(e)?.q;
    Some((at, q))
}

/// A fresh vehicle's `ServerInit` in a replay: the recorded spawn it is.
pub fn claim_fresh(world: &mut World, e: Entity) {
    // a thrown body (a recorder's whole ServerInit runs) falls by its own pins: weapons::body_pins
    if world.get::<crate::weapons::flight::Body>(e).is_some() {
        return;
    }
    let Some(t) = crate::populate::pinned::clock(world) else { return };
    let (Some(n), Some(tf)) = (world.get::<Networkable>(e), world.get::<Transform>(e)) else { return };
    let (prefab, p, uid) = (n.prefab_id, tf.position, n.id.0);
    let near = |s: [f32; 3]| ((s[0] - p.x).powi(2) + (s[1] - p.y).powi(2) + (s[2] - p.z).powi(2)).sqrt() <= SPAWN_DISTANCE;
    // Only a helicopter's unrecorded fall matters (its kill triggers): it waits for a later sighting.
    let heli = world.resource::<crate::truth::Prefabs>().get(prefab).is_some_and(|p| p.is("BaseHelicopter"));
    let soon = |a: f64| (a - t).abs() <= SPAWN_TIME && (a <= t || !heli);
    // A pinned runtime-world entity placed after the clock started keeps vanilla's uid.
    let pin = take(world, |k| k.prefab == prefab && k.at.is_none() && k.uid == uid)
        .or_else(|| take(world, |k| k.prefab == prefab && k.at.is_some_and(soon) && near(k.spawn)));
    if let Some(k) = pin {
        claim(world, e, k);
        return;
    }
    // Vanilla's body was falling until first seen, however soon (hunt-12 s21: a scrap heli's kill
    // triggers on the players it was spawned beside, first seen 0.45 s later).
    let later = world.get_resource::<SpawnPins>().and_then(|pins| {
        let k = pins.vehicles.vehicle_tracks.iter().find(|k| {
            k.prefab == prefab && k.at.is_some_and(|a| a > t && a - t <= LATE_SIGHTING) && near(k.spawn)
        })?;
        let (pos, rot) = k.steps.front().map_or((k.spawn, k.spawn_rot), |s| (s.pos, Some(s.rot)));
        Some((pos, rot, k.stationary.front().map(|s| s.1)))
    });
    let Some((pos, rot, still)) = later else { return };
    world.entity_mut(e).insert(Pending { since: t, at: p });
    // Its unrecorded fall's end (pose and `Reserved7` as first seen) is the best guess of where it is meanwhile
    // (colliders included); the sighting's snapshot can go out a frame before its claim (r14: 4 ms).
    if let Some(mut tf) = world.get_mut::<Transform>(e) {
        tf.position = Vec3::new(pos[0], pos[1], pos[2]);
        if let Some(r) = rot {
            tf.rotation = Vec3::new(r[0], r[1], r[2]);
        }
    }
    colliders::move_colliders(world, e);
    if let Some(on) = still {
        crate::base::flags::set_local(world, e, crate::base::flags::RESERVED7, on);
    }
}

/// How long after its spawn vanilla's clients may first see a fresh body (s27 hunt-10: a scrap
/// heli spawned onto a player who died at once, first seen 1.5 s later by the respawned one).
const LATE_SIGHTING: f64 = 5.0;

/// A fresh body whose recorded track starts after its spawn: until then vanilla's body was in
/// its unrecorded spawn fall (`falling`).
#[derive(Component, Debug, Clone, Copy)]
pub struct Pending {
    since: f64,
    at: Vec3,
}

/// Whether `e` is a fresh body still in its unrecorded spawn fall.
pub fn falling(world: &World, e: Entity) -> bool {
    world.get::<Pending>(e).is_some()
}

/// The pending bodies whose recorded track starts now take it.
fn claim_pending(world: &mut World, t: f64) {
    let pending: Vec<(Entity, u32, Pending)> =
        with_query::<(Entity, &Networkable, &Pending), (), _>(world, |q, world| q.iter(world).map(|(e, n, p)| (e, n.prefab_id, *p)).collect());
    for (e, prefab, p) in pending {
        let near = |s: [f32; 3]| ((s[0] - p.at.x).powi(2) + (s[1] - p.at.y).powi(2) + (s[2] - p.at.z).powi(2)).sqrt() <= SPAWN_DISTANCE;
        if let Some(k) = take(world, |k| k.prefab == prefab && k.at.is_some_and(|a| a <= t && a > p.since) && near(k.spawn)) {
            world.entity_mut(e).remove::<Pending>();
            claim(world, e, k);
        } else if t - p.since > LATE_SIGHTING {
            world.entity_mut(e).remove::<Pending>();
        }
    }
}

/// Once the pins' clock runs: the saved vehicles' tracks, by uid.
fn claim_saved(world: &mut World) {
    world.insert_resource(SavedClaimed);
    let saved: Vec<TrackPin> = match world.get_resource_mut::<SpawnPins>() {
        Some(mut p) => {
            let (s, rest) = std::mem::take(&mut p.vehicles.vehicle_tracks).into_iter().partition(|k| k.at.is_none());
            p.vehicles.vehicle_tracks = rest;
            s
        }
        None => return,
    };
    let mut later = Vec::new();
    for k in saved {
        match world.resource::<NetIndex>().0.get(&NetId(k.uid)).copied() {
            Some(e) if world.get::<Networkable>(e).is_some_and(|n| n.prefab_id == k.prefab) => claim(world, e, k),
            _ => later.push(k),
        }
    }
    // Not spawned yet: `claim_fresh` finds it by uid.
    if let Some(mut p) = world.get_resource_mut::<SpawnPins>() {
        p.vehicles.vehicle_tracks.extend(later);
    }
}

/// Per frame: each tracked vehicle takes the poses now due.
pub fn frame(world: &mut World) {
    let Some(t) = crate::populate::pinned::clock(world) else { return };
    if !world.contains_resource::<SavedClaimed>() {
        super::unseen_moves::place_all(world);
        claim_saved(world);
    }
    claim_pending(world, t);
    // A step's pose is stamped a few ms after the step, still in its frame; vanilla's later
    // frame work (hurt `OnTick` kills) sees it (clocks3-loot-s30: stamp +5.8 ms, attackerDistance).
    // Gotcha: not a Ballista's: its riderless gun's pinned ticks aim at the stamped pose
    // (social2-lootcountdowns-s23 gun 37120: vanilla's ClampYaw runs match only that).
    let lag = if super::hurt::physics_stepped(world) { STEP_STAMP_LAG } else { 0.0 };
    let mut due: Vec<(u64, Entity, Vec<StepPin>)> = Vec::new();
    with_query::<(Entity, &Networkable, &mut Track, Has<GunTicks>), (), _>(world, |q, world| {
        take_due_steps(q.iter_mut(world).map(|(e, n, tr, gun)| (e, n, tr, if gun { t } else { t + lag })), &mut due);
    });
    due.sort_unstable_by_key(|d| d.0);
    for (e, s) in due.into_iter().flat_map(|(_, e, steps)| steps.into_iter().map(move |s| (e, s))) {
        pose(world, e, &s);
    }
}

/// Each track's poses due at its `t`, consumed, with its velocity estimates updated.
fn take_due_steps<'a>(tracks: impl Iterator<Item = (Entity, &'a Networkable, Mut<'a, Track>, f64)>, due: &mut Vec<(u64, Entity, Vec<StepPin>)>) {
    for (e, n, mut tr, t) in tracks {
        let mut steps = Vec::new();
        while tr.0.front().is_some_and(|s| s.t <= t) {
            steps.extend(tr.0.pop_front());
        }
        if let Some(&last) = steps.last() {
            let p = |s: &StepPin| rsf_physics::v3(s.pos[0], s.pos[1], s.pos[2]);
            let vel = |q: Option<StepPin>, s: &StepPin| q.filter(|q| s.t > q.t).map(|q| (p(s) - p(&q)) * (1.0 / (s.t - q.t) as f32));
            let prev = if steps.len() > 1 { Some(steps[steps.len() - 2]) } else { tr.2 };
            tr.3 = vel(prev, &last);
            tr.1 = Some(t);
            tr.2 = Some(last);
            due.push((n.id.0, e, steps));
        } else if tr.1.is_none_or(|m| t - m > MOVING_WINDOW) {
            tr.3 = None;
        }
    }
}

pub(super) fn pose_of(world: &World, e: Entity) -> Option<(Vec3, Vec3)> {
    world.get::<Transform>(e).map(|tf| (tf.position, tf.rotation))
}

/// Body and colliders to a recorded pose, nothing sent.
pub(super) fn place(world: &mut World, e: Entity, pose: (Vec3, Vec3)) {
    if let Some(mut tf) = world.get_mut::<Transform>(e) {
        (tf.position, tf.rotation) = pose;
    }
    colliders::move_colliders(world, e);
}

/// A recorded pose: moved there; a snapshot step moves it into its recorded group and is a
/// `SendNetworkUpdate`, a position step a `SendNetworkUpdate_Position`.
fn pose(world: &mut World, e: Entity, s: &StepPin) {
    #[cfg(feature = "physx")]
    if super::car_px::reference(world, e, s.t, s.pos, s.rot)
        || crate::item_physics::physx::boat::reference(world, e, s.t, s.pos)
        || crate::item_physics::physx::parachute::holds(world, e)
        || crate::item_physics::physx::holds_ride(world, e)
    {
        return;
    }
    place(world, e, s.pose());
    let Some(g) = s.group else {
        send_network_update_position(world, e);
        return;
    };
    if switch_group(world, e, g) {
        send_network_group_change(world, e);
        for c in children(world, e) {
            switch_group(world, c, g);
        }
    }
    super::track_sends::step_send(world, e, s.viewer);
}

/// Every entity parented (at any depth) to `root`.
fn children(world: &mut World, root: Entity) -> Vec<Entity> {
    let all: Vec<Entity> = world.query::<(Entity, &Networkable)>().iter(world).map(|(e, _)| e).collect();
    let mut out = Vec::new();
    let mut frontier = vec![root];
    while let Some(p) = frontier.pop() {
        for &c in &all {
            if super::parent_of(world, c) == Some(p) {
                out.push(c);
                frontier.push(c);
            }
        }
    }
    out
}
