//! `BaseEntity.Query.EntityTree`'s brain grid: brains in and out, and the players-and-brains
//! sphere query the senses use. The `Spatial.Grid<T>` itself is the host's ([`TreeHost`]).

use rsf_ai::math::{dot, sub, V3};

/// `BaseEntity.Query.DistanceCheckType`
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DistanceCheck {
    None,
    OnlyCenter,
    Bounds,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TreeGrid {
    Players,
    Brains,
}

pub trait TreeHost {
    /// `transform.position`
    fn position(&mut self, ent: u64) -> V3;
    /// The entity still exists (Unity `!= null`).
    fn alive(&mut self, ent: u64) -> bool;
    /// `WorldSpaceBounds().ClosestPoint(p)`.
    fn bounds_closest_point(&mut self, ent: u64, p: V3) -> V3;
    /// `Grid<T>.Add(ent, x, z)`.
    fn grid_add(&mut self, grid: TreeGrid, ent: u64, x: f32, z: f32);
    /// `Grid<T>.Remove(ent)`.
    fn grid_remove(&mut self, grid: TreeGrid, ent: u64);
    /// `Grid<T>.Query(x, z, distance, results)`: appends, in the grid's order.
    fn grid_query(&mut self, grid: TreeGrid, x: f32, z: f32, distance: f32, results: &mut Vec<u64>);
}

/// port: BaseEntity.Query.EntityTree.AddBrain
pub fn add_brain(h: &mut dyn TreeHost, ent: u64) {
    let [x, _, z] = h.position(ent);
    h.grid_add(TreeGrid::Brains, ent, x, z);
}

/// port: BaseEntity.Query.EntityTree.RemoveBrain — a null entity is skipped.
pub fn remove_brain(h: &mut dyn TreeHost, ent: Option<u64>) {
    if let Some(e) = ent.filter(|&e| h.alive(e)) {
        h.grid_remove(TreeGrid::Brains, e);
    }
}

/// port: BaseEntity.Query.EntityTree.NarrowPhaseReduce(Vector3,Single,List,Boolean) — back to
/// front, nulls and anything past `radius` out (centre or bounds' closest point).
pub fn narrow_phase_reduce(h: &mut dyn TreeHost, position: V3, radius: f32, results: &mut Vec<u64>, only_center: bool) {
    let r2 = radius * radius;
    for i in (0..results.len()).rev() {
        let e = results[i];
        if !h.alive(e) {
            results.remove(i);
            continue;
        }
        let p = if only_center { h.position(e) } else { h.bounds_closest_point(e, position) };
        let d = sub(p, position);
        if dot(d, d) > r2 {
            results.remove(i);
        }
    }
}

/// port: BaseEntity.Query.EntityTree.GetPlayersAndBrainsInSphere(Vector3,Single,List,DistanceCheckType)
/// — players, then brains (one entity in both grids is listed twice).
pub fn players_and_brains_in_sphere(h: &mut dyn TreeHost, position: V3, distance: f32, results: &mut Vec<u64>, check: DistanceCheck) {
    h.grid_query(TreeGrid::Players, position[0], position[2], distance, results);
    h.grid_query(TreeGrid::Brains, position[0], position[2], distance, results);
    if check != DistanceCheck::None {
        narrow_phase_reduce(h, position, distance, results, check == DistanceCheck::OnlyCenter);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct T {
        dead: Vec<u64>,
        log: Vec<String>,
    }

    impl TreeHost for T {
        fn position(&mut self, ent: u64) -> V3 {
            [ent as f32, 0.0, 0.0]
        }
        fn alive(&mut self, ent: u64) -> bool {
            !self.dead.contains(&ent)
        }
        fn bounds_closest_point(&mut self, ent: u64, _: V3) -> V3 {
            [ent as f32 - 1.0, 0.0, 0.0]
        }
        fn grid_add(&mut self, g: TreeGrid, ent: u64, x: f32, z: f32) {
            self.log.push(format!("add {g:?} {ent} {x} {z}"));
        }
        fn grid_remove(&mut self, g: TreeGrid, ent: u64) {
            self.log.push(format!("remove {g:?} {ent}"));
        }
        fn grid_query(&mut self, g: TreeGrid, _: f32, _: f32, _: f32, r: &mut Vec<u64>) {
            r.extend(if g == TreeGrid::Players { [1, 4] } else { [3, 5] });
        }
    }

    #[test]
    fn brains_in_and_out() {
        let mut h = T { dead: vec![8], ..T::default() };
        add_brain(&mut h, 7);
        remove_brain(&mut h, Some(7));
        remove_brain(&mut h, Some(8));
        remove_brain(&mut h, None);
        assert_eq!(h.log, ["add Brains 7 7 0", "remove Brains 7"]);
    }

    #[test]
    fn sphere_query_filters_by_centre_or_bounds() {
        let mut h = T { dead: vec![1], ..T::default() };
        let mut r = Vec::new();
        players_and_brains_in_sphere(&mut h, [0.0; 3], 4.0, &mut r, DistanceCheck::None);
        assert_eq!(r, [1, 4, 3, 5]);
        r.clear();
        players_and_brains_in_sphere(&mut h, [0.0; 3], 4.0, &mut r, DistanceCheck::OnlyCenter);
        assert_eq!(r, [4, 3]);
        r.clear();
        players_and_brains_in_sphere(&mut h, [0.0; 3], 4.0, &mut r, DistanceCheck::Bounds);
        assert_eq!(r, [4, 3, 5]);
    }
}
