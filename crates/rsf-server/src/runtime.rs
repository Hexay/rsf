//! Threads and channels: a net thread (tokio current-thread runtime running the RakNet driver)
//! and a sim thread (the synchronous loop around [`Sim`]). Net → sim is a std channel the sim
//! blocks on until its next frame; sim → net is a tokio channel, sent without blocking.

use std::io;
use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread::{self, JoinHandle};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};
use tokio::sync::oneshot;

use crate::conn::auth::Auth;
use crate::net::capture::Capture;
use crate::net::query::{QueryInfo, Responder};
use crate::net::{NetCommand, NetEvent, driver};
use crate::sim::Content;
use crate::{Error, ServerConfig, Sim, world};

mod preload;
pub mod sim_thread;

pub(crate) use preload::joined;
pub use preload::{preload, read_ahead};

/// Logged once the server is up and its stop signals are handled.
pub const STOP_HINT: &str = "running; Ctrl+C or SIGTERM saves and stops";

enum SimInput {
    Net(NetEvent),
    /// A server-console line (`console::stdin`).
    Console(String),
    /// A WebRCON command (`rcon::listener`).
    Rcon(crate::rcon::Command),
    Shutdown,
}

/// A started server; [`RunningServer::shutdown`] stops it gracefully.
pub struct RunningServer {
    local_addr: SocketAddr,
    rcon_addr: Option<SocketAddr>,
    input: Sender<SimInput>,
    sim: JoinHandle<()>,
    net: JoinHandle<io::Result<()>>,
}

impl RunningServer {
    /// Loads the map, binds, and starts both threads.
    pub fn spawn(mut cfg: ServerConfig, auth: Box<dyn Auth>) -> Result<Self, Error> {
        let lockstep = crate::determinism::lockstep_defaults(&mut cfg);
        cfg.determ.start_follows = true;
        let determ = cfg.determ.clone();
        read_ahead(&cfg);
        let (map, content, combat) = load_world(&cfg)?;
        let (input, input_rx) = mpsc::channel::<SimInput>();
        let (cmd_tx, cmd_rx) = unbounded_channel::<NetCommand>();
        let (ready_tx, ready_rx) = oneshot::channel();
        let deliver = input.clone();
        let bind = cfg.bind;
        let capture = match &cfg.capture {
            Some(p) => {
                tracing::info!("capturing packets to {}", p.display());
                Some(Capture::create(p).map_err(|e| format!("{}: {e}", p.display()))?)
            }
            None => None,
        };
        let query = cfg.query.then(|| {
            Responder::new(QueryInfo {
                name: cfg.hostname.clone(),
                map: cfg.level.clone(),
                game_port: cfg.bind.port(),
                max_players: cfg.max_players,
                born: unix_now(),
            })
        });
        let extras = driver::Extras {
            capture,
            query,
            query_port: cfg.query_port,
        };
        let rcon_input = input.clone();
        let rcon_deliver = Arc::new(move |cmd| rcon_input.send(SimInput::Rcon(cmd)).is_ok());
        let rcon = crate::rcon::start(&cfg.rcon, cfg.bind, cfg.cfg_dir.as_deref(), rcon_deliver);
        let rcon_addr = rcon.as_ref().and_then(|(socket, ..)| socket.local_addr().ok());
        let (rcon_serve, rcon_state) = match rcon {
            Some((socket, listener, state)) => (Some((socket, listener)), Some(state)),
            None => (None, None),
        };
        let net = thread::Builder::new()
            .name("rsf-net".into())
            .spawn(move || {
                let rt = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()?;
                let deliver = move |ev| deliver.send(SimInput::Net(ev)).is_ok();
                rt.block_on(async move {
                    if let Some((socket, listener)) = rcon_serve {
                        tokio::spawn(listener.serve(socket));
                    }
                    driver::run(bind, guid(), deliver, cmd_rx, ready_tx, extras).await
                })
            })?;
        let local_addr = ready_rx
            .blocking_recv()
            .map_err(|_| "net thread died before binding")??;
        let boot = move || {
            let mut sim = Sim::new(cfg, map, auth, content);
            install_world_data(&mut sim, combat);
            sim.world_mut().resource_mut::<crate::persist::Persist>().host_date = true;
            if let Some(state) = rcon_state {
                sim.world_mut().insert_resource(state);
            }
            {
                // a probe/trace scope, so the boot's initial spawns are recorded too
                let _probes = crate::probe::scope(sim.world());
                if let Some(l) = lockstep {
                    sim.world_mut().insert_resource(l);
                    crate::determinism::start::install(sim.world_mut(), l.0.as_secs_f64(), &determ);
                } else {
                    crate::determinism::start::install_free(sim.world_mut());
                }
                crate::probe::trace::flush(sim.world());
            }
            #[cfg(feature = "physx")]
            crate::item_physics::physx::prepared::boot(sim.world_mut());
            sim
        };
        let sim = match sim_thread::spawn(boot, move |mut sim| sim_loop(&mut sim, &input_rx, &cmd_tx)) {
            Ok(sim) => sim,
            Err(e) => {
                // the boot's unwind dropped `cmd_tx`, which ends the net loop
                _ = net.join();
                return Err(e);
            }
        };
        Ok(Self {
            local_addr,
            rcon_addr,
            input,
            sim,
            net,
        })
    }

    pub fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    /// The WebRCON listener's address; `None` while RCON is off.
    pub fn rcon_addr(&self) -> Option<SocketAddr> {
        self.rcon_addr
    }

    /// Starts the server console: stdin lines run as `console::Source::Server` on the sim thread.
    pub fn with_stdin_console(self) -> Self {
        let input = self.input.clone();
        crate::console::stdin::spawn(move |line| input.send(SimInput::Console(line)).is_ok());
        self
    }

    /// Kicks everyone, stops the sim, then closes the transport.
    pub fn shutdown(self) -> Result<(), Error> {
        _ = self.input.send(SimInput::Shutdown);
        self.sim.join().map_err(|_| "sim thread panicked")?;
        self.net.join().map_err(|_| "net thread panicked")??;
        Ok(())
    }

    /// Blocks until Ctrl+C or SIGTERM, then [`RunningServer::shutdown`]. tokio's handlers stay for the
    /// process's life, so a second signal can't cut the save.
    pub fn run_until_stopped(self) -> Result<(), Error> {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        let signal = rt.block_on(stop_signal())?;
        tracing::info!("{signal}: shutting down");
        self.shutdown()
    }
}

#[cfg(unix)]
async fn stop_signal() -> io::Result<&'static str> {
    use tokio::signal::unix::{SignalKind, signal};
    let (mut int, mut term) = (signal(SignalKind::interrupt())?, signal(SignalKind::terminate())?);
    tracing::info!("{STOP_HINT}");
    Ok(tokio::select! {
        _ = int.recv() => "Ctrl+C",
        _ = term.recv() => "SIGTERM",
    })
}

#[cfg(not(unix))]
async fn stop_signal() -> io::Result<&'static str> {
    tracing::info!("{STOP_HINT}");
    tokio::signal::ctrl_c().await.map(|()| "Ctrl+C")
}

/// After `Sim::new`: the combat data, then what needs it or the restored world (corpse boxes,
/// MLRSs, the Climate curves and the EnvSync clock), the monuments and their radiation zones.
pub fn install_world_data(sim: &mut Sim, combat: crate::combat::data::CombatData) {
    sim.world_mut().insert_resource(combat);
    crate::combat::corpse_box::add_to_restored(sim.world_mut());
    crate::vehicle::mlrs::init_restored(sim.world_mut());
    let climate = sim.world().get_resource::<crate::config::ServerConfig>().map_or_else(|| crate::config::DEFAULT_CLIMATE.into(), |c| c.climate.clone());
    crate::metabolism::climate::load(sim.world_mut(), &climate);
    crate::world::monuments::load(sim.world_mut());
    crate::metabolism::radiation::load(sim.world_mut());
    crate::spawn_group::post_server_load(sim.world_mut());
    crate::spawn_group::end_boot();
}

/// Everything `Sim::new` reads from disk for `cfg`: the map, the content (truth dump, the save
/// `persist::startup_save` picks, physics, layers, spawns, pins, building data) and the combat data.
pub fn load_world(
    cfg: &ServerConfig,
) -> Result<(world::WorldInfo, Content, crate::combat::data::CombatData), Error> {
    let started = preload::take_or_start(cfg);
    thread::scope(|s| {
        // Logs nothing either (see `preload`).
        let pins = s.spawn(|| cfg.pins.as_deref().map(crate::gather::pins::SpawnPins::load).transpose());
        let mut map = joined(started.map.join())?;
        map.valid_bounds = crate::truth::world_bounds::load_valid_bounds(&cfg.truth, map.size, map.seed)?;
        tracing::info!(
            "map {}: size {} seed {} checksum {} ({} prefabs, {} paths)",
            cfg.map.display(),
            map.size,
            map.seed,
            map.checksum,
            map.prefabs.len(),
            map.paths.len()
        );
        crate::truth::per_world::warn_missing(&cfg.truth, map.size, map.seed);
        let mut truth = joined(started.truth.join())?;
        for (k, v) in &cfg.convars {
            if truth.convars.get(k).is_none() {
                return Err(format!("+{k}: no such convar (truth convars.json)").into());
            }
            truth.convars.set(k, v);
        }
        tracing::info!(
            "truth {}: {} item definitions, {} entity prefabs",
            cfg.truth.display(),
            truth.items.len(),
            truth.prefabs.len()
        );
        let save = crate::persist::startup_save(cfg)?;
        let parsed = joined(started.parsed.join())?;
        let (physics, building) = thread::scope(|b| {
            let building = b.spawn(|| crate::building::load::load_quiet(cfg, &truth));
            let physics = crate::physics::load(&parsed, cfg.colliders.as_deref());
            (physics, joined(building.join()))
        });
        let mut physics = physics?;
        crate::entity::valid_bounds::install_outer(&mut physics, map.valid_bounds.as_ref());
        let tree = cfg.colliders.as_deref().and_then(|c| crate::physics::tree_path(c, &cfg.map));
        crate::physics::attach_tree(&mut physics, tree.as_deref());
        let layers = crate::world::layers::TerrainLayers::from_map(&parsed).ok();
        let (building, blocks) = building?;
        crate::building::load::log_loaded(cfg, &building);
        let combat = crate::combat::data::from_config(cfg, &truth.pool)?;
        let content = Content {
            building,
            truth,
            save,
            physics: Some(physics),
            layers,
            spawns: Some(joined(started.spawns.join())?),
            pins: joined(pins.join())?.unwrap_or_default(),
            blocks,
        };
        Ok((map, content, combat))
    })
}

/// Sleep until the next frame, collecting input, then step and forward commands. Ends on Shutdown or
/// when the net side is gone.
fn sim_loop(sim: &mut Sim, input: &Receiver<SimInput>, cmds: &UnboundedSender<NetCommand>) {
    let start = Instant::now();
    let lockstep = sim.world().get_resource::<crate::determinism::Lockstep>().map(|l| l.0);
    let mut events = Vec::new();
    let mut frame_times = crate::sim::frame_times::FrameTimes::default();
    loop {
        // lockstep: frame k runs at sim time k·dt, paced to the wall, its inputs batched
        let frame = lockstep.map(|dt| sim.world().resource::<crate::sim::SimTime>().now + dt);
        let wait = frame.unwrap_or_else(|| sim.next_frame()).saturating_sub(start.elapsed());
        let mut commands = Vec::new();
        let first = match input.recv_timeout(wait) {
            Ok(i) => Some(i),
            Err(RecvTimeoutError::Disconnected) => Some(SimInput::Shutdown),
            Err(RecvTimeoutError::Timeout) => None,
        };
        let mut stop = false;
        for i in first.into_iter().chain(std::iter::from_fn(|| input.try_recv().ok())) {
            match i {
                SimInput::Net(ev) => events.push(ev),
                SimInput::Shutdown => stop = true,
                command => commands.push(command),
            }
        }
        for command in commands {
            match command {
                SimInput::Console(line) => _ = sim.console(&line),
                SimInput::Rcon(cmd) => crate::rcon::run_command(sim.world_mut(), &cmd),
                SimInput::Net(_) | SimInput::Shutdown => {}
            }
        }
        let now = match frame {
            Some(f) if !stop && start.elapsed() < f => continue,
            Some(f) => f,
            None => start.elapsed(),
        };
        events.extend(crate::determinism::input::due(sim.world_mut()));
        let out = if stop {
            sim.shutdown(now, std::mem::take(&mut events))
        } else if frame.is_some() {
            sim.step(now, std::mem::take(&mut events))
        } else if let Some(out) = sim.live_frame(now, &mut events) {
            let end = start.elapsed();
            frame_times.log(end, end.saturating_sub(now));
            out
        } else {
            continue;
        };
        for c in out {
            if cmds.send(c).is_err() {
                return;
            }
        }
        if stop {
            return;
        }
    }
}

/// The RakNet GUID: stable for the process (clients pin it), different per run.
fn guid() -> u64 {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos() as u64);
    nanos ^ u64::from(std::process::id()).rotate_left(32)
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}
