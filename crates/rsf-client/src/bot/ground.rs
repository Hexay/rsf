//! The `.map`'s terrain heights: walking and placement stay on the ground.

use std::path::Path;

use crate::error::{ClientError, Result};

pub fn load(path: &Path) -> Result<rsf_physics::Terrain> {
    let err = |e: String| ClientError::Protocol(format!("{}: {e}", path.display()));
    let bytes = std::fs::read(path).map_err(|e| err(e.to_string()))?;
    let map = rustmap_format::parse(&bytes).map_err(|e| err(format!("{e:?}")))?;
    rsf_physics::Terrain::from_map(&map).map_err(err)
}
