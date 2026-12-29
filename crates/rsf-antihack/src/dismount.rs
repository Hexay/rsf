//! The noclip test past an ignored entity: a dismount point's, and a parenting trigger's clip test.

use rsf_physics::game::GamePhysics;
use rsf_physics::layers::mask;
use rsf_physics::math::unity::normalized_managed;
use rsf_physics::{ColliderRef, Owner, Vec3};

use crate::env::Env;
use crate::noclip::{Overlap, VEHICLE_LAYERS, overlap_ignoring};
use crate::path::magnitude;

/// port: AntiHack.TestNoClipping (AntiHack.cs:233) with an `ignoreEntity`, `ignore`: its colliders never
/// block, the rechecks are `GamePhysics.Trace`s past it. `cast_vehicles` = `!overlapVehicleLayer`: vehicle
/// layers deferred to the casts; `skip_vehicles` masks layers 13 and 27 off.
/// `ignoreChildrenOfIgnoreEntity` (PlayerBoat only) is not ported.
#[allow(clippy::too_many_arguments)]
pub fn test_no_clipping_ignoring(
    game: &GamePhysics,
    env: &dyn Env,
    old: Vec3,
    new: Vec3,
    radius: f32,
    backtracking: f32,
    ignore: Owner,
    cast_vehicles: bool,
    skip_vehicles: bool,
) -> Option<ColliderRef> {
    let mut layer_mask = mask::SERVER_PLAYER_MOVEMENT;
    if skip_vehicles {
        layer_mask &= !VEHICLE_LAYERS;
    }
    match overlap_ignoring(game, env, old, new, radius, layer_mask, false, cast_vehicles, Some(ignore)) {
        Overlap::Clear => None,
        Overlap::Blocked(c) => Some(c),
        Overlap::Recheck(_) => {
            let dir = normalized_managed(new - old);
            let origin = old - dir * backtracking;
            let len = magnitude(new - origin);
            game.trace(origin, dir, 0.0, len + radius, layer_mask, Some(ignore))
                .or_else(|| game.trace(origin, dir, radius, len, layer_mask, Some(ignore)))
                .map(|h| h.collider)
        }
    }
}
