//! Two runs side by side: per matched point frame and GPU deltas, per span totals, load times.
//! GPU spans and counts are the trustworthy columns; wall frame times move with other load on
//! the machine (docs/client/BENCH.md).

use crate::report::{Point, Report};
use std::collections::BTreeMap;
use std::fmt::Write;

fn pct(a: f64, b: f64) -> String {
    if a <= 0.0 {
        return "   n/a".into();
    }
    format!("{:+6.1}%", (b / a - 1.0) * 100.0)
}

fn geomean(ratios: &[f64]) -> Option<f64> {
    let r: Vec<f64> = ratios.iter().copied().filter(|r| *r > 0.0).collect();
    (!r.is_empty()).then(|| (r.iter().map(|x| x.ln()).sum::<f64>() / r.len() as f64).exp())
}

fn points(r: &Report) -> BTreeMap<(String, String), &Point> {
    r.items
        .iter()
        .flat_map(|i| i.points.iter().map(|p| ((i.name.clone(), p.name.clone()), p)))
        .collect()
}

fn header(out: &mut String, a: &Report, b: &Report) {
    let row = |r: &Report| {
        format!(
            "build {} git {} {}x{} {}s/point gpu-timings {}",
            r.client_build.as_deref().unwrap_or("?"),
            r.git.as_deref().unwrap_or("?"),
            r.width,
            r.height,
            r.secs_per_point,
            r.gpu_timings
        )
    };
    let _ = writeln!(out, "A: {}\nB: {}", row(a), row(b));
    if (a.width, a.height, a.secs_per_point) != (b.width, b.height, b.secs_per_point) {
        let _ = writeln!(out, "warning: runs differ in resolution or window length");
    }
}

/// The comparison as text, B relative to A.
pub fn compare(a: &Report, b: &Report) -> String {
    let mut out = String::new();
    header(&mut out, a, b);
    let (pa, pb) = (points(a), points(b));
    let _ = writeln!(
        out,
        "\n{:<52} {:>8} {:>8} {:>8}  {:>8} {:>8}  {:>9} {:>9} {:>8}",
        "item / point", "p50 A", "p50 B", "", "low1 A", "low1 B", "gpu A", "gpu B", ""
    );
    let (mut frame_r, mut gpu_r) = (Vec::new(), Vec::new());
    let mut spans: BTreeMap<&str, (f64, f64)> = BTreeMap::new();
    for (key, x) in &pa {
        let Some(y) = pb.get(key) else { continue };
        let (fa, fb) = (&x.frames, &y.frames);
        let (ga, gb) = (x.gpu_total(), y.gpu_total());
        let name = format!("{} @ {}", short(&key.0), key.1);
        let _ = writeln!(
            out,
            "{name:<52} {:>8.2} {:>8.2} {}  {:>8.2} {:>8.2}  {ga:>9.3} {gb:>9.3} {}",
            fa.p50_ms,
            fb.p50_ms,
            pct(fa.p50_ms, fb.p50_ms),
            fa.low1_ms,
            fb.low1_ms,
            pct(ga, gb)
        );
        frame_r.push(fb.p50_ms / fa.p50_ms);
        gpu_r.push(gb / ga);
        for (k, v) in &x.gpu_ms {
            spans.entry(k).or_default().0 += v;
        }
        for (k, v) in &y.gpu_ms {
            spans.entry(k).or_default().1 += v;
        }
    }
    let only = |p: &BTreeMap<_, _>, q: &BTreeMap<_, _>| p.keys().filter(|k| !q.contains_key(*k)).count();
    let _ = writeln!(
        out,
        "\n{} matched points ({} only in A, {} only in B)",
        frame_r.len(),
        only(&pa, &pb),
        only(&pb, &pa)
    );
    if let Some(g) = geomean(&frame_r) {
        let _ = writeln!(out, "frame p50 geomean B/A {:.3}", g);
    }
    if let Some(g) = geomean(&gpu_r) {
        let _ = writeln!(out, "gpu total geomean B/A {:.3}", g);
    }
    let mut moved: Vec<_> = spans.into_iter().collect();
    moved.sort_by(|x, y| (y.1.1 - y.1.0).abs().total_cmp(&(x.1.1 - x.1.0).abs()));
    if !moved.is_empty() {
        let _ = writeln!(out, "\nGPU spans summed over matched points (largest change first):");
        for (k, (sa, sb)) in moved.iter().take(12) {
            let _ = writeln!(out, "  {k:<44} {sa:>9.3} {sb:>9.3} {}", pct(*sa, *sb));
        }
    }
    loads(&mut out, a, b);
    out
}

fn loads(out: &mut String, a: &Report, b: &Report) {
    let la: BTreeMap<&str, f64> = a.items.iter().map(|i| (i.name.as_str(), i.load_secs)).collect();
    let (mut ta, mut tb) = (0.0, 0.0);
    for i in &b.items {
        if let Some(x) = la.get(i.name.as_str()) {
            ta += x;
            tb += i.load_secs;
        }
    }
    let _ = writeln!(out, "\nload seconds over matched items: {ta:.1} -> {tb:.1} {}", pct(ta, tb));
    for (r, tag) in [(a, "A"), (b, "B")] {
        for i in r.items.iter().filter(|i| i.failed) {
            let _ = writeln!(out, "failed in {tag}: {}", i.name);
        }
    }
}

/// A prefab path without its common prefix and extension.
fn short(name: &str) -> &str {
    let n = name.rsplit('/').next().unwrap_or(name);
    n.strip_suffix(".prefab").unwrap_or(n)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::report::Item;
    use crate::stats::FrameStats;

    fn report(p50: f64, gpu: f64) -> Report {
        Report {
            items: vec![Item {
                name: "assets/x/monument_a.prefab".into(),
                load_secs: 2.0,
                failed: false,
                points: vec![Point {
                    name: "10m".into(),
                    frames: FrameStats {
                        p50_ms: p50,
                        ..Default::default()
                    },
                    gpu_ms: [("main_opaque_pass_3d".to_string(), gpu)].into(),
                    counts: Default::default(),
                }],
            }],
            ..Default::default()
        }
    }

    #[test]
    fn ratios_of_matched_points() {
        let text = compare(&report(10.0, 4.0), &report(12.0, 2.0));
        assert!(text.contains("monument_a @ 10m"), "{text}");
        assert!(text.contains("frame p50 geomean B/A 1.200"), "{text}");
        assert!(text.contains("gpu total geomean B/A 0.500"), "{text}");
        assert!(text.contains("1 matched points (0 only in A, 0 only in B)"), "{text}");
    }
}
