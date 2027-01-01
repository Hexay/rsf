//! The recording's NPCs (rsf.pins `npcs`) placed at startup with vanilla's uids, each as its first
//! snapshot showed it — `NPCPlayer.ServerInit`'s loadout (`EquipLoadout` rolls with
//! `UnityEngine.Random`) and held entities included — before anything else takes a net id.

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::{BasePlayer, Entity as ProtoEntity};

use super::{Npc, decode};
use crate::children::SpawnedBy;
use crate::combat::hurt::Combat;
use crate::entity::player::flags;
use crate::entity::saved::Restored;
use crate::entity::visibility::LIMBO_GROUP;
use crate::entity::{NetId, NetIds, NetIndex, Networkable};
use crate::gather::pins::SpawnPins;
use crate::npc::pins::NpcPin;

/// Startup, after the pinned world reserved its uids: every pinned NPC, then its children; of one vanilla spawned in
/// the window only the ids (`animal::puppet::late`).
pub fn init(world: &mut World) {
    let Some(pins) = world.get_resource::<SpawnPins>().map(|p| p.npcs.clone()) else {
        return;
    };
    let uid_base = world.get_resource::<SpawnPins>().and_then(|p| p.uid_base);
    let last = world.resource::<NetIds>().last();
    let (later, now): (Vec<_>, Vec<_>) = pins.iter().cloned().partition(|p| p.at.is_some());
    let placed = place(world, &now).len();
    let held = ids_of(&later);
    let mut ids = world.resource_mut::<NetIds>();
    held.into_iter().for_each(|i| ids.reserve(i));
    // An NPC first seen late in the window carries uids vanilla gave out after its start.
    if uid_base.is_some() {
        ids.rewind(last);
    }
    if !pins.is_empty() {
        let unseen: Vec<u64> = pins.iter().filter(|p| p.start.is_none()).map(|p| p.uid).collect();
        crate::entity::bot_ids::reserve_loaded(world, &unseen);
        tracing::info!("pins: {placed}/{} npcs and their children placed, {} spawn later", pins.len(), later.len());
    }
}

/// The net ids `pins` hold: theirs, their items', their belts' held entities'.
pub fn ids_of(pins: &[NpcPin]) -> Vec<NetId> {
    let mut ids = NetIds::default();
    for p in pins {
        ids.reserve(NetId(p.uid));
        let Some(msg) = decode(&p.snapshot) else { continue };
        crate::persist::load::register_uids(&mut ids, &msg);
        belt_held(&msg).into_iter().for_each(|(held, ..)| ids.reserve(NetId(held)));
    }
    ids.registered().map(NetId).collect()
}

/// `pins`, parents first, as their first snapshots; what a client has yet to see enter (`NpcPin::at`) in no group's view.
pub fn place(world: &mut World, pins: &[NpcPin]) -> Vec<Entity> {
    let mut placed = Vec::new();
    let mut belts = Vec::new();
    for p in pins {
        let Some(mut msg) = decode(&p.snapshot) else {
            tracing::warn!("pins: npc {} snapshot undecodable", p.uid);
            continue;
        };
        if p.parent == 0 {
            belts.push((p.uid, belt_held(&msg)));
        }
        if world.resource::<NetIndex>().0.contains_key(&NetId(p.uid)) {
            tracing::warn!("pins: npc uid {} is taken; not placed", p.uid);
            continue;
        }
        let parent = (p.parent != 0).then(|| world.resource::<NetIndex>().0.get(&NetId(p.parent)).copied());
        if parent == Some(None) {
            continue;
        }
        if let Some(n) = msg.base_networkable.as_deref_mut().filter(|_| p.at.is_some()) {
            n.group = LIMBO_GROUP;
        }
        placed.push(spawn(world, p.uid, p.prefab, msg, parent.flatten()));
    }
    for (npc, belt) in belts {
        idle_held(world, npc, &belt);
    }
    placed
}

/// (held uid, item uid, itemid) of each belt item with a held entity, from an NPC's snapshot.
fn belt_held(msg: &ProtoEntity) -> Vec<(u64, u64, i32)> {
    let belt = msg.base_player.as_deref().and_then(|b| b.inventory.as_deref()).and_then(|i| i.inv_belt.as_deref());
    belt.into_iter().flat_map(|c| &c.contents).filter(|i| i.held_entity.0 != 0).map(|i| (i.held_entity.0, i.uid.0, i.itemid)).collect()
}

/// The belt's held entities vanilla never networked (limited while not held: a scientist's
/// syringe) still count in the NPC's group (`networkables.Count`, the subscription budget):
/// `ItemModEntity.OnItemCreated` + `ParentToPlayer` under their saved uids.
fn idle_held(world: &mut World, npc: u64, belt: &[(u64, u64, i32)]) {
    let Some(&e) = world.resource::<NetIndex>().0.get(&NetId(npc)) else { return };
    for &(held, item, itemid) in belt {
        if world.resource::<NetIndex>().0.contains_key(&NetId(held)) {
            continue;
        }
        let Some(prefab) = world.resource::<crate::truth::ItemDefinitions>().get(itemid).and_then(|d| d.held_entity) else { continue };
        world.resource_mut::<NetIds>().register(NetId(held));
        crate::entity::held::spawn_as(world, prefab, item, NetId(held));
        if let Some(&h) = world.resource::<NetIndex>().0.get(&NetId(held)) {
            world.entity_mut(h).insert((crate::persist::held_saving::SaveForbidden, SpawnedBy(e)));
            crate::persist::save_list::disable_saving(world, h);
        }
        crate::entity::held::set_owner_player(world, NetId(held), e);
    }
}

/// A saved NPC (shopkeepers, mission providers) restored by `entity::saved`: its saved health, and
/// a root one's capsule as [`spawned`]'s (the load's `add_colliders` ran before the [`Npc`] mark).
pub fn restored(world: &mut World, e: Entity) {
    let (health, dead) = world
        .get::<Restored>(e)
        .and_then(|r| r.0.base_combat.as_deref())
        .map_or((0.0, false), |c| (c.health, c.state != 0));
    world.entity_mut(e).insert((Npc::default(), Combat { health, dead, last_notify_frame: 0 }));
    let root = world.get::<Restored>(e).is_some_and(|r| r.0.parent.as_deref().is_none_or(|p| p.uid.0 == 0));
    if root && world.get::<crate::entity::colliders::EntityColliders>(e).is_none() {
        crate::entity::colliders::rebuild_colliders(world, e);
    }
    let timers = world
        .get::<crate::persist::disk::DiskOnly>(e)
        .and_then(|d| d.0.base_player.as_deref())
        .map(|bp| crate::persist::player_disk::LoadedTimers::of(world, bp));
    if let Some(t) = timers {
        world.entity_mut(e).insert(t);
    }
    // TODO the capsule: `entity::saved::spawn` adds colliders before the `Npc` mark, so a restored
    // NPC has none (vanilla's ServerInit enables it).
}

/// port: BasePlayer.LifeStoryStart, from BasePlayer.Load (fromDisk) for a living player loaded
/// without `currentLife`: born now (Epoch), this save's wipe id; the NPC's disk record carries it.
/// From `entity::saved::load` for a disk boot's records only (not `live_save`: a window's save is a
/// running vanilla's, never loaded fromDisk; vectors don't reach that load).
#[crate::probe::hit]
pub fn start_life_story(world: &mut World, e: Entity) {
    if world.get::<Combat>(e).is_none_or(|c| c.dead) {
        return;
    }
    let born = crate::persist::epoch_at(world, crate::determinism::start::load_time(world));
    let wipe_id = world.get_resource::<crate::persist::Persist>().and_then(|p| p.extra.wipe_id.clone());
    let Some(mut d) = world.get_mut::<crate::persist::disk::DiskOnly>(e) else { return };
    if let Some(bp) = d.0.base_player.as_mut().filter(|bp| bp.current_life.is_none()) {
        bp.current_life = Some(Box::new(rsf_proto::generated::protobuf::PlayerLifeStory { time_born: born, wipe_id, ..Default::default() }));
    }
}

/// BasePlayer.Load's `StartSleeping()` and `Connected` off, for a disk boot's NPC (as [`start_life_story`]); its
/// OfflineMetabolism row is `determinism::start_list`'s.
/// TODO(exact): StartSleeping's ScheduledDeath (a safe zone's) isn't queued: a keeper's 3 s wake cancels it.
pub fn load_asleep(world: &mut World, e: Entity) {
    if let Some(f) = crate::entity::player_flags::get(world, e) {
        crate::entity::player_flags::put(world, e, f & !flags::CONNECTED | flags::SLEEPING);
        crate::entity::server_fall::set_server_fall(world, e, true);
    }
}

/// port: BasePlayer.StartHealth — `Random.Range(50, 60)`; HumanNPC, ScarecrowNPC and BasePet
/// override it with the prefab's `startHealth`.
#[crate::probe::hit]
fn start_health(world: &mut World, e: Entity) -> f32 {
    let prefab = world.get::<Networkable>(e).map_or(0, |n| n.prefab_id);
    let Some(p) = world.resource::<crate::truth::Prefabs>().get(prefab) else { return 0.0 };
    if p.is("BasePlayer") && !["HumanNPC", "ScarecrowNPC", "BasePet"].iter().any(|t| p.is(t)) {
        return crate::rand::range(world, "BasePlayer.StartHealth", 50.0, 60.0);
    }
    p.start_health.unwrap_or_default()
}

/// BaseCombatEntity.ServerInit's `InitializeHealth(StartHealth())` for a restored player record:
/// the [`start_health`] draw only (SaveRestore.Load spawns before `Load` restores the health).
pub fn restored_start_health(world: &mut World, e: Entity) {
    if world.get::<Restored>(e).is_some() {
        start_health(world, e);
    }
}

/// port: BasePlayer.ServerInit's `EnablePlayerCollider` for a freshly spawned NPC (spawn groups,
/// scenarios): marked an [`Npc`] so `colliders::add_colliders` gives the capsule (the prefab bakes
/// none), at the prefab's `startHealth` (`combat::hurt::server_init` skips players); never on
/// disk (HumanNPC/ScarecrowNPC unsaved).
#[crate::probe::hit]
pub fn spawned(world: &mut World, e: Entity) {
    if world.get::<Combat>(e).is_none() {
        let health = start_health(world, e);
        world.entity_mut(e).insert(Combat { health, dead: false, last_notify_frame: 0 });
        crate::combat::hurt::set_health(world, e, health);
    }
    world.entity_mut(e).insert(Npc::default());
    if !crate::plugins::player_hooks::player_collider_enable(world, e) && world.get::<crate::entity::colliders::EntityColliders>(e).is_none() {
        crate::entity::colliders::add_colliders(world, e);
    }
}

/// port: BasePlayer.Save for a viewer that is not its owner, from its disk record: name, userid,
/// belt and wear (no main), model state, no skin overrides; `mortarCooldown` is stamped per send
/// (`npc::save`). Metabolism, life stories, modifiers and the crafter are owner or disk only.
#[crate::probe::hit]
pub fn network_player(e: &mut ProtoEntity) {
    let Some(disk) = e.base_player.take() else { return };
    let inventory = disk.inventory.map(|mut i| {
        i.inv_main = None;
        i
    });
    e.base_player = Some(Box::new(BasePlayer {
        name: disk.name,
        userid: disk.userid,
        inventory,
        model_state: disk.model_state,
        player_flags: disk.player_flags,
        held_entity: disk.held_entity,
        skin_col: -1.0,
        skin_tex: -1.0,
        skin_mesh: -1.0,
        respawn_id: Some(String::new()),
        ..Default::default()
    }));
}

/// One NPC (`parent` None) or child: networked as `msg`, in its group (a child in its NPC's).
pub fn spawn(world: &mut World, uid: u64, prefab: u32, msg: ProtoEntity, parent: Option<Entity>) -> Entity {
    let health = msg.base_combat.as_deref().map(|c| (c.health, c.state != 0));
    // Item.SetParent into an NPC's inventory forbids its held entities' saving (NPCs never save).
    let forbidden = parent.is_some_and(|p| !crate::persist::held_saving::saves(world, p));
    let e = crate::entity::snapshot_spawn::spawn(world, uid, prefab, msg, parent, forbidden);
    let mut ent = world.entity_mut(e);
    if forbidden {
        ent.insert(crate::persist::held_saving::SaveForbidden);
    }
    match parent {
        Some(p) => {
            ent.insert(SpawnedBy(p));
        }
        None => {
            let (health, dead) = health.unwrap_or((0.0, false));
            ent.insert((Npc::default(), Combat { health, dead, last_notify_frame: 0 }));
        }
    }
    if parent.is_none() {
        crate::entity::colliders::add_colliders(world, e);
    }
    e
}
