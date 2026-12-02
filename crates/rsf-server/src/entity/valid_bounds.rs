//! `ValidBounds`: a player whose tick took it outside the world dies (`OnInvalidPosition`) —
//! an admin's ticks skip AntiHack for 2 s after a teleport, so a junk position sticks.

use bevy_ecs::prelude::*;

use super::player::{Player, life};
use super::{PositionDirty, Transform};
use crate::math::Vec3;
use crate::world::WorldInfo;
use crate::world::terrain_maps_port::is_tutorial_network_group;
use crate::world::terrain_meta_port::{self, TerrainMeta};
use crate::truth::world_bounds::ValidBoundsData;
use rsf_unity::unity::structs as ub;

/// The scene's `worldBounds`, x/z widened by `TutorialBoundsSize` each side when `outer`
/// (`IsInsideOuterBounds`' `new Bounds(center, size + 2·tutorial)`).
pub fn world_bounds(vb: &ValidBoundsData, outer: bool) -> Option<ub::Bounds> {
    let (center, extents) = vb.world_bounds?;
    let b = ub::Bounds { center, extents };
    if !outer {
        return Some(b);
    }
    let size = ub::bounds_size(b);
    let pad = |s: f32| (s as f64 + vb.tutorial_bounds_size as f64 * 2.0) as f32;
    Some(ub::bounds(center, rsf_physics::v3(pad(size.x), size.y, pad(size.z))))
}

/// Gives `GamePhysics.TestOuterBounds` (rsf-physics) the outer `worldBounds` box, before the
/// physics world is shared.
pub fn install_outer(physics: &mut crate::physics::Physics, vb: Option<&ValidBoundsData>) {
    let Some(b) = vb.and_then(|vb| world_bounds(vb, true)) else { return };
    if let Some(w) = std::sync::Arc::get_mut(&mut physics.world) {
        w.outer_bounds = Some(rsf_physics::math::Aabb::new(ub::bounds_min(b), ub::bounds_max(b)));
    }
}

/// `Bounds.Contains` (native: closed on each axis).
fn contains(b: ub::Bounds, p: rsf_physics::Vec3) -> bool {
    let (lo, hi) = (ub::bounds_min(b), ub::bounds_max(b));
    p.x >= lo.x && p.x <= hi.x && p.y >= lo.y && p.y <= hi.y && p.z >= lo.z && p.z <= hi.z
}

/// `IsInside{Inner,Outer}Bounds`' shared shape; `vb` None (no validbounds file) skips `worldBounds`.
fn inside_with(size: f32, vb: Option<&ValidBoundsData>, p: Vec3, outer: bool) -> bool {
    if !(p.x.is_finite() && p.y.is_finite() && p.z.is_finite()) {
        return false;
    }
    let pv = rsf_physics::v3(p.x, p.y, p.z);
    if crate::deep_sea::is_inside_deep_sea(pv) {
        return true;
    }
    if vb.and_then(|vb| world_bounds(vb, outer)).is_some_and(|b| !contains(b, pv)) {
        return false;
    }
    let t = TerrainMeta::new(size);
    if p.y < terrain_meta_port::position(&t).y {
        return false;
    }
    if outer { !terrain_meta_port::out_of_margin_plus_tutorial_bounds(&t, pv) } else { !terrain_meta_port::out_of_margin(&t, pv) }
}

/// port: ValidBounds.IsInsideInnerBounds — NaN/∞, outside `worldBounds`, below
/// `TerrainMeta.Position.y` (procedural maps) and `TerrainMeta.OutOfMargin` (one world size past
/// each edge); anywhere in `DeepSeaManager.IsInsideDeepSea` is inside.
#[crate::probe::hit]
pub fn inside(size: f32, vb: Option<&ValidBoundsData>, p: Vec3) -> bool {
    inside_with(size, vb, p, false)
}

/// port: ValidBounds.IsInsideOuterBounds — [`inside`] with `worldBounds` and the margin widened
/// by the tutorial bounds.
#[crate::probe::hit]
pub fn inside_outer(size: f32, vb: Option<&ValidBoundsData>, p: Vec3) -> bool {
    inside_with(size, vb, p, true)
}

/// port: ValidBounds.Test — `e`'s position (no world loaded: everything is inside).
#[crate::probe::hit]
pub fn test(world: &World, e: Entity) -> bool {
    let (Some(w), Some(tf)) = (world.get_resource::<WorldInfo>(), world.get::<Transform>(e)) else {
        return true;
    };
    let group = world.get::<super::Networkable>(e).and_then(|n| n.group);
    if group.is_some_and(is_tutorial_network_group) {
        return inside_outer(w.size as f32, w.valid_bounds.as_ref(), tf.position);
    }
    inside(w.size as f32, w.valid_bounds.as_ref(), tf.position)
}

/// port: BasePlayer.NetworkPositionTick's `ValidBounds.Test` → BasePlayer.OnInvalidPosition —
/// for the players about to broadcast a move: one outside dies and sends no position.
#[crate::probe::hit]
pub fn kill_invalid_positions(world: &mut World) {
    let Some((size, vb)) = world.get_resource::<WorldInfo>().map(|w| (w.size as f32, w.valid_bounds)) else {
        return;
    };
    let mut out: Vec<Entity> = super::net_cached::with_query::<(Entity, &Transform, &Player), With<PositionDirty>, _>(world, |q, world| {
        q.iter(world).filter(|(_, tf, p)| !inside(size, vb.as_ref(), tf.position) && p.lifestate != life::DEAD).map(|(e, ..)| e).collect()
    });
    let npcs: Vec<Entity> = super::net_cached::with_query::<(Entity, &Transform, &crate::combat::hurt::Combat), (With<PositionDirty>, With<crate::npc::Npc>), _>(world, |q, world| {
        q.iter(world).filter(|(_, tf, c)| !inside(size, vb.as_ref(), tf.position) && !c.dead).map(|(e, ..)| e).collect()
    });
    out.extend(npcs);
    out.sort_by_key(|&e| world.get::<super::Networkable>(e).map(|n| n.id));
    for e in out {
        let p = world.get::<Transform>(e).map(|t| t.position);
        tracing::debug!("valid_bounds: {:?} at {p:?} is outside the world; dies", world.get::<super::Networkable>(e).map(|n| n.id));
        world.entity_mut(e).remove::<PositionDirty>();
        if crate::npc::is(world, e) {
            if crate::combat::hurt::die(world, e) {
                crate::npc::corpse::on_killed(world, e);
            }
        } else {
            crate::combat::wounded::die(world, e, None);
        }
    }
}
