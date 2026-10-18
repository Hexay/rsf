//! Message order and counts through spawn. Consecutive packets with one label collapse into a
//! run; runs are aligned by LCS on their labels. A label missing at one place and extra at
//! another is an order difference; a matched run of a different length is a count difference.

use std::collections::BTreeMap;

use crate::Diff;
use crate::session::Pkt;

pub struct Run<'a> {
    pub label: &'a str,
    pub n: usize,
}

pub fn runs(pkts: &[Pkt]) -> Vec<Run<'_>> {
    let mut out: Vec<Run<'_>> = Vec::new();
    for p in pkts {
        match out.last_mut() {
            Some(r) if r.label == p.label => r.n += 1,
            _ => out.push(Run {
                label: &p.label,
                n: 1,
            }),
        }
    }
    out
}

/// Index pairs of the longest common subsequence of labels.
fn lcs(a: &[Run<'_>], b: &[Run<'_>]) -> Vec<(usize, usize)> {
    let (n, m) = (a.len(), b.len());
    let mut t = vec![vec![0u32; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            t[i][j] = if a[i].label == b[j].label {
                t[i + 1][j + 1] + 1
            } else {
                t[i + 1][j].max(t[i][j + 1])
            };
        }
    }
    let (mut i, mut j, mut out) = (0, 0, Vec::new());
    while i < n && j < m {
        if a[i].label == b[j].label {
            out.push((i, j));
            i += 1;
            j += 1;
        } else if t[i + 1][j] >= t[i][j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    out
}

pub fn sequence(vanilla: &[Pkt], ours: &[Pkt]) -> Vec<Diff> {
    let (a, b) = (runs(vanilla), runs(ours));
    let pairs = lcs(&a, &b);
    let mut missing: Vec<usize> = (0..a.len())
        .filter(|i| !pairs.iter().any(|p| p.0 == *i))
        .collect();
    let mut extra: Vec<usize> = (0..b.len())
        .filter(|j| !pairs.iter().any(|p| p.1 == *j))
        .collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < missing.len() {
        let label = a[missing[i]].label;
        if let Some(k) = extra.iter().position(|&j| b[j].label == label) {
            out.push(Diff::new(
                format!("seq order {label}"),
                format!(
                    "vanilla run #{} (x{}), ours run #{} (x{})",
                    missing[i] + 1,
                    a[missing[i]].n,
                    extra[k] + 1,
                    b[extra[k]].n
                ),
            ));
            missing.remove(i);
            extra.remove(k);
        } else {
            i += 1;
        }
    }
    for i in missing {
        out.push(Diff::new(
            format!("seq missing {}", a[i].label),
            format!("vanilla run #{} x{}, after {}", i + 1, a[i].n, prev(&a, i)),
        ));
    }
    for j in extra {
        out.push(Diff::new(
            format!("seq extra {}", b[j].label),
            format!("ours run #{} x{}, after {}", j + 1, b[j].n, prev(&b, j)),
        ));
    }
    out
}

fn prev(r: &[Run<'_>], i: usize) -> String {
    i.checked_sub(1)
        .map_or("start".into(), |p| r[p].label.to_owned())
}

/// Per-label totals through spawn: equal within 10% (and 2 packets).
pub fn counts(vanilla: &[Pkt], ours: &[Pkt]) -> Vec<Diff> {
    let tally = |p: &[Pkt]| {
        let mut m: BTreeMap<String, usize> = BTreeMap::new();
        for x in p {
            *m.entry(x.label.clone()).or_default() += 1;
        }
        m
    };
    let (a, b) = (tally(vanilla), tally(ours));
    let mut labels: Vec<&String> = a.keys().chain(b.keys()).collect();
    labels.sort();
    labels.dedup();
    labels
        .into_iter()
        .filter_map(|l| {
            let (x, y) = (
                a.get(l).copied().unwrap_or(0),
                b.get(l).copied().unwrap_or(0),
            );
            let tol = (x.max(y) / 10).max(2);
            (x != y && x.abs_diff(y) > tol && x > 0 && y > 0)
                .then(|| Diff::new(format!("count {l}"), format!("vanilla {x}, ours {y}")))
        })
        .collect()
}
