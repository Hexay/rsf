//! What players have learned: vanilla's `UserPersistance` blueprint file (`db`), each player's
//! `PersistantPlayerInfo` over it and `PlayerBlueprints` (`player`); learning a blueprint item
//! (`study`), making one (`research`, `experiment`) and buying from the workbench (`tech_tree`).

pub mod db;
pub mod experiment;
pub mod player;
pub mod research;
pub mod study;
pub mod tech_tree;
pub mod vector;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::PersistantPlayer;

use crate::config::ServerConfig;
use crate::persist::Persist;

/// Where the blueprint file lives, and what learning costs.
#[derive(Debug, Clone)]
pub struct BlueprintConvars {
    /// `server.defaultBlueprintResearchCost`.
    pub default_cost: i32,
    /// `server.workbenchTaxRate1`..`3`.
    pub tax_rates: [f32; 3],
    /// `rsf.blueprints <path|none>`; default `player.blueprints.18.db` beside the cfg dir
    /// (`server/<identity>/`), in memory without a cfg dir.
    pub db: Option<Option<PathBuf>>,
    /// `rsf.blueprints.seed <db>`: start from a copy of this file, in memory (replays).
    pub seed: Option<PathBuf>,
}

impl Default for BlueprintConvars {
    fn default() -> Self {
        Self { default_cost: 10, tax_rates: [0.0; 3], db: None, seed: None }
    }
}

impl BlueprintConvars {
    pub fn owns(key: &str) -> bool {
        key.starts_with("server.workbenchtaxrate")
            || matches!(key, "rsf.blueprints" | "rsf.blueprints.seed" | "server.defaultblueprintresearchcost")
    }

    /// port: ConVar.Server.GetTaxRateForWorkbenchUnlock
    #[crate::probe::hit]
    pub fn tax_rate(&self, level: i32) -> f32 {
        let rate = usize::try_from(level).ok().and_then(|l| self.tax_rates.get(l));
        rate.map_or(0.0, |r| r.clamp(0.0, 100.0))
    }

    pub fn set(&mut self, key: &str, value: &str) -> Result<(), String> {
        let rate = |v: &str| v.parse().map_err(|e| format!("{key}: {e}"));
        match key {
            "server.workbenchtaxrate1" => self.tax_rates[0] = rate(value)?,
            "server.workbenchtaxrate2" => self.tax_rates[1] = rate(value)?,
            "server.workbenchtaxrate3" => self.tax_rates[2] = rate(value)?,
            "server.defaultblueprintresearchcost" => self.default_cost = value.parse().map_err(|e| format!("{key}: {e}"))?,
            "rsf.blueprints" => self.db = Some((!value.eq_ignore_ascii_case("none")).then(|| value.into())),
            "rsf.blueprints.seed" => self.seed = Some(value.into()),
            _ => return Err(format!("unknown blueprint setting {key}")),
        }
        Ok(())
    }

    /// The file, `None` for memory.
    fn path(&self, cfg_dir: Option<&Path>) -> Option<PathBuf> {
        let path = match &self.db {
            Some(p) => p.clone(),
            None => cfg_dir.and_then(Path::parent).map(|root| root.join("player.blueprints.18.db")),
        };
        crate::config::install::outside(path, "blueprints")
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

fn bench(world: &World, e: Entity) -> Option<&Bench> {
    world.get_resource::<Persist>()?.blueprints.benches.get(&e)
}

fn edit_bench(world: &mut World, e: Entity, f: impl FnOnce(&mut Bench)) {
    if let Some(mut p) = world.get_resource_mut::<Persist>() {
        f(p.blueprints.benches.entry(e).or_default());
    }
}

/// A `MixingTable`'s fields.
#[derive(Debug, Clone, Copy, Default)]
pub struct Mix {
    pub times: crate::deployable::small::saves_port::MixingTable,
    /// `currentRecipe`: its index in `Recipes.AllRecipes`.
    pub recipe: Option<usize>,
    /// `currentQuantity`.
    pub quantity: i32,
    /// `MixStartingPlayer`.
    pub starter: Option<Entity>,
}

pub fn mix(world: &World, e: Entity) -> Option<Mix> {
    bench(world, e)?.mix
}

pub fn edit_mix(world: &mut World, e: Entity, mix: Mix) {
    edit_bench(world, e, |b| b.mix = Some(mix));
}

/// `RepairBench.nextSkinChangeAudioTime`.
pub fn next_skin_audio(world: &World, e: Entity) -> f32 {
    bench(world, e).map_or(0.0, |b| b.next_skin_audio)
}

pub fn set_next_skin_audio(world: &mut World, e: Entity, at: f32) {
    edit_bench(world, e, |b| b.next_skin_audio = at);
}

/// A `Recycler`'s fields.
#[derive(Debug, Clone, Copy, Default)]
pub struct Recycling {
    /// `lastFetchedEfficiency` and the tick's repeat rate, as it was switched on.
    pub efficiency: f32,
    pub duration: f32,
    pub scrap_remainder: f32,
}

pub fn recycling(world: &World, e: Entity) -> Recycling {
    bench(world, e).map_or_else(Default::default, |b| b.recycling)
}

pub fn edit_recycling(world: &mut World, e: Entity, f: impl FnOnce(&mut Recycling)) {
    edit_bench(world, e, |b| f(&mut b.recycling));
}

/// `StorageContainer.LastLootedByPlayer` of a research table or recycler, while that player exists.
pub fn last_looter(world: &World, e: Entity) -> Option<Entity> {
    bench(world, e)?.last_looter.filter(|&p| world.get_entity(p).is_ok())
}

pub fn set_last_looter(world: &mut World, e: Entity, player: Option<Entity>) {
    edit_bench(world, e, |b| b.last_looter = player);
}

/// The fields of a bench that no save holds.
#[derive(Debug, Clone, Copy, Default)]
struct Bench {
    /// `None`: as saved.
    mix: Option<Mix>,
    recycling: Recycling,
    next_skin_audio: f32,
    /// `Workbench.pendingBlueprint`.
    pending: Option<i32>,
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
