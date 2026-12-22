//! TinCanAlarm's trigger. The prefab's is active from spawn: a 10 m line ahead of the can, armed or
//! not, until `UpdateTrigger` runs (Load, CutWire) and lays it along the wire or turns it off.

use std::collections::BTreeMap;

use bevy_ecs::prelude::*;
use rsf_physics::{Obb, QueryFilter, Vec3, Volume, v3};

use super::tin_can::{is_tin_can, trigger_alarm};
use crate::deployable::ctx;
use crate::deployable::small::entities_port::{TinCanTrigger, WireOutcome, WireTouch, tin_can_on_object_added};
use crate::entity::bounds::{position, rotation_of};
use crate::entity::net_cached::{net_cached, put_slot, take_slot};
use crate::entity::saved::Restored;
use crate::entity::trigger_frame::trigger_frame;
use crate::entity::{NetId, NetIndex, Networkable, player_flags};
use crate::math::unity::{add_v, distance_v, scale_v, sub_v};
use crate::physics::Physics;
use crate::truth::Prefabs;

/// `wireOrigin.localPosition`.
const WIRE_ORIGIN: Vec3 = v3(-0.11384256, 1.0211657, -0.010747274);
/// `UpdateTrigger`'s width and height; the collider is a unit cube.
const WIDTH: f32 = 0.15;

#[derive(Default)]
struct Trip {
    contents: Vec<u64>,
    last: TinCanTrigger,
}

/// Per can (net id): its trigger's contents and debounce.
#[derive(Default)]
struct Trips(BTreeMap<u64, Trip>);

struct Cans(Vec<(u64, Entity)>);

fn cans(world: &mut World) -> Cans {
    let all: Vec<_> = world.query::<(Entity, &Networkable)>().iter(world).map(|(e, n)| (n.id.0, e)).collect();
    let mut cans: Vec<_> = all.into_iter().filter(|&(_, e)| is_tin_can(world, e)).collect();
    cans.sort_unstable();
    Cans(cans)
}

/// The prefab's `trigger` at the can's pose, and its `interestLayers`.
fn prefab_trigger(world: &World, e: Entity) -> Option<(Volume, i32)> {
    let id = world.get::<Networkable>(e)?.prefab_id;
    let t = world.resource::<Prefabs>().get(id)?.components.of_type("PlayerDetectionTrigger").next()?;
    Some((t.world_volumes(&trigger_frame(world, e)).into_iter().next()?, t.interest_layers))
}

/// port: TinCanAlarm.UpdateTrigger — its volume; `None` while off.
#[crate::probe::hit]
fn volume(world: &World, e: Entity) -> Option<Volume> {
    let (default, _) = prefab_trigger(world, e)?;
    let Some(record) = world.get::<Restored>(e).and_then(|r| r.0.tin_can_alarm.as_ref()) else { return Some(default) };
    let end = v3(record.end_point.x, record.end_point.y, record.end_point.z);
    if end == Vec3::ZERO {
        return None;
    }
    let origin = position(world, e)? + rotation_of(world, e).rotate(WIRE_ORIGIN);
    let rotation = crate::math::rot::look_rotation(sub_v(end, origin), Vec3::UP);
    let half = v3(WIDTH, WIDTH, distance_v(end, origin)) * 0.5;
    Some(Volume::Box(Obb { center: scale_v(add_v(origin, end), 0.5), rotation, half }))
}

/// `OnObjectAdded`'s lift to the mount or parent. No Rigidbody on the can: only what has one enters,
/// so never a wall or a door.
fn touch(world: &World, id: u64) -> Option<WireTouch> {
    let index = world.resource::<NetIndex>();
    let e = *index.0.get(&NetId(id))?;
    let of = |e: Entity, types: &[&str]| types.iter().any(|t| ctx::is(world, e, t));
    if !of(e, &["BasePlayer", "BaseNpc", "BaseNPC2", "BaseVehicle"]) {
        return None;
    }
    let mount = player_flags::get_mounted(world, e);
    let lifted = mount.or_else(|| crate::children::parent_of(world, e)).unwrap_or(e);
    Some(WireTouch {
        entity: world.get::<Networkable>(lifted)?.id.0,
        block_through_wall: false,
        triggers: of(lifted, &["BasePlayer", "Door", "BaseNpc", "BaseNPC2", "BaseVehicle", "Elevator", "Lift"]),
    })
}

/// port: TriggerBase.OnTriggerEnter (PlayerDetectionTrigger) — a can's, at each physics step.
/// TODO(exact): several entering in one step do so in PhysX's pair order, ours in net id order.
#[crate::probe::hit]
pub fn step(world: &mut World) {
    if !crate::vehicle::hurt::physics_stepped(world) {
        return;
    }
    let cans = net_cached(world, (), cans);
    if cans.0.is_empty() {
        return;
    }
    let phys = world.resource::<Physics>().clone();
    let realtime = crate::sim::realtime(world);
    let mut trips = take_slot::<Trips>(world);
    trips.0.retain(|id, _| cans.0.iter().any(|(c, _)| c == id));
    for &(id, e) in &cans.0 {
        let trip = trips.0.entry(id).or_default();
        let Some((_, mask)) = prefab_trigger(world, e) else { continue };
        let mut now = volume(world, e).map_or_else(Vec::new, |v| phys.world.overlap_owners(&v, &QueryFilter::mask(mask)));
        now.sort_unstable();
        for &o in now.iter().filter(|o| !trip.contents.contains(o)) {
            if tin_can_on_object_added(&mut trip.last, touch(world, o), realtime) == WireOutcome::TriggerAlarm {
                trigger_alarm(world, e);
            }
        }
        trip.contents = now;
    }
    put_slot(world, trips);
}
