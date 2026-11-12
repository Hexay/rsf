//! Aligns vanilla's and ours' take streams by label: equal labels pair up in order; a run one side
//! lacks is found within `WINDOW` takes of the other's position (the nearer resync wins).

use super::stream::Take;

pub const WINDOW: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    /// Vanilla's take `.0` and ours' `.1` share a label.
    Pair(usize, usize),
    /// Vanilla took it, ours didn't.
    Missing(usize),
    /// Ours took it, vanilla didn't.
    Extra(usize),
}

/// The boot's takes and the frames' apart: ours' `rsf.detids` restarts its ids at vanilla's
/// start-frame uid, so a boot divergence must not carry into the frames.
pub fn align_split(a: &[Take], b: &[Take]) -> Vec<Op> {
    let (na, nb) = (a.partition_point(|t| t.frame < 0), b.partition_point(|t| t.frame < 0));
    let mut ops = align(&a[..na], &b[..nb]);
    ops.extend(align(&a[na..], &b[nb..]).into_iter().map(|o| match o {
        Op::Pair(i, j) => Op::Pair(i + na, j + nb),
        Op::Missing(i) => Op::Missing(i + na),
        Op::Extra(j) => Op::Extra(j + nb),
    }));
    ops
}

pub fn align(a: &[Take], b: &[Take]) -> Vec<Op> {
    let (mut i, mut j, mut ops) = (0, 0, Vec::new());
    while i < a.len() && j < b.len() {
        if a[i].label == b[j].label {
            ops.push(Op::Pair(i, j));
            i += 1;
            j += 1;
            continue;
        }
        let skip_a = (1..WINDOW).find(|&k| a.get(i + k).is_some_and(|t| t.label == b[j].label));
        let skip_b = (1..WINDOW).find(|&k| b.get(j + k).is_some_and(|t| t.label == a[i].label));
        match (skip_a, skip_b) {
            (Some(ka), Some(kb)) if kb < ka => {
                ops.extend((j..j + kb).map(Op::Extra));
                j += kb;
            }
            (Some(ka), _) => {
                ops.extend((i..i + ka).map(Op::Missing));
                i += ka;
            }
            (None, Some(kb)) => {
                ops.extend((j..j + kb).map(Op::Extra));
                j += kb;
            }
            (None, None) => {
                ops.extend([Op::Missing(i), Op::Extra(j)]);
                i += 1;
                j += 1;
            }
        }
    }
    ops.extend((i..a.len()).map(Op::Missing));
    ops.extend((j..b.len()).map(Op::Extra));
    ops
}

/// A missing take whose label ours took within `WINDOW` of it (and vice versa): out of order
/// rather than absent.
pub fn moved(ops: &[Op], a: &[Take], b: &[Take]) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut used = std::collections::HashSet::new();
    for (n, op) in ops.iter().enumerate() {
        let Op::Missing(i) = *op else { continue };
        let lo = n.saturating_sub(WINDOW);
        let hit = ops[lo..(n + WINDOW).min(ops.len())]
            .iter()
            .filter_map(|o| match o {
                Op::Extra(j) if b[*j].label == a[i].label && !used.contains(j) => Some(*j),
                _ => None,
            })
            .next();
        if let Some(j) = hit {
            used.insert(j);
            out.push((i, j));
        }
    }
    out
}
