//! The identity check's "ours": a vanilla save loaded as the server boots and saved at once
//! (as `persist`'s vanilla round trip, docs/server/PERSISTENCE.md § Verification), against the
//! same save as vanilla's own `Load(fromDisk)` leaves it.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use rsf_proto::Message;
use rsf_proto::generated::protobuf::Entity;
use rsf_server::building::BuildingDefs;
use rsf_server::config::{DEFAULT_COLLIDERS, DEFAULT_TRUTH};
use rsf_server::entity::player::{flags, model_flags};
use rsf_server::truth::Prefabs;

use crate::server::ServerOpts;

/// BaseEntity `Reserved1` / `Reserved2`: a block's rotate and a decay entity's demolish window.
const RESERVED1: i32 = 0x80;
const RESERVED2: i32 = 0x100;
const OPEN: i32 = 0x8;
const RESERVED3: i32 = 0x200;

/// Writes our save of `vanilla` to `<out>/ours.roundtrip.sav` and vanilla's loaded form to
/// `<out>/vanilla.loaded.sav`; returns (vanilla loaded, ours).
pub fn save(vanilla: &Path, map: Option<&str>, server: Option<&str>, out: &Path) -> Result<(PathBuf, PathBuf), String> {
    let opts = ServerOpts {
        map: map.map_or_else(|| crate::MAP.into(), PathBuf::from),
        save: vanilla.to_path_buf(),
        truth: DEFAULT_TRUTH.into(),
        colliders: Some(DEFAULT_COLLIDERS.into()),
        extra: server.map_or(Vec::new(), |s| s.split_whitespace().map(str::to_owned).collect()),
    };
    std::fs::create_dir_all(out).map_err(|e| format!("{}: {e}", out.display()))?;
    let mut cfg = crate::server::config(&opts, None, &out.join("unused.jsonl"))?;
    cfg.capture = None;
    let sim = crate::fast::Lockstep::boot(cfg)?.sim;
    let (bytes, n) = rsf_server::persist::write::to_bytes(sim.world());
    let path = out.join("ours.roundtrip.sav");
    std::fs::write(&path, &bytes).map_err(|e| format!("{}: {e}", path.display()))?;
    eprintln!("statediff: our load + save of {}: {n} records → {}", vanilla.display(), path.display());
    let ours = rsf_server::world::sav::load(&path).map_err(|e| e.to_string())?;
    let alive: HashMap<u64, f32> = ours.entities.iter().filter_map(|e| Some((uid(e), e.io_entity.as_deref()?.generic_float2))).collect();
    let groups: HashMap<u64, u32> = ours.entities.iter().filter_map(|e| Some((uid(e), e.base_networkable.as_deref()?.group))).collect();
    let reference = out.join("vanilla.loaded.sav");
    std::fs::write(&reference, loaded(sim.world(), vanilla, (&alive, &groups))?).map_err(|e| format!("{}: {e}", reference.display()))?;
    Ok((reference, path))
}

/// What vanilla's `Load(fromDisk)` resets: a record whose parent is not in the save saves with
/// none (`persist::load::unparented_orphans`) in its cell's group (ours', by uid), `BuildingBlock.Load` (Reserved1), `DecayEntity.Load`
/// when `IsDemolishSupported` (Reserved2), `BasePlayer.Load` (asleep, `ServerFall`, not Connected) and
/// `ItemCrafter.Load` (an overdue task restarts unstarted: `remainingTime` 0); `DeepSeaManager`'s
/// countdown re-roll; BaseEntity.Load's rotation round trip (`entity::saved::loaded_euler`); `CCTV_RC.Load`'s zoom clamp; ContainerIOEntity's Open off; ElevatorStatic's
/// Reserved3 off and its empty floor list; an AnimatedBuildingBlock's Busy off; BoatAI's kills;
/// HalloweenDungeon.PostServerLoad's `timeAlive += Random.Range(0, 60)`: ours' value (`alive`, by
/// uid) when within that range of the saved one (the draw is unpinned outside det runs).
fn loaded(world: &bevy_ecs::world::World, vanilla: &Path, (alive, groups): (&HashMap<u64, f32>, &HashMap<u64, u32>)) -> Result<Vec<u8>, String> {
    let sav = rsf_server::world::sav::load(vanilla).map_err(|e| e.to_string())?;
    let (prefabs, defs) = (world.resource::<Prefabs>(), world.get_resource::<BuildingDefs>());
    let mut out = world.get_resource::<rsf_server::persist::Persist>().map_or_else(Vec::new, rsf_server::persist::write::header);
    let killed = post_load_kills(&sav.entities, prefabs);
    let mut orphans = rsf_server::persist::load::unparented_orphans(sav.entities.iter());
    for e in sav.entities {
        let mut e = match orphans.remove(&uid(&e)) {
            Some(mut o) => {
                // Load's SetParent(null) regroups before parentEntity is set: the cell group, ours' computation
                if let (Some(n), Some(&g)) = (o.base_networkable.as_mut(), groups.get(&uid(&e))) {
                    n.group = g;
                }
                o
            }
            None => e,
        };
        if killed.contains(&uid(&e)) {
            continue;
        }
        let prefab = e.base_networkable.as_deref().map_or(0, |n| n.prefab_id);
        if let Some(info) = prefabs.get(prefab) {
            vanilla_load(&mut e, info, defs.and_then(|d| d.get(prefab)).is_some_and(|c| c.can_be_demolished));
            if let Some(b) = e.base_entity.as_deref_mut() {
                b.rot = rsf_server::entity::saved::loaded_euler(rsf_server::math::Vec3::from_proto(&b.rot)).proto();
            }
            if info.is("HalloweenDungeon")
                && let Some(&ours) = alive.get(&uid(&e))
                && let Some(io) = e.io_entity.as_mut()
                && (0.0..60.0).contains(&(ours - io.generic_float2))
            {
                io.generic_float2 = ours;
            }
        }
        let b = e.to_bytes().map_err(|err| err.to_string())?;
        out.extend_from_slice(&(b.len() as u32).to_le_bytes());
        out.extend_from_slice(&b);
    }
    Ok(out)
}

fn uid(e: &Entity) -> u64 {
    e.base_networkable.as_deref().map_or(0, |n| n.uid.0)
}

/// BoatAI.PostServerLoad: `KillAi` kills the AI, `KillBoat` the boat (with its saved children)
/// and the AI.
fn post_load_kills(entities: &[Entity], prefabs: &Prefabs) -> std::collections::HashSet<u64> {
    let is = |e: &Entity, t: &str| prefabs.get(e.base_networkable.as_deref().map_or(0, |n| n.prefab_id)).is_some_and(|i| i.is(t));
    let by_uid: std::collections::HashMap<u64, &Entity> = entities.iter().map(|e| (uid(e), e)).collect();
    let mut killed = std::collections::HashSet::new();
    let mut roots = Vec::new();
    for e in entities.iter().filter(|e| is(e, "BoatAI")) {
        let Some((boat, mode)) = e.base_entity.as_deref().and_then(|b| b.sync_vars.as_deref()).and_then(rsf_server::spawn_group::boat_ai::load::saved_boat_mode) else { continue };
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

fn vanilla_load(e: &mut Entity, info: &rsf_server::truth::PrefabInfo, can_be_demolished: bool) {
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
            b.flags &= !rsf_server::base::flags::BUSY;
        }
        // DeepSeaManager.PostServerLoad → StartServerTick: never opened, the countdown re-rolls
        // (the default cooldown range is one value).
        let (min, max) = rsf_server::deep_sea::WIPE_COOLDOWN;
        if info.is("DeepSeaManager") && b.flags & RESERVED2 == 0 && min == max
            && let Some(v) = b.sync_vars.as_mut().and_then(|s| s.get_mut(4..8))
        {
            v.copy_from_slice(&min.to_le_bytes());
        }
    }
    // ElevatorStatic: floorPositions stays empty until PostServerLoad's Invoke(UpdateFloorPositions, 1f)
    if info.is("ElevatorStatic")
        && let Some(m) = e.elevator.as_mut()
    {
        m.floor_list.clear();
    }
    if info.is("CCTV_RC")
        && let Some(rc) = e.rc_entity.as_mut()
    {
        rc.zoom = rsf_server::deployable::electric::loaded_zoom(info, rc.zoom) as f32;
    }
    if rsf_server::persist::sleeper::is_sleeper_record(e, info)
        && let Some(p) = e.base_player.as_mut()
    {
        p.player_flags = (p.player_flags | flags::SLEEPING | flags::SERVER_FALL) & !flags::CONNECTED;
        for t in p.item_crafter.iter_mut().flat_map(|c| c.queue.iter_mut()) {
            t.remaining_time = t.remaining_time.max(0.0);
        }
    }
    // TODO(exact): an NPC's StartSleeping sets ServerFall too, which ours leaves out (`npc::spawn::load_asleep`)
    if rsf_server::npc::restorable(info)
        && let Some(p) = e.base_player.as_mut()
    {
        p.player_flags = (p.player_flags | flags::SLEEPING) & !flags::CONNECTED;
        if let Some(m) = p.model_state.as_mut() {
            m.flags |= model_flags::SLEEPING;
        }
    }
}
