//! Per-scene metrics of ours against the reference, pass/fail per threshold, and a likely cause.
//! Definitions: docs/client/FIDELITY.md § Metrics.

use crate::align::{Alignment, align, implied_fov_deg, view_error_deg};
use crate::color::{ciede2000, luminance, srgb_to_lab, srgb_to_linear};
use crate::edges::{EDGE_FRACTION, edge_map, overlap, sobel};
use crate::img::{Frame, Plane, mask};
use crate::scenes::Thresholds;
use crate::ssim::{masked_mean, ssim};
use serde::Serialize;

/// Below this gradient NCC at the best alignment the frames show different views, and every
/// geometry number would be a plausible-looking artefact. Calibration: docs/client/FIDELITY.md.
pub const MIN_ALIGN_NCC: f64 = 0.2;
/// ... or when the correlation peak barely stands out of its neighbourhood.
pub const MIN_PEAK_MARGIN: f64 = 0.15;
/// A best scale or shift at (or near) the search's bounds is also a non-match.
const MAX_SCALE_DEV: f64 = 0.075;
const MAX_SHIFT_FRAC: f64 = 0.08;

#[derive(Debug, Clone, Serialize)]
pub struct Metrics {
    /// The alignment is trustworthy; when false only `view_match` is judged.
    pub views_match: bool,
    pub de_mean: f64,
    pub de_p95: f64,
    pub ssim: f64,
    pub ssim_ms: f64,
    pub edge_precision: f64,
    pub edge_recall: f64,
    pub edge_f1: f64,
    pub shift: [f64; 2],
    pub scale: f64,
    pub parallax_px: f64,
    pub align_ncc: f64,
    pub peak_margin: f64,
    /// log2(ours / reference) of the mean linear luminance.
    pub exposure_ev: f64,
    /// Equivalent view error of ours, degrees (positive = turned right / down).
    pub yaw_err_deg: f64,
    pub pitch_err_deg: f64,
    /// Ours' vertical FOV implied by `scale`.
    pub fov_ours_deg: f64,
    pub compared_fraction: f64,
    /// `[x0, y0, x1, y1, dx, dy]` residual shift per tile (null = untextured or no clear peak).
    pub tiles: Vec<[f64; 6]>,
}

/// Per-pixel maps for the heatmaps.
pub struct Maps {
    pub w: usize,
    pub h: usize,
    pub de: Plane,
    pub ssim: Plane,
    pub edges_ref: Vec<bool>,
    pub edges_ours: Vec<bool>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Failure {
    pub metric: &'static str,
    pub value: f64,
    pub limit: f64,
}

/// Measures `ours` against `reference` (ours is resampled to the reference's size first).
/// Masked pixels (`masks`, and `valid` false) are copied from the reference into ours so they
/// cannot disturb windowed metrics near the mask edge, and are left out of every mean. `vfov` is
/// the reference's vertical FOV; `zoom` what was already applied to ours to match it.
pub fn measure(
    reference: &Frame,
    ours: &Frame,
    masks: &[[f32; 4]],
    valid: Option<&[bool]>,
    vfov: f64,
    zoom: f64,
) -> (Metrics, Maps) {
    let (w, h) = (reference.w, reference.h);
    let mut ours = ours.resized(w, h);
    let mut m = mask(w, h, masks);
    if let Some(v) = valid.filter(|v| v.len() == m.len()) {
        m.iter_mut().zip(v).for_each(|(a, b)| *a &= *b);
    }
    for (i, keep) in m.iter().enumerate() {
        if !keep {
            ours.px[i] = reference.px[i];
        }
    }
    let de = Plane {
        w,
        h,
        v: reference
            .px
            .iter()
            .zip(&ours.px)
            .map(|(a, b)| ciede2000(srgb_to_lab(*a), srgb_to_lab(*b)))
            .collect(),
    };
    let mut kept: Vec<f32> =
        de.v.iter()
            .zip(&m)
            .filter(|(_, k)| **k)
            .map(|(v, _)| *v)
            .collect();
    let de_mean = masked_mean(&de, &m);
    let de_p95 = if kept.is_empty() {
        0.0
    } else {
        let k = (kept.len() as f64 * 0.95) as usize;
        let k = k.min(kept.len() - 1);
        f64::from(*kept.select_nth_unstable_by(k, f32::total_cmp).1)
    };
    let (la, lb) = (reference.luma(), ours.luma());
    let (s, s_ms, ssim_plane) = ssim(&la, &lb, &m);
    let (ga, gb) = (sobel(&la), sobel(&lb));
    let (ea, eb) = (
        edge_map(&ga, &m, EDGE_FRACTION),
        edge_map(&gb, &m, EDGE_FRACTION),
    );
    let (precision, recall, f1) = overlap(&ea, &eb, w, h);
    let al: Alignment = align(&ga, &gb, &m);
    let mean_lum = |f: &Frame| {
        let (sum, n) =
            f.px.iter()
                .zip(&m)
                .filter(|(_, k)| **k)
                .fold((0.0f64, 0usize), |(s, n), (p, _)| {
                    (s + f64::from(luminance(p.map(srgb_to_linear))), n + 1)
                });
        sum / n.max(1) as f64
    };
    let exposure_ev = (mean_lum(&ours).max(1e-6) / mean_lum(reference).max(1e-6)).log2();
    let (yaw_err_deg, pitch_err_deg) = view_error_deg(al.shift, h, vfov);
    let views_match = al.ncc >= MIN_ALIGN_NCC
        && al.peak_margin >= MIN_PEAK_MARGIN
        && (al.scale - 1.0).abs() < MAX_SCALE_DEV
        && al.shift[0].hypot(al.shift[1]) < MAX_SHIFT_FRAC * w as f64;
    let metrics = Metrics {
        views_match,
        de_mean,
        de_p95,
        ssim: s,
        ssim_ms: s_ms,
        edge_precision: precision,
        edge_recall: recall,
        edge_f1: f1,
        shift: al.shift,
        scale: al.scale,
        parallax_px: al.parallax_px,
        align_ncc: al.ncc,
        peak_margin: al.peak_margin,
        exposure_ev,
        yaw_err_deg,
        pitch_err_deg,
        fov_ours_deg: implied_fov_deg(al.scale / zoom, vfov),
        compared_fraction: m.iter().filter(|k| **k).count() as f64 / m.len().max(1) as f64,
        tiles: al.tiles,
    };
    let maps = Maps {
        w,
        h,
        de,
        ssim: ssim_plane,
        edges_ref: ea,
        edges_ours: eb,
    };
    (metrics, maps)
}

/// Every threshold the metrics miss; frames that do not show the same view fail `view_match`
/// alone, since no other number means anything then.
pub fn judge(m: &Metrics, t: &Thresholds) -> Vec<Failure> {
    if !m.views_match {
        return vec![Failure {
            metric: "view_match",
            value: m.align_ncc,
            limit: MIN_ALIGN_NCC,
        }];
    }
    let checks = [
        ("de_mean", m.de_mean, t.de_mean, m.de_mean > t.de_mean),
        ("de_p95", m.de_p95, t.de_p95, m.de_p95 > t.de_p95),
        ("ssim", m.ssim, t.ssim, m.ssim < t.ssim),
        ("edge_f1", m.edge_f1, t.edge_f1, m.edge_f1 < t.edge_f1),
        (
            "shift_px",
            m.shift[0].hypot(m.shift[1]),
            t.shift_px,
            m.shift[0].hypot(m.shift[1]) > t.shift_px,
        ),
        (
            "scale_err",
            (m.scale - 1.0).abs(),
            t.scale_err,
            (m.scale - 1.0).abs() > t.scale_err,
        ),
        (
            "parallax_px",
            m.parallax_px,
            t.parallax_px,
            m.parallax_px > t.parallax_px,
        ),
        (
            "exposure_ev",
            m.exposure_ev.abs(),
            t.exposure_ev,
            m.exposure_ev.abs() > t.exposure_ev,
        ),
    ];
    checks
        .into_iter()
        .filter(|c| c.3)
        .map(|(metric, value, limit, _)| Failure {
            metric,
            value,
            limit,
        })
        .collect()
}

/// Likely causes, most specific first, from which metrics failed.
pub fn diagnose(m: &Metrics, failed: &[Failure], vfov: f64) -> Vec<String> {
    let has = |name: &str| failed.iter().any(|f| f.metric == name);
    let mut out = Vec::new();
    if has("view_match") {
        out.push(format!(
            "views don't match (alignment NCC {:.2} < {MIN_ALIGN_NCC}): check both clients' poses before any metric",
            m.align_ncc
        ));
    }
    if has("scale_err") {
        out.push(format!(
            "FOV mismatch: ours ≈ {:.2}° vs {vfov:.2}° (scale {:.4})",
            m.fov_ours_deg, m.scale
        ));
    }
    if has("shift_px") {
        out.push(format!(
            "view direction mismatch: ours turned {:+.2}° yaw, {:+.2}° pitch (offset {:+.1},{:+.1} px)",
            m.yaw_err_deg, m.pitch_err_deg, m.shift[0], m.shift[1]
        ));
    }
    if has("parallax_px") {
        out.push(format!(
            "camera position mismatch: tiles disagree by up to {:.1} px (parallax)",
            m.parallax_px
        ));
    }
    if has("exposure_ev") {
        out.push(format!(
            "exposure/brightness: ours ×{:.3} mean luminance ({:+.2} EV)",
            m.exposure_ev.exp2(),
            m.exposure_ev
        ));
    }
    let geometry = has("scale_err") || has("shift_px") || has("parallax_px");
    if !geometry && (has("de_mean") || has("de_p95")) {
        out.push("colour/material: see the ΔE heatmap's hot spots".into());
    }
    if !geometry && (has("ssim") || has("edge_f1")) {
        out.push("structure: missing/extra geometry or texture detail (SSIM/edge maps)".into());
    }
    out
}

#[cfg(test)]
#[path = "metrics_tests.rs"]
mod tests;
