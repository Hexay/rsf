//! What the bots know about the build: prefab id → class chain (truth `entities.json`) and
//! StringPool id → name (truth `stringpool.json`), for targeting and for naming outcomes.

use std::collections::HashMap;
use std::path::Path;

use serde::Deserialize;

use crate::error::{ClientError, Result};

#[derive(Debug, Clone, Default)]
pub struct Prefab {
    /// File name without `.prefab`, e.g. `woodbox_deployed`.
    pub short: String,
    /// Full asset path, lowercase.
    pub path: String,
    /// Concrete class first, `BaseEntity` last.
    pub chain: Vec<String>,
}

#[derive(Debug, Default)]
pub struct Truth {
    pub prefabs: HashMap<u32, Prefab>,
    pub names: HashMap<u32, String>,
    /// Every class some prefab derives from; anything else in the surface is a component.
    classes: std::collections::HashSet<String>,
    /// `BaseEntity.bounds` per prefab (truth `components.json`).
    pub bounds: HashMap<u32, Bounds>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Bounds {
    pub center: Xyz,
    pub extents: Xyz,
}

#[derive(Debug, Clone, Copy, Deserialize)]
pub struct Xyz {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

#[derive(Deserialize)]
struct RawComponents {
    prefabs: Vec<RawBounds>,
}

#[derive(Deserialize)]
struct RawBounds {
    #[serde(rename = "prefabID")]
    prefab_id: Option<u32>,
    bounds: Option<Bounds>,
}

#[derive(Deserialize)]
struct RawEntity {
    #[serde(rename = "prefabID")]
    prefab_id: u32,
    path: String,
    #[serde(rename = "typeChain", default)]
    type_chain: Vec<String>,
}

#[derive(Deserialize)]
struct RawPool {
    #[serde(rename = "byName")]
    by_name: HashMap<String, u32>,
}

/// Gotcha: surface.json names classes with their namespace (`Rust.Ai.Gen2.Cow`), the truth chains
/// without it (`Cow`).
fn unqualified(class: &str) -> &str {
    class.rsplit('.').next().unwrap_or(class)
}

fn read(path: &Path) -> Result<String> {
    std::fs::read_to_string(path)
        .map_err(|e| ClientError::Protocol(format!("{}: {e}", path.display())))
}

impl Truth {
    /// `dir` = `out/truth/<build>`; a missing file leaves that half empty (warned).
    pub fn load(dir: &Path) -> Result<Self> {
        let mut t = Self::default();
        match read(&dir.join("entities.json")) {
            Ok(text) => {
                let raw: Vec<RawEntity> = serde_json::from_str(&text)
                    .map_err(|e| ClientError::Protocol(format!("entities.json: {e}")))?;
                for e in raw {
                    let short = e
                        .path
                        .rsplit('/')
                        .next()
                        .unwrap_or_default()
                        .trim_end_matches(".prefab")
                        .to_owned();
                    t.classes.extend(e.type_chain.iter().cloned());
                    let path = e.path.to_ascii_lowercase();
                    t.prefabs.insert(e.prefab_id, Prefab { short, path, chain: e.type_chain });
                }
            }
            Err(e) => tracing::warn!("{e}: bots cannot type nearby entities"),
        }
        match read(&dir.join("stringpool.json")) {
            Ok(text) => {
                let raw: RawPool = serde_json::from_str(&text)
                    .map_err(|e| ClientError::Protocol(format!("stringpool.json: {e}")))?;
                t.names = raw.by_name.into_iter().map(|(k, v)| (v, k)).collect();
            }
            Err(e) => tracing::warn!("{e}: outcomes show RPC ids, not names"),
        }
        match read(&dir.join("components.json")) {
            Ok(text) => {
                let raw: RawComponents = serde_json::from_str(&text)
                    .map_err(|e| ClientError::Protocol(format!("components.json: {e}")))?;
                t.bounds = raw.prefabs.into_iter().filter_map(|p| Some((p.prefab_id?, p.bounds?))).collect();
            }
            Err(e) => tracing::warn!("{e}: melee aims without bounds"),
        }
        Ok(t)
    }

    pub fn is(&self, prefab: u32, class: &str) -> bool {
        self.depth(prefab, class).is_some()
    }

    /// How far up `prefab`'s chain `class` sits (0 = its own type).
    pub fn depth(&self, prefab: u32, class: &str) -> Option<usize> {
        let class = unqualified(class);
        self.chain(prefab).iter().position(|c| c == class)
    }

    pub fn chain(&self, prefab: u32) -> &[String] {
        self.prefabs.get(&prefab).map_or(&[], |p| p.chain.as_slice())
    }

    pub fn is_entity_class(&self, class: &str) -> bool {
        self.classes.contains(unqualified(class))
    }

    pub fn short(&self, prefab: u32) -> String {
        self.prefabs
            .get(&prefab)
            .map_or_else(|| prefab.to_string(), |p| p.short.clone())
    }

    pub fn name(&self, id: u32) -> String {
        self.names.get(&id).cloned().unwrap_or_else(|| id.to_string())
    }
}
