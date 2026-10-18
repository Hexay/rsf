//! Game data dumped by the truth extractor (docs/truth/TRUTH-EXTRACTOR.md). It is Facepunch's, so
//! it is read from `out/truth/<build>/` at startup (`rsf.truth`) and never checked in; a missing
//! file is a startup error.

pub mod items;
pub mod prefabs;

use std::collections::HashMap;
use std::path::Path;

pub use items::{ItemDefinition, ItemDefinitions};
pub use prefabs::{PrefabInfo, Prefabs};

use crate::Error;

#[derive(Debug, Clone, Default)]
pub struct Truth {
    pub items: ItemDefinitions,
    pub prefabs: Prefabs,
}

/// Reads `stringpool.json`, `entities.json` and `items.json` from `dir`.
pub fn load(dir: &Path) -> Result<Truth, Error> {
    let read = |name: &str| -> Result<String, Error> {
        let p = dir.join(name);
        std::fs::read_to_string(&p).map_err(|e| {
            format!(
                "{}: {e} (run `task truth`, or pass +rsf.truth <dir>)",
                p.display()
            )
            .into()
        })
    };
    let pool = string_pool(&read("stringpool.json")?)?;
    let prefabs = Prefabs::from_json(&read("entities.json")?, &pool)?;
    let items = ItemDefinitions::from_json(&read("items.json")?, &prefabs)?;
    Ok(Truth { items, prefabs })
}

/// stringpool.json's `byName`: lowercase name → `StringPool.Get` hash.
pub fn string_pool(json: &str) -> Result<HashMap<String, u32>, Error> {
    #[derive(serde::Deserialize)]
    struct Raw {
        #[serde(rename = "byName")]
        by_name: HashMap<String, u32>,
    }
    let raw: Raw = serde_json::from_str(json).map_err(|e| format!("stringpool.json: {e}"))?;
    Ok(raw.by_name)
}
