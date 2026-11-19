//! A population's `Prefab<Spawnable>[]` (`SpawnPopulationBase.Initialize`).

use super::def::PopulationDef;

const AUTOSPAWN: &str = "assets/bundled/prefabs/autospawn/";

#[derive(Debug, Clone, PartialEq)]
pub struct PrefabEntry {
    pub id: u32,
    /// Lowercase resource path.
    pub path: String,
    /// `PrefabParameters.Count` (`GetPrefabWeight`); 1 when the prefab has none.
    pub weight: f32,
    /// `PrefabWeight.Scale` when the prefab carries one active in this era.
    pub weight_scale: Option<f32>,
}

impl PrefabEntry {
    fn new(id: u32, path: String) -> Self {
        Self {
            id,
            path,
            weight: 1.0,
            weight_scale: None,
        }
    }
}

/// port: SpawnPopulationBase.Initialize — `ResourceList` wins over `ResourceFolder`. `known` is
/// every prefab `(id, path)`; folder members are its direct children, sorted ordinally (vanilla's
/// `List.Sort` is culture-aware). Unknown `ResourceList` paths are dropped (vanilla throws).
/// Weights from truth `prefabWeights` (1, no scale without it: truth before npc54).
#[crate::probe::hit]
pub fn resolve(def: &PopulationDef, known: &[(u32, String)]) -> Vec<PrefabEntry> {
    let mut out = resolve_paths(def, known);
    for p in &mut out {
        if let Some(&(count, scale)) = def.prefab_weights.get(&p.path) {
            (p.weight, p.weight_scale) = (count.unwrap_or(1.0), scale);
        }
    }
    out
}

fn resolve_paths(def: &PopulationDef, known: &[(u32, String)]) -> Vec<PrefabEntry> {
    let lower: Vec<(u32, String)> = known
        .iter()
        .map(|(id, p)| (*id, p.to_lowercase()))
        .collect();
    if !def.resource_list.is_empty() {
        return def
            .resource_list
            .iter()
            .filter_map(|want| {
                let want = want.to_lowercase();
                lower
                    .iter()
                    .find(|(_, p)| *p == want)
                    .map(|(id, p)| PrefabEntry::new(*id, p.clone()))
            })
            .collect();
    }
    if def.resource_folder.is_empty() {
        return Vec::new();
    }
    let dir = format!(
        "{AUTOSPAWN}{}/",
        def.resource_folder.trim_end_matches('/').to_lowercase()
    );
    let mut out: Vec<PrefabEntry> = lower
        .into_iter()
        .filter(|(_, p)| {
            p.strip_prefix(&dir)
                .is_some_and(|rest| !rest.contains('/') && rest.ends_with(".prefab"))
        })
        .map(|(id, p)| PrefabEntry::new(id, p))
        .collect();
    out.sort_by(|a, b| a.path.cmp(&b.path));
    out
}
