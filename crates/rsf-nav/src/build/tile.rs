//! `BackgroundTileBuilder.DoWorkFromBackgroundThread`: a tile's terrain + source triangles through
//! the native Recast chain to Detour tile bytes.

use super::params::{BuildParams, BuildVolume, Grid};
use super::terrain::{self, Layer, TerrainMeta};
use crate::NavMesh;
use crate::ffi::{Ptr, V3};

/// `BackgroundTileBuilder.boxTriangleIndices`.
const BOX_TRIS: [i32; 36] = [7, 4, 3, 7, 6, 4, 4, 6, 5, 4, 5, 0, 4, 5, 1, 4, 1, 0, 5, 6, 2, 5, 2, 1, 6, 7, 3, 6, 3, 2, 0, 1, 3, 0, 3, 7];

/// Unity's `Matrix4x4`, column-major (`m[col][row]`).
pub type Mat4 = [[f32; 4]; 4];

/// A collider mesh as `MeshCache` holds it (`sharedMesh.vertices` / `.triangles`, local space).
pub trait MeshData {
    fn vertex_count(&self) -> usize;
    fn vertex(&self, i: usize) -> [f32; 3];
    fn triangle_count(&self) -> usize;
    fn triangle(&self, i: usize) -> [u32; 3];
}

/// `ThreadSafeNavMeshBuildSource` with its mesh resolved.
#[derive(Clone, Copy)]
pub enum Shape<'a> {
    Box { size: [f32; 3] },
    Mesh(&'a dyn MeshData),
}

#[derive(Clone, Copy)]
pub struct Source<'a> {
    pub shape: Shape<'a>,
    pub transform: Mat4,
    pub force_unwalkable: bool,
}

/// `TileBuildResultCode`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fail {
    NoGeometry = 2,
    CreateHeightFieldError = 3,
    CreateCompactHeightFieldError = 4,
    CreatePolymeshError = 5,
    CreateDetailPolymeshError = 6,
    CreateAndAddNavDataError = 7,
    SpanHeightError = 9,
}

/// The terrain layers `ExtractTerrainGeometry` samples.
pub struct Terrain<'a> {
    pub height: Layer<'a, i16>,
    pub alpha: Layer<'a, u8>,
    pub meta: TerrainMeta,
    /// `TerrainHeightMap.deepSeaHeights` (the map's `res`), sampled for tiles centred inside
    /// `DeepSeaBounds`.
    pub deep_sea: Option<Layer<'a, i16>>,
}

/// The tile-build convars (`RustNav.legacyBuild`, `detailSampleDistMult`, `detailSampleMaxErrorMult`).
#[derive(Debug, Clone, Copy)]
pub struct Knobs {
    pub legacy: bool,
    pub detail_dist: f32,
    pub detail_error: f32,
    /// The requesting frame, for `RSF_NAVGEO_DUMP` file names (`geo`).
    pub frame: i64,
}

impl Default for Knobs {
    fn default() -> Self {
        Self { legacy: false, detail_dist: 12.0, detail_error: 1.0, frame: -1 }
    }
}

/// `Matrix4x4.MultiplyPoint3x4` (one double expression per component).
pub fn mul_point(m: &Mat4, p: [f32; 3]) -> V3 {
    let r = |k: usize| {
        (f64::from(m[0][k]) * f64::from(p[0]) + f64::from(m[1][k]) * f64::from(p[1]) + f64::from(m[2][k]) * f64::from(p[2]) + f64::from(m[3][k]))
            as f32
    };
    V3 { x: r(0), y: r(1), z: r(2) }
}

/// `Matrix4x4 * Matrix4x4` (managed operator).
pub fn mul_mat(a: &Mat4, b: &Mat4) -> Mat4 {
    let mut o = [[0.0; 4]; 4];
    for (c, col) in o.iter_mut().enumerate() {
        for (r, v) in col.iter_mut().enumerate() {
            *v = (0..4).map(|k| f64::from(a[k][r]) * f64::from(b[c][k])).sum::<f64>() as f32;
        }
    }
    o
}

/// `Matrix4x4.Translate`.
pub fn translate(t: [f32; 3]) -> Mat4 {
    [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [t[0], t[1], t[2], 1.0]]
}

fn append(verts: &mut Vec<V3>, tris: &mut Vec<i32>, s: &Source<'_>) {
    let base = verts.len() as i32;
    match &s.shape {
        Shape::Box { size } => {
            let h = size.map(|v| v * 0.5);
            let c = [[-h[0], -h[1], -h[2]], [h[0], -h[1], -h[2]], [h[0], -h[1], h[2]], [-h[0], -h[1], h[2]]];
            let corners = c.iter().map(|&[x, _, z]| [x, -h[1], z]).chain(c.iter().map(|&[x, _, z]| [x, h[1], z]));
            tris.extend(BOX_TRIS.iter().map(|i| base + i));
            verts.extend(corners.map(|p| mul_point(&s.transform, p)));
        }
        Shape::Mesh(m) => {
            tris.extend((0..m.triangle_count()).flat_map(|i| m.triangle(i)).map(|i| base + i as i32));
            verts.extend((0..m.vertex_count()).map(|i| mul_point(&s.transform, m.vertex(i))));
        }
    }
}

fn fill_areas(areas: &mut Vec<u8>, index_count: usize, area: u8) {
    let n = index_count / 3;
    if n > areas.len() {
        areas.resize(n, area);
    }
}

/// Frees a native build object on scope exit.
struct Owned(Ptr, super::ffi::FreePtr);

impl Drop for Owned {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: allocated by the matching Create* export, freed once.
            unsafe { (self.1)(self.0) };
        }
    }
}

impl NavMesh {
    /// port: Rust.Ai.Gen2.Nav.BackgroundTileBuilder.DoWorkFromBackgroundThread
    /// Detour tile bytes for tile (tx, ty) from `terrain` and `sources` under `params` (the
    /// navmesh's lo- or hi-res set, `DoInitialWorkOnMainThread`'s choice).
    #[allow(clippy::too_many_arguments)]
    pub fn build_tile(
        &self,
        grid: &Grid,
        params: &BuildParams,
        tx: i32,
        ty: i32,
        terrain: Option<&Terrain<'_>>,
        sources: &[Source<'_>],
        volumes: &[BuildVolume],
        knobs: Knobs,
    ) -> Result<Vec<u8>, Fail> {
        let api = &self.api.build;
        let unwalkable = sources.iter().any(|s| s.force_unwalkable);
        let (mut verts, mut tris, mut areas) = (Vec::new(), Vec::new(), Vec::new());
        let bounds = grid.expand(grid.tile_bounds(tx, ty));
        if let Some(t) = terrain {
            let (m, size) = (bounds.min(), rsf_unity::mathf::ceil_to_int(bounds.size()[0]));
            let centre = |c: f32| (f64::from(c) + f64::from(size as f32 * 0.5)) as f32;
            let deep = t.deep_sea.as_ref().filter(|_| terrain::inside_deep_sea(centre(m[0]), centre(m[2])));
            let (h, hm) = match deep {
                Some(d) => (d, terrain::deep_sea_meta(&t.meta)),
                None => (&t.height, t.meta),
            };
            terrain::extract(h, &hm, &t.alpha, &t.meta, [m[0], 0.0, m[2]], size, &mut verts, &mut tris);
        }
        for s in sources {
            if unwalkable {
                fill_areas(&mut areas, tris.len(), 0);
            }
            append(&mut verts, &mut tris, s);
            if unwalkable {
                fill_areas(&mut areas, tris.len(), if s.force_unwalkable { 62 } else { 0 });
            }
        }
        if unwalkable {
            fill_areas(&mut areas, tris.len(), 0);
        }
        if verts.is_empty() || tris.is_empty() {
            return Err(Fail::NoGeometry);
        }
        let (bmin, bmax) = (bounds.min(), bounds.max());
        let (mut lo, mut hi) = (0.0f32, 0.0f32);
        // SAFETY: verts/tris hold tris.len()/3 triangles indexing verts.
        let ok = unsafe { (api.y_extent)(verts.as_ptr(), tris.as_ptr(), (tris.len() / 3) as i32, bmin[0], bmax[0], bmin[2], bmax[2], &mut lo, &mut hi) };
        if ok == 0 {
            return Err(Fail::NoGeometry);
        }
        let ch = params.cell_height;
        let pad = ch * 2.0;
        let nav = grid.p.bounds;
        lo = (lo - pad).max(nav.min()[1] - pad);
        hi = (hi + pad).min(nav.max()[1] + pad);
        if lo > hi {
            return Err(Fail::NoGeometry);
        }
        let y0 = nav.min()[1];
        lo = (f64::from(y0) + f64::from(((f64::from(lo) - f64::from(y0)) / f64::from(ch)) as f32).floor() * f64::from(ch)) as f32;
        if rsf_unity::mathf::ceil_to_int(((f64::from(hi) - f64::from(lo)) / f64::from(ch)) as f32) > 8191 {
            return Err(Fail::SpanHeightError);
        }
        let tb = grid.tile_bounds(tx, ty);
        let (b0, b1) = (V3 { x: tb.min()[0], y: lo, z: tb.min()[2] }, V3 { x: tb.max()[0], y: hi, z: tb.max()[2] });
        if let Some(dir) = std::env::var_os("RSF_NAVGEO_DUMP") {
            let _ = super::geo::dump(dir.as_ref(), knobs.frame, params, tx, ty, b0, b1, &verts, &tris, &areas);
        }
        let area_ptr = if unwalkable { areas.as_ptr() } else { std::ptr::null() };
        // SAFETY: every pointer lives for its call; each Create* result is freed by its Owned.
        unsafe {
            (api.set_legacy)(u8::from(knobs.legacy));
            let hf = Owned((api.heightfield)(params, verts.as_ptr(), verts.len() as i32, tris.as_ptr(), (tris.len() / 3) as i32, &b0, &b1, area_ptr), api.free_heightfield);
            if hf.0.is_null() {
                return Err(Fail::CreateHeightFieldError);
            }
            let vol = if volumes.is_empty() { std::ptr::null() } else { volumes.as_ptr() };
            let chf = Owned((api.compact)(params, hf.0, vol, volumes.len() as i32), api.free_compact);
            if chf.0.is_null() {
                return Err(Fail::CreateCompactHeightFieldError);
            }
            let pm = Owned((api.polymesh)(params, chf.0), api.free_polymesh);
            if pm.0.is_null() {
                return Err(Fail::CreatePolymeshError);
            }
            let dm = if params.build_detail_mesh != 0 {
                let d = Owned((api.detail)(params, pm.0, chf.0, knobs.detail_dist, knobs.detail_error), api.free_detail);
                if d.0.is_null() {
                    return Err(Fail::CreateDetailPolymeshError);
                }
                d
            } else {
                Owned(std::ptr::null_mut(), api.free_detail)
            };
            let mut n = 0;
            let data = (api.nav_data)(params, tx, ty, pm.0, dm.0, &mut n);
            if data.is_null() {
                return Err(Fail::CreateAndAddNavDataError);
            }
            let out = std::slice::from_raw_parts(data.cast::<u8>(), n.max(0) as usize).to_vec();
            (api.free_tile)(data);
            Ok(out)
        }
    }
}
