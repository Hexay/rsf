//! `ServerOcclusion` static grid helpers (ServerOcclusion.cs:251-359, 453-477). Breadth pass: unwired.
//! The statics `ChunkCount*`, `SubChunkCount*`, `Axis*` are `Grid.chunks/subs/axis`.

use super::{CACHE_VERSION, CHUNK, Cell, Grid, SUB};
use crate::math::Vec3;
use crate::occlusion::convars::OcclusionConvars;

/// `Mathf.RoundToInt` as `Grid::sub_grid` spells it (`Math.Round`: ties to even).
fn round_to_int(v: f32) -> i32 {
    v.round_ties_even() as i32
}

/// port: ServerOcclusion.GetGrid(Single,Single)
#[crate::probe::hit]
pub fn get_grid_axis(position: f32, axis: f32) -> i32 {
    round_to_int(position / CHUNK + axis / CHUNK)
}

/// port: ServerOcclusion.GetSubGrid(Single,Single)
#[crate::probe::hit]
pub fn get_sub_grid_axis(position: f32, axis: f32) -> i32 {
    round_to_int(position / SUB + axis / SUB)
}

/// port: ServerOcclusion.get_OcclusionEnabled —`-disable-server-occlusion` is `rsf.serverocclusion`.
#[crate::probe::hit]
pub fn occlusion_enabled(convars: &OcclusionConvars) -> bool {
    convars.enabled
}

/// port: ServerOcclusion.OcclusionIncludeRocks — true unless `-disable-server-occlusion-rocks`.
/// TODO(exact): the switch isn't modelled; `Grid::read` rejects a grid built without rocks.
#[crate::probe::hit]
pub fn occlusion_include_rocks() -> bool {
    true
}

/// port: ServerOcclusion.SubGridFilePath — `{Server.rootFolder}/{MapFileName - ".map"}_occlusion_3.dat`.
#[crate::probe::hit]
pub fn sub_grid_file_path(root_folder: &str, map_file_name: &str) -> String {
    format!("{root_folder}/{}_occlusion_{CACHE_VERSION}.dat", map_file_name.replace(".map", ""))
}

impl Grid {
    /// port: ServerOcclusion.GetGridIndex — `z·X·Y + y·X + x` (the jobs' `IsBlocked` uses `y·Z`).
    #[crate::probe::hit]
    pub fn get_grid_index(&self, x: i32, y: i32, z: i32) -> i32 {
        z * self.chunks[0] * self.chunks[1] + y * self.chunks[0] + x
    }

    /// port: ServerOcclusion.GetSubGridIndex
    #[crate::probe::hit]
    pub fn get_sub_grid_index(&self, x: i32, y: i32, z: i32) -> i32 {
        z * self.subs[0] * self.subs[1] + y * self.subs[0] + x
    }

    /// port: ServerOcclusion.GetGrid(Vector3) — `default(Grid)` (0,0,0) outside.
    #[crate::probe::hit]
    pub fn get_grid(&self, p: Vec3) -> Cell {
        let c = [get_grid_axis(p.x, self.axis[0]), get_grid_axis(p.y, self.axis[1]), get_grid_axis(p.z, self.axis[2])];
        if self.is_valid_grid(c[0], c[1], c[2]) { c } else { [0, 0, 0] }
    }

    /// port: ServerOcclusion.IsValidGrid
    #[crate::probe::hit]
    pub fn is_valid_grid(&self, x: i32, y: i32, z: i32) -> bool {
        let c = [x, y, z];
        (0..3).all(|i| c[i] >= 0 && c[i] < self.chunks[i])
    }

    /// port: ServerOcclusion.IsValidSubGrid
    #[crate::probe::hit]
    pub fn is_valid_sub_grid(&self, x: i32, y: i32, z: i32) -> bool {
        self.valid([x, y, z])
    }

    /// port: ServerOcclusion.WriteGridToFile — `Grid::read`'s format: count, includeRocks, then per
    /// chunk the bit length (0 = not created) and its bytes.
    #[crate::probe::hit]
    pub fn write_grid(&self) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&(self.bits.len() as i32).to_le_bytes());
        out.push(occlusion_include_rocks() as u8);
        for chunk in &self.bits {
            match chunk {
                None => out.extend_from_slice(&0i32.to_le_bytes()),
                Some(b) => {
                    out.extend_from_slice(&((b.len() * 8) as i32).to_le_bytes());
                    out.extend_from_slice(b);
                }
            }
        }
        out
    }
}
