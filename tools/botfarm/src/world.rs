//! The worlds the farm boots vanilla on (`--world NAME`) and the per-world data ours replays them
//! with (docs/net/BOTFARM-RUN.md § Worlds).

use std::path::Path;

#[derive(Debug)]
pub struct World {
    pub name: &'static str,
    pub seed: u32,
    pub size: u32,
    /// tools/map-sav.ps1's `.sav` (its `.map` beside it), loaded instead of generating the world,
    /// so vanilla runs the exact map the collider bake is of.
    pub save: Option<&'static str>,
    /// `task physics:bake` of the world's `.map`: rally spots and the replays' `--colliders`.
    pub colliders: &'static str,
}

pub const DEFAULT: &str = "default";

pub const WORLDS: &[World] = &[
    World {
        name: DEFAULT,
        seed: 12345,
        size: 1000,
        save: None,
        colliders: "out/physics/26139947/colliders.bin",
    },
    // Open grassland outside every monument's no-build volume: building scenarios can place.
    World {
        name: "bigmap",
        seed: 2026,
        size: 2000,
        save: Some("out/m2-26139947-2000/proceduralmap.2000.2026.289.sav"),
        colliders: "out/physics/26139947/proceduralmap.2000.2026.289/colliders.bin",
    },
];

pub fn find(name: &str) -> Result<&'static World, String> {
    WORLDS.iter().find(|w| w.name == name).ok_or_else(|| {
        let names: Vec<_> = WORLDS.iter().map(|w| w.name).collect();
        format!("unknown world {name} (known: {})", names.join(", "))
    })
}

/// `<run>/replay.args`: the extra replay flags `tools/botfarm-replay.sh` re-replays a run with.
pub fn write_replay_args(run_dir: &Path, colliders: &Path) -> Result<(), String> {
    let p = run_dir.join("replay.args");
    std::fs::write(&p, format!("--colliders {}\n", colliders.display()))
        .map_err(|e| format!("{}: {e}", p.display()))
}
