//! A convex mesh cooked by PhysX 4.1.2 and its hull read back raw (`cpp/convex_export.cpp`), in the words
//! tools/truth ConvexHullDump writes for vanilla's: `convex-cook` compares the two.

use std::ffi::c_void;

use rsf_physics::mesh::cooked::Tables;

use crate::World;

/// The cooking inputs Unity may set for a convex MeshCollider (PxConvexMeshDesc / PxCookingParams).
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct ConvexCfg {
    pub convex_flags: u32,
    pub vertex_limit: u32,
    pub gauss_map_limit: u32,
    pub build_gpu_data: u32,
    pub cooking_type: u32,
    pub plane_tolerance: f32,
    pub area_test_epsilon: f32,
}

impl Default for ConvexCfg {
    /// PhysX's own defaults.
    fn default() -> Self {
        ConvexCfg { convex_flags: 0, vertex_limit: 255, gauss_map_limit: 32, build_gpu_data: 0, cooking_type: 0, plane_tolerance: 0.0007, area_test_epsilon: 0.06 * 0.06 }
    }
}

#[repr(C)]
#[derive(Default)]
pub(crate) struct Info {
    nb_verts: u32,
    nb_polys: u32,
    nb_edges: u32,
    nb_index: u32,
    aabb: [u32; 6],
    hull_com: [u32; 3],
    mass: u32,
    inertia: [u32; 9],
    mass_com: [u32; 3],
    internal: [u32; 4],
}

/// The cooked hull as raw words (f32 bits), field for field ConvexHullDump's `hulls` entry.
#[derive(Debug, Clone, PartialEq)]
pub struct Hull {
    pub aabb: Vec<u32>,
    pub com: Vec<u32>,
    pub nb_edges: u32,
    pub internal: Vec<u32>,
    pub vertices: Vec<u32>,
    /// Per polygon: plane xyzw, then `vref8 | nbVerts << 16 | minIndex << 24`.
    pub polygons: Vec<Vec<u32>>,
    pub index: Vec<u8>,
    /// getMassInformation: mass, inertia (columns), centre of mass.
    pub mass_info: Vec<u32>,
    /// `mBigConvexRawData`; the dump has none, so `diff` leaves it out.
    pub tables: Option<Tables>,
}

impl Hull {
    /// The fields that differ.
    pub fn diff(&self, b: &Hull) -> Vec<&'static str> {
        let fields = [
            ("aabb", self.aabb == b.aabb),
            ("com", self.com == b.com),
            ("nbEdges", self.nb_edges == b.nb_edges),
            ("internal", self.internal == b.internal),
            ("vertices", self.vertices == b.vertices),
            ("polygons", self.polygons == b.polygons),
            ("index", self.index == b.index),
            ("massInfo", self.mass_info == b.mass_info),
        ];
        fields.into_iter().filter(|(_, same)| !same).map(|(name, _)| name).collect()
    }
}

unsafe extern "C" {
    pub(crate) fn rsfpx_convex_cook(w: *mut c_void, verts: *const f32, nverts: u32, cfg: *const ConvexCfg, info: *mut Info) -> *mut c_void;
    pub(crate) fn rsfpx_convex_load(w: *mut c_void, bytes: *const u8, n: u32, info: *mut Info) -> *mut c_void;
    fn rsfpx_convex_copy(mesh: *mut c_void, verts: *mut u32, polys: *mut u32, index: *mut u8);
    fn rsfpx_convex_tables(mesh: *mut c_void, adjacent: *mut u32) -> u32;
    fn rsfpx_convex_copy_tables(mesh: *mut c_void, samples: *mut u8, valencies: *mut [u16; 2], adjacent: *mut u8);
    fn rsfpx_convex_release(mesh: *mut c_void);
}

fn tables_of(m: *mut c_void, nb_verts: u32) -> Option<Tables> {
    let mut nb_adjacent = 0;
    let subdiv = unsafe { rsfpx_convex_tables(m, &mut nb_adjacent) };
    if subdiv == 0 {
        return None;
    }
    let (mut samples, mut valencies, mut adjacent) = (vec![0u8; 6 * (subdiv * subdiv) as usize], vec![[0u16; 2]; nb_verts as usize], vec![0u8; nb_adjacent as usize]);
    unsafe { rsfpx_convex_copy_tables(m, samples.as_mut_ptr(), valencies.as_mut_ptr(), adjacent.as_mut_ptr()) };
    Some(Tables { subdiv: subdiv as u16, samples, valencies: valencies.into_iter().map(|[count, at]| (count, at)).collect(), adjacent })
}

impl World {
    /// `points` cooked as a convex mesh under `cfg`; `None` when cooking fails.
    pub fn cook_convex(&mut self, points: &[[f32; 3]], cfg: &ConvexCfg) -> Option<Hull> {
        let mut info = Info::default();
        let m = unsafe { rsfpx_convex_cook(self.0, points.as_ptr().cast(), points.len() as u32, cfg, &mut info) };
        Self::hull_of(m, info)
    }

    /// The hull of an already cooked stream; `None` when PhysX refuses it.
    pub fn load_convex(&mut self, stream: &[u8]) -> Option<Hull> {
        let mut info = Info::default();
        let m = unsafe { rsfpx_convex_load(self.0, stream.as_ptr(), stream.len() as u32, &mut info) };
        Self::hull_of(m, info)
    }

    /// Takes (and releases) the mesh the shim made.
    fn hull_of(m: *mut c_void, info: Info) -> Option<Hull> {
        if m.is_null() {
            return None;
        }
        let (mut verts, mut polys, mut index) = (vec![0u32; info.nb_verts as usize * 3], vec![0u32; info.nb_polys as usize * 5], vec![0u8; info.nb_index as usize]);
        let tables = tables_of(m, info.nb_verts);
        unsafe {
            rsfpx_convex_copy(m, verts.as_mut_ptr(), polys.as_mut_ptr(), index.as_mut_ptr());
            rsfpx_convex_release(m);
        }
        let mut mass_info = vec![info.mass];
        mass_info.extend(info.inertia);
        mass_info.extend(info.mass_com);
        Some(Hull {
            aabb: info.aabb.to_vec(),
            com: info.hull_com.to_vec(),
            nb_edges: info.nb_edges,
            internal: info.internal.to_vec(),
            vertices: verts,
            polygons: polys.chunks(5).map(<[u32]>::to_vec).collect(),
            index,
            mass_info,
            tables,
        })
    }
}
