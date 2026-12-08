//! `NavMeshBuildParams`, the saved navmesh's `ManagedNavPayload`, and `RustNavmesh`'s tile grid
//! over Unity's `Bounds` (center + extents; `min`/`max` setters go through `SetMinMax`).

/// `NavMeshBuildParams` (sequential, 44 bytes; bools are one byte).
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct BuildParams {
    pub cell_size: f32,
    pub cell_height: f32,
    pub agent_height: f32,
    pub agent_radius: f32,
    pub agent_max_climb: f32,
    pub agent_max_slope: f32,
    pub tile_size: f32,
    pub partition_type: u32,
    pub max_nodes: i32,
    pub min_region_size_meters: f32,
    pub filter_low_hanging_obstacles: u8,
    pub filter_ledge_spans: u8,
    pub filter_walkable_low_height_spans: u8,
    pub build_detail_mesh: u8,
}

/// `NavMeshBuildVolume` (door-gate bake volumes).
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct BuildVolume {
    pub verts: [f32; 24],
    pub nverts: i32,
    pub hmin: f32,
    pub hmax: f32,
    pub area: i32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Bounds {
    pub center: [f32; 3],
    pub extents: [f32; 3],
}

fn zip(a: [f32; 3], b: [f32; 3], f: impl Fn(f32, f32) -> f32) -> [f32; 3] {
    [f(a[0], b[0]), f(a[1], b[1]), f(a[2], b[2])]
}

impl Bounds {
    pub fn new(center: [f32; 3], size: [f32; 3]) -> Self {
        Self { center, extents: size.map(|s| s * 0.5) }
    }

    pub fn min(&self) -> [f32; 3] {
        zip(self.center, self.extents, |c, e| c - e)
    }

    pub fn max(&self) -> [f32; 3] {
        zip(self.center, self.extents, |c, e| c + e)
    }

    pub fn size(&self) -> [f32; 3] {
        self.extents.map(|e| e * 2.0)
    }

    pub fn set_min_max(&mut self, min: [f32; 3], max: [f32; 3]) {
        self.extents = zip(max, min, |a, b| (a - b) * 0.5);
        self.center = zip(min, self.extents, |m, e| m + e);
    }

    pub fn intersects(&self, o: &Bounds) -> bool {
        let (a0, a1, b0, b1) = (self.min(), self.max(), o.min(), o.max());
        (0..3).all(|i| a0[i] <= b1[i] && a1[i] >= b0[i])
    }

    /// Unity's `Bounds.Contains` (inclusive).
    pub fn contains(&self, p: [f32; 3]) -> bool {
        let (lo, hi) = (self.min(), self.max());
        (0..3).all(|i| lo[i] <= p[i] && p[i] <= hi[i])
    }

    pub fn encapsulate(&mut self, o: &Bounds) {
        let (a0, a1, b0, b1) = (self.min(), self.max(), o.min(), o.max());
        self.set_min_max(zip(a0, b0, f32::min), zip(a1, b1, f32::max));
    }
}

/// `ManagedNavPayload` (Pack = 1, version 6), the head of a saved navmesh's managed blob.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Payload {
    pub version: i32,
    pub params: BuildParams,
    pub params_hi: BuildParams,
    pub bounds: Bounds,
    pub tile_num: [i32; 2],
}

pub const PAYLOAD_LEN: usize = 128;

impl Payload {
    pub fn parse(b: &[u8]) -> Option<Self> {
        let w = |o: usize| b.get(o..o + 4).map(|s| [s[0], s[1], s[2], s[3]]);
        let f = |o: usize| w(o).map(f32::from_le_bytes);
        let i = |o: usize| w(o).map(i32::from_le_bytes);
        let params = |o: usize| -> Option<BuildParams> {
            let flag = |k: usize| b.get(o + 40 + k).copied();
            Some(BuildParams {
                cell_size: f(o)?,
                cell_height: f(o + 4)?,
                agent_height: f(o + 8)?,
                agent_radius: f(o + 12)?,
                agent_max_climb: f(o + 16)?,
                agent_max_slope: f(o + 20)?,
                tile_size: f(o + 24)?,
                partition_type: i(o + 28)? as u32,
                max_nodes: i(o + 32)?,
                min_region_size_meters: f(o + 36)?,
                filter_low_hanging_obstacles: flag(0)?,
                filter_ledge_spans: flag(1)?,
                filter_walkable_low_height_spans: flag(2)?,
                build_detail_mesh: flag(3)?,
            })
        };
        let v3 = |o: usize| Some([f(o)?, f(o + 4)?, f(o + 8)?]);
        Some(Self {
            version: i(0)?,
            params: params(4)?,
            params_hi: params(48)?,
            bounds: Bounds { center: v3(92)?, extents: v3(104)? },
            tile_num: [i(116)?, i(120)?],
        })
    }
}

/// `RustNavmesh`'s tile grid over the payload's bounds and params.
#[derive(Debug, Clone, Copy)]
pub struct Grid {
    pub p: Payload,
    /// `cachedMaxBorderMeters`.
    pub border: f32,
}

/// port: Rust.Ai.Gen2.Nav.RustNavmesh.BorderMeters
pub fn border_meters(p: &BuildParams) -> f32 {
    (rsf_unity::mathf::ceil_to_int(p.agent_radius / p.cell_size) + 3) as f32 * p.cell_size
}

impl Grid {
    pub fn new(p: Payload) -> Self {
        Self { p, border: border_meters(&p.params).max(border_meters(&p.params_hi)) }
    }

    fn tile_world(&self) -> f32 {
        self.p.params.tile_size * self.p.params.cell_size
    }

    /// port: Rust.Ai.Gen2.Nav.RustNavmesh.rcCalcTileBounds
    pub fn tile_bounds(&self, tx: i32, ty: i32) -> Bounds {
        let n = f64::from(self.tile_world());
        let (bmin, bmax) = (self.p.bounds.min(), self.p.bounds.max());
        let at = |o: f32, k: i32| (f64::from(o) + f64::from(k as f32) * n) as f32;
        let a = [at(bmin[0], tx), bmin[1], at(bmin[2], ty)];
        let b = [at(bmin[0], tx + 1), bmax[1], at(bmin[2], ty + 1)];
        Bounds::new(zip(a, b, |x, y| (x + y) * 0.5), zip(b, a, |x, y| x - y))
    }

    /// port: Rust.Ai.Gen2.Nav.RustNavmesh.rcExpandTileBounds
    pub fn expand(&self, mut b: Bounds) -> Bounds {
        let v = [self.border, 0.0, self.border];
        let min = zip(b.min(), v, |a, d| a - d);
        b.set_min_max(min, b.max());
        let max = zip(b.max(), v, |a, d| a + d);
        b.set_min_max(b.min(), max);
        b
    }

    /// port: Rust.Ai.Gen2.Nav.RustNavmesh.rcCalcTileCoordFromPos
    pub fn tile_of(&self, pos: [f32; 3]) -> [i32; 2] {
        let n = self.tile_world();
        let m = self.p.bounds.min();
        let t = |v: f32, o: f32| ((f64::from(v) - f64::from(o)) / f64::from(n)) as f32;
        let x = rsf_unity::mathf::clamp_int(rsf_unity::mathf::floor_to_int(t(pos[0], m[0])), 0, self.p.tile_num[0] - 1);
        let y = rsf_unity::mathf::clamp_int(rsf_unity::mathf::floor_to_int(t(pos[2], m[2])), 0, self.p.tile_num[1] - 1);
        [x, y]
    }

    /// port: Rust.Ai.Gen2.Nav.RustNavmesh.RebuildTilesInBounds
    /// The tiles a rebuild of `b` enqueues, in vanilla's order (x outer, y inner).
    pub fn tiles_in(&self, b: Bounds) -> Vec<[i32; 2]> {
        let b = self.expand(b);
        if !self.p.bounds.intersects(&b) {
            return Vec::new();
        }
        let (lo, hi) = (self.tile_of(b.min()), self.tile_of(b.max()));
        (lo[0]..=hi[0]).flat_map(|x| (lo[1]..=hi[1]).map(move |y| [x, y])).collect()
    }
}
