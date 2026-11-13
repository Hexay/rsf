//! The simulation: one bevy_ecs `World` plus the schedule clock. No threads, sockets or wall
//! clock in here: the runtime (or a test) hands it the time and the delivered events and takes
//! back the commands, which makes every test a deterministic replay.

use std::time::Duration;

use bevy_ecs::prelude::*;

use crate::config::ServerConfig;
use crate::conn::auth::{Auth, AuthProvider};
use crate::conn::replicated::ReplicatedVars;
use crate::conn::{Connections, kick};
use crate::entity::groups::{Groups, SubscriberIndex};
use crate::entity::saved::{self, LoadReport};
use crate::entity::visibility::VisibilityGrid;
use crate::entity::{NetIds, NetIndex, global, trees};
use crate::net::{Inbox, NetCommand, NetEvent, Outbox};
use crate::physics::Physics;
use crate::schedule::{
    FixedRate, HOUSEKEEPING_PERIOD, Housekeeping, Inbound, Network, add_schedules,
};
use crate::truth::Truth;
use crate::world::WorldInfo;
use crate::world::sav::SavFile;

/// `ConVar.FPS.limit`'s default: vanilla's server frame rate. Per-frame work (invokes, the oven
/// queue, the decay cycle, the inventory invoke) runs on the frame after it is due, as vanilla's.
pub const SERVER_FPS: f32 = 240.0;
const FRAME: Duration = Duration::from_nanos(1_000_000_000 / SERVER_FPS as u64);

/// Time since the sim started, as of the current step.
#[derive(Resource, Debug, Default, Clone, Copy)]
pub struct SimTime {
    pub now: Duration,
    /// `Time.frameCount`: one frame per [`Sim::step`].
    pub frame: u64,
    /// `Time.deltaTime`: seconds since the previous step.
    pub delta: f32,
}

impl SimTime {
    /// `Time.time`-like seconds, what network times and timeouts use.
    pub fn seconds(&self) -> f32 {
        self.now.as_secs_f32()
    }
}

/// How far `realtimeSinceStartup` runs ahead of `Time.time` (the process ran before the first
/// frame, frames capped at `maximumDeltaTime`, a save read mid-frame): the boot clock's, unless a
/// replay pins vanilla's at its save.
#[derive(Resource, Debug, Default, Clone, Copy)]
pub struct RealTimeSkew(pub f32);

/// The clocks the sim starts at (`rsf.clock`, `rsf.realclock`): a replay of a running server's
/// save starts at vanilla's `Time.time` and realtime of that save.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct BootClock {
    pub time: f64,
    pub real: f64,
}

/// `realtimeSinceStartup` at sim time `time`.
pub fn real_time(world: &World, time: f32) -> f32 {
    time + world.get_resource::<RealTimeSkew>().map_or(0.0, |s| s.0)
}

/// `UnityEngine.Random` stand-in: splitmix64 with a fixed seed, so runs replay exactly; one per
/// unpinned draw site (`rand::SimStreams`).
#[derive(Debug, Clone)]
pub struct SimRng(u64);

impl Default for SimRng {
    fn default() -> Self {
        Self(0x5EED_5EED_5EED_5EED)
    }
}

/// SimRng's per-draw state increment.
pub const SIM_GAMMA: u64 = 0x9E37_79B9_7F4A_7C15;

impl SimRng {
    pub fn seeded(seed: u64) -> Self {
        Self(Self::default().0 ^ seed)
    }

    pub fn state(&self) -> u64 {
        self.0
    }

    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(SIM_GAMMA);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// `Random.Range(min, max)` for floats: `[min, max)`.
    pub fn range(&mut self, min: f32, max: f32) -> f32 {
        min + (max - min) * self.value()
    }

    /// `Random.value`: `[0, 1)`.
    pub fn value(&mut self) -> f32 {
        (self.next_u64() >> 40) as f32 / (1u64 << 24) as f32
    }

    /// `Random.Range(int, int)`: `[min, max)`, `min` when the range is empty.
    pub fn range_int(&mut self, min: i32, max: i32) -> i32 {
        if max <= min {
            return min;
        }
        let span = (max - min) as u64;
        min + (self.next_u64() % span) as i32
    }
}

/// What the world starts with besides the map: the game data and an optional vanilla save.
#[derive(Clone, Default)]
pub struct Content {
    pub truth: Truth,
    pub save: Option<SavFile>,
    /// `None`: an empty physics world (tests that never query it).
    pub physics: Option<Physics>,
    /// The map's topology/biome/splat (spawn filters); `None` disables spawn populations.
    pub layers: Option<crate::world::layers::TerrainLayers>,
    /// spawns.json; `None` disables spawn populations.
    pub spawns: Option<crate::truth::spawns::SpawnPopulations>,
    pub pins: crate::gather::pins::SpawnPins,
    /// Socketed prefabs (building.json); empty: nothing links or has stability.
    pub blocks: crate::stability::BlockDefs,
    /// Construction placement data (building.json + placement.json); empty: `DoPlace` finds no
    /// construction.
    pub building: crate::building::BuildingDefs,
}

pub struct Sim {
    world: World,
    network: FixedRate,
    pub(crate) housekeeping: FixedRate,
}

impl Sim {
    pub fn new(cfg: ServerConfig, map: WorldInfo, auth: Box<dyn Auth>, content: Content) -> Self {
        let mut world = World::new();
        let canary = cfg.determ.canary;
        crate::determinism::pad(&mut world, canary);
        let start = Duration::from_secs_f64(cfg.clock.time.max(0.0));
        world.insert_resource(SimTime { now: start, ..Default::default() });
        if cfg.clock.real != 0.0 {
            world.insert_resource(RealTimeSkew((cfg.clock.real - cfg.clock.time) as f32));
        }
        world.insert_resource(crate::rand::SimStreams::default());
        world.insert_resource(Inbox::default());
        world.insert_resource(Outbox::default());
        world.insert_resource(Connections::default());
        world.insert_resource(AuthProvider::new(auth));
        world.insert_resource(ReplicatedVars::new(&cfg));
        world.insert_resource(NetIds::default());
        world.insert_resource(NetIndex::default());
        world.insert_resource(Groups::default());
        world.insert_resource(SubscriberIndex::default());
        world.insert_resource(VisibilityGrid::vanilla());
        let network = FixedRate::new(cfg.network_period(), start);
        world.insert_resource(crate::users::ServerUsers::new(cfg.cfg_dir.clone()));
        let startup = cfg.startup.clone();
        crate::persist::init(&mut world, &cfg, content.save.as_ref());
        crate::probe::install(&mut world, &cfg);
        crate::rand::log::install(&mut world, cfg.determ.randlog.as_deref(), cfg.determ.randstack);
        crate::determinism::spawnlog::install(cfg.determ.randlog.as_deref());
        crate::plugins::install(&mut world, &cfg);
        world.insert_resource(cfg);
        world.insert_resource(map);
        crate::occlusion::install(&mut world);
        world.insert_resource(content.physics.clone().unwrap_or_else(Physics::empty));
        if let Some(sav) = &content.save {
            let report = saved::load(&mut world, sav, &content.truth.prefabs);
            log_load(&report);
            world.insert_resource(report);
        }
        world.insert_resource(content.truth.items);
        world.insert_resource(content.truth.prefabs);
        world.insert_resource(content.truth.protection);
        world.insert_resource(content.truth.pool);
        world.insert_resource(content.truth.effects);
        world.insert_resource(content.truth.loot);
        world.insert_resource(content.truth.blueprints);
        world.insert_resource(content.truth.decay);
        world.insert_resource(content.truth.children);
        world.insert_resource(content.truth.convars);
        world.insert_resource(content.truth.missions);
        world.insert_resource(content.truth.usernames);
        world.insert_resource(content.truth.terrain);
        crate::entity::map_entities::spawn(&mut world, content.pins.live_save);
        let mut pins = content.pins;
        let tags = std::mem::take(&mut pins.clocks.draw_tags);
        let draws = crate::rand::Draws::tagged(std::mem::take(&mut pins.draws), &tags);
        world.insert_resource(pins);
        world.insert_resource(content.blocks);
        world.insert_resource(content.building);
        world.init_resource::<crate::building::BuildingManager>();
        world.init_resource::<crate::building::skin::SkinQueue>();
        let tod = world.resource::<crate::config::ServerConfig>().truth.join("tod.json");
        crate::metabolism::sun::load(&mut world, &tod);
        let vending = world.resource::<crate::config::ServerConfig>().truth.join("vending.json");
        crate::deployable::display::vending_defs::load(&mut world, &vending);
        crate::loot::fill::load(&mut world);
        crate::farming::install(&mut world);
        if let Some(path) = world.resource::<crate::config::ServerConfig>().determ.scenario.clone()
            && let Err(e) = crate::scenario::load(&mut world, &path)
        {
            tracing::warn!("scenario: {e}");
        }
        crate::lifecycle::init_restored(&mut world);
        if let Some(layers) = &content.layers {
            world.insert_resource(layers.clone());
        }
        crate::events::install(&mut world);
        if let Some(layers) = &content.layers {
            crate::populate::apply_restored_scale(&mut world, layers);
        }
        if let (Some(spawns), Some(layers)) = (content.spawns, content.layers) {
            crate::populate::init(&mut world, spawns, layers, content.save.is_some());
        }
        // After populate: its pins reserve vanilla's uids first.
        crate::npc::spawn::init(&mut world);
        crate::children::link_restored(&mut world);
        crate::spawn_group::load_npc_defs(&mut world);
        crate::children::spawn_for_restored(&mut world);
        crate::deployable::display::post_server_load(&mut world);
        crate::deployable::quarry::post_server_load(&mut world);
        // brains first: live AI drops the pins of the classes they cover
        crate::animal::brain::init(&mut world);
        crate::npc::brain::init(&mut world);
        crate::animal::puppet::init(&mut world);
        crate::determinism::shift_uids(&mut world, canary);
        // Gotcha: vanilla's draws are the window's; what startup places (restored entities,
        // pinned ones vanilla had before the window) drew long before, so it rolls its own.
        world.insert_resource(draws);
        global::create_if_missing(&mut world);
        if content.save.is_none() {
            crate::io::grid_spawn::create_for_fresh_world(&mut world);
        }
        trees::init_tree_grid(&mut world);
        add_schedules(&mut world);
        crate::base::install(&mut world);
        crate::director::install(&mut world);
        crate::users::cfg::load(&mut world);
        crate::clans::init(&mut world);
        for line in &startup {
            crate::console::run_server(&mut world, line);
        }
        Self {
            world,
            network,
            housekeeping: FixedRate::new(HOUSEKEEPING_PERIOD, start),
        }
    }

    /// One loop: Inbound always, then Network and Housekeeping if due. Returns the commands.
    pub fn step(&mut self, now: Duration, events: Vec<NetEvent>) -> Vec<NetCommand> {
        let grid_dt = crate::clocks::grid::dt_at(&self.world, now);
        let mut time = self.world.resource_mut::<SimTime>();
        time.delta = grid_dt.unwrap_or_else(|| now.saturating_sub(time.now).as_secs_f32());
        time.now = now;
        time.frame += 1;
        crate::determinism::spawnlog::set_frame(time.frame);
        let _probes = crate::probe::scope(&self.world);
        self.world.resource_mut::<Inbox>().0.extend(events);
        let housekeeping = self.housekeeping.due(now);
        self.world.insert_resource(crate::item::removes::HeartbeatDue(housekeeping));
        self.world.run_schedule(Inbound);
        if self.network.due(now) {
            self.world.run_schedule(Network);
        }
        if housekeeping {
            self.world.run_schedule(Housekeeping);
        }
        crate::plugins::frame(&mut self.world);
        crate::determinism::spawnlog::flush(&self.world);
        self.world.resource_mut::<Outbox>().take()
    }

    /// The last step: process `events`, then kick everyone (ServerMgr.Shutdown's "Server
    /// Shutting Down") and `server.save` (the kicked are sleepers by then).
    pub fn shutdown(&mut self, now: Duration, events: Vec<NetEvent>) -> Vec<NetCommand> {
        let mut out = self.step(now, events);
        crate::plugins::shutdown(&mut self.world);
        let mut conns: Vec<_> = self
            .world
            .resource::<Connections>()
            .0
            .keys()
            .copied()
            .collect();
        conns.sort();
        for conn in conns {
            kick(&mut self.world, conn, "Server Shutting Down");
        }
        crate::persist::save_now(&mut self.world);
        crate::rand::log::flush(&self.world);
        out.extend(self.world.resource_mut::<Outbox>().take());
        out
    }

    /// The next frame (or a sooner fixed-rate schedule or pinned event); the runtime sleeps until
    /// then or a packet. On a replay's frame grid only vanilla's next frame (`clocks::grid`).
    pub fn next_deadline(&self) -> Duration {
        if let Some(at) = crate::clocks::grid::next_after(&self.world, self.world.resource::<SimTime>().now) {
            return at;
        }
        let pinned = crate::animal::puppet::next_due(&self.world).unwrap_or(Duration::MAX);
        let weapons = crate::weapons::next_due(&self.world).unwrap_or(Duration::MAX);
        let frame = self.world.resource::<SimTime>().now + crate::determinism::frame_step(&self.world, FRAME);
        self.network.next().min(self.housekeeping.next()).min(pinned).min(weapons).min(frame)
    }

    /// A server-console line (`console::run_server`); what it sends goes out with the next step.
    pub fn console(&mut self, line: &str) -> Option<String> {
        let _probes = crate::probe::scope(&self.world);
        crate::console::run_server(&mut self.world, line)
    }

    pub fn world(&self) -> &World {
        &self.world
    }

    pub fn world_mut(&mut self) -> &mut World {
        &mut self.world
    }
}

fn log_load(r: &LoadReport) {
    tracing::info!(
        "save: {} entities restored, {} deferred, {} unknown prefabs, {} duplicate uids",
        r.total_spawned(),
        r.total_deferred(),
        r.unknown_prefab,
        r.duplicate_uid
    );
    for (t, (n, why)) in &r.deferred {
        tracing::info!("save: deferred {n} × {t} ({why})");
    }
}
