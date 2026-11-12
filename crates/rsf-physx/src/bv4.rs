//! A library mesh cooked by PhysX as Unity cooks a MeshCollider, its BV4 midphase read back
//! (`cpp/bv4_export.cpp`) as rsf-physics' `mesh::bv4::Bv4`.

use std::ffi::c_void;

use rsf_physics::mesh::TriMesh;
use rsf_physics::mesh::bv4::Bv4;
use rsf_physics::v3;

use crate::World;
use crate::actor::UNITY_COOK_DEFAULT;

#[repr(C)]
#[derive(Default)]
struct Info {
    nb_nodes: u32,
    init_data: u32,
    min_coeff: [f32; 3],
    max_coeff: [f32; 3],
    quantized: u32,
    nb_tris: u32,
    nb_verts: u32,
}

unsafe extern "C" {
    fn rsfpx_bv4_cook(w: *mut c_void, verts: *const f32, nverts: u32, tris: *const u32, ntris: u32, cook_flags: u32, info: *mut Info) -> *mut c_void;
    fn rsfpx_bv4_copy(mesh: *mut c_void, nodes: *mut u8, tris: *mut u32, verts: *mut f32, remap: *mut u32);
    fn rsfpx_bv4_release(mesh: *mut c_void);
}

impl World {
    /// `mesh` cooked with Unity's default options; `None` when cooking fails or the tree is not
    /// the quantized one rsf-physics traverses.
    pub fn cook_bv4(&mut self, mesh: &TriMesh) -> Option<Bv4> {
        let verts: Vec<f32> = mesh.vertices().iter().flat_map(|v| [v.x, v.y, v.z]).collect();
        let tris: Vec<u32> = (0..mesh.triangle_count() as u32).flat_map(|t| mesh.triangle_indices(t)).collect();
        let mut info = Info::default();
        let m = unsafe { rsfpx_bv4_cook(self.0, verts.as_ptr(), (verts.len() / 3) as u32, tris.as_ptr(), (tris.len() / 3) as u32, UNITY_COOK_DEFAULT, &mut info) };
        if m.is_null() {
            return None;
        }
        let (nn, nt, nv) = (info.nb_nodes as usize, info.nb_tris as usize, info.nb_verts as usize);
        let (mut nodes, mut ctris, mut cverts, mut remap) = (vec![0u8; nn * 16], vec![0u32; nt * 3], vec![0f32; nv * 3], vec![0u32; nt]);
        unsafe {
            rsfpx_bv4_copy(m, nodes.as_mut_ptr(), ctris.as_mut_ptr(), cverts.as_mut_ptr(), remap.as_mut_ptr());
            rsfpx_bv4_release(m);
        }
        if info.quantized == 0 && nn != 0 {
            return None;
        }
        let c = |a: [f32; 3]| v3(a[0], a[1], a[2]);
        Some(Bv4 {
            nodes: nodes.as_chunks::<4>().0.iter().map(|b| u32::from_le_bytes(*b)).collect(),
            init_data: info.init_data,
            min_coeff: c(info.min_coeff),
            max_coeff: c(info.max_coeff),
            vertices: cverts.as_chunks::<3>().0.iter().map(|&v| c(v)).collect(),
            triangles: ctris.as_chunks::<3>().0.to_vec(),
            remap,
        })
    }
}
