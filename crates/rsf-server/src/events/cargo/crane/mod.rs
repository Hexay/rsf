//! `HarborCraneContainerPickup` (docs/server/EVENTS.md § Harbor cranes): stacks of
//! `CargoShipContainer`s replenished when a cargo ship starts its harbor approach, carried onto
//! the docked ship one move at a time (`movement`), killed and reset when it leaves. Data:
//! truth cranes.json (`data`). The arm and its supports are client visuals (not ported).

pub mod container;
pub mod data;
pub mod dump;
mod movement;
mod vector;

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3 as PVec3, v3};

pub use container::Container;
pub use movement::{countdown_delay, process_crane_movement};

use super::timers::{Timer, cancel, is_invoking, repeating};
use crate::base::flags::BUSY;
use crate::deployable::ctx;
use crate::entity::NetId;
use crate::math::unity::transform::{Local, local, world_position};
use data::CraneData;

/// `PickupState`
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum State {
    #[default]
    RotateToFace,
    Lift,
    RotateToTarget,
    Drop,
    Reset,
}

impl State {
    fn from_i32(v: i32) -> Self {
        [Self::RotateToFace, Self::Lift, Self::RotateToTarget, Self::Drop, Self::Reset].get(v as usize).copied().unwrap_or_default()
    }
}

/// `QueuedMove`: the container (`EntityRef`, by net id) and where it goes.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Move {
    pub target: u64,
    pub position: PVec3,
    pub rotation: Quat,
    pub has_target: bool,
}

/// HarborCraneContainerPickup's server state.
#[derive(Component, Debug, Clone, Default)]
pub struct Crane {
    /// `Stacks`: the dumped stack and its `CurrentStackSize`.
    pub stacks: Vec<(data::Stack, i32)>,
    pub start_forward: PVec3,
    /// `ServerTowerGrab.localPosition`
    pub grab_local: PVec3,
    pub moves: Vec<Move>,
    pub in_process: Option<Move>,
    /// `toParent` (net id, 0 = none)
    pub to_parent: u64,
    pub move_delay: f32,
    pub state: State,
    pub lock_on_time: f32,
    pub max_target_height: f32,
}

/// `HarborCraneContainerPickup.AllCranes` in ServerInit order.
#[derive(Resource, Debug, Clone, Default)]
pub struct AllCranes(pub Vec<Entity>);

pub fn install(world: &mut World) {
    data::install(world);
    world.insert_resource(AllCranes::default());
}

/// The live cranes, `AllCranes` order.
pub fn all(world: &World) -> Vec<Entity> {
    world.get_resource::<AllCranes>().map(|a| a.0.iter().copied().filter(|&c| world.get::<Crane>(c).is_some()).collect()).unwrap_or_default()
}

/// port: HarborCraneContainerPickup.ServerInit — into `AllCranes`, its stacks (truth: the
/// dumped crane at this position), `ServerTowerGrab` at the prefab's pose; PostMapEntitySpawn's
/// `startForward` (a loaded crane takes its save's: `load`).
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    if !super::super::is(world, e, "HarborCraneContainerPickup") || world.get::<Crane>(e).is_some() {
        return;
    }
    let pos = crate::entity::bounds::position(world, e).unwrap_or_default();
    let rot = crate::entity::bounds::rotation_of(world, e);
    let d = world.resource::<CraneData>();
    // gotcha: stacks are scene data per monument; a crane cranes.json doesn't list stays inert
    let Some(live) = d.live_at(pos) else { return };
    let live = Some(live);
    let grab_local = d.tower_grab.last().map_or(PVec3::ZERO, |l| l.position);
    let crane = Crane {
        stacks: live.map(|l| l.stacks.iter().map(|s| (*s, 0)).collect()).unwrap_or_default(),
        start_forward: crate::math::unity::rotate(rot, v3(0.0, 0.0, 1.0)),
        grab_local,
        ..Default::default()
    };
    world.entity_mut(e).insert((crane, crate::entity::bounds::StoredRotation::new(rot)));
    world.resource_mut::<AllCranes>().0.push(e);
    crate::item_physics::net_position::start_synced(world, e);
    if let Some(m) = world.get::<crate::entity::saved::Restored>(e).and_then(|r| r.0.harbor_crane.as_deref().cloned()) {
        load(world, e, &m);
    }
}

/// port: HarborCraneContainerPickup.Load (server) — the grab, queue and state; the per-frame
/// invokes restart.
#[crate::probe::hit]
pub fn load(world: &mut World, e: Entity, m: &rsf_proto::generated::protobuf::HarborCrane) {
    let mv = |q: &rsf_proto::generated::protobuf::HarborCraneQueuedMove| Move {
        target: q.target_entity.0,
        position: v3(q.target_world_position.x, q.target_world_position.y, q.target_world_position.z),
        rotation: rsf_physics::quat(q.target_world_rotation.x, q.target_world_rotation.y, q.target_world_rotation.z, q.target_world_rotation.w),
        has_target: q.has_target,
    };
    let Some(mut c) = world.get::<Crane>(e).cloned() else { return };
    c.start_forward = v3(m.start_forward.x, m.start_forward.y, m.start_forward.z);
    c.grab_local = v3(0.0, m.height, m.depth);
    c.to_parent = m.to_parent.0;
    c.move_delay = m.move_delay;
    c.in_process = m.current_move.as_deref().map(mv).or(c.in_process);
    c.moves = m.queued_moves.iter().map(mv).collect();
    c.state = State::from_i32(m.current_pickup_state);
    c.max_target_height = m.max_move_height;
    world.entity_mut(e).insert(c);
    if m.move_delay > 0.0 && !is_invoking(world, e, Timer::CraneCountdownDelay) {
        repeating(world, e, Timer::CraneCountdownDelay, 0.0, 0.0);
    }
    if ctx::has(world, e, BUSY) && !is_invoking(world, e, Timer::CraneProcessMovement) {
        repeating(world, e, Timer::CraneProcessMovement, 0.0, 0.0);
    }
}

/// port: HarborCraneContainerPickup.Save — the `harborCrane` message.
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, info: crate::entity::save::SaveInfo, msg: &mut rsf_proto::generated::protobuf::Entity) {
    use rsf_proto::generated::protobuf::{HarborCrane, HarborCraneQueuedMove};
    use rsf_proto::generated::unityengine::{Vector3, Vector4};
    container::save(world, e, msg);
    let Some(c) = world.get::<Crane>(e) else { return };
    let v = |p: PVec3| Vector3 { x: p.x, y: p.y, z: p.z };
    let mv = |m: &Move| HarborCraneQueuedMove {
        target_entity: rsf_proto::generated::global::NetworkableId(m.target),
        target_world_position: v(m.position),
        target_world_rotation: Vector4 { x: m.rotation.x, y: m.rotation.y, z: m.rotation.z, w: m.rotation.w },
        has_target: m.has_target,
    };
    msg.harbor_crane = Some(Box::new(HarborCrane {
        time: info.time,
        depth: c.grab_local.z,
        height: c.grab_local.y,
        max_move_height: c.max_target_height,
        to_parent: rsf_proto::generated::global::NetworkableId(c.to_parent),
        start_forward: v(c.start_forward),
        move_delay: c.move_delay,
        current_move: c.in_process.as_ref().map(|m| Box::new(mv(m))),
        queued_moves: c.moves.iter().map(mv).collect(),
        current_pickup_state: c.state as i32,
        ..Default::default()
    }));
}

/// `ServerTowerGrab`'s chain under the crane at `pos`/`rot`, with its local position `grab`.
pub(super) fn tower_chain(world: &World, pos: PVec3, rot: Quat, grab: PVec3) -> Vec<Local> {
    let d = world.resource::<CraneData>();
    let mut chain = vec![local(pos, rot)];
    chain.extend(d.tower_grab.iter().copied());
    if let Some(last) = chain.last_mut().filter(|_| !d.tower_grab.is_empty()) {
        last.position = grab;
    }
    chain
}

/// `ServerTowerGrab.position`
pub(super) fn tower_position(world: &World, e: Entity, c: &Crane) -> PVec3 {
    let pos = crate::entity::bounds::position(world, e).unwrap_or_default();
    world_position(&tower_chain(world, pos, crate::entity::bounds::transform_rotation(world, e), c.grab_local))
}

/// port: HarborCraneContainerPickup.ReplenishContainers() — 2 or 3 containers.
#[crate::probe::hit]
pub fn replenish(world: &mut World, e: Entity) {
    let n = crate::rand::range_int(world, "HarborCraneContainerPickup.ReplenishContainers", 2, 4);
    replenish_containers(world, e, n);
}

/// port: HarborCraneContainerPickup.ReplenishContainers(int) — the stacks emptied, then from a
/// random stack on, one container per free unblocked stack slot (at most 50 tries); the queue
/// reversed.
#[crate::probe::hit]
fn replenish_containers(world: &mut World, e: Entity, mut total: i32) {
    let Some(mut c) = world.get::<Crane>(e).cloned() else { return };
    for s in &mut c.stacks {
        s.1 = 0;
    }
    c.max_target_height = 0.0;
    let count = c.stacks.len() as i32;
    if count == 0 {
        world.entity_mut(e).insert(c);
        return;
    }
    let mut i = crate::rand::range_int(world, "HarborCraneContainerPickup.ReplenishContainers", 0, count);
    let mut tries = 0;
    while total > 0 && tries < 50 {
        tries += 1;
        i += 1;
        if i >= count {
            i = 0;
        }
        let (stack, size) = c.stacks[i as usize];
        if let Some(id) = container::spawn_on_stack(world, &stack, size) {
            c.stacks[i as usize].1 += 1;
            total -= 1;
            c.moves.push(Move { target: id.0, ..Default::default() });
        }
    }
    c.moves.reverse();
    world.entity_mut(e).insert(c);
}

/// port: HarborCraneContainerPickup.AssignDestination — each queued move to the next
/// destination, a layer (3 m) up once they run out; the delay, then the queue.
#[crate::probe::hit]
pub fn assign_destination(world: &mut World, e: Entity, destinations: &[(PVec3, Quat)], ship: Entity, delay: f32) {
    let Some(mut c) = world.get::<Crane>(e).cloned() else { return };
    if c.start_forward == PVec3::ZERO {
        let r = crate::entity::bounds::rotation_of(world, ship);
        c.start_forward = crate::math::unity::rotate(r, v3(0.0, 0.0, 1.0));
    }
    c.to_parent = world.get::<crate::entity::Networkable>(ship).map_or(0, |n| n.id.0);
    let (mut k, mut layer) = (0usize, 0i32);
    for m in &mut c.moves {
        let (p, r) = destinations[k];
        m.rotation = r;
        m.position = p + v3(0.0, 1.0, 0.0) * (layer as f32 * 3.0);
        c.max_target_height = crate::math::mathf::max(m.position.y, c.max_target_height);
        m.has_target = true;
        k += 1;
        if k >= destinations.len() {
            k = 0;
            layer += 1;
        }
    }
    c.move_delay = delay;
    world.entity_mut(e).insert(c);
    check_move_queue(world, e);
}

/// port: HarborCraneContainerPickup.IsDestinationValidForCrane — within `MaxMoveDistance - 2`
/// on the crane's plane.
#[crate::probe::hit]
pub fn is_destination_valid(world: &World, e: Entity, destination: PVec3) -> bool {
    let p = crate::entity::bounds::position(world, e).unwrap_or_default();
    let max = world.resource::<CraneData>().max_move_distance;
    crate::stability::socket::distance(v3(destination.x, p.y, destination.z), p) < max - 2.0
}

/// port: HarborCraneContainerPickup.CheckMoveQueue — the delay's countdown, else the next move
/// with a target (Busy, the per-frame movement).
#[crate::probe::hit]
pub fn check_move_queue(world: &mut World, e: Entity) {
    let Some(mut c) = world.get::<Crane>(e).cloned() else { return };
    if c.move_delay > 0.0 && !c.moves.is_empty() && !is_invoking(world, e, Timer::CraneCountdownDelay) {
        repeating(world, e, Timer::CraneCountdownDelay, 0.0, 0.0);
    } else if !c.moves.is_empty() && !ctx::has(world, e, BUSY) && c.moves[0].has_target {
        c.in_process = Some(c.moves.remove(0));
        c.state = State::RotateToFace;
        c.lock_on_time = 0.0;
        world.entity_mut(e).insert(c);
        ctx::set(world, e, BUSY, true);
        repeating(world, e, Timer::CraneProcessMovement, 0.0, 0.0);
    }
}

/// StartHarborApproach's crane part: every crane whose bounds come within 150 m (`Distance2D`)
/// of the harbor path's middle node replenishes.
pub fn replenish_near(world: &mut World, middle: PVec3) {
    for c in all(world) {
        let p = crate::entity::bounds::closest_point(world, c, middle);
        if crate::events::heli::flight::distance_2d(p, middle).partial_cmp(&150.0) != Some(std::cmp::Ordering::Greater) {
            replenish(world, c);
        }
    }
}

/// `CancelInvoke` of a crane's per-frame invokes.
pub(super) fn cancel_process(world: &mut World, e: Entity) {
    cancel(world, e, Timer::CraneProcessMovement);
}

pub(super) fn container_entity(world: &World, id: u64) -> Option<Entity> {
    world.resource::<crate::entity::NetIndex>().0.get(&NetId(id)).copied().filter(|&x| world.get_entity(x).is_ok())
}
