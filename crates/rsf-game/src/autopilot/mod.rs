//! `--autopilot <script>`: scripted input for a live join (verification runs). Starts once our
//! player is awake and the world has loaded, overrides the keyboard/mouse intent each frame,
//! takes screenshots, logs each step's outcome (`autopilot:` lines) and quits with a summary.

mod motion;
mod play;
pub mod script;

use crate::convert;
use crate::net::LiveSession;
use crate::net::entities::EntityFeed;
use crate::perf::Perf;
use crate::player::movement::Intent;
use crate::player::track::Tracker;
use crate::player::{CameraMode, LocalPlayer, input, sync};
use bevy::prelude::*;
use bevy::render::view::screenshot::{Screenshot, save_to_disk};
use crate::play::act::Act;
use motion::{face_nearest_player, flat_distance, run_goto, run_jump};
use play::run_play_step;
use rsf_physics::Vec3 as UVec3;
use script::Step;
use std::path::PathBuf;

/// Settling time after the start condition, so streaming and the first ticks are in.
const SETTLE: f32 = 3.0;
/// Start anyway this long after the player woke, loaded or not.
const LOAD_TIMEOUT: f32 = 90.0;
const SHOT_WAIT: f32 = 0.6;

#[derive(Resource)]
pub struct Autopilot {
    steps: Vec<Step>,
    shot_dir: PathBuf,
    index: usize,
    awake_at: Option<f32>,
    started_at: Option<f32>,
    step_at: f32,
    from: UVec3,
    /// This frame is the step's first.
    first: bool,
    apex: f32,
    airborne: bool,
    /// Goto progress check: (time, distance left).
    checkpoint: (f32, f32),
    /// Swings sent in this step.
    swings: u32,
    pub results: Vec<String>,
}

impl Autopilot {
    pub fn new(steps: Vec<Step>, shot_dir: PathBuf) -> Self {
        Self {
            steps,
            shot_dir,
            index: 0,
            awake_at: None,
            started_at: None,
            step_at: 0.0,
            from: UVec3::ZERO,
            first: true,
            apex: 0.0,
            airborne: false,
            checkpoint: (0.0, f32::MAX),
            swings: 0,
            results: Vec::new(),
        }
    }

    fn report(&mut self, line: String) {
        info!("autopilot: {line}");
        self.results.push(line);
    }

    fn next(&mut self, t: f32, feet: UVec3) {
        self.index += 1;
        self.step_at = t;
        self.from = feet;
        self.first = true;
        self.apex = feet.y;
        self.airborne = false;
        self.checkpoint = (t, f32::MAX);
        self.swings = 0;
    }
}

pub struct AutopilotPlugin(pub std::sync::Mutex<Option<Autopilot>>);

impl Plugin for AutopilotPlugin {
    fn build(&self, app: &mut App) {
        let Some(ap) = self.0.lock().ok().and_then(|mut a| a.take()) else {
            return;
        };
        app.insert_resource(ap).add_systems(
            Update,
            run_autopilot
                .after(input::toggle_views_and_cursor)
                .before(sync::sync_with_server),
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn run_autopilot(
    mut commands: Commands,
    time: Res<Time<Real>>,
    perf: Res<Perf>,
    feed: Res<EntityFeed>,
    tracker: Res<Tracker>,
    session: Option<Res<LiveSession>>,
    mut ap: ResMut<Autopilot>,
    mut lp: ResMut<LocalPlayer>,
    mut mode: ResMut<CameraMode>,
    mut camera: Query<&mut Transform, With<Camera3d>>,
    mut exit: MessageWriter<AppExit>,
    mut act: Act,
) {
    let t = time.elapsed_secs();
    let Some(body) = lp.body else { return };
    let awake_at = *ap.awake_at.get_or_insert(t);
    if ap.started_at.is_none() {
        if perf.initial.is_none() && t - awake_at < LOAD_TIMEOUT {
            return;
        }
        if t - awake_at < SETTLE {
            return;
        }
        ap.report(format!(
            "start at {:?} after {:.1}s",
            body.feet,
            t - awake_at
        ));
        ap.started_at = Some(t);
        ap.step_at = t;
        ap.from = body.feet;
    }
    lp.intent = Intent {
        yaw: lp.yaw,
        ..Intent::default()
    };
    lp.jump_held = false;
    let Some(step) = ap.steps.get(ap.index).cloned() else {
        return;
    };
    let elapsed = t - ap.step_at;
    let first = std::mem::replace(&mut ap.first, false);
    match step {
        Step::Wait(s) => {
            if elapsed >= s {
                ap.next(t, body.feet);
            }
        }
        Step::Yaw(a) => {
            lp.yaw = a.rem_euclid(360.0);
            ap.next(t, body.feet);
        }
        Step::Turn(a) => {
            lp.yaw = (lp.yaw + a).rem_euclid(360.0);
            ap.next(t, body.feet);
        }
        Step::Pitch(a) => {
            lp.pitch = a.clamp(-89.0, 89.0);
            ap.next(t, body.feet);
        }
        Step::Move {
            seconds,
            axes,
            sprint,
            crouch,
        } => {
            lp.intent.axes = axes;
            lp.intent.sprint = sprint;
            lp.intent.crouch = crouch;
            if elapsed >= seconds {
                let moved = flat_distance(ap.from, body.feet);
                let rise = body.feet.y - ap.from.y;
                ap.report(format!(
                    "move {seconds}s {axes:?}{}{}: {moved:.2} m ({:.2} m/s), dy {rise:+.2}, now {:?}",
                    if sprint { " sprint" } else { "" },
                    if crouch { " crouch" } else { "" },
                    moved / seconds,
                    body.feet
                ));
                ap.next(t, body.feet);
            }
        }
        Step::Jump => run_jump(&mut ap, &mut lp, t, elapsed, first),
        Step::Hop => {
            lp.intent.jump = true;
            lp.jump_held = true;
            ap.next(t, body.feet);
        }
        Step::FacePlayer => {
            face_nearest_player(&mut ap, &mut lp, &feed);
            ap.next(t, body.feet);
        }
        Step::Goto {
            x,
            z,
            timeout,
            sprint,
        } => run_goto(&mut ap, &mut lp, t, elapsed, ([x, z], timeout, sprint)),
        Step::Shot(name) => {
            if first {
                let path = ap.shot_dir.join(format!("{name}.png"));
                ap.report(format!(
                    "shot {} at {:?} yaw {:.1}",
                    path.display(),
                    body.feet,
                    lp.yaw
                ));
                commands
                    .spawn(Screenshot::primary_window())
                    .observe(save_to_disk(path));
            }
            if elapsed >= SHOT_WAIT {
                ap.next(t, body.feet);
            }
        }
        Step::Console(line) => {
            if let Some(s) = &session {
                s.0.act(rsf_client::Action::Console(line.clone()));
            }
            ap.report(format!("console {line}"));
            ap.next(t, body.feet);
        }
        Step::Fly(on) => {
            *mode = if on {
                CameraMode::Fly
            } else {
                CameraMode::FirstPerson
            };
            ap.next(t, body.feet);
        }
        Step::Cam { eye, look } => {
            if let Ok(mut cam) = camera.single_mut() {
                let eye = Vec3::from_array(convert::position(eye));
                let look = Vec3::from_array(convert::position(look));
                *cam = Transform::from_translation(eye).looking_at(look, Vec3::Y);
            }
            ap.next(t, body.feet);
        }
        Step::Quit => {
            let status = session.map(|s| s.0.status()).unwrap_or_default();
            ap.report(tracker.summary());
            ap.report(format!(
                "server corrections {} (game saw {}), ticks sent {}, own echoes {}",
                status.corrections, feed.correction_count, status.ticks, feed.own_updates
            ));
            for r in &ap.results {
                println!("autopilot: {r}");
            }
            exit.write(AppExit::Success);
            ap.index = ap.steps.len();
        }
        other => run_play_step(
            &mut ap,
            &mut act,
            &mut lp,
            &other,
            (t, elapsed, first),
            body.feet,
        ),
    }
}
