//! Persistence (M5 W3): the world written as vanilla's `.sav` (`SaveRestore.Save`) on
//! `server.saveinterval`, `server.save` and shutdown, and read back through `+rsf.save`'s path;
//! sleepers for players who left. Design, the vanilla comparison and how a new entity type
//! opts in: docs/server/PERSISTENCE.md.

pub mod background;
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
pub mod warm;
pub mod write;

use std::path::PathBuf;
use std::time::Instant;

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
    pub writer: background::Writer,
    pub warming: warm::Warming,
    /// `server.saveframebudget`, ms.
    pub frame_budget: f32,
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
        frame_budget: 5.0,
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
    let job = written(world);
    if let Some(p) = world.get_resource::<Persist>() {
        p.writer.wait();
    }
    job.is_some_and(|j| j.run())
}

/// `Save` up to its first `waitForEndOfFrame`.
fn fill_caches(world: &mut World) {
    save_event(world);
    if world.get_resource::<Persist>().is_some_and(|p| p.path.is_some()) {
        cache_audit::run(world);
        boot_cache::warm_up(world);
    }
}

/// `EventRecord.New("save")`'s guid: see determinism::det_ids
fn save_event(world: &mut World) {
    if world.contains_resource::<Persist>() {
        crate::determinism::det_ids::next_guid(world);
    }
}

/// `WriteEntities`: a cache cleared since it was filled is built again. The disk is the job's.
fn written(world: &mut World) -> Option<background::Job> {
    let p = world.get_resource::<Persist>()?;
    let (path, backups) = (p.path.clone()?, p.backups);
    let start = Instant::now();
    player_states::save_player_states(world);
    let (bytes, n) = write::to_bytes(world);
    Some(background::Job { path, bytes, n, backups, records: start.elapsed() })
}

/// The autosave's own write: on a live server its caches go and the disk is beside the tick; a recorded one's file
/// is there in its frame.
fn write_autosave(world: &mut World) {
    let Some(job) = written(world) else { return };
    if !boot_cache::is_live(world) {
        job.run();
        return;
    }
    warm::end(world);
    let p = world.resource::<Persist>();
    tracing::info!("save caches: {:.1?} over {} frames", p.warming.took, p.warming.frames);
    p.writer.start(move || _ = job.run());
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
    if !world.contains_resource::<Persist>() || warm::frame(world) {
        return;
    }
    let mut p = world.resource_mut::<Persist>();
    if p.waits > 0 {
        p.waits -= 1;
        match p.waits {
            2 => write_autosave(world),
            0 => (p.last_save, p.next_check) = (now, time + 1.0),
            _ => {}
        }
        return;
    }
    if time < p.next_check {
        return;
    }
    p.next_check = time + 1.0;
    if p.path.is_some() && now - p.last_save >= p.interval && !p.writer.busy() {
        p.last_save = now;
        do_automated_save(world, false);
    }
}

/// port: SaveRestore.DoAutomatedSave — Oxide's OnServerSave, then [`save_now`]; not waited for, the
/// caches from now on ([`warm`]) and the rest over the three frame ends after ([`save_regularly`]).
#[crate::probe::hit]
pub fn do_automated_save(world: &mut World, and_wait: bool) {
    // here too: a plugin may skip the save, and the process may end after it
    if and_wait && let Some(p) = world.get_resource::<Persist>() {
        p.writer.wait();
    }
    crate::plugins::route_server::automated_save(world, and_wait, |w| {
        if and_wait {
            do_automated_save_unrouted(w);
            return;
        }
        crate::plugins::server_save(w);
        if boot_cache::is_live(w) {
            save_event(w);
            cache_audit::run(w);
            warm::begin(w);
        } else {
            fill_caches(w);
        }
        w.resource_mut::<Persist>().waits = 3;
    });
}

/// [`do_automated_save`] without Harmony routing.
pub fn do_automated_save_unrouted(world: &mut World) -> bool {
    crate::plugins::server_save(world);
    save_now(world)
}
