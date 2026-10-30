//! The worlds the farm boots vanilla on (`--world NAME`; docs/net/BOTFARM-RUN.md § Worlds).
//! The collider bake is per build, not per world (prefab colliders the `.map` places), so every
//! world shares `--colliders`; the occlusion grid is found by the map's name.

#[derive(Debug)]
pub struct World {
    pub name: &'static str,
    pub seed: u32,
    pub size: u32,
    /// tools/map-sav.ps1's `.sav` (its `.map` beside it), loaded instead of generating the world.
    pub save: Option<&'static str>,
}

pub const DEFAULT: &str = "default";
/// The world without `--world`: every scenario places (`auto` and `reach` deploy, a template's
/// scenario runs `auto` half the time), and seed 12345 has no buildable spot.
pub const BUILD: &str = "bigmap";

pub const WORLDS: &[World] = &[
    World { name: DEFAULT, seed: 12345, size: 1000, save: None },
    // Open ground outside every monument's no-build volume: building scenarios can place.
    World {
        name: "bigmap",
        seed: 2026,
        size: 2000,
        save: Some("out/m2-26139947-2000/proceduralmap.2000.2026.289.sav"),
    },
];

pub fn find(name: &str) -> Result<&'static World, String> {
    WORLDS.iter().find(|w| w.name == name).ok_or_else(|| {
        let names: Vec<_> = WORLDS.iter().map(|w| w.name).collect();
        format!("unknown world {name} (known: {})", names.join(", "))
    })
}
