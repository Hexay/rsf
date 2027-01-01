//! The child-id parts of a freshly spawned vehicle's `Save` (a loaded record keeps its own):
//! `BaseVehicle.mountPoints`, `BaseVehicleModule.FirstSocketIndex`, `VehicleModuleStorage`'s
//! storage unit, `VehicleModuleCamper`'s locker / bbq / storage.

use bevy_ecs::prelude::*;
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{
    BaseVehicle, BaseVehicleMountPoint, CamperModule, Entity as ProtoEntity, SimpleUID, VehicleModule,
};

use crate::entity::Networkable;
use crate::entity::saved::Restored;
use crate::entity::save::SaveInfo;
use crate::persist::disk::DiskOnly;
use crate::truth::Prefabs;

/// `BaseVehicle.mountPoints[i].mountable` of a spawned vehicle: (index, seat).
#[derive(Component, Debug, Clone, Default)]
pub struct MountPointSeats(pub Vec<(i32, Entity)>);

fn net_id(world: &World, e: Entity) -> NetworkableId {
    NetworkableId(world.get::<Networkable>(e).map_or(0, |n| n.id.0))
}

/// What a train car's `Spawn` overrides do after `base.Spawn()`, its first snapshot and its template children: onto the
/// track, then a loot wagon's crates (`crates`: not where they come on their own).
pub fn after_base_spawn(world: &mut World, e: Entity, crates: bool) {
    super::engine::train_car::place(world, e);
    if crates {
        super::engine::wagon_crates::spawn(world, e);
    }
}

/// port: BaseVehicle.SpawnSubEntities' `mountPoints[i].mountable`, VehicleModuleCamper.Spawn's
/// `activeLocker`/`activeBbq`/`activeStorage`, and an unattached module's `FirstSocketIndex = -1`
/// — after `e`'s template children spawned (`kids`, in spawn order). Skips a loaded entity.
#[crate::probe::hit]
pub fn link(world: &mut World, e: Entity, kids: &[Entity]) {
    if world.get::<DiskOnly>(e).is_some() {
        return;
    }
    let Some(info) = world.get::<Networkable>(e).and_then(|n| world.resource::<Prefabs>().get(n.prefab_id)).cloned() else {
        return;
    };
    if !info.is("BaseVehicle") {
        return;
    }
    let path = |world: &World, k: Entity| {
        world.get::<Networkable>(k).and_then(|n| world.resource::<Prefabs>().get(n.prefab_id)).map(|p| p.path.to_lowercase())
    };
    let is = |world: &World, k: Entity, t: &str| {
        world.get::<Networkable>(k).and_then(|n| world.resource::<Prefabs>().get(n.prefab_id)).is_some_and(|p| p.is(t))
    };
    let mut free: Vec<Entity> = kids.to_vec();
    let mut seats = Vec::new();
    for (i, mp) in info.fields.vehicle.iter().flat_map(|v| v.mount_points.iter()).enumerate() {
        if let Some(at) = free.iter().position(|&k| path(world, k).as_deref() == Some(mp.prefab.as_str())) {
            seats.push((i as i32, free.remove(at)));
        }
    }
    let storage = kids.iter().copied().find(|&k| is(world, k, "StorageContainer"));
    let camper = CamperModule {
        bbq_id: kids.iter().copied().find(|&k| is(world, k, "BaseOven")).map_or(NetworkableId(0), |k| net_id(world, k)),
        locker_id: kids.iter().copied().find(|&k| is(world, k, "Locker")).map_or(NetworkableId(0), |k| net_id(world, k)),
        storage_id: kids
            .iter()
            .copied()
            .find(|&k| is(world, k, "StorageContainer") && !is(world, k, "BaseOven") && !is(world, k, "Locker"))
            .map_or(NetworkableId(0), |k| net_id(world, k)),
    };
    let storage_uid = storage.map_or(NetworkableId(0), |k| net_id(world, k));
    let base_train = super::engine::train_car::base_train(world, e, &info, kids);
    world.entity_mut(e).insert(MountPointSeats(seats));
    crate::deployable::games::card_host::link(world, e);
    let Some(mut r) = world.get_mut::<Restored>(e) else { return };
    let msg = &mut r.0;
    if info.is("BaseVehicleModule") && msg.vehicle_module.is_none() {
        msg.vehicle_module = Some(Box::new(VehicleModule { socket_index: -1 }));
    }
    if info.is("VehicleModuleStorage") {
        storage_spawn(msg, storage_uid);
    }
    if info.is("VehicleModuleCamper") {
        msg.camper_module = Some(Box::new(camper));
    }
    if let Some(t) = base_train {
        msg.base_train = Some(Box::new(t));
    }
    super::engine::wagon_loot::on_child_added(world, e);
}

/// port: VehicleModuleStorage.Spawn — `CreateStorageEntity`'s `storageUnitInstance` (the storage
/// itself spawned as a template child).
#[crate::probe::hit]
fn storage_spawn(msg: &mut ProtoEntity, storage_uid: NetworkableId) {
    msg.simple_uid = Some(Box::new(SimpleUID { uid: storage_uid }));
}

/// port: BaseVehicle.Save (forDisk) of a spawned vehicle: the mount points whose seat lives.
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    let (true, Some(MountPointSeats(seats))) = (info.for_disk, world.get::<MountPointSeats>(e)) else {
        return;
    };
    let mount_points = seats
        .iter()
        .filter(|&&(_, s)| world.get::<Networkable>(s).is_some())
        .map(|&(index, s)| BaseVehicleMountPoint { index, mountable_id: net_id(world, s) })
        .collect();
    msg.base_vehicle = Some(Box::new(BaseVehicle { mount_points }));
}
