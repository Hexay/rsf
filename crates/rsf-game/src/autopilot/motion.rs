//! The autopilot steps that span many frames and measure the motion: jump and goto.

use super::Autopilot;
use crate::net::entities::EntityFeed;
use crate::player::LocalPlayer;
use rsf_physics::{Vec3, v3};

const GOTO_REACHED: f32 = 0.7;
/// A goto making less progress than this per second counts as blocked.
const GOTO_MIN_PROGRESS: f32 = 0.15;

pub fn flat_distance(a: Vec3, b: Vec3) -> f32 {
    (a.x - b.x).hypot(a.z - b.z)
}

/// Presses jump on the step's first frame, then waits for the landing (3 s at most) and
/// reports the apex above the take-off and the air time.
pub fn run_jump(ap: &mut Autopilot, lp: &mut LocalPlayer, t: f32, elapsed: f32, first: bool) {
    let Some(body) = lp.body else { return };
    if first {
        lp.intent.jump = true;
        lp.jump_held = true;
        return;
    }
    ap.apex = ap.apex.max(body.feet.y);
    if !body.grounded {
        ap.airborne = true;
        lp.jump_held = elapsed < 0.1;
        if elapsed < 3.0 {
            return;
        }
    }
    if !ap.airborne && elapsed < 0.5 {
        return;
    }
    let line = format!(
        "jump: apex {:.2} m, air {elapsed:.2}s, landed dy {:+.2} at {:?}",
        ap.apex - ap.from.y,
        body.feet.y - ap.from.y,
        body.feet
    );
    ap.report(line);
    ap.next(t, body.feet);
}

/// Turns toward the nearest other player in view and reports where it is.
pub fn face_nearest_player(ap: &mut Autopilot, lp: &mut LocalPlayer, feed: &EntityFeed) {
    let Some(body) = lp.body else { return };
    let nearest = feed
        .cache
        .players()
        .filter(|p| Some(p.id) != feed.own)
        .map(|p| (flat_distance(body.feet, v3(p.pos.x, p.pos.y, p.pos.z)), p))
        .min_by(|a, b| a.0.total_cmp(&b.0));
    let Some((d, p)) = nearest else {
        ap.report("faceplayer: no other player in view".into());
        return;
    };
    lp.yaw = (p.pos.x - body.feet.x)
        .atan2(p.pos.z - body.feet.z)
        .to_degrees()
        .rem_euclid(360.0);
    ap.report(format!(
        "faceplayer: {} ({}) {d:.1} m away at {:?}",
        p.id,
        p.player.as_ref().map_or("", |i| i.name.as_str()),
        p.pos
    ));
}

/// Steers toward `target` (x, z) until within reach, out of time, or making no progress
/// (blocked: the collision check of a goto into a wall).
pub fn run_goto(
    ap: &mut Autopilot,
    lp: &mut LocalPlayer,
    t: f32,
    elapsed: f32,
    ([x, z], timeout, sprint): ([f32; 2], f32, bool),
) {
    let Some(body) = lp.body else { return };
    let left = flat_distance(body.feet, v3(x, 0.0, z));
    lp.yaw = (x - body.feet.x)
        .atan2(z - body.feet.z)
        .to_degrees()
        .rem_euclid(360.0);
    lp.intent.yaw = lp.yaw;
    lp.intent.axes = [0.0, 1.0];
    lp.intent.sprint = sprint;
    if t - ap.checkpoint.0 >= 1.0 {
        let progress = ap.checkpoint.1 - left;
        ap.checkpoint = (t, left);
        if progress < GOTO_MIN_PROGRESS {
            ap.report(format!(
                "goto {x},{z}: BLOCKED {left:.2} m short at {:?}",
                body.feet
            ));
            ap.next(t, body.feet);
            return;
        }
    }
    if left <= GOTO_REACHED || elapsed >= timeout {
        let what = if left <= GOTO_REACHED {
            "reached"
        } else {
            "timed out"
        };
        ap.report(format!(
            "goto {x},{z}: {what}, {left:.2} m left at {:?}",
            body.feet
        ));
        ap.next(t, body.feet);
    }
}
