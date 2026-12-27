//! The native Recast chain of one tile build: collected triangles to Detour tile bytes.

use super::ffi::{BuildApi, FreePtr};
use super::params::{BuildParams, BuildVolume};
use super::tile::{Fail, Knobs};
use crate::ffi::{Ptr, V3};

/// Everything the chain reads but the library itself.
pub struct Job<'a> {
    pub params: &'a BuildParams,
    pub tile: [i32; 2],
    pub min: V3,
    pub max: V3,
    pub verts: &'a [V3],
    pub tris: &'a [i32],
    /// One area per triangle; `None` hands the library a null pointer.
    pub areas: Option<&'a [u8]>,
    pub volumes: &'a [BuildVolume],
    pub knobs: Knobs,
}

/// Frees a native build object on scope exit.
struct Owned(Ptr, FreePtr);

impl Drop for Owned {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: allocated by the matching Create* export, freed once.
            unsafe { (self.1)(self.0) };
        }
    }
}

pub fn run(api: &BuildApi, j: &Job<'_>) -> Result<Vec<u8>, Fail> {
    let (params, [tx, ty]) = (j.params, j.tile);
    let areas = j.areas.map_or(std::ptr::null(), <[u8]>::as_ptr);
    // SAFETY: every pointer lives for its call; each Create* result is freed by its Owned.
    unsafe {
        (api.set_legacy)(u8::from(j.knobs.legacy));
        let hf = Owned((api.heightfield)(params, j.verts.as_ptr(), j.verts.len() as i32, j.tris.as_ptr(), (j.tris.len() / 3) as i32, &j.min, &j.max, areas), api.free_heightfield);
        if hf.0.is_null() {
            return Err(Fail::CreateHeightFieldError);
        }
        let vol = if j.volumes.is_empty() { std::ptr::null() } else { j.volumes.as_ptr() };
        let chf = Owned((api.compact)(params, hf.0, vol, j.volumes.len() as i32), api.free_compact);
        if chf.0.is_null() {
            return Err(Fail::CreateCompactHeightFieldError);
        }
        let pm = Owned((api.polymesh)(params, chf.0), api.free_polymesh);
        if pm.0.is_null() {
            return Err(Fail::CreatePolymeshError);
        }
        let dm = if params.build_detail_mesh != 0 {
            let d = Owned((api.detail)(params, pm.0, chf.0, j.knobs.detail_dist, j.knobs.detail_error), api.free_detail);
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
