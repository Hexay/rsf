//! A model of vanilla's own second save: what `Load(fromDisk)` and Save make of a vanilla save, from vanilla's code, the save and
//! the prefabs' truth alone. It calls none of the load or save it checks, only `math::unity` and the
//! visibility grid's cells, and takes nothing from ours' save.
//! Used by `replay statediff --roundtrip` and `tests::persist_vanilla`; docs/server/PERSISTENCE.md § Verification.

mod camper;

use std::collections::{HashMap, HashSet};

use bevy_ecs::prelude::World;
use rsf_physics::{Quat, Vec3 as PVec3, v3};
use rsf_proto::Message;
use rsf_proto::generated::protobuf::{Entity, PlayerLifeStory};

use crate::base::flags::{BUSY, ON};
use crate::building::BuildingDefs;
use crate::deployable::display::vending_defs::VendingDefs;
use crate::entity::player::{flags, model_flags};
use crate::entity::regroup::prefab_global_broadcast;
use crate::entity::spawn::network_range;
use crate::entity::visibility::VisibilityGrid;
use crate::math::{Vec3, unity};
use crate::truth::{PrefabInfo, Prefabs};
use crate::vehicle::conditionals::data::ModuleData;
use crate::world::WorldInfo;

/// BaseEntity `Reserved1` / `Reserved2`: a block's rotate and a decay entity's demolish window.
const RESERVED1: i32 = 0x80;
const RESERVED2: i32 = 0x100;
const OPEN: i32 = 0x8;
const RESERVED3: i32 = 0x200;
/// `DeepSea.wipeCooldownMin` and `Max`, one value.
const DEEP_SEA_COOLDOWN: f32 = 5400.0;

/// The load's inputs that are in neither the records nor the prefabs.
#[derive(Debug, Clone, Default)]
pub struct Start {
    /// `Epoch.Current` while it loads.
    pub epoch: u32,
    /// `SaveRestore.WipeId`: the save's.
    pub wipe_id: Option<String>,
}

/// Every record of a save, by uid.
type Records<'a> = HashMap<u64, &'a Entity>;

pub fn uid(e: &Entity) -> u64 {
    e.base_networkable.as_deref().map_or(0, |n| n.uid.0)
}

fn prefab_of(e: &Entity) -> u32 {
    e.base_networkable.as_deref().map_or(0, |n| n.prefab_id)
}

/// `transform.localRotation = Quaternion.Euler(rot)` as the Transform keeps it.
fn loaded_rotation(e: &Entity) -> Quat {
    let r = e.base_entity.as_deref().map_or(Vec3::ZERO, |b| Vec3::from_proto(&b.rot));
    unity::transform::store(unity::euler(v3(r.x, r.y, r.z)))
}

/// Writes `localPosition` and `localRotation.eulerAngles`, as BaseEntity.Save.
fn set_pose(e: &mut Entity, pos: Option<PVec3>, rot: Quat) {
    let Some(b) = e.base_entity.as_deref_mut() else { return };
    // the serializer leaves out a -0, which reads back as 0
    let written = |v: PVec3| Vec3::new(v.x + 0.0, v.y + 0.0, v.z + 0.0).proto();
    if let Some(p) = pos {
        b.pos = written(p);
    }
    b.rot = written(unity::euler_angles(rot));
}

/// `saved` after vanilla's load, saved again at once. `world` is read for the prefabs' truth, the map's height and the grid only.
/// Not modelled: the group of an orphan's own children, and HalloweenDungeon's draw ([`dungeon_draws`]).
pub fn reloaded(world: &World, start: &Start, saved: &[Entity]) -> Vec<Entity> {
    let (prefabs, defs) = (world.resource::<Prefabs>(), world.get_resource::<BuildingDefs>());
    let records: Records = saved.iter().map(|e| (uid(e), e)).collect();
    let killed = post_load_kills(saved, prefabs);
    let mut out = Vec::with_capacity(saved.len());
    for raw in saved.iter().filter(|e| !killed.contains(&uid(e))) {
        let (mut e, prefab) = (raw.clone(), prefab_of(raw));
        let Some(info) = prefabs.get(prefab) else {
            out.push(e);
            continue;
        };
        if unparent(&mut e, &records) {
            regroup(world, &mut e, info);
        }
        entity_load(&mut e, info, defs.and_then(|d| d.get(prefab)).is_some_and(|c| c.can_be_demolished));
        pooled_strings(&mut e);
        if let (Some(vm), Some(def)) = (e.vending_machine.as_mut(), world.get_resource::<VendingDefs>().and_then(|d| d.by_prefab.get(&prefab))) {
            // GetTranslationToken: `Phrase` is the scene's own on a new map, the prefab's after a load
            vm.translation_token = Some(def.translation_token.clone());
        }
        door_manipulator(&mut e, info, &records, prefabs);
        npc_load(&mut e, info, start);
        set_pose(&mut e, None, loaded_rotation(raw));
        if let Some(modules) = world.get_resource::<ModuleData>() {
            camper::refresh(&mut e, raw, &records, prefabs, modules);
        }
        out.push(e);
    }
    out
}

/// HalloweenDungeon.PostServerLoad (HalloweenDungeon.cs:144): `timeAlive += Random.Range(0f, 60f)`. Each dungeon's
/// `(uid, saved, ours)`; `want` takes a value such a draw gives, any other stays a difference.
pub fn dungeon_draws(world: &World, want: &mut [Entity], ours: &[Entity]) -> Vec<(u64, f32, f32)> {
    let prefabs = world.resource::<Prefabs>();
    let time = |e: &Entity| e.io_entity.as_deref().map(|io| io.generic_float2);
    let ours: Records = ours.iter().map(|e| (uid(e), e)).collect();
    let mut out = Vec::new();
    for e in want.iter_mut().filter(|e| prefabs.get(prefab_of(e)).is_some_and(|i| i.is("HalloweenDungeon"))) {
        let (Some(was), Some(now)) = (time(e), ours.get(&uid(e)).and_then(|o| time(o))) else { continue };
        if (was..=was + 60.0).contains(&now)
            && let Some(io) = e.io_entity.as_mut()
        {
            io.generic_float2 = now;
        }
        out.push((uid(e), was, now));
    }
    out
}

/// `records` as a `.sav` of `world`'s; one that fails to encode is skipped, as `write::to_bytes` does.
pub fn to_sav(world: &World, records: &[Entity]) -> Vec<u8> {
    let mut out = world.get_resource::<super::Persist>().map_or_else(Vec::new, super::write::header);
    for b in records.iter().filter_map(|e| e.to_bytes().ok()) {
        out.extend_from_slice(&(b.len() as u32).to_le_bytes());
        out.extend_from_slice(&b);
    }
    out
}

/// BaseEntity.Load: `SetParent(null)` when the parent isn't in the save; Save then writes none. A player keeps its own.
/// Whether it lost one.
fn unparent(e: &mut Entity, records: &Records) -> bool {
    let lost = e.base_player.is_none() && e.parent.as_deref().is_some_and(|p| p.uid.0 != 0 && !records.contains_key(&p.uid.0));
    if lost {
        e.parent = None;
    }
    lost
}

/// SaveRestore.Load's UpdateNetworkGroup of an orphan: the cell at its saved local position, now its world position.
fn regroup(world: &World, e: &mut Entity, info: &PrefabInfo) {
    let (Some(grid), Some(map)) = (world.get_resource::<VisibilityGrid>(), world.get_resource::<WorldInfo>()) else { return };
    let Some(pos) = e.base_entity.as_deref().map(|b| Vec3::from_proto(&b.pos)) else { return };
    if let Some(n) = e.base_networkable.as_mut().filter(|_| !prefab_global_broadcast(info)) {
        n.group = grid.group_id(pos, map.height.height(pos.x, pos.z), network_range(info));
    }
}

/// BoatAI.PostServerLoad: `KillAi` kills the AI, `KillBoat` the boat (with its saved children)
/// and the AI.
fn post_load_kills(entities: &[Entity], prefabs: &Prefabs) -> HashSet<u64> {
    let is = |e: &Entity, t: &str| prefabs.get(prefab_of(e)).is_some_and(|i| i.is(t));
    let by_uid: Records = entities.iter().map(|e| (uid(e), e)).collect();
    let mut killed = HashSet::new();
    let mut roots = Vec::new();
    for e in entities.iter().filter(|e| is(e, "BoatAI")) {
        // BoatAI's sync vars: GroupId (int), BoatID (ulong), LoadModeSync (int)
        let sync = e.base_entity.as_deref().and_then(|b| b.sync_vars.as_deref()).unwrap_or_default();
        let (Some(boat), Some(mode)) = (sync.get(4..12).and_then(|b| b.try_into().ok()), sync.get(12..16).and_then(|b| b.try_into().ok())) else { continue };
        let (boat, mode) = (u64::from_le_bytes(boat), i32::from_le_bytes(mode));
        if !by_uid.get(&boat).is_some_and(|b| is(b, "BaseBoat")) {
            continue;
        }
        match mode {
            1 => roots.push(uid(e)),
            2 => roots.extend([boat, uid(e)]),
            _ => {}
        }
    }
    while let Some(r) = roots.pop() {
        if killed.insert(r) {
            roots.extend(entities.iter().filter(|c| c.parent.as_deref().is_some_and(|p| p.uid.0 == r)).map(uid));
        }
    }
    killed
}

fn entity_load(e: &mut Entity, info: &PrefabInfo, can_be_demolished: bool) {
    let block = info.is("BuildingBlock");
    if let Some(b) = e.base_entity.as_mut() {
        if block {
            b.flags &= !RESERVED1;
        }
        if block || (info.is("DecayEntity") && can_be_demolished) {
            b.flags &= !RESERVED2;
        }
        // ContainerIOEntity.PostServerLoad (measured: data/scenarios/io-saves-reload.txt)
        if info.is("ContainerIOEntity") {
            b.flags &= !OPEN;
        }
        if info.is("ElevatorStatic") {
            b.flags &= !RESERVED3;
        }
        // AnimatedBuildingBlock.PostServerLoad → PutAnimatorToSleep (measured: io-saves-reload)
        if info.is("AnimatedBuildingBlock") {
            b.flags &= !BUSY;
        }
        // DeepSeaManager.PostServerLoad → StartServerTick: never opened, the countdown re-rolls
        if info.is("DeepSeaManager") && b.flags & RESERVED2 == 0
            && let Some(v) = b.sync_vars.as_mut().and_then(|s| s.get_mut(4..8))
        {
            v.copy_from_slice(&DEEP_SEA_COOLDOWN.to_le_bytes());
        }
    }
    // ElevatorStatic: floorPositions stays empty until PostServerLoad's Invoke(UpdateFloorPositions, 1f)
    if info.is("ElevatorStatic")
        && let Some(m) = e.elevator.as_mut()
    {
        m.floor_list.clear();
    }
    // CCTV_RC.Load: `Mathf.Clamp((int)zoom, 0, fovScales.Length - 1)`, the lower bound tested first
    if info.is("CCTV_RC")
        && let Some(rc) = e.rc_entity.as_mut()
    {
        let scales = info.io.as_ref().and_then(|f| f.get("fovScales")?.as_array()).map_or(0, Vec::len);
        let last = scales as f32 - 1.0;
        let index = rc.zoom.trunc();
        rc.zoom = if index < 0.0 { 0.0 } else { index.min(last) };
    }
    if info.path.ends_with("/player.prefab")
        && let Some(p) = e.base_player.as_mut()
    {
        p.player_flags = (p.player_flags | flags::SLEEPING | flags::SERVER_FALL) & !flags::CONNECTED;
        for t in p.item_crafter.iter_mut().flat_map(|c| c.queue.iter_mut()) {
            t.remaining_time = t.remaining_time.max(0.0);
        }
    }
}

/// `RCEntity.password`, which no Save assigns: null in a new message, "" in one the load gave back to the pool.
fn pooled_strings(e: &mut Entity) {
    if let Some(rc) = e.rc_entity.as_mut() {
        rc.password.get_or_insert_default();
    }
}

/// DoorManipulator.Init's `SetTargetDoor(entityRef's Door)`: On with a target.
fn door_manipulator(e: &mut Entity, info: &PrefabInfo, saved: &Records, prefabs: &Prefabs) {
    let target = e.io_entity.as_deref().and_then(|io| saved.get(&io.generic_ent_ref1.0));
    if info.is("DoorManipulator")
        && target.is_some_and(|t| prefabs.get(prefab_of(t)).is_some_and(|i| i.is("Door")))
        && let Some(b) = e.base_entity.as_mut()
    {
        b.flags |= ON;
    }
}

/// BasePlayer.Load(fromDisk) of an NPC: StartSleeping (with its SetServerFall), Connected off, LifeStoryStart when alive without a story.
fn npc_load(e: &mut Entity, info: &PrefabInfo, start: &Start) {
    let alive = e.base_combat.as_deref().is_none_or(|c| c.state == 0);
    let Some(p) = e.base_player.as_mut().filter(|_| info.is("NPCPlayer")) else { return };
    p.player_flags = (p.player_flags | flags::SLEEPING | flags::SERVER_FALL) & !flags::CONNECTED;
    if let Some(m) = p.model_state.as_mut() {
        m.flags |= model_flags::SLEEPING;
    }
    if alive && p.current_life.is_none() {
        p.current_life = Some(Box::new(PlayerLifeStory { time_born: start.epoch, wipe_id: start.wipe_id.clone(), ..Default::default() }));
    }
}
