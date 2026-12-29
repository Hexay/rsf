//! `BaseEntity.Load(fromDisk)` for the state the server simulates beyond a restored entity's
//! network form: the loaded record rides along (`SavedRecord`) until `post_load`, so each type's
//! `ServerInit` (and `rehydrate`, which runs first) can read it; item and container uids are
//! registered as `Item.Load` / `ItemContainer.Load` do.

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::{
    Entity as ProtoEntity, Item as ProtoItem, ItemContainer as ProtoContainer,
};

use super::disk::DiskOnly;
use crate::building::{Block, Placed};
use crate::combat::hurt::{Combat, set_health};
use crate::entity::{NetId, NetIds, Networkable};
use crate::gather::resource::Resource;
use crate::privilege::{DecayState, Privilege};
use crate::truth::Prefabs;

/// The record an entity was loaded from, while the save loads (`LoadInfo.msg`).
#[derive(Component, Debug, Clone)]
pub struct SavedRecord(pub Box<ProtoEntity>);

/// The records whose saved parent is missing from the save, by uid, unparented: BaseEntity.Load's
/// `SetParent(null)` leaves them roots, and Save writes no parent once `GetParentEntity` is null.
/// A player keeps its dangling one: `parent::disk::load_all`.
pub fn unparented_orphans<'a>(records: impl Iterator<Item = &'a ProtoEntity> + Clone) -> std::collections::HashMap<u64, ProtoEntity> {
    let uid = |e: &ProtoEntity| e.base_networkable.as_deref().map_or(0, |b| b.uid.0);
    let saved: std::collections::HashSet<u64> = records.clone().map(uid).collect();
    let orphan = |e: &&ProtoEntity| !crate::parent::disk::is_player(e) && e.parent.as_deref().is_some_and(|p| p.uid.0 != 0 && !saved.contains(&p.uid.0));
    records
        .filter(orphan)
        .map(|e| {
            let mut e = e.clone();
            e.parent = None;
            (uid(&e), e)
        })
        .collect()
}

/// Every entity `entity::saved` creates from a record: its disk-only fields and the record.
pub fn on_spawned(world: &mut World, e: Entity, disk: &ProtoEntity, info: &crate::truth::PrefabInfo) {
    world
        .entity_mut(e)
        .insert((DiskOnly::of(disk), SavedRecord(Box::new(disk.clone()))));
    super::class_loads::load(world, e, disk, info);
    crate::livestock::load(world, e, disk);
    crate::io::disk_fields::load(world, e, disk);
    if info.is("OrientableLight") {
        crate::deployable::electric::orientable_aim::load(world, e, disk);
    }
    if info.is("SearchLight") {
        crate::deployable::electric::search_light_aim::load(world, e, disk);
    }
    if disk.rc_entity.is_some() {
        crate::entity::msg_pool::note_loaded_rc(world);
    }
    if disk.vending_machine.is_some() {
        crate::entity::msg_pool::note_loaded_vending(world);
    }
    crate::entity::msg_pool::note_loaded_locks(world, disk);
}

/// port: BaseEntity.Load(LoadInfo) — fromDisk on the server: `Transferring` cleared, a NaN/∞
/// position zeroed (in the record, as vanilla edits `info.msg`). The rest rides in the restored
/// record (`entity::saved`: flags, skin, slots, parent, owner, sync vars) and each type's own Load.
#[crate::probe::hit]
pub fn base_entity_load(disk: &ProtoEntity) -> std::borrow::Cow<'_, ProtoEntity> {
    let Some(b) = disk.base_entity.as_deref() else { return std::borrow::Cow::Borrowed(disk) };
    let bad_pos = !(b.pos.x.is_finite() && b.pos.y.is_finite() && b.pos.z.is_finite());
    if !bad_pos && b.flags & crate::base::flags::TRANSFERRING == 0 {
        return std::borrow::Cow::Borrowed(disk);
    }
    let mut e = disk.clone();
    if let Some(b) = e.base_entity.as_deref_mut() {
        b.flags &= !crate::base::flags::TRANSFERRING;
        if bad_pos {
            tracing::warn!("load: {:?} has broken position {:?}", e.base_networkable.as_deref().map(|n| n.uid.0), b.pos);
            b.pos = Default::default();
        }
    }
    std::borrow::Cow::Owned(e)
}

/// The item containers a record carries (storage, a player's inventory, a corpse's).
pub fn containers(e: &ProtoEntity) -> Vec<&ProtoContainer> {
    let mut out: Vec<&ProtoContainer> = Vec::new();
    if let Some(c) = e.storage_box.as_ref().and_then(|b| b.contents.as_deref()) {
        out.push(c);
    }
    if let Some(inv) = e.base_player.as_ref().and_then(|p| p.inventory.as_deref()) {
        out.extend(
            [&inv.inv_main, &inv.inv_belt, &inv.inv_wear]
                .into_iter()
                .filter_map(|c| c.as_deref()),
        );
    }
    if let Some(p) = e.lootable_corpse.as_ref().and_then(|c| c.private_data.as_deref()) {
        out.extend(p.container.iter());
    }
    out
}

fn register_item(ids: &mut NetIds, i: &ProtoItem) {
    ids.register(NetId(i.uid.0));
    if let Some(c) = i.contents.as_deref() {
        register_container(ids, c);
    }
}

fn register_container(ids: &mut NetIds, c: &ProtoContainer) {
    ids.register(NetId(c.uid.0));
    for i in &c.contents {
        register_item(ids, i);
    }
}

/// port: Item.Load — `Net.sv.RegisterUID` of every item and container in
/// the record, so new uids follow them too.
/// port: ItemContainer.Load
#[crate::probe::hit]
pub fn register_uids(ids: &mut NetIds, e: &ProtoEntity) {
    for c in containers(e) {
        register_container(ids, c);
    }
    if let Some(i) = e.world_item.as_ref().and_then(|w| w.item.as_deref()) {
        register_item(ids, i);
    }
    let crafted = e
        .base_player
        .as_ref()
        .and_then(|p| p.item_crafter.as_deref());
    for t in crafted.into_iter().flat_map(|c| &c.queue) {
        for i in &t.taken_items {
            register_item(ids, i);
        }
    }
}

/// `SaveRestore.Load`'s per-record half for records loaded into a running world (the vector
/// harness's pre nodes, in order): uids registered, spawned, `ServerInit` under `isLoadingSave`,
/// `PostServerLoad`, then children linked and the unsaved ones spawned. Records whose prefab is unknown or whose uid is taken are errors.
/// `before_init` runs once all are spawned, before any `ServerInit`.
pub fn spawn_records(world: &mut World, records: &[ProtoEntity], before_init: &mut dyn FnMut(&mut World)) -> Result<Vec<Entity>, String> {
    let mut out = Vec::with_capacity(records.len());
    for rec in records {
        let bn = rec.base_networkable.as_deref().ok_or("record without baseNetworkable")?;
        let info = world.resource::<Prefabs>().get(bn.prefab_id).cloned().ok_or_else(|| format!("unknown prefab {}", bn.prefab_id))?;
        if world.resource::<crate::entity::NetIndex>().0.contains_key(&NetId(bn.uid.0)) {
            return Err(format!("uid {} already taken", bn.uid.0));
        }
        super::class_loads::init_load(world, NetId(bn.uid.0));
        register_uids(&mut world.resource_mut::<NetIds>(), rec);
        let parent = rec.parent.as_deref().and_then(|p| world.resource::<crate::entity::NetIndex>().0.get(&NetId(p.uid.0)).copied());
        let npc_held = parent.is_some_and(|p| crate::npc::is(world, p));
        out.push(crate::entity::saved::spawn_record(world, rec, &info, npc_held));
    }
    let live = world.get_resource::<crate::gather::pins::SpawnPins>().is_some_and(|p| p.live_save);
    crate::parent::disk::load_all(world, records.iter(), live);
    before_init(world);
    let loading = world.contains_resource::<crate::stability::LoadingSave>();
    world.insert_resource(crate::stability::LoadingSave);
    for &e in &out {
        crate::lifecycle::server_init(world, e);
        crate::entity::components_port::broadcast_on_parent_spawning(world, e);
    }
    post_load(world);
    if !loading {
        world.remove_resource::<crate::stability::LoadingSave>();
    }
    // Sim::new's boot steps after `init_restored` that the records need (children linked and spawned)
    crate::children::link_restored(world);
    crate::entity::child_colliders::add_restored(world);
    crate::children::restored::spawn_for_records(world, &out);
    if !loading {
        // Bootstrap's post-load passes over these records (lifecycle::init_restored runs them for a boot)
        crate::stability::init_restored(world, Some(&out));
        crate::building::skin::init_restored_conditionals(world, Some(&out));
        crate::parent::boat_triggers::restore(world);
    }
    Ok(out)
}

/// First in `lifecycle::server_init` while a save loads: the simulated state from the record.
pub fn load_record(world: &mut World, e: Entity) {
    let Some(rec) = world.get::<SavedRecord>(e).map(|r| r.0.clone()) else {
        return;
    };
    if world.get::<crate::entity::player::Player>(e).is_some() {
        return super::sleeper::load(world, e, &rec);
    }
    super::rehydrate::construction(world, e, &rec);
    super::rehydrate::held(world, e, &rec);
    if crate::deployable::ctx::is(world, e, "BaseProjectile") {
        super::class_loads::projectile(world, e, &rec);
    }
    super::rehydrate::world_item(world, e, &rec);
    super::rehydrate::corpse(world, e, &rec);
    crate::combat::drop_container::load(world, e, &rec);
    if let Some(rm) = rec.relationship_manager.as_deref() {
        let id = rec.base_networkable.as_ref().map_or(0, |n| n.uid.0);
        crate::notify::contacts::load(world, id, rm);
        crate::teams::load(world, rm);
    }
}

fn is_staged(world: &World, e: Entity) -> bool {
    world
        .get::<Networkable>(e)
        .and_then(|n| world.resource::<Prefabs>().get(n.prefab_id))
        .is_some_and(|p| p.is("StagedResourceEntity"))
}

/// port: BaseNetworkable.PostServerLoad (+ the Load parts that land on `ServerInit`'s state): decay
/// clocks (DecayEntity.Load), a cupboard's recent group members (BuildingPrivlidge.Load), a
/// resource's saved health (ResourceEntity.Load; a staged one restarts full), health clamped to
/// the grade's max (BaseCombatEntity.PostServerLoad), a siege gun's first turn
/// (`vehicle::ballista::post_load`), a boat's invalid check (`vehicle::boat_load`). Then the
/// records go.
#[crate::probe::hit]
pub fn post_load(world: &mut World) {
    let mut es: Vec<(u64, Entity)> = world
        .query_filtered::<(Entity, &Networkable), With<SavedRecord>>()
        .iter(world)
        .map(|(e, n)| (n.id.0, e))
        .collect();
    es.sort_unstable();
    let mut sleepers = Vec::new();
    let live = world.get_resource::<crate::gather::pins::SpawnPins>().is_some_and(|p| p.live_save);
    for &(_, e) in &es {
        let Some(rec) = world.entity_mut(e).take::<SavedRecord>() else {
            continue;
        };
        let rec = rec.0;
        if world.get::<crate::entity::player::Player>(e).is_some() {
            sleepers.push(e);
        }
        if let (Some(d), Some(mut s)) = (rec.decay_entity.as_deref(), world.get_mut::<DecayState>(e)) {
            s.decay_timer = d.decay_timer;
            s.upkeep_timer = d.upkeep_timer;
        }
        let recent = rec
            .building_privilege
            .as_deref()
            .map(|b| b.recent_group_members.clone())
            .unwrap_or_default();
        if !recent.is_empty() && world.get::<Privilege>(e).is_some() {
            if let Some(mut p) = world.get_mut::<Privilege>(e) {
                p.recent = recent.iter().map(|m| (m.userid, m.last_counted_time)).collect();
            }
            crate::privilege::cupboard::recalculate_group_upkeep(world, e);
        }
        let saved = rec.resource.as_deref().map(|r| r.health);
        if let (Some(h), false) = (saved, is_staged(world, e))
            && let Some(mut r) = world.get_mut::<Resource>(e)
        {
            r.health = h;
        }
        if world.get::<Block>(e).is_some() || world.get::<Placed>(e).is_some() {
            // MaxHealth: `maxHealthOverride` first; 0 = one the dump lacks (vehicle modules): no clamp.
            let over = rec.base_combat.as_deref().map_or(0.0, |c| c.max_health_override);
            let max = if over > 0.0 { over } else { crate::combat::health_port::max_health(world, e) };
            let saved = rec.base_combat.as_deref().map(|c| c.health).filter(|_| max > 0.0);
            if let (Some(h), Some(_)) = (saved, world.get::<Combat>(e)) {
                set_health(world, e, if h.is_nan() || h > max { max } else { h });
            }
        }
        if let Some(m) = rec.base_player.as_deref().map(|b| b.mounted.0) {
            crate::vehicle::mount::restore_rider(world, e, m);
        }
        crate::guns::mods_changed::post_load(world, e, live);
        crate::vehicle::ballista::post_load(world, e);
        crate::vehicle::boat_load::post_load(world, e);
        crate::vehicle::base_vehicle::owner::post_load(world, e);
        crate::io::disk_fields::post_server_load(world, e);
        crate::deployable::sam::heal::post_server_load(world, e);
        crate::spawn_group::dungeon_fresh::portal_post_server_load(world, e);
        // a running vanilla's save (a replay's window) was never loaded there
        if !live {
            crate::events::heli::wreck::load(world, e, &rec);
            crate::base::code_lock::post_server_load(world, e);
            crate::deployable::farm::bench::post_server_load(world, e);
            crate::deployable::display::stash::post_server_load(world, e);
            crate::deployable::display::confetti::post_server_load(world, e);
            crate::vehicle::modular_car::lock::post_server_load(world, e);
            crate::deployable::sail::load(world, e);
            crate::deployable::anchor::load(world, e);
            crate::deployable::boat_station_wheel::post_server_load(world, e);
            crate::deployable::steering_wheel::post_server_load(world, e);
            crate::vehicle::player_boat::set_spawn_time(world, e);
        }
    }
    // after every `Load`: an anchor's lowers it
    for (_, e) in es {
        crate::vehicle::player_boat_anchored::post_server_load(world, e);
    }
    super::sleeper::post_load(world, &sleepers);
}
