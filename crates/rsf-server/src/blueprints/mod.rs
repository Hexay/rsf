//! What players have learned: vanilla's `UserPersistance` blueprint file (`db`), each player's
//! `PersistantPlayerInfo` over it and `PlayerBlueprints` (`player`); learning a blueprint item
//! (`study`) and making one (`research`).

pub mod db;
pub mod player;
pub mod research;
pub mod study;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::PersistantPlayer;

use crate::config::ServerConfig;
use crate::persist::Persist;

/// Where the blueprint file lives.
#[derive(Debug, Clone, Default)]
pub struct BlueprintConvars {
    /// `rsf.blueprints <path|none>`; default `player.blueprints.18.db` beside the cfg dir
    /// (`server/<identity>/`), in memory without a cfg dir.
    pub db: Option<Option<PathBuf>>,
    /// `rsf.blueprints.seed <db>`: start from a copy of this file, in memory (replays).
    pub seed: Option<PathBuf>,
}

impl BlueprintConvars {
    pub fn owns(key: &str) -> bool {
        matches!(key, "rsf.blueprints" | "rsf.blueprints.seed")
    }

    pub fn set(&mut self, key: &str, value: &str) -> Result<(), String> {
        match key {
            "rsf.blueprints" => self.db = Some((!value.eq_ignore_ascii_case("none")).then(|| value.into())),
            "rsf.blueprints.seed" => self.seed = Some(value.into()),
            _ => return Err(format!("unknown blueprint setting {key}")),
        }
        Ok(())
    }

    /// The file, `None` for memory.
    fn path(&self, cfg_dir: Option<&Path>) -> Option<PathBuf> {
        match &self.db {
            Some(p) => p.clone(),
            None => cfg_dir.and_then(Path::parent).map(|root| root.join("player.blueprints.18.db")),
        }
    }
}

/// In [`Persist`], not a resource of its own: see entity/net_cached.rs.
#[derive(Debug, Clone, Default)]
pub struct State {
    db: Option<Arc<db::Db>>,
    /// `BasePlayer.cachedPersistantPlayer`.
    cached: BTreeMap<Entity, PersistantPlayer>,
    benches: BTreeMap<Entity, Bench>,
}

/// A research table's fields that no save holds.
#[derive(Debug, Clone, Copy, Default)]
struct Bench {
    /// `ResearchTable.user`: the last to open it, until anyone closes it.
    user: Option<Entity>,
    /// `StorageContainer.LastLootedByPlayer`.
    last_looter: Option<Entity>,
    /// `researchFinishedTime`, realtime; `None`: not set in this run.
    finished: Option<f32>,
}

/// port: UserPersistance..ctor — the blueprint file alone; one that won't open (logged) leaves the
/// server without: nothing learned is kept. TODO(exact): `wipeBpsOnProtocol`'s file name (game modes).
#[crate::probe::hit]
pub fn init(world: &mut World) {
    let cfg = world.resource::<ServerConfig>();
    let opened = match (&cfg.blueprints.seed, cfg.blueprints.path(cfg.cfg_dir.as_deref())) {
        (Some(seed), _) => db::Db::memory(Some(seed)),
        (None, Some(path)) => db::Db::open(&path),
        (None, None) => db::Db::memory(None),
    };
    let db = opened.map_err(|e| tracing::error!("player blueprints failed to open: {e}")).ok();
    if let Some(mut p) = world.get_resource_mut::<Persist>() {
        p.blueprints.db = db.map(Arc::new);
    }
}
