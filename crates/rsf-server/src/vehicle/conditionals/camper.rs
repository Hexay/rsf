//! VehicleModuleCamper's conditional refresh: its seats, bbq and storage follow the active
//! `CamperSeatConfig` (truth vehiclemodules.json `seatConfig`).

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3};

use super::ModuleConditionals;
use super::data::{ModuleData, SeatConfig};
use crate::entity::bounds::StoredRotation;
use crate::entity::{NetworkDirty, Transform};
use crate::math::unity::euler_angles;
use crate::math::unity::transform::{Local, inverse_transform_point, local, local_for_world, world_position, world_rotation};
use crate::vehicle::ballista::pose::entity_chain;
use crate::weapons::world_object::Parented;

/// port: VehicleModuleCamper.GetSeatConfig — the last active conditional's CamperSeatConfig.
#[crate::probe::hit]
fn seat_config(world: &World, module: Entity) -> Option<SeatConfig> {
    let def = world.get_resource::<ModuleData>()?.modules.get(&crate::vehicle::prefab(world, module)?.id)?;
    let active = &world.get::<ModuleConditionals>(module)?.active;
    def.conditionals.iter().zip(active).filter(|(_, a)| **a).filter_map(|(c, _)| c.seat_config.clone()).next_back()
}

/// [`post_conditional_refresh_port`] on a live server only (`rsf.camper.live`) until
/// `set_child_pose` is exact.
pub fn post_conditional_refresh(world: &mut World, module: Entity) {
    if world.get_resource::<crate::config::ServerConfig>().is_some_and(|c| c.camper_live) {
        post_conditional_refresh_port(world, module);
    }
}

/// port: VehicleModuleCamper.PostConditionalRefresh — each mountable to its seat position, the bbq
/// and storage to their pose, each with a network update.
#[crate::probe::hit]
fn post_conditional_refresh_port(world: &mut World, module: Entity) {
    if !crate::vehicle::prefab(world, module).is_some_and(|i| i.is("VehicleModuleCamper")) {
        return;
    }
    let Some(cfg) = seat_config(world, module) else { return };
    let frame = entity_chain(world, module);
    let target = |chain: &[Local]| {
        let full: Vec<Local> = frame.iter().chain(chain).copied().collect();
        (world_position(&full), world_rotation(&full))
    };
    for (index, seat) in mountables(world, module) {
        let Some(Some(chain)) = usize::try_from(index).ok().and_then(|i| cfg.seats.get(i)) else { continue };
        let (pos, _) = target(chain);
        set_child_pose(world, seat, &frame, pos, None);
    }
    let camper = world.get::<crate::entity::saved::Restored>(module).and_then(|r| r.0.camper_module.as_deref().cloned());
    let link = |id: u64| (id != 0).then(|| crate::farming::entity_of(world, id)).flatten();
    let bbq = camper.as_ref().and_then(|c| link(c.bbq_id.0));
    let storage = camper.as_ref().and_then(|c| link(c.storage_id.0));
    for (e, chain) in [(bbq, &cfg.stove), (storage, &cfg.storage)] {
        let (Some(e), Some(chain)) = (e, chain) else { continue };
        let (pos, rot) = target(chain);
        set_child_pose(world, e, &frame, pos, Some(rot));
    }
}

/// `mountPoints[i].mountable` that live: the spawn's seats, else the loaded save's mount points
/// (disk-only: `Restored` is the network form, without `baseVehicle`).
fn mountables(world: &World, module: Entity) -> Vec<(i32, Entity)> {
    if let Some(s) = world.get::<crate::vehicle::spawned::MountPointSeats>(module) {
        return s.0.iter().copied().filter(|&(_, e)| world.get_entity(e).is_ok()).collect();
    }
    let saved = world.get::<crate::persist::disk::DiskOnly>(module).and_then(|d| d.0.base_vehicle.as_deref());
    saved
        .into_iter()
        .flat_map(|b| &b.mount_points)
        .filter_map(|m| Some((m.index, crate::farming::entity_of(world, m.mountable_id.0)?)))
        .collect()
}

/// A child of the module (`frame` = the module's chain) assigned `transform.position` then, when
/// given, `transform.rotation`; the local pose Unity keeps, then `SendNetworkUpdate`.
/// TODO(exact): every write matches hurt-load bit for bit (RSF_VECTORS_CAMPER_LIVE=1); the gate
/// comes off in its own push.
fn set_child_pose(world: &mut World, e: Entity, frame: &[Local], pos: Vec3, rot: Option<Quat>) {
    let Some(old_rot) = local_rotation(world, e) else { return };
    let local_pos = inverse_transform_point(frame, pos);
    let local_rot = rot.map_or(old_rot, |q| {
        let chain: Vec<Local> = frame.iter().copied().chain([local(local_pos, old_rot)]).collect();
        local_for_world(&chain, q)
    });
    if let Some(p) = world.get::<Parented>(e).copied() {
        let chain: Vec<Local> = frame.iter().copied().chain([local(local_pos, local_rot)]).collect();
        crate::children::parenting::set_pose(world, e, world_position(&chain), world_rotation(&chain));
        world.entity_mut(e).insert(Parented { local_pos, local_rot, ..p });
    } else {
        let euler: crate::math::Vec3 = euler_angles(local_rot).into();
        if let Some(mut tf) = world.get_mut::<Transform>(e) {
            tf.position = local_pos.into();
            tf.rotation = euler;
        }
        // an assigned rotation is kept as the quaternion; its Euler alone rebuilds it ulps off
        if rot.is_some() || world.get::<StoredRotation>(e).is_some() {
            world.entity_mut(e).insert(StoredRotation { q: local_rot, euler });
        }
    }
    world.entity_mut(e).insert(NetworkDirty);
}

/// `e`'s stored `localRotation`: a spawned child's `Parented`, a restored child's local `Transform`.
fn local_rotation(world: &World, e: Entity) -> Option<Quat> {
    if let Some(p) = world.get::<Parented>(e) {
        return Some(p.local_rot);
    }
    world.get::<Transform>(e).map(|_| crate::entity::bounds::transform_rotation(world, e))
}
