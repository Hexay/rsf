//! spawnerpaths.json (`rsf-assets-scan --spawner-paths`): the `AIMovePointPath` each map prefab's `NPCSpawner.Path`
//! refers to, by its place below the prefab's root; mapscene.json has its own name only.

use std::collections::HashMap;
use std::path::Path;

use serde_json::Value;

use super::map_scene::{list, text};

pub const FILE: &str = "spawnerpaths.json";
/// Where a group record takes its path's place.
pub const KEY: &str = "$pathPlace";

/// Prefab, then spawner place: the paths of the spawners there, in hierarchy order.
#[derive(Debug, Default, serde::Deserialize)]
pub struct SpawnerPaths {
    prefabs: HashMap<String, HashMap<String, Vec<Option<String>>>>,
}

impl SpawnerPaths {
    /// Empty without the file: a path name its monument uses twice then gives none.
    pub fn read(truth: &Path) -> Self {
        let path = truth.join(FILE);
        let read = std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|t| serde_json::from_str(&t).map_err(|e| e.to_string()));
        read.unwrap_or_else(|e| {
            tracing::warn!("some monument NPCs get no patrol path: {}: {e}", path.display());
            Self::default()
        })
    }

    /// Notes each spawner's path on `scene`, `prefab`'s mapscene.json record.
    pub fn note(&self, prefab: &str, scene: &mut Value) {
        let Some(places) = self.prefabs.get(prefab) else { return };
        let mut order: Vec<(Option<i64>, usize)> = list(scene, "groups").enumerate().filter(|(_, g)| text(g, "$type") == "NPCSpawner").map(|(i, g)| (g["order"].as_i64(), i)).collect();
        order.sort_unstable();
        let mut seen: HashMap<String, usize> = HashMap::new();
        for (_, i) in order {
            let group = &mut scene["groups"][i];
            let at = text(group, "$path").to_owned();
            let nth = seen.entry(at.clone()).or_default();
            if let Some(Some(path)) = places.get(&at).and_then(|p| p.get(*nth)) {
                group[KEY] = path.as_str().into();
            }
            *nth += 1;
        }
    }
}
