//! The `TriggerHurtEx` / `TriggerMovement` records of a host's prefab (`truth::triggers`): their
//! fields, whether each is on, and its colliders in world space. See [`super::hurt_ex`].

use bevy_ecs::prelude::*;
use rsf_physics::{Obb, Quat, Vec3, Volume, v3};
use serde_json::Value;

use crate::entity::Networkable;
use crate::entity::bounds::{position, rotation_of};
use crate::truth::Prefabs;
use crate::truth::triggers::{Shape, TriggerRecord};

pub(super) const TYPES: [&str; 2] = ["TriggerHurtEx", "TriggerMovement"];

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    HurtEx { repeat_rate: f32 },
    /// `movementModify.drag` (`GetMovementScale` stays 1: nothing ours calls `SetMovementScale`).
    Movement { drag: f32 },
}

/// One `damageOn*` / `effectOn*` / `hurtTypeOn*` triple.
#[derive(Debug, Clone, Default)]
pub(super) struct Damage {
    pub types: Vec<(usize, f32)>,
    pub effect: Option<String>,
    /// `HurtType.Simple`: `Hurt`, else `OnAttacked`.
    pub simple: bool,
}

#[derive(Debug, Clone)]
pub(super) struct HurtEx {
    pub repeat_rate: f32,
    pub enabled: bool,
    pub enter: Damage,
    pub timer: Damage,
    pub on_move: Damage,
    pub leave: Damage,
    /// `transform.position` of the trigger, world space.
    pub at: Vec3,
}

/// The host prefab's records of [`TYPES`], in dump order: a host's `HurtState` slots by index.
pub(super) fn records(world: &World, host: Entity) -> Vec<&TriggerRecord> {
    let Some(p) = world.get::<Networkable>(host).and_then(|n| world.resource::<Prefabs>().get(n.prefab_id)) else { return Vec::new() };
    p.components.trigger_records.iter().filter(|r| TYPES.contains(&r.ty.as_str())).collect()
}

fn f(raw: &Value, k: &str, default: f32) -> f32 {
    raw.get(k).and_then(Value::as_f64).map_or(default, |v| v as f32)
}

pub(super) fn kind(r: &TriggerRecord) -> Kind {
    if r.ty == TYPES[0] {
        Kind::HurtEx { repeat_rate: f(&r.raw, "repeatRate", 0.1) }
    } else {
        Kind::Movement { drag: r.raw.get("movementModify").map_or(0.0, |m| f(m, "drag", 0.0)) }
    }
}

fn damage(raw: &Value, event: &str) -> Damage {
    let entry = |d: &Value| Some((crate::truth::fields::damage_type(d.get("type")?.as_str()?)?, d.get("amount")?.as_f64()? as f32));
    let list = raw.get(format!("damageOn{event}")).and_then(Value::as_array);
    Damage {
        types: list.into_iter().flatten().filter_map(entry).collect(),
        effect: raw.get(format!("effectOn{event}")).and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_owned),
        simple: raw.get(format!("hurtTypeOn{event}")).and_then(Value::as_str) != Some("IncludeBleedingAndScreenShake"),
    }
}

/// The `damageEnabled` the host's own FixedUpdate writes each step: BradleyAPC.DoPhysicsMove
/// (`impactDamager`) and MagnetCrane.VehicleFixedUpdate (`magnetDamage`: on and `Reserved8`, the
/// moving-input flag; ours ports no crane input, so it stays off). TODO(exact): the crane's magnet
/// trigger rides the animated arm; ours places it at the template pose.
fn owner_enabled(world: &World, host: Entity) -> bool {
    use crate::base::flags::{ON, RESERVED8, has};
    if let Some(b) = world.get::<crate::events::bradley::Bradley>(host) {
        return crate::math::unity::magnitude(b.vel) > 2.0;
    }
    let crane = world.get::<Networkable>(host).and_then(|n| world.resource::<Prefabs>().get(n.prefab_id)).is_some_and(|p| p.is("MagnetCrane"));
    !crane || (has(world, host, ON) && has(world, host, RESERVED8))
}

/// A HurtEx record's fields at the host's current pose. No dumped HurtEx sets `LOSCheck`.
pub(super) fn hurt_ex(world: &World, host: Entity, r: &TriggerRecord) -> HurtEx {
    HurtEx {
        repeat_rate: f(&r.raw, "repeatRate", 0.1),
        enabled: r.raw.get("damageEnabled").and_then(Value::as_bool).unwrap_or(true) && owner_enabled(world, host),
        enter: damage(&r.raw, "Enter"),
        timer: damage(&r.raw, "Timer"),
        on_move: damage(&r.raw, "Move"),
        leave: damage(&r.raw, "Leave"),
        at: trigger_position(world, host, r),
    }
}

/// The trigger GameObject's world position. TODO(exact): until truthdata4 dumps `$position`, the
/// first collider's centre (a cactus's effect sits ~0.2 m off vanilla's).
pub(super) fn trigger_position(world: &World, host: Entity, r: &TriggerRecord) -> Vec3 {
    let local = r.position.unwrap_or_else(|| match r.colliders.first() {
        Some(Shape::Box { center, .. } | Shape::Sphere { center, .. } | Shape::Capsule { center, .. }) => *center,
        None => Vec3::ZERO,
    });
    position(world, host).unwrap_or_default() + rotation_of(world, host).rotate(local)
}

/// Whether the record's GameObject is active now. TODO(exact): fires' `enabled/` child follows
/// `Flags.On` by an `EntityFlag_Toggle` ours hardcodes (as `base::heat`) until truthdata4 dumps it.
pub(super) fn on(world: &World, host: Entity, r: &TriggerRecord) -> bool {
    r.active && (!r.path.split('/').any(|s| s == "enabled") || crate::base::flags::has(world, host, crate::base::flags::ON))
}

/// How far from the host's origin the record's colliders reach.
pub(super) fn reach(r: &TriggerRecord) -> f32 {
    let one = |s: &Shape| match *s {
        Shape::Box { center, size, .. } => center.length() + size.length() * 0.5,
        Shape::Sphere { center, radius } => center.length() + radius,
        Shape::Capsule { center, radius, height, .. } => center.length() + height * 0.5 + radius,
    };
    r.colliders.iter().map(one).fold(0.0, f32::max)
}

fn volume(pos: Vec3, rot: Quat, s: &Shape) -> Volume {
    match *s {
        Shape::Box { center, rotation, size } => Volume::Box(Obb { center: pos + rot.rotate(center), rotation: rot.mul_native(rotation), half: size * 0.5 }),
        Shape::Sphere { center, radius } => Volume::Sphere { center: pos + rot.rotate(center), radius },
        Shape::Capsule { center, rotation, radius, height, direction } => {
            let axis = [v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0), v3(0.0, 0.0, 1.0)][usize::from(direction.min(2))];
            let dir = rot.mul_native(rotation).rotate(axis);
            let (c, h) = (pos + rot.rotate(center), (height * 0.5 - radius).max(0.0));
            Volume::Capsule { a: c - dir * h, b: c + dir * h, radius }
        }
    }
}

/// The record's colliders at the host's pose.
pub(super) fn volumes(world: &World, host: Entity, r: &TriggerRecord) -> Vec<Volume> {
    let pos = position(world, host).unwrap_or_default();
    let rot = rotation_of(world, host);
    r.colliders.iter().map(|s| volume(pos, rot, s)).collect()
}
