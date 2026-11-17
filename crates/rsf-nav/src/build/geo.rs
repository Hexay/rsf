//! A tile build's Recast input in vanilla's `BackgroundTileBuilder.DumpTileGeometry` format (v3):
//! `RSF_NAVGEO_DUMP=<dir>` writes ours, the tap's `RSF_TAP_NAVGEO=<dir>` vanilla's, both as
//! `f<frame>_<tx>_<ty>_<seq>.geo` (docs/server/AI.md § Tile builds).

use std::io::Write;
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};

use super::params::BuildParams;
use crate::ffi::V3;

static SEQ: AtomicU32 = AtomicU32::new(0);

/// port: Rust.Ai.Gen2.Nav.BackgroundTileBuilder.DumpTileGeometry
#[allow(clippy::too_many_arguments)]
pub fn dump(dir: &Path, frame: i64, p: &BuildParams, tx: i32, ty: i32, b0: V3, b1: V3, verts: &[V3], tris: &[i32], areas: &[u8]) -> std::io::Result<()> {
    let mut w = Vec::with_capacity(64 + verts.len() * 12 + tris.len() * 4 + areas.len());
    let i = |w: &mut Vec<u8>, v: i32| w.extend_from_slice(&v.to_le_bytes());
    let f = |w: &mut Vec<u8>, v: f32| w.extend_from_slice(&v.to_le_bytes());
    i(&mut w, 1_380_402_511);
    i(&mut w, 3);
    // SAFETY: BuildParams is repr(C) plain data, as vanilla's struct bytes.
    let pb = unsafe { std::slice::from_raw_parts((p as *const BuildParams).cast::<u8>(), std::mem::size_of::<BuildParams>()) };
    i(&mut w, pb.len() as i32);
    w.extend_from_slice(pb);
    i(&mut w, tx);
    i(&mut w, ty);
    for v in [b0.x, b0.y, b0.z, b1.x, b1.y, b1.z] {
        f(&mut w, v);
    }
    i(&mut w, verts.len() as i32);
    for v in verts {
        for c in [v.x, v.y, v.z] {
            f(&mut w, c);
        }
    }
    i(&mut w, tris.len() as i32);
    for &t in tris {
        i(&mut w, t);
    }
    i(&mut w, 0);
    i(&mut w, areas.len() as i32);
    w.extend_from_slice(areas);
    std::fs::create_dir_all(dir)?;
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    std::fs::File::create(dir.join(format!("f{frame}_{tx}_{ty}_{seq}.geo")))?.write_all(&w)
}
