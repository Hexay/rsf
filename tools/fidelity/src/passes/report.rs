//! `fidelity passes` outputs: report.md (summary + per-channel tables), report.json, and per pass
//! `<name>-ref.png` / `-ours.png` (the shared display transform) and `-ssim.png`.

use super::PassResult;
use crate::heatmap;
use crate::img::Frame;
use crate::metrics::Maps;
use std::fmt::Write as _;
use std::path::Path;

pub fn write_images(
    dir: &Path,
    name: &str,
    v: &Frame,
    o: &Frame,
    maps: &Maps,
    mask: &[bool],
) -> Result<(), String> {
    let save = |suffix: &str, img: &image::RgbImage| {
        img.save(dir.join(format!("{name}-{suffix}.png")))
            .map_err(|e| format!("{name}-{suffix}.png: {e}"))
    };
    save("ref", &v.to_rgb8())?;
    save("ours", &o.resized(v.w, v.h).to_rgb8())?;
    save("ssim", &heatmap::ssim(&maps.ssim, mask))
}

fn opt(v: Option<f64>, digits: usize) -> String {
    v.map_or("-".into(), |x| format!("{x:.digits$}"))
}

fn key_numbers(r: &PassResult) -> String {
    let mut s = format!("SSIM {:.3}, edge F1 {:.3}", r.ssim, r.edge_f1);
    if r.exposure_ev.is_some() {
        let _ = write!(
            s,
            ", exposure {} EV, ΔE {}/{}",
            opt(r.exposure_ev, 2),
            opt(r.de_mean, 1),
            opt(r.de_p95, 1)
        );
    }
    for (k, v) in &r.extra {
        let _ = write!(s, ", {k} {v:.4}");
    }
    if !r.views_match {
        s.push_str(", views differ (alignment untrusted)");
    }
    s
}

pub fn markdown(title: &str, results: &[PassResult]) -> String {
    let mut md = format!(
        "# {title}\n\n| pass | status | vanilla pass (eid) | mask | key numbers |\n|---|---|---|---|---|\n"
    );
    for r in results {
        let what = match r.status {
            "compared" => key_numbers(r),
            _ => r.note.clone(),
        };
        let _ = writeln!(
            md,
            "| {} | {} | {} ({}) {} | {:?} | {} |",
            r.name, r.status, r.vanilla_pass, r.vanilla_eid, r.vanilla_format, r.mask, what
        );
    }
    for r in results.iter().filter(|r| !r.channels.is_empty()) {
        let _ = write!(
            md,
            "\n## {} (compared {:.1} % of pixels){}\n\n| channel | mean ref | mean ours | ratio | bias | mean abs | p95 abs | rmse | corr |\n|---|---|---|---|---|---|---|---|---|\n",
            r.name,
            100.0 * r.compared_fraction,
            if r.note.is_empty() {
                String::new()
            } else {
                format!(" — {}", r.note)
            }
        );
        for (n, c) in &r.channels {
            let _ = writeln!(
                md,
                "| {n} | {:.4} | {:.4} | {:.3} | {:+.4} | {:.4} | {:.4} | {:.4} | {:.3} |",
                c.mean_ref, c.mean_ours, c.ratio, c.bias, c.mean_abs, c.p95_abs, c.rmse, c.corr
            );
        }
    }
    md
}

pub fn write_reports(dir: &Path, title: &str, results: &[PassResult]) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("report.md"), markdown(title, results)).map_err(|e| e.to_string())?;
    let json = serde_json::to_string_pretty(results).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("report.json"), json).map_err(|e| e.to_string())
}
