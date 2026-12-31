//! The disk form (`SaveInfo.forDisk`) around the shared `Save` chain (`entity::save::save`):
//! `begin` turns the network form an entity carries (`Restored`) back into its disk base — the
//! disk-only fields a loaded record had (`DiskOnly`), no `scale`; `finish` applies the disk
//! branches of the M1–M4 types' `Save` overrides. A new type branches on `info.for_disk` in its
//! own part instead (docs/server/PERSISTENCE.md § Opting in).

use bevy_ecs::prelude::*;
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{
    BaseResource, BuildingPrivilege, BuildingPrivilegeGroupMember, Entity as ProtoEntity,
    LootableCorpse as ProtoLootable, LootableCorpsePrivate, Magazine as ProtoMagazine, ModularCar as ProtoModularCar, OwnerInfo, Spawnable,
    StorageBox,
};

use crate::combat::corpse::PlayerCorpse;
use crate::entity::save::SaveInfo;
use crate::entity::save_chain::{SaveLink, flat};
use crate::entity::spawn::Spawnable as LiveSpawnable;
use crate::entity::{NetId, NetIndex, player::Player};
use crate::gather::resource::Resource;
use crate::guns::magazine::Magazine;
use crate::item::save::save_container;
use crate::loot::LootInventory;
use crate::privilege::{DecayState, Privilege};
use crate::deployable::ctx;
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
            clan_manager: disk.clan_manager.clone(),
            powergrid_manager: disk.powergrid_manager.clone(),
            base_player: disk.base_player.clone(),
            lootable_corpse: disk.lootable_corpse.as_deref().map(|c| {
                Box::new(ProtoLootable {
                    streamer_name: c.streamer_name.clone(),
                    ..Default::default()
                })
            }),
            modular_car: disk.modular_car.as_deref().map(|m| Box::new(ProtoModularCar { lock_code: m.lock_code.clone(), ..Default::default() })),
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
    msg.clan_manager = d.clan_manager;
    msg.powergrid_manager = d.powergrid_manager;
    if world.get::<Resource>(e).is_none() {
        msg.resource = d.resource;
    }
    if let (Some(m), Some(saved)) = (msg.modular_car.as_mut(), d.modular_car) {
        m.lock_code = saved.lock_code;
    }
    if let (Some(m), Some(saved)) = (msg.decay_entity.as_mut(), d.decay_entity) {
        m.decay_timer = saved.decay_timer;
        m.upkeep_timer = saved.upkeep_timer;
    }
}

/// After the parts: the disk branches of the existing types' `Save`.
pub fn finish(world: &World, e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    owner_info(world, e, msg);
    if let Some(p) = crate::spawn_group::puzzle_port::saved(world, e, msg.puzzle_reset.as_deref()) {
        msg.puzzle_reset = Some(Box::new(p));
    }
    spawnable(world, e, msg);
    resource(world, e, msg);
    if let (Some(s), Some(d)) = (world.get::<DecayState>(e), msg.decay_entity.as_mut()) {
        d.decay_timer = s.decay_timer;
        d.upkeep_timer = s.upkeep_timer;
    }
    if let Some(p) = world.get::<Privilege>(e) {
        msg.building_privilege = Some(Box::new(privilege(world, p)));
    }
    if ctx::is(world, e, "ItemBasedFlowRestrictor") {
        restrictor_save(world, e, msg);
    } else if !ctx::is(world, e, "ContainerIOEntity") {
        storage_box(world, e, msg);
    }
    if ctx::is(world, e, "WhitelistLootContainer") {
        crate::missions::whitelist::save(world, e, info, msg);
    } else if flat(world, e, "LootContainer") {
        crate::loot::refresh::save(world, e, info, msg);
    }
    crate::loot::fridge_disk::save(world, e, info, msg);
    crate::io::grid::save(world, e, info, msg);
    crate::notify::contacts_save::save(world, info, msg);
    crate::livestock::save_pose::save(world, e, msg);
    crate::livestock::familiarity::save(world, e, msg);
    crate::livestock::condition::save(world, e, msg);
    crate::weapons::explosive::save_disk(world, e, msg);
    crate::monument_blocker::save_disk(world, e, msg);
    crate::events::heli::wreck::save(world, e, msg);
    if world.get::<crate::entity::saved::Restored>(e).is_some() {
        super::clocks::advance(world, info, msg);
    }
    if let (Some(m), Some(bp)) = (world.get::<Magazine>(e), msg.base_projectile.as_mut()) {
        bp.primary_magazine = Some(Box::new(magazine(m)));
    }
    if let Some(c) = world.get::<PlayerCorpse>(e) {
        corpse(world, e, c, msg);
    }
    if world.get::<Player>(e).is_some() {
        super::player_disk::save(world, e, info, msg);
    } else if crate::npc::is(world, e) {
        npc_player(world, e, info, msg);
    }
}

/// port: BasePlayer.Save (forDisk) of a restored player-type NPC (shopkeepers, mission
/// providers): the server runs none of its disk-only state (life stories, crafter; inventory and
/// bleeding: `npc::disk_state`), so the loaded `basePlayer` goes back under the live flags, held
/// item, model state and health, its timers counted down (`LoadedTimers`). A spawned one's record is
/// `npc::player_data`'s, its inventory live.
#[crate::probe::hit]
fn npc_player(world: &World, e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    let Some(saved) = world.get::<DiskOnly>(e).and_then(|d| d.0.base_player.as_deref()) else {
        return;
    };
    let mut bp = saved.clone();
    if let Some(live) = msg.base_player.take() {
        bp.player_flags = live.player_flags;
        bp.held_entity = live.held_entity;
        bp.model_state = live.model_state;
        if world.get::<crate::entity::inventory::PlayerInventory>(e).is_some() {
            bp.inventory = live.inventory;
        }
    }
    // PlayerMetabolism.Save: `health = owner.Health()`
    if let (Some(m), Some(c)) = (bp.metabolism.as_mut(), world.get::<crate::combat::hurt::Combat>(e)) {
        m.health = c.health;
    }
    if let Some(t) = world.get::<super::player_disk::LoadedTimers>(e) {
        let id = world.get::<crate::entity::Networkable>(e).map_or(0, |n| n.id.0);
        t.save(world, (id, bp.userid), info, &mut bp);
    } else {
        // a spawned one's, never set
        (bp.loading_timeout, bp.mortar_cooldown) = (-info.real_time(world), -info.game_time(world));
    }
    msg.base_player = Some(Box::new(bp));
}

/// port: BaseEntity.Save — `ownerInfo.steamid = OwnerID` on disk when it is set.
#[crate::probe::hit]
fn owner_info(world: &World, e: Entity, msg: &mut ProtoEntity) {
    let owner = match crate::deployable::signs::access::owner(world, e) {
        0 => world.get::<crate::base::lock::LockState>(e).map_or(0, |l| l.owner),
        o => o,
    };
    if owner != 0 {
        msg.owner_info = Some(Box::new(OwnerInfo { steamid: owner }));
    }
}

/// port: Spawnable.Save — the population a live spawnable counts toward.
#[crate::probe::hit]
fn spawnable(world: &World, e: Entity, msg: &mut ProtoEntity) {
    if let Some(s) = world.get::<LiveSpawnable>(e) {
        msg.spawnable = Some(Box::new(Spawnable {
            population: s.population,
        }));
    }
}

/// port: ResourceEntity.Save (forDisk: `health`)
/// port: StagedResourceEntity.Save (health and stage, both forms: the network form keeps them)
#[crate::probe::hit]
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
/// userid.
#[crate::probe::hit]
fn privilege(world: &World, p: &Privilege) -> BuildingPrivilege {
    BuildingPrivilege {
        users: crate::entity::msg_pool::pooled_name_ids(world, p.authorized.iter()),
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
#[crate::probe::hit]
fn magazine(m: &Magazine) -> ProtoMagazine {
    ProtoMagazine {
        capacity: m.capacity,
        contents: if m.ammo_type != 0 { m.contents } else { 0 },
        ammo_type: m.ammo_type,
    }
}

/// port: LootableCorpse.Save (forDisk) — every container as
/// `privateData`, no `storageBox`; `corpse.parentID` only while the parent exists; a loaded
/// corpse's `streamerName` as it loaded (an NPC's is null).
/// port: PlayerCorpse.Save
/// port: BaseCorpse.Save
#[crate::probe::hit]
fn corpse(world: &World, e: Entity, c: &PlayerCorpse, msg: &mut ProtoEntity) {
    msg.storage_box = None;
    if let Some(lc) = msg.lootable_corpse.as_mut() {
        lc.private_data = Some(Box::new(LootableCorpsePrivate {
            container: c.containers.iter().map(save_container).collect(),
        }));
        if let Some(saved) = world.get::<DiskOnly>(e).and_then(|d| d.0.lootable_corpse.as_deref()) {
            lc.streamer_name = saved.streamer_name.clone();
        }
    }
    let alive = world.resource::<NetIndex>().0.contains_key(&NetId(c.parent.0));
    if let Some(k) = msg.corpse.as_mut() {
        k.parent_id = NetworkableId(if alive { c.parent.0 } else { 0 });
    }
}

fn storage_box(world: &World, e: Entity, msg: &mut ProtoEntity) {
    if let Some(LootInventory(c)) = world.get::<LootInventory>(e) {
        msg.storage_box = Some(Box::new(StorageBox { contents: Some(Box::new(save_container(c))) }));
    }
}

/// port: ContainerIOEntity.Save — forDisk `storageBox` from the `LootInventory`.
#[crate::probe::hit]
pub fn container_io_save(world: &World, e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    crate::entity::save_chain::base(world, e, info, msg, "ContainerIOEntity");
    if info.for_disk {
        storage_box(world, e, msg);
    }
}

crate::probe::inventory::submit! { SaveLink { class: "ContainerIOEntity", run: container_io_save } }

/// port: PowergridFuseBox.Save — `storageBox` for the network too: the client shows the fuses in it.
#[crate::probe::hit]
pub fn fuse_box_save(world: &World, e: Entity, msg: &mut ProtoEntity) {
    storage_box(world, e, msg);
}

/// port: ItemBasedFlowRestrictor.Save — forDisk `storageBox` from the `LootInventory`.
#[crate::probe::hit]
fn restrictor_save(world: &World, e: Entity, msg: &mut ProtoEntity) {
    storage_box(world, e, msg);
}
