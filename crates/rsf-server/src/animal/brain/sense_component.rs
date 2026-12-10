//! A brain's `SenseComponent` queries called from outside its tick, by host entity (vanilla's
//! callers hold the component; `NPCNetworking.Tick` runs after the FSM's). Traced, so a caller's
//! vector sees them as its direct callees. Hosts without a brain (no `rsf.ai` class, no scientist
//! brain) get `None`.

use bevy_ecs::prelude::*;
use rsf_ai::vision::sight::eye_transform;

use super::gen2::with_gen2;
use super::sight::{ServerSight, me};
use crate::vector::{Json, Vector};

/// port: Rust.Ai.Gen2.SenseComponent.FindTarget
/// An untargetable target is cleared and forgotten; `None` = `e` has no brain.
#[crate::probe::hit(vector = invoke_find_target)]
pub fn find_target(world: &mut World, e: Entity) -> Option<bool> {
    let now = crate::clocks::vanilla::time(world);
    with_gen2(world, e, |w, ai, parts| {
        let sw = ServerSight { me: Some(e), ..ServerSight::new(w, ai) };
        parts.sight.find_target(parts.senses, &sw, now).is_some()
    })
}

/// `SenseComponent.CanTarget(target)` of `e`'s brain (the emit binding's); `None` = no brain.
pub(crate) fn can_target(world: &mut World, e: Entity, target: Option<Entity>) -> Option<bool> {
    use rsf_ai::vision::SightWorld as _;
    let now = crate::clocks::vanilla::time(world);
    let id = target.and_then(|t| world.get::<crate::entity::Networkable>(t)).map(|n| n.id.0);
    with_gen2(world, e, |w, ai, parts| {
        let sw = ServerSight { me: Some(e), ..ServerSight::new(w, ai) };
        parts.senses.can_target(id.and_then(|id| sw.facts(id)).as_ref(), now)
    })
}

/// `SenseComponent.Target` of `e`'s brain as a net id (the emit binding's); `None` = no brain.
pub(crate) fn target(world: &mut World, e: Entity) -> Option<Option<u64>> {
    with_gen2(world, e, |_, _, parts| parts.senses.target)
}

/// Sets [`target`]; `None` = no brain.
pub(crate) fn set_target(world: &mut World, e: Entity, id: Option<u64>) -> Option<()> {
    with_gen2(world, e, |_, _, parts| parts.senses.target = id)
}

/// `SenseComponent.ClearTarget(forget)` of `e`'s brain (the emit binding's); `None` = no brain.
pub(crate) fn clear_target(world: &mut World, e: Entity, forget: bool) -> Option<()> {
    with_gen2(world, e, |w, ai, parts| {
        let sw = ServerSight { me: Some(e), ..ServerSight::new(w, ai) };
        parts.sight.clear_target(parts.senses, &sw, forget);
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
    with_gen2(world, e, |w, ai, parts| {
        let pose = parts.agent.as_ref().map_or(([position.x, position.y, position.z], [rotation.x, rotation.y, rotation.z, rotation.w]), |a| (a.position, a.rotation));
        let me = me(w, e, pose, now)?;
        let sw = ServerSight { me: Some(e), ..ServerSight::new(w, ai) };
        let lkp = parts.senses.target.filter(|_| found).and_then(|t| parts.sight.find_lkp(parts.senses, &sw, t, true, false, false, now));
        let override_direction = parts.agent.as_ref().is_some_and(|a| a.override_dir.is_some());
        parts.senses.agent_cached |= lkp.is_some();
        Some(eye_transform(me.center, me.position, me.rotation, lkp, override_direction, false).1)
    })?
}

/// `Agent.desiredSwimDepth.Value`; `None` = no brain or no agent.
pub fn desired_swim_depth(world: &mut World, e: Entity) -> Option<f32> {
    with_gen2(world, e, |_, _, parts| parts.agent.as_ref().map(|a| a.ext.desired_swim_depth))?
}

crate::probe::inventory::submit! {
    crate::watch::Static { path: "Rust.Ai.Gen2.SenseComponent.lookBehindDotThreshold", read: |_| crate::probe::V::F32(rsf_ai::vision::sight::look_behind_dot_threshold()), set: None }
}

crate::probe::inventory::submit! {
    crate::watch::Static { path: "Rust.Ai.Gen2.SenseComponent.lookDistanceThresholdSq", read: |_| crate::probe::V::F32(rsf_ai::vision::sight::LOOK_DISTANCE_THRESHOLD_SQ), set: None }
}

fn brain_host(world: &World, v: &Vector) -> Result<Entity, String> {
    let e = crate::vector::host(world, v)?;
    super::gen2::hosts(world, e).then_some(e).ok_or_else(|| super::gen2::NO_HOST.to_owned())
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
