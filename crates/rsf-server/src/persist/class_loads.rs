//! `Load` overrides of classes whose server state is their record (`Restored`, as `entity::class_saves`): what
//! vanilla's fields hold after the load, so what a later `Save` writes. Run per record as it spawns (`on_spawned`).

use bevy_ecs::prelude::*;
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{Corpse, Entity as ProtoEntity, IOEntity, ProceduralDungeon};

use crate::deep_sea_sync::FoodToll;
use crate::entity::saved::Restored;
use crate::entity::{NetId, NetIds, Networkable, sync_vars};
use crate::guns::magazine::Magazine;
use crate::truth::PrefabInfo;

type Load = fn(&mut World, Entity, &ProtoEntity);

/// No class here derives from another; each calls [`base`] first, as `base.Load`.
const CLASSES: &[(&str, Load)] = &[
    ("BasePortal", portal),
    ("BaseCorpse", corpse),
    ("ProceduralDynamicDungeon", dungeon),
    ("DeepSeaManager", deep_sea),
];

/// Their Loads run later: a gun's once its magazine is made, a rod's only on a disk load.
const LATER: &[&str] = &["BaseProjectile", "BaseFishingRod"];

// Gotcha: `info` comes from the caller: a boot loads before `Prefabs` is a resource
pub fn load(world: &mut World, e: Entity, disk: &ProtoEntity, info: &PrefabInfo) {
    if LATER.iter().any(|c| info.is(c)) {
        return;
    }
    let class = CLASSES.iter().find(|(c, _)| info.is(c)).map_or(base as Load, |(_, f)| *f);
    class(world, e, disk);
}

/// `BaseEntity.Load`'s calls; its state came with the record (`entity::saved::spawn_record`).
fn base(world: &mut World, e: Entity, disk: &ProtoEntity) {
    base_load(world, e, disk);
    if disk.base_entity.is_some() && !sync_vars::auto_saves(disk) {
        sync_vars::auto_load_sync_vars(world, e);
    }
}

/// port: BaseNetworkable.InitLoad — `Net.sv.CreateNetworkable(id)` registers the uid; the entity joins `NetIndex` as
/// its `Networkable` is inserted.
#[crate::probe::hit]
pub fn init_load(world: &mut World, entity_id: NetId) {
    world.resource_mut::<NetIds>().register(entity_id);
}

/// port: BaseNetworkable.Load — only logs a record of another prefab.
#[crate::probe::hit]
fn base_load(world: &World, e: Entity, disk: &ProtoEntity) {
    let ours = world.get::<Networkable>(e).map_or(0, |n| n.prefab_id);
    if let Some(b) = disk.base_networkable.as_deref().filter(|b| b.prefab_id != ours) {
        tracing::error!("Prefab IDs don't match! {ours}/{} -> {e:?}", b.prefab_id);
    }
}

fn record(world: &mut World, e: Entity, f: impl FnOnce(&mut ProtoEntity)) {
    if let Some(mut r) = world.get_mut::<Restored>(e) {
        f(&mut r.0);
    }
}

/// port: BasePortal.Load — `targetID`; `targetPortal` is linked in PostServerLoad.
#[crate::probe::hit]
fn portal(world: &mut World, e: Entity, disk: &ProtoEntity) {
    base(world, e, disk);
    if let Some(target) = disk.io_entity.as_deref().map(|io| io.generic_ent_ref1) {
        record(world, e, |r| r.io_entity.get_or_insert_with(|| Box::new(IOEntity::default())).generic_ent_ref1 = target);
    }
}

/// port: BaseCorpse.Load(LoadInfo)
#[crate::probe::hit]
fn corpse(world: &mut World, e: Entity, disk: &ProtoEntity) {
    base(world, e, disk);
    if let Some(c) = disk.corpse.as_deref() {
        load_corpse(world, e, c);
    }
}

/// port: BaseCorpse.Load(Corpse) — `parentEnt = serverEntities.Find(parentID)`: every record's entity is registered before the
/// first Load. Ours keeps the id and `combat::corpse::save` asks whether it is there, as Save's IsValid does.
#[crate::probe::hit]
fn load_corpse(world: &mut World, e: Entity, corpse: &Corpse) {
    let parent = corpse.parent_id;
    record(world, e, |r| {
        if let Some(c) = r.corpse.as_deref_mut() {
            c.parent_id = parent;
        }
    });
}

/// port: BaseProjectile.Load — `primaryMagazine.Load`, once `rehydrate::held` made the gun's magazine.
#[crate::probe::hit]
pub fn projectile(world: &mut World, e: Entity, disk: &ProtoEntity) {
    base(world, e, disk);
    let Some(saved) = disk.base_projectile.as_deref().and_then(|b| b.primary_magazine.as_deref()) else { return };
    let Some(mut m) = world.get::<Magazine>(e).cloned() else { return };
    crate::guns::projectile_port::magazine_load(world, &mut m, saved);
    if let Some(mut to) = world.get_mut::<Magazine>(e) {
        *to = m;
    }
}

/// port: BaseFishingRod.Load — `currentBobber` only from a network or copied record: a rod loaded from disk has none.
/// Not for a running vanilla's save (`live_save`, a vector's pre): that rod still has its bobber.
#[crate::probe::hit]
pub fn fishing_rod(world: &mut World, e: Entity, disk: &ProtoEntity) {
    base(world, e, disk);
    record(world, e, |r| r.simple_uid = None);
}

/// port: ProceduralDynamicDungeon.Load — `baseseed = seed`, `exitPortal`, `mapOffset`.
#[crate::probe::hit]
fn dungeon(world: &mut World, e: Entity, disk: &ProtoEntity) {
    base(world, e, disk);
    let Some(d) = disk.procedural_dungeon.as_deref() else { return };
    let loaded = ProceduralDungeon { seed: d.seed, exit_portal_id: NetworkableId(d.exit_portal_id.0), map_offset: d.map_offset.clone() };
    record(world, e, |r| r.procedural_dungeon = Some(Box::new(loaded)));
}

/// port: DeepSeaManager.Load — `foodTollPaid` is the record's.
/// TODO(exact): a save made while busy closes the deep sea (`TimeToWipe <= 0`) or closes and reopens it
/// (`TimeToNextOpening <= 0`) here.
#[crate::probe::hit]
fn deep_sea(world: &mut World, e: Entity, disk: &ProtoEntity) {
    base(world, e, disk);
    // Gotcha: a first insert moves the manager to a new archetype, which reorders queries
    if let Some(d) = disk.deep_sea_manager.as_deref().filter(|d| !d.food_paid.is_empty()) {
        world.entity_mut(e).insert(FoodToll(d.food_paid.clone()));
    }
}
