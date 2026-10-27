//! Live capture: the server's director moves our player (ForcePositionTo / ForceViewAnglesTo) and
//! appends to the run's signal file; on `capture` we save `<shot-dir>/<scene>.png` once loading
//! is idle (or the hold window is nearly over), on `done` we exit. The sun follows the server's
//! EnvSync clock, or the signalled scene's time when the server sends none.

use super::passdump::{FrameInputs, PassDump, SceneDraws, write_inputs};
use super::ready::Readiness;
use super::shot::Grab;
use super::statedump::StateDump;
use super::sun::SunClock;
use super::{Fidelity, day_of_year};
use crate::net::entities::EntityFeed;
use crate::player::LocalPlayer;
use bevy::prelude::*;
use fidelity::meta::{PlayerPose, Pose};
use fidelity::signal::{Event, SignalTail};

const POLL_SECONDS: f32 = 0.05;
/// Shoot at the latest this long before the director's hold window ends.
const HOLD_MARGIN: f32 = 0.3;

#[derive(Resource)]
struct LiveCapture {
    tail: SignalTail,
    next_poll: f32,
    /// (scene, shoot-by time, the server's poses at the signal).
    pending: Option<(String, f32, Vec<PlayerPose>)>,
    captured: usize,
    grabs: Vec<Grab>,
    /// The director said `done`; exit once every grab is saved.
    ending: bool,
    done: bool,
}

pub fn add_live_capture(app: &mut App) {
    let path = app.world().resource::<Fidelity>().run.signal_file.clone();
    info!(
        "fidelity: waiting for director signals in {}",
        path.display()
    );
    app.insert_resource(LiveCapture {
        tail: SignalTail::from_end(&path),
        next_poll: 0.0,
        pending: None,
        captured: 0,
        grabs: Vec::new(),
        ending: false,
        done: false,
    })
    .add_systems(Update, (follow_server_clock, capture_on_signal).chain());
}

/// EnvSync's `dateTime` drives the sun once the server has sent one.
fn follow_server_clock(feed: Option<Res<EntityFeed>>, mut clock: ResMut<SunClock>) {
    let Some(binary) = feed.and_then(|f| f.env_date) else {
        return;
    };
    let want = SunClock {
        hours: fidelity::clock::hours_of(binary),
        day_of_year: fidelity::clock::day_of_year(binary),
    };
    if (want.hours - clock.hours).abs() > 0.01 || want.day_of_year != clock.day_of_year {
        *clock = want;
    }
}

#[allow(clippy::too_many_arguments)]
fn capture_on_signal(
    mut commands: Commands,
    time: Res<Time<Real>>,
    f: Res<Fidelity>,
    mut lc: ResMut<LiveCapture>,
    mut clock: ResMut<SunClock>,
    feed: Option<Res<EntityFeed>>,
    lp: Option<Res<LocalPlayer>>,
    readiness: Readiness,
    (dump, state): (Option<Res<PassDump>>, StateDump),
    inputs: FrameInputs,
    draws: SceneDraws,
    mut exit: MessageWriter<AppExit>,
) {
    let t = time.elapsed_secs();
    if lc.done {
        return;
    }
    lc.grabs.retain_mut(|g| !g.poll(&mut commands, t));
    let dumping = dump.as_ref().is_some_and(|d| d.busy());
    if lc.ending && lc.grabs.is_empty() && !dumping {
        println!(
            "fidelity: director done, {} scenes written to {}",
            lc.captured,
            f.out.display()
        );
        lc.done = true;
        exit.write(AppExit::Success);
        return;
    }
    if t >= lc.next_poll {
        lc.next_poll = t + POLL_SECONDS;
        for s in lc.tail.poll() {
            match s.event {
                Event::Start => info!("fidelity: director run {} started", s.run),
                Event::Scene => {
                    let server_clock = feed.as_ref().is_some_and(|f| f.env_date.is_some());
                    if let (false, Some(scene)) =
                        (server_clock, f.scenes.iter().find(|x| x.name == s.scene))
                    {
                        *clock = SunClock {
                            hours: scene.time,
                            day_of_year: day_of_year(scene.date),
                        };
                    }
                }
                Event::Capture => {
                    let by = t + (s.hold_ms as f32 / 1000.0 - HOLD_MARGIN).max(0.0);
                    lc.pending = Some((s.scene, by, s.poses));
                }
                Event::Done => lc.ending = true,
            }
        }
    }
    let Some((scene, by, server_poses)) = lc.pending.clone() else {
        return;
    };
    let ready = readiness.idle();
    if !ready && t < by {
        return;
    }
    if !ready {
        warn!("fidelity: {scene} captured before loading went idle");
    }
    let pose = lp.as_ref().and_then(|lp| {
        let b = lp.body?;
        Some(Pose {
            pos: [b.feet.x, b.feet.y, b.feet.z],
            yaw: lp.yaw,
            pitch: lp.pitch,
        })
    });
    f.write_frame_meta(&scene, pose, server_poses);
    if let Some(d) = &dump {
        let dir = f.pass_dir(&scene);
        write_inputs(&dir, &inputs, &clock);
        draws.write(&dir);
        d.request(dir);
    }
    state.write(&scene, &inputs, &clock);
    let path = f.out.join(format!("{scene}.png"));
    info!("fidelity: {scene} -> {} (pose {pose:?})", path.display());
    lc.grabs.push(Grab::send(&mut commands, path, t));
    lc.pending = None;
    lc.captured += 1;
}
