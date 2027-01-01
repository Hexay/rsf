//! Which boxes may touch a tile: each box listed in the ground cells it covers, so a collect looks at
//! its surroundings only.

use std::collections::HashMap;

use super::statics::Aabb;

const CELL: f32 = 32.0;
/// A box over more cells than this (the terrain's, the deep sea's) is offered to every query.
const MANY: i64 = 1024;

#[derive(Default)]
pub struct Cells {
    by: HashMap<[i32; 2], Vec<u32>>,
    always: Vec<u32>,
    len: u32,
}

fn range(b: &Aabb) -> [[i32; 2]; 2] {
    let c = |v: f32| crate::math::cast::f32_i32((v / CELL).floor());
    [[c(b.0[0]), c(b.1[0])], [c(b.0[2]), c(b.1[2])]]
}

fn count([x, z]: [[i32; 2]; 2]) -> i64 {
    (i64::from(x[1]) - i64::from(x[0]) + 1) * (i64::from(z[1]) - i64::from(z[0]) + 1)
}

fn cells([x, z]: [[i32; 2]; 2]) -> impl Iterator<Item = [i32; 2]> {
    (z[0]..=z[1]).flat_map(move |j| (x[0]..=x[1]).map(move |i| [i, j]))
}

impl Cells {
    /// Box `i` of `boxes` is found by its number; `None`: a box of unknown extent.
    pub fn new(boxes: impl Iterator<Item = Option<Aabb>>) -> Self {
        let mut out = Self::default();
        boxes.for_each(|b| out.push(b));
        out
    }

    pub fn push(&mut self, b: Option<Aabb>) {
        let i = self.len;
        self.len += 1;
        match b.map(|b| range(&b)).filter(|r| count(*r) <= MANY) {
            Some(r) => cells(r).for_each(|c| self.by.entry(c).or_default().push(i)),
            None => self.always.push(i),
        }
    }

    /// Whether some box may overlap `b`.
    pub fn may_touch(&self, b: &Aabb) -> bool {
        let r = range(b);
        !self.always.is_empty() || count(r) > MANY || cells(r).any(|c| self.by.contains_key(&c))
    }

    /// Every box that may overlap `b`, ascending.
    pub fn near(&self, b: &Aabb) -> Vec<u32> {
        let mut out = self.always.clone();
        cells(range(b)).filter_map(|c| self.by.get(&c)).for_each(|v| out.extend(v));
        out.sort_unstable();
        out.dedup();
        out
    }
}
