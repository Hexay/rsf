//! SamSite.TargetScan / SetTarget / ClearTarget, and the reads they share.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3;

use super::targets::{self, TargetKind, Targets};
use super::{Sam, TargetTypes, schedule, time};
use crate::deployable::ctx;

/// `currentTarget.IsUnityNull()` turned around: set and not destroyed.
pub fn live_target(world: &World, e: Entity) -> Option<Entity> {
    world.get::<Sam>(e)?.current_target.filter(|&t| crate::entity::is_valid(world, Some(t)))
}

/// `e`'s rsf-io SamSite node.
fn sam_node(world: &World, e: Entity) -> Option<u64> {
    let id = crate::io::node_id(world, e)?;
    let kind = &world.resource::<crate::io::IoState>().io.n(id).kind;
    matches!(kind, rsf_io::kind::Kind::Device(rsf_io::device::Device::SamSite(_))).then_some(id)
}

/// `IsPowered()` (rsf-io's: a static SAM always is).
pub fn is_powered(world: &World, e: Entity) -> bool {
    let Some(id) = sam_node(world, e) else { return false };
    rsf_io::device::sam::is_powered(&world.resource::<crate::io::IoState>().io, id)
}

fn is_dead(world: &World, e: Entity) -> bool {
    world.get::<crate::combat::hurt::Combat>(e).is_some_and(|c| c.dead)
}

/// `eyePoint.transform.position` (the root's when the rig is missing).
pub fn eye(world: &World, e: Entity) -> Vec3 {
    let root = crate::vehicle::ballista::pose::entity_chain(world, e);
    match world.get::<super::rig::Rig>(e) {
        Some(r) => r.eye(&root),
        None => crate::math::unity::transform::world_position(&root),
    }
}

/// A target's `SAMTargetType` (the statics as they are now).
pub fn target_type(world: &World, t: Entity) -> Option<super::TargetType> {
    let k = targets::kind(world, t)?;
    Some(world.get_resource::<TargetTypes>()?.of(k))
}

/// port: SamSite.SetTarget — a change runs MarkIODirty (rsf-io).
#[crate::probe::hit]
pub fn set_target(world: &mut World, e: Entity, target: Option<Entity>) {
    let ty = target.and_then(|t| target_type(world, t));
    let Some(mut s) = world.get_mut::<Sam>(e) else { return };
    s.current_target = target;
    if let Some(ty) = ty {
        s.most_recent = Some(ty);
    }
    let has = target.is_some();
    if let Some(id) = sam_node(world, e) {
        rsf_io::device::sam::set_has_target(&mut world.resource_mut::<crate::io::IoState>().io, id, has);
    }
}

/// port: SamSite.ClearTarget
#[crate::probe::hit]
pub fn clear_target(world: &mut World, e: Entity) {
    set_target(world, e, None);
}

/// AddTargetSet (not MLRS rockets; centre to eye) and AddMLRSRockets (root to root), in list order.
fn candidates(world: &World, e: Entity, eye: Vec3, defender: bool) -> Vec<Entity> {
    let Some(t) = world.get_resource::<Targets>() else { return Vec::new() };
    let types = world.get_resource::<TargetTypes>().copied();
    let (vehicle, missile) = types.map_or((0.0, 0.0), |s| (s.vehicle.scan_radius, s.missile.scan_radius));
    let mut out = Vec::new();
    if !defender {
        let near = |&c: &Entity| targets::kind(world, c) != Some(TargetKind::Missile) && (targets::center_point(world, c) - eye).length() < vehicle;
        out.extend(t.all.iter().copied().filter(near));
    }
    let me = crate::entity::bounds::world_frame(world, e).0;
    out.extend(t.rockets.iter().copied().filter(|&r| (crate::entity::bounds::world_frame(world, r).0 - me).length() < missile));
    out
}

/// port: SamSite.TargetScan
#[crate::probe::hit]
pub fn target_scan(world: &mut World, e: Entity) {
    let now = time(world);
    if !is_powered(world, e) {
        if let Some(mut s) = world.get_mut::<Sam>(e) {
            s.last_target_visible = 0.0;
        }
        return;
    }
    if world.get::<Sam>(e).is_some_and(|s| now > s.last_target_visible + 3.0) {
        clear_target(world, e);
    }
    let Some(s) = world.get::<Sam>(e).cloned() else { return };
    if !s.static_respawn {
        let num = crate::io::device::sam_ammo(world, e).unwrap_or(0);
        let low = super::field_f32(world, e, "lowAmmoThreshold").map_or(0, |v| v as i32); // as-ok: JSON decode
        if num != s.last_ammo_count && (s.last_ammo_count < low) != (num < low) {
            mark_io_dirty(world, e);
        }
        if let Some(mut s) = world.get_mut::<Sam>(e) {
            s.last_ammo_count = num;
        }
    }
    if live_target(world, e).is_some() || is_dead(world, e) {
        return;
    }
    let eye = eye(world, e);
    let defender = ctx::has(world, e, rsf_io::device::sam::TARGET_MODE);
    let found = candidates(world, e, eye, defender).into_iter().find(|&t| {
        let radius = target_type(world, t).map_or(0.0, |ty| ty.scan_radius);
        targets::center_point(world, t).y >= eye.y
            && crate::entity::guards::is_visible_from(world, t, eye, radius * 2.0)
            && targets::is_valid_sam_target(world, t, s.static_respawn)
    });
    if found.is_some() && s.current_target != found
        && let Some(mut m) = world.get_mut::<Sam>(e)
    {
        m.lock_on_time = now + 0.5;
    }
    set_target(world, e, found);
    if live_target(world, e).is_some()
        && let Some(mut m) = world.get_mut::<Sam>(e)
    {
        m.last_target_visible = now;
    }
    if live_target(world, e).is_none() {
        schedule::cancel_weapon_tick(world, e);
    } else {
        schedule::invoke_weapon_tick(world, e);
    }
}

/// SamSite.MarkIODirty (rsf-io's; not on a static SAM).
pub fn mark_io_dirty(world: &mut World, e: Entity) {
    if let Some(id) = sam_node(world, e) {
        rsf_io::device::sam::mark_io_dirty(&mut world.resource_mut::<crate::io::IoState>().io, id);
    }
}
