//! `ValidBounds`: a player whose tick took it outside the world dies (`OnInvalidPosition`) —
//! an admin's ticks skip AntiHack for 2 s after a teleport, so a junk position sticks.

use bevy_ecs::prelude::*;

use super::player::{Player, life};
use super::{PositionDirty, Transform};
use crate::math::Vec3;
use crate::world::WorldInfo;
use crate::world::height::TERRAIN_Y;

/// port: ValidBounds.IsInsideInnerBounds — NaN/∞, below `TerrainMeta.Position.y` (procedural
/// maps) and `TerrainMeta.OutOfMargin` (one world size past each edge). `worldBounds` (a scene
/// value, not extracted) and `DeepSeaManager.IsInsideDeepSea` are not checked.
#[crate::probe::hit]
pub fn inside(size: f32, p: Vec3) -> bool {
    if !(p.x.is_finite() && p.y.is_finite() && p.z.is_finite()) || p.y < TERRAIN_Y {
        return false;
    }
    let origin = -size * 0.5;
    let out = |v: f32| v < origin - size || v > origin + size + size;
    !(out(p.x) || out(p.z))
}

/// port: ValidBounds.Test — `e`'s position (no world loaded: everything is inside).
#[crate::probe::hit]
pub fn test(world: &World, e: Entity) -> bool {
    let (Some(w), Some(tf)) = (world.get_resource::<WorldInfo>(), world.get::<Transform>(e)) else {
        return true;
    };
    inside(w.size as f32, tf.position)
}

/// port: BasePlayer.NetworkPositionTick's `ValidBounds.Test` → BasePlayer.OnInvalidPosition —
/// for the players about to broadcast a move: one outside dies and sends no position.
#[crate::probe::hit]
pub fn kill_invalid_positions(world: &mut World) {
    let Some(size) = world.get_resource::<WorldInfo>().map(|w| w.size as f32) else {
        return;
    };
    let mut q = world.query_filtered::<(Entity, &Transform, &Player), With<PositionDirty>>();
    let mut out: Vec<Entity> = q
        .iter(world)
        .filter(|(_, tf, p)| !inside(size, tf.position) && p.lifestate != life::DEAD)
        .map(|(e, ..)| e)
        .collect();
    out.sort_by_key(|&e| world.get::<super::Networkable>(e).map(|n| n.id));
    for e in out {
        let p = world.get::<Transform>(e).map(|t| t.position);
        tracing::debug!("valid_bounds: {:?} at {p:?} is outside the world; dies", world.get::<super::Networkable>(e).map(|n| n.id));
        world.entity_mut(e).remove::<PositionDirty>();
        crate::combat::wounded::die(world, e, None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn margin_is_one_world_size_past_each_edge() {
        let v = |x, y, z| Vec3 { x, y, z };
        assert!(inside(2000.0, v(712.0, 4.6, -651.0)));
        assert!(inside(2000.0, v(-2999.0, 0.0, 2999.0)));
        assert!(!inside(2000.0, v(-3001.0, 0.0, 0.0)));
        assert!(!inside(2000.0, v(0.0, 0.0, 3001.0)));
        assert!(!inside(2000.0, v(1.0e30, 976.0, -1535.0)));
        assert!(!inside(2000.0, v(0.0, -501.0, 0.0)));
        assert!(!inside(2000.0, v(f32::NAN, 0.0, 0.0)));
    }
}
