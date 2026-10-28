//! How explosives move, one `Time.fixedDeltaTime` step at a time: a rocket's
//! `ServerProjectile.DoMovement` (gravity, a cast along the path, `ProcessHit` → impact), and a
//! thrown satchel/C4/grenade's `Rigidbody` — a swept sphere under gravity and drag that sticks to
//! the entity it meets (`TimedExplosive.OnCollision`) or comes to rest (TODO W4: bounces, rolling
//! and settling belong to the dropped-item physics).

use bevy_ecs::prelude::*;
use rsf_physics::Vec3 as PVec3;
use rsf_physics::math::unity::normalized_managed as normalized;

use super::data::BodyDef;
use super::explosive::{Explosive, fields, stick};
use super::world_object::{Parented, look_euler};
use crate::combat::data::CombatData;
use crate::entity::rpc::{client_rpc, vector_arg};
use crate::entity::{NetIndex, NetId, Networkable, Transform, colliders, network};
use crate::net::Outbox;
use crate::physics::Physics;
use crate::sim::SimTime;
use crate::truth::StringPool;

/// `Time.fixedDeltaTime` (`physics.steps` 16).
pub const FIXED_DT: f32 = 0.0625;
const GRAVITY: f32 = -9.81;
/// `ServerProjectile.mask`.
const PROJECTILE_MASK: i32 = 1_237_003_025;
/// What a thrown body collides with: the projectile mask without other physics projectiles
/// [inferred: the layer collision matrix is not in the dump].
const BODY_MASK: i32 = PROJECTILE_MASK & !(1 << 20);
/// `TimedExplosive.DoBounceEffect`'s spacing.
const BOUNCE_SPACING: f32 = 0.2;

/// A moving explosive's velocity and step clock.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct Body {
    pub velocity: PVec3,
    pub moving: bool,
    pub next_step: f32,
    pub def: BodyDef,
    /// `transform.forward` (a rocket moves along its last facing).
    pub forward: PVec3,
    pub last_bounce: f32,
    /// `Rigidbody.angularVelocity` (only a pinned fall sets it: `body_pins`).
    pub angular: PVec3,
    /// `BaseEntity.ticksSinceStopped`: position ticks sent since it came to rest.
    pub stopped_ticks: u8,
    /// Knocked loose (`UnStick`): a recorded fall may take over at its first contact.
    pub unstuck: bool,
}

/// `NetworkPositionTick` keeps calling `TransformChanged` this many ticks after a stop.
const STOPPED_TICKS: u8 = 6;

impl Body {
    /// `SetVelocity(v)` on a fresh entity (a rocket's `InitializeVelocity`).
    pub fn new(world: &World, e: Entity, velocity: PVec3) -> Self {
        let id = world.get::<Networkable>(e).map_or(0, |n| n.prefab_id);
        let def = world
            .get_resource::<CombatData>()
            .and_then(|c| c.explosives.get(&id).copied())
            .unwrap_or_default();
        let now = world.resource::<SimTime>().seconds();
        Self {
            velocity,
            moving: velocity != PVec3::ZERO || def.server_projectile.is_none(),
            next_step: super::body_pins::next_fixed_step(world),
            def,
            forward: normalized(velocity),
            last_bounce: now,
            angular: PVec3::ZERO,
            stopped_ticks: 0,
            unstuck: false,
        }
    }

    /// `SetMotionEnabled(false)`.
    pub fn stop(&mut self) {
        self.moving = false;
        self.velocity = PVec3::ZERO;
        self.angular = PVec3::ZERO;
        self.stopped_ticks = 0;
    }

    /// `SetMotionEnabled(true)` after `UnStick`: a fresh Rigidbody falls from rest.
    pub fn resume(&mut self) {
        self.moving = true;
        self.unstuck = true;
        self.stopped_ticks = 0;
    }

    /// Its position tick still runs (`syncPosition`): moving, or within `STOPPED_TICKS` of a stop.
    fn ticking(&self) -> bool {
        self.moving || self.stopped_ticks < STOPPED_TICKS
    }
}

/// The next fixed step of a body whose position tick still runs (a loop deadline).
pub fn next_due(world: &mut World) -> Option<f32> {
    world
        .query_filtered::<&Body, (With<Networkable>, Without<Parented>)>()
        .iter(world)
        .filter(|b| b.ticking())
        .map(|b| b.next_step)
        .min_by(f32::total_cmp)
}

/// Every due fixed step of every body, in net-id order: a moving one moves (its pinned fall
/// first), a resting one sends its last `STOPPED_TICKS` position ticks
/// (`BaseEntity.NetworkPositionTick`).
pub fn tick(world: &mut World) {
    let now = world.resource::<SimTime>().seconds();
    let mut due: Vec<(u64, Entity)> = world
        .query::<(Entity, &Networkable, &Body)>()
        .iter(world)
        .filter(|(_, _, b)| b.next_step <= now)
        .map(|(e, n, _)| (n.id.0, e))
        .collect();
    due.sort_unstable_by_key(|d| d.0);
    for (_, e) in due {
        while world.get::<Body>(e).is_some_and(|b| b.next_step <= now) {
            if let Some(mut b) = world.get_mut::<Body>(e) {
                b.next_step += FIXED_DT;
            }
            if world.get::<Parented>(e).is_some() {
                continue;
            }
            let Some(b) = world.get::<Body>(e).copied() else { break };
            if world.get::<super::body_pins::BodyTrack>(e).is_some() {
                super::body_pins::advance(world, e);
                moved(world, e);
            } else if b.moving {
                step(world, e);
            } else if b.stopped_ticks < STOPPED_TICKS {
                if let Some(mut b) = world.get_mut::<Body>(e) {
                    b.stopped_ticks += 1;
                }
                moved(world, e);
            }
        }
    }
}

fn creator_owner(world: &World, e: Entity) -> Option<u64> {
    let c = world.get::<Explosive>(e)?.creator?;
    world.get::<Networkable>(c).map(|n| n.id.0)
}

/// The nearest hit along `dir` that is neither the body nor its creator.
fn cast(world: &World, e: Entity, from: PVec3, dir: PVec3, radius: f32, len: f32, mask: i32) -> Option<rsf_physics::Hit> {
    let me = world.get::<Networkable>(e).map(|n| colliders::owner(n.id));
    let creator = creator_owner(world, e);
    let mut hits = Vec::new();
    let phys = world.resource::<Physics>();
    phys.game()
        .trace_all_unordered(from, dir, radius, len, mask, me, &mut hits);
    hits.into_iter()
        .filter(|h| h.owner == 0 || Some(h.owner) != creator)
        .min_by(|a, b| a.distance.total_cmp(&b.distance))
}

fn hit_entity(world: &World, h: &rsf_physics::Hit) -> Option<Entity> {
    (h.owner != 0)
        .then(|| world.resource::<NetIndex>().0.get(&NetId(h.owner)).copied())
        .flatten()
}

fn step(world: &mut World, e: Entity) {
    let Some(b) = world.get::<Body>(e).copied() else {
        return;
    };
    let pos: PVec3 = world.get::<Transform>(e).map_or(PVec3::ZERO, |t| t.position.into());
    match b.def.server_projectile {
        Some(sp) => projectile_step(world, e, b, sp, pos),
        None => rigidbody_step(world, e, b, pos),
    }
    if world.get_entity(e).is_ok() {
        moved(world, e);
    }
}

/// port: ServerProjectile.DoMovement + DoHitDetection + ProcessHit (no swim, no AI filter):
/// gravity first, the cast along the new velocity, the move along the old facing.
fn projectile_step(world: &mut World, e: Entity, mut b: Body, sp: super::data::ServerProjectileDef, pos: PVec3) {
    b.velocity.y += GRAVITY * sp.gravity_modifier * FIXED_DT;
    let dist = crate::entity::tick_history::magnitude(b.velocity) * FIXED_DT;
    let dir = normalized(b.velocity);
    if let Some(h) = cast(world, e, pos, dir, sp.radius, dist + sp.scan_range, PROJECTILE_MASK) {
        tracing::debug!(
            "projectile {pos:?} → hit owner {} (live {}) layer {:?} at {:?} ({:.2} m)",
            h.owner,
            hit_entity(world, &h).is_some(),
            h.layer,
            h.point,
            h.distance
        );
        let at = pos + b.forward * (h.distance - 0.1).max(0.0);
        set_pose(world, e, at, None);
        b.stop();
        world.entity_mut(e).insert(b);
        // port: TimedExplosive.ProjectileImpact — the hit normal, then `Explode`.
        if let Some(mut x) = world.get_mut::<Explosive>(e) {
            x.hit_normal = Some(h.normal);
        }
        return super::explosive::dud::explode(world, e);
    }
    let at = pos + b.forward * dist;
    if b.velocity != PVec3::ZERO {
        b.forward = dir;
    }
    world.entity_mut(e).insert(b);
    set_pose(world, e, at, Some(look_euler(dir)));
}

/// A rigidbody's step: gravity, PhysX damping `1 / (1 + drag·dt)`, a swept sphere; on contact
/// `TimedExplosive.OnCollision` (stick, contact explosion, bounce effect). Unstuck, it loses
/// its speed at the contact [stand-in for PhysX's response until W4's physics].
fn rigidbody_step(world: &mut World, e: Entity, mut b: Body, pos: PVec3) {
    if b.def.use_gravity {
        b.velocity.y += GRAVITY * FIXED_DT;
    }
    b.velocity = b.velocity * (1.0 / (1.0 + b.def.drag * FIXED_DT));
    let len = crate::entity::tick_history::magnitude(b.velocity) * FIXED_DT;
    let dir = normalized(b.velocity);
    let Some(h) = cast(world, e, pos, dir, b.def.radius, len, BODY_MASK) else {
        world.entity_mut(e).insert(b);
        return set_pose(world, e, pos + b.velocity * FIXED_DT, None);
    };
    if b.unstuck && super::body_pins::start(world, e, pos) {
        world.entity_mut(e).insert(b);
        return super::body_pins::advance(world, e);
    }
    let speed = crate::entity::tick_history::magnitude(b.velocity);
    let at = pos + dir * h.distance + h.normal * 0.005;
    b.stop();
    // Off a wall it drops on from a standstill; on a floor it rests.
    b.moving = h.normal.y < 0.5;
    world.entity_mut(e).insert(b);
    set_pose(world, e, at, None);
    on_collision(world, e, &h, speed, b.last_bounce);
}

/// port: TimedExplosive.OnCollision — stick (`CanStickTo`; terrain and world meshes have no
/// entity: no stick), a contact explosion 15 ms later, else the bounce effect.
fn on_collision(world: &mut World, e: Entity, h: &rsf_physics::Hit, speed: f32, last_bounce: f32) {
    let Some(f) = fields(world, e) else {
        return;
    };
    let target = hit_entity(world, h);
    if f.can_stick
        && world.get::<Parented>(e).is_none()
        && let Some(t) = target.filter(|&t| stick::can_stick_to(world, e, t))
    {
        stick::do_stick(world, e, h.point, h.normal, t);
    }
    let now = world.resource::<SimTime>().seconds();
    if f.explode_on_contact {
        if let Some(mut x) = world.get_mut::<Explosive>(e) {
            x.hit_normal = Some(h.normal);
            x.explode_at = Some(now + 0.015);
        }
        return;
    }
    if let Some(fx) = f.bounce_effect.filter(|_| now - last_bounce >= BOUNCE_SPACING && speed >= 1.0) {
        let at: PVec3 = world.get::<Transform>(e).map_or(h.point, |t| t.position.into());
        super::effects::run_broadcast(world, &fx, at, PVec3::UP);
        if let Some(mut b) = world.get_mut::<Body>(e) {
            b.last_bounce = now;
        }
    }
}

fn set_pose(world: &mut World, e: Entity, at: PVec3, rotation: Option<PVec3>) {
    if let Some(mut t) = world.get_mut::<Transform>(e) {
        t.position = at.into();
        if let Some(r) = rotation {
            t.rotation = r.into();
        }
    }
}

/// port: TimedExplosive.TransformChanged — the colliders follow, the position goes out, and the
/// predicted thrower gets `Client_BodyVelocity(linear, angular)` while `predictedBody` lives: a
/// stuck one's Rigidbody is destroyed (`DoStick` → `SetMotionEnabled(false)`) and `UnStick`'s
/// new one becomes it again.
fn moved(world: &mut World, e: Entity) {
    colliders::move_colliders(world, e);
    network::send_network_update_position(world, e);
    if world.get::<Parented>(e).is_some() {
        return;
    }
    let Some(thrower) = world.get::<Explosive>(e).and_then(|x| x.predicted_thrower) else {
        return;
    };
    let (velocity, angular) = world.get::<Body>(e).map_or((PVec3::ZERO, PVec3::ZERO), |b| (b.velocity, b.angular));
    let (Some(conn), Some(id)) = (
        world
            .get::<crate::entity::player::Player>(thrower)
            .and_then(|p| p.owner),
        world.get::<Networkable>(e).map(|n| n.id),
    ) else {
        return;
    };
    let name = world.resource::<StringPool>().get("Client_BodyVelocity");
    let mut args = vector_arg(velocity.into());
    args.extend(vector_arg(angular.into()));
    client_rpc(&mut world.resource_mut::<Outbox>(), conn, id, name, args);
}
