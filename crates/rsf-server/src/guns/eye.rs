//! `AttackEntity.ValidateEyePos` at `antihack.eye_protection` 4: a fired projectile's start
//! position against the shooter's tick history, eye altitude, line of sight from the eyes and a
//! noclip cast. Unparented, unmounted players only (no parents or mounts yet).

use bevy_ecs::prelude::*;
use rsf_antihack::noclip::test_no_clipping_with;
use rsf_physics::Vec3 as PVec3;
use rsf_physics::layers::mask;

use super::verify::log;
use crate::entity::bounds::{eyes_center, eyes_position};
use crate::entity::estimated;
use crate::entity::tick_history::magnitude;
use crate::melee::check::history_distance;
use crate::physics::Physics;

/// `antihack.eye_protection` and the convars it reads (26139947 defaults).
pub(crate) const EYE_PROTECTION: i32 = 4;
pub(crate) const EYE_FORGIVENESS: f32 = 0.4;
const EYE_LOS_RADIUS: f32 = 0.158;
const EYE_NOCLIP_CUTOFF: f32 = 0.06;
const EYE_NOCLIP_MARGIN: f32 = 0.25;
const EYE_NOCLIP_BACKTRACKING: f32 = 0.01;
/// `BasePlayer.GetJumpHeight`.
const JUMP_HEIGHT: f32 = 1.5;
/// World | Construction, + Terrain (`eye_terraincheck`) + Vehicle_Large (`eye_vehiclecheck`).
const EYE_LOS_MASK: i32 = 0x0021_0000 | mask::TERRAIN | 0x0800_0000;

/// port: AttackEntity.ValidateEyePos — `true` when `eye` is a plausible eye position (every
/// failed check logs; `eye_penalty` is 0). `eyeHistory` (protection 5) is not kept.
#[crate::probe::hit]
pub fn validate_eye_pos(
    world: &World,
    player: Entity,
    weapon: &str,
    eye: PVec3,
    los: bool,
) -> bool {
    let mut ok = true;
    let fail = |why: String| {
        log("EyeHack", &why);
        false
    };
    if !eye.is_finite() {
        ok = fail(format!("Contains NaN ({weapon})"));
    }
    if EYE_PROTECTION <= 0 {
        return ok;
    }
    let speed = estimated::get(world, player).speed;
    let allowed = if speed > 0.0 { EYE_FORGIVENESS } else { 0.0 };
    let d = history_distance(world, player, eye);
    if d > allowed {
        ok = fail(format!(
            "Distance ({weapon} on attack with {d}m > {allowed}m)"
        ));
    }
    let eyes = eyes_position(world, player);
    if EYE_PROTECTION >= 3 {
        let dy = (eyes.y - eye.y).abs();
        if dy > JUMP_HEIGHT {
            ok = fail(format!(
                "Altitude ({weapon} on attack with {dy}m > {JUMP_HEIGHT}m)"
            ));
        }
    }
    if !los {
        return ok;
    }
    let phys = world.resource::<Physics>();
    let game = phys.game();
    let center = eyes_center(world, player);
    let seen = |a, b| game.line_of_sight_radius(a, b, EYE_LOS_MASK, EYE_LOS_RADIUS, 0.0, 0.0, None);
    if EYE_PROTECTION >= 2 && (!seen(center, eyes) || !seen(eyes, eye)) {
        ok = fail(format!(
            "Line of sight ({weapon} on attack) {center:?} {eyes:?} {eye:?}"
        ));
    }
    if EYE_PROTECTION >= 4 {
        let dist = magnitude(eye - eyes);
        let env = rsf_antihack::OceanOnly;
        let radius = rsf_antihack::PLAYER_RADIUS - EYE_NOCLIP_MARGIN;
        let cast =
            |r| test_no_clipping_with(&game, &env, eyes, eye, r, EYE_NOCLIP_BACKTRACKING, true);
        if dist > EYE_NOCLIP_CUTOFF {
            if cast(radius).is_some() {
                ok = fail(format!(
                    "NoClip (cutoff) ({weapon} on attack) {eyes:?} {eye:?}"
                ));
            }
        } else if dist > 0.01 && cast(0.1).is_some() {
            ok = fail(format!("NoClip ({weapon} on attack) {eyes:?} {eye:?}"));
        }
    }
    ok
}
