//! A brain's `SenseComponent` queries called from outside its tick, by host entity (vanilla's
//! callers hold the component; `NPCNetworking.Tick` runs after the FSM's). Traced, so a caller's
//! vector sees them as its direct callees. Hosts without a brain (no `rsf.ai` class) get `None`.

use bevy_ecs::prelude::*;
use rsf_ai::vision::sight::eye_transform;

use super::sight::{ServerSight, me};
use super::with_parts;
use crate::vector::{Json, Vector};

/// port: Rust.Ai.Gen2.SenseComponent.FindTarget
/// An untargetable target is cleared and forgotten; `None` = `e` has no brain.
#[crate::probe::hit(vector = invoke_find_target)]
pub fn find_target(world: &mut World, e: Entity) -> Option<bool> {
    let now = crate::clocks::vanilla::time(world);
    with_parts(world, e, |w, ai, parts| {
        let sw = ServerSight { me: Some(e), ..ServerSight::new(w, ai) };
        parts.sight.find_target(&mut parts.senses, &sw, now).is_some()
    })
}

/// port: Rust.Ai.Gen2.SenseComponent.GetEyeTransform
/// The rotation of the eye matrix (what callers read off it); `None` = `e` has no brain.
#[crate::probe::hit(vector = invoke_get_eye_transform)]
pub fn get_eye_transform(world: &mut World, e: Entity) -> Option<[f32; 4]> {
    let now = crate::clocks::vanilla::time(world);
    // FindTargetLKP's FindTarget, then its FindLKP
    let found = find_target(world, e)?;
    let rotation = crate::entity::bounds::rotation_of(world, e);
    let position = world.get::<crate::entity::Transform>(e)?.position;
    with_parts(world, e, |w, ai, parts| {
        let pose = parts.agent.as_ref().map_or(([position.x, position.y, position.z], [rotation.x, rotation.y, rotation.z, rotation.w]), |a| (a.position, a.rotation));
        let me = me(w, e, pose, now)?;
        let sw = ServerSight { me: Some(e), ..ServerSight::new(w, ai) };
        let lkp = parts.senses.target.filter(|_| found).and_then(|t| parts.sight.find_lkp(&parts.senses, &sw, t, true, false, false, now));
        let override_direction = parts.agent.as_ref().is_some_and(|a| a.override_dir.is_some());
        parts.senses.agent_cached |= lkp.is_some();
        Some(eye_transform(me.center, me.position, me.rotation, lkp, override_direction, false).1)
    })?
}

/// `Agent.desiredSwimDepth.Value`; `None` = no brain or no agent.
pub fn desired_swim_depth(world: &mut World, e: Entity) -> Option<f32> {
    with_parts(world, e, |_, _, parts| parts.agent.as_ref().map(|a| a.ext.desired_swim_depth))?
}

crate::probe::inventory::submit! {
    crate::watch::Static { path: "Rust.Ai.Gen2.SenseComponent.lookBehindDotThreshold", read: |_| crate::probe::V::F32(rsf_ai::vision::sight::look_behind_dot_threshold()), set: None }
}

crate::probe::inventory::submit! {
    crate::watch::Static { path: "Rust.Ai.Gen2.SenseComponent.lookDistanceThresholdSq", read: |_| crate::probe::V::F32(rsf_ai::vision::sight::LOOK_DISTANCE_THRESHOLD_SQ), set: None }
}

fn brain_host(world: &World, v: &Vector) -> Result<Entity, String> {
    let e = crate::vector::host(world, v)?;
    world.get::<super::Brain>(e).map(|_| e).ok_or_else(|| "no Gen2 brain on this (class not in rsf.ai data)".to_owned())
}

fn invoke_find_target(world: &mut World, v: &Vector) -> Result<Option<Json>, String> {
    let e = brain_host(world, v)?;
    Ok(find_target(world, e).map(Json::Bool))
}

/// Vanilla records no return (a `Matrix4x4`).
fn invoke_get_eye_transform(world: &mut World, v: &Vector) -> Result<Option<Json>, String> {
    let e = brain_host(world, v)?;
    get_eye_transform(world, e).ok_or("no eye transform (no bounds)")?;
    Ok(None)
}
