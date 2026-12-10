//! `TerrainHeightMap.deepSeaHeights`' frame: `DeepSeaManager.DeepSeaBounds` and the floor value
//! the layer is reset to. GetHeight/GetNormal sample this layer instead of the map's inside the
//! bounds (TerrainHeightMap.cs:405, :570).

use std::sync::Arc;

/// `DeepSeaManager.DeepSeaBounds.min` (centre (−5900, 0, 0), size 4000).
pub const MIN: [f32; 3] = [-7900.0, -2000.0, -2000.0];
pub const SIZE: f32 = 4000.0;
/// `DeepSeaManager.SeaFloorDepth`.
pub const FLOOR_DEPTH: f32 = -50.0;

/// port: DeepSeaManager.IsInsideDeepSea(Vector3) (`Bounds.Contains`).
pub fn contains(x: f32, y: f32, z: f32) -> bool {
    (x + 5900.0).abs() <= 2000.0 && y.abs() <= 2000.0 && z.abs() <= 2000.0
}

/// port: DeepSeaManager.NormalizeX, when `(x, 0, z)` is inside the deep sea.
/// Gotcha: callers have no y; every deep-sea height query is within ±2000 of it.
/// port: DeepSeaManager.NormalizeZ
pub fn normalize(x: f32, z: f32) -> Option<(f32, f32)> {
    let n = |p: f32, m: f32| ((f64::from(p) - f64::from(m)) / f64::from(SIZE)) as f32;
    contains(x, 0.0, z).then(|| (n(x, MIN[0]), n(z, MIN[2])))
}

/// `BitUtility.Float2Short`.
pub fn float2short(f: f32) -> i16 {
    rsf_cast::f64_i16(f64::from(f) * 32766.0 + 0.5)
}

/// `TerrainMeta.NormalizeY` (Position.y −500, OneOverSize.y 1/1000).
pub fn normalize_y(y: f32) -> f32 {
    ((f64::from(y) + 500.0) * f64::from(1.0f32 / 1000.0)) as f32
}

/// port: TerrainHeightMap.ResetDeepSeaToFloor — a `res`² layer at the sea floor.
pub fn floor_layer(res: usize) -> Arc<Vec<i16>> {
    Arc::new(vec![float2short(normalize_y(FLOOR_DEPTH)); res * res])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounds_are_inclusive_and_normalize_to_unit() {
        assert_eq!(normalize(-7900.0, -2000.0), Some((0.0, 0.0)));
        assert_eq!(normalize(-3900.0, 2000.0), Some((1.0, 1.0)));
        assert_eq!(normalize(-3899.0, 0.0), None);
        assert!(!contains(-5900.0, 2001.0, 0.0));
    }
}
