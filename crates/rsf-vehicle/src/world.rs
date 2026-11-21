//! World lookups vehicle code makes (`TerrainPhysics`, `TerrainTexturing`'s shore query, `WorldSpline`).
//! The maps themselves are the engine's: their answers come in as arguments.

use crate::math::{Quat, V3, rotate};

/// port: TerrainPhysics.GetMaterial(Vector3) — `splat_max_index`: `splat.GetSplatMaxIndex(worldPos)`
/// (`None`: no splat map); the material's index into `materials`.
pub fn terrain_material(materials: usize, splat_max_index: Option<impl FnOnce() -> usize>) -> Option<usize> {
    let f = splat_max_index?;
    if materials == 0 {
        return None;
    }
    Some(f())
}

/// `ShoreVectorQueryStructure(MainlandShoreData, DeepSeaShoreData, DeepSeaBounds)`: the engine's
/// handles.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShoreQuery<M, B> {
    pub mainland: M,
    pub deep_sea: M,
    pub deep_sea_bounds: B,
}

/// port: TerrainTexturing.GetShoreVectorQueryStructure()
pub fn shore_vector_query<M, B>(mainland: M, deep_sea: M, deep_sea_bounds: B) -> ShoreQuery<M, B> {
    ShoreQuery { mainland, deep_sea, deep_sea_bounds }
}

/// The collider `ColliderEx.GetMaterialAt` is asked about.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Collider<M> {
    None,
    Terrain,
    /// Any other collider: its `sharedMaterial`.
    Other(M),
}

/// What `GetMaterialAt` returns.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Material<M> {
    /// `TerrainMeta.Config.WaterMaterial`
    Water,
    /// `TerrainMeta.Physics.GetMaterial(pos)` ([`terrain_material`]).
    Terrain,
    Shared(M),
}

/// port: UnityEngine.ColliderEx.GetMaterialAt(Collider,Vector3)
pub fn material_at<M>(obj: Collider<M>) -> Material<M> {
    match obj {
        Collider::None => Material::Water,
        Collider::Terrain => Material::Terrain,
        Collider::Other(m) => Material::Shared(m),
    }
}

/// port: TerrainTexturing.GetCoarseDistancesToShoreIndirect —
/// `results[i] = coarse distance of positions[i]` for each listed index (the job, run inline).
pub fn coarse_distances_to_shore_indirect(shore: &crate::shore::Shore, positions: &[V3], indices: &[i32], results: &mut [f32]) {
    for &i in indices {
        let i = i as usize;
        results[i] = shore.coarse_distance(positions[i]);
    }
}

/// port: WorldSplineSharedData.TryGetDataFor(WorldSpline,WorldSplineData&) — `shared`:
/// `instance.dataList` (`None`: no instance; its error log is not ported).
pub fn try_get_data_for<D>(shared: Option<&[D]>, data_index: i32) -> Option<&D> {
    let list = shared?;
    usize::try_from(data_index).ok().and_then(|i| list.get(i))
}

/// port: WorldSpline.GetData() — the shared entry, else `privateData` (built on first use while
/// playing by `make_private`: `new WorldSplineData(this)`).
pub fn spline_data<'a, D>(shared: Option<&'a [D]>, data_index: i32, private_data: &'a mut Option<D>, make_private: impl FnOnce() -> D) -> &'a D {
    if let Some(d) = try_get_data_for(shared, data_index) {
        return d;
    }
    private_data.get_or_insert_with(make_private)
}

/// port: WorldSpline.GetTangentCubicHermiteWorld(Single,WorldSplineData) — `local_tangent`:
/// `data.GetTangentCubicHermite(distance)`.
pub fn tangent_cubic_hermite_world(rotation: Quat, local_scale: V3, local_tangent: V3) -> V3 {
    let t = rotate(rotation, local_tangent);
    [t[0] * local_scale[0], t[1] * local_scale[1], t[2] * local_scale[2]]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tangent_rotates_then_scales() {
        let yaw90 = [0.0, std::f32::consts::FRAC_1_SQRT_2, 0.0, std::f32::consts::FRAC_1_SQRT_2];
        let t = tangent_cubic_hermite_world(yaw90, [2.0, 1.0, 1.0], [0.0, 0.0, 1.0]);
        assert!((t[0] - 2.0).abs() < 1e-6 && t[2].abs() < 1e-6, "{t:?}");
    }

    #[test]
    fn material_needs_splat_and_materials() {
        assert_eq!(terrain_material(0, Some(|| 1)), None);
        assert_eq!(terrain_material(3, None::<fn() -> usize>), None);
        assert_eq!(terrain_material(3, Some(|| 2)), Some(2));
    }
}
