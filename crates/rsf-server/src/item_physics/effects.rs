//! `PhysicsEffects` on a falling world item: its contacts broadcast `Signal.PhysImpact` with the
//! impact strength, which the client turns into an impact sound. The component's tuning is not in
//! the truth dump; these are its field defaults [inferred: generic_world keeps them].

use std::collections::VecDeque;

use bevy_ecs::prelude::*;
use rsf_physics::Vec3 as PVec3;

/// `BaseEntity.Signal.PhysImpact`.
const PHYS_IMPACT: i32 = 13;
const MIN_TIME_BETWEEN: f32 = 0.25;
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

fn distance(a: PVec3, b: PVec3) -> f32 {
    let d = a - b;
    (d.x * d.x + d.y * d.y + d.z * d.z).sqrt()
}

/// port: PhysicsEffects.OnCollisionEnter — `physics.sendeffects` on, no ignored layers, no
/// rigidbody-weight filter, the transform's position (not the contact's). Returns the signal's
/// argument when one is due, updating the state.
#[crate::probe::hit]
pub fn on_contact(fx: &mut PhysicsEffects, now: f32, contact: bool, impact: PVec3, at: PVec3) -> Option<String> {
    let entered = contact && !fx.touching;
    fx.touching = contact;
    if !entered || now < fx.enabled_at + ENABLE_DELAY || now < fx.last_effect + MIN_TIME_BETWEEN {
        return None;
    }
    let speed = distance(impact, PVec3::ZERO);
    let magnitude = speed * 0.055 * HARDNESS_SCALE;
    let moved = distance(at, fx.last_pos) >= MIN_DIST_BETWEEN || fx.last_effect == 0.0;
    if magnitude <= IGNORE_BELOW || !moved {
        return None;
    }
    fx.last_effect = now;
    fx.last_pos = at;
    Some(magnitude.to_string())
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
    let mut due = Vec::new();
    let mut q = world.query::<(Entity, &mut PinnedImpacts)>();
    for (e, mut pin) in q.iter_mut(world) {
        while pin.0.front().is_some_and(|(t, _)| *t <= now) {
            due.extend(pin.0.pop_front().map(|(_, arg)| (e, arg)));
        }
    }
    for (e, arg) in due {
        broadcast(world, e, &arg);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_landing_signals_once_then_waits_out_its_spacing() {
        let mut fx = PhysicsEffects::new(0.0);
        let down = rsf_physics::v3(0.0, -6.2, 0.0);
        assert_eq!(on_contact(&mut fx, 0.05, true, down, PVec3::ZERO), None, "enableDelay");
        fx.touching = false;
        let first = on_contact(&mut fx, 0.35, true, down, PVec3::ZERO);
        let m: f32 = first.expect("a landing").parse().unwrap();
        assert!((m - 0.341).abs() < 1e-5, "{m}");
        assert_eq!(on_contact(&mut fx, 0.4, true, down, PVec3::ZERO), None, "still touching");
        fx.touching = false;
        let far = rsf_physics::v3(1.0, 0.0, 0.0);
        assert_eq!(on_contact(&mut fx, 0.5, true, down, far), None, "minTimeBetweenEffects");
        fx.touching = false;
        assert!(on_contact(&mut fx, 0.7, true, down, far).is_some());
    }
}
