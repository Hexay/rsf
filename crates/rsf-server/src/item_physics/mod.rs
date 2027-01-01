//! Dropped items fall and settle. Vanilla gives a `DroppedItem` a Rigidbody (drag 0.1,
//! continuous speculative collisions, `sleepThreshold` 0.05); we have no rigid-body sim, so each
//! [`ItemBody`] is a sphere integrated at a fixed step over rsf-physics sweeps (`integrate`) until
//! it rests, then dropped from the sim. A world item's pose is networked by `net_position`.
//! Deviation and tuning: docs/server/METABOLISM.md § Dropped items.

pub mod buoyant;
pub mod dragged;
pub mod dropped_item;
pub mod dropped_item_pose;
pub mod effects;
pub mod gib;
pub mod integrate;
pub mod live_physx;
pub mod live_water;
pub mod merge;
pub mod net_position;
pub mod parented;
pub mod parented_load;
mod sleeping;
pub use sleeping::is_sleeping;
pub mod pose_sync;
pub mod pose_write;
pub mod rest_pins;
pub mod stick;
#[cfg(feature = "physx")]
pub mod physx;
pub mod track;
pub mod valid_position;
pub mod velocity;
pub mod world_model;

use bevy_ecs::prelude::*;
use rsf_physics::{QueryFilter, Vec3 as PVec3};

use crate::entity::Transform;
use crate::physics::Physics;
use crate::world::WorldInfo;

/// A moving world item (removed once asleep).
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct ItemBody {
    pub velocity: PVec3,
    /// `None`: no colliders; the body falls through everything (`world_model::item_sphere`).
    pub radius: Option<f32>,
    /// The sphere's centre above the transform (a model whose pivot is not its centre).
    pub offset: f32,
    /// `Rigidbody.drag` (`DroppedItem.AIR_DRAG`).
    pub drag: f32,
    /// Seconds in contact below the sleep energy.
    pub resting: f32,
    /// In contact last step: a new contact is a collision enter (`OnCollision`).
    pub touching: bool,
}

/// A `ForceMode.VelocityChange` added right after the launch (`velocity::corpse_push`): PhysX
/// applies it at the next step; the sphere starts with it added.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct VelocityChange(pub PVec3);

/// The sphere standing in for a body's collider, and its `Rigidbody.drag`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shape {
    pub radius: f32,
    pub offset: f32,
    pub drag: f32,
}

/// `Time.fixedDeltaTime`: `Bootstrap` sets 0.0625 (`ConVar.Time.fps` 16), not Unity's 0.02.
pub const FIXED_DT: f32 = 0.0625;
/// `DroppedItem.SetupRigidbody`'s `sleepThreshold`: `Max(0.05, physics.sleepthreshold 0.01)`,
/// a mass-normalised kinetic energy.
const SLEEP_ENERGY: f32 = 0.05;
/// PhysX's wake counter: below the threshold this long, a body sleeps.
const SLEEP_AFTER: f32 = 0.4;
/// The mask `DroppedItem.SettleOnGround` traces: Default, Deployed, Vehicle World, World,
/// Construction, Terrain, Vehicle Large, Tree.
pub const MASK: i32 = 1_218_511_105;
/// A launched non-item's sphere (a fireball): `generic_world.prefab`'s bounds extent. TODO(exact):
/// the prefab's own collider (`world_model::sphere_of`).
pub const ITEM_RADIUS: f32 = 0.1;
/// `DroppedItem.AIR_DRAG`.
pub const AIR_DRAG: f32 = 0.1;
/// At most this many fixed steps per frame; a longer stall skips ahead.
const MAX_STEPS: u32 = 50;

/// The fixed time simulated so far.
#[derive(Resource, Debug, Default, Clone, Copy)]
pub struct PhysicsClock(pub f32);

/// `SetVelocity` on a new world item: it falls from its transform. A replay's recorded impacts
/// of the item (`effects::PinnedImpacts`) replace its `PhysicsEffects`, its recorded uid
/// (`merge::PinnedBody`) names it in the recorded merges, and a spill's starts at the recorded
/// spawn; a world item with recorded poses follows them (`track`). With `+rsf.physx 1` a world
/// item is a PhysX body instead, and its recorded poses are only a reference (`physx`).
pub fn launch(world: &mut World, e: Entity, velocity: PVec3) {
    launch_spinning(world, e, velocity, PVec3::ZERO);
}

/// [`launch`] with an angular velocity (only a PhysX body spins).
pub fn launch_spinning(world: &mut World, e: Entity, velocity: PVec3, spin: PVec3) {
    let now = world.get_resource_or_init::<PhysicsClock>().0;
    let physx = insert_body(world, e, velocity, spin);
    parented::server_init(world, e);
    let is_item = world.get::<crate::entity::world_item::WorldItem>(e).is_some();
    if is_item && world.get::<net_position::PositionTick>(e).is_none() {
        net_position::start(world, e);
    }
    if world.get::<effects::PinnedImpacts>(e).is_some() {
        return;
    }
    match crate::populate::pinned::impacts(world, e) {
        Some((pin, scattered)) => {
            // A spill's scatter draw is unrecorded: the body starts where vanilla's did.
            if scattered && let Some(mut tf) = world.get_mut::<Transform>(e) {
                tf.position = crate::math::Vec3::new(pin.pos[0], pin.pos[1], pin.pos[2]);
                valid_position::start(world, e);
            }
            world.entity_mut(e).insert((effects::PinnedImpacts(pin.signals.into_iter().collect()), merge::PinnedBody(pin.uid)))
        }
        None => world.entity_mut(e).insert(effects::PhysicsEffects::new(now)),
    };
    #[cfg(feature = "physx")]
    if physx {
        physx::claim_reference(world, e);
        return;
    }
    let _ = physx;
    if is_item {
        track::claim_fresh(world, e);
    }
}

/// The moving body itself; whether PhysX has it.
fn insert_body(world: &mut World, e: Entity, velocity: PVec3, spin: PVec3) -> bool {
    #[cfg(feature = "physx")]
    let physx = physx::takes(world, e);
    #[cfg(not(feature = "physx"))]
    let (physx, _) = (false, spin);
    if physx {
        #[cfg(feature = "physx")]
        physx::launch_spinning(world, e, velocity, spin);
    } else {
        // every FireBall prefab's Rigidbody has m_LinearDamping 0 (rsf-assets-scan --prefab)
        let drag = if world.get::<crate::weapons::fireball::FireBall>(e).is_some() { 0.0 } else { AIR_DRAG };
        let sphere = match world.get::<crate::entity::world_item::WorldItem>(e) {
            Some(w) => world_model::item_sphere(world, w.0.itemid, w.0.amount),
            None => Some((ITEM_RADIUS, 0.0)),
        };
        let (radius, offset) = sphere.map_or((None, 0.0), |(r, o)| (Some(r), o));
        world.entity_mut(e).insert(ItemBody {
            velocity,
            radius,
            offset,
            drag,
            resting: 0.0,
            touching: false,
        });
        valid_position::start(world, e);
    }
    physx
}

/// A corpse's or a dropped bag's rigidbody from `velocity` (no impacts, no merges): it falls
/// and rests like a world item, its pose networked every `tick_rate` (`PositionTickRate`)
/// stamped with `Time.time` (docs/server/METABOLISM.md § Dropped items). `spin` (angular
/// velocity) only moves a PhysX body.
pub fn settle(world: &mut World, e: Entity, (velocity, spin): (PVec3, PVec3), shape: Shape, tick_rate: f32) {
    world.get_resource_or_init::<PhysicsClock>();
    #[cfg(not(feature = "physx"))]
    let _ = spin;
    #[cfg(feature = "physx")]
    if physx::takes(world, e) {
        physx::launch_spinning(world, e, velocity, spin);
        net_position::start_with(world, e, tick_rate, false);
        physx::claim_reference(world, e);
        return;
    }
    let Shape { radius, offset, drag } = shape;
    let velocity = world.entity_mut(e).take::<VelocityChange>().map_or(velocity, |dv| velocity + dv.0);
    world.entity_mut(e).insert(ItemBody { velocity, radius: Some(radius), offset, drag, resting: 0.0, touching: false });
    net_position::start_with(world, e, tick_rate, false);
    track::claim_fresh(world, e);
}

/// Unity's physics phase, after the frame's FixedUpdates and before its Update: the fixed steps due by now with
/// their collision callbacks, then their recorded stand-ins (poses, impacts, merges) and what hangs on a body.
/// The bodies' `NetworkPositionTick`s are invokes (`net_position::run`, `schedule::invokes`).
/// TODO(exact): with several steps due in one frame (a free clock's stall) vanilla runs each step's FixedUpdates
/// right before it; ours runs every step's first (`schedule::fixed_steps`).
pub fn step_bodies(world: &mut World) {
    step_fixed(world);
    track::run(world);
    effects::fire_pinned(world);
    merge::fire_pinned(world);
    crate::events::heli::wreck::carry_locking_ents(world);
}

/// Gotcha: the fixed grid runs on `Time.time` (`start::time`); lockstep's `SimTime` is ~one frame
/// ahead of it and stepped a frame early (a spread fireball skipped its teleport, fix-events24).
fn step_fixed(world: &mut World) {
    let now = crate::determinism::start::time(world);
    let mut done = world.get_resource_or_init::<PhysicsClock>().0;
    // a replay boots at vanilla's Time.time: start on the fixed grid (clocks::fixed), not 50 catch-up steps
    // TODO(exact): default mode too (its item stamps move, hurt-fire-s33 probes≠ 644→660; research/car-sim-handover.md)
    #[cfg(feature = "physx")]
    if done == 0.0 && now >= FIXED_DT * MAX_STEPS as f32 && physx::enabled(world) {
        done = crate::clocks::fixed::grid_below(world, now);
    }
    let mut steps = 0;
    while done + FIXED_DT <= now && steps < MAX_STEPS {
        done += FIXED_DT;
        crate::sim::frame_times::note_fixed_step();
        crate::animal::brain::predator_prey::drag_corpses(world);
        parented::carry(world);
        #[cfg(feature = "physx")]
        physx::fixed_step(world, done);
        simulate(world, done);
        parented::after_step(world);
        crate::liquid::throw::fly(world);
        steps += 1;
    }
    if steps == MAX_STEPS {
        done = now;
    }
    world.resource_mut::<PhysicsClock>().0 = done;
    #[cfg(feature = "physx")]
    if physx::enabled(world) {
        physx::interp::apply(world);
        physx::heli_wheel_effects::update(world, now);
    }
}

/// One fixed step ending at physics time `now`.
fn simulate(world: &mut World, now: f32) {
    let physics = world.resource::<Physics>().clone();
    let filter = QueryFilter::mask(MASK);
    let mut asleep = Vec::new();
    let mut impacts = Vec::new();
    let mut moved = Vec::new();
    let mut entered = Vec::new();
    world.resource_scope(|world, info: Mut<WorldInfo>| {
        let floor = |x: f32, z: f32| info.height.height(x, z);
        type Body = (Entity, &'static mut ItemBody, &'static mut Transform, Option<&'static mut effects::PhysicsEffects>, Option<&'static mut net_position::PositionTick>, Option<&'static crate::entity::Networkable>);
        crate::entity::net_cached::with_query::<Body, (), _>(world, |q, world| for (e, mut b, mut tf, fx, tick, net) in q.iter_mut(world) {
            if let Some(mut tick) = tick {
                tick.changed = true;
            }
            let lift = rsf_physics::v3(0.0, b.offset, 0.0);
            let mut body = integrate::Body {
                position: PVec3::from(tf.position) + lift,
                velocity: b.velocity,
                radius: b.radius.unwrap_or(0.0),
                drag: b.drag,
            };
            // A rigidbody never collides with its own colliders, which follow it.
            let filter = net.map_or(filter, |n| filter.ignoring(crate::entity::colliders::owner(n.id)));
            let step = match b.radius {
                Some(_) => integrate::step(&physics.world, &filter, floor, &mut body, FIXED_DT),
                None => integrate::fall(&mut body, FIXED_DT),
            };
            tf.position = (body.position - lift).into();
            b.velocity = body.velocity;
            moved.extend(b.radius.map(|r| (e, r)));
            if step.contact.is_some() && !b.touching {
                entered.push(e);
            }
            b.touching = step.contact.is_some();
            if let Some(mut fx) = fx
                && let Some(arg) = effects::on_contact(&mut fx, now, step.contact.is_some(), step.impact, body.position)
            {
                impacts.push((e, arg));
            }
            let v = body.velocity;
            let energy = 0.5 * (v.x * v.x + v.y * v.y + v.z * v.z);
            if step.contact.is_some() && energy < SLEEP_ENERGY {
                b.resting += FIXED_DT;
            } else {
                b.resting = 0.0;
            }
            if b.resting >= SLEEP_AFTER {
                asleep.push(e);
            }
        });
    });
    for (e, arg) in impacts {
        effects::broadcast(world, e, &arg);
    }
    for &(e, _) in &moved {
        crate::entity::colliders::move_colliders(world, e);
    }
    for e in entered {
        crate::plugins::stack_hooks::world_item_collided(world, e);
    }
    merge::on_contacts(world, &moved);
    for e in asleep {
        if let (Some(n), Some(t)) = (world.get::<crate::entity::Networkable>(e), world.get::<Transform>(e)) {
            tracing::debug!("item_physics: {} at rest at {:?}", n.id.0, t.position);
        }
        if let Ok(mut e) = world.get_entity_mut(e) {
            e.remove::<ItemBody>();
        }
    }
}
