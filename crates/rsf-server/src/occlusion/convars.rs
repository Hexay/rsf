//! Server-occlusion settings: vanilla's `antihack.server_occlusion_*` convars (ConVar/AntiHack.cs,
//! defaults from there), its `-disable-server-occlusion` switch as `rsf.serverocclusion`, and
//! where the grid comes from (`rsf.occlusion`).

use std::path::PathBuf;

use super::trace::TraceLimits;

/// The per-build directory `rsf.occlusion`'s default reads `<map stem>_occlusion_3.dat` from
/// (`tools/occlusion-grid.ps1` writes it from a staging boot).
pub const DEFAULT_GRID_DIR: &str = "out/occlusion/26139947";

#[derive(Debug, Clone, PartialEq)]
pub enum GridSource {
    /// `DEFAULT_GRID_DIR/<map stem>_occlusion_3.dat`; missing → nothing blocked (warned).
    Default,
    Path(PathBuf),
    /// `rsf.occlusion none`: nothing blocked.
    None,
}

#[derive(Debug, Clone)]
pub struct OcclusionConvars {
    /// `ServerOcclusion.OcclusionEnabled` (true; `-disable-server-occlusion` → false).
    pub enabled: bool,
    pub grid: GridSource,
    pub admin_bypass: bool,
    pub caching: bool,
    pub disable_los: bool,
    pub disable_sleeper_los: bool,
    pub limits: TraceLimits,
}

impl Default for OcclusionConvars {
    fn default() -> Self {
        Self {
            enabled: true,
            grid: GridSource::Default,
            admin_bypass: false,
            caching: true,
            disable_los: false,
            disable_sleeper_los: false,
            limits: TraceLimits {
                blocked_grid_threshold: 0,
                neighbour_threshold: 2,
                use_neighbour_thresholds: false,
            },
        }
    }
}

impl OcclusionConvars {
    pub fn owns(name: &str) -> bool {
        name.starts_with("antihack.server_occlusion_")
            || name == "rsf.serverocclusion"
            || name == "rsf.occlusion"
    }

    pub fn set(&mut self, name: &str, value: &str) -> Result<(), String> {
        let flag = || crate::config::parse_bool(value).ok_or_else(|| "not a bool".to_owned());
        let int = || value.parse::<i32>().map_err(|e| e.to_string());
        match name.trim_start_matches("antihack.server_occlusion_") {
            "rsf.serverocclusion" => self.enabled = flag()?,
            "rsf.occlusion" if value.eq_ignore_ascii_case("none") => self.grid = GridSource::None,
            "rsf.occlusion" => self.grid = GridSource::Path(value.into()),
            "admin_bypass" => self.admin_bypass = flag()?,
            "blocked_grid_threshold" => self.limits.blocked_grid_threshold = int()?,
            "neighbour_threshold" => self.limits.neighbour_threshold = int()?,
            "use_neighbour_thresholds" => self.limits.use_neighbour_thresholds = flag()?,
            "caching" => self.caching = flag()?,
            "disable_los" => self.disable_los = flag()?,
            "disable_sleeper_los" => self.disable_sleeper_los = flag()?,
            // Vanilla rebuilds a missing grid and saves it; ours only reads.
            "save_grid" => _ = flag()?,
            _ => return Err("unknown server occlusion setting".into()),
        }
        Ok(())
    }

    /// The grid file for `map`, if any.
    pub fn grid_path(&self, map: &std::path::Path) -> Option<PathBuf> {
        let stem = map.file_stem()?.to_string_lossy().into_owned();
        let name = format!("{stem}_occlusion_{}.dat", super::grid::CACHE_VERSION);
        match &self.grid {
            GridSource::Default => Some(PathBuf::from(DEFAULT_GRID_DIR).join(name)),
            GridSource::Path(p) => Some(p.clone()),
            GridSource::None => None,
        }
    }
}
