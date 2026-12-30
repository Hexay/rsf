//! `ServerMgr.playerStateManager` over `player.states.289.db`, the file vanilla keeps beside the save: one row
//! per user, `state` a PlayerState. Ours fills its stamp, `missions`, `toastOnReconnect` and the map notes
//! (`combat::{death_marker, map_markers, pings}`); a row's other fields are kept as read.

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::Missions;
use rusqlite::{Connection, OptionalExtension, params};

use super::Persist;
use crate::clans::db::{FAST_MODE, sid};
use crate::config::ServerConfig;
use crate::users::player_state_port::{PlayerStateManager, StateStore};
use crate::world::player_checks_port::{PlayerStateStamp, is_save_stale};

/// A `Mutex` only so that its owner is `Sync`: the sim thread alone uses it.
struct Db(Mutex<Connection>);

/// `UserPersistance.playerState`; without a file nothing is read or kept.
#[derive(Clone, Default)]
struct Store(Option<Arc<Db>>);

/// In [`Persist`], not a resource of its own: see entity/net_cached.rs.
#[derive(Clone, Default)]
pub struct PlayerStates {
    manager: PlayerStateManager,
    store: Store,
    /// `BasePlayer._playerStateDirty`.
    dirty: BTreeSet<u64>,
}

impl std::fmt::Debug for PlayerStates {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PlayerStates")
    }
}

impl Store {
    fn open(path: &Path) -> rusqlite::Result<Self> {
        let c = Connection::open(path)?;
        c.execute_batch(FAST_MODE)?;
        c.execute_batch("CREATE TABLE IF NOT EXISTS data ( userid INT PRIMARY KEY, state BLOB )")?;
        Ok(Self(Some(Arc::new(Db(Mutex::new(c))))))
    }

    fn c(&self) -> Option<MutexGuard<'_, Connection>> {
        self.0.as_ref().map(|d| d.0.lock().unwrap_or_else(|e| e.into_inner()))
    }
}

fn logged(what: &str, r: rusqlite::Result<usize>) {
    if let Err(e) = r {
        tracing::error!("Error {what} player state: ({e})");
    }
}

impl StateStore for Store {
    /// port: UserPersistance.GetPlayerState
    #[crate::probe::hit]
    fn get_player_state(&self, player_id: u64) -> Option<Vec<u8>> {
        let sql = "SELECT state FROM data WHERE userid = ?1";
        let row = self.c()?.query_row(sql, [sid(player_id)], |r| r.get::<_, Option<Vec<u8>>>(0)).optional();
        row.inspect_err(|e| tracing::error!("Error loading player state: ({e})")).ok()??
    }

    /// port: UserPersistance.SetPlayerState
    #[crate::probe::hit]
    fn set_player_state(&mut self, player_id: u64, state: Vec<u8>) {
        if let Some(c) = self.c() {
            logged("saving", c.execute("INSERT OR REPLACE INTO data ( userid, state ) VALUES ( ?1, ?2 )", params![sid(player_id), state]));
        }
    }

    /// port: UserPersistance.ResetPlayerState
    #[crate::probe::hit]
    fn reset_player_state(&mut self, player_id: u64) {
        if let Some(c) = self.c() {
            logged("resetting", c.execute("DELETE FROM data WHERE userid = ?1", [sid(player_id)]));
        }
    }
}

/// `rsf.playerstates <path|none>`, by default `player.states.289.db` beside the cfg dir; in memory inside a game install.
pub fn init(world: &mut World) {
    let cfg = world.resource::<ServerConfig>();
    let path = match &cfg.player_states {
        Some(p) => p.clone(),
        None => cfg.cfg_dir.as_deref().and_then(Path::parent).map(|root| root.join("player.states.289.db")),
    };
    let Some(path) = crate::config::install::outside(path, "player states") else { return };
    let store = Store::open(&path).map_err(|e| tracing::error!("player states failed to open: {e}")).unwrap_or_default();
    if let Some(mut p) = world.get_resource_mut::<Persist>() {
        p.states.store = store;
    }
}

/// `f` on the user's cached or loaded state.
pub fn with<T>(world: &mut World, userid: u64, f: impl FnOnce(&mut rsf_proto::generated::protobuf::PlayerState) -> T) -> Option<T> {
    let now = f64::from(super::epoch_now(world));
    let mut p = world.get_resource_mut::<Persist>()?;
    let PlayerStates { manager, store, .. } = &mut p.states;
    manager.get(userid, store, now).map(f)
}

/// `f` on the user's state, then `DirtyPlayerState()`.
pub fn change<T>(world: &mut World, userid: u64, f: impl FnOnce(&mut rsf_proto::generated::protobuf::PlayerState) -> T) -> Option<T> {
    let out = with(world, userid, f);
    if let Some(mut p) = world.get_resource_mut::<Persist>() {
        p.states.dirty.insert(userid);
    }
    out
}

/// `playerStateManager.GetCached(userid)`
pub fn cached(world: &World, userid: u64) -> Option<&rsf_proto::generated::protobuf::PlayerState> {
    world.get_resource::<Persist>()?.states.manager.get_cached(userid)
}

/// `playerStateManager.Get(userid)`: `BasePlayer.State`'s first use for a connecting player, or an offline team
/// leader's; later reads find it cached. A replay's pinned missions are a state this save's server already stamped.
pub fn load(world: &mut World, userid: u64) {
    let points = crate::entity::player_pins::take_points(world, userid);
    let pinned = crate::entity::player_pins::cached_missions(world, userid);
    let here = stamp(world);
    with(world, userid, |s| {
        if s.points_of_interest.is_empty() {
            s.points_of_interest = points;
        }
        if s.missions.is_none() && let Some(m) = pinned {
            (s.protocol, s.seed, s.save_created_time) = (here.protocol, here.seed, here.save_created_time);
            s.missions = Some(Box::new(m));
        }
    });
}

/// `GetCached(userID).missions`
pub fn cached_missions(world: &World, userid: u64) -> Option<&Missions> {
    cached(world, userid)?.missions.as_deref()
}

pub fn set_missions(world: &mut World, userid: u64, missions: Missions) {
    change(world, userid, |s| s.missions = Some(Box::new(missions)));
}

fn stamp(world: &World) -> PlayerStateStamp {
    let seed = world.get_resource::<crate::world::WorldInfo>().map_or(0, |w| w.seed);
    let save_created_time = world.get_resource::<Persist>().map_or(0, |p| p.created);
    PlayerStateStamp { protocol: 289, seed, save_created_time }
}

/// EnterGame's `State.IsSaveStale()`: a stale state is stamped as this save's.
pub fn renew_if_stale(world: &mut World, userid: u64) -> bool {
    let here = stamp(world);
    let renewed = with(world, userid, |s| {
        let was = PlayerStateStamp { protocol: s.protocol, seed: s.seed, save_created_time: s.save_created_time };
        let stale = is_save_stale(&was, here.seed, here.save_created_time);
        if stale {
            (s.protocol, s.seed, s.save_created_time) = (here.protocol, here.seed, here.save_created_time);
            s.toast_on_reconnect.clear();
        }
        stale
    });
    renewed.unwrap_or(true)
}

/// port: BasePlayer.SavePlayerState — of every player with a dirty one, before the world's records are written.
#[crate::probe::hit]
pub fn save_player_states(world: &mut World) {
    let here = stamp(world);
    let dirty = world.get_resource_mut::<Persist>().map(|mut p| std::mem::take(&mut p.states.dirty)).unwrap_or_default();
    for userid in dirty {
        with(world, userid, |s| (s.protocol, s.seed, s.save_created_time) = (here.protocol, here.seed, here.save_created_time));
        save(world, userid);
    }
}

/// `playerStateManager.Save(userID)`
pub fn save(world: &mut World, userid: u64) {
    if let Some(mut p) = world.get_resource_mut::<Persist>() {
        let PlayerStates { manager, store, .. } = &mut p.states;
        manager.save(userid, store);
    }
}
