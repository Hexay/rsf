//! `+rsf.director <scenes.toml>`: the fidelity harness's scene director (docs/client/FIDELITY.md).
//! Once a player is awake it waits `start_delay_ms`, then per scene: pins time of day and weather
//! (`env`), teleports every awake player and sets their view (`BasePlayer.Teleport` +
//! `ForceViewAnglesTo`, as vanilla's portals do), waits `settle_ms`, re-sends the pose (up to
//! [`MAX_REASSERTS`] times) to any player whose own ticks disagree with it, appends `capture`
//! with every player's pose to the signal file, holds `hold_ms`, and moves on. Not a vanilla
//! feature; nothing runs without the convar.

mod env;
mod pose;
mod rerun;

use bevy_ecs::prelude::*;
use fidelity::meta::PlayerPose;
use fidelity::scenes::{Scene, SceneFile};
use fidelity::signal::{Event, Signal, SignalWriter};

use crate::ServerConfig;
use crate::entity::Networkable;
use crate::entity::player::{Player, flags, life};
use crate::entity::rpc;
use crate::math::Vec3;
use crate::net::{ConnId, Outbox};
use crate::schedule::Network;
use crate::sim::SimTime;
use crate::world::WorldInfo;

/// While settling and holding, the EnvSync snapshot is re-sent this often: clients run their own
/// day and engine clocks between syncs (EnvSync's own cadence is 5 s).
const ENV_RESEND_SECONDS: f32 = 1.0;
/// Pose re-sends per scene before capturing anyway (the capture then records the drift).
const MAX_REASSERTS: u32 = 3;
/// Settle time after a re-send.
const REASSERT_SETTLE_SECONDS: f32 = 1.5;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Phase {
    WaitForPlayer,
    Delay {
        until: f32,
    },
    Settle {
        until: f32,
        resend_at: f32,
        reasserts: u32,
    },
    Hold {
        until: f32,
        resend_at: f32,
    },
    Done,
}

#[derive(Resource)]
pub struct Director {
    file: SceneFile,
    /// The scene file, reloaded on a re-run (`rerun`).
    path: Option<std::path::PathBuf>,
    scenes: Vec<Scene>,
    signals: SignalWriter,
    run: String,
    phase: Phase,
    index: usize,
    /// Time syncs sent for the current scene (`env::send_clock`).
    clock_syncs: u32,
}

/// Adds the director to the Network schedule when `+rsf.director` is set; a signal file that
/// cannot be created disables it with an error.
pub fn install(world: &mut World) {
    let Some(file) = world.resource::<ServerConfig>().director.clone() else {
        return;
    };
    let path = world.resource::<ServerConfig>().director_path.clone();
    let signals = match SignalWriter::create(&file.run.signal_file) {
        Ok(s) => s,
        Err(e) => {
            tracing::error!(
                "director: {}: {e}; director off",
                file.run.signal_file.display()
            );
            return;
        }
    };
    let run = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
        .to_string();
    tracing::info!(
        "director: {} scenes, signals to {}, run {run}",
        file.scenes.len(),
        file.run.signal_file.display()
    );
    world.insert_resource(Director {
        scenes: file.resolve(),
        file,
        path,
        signals,
        run,
        phase: Phase::WaitForPlayer,
        index: 0,
        clock_syncs: 0,
    });
    if let Some(s) = world.resource_mut::<Schedules>().get_mut(Network) {
        s.add_systems(run_director);
    }
}

/// Awake, alive, connected players: (entity, connection, net id).
fn awake_players(world: &mut World) -> Vec<(Entity, ConnId, crate::entity::NetId)> {
    let mut q = world.query::<(Entity, &Player, &Networkable)>();
    q.iter(world)
        .filter(|(_, p, _)| p.lifestate == life::ALIVE && !p.has(flags::SLEEPING))
        .filter_map(|(e, p, n)| Some((e, p.owner?, n.id)))
        .collect()
}

/// Sends the current scene's next time sync.
fn resend_clock(world: &mut World, index: usize) {
    let (s, n) = {
        let mut d = world.resource_mut::<Director>();
        d.clock_syncs += 1;
        (d.scenes[index].clone(), d.clock_syncs)
    };
    env::send_clock(world, &s, n);
}

/// Appends a signal; a write error is logged, the run goes on.
fn signal(world: &mut World, event: Event, scene: &str, hold_ms: u64, poses: Vec<PlayerPose>) {
    let t_ms = (world.resource::<SimTime>().seconds() * 1000.0) as u64; // as-ok: our director
    let mut d = world.resource_mut::<Director>();
    let s = Signal {
        seq: 0,
        event,
        scene: scene.into(),
        t_ms,
        run: d.run.clone(),
        hold_ms,
        poses,
    };
    match d.signals.append(s) {
        Ok(s) => tracing::info!("director: {:?} {scene} (#{})", s.event, s.seq),
        Err(e) => tracing::error!("director: signal file: {e}"),
    }
}

/// Moves every awake player to the scene's feet position (terrain height when unset) and view.
fn place_players(world: &mut World, s: &Scene) {
    let [x, y, z] = s.pos;
    let y = if y.is_nan() {
        world.resource::<WorldInfo>().height.height(x, z)
    } else {
        y
    };
    let forward = fidelity::angles::forward(s.yaw, s.pitch);
    for (e, conn, id) in awake_players(world) {
        crate::entity::antihack::teleport(world, e, Vec3::new(x, y, z));
        let args = rpc::vector_arg(Vec3::new(forward[0], forward[1], forward[2]));
        let mut out = world.resource_mut::<Outbox>();
        rpc::client_rpc(&mut out, conn, id, rpc::FORCE_VIEW_ANGLES_TO, args);
    }
}

/// One step of the scene state machine (exclusive: it teleports and writes the outbox).
pub fn run_director(world: &mut World) {
    let now = world.resource::<SimTime>().seconds();
    let (phase, index) = {
        let d = world.resource::<Director>();
        (d.phase, d.index)
    };
    let next = match phase {
        Phase::WaitForPlayer => {
            if awake_players(world).is_empty() {
                return;
            }
            signal(world, Event::Start, "", 0, Vec::new());
            let delay = world.resource::<Director>().file.run.start_delay_ms as f32 / 1000.0;
            Phase::Delay { until: now + delay }
        }
        Phase::Delay { until } if now >= until => enter_scene(world, index, now),
        Phase::Settle {
            until,
            resend_at,
            reasserts,
        } if now < until => {
            if now < resend_at {
                return;
            }
            resend_clock(world, index);
            Phase::Settle {
                until,
                resend_at: now + ENV_RESEND_SECONDS,
                reasserts,
            }
        }
        Phase::Settle { reasserts, .. } => settle_done(world, index, now, reasserts),
        Phase::Hold { until, resend_at } if now < until => {
            if now < resend_at {
                return;
            }
            resend_clock(world, index);
            Phase::Hold {
                until,
                resend_at: now + ENV_RESEND_SECONDS,
            }
        }
        Phase::Hold { .. } => {
            let count = world.resource::<Director>().scenes.len();
            if index + 1 < count {
                world.resource_mut::<Director>().index = index + 1;
                enter_scene(world, index + 1, now)
            } else {
                signal(world, Event::Done, "", 0, Vec::new());
                Phase::Done
            }
        }
        Phase::Done => {
            let (sig, path) = {
                let d = world.resource::<Director>();
                (d.file.run.signal_file.clone(), d.path.clone())
            };
            let Some(reloaded) = rerun::take(&sig, path.as_deref()) else {
                return;
            };
            let mut d = world.resource_mut::<Director>();
            if let Some(f) = reloaded {
                d.scenes = f.resolve();
                d.file = f;
            }
            d.index = 0;
            tracing::info!("director: rerun, {} scenes", d.scenes.len());
            signal(world, Event::Start, "", 0, Vec::new());
            Phase::Delay {
                until: now + rerun::RERUN_DELAY_SECONDS,
            }
        }
        _ => return,
    };
    world.resource_mut::<Director>().phase = next;
}

/// Settled: re-send the pose to players that drifted off it (bounded), else capture.
fn settle_done(world: &mut World, index: usize, now: f32, reasserts: u32) -> Phase {
    let (s, hold) = {
        let d = world.resource::<Director>();
        (d.scenes[index].clone(), d.file.run.hold_ms)
    };
    let poses = pose::player_poses(world);
    let off = pose::off_pose(&poses, &s);
    for (userid, angle, metres) in &off {
        tracing::warn!(
            "director: {} player {userid} is {angle:.1}° / {metres:.2} m off the scene pose{}",
            s.name,
            if reasserts < MAX_REASSERTS {
                "; re-sending it"
            } else {
                "; capturing anyway"
            }
        );
    }
    if !off.is_empty() && reasserts < MAX_REASSERTS {
        place_players(world, &s);
        return Phase::Settle {
            until: now + REASSERT_SETTLE_SECONDS,
            resend_at: now + ENV_RESEND_SECONDS,
            reasserts: reasserts + 1,
        };
    }
    signal(world, Event::Capture, &s.name, hold, poses);
    Phase::Hold {
        until: now + hold as f32 / 1000.0,
        resend_at: now + ENV_RESEND_SECONDS,
    }
}

fn enter_scene(world: &mut World, index: usize, now: f32) -> Phase {
    let s = world.resource::<Director>().scenes[index].clone();
    world.resource_mut::<Director>().clock_syncs = 0;
    env::apply_environment(world, &s);
    place_players(world, &s);
    signal(world, Event::Scene, &s.name, 0, Vec::new());
    Phase::Settle {
        until: now + s.settle_ms as f32 / 1000.0,
        resend_at: now + ENV_RESEND_SECONDS,
        reasserts: 0,
    }
}
