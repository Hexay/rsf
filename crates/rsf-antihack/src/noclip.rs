//! Noclip: capsule sweeps along the tick path, rechecked with a ray and a sphere cast where the
//! overlap alone cannot decide (terrain, vehicles, cast-checked entities).

use rsf_physics::game::GamePhysics;
use rsf_physics::layers::{bit, layer, mask};
use rsf_physics::math::unity::normalized_managed;
use rsf_physics::{ColliderRef, Owner, QueryFilter, Vec3, Volume};

use crate::config::Config;
use crate::env::{Env, MoveContext};
use crate::path::magnitude;
use crate::state::AntiHackState;

/// `BuildLayerMasksJob.NoVehicleMask` (AntiHack.cs:343).
const NO_VEHICLE_MASK: i32 = 1_369_506_049;
/// Vehicle layers `forceCastVehicles` defers to the casts: VehicleDetailed | VehicleLarge.
pub(crate) const VEHICLE_LAYERS: i32 = 0x0800_2000;
/// `IsColliderBlocking`'s `excludeLayers & 0x1000`: colliders excluding layer 12 never block.
const EXCLUDES_PLAYER: i32 = 0x1000;

/// port: BasePlayer.NoClipOffset (BasePlayer.cs:17153): the ducked capsule's top sphere centre.
pub fn noclip_offset() -> Vec3 {
    Vec3::UP * (crate::player_height(true) - crate::PLAYER_RADIUS)
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Recheck {
    any: bool,
    terrain: bool,
}

pub(crate) enum Overlap {
    Clear,
    Blocked(ColliderRef),
    Recheck(Recheck),
}

/// port: AntiHack.IsColliderBlocking (AntiHack.cs:280). Static map colliders have no entity: their
/// `excludeLayers` comes from the world, the entity branches see dynamic colliders through `env`.
fn is_collider_blocking(
    game: &GamePhysics,
    env: &dyn Env,
    c: ColliderRef,
    force_cast: bool,
    force_cast_vehicles: bool,
    ignore: Option<Owner>,
    r: &mut Recheck,
) -> bool {
    if c == ColliderRef::Terrain {
        r.terrain = true;
        return false;
    }
    let Some((lay, owner)) = game.world.describe(c) else {
        return false;
    };
    let excludes = match c {
        ColliderRef::Static(i) if owner == 0 => game.world.static_excludes(i) & EXCLUDES_PLAYER == EXCLUDES_PLAYER,
        _ => owner != 0 && env.collider_excludes(owner, lay, EXCLUDES_PLAYER),
    };
    if excludes {
        return false;
    }
    if force_cast_vehicles && bit(lay) & VEHICLE_LAYERS != 0 {
        r.any = true;
        return false;
    }
    if lay == layer::VEHICLE_DETAILED {
        r.any = true;
        return false;
    }
    if owner != 0 && ignore == Some(owner) {
        return false;
    }
    if force_cast || (owner != 0 && env.uses_cast_noclip_checks(owner)) {
        r.any = true;
        return false;
    }
    true
}

#[allow(clippy::too_many_arguments)]
fn overlap(
    game: &GamePhysics,
    env: &dyn Env,
    from: Vec3,
    to: Vec3,
    radius: f32,
    layer_mask: i32,
    force_cast: bool,
    force_cast_vehicles: bool,
) -> Overlap {
    overlap_ignoring(game, env, from, to, radius, layer_mask, force_cast, force_cast_vehicles, None)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn overlap_ignoring(
    game: &GamePhysics,
    env: &dyn Env,
    from: Vec3,
    to: Vec3,
    radius: f32,
    layer_mask: i32,
    force_cast: bool,
    force_cast_vehicles: bool,
    ignore: Option<Owner>,
) -> Overlap {
    if !game.check_capsule(from, to, radius, layer_mask, None) {
        return Overlap::Clear;
    }
    let m = game.handle_ignore_collision((from + to) * 0.5, layer_mask);
    let mut hits = Vec::new();
    game.world.overlap(
        &Volume::Capsule {
            a: from,
            b: to,
            radius,
        },
        &QueryFilter::mask(m),
        &mut hits,
    );
    let mut r = Recheck::default();
    for c in hits {
        if is_collider_blocking(game, env, c, force_cast, force_cast_vehicles, ignore, &mut r) {
            return Overlap::Blocked(c);
        }
    }
    if r.any || r.terrain {
        Overlap::Recheck(r)
    } else {
        Overlap::Clear
    }
}

/// The recheck casts (AntiHack.cs:445-553): a ray `backtracking` behind `from`, then a sphere.
/// Terrain rechecks go through `GamePhysics.Trace` (terrain ignore volumes apply).
fn recast(
    game: &GamePhysics,
    from: Vec3,
    to: Vec3,
    radius: f32,
    backtracking: f32,
    layer_mask: i32,
    terrain: bool,
) -> Option<ColliderRef> {
    let dir = normalized_managed(to - from);
    let origin = from - dir * backtracking;
    let len = magnitude(to - origin);
    if terrain {
        game.trace(origin, dir, 0.0, len + radius, layer_mask, None)
            .or_else(|| game.trace(origin, dir, radius, len, layer_mask, None))
            .map(|h| h.collider)
    } else {
        let f = QueryFilter::mask(layer_mask);
        game.world
            .raycast(origin, dir, len + radius, &f)
            .or_else(|| game.world.spherecast(origin, dir, radius, len, &f))
            .map(|h| h.collider)
    }
}

impl AntiHackState {
    /// port: AntiHack.AreNoClipping (AntiHack.cs:1232) + GatherNoClipBatchesJob +
    /// AntiHack.TestAreNoClipping (AntiHack.cs:332) for one player: the collider that stops the
    /// path, if any.
    pub fn noclip_check(
        &mut self,
        cfg: &Config,
        game: &GamePhysics,
        env: &dyn Env,
        ctx: &MoveContext,
    ) -> Option<ColliderRef> {
        let dt = self.dt;
        self.noclip.vehicle_pause_time = (self.noclip.vehicle_pause_time - dt).max(0.0);
        self.noclip.force_cast_time = (self.noclip.force_cast_time - dt).max(0.0);
        if cfg.noclip_protection <= 0 || self.path.count() == 0 {
            return None;
        }
        let force = self.noclip.force_cast_time > 0.0;
        let cast_vehicles = !(self.noclip.vehicle_pause_time <= 0.0 && !ctx.mounted);
        let mut protection = cfg.noclip_protection;
        if dt < cfg.tick_buffer_server_lag_threshold
            && cfg.tick_buffer_preventions
            && ctx.raw_tick_count as f32
                >= cfg.tick_buffer_noclip_threshold * cfg.tickrate_cl as f32
        {
            protection = protection.min(2);
        }
        let off = noclip_offset();
        let steps = if protection >= 3 {
            self.path
                .curve(cfg.noclip_maxsteps.max(1), cfg.noclip_stepsize.max(0.1))
        } else {
            vec![(self.path.start(), self.path.end())]
        };
        let radius = cfg.noclip_radius();
        let layer_mask = mask::SERVER_PLAYER_MOVEMENT;
        let mut rechecks = Vec::new();
        for (a, b) in steps {
            match overlap(
                game,
                env,
                a + off,
                b + off,
                radius,
                layer_mask,
                force,
                cast_vehicles,
            ) {
                Overlap::Clear => {}
                Overlap::Blocked(c) => return Some(c),
                Overlap::Recheck(r) => rechecks.push((a + off, b + off, r.terrain)),
            }
        }
        // Vanilla resolves every terrain recheck before the plain ones.
        rechecks.sort_by_key(|&(_, _, terrain)| !terrain);
        rechecks.into_iter().find_map(|(a, b, terrain)| {
            recast(
                game,
                a,
                b,
                radius,
                cfg.noclip_backtracking,
                layer_mask,
                terrain,
            )
        })
    }
}

/// port: AntiHack.TestNoClipping (AntiHack.cs:233) with its defaults (no ignore entity, vehicle
/// layers deferred to the casts) — the flyhack rewind's path test.
pub fn test_no_clipping(
    cfg: &Config,
    game: &GamePhysics,
    env: &dyn Env,
    old: Vec3,
    new: Vec3,
) -> Option<ColliderRef> {
    let radius = cfg.noclip_radius();
    test_no_clipping_with(game, env, old, new, radius, cfg.noclip_backtracking, false)
}

/// port: AntiHack.TestNoClipping (AntiHack.cs:233) with `overlapVehicleLayer: true` — vehicle
/// colliders block outright (`BaseMountable.DismountPlayer`'s test at the dismount point).
pub fn test_no_clipping_vehicles(
    cfg: &Config,
    game: &GamePhysics,
    env: &dyn Env,
    old: Vec3,
    new: Vec3,
) -> Option<ColliderRef> {
    let (radius, layer_mask) = (cfg.noclip_radius(), mask::SERVER_PLAYER_MOVEMENT);
    match overlap(game, env, old, new, radius, layer_mask, false, false) {
        Overlap::Clear => None,
        Overlap::Blocked(c) => Some(c),
        Overlap::Recheck(r) => recast(game, old, new, radius, cfg.noclip_backtracking, layer_mask, r.terrain),
    }
}

/// port: AntiHack.TestNoClipping (AntiHack.cs:233) with an explicit radius, backtracking and
/// `forceCast` (no ignore entity, vehicle layers deferred to the casts) — `ValidateEyePos`'s.
pub fn test_no_clipping_with(
    game: &GamePhysics,
    env: &dyn Env,
    old: Vec3,
    new: Vec3,
    radius: f32,
    backtracking: f32,
    force_cast: bool,
) -> Option<ColliderRef> {
    let layer_mask = mask::SERVER_PLAYER_MOVEMENT;
    match overlap(game, env, old, new, radius, layer_mask, force_cast, true) {
        Overlap::Clear => None,
        Overlap::Blocked(c) => Some(c),
        Overlap::Recheck(r) => recast(game, old, new, radius, backtracking, layer_mask, r.terrain),
    }
}

/// The mask `Batch.SkipVehicleLayer` selects; vanilla never sets it on foot.
pub const fn skip_vehicle_mask() -> i32 {
    NO_VEHICLE_MASK
}
