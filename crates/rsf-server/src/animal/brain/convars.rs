use std::path::PathBuf;

/// The animal AI's command-line settings; `ServerConfig::ai` (docs/server/AI.md § Server).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AiConvars {
    /// `rsf.ai <prefabs.jsonl>`: run ours' brain for live animals of these classes.
    pub prefabs: Option<PathBuf>,
    /// `rsf.navmesh <file>`: the default navmesh (`RustNavmesh.Save` output) the agents walk.
    pub navmesh: Option<PathBuf>,
    /// `rsf.navtiles <navtiles.jsonl>`: vanilla's recorded default-navmesh tile changes, each
    /// stamped with its det frame (`navtiles` tool), landed on the NPC navmesh at that frame.
    pub navtiles: Option<PathBuf>,
    /// `rsf.rustnative <libRustNative.so>`: the player's install's library (never shipped).
    pub rustnative: Option<PathBuf>,
    /// `rsf.ai.live 1`: a replay's `animals` pins are dropped (no puppets, no pinned animal bites).
    pub live: bool,
    /// `rsf.ai.trace <file.jsonl>`: each brain's state changes and moving poses (`brain::trace`).
    pub trace: Option<PathBuf>,
    /// `rsf.npc.live 1`: live Gen1 brains for NPCs (`npc::brain`); a replay's `npcs` pins dropped.
    pub npc_live: bool,
    /// `rsf.npcs <npcs.json>` (default: the truth dir's).
    pub npcs: Option<PathBuf>,
    /// `rsf.npc.designs <cfg/ai dir>` (default: beside `rsf.rustnative`'s install).
    pub npc_designs: Option<PathBuf>,
}

impl AiConvars {
    pub fn owns(name: &str) -> bool {
        matches!(name, "rsf.ai" | "rsf.navmesh" | "rsf.navtiles" | "rsf.rustnative" | "rsf.ai.live" | "rsf.ai.trace" | "rsf.npc.live" | "rsf.npcs" | "rsf.npc.designs")
    }

    pub fn set(&mut self, name: &str, value: &str) -> Result<(), String> {
        let path = Some(PathBuf::from(value));
        match name {
            "rsf.ai.live" => self.live = matches!(value, "1" | "true"),
            "rsf.ai.trace" => self.trace = path,
            "rsf.npc.live" => self.npc_live = matches!(value, "1" | "true"),
            "rsf.npcs" => self.npcs = path,
            "rsf.npc.designs" => self.npc_designs = path,
            "rsf.ai" => self.prefabs = path,
            "rsf.navmesh" => self.navmesh = path,
            "rsf.navtiles" => self.navtiles = path,
            "rsf.rustnative" => self.rustnative = path,
            _ => return Err(format!("not an AI convar: {name}")),
        }
        Ok(())
    }
}
