//! The identity check's "ours": a vanilla save loaded as the server boots and saved at once
//! (as `persist`'s vanilla round trip, docs/server/PERSISTENCE.md § Verification), against the
//! same save as vanilla's own `Load(fromDisk)` leaves it.

use std::path::{Path, PathBuf};

use rsf_proto::Message;
use rsf_proto::generated::protobuf::Entity;
use rsf_server::building::BuildingDefs;
use rsf_server::config::{DEFAULT_COLLIDERS, DEFAULT_TRUTH};
use rsf_server::entity::player::flags;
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
    let reference = out.join("vanilla.loaded.sav");
    std::fs::write(&reference, loaded(sim.world(), vanilla)?).map_err(|e| format!("{}: {e}", reference.display()))?;
    Ok((reference, path))
}

/// What vanilla's `Load(fromDisk)` resets: `BuildingBlock.Load` (Reserved1), `DecayEntity.Load`
/// when `IsDemolishSupported` (Reserved2), `BasePlayer.Load` (asleep, not Connected) and
/// `ItemCrafter.Load` (an overdue task restarts unstarted: `remainingTime` 0); `DeepSeaManager`'s
/// countdown re-roll; `CCTV_RC.Load`'s zoom clamp; ContainerIOEntity's Open off; ElevatorStatic's
/// Reserved3 off and its empty floor list; an AnimatedBuildingBlock's Busy off.
fn loaded(world: &bevy_ecs::world::World, vanilla: &Path) -> Result<Vec<u8>, String> {
    let sav = rsf_server::world::sav::load(vanilla).map_err(|e| e.to_string())?;
    let (prefabs, defs) = (world.resource::<Prefabs>(), world.get_resource::<BuildingDefs>());
    let mut out = world.get_resource::<rsf_server::persist::Persist>().map_or_else(Vec::new, rsf_server::persist::write::header);
    for mut e in sav.entities {
        let prefab = e.base_networkable.as_deref().map_or(0, |n| n.prefab_id);
        if let Some(info) = prefabs.get(prefab) {
            vanilla_load(&mut e, info, defs.and_then(|d| d.get(prefab)).is_some_and(|c| c.can_be_demolished));
        }
        let b = e.to_bytes().map_err(|err| err.to_string())?;
        out.extend_from_slice(&(b.len() as u32).to_le_bytes());
        out.extend_from_slice(&b);
    }
    Ok(out)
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
        p.player_flags = (p.player_flags | flags::SLEEPING) & !flags::CONNECTED;
        for t in p.item_crafter.iter_mut().flat_map(|c| c.queue.iter_mut()) {
            t.remaining_time = t.remaining_time.max(0.0);
        }
    }
}
