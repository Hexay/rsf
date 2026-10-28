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
/// misses (the terrain has no thickness).
pub fn step(
    world: &PhysicsWorld,
    filter: &QueryFilter,
    floor: impl Fn(f32, f32) -> f32,
    body: &mut Body,
    dt: f32,
) -> Step {
    let mut v = body.velocity;
    v.y += GRAVITY * dt;
    v = v * (1.0 / (1.0 + dt * body.drag));
    let motion = v * dt;
    let dist = length(motion);
    let mut contact = None;
    let mut impact = PVec3::ZERO;
    if dist > 0.0 {
        let dir = motion * (1.0 / dist);
        match world.spherecast(body.position, dir, body.radius, dist + SKIN, filter) {
            Some(hit) => {
                body.position = body.position + dir * (hit.distance - SKIN).max(0.0);
                impact = v;
                v = respond(v, hit.normal);
                contact = Some(hit.normal);
            }
            None => body.position = body.position + motion,
        }
    }
    let ground = floor(body.position.x, body.position.z) + body.radius + SKIN;
    if body.position.y < ground {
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
