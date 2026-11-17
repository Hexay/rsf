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

/// A dump read back (checks and tools).
pub struct Geo {
    pub params: Vec<u8>,
    pub tile: (i32, i32),
    pub bmin: V3,
    pub bmax: V3,
    pub verts: Vec<V3>,
    pub tris: Vec<i32>,
    pub areas: Vec<u8>,
}

/// `None` on a short or foreign file.
pub fn read(b: &[u8]) -> Option<Geo> {
    let mut c = Cursor(b);
    if c.i()? != 1_380_402_511 || c.i()? != 3 {
        return None;
    }
    let n = c.i()? as usize;
    let params = c.take(n)?.to_vec();
    let tile = (c.i()?, c.i()?);
    let (bmin, bmax) = (c.v3()?, c.v3()?);
    let nv = c.i()? as usize;
    let verts = (0..nv).map(|_| c.v3()).collect::<Option<Vec<_>>>()?;
    let nt = c.i()? as usize;
    let tris = (0..nt).map(|_| c.i()).collect::<Option<Vec<_>>>()?;
    c.i()?;
    let na = c.i()? as usize;
    let areas = c.take(na)?.to_vec();
    Some(Geo { params, tile, bmin, bmax, verts, tris, areas })
}

struct Cursor<'a>(&'a [u8]);

impl<'a> Cursor<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (a, b) = (self.0.get(..n)?, self.0.get(n..)?);
        self.0 = b;
        Some(a)
    }

    fn i(&mut self) -> Option<i32> {
        Some(i32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }

    fn v3(&mut self) -> Option<V3> {
        let mut f = || Some(f32::from_le_bytes(self.take(4)?.try_into().ok()?));
        Some(V3 { x: f()?, y: f()?, z: f()? })
    }
}
