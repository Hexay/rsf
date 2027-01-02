//! Truth files dumped per world, `<stem>.<size>.<seed>.json` (tools/truth with the world's
//! `SEED`/`SIZE`): their content depends on the map, so another world's copy is wrong data.

use std::path::{Path, PathBuf};

use bevy_ecs::prelude::*;

/// Every per-world file the server reads (`<stem>`, extension) and what a world without it lacks.
pub const FILES: [(&str, &str, &str); 17] = [
    ("mapspawn", "json", "a fresh start has no monument doors, card readers, recyclers, NPC turrets or zipline launch points"),
    ("mapentities", "json", "a loaded save lacks the map's unsaved entities"),
    ("spawngroups", "json", "no monument loot, NPCs or puzzle resets"),
    ("radiation", "json", "no radiation at monuments"),
    ("monuments", "json", "no monuments on the map or for the patrol helicopter"),
    ("safezones", "json", "MLRS may target safe zones"),
    ("envvolumes", "json", "labs, tunnels and caves count as outside"),
    ("powerlinespawns", "json", "no power access points on pylons"),
    ("spawnpoints", "json", "no motorbikes at monuments"),
    ("missionpoints", "json", "missions have no places to go"),
    ("doornav", "json", "NPCs do not path through monument doors"),
    ("indnav", "json", "NPCs on their own small navmeshes do not walk"),
    ("modvol", "json", "the NPC navmesh covers excluded areas"),
    ("trains", "json", "no train tracks"),
    ("cargo", "json", "the cargo ship stays put"),
    ("shore", "bin", "no waves, beach drift or water flow direction"),
    ("validbounds", "json", "world bounds are not checked"),
];

/// Stems a world does without: the file of every map prefab they are worked out from; "": the map file alone.
const DERIVED: [(&str, &str); 13] = [
    ("shore", ""),
    ("cargo", crate::events::cargo::of_map::PREFABS),
    ("trains", crate::vehicle::engine::tracks_of_map::PREFABS),
    ("indnav", crate::npc::navbuild::indscene::ANY),
    ("mapspawn", crate::entity::map_prefabs::FILE),
    ("mapentities", crate::entity::map_prefabs::FILE),
    ("spawngroups", crate::spawn_group::map_scene::FILE),
    ("radiation", crate::spawn_group::map_scene::FILE),
    ("monuments", crate::spawn_group::map_scene::FILE),
    ("safezones", crate::spawn_group::map_scene::FILE),
    ("powerlinespawns", crate::spawn_group::map_scene::FILE),
    ("spawnpoints", crate::spawn_group::map_scene::FILE),
    ("validbounds", super::world_bounds::ANY_VALID_BOUNDS),
];

fn derivable(truth: &Path, stem: &str) -> bool {
    DERIVED.iter().any(|(s, from)| *s == stem && truth.join(from).exists())
}

/// The [`FILES`] this world has no copy of and can't work out: file name, what it lacks.
pub fn missing(truth: &Path, size: u32, seed: u32) -> Vec<(String, &'static str)> {
    let named = FILES.iter().filter(|f| !derivable(truth, f.0)).map(|(stem, ext, lacks)| (format!("{stem}.{size}.{seed}.{ext}"), *lacks));
    named.filter(|(file, _)| !truth.join(file).exists()).collect()
}

/// Startup: names every missing per-world file in one warning.
pub fn warn_missing(truth: &Path, size: u32, seed: u32) {
    let gone = missing(truth, size, seed);
    if gone.is_empty() {
        return;
    }
    let lines: String = gone.iter().map(|(file, lacks)| format!("\n  {file}: {lacks}")).collect();
    tracing::warn!(
        "THIS MAP IS INCOMPLETE: {} of {} per-world truth files missing in {} (dump them: SEED={seed} SIZE={size} tools/truth-run.sh){lines}",
        gone.len(),
        FILES.len(),
        truth.display()
    );
}

/// `<truth>/<stem>.<size>.<seed>.json` for the loaded world; `None` without a world, or when the
/// file is absent and the dump never ran on this world (no monuments.<size>.<seed>.json: tests'
/// synthetic maps). Panics when the dump covers this world but lacks a file that can't be worked out.
pub fn require(world: &World, stem: &str) -> Option<PathBuf> {
    debug_assert!(FILES.iter().any(|f| f.0 == stem), "{stem} is not in FILES: startup would not warn");
    let w = world.get_resource::<crate::world::WorldInfo>()?;
    let truth = &world.resource::<crate::config::ServerConfig>().truth;
    let path = truth.join(format!("{stem}.{}.{}.json", w.size, w.seed));
    if path.exists() {
        return Some(path);
    }
    assert!(derivable(truth, stem) || !truth.join(format!("monuments.{}.{}.json", w.size, w.seed)).exists(), "{} missing: dump it on this world (RSF_TRUTH_ONLY={stem} SEED={} SIZE={})", path.display(), w.seed, w.size);
    None
}
