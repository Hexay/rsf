//! Server occlusion (`ServerOcclusion` + the `BasePlayer.Occlusion*` pass): players far apart
//! whose sub-grid line of sight is blocked are not networked to each other — see
//! docs/server/OCCLUSION.md.

pub mod convars;
pub mod grid;
mod pairs;
pub mod seed;
pub(crate) mod send;
pub mod trace;

use std::collections::{HashMap, HashSet, VecDeque};

use bevy_ecs::prelude::*;

pub use convars::OcclusionConvars;
use grid::{Cell, Grid};
pub use pairs::update;

use crate::config::ServerConfig;
use crate::entity::Networkable;
use crate::entity::player::Player;
use crate::net::ConnId;
use crate::world::WorldInfo;

/// `ServerOcclusion.OcclusionPollRate`: a pair seen this recently is not re-tested.
pub const POLL_RATE: f32 = 2.0;
/// `ServerOcclusion.MinOcclusionDistance`, in sub-grid cells (Manhattan: 2 m each).
pub const MIN_DISTANCE: i32 = 25;
/// `PlayerEyes.EyeOffset.y`.
const EYE_OFFSET: f32 = 1.5;
/// `ServerOcclusion.OcclusionCache`'s capacity (a FIFO `LimitDictionary`).
const LOS_CACHE: usize = 32768;

#[derive(Resource, Debug)]
pub struct Occlusion {
    pub convars: OcclusionConvars,
    pub grid: Grid,
    /// `BasePlayer.OcclusionFrameCache`: (from, to) net ids visible this frame.
    frame: HashSet<(u64, u64)>,
    /// `BasePlayer.unoccludedSubscribers` by player net id: who gets its positions.
    unoccluded: HashMap<u64, Vec<ConnId>>,
    los: HashMap<(i32, i32), bool>,
    los_order: VecDeque<(i32, i32)>,
}

impl Occlusion {
    pub fn new(convars: OcclusionConvars, grid: Grid) -> Self {
        Self {
            convars,
            grid,
            frame: HashSet::new(),
            unoccluded: HashMap::new(),
            los: HashMap::new(),
            los_order: VecDeque::new(),
        }
    }

    /// The connections a connected player's positions go to, when occlusion decides them.
    pub fn unoccluded(&self, id: u64) -> Option<&[ConnId]> {
        if !self.convars.enabled {
            return None;
        }
        Some(self.unoccluded.get(&id).map_or(&[], Vec::as_slice))
    }

    /// `Pool.FreeUnmanaged(ref unoccludedSubscribers)`: the player's list is gone (null).
    pub fn free_unoccluded(&mut self, id: u64) {
        self.unoccluded.remove(&id);
    }

    pub fn set_grid(&mut self, grid: Grid) {
        self.grid = grid;
        self.los.clear();
        self.los_order.clear();
    }

    /// port: ServerOcclusion.GetCachedVisibility (unordered key, first wins)
    /// port: ServerOcclusion.CacheVisibility
    #[crate::probe::hit]
    fn cached_los(&mut self, a: Cell, b: Cell, compute: impl FnOnce(&Grid) -> bool) -> bool {
        let (ia, ib) = (self.grid.index(a), self.grid.index(b));
        let key = (ia.min(ib), ia.max(ib));
        if self.convars.caching
            && let Some(&v) = self.los.get(&key)
        {
            return v;
        }
        let visible = compute(&self.grid);
        if self.convars.caching {
            if self.los.len() == LOS_CACHE
                && let Some(old) = self.los_order.pop_front()
            {
                self.los.remove(&old);
            }
            self.los.insert(key, visible);
            self.los_order.push_back(key);
        }
        visible
    }
}

/// A player's occlusion state: `BasePlayer.SubGrid` and `lastPlayerVisibility`.
#[derive(Component, Debug, Default)]
pub struct OcclusionState {
    /// `None` = vanilla's `default(SubGrid)`: outside the grid.
    pub sub: Option<Cell>,
    /// Other player's net id → when this player last saw it (sim seconds).
    pub last_seen: HashMap<u64, f32>,
    /// `occlusionGroup` (net ids) at the last pass, which ran for `conn`.
    group: HashSet<u64>,
    conn: Option<ConnId>,
}

/// port: ServerOcclusion.SetupGrid — the grid `rsf.occlusion` names; a missing file leaves
/// nothing blocked (vanilla would generate one; we cannot: rock colliders carry no tags).
#[crate::probe::hit]
pub fn install(world: &mut World) {
    let (convars, map) = {
        let cfg = world.resource::<ServerConfig>();
        (cfg.occlusion.clone(), cfg.map.clone())
    };
    let size = world.resource::<WorldInfo>().size;
    let mut grid = Grid::empty(size);
    if convars.enabled
        && let Some(path) = convars.grid_path(&map)
    {
        match std::fs::read(&path).map_err(|e| e.to_string()).and_then(|b| Grid::read(size, &b)) {
            Ok(g) => {
                tracing::info!(
                    "occlusion: {} — {} blocked sub-grid cells",
                    path.display(),
                    g.blocked_count()
                );
                grid = g;
            }
            Err(e) => tracing::warn!(
                "occlusion: {}: {e} — nothing blocked (tools/occlusion-grid.ps1 writes it)",
                path.display()
            ),
        }
    }
    world.insert_resource(Occlusion::new(convars, grid));
}

/// port: BasePlayer.SupportsServerOcclusion — not a bot (`userID < 10000000`); NPC players are
/// not simulated.
#[crate::probe::hit]
pub fn supports(p: &Player) -> bool {
    p.userid >= 10_000_000
}

/// port: BasePlayer.OcclusionGetCachedVisibility — `(this, ent)` net ids in this frame's cache.
#[crate::probe::hit]
pub fn cached_visibility(world: &World, this: u64, ent: u64) -> bool {
    world.get_resource::<Occlusion>().is_some_and(|o| o.frame.contains(&(this, ent)))
}

/// [`player_network_to`] for a player `target`; a held entity asks for its owner
/// (BaseEntity.ShouldNetworkTo's inherit); any other entity passes.
pub fn network_to(world: &World, target: Entity, viewer: Entity) -> bool {
    let target = crate::entity::held::owner_player(world, target).unwrap_or(target);
    world.get::<Player>(target).is_none() || player_network_to(world, target, viewer)
}

/// port: BasePlayer.ShouldNetworkTo's occlusion half (OcclusionGetCachedVisibility).
#[crate::probe::hit]
pub fn player_network_to(world: &World, target: Entity, viewer: Entity) -> bool {
    if target == viewer {
        return true;
    }
    let Some(occl) = world.get_resource::<Occlusion>() else {
        return true;
    };
    let (Some(t), Some(v)) = (world.get::<Player>(target), world.get::<Player>(viewer)) else {
        return true;
    };
    if !occl.convars.enabled || !supports(t) || !supports(v) {
        return true;
    }
    let id = |e| world.get::<Networkable>(e).map_or(0, |n| n.id.0);
    occl.frame.contains(&(id(target), id(viewer)))
}
