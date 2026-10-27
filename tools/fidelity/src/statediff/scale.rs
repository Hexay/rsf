//! "scale factor?": mismatches in one group (a material, a property across materials, a section)
//! whose b / a ratios agree. A calibration constant (a `base_color_multiplier`-style factor, a
//! missing pi) shows up this way even when each value alone looks like noise.

use super::{Finding, Kind};
use std::collections::BTreeMap;

/// Ratios within this fraction of a run's first count as the same factor.
const SAME: f64 = 0.01;

pub fn flag_shared_factors(out: &mut [Finding]) {
    let mut groups: BTreeMap<&str, Vec<(usize, f64)>> = BTreeMap::new();
    for (i, f) in out.iter().enumerate().filter(|(_, f)| f.kind == Kind::Value) {
        if let Some(r) = f.ratio {
            for g in &f.groups {
                groups.entry(g.as_str()).or_default().push((i, r));
            }
        }
    }
    let mut flags: Vec<(usize, String)> = Vec::new();
    for (g, mut members) in groups {
        members.sort_by(|x, y| x.1.total_cmp(&y.1));
        let mut start = 0;
        while start < members.len() {
            let r0 = members[start].1;
            let end = members[start..]
                .iter()
                .position(|(_, r)| (r - r0).abs() > SAME * r0.abs())
                .map_or(members.len(), |n| start + n);
            if end - start >= 2 {
                let mean = members[start..end].iter().map(|(_, r)| r).sum::<f64>() / (end - start) as f64;
                for (i, _) in &members[start..end] {
                    flags.push((*i, format!("scale factor? x{mean:.5} shared by {} in {g}", end - start)));
                }
            }
            start = end;
        }
    }
    for (i, flag) in flags {
        if !out[i].flags.contains(&flag) {
            out[i].flags.push(flag);
        }
    }
}
