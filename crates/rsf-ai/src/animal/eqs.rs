//! `Eqs`: candidate positions around an agent and their ordering.

use super::env::AnimalEnv;
use crate::math::{self, V3};

/// What `Eqs` sampling reads (any Gen2 owner).
pub trait EqsEnv {
    fn draw_range(&mut self, site: &'static str, min: f32, max: f32) -> f32;
    fn donut_points(&mut self, center: V3, max_radius: f32, min_radius: f32, angle: f32, count: i32) -> Option<Vec<V3>>;
    fn shuffled(&mut self, points: Vec<V3>) -> Option<Vec<V3>>;
}

impl<T: AnimalEnv> EqsEnv for T {
    fn draw_range(&mut self, site: &'static str, min: f32, max: f32) -> f32 {
        AnimalEnv::draw_range(self, site, min, max)
    }
    fn donut_points(&mut self, center: V3, max_radius: f32, min_radius: f32, angle: f32, count: i32) -> Option<Vec<V3>> {
        AnimalEnv::donut_points(self, center, max_radius, min_radius, angle, count)
    }
    fn shuffled(&mut self, points: Vec<V3>) -> Option<Vec<V3>> {
        AnimalEnv::shuffled(self, points)
    }
}

/// port: Eqs.SampleNavigablePositions
/// (points, whether they came from the navmesh); the fallback donut is unvalidated.
pub fn sample_navigable(env: &mut impl EqsEnv, center: V3, outer: f32, inner: f32, n: i32) -> (Vec<V3>, bool) {
    let angle = env.draw_range("RustNavMeshAgent.SampleConnectedPositions", 0.0, std::f32::consts::TAU);
    if let Some(p) = env.donut_points(center, outer, inner, angle, n) {
        return (p, true);
    }
    let (rings, per) = if inner <= 0.0 || approximately(inner, outer) { (1, n) } else { (2, (n / 2).max(1)) };
    if rings == 1 {
        return (donut_shape(env, center, outer, per), false);
    }
    let a = env.draw_range("Eqs.SamplePositionsInMultiDonutShape", 0.0, std::f32::consts::TAU);
    let mut pts = Vec::new();
    let w = f64::from;
    for i in 0..rings {
        let r = math::lerp(inner, outer, (w(i as f32) / w((rings - 1) as f32)) as f32);
        let off = (w(a) + w(i as f32) * w(std::f32::consts::PI) / w(rings as f32)) as f32;
        ring(&mut pts, center, r, off, per);
    }
    (env.shuffled(pts).unwrap_or_default(), false)
}

fn ring(pts: &mut Vec<V3>, center: V3, r: f32, off: f32, per: i32) {
    let w = f64::from;
    for j in 0..per {
        let f = (w(std::f32::consts::TAU) * w(j as f32) / w(per as f32) + w(off)) as f32;
        let d = [w(f).cos() as f32 * r, 0.0, w(f).sin() as f32 * r];
        pts.push(math::add(center, d));
    }
}

/// port: Eqs.SamplePositionsInDonutShape
/// One ring of `per` points at a drawn angle, then the `Environment.TickCount` shuffle.
pub fn donut_shape(env: &mut impl EqsEnv, center: V3, radius: f32, per: i32) -> Vec<V3> {
    let a = env.draw_range("Eqs.SamplePositionsInDonutShape", 0.0, std::f32::consts::TAU);
    let mut pts = Vec::new();
    ring(&mut pts, center, radius, a, per);
    env.shuffled(pts).unwrap_or_default()
}

/// `Mathf.Approximately` (`Mathf.Epsilon` is the smallest denormal).
fn approximately(a: f32, b: f32) -> bool {
    (b - a).abs() < (1e-6 * a.abs().max(b.abs())).max(f32::from_bits(1) * 8.0)
}

/// port: Eqs+PooledScoreList.SortByScoreDesc
/// `List.Sort`'s introsort for ≤ 16 items (all Eqs sorts): 2/3-item swaps, else insertion sort.
pub fn sort_by_score_desc(v: &mut [(V3, f32)]) {
    debug_assert!(v.len() <= 16, "introsort partitions past 16 items are not ported");
    let gt = |a: f32, b: f32| b.partial_cmp(&a).is_some_and(|o| o.is_gt()) || (a.is_nan() && !b.is_nan());
    let swap_if = |v: &mut [(V3, f32)], i: usize, j: usize| {
        if gt(v[i].1, v[j].1) {
            v.swap(i, j);
        }
    };
    match v.len() {
        0 | 1 => {}
        2 => swap_if(v, 0, 1),
        3 => {
            swap_if(v, 0, 1);
            swap_if(v, 0, 2);
            swap_if(v, 1, 2);
        }
        _ => {
            for i in 0..v.len() - 1 {
                let t = v[i + 1];
                let mut j = i as isize;
                while j >= 0 && gt(v[j as usize].1, t.1) {
                    v[j as usize + 1] = v[j as usize];
                    j -= 1;
                }
                v[(j + 1) as usize] = t;
            }
        }
    }
}
