//! Parachute's server state (not saved): `mountTime`, `startHeight`, `distanceTravelled`,
//! `lastPosition`, `lerpedInput`. The flight (VehicleFixedUpdate's forces) and its collisions
//! (OnCollisionEnter → `collisionDeath`) are the force sim's (S14): ours never collides a parachute,
//! so those keep their defaults. The pose read here is whatever ours holds (pinned on replays).

use bevy_ecs::prelude::*;
use rsf_physics::Vec3;

use crate::base::flags::{RESERVED1, RESERVED2, RESERVED3, RESERVED4};
use crate::deployable::ctx;
use crate::entity::player::Player;
use crate::entity::player::buttons::{BACKWARD, FORWARD, LEFT, RIGHT};
use crate::probe::{V, inventory};

/// `mountTime` as its TimeSince stamp (`Time.time`); every field starts at 0.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct Parachute {
    pub mount_stamp: f32,
    pub start_height: f32,
    pub distance_travelled: f32,
    pub last_position: Vec3,
    pub lerped_input: [f32; 2],
}

macro_rules! fields {
    ($($path:literal => $f:ident;)*) => {$(
        inventory::submit! {
            crate::watch::Field {
                path: $path,
                read: |w, e| is(w, e).then(|| crate::vector::Leaf::to_v(&w.get::<Parachute>(e).copied().unwrap_or_default().$f, w)),
                set: Some(|w, e, v| {
                    let x = crate::vector::Leaf::from_json(v, w)?;
                    edit(w, e, |p| p.$f = x);
                    Ok(())
                }),
            }
        }
    )*};
}

// a vector's pre sets them on a parachute that has no state yet
fields! {
    "mountTime" => mount_stamp;
    "startHeight" => start_height;
    "distanceTravelled" => distance_travelled;
    "lastPosition" => last_position;
    "lerpedInput" => lerped_input;
}

macro_rules! fixed {
    ($($path:literal => $v:expr;)*) => {$(
        inventory::submit! {
            crate::watch::Field { path: $path, read: |w, e| is(w, e).then(|| $v), set: None }
        }
    )*};
}

fixed! {
    "collisionDeath" => V::Bool(false);
    "collisionImpulse" => V::Floats(vec![0.0; 3]);
    "collisionLocalPos" => V::Floats(vec![0.0; 3]);
}

macro_rules! prefab_consts {
    ($($path:literal),*) => {$(
        inventory::submit! {
            crate::watch::Field { path: $path, read: |w, e| is(w, e).then(|| prefab_f32(w, e, $path)).flatten().map(V::F32), set: None }
        }
    )*};
}

prefab_consts!("ConditionLossPerUse", "DeployAnimationLength", "HurtAmount", "HurtDeployTime");

inventory::submit! {
    crate::watch::Field {
        path: "<PlayHeavyLandingAnimation>k__BackingField",
        read: |w, e| w.get::<Player>(e).map(|p| V::Bool(p.heavy_landing)),
        set: Some(|w, e, v| {
            let b = <bool as crate::vector::FromValue>::from_value(v).ok_or_else(|| format!("can't decode {v}"))?;
            match w.get_mut::<Player>(e) {
                Some(mut p) => p.heavy_landing = b,
                // an NPC (no Player) keeps the default: only a parachute's rider sets it
                None if !b => {}
                None => return Err("no Player".into()),
            }
            Ok(())
        }),
    }
}

pub fn is(world: &World, e: Entity) -> bool {
    ctx::is(world, e, "Parachute")
}

/// The state's home, inserted with the entity (a later insert would move its archetype mid-replay).
pub fn server_init(world: &mut World, e: Entity) {
    if is(world, e) {
        world.entity_mut(e).insert_if_new(Parachute::default());
    }
}

pub(super) fn prefab_f32(world: &World, e: Entity, name: &str) -> Option<f32> {
    ctx::prefab(world, e)?.io.as_ref()?.get(name)?.as_f64().map(|v| v as f32)
}

fn time(world: &World) -> f32 {
    crate::determinism::start::time(world)
}

fn edit<R>(world: &mut World, e: Entity, f: impl FnOnce(&mut Parachute) -> R) -> R {
    f(world.entity_mut(e).entry::<Parachute>().or_default().get_mut().as_mut())
}

/// `(float)mountTime`.
pub fn mount_time(world: &World, e: Entity) -> f32 {
    time(world) - world.get::<Parachute>(e).map_or(0.0, |p| p.mount_stamp)
}

/// port: Parachute.PlayerMounted — `mountTime`, `startHeight`, `distanceTravelled`; the body's
/// `linearVelocity = player.estimatedVelocity` and `canTriggerParent` are not modelled.
#[crate::probe::hit]
pub fn player_mounted(world: &mut World, seat: Entity) {
    let v = super::base_vehicle::vehicle_parent(world, seat).unwrap_or(seat);
    if !is(world, v) {
        return;
    }
    let (now, y) = (time(world), crate::entity::bounds::position(world, v).map_or(0.0, |p| p.y));
    edit(world, v, |p| {
        p.mount_stamp = now;
        p.start_height = y;
        p.distance_travelled = 0.0;
    });
}

/// port: Parachute.PlayerServerInput (via BaseVehicleSeat's forward) — the distance walk
/// (`lastPosition` is never reset, so the first input after a mount adds the leg from the previous
/// one, or from the origin), a water dismount, then past `DeployAnimationLength` `lerpedInput` and
/// the input flags R1–R4 (one update). ColliderAnimator's floats are not modelled.
#[crate::probe::hit]
pub fn player_server_input(world: &mut World, player: Entity, seat: Entity) {
    let v = super::base_vehicle::vehicle_parent(world, seat).unwrap_or(seat);
    if !is(world, v) {
        return;
    }
    if let Some(mut p) = world.get_mut::<Player>(player) {
        p.heavy_landing = true;
    }
    let pos = crate::entity::bounds::position(world, v).unwrap_or_default();
    edit(world, v, |p| {
        p.distance_travelled += crate::stability::socket::distance(p.last_position, pos);
        p.last_position = pos;
    });
    if crate::liquid::water::test(world, pos) {
        // BaseVehicle.DismountAllPlayers over its mount points: a parachute has the one
        super::dismount::dismount_all_players(world, seat);
        return;
    }
    if prefab_f32(world, v, "DeployAnimationLength").is_none_or(|d| mount_time(world, v) < d) {
        return;
    }
    let held = world.get::<Player>(player).map_or(0, |p| p.buttons.0);
    let target = input_vector(world, player, held);
    let t = (world.resource::<crate::sim::SimTime>().delta * 5.0).clamp(0.0, 1.0);
    edit(world, v, |p| {
        let l = p.lerped_input;
        p.lerped_input = [l[0] + (target[0] - l[0]) * t, l[1] + (target[1] - l[1]) * t];
    });
    let mut changed = false;
    for (flag, button) in [(RESERVED1, FORWARD), (RESERVED2, BACKWARD), (RESERVED3, LEFT), (RESERVED4, RIGHT)] {
        changed |= ctx::set_local(world, v, flag, held & button != 0);
    }
    if changed {
        ctx::update(world, v);
    }
}

/// `ProcessInputVector(inputState, player)`: zero with a held entity; opposite keys cancel.
fn input_vector(world: &World, player: Entity, held: i32) -> [f32; 2] {
    if crate::entity::holster::active_held(world, player).is_some() {
        return [0.0, 0.0];
    }
    let axis = |pos: i32, neg: i32| match (held & pos != 0, held & neg != 0) {
        (true, false) => 1.0,
        (false, true) => -1.0,
        _ => 0.0,
    };
    [axis(RIGHT, LEFT), axis(FORWARD, BACKWARD)]
}
