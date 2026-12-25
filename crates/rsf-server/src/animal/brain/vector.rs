//! The vector bench's side of a brain (`crate::vector::gen2`): a brain on a pre animal or
//! scientist, and the Gen2 component fields a vector records, keyed by vanilla component type and
//! field (the component's `_components.<i>` index differs per prefab).

use bevy_ecs::prelude::*;
use serde_json::Value;

use super::gen2::{Gen2, NO_HOST, with_gen2};
use super::{Ai, class_of, give_brain};
use crate::npc::sci2::zones;
use crate::probe::V;
use crate::vector::FromValue;

#[path = "vector_sense.rs"]
mod sense;

#[path = "vector_fields.rs"]
pub(crate) mod fields;

#[path = "vector_invoke.rs"]
mod invoke;

#[path = "vector_dead.rs"]
pub(crate) mod dead;

/// Components whose recorded fields live on the brain.
pub const PARTS: [&str; 5] = ["SenseComponent", "RustNavMeshAgent", "NPCNetworking", "NPCEncounterTimer", ZONE];

const ZONE: &str = "NpcZoneComponent";
const ABANDONED: &str = "hasAbandonnedZone";

/// `RustNavMeshAgent.Speeds.Sprint`, the index of `sprintSpeed` in the agent's speeds.
const SPRINT: usize = 4;

/// A brain on `e` (as InitShared leaves it, at its transform's pose), when `Ai` covers its class
/// or it is a `ScientistNPC2`.
pub fn attach(world: &mut World, e: Entity) -> bool {
    let Some(tf) = world.get::<crate::entity::Transform>(e).cloned() else { return false };
    let r = crate::entity::bounds::rotation_of(world, e);
    world.resource_scope::<Ai, _>(|w, mut ai| {
        let Some(prefab) = class_of(w, &ai, e) else {
            return crate::npc::sci2::bench_attach(w, e, ai.nav.as_mut().map(|n| &*n.get_mut()), [r.x, r.y, r.z, r.w]);
        };
        give_brain(w, &mut ai, e, prefab, [tf.position.x, tf.position.y, tf.position.z], [r.x, r.y, r.z, r.w]);
        true
    })
}

fn f32_of(v: &Value) -> Result<f32, String> {
    f32::from_value(v).ok_or_else(|| format!("not a float: {v}"))
}

fn agent<'a>(p: &'a mut Gen2) -> Result<&'a mut rsf_ai::agent::Agent, String> {
    p.agent.as_mut().ok_or_else(|| "brain has no agent (no navmesh)".to_owned())
}

/// Writes `ty.field` on `e`'s brain; `None` = not a brain field (the `watch::Field` registry's).
pub fn set(world: &mut World, e: Entity, ty: &str, field: &str, v: &Value) -> Option<Result<(), String>> {
    if ty == "SenseComponent" && sense::is_key(field) {
        let r = with_gen2(world, e, |_, _, mut p| sense::set(&mut p, field, v));
        return Some(r.unwrap_or_else(|| Err(NO_HOST.into())));
    }
    if ty == ZONE && field == ABANDONED {
        let set = |b| zones::with_kept(world, e, |k| k.component.has_abandoned_zone = b).ok_or_else(|| NO_HOST.to_owned());
        return Some(v.as_bool().ok_or_else(|| format!("not a bool: {v}")).and_then(set));
    }
    if let Some(r) = fields::row(fields::LIVESTOCK, field).filter(|_| ty == "LivestockAnimal") {
        return Some(super::livestock::with_owner(world, e, |l| (r.2)(l, v)).unwrap_or_else(|| Err("no livestock FSM host".into())));
    }
    if let Some(r) = fields::parts_row(ty, field) {
        return Some(super::with_parts(world, e, |_, _, p| (r.2)(p, v)).unwrap_or_else(|| Err(NO_HOST.into())));
    }
    if let Some(r) = fields::agent_row(field).filter(|_| ty == "RustNavMeshAgent") {
        return Some(with_gen2(world, e, |_, _, mut p| agent(&mut p).and_then(|a| (r.2)(a, v))).unwrap_or_else(|| Err(NO_HOST.into())));
    }
    if let Some(r) = fields::row(fields::SENSES, field).filter(|_| ty == "SenseComponent") {
        return Some(with_gen2(world, e, |_, _, p| (r.2)(p.senses, v)).unwrap_or_else(|| Err(NO_HOST.into())));
    }
    read_one(None, ty, field)?;
    let (ty, field) = (ty.to_owned(), field.to_owned());
    let r = with_gen2(world, e, move |_, _, mut p| -> Result<(), String> {
        match (ty.as_str(), field.as_str()) {
            ("SenseComponent", "Target") => p.senses.target = Some(v.as_u64().ok_or_else(|| format!("not a net id: {v}"))?),
            ("SenseComponent", "lastTargetTime") => p.senses.last_target_time = Some(f64::from_value(v).ok_or_else(|| format!("not a double: {v}"))?),
            ("RustNavMeshAgent", "currentSpeed") => agent(&mut p)?.speed = f32_of(v)?,
            ("RustNavMeshAgent", "sprintSpeed") => agent(&mut p)?.p.speeds[SPRINT] = f32_of(v)?,
            ("RustNavMeshAgent", "overrideDirectionWS") => {
                let d = rsf_physics::Vec3::from_value(v).ok_or_else(|| format!("not a vector: {v}"))?;
                agent(&mut p)?.override_dir = Some([d.x, d.y, d.z]);
            }
            ("NPCNetworking", "_agent.desiredSwimDepth.currentValue") => agent(&mut p)?.ext.desired_swim_depth = f32_of(v)?,
            ("SenseComponent", "_agent.desiredSwimDepth.currentValue") => {
                p.senses.agent_cached = !v.is_null();
                if !v.is_null() {
                    agent(&mut p)?.ext.desired_swim_depth = f32_of(v)?;
                }
            }
            _ => unreachable!("read_one names the fields"),
        }
        Ok(())
    });
    Some(r.unwrap_or_else(|| Err(NO_HOST.into())))
}

/// `ty.field` off `p` (`None` parts: whether it is a brain field at all); `None` = not one.
fn read_one(p: Option<&Gen2>, ty: &str, field: &str) -> Option<V> {
    let agent = p.and_then(Gen2::agent);
    let f = |x: Option<f32>| x.map_or(V::Null, V::F32);
    Some(match (ty, field) {
        ("SenseComponent", "Target") => p.and_then(|p| p.senses.target).map_or(V::Null, V::Id),
        ("SenseComponent", "lastTargetTime") => p.and_then(|p| p.senses.last_target_time).map_or(V::Null, V::F64),
        ("RustNavMeshAgent", "currentSpeed") => f(agent.map(|a| a.speed)),
        ("RustNavMeshAgent", "sprintSpeed") => f(agent.map(|a| a.p.speeds[SPRINT])),
        ("RustNavMeshAgent", "overrideDirectionWS") => agent.and_then(|a| a.override_dir).map_or(V::Null, |d| V::Floats(d.to_vec())),
        ("NPCNetworking", "_agent.desiredSwimDepth.currentValue") => f(agent.map(|a| a.ext.desired_swim_depth)),
        // SenseComponent's `_agent` is a lazy cache of the same agent (`agent_cached`)
        ("SenseComponent", "_agent.desiredSwimDepth.currentValue") => f(agent.filter(|_| p.is_some_and(|p| p.senses.agent_cached)).map(|a| a.ext.desired_swim_depth)),
        ("RustNavMeshAgent", _) => fields::agent_row(field).map(|r| agent.map_or(V::Null, |a| (r.1)(a)))?,
        ("SenseComponent", _) => fields::row(fields::SENSES, field).map(|r| p.map_or(V::Null, |p| (r.1)(p.senses)))?,
        _ => return None,
    })
}

/// A livestock entity node's `field` onto `e`'s owner state; `None`: no owner field or no owner.
pub fn set_owner(world: &World, e: Entity, field: &str, v: &Value) -> Option<Result<(), String>> {
    let r = fields::row(fields::LIVESTOCK, field)?;
    super::livestock::with_owner(world, e, |l| (r.2)(l, v))
}

/// The owner fields among `keys` of `e`; `None`: `e` has no owner state.
pub fn read_owner(world: &World, e: Entity, keys: &[&str]) -> Option<serde_json::Map<String, Value>> {
    let rows: Vec<_> = keys.iter().filter_map(|k| Some((*k, fields::row(fields::LIVESTOCK, k)?))).collect();
    super::livestock::with_owner(world, e, |l| rows.iter().map(|(k, r)| ((*k).to_owned(), (r.1)(l).json())).collect())
}

/// `NpcZoneComponent.field`; the tap can't write an `NpcZone`, only its marker or a path into it.
fn read_zone(k: &zones::Kept, field: &str) -> Option<V> {
    Some(match field {
        ABANDONED => V::Bool(k.component.has_abandoned_zone),
        "<zone>k__BackingField" => k.position().map_or(V::Null, |_| V::Json(serde_json::json!({"$unrecorded": "Rust.Ai.Gen2.NpcZone"}))),
        "<zone>k__BackingField.transform.position" => k.position().map_or(V::Null, |p| V::Floats(p.to_vec())),
        _ => return None,
    })
}

/// The brain fields among `fields` of `e`'s component `ty`, as the bench observes them.
pub fn read(world: &mut World, e: Entity, ty: &str, keys: &[&str]) -> serde_json::Map<String, Value> {
    if ty == "LivestockAnimal" {
        return read_owner(world, e, keys).unwrap_or_default();
    }
    if ty == ZONE {
        return zones::with_kept(world, e, |k| keys.iter().filter_map(|f| Some(((*f).to_owned(), read_zone(k, f)?.json()))).collect()).unwrap_or_default();
    }
    let own = world.get::<crate::entity::Networkable>(e).map_or(0, |n| n.id.0);
    let one = |p: &Gen2, k: &str| match ty == "SenseComponent" && sense::is_key(k) {
        true => Some(sense::read(p, k, own)),
        false => read_one(Some(p), ty, k).map(|v| v.json()),
    };
    let mut out: serde_json::Map<String, Value> = with_gen2(world, e, |_, _, p| keys.iter().filter_map(|k| Some(((*k).to_owned(), one(&p, k)?))).collect()).unwrap_or_default();
    let parts: Vec<_> = keys.iter().filter_map(|k| Some((*k, fields::parts_row(ty, k)?))).collect();
    if !parts.is_empty() {
        let got: Vec<(String, Value)> = super::with_parts(world, e, |_, _, p| parts.iter().map(|(k, r)| ((*k).to_owned(), (r.1)(p).json())).collect()).unwrap_or_default();
        out.extend(got);
    }
    out
}
