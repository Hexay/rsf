//! `DeepSeaManager.GenerateContentAsync`'s point scatter: rejection sampling in `DeepSeaBounds`
//! over a grid of `min(radii) / √2` cells; each kind's points keep `minDist` from their own kind,
//! only the radii from earlier kinds'.

use crate::math::mathf::floor_to_int;

/// `DeepSeaBounds`: center (−5900, 0, 0), size 4000 (min/max x and z).
pub const BOUNDS: (f32, f32, f32, f32) = (-7900.0, -3900.0, -2000.0, 2000.0);
const SIZE: f32 = 4000.0;

/// One content kind's scatter (`DeepSea.<kind>_count/_radius/_edgeMargin/_minDist`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Kind {
    pub count: i32,
    pub radius: f32,
    pub margin: f32,
    pub min_dist: f32,
}

/// Server var defaults: floating city, island, ghost ship, RHIB group.
pub const CITY: Kind = Kind { count: 1, radius: 500.0, margin: 1500.0, min_dist: 1500.0 };
pub const ISLAND: Kind = Kind { count: 6, radius: 300.0, margin: 750.0, min_dist: 600.0 };
pub const GHOST_SHIP: Kind = Kind { count: 4, radius: 80.0, margin: 450.0, min_dist: 400.0 };
pub const RHIB: Kind = Kind { count: 4, radius: 10.0, margin: 1150.0, min_dist: 300.0 };

/// The placed points and their grid (`placedPoints`, `grid`, `cellSize`).
#[derive(Debug, Clone)]
pub struct Scatter {
    pub placed: Vec<((f32, f32), f32)>,
    cell: f32,
    gx: i32,
    gy: i32,
    grid: Vec<Vec<usize>>,
}

/// A kind's scatter in progress (`ScatterPointsAsync`'s locals).
#[derive(Debug, Clone, Copy)]
pub struct Run {
    pub kind: Kind,
    start: usize,
    attempt: i32,
}

impl Scatter {
    #[crate::probe::hit]
    /// port: DeepSeaManager.GenerateContentAsync — the grid setup over all four kinds' radii.
    pub fn new(kinds: &[Kind]) -> Self {
        let min = kinds.iter().map(|k| k.radius).fold(f32::INFINITY, f32::min);
        let cell = min / 2f32.sqrt();
        let (gx, gy) = ((SIZE / cell).ceil() as i32, (SIZE / cell).ceil() as i32);
        Self { placed: Vec::new(), cell, gx, gy, grid: vec![Vec::new(); (gx * gy) as usize] }
    }

    pub fn start(&self, kind: Kind) -> Run {
        Run { kind, start: self.placed.len(), attempt: 0 }
    }

    #[crate::probe::hit]
    /// port: DeepSeaManager.ScatterPointsAsync — attempts until one is placed (returned: the
    /// coroutine then waits `WaitEntitySpawnInterval`) or the run is over (`None`); `pos` is
    /// GetRandomPosInBounds' two draws (x range, z range).
    pub fn next(&mut self, run: &mut Run, mut pos: impl FnMut((f32, f32), (f32, f32)) -> (f32, f32)) -> Option<(f32, f32)> {
        let k = run.kind;
        while run.attempt < k.count * 50 {
            if self.placed.len() >= run.start + k.count as usize {
                return None;
            }
            run.attempt += 1;
            let p = pos((BOUNDS.0 + k.margin, BOUNDS.1 - k.margin), (BOUNDS.2 + k.margin, BOUNDS.3 - k.margin));
            if self.valid(p, k.radius, k.min_dist, run.start) {
                let (cx, cy) = self.cell_of(p);
                self.grid[(cx * self.gy + cy) as usize].push(self.placed.len());
                self.placed.push((p, k.radius));
                return Some(p);
            }
        }
        None
    }

    #[crate::probe::hit]
    /// port: DeepSeaManager.ToCell
    fn cell_of(&self, p: (f32, f32)) -> (i32, i32) {
        (floor_to_int((p.0 - BOUNDS.0) / self.cell), floor_to_int((p.1 - BOUNDS.2) / self.cell))
    }

    #[crate::probe::hit]
    /// port: DeepSeaManager.IsValidPosition
    fn valid(&self, p: (f32, f32), radius: f32, min_dist: f32, start: usize) -> bool {
        let (cx, cy) = self.cell_of(p);
        let n = (radius.max(min_dist) / self.cell).ceil() as i32;
        for y in (cy - n).max(0)..=(cy + n).min(self.gy - 1) {
            for x in (cx - n).max(0)..=(cx + n).min(self.gx - 1) {
                for &i in &self.grid[(x * self.gy + y) as usize] {
                    let (q, r) = self.placed[i];
                    let d = if i < start || min_dist == 0.0 { r.max(radius) } else { min_dist.max(r.max(radius)) };
                    let (dx, dz) = (p.0 - q.0, p.1 - q.1);
                    if dx * dx + dz * dz < d * d {
                        return false;
                    }
                }
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_kind_keeps_min_dist_earlier_kinds_only_radii() {
        let mut s = Scatter::new(&[CITY, ISLAND, GHOST_SHIP, RHIB]);
        let mut r = s.start(ISLAND);
        assert_eq!(s.next(&mut r, |_, _| (-5900.0, 0.0)), Some((-5900.0, 0.0)));
        // 500 m off: inside the islands' 600 m minDist
        let mut at = [(-5400.0, 0.0), (-5200.0, 0.0)].into_iter();
        assert_eq!(s.next(&mut r, |_, _| at.next().unwrap()), Some((-5200.0, 0.0)));
        // a ghost ship 350 m off an island: only the island's 300 m radius applies
        let mut g = s.start(GHOST_SHIP);
        assert_eq!(s.next(&mut g, |_, _| (-5900.0, 350.0)), Some((-5900.0, 350.0)));
    }
}
