//! One benchmark run: per item (a monument, a raid run, ...) its load time and, per camera point,
//! frame statistics, GPU span medians and scene counts.

use crate::stats::FrameStats;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Report {
    /// Benchmark scene, e.g. `monument`.
    pub scene: String,
    /// Client build the assets came from.
    pub client_build: Option<String>,
    pub git: Option<String>,
    /// Unix seconds at the start of the run.
    pub started: u64,
    pub width: u32,
    pub height: u32,
    pub gpu_timings: bool,
    /// Seconds measured per camera point.
    pub secs_per_point: f32,
    pub items: Vec<Item>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Item {
    pub name: String,
    /// Spawn to loading idle (prefabs, textures settled, pipelines compiled).
    pub load_secs: f64,
    pub failed: bool,
    pub points: Vec<Point>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Point {
    pub name: String,
    pub frames: FrameStats,
    /// Render span -> median GPU ms per frame; empty without `--gpu-timings`.
    pub gpu_ms: BTreeMap<String, f64>,
    /// Scene counts at the end of the window (mesh entities, visible ones, ...).
    pub counts: BTreeMap<String, u64>,
}

impl Point {
    /// Sum of the top-level spans; nested spans (`a/b`) are already inside their parent.
    pub fn gpu_total(&self) -> f64 {
        self.gpu_ms
            .iter()
            .filter(|(k, _)| !k.contains('/'))
            .map(|(_, v)| v)
            .sum()
    }
}

impl Report {
    pub fn read(path: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))
    }

    pub fn write(&self, path: &Path) -> Result<(), String> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))
    }
}
