//! Runtime tile building (`BackgroundTileBuilder`): vanilla's own native Recast chain on the same
//! inputs, so a rebuilt tile is byte-equal to vanilla's (docs/server/AI.md § Tile builds).

pub mod ffi;
pub mod params;
pub mod terrain;
pub mod tile;
