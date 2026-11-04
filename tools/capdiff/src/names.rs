//! RPC names from the game's StringPool dump (out/truth/<build>/stringpool.json `byId`: a list
//! of `[id, lowercase name]`). Without the dump, names are the raw ids.

use std::collections::HashMap;

#[derive(Default)]
pub struct Names(HashMap<u32, String>);

#[derive(serde::Deserialize)]
struct Pool {
    #[serde(rename = "byId")]
    by_id: Vec<(u32, String)>,
}

impl Names {
    pub fn load(path: &str) -> Result<Self, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
        let pool: Pool = serde_json::from_str(&text).map_err(|e| format!("{path}: {e}"))?;
        Ok(Self(pool.by_id.into_iter().collect()))
    }

    pub fn from_pairs(pairs: impl IntoIterator<Item = (u32, String)>) -> Self {
        Self(pairs.into_iter().collect())
    }

    pub fn get(&self, id: u32) -> String {
        self.0.get(&id).cloned().unwrap_or_else(|| format!("#{id}"))
    }

    /// The id of a (lowercase) name; a scan, for the odd lookup.
    pub fn id_of(&self, name: &str) -> Option<u32> {
        self.0.iter().find(|(_, n)| *n == name).map(|(&id, _)| id)
    }
}
