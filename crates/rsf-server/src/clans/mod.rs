//! Clans: vanilla's `ClanManager` over its local backend (`LocalClanBackend`, SQLite
//! `clans.289.db` beside the save), the `Server_*` RPCs and their `Client_ReceiveActionResult`,
//! the change tracker's notifications and each player's `clanId`. See docs/server/CLANS.md.

pub mod backend;
pub mod chat;
pub mod clan;
pub mod db;
mod db_members;
pub mod db_roles;
pub mod manager_port;
pub mod model;
pub mod ops;
pub mod ops_roles;
pub mod player;
pub mod player_kill;
pub mod rpc;
pub mod rpc_edit;
pub mod score;
pub mod tracker;
pub mod validator;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use bevy_ecs::prelude::*;

use crate::config::ServerConfig;
use crate::sim::SimTime;
use backend::{Backend, Now};
pub use model::ClanResult;

/// `clan.*` and where the database lives.
#[derive(Debug, Clone)]
pub struct ClanConvars {
    /// `clan.enabled` (true; boot only).
    pub enabled: bool,
    /// `clan.editsrequireclantable` (true): edits need a clan table's `TriggerClanModify`.
    pub edits_require_clan_table: bool,
    /// `clan.maxmembercount` (100; 0 = unlimited).
    pub max_member_count: i32,
    /// `rsf.clans <path|none>`: the database; default `clans.289.db` beside the cfg dir
    /// (`server/<identity>/`), in memory without a cfg dir.
    pub db: Option<Option<PathBuf>>,
    /// `rsf.clans.seed <db>`: start from a copy of this database, in memory (replays).
    pub seed: Option<PathBuf>,
}

impl Default for ClanConvars {
    fn default() -> Self {
        Self { enabled: true, edits_require_clan_table: true, max_member_count: 100, db: None, seed: None }
    }
}

impl ClanConvars {
    pub fn owns(key: &str) -> bool {
        matches!(key, "clan.enabled" | "clan.editsrequireclantable" | "clan.maxmembercount" | "rsf.clans" | "rsf.clans.seed")
    }

    pub fn set(&mut self, key: &str, value: &str) -> Result<(), String> {
        let flag = || crate::config::parse_bool(value).ok_or_else(|| "not a bool".to_owned());
        match key {
            "clan.enabled" => self.enabled = flag()?,
            "clan.editsrequireclantable" => self.edits_require_clan_table = flag()?,
            "clan.maxmembercount" => self.max_member_count = value.parse().map_err(|e| format!("{e}"))?,
            "rsf.clans" => self.db = Some((!value.eq_ignore_ascii_case("none")).then(|| value.into())),
            "rsf.clans.seed" => self.seed = Some(value.into()),
            _ => return Err(format!("unknown clan setting {key}")),
        }
        Ok(())
    }

    /// The database file, `None` for memory.
    fn path(&self, cfg_dir: Option<&Path>) -> Option<PathBuf> {
        let path = match &self.db {
            Some(p) => p.clone(),
            None => cfg_dir.and_then(Path::parent).map(|root| root.join("clans.289.db")),
        };
        crate::config::install::outside(path, "clans")
    }
}

/// `ClanManager.ServerInstance` with its backend.
#[derive(Resource, Debug)]
pub struct Clans {
    pub backend: Backend,
    pub convars: ClanConvars,
    /// The `HandleEvents` invoke's next run, sim seconds.
    next_events: f32,
    /// `_leaderboardCache` and when it was read, realtime.
    pub leaderboard: Option<(Vec<model::LeaderboardEntry>, f32)>,
    /// The invokes' jitter; private, not `SimRng` (see docs/server/CLANS.md § Determinism).
    jitter: crate::rand::unity::UnityRandom,
    /// Players' `clanId` (absent: 0; network snapshots only, as vanilla) and pending
    /// `UpdateClanLastSeen` invokes (sim seconds) — here, not components: CLANS.md § Determinism.
    clan_ids: BTreeMap<Entity, i64>,
    last_seen_at: BTreeMap<Entity, f32>,
}

impl Clans {
    pub(crate) fn jitter(&mut self, r: f32) -> f32 {
        self.jitter.range(-r, r)
    }
}

/// Bootstrap's `ClanManager.Initialize` + `LoadClanInfoForSleepers` — nothing when
/// `clan.enabled` is off or the database will not open (logged).
pub fn init(world: &mut World) {
    let cfg = world.resource::<ServerConfig>();
    let (cv, path) = (cfg.clans.clone(), cfg.clans.path(cfg.cfg_dir.as_deref()));
    if !cv.enabled {
        return;
    }
    let opened = match (&cv.seed, path) {
        (Some(seed), _) => db::Db::memory(Some(seed)),
        (None, Some(path)) => db::Db::open(&path),
        (None, None) => db::Db::memory(None),
    };
    let db = match opened {
        Ok(db) => db,
        Err(e) => {
            tracing::error!("clan backend failed to initialize: {e}");
            return;
        }
    };
    let start = world.resource::<SimTime>().seconds();
    let backend = Backend::new(db, cv.max_member_count);
    let jitter = crate::rand::unity::UnityRandom::init_state(0);
    world.insert_resource(Clans {
        backend,
        convars: cv,
        next_events: start + 1.0,
        leaderboard: None,
        jitter,
        clan_ids: BTreeMap::new(),
        last_seen_at: BTreeMap::new(),
    });
    player::load_for_sleepers(world);
    let t = now(world);
    for (id, seen) in crate::entity::player_pins::clan_last_seen(world) {
        if let Err(e) = world.resource_mut::<Clans>().backend.restore_last_seen(id, &seen, t) {
            tracing::warn!("pins: clan {id}: {e}");
        }
    }
}

/// `clan.editsrequireclantable` on a running server; `clan.enabled` and `clan.maxmembercount` are read at boot only.
pub fn set_convar(world: &mut World, name: &str, value: &str) -> bool {
    if name != "clan.editsrequireclantable" {
        return false;
    }
    if let Some(mut c) = world.get_resource_mut::<Clans>()
        && let Err(e) = c.convars.set(name, value)
    {
        tracing::debug!("{name} {value}: {e}");
    }
    true
}

/// The clock ops stamp with: `UtcNow` in ms, from the save clock (`rsf.epoch` in replays); `Db::stamp` prefers vanilla's recorded reads.
pub fn now(world: &World) -> Now {
    if let Some(c) = world.get_resource::<Clans>() {
        let mut s = c.backend.db.stamps();
        s.time = crate::determinism::start::time(world);
        if s.recorded.is_none() {
            s.recorded = crate::clocks::reads::clan_stamps(world);
        }
    }
    let sim = world.resource::<SimTime>().seconds();
    let unix = world.get_resource::<crate::persist::Persist>().map_or_else(wall_clock, |p| p.epoch0 + f64::from(sim));
    Now { ms: (unix * 1000.0) as i64, real: crate::sim::realtime(world) } // as-ok: wall clock
}

fn wall_clock() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64())
}

/// The clan manager entity (restored from the save; vanilla spawns it with the server).
pub fn manager(world: &World) -> Option<Entity> {
    let prefabs = world.get_resource::<crate::truth::Prefabs>()?;
    let mut q = world.try_query::<(Entity, &crate::entity::Networkable)>()?;
    q.iter(world).find(|(_, n)| prefabs.get(n.prefab_id).is_some_and(|p| p.is("ClanManager"))).map(|(e, _)| e)
}

/// port: BasePlayer.CanModifyClan — with `clan.editsrequireclantable`, inside a clan table's
/// `TriggerClanModify`. TODO: that trigger's volume is not in the truth dump, so no table counts.
#[crate::probe::hit]
pub fn can_modify_clan(world: &World, _player: Entity) -> bool {
    world.get_resource::<Clans>().is_some_and(|c| !c.convars.edits_require_clan_table)
}

/// `ClanManager.Initialize`'s HandleEvents delegate, as vanilla's det census names it.
pub const HANDLE_EVENTS: &str = "ClanManager.<Initialize>b__50_0";

/// A fresh world's `ClanManager.Initialize` invoke on lockstep's `InvokeHandler`, after
/// CreateImportantEntities (a loaded one's: `determinism::start` TABLE). See CLANS.md § Determinism.
pub fn invoke_handle_events(world: &mut World) {
    if !world.contains_resource::<Clans>() {
        return;
    }
    let mut q = world.query::<(Entity, &crate::entity::Networkable)>();
    let prefabs = world.resource::<crate::truth::Prefabs>();
    let manager = q.iter(world).find(|(_, n)| prefabs.get(n.prefab_id).is_some_and(|i| i.is("ClanManager"))).map(|(e, _)| e);
    if let Some(e) = manager {
        crate::entity::invoke_handler::invoke_randomized(world, e, HANDLE_EVENTS, 1.0, 0.25, 0.1);
    }
}

/// The manager's `InvokeRandomized(HandleEvents, 1f, 0.25f, 0.1f)` off lockstep's `InvokeHandler`,
/// which runs it otherwise.
pub fn frame(world: &mut World) {
    let now = world.resource::<SimTime>().seconds();
    let Some(due) = world.get_resource::<Clans>().map(|c| c.next_events) else {
        return;
    };
    let on_handler = world.contains_resource::<crate::entity::invoke_handler::InvokeHandler>();
    if !on_handler && now >= due {
        let mut c = world.resource_mut::<Clans>();
        c.next_events = now + 0.25 + c.jitter(0.1);
        tracker::handle_events(world);
    }
    player::last_seen_frame(world);
}

/// The player's `clanId` in network snapshots (`BasePlayer.Save`, not for disk).
pub fn save(world: &World, e: Entity, info: crate::entity::save::SaveInfo, msg: &mut rsf_proto::generated::protobuf::Entity) {
    if info.for_disk {
        return;
    }
    let id = player::clan_id(world, e);
    if let (true, Some(bp)) = (id != 0, msg.base_player.as_deref_mut()) {
        bp.clan_id = id;
    }
}
