//! Runtime tile building (`BackgroundTileBuilder`): vanilla's own native Recast chain on the same
//! inputs, so a rebuilt tile is byte-equal to vanilla's (docs/server/AI.md § Tile builds).

pub mod builder;
pub mod cache;
pub mod doors;
pub mod gates;
pub mod stats;
#[cfg(test)]
mod doors_tests;
pub mod ffi;
pub mod geo;
pub mod native;
pub mod params;
pub mod terrain;
pub mod tile;
