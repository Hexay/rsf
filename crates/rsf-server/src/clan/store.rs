//! The clan file: vanilla's local backend keeps clans in `<server root>/clans.289.db` (SQLite,
//! committed per change); ours is `clans.289.json` next to the `rsf.persist` world file, read at
//! startup and rewritten after each change. Without `rsf.persist` clans last the run.

use std::path::PathBuf;

use bevy_ecs::prelude::*;

use super::Clans;

/// `LocalClanDatabase.Open`'s `clans.{version}.db`, version 289.
const FILE: &str = "clans.289.json";

fn path(world: &World) -> Option<PathBuf> {
    let world_file = world.get_resource::<crate::persist::Persist>()?.path.clone()?;
    Some(world_file.parent().map_or_else(|| PathBuf::from(FILE), |d| d.join(FILE)))
}

/// port: LocalClanDatabase.Open — the saved clans, or none.
pub fn load(world: &World) -> Clans {
    let Some(p) = path(world).filter(|p| p.exists()) else {
        return Clans::default();
    };
    match std::fs::read_to_string(&p).map_err(|e| e.to_string()).and_then(|t| serde_json::from_str(&t).map_err(|e| e.to_string())) {
        Ok(c) => c,
        Err(e) => {
            tracing::error!("clans {}: {e}", p.display());
            Clans::default()
        }
    }
}

/// The clan file rewritten when anything changed since the last write.
pub fn write_if_changed(world: &mut World) {
    if !world.get_resource::<Clans>().is_some_and(|c| c.dirty) {
        return;
    }
    world.resource_mut::<Clans>().dirty = false;
    let Some(p) = path(world) else { return };
    let text = match serde_json::to_string(&*world.resource::<Clans>()) {
        Ok(t) => t,
        Err(e) => return tracing::error!("clans: {e}"),
    };
    let tmp = p.with_extension("json.new");
    if let Err(e) = std::fs::write(&tmp, text).and_then(|()| std::fs::rename(&tmp, &p)) {
        tracing::error!("clans {}: {e}", p.display());
    }
}
