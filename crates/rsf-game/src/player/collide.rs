//! Capsule queries for the local player over rsf-physics, in Unity world space: a horizontal
//! collide-and-slide built from sphere sweeps, a ground probe and a headroom check. The capsule
//! is approximated by three stacked spheres, the lowest containing AntiHack's noclip sphere.

use rsf_physics::layers::mask;
use rsf_physics::{PhysicsWorld, QueryFilter, Vec3, v3};

/// What the player's movement capsule collides with (`Layers.Mask.Player_Movement`, also the
/// noclip check's mask).
pub const MOVEMENT: QueryFilter = QueryFilter::mask(mask::SERVER_PLAYER_MOVEMENT);
/// Capsule radius: under `BasePlayer.GetRadius` 0.5 so doorways fit, over AntiHack's noclip
/// probe (0.34) so we never present a position the server calls noclipping.
pub const RADIUS: f32 = 0.4;
/// Centre of AntiHack's noclip sphere above the feet (`BasePlayer.NoClipOffset`, any stance);
/// the lowest blocking sphere sits here so nothing it accepts can overlap the server's.
const NOCLIP_CENTRE: f32 = 0.6;
/// Ledges up to this are stepped onto by the ground snap; higher ones meet the lowest sphere.
pub const STEP: f32 = NOCLIP_CENTRE - RADIUS;
/// `noclip_radius()` 0.34 plus a margin for float differences with the server's world.
const NOCLIP_GUARD_RADIUS: f32 = 0.37;
const SKIN: f32 = 0.02;
/// The feet rest on a sphere of the capsule's radius, so on slopes they hover as a resting
/// capsule's do: AntiHack's noclip sphere (r 0.34 at feet + 0.6) then stays 0.4 + 0.2 cos(slope)
/// from the ground plane. Feet exactly on a steep slope get every downhill tick rejected.
const GROUND_PROBE_RADIUS: f32 = RADIUS;
/// Steepest walkable ground (cos 50 deg).
pub const MIN_GROUND_NORMAL_Y: f32 = 0.643;

const UP: Vec3 = v3(0.0, 1.0, 0.0);

/// Sphere centres (relative to the feet) standing in for a capsule of `height`.
fn sphere_heights(height: f32) -> [f32; 3] {
    let low = NOCLIP_CENTRE;
    let high = (height - RADIUS).max(low);
    [low, (low + high) * 0.5, high]
}

/// Whether the capsule of `height` standing at `feet` overlaps the world above the step height.
pub fn blocked_at(world: &PhysicsWorld, feet: Vec3, height: f32) -> bool {
    let [low, _, high] = sphere_heights(height);
    world.check_capsule(feet + UP * low, feet + UP * high, RADIUS - SKIN, &MOVEMENT)
}

/// Whether AntiHack's noclip sphere at `feet` is clear of everything it tests (with a margin).
/// Vertical moves (ground snap, falling) are not swept against walls, so a step ending here
/// lets a leaning rock face catch the sphere; the caller then refuses the step.
pub fn noclip_clear(world: &PhysicsWorld, feet: Vec3) -> bool {
    !world.check_sphere(feet + UP * NOCLIP_CENTRE, NOCLIP_GUARD_RADIUS, &MOVEMENT)
}

/// Moves `feet` by the horizontal `delta`, sliding along what it hits (up to three planes).
/// A result that ends inside geometry (a sweep starting in overlap misses) is refused, unless
/// the start was already stuck, so the player can always walk out.
pub fn slide_horizontal(world: &PhysicsWorld, feet: Vec3, delta: Vec3, height: f32) -> Vec3 {
    let mut pos = feet;
    let mut remaining = v3(delta.x, 0.0, delta.z);
    for _ in 0..3 {
        let len = remaining.length();
        if len < 1e-5 {
            break;
        }
        let dir = remaining * (1.0 / len);
        let hit = sphere_heights(height)
            .iter()
            .filter_map(|h| world.spherecast(pos + UP * *h, dir, RADIUS, len + SKIN, &MOVEMENT))
            .min_by(|a, b| a.distance.total_cmp(&b.distance));
        let Some(hit) = hit else {
            pos = pos + remaining;
            break;
        };
        let advance = (hit.distance - SKIN).clamp(0.0, len);
        pos = pos + dir * advance;
        let n = v3(hit.normal.x, 0.0, hit.normal.z).normalize_or_zero();
        remaining = remaining - dir * advance;
        let into = remaining.dot(n);
        if n == Vec3::ZERO {
            break;
        }
        if into < 0.0 {
            remaining = remaining - n * into;
        }
    }
    if blocked_at(world, pos, height) && !blocked_at(world, feet, height) {
        return feet;
    }
    pos
}

/// Ground under `feet`: a sphere swept down from `up` above the feet for `up + down` metres.
/// Returns the feet height on it and its normal.
pub fn probe_ground(world: &PhysicsWorld, feet: Vec3, up: f32, down: f32) -> Option<(f32, Vec3)> {
    let r = GROUND_PROBE_RADIUS;
    let origin = feet + UP * (up + r);
    let hit = world.spherecast(origin, -UP, r, up + down, &MOVEMENT)?;
    Some((origin.y - hit.distance - r, hit.normal))
}

/// The terrain surface under `feet` when the feet are below it but not deeper than `max_depth`
/// (a probe that started inside the ground misses it; this keeps us from falling through).
pub fn terrain_floor(world: &PhysicsWorld, feet: Vec3, max_depth: f32) -> Option<f32> {
    let terrain = QueryFilter::mask(mask::TERRAIN);
    let top = feet + UP * (max_depth + 1.0);
    let hit = world.raycast(top, -UP, max_depth + 1.0, &terrain)?;
    (hit.point.y > feet.y).then_some(hit.point.y)
}

/// Room above the feet for a capsule of `height` (standing up from a crouch).
pub fn has_headroom(world: &PhysicsWorld, feet: Vec3, height: f32) -> bool {
    !blocked_at(world, feet, height)
}

/// How far the capsule's top can rise by `dy` before hitting a ceiling.
pub fn rise_limit(world: &PhysicsWorld, feet: Vec3, height: f32, dy: f32) -> f32 {
    let top = feet + UP * (height - RADIUS);
    world
        .spherecast(top, UP, RADIUS - SKIN, dy + SKIN, &MOVEMENT)
        .map_or(dy, |h| (h.distance - SKIN).clamp(0.0, dy))
}
