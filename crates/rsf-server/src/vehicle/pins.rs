//! The `vehicle_collisions` and `mounts` sections of `rsf.pins` (tools/replay `vehicles.rs`), on
//! the pins' clock (`populate::pinned::clock`): the collision effects vanilla's vehicle physics
//! played, and which mounts and dismounts its anchor and dismount-point checks let through, with
//! the positions they put the player at.

use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};

use bevy_ecs::prelude::*;
use serde::Deserialize;

use super::Vehicle;
use crate::entity::{Networkable, Transform};
use crate::gather::pins::SpawnPins;

#[derive(Debug, Clone, Deserialize)]
pub struct CollisionPin {
    pub t: f64,
    pub name: String,
    pub pos: [f32; 3],
    pub normal: [f32; 3],
}

#[derive(Debug, Clone, Copy, Deserialize)]
pub struct MountPin {
    pub t: f64,
    pub mounted: bool,
    pub pos: [f32; 3],
    #[serde(default)]
    pub seat_prefab: u32,
    /// A dismount that killed the player: `DismountPlayer`'s invalid-dismount-point branch.
    #[serde(default)]
    pub dies: bool,
    /// The snapshot's parent prefab (0 = none), `pos` local to it: the seat (`MountPlayer` without
    /// `RepositionPerFrame` parents the rider to it) or a vehicle the rider stood in (`TriggerParent`).
    #[serde(default)]
    pub parent_prefab: u32,
    /// `Time.time` of the frame that handled the last client packet before the change. Vanilla
    /// mounts in the request's handler (`MountPlayer`'s `SendNetworkUpdateImmediate`), so a request
    /// of an earlier frame never takes it (herd2-puppetpose: a refused `RPC_WantsMount` took the
    /// `SV_Descend` mount 0.95 s later).
    #[serde(default)]
    pub after: Option<f32>,
    /// A rider's mount: when the one `RPC_WantsMount` came that also sent the dismount before it (`MountPlayer`'s
    /// `EnsureDismounted`).
    #[serde(default)]
    pub changes_seat: Option<f64>,
}

impl MountPin {
    fn due(&self, world: &World, t: f64) -> bool {
        self.t <= t + AFTER && self.after.and_then(|a| crate::clocks::grid::reached(world, a)).is_none_or(|r| r)
    }

    /// Whether the request that changed the seat is the one handled at `t`.
    fn asked_at(&self, t: f64) -> bool {
        self.changes_seat.is_some_and(|asked| (t - asked).abs() <= ONE_FRAME)
    }
}

/// A `TriggerPlayerForce` push vanilla sent the player (`SetInheritedVelocity` arguments, hex).
#[derive(Debug, Clone, Deserialize)]
pub struct PushPin {
    pub t: f64,
    pub args: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct VehiclePins {
    #[serde(default)]
    pub vehicle_collisions: VecDeque<CollisionPin>,
    // Gotcha: string keys — the pins file is buffered through `flatten`.
    #[serde(default)]
    pub mounts: HashMap<String, VecDeque<MountPin>>,
    #[serde(default)]
    /// Ordered: the frame's pushes go out in this order.
    pub vehicle_pushes: BTreeMap<String, VecDeque<PushPin>>,
    /// The players in a push trigger: their last push was played.
    #[serde(skip)]
    pub pushed: BTreeSet<u64>,
    #[serde(default)]
    pub vehicle_tracks: Vec<super::track::TrackPin>,
    #[serde(default)]
    pub unseen_moves: Vec<super::unseen_moves::UnseenMove>,
    #[serde(default)]
    pub vehicle_deaths: VecDeque<super::death::DeathPin>,
    #[serde(default)]
    pub hurt_enters: Option<Vec<super::hurt_pins::HurtEnter>>,
    #[serde(default)]
    pub hurt_npc_enters: Vec<super::hurt_pins::NpcEnter>,
    /// Pins'-clock times of every non-player trigger enter (`hurt_pins::npc_may_enter`).
    #[serde(default)]
    pub hurt_npc_enter_times: Option<Vec<f64>>,
    /// Pins'-clock spans where vanilla's `IsInterested` probe was capped (`hurt_pins::player_may_enter`).
    #[serde(default)]
    pub hurt_capped: Vec<[f64; 2]>,
    #[serde(default)]
    pub ballista_ticks: HashMap<String, VecDeque<super::ballista::tick_pins::TickPin>>,
    /// Per rider, pins-clock seconds of its gun's `SendAimDir` runs (`ballista::tick_pins`).
    #[serde(default)]
    pub ballista_sends: HashMap<String, VecDeque<f64>>,
    /// Per rider, the `UpdateManualAim` calls so far (`ballista::tick_pins`).
    #[serde(skip)]
    pub ballista_inputs: HashMap<u64, u32>,
    #[serde(default)]
    pub signals: super::engine::train_phantom::SignalPins,
}

/// A vehicle of ours near the effect, as one of vanilla's played it (they rest where spawned).
const NEAR_VEHICLE: f32 = 12.0;
/// How far a pinned mount change may sit from the request that caused it.
const BEFORE: f64 = 0.2;
const AFTER: f64 = 1.0;
/// How far from vanilla's a replayed request may run (one frame).
const ONE_FRAME: f64 = 0.05;

fn clock(world: &World) -> Option<f64> {
    crate::populate::pinned::clock(world)
}

fn v(a: [f32; 3]) -> rsf_physics::Vec3 {
    rsf_physics::v3(a[0], a[1], a[2])
}

fn vehicle_near(world: &mut World, at: rsf_physics::Vec3) -> bool {
    world.query::<(&Transform, &Networkable, &Vehicle)>().iter(world).any(|(tf, _, _)| {
        let p: rsf_physics::Vec3 = tf.position.into();
        (p - at).length() <= NEAR_VEHICLE
    })
}

fn pop_due<T>(q: &mut VecDeque<T>, t: f64, at: impl Fn(&T) -> f64) -> Vec<T> {
    let mut due = Vec::new();
    while q.front().is_some_and(|c| at(c) <= t) {
        due.extend(q.pop_front());
    }
    due
}

/// Per frame: the collision effects and pushes now due, each played as vanilla played it while a
/// vehicle of ours is there.
pub fn frame(world: &mut World) {
    let Some(t) = clock(world) else { return };
    let Some(mut pins) = world.get_resource_mut::<SpawnPins>() else { return };
    let hits = pop_due(&mut pins.vehicles.vehicle_collisions, t, |c| c.t);
    let pushes: Vec<(u64, PushPin)> = pins
        .vehicles
        .vehicle_pushes
        .iter_mut()
        .flat_map(|(u, q)| {
            let u = u.parse().unwrap_or(0);
            pop_due(q, t, |p| p.t).into_iter().map(move |p| (u, p))
        })
        .collect();
    for c in hits {
        if vehicle_near(world, v(c.pos)) {
            crate::combat::effects::run_at(world, &c.name, v(c.pos), v(c.normal), 0);
        } else {
            tracing::debug!("pins: collision {} at {:?} has no vehicle near", c.name, c.pos);
        }
    }
    for (userid, p) in pushes {
        push(world, userid, &p);
    }
}

/// The recorded push, to the player's owner, while a vehicle of ours stands by it; a live server's come from
/// `push_trigger`. OnEntityLeave's zero reaches a player already gone (a teleport), if ours pushed it before.
fn push(world: &mut World, userid: u64, p: &PushPin) {
    let mut q = world.query::<(&crate::entity::player::Player, &Networkable, &Transform)>();
    // the connected one: an owner-less player of the same userid may come first in query order
    let Some((conn, id, pos)) = q
        .iter(world)
        .find_map(|(pl, n, tf)| Some((pl.owner.filter(|_| pl.userid == userid)?, n.id, tf.position)))
    else {
        return;
    };
    let near = vehicle_near(world, pos.into()) || super::push_trigger_volume::host_near(world, pos.into());
    let args = crate::animal::pins::hex(&p.args);
    super::push_shadow::recorded(world, id, p.t, &args);
    let leaves = args.starts_with(&[0; 12]);
    let pushed = &mut world.resource_mut::<SpawnPins>().vehicles.pushed;
    let was_inside = pushed.remove(&userid);
    if near && !leaves {
        pushed.insert(userid);
    }
    if !near && !(leaves && was_inside) {
        return;
    }
    let name = world.resource::<crate::truth::StringPool>().get("SetInheritedVelocity");
    crate::entity::rpc::client_rpc(&mut world.resource_mut::<crate::net::Outbox>(), conn, id, name, args);
}

/// What the recording decided for a mount (`mounted`) or dismount request of `userid` now.
pub enum Outcome {
    /// No replay: the server decides alone.
    Unpinned,
    /// Vanilla did it; the player ended up at `pos`.
    Accept { pos: [f32; 3], seat_prefab: u32, dies: bool, parent_prefab: u32 },
    Reject,
}

/// The seat prefab of the mount vanilla made for `userid` now, without taking the pin.
pub fn pinned_seat(world: &World, userid: u64) -> Option<u32> {
    let t = clock(world)?;
    let q = world.get_resource::<SpawnPins>()?.vehicles.mounts.get(&userid.to_string())?;
    let i = q.iter().position(|m| m.t >= t - BEFORE)?;
    let m = q[i + usize::from(changes_seat(q, i, t))];
    (m.mounted && m.due(world, t) && m.seat_prefab != 0).then_some(m.seat_prefab)
}

/// Whether the dismount at `i` is `MountPlayer`'s `EnsureDismounted` for the mount after it, asked for now (`t`).
/// `ensure_dismounted` takes it once the mount is accepted.
fn changes_seat(q: &VecDeque<MountPin>, i: usize, t: f64) -> bool {
    let (Some(off), Some(on)) = (q.get(i), q.get(i + 1)) else { return false };
    !off.mounted && on.asked_at(t)
}

/// `player`'s `RPC_WantsMount` was handled: a seat change it asked for and didn't get is no later request's.
pub(super) fn seat_change_handled(world: &mut World, player: Entity) {
    let (Some(t), Some(userid)) = (clock(world), world.get::<crate::entity::player::Player>(player).map(|p| p.userid)) else { return };
    let Some(mut pins) = world.get_resource_mut::<SpawnPins>() else { return };
    let Some(q) = pins.vehicles.mounts.get_mut(&userid.to_string()) else { return };
    q.iter_mut().filter(|m| m.asked_at(t)).for_each(|m| m.changes_seat = None);
}

/// Whether mounts are pinned: `outcome` never says `Unpinned`.
pub fn replaying(world: &World) -> bool {
    clock(world).is_some() && world.contains_resource::<SpawnPins>()
}

/// Whether a dismount of `userid` that vanilla made on its own frame (no request) may run now:
/// not while the recorded one lies past the frame stepped now.
pub fn dismount_due(world: &World, userid: u64) -> bool {
    let (Some(t), Some(pins)) = (clock(world), world.get_resource::<SpawnPins>()) else { return true };
    let Some(q) = pins.vehicles.mounts.get(&userid.to_string()) else { return true };
    let end = t + crate::clocks::grid::frame_left(world).as_secs_f64();
    q.iter().find(|m| m.t >= t - BEFORE).is_none_or(|m| m.mounted || m.t < end || m.t > t + AFTER)
}

pub fn outcome(world: &mut World, userid: u64, mounted: bool) -> Outcome {
    let Some(t) = clock(world) else { return Outcome::Unpinned };
    let Some(mut pins) = world.get_resource_mut::<SpawnPins>() else { return Outcome::Unpinned };
    let Some(q) = pins.vehicles.mounts.get_mut(&userid.to_string()) else { return Outcome::Reject };
    while q.front().is_some_and(|m| m.t < t - BEFORE) {
        q.pop_front();
    }
    let i = usize::from(mounted && changes_seat(q, 0, t));
    let pin = q.get(i).copied();
    match pin {
        Some(m) if m.mounted == mounted && m.due(world, t) => {
            if let Some(q) = world.resource_mut::<SpawnPins>().vehicles.mounts.get_mut(&userid.to_string()) {
                q.remove(i);
            }
            Outcome::Accept { pos: m.pos, seat_prefab: m.seat_prefab, dies: m.dies, parent_prefab: m.parent_prefab }
        }
        _ => Outcome::Reject,
    }
}

/// A pinned `pos` in world space: through the frame of the seat or its ancestor with
/// `parent_prefab` (`MountPin::parent_prefab`); unparented or no such entity, as recorded.
pub fn pinned_world_position(world: &World, seat: Entity, pos: [f32; 3], parent_prefab: u32) -> crate::math::Vec3 {
    let local = rsf_physics::v3(pos[0], pos[1], pos[2]);
    let mut at = (parent_prefab != 0).then_some(seat);
    while let Some(e) = at {
        if world.get::<Networkable>(e).is_some_and(|n| n.prefab_id == parent_prefab) {
            let (p, q) = crate::entity::bounds::world_frame(world, e);
            return (p + q.rotate(local)).into();
        }
        at = crate::entity::bounds::parent_entity(world, e);
    }
    local.into()
}
