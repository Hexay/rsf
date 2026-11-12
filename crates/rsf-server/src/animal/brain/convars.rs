use std::path::PathBuf;

/// The animal AI's command-line settings; `ServerConfig::ai` (docs/server/AI.md § Server).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AiConvars {
    /// `rsf.ai <prefabs.jsonl>`: run ours' brain for live animals of these classes.
    pub prefabs: Option<PathBuf>,
    /// `rsf.navmesh <file>`: the default navmesh (`RustNavmesh.Save` output) the agents walk.
    pub navmesh: Option<PathBuf>,
    /// `rsf.rustnative <libRustNative.so>`: the player's install's library (never shipped).
    pub rustnative: Option<PathBuf>,
}

impl AiConvars {
    pub fn owns(name: &str) -> bool {
        matches!(name, "rsf.ai" | "rsf.navmesh" | "rsf.rustnative")
    }

    pub fn set(&mut self, name: &str, value: &str) -> Result<(), String> {
        let path = Some(PathBuf::from(value));
        match name {
            "rsf.ai" => self.prefabs = path,
            "rsf.navmesh" => self.navmesh = path,
            "rsf.rustnative" => self.rustnative = path,
            _ => return Err(format!("not an AI convar: {name}")),
        }
        Ok(())
    }
}
