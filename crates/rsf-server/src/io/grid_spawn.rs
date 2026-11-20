//! A fresh world's PowergridManager: `ServerMgr.CreateImportantEntity<PowergridManager>` and its
//! ServerInit's powerline access points (truth powerlinespawns.json, for the world it was dumped
//! on). A loaded save brings its own manager and access points.

use bevy_ecs::prelude::*;

use super::grid::{Grid, MANAGER_PREFAB};
use crate::entity::Networkable;
use crate::math::Vec3;

const ACCESS_POINT: &str = "assets/prefabs/io/electric/generators/powergrid_powerline_io.static.prefab";

/// The world's `PowerlinePowergridAccessPointSpawn` poses (position, rotation quaternion), when
/// the truth dump is of this world.
fn spawns(world: &World) -> Vec<([f32; 3], [f32; 4])> {
    let dir = world.resource::<crate::config::ServerConfig>().truth.join("powerlinespawns.json");
    let Some(v) = std::fs::read_to_string(dir).ok().and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok()) else { return Vec::new() };
    let info = world.resource::<crate::world::WorldInfo>();
    let int = |k: &str| v.get(k).and_then(|x| x.as_u64());
    if int("seed") != Some(u64::from(info.seed)) || int("size") != Some(u64::from(info.size)) {
        tracing::warn!("powergrid: powerlinespawns.json is another world's; no powerline access points");
        return Vec::new();
    }
    let f = |x: &serde_json::Value, k: &str, i: usize| x.get(k).and_then(|a| a.get(i)).and_then(|y| y.as_f64()).unwrap_or(0.0) as f32;
    let list = v.get("spawns").and_then(|s| s.as_array()).cloned().unwrap_or_default();
    list.iter().map(|s| ([f(s, "position", 0), f(s, "position", 1), f(s, "position", 2)], [f(s, "rotation", 0), f(s, "rotation", 1), f(s, "rotation", 2), f(s, "rotation", 3)])).collect()
}

/// port: ServerMgr.CreateImportantEntity<PowergridManager>
/// port: PowergridManager.ServerInit (`!World.LoadedFromSave`: SpawnPowerlineAccessPoints) — fresh worlds only.
#[crate::probe::hit]
pub fn create_for_fresh_world(world: &mut World) {
    let exists = world.query::<&Networkable>().iter(world).any(|n| n.prefab_id == MANAGER_PREFAB);
    if exists {
        return;
    }
    let Some(m) = crate::entity::spawn::create_entity(world, MANAGER_PREFAB, Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.0, 0.0, 0.0)) else { return };
    if let Some(mut rec) = world.get_mut::<crate::entity::saved::Restored>(m)
        && let Some(base) = rec.0.base_entity.as_deref_mut()
        && base.sync_vars.is_none()
    {
        base.sync_vars = Some(vec![0; 4]);
    }
    let prefab = world.resource::<crate::truth::Prefabs>().id_of(ACCESS_POINT);
    for (p, q) in spawns(world) {
        use crate::math::unity::euler_angles;
        let euler = euler_angles(rsf_physics::quat(q[0], q[1], q[2], q[3]));
        if let Some(prefab) = prefab {
            crate::entity::spawn::create_entity(world, prefab, Vec3::new(p[0], p[1], p[2]), euler.into());
        }
    }
    let now = crate::determinism::start::time(world);
    if let Some(mut g) = world.get_resource_mut::<Grid>() {
        g.adopt_manager(m, now);
    }
}
