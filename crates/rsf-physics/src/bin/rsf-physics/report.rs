//! `rsf-physics bake`'s summary of a `BakeReport`.

use std::collections::HashMap;

use rsf_physics::library::BakeReport;

/// (paired, unpaired) summed over per-prefab pairs.
fn totals(pairs: &[(u32, usize, usize)]) -> (usize, usize) {
    pairs.iter().fold((0, 0), |(a, b), (_, p, u)| (a + p, b + u))
}

pub fn print(r: &BakeReport, paths: &HashMap<u32, String>) {
    let path = |id: &u32| paths.get(id).map_or("?", String::as_str);
    println!("prefab ids    {} wanted, {} without a path, {} not found in bundles", r.wanted, r.unnamed, r.not_found);
    println!("prefabs       {} with colliders, {} without", r.with_colliders, r.without_colliders);
    println!("parts         box {} sphere {} capsule {} mesh {}", r.parts[0], r.parts[1], r.parts[2], r.parts[3]);
    println!("meshes        {} ({} triangles), {} undecodable", r.meshes, r.triangles, r.broken_meshes);
    println!("staged        {} prefabs with destruction-stage colliders", r.staged);
    println!("ignores       {} terrain-ignore volumes (TerrainCollisionTrigger)", r.terrain_ignores);
    println!(
        "biomes        {} BiomeVisuals switches (.biom sidecar), {} inactive-variant solids, {} other variant colliders left out, {} with EnvironmentVolumeOverrides",
        r.biome_switches, r.biome_parts, r.biome_skipped, r.biome_env_overrides
    );
    println!(
        "prevent       {} Prevent_Building colliders (triggers too), {} naming a monument, {} with ColliderInfo flags (.cinf sidecar), {} tagged IgnoreWireCheck (.iwck)",
        r.prevent_building, r.prevent_named, r.prevent_flagged, r.prevent_wires_ignored
    );
    println!(
        "skipped       {} inactive objects, {} disabled, {} triggers, {} null meshes, {} realmed server colliders",
        r.skipped.inactive_objects, r.skipped.disabled, r.skipped.triggers, r.skipped.null_meshes, r.skipped.realmed
    );
    let layers: Vec<String> = r.layers.iter().enumerate().filter(|(_, n)| **n > 0).map(|(l, n)| format!("{l}:{n}")).collect();
    println!("layers        {}", layers.join(" "));
    println!("materials     {} distinct, {} references unresolved (default kept)", r.materials, r.unresolved_materials);
    println!("rerooted      {} parts under map-nested entities", r.rerooted);
    println!("doors         {} prefabs with door collider groups (.door sidecar)", r.doors);
    let (paired, unpaired) = totals(&r.door_pairs);
    println!("door poses    {} of {} door prefabs move; parts {paired} paired by key, {unpaired} unpaired (--door-poses)", r.door_poses, r.door_pairs.len());
    for (id, p, u) in &r.door_pairs {
        println!("  door        {p:3} paired {u:3} unpaired  {}", path(id));
    }
    let (paired, unpaired) = totals(&r.bone_pairs);
    println!("bones         {} prefabs with bone parts; colliders {paired} paired by key, {unpaired} unpaired (--bones, .bone sidecar)", r.bones);
    for (id, _, u) in r.bone_pairs.iter().filter(|b| b.2 > 0) {
        println!("  bones       {u:3} unpaired  {}", path(id));
    }
    let (paired, unpaired) = totals(&r.target_pairs);
    println!("targets       {} prefabs with target poses; parts {paired} paired by key, {unpaired} unpaired (--target-poses, .targ sidecar)", r.targets);
    let (paired, unpaired) = totals(&r.sweep_pairs);
    println!("door sweeps   {} prefabs with swing samples; colliders {paired} paired by key, {unpaired} unpaired (--door-sweeps, .dswp sidecar)", r.sweeps);
    for (id, _, u) in r.sweep_pairs.iter().filter(|s| s.2 > 0) {
        println!("  sweeps      {u:3} unpaired  {}", path(id));
    }
    let (paired, unpaired) = totals(&r.crane_pairs);
    println!("cranes        {} prefabs with crane poses; colliders {paired} paired by key, {unpaired} unpaired (--crane-poses, .crn sidecar)", r.cranes);
    println!("triggers      {} trigger colliders (.trig sidecar)", r.triggers);
    println!("water ignores {} WaterVisibilityTrigger volumes (.wvis sidecar)", r.water_ignores);
    println!("destroyers    {} RandomDestroy/DestroyIfInMonumentNoBuildZone holding colliders", r.destroyers);
    for (id, g) in &r.gibs {
        println!("gib source    {id}: {g:?}");
    }
}
