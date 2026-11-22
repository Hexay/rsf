//! `ValidBounds`: a player whose tick took it outside the world dies (`OnInvalidPosition`) —
//! an admin's ticks skip AntiHack for 2 s after a teleport, so a junk position sticks.

use bevy_ecs::prelude::*;

use super::player::{Player, life};
use super::{PositionDirty, Transform};
use crate::math::Vec3;
use crate::world::WorldInfo;
use crate::world::terrain_maps_port::is_tutorial_network_group;
use crate::world::terrain_meta_port::{self, TerrainMeta};

/// port: ValidBounds.IsInsideInnerBounds — NaN/∞, below `TerrainMeta.Position.y` (procedural
/// maps) and `TerrainMeta.OutOfMargin` (one world size past each edge); anywhere in
/// `DeepSeaManager.IsInsideDeepSea` is inside. `worldBounds` (a scene value, not extracted) is not
/// checked.
#[crate::probe::hit]
pub fn inside(size: f32, p: Vec3) -> bool {
    if !(p.x.is_finite() && p.y.is_finite() && p.z.is_finite()) {
        return false;
    }
    if crate::deep_sea::is_inside_deep_sea(rsf_physics::v3(p.x, p.y, p.z)) {
        return true;
    }
    let t = TerrainMeta::new(size);
    if p.y < terrain_meta_port::position(&t).y {
        return false;
    }
    !terrain_meta_port::out_of_margin(&t, rsf_physics::v3(p.x, p.y, p.z))
}

/// port: ValidBounds.Test — `e`'s position (no world loaded: everything is inside).
#[crate::probe::hit]
pub fn test(world: &World, e: Entity) -> bool {
    let (Some(w), Some(tf)) = (world.get_resource::<WorldInfo>(), world.get::<Transform>(e)) else {
        return true;
    };
    let group = world.get::<super::Networkable>(e).and_then(|n| n.group);
    // gotcha: unreachable, ours never creates tutorial islands (groups 100..1000); IsInsideOuterBounds is unported
    assert!(!group.is_some_and(is_tutorial_network_group), "ValidBounds.Test: tutorial group {group:?}");
    inside(w.size as f32, tf.position)
}

/// port: BasePlayer.NetworkPositionTick's `ValidBounds.Test` → BasePlayer.OnInvalidPosition —
/// for the players about to broadcast a move: one outside dies and sends no position.
#[crate::probe::hit]
pub fn kill_invalid_positions(world: &mut World) {
    let Some(size) = world.get_resource::<WorldInfo>().map(|w| w.size as f32) else {
        return;
    };
    let mut out: Vec<Entity> = super::net_cached::with_query::<(Entity, &Transform, &Player), With<PositionDirty>, _>(world, |q, world| {
        q.iter(world).filter(|(_, tf, p)| !inside(size, tf.position) && p.lifestate != life::DEAD).map(|(e, ..)| e).collect()
    });
    let npcs: Vec<Entity> = super::net_cached::with_query::<(Entity, &Transform, &crate::combat::hurt::Combat), (With<PositionDirty>, With<crate::npc::Npc>), _>(world, |q, world| {
        q.iter(world).filter(|(_, tf, c)| !inside(size, tf.position) && !c.dead).map(|(e, ..)| e).collect()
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
