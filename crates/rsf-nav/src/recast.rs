//! `RecastWrapper`'s managed wrappers around its buffer-taking P/Invokes (`ffi.rs`).

use crate::MAX_PATH;
use crate::ffi::{CorridorFindCorners, FindPath, Ptr, V3};

/// `FindPath`'s out-values: (status, path length, path poly count).
pub type PathOut = (u32, i32, i32);

/// port: Rust.Ai.Gen2.Nav.RecastWrapper.FindPath
/// `Err` names the buffer shorter than `MAX_PATH_SIZE` (vanilla's `ArgumentException` param).
///
/// # Safety
/// `nav` is a live navmesh handle of the library `f` came from.
#[allow(clippy::too_many_arguments)]
pub unsafe fn find_path(
    f: FindPath,
    nav: Ptr,
    start_ref: &mut u64,
    start: &V3,
    end: &V3,
    path: &mut [V3],
    path_polys: &mut [u64],
    max_iterations: i32,
    allow_npc_doors: i32,
) -> Result<PathOut, &'static str> {
    rsf_vectors::cover::hit("Rust.Ai.Gen2.Nav.RecastWrapper.FindPath");
    if path.len() < MAX_PATH {
        return Err("path");
    }
    if path_polys.len() < MAX_PATH {
        return Err("pathPolys");
    }
    let (mut n, mut np) = (0i32, 0i32);
    // SAFETY: both buffers hold MAX_PATH entries, native's cap; the handle is the caller's contract.
    let st = unsafe { f(nav, start_ref, start, end, path.as_mut_ptr(), &mut n, path_polys.as_mut_ptr(), &mut np, max_iterations, allow_npc_doors) };
    Ok((st, n, np))
}

/// port: Rust.Ai.Gen2.Nav.RecastWrapper.CorridorFindCorners
/// (corner count, end reached); `max_corners` is capped at the buffer and 256.
///
/// # Safety
/// `nav` and `corridor` are live handles of the library `f` came from.
pub unsafe fn corridor_find_corners(f: CorridorFindCorners, nav: Ptr, corridor: Ptr, corner_verts: &mut [V3], max_corners: i32) -> (i32, bool) {
    rsf_vectors::cover::hit("Rust.Ai.Gen2.Nav.RecastWrapper.CorridorFindCorners");
    let max = max_corners.min((corner_verts.len().min(MAX_PATH)) as i32);
    if max <= 0 {
        return (0, false);
    }
    let mut end = 0u8;
    // SAFETY: the buffer holds `max` corners; the handles are the caller's contract.
    let n = unsafe { f(nav, corridor, corner_verts.as_mut_ptr(), max, &mut end) };
    (n, end != 0)
}
