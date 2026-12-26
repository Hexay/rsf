//! `PhysicsEffects` on a falling world item: its contacts broadcast `Signal.PhysImpact` with the
//! impact strength, which the client turns into an impact sound. The component's tuning is
//! generic_world.prefab's (`rsf-assets-scan --prefab`), not in the truth dump.

use std::collections::VecDeque;

use bevy_ecs::prelude::*;
use rsf_physics::Vec3 as PVec3;

/// `BaseEntity.Signal.PhysImpact`.
const PHYS_IMPACT: i32 = 13;
const MIN_TIME_BETWEEN: f32 = 0.1;
const MIN_DIST_BETWEEN: f32 = 0.1;
const HARDNESS_SCALE: f32 = 1.0;
const ENABLE_DELAY: f32 = 0.1;
/// `ignoreImpactThreshold`.
const IGNORE_BELOW: f32 = 0.02;

/// A world item's `PhysicsEffects` state.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct PhysicsEffects {
    /// `enabledAt` (`OnEnable`), physics seconds.
    pub enabled_at: f32,
    /// `lastEffectPlayed`; 0 until the first.
    pub last_effect: f32,
    pub last_pos: PVec3,
    /// Touching last step: a contact this step is no new `OnCollisionEnter`.
    pub touching: bool,
}

impl PhysicsEffects {
    pub fn new(now: f32) -> Self {
        Self { enabled_at: now, last_effect: 0.0, last_pos: PVec3::ZERO, touching: false }
    }
}

use crate::math::unity::distance_v as distance;

/// [`on_collision_enter`] for the sphere integrator, which only knows whether the body touches something.
pub fn on_contact(fx: &mut PhysicsEffects, now: f32, contact: bool, impact: PVec3, at: PVec3) -> Option<String> {
    let entered = contact && !fx.touching;
    fx.touching = contact;
    if entered { on_collision_enter(fx, now, impact, at) } else { None }
}

/// port: PhysicsEffects.OnCollisionEnter — `physics.sendeffects` on, no ignored layers, no
/// rigidbody-weight filter, the transform's position (not the contact's). `impact`:
/// `Collision.relativeVelocity`. Returns the signal's argument when one is due, updating the state.
#[crate::probe::hit]
pub fn on_collision_enter(fx: &mut PhysicsEffects, now: f32, impact: PVec3, at: PVec3) -> Option<String> {
    if now < fx.enabled_at + ENABLE_DELAY || now < fx.last_effect + MIN_TIME_BETWEEN {
        return None;
    }
    let speed = f64::from(crate::math::unity::magnitude(impact));
    let magnitude = (speed * f64::from(0.055f32) * f64::from(HARDNESS_SCALE)) as f32;
    let moved = distance(at, fx.last_pos) >= MIN_DIST_BETWEEN || fx.last_effect == 0.0;
    if magnitude <= IGNORE_BELOW || !moved {
        return None;
    }
    fx.last_effect = now;
    fx.last_pos = at;
    Some(rsf_vectors::cs_format::single(magnitude))
}

/// `entity.SignalBroadcast(Signal.PhysImpact, magnitude.ToString())`.
pub fn broadcast(world: &mut World, e: Entity, arg: &str) {
    crate::entity::rpc::signal_broadcast(world, e, PHYS_IMPACT, arg, 0);
}

/// A replay's recorded `PhysImpact` signals of this body (pins' clock, argument), in time order
/// (`stream_pins` `impacts`): sent when due, in place of our contacts' for the body's whole life,
/// even once all are sent (docs/server/METABOLISM.md § Dropped items).
#[derive(Component, Debug, Clone, Default, PartialEq)]
pub struct PinnedImpacts(pub VecDeque<(f64, String)>);

/// Broadcasts the pinned impacts due by the pins' clock.
pub fn fire_pinned(world: &mut World) {
    let Some(now) = crate::populate::pinned::clock(world) else { return };
    let due = crate::entity::net_cached::with_query::<(Entity, &mut PinnedImpacts), (), _>(world, |q, w| {
        let mut due = Vec::new();
        for (e, mut pin) in q.iter_mut(w) {
            while pin.0.front().is_some_and(|(t, _)| *t <= now) {
                due.extend(pin.0.pop_front().map(|(t, arg)| (t, e, arg)));
            }
        }
        // pinned: the capture's send times order them. TODO(exact): live bodies' order is PhysX's contact dispatch (unported)
        due.sort_by(|a, b| a.0.total_cmp(&b.0));
        due
    });
    for (_, e, arg) in due {
        broadcast(world, e, &arg);
    }
}
