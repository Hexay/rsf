//! World entities restored from a vanilla `.sav` (`+rsf.save`): `SaveRestore.Load` for the types
//! the server can network without simulating them. Each keeps its saved uid and group and sends
//! the network form of its saved state (`network_form`).

use std::collections::{BTreeMap, HashSet};

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::{BaseOven, BaseResource, Entity as ProtoEntity};

use super::groups::Groups;
use super::trees::Billboard;
use super::visibility::LIMBO_GROUP;
use super::{NetId, NetIds, NetIndex, Networkable, Transform};
use crate::math::Vec3;
use crate::truth::{PrefabInfo, Prefabs};
use crate::world::sav::SavFile;

/// The network form of a restored entity's saved state; `save` fills uid, group, pose and time.
#[derive(Component, Debug, Clone)]
#[component(
    on_insert = crate::children::kids::on_insert::<Restored>,
    on_discard = crate::children::kids::on_discard::<Restored>,
    on_despawn = crate::children::links::on_unlink::<Restored>
)]
pub struct Restored(pub ProtoEntity);

/// A storage container's disk record, for its contents (`StorageContainer.Load`, fromDisk).
#[derive(Component, Debug, Clone)]
pub struct Disk(pub Box<ProtoEntity>);

/// `BaseEntity.limitNetworking`: networked only to its parent player (`ShouldNetworkTo`).
#[derive(Component, Debug, Default)]
#[component(on_insert = limited, on_discard = unlimited)]
pub struct LimitNetworking;

fn limited(mut world: bevy_ecs::world::DeferredWorld, ctx: bevy_ecs::lifecycle::HookContext) {
    if let Some(mut index) = world.get_resource_mut::<NetIndex>() {
        index.1.limited.insert(ctx.entity);
    }
}

fn unlimited(mut world: bevy_ecs::world::DeferredWorld, ctx: bevy_ecs::lifecycle::HookContext) {
    if let Some(mut index) = world.get_resource_mut::<NetIndex>() {
        index.1.limited.remove(&ctx.entity);
    }
}

/// What `load` did, by C# type name.
#[derive(Resource, Debug, Default, Clone)]
pub struct LoadReport {
    pub spawned: BTreeMap<String, usize>,
    /// Types not simulated yet, with the reason; their uids stay reserved.
    pub deferred: BTreeMap<String, (usize, &'static str)>,
    /// No such prefab in entities.json (vanilla: `CreateEntity` fails, the record is dropped).
    pub unknown_prefab: usize,
    pub duplicate_uid: usize,
}

impl LoadReport {
    pub fn total_spawned(&self) -> usize {
        self.spawned.values().sum()
    }

    pub fn total_deferred(&self) -> usize {
        self.deferred.values().map(|(n, _)| n).sum()
    }
}

/// Base classes the server cannot run yet: their state goes stale (or wrong) without the sim.
const DEFERRED: &[(&str, &str)] = &[
    ("BasePlayer", "NPC players and bots: no AI (sleepers: persist)"),
    ("BaseNpc", "Gen1 animals: no AI"),
    ("BaseVehicle", "vehicles: no physics"),
];
const PARENT_DEFERRED: &str = "parent deferred";

/// Balloons and horses are restored too: their motion is not simulated but a replay pins it
/// (`vehicle_tracks`), and their decay and save fields are ours (`clocks::horse::Target`).
fn defer_reason(info: &PrefabInfo) -> Option<&'static str> {
    if crate::vehicle::restorable(info) || crate::npc::restorable(info) || info.is("HotAirBalloon") || info.is("RidableHorse") {
        return None;
    }
    DEFERRED
        .iter()
        .find(|(t, _)| info.is(t))
        .map(|&(_, why)| why)
}

/// port: SaveRestore.Load — `Net.sv.Reset`, then per record: duplicate uids skipped, unknown
/// prefabs dropped, the uid registered (`InitLoad` → `RegisterUID`) so later ids follow the
/// highest; spawned in file order into the saved group (`Spawn` → `UpdateNetworkGroup`
/// recomputes the same cell for an entity that has not moved; a child inherits its parent's).
/// Must run before anything else takes a net id. `live_save`: a running server's snapshot
/// (`SpawnPins::live_save`), whose dangling parent refs are live state, not a disk boot's orphans.
#[crate::probe::hit]
pub fn load(world: &mut World, sav: &SavFile, prefabs: &Prefabs, live_save: bool) -> LoadReport {
    let mut report = LoadReport::default();
    let time = world.resource::<crate::sim::SimTime>().seconds();
    let real = crate::sim::real_time(world, time);
    world.insert_resource(crate::persist::clocks::LoadedAt { time, real });
    *world.resource_mut::<NetIds>() = NetIds::default();
    let mut seen = HashSet::new();
    let mut records = Vec::new();
    // vanilla's lastUID here counts entity uids and PreServerLoad takes only: item uids register later
    let mut last = 0;
    let mut chassis = crate::vehicle::modular_load::LoadedChassis::default();
    for e in &sav.entities {
        let Some(bn) = e.base_networkable.as_deref() else {
            continue;
        };
        if !seen.insert(bn.uid.0) {
            report.duplicate_uid += 1;
            continue;
        }
        let Some(info) = prefabs.get(bn.prefab_id) else {
            report.unknown_prefab += 1;
            continue;
        };
        crate::persist::class_loads::init_load(world, NetId(bn.uid.0));
        crate::persist::load::register_uids(&mut world.resource_mut::<NetIds>(), e);
        crate::persist::spawn_takes::note(world, e, info);
        last = last.max(bn.uid.0);
        if info.is("BaseModularVehicle") {
            last += 1;
            chassis.take(bn.uid.0, last);
        }
        records.push((e, info));
    }
    world.insert_resource(chassis);
    let base = if records.is_empty() { 1024 } else { last };
    world.insert_resource(super::map_entities::MapEntityBase(base));
    let orphans = if live_save { Default::default() } else { crate::persist::load::unparented_orphans(records.iter().map(|(e, _)| *e)) };    let records: Vec<_> = records.into_iter().map(|(e, info)| (e.base_networkable.as_deref().and_then(|b| orphans.get(&b.uid.0)).unwrap_or(e), info)).collect();
    let kept = kept_uids(&records);
    let npcs: HashSet<u64> = records.iter().filter(|(_, info)| crate::npc::restorable(info)).map(|(e, _)| e.base_networkable.as_deref().map_or(0, |b| b.uid.0)).collect();
    let mut billboards = 0;
    for &(e, info) in &records {
        let uid = e.base_networkable.as_deref().map_or(0, |b| b.uid.0);
        if kept.contains(&uid) {
            let npc_held = e.parent.as_deref().is_some_and(|p| npcs.contains(&p.uid.0));
            let ent = spawn_record(world, e, info, npc_held);
            if !live_save {
                load_rotation(world, ent);
                if info.is("BaseFishingRod") {
                    crate::persist::class_loads::fishing_rod(world, ent, e);
                }
                if npcs.contains(&uid) {
                    crate::npc::spawn::load_asleep(world, ent);
                    crate::npc::spawn::start_life_story(world, ent);
                }
            }
            if info.is("TreeEntity") || (info.is("BushEntity") && info.global_billboard) {
                world.entity_mut(ent).insert(Billboard(billboards));
                billboards += 1;
            }
            *report.spawned.entry(info.type_name.clone()).or_default() += 1;
        } else {
            crate::persist::save_list::add_dormant(world, e);
            let why = defer_reason(info).unwrap_or(PARENT_DEFERRED);
            report.deferred.entry(info.type_name.clone()).or_insert((0, why)).0 += 1;
        }
    }
    crate::parent::disk::load_all(world, records.iter().map(|r| r.0), live_save);
    report
}

/// Records whose type is simulated and whose parent chain is kept too; a player whose parent has no record is.
fn kept_uids(records: &[(&ProtoEntity, &PrefabInfo)]) -> HashSet<u64> {
    let uid = |e: &ProtoEntity| e.base_networkable.as_deref().map_or(0, |b| b.uid.0);
    let all: HashSet<u64> = records.iter().map(|(e, _)| uid(e)).collect();
    let mut kept: HashSet<u64> = records
        .iter()
        .filter(|(e, info)| {
            defer_reason(info).is_none() || crate::persist::sleeper::is_sleeper_record(e, info)
        })
        .map(|(e, _)| uid(e))
        .collect();
    loop {
        let orphans: Vec<u64> = records
            .iter()
            .filter(|(e, _)| kept.contains(&uid(e)))
            .filter(|(e, _)| {
                e.parent
                    .as_deref()
                    .is_some_and(|p| p.uid.0 != 0 && !kept.contains(&p.uid.0) && (all.contains(&p.uid.0) || !crate::parent::disk::is_player(e)))
            })
            .map(|(e, _)| uid(e))
            .collect();
        if orphans.is_empty() {
            return kept;
        }
        for o in orphans {
            kept.remove(&o);
        }
    }
}

/// One kept record as `SaveRestore.Load` creates it (its uid already registered); `ServerInit`
/// comes later (`lifecycle::init_restored`, or `persist::load::spawn_records`). `npc_held`: its
/// parent is a restored NPC.
pub fn spawn_record(world: &mut World, e: &ProtoEntity, info: &PrefabInfo, npc_held: bool) -> Entity {
    let e = &*crate::persist::load::base_entity_load(e);
    let ent = if crate::persist::sleeper::is_sleeper_record(e, info) {
        crate::persist::sleeper::spawn(world, e)
    } else {
        spawn(world, e, info, npc_held)
    };
    crate::persist::load::on_spawned(world, ent, e, info);
    if crate::npc::restorable(info) {
        crate::npc::spawn::restored(world, ent);
    }
    ent
}

/// port: BaseEntity.Load — `transform.localRotation = Quaternion.Euler(rot)`: the Transform keeps
/// it store-normalised, so its angles (Save's `localEulerAngles`) are that round trip. Disk loads
/// only: a running vanilla's save (`live_save`, a vector's pre) carries its live angles already.
#[crate::probe::hit]
pub fn load_rotation(world: &mut World, e: Entity) {
    let Some(raw) = world.get::<Transform>(e).map(|t| t.rotation) else { return };
    let rotation = loaded_euler(raw);
    if let Some(mut t) = world.get_mut::<Transform>(e) {
        t.rotation = rotation;
    }
    if let Some(mut r) = world.get_mut::<super::bounds::RestoredEuler>(e).filter(|r| r.euler == raw) {
        r.euler = rotation;
    }
}

/// The angles a record's `rot` saves as after a disk load ([`load_rotation`]).
pub fn loaded_euler(raw: Vec3) -> Vec3 {
    use crate::math::unity;
    let a = unity::euler_angles(unity::transform::store(unity::euler(rsf_physics::v3(raw.x, raw.y, raw.z))));
    Vec3::new(a.x, a.y, a.z)
}

fn spawn(world: &mut World, disk: &ProtoEntity, info: &PrefabInfo, npc_held: bool) -> Entity {
    let bn = disk
        .base_networkable
        .as_deref()
        .cloned()
        .unwrap_or_default();
    let id = NetId(bn.uid.0);
    let (position, rotation) = disk
        .base_entity
        .as_deref()
        .map_or((Vec3::ZERO, Vec3::ZERO), |b| {
            (Vec3::from_proto(&b.pos), Vec3::from_proto(&b.rot))
        });
    let net = Networkable {
        id,
        prefab_id: bn.prefab_id,
        group: Some(bn.group),
        creation_frame: 0,
    };
    let decor = crate::populate::has_decor_scale(info).then(|| super::bounds::EntityScale(super::bounds::prefab_scale(world, bn.prefab_id)));
    let mut ent = world.spawn((
        net,
        Transform { position, rotation },
        Restored(network_form(disk, info)),
    ));
    // Gotcha: in at spawn so apply_restored_scale's overwrite moves no archetype (a move reorders tables: sends)
    if let Some(s) = decor {
        ent.insert(s);
    }
    // Only `limitNetworking` puts an entity in Limbo (BaseEntity.UpdateNetworkGroup); a held
    // entity outside a player inventory is one (ItemModEntity.OnParentChanged). An NPC's held item
    // saved in a cell is held (`SetHeld(true)`): vanilla sends it with its NPC (frames-siege-r2).
    if bn.group == LIMBO_GROUP || (info.is("HeldEntity") && !npc_held) {
        ent.insert(LimitNetworking);
    }
    // Gotcha: the load runs before `Prefabs` is a resource, so `insert_prefab_global_broadcast`'s hook misses here.
    if super::regroup::prefab_global_broadcast(info) {
        ent.insert(super::groups::GlobalBroadcast);
    }
    if super::collider_bodies::root_rigidbody(info) {
        ent.insert(super::colliders::RootBody { compound: super::colliders::root_body(info) });
    }
    if info.is("StorageContainer") || info.fields.base.container_io.is_some() || info.is("MiningQuarry") {
        ent.insert(Disk(Box::new(disk.clone())));
    }
    if let Some(s) = disk.spawnable.as_deref().filter(|s| s.population != 0) {
        ent.insert(super::spawn::Spawnable {
            population: s.population,
            prefab: bn.prefab_id,
            position,
        });
    }
    let e = ent.id();
    world.resource_mut::<NetIndex>().0.insert(id, e);
    // TODO(exact): a live window save's group member order is vanilla's pre-window join/swap-remove history, not in the .sav; save order is a guess
    world.resource_mut::<Groups>().join(bn.group, id);
    // A child's transform is parent-local; vehicle modules get theirs once linked (child_colliders).
    if disk.parent.as_deref().is_none_or(|p| p.uid.0 == 0) {
        world.entity_mut(e).insert(super::bounds::RestoredEuler { raw: rotation, euler: rotation });
        super::colliders::add_colliders(world, e);
    }
    e
}

/// port: BaseEntity.Save — the `!forDisk` branches applied to a loaded entity's disk save:
/// `spawnable` and `ownerInfo` are disk-only (no owner info is networked to non-owners), as are
/// `resource` (ResourceEntity.Save), `decayEntity` timers (DecayEntity.Save), `storageBox`
/// (StorageContainer.Save), `lootContainer` (LootContainer.Save), `hackableLockedCrate`
/// (HackableLockedCrate.Save), `miningQuarry` (MiningQuarry.Save) and a horse's containers
/// (RidableHorse.SaveContainer). A staged resource (ores)
/// networks `{health, stage}` and restarts at full health, stage 0 (StagedResourceEntity.Load,
/// fromDisk). `electricGenerator`/`puzzleReset` (ElectricGenerator.Save) and
/// `vendingDynamicPricing` (NPCVendingMachine.Save) are disk-only, as are `clanManager` (ClanManager.Save)
/// and `powergridManager` (PowergridManager.Save);
/// `baseOven.cookSpeed` is network-only (BaseOven.Save). Checked per uid against vanilla:
/// tests/vanilla_world.rs.
#[crate::probe::hit]
pub fn network_form(disk: &ProtoEntity, info: &PrefabInfo) -> ProtoEntity {
    let mut e = disk.clone();
    if crate::npc::restorable(info) {
        crate::npc::spawn::network_player(&mut e);
    }
    e.spawnable = None;
    e.owner_info = None;
    e.storage_box = None;
    e.loot_container = None;
    e.base_vehicle = None;
    if let Some(m) = e.modular_car.as_mut() {
        let mut lock = rsf_vehicle::modular::CodeLock::default();
        rsf_vehicle::modular::code_lock_load(&mut lock, m.lock_code.as_deref(), &m.whitelist_users);
        let s = rsf_vehicle::car_save::code_lock_save(m.has_lock, &lock, false);
        (m.has_lock, m.lock_code, m.whitelist_users) = (s.has_lock, s.lock_code, s.whitelist_users);
    }
    e.hackable_locked_crate = None;
    e.mining_quarry = None;
    e.clan_manager = None;
    e.powergrid_manager = None;
    if let Some(h) = e.horse.as_mut() {
        (h.equipment_container, h.storage_container) = (None, None);
    }
    if info.is("NPCVendingMachine") {
        e.vending_dynamic_pricing = None;
    }
    if info.is("ElectricGenerator") {
        e.electric_generator = None;
        e.puzzle_reset = None;
    }
    if info.is("BaseOven") {
        e.base_oven = Some(Box::new(BaseOven {
            cook_speed: info.smelt_speed.unwrap_or_default(),
            ..Default::default()
        }));
    }
    e.resource = info.is("StagedResourceEntity").then(|| {
        Box::new(BaseResource {
            health: info.start_health.unwrap_or_default(),
            stage: 0,
        })
    });
    if let Some(d) = e.decay_entity.as_mut() {
        d.decay_timer = 0.0;
        d.upkeep_timer = 0.0;
    }
    e
}
