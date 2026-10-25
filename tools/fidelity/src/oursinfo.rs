//! `ours-info.json`: rsf-game's `drawlist.json` with each draw's mesh and material resolved
//! against the client install (shader name, submesh index count, key colours, bound texture
//! slots), so `fidelity drawmatch` can key our draws by the same shader + geometry the vanilla
//! capture is keyed by, without itself opening the install. Written by `shader-oracle oursinfo`.

use crate::drawlist::Camera;
use serde::{Deserialize, Serialize};
use std::path::Path;

pub const FILE: &str = "ours-info.json";

/// One resolved rsf-game draw.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct OursDraw {
    /// Object-to-world top three rows (row-major), Unity space; translation is cols 3/7/11.
    pub world: [f32; 12],
    /// `prefab` | `grass` | `shadow_only`.
    pub kind: String,
    /// The material's shader name (install), e.g. `Core/Foliage`; empty if unresolved.
    pub shader: String,
    pub material: String,
    pub mat_path_id: i64,
    pub mesh_cab: String,
    pub mesh_path_id: i64,
    pub submesh: u32,
    /// Submesh index count (0 if the mesh could not be read).
    pub index_count: u32,
    /// Serialized material Color properties.
    pub colors: Vec<(String, [f32; 4])>,
    /// Names of bound (non-null) texture slots.
    pub textures: Vec<String>,
}

impl OursDraw {
    pub fn world_pos(&self) -> [f32; 3] {
        [self.world[3], self.world[7], self.world[11]]
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
pub struct OursInfo {
    pub scene: String,
    pub camera: Option<Camera>,
    pub draws: Vec<OursDraw>,
    /// Draws whose material had no install source.
    #[serde(default)]
    pub skipped: u32,
    /// rsf-game drew the terrain (via the terrain mesh, not a `draws` entry).
    #[serde(default)]
    pub terrain: bool,
    /// rsf-game drew the ocean (via the water system, not a `draws` entry).
    #[serde(default)]
    pub ocean: bool,
}

impl OursInfo {
    pub fn write(&self, path: &Path) -> std::io::Result<()> {
        if let Some(p) = path.parent() {
            std::fs::create_dir_all(p)?;
        }
        let text = serde_json::to_string(self).map_err(std::io::Error::other)?;
        std::fs::write(path, text)
    }

    pub fn read(path: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))
    }
}
