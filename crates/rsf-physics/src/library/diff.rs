//! Two libraries compared section by section, meshes by content (vertices, triangles, cooked
//! tree) so a renumbered mesh table compares equal: `rsf-physics libdiff`.

use std::collections::HashMap;
use std::fmt::Debug;
use std::sync::Arc;

use super::{ColliderLibrary, Part, PartShape};
use crate::mesh::TriMesh;

/// Per section: (keys only in `a`, keys changed, keys only in `b`).
pub type SectionDiff = (Vec<u32>, Vec<u32>, Vec<u32>);

fn same_mesh(a: &TriMesh, b: &TriMesh) -> bool {
    let tris = |m: &TriMesh| (0..m.triangle_count() as u32).map(|i| m.triangle_indices(i)).collect::<Vec<_>>();
    a.vertices() == b.vertices() && tris(a) == tris(b) && format!("{:?}", a.bv4()) == format!("{:?}", b.bv4())
}

fn same_part(a: &Part, am: &[Arc<TriMesh>], b: &Part, bm: &[Arc<TriMesh>]) -> bool {
    let shape = match (&a.shape, &b.shape) {
        (PartShape::Mesh { mesh: x, convex: cx }, PartShape::Mesh { mesh: y, convex: cy }) => {
            cx == cy && match (am.get(*x as usize), bm.get(*y as usize)) {
                (Some(x), Some(y)) => same_mesh(x, y),
                (None, None) => x == y,
                _ => false,
            }
        }
        (x, y) => x == y,
    };
    shape && a.layer == b.layer && a.exclude_layers == b.exclude_layers && a.chain == b.chain
}

fn same_parts(a: &[Part], am: &[Arc<TriMesh>], b: &[Part], bm: &[Arc<TriMesh>]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| same_part(x, am, y, bm))
}

fn section<T>(a: &HashMap<u32, T>, b: &HashMap<u32, T>, eq: impl Fn(&T, &T) -> bool) -> SectionDiff {
    let mut d: SectionDiff = Default::default();
    for (k, x) in a {
        match b.get(k) {
            None => d.0.push(*k),
            Some(y) if !eq(x, y) => d.1.push(*k),
            _ => {}
        }
    }
    d.2 = b.keys().filter(|k| !a.contains_key(k)).copied().collect();
    for v in [&mut d.0, &mut d.1, &mut d.2] {
        v.sort_unstable();
    }
    d
}

fn plain<T: PartialEq + Debug>(a: &HashMap<u32, T>, b: &HashMap<u32, T>) -> SectionDiff {
    section(a, b, |x, y| x == y)
}

/// Per keyed section its diff; per unkeyed one (world parts, materials, seeds, build) equality.
pub type LibraryDiff = (Vec<(&'static str, SectionDiff)>, Vec<(&'static str, bool)>);

/// Every section of `b` against `a`.
pub fn diff(a: &ColliderLibrary, b: &ColliderLibrary) -> LibraryDiff {
    let (am, bm) = (&a.meshes, &b.meshes);
    let (tam, tbm) = (&a.triggers.meshes, &b.triggers.meshes);
    let sections = vec![
        ("prefabs", section(&a.prefabs, &b.prefabs, |x, y| same_parts(x, am, y, bm))),
        ("ignores", section(&a.ignores, &b.ignores, |x, y| same_parts(x, am, y, bm))),
        ("prevent", section(&a.prevent, &b.prevent, |x, y| {
            x.len() == y.len() && x.iter().zip(y).all(|(p, q)| p.1 == q.1 && same_part(&p.0, am, &q.0, bm))
        })),
        ("stages", section(&a.stages, &b.stages, |x, y| {
            let mesh = |m: &[Arc<TriMesh>], i: u32| m.get(i as usize).cloned();
            x.len() == y.len() && x.iter().zip(y).all(|(p, q)| {
                p.len() == q.len() && p.iter().zip(q).all(|(i, j)| match (mesh(am, *i), mesh(bm, *j)) {
                    (Some(m), Some(n)) => same_mesh(&m, &n),
                    (None, None) => i == j,
                    _ => false,
                })
            })
        })),
        ("part_materials", plain(&a.part_materials, &b.part_materials)),
        ("destroyers", plain(&a.destroyers, &b.destroyers)),
        ("reroots", plain(&a.reroots, &b.reroots)),
        ("root_scales", plain(&a.root_scales, &b.root_scales)),
        ("prevent_marks", plain(&a.prevent_marks, &b.prevent_marks)),
        ("trigger parts", section(&a.triggers.parts, &b.triggers.parts, |x, y| same_parts(x, tam, y, tbm))),
        ("trigger destroyers", plain(&a.triggers.destroyers, &b.triggers.destroyers)),
    ];
    let world = a.world.len() == b.world.len()
        && a.world.iter().zip(&b.world).all(|(x, y)| {
            x.map == y.map && x.name == y.name && x.root == y.root && x.material == y.material && same_part(&x.part, am, &y.part, bm)
        });
    let flags = vec![
        ("world parts", world),
        ("materials", a.materials == b.materials),
        ("seeds", a.seeds == b.seeds),
        ("build", a.build == b.build),
    ];
    (sections, flags)
}
