//! `AIInformationGrid`: 10 m cells over the zone's bounds, each holding its points (a HashSet
//! in insertion = hierarchy order), and the shared result buffers a query fills. The buffers are
//! never cleared: slots past a query's count keep earlier queries' points (see zone.rs
//! `best_move_point_near`'s `returnRandom`).

use rsf_ai::math::V3;

use crate::math::clamp;

/// `AIInformationGrid.maxPointResults`.
pub const MAX_POINTS: usize = 2048;
const MAX_CELLS: usize = 512;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Cell {
    pub x: i32,
    pub z: i32,
    /// Indices into the zone's move / cover point lists.
    pub move_points: Vec<usize>,
    pub cover_points: Vec<usize>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Grid {
    pub cell_size: i32,
    pub origin: V3,
    pub x_count: i32,
    pub z_count: i32,
    pub cells: Vec<Cell>,
    pub move_results: Vec<Option<usize>>,
    pub cover_results: Vec<Option<usize>>,
}

/// Unity `Bounds` (center + extents), with the managed setters' per-component f32 rounding.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bounds {
    pub center: V3,
    pub extents: V3,
}

impl Bounds {
    pub fn min(&self) -> V3 {
        std::array::from_fn(|i| self.center[i] - self.extents[i])
    }
    pub fn max(&self) -> V3 {
        std::array::from_fn(|i| self.center[i] + self.extents[i])
    }
    fn set_min_max(&mut self, min: V3, max: V3) {
        self.extents = std::array::from_fn(|i| (max[i] - min[i]) * 0.5);
        self.center = std::array::from_fn(|i| min[i] + self.extents[i]);
    }
    /// `Bounds.Encapsulate(Vector3)`.
    pub fn encapsulate(&mut self, p: V3) {
        let (lo, hi) = (self.min(), self.max());
        self.set_min_max(std::array::from_fn(|i| lo[i].min(p[i])), std::array::from_fn(|i| hi[i].max(p[i])));
    }
    /// `Bounds.Contains` (native): inclusive on both faces.
    pub fn contains(&self, p: V3) -> bool {
        (0..3).all(|i| p[i] >= self.center[i] - self.extents[i] && p[i] <= self.center[i] + self.extents[i])
    }
}

impl Grid {
    /// port: AIInformationGrid.Init
    /// `zone_bounds` = the zone's local `bounds`; `points` = every `AIPoint` under the zone (inactive
    /// too) in hierarchy order; `moves` / `covers` = (index, position) of each kind in that order.
    pub fn init(cell_size: i32, zone_pos: V3, zone_bounds: Bounds, points: &[V3], moves: &[(usize, V3)], covers: &[(usize, V3)]) -> Self {
        let mut bb = zone_bounds;
        let c1: V3 = std::array::from_fn(|i| zone_pos[i] + zone_bounds.center[i]);
        bb.center = [c1[0], c1[1] + zone_bounds.extents[1], c1[2]];
        for &p in points {
            bb.encapsulate(p);
        }
        let cs = cell_size as f32;
        let w = bb.extents[0] * 2.0;
        let d = bb.extents[2] * 2.0;
        let x_count = rsf_unity::mathf::ceil_to_int((f64::from(w) / f64::from(cs)) as f32);
        let z_count = rsf_unity::mathf::ceil_to_int((f64::from(d) / f64::from(cs)) as f32);
        let origin = bb.min();
        let x0 = (f64::from(origin[0]) + f64::from(cs) / 2.0) as f32;
        let mut cz = (f64::from(origin[2]) + f64::from(cs) / 2.0) as f32;
        let mut cells = Vec::with_capacity((x_count.max(0) * z_count.max(0)) as usize);
        for z in 0..z_count {
            let mut cx = x0;
            for x in 0..x_count {
                let b = Bounds { center: [cx, origin[1], cz], extents: [cs * 0.5, bb.extents[1] * 2.0 * 0.5, cs * 0.5] };
                let within = |list: &[(usize, V3)]| list.iter().filter(|(_, p)| b.contains(*p)).map(|(i, _)| *i).collect();
                cells.push(Cell { x, z, move_points: within(moves), cover_points: within(covers) });
                cx += cs;
            }
            cz += cs;
        }
        Self { cell_size, origin, x_count, z_count, cells, move_results: vec![None; MAX_POINTS], cover_results: vec![None; MAX_POINTS] }
    }

    fn cell_at(&self, x: i32, z: i32) -> Option<&Cell> {
        self.cells.get((z * self.x_count + x) as usize)
    }

    /// port: AIInformationGrid.GetCell
    pub fn cell_index(&self, p: V3) -> Option<(i32, i32)> {
        if self.cells.is_empty() {
            return None;
        }
        let v = [p[0] - self.origin[0], p[1] - self.origin[1], p[2] - self.origin[2]];
        if v[0] < 0.0 || v[2] < 0.0 {
            return None;
        }
        let cs = f64::from(self.cell_size);
        let (x, z) = (rsf_unity::cast::f64_i32(f64::from(v[0]) / cs), rsf_unity::cast::f64_i32(f64::from(v[2]) / cs));
        (x < self.x_count && z < self.z_count).then_some((x, z))
    }

    /// port: AIInformationGrid.ClampToGrid
    fn clamp_to_grid(&self, mut p: V3) -> V3 {
        let span = |o: f32, n: i32| (f64::from(o) + f64::from((n * self.cell_size) as f32) - f64::from(0.01f32)) as f32;
        p[0] = clamp(p[0], self.origin[0], span(self.origin[0], self.x_count));
        p[2] = clamp(p[2], self.origin[2], span(self.origin[2], self.z_count));
        p
    }

    /// port: AIInformationGrid.GetCellsInRange
    fn cells_in_range(&self, p: V3, max_range: f32) -> Vec<(i32, i32)> {
        let n = rsf_unity::cast::f64_i32(f64::from(max_range) / f64::from(self.cell_size));
        let Some((cx, cz)) = self.cell_index(p).or_else(|| self.cell_index(self.clamp_to_grid(p))) else { return Vec::new() };
        let mut out = Vec::new();
        for z in (cz - n).max(0)..=(cz + n).min(self.z_count - 1) {
            for x in (cx - n).max(0)..=(cx + n).min(self.x_count - 1) {
                out.push((x, z));
                if out.len() >= MAX_CELLS {
                    return out;
                }
            }
        }
        out
    }

    /// port: AIInformationGrid.GetMovePointsInRange
    /// Returns the count; the points are `move_results[..count]`.
    pub fn move_points_in_range(&mut self, p: V3, max_range: f32) -> usize {
        self.fill(p, max_range, false)
    }

    /// port: AIInformationGrid.GetCoverPointsInRange
    pub fn cover_points_in_range(&mut self, p: V3, max_range: f32) -> usize {
        self.fill(p, max_range, true)
    }

    fn fill(&mut self, p: V3, max_range: f32, cover: bool) -> usize {
        let cells = self.cells_in_range(p, max_range);
        let mut items = Vec::new();
        for (x, z) in cells {
            if let Some(c) = self.cell_at(x, z) {
                items.extend_from_slice(if cover { &c.cover_points } else { &c.move_points });
            }
        }
        let buf = if cover { &mut self.cover_results } else { &mut self.move_results };
        // Gotcha: vanilla throws IndexOutOfRange past 2048; ours stops there.
        let n = items.len().min(MAX_POINTS);
        for (slot, i) in buf.iter_mut().zip(items) {
            *slot = Some(i);
        }
        n
    }
}
