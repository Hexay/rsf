//! One run at a glance: totals, failures, and the worst items by load time and points by frame time.

use crate::report::{Point, Report};
use std::fmt::Write;

pub fn summary(r: &Report, top: usize) -> String {
    let mut out = String::new();
    let points: Vec<_> = r
        .items
        .iter()
        .flat_map(|i| i.points.iter().map(move |p| (i, p)))
        .collect();
    let failed: Vec<_> = r.items.iter().filter(|i| i.failed).collect();
    let load: f64 = r.items.iter().map(|i| i.load_secs).sum();
    let _ = writeln!(
        out,
        "{} items, {} points, {} failed, load {load:.1}s total, build {} git {} {}x{} {}s/point",
        r.items.len(),
        points.len(),
        failed.len(),
        r.client_build.as_deref().unwrap_or("?"),
        r.git.as_deref().unwrap_or("?"),
        r.width,
        r.height,
        r.secs_per_point
    );
    for i in &failed {
        let _ = writeln!(out, "  failed: {} ({:.0}s)", i.name, i.load_secs);
    }
    let mut by_load: Vec<_> = r.items.iter().collect();
    by_load.sort_by(|a, b| b.load_secs.total_cmp(&a.load_secs));
    let _ = writeln!(out, "\nslowest loads:");
    for i in by_load.iter().take(top) {
        let _ = writeln!(out, "  {:>6.2}s  {}", i.load_secs, i.name);
    }
    let mut table = |title: &str, key: &dyn Fn(&Point) -> f64| {
        let mut v = points.clone();
        v.sort_by(|a, b| key(b.1).total_cmp(&key(a.1)));
        let _ = writeln!(out, "\n{title} (p50 / p99 / low1 ms, gpu ms, visible meshes):");
        for (i, p) in v.iter().take(top) {
            let _ = writeln!(
                out,
                "  {:>7.2} {:>7.2} {:>7.2}  {:>6.3}  {:>6}  {} @ {}",
                p.frames.p50_ms,
                p.frames.p99_ms,
                p.frames.low1_ms,
                p.gpu_total(),
                p.counts.get("visible_meshes").copied().unwrap_or(0),
                i.name.rsplit('/').next().unwrap_or(&i.name),
                p.name
            );
        }
    };
    table("slowest points by p50", &|p| p.frames.p50_ms);
    table("heaviest GPU points", &|p| p.gpu_total());
    out
}
