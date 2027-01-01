//! Temp ragdolls (`BasePlayer.Ragdoll`, `BaseRagdoll`): a player thrown off a mount rides a
//! `player_temp_ragdoll` until it stops. Its server-simulated `Ragdoll` is not ported: a replay's
//! `vehicle_tracks` track pins its poses, its joint states (`JointPin`) and its end (`ends`,
//! `StopRagdolling`); unpinned it lies where it spawned until `OnPlayerMounted`'s 10 s invoke.

use std::collections::VecDeque;

use bevy_ecs::prelude::*;
use rsf_proto::Message;
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, Ragdoll, TemporaryRagdoll};
use serde::Deserialize;

use super::mount::{Mounted, mounted_on};
use crate::entity::antihack::AntiHack;
use crate::entity::network::send_network_update_immediate;
use crate::entity::player::Player;
use crate::entity::player_flags::pf;
use crate::entity::save::SaveInfo;
use crate::entity::sash::set_player_flag;
use crate::entity::{Networkable, Transform};
use crate::math::Vec3;
use crate::truth::Prefabs;

pub const PREFAB: &str = "assets/prefabs/player/player_temp_ragdoll.prefab";

/// `BaseRagdoll.OnPlayerMounted`'s `Invoke(StopRagdolling, 10f)`.
const STOP_AFTER: f32 = 10.0;

/// A snapshot's recorded joints count for ours' send this soon after (pins' clock, one frame).
const SNAPSHOT_SLACK: f64 = 0.05;

/// `BaseRagdoll.parentPlayer`, `mountPose` and the `StopRagdolling` invoke (`Time.time`).
#[derive(Component, Debug, Clone, Copy)]
pub struct TempRagdoll {
    parent: Entity,
    mount_pose: i32,
    stop_at: f32,
}

/// `Ragdoll.SetRagdollMessageVals`' packed joints, as vanilla sent them (tools/replay
/// `ragdoll_tracks`): an `RPCSyncJoints` (`rpc`) or a snapshot's.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct JointPin {
    pub t: f64,
    #[serde(default)]
    pub rpc: bool,
    pub positions: Vec<i32>,
    pub rotations: Vec<i32>,
}

/// A ragdoll track's pins: the joints still to come, the last applied, the end.
#[derive(Debug, Clone, Default)]
pub struct Pins {
    joints: VecDeque<JointPin>,
    last: Option<JointPin>,
    ends: Option<f64>,
}

impl Pins {
    pub fn new(joints: VecDeque<JointPin>, ends: Option<f64>) -> Self {
        Self { joints, last: None, ends }
    }

    /// The joint state a snapshot at `t` carries: the last applied, a recorded snapshot's due
    /// within a frame, or (at spawn) the first.
    fn at(&self, t: f64) -> Option<&JointPin> {
        let next = self.joints.iter().take_while(|j| j.t <= t + SNAPSHOT_SLACK).filter(|j| !j.rpc).last();
        next.or(self.last.as_ref()).or(self.joints.front())
    }
}

fn alive(world: &World, player: Entity) -> bool {
    world.get::<Player>(player).is_some_and(|p| p.lifestate == crate::entity::player::life::ALIVE)
}

/// port: RidableHorse.RagdollAllRiders — the driver, then the passenger, each alive one.
#[crate::probe::hit]
pub fn ragdoll_all_riders(world: &mut World, horse: Entity) {
    if let Some(p) = super::base_vehicle::get_driver(world, horse).filter(|&p| alive(world, p)) {
        ragdoll(world, p);
    }
    if let Some(p) = super::catapult::fire::passenger(world, horse).filter(|&p| alive(world, p)) {
        ragdoll(world, p);
    }
}

/// port: BasePlayer.Ragdoll — `physics.allowplayertempragdoll` (on) and `AllowRagdoll` (true)
/// as the defaults; not within 2 s of an admin cheat.
#[crate::probe::hit]
pub fn ragdoll(world: &mut World, player: Entity) {
    let now = crate::entity::antihack::clock(world);
    if world.get::<AntiHack>(player).is_some_and(|ah| ah.state.used_admin_cheat(now, 2.0)) {
        return;
    }
    let Some(rd) = create_ragdoll(world, player) else { return };
    super::mount::ensure_dismounted(world, player);
    super::npc_mount::attempt_mount_unchecked(world, player, rd);
    if world.get::<Mounted>(player).is_some_and(|m| m.seat == rd) {
        set_player_flag(world, player, pf::RAGDOLLING, true);
    }
    send_network_update_immediate(world, player);
}

/// port: BasePlayer.CreateRagdoll
/// port: BaseRagdoll.InitFromPlayer — at the player, turned by `Euler(transform.x, eyes.bodyRotation.y, transform.z)`, the seat's `mountPose` kept.
/// `Ragdoll.ServerInit`'s `RemoveRootBoneOffset` then moves it to its root bone: a replay's
/// recorded spawn pose stands for that (`pinned_spawn`); unpinned it stays (TODO(exact)).
#[crate::probe::hit]
fn create_ragdoll(world: &mut World, player: Entity) -> Option<Entity> {
    let prefab = world.resource::<Prefabs>().id_of(PREFAB)?;
    let tf = *world.get::<Transform>(player)?;
    let seat = world.get::<Mounted>(player).map(|m| m.seat);
    let mount_pose = seat.and_then(|s| Some(super::prefab(world, s)?.fields.vehicle.as_ref()?.mount_pose)).unwrap_or(0);
    let yaw = crate::math::unity::euler_angles(crate::entity::player_eyes::body_rotation(world, player)).y;
    let (pos, rot) = pinned_spawn(world, prefab, tf.position).unwrap_or((tf.position, Vec3::new(tf.rotation.x, yaw, tf.rotation.z)));
    let state = TempRagdoll { parent: player, mount_pose, stop_at: f32::INFINITY };
    let one = Vec3::new(1.0, 1.0, 1.0);
    let e = crate::entity::spawn::create_prefab_with(world, None, prefab, pos, rot, one, state)?;
    crate::entity::spawn::finish_entity(world, e);
    Some(e)
}

/// How far vanilla's root bone may lie from the player's feet, and how far apart the clocks.
const PIN_DISTANCE: f32 = 3.0;
const PIN_TIME: f64 = 1.0;

/// The recorded spawn pose of the nearest ragdoll track due now near `at`.
fn pinned_spawn(world: &World, prefab: u32, at: Vec3) -> Option<(Vec3, Vec3)> {
    let t = crate::populate::pinned::clock(world)?;
    let runtime = world.resource::<Prefabs>().runtime_id(prefab);
    let pins = world.get_resource::<crate::gather::pins::SpawnPins>()?;
    let dist = |s: [f32; 3]| ((s[0] - at.x).powi(2) + (s[1] - at.y).powi(2) + (s[2] - at.z).powi(2)).sqrt();
    let k = pins
        .vehicles
        .vehicle_tracks
        .iter()
        .filter(|k| k.prefab == runtime && k.at.is_some_and(|a| (a - t).abs() <= PIN_TIME) && dist(k.spawn) <= PIN_DISTANCE)
        .min_by(|a, b| dist(a.spawn).total_cmp(&dist(b.spawn)))?;
    let r = k.spawn_rot.unwrap_or_default();
    Some((Vec3::new(k.spawn[0], k.spawn[1], k.spawn[2]), Vec3::new(r[0], r[1], r[2])))
}

/// port: BaseRagdoll.OnPlayerMounted — `Invoke(StopRagdolling, 10f)`.
#[crate::probe::hit]
pub fn on_player_mounted(world: &mut World, seat: Entity) {
    let now = crate::determinism::start::time(world);
    if let Some(mut r) = world.get_mut::<TempRagdoll>(seat) {
        r.stop_at = now + STOP_AFTER;
    }
}

/// port: BaseRagdoll.OnPlayerDismounted — `Ragdolling` off, then the ragdoll killed.
/// TODO(exact): `eyes.rotation`'s pitch zeroed (ours' dismount zeroes the view angles).
#[crate::probe::hit]
pub fn on_player_dismounted(world: &mut World, seat: Entity, player: Entity) {
    if world.get::<TempRagdoll>(seat).is_none() {
        return;
    }
    set_player_flag(world, player, pf::RAGDOLLING, false);
    if world.get_entity(seat).is_ok() {
        crate::entity::kill::kill(world, seat);
    }
}

/// port: BaseRagdoll.StopRagdolling — `Ragdolling` off, every rider off, the ragdoll killed.
#[crate::probe::hit]
fn stop_ragdolling(world: &mut World, e: Entity) {
    if let Some(p) = mounted_on(world, e) {
        set_player_flag(world, p, pf::RAGDOLLING, false);
    }
    super::dismount::dismount_all_players(world, e);
    if world.get_entity(e).is_ok() {
        crate::entity::kill::kill(world, e);
    }
}

/// Per frame, in net id order: port: BaseRagdoll.VehicleFixedUpdate's riderless `Kill` and its
/// stop (a replay's pinned `ends`, else the 10 s invoke); the pinned `RPCSyncJoints` now due.
pub fn frame(world: &mut World) {
    let now = crate::determinism::start::time(world);
    let clock = crate::populate::pinned::clock(world);
    let mut all: Vec<(u64, Entity, f32)> = crate::entity::net_cached::with_query::<(Entity, &Networkable, &TempRagdoll), (), _>(world, |q, w| {
        q.iter(w).map(|(e, n, r)| (n.id.0, e, r.stop_at)).collect()
    });
    all.sort_unstable_by_key(|a| a.0);
    for (_, e, stop_at) in all {
        if let Some(t) = clock {
            sync_joints(world, e, t, now);
        }
        if mounted_on(world, e).is_none() {
            crate::entity::kill::kill(world, e);
            continue;
        }
        let ends = world.get::<super::track::Track>(e).and_then(|tr| tr.5.ends);
        let stop = match (ends, clock) {
            (Some(end), Some(t)) => end <= t,
            _ => now >= stop_at,
        };
        if stop {
            stop_ragdolling(world, e);
        }
    }
}

/// port: Ragdoll.SyncJointsToClients — each recorded send now due, with ours' `Time.time`.
#[crate::probe::hit]
fn sync_joints(world: &mut World, e: Entity, t: f64, now: f32) {
    let mut due = Vec::new();
    if let Some(mut tr) = world.get_mut::<super::track::Track>(e) {
        while tr.5.joints.front().is_some_and(|j| j.t <= t) {
            let Some(j) = tr.5.joints.pop_front() else { break };
            if j.rpc {
                due.push(j.clone());
            }
            tr.5.last = Some(j);
        }
    }
    let id = world.resource::<crate::truth::StringPool>().get("RPCSyncJoints");
    for j in due {
        let msg = Ragdoll { time: now, positions: j.positions, rotations: j.rotations };
        crate::entity::rpc::rpc_to_group(world, e, id, msg.to_bytes().unwrap_or_default());
    }
}

/// port: BaseRagdoll.Save
/// port: Ragdoll.SaveComponent — `temporaryRagdoll` (its player, while valid, and `mountPose`)
/// and the joints (`time` = `GetNetworkTime`).
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    let Some(r) = world.get::<TempRagdoll>(e) else { return };
    let mut tmp = TemporaryRagdoll::default();
    if let Some(n) = world.get::<Networkable>(r.parent) {
        tmp.parent_id = NetworkableId(n.id.0);
        tmp.mount_pose = r.mount_pose;
    }
    msg.temporary_ragdoll = Some(Box::new(tmp));
    let t = crate::populate::pinned::clock(world).unwrap_or(f64::INFINITY);
    let joints = world.get::<super::track::Track>(e).and_then(|tr| tr.5.at(t).cloned()).unwrap_or_default();
    msg.ragdoll = Some(Box::new(Ragdoll { time: info.time, positions: joints.positions, rotations: joints.rotations }));
}
