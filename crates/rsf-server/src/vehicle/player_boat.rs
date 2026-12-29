//! A `PlayerBoat` made by a boat building station (PlayerBoat.cs:509-830, 949-966, 2050-2053): its spawn's invokes,
//! `Init`, and its own part of the record. The engine-free rest: `rsf_vehicle::player_boat`.
//! Its Rigidbody and its forces: `item_physics::physx::player_boat`, `player_boat_step`. Who is aboard: `player_boat_aboard`.
//! TODO(exact): `CalculateRepairCost`.

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3, v3};
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, PlayerBoat};
use rsf_proto::generated::unityengine::Vector3;

use crate::base::flags::{BUSY, ON};
use crate::children::parenting::set_parent;
use crate::deployable::{Timer, ctx, sail};
use crate::entity::bounds::{position, transform_rotation};
use crate::entity::saved::Restored;
use crate::math::unity::{euler_angles, inverse, mul, rotate};

fn wire(v: Vec3) -> Vector3 {
    Vector3 { x: v.x, y: v.y, z: v.z }
}

fn record(world: &mut World, boat: Entity, f: impl FnOnce(&mut PlayerBoat)) {
    if let Some(mut r) = world.get_mut::<Restored>(boat) {
        f(r.0.player_boat.get_or_insert_with(Default::default));
    }
}

/// port: PlayerBoat.ServerInit — a fresh boat's (a loaded one's invokes: `determinism::start_list`).
/// TODO(exact): `Invoke(BakeDragAngles, 0)` (`DragByAngle`'s table); a loaded boat's `StartDeployAndEditCoolDown`.
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    if !ctx::is(world, e, "PlayerBoat") {
        return;
    }
    super::player_boat_aboard::schedule(world, e);
    if world.contains_resource::<crate::stability::LoadingSave>() {
        return;
    }
    reset_time_since_used(world, e);
    super::decay::schedule_decay(world, e, super::decay::PLAYER_BOAT, "PlayerBoat.ServerInit");
    ctx::invoke(world, e, Timer::BoatStartDeployAndEditCoolDown, 0.0);
}

/// port: PlayerBoat.ResetTimeSinceUsed
#[crate::probe::hit]
fn reset_time_since_used(world: &mut World, e: Entity) {
    let now = crate::determinism::start::time(world);
    if let Some(mut v) = world.get_mut::<super::Vehicle>(e) {
        v.last_used_zero = Some(now);
    }
}

/// `timeSinceLastUsed` at `now`: since our reset, else as saved and counted on from the load; `None` off a player boat.
pub fn time_since_last_used(world: &World, e: Entity, now: f32) -> Option<f32> {
    if let Some(zero) = world.get::<super::Vehicle>(e).and_then(|v| v.last_used_zero) {
        return Some(now - zero);
    }
    let saved = world.get::<Restored>(e)?.0.player_boat.as_deref()?.time_since_last_used;
    Some(saved + world.get_resource::<crate::persist::clocks::LoadedAt>().map_or(0.0, |l| now - l.time))
}

/// port: PlayerBoat.StartDeployAndEditCoolDown — `GlobalEditFinishUseInterval` is 0.
#[crate::probe::hit]
pub fn start_deploy_and_edit_cool_down(world: &mut World, e: Entity) {
    ctx::cancel(world, e, Timer::BoatClearDeployAndEditCoolDown);
    ctx::set_local(world, e, BUSY, true);
    ctx::update_now(world, e);
    ctx::invoke(world, e, Timer::BoatClearDeployAndEditCoolDown, crate::deployable::boat_station::EDIT_FINISH_USE_INTERVAL);
}

/// port: PlayerBoat.ClearDeployAndEditCoolDown
#[crate::probe::hit]
pub fn clear_deploy_and_edit_cool_down(world: &mut World, e: Entity) {
    ctx::set_local(world, e, BUSY, false);
    ctx::update_now(world, e);
}

/// port: PlayerBoat.OnCreatedAtBBS
#[crate::probe::hit]
pub fn on_created_at_bbs(world: &mut World, boat: Entity, station: Entity) {
    let (Some(at), Some(station_at)) = (position(world, boat), position(world, station)) else { return };
    let back: Quat = inverse(transform_rotation(world, boat));
    let local_pos = rotate(back, station_at - at);
    let local_rot = euler_angles(mul(back, transform_rotation(world, station)));
    record(world, boat, |b| {
        b.last_edit_local_pos = wire(local_pos);
        b.last_edit_local_rot = wire(local_rot);
    });
}

/// port: PlayerBoat.Init — not `loading`.
#[crate::probe::hit]
pub fn init(world: &mut World, boat: Entity, blocks: &[Entity], ents: &[Entity], half_extents: Vec3) {
    for &block in blocks {
        set_parent(world, block, Some(boat), 0, true, false);
    }
    parent_child_entities(world, boat, ents);
    let mut size = half_extents * 2.0;
    size.y += 6.0;
    record(world, boat, |b| b.size = wire(size));
    calculate_health(world, boat, blocks);
    crate::parent::boat_triggers::parent_block_triggers(world, boat, blocks);
    for &block in blocks {
        switch_to_vehicle(world, block);
    }
    #[cfg(feature = "physx")]
    crate::item_physics::physx::player_boat::init(world, boat);
    crate::parent::boat_triggers::set_parents_swimmers(world, boat, true);
    super::player_boat_anchored::on_anchored_changed(world, boat);
    set_spawn_time(world, boat);
}

/// `Init`'s `boatSpawnTime`, which `PostServerLoad` runs again for a loaded boat.
pub fn set_spawn_time(world: &mut World, boat: Entity) {
    if !ctx::is(world, boat, "PlayerBoat") {
        return;
    }
    let now = crate::determinism::start::time(world);
    if let Some(mut v) = world.get_mut::<super::Vehicle>(boat) {
        v.boat_spawn_time = Some(now);
    }
}

/// port: PlayerBoat.ParentChildEntities — with OnEntitiesAddedToBoat: over `children`, blocks first.
#[crate::probe::hit]
fn parent_child_entities(world: &mut World, boat: Entity, ents: &[Entity]) {
    for &e in ents {
        set_parent(world, e, Some(boat), 0, true, false);
        super::mount::reroot_rider(world, e);
    }
    for &e in ents {
        on_added_to_boat(world, e);
    }
}

/// `IBoatBuildingPiece.OnAddedToBoat`.
/// TODO(exact): Plank's and SmallRamp's `ParentTrigger.associatedMountable`.
fn on_added_to_boat(world: &mut World, e: Entity) {
    if ctx::is(world, e, "Sail") {
        sail::raise(world, e, None);
    } else if ctx::is(world, e, "Anchor") {
        crate::deployable::anchor::raise(world, e, None);
    } else if ctx::is(world, e, "SmallEngine") {
        ctx::set(world, e, ON, false);
    }
}

/// port: PlayerBoat.CalculateHealth — not `loading`.
#[crate::probe::hit]
fn calculate_health(world: &mut World, boat: Entity, blocks: &[Entity]) {
    use crate::combat::health_port::{get_health, override_max_health, set_health_and_send};
    let (mut health, mut max) = (0.0f32, 0.0f32);
    for &b in blocks {
        max += crate::building::block_port::boat_max_health(world, b).unwrap_or(0.0);
        health += get_health(world, b);
    }
    override_max_health(world, boat, max, true, true);
    set_health_and_send(world, boat, health);
}

/// port: BoatBuildingBlock.SwitchToVehicle — not `loading`; our blocks always have their skin.
#[crate::probe::hit]
fn switch_to_vehicle(world: &mut World, block: Entity) {
    if let Some(mut r) = world.get_mut::<Restored>(block) {
        r.0.boat_building_block = None;
    }
}

/// port: PlayerBoat.SetDimensions — the bounds of a boat whose record has its size.
#[crate::probe::hit]
pub fn bounds(b: &PlayerBoat) -> Option<rsf_physics::vanilla::Bounds> {
    let s = &b.size;
    (s.x != 0.0).then(|| rsf_physics::vanilla::Bounds::from_size(v3(0.0, s.y / 8.0, 0.0), v3(s.x, s.y, s.z)))
}

/// port: PlayerBoat.Save — the record's, `timeSinceLastUsed` for the disk only.
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, for_disk: bool, time: f32, msg: &mut ProtoEntity) {
    if let Some(b) = msg.player_boat.as_mut() {
        b.time_since_last_used = if for_disk { time_since_last_used(world, e, time).unwrap_or(0.0) } else { 0.0 };
    }
}
