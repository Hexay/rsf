//! The simulation: one bevy_ecs `World` plus the schedule clock. No threads, sockets or wall
//! clock in here: the runtime (or a test) hands it the time and the delivered events and takes
//! back the commands, which makes every test a deterministic replay.

mod clock;
pub mod frame_times;
pub mod heartbeat;
mod live;
mod rng;
mod run_step;

pub use clock::{BootClock, RealTimeSkew, SimTime, frame_start_real_time, pin_real_skew, real_skew, real_time, realtime, skew_at, unscaled_time};
use heartbeat::Heartbeat;
pub use rng::{SIM_GAMMA, SimRng};

use std::time::Duration;

use bevy_ecs::prelude::*;

use crate::config::ServerConfig;
use crate::conn::auth::{Auth, AuthProvider};
use crate::conn::replicated::ReplicatedVars;
use crate::conn::{Connections, kick};
use crate::entity::groups::{Groups, SubscriberIndex};
use crate::entity::saved::{self, LoadReport};
use crate::entity::visibility::VisibilityGrid;
use crate::entity::{NetIds, NetIndex, global, inventory_tick, trees};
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
const FRAME: Duration = Duration::from_nanos(1_000_000_000 / SERVER_FPS as u64); // as-ok: a constant

/// The free clock's frame period.
pub fn frame_period(world: &World) -> Duration {
    crate::determinism::frame_step(world, FRAME)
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
    housekeeping: FixedRate,
    pub heartbeat: Heartbeat,
    /// The step the free clock's next frame counts from: the last one that was not only a recorded inventory
    /// run's. Gotcha: counting from those too re-phases every later frame (docs/net/replay/SESSIONS.md § Frame grid).
    free_from: Duration,
    /// The last step's time, a recorded run's included (`SimTime` keeps the last frame's: `run_step`).
    ran_to: Duration,
}

impl Sim {
    pub fn new(mut cfg: ServerConfig, map: WorldInfo, auth: Box<dyn Auth>, mut content: Content) -> Self {
        if let Some(v) = content.truth.build_version.take() {
            cfg.version = v;
        }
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
        world.insert_resource(VisibilityGrid::new(&content.truth.vis_grid));
        let network = FixedRate::new(cfg.network_period(), start);
        world.insert_resource(crate::users::ServerUsers::new(cfg.cfg_dir.clone()));
        let startup = cfg.startup.clone();
        crate::persist::init(&mut world, &cfg, content.save.as_ref());
        crate::probe::install(&mut world, &cfg);
        crate::watch::install(&mut world, &cfg);
        crate::rand::log::install(&mut world, cfg.determ.randlog.as_deref(), cfg.determ.randstack);
        crate::determinism::spawnlog::install(cfg.determ.randlog.as_deref());
        crate::plugins::install(&mut world, &cfg);
        world.insert_resource(cfg);
        world.insert_resource(map);
        crate::occlusion::install(&mut world);
        let mut physics = content.physics.take().unwrap_or_else(Physics::empty);
        physics.server_preprocess(&content.truth.prefabs);
        crate::events::cargo::data::install(&mut world, &physics, &content.truth.pool);
        world.insert_resource(physics);
        if let Some(sav) = &content.save {
            if crate::determinism::start::holds_load(&world.resource::<ServerConfig>().determ, &content.pins) {
                crate::determinism::boot_queue::open(&mut world);
            }
            let report = saved::load(&mut world, sav, &content.truth.prefabs, content.pins.live_save);
            log_load(&report);
            crate::physics::map_entities::release(&mut world);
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
        crate::conn::convar_index::apply_boot(&mut world);
        world.insert_resource(content.truth.missions);
        world.insert_resource(content.truth.usernames);
        world.insert_resource(content.truth.terrain);
        world.insert_resource(content.truth.conversations);
        world.insert_resource(content.truth.vehicle_spawners);
        crate::npc::navbuild::install_requests(&mut world);
        let after_map = crate::entity::map_entities::spawn(&mut world, content.pins.live_save);
        if content.pins.live_save {
            world.remove_resource::<crate::persist::spawn_takes::SpawnTakes>();
        } else if crate::children::restored::inline_pins(&content.pins) {
            crate::persist::spawn_takes::defer(&mut world, after_map);
        } else {
            crate::persist::spawn_takes::apply(&mut world, after_map);
        }
        let mut pins = content.pins;
        let tags = std::mem::take(&mut pins.clocks.draw_tags);
        let draws = crate::rand::Draws::tagged(std::mem::take(&mut pins.draws), &tags);
        let draws = if pins.boot { world.insert_resource(draws); None } else { Some(draws) };
        if let Some(b) = crate::events::bradley::pins::BradleyPins::from_records(std::mem::take(&mut pins.bradley)) {
            world.insert_resource(b);
        }
        world.insert_resource(pins);
        world.insert_resource(content.blocks);
        world.insert_resource(content.building);
        world.init_resource::<crate::building::BuildingManager>();
        world.init_resource::<crate::building::skin::SkinQueue>();
        let tod = world.resource::<crate::config::ServerConfig>().truth.join("tod.json");
        crate::metabolism::sun::load(&mut world, &tod);
        let vending = world.resource::<crate::config::ServerConfig>().truth.join("vending.json");
        crate::deployable::display::vending_defs::load(&mut world, &vending);
        crate::vehicle::shore_drift::load(&mut world, content.layers.as_ref());
        crate::vehicle::conditionals::data::load(&mut world);
        crate::truth::horse::load(&mut world);
        crate::truth::trains::load(&mut world, content.layers.as_ref());
        crate::world::safe_zones::load(&mut world);
        crate::loot::fill::load(&mut world);
        crate::farming::install(&mut world);
        if let Some(path) = world.resource::<crate::config::ServerConfig>().determ.scenario.clone()
            && let Err(e) = crate::scenario::load(&mut world, &path)
        {
            tracing::warn!("scenario: {e}");
        }
        crate::events::load_data(&mut world);
        // before init_restored: its records' ServerInit gives shopkeepers their kits, dwellings their groups
        if let Some(json) = crate::spawn_group::boot_json(&world, content.layers.as_ref()) {
            crate::spawn_group::load_npc_defs(&mut world, &json);
            crate::spawn_group::load(&mut world, &json);
        }
        if let Some(layers) = &content.layers {
            world.insert_resource(layers.clone());
            // SaveRestore.Load's Spawn(): InitShared (the decor scale) precedes each ServerInit (TreeEntity's addition pose)
            crate::populate::apply_restored_scale(&mut world, layers);
        }
        // every world has it: LivestockAnimal's statics hang off it (spawn-less worlds idle); before
        // init_restored, whose loaded animals' ServerInit + Load need them
        world.init_resource::<crate::populate::tick::PopulationTick>();
        crate::npc::brain::load(&mut world);
        crate::lifecycle::init_restored(&mut world);
        crate::events::install(&mut world);
        crate::plugins::boot(&mut world);
        // a server boot (spawn populations loaded) runs `start::install(_free)` next
        let booting = content.spawns.is_some();
        if let (Some(spawns), Some(layers)) = (content.spawns, content.layers) {
            crate::populate::init(&mut world, spawns, layers);
        }
        // After populate: its pins reserve vanilla's uids first.
        crate::npc::spawn::init(&mut world);
        crate::children::link_restored(&mut world);
        crate::gather::tree_addition::link_restored(&mut world);
        crate::entity::child_colliders::add_restored(&mut world);
        crate::children::spawn_for_restored(&mut world);
        if let Some(sav) = &content.save {
            crate::persist::mounted::post_server_load(&mut world, sav);
        }
        crate::deployable::display::post_server_load(&mut world);
        crate::deployable::quarry::post_server_load(&mut world);
        crate::deployable::racks::trough::post_server_load(&mut world);
        crate::deployable::excavator::post_server_load(&mut world);
        crate::deployable::electric::computer::post_server_load(&mut world);
        crate::deployable::electric::cctv_tick::post_server_load(&mut world);
        // brains first: live AI drops the pins of the classes they cover
        crate::animal::brain::init(&mut world);
        crate::npc::brain::init(&mut world);
        crate::animal::puppet::init(&mut world);
        crate::determinism::shift_uids(&mut world, canary);
        // Gotcha: a window's startup drew long before its draws, so it rolls its own; boot pins' above.
        if let Some(d) = draws { world.insert_resource(d) }
        if !booting || !crate::determinism::start::boots_fresh(&world) {
            global::create_if_missing(&mut world);
            if content.save.is_none() {
                crate::io::grid_spawn::create_for_fresh_world(&mut world);
            }
        }
        trees::init_tree_grid(&mut world);
        add_schedules(&mut world);
        crate::base::install(&mut world);
        crate::director::install(&mut world);
        crate::users::cfg::load(&mut world);
        crate::clans::init(&mut world);
        crate::blueprints::init(&mut world);
        crate::persist::player_states::init(&mut world);
        crate::entity::file_storage::init(&mut world);
        crate::notify::server_emoji::find_all(&mut world);
        for line in &startup {
            crate::console::run_server(&mut world, line);
        }
        Self {
            world,
            network,
            housekeeping: FixedRate::new(HOUSEKEEPING_PERIOD, start),
            heartbeat: Heartbeat::new(start),
            free_from: start,
            ran_to: start,
        }
    }

    /// One loop: Inbound always, then Network and Housekeeping if due. Returns the commands.
    pub fn step(&mut self, now: Duration, events: Vec<NetEvent>) -> Vec<NetCommand> {
        self.report_overdue();
        if crate::clocks::grid::split(&self.world, now) {
            return self.split_step(now, events);
        }
        if events.is_empty() && self.only_a_run(now) {
            return self.run_step(now);
        }
        (self.free_from, self.ran_to) = (now, now);
        let grid_dt = crate::clocks::grid::dt_at(&self.world, now);
        let grid_tt = crate::clocks::grid::time_of(&self.world, now).map(|t| t as f32);
        let mut time = self.world.resource_mut::<SimTime>();
        time.grid_tt = grid_tt;
        let since = now.saturating_sub(time.now).as_secs_f32();
        time.set_delta(grid_dt.unwrap_or(since));
        time.now = now;
        time.frame += 1;
        crate::determinism::spawnlog::set_frame(time.frame);
        let _probes = crate::probe::scope(&self.world);
        self.world.resource_mut::<Inbox>().0.extend(events);
        self.heartbeat.follow_pins(&self.world);
        let frame = grid_tt.or_else(|| inventory_tick::recorded_frame(&self.world));
        self.world.insert_resource(crate::item::removes::HeartbeatDue(self.heartbeat.due(now, frame).map(|at| at.as_secs_f32())));
        let housekeeping = self.housekeeping.due(now);
        self.world.run_schedule(Inbound);
        if self.network.due(now) {
            self.world.run_schedule(Network);
        }
        if housekeeping {
            self.world.run_schedule(Housekeeping);
        }
        crate::plugins::frame(&mut self.world);
        crate::probe::trace::flush(&self.world);
        crate::watch::frame(&self.world);
        crate::determinism::spawnlog::flush(&self.world);
        // Gotcha: bevy holds every removed component's entity until this; nothing here reads them.
        self.world.clear_trackers();
        self.world.resource_mut::<Outbox>().take()
    }

    /// A split step on the frame grid (`clocks::grid::split`: a joining member's handshake reply,
    /// stepped on arrival). Gotcha: vanilla ran no frame here, so only the handshake's messages
    /// and auth run, on the last frame's clock (`SimTime` untouched); the frame schedules (brains,
    /// invokes, physics, Network's sends) wait for the next frame, which keeps its whole
    /// `deltaTime` and frame count. Running them re-phased every later timer (gather8-mutate-live
    /// lamb 34445: a sense refresh at 1082.264).
    fn split_step(&mut self, now: Duration, events: Vec<NetEvent>) -> Vec<NetCommand> {
        let t = crate::clocks::vanilla::time(&self.world) + (now - self.world.resource::<SimTime>().now).as_secs_f64();
        tracing::debug!(target: "rsf_server::clocks::grid", "grid: split step at Time.time {t:.6} (no vanilla frame)");
        let _probes = crate::probe::scope(&self.world);
        self.world.resource_mut::<Inbox>().0.extend(events);
        self.world.run_schedule(crate::schedule::Handshake);
        crate::probe::trace::flush(&self.world);
        self.world.resource_mut::<Outbox>().take()
    }

    /// The last step: process `events`, then kick everyone (ServerMgr.Shutdown's "Server
    /// Shutting Down") and `server.save` (the kicked are sleepers by then).
    pub fn shutdown(&mut self, now: Duration, events: Vec<NetEvent>) -> Vec<NetCommand> {
        let mut out = self.step(now, events);
        crate::plugins::shutdown(&mut self.world);
        crate::animal::puppet::log_sends(&self.world);
        crate::physics::log_tree_entities(&self.world);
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
        crate::console::run(&mut self.world, &crate::console::Source::Server, "server.save");
        crate::rand::log::flush(&self.world);
        out.extend(self.world.resource_mut::<Outbox>().take());
        out
    }

    /// The next frame (or a sooner fixed-rate schedule or pinned event); the runtime sleeps until
    /// then or a packet. On a replay's frame grid only vanilla's next frame (`clocks::grid`).
    /// A source whose deadline is at or before a step that already ran did not take its due work
    /// in that frame: it waits for the next frame, as an overdue Invoke runs in vanilla's next
    /// frame. Re-stepping at `now` would add zero-dt frames forever (fix-tapframes r4's puppet).
    /// A hit is a bug in that source; `step` reports it as a validate line, once per frame.
    pub fn next_deadline(&self) -> Duration {
        let time = self.world.resource::<SimTime>();
        if let Some(at) = crate::clocks::grid::next_after(&self.world, time.now) {
            return at;
        }
        let frame = self.free_from + frame_period(&self.world);
        self.deadlines().filter(|&(_, at)| !self.overdue(at)).fold(frame, |next, (_, at)| next.min(at))
    }

    fn deadlines(&self) -> impl Iterator<Item = (&'static str, Duration)> {
        [
            ("network", Some(self.network.next())),
            ("housekeeping", Some(self.housekeeping.next())),
            ("heartbeat", Some(self.heartbeat.next())),
            ("inventory", inventory_tick::next_due(&self.world)),
            ("puppet", crate::animal::puppet::next_due(&self.world)),
            ("weapons", crate::weapons::next_due(&self.world)),
        ]
        .into_iter()
        .filter_map(|(name, at)| Some((name, at?)))
    }

    /// At or before the step that last ran (see [`Sim::next_deadline`]).
    fn overdue(&self, at: Duration) -> bool {
        let time = self.world.resource::<SimTime>();
        time.frame > 0 && at <= self.ran_to
    }

    fn report_overdue(&self) {
        let time = self.world.resource::<SimTime>();
        let last = time.now;
        for (name, at) in self.deadlines().filter(|&(_, at)| time.frame > 0 && at <= last) {
            tracing::debug!(target: "rsf_server::validate", "deadline: {name} due {:.6}s, not after the step at {:.6}s: next frame", at.as_secs_f64(), last.as_secs_f64());
        }
    }

    /// A server-console line (`console::run_server`); what it sends goes out with the next step.
    pub fn console(&mut self, line: &str) -> Option<String> {
        let _probes = crate::probe::scope(&self.world);
        let out = crate::console::run_server(&mut self.world, line);
        crate::probe::trace::flush(&self.world);
        out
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
