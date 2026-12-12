//! The [`TYPES`] records of a host's prefab (`truth::triggers`): their fields, whether each is on,
//! and its colliders in world space. See [`super::hurt_ex`].

use bevy_ecs::prelude::*;
use rsf_physics::{Vec3, Volume};
use serde_json::Value;

use crate::entity::Networkable;
use crate::entity::trigger_frame::trigger_frame;
use crate::truth::Prefabs;
use crate::truth::triggers::{Shape, TriggerRecord};

pub(super) const TYPES: [&str; 4] = ["TriggerHurtEx", "TriggerMovement", "TriggerMount", "TriggerLadder"];

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    HurtEx { repeat_rate: f32 },
    /// `movementModify.drag` (`GetMovementScale` stays 1: nothing ours calls `SetMovementScale`).
    Movement { drag: f32 },
    Mount,
    Ladder,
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
    match r.ty.as_str() {
        "TriggerHurtEx" => Kind::HurtEx { repeat_rate: f(&r.raw, "repeatRate", 0.1) },
        "TriggerMount" => Kind::Mount,
        "TriggerLadder" => Kind::Ladder,
        _ => Kind::Movement { drag: r.raw.get("movementModify").map_or(0.0, |m| f(m, "drag", 0.0)) },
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
        at: r.world_position(&trigger_frame(world, host)),
    }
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

/// The record's colliders at the host's pose.
pub(super) fn volumes(world: &World, host: Entity, r: &TriggerRecord) -> Vec<Volume> {
    r.world_volumes(&trigger_frame(world, host))
}
