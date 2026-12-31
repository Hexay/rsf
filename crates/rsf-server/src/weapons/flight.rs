//! How explosives move, one `Time.fixedDeltaTime` step at a time: a rocket's or shell's
//! `ServerProjectile.DoMovement` (`weapons::server_projectile`), and a thrown satchel/C4/grenade's
//! `Rigidbody` — a swept sphere under gravity and drag that sticks to the entity it meets
//! (`TimedExplosive.OnCollision`) or comes to rest; with `+rsf.physx 1` that Rigidbody is a PhysX
//! body (`item_physics::physx::thrown`).

use bevy_ecs::prelude::*;
use rsf_physics::Vec3 as PVec3;
use rsf_physics::math::unity::normalized_managed as normalized;

use super::data::BodyDef;
use super::explosive::{Explosive, stick};
use super::world_object::Parented;
use crate::combat::data::CombatData;
use crate::entity::net_cached::with_query;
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
pub(super) const PROJECTILE_MASK: i32 = 1_237_003_025;
/// What a thrown body's Rigidbody collides with: its layer's row of the layer matrix. Its layer is
/// explosives.json's root one, else its colliders' (a cassette recorder).
fn body_mask(world: &World, e: Entity) -> i32 {
    let combat = world.resource::<CombatData>();
    let Some(m) = combat.layers else { panic!("thrown body without the layer matrix: CombatData not from combat::data::from_config") };
    let id = world.get::<Networkable>(e).map_or(0, |n| n.prefab_id);
    let own = combat.explosives.get(&id).and_then(|d| d.layer);
    let layer = own.or_else(|| {
        let parts = world.resource::<Physics>().library.prefab(id)?;
        let l = parts.first()?.layer;
        parts.iter().all(|p| p.layer == l).then_some(u32::from(l))
    });
    // TODO(exact): a body whose colliders span layers filters per shape; the sphere has one
    layer.map_or(-1, |l| m[l as usize] as i32)
}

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
    /// A mortar shell's `lateralAcceleration` and `curveTimeRemaining`
    /// (`server_projectile::start_lateral_curve`).
    pub lateral: Option<(PVec3, f32)>,
    /// `TimedExplosive.hadRB`: `SetMotionEnabled(false)` took its Rigidbody away once.
    pub had_rb: bool,
    /// `transform.hasChanged` since its last position tick (a PhysX body's, `physx::thrown`).
    pub changed: bool,
    /// Its first rigidbody step ran (`weapons::start_contact` is checked there).
    pub started: bool,
}

/// `NetworkPositionTick` keeps calling `TransformChanged` this many ticks after a stop.
const STOPPED_TICKS: u8 = 6;

impl Body {
    /// `SetVelocity(v)` on a fresh entity (a rocket's `InitializeVelocity`); at rest it faces its
    /// `transform.forward`.
    pub fn new(world: &World, e: Entity, velocity: PVec3) -> Self {
        let id = world.get::<Networkable>(e).map_or(0, |n| n.prefab_id);
        let def = world
            .get_resource::<CombatData>()
            .and_then(|c| c.explosives.get(&id).copied())
            .unwrap_or_default();
        let now = world.resource::<SimTime>().seconds();
        let forward = if velocity == PVec3::ZERO {
            crate::math::unity::rotate(crate::entity::bounds::transform_rotation(world, e), crate::math::unity::FORWARD)
        } else {
            super::server_projectile::facing(velocity).1
        };
        Self {
            velocity,
            // ServerProjectile.FixedUpdate moves it until `impacted`, even from rest (a console spawn)
            moving: true,
            next_step: super::body_pins::next_fixed_step(world),
            def,
            forward,
            last_bounce: now,
            angular: PVec3::ZERO,
            stopped_ticks: 0,
            unstuck: false,
            lateral: None,
            had_rb: false,
            changed: false,
            started: false,
        }
    }

    /// `SetMotionEnabled(false)`.
    pub fn stop(&mut self) {
        self.moving = false;
        self.velocity = PVec3::ZERO;
        self.angular = PVec3::ZERO;
        self.stopped_ticks = 0;
        self.had_rb = true;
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
    with_query::<&Body, (With<Networkable>, Without<Parented>), _>(world, |q, world| {
        q.iter(world).filter(|b| b.ticking()).map(|b| b.next_step).min_by(f32::total_cmp)
    })
}

/// Every due fixed step of every body, in net-id order: a moving one moves (its pinned fall
/// first), a resting one sends its last `STOPPED_TICKS` position ticks
/// (`BaseEntity.NetworkPositionTick`).
pub fn tick(world: &mut World) {
    super::body_pins::apply_lag(world);
    let now = world.resource::<SimTime>().seconds();
    let mut due: Vec<(u64, Entity)> = with_query::<(Entity, &Networkable, &Body), (), _>(world, |q, world| {
        q.iter(world).filter(|(_, _, b)| b.next_step <= now).map(|(e, n, _)| (n.id.0, e)).collect()
    });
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
                #[cfg(feature = "physx")]
                if crate::item_physics::physx::thrown::position_tick(world, e) {
                    continue;
                }
                step(world, e);
            } else if b.stopped_ticks < STOPPED_TICKS {
                if let Some(mut b) = world.get_mut::<Body>(e) {
                    b.stopped_ticks += 1;
                }
                if world.get::<crate::item_physics::net_position::PositionTick>(e).is_none() {
                    moved(world, e);
                }
            }
        }
    }
}

fn net_owner(world: &World, e: Option<Entity>) -> Option<u64> {
    world.get::<Networkable>(e?).map(|n| n.id.0)
}

/// The collider owners a body never meets: itself, its creator, its `ignoreEntity`.
fn skip_owners(world: &World, e: Entity) -> [Option<u64>; 3] {
    let me = world.get::<Networkable>(e).map(|n| colliders::owner(n.id));
    let x = world.get::<Explosive>(e);
    [me, net_owner(world, x.and_then(|x| x.creator)), net_owner(world, x.and_then(|x| x.ignore))]
}

/// The nearest hit along `new Ray(from, dir)` that is not the body, its creator or its
/// `ignoreEntity`.
pub(super) fn cast(world: &World, e: Entity, from: PVec3, dir: PVec3, radius: f32, len: f32, mask: i32) -> Option<rsf_physics::Hit> {
    let dir = normalized(dir);
    let [me, creator, ignore] = skip_owners(world, e);
    let mut hits = Vec::new();
    let phys = world.resource::<Physics>();
    phys.game()
        .trace_all_unordered(from, dir, radius, len, mask, me, &mut hits);
    hits.into_iter()
        .filter(|h| h.owner == 0 || (Some(h.owner) != creator && Some(h.owner) != ignore))
        .min_by(|a, b| a.distance.total_cmp(&b.distance))
}

pub(super) fn hit_entity(world: &World, h: &rsf_physics::Hit) -> Option<Entity> {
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
        Some(sp) => super::server_projectile::fixed_update(world, e, b, sp, pos),
        None => rigidbody_step(world, e, b, pos),
    }
    if world.get_entity(e).is_ok() {
        moved(world, e);
    }
}

/// A rigidbody's step: gravity, PhysX damping `1 / (1 + drag·dt)`, a swept sphere; on contact
/// `TimedExplosive.OnCollision` (stick, contact explosion, bounce effect). It loses its speed at
/// the contact [stand-in for PhysX's response until W4's physics], unless a recorded fall
/// (`body_pins`, replays only) takes over there.
fn rigidbody_step(world: &mut World, e: Entity, mut b: Body, pos: PVec3) {
    // Vanilla's fall met its contact here, whether or not our sweep meets one: an unstick a
    // few centimetres off vanilla's misses the ledge vanilla's corner caught (M5 C4 8853).
    let last_step = b.next_step - 2.0 * FIXED_DT;
    if super::body_pins::pinned_contact(world, e, b, pos, last_step, f64::from(FIXED_DT) / 2.0) {
        return;
    }
    if b.def.use_gravity {
        b.velocity.y += GRAVITY * FIXED_DT;
    }
    b.velocity = b.velocity * (1.0 / (1.0 + b.def.drag * FIXED_DT));
    let len = crate::entity::tick_history::magnitude(b.velocity) * FIXED_DT;
    let dir = normalized(b.velocity);
    let mask = body_mask(world, e);
    let mut hits = if b.started { Vec::new() } else { super::start_contact::start_contacts(world, pos, dir, b.def.radius, mask, skip_owners(world, e)) };
    b.started = true;
    if hits.is_empty() {
        // the sphere still finds what the box starts in, which its sweep leaves out
        let boxed = super::box_sweep::first_hit(world, e, pos, dir, len, mask, skip_owners(world, e));
        hits.extend(boxed.into_iter().chain(cast(world, e, pos, dir, b.def.radius, len, mask)).min_by(|a, b| a.distance.total_cmp(&b.distance)));
    }
    let Some(&h) = hits.first() else {
        world.entity_mut(e).insert(b);
        return set_pose(world, e, pos + b.velocity * FIXED_DT, None);
    };
    if super::body_pins::pinned_contact(world, e, b, pos, b.next_step - FIXED_DT, super::body_pins::MATCH_WINDOW) {
        return;
    }
    let speed = crate::entity::tick_history::magnitude(b.velocity);
    let at = pos + dir * h.distance + h.normal * 0.005;
    b.stop();
    // Off a wall it drops on from a standstill; on a floor it rests.
    b.moving = h.normal.y < 0.5;
    world.entity_mut(e).insert(b);
    set_pose(world, e, at, None);
    for h in hits {
        let target = hit_entity(world, &h);
        if crate::deployable::media::recorder::is_recorder(world, e) {
            let c = crate::children::bone_id::HitCollider::of(world, h.collider);
            crate::deployable::media::recorder::on_collision(world, e, (h.point, h.normal, c), target);
            continue;
        }
        let last_bounce = world.get::<Body>(e).map_or(b.last_bounce, |b| b.last_bounce);
        stick::on_collision(world, e, &h, target, speed, last_bounce);
    }
}

pub(super) fn set_pose(world: &mut World, e: Entity, at: PVec3, rotation: Option<PVec3>) {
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
#[crate::probe::hit]
pub(crate) fn moved(world: &mut World, e: Entity) {
    // a thrown non-fixed-time prefab (cassette recorder): its own 0.1 s invoke sends (`thrown::create`)
    if let Some(mut tick) = world.get_mut::<crate::item_physics::net_position::PositionTick>(e) {
        tick.changed = true;
        colliders::move_colliders(world, e);
        return;
    }
    // base.TransformChanged's InvalidateNetworkCache (BaseEntity.cs:3143)
    crate::entity::net_cache::invalidate(world, e);
    if world.get::<crate::entity::groups::GlobalBroadcast>(e).is_none() && !crate::entity::valid_bounds::test(world, e) {
        crate::entity::position_net::on_invalid_position(world, e);
        return;
    }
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
