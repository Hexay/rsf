//! `--placement-check`: replays a capture into an entity cache (no window) and compares every
//! top-level entity's y with the terrain under it, per prefab group: the full-resolution
//! terrain mesh (`Heights::mesh_height`, the "terrain" layer as `terrain::mesh` draws it) and
//! the server's bilinear `TerrainMeta.HeightMap` ("height" layer).

use crate::assets::AssetDb;
use crate::net::replay::{ReplayOptions, spawn_replay_thread};
use crate::terrain::heights::Heights;
use rsf_client::EntityCache;
use std::collections::BTreeMap;
use std::io;

fn group(path: &str) -> &'static str {
    const GROUPS: [(&str, &str); 8] = [
        ("/ores", "ores"),
        ("/resource/", "trees/logs"),
        ("/collectable/", "collectables"),
        ("/clutter/", "clutter"),
        ("/npc/", "animals/npcs"),
        ("/loot/", "loot"),
        ("/deployable/", "deployables"),
        ("/vehicles/", "vehicles"),
    ];
    GROUPS
        .iter()
        .find(|(k, _)| path.contains(k))
        .map_or("other", |(_, g)| g)
}

/// "n, min / p5 / median / p95 / max" of `v` in metres.
pub fn distribution(v: &mut [f32]) -> String {
    if v.is_empty() {
        return "none".into();
    }
    v.sort_by(f32::total_cmp);
    let q = |f: f32| v[((v.len() - 1) as f32 * f) as usize]; // as-ok: client tooling
    format!(
        "n {:4}  min {:+.3}  p5 {:+.3}  median {:+.3}  p95 {:+.3}  max {:+.3}",
        v.len(),
        v[0],
        q(0.05),
        q(0.5),
        q(0.95),
        v[v.len() - 1]
    )
}

/// Prints dy = entity y - terrain y per group, for the mesh and the height-map paths.
pub fn print_placement_check(
    db: &AssetDb,
    map: &rsf_map::Map,
    replay: ReplayOptions,
) -> io::Result<()> {
    let layer = |name: &str| {
        map.layer(name)
            .and_then(|b| Heights::from_layer(map.world.size, b))
            .ok_or_else(|| io::Error::other(format!("map has no usable {name:?} layer")))
    };
    let mesh = layer("terrain").or_else(|_| layer("height"))?;
    let meta = layer("height")?;
    let rx = spawn_replay_thread(replay)?;
    let mut cache = EntityCache::new(0);
    for p in rx {
        cache.apply(&p);
    }
    let mut by_group: BTreeMap<String, (Vec<f32>, Vec<f32>)> = BTreeMap::new();
    for e in cache.iter().filter(|e| e.parent == 0) {
        let name = if e.player.is_some() {
            "players".to_string()
        } else {
            let path = db.catalog.pool_path(e.prefab_id).unwrap_or_default();
            group(&path).to_string()
        };
        // Unity coordinates throughout; no conversion needed.
        let (x, y, z) = (e.pos.x, e.pos.y, e.pos.z);
        let g = by_group.entry(name).or_default();
        g.0.push(y - mesh.mesh_height(x, z));
        g.1.push(y - meta.bilinear(x, z));
    }
    println!(
        "placement: {} entities; dy = entity y - terrain y (m); mesh = rendered terrain, \
         heightmap = server GetHeight",
        cache.len()
    );
    for (name, (m, h)) in &mut by_group {
        println!("{name:>14} mesh      {}", distribution(m));
        println!("{name:>14} heightmap {}", distribution(h));
    }
    let worst = |v: &[f32]| v.iter().fold(0f32, |a, b| a.max(b.abs()));
    let layers_differ = (0..mesh.y.len())
        .map(|i| (mesh.y[i] - meta.y[i]).abs())
        .fold(0f32, f32::max);
    println!(
        "terrain vs height layer: max |dy| {layers_differ:.3} m; worst ores {:.3} m",
        by_group.get("ores").map_or(0.0, |g| worst(&g.0))
    );
    Ok(())
}
