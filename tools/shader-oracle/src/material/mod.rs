//! rsf-game's material mapping (Unity material -> `Surface` -> RustSurface uniform), compiled
//! from rsf-game's own sources so the oracle tests production code, not a copy. Only `gpu` (the
//! Bevy material types) is replaced, by `gpu_shim`, with images as library indices.

#![allow(dead_code)]

#[path = "../../../../crates/rsf-game/src/material/blend.rs"]
mod blend;
#[path = "../../../../crates/rsf-game/src/material/ext.rs"]
pub mod ext;
#[path = "../../../../crates/rsf-game/src/material/fallback.rs"]
mod fallback;
#[path = "../../../../crates/rsf-game/src/material/family.rs"]
pub mod family;
#[path = "../../../../crates/rsf-game/src/material/foliage.rs"]
mod foliage;
#[path = "gpu_shim.rs"]
pub mod gpu;
#[path = "../../../../crates/rsf-game/src/material/props.rs"]
pub mod props;
#[path = "../../../../crates/rsf-game/src/material/standard.rs"]
pub mod standard;
#[path = "../../../../crates/rsf-game/src/material/state.rs"]
mod state;
#[path = "../../../../crates/rsf-game/src/material/surface.rs"]
pub mod surface;
#[path = "../../../../crates/rsf-game/src/material/terrain_layer.rs"]
mod terrain_layer;
