//! A door's collider bounds in its own space: one collider's shape box, a root's union of its
//! non-trigger colliders, and the leaf rest slabs the open pose measures.

use std::collections::HashSet;

use super::bounds::{Bounds, Mat4, mul, transform};

/// A collider's shape (`Collider` subclasses the measure knows; `Other`: none of them).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Shape {
    Box { center: [f32; 3], size: [f32; 3] },
    /// `sharedMesh.bounds` (none: no shared mesh).
    Mesh { bounds: Option<Bounds> },
    Sphere { center: [f32; 3], radius: f32 },
    /// `direction`: 0 = X, 2 = Z, else Y.
    Capsule { center: [f32; 3], radius: f32, height: f32, direction: i32 },
    Other,
}

/// A collider under one of the door's roots, posed as the animator left it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Collider {
    /// A stable handle (the claimed set's key).
    pub id: u64,
    pub is_trigger: bool,
    pub shape: Shape,
    /// `transform.localToWorldMatrix`
    pub local_to_world: Mat4,
}

/// port: Door.TryGetColliderLocalBounds — `world_to_local` is the door's `worldToLocalMatrix`.
pub fn try_get_collider_local_bounds(col: &Collider, world_to_local: &Mat4) -> Option<Bounds> {
    let (center, mut ext) = match col.shape {
        Shape::Box { center, size } => (center, size.map(|s| s * 0.5)),
        Shape::Mesh { bounds } => {
            let b = bounds?;
            (b.center, b.extents)
        }
        Shape::Sphere { center, radius } => (center, [radius; 3]),
        Shape::Capsule { center, radius, height, direction } => {
            let half = height * 0.5;
            let mut v = [radius; 3];
            let axis = match direction {
                0 => 0,
                2 => 2,
                _ => 1,
            };
            v[axis] = v[axis].max(half);
            (center, v)
        }
        Shape::Other => return None,
    };
    ext = ext.map(|e| e * 2.0);
    let m = mul(world_to_local, &col.local_to_world);
    Some(transform(&Bounds::new(center, ext), &m))
}

/// port: Door.TryGetRootColliderUnion — `colliders` = `root.GetComponentsInChildren(true)`; a
/// collider already in `claimed` is skipped (and a new one claimed).
pub fn try_get_root_collider_union(
    colliders: &[Collider],
    mut claimed: Option<&mut HashSet<u64>>,
    world_to_local: &Mat4,
) -> Option<Bounds> {
    let mut union: Option<Bounds> = None;
    for c in colliders {
        if c.is_trigger {
            continue;
        }
        if let Some(set) = claimed.as_deref_mut()
            && !set.insert(c.id)
        {
            continue;
        }
        let Some(local) = try_get_collider_local_bounds(c, world_to_local) else { continue };
        match union.as_mut() {
            Some(u) => u.encapsulate(&local),
            None => union = Some(local),
        }
    }
    union
}

/// port: Door.MeasureLeafRestSlabs — each swing root's union, 0.1 wider and 0.6 lower, onto
/// `slabs`; `roots` = each root's colliders (`None`: a destroyed root).
pub fn measure_leaf_rest_slabs(roots: &[Option<Vec<Collider>>], world_to_local: &Mat4, slabs: &mut Vec<Bounds>) {
    let mut claimed = HashSet::new();
    for cols in roots.iter().flatten() {
        if let Some(u) = try_get_root_collider_union(cols, Some(&mut claimed), world_to_local) {
            let (lo, hi) = (u.min(), u.max());
            let mut b = Bounds::default();
            b.set_min_max([lo[0] - 0.1, lo[1] - 0.6, lo[2] - 0.1], [hi[0] + 0.1, hi[1] + 0.0, hi[2] + 0.1]);
            slabs.push(b);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: Mat4 = [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]];

    fn col(id: u64, shape: Shape) -> Collider {
        Collider { id, is_trigger: false, shape, local_to_world: ID }
    }

    #[test]
    fn capsule_extends_along_its_axis() {
        let c = col(1, Shape::Capsule { center: [0.0; 3], radius: 0.5, height: 3.0, direction: 2 });
        let b = try_get_collider_local_bounds(&c, &ID).map(|b| b.extents);
        assert_eq!(b, Some([0.5, 0.5, 1.5]));
        assert!(try_get_collider_local_bounds(&col(2, Shape::Mesh { bounds: None }), &ID).is_none());
    }

    #[test]
    fn union_skips_triggers_and_claimed() {
        let a = col(1, Shape::Box { center: [0.0; 3], size: [2.0; 3] });
        let b = col(2, Shape::Sphere { center: [3.0, 0.0, 0.0], radius: 1.0 });
        let t = Collider { is_trigger: true, ..col(3, Shape::Sphere { center: [9.0; 3], radius: 1.0 }) };
        let mut claimed = HashSet::from([2]);
        let u = try_get_root_collider_union(&[a, b, t], Some(&mut claimed), &ID).map(|u| (u.min(), u.max()));
        assert_eq!(u, Some(([-1.0; 3], [1.0; 3])));
        let u = try_get_root_collider_union(&[a, b, t], None, &ID).map(|u| u.max());
        assert_eq!(u, Some([4.0, 1.0, 1.0]));
    }

    #[test]
    fn slab_padding() {
        let a = col(1, Shape::Box { center: [0.0, 1.0, 0.0], size: [2.0; 3] });
        let mut slabs = Vec::new();
        measure_leaf_rest_slabs(&[Some(vec![a]), None, Some(vec![a])], &ID, &mut slabs);
        assert_eq!(slabs.len(), 1, "the second root's collider is already claimed");
        // center + extents re-rounds: the top is 2 - 1 ulp.
        assert_eq!((slabs[0].min(), slabs[0].max()), ([-1.1, -0.6, -1.1], [1.1, 1.9999999, 1.1]));
    }
}
