//! The map statics in vanilla's overlap order: `GamePhysics.OverlapBounds` reports statics as
//! `Sq::BVHPruner::overlap` visits them (UnityPlayer.so 0x1f90f10, AABB case 0x1f9172f: stack
//! DFS, child1 first, child2 pushed), over the dumped tree (`physics::tree_path`, PHYSICS.md
//! § Pruner order). A box filter only prunes, so a leaf's place is its preorder rank.

use std::collections::HashMap;

use rsf_physics::library::ColliderLibrary;

use super::statics::{Item, Kind};

/// Centre match tolerance (m): leaf boxes are PhysX's 1.01-inflated bounds about the same centre.
const TOL: f32 = 0.02;

struct Leaf {
    rank: u32,
    mesh: bool,
    centre: [f32; 3],
}

fn hex(s: &str) -> Option<f32> {
    u32::from_str_radix(s, 16).ok().map(f32::from_bits)
}

fn cell(p: [f32; 3]) -> (i32, i32, i32) {
    let c = |x: f32| crate::math::mathf::floor_to_int(x / 4.0);
    (c(p[0]), c(p[1]), c(p[2]))
}

/// The dump's non-trigger leaves with their preorder ranks.
fn leaves(dump: &str) -> Option<Vec<Leaf>> {
    let mut root = None;
    let mut nodes: HashMap<u32, (i32, i32, bool, [f32; 3])> = HashMap::new();
    let mut kinds: HashMap<u32, bool> = HashMap::new();
    for line in dump.lines() {
        let f: Vec<&str> = line.split(' ').collect();
        match f.first() {
            Some(&"pruner") => root = f.get(2).and_then(|r| r.parse::<u32>().ok()),
            Some(&"n") if f.len() >= 13 => {
                let b: Vec<f32> = f[7..13].iter().filter_map(|s| hex(s)).collect();
                let flags = u32::from_str_radix(f[6], 16).ok()?;
                let centre = std::array::from_fn(|k| (b[k] + b[k + 3]) * 0.5);
                nodes.insert(f[1].parse().ok()?, (f[2].parse().ok()?, f[3].parse().ok()?, flags & 4 != 0, centre));
            }
            // leaf <node> <shape> <actor> <type> <layer> <trigger> <owner> <path>
            Some(&"leaf") if f.len() >= 7 && f[6] == "0" => {
                kinds.insert(f[1].parse().ok()?, f[4] == "MeshCollider");
            }
            _ => {}
        }
    }
    let (mut out, mut stack) = (Vec::new(), vec![root?]);
    while let Some(i) = stack.pop() {
        let Some(&(c1, c2, leaf, centre)) = nodes.get(&i) else { continue };
        if leaf {
            if let Some(&mesh) = kinds.get(&i) {
                out.push(Leaf { rank: out.len() as u32, mesh, centre });
            }
            continue;
        }
        stack.push(c2 as u32);
        stack.push(c1 as u32);
    }
    Some(out)
}

/// Sorts `items` by their matched leaf's rank (kind and centre; one item per leaf); unmatched
/// items keep their order after the matched ones. Returns the matched count.
pub fn order(items: &mut [Item], lib: &ColliderLibrary, dump: &str) -> usize {
    let Some(leaves) = leaves(dump) else { return 0 };
    let mut grid: HashMap<(i32, i32, i32), Vec<usize>> = HashMap::new();
    for (i, l) in leaves.iter().enumerate() {
        grid.entry(cell(l.centre)).or_default().push(i);
    }
    let mut used = vec![false; leaves.len()];
    let mut rank = |item: &Item| -> u32 {
        let c = item.centre(lib);
        let (cx, cy, cz) = cell(c);
        let near = (-1..=1).flat_map(|x| (-1..=1).flat_map(move |y| (-1..=1).map(move |z| (cx + x, cy + y, cz + z))));
        let mesh = matches!(item.kind, Kind::Mesh(_));
        let d = |l: &Leaf| (0..3).map(|k| (l.centre[k] - c[k]).abs()).fold(0.0f32, f32::max);
        let best = near
            .filter_map(|k| grid.get(&k))
            .flatten()
            .filter(|&&i| !used[i] && leaves[i].mesh == mesh && d(&leaves[i]) <= TOL)
            .min_by(|&&a, &&b| d(&leaves[a]).total_cmp(&d(&leaves[b])).then(a.cmp(&b)))
            .copied();
        best.map_or(u32::MAX, |i| {
            used[i] = true;
            leaves[i].rank
        })
    };
    let mut ranked: Vec<(u32, Item)> = items.iter().map(|i| (rank(i), *i)).collect();
    ranked.sort_by_key(|r| r.0);
    let matched = ranked.iter().filter(|r| r.0 != u32::MAX).count();
    for (dst, (_, i)) in items.iter_mut().zip(ranked) {
        *dst = i;
    }
    matched
}
