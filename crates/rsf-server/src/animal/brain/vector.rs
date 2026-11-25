//! The vector bench's side of a brain (`crate::vector::gen2`): a brain on a pre animal or
//! scientist, and the Gen2 component fields a vector records, keyed by vanilla component type and
//! field (the component's `_components.<i>` index differs per prefab).

use bevy_ecs::prelude::*;
use serde_json::Value;

use super::gen2::{Gen2, NO_HOST, with_gen2};
use super::{Ai, class_of, give_brain};
use crate::probe::V;
use crate::vector::FromValue;

#[path = "vector_sense.rs"]
mod sense;

/// Components whose recorded fields live on the brain.
pub const PARTS: [&str; 3] = ["SenseComponent", "RustNavMeshAgent", "NPCNetworking"];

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
        _ => return None,
    })
}

/// The brain fields among `fields` of `e`'s component `ty`, as the bench observes them.
pub fn read(world: &mut World, e: Entity, ty: &str, fields: &[&str]) -> serde_json::Map<String, Value> {
    let own = world.get::<crate::entity::Networkable>(e).map_or(0, |n| n.id.0);
    let one = |p: &Gen2, k: &str| match ty == "SenseComponent" && sense::is_key(k) {
        true => Some(sense::read(p, k, own)),
        false => read_one(Some(p), ty, k).map(|v| v.json()),
    };
    with_gen2(world, e, |_, _, p| fields.iter().filter_map(|k| Some(((*k).to_owned(), one(&p, k)?))).collect()).unwrap_or_default()
}
