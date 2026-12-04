//! One fixed step of a falling sphere over rsf-physics queries: gravity, PhysX linear damping, a
//! swept move that stops a skin short of the first hit, the contact's normal velocity removed
//! and Coulomb friction on the tangential rest. Pure: no ECS, so other projectiles can reuse it.

use rsf_physics::Vec3 as PVec3;
use rsf_physics::{PhysicsWorld, QueryFilter};

/// `Physics.gravity` × `physics.gravity` 1.
pub const GRAVITY: f32 = -9.81;
/// The default PhysicMaterial's friction (dynamic = static, average combine).
pub const FRICTION: f32 = 0.6;
/// Gap kept to surfaces: a sweep starting in contact does not see that collider.
pub const SKIN: f32 = 0.01;
/// Sweeps per step: the free move, then slides along what it hit.
const MAX_SWEEPS: usize = 3;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Body {
    pub position: PVec3,
    pub velocity: PVec3,
    pub radius: f32,
    /// `Rigidbody.drag`.
    pub drag: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Step {
    /// The surface normal touched this step.
    pub contact: Option<PVec3>,
    /// The velocity going into that contact (`Collision.relativeVelocity` off static ground).
    pub impact: PVec3,
}

fn dot(a: PVec3, b: PVec3) -> f32 {
    a.x * b.x + a.y * b.y + a.z * b.z
}

fn length(v: PVec3) -> f32 {
    dot(v, v).sqrt()
}

/// The contact response: no restitution (PhysX bounces only above `bouncethreshold` with a
/// bouncy material; the default has none), friction from the normal impulse.
fn respond(v: PVec3, n: PVec3) -> PVec3 {
    let vn = dot(v, n);
    if vn >= 0.0 {
        return v;
    }
    let tangential = v - n * vn;
    let speed = length(tangential);
    let slowed = speed - FRICTION * -vn;
    if slowed <= 0.0 || speed == 0.0 {
        return PVec3::ZERO;
    }
    tangential * (slowed / speed)
}

/// `floor(x, z)`: a height the body never sinks below (the terrain), for the case the sweep
/// misses (the terrain has no thickness). Inside a terrain-ignore volume
/// (`TerrainCollisionTrigger.OnTriggerEnter` → `IgnoreCollision` with the terrain) neither the
/// terrain nor the floor holds it.
pub fn step(
    world: &PhysicsWorld,
    filter: &QueryFilter,
    floor: impl Fn(f32, f32) -> f32,
    body: &mut Body,
    dt: f32,
) -> Step {
    let through_terrain = world.terrain_ignored(body.position, body.radius);
    // Wholly under the surface (a body spawned inside the terrain) nothing holds it: it falls.
    let under = body.position.y + body.radius < floor(body.position.x, body.position.z);
    let filter = if through_terrain {
        &QueryFilter { mask: filter.mask & !(1 << rsf_physics::layers::layer::TERRAIN), ..*filter }
    } else {
        filter
    };
    let mut v = accelerate(body, dt);
    let mut contact = None;
    let mut impact = PVec3::ZERO;
    // A hit spends only part of the step: the rest moves on with the responded velocity, so a
    // body on a slope slides along it rather than stopping against it.
    let mut left = dt;
    for _ in 0..MAX_SWEEPS {
        let motion = v * left;
        let dist = length(motion);
        if dist <= 0.0 {
            break;
        }
        let dir = motion * (1.0 / dist);
        let Some(hit) = world.spherecast(body.position, dir, body.radius, dist + SKIN, filter) else {
            body.position = body.position + motion;
            break;
        };
        let travel = (hit.distance - SKIN).max(0.0);
        body.position = body.position + dir * travel;
        if travel == 0.0 {
            // Already touching: step off the surface, or the next sweep sees it again at 0.
            body.position = body.position + hit.normal * SKIN;
        }
        if contact.is_none() {
            impact = v;
        }
        v = respond(v, hit.normal);
        contact = Some(hit.normal);
        left *= 1.0 - (travel / dist).min(1.0);
    }
    let ground = floor(body.position.x, body.position.z) + body.radius + SKIN;
    if body.position.y < ground && !under && !through_terrain && !world.terrain_ignored(body.position, body.radius) {
        body.position.y = ground;
        let n = world.terrain_normal(body.position.x, body.position.z);
        if contact.is_none() {
            impact = v;
        }
        v = respond(v, n);
        contact = contact.or(Some(n));
    }
    body.velocity = v;
    Step { contact, impact }
}

/// Gravity, then `drag`'s damping, on the body's velocity.
fn accelerate(body: &Body, dt: f32) -> PVec3 {
    let mut v = body.velocity;
    v.y += GRAVITY * dt;
    v * (1.0 / (1.0 + dt * body.drag))
}

/// [`step`] for a body without colliders: it moves through everything.
pub fn fall(body: &mut Body, dt: f32) -> Step {
    body.velocity = accelerate(body, dt);
    body.position = body.position + body.velocity * dt;
    Step { contact: None, impact: PVec3::ZERO }
}
