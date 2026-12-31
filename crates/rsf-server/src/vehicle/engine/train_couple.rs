//! `TrainCouplingController`: cars that touch couple, a player's `RPC_WantsUncouple` parts them.

use bevy_ecs::prelude::*;
use rsf_net::{NetReader, RpcMessage};
use rsf_physics::v3;

use super::train_move;
use super::train_sets::{self, car, car_mut, coupling_flag, track_speed};
use super::train_signal::TrackUser;
use crate::base::flags;
use crate::entity::{NetId, NetIndex, Networkable};
use crate::entity::bounds::world_frame;
use crate::entity::saved::Restored;
use crate::math::unity as u;
use crate::entity::rpc_server::RpcError;
use crate::truth::trains::TrainTracks;

/// `TrainCouplingController.max_couple_speed`
const MAX_COUPLE_SPEED: f32 = 9.0;
const TICK_RATE: f32 = 0.2;

/// The `TriggerTrainCollisions` after a physics step: their contents, and `TryCouple` as a car enters and every 0.2 s on.
/// TODO(exact): `TrainContentsTick` is an `InvokeRepeating` per collider that entered, run on frames; here one per end, on fixed steps.
pub fn trigger_step(world: &mut World) {
    let Some(tracks) = world.get_resource::<TrainTracks>() else { return };
    let mut cars: Vec<Entity> = tracks.live.cars.keys().copied().collect();
    cars.sort_unstable_by_key(|&e| std::cmp::Reverse(crate::deployable::ctx::net_id(world, e)));
    let now = crate::determinism::start::time(world);
    for e in cars {
        if !train_move::simulated(world, e) {
            continue;
        }
        if car(world, e).is_some_and(|c| !c.started) {
            first_step(world, e);
        }
        for front in [true, false] {
            let i = usize::from(!front);
            let key = train_move::contents_key(world, e, front);
            let fresh = car(world, e).is_none_or(|c| c.seen[i] != Some(key)).then(|| enter(world, e, front));
            let Some(c) = car_mut(world, e) else { continue };
            if let Some(contents) = fresh {
                (c.contents[i], c.seen[i]) = (contents, Some(key));
            }
            let trains = c.contents[i].trains.clone();
            let due = c.next_try[i].is_none_or(|t| now >= t);
            c.next_try[i] = if trains.is_empty() { None } else if due { Some(now + TICK_RATE) } else { c.next_try[i] };
            if due {
                for them in trains {
                    try_couple(world, e, them, front);
                }
            }
        }
    }
}

/// What an end holds now; a barricade that has just come in says whether the train stops at it.
fn enter(world: &mut World, e: Entity, front: bool) -> train_move::Contents {
    let mut now = train_move::contents(world, e, front);
    let was = car(world, e).map(|c| c.contents[usize::from(!front)].clone()).unwrap_or_default();
    for id in std::mem::take(&mut now.statics) {
        let barricade = world.resource::<NetIndex>().0.get(&NetId(id)).copied().filter(|&b| super::train_barricade::fields(world, b).is_some());
        let through = match barricade.filter(|_| !was.statics.contains(&id)) {
            Some(b) => was.through.contains(&id) || super::train_barricade::custom_collision(world, b, e, front),
            None => false,
        };
        if through { now.through.push(id) } else { now.statics.push(id) }
    }
    now
}

/// A car from a save starts uncoupled.
/// port: TrainCar.PostServerLoad — the flags; `Load` reads no coupling.
#[crate::probe::hit]
fn first_step(world: &mut World, e: Entity) {
    for front in [true, false] {
        write(world, e, front, None);
        flags::set(world, e, coupling_flag(front), false);
    }
    if let Some(c) = car_mut(world, e) {
        c.started = true;
    }
}

/// `CoupledTo` as `Save` writes it.
pub(super) fn write(world: &mut World, e: Entity, front: bool, to: Option<(Entity, bool)>) {
    let (id, to_front) = to.map_or((0, false), |(o, f)| (world.get::<Networkable>(o).map_or(0, |n| n.id.0), f));
    let Some(mut rec) = world.get_mut::<Restored>(e) else { return };
    let Some(b) = rec.0.base_train.as_deref_mut() else { return };
    if front {
        (b.front_coupling_id.0, b.front_coupling_to_front) = (id, to_front);
    } else {
        (b.rear_coupling_id.0, b.rear_coupling_to_front) = (id, to_front);
    }
}

fn point(world: &World, e: Entity, front: bool) -> Option<rsf_physics::Vec3> {
    let id = world.get::<Networkable>(e)?.prefab_id;
    let field = if front { "frontCoupling" } else { "rearCoupling" };
    let local = world.resource::<crate::truth::Prefabs>().field_poses.get(id, field)?.position;
    let (pos, rot) = world_frame(world, e);
    Some(pos + u::rotate(rot, local))
}

/// port: TrainCouplingController.TryCouple
#[crate::probe::hit]
pub fn try_couple(world: &mut World, us: Entity, them: Entity, front: bool) -> bool {
    let now = crate::determinism::start::time(world);
    let (Some(ours), Some(_)) = (car(world, us), car(world, them)) else { return false };
    let i = usize::from(!front);
    let Some(at) = point(world, us, front) else { return false };
    if flags::has(world, us, coupling_flag(front)) || ours.blocked_at[i].is_some_and(|t| now - t < 1.5) || us == them {
        return false;
    }
    let forward = |e: Entity| u::rotate(world_frame(world, e).1, v3(0.0, 0.0, 1.0));
    let angle = u::angle_v(forward(us), forward(them));
    if angle > 25.0 && angle < 155.0 {
        return false;
    }
    let same_way = angle < 90.0;
    let their_front = front != same_way;
    let their_speed = if same_way { track_speed(world, them) } else { -track_speed(world, them) };
    if (their_speed - track_speed(world, us)).abs() > MAX_COUPLE_SPEED {
        for (e, f) in [(us, front), (them, their_front)] {
            block(world, e, f, now);
        }
        return false;
    }
    let Some(their_at) = point(world, them, their_front) else { return false };
    if u::sqr_magnitude(at - their_at) > 0.5 {
        return false;
    }
    let section = |e: Entity| world.get::<TrackUser>(e).map(|t| t.spline);
    let (Some(a), Some(b)) = (section(us), section(them)) else { return false };
    let spline = &world.resource::<TrainTracks>().splines[a];
    if a != b && !spline.next.iter().chain(&spline.prev).any(|l| l.track == b) {
        return false;
    }
    couple(world, (us, front), (them, their_front))
}

/// port: TrainCoupling.TryCouple — theirs first, then ours.
#[crate::probe::hit]
fn couple(world: &mut World, ours: (Entity, bool), theirs: (Entity, bool)) -> bool {
    if train_sets::coupled_to(world, ours.0, ours.1) == Some(theirs) {
        return true;
    }
    if [ours, theirs].iter().any(|&(e, f)| flags::has(world, e, coupling_flag(f))) {
        return false;
    }
    hold(world, theirs, Some(ours));
    hold(world, ours, Some(theirs));
    true
}

/// `CoupledTo`, `SetFlagLocal` (whose `ServerFlagsChanged` rebuilds the train), `SendNetworkUpdate`.
fn hold(world: &mut World, (e, front): (Entity, bool), to: Option<(Entity, bool)>) {
    write(world, e, front, to);
    if flags::set_local(world, e, coupling_flag(front), to.is_some()) {
        train_sets::update_complete_train(world, e);
        train_sets::mirror_all(world, e);
    }
    crate::entity::network::send_network_update(world, e);
}

fn block(world: &mut World, e: Entity, front: bool, now: f32) {
    if let Some(c) = car_mut(world, e) {
        c.blocked_at[usize::from(!front)] = Some(now);
    }
}

/// port: TrainCoupling.Uncouple
#[crate::probe::hit]
pub fn uncouple(world: &mut World, e: Entity, front: bool) {
    if !flags::has(world, e, coupling_flag(front)) {
        return;
    }
    let now = crate::determinism::start::time(world);
    let other = train_sets::coupled_to(world, e, front).filter(|&(o, f)| flags::has(world, o, coupling_flag(f)));
    for end in other.into_iter().chain([(e, front)]) {
        hold(world, end, None);
        block(world, end.0, end.1, now);
    }
}

/// port: TrainCar.RPC_WantsUncouple — no attribute guards; 14.1 m from the car's origin.
#[crate::probe::hit]
pub fn on_rpc(world: &mut World, player: Entity, target: Entity, msg: &RpcMessage) -> Result<bool, RpcError> {
    if world.resource::<crate::truth::StringPool>().get("RPC_WantsUncouple") != msg.name_id || !crate::deployable::ctx::is(world, target, "TrainCar") {
        return Ok(false);
    }
    if u::sqr_magnitude(world_frame(world, target).0 - world_frame(world, player).0) > 200.0 {
        tracing::debug!(target: "rsf_server::validate", "RPC_WantsUncouple: too far");
        return Ok(true);
    }
    let front = NetReader::new(&msg.args).bool().map_err(|_| RpcError::InHandler("RPC_WantsUncouple"))?;
    uncouple(world, target, front);
    Ok(true)
}
