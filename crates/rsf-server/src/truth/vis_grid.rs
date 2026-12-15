//! Truth `visgrid.json` (tools/truth VisGridDump): the scene's `NetworkVisibilityGrid` settings,
//! which differ from the class's field defaults (`switchTolerance` 16, not 20). Optional: without
//! the file, [`VisGridSettings::default`] holds the values of out/truth/26139947/visgrid.json.

use crate::Error;

pub const FILE: &str = "visgrid.json";

/// (vanilla field, the `VisibilityGrid` field built from it; `#[methods]` reads name the latter).
pub const FIELDS: [(&str, &str); 13] = [
    ("gridSize", "layers"),
    ("baseCellSize", "layers"),
    ("baseCellSize", "base_cell_size"),
    ("dynamicDungeonsCellSize", "layers"),
    ("startID", "start_id"),
    ("visibilityRadiusNear", "radius_near"),
    ("visibilityRadiusFar", "radius_far"),
    ("visibilityRadiusFar", "offsets"),
    ("switchTolerance", "switch_tolerance"),
    ("cavesThreshold", "caves_threshold"),
    ("tunnelsThreshold", "tunnels_threshold"),
    ("dynamicDungeonsThreshold", "dungeons_threshold"),
    ("dynamicDungeonsInterval", "dungeons_interval"),
];

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VisGridSettings {
    pub grid_size: i32,
    pub base_cell_size: i32,
    pub dungeons_cell_size: f32,
    pub start_id: i32,
    pub radius_near: i32,
    pub radius_far: i32,
    pub switch_tolerance: f32,
    pub caves_threshold: f32,
    pub tunnels_threshold: f32,
    pub dungeons_threshold: f32,
    pub dungeons_interval: f32,
}

impl Default for VisGridSettings {
    /// out/truth/26139947/visgrid.json (also every kscale/scale vector's recorded `this`).
    fn default() -> Self {
        Self {
            grid_size: 16384,
            base_cell_size: 32,
            dungeons_cell_size: 200.0,
            start_id: 1024,
            radius_near: 4,
            radius_far: 8,
            switch_tolerance: 16.0,
            caves_threshold: -0.5,
            tunnels_threshold: -20.0,
            dungeons_threshold: 1000.0,
            dungeons_interval: 100.0,
        }
    }
}

impl VisGridSettings {
    /// Sets vanilla field `field` (a [`FIELDS`] name) to `v`.
    pub fn set(&mut self, field: &str, v: f32) -> Result<(), String> {
        let int = || if v.fract() == 0.0 { Ok(v as i32) } else { Err(format!("NetworkVisibilityGrid.{field} {v}: not an int")) };
        match field {
            "gridSize" => self.grid_size = int()?,
            "baseCellSize" => self.base_cell_size = int()?,
            "dynamicDungeonsCellSize" => self.dungeons_cell_size = v,
            "startID" => self.start_id = int()?,
            "visibilityRadiusNear" => self.radius_near = int()?,
            "visibilityRadiusFar" => self.radius_far = int()?,
            "switchTolerance" => self.switch_tolerance = v,
            "cavesThreshold" => self.caves_threshold = v,
            "tunnelsThreshold" => self.tunnels_threshold = v,
            "dynamicDungeonsThreshold" => self.dungeons_threshold = v,
            "dynamicDungeonsInterval" => self.dungeons_interval = v,
            _ => return Err(format!("NetworkVisibilityGrid.{field}: not a grid setting")),
        }
        Ok(())
    }

    pub fn from_json(text: &str) -> Result<Self, Error> {
        let v: serde_json::Value = serde_json::from_str(text).map_err(|e| format!("{FILE}: {e}"))?;
        let live = v.get("grids").and_then(serde_json::Value::as_array).into_iter().flatten();
        let live: Vec<_> = live.filter(|g| g.get("$live").and_then(serde_json::Value::as_bool) == Some(true)).collect();
        let [grid] = live[..] else { return Err(format!("{FILE}: {} $live grids, not 1", live.len()).into()) };
        let fields = grid.get("fields").ok_or_else(|| format!("{FILE}: no fields"))?;
        let mut s = Self::default();
        for (field, _) in FIELDS {
            let x = fields.get(field).and_then(serde_json::Value::as_f64).ok_or_else(|| format!("{FILE}: no number {field}"))?;
            s.set(field, x as f32).map_err(|e| format!("{FILE}: {e}"))?;
        }
        Ok(s)
    }
}
