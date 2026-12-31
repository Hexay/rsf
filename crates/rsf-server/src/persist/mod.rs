//! Persistence (M5 W3): the world written as vanilla's `.sav` (`SaveRestore.Save`) on
//! `server.saveinterval`, `server.save` and shutdown, and read back through `+rsf.save`'s path;
//! sleepers for players who left. Design, the vanilla comparison and how a new entity type
//! opts in: docs/server/PERSISTENCE.md.

pub mod boot_cache;
pub mod cache_audit;
pub mod class_loads;
pub mod clocks;
pub mod compare;
pub mod disk;
pub mod held_saving;
pub mod load;
pub mod mounted;
pub mod player_disk;
pub mod player_states;
pub mod rehydrate;
pub mod reload;
pub mod save_list;
pub mod sleeper;
pub mod sleeper_loot;
pub mod spawn_takes;
pub mod write;

use std::path::PathBuf;

use bevy_ecs::prelude::*;

use crate::config::ServerConfig;
use crate::world::sav::{SavFile, SaveExtraData};

/// The world file and the save clock, plus what the header carries across saves.
#[derive(Resource, Debug, Clone, Default)]
pub struct Persist {
    /// `rsf.persist`: where the world is written; `None` saves nothing.
    pub path: Option<PathBuf>,
    /// `server.saveinterval`, seconds.
    pub interval: f32,
    /// `server.savebackupcount`.
    pub backups: i32,
    /// When `TimeSinceLastSave` (a `RealTimeSince`) was reset, realtime.
    pub last_save: f32,
    /// `Time.time` when `SaveRegularly`'s `WaitForSeconds(1)` is over.
    pub next_check: f32,
    /// The running autosave's `waitForEndOfFrame`s still to come: the write, the disk, the end.
    pub waits: u8,
    /// `WipeId` (kept from the loaded save, else `InitializeWipeId`) and the discovered specials.
    pub extra: SaveExtraData,
    /// `SaveCreatedTime` (`Epoch` seconds): the loaded save's, else the start's.
    pub created: i32,
    /// Unix seconds at sim second 0: the one wall-clock read, at startup.
    pub epoch0: f64,
    /// The world came from a save (`SaveRestore.Load`'s result).
    pub loaded: bool,
    /// A live server: vanilla's `DateTime.Now` is this host's clock (`player_inv_find::vanilla_today`).
    pub host_date: bool,
    /// `IsBirthday`'s statics. Here, not a resource of their own: see entity/net_cached.rs.
    pub birthday: crate::entity::player_inv_find::BirthdayCheck,
    pub blueprints: crate::blueprints::State,
    pub states: player_states::PlayerStates,
}

impl Persist {
    /// `Epoch.Current` at sim time `t`.
    pub fn epoch_at(&self, t: f32) -> u32 {
        (self.epoch0 + f64::from(t)).max(0.0) as u32 // as-ok: wall clock
    }
}

/// `Epoch.Current`: the startup wall clock plus sim time, so saved times stay comparable after a
/// restart; sim seconds without [`Persist`]. Lockstep's is on vanilla's `Time.time`, which SimTime
/// runs a step ahead of (DetClock's `UtcNow` is a function of the frame).
pub fn epoch_now(world: &World) -> u32 {
    epoch_at(world, crate::determinism::start::frame_time(world))
}

/// `Epoch.Current` at sim time `t`: a replayed window's on vanilla's recorded wall clock (its
/// `Time.time` falls behind the wall in long frames), else [`Persist::epoch_at`].
pub fn epoch_at(world: &World, t: f32) -> u32 {
    let wall = world.get_resource::<crate::gather::pins::SpawnPins>().map(|p| &p.clocks.wall);
    let t64 = f64::from(t);
    if let Some(&[_, off]) = wall.and_then(|w| w.iter().take_while(|p| p[0] <= t64).last().or(w.first())) {
        return (t64 + off).max(0.0) as u32; // as-ok: wall clock
    }
    world.get_resource::<Persist>().map_or(t as u32, |p| p.epoch_at(t)) // as-ok: wall clock
}

fn unix_now() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64())
}

/// port: SaveRestore.InitializeWipeId — `Guid.NewGuid().ToString("N")`: 32 hex digits. With a
/// fixed `rsf.epoch` it is a function of the epoch alone.
#[crate::probe::hit]
fn new_wipe_id(epoch: f64, fixed: bool) -> String {
    use std::hash::{BuildHasher, BuildHasherDefault, DefaultHasher, RandomState};
    let hash = |v: u64| match fixed {
        true => BuildHasherDefault::<DefaultHasher>::default().hash_one(v),
        false => RandomState::new().hash_one(v),
    };
    let salt = if fixed { 0 } else { std::process::id() };
    format!("{:016x}{:016x}", hash(epoch.to_bits()), hash(u64::from(salt)))
}

/// port: SaveRestore.Load's header part — `WipeId`, specials and `SaveCreatedTime` from the
/// loaded save (`UtcNow` without one; `rsf.epoch` when set). Inserts [`Persist`]; runs before any
/// entity spawns.
#[crate::probe::hit]
pub fn init(world: &mut World, cfg: &ServerConfig, save: Option<&SavFile>) {
    let boot = cfg.epoch.unwrap_or_else(unix_now);
    // `Epoch.Current` at sim time t is `epoch0 + t`; the sim starts at `rsf.clock`.
    let epoch0 = boot - cfg.clock.time;
    let mut extra = save.and_then(|s| s.extra.clone()).unwrap_or_default();
    if extra.wipe_id.is_none() {
        extra.wipe_id = Some(new_wipe_id(boot, cfg.epoch.is_some()));
    }
    if extra.discovered_livestock_specials.is_none() {
        extra.discovered_livestock_specials = Some(Vec::new());
    }
    world.insert_resource(Persist {
        path: cfg.persist.clone(),
        interval: cfg.save_interval as f32,
        backups: cfg.save_backup_count,
        last_save: 0.0,
        // a det run's game time is held at 0 until its start frame
        next_check: if cfg.determ.seed.is_some() { 1.0 } else { cfg.clock.time as f32 + 1.0 },
        extra,
        created: save.and_then(|s| s.created).unwrap_or(boot as i64 as i32), // as-ok: wall clock
        epoch0,
        loaded: save.is_some(),
        ..Default::default()
    });
    world.init_resource::<save_list::SaveList>();
}

/// The save the server starts from: `rsf.persist` when that file exists (vanilla loads its own
/// world file), else `rsf.save`, else none.
pub fn startup_save(cfg: &ServerConfig) -> Result<Option<SavFile>, crate::Error> {
    let path = match (&cfg.persist, &cfg.save) {
        (Some(p), _) if p.exists() => p,
        (_, Some(p)) => p,
        _ => return Ok(None),
    };
    let s = crate::world::sav::load(path)?;
    tracing::info!("save {}: {} entities", path.display(), s.entities.len());
    Ok(Some(s))
}

/// port: SaveRestore.Save(bool) — the file, its backups shifted first; `false` (logged) without a
/// path or on an IO error.
/// port: SaveRestore.Save(string,bool)
#[crate::probe::hit]
pub fn save_now(world: &mut World) -> bool {
    fill_caches(world);
    write_save(world)
}

/// `Save` up to its first `waitForEndOfFrame`.
fn fill_caches(world: &mut World) {
    let Some(p) = world.get_resource::<Persist>() else { return };
    let has_path = p.path.is_some();
    // EventRecord.New("save")'s guid: see determinism::det_ids
    crate::determinism::det_ids::next_guid(world);
    if has_path {
        cache_audit::run(world);
        boot_cache::warm_up(world);
    }
}

/// `WriteEntities` and the disk: a cache cleared since [`fill_caches`] is built again.
fn write_save(world: &mut World) -> bool {
    let Some(p) = world.get_resource::<Persist>().cloned() else { return false };
    let Some(path) = p.path.as_deref() else { return false };
    player_states::save_player_states(world);
    let (bytes, n) = write::to_bytes(world);
    match write::write_file(path, &bytes, p.backups) {
        Ok(()) => {
            tracing::info!("Saved {n} ents to {} ({} bytes)", path.display(), bytes.len());
            true
        }
        Err(e) => {
            tracing::error!("Couldn't write save file {}: {e}", path.display());
            false
        }
    }
}

/// port: ConVar.Server.save — every cache dropped first, so this save (ServerMgr.Shutdown's too) holds no old bytes.
#[crate::probe::hit]
pub fn save_command(world: &mut World, _: &crate::console::Arg) -> String {
    boot_cache::invalidate_all(world);
    do_automated_save(world, true);
    String::new()
}

/// port: SaveRestore.SaveRegularly — a frame's end, checked a second apart, first a second after the start.
#[crate::probe::hit]
pub fn save_regularly(world: &mut World) {
    let (now, time) = (crate::sim::realtime(world), crate::determinism::start::time(world));
    let Some(mut p) = world.get_resource_mut::<Persist>() else { return };
    if p.waits > 0 {
        p.waits -= 1;
        match p.waits {
            2 => _ = write_save(world),
            0 => (p.last_save, p.next_check) = (now, time + 1.0),
            _ => {}
        }
        return;
    }
    if time < p.next_check {
        return;
    }
    p.next_check = time + 1.0;
    if p.path.is_some() && now - p.last_save >= p.interval {
        p.last_save = now;
        do_automated_save(world, false);
    }
}

/// port: SaveRestore.DoAutomatedSave — Oxide's OnServerSave, then [`save_now`]; not waited for, the
/// caches now and the rest over the next three frame ends ([`save_regularly`]).
#[crate::probe::hit]
pub fn do_automated_save(world: &mut World, and_wait: bool) {
    crate::plugins::route_server::automated_save(world, and_wait, |w| {
        if and_wait {
            do_automated_save_unrouted(w);
            return;
        }
        crate::plugins::server_save(w);
        fill_caches(w);
        w.resource_mut::<Persist>().waits = 3;
    });
}

/// [`do_automated_save`] without Harmony routing.
pub fn do_automated_save_unrouted(world: &mut World) -> bool {
    crate::plugins::server_save(world);
    save_now(world)
}
