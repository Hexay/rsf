//! ProceduralDynamicDungeon.GenerateGrid's layout from `baseseed` (fresh worlds and loaded saves
//! alike regenerate it): which grid cells exist, in `spawnedCells` order.

use crate::spawn::{SpawnRng, XorshiftRng};

/// `GetEntranceIndex` = `GetGridIndex(3, 0)`.
const ENTRANCE: (i32, i32) = (3, 0);

struct Grid {
    res: i32,
    cells: Vec<bool>,
}

impl Grid {
    fn index(&self, x: i32, y: i32) -> i32 {
        y * self.res + x
    }

    /// `GetGridState`
    fn get(&self, x: i32, y: i32) -> bool {
        let i = self.index(x, y);
        i < self.cells.len() as i32 && (0..self.res).contains(&x) && (0..self.res).contains(&y) && self.cells[i as usize]
    }

    fn set(&mut self, x: i32, y: i32, on: bool) {
        let i = self.index(x, y) as usize;
        self.cells[i] = on;
    }

    /// `CanSeeEntrance`
    fn can_see_entrance(&self, x: i32, y: i32, checked: &mut Vec<i32>) -> bool {
        let i = self.index(x, y);
        if checked.contains(&i) {
            return false;
        }
        checked.push(i);
        if !self.get(x, y) {
            return false;
        }
        if (x, y) == ENTRANCE {
            return true;
        }
        let n = self.can_see_entrance(x, y + 1, checked);
        let s = self.can_see_entrance(x, y - 1, checked);
        let w = self.can_see_entrance(x - 1, y, checked);
        let e = self.can_see_entrance(x + 1, y, checked);
        n || e || w || s
    }
}

/// One spawned cell: grid x (east), y (north), whether it is the entrance.
pub type Cell = (i32, i32, bool);

/// port: ProceduralDynamicDungeon.GenerateGrid (with SetEntrance(3, 0)) — the cells the prefab
/// pick runs over, x-major as its loops; the neighbours name the prefab (`cell_path`).
#[crate::probe::hit]
pub fn generate(seed: u32, res: i32) -> Vec<Cell> {
    let mut rng = XorshiftRng(seed);
    let mut g = Grid { res, cells: (0..res * res).map(|_| rng.range_i(0, 2) == 0).collect() };
    let (x, y) = ENTRANCE;
    // SetEntrance; SeedRandom.Range(0, 1) always draws and is never 1
    for (dx, dy, on) in [(0, 0, true), (0, 1, true), (-1, 0, false), (1, 0, false), (0, 2, true)] {
        g.set(x + dx, y + dy, on);
    }
    for (dx, dy) in [(1, 2), (2, 2)] {
        let on = rng.range_i(0, 1) == 1;
        g.set(x + dx, y + dy, on);
    }
    g.set(x, y + 3, true);
    g.set(x, y + 4, true);
    for (dx, dy) in [(-1, 4), (-2, 4)] {
        let on = rng.range_i(0, 1) == 1;
        g.set(x + dx, y + dy, on);
    }
    for j in 0..res {
        for k in 0..res {
            if g.get(j, k) && !g.can_see_entrance(j, k, &mut Vec::new()) {
                g.set(j, k, false);
            }
        }
    }
    let mut out = Vec::new();
    for l in 0..res {
        for m in 0..res {
            if g.get(l, m) {
                out.push((l, m, (l, m) == ENTRANCE));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    // truth spawngroups.json of a 1000/12345 boot (out/truth-stage/npc54-sg): baseseed 2623026,
    // spawnedCells at origin (-328, -328) + 12 m steps
    #[test]
    fn a_vanilla_layout_from_its_seed() {
        let want = [(0, 1), (1, 0), (1, 1), (1, 2), (2, 1), (2, 2), (2, 3), (3, 0), (3, 1), (3, 2), (3, 3), (3, 4), (4, 3)];
        let got = super::generate(2_623_026, 6);
        assert_eq!(got.iter().map(|c| (c.0, c.1)).collect::<Vec<_>>(), want);
        assert_eq!(got.iter().filter(|c| c.2).map(|c| (c.0, c.1)).collect::<Vec<_>>(), [(3, 0)]);
    }
}
