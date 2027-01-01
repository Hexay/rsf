use std::path::PathBuf;

/// The animal AI's command-line settings; `ServerConfig::ai` (docs/server/AI.md § Server).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AiConvars {
    /// `rsf.ai <prefabs.jsonl>`: run ours' brain for live animals of these classes.
    pub prefabs: Option<PathBuf>,
    /// `rsf.navmesh <file>`: the default navmesh (`RustNavmesh.Save` output) the agents walk.
    pub navmesh: Option<PathBuf>,
    /// `rsf.navmesh.own 1` (every replay and det run): animals, herd and NPCs each walk their own copy
    /// of `rsf.navmesh`, so the NPCs' tile builds reach no animal; else one is shared, as vanilla's.
    pub navmesh_own: bool,
    /// `rsf.navtiles <navtiles.jsonl>`: vanilla's recorded default-navmesh tile changes, each
    /// stamped with its det frame (`navtiles` tool): ours' tile builds are checked against them.
    pub navtiles: Option<PathBuf>,
    /// `rsf.navtiles.replay 1`: land the recorded changes at their frame instead of building
    /// (fallback; vanilla's state, not a port).
    pub navtiles_replay: bool,
    /// `rsf.navtiles.gate <det frame>`: `rsf.navmesh` is a det run's start save, so the load's
    /// rebuilds are already in it; tiles built before this frame park until it (the save's
    /// `OnNavmeshSaveGateLifted`, wall-clock in vanilla).
    pub navtiles_gate: Option<u64>,
    /// `rsf.navtiles.sync 1`: every rebuild builds and lands at its request (the det run's
    /// tools/tap `DetMode` forces `synchronous`), not at the frame's end. On under `rsf.lockstep`.
    pub navtiles_sync: bool,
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
    /// `rsf.livestock <livestock.jsonl>`: the LivestockAnimalFSM prefab records (`ai-prefab-states`).
    pub livestock: Option<PathBuf>,
    /// `rsf.livestock.shadow <trace.jsonl>`: run ours' livestock FSM beside the replay's herd
    /// pins, touching nothing, and trace its state entries against them (`brain::livestock`).
    /// `rsf.livestock.live` runs it without one, untraced.
    pub livestock_shadow: Option<PathBuf>,
    /// `rsf.livestock.navmesh <file>` / `rsf.livestock.native <libRustNative.so>`: the shadow's
    /// own navmesh (`rsf.navmesh` and `rsf.rustnative` also start other systems).
    pub livestock_navmesh: Option<PathBuf>,
    pub livestock_native: Option<PathBuf>,
    /// `rsf.livestock.navtiles <probe.jsonl>`: a clocked nav capture's tile landings, landed on the
    /// shadow's navmesh at their recorded `Time.time` (`brain::livestock` navtiles.rs).
    pub livestock_navtiles: Option<PathBuf>,
    /// `rsf.livestock.ai <prefabs.jsonl>`: the shadow's own `rsf.ai` prefab data for its senses
    /// (`rsf.ai` also starts the brains).
    pub livestock_ai: Option<PathBuf>,
    /// `rsf.livestock.live 1` (replays only; a server's herd always is live): the restored herd's FSMs drive it (pose, flags, sends) and its
    /// `herd_state`/`herd_flag` pins are dropped (`brain::livestock`).
    pub livestock_live: bool,
    /// `rsf.wolf.live 0`: Wolf2 brains get no predator graph and stay pinned. On (the default) they
    /// run it (with `rsf.ai.live`, their pins dropped). Open inputs: research/ai/gen2fsm.md § Live switch.
    pub wolf_off: bool,
    /// `rsf.croc.live 1`: crocodile brains run ours' CrocodileFSM graph, as `rsf.wolf.live` does
    /// wolves. Off: crocodiles stay pinned. Open inputs: research/ai/gen2fsm.md § Croc.
    pub croc_live: bool,
}

impl AiConvars {
    pub fn owns(name: &str) -> bool {
        matches!(
            name,
            "rsf.ai"
                | "rsf.navmesh"
                | "rsf.navmesh.own"
                | "rsf.navtiles"
                | "rsf.navtiles.replay"
                | "rsf.navtiles.gate"
                | "rsf.navtiles.sync"
                | "rsf.rustnative"
                | "rsf.ai.live"
                | "rsf.ai.trace"
                | "rsf.npc.live"
                | "rsf.npcs"
                | "rsf.npc.designs"
                | "rsf.livestock"
                | "rsf.livestock.shadow"
                | "rsf.livestock.navmesh"
                | "rsf.livestock.native"
                | "rsf.livestock.navtiles"
                | "rsf.livestock.ai"
                | "rsf.livestock.live"
                | "rsf.wolf.live"
                | "rsf.croc.live"
        )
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
            "rsf.navmesh.own" => self.navmesh_own = matches!(value, "1" | "true"),
            "rsf.navtiles" => self.navtiles = path,
            "rsf.navtiles.replay" => self.navtiles_replay = matches!(value, "1" | "true"),
            "rsf.navtiles.gate" => self.navtiles_gate = Some(value.parse().map_err(|e| format!("rsf.navtiles.gate: {e}"))?),
            "rsf.navtiles.sync" => self.navtiles_sync = matches!(value, "1" | "true"),
            "rsf.rustnative" => self.rustnative = path,
            "rsf.livestock" => self.livestock = path,
            "rsf.livestock.shadow" => self.livestock_shadow = path,
            "rsf.livestock.navmesh" => self.livestock_navmesh = path,
            "rsf.livestock.native" => self.livestock_native = path,
            "rsf.livestock.navtiles" => self.livestock_navtiles = path,
            "rsf.livestock.ai" => self.livestock_ai = path,
            "rsf.livestock.live" => self.livestock_live = matches!(value, "1" | "true"),
            "rsf.wolf.live" => self.wolf_off = !matches!(value, "1" | "true"),
            "rsf.croc.live" => self.croc_live = matches!(value, "1" | "true"),
            _ => return Err(format!("not an AI convar: {name}")),
        }
        Ok(())
    }
}
