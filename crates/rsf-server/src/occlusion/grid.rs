//! The occlusion grid: 16 m chunks of 8³ sub-grid cells (2 m), one bit per cell, blocked when
//! both sample points (centre, centre + 1 m up) are inside terrain or a rock
//! (`ServerOcclusion.GenerateOcclusionGrid`). Read from vanilla's cache file
//! `<map>_occlusion_3.dat` (`ServerOcclusion.ReadGridFromFile`).

use crate::math::Vec3;

pub mod grid_port;

/// `ServerOcclusion.MaxY`: the grid spans y −100..+100.
const MAX_Y: i32 = 200;
/// `ServerOcclusion.Grid.Resolution` / `SubGrid.Resolution`.
const CHUNK: f32 = 16.0;
const SUB: f32 = 2.0;
/// Sub-grid cells per chunk edge (`OcclusionChunkResolution`).
const CELLS: i32 = 8;
/// `ServerOcclusion.CacheVersion`, part of the file name.
pub const CACHE_VERSION: u32 = 3;

/// A sub-grid cell. Vanilla treats `default(SubGrid)` (0,0,0) as "outside the grid".
pub type Cell = [i32; 3];

#[derive(Debug, Clone)]
pub struct Grid {
    chunks: [i32; 3],
    subs: [i32; 3],
    axis: [f32; 3],
    /// Per chunk, 512 bits (`NativeBitArray`, little-endian bytes) or none (broad phase found no
    /// terrain: nothing blocked).
    bits: Vec<Option<Box<[u8]>>>,
}

impl Grid {
    /// port: ServerOcclusion.SetupGrid — the dimensions for a `size` m map, nothing blocked.
    #[crate::probe::hit]
    pub fn empty(size: u32) -> Self {
        let s = size as f32;
        let ceil = |v: f32, r: f32| crate::math::mathf::ceil_to_int(v / r).max(1);
        let chunks = [ceil(s, CHUNK), ceil(MAX_Y as f32, CHUNK), ceil(s, CHUNK)];
        Self {
            chunks,
            subs: [ceil(s, SUB), ceil(MAX_Y as f32, SUB), ceil(s, SUB)],
            axis: [s / 2.0, (MAX_Y / 2) as f32, s / 2.0],
            bits: vec![None; (chunks[0] * chunks[1] * chunks[2]) as usize],
        }
    }

    /// port: ServerOcclusion.ReadGridFromFile — `i32 count, bool includeRocks`, then per chunk
    /// `i32 bitLength` and `(bitLength + 7) / 8` bytes.
    #[crate::probe::hit]
    pub fn read(size: u32, bytes: &[u8]) -> Result<Self, String> {
        let mut g = Self::empty(size);
        let mut r = Reader(bytes);
        let count = r.i32()? as usize;
        if count != g.bits.len() {
            return Err(format!("{count} chunks, a {size} m map has {}", g.bits.len()));
        }
        if r.take(1)?[0] != 1 {
            return Err("built without rocks (-disable-server-occlusion-rocks)".into());
        }
        for slot in &mut g.bits {
            let n = r.i32()?;
            if n != 0 {
                *slot = Some(r.take((n as usize).div_ceil(8))?.into());
            }
        }
        if !r.0.is_empty() {
            return Err(format!("{} trailing bytes", r.0.len()));
        }
        Ok(g)
    }

    /// port: ServerOcclusion.GetSubGrid(Vector3) — `None` outside, or at the (0,0,0) default.
    #[crate::probe::hit]
    pub fn sub_grid(&self, p: Vec3) -> Option<Cell> {
        let axis = |v: f32, a: f32| crate::math::mathf::round_to_int(v / SUB + a / SUB);
        let c = [axis(p.x, self.axis[0]), axis(p.y, self.axis[1]), axis(p.z, self.axis[2])];
        (self.valid(c) && c != [0, 0, 0]).then_some(c)
    }

    /// port: ServerOcclusionJobs.GridDefinition.IsValidSubGrid
    #[crate::probe::hit]
    pub fn valid(&self, c: Cell) -> bool {
        (0..3).all(|i| c[i] >= 0 && c[i] < self.subs[i])
    }

    /// port: ServerOcclusionJobs.GridDefinition.IsBlocked(int3) — the chunk index is vanilla's
    /// `z·X·Y + y·Z + x` (it multiplies y by the z count; equal to X on square maps).
    /// port: ServerOcclusionJobs.GridDefinition.IsBlocked(int,int,int)
    #[crate::probe::hit]
    pub fn is_blocked(&self, c: Cell) -> bool {
        if !self.valid(c) {
            return false;
        }
        let (q, r) = (c.map(|v| v / CELLS), c.map(|v| v % CELLS));
        let idx = q[2] * self.chunks[0] * self.chunks[1] + q[1] * self.chunks[2] + q[0];
        let pos = (r[2] * CELLS * CELLS + r[1] * CELLS + r[0]) as usize;
        self.bits
            .get(idx as usize)
            .and_then(Option::as_ref)
            .is_some_and(|b| b.get(pos / 8).is_some_and(|byte| byte >> (pos % 8) & 1 == 1))
    }

    /// port: ServerOcclusion.SubGrid.GetIndex — the line-of-sight cache key.
    #[crate::probe::hit]
    pub fn index(&self, c: Cell) -> i32 {
        c[2] * self.subs[0] * self.subs[1] + c[1] * self.subs[0] + c[0]
    }

    /// Blocked sub-grid cells in all (diagnostics, tests).
    pub fn blocked_count(&self) -> usize {
        self.bits
            .iter()
            .flatten()
            .map(|b| b.iter().map(|x| x.count_ones() as usize).sum::<usize>())
            .sum()
    }

    pub fn set_blocked(&mut self, c: Cell) {
        let (q, r) = (c.map(|v| v / CELLS), c.map(|v| v % CELLS));
        let idx = (q[2] * self.chunks[0] * self.chunks[1] + q[1] * self.chunks[2] + q[0]) as usize;
        let pos = (r[2] * CELLS * CELLS + r[1] * CELLS + r[0]) as usize;
        let b = self.bits[idx].get_or_insert_with(|| vec![0u8; 64].into());
        b[pos / 8] |= 1 << (pos % 8);
    }
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        if self.0.len() < n {
            return Err("truncated".into());
        }
        let (a, b) = self.0.split_at(n);
        self.0 = b;
        Ok(a)
    }

    fn i32(&mut self) -> Result<i32, String> {
        let b = self.take(4)?;
        Ok(i32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
}
