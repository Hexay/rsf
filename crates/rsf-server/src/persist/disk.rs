//! The disk form (`SaveInfo.forDisk`) around the shared `Save` chain (`entity::save::save`):
//! `begin` turns the network form an entity carries (`Restored`) back into its disk base — the
//! disk-only fields a loaded record had (`DiskOnly`), no `scale`; `finish` applies the disk
//! branches of the M1–M4 types' `Save` overrides. A new type branches on `info.for_disk` in its
//! own part instead (docs/server/PERSISTENCE.md § Opting in).

use bevy_ecs::prelude::*;
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{
    BaseResource, BuildingPrivilege, BuildingPrivilegeGroupMember, Entity as ProtoEntity,
    LootableCorpsePrivate, Magazine as ProtoMagazine, OwnerInfo, PlayerNameID, Spawnable,
    StorageBox,
};

use crate::building::Placed;
use crate::combat::corpse::PlayerCorpse;
use crate::entity::save::SaveInfo;
use crate::entity::spawn::Spawnable as LiveSpawnable;
use crate::entity::{NetId, NetIndex, held::Held, player::Player};
use crate::gather::resource::Resource;
use crate::guns::magazine::Magazine;
use crate::item::save::save_container;
use crate::loot::LootInventory;
use crate::privilege::{DecayState, Privilege};
use crate::truth::Prefabs;

/// The disk-only fields of a loaded record (what `entity::saved::network_form` drops or
/// replaces), written back unless a live component owns them.
#[derive(Component, Debug, Clone, Default)]
pub struct DiskOnly(pub Box<ProtoEntity>);

impl DiskOnly {
    pub fn of(disk: &ProtoEntity) -> Self {
        Self(Box::new(ProtoEntity {
            spawnable: disk.spawnable.clone(),
            owner_info: disk.owner_info.clone(),
            storage_box: disk.storage_box.clone(),
            loot_container: disk.loot_container.clone(),
            vending_dynamic_pricing: disk.vending_dynamic_pricing.clone(),
            electric_generator: disk.electric_generator.clone(),
            puzzle_reset: disk.puzzle_reset.clone(),
            decay_entity: disk.decay_entity.clone(),
            resource: disk.resource.clone(),
            base_oven: disk.base_oven.clone(),
            base_vehicle: disk.base_vehicle.clone(),
            ..Default::default()
        }))
    }
}

/// Before the parts: the loaded record's disk-only fields, and no network `scale`
/// (`BaseEntity.Save` writes it only for the network).
pub fn begin(world: &World, e: Entity, msg: &mut ProtoEntity) {
    if let Some(b) = msg.base_entity.as_mut() {
        b.scale = Default::default();
    }
    let Some(DiskOnly(d)) = world.get::<DiskOnly>(e) else {
        return;
    };
    let d = d.as_ref().clone();
    msg.spawnable = d.spawnable;
    msg.owner_info = d.owner_info;
    msg.storage_box = d.storage_box;
    msg.loot_container = d.loot_container;
    msg.vending_dynamic_pricing = d.vending_dynamic_pricing;
    msg.electric_generator = d.electric_generator;
    msg.puzzle_reset = d.puzzle_reset;
    msg.base_oven = d.base_oven;
    msg.base_vehicle = d.base_vehicle;
    if world.get::<Resource>(e).is_none() {
        msg.resource = d.resource;
    }
    if let (Some(m), Some(saved)) = (msg.decay_entity.as_mut(), d.decay_entity) {
        m.decay_timer = saved.decay_timer;
        m.upkeep_timer = saved.upkeep_timer;
    }
}

/// After the parts: the disk branches of the existing types' `Save`.
pub fn finish(world: &World, e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    owner_info(world, e, msg);
    spawnable(world, e, msg);
    resource(world, e, msg);
    if let (Some(s), Some(d)) = (world.get::<DecayState>(e), msg.decay_entity.as_mut()) {
        d.decay_timer = s.decay_timer;
        d.upkeep_timer = s.upkeep_timer;
    }
    if let Some(p) = world.get::<Privilege>(e) {
        msg.building_privilege = Some(Box::new(privilege(p)));
    }
    if let Some(LootInventory(c)) = world.get::<LootInventory>(e) {
        msg.storage_box = Some(Box::new(StorageBox {
            contents: Some(Box::new(save_container(c))),
        }));
    }
    if world.get::<Held>(e).is_some() {
        msg.base_melee = None;
    }
    if let (Some(m), Some(bp)) = (world.get::<Magazine>(e), msg.base_projectile.as_mut()) {
        bp.primary_magazine = Some(Box::new(magazine(m)));
    }
    if let Some(c) = world.get::<PlayerCorpse>(e) {
        corpse(world, c, msg);
    }
    if world.get::<Player>(e).is_some() {
        super::player_disk::save(world, e, info, msg);
    }
}

/// port: BaseEntity.Save — `ownerInfo.steamid = OwnerID` on disk when it is set.
fn owner_info(world: &World, e: Entity, msg: &mut ProtoEntity) {
    if let Some(p) = world.get::<Placed>(e).filter(|p| p.owner != 0) {
        msg.owner_info = Some(Box::new(OwnerInfo { steamid: p.owner }));
    }
}

/// port: Spawnable.Save — the population a live spawnable counts toward.
fn spawnable(world: &World, e: Entity, msg: &mut ProtoEntity) {
    if let Some(s) = world.get::<LiveSpawnable>(e) {
        msg.spawnable = Some(Box::new(Spawnable {
            population: s.population,
        }));
    }
}

/// port: ResourceEntity.Save (forDisk: `health`) / StagedResourceEntity.Save (health and stage,
/// both forms: the network form keeps them).
fn resource(world: &World, e: Entity, msg: &mut ProtoEntity) {
    let Some(r) = world.get::<Resource>(e) else {
        return;
    };
    let staged = world
        .get::<crate::entity::Networkable>(e)
        .and_then(|n| world.resource::<Prefabs>().get(n.prefab_id))
        .is_some_and(|p| p.is("StagedResourceEntity"));
    let stage = if staged {
        msg.resource.as_ref().map_or(0, |r| r.stage)
    } else {
        0
    };
    msg.resource = Some(Box::new(BaseResource {
        health: r.health,
        stage,
    }));
}

/// port: BuildingPrivlidge.Save (forDisk) — `recentGroupMembers` when any, every authorised
/// userid (a fresh `PlayerNameID`: no name).
fn privilege(p: &Privilege) -> BuildingPrivilege {
    BuildingPrivilege {
        users: p
            .authorized
            .iter()
            .map(|userid| PlayerNameID {
                username: None,
                userid,
            })
            .collect(),
        recent_group_members: p
            .recent
            .iter()
            .map(|&(userid, last_counted_time)| BuildingPrivilegeGroupMember {
                userid,
                last_counted_time,
            })
            .collect(),
        ..Default::default()
    }
}

/// port: Magazine.Save — disk always carries it (BaseProjectile.Save `forDisk`).
fn magazine(m: &Magazine) -> ProtoMagazine {
    ProtoMagazine {
        capacity: m.capacity,
        contents: if m.ammo_type != 0 { m.contents } else { 0 },
        ammo_type: m.ammo_type,
    }
}

/// port: LootableCorpse.Save + PlayerCorpse.Save + BaseCorpse.Save (forDisk) — every container as
/// `privateData`, no `storageBox`; `corpse.parentID` only while the parent exists.
fn corpse(world: &World, c: &PlayerCorpse, msg: &mut ProtoEntity) {
    msg.storage_box = None;
    if let Some(lc) = msg.lootable_corpse.as_mut() {
        lc.private_data = Some(Box::new(LootableCorpsePrivate {
            container: c.containers.iter().map(save_container).collect(),
        }));
    }
    let alive = world.resource::<NetIndex>().0.contains_key(&NetId(c.parent.0));
    if let Some(k) = msg.corpse.as_mut() {
        k.parent_id = NetworkableId(if alive { c.parent.0 } else { 0 });
    }
}
