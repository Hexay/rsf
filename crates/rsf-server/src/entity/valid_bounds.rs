//! `ValidBounds`: a player whose tick took it outside the world dies (`OnInvalidPosition`) —
//! an admin's ticks skip AntiHack for 2 s after a teleport, so a junk position sticks.

use bevy_ecs::prelude::*;

use super::player::{Player, life};
use super::{PositionDirty, Transform};
use crate::math::Vec3;
use crate::world::WorldInfo;
use crate::world::height::TERRAIN_Y;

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
    if p.y < TERRAIN_Y {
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
