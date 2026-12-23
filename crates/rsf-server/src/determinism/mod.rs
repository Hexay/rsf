//! Determinism tooling: the draw log (`rsf.randlog`, `rand::log`) and order canaries
//! (`rsf.canary`). A canary changes only what a correct port can't depend on: archetype and
//! resource ids (bevy's query order follows them), which entity index a spawn gets, and the
//! base of ours' fresh net ids (the replay remaps those). A replay whose numbers move under one
//! depends on such an order (`replay regress run --canary`; docs/net/replay/STREAMS.md § Order canaries).

pub mod boot_queue;
pub mod census;
mod census_chain;
mod census_label;
mod census_rand;
pub mod census_pairs;
pub mod det_ids;
pub mod important;
pub mod invoke_dump;
pub mod input;
pub(crate) mod place;
pub mod spawnlog;
pub mod start;
pub mod start_list;

use std::path::PathBuf;
use std::time::Duration;

use bevy_ecs::prelude::*;

use crate::entity::NetIds;

/// `rsf.randlog <path>`, `rsf.randstack <frames>`, `rsf.canary <k=v,…>`, `rsf.lockstep <dt>`,
/// `rsf.detseed <n>`, `rsf.detfill <det run dir>`, `rsf.detinput <det-input.bin>`,
/// `rsf.detids <det run dir>`.
#[derive(Debug, Clone, Default)]
pub struct DetermConvars {
    pub randlog: Option<PathBuf>,
    pub randstack: usize,
    pub canary: Canary,
    /// Seconds per frame (0 = off), tools/tap's RSF_DETERMINISM frame clock: see [`Lockstep`].
    pub lockstep: f64,
    /// `rsf.scenario <file>` (`crate::scenario`).
    pub scenario: Option<PathBuf>,
    /// Lockstep's `Random.InitState` seed (tools/tap DET_SEED; default 1).
    pub seed: Option<i32>,
    /// Lockstep: vanilla's census to fill the shared stream from (`rand::shared`).
    pub fill: Option<PathBuf>,
    /// Lockstep: a det run's recorded client input to feed ([`input`]).
    pub input: Option<PathBuf>,
    /// Lockstep: a det run whose start-frame uid ours' net ids continue from ([`start`]).
    pub ids: Option<PathBuf>,
    /// Lockstep: `rsf.fillcheck <det-fill.jsonl>[,<out.tsv>]` (`populate::fillcheck`).
    pub fillcheck: Option<PathBuf>,
    /// `rsf.framegrid 1`: a replayed window steps on vanilla's recorded frames (`clocks::grid`).
    pub frame_grid: bool,
    /// `rsf.detinvokes <file>` (+ `rsf.detinvokes.all 1`): see [`invoke_dump`].
    pub invokes: Option<PathBuf>,
    pub invokes_all: bool,
    /// Set by `runtime`, no convar: [`start::install_free`] follows the load.
    pub start_follows: bool,
}

impl DetermConvars {
    pub fn owns(k: &str) -> bool {
        matches!(k, "rsf.randlog" | "rsf.randstack" | "rsf.canary" | "rsf.lockstep" | "rsf.scenario" | "rsf.detseed" | "rsf.detfill" | "rsf.detinput" | "rsf.detids" | "rsf.fillcheck" | "rsf.framegrid" | "rsf.detinvokes" | "rsf.detinvokes.all")
    }

    pub fn set(&mut self, k: &str, v: &str) -> Result<(), String> {
        match k {
            "rsf.randlog" => self.randlog = Some(v.into()),
            "rsf.scenario" => self.scenario = Some(v.into()),
            "rsf.randstack" => self.randstack = v.parse().map_err(|e| format!("{e}"))?,
            "rsf.lockstep" => self.lockstep = v.parse().map_err(|e| format!("{e}"))?,
            "rsf.detseed" => self.seed = Some(v.parse().map_err(|e| format!("{e}"))?),
            "rsf.detfill" => self.fill = Some(v.into()),
            "rsf.detinput" => self.input = Some(v.into()),
            "rsf.detids" => self.ids = Some(v.into()),
            "rsf.fillcheck" => self.fillcheck = Some(v.into()),
            "rsf.framegrid" => self.frame_grid = crate::config::parse_bool(v).ok_or(format!("rsf.framegrid: {v}"))?,
            "rsf.detinvokes" => self.invokes = Some(v.into()),
            "rsf.detinvokes.all" => self.invokes_all = crate::config::parse_bool(v).ok_or(format!("rsf.detinvokes.all: {v}"))?,
            _ => self.canary = Canary::parse(v)?,
        }
        Ok(())
    }
}

/// `rsf.lockstep <dt>` (vanilla's det mode uses 1/32): one sim frame per `dt` of sim time, the
/// frame's inputs batched at its start, `Time.time` 0 and realtime [`LOCKSTEP_REALTIME`] at boot,
/// the epoch 2026-01-01 + realtime — tools/tap DetClock's clocks
/// (research/determinism-spike.md § Ours).
#[derive(Resource, Debug, Clone, Copy)]
pub struct Lockstep(pub Duration);

/// DetClock.Boot: realtime at the start frame.
pub const LOCKSTEP_REALTIME: f64 = 3600.0;
/// DetClock's epoch, 2026-01-01T00:00:00Z.
const LOCKSTEP_EPOCH: f64 = 1_767_225_600.0;

/// The lockstep clocks, unless set explicitly; `None` when lockstep is off.
pub fn lockstep_defaults(cfg: &mut crate::ServerConfig) -> Option<Lockstep> {
    if cfg.determ.lockstep <= 0.0 {
        return None;
    }
    if cfg.clock.real == 0.0 {
        cfg.clock.real = cfg.clock.time + LOCKSTEP_REALTIME;
    }
    // `persist::init` takes `rsf.epoch` at sim second `clock.time`; lockstep's clocks count from 0
    cfg.epoch.get_or_insert(LOCKSTEP_EPOCH + LOCKSTEP_REALTIME + cfg.clock.time);
    Some(Lockstep(Duration::from_secs_f64(cfg.determ.lockstep)))
}

/// Det mode's wall-clock budgets are unlimited: tools/tap DetMode pins Stopwatch elapsed at 0 and
/// realtime within a frame, and forces every ObjectWorkQueue/PersistentObjectWorkQueue budget to ∞
/// (out/det/handover.md, item 4). Under `rsf.lockstep` ours runs each budgeted loop to completion.
pub fn unbudgeted(world: &World) -> bool {
    world.get_resource::<crate::ServerConfig>().is_some_and(|c| c.determ.lockstep > 0.0)
}

/// `rsf.lockstep` is set (det, scenario and soak runs), not a free-clock world that also has a handler.
pub fn lockstep_on(world: &World) -> bool {
    world.get_resource::<crate::ServerConfig>().is_some_and(|c| c.determ.lockstep > 0.0)
}

/// The one det-run marker: `rsf.detseed`, set only by `replay det run` (lockstep alone is also scenario
/// and soak runs). A det run boots like vanilla's det run, so its boot draws are pinned from vanilla's.
pub fn det(world: &World) -> bool {
    world.get_resource::<crate::ServerConfig>().is_some_and(|c| c.determ.seed.is_some())
}

/// The sim's frame step: `rsf.lockstep`'s, else `default`.
pub fn frame_step(world: &World, default: Duration) -> Duration {
    world.get_resource::<Lockstep>().map_or(default, |l| l.0)
}

/// `archetypes=N` (≤ 63 throwaway archetypes before any real one), `resources=N` (≤ 8
/// throwaway resources first), `entities=N` (N indices freed before the first real spawn, so
/// the first spawns get them in reverse), `uidbase=K` (ours' fresh net ids start K later).
/// Gotcha: bevy 0.20 buffers up to 128 freed indices locally before `alloc` can reuse them; a
/// `free_many` of more goes straight to the shared list, so `entities` + `archetypes` ≤ 128
/// reuses nothing.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Canary {
    pub archetypes: u32,
    pub resources: u32,
    pub entities: u32,
    pub uidbase: u64,
}

impl Canary {
    pub fn parse(s: &str) -> Result<Self, String> {
        let mut c = Self::default();
        for kv in s.split(',').map(str::trim).filter(|kv| !kv.is_empty()) {
            let (k, v) = kv.split_once('=').ok_or(format!("canary: want k=v, got {kv}"))?;
            let n: u64 = v.parse().map_err(|e| format!("canary {k}: {e}"))?;
            match k {
                "archetypes" => c.archetypes = n.min(63) as u32,
                "resources" => c.resources = n.min(8) as u32,
                "entities" => c.entities = n as u32,
                "uidbase" => c.uidbase = n,
                _ => return Err(format!("canary: unknown {k}")),
            }
        }
        Ok(c)
    }

    pub fn is_off(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Component)]
struct Pad<const I: u8>;

#[derive(Resource)]
struct PadRes<const I: u8>;

/// The id-shifting half of `c`, on a fresh world: before anything else is inserted.
pub fn pad(world: &mut World, c: Canary) {
    if c.is_off() {
        return;
    }
    tracing::warn!("canary: {c:?} (order-dependence check, not a normal run)");
    macro_rules! res_pad {
        ($($i:literal)*) => { $( if $i < c.resources { world.insert_resource(PadRes::<$i>); } )* };
    }
    res_pad!(0 1 2 3 4 5 6 7);
    let mut spawned: Vec<Entity> = (1..=c.archetypes as u8).map(|mask| spawn_combo(world, mask)).collect();
    spawned.extend((0..c.entities).map(|_| world.spawn_empty().id()));
    // bevy reuses a freed batch first to last: descending makes the first spawns run backwards.
    spawned.sort_by(|a, b| b.cmp(a));
    let freed: Vec<Entity> = spawned.into_iter().filter_map(|e| world.despawn_no_free(e)).collect();
    world.entity_allocator_mut().free_many(&freed);
}

/// One entity with the `Pad<i>` set whose bits are `mask` (one archetype per mask).
fn spawn_combo(world: &mut World, mask: u8) -> Entity {
    let mut e = world.spawn_empty();
    macro_rules! bit {
        ($($i:literal)*) => { $( if mask & (1 << $i) != 0 { e.insert(Pad::<$i>); } )* };
    }
    bit!(0 1 2 3 4 5);
    e.id()
}

/// The net-id half of `c`, after startup has registered and reserved vanilla's ids.
pub fn shift_uids(world: &mut World, c: Canary) {
    if c.uidbase > 0 {
        world.resource_mut::<NetIds>().skip(c.uidbase);
    }
}
