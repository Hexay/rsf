//! `ByteQuadtree`: a sum pyramid over a square byte map, walked root-to-leaf with each child
//! picked in proportion to its sum.

use super::SpawnRng;

#[derive(Debug, Clone)]
pub struct ByteQuadtree {
    size: usize,
    /// Level 0, kept as bytes (most of the tree: one per map cell).
    base: Vec<u8>,
    /// `upper[i - 1]` is level `i`, side `size >> i`, row-major `y * side + x`.
    upper: Vec<Vec<u32>>,
}

/// `ByteQuadtree.Element`: cell `(x, y)` of `level` (0 = leaf).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Node {
    pub x: usize,
    pub y: usize,
    pub level: usize,
}

impl ByteQuadtree {
    /// port: ByteQuadtree.UpdateValues — `base` is a square of side `size`, row-major.
    #[crate::probe::hit]
    pub fn new(base: &[u8]) -> Self {
        let size = (base.len() as f32).sqrt().round() as usize; // as-ok: a data size
        let levels_n = (size.max(1) as f32).log2().max(0.0).round() as usize + 1; // as-ok: a data size
        let mut upper: Vec<Vec<u32>> = Vec::with_capacity(levels_n.saturating_sub(1));
        for i in 1..levels_n {
            let side = 1usize << (levels_n - i - 1);
            let prev_side = if i == 1 { size } else { side * 2 };
            let at = |x: usize, y: usize| match upper.last() {
                None => base.get(y * prev_side + x).map_or(0, |&b| u32::from(b)),
                Some(prev) => prev.get(y * prev_side + x).copied().unwrap_or(0),
            };
            let mut level = vec![0; side * side];
            for y in 0..side {
                for x in 0..side {
                    level[y * side + x] = at(2 * x, 2 * y)
                        + at(2 * x + 1, 2 * y)
                        + at(2 * x, 2 * y + 1)
                        + at(2 * x + 1, 2 * y + 1);
                }
            }
            upper.push(level);
        }
        Self { size, base: base.to_vec(), upper }
    }

    fn levels(&self) -> usize {
        self.upper.len() + 1
    }

    /// Level 0, row-major.
    pub fn base(&self) -> &[u8] {
        &self.base
    }

    pub fn size(&self) -> usize {
        self.size
    }

    /// port: ByteQuadtree.get_Root
    #[crate::probe::hit]
    pub fn root(&self) -> Node {
        Node {
            x: 0,
            y: 0,
            level: self.levels() - 1,
        }
    }

    /// `ByteQuadtree.CreateLevel`'s side; equals `size >> level` for the power-of-two maps
    /// `SpawnHandler` builds.
    fn side(&self, level: usize) -> usize {
        if level == 0 {
            self.size
        } else {
            1 << (self.levels() - level - 1)
        }
    }

    pub fn value(&self, n: Node) -> u32 {
        let i = n.y * self.side(n.level) + n.x;
        match n.level {
            0 => self.base.get(i).map_or(0, |&b| u32::from(b)),
            l => self.upper[l - 1].get(i).copied().unwrap_or(0),
        }
    }

    /// port: ByteQuadtree.Element.RandChild — an all-zero parent yields child 4 (NaN compares).
    #[crate::probe::hit]
    pub fn rand_child(&self, n: Node, rng: &mut dyn SpawnRng) -> Node {
        let child = |dx: usize, dy: usize| Node {
            x: n.x * 2 + dx,
            y: n.y * 2 + dy,
            level: n.level - 1,
        };
        let c = [child(0, 0), child(1, 0), child(0, 1), child(1, 1)];
        let v = c.map(|c| self.value(c));
        let total = (v[0] + v[1] + v[2] + v[3]) as f32;
        rng.site("Element.get_RandChild");
        let r = rng.value();
        if v[0] as f32 / total >= r {
            c[0]
        } else if (v[0] + v[1]) as f32 / total >= r {
            c[1]
        } else if (v[0] + v[1] + v[2]) as f32 / total >= r {
            c[2]
        } else {
            c[3]
        }
    }

    /// port: SpawnDistribution.SampleNode
    #[crate::probe::hit]
    pub fn sample_leaf(&self, rng: &mut dyn SpawnRng) -> Node {
        let mut n = self.root();
        while n.level > 0 {
            n = self.rand_child(n, rng);
        }
        n
    }
}
