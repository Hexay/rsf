//! `RustNavmesh`'s managed half: the tile table, change/data versions and the save window and
//! flight (BeginSave → the save thread → CompleteSaveOnMainThread). Natives, the tile builder,
//! the door gates and the save thread are [`MeshEnv`]'s.

mod env;
mod flight;

pub use env::{MeshEnv, SaveConvars, SaveRequest};
pub use flight::{delete_stale_temp_file, resolve_save_flags};

use crate::build::params::{Bounds, Grid, Payload};
use crate::navigation::{self, NavLog};
use crate::save::SaveWindow;
use crate::save_stats::SaveStats;

/// `RustNavmesh.TempSaveSuffix`.
pub const TEMP_SAVE_SUFFIX: &str = ".new";

/// `Rust.Ai.Gen2.Nav.Tile`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Tile {
    pub tx: i32,
    pub ty: i32,
    pub has_data: bool,
    pub was_built_once: bool,
    pub dirty_since_save: bool,
}


#[derive(Debug, Clone, Default)]
pub struct Managed {
    /// `NavMeshHandle != IntPtr.Zero`.
    pub has_handle: bool,
    /// `tiles` (`None` once disposed), row-major by `tileNum.x`.
    pub tiles: Option<Vec<Tile>>,
    pub tile_num: [i32; 2],
    /// `BuildParams`, `BuildParamsHiRes`, `CurrentNavmeshBounds`, `tileNum` for the save payload.
    pub payload: Payload,
    pub debug_name: String,
    pub built_start_time: f64,
    pub last_full_build_seconds: f64,
    /// port: Rust.Ai.Gen2.Nav.RustNavmesh.get_NumBuiltTiles
    pub num_built_tiles: i32,
    pub emit_tile_change_events: bool,
    /// port: Rust.Ai.Gen2.Nav.RustNavmesh.get_CullTilesFarFromShore
    /// port: Rust.Ai.Gen2.Nav.RustNavmesh.set_CullTilesFarFromShore
    pub cull_tiles_far_from_shore: bool,
    /// port: Rust.Ai.Gen2.Nav.RustNavmesh.get_TileChangeVersion
    /// port: Rust.Ai.Gen2.Nav.RustNavmesh.set_TileChangeVersion
    pub tile_change_version: i32,
    /// port: Rust.Ai.Gen2.Nav.RustNavmesh.get_TileDataVersion
    /// port: Rust.Ai.Gen2.Nav.RustNavmesh.set_TileDataVersion
    pub tile_data_version: i32,
    pub data_version_at_last_save: i32,
    /// `dirtyTilesSinceSave`, `tilesWithData` and the delta base.
    pub window: SaveWindow,
    /// port: Rust.Ai.Gen2.Nav.RustNavmesh.get_IsSaveInFlight
    /// port: Rust.Ai.Gen2.Nav.RustNavmesh.set_IsSaveInFlight
    pub is_save_in_flight: bool,
    /// port: Rust.Ai.Gen2.Nav.RustNavmesh.get_LastSaveStats
    /// port: Rust.Ai.Gen2.Nav.RustNavmesh.set_LastSaveStats
    pub last_save_stats: SaveStats,
    pub in_flight_stats: SaveStats,
    pub in_flight_path: Option<String>,
    pub follow_up_path: Option<String>,
}

impl Managed {
    /// port: Rust.Ai.Gen2.Nav.RustNavmesh.TotalTiles
    pub fn total_tiles(&self) -> i32 {
        self.tiles.as_ref().map_or(0, |t| t.len() as i32)
    }

    fn built(&self) -> bool {
        self.has_handle && self.num_built_tiles == self.total_tiles()
    }

    /// port: Rust.Ai.Gen2.Nav.RustNavmesh.NotifyPolyFlagsChanged
    pub fn notify_poly_flags_changed(&mut self) {
        self.tile_change_version += 1;
    }

    /// port: Rust.Ai.Gen2.Nav.RustNavmesh.GetTile
    /// Its index into `tiles` (`Mathx.FlattenArrayCoord`).
    pub fn get_tile(&self, tx: i32, ty: i32) -> Option<usize> {
        let [nx, ny] = self.tile_num;
        if self.tiles.is_none() || tx < 0 || ty < 0 || tx >= nx || ty >= ny {
            return None;
        }
        Some((tx + ty * nx) as usize)
    }

    /// port: Rust.Ai.Gen2.Nav.RustNavmesh.MarkTileAsBuilt
    pub fn mark_tile_as_built(&mut self, tile: Option<usize>, data_changed: bool, env: &mut impl MeshEnv) {
        let Some(i) = tile else { return };
        let Some(tiles) = self.tiles.as_mut() else { return };
        let t = &mut tiles[i];
        self.tile_change_version += 1;
        if data_changed {
            self.tile_data_version += 1;
            if self.window.delta_base_path.is_some() && !t.dirty_since_save {
                t.dirty_since_save = true;
                self.window.dirty_tiles_since_save.push((t.tx, t.ty));
            }
        }
        let (tx, ty) = (t.tx, t.ty);
        let first = !t.was_built_once;
        t.was_built_once = true;
        if self.emit_tile_change_events {
            env.notify_default_tile_changed(tx, ty);
        }
        if first {
            self.num_built_tiles += 1;
            if self.built() {
                self.last_full_build_seconds = env.realtime() - self.built_start_time;
                // TODO(exact): .NET "F2" midpoint rounding (away from zero) vs Rust's to-even.
                navigation::log(
                    env,
                    &format!(
                        "Navmesh '{}' is now fully built in {:.2} seconds ({} tiles).",
                        self.debug_name, self.last_full_build_seconds, self.num_built_tiles
                    ),
                );
            }
        }
    }

    /// port: Rust.Ai.Gen2.Nav.RustNavmesh.ClearDirtyTilesSinceSave
    pub fn clear_dirty_tiles_since_save(&mut self) {
        let dirty = std::mem::take(&mut self.window.dirty_tiles_since_save);
        for (tx, ty) in dirty {
            if let (Some(i), Some(tiles)) = (self.get_tile(tx, ty), self.tiles.as_mut()) {
                tiles[i].dirty_since_save = false;
            }
        }
    }

    /// port: Rust.Ai.Gen2.Nav.RustNavmesh.ConsumeSaveWindow
    /// (dirtyTiles, dataVersionDelta).
    pub fn consume_save_window(&mut self) -> (i32, i32) {
        let dirty = self.window.dirty_tiles_since_save.len() as i32;
        let delta = self.tile_data_version - self.data_version_at_last_save;
        self.data_version_at_last_save = self.tile_data_version;
        self.clear_dirty_tiles_since_save();
        (dirty, delta)
    }

    /// port: Rust.Ai.Gen2.Nav.RustNavmesh.NotifyDoorBoxTilesChanged
    /// Every tile the door box's XZ-axis-aligned extent touches.
    pub fn notify_door_box_tiles_changed(&self, center: [f32; 3], half: [f32; 3], axis_xz: [f32; 2], env: &mut impl MeshEnv) {
        if !self.emit_tile_change_events {
            return;
        }
        let (ax, az) = (axis_xz[0].abs(), axis_xz[1].abs());
        let v = [ax * half[0] + az * half[2], half[1], az * half[0] + ax * half[2]];
        let grid = Grid::new(Payload { tile_num: self.tile_num, ..self.payload });
        let lo = grid.tile_of([center[0] - v[0], center[1] - v[1], center[2] - v[2]]);
        let hi = grid.tile_of([center[0] + v[0], center[1] + v[1], center[2] + v[2]]);
        for i in lo[0]..=hi[0] {
            for j in lo[1]..=hi[1] {
                env.notify_default_tile_changed(i, j);
            }
        }
    }
}

/// port: Rust.Ai.Gen2.Nav.RustNavmesh.DefaultNavmeshBounds
/// `new Bounds(TerrainMeta.Center, TerrainMeta.Size)`.
pub fn default_navmesh_bounds(terrain_center: [f32; 3], terrain_size: [f32; 3]) -> Bounds {
    Bounds::new(terrain_center, terrain_size)
}

/// port: Rust.Ai.Gen2.Nav.RustNavmesh.FillPathFromPathBuffer
/// The first `count` points of the static `PathBuffer` into `path`; false (and nothing written) on
/// an invalid navmesh. `log_issues` = `AI.logIssues`.
pub fn fill_path_from_path_buffer(valid: bool, log_issues: bool, buffer: &[[f32; 3]], count: usize, path: &mut Vec<[f32; 3]>, log: &impl NavLog) -> bool {
    if !valid {
        if log_issues {
            navigation::log_error(log, "NavMesh has not been built yet.");
        }
        return false;
    }
    path.clear();
    path.reserve(count);
    path.extend_from_slice(&buffer[..count]);
    true
}
