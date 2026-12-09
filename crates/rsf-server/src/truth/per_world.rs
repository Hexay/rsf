//! Truth files dumped per world, `<stem>.<size>.<seed>.json` (tools/truth with the world's
//! `SEED`/`SIZE`): their content depends on the map, so another world's copy is wrong data.

use std::path::PathBuf;

use bevy_ecs::prelude::*;

/// `<truth>/<stem>.<size>.<seed>.json` for the loaded world; `None` without a world, or when the
/// file is absent and the dump never ran on this world (no monuments.<size>.<seed>.json: tests'
/// synthetic maps). Panics when the dump covers this world but lacks the file.
pub fn require(world: &World, stem: &str) -> Option<PathBuf> {
    let w = world.get_resource::<crate::world::WorldInfo>()?;
    let truth = &world.resource::<crate::config::ServerConfig>().truth;
    let path = truth.join(format!("{stem}.{}.{}.json", w.size, w.seed));
    if path.exists() {
        return Some(path);
    }
    assert!(!truth.join(format!("monuments.{}.{}.json", w.size, w.seed)).exists(), "{} missing: dump it on this world (RSF_TRUTH_ONLY={stem} SEED={} SIZE={})", path.display(), w.seed, w.size);
    None
}
