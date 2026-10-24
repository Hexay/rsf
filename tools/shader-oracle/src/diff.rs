//! Per-target, per-channel error statistics and images: reference, ours (both clamped to 0..1
//! for viewing) and an abs-error heatmap (max over channels; black 0, white >= `HEAT_FULL`).

use crate::assets::Res;
use crate::scene::Target;
use std::path::Path;

/// Abs error that saturates the heatmap.
pub const HEAT_FULL: f32 = 0.05;

#[derive(Debug, Clone, Copy, Default)]
pub struct Channel {
    pub max_abs: f32,
    pub p99_abs: f32,
    pub mean_abs: f32,
    /// Largest |a - b| / max(|a|, |b|, 1e-3).
    pub max_rel: f32,
    /// Pixels where exactly one side is NaN/inf.
    pub non_finite: usize,
    /// Pixels where only one side wrote (the other kept the clear value: discard).
    pub coverage: usize,
    /// Channel means (finite pixels), reference and ours: a bias the abs stats hide in noise.
    pub mean_ref: f32,
    pub mean_ours: f32,
}

#[derive(Debug, Clone, Default)]
pub struct TargetDiff {
    pub channels: [Channel; 4],
    /// Pixel (x, y) of the largest error and both values there.
    pub worst: (u32, u32, [f32; 4], [f32; 4]),
}

impl TargetDiff {
    pub fn max_abs(&self) -> f32 {
        self.channels.iter().map(|c| c.max_abs).fold(0.0, f32::max)
    }
    pub fn p99_abs(&self) -> f32 {
        self.channels.iter().map(|c| c.p99_abs).fold(0.0, f32::max)
    }
}

pub fn compare(a: &Target, b: &Target) -> TargetDiff {
    let mut out = TargetDiff::default();
    let mut worst = -1.0f32;
    for c in 0..4 {
        let mut errs: Vec<f32> = Vec::with_capacity(a.pixels.len());
        let (mut sum_a, mut sum_b) = (0f64, 0f64);
        let ch = &mut out.channels[c];
        for (i, (pa, pb)) in a.pixels.iter().zip(&b.pixels).enumerate() {
            let (x, y) = (pa[c], pb[c]);
            if x.is_finite() != y.is_finite() {
                ch.non_finite += 1;
                continue;
            }
            if !x.is_finite() {
                continue;
            }
            if (*pa == [0.0; 4]) != (*pb == [0.0; 4]) {
                ch.coverage += 1;
            }
            let e = (x - y).abs();
            ch.max_rel = ch.max_rel.max(e / x.abs().max(y.abs()).max(1e-3));
            if e > worst {
                worst = e;
                out.worst = (i as u32 % a.width, i as u32 / a.width, *pa, *pb);
            }
            errs.push(e);
            sum_a += f64::from(x);
            sum_b += f64::from(y);
        }
        if errs.is_empty() {
            continue;
        }
        let n = errs.len() as f64;
        (ch.mean_ref, ch.mean_ours) = ((sum_a / n) as f32, (sum_b / n) as f32);
        ch.mean_abs = errs.iter().sum::<f32>() / errs.len() as f32;
        errs.sort_by(f32::total_cmp);
        ch.max_abs = errs[errs.len() - 1];
        ch.p99_abs = errs[(errs.len() * 99 / 100).min(errs.len() - 1)];
    }
    out
}

fn to_u8(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

fn save(path: &Path, t: &Target, f: impl Fn(&[f32; 4], usize) -> [u8; 4]) -> Res<()> {
    let mut buf = Vec::with_capacity(t.pixels.len() * 4);
    for (i, p) in t.pixels.iter().enumerate() {
        buf.extend_from_slice(&f(p, i));
    }
    image::save_buffer(path, &buf, t.width, t.height, image::ColorType::Rgba8)?;
    Ok(())
}

/// Writes `<stem>-ref.png`, `<stem>-ours.png`, `<stem>-heat.png` into `dir`.
pub fn write_images(dir: &Path, stem: &str, a: &Target, b: &Target) -> Res<()> {
    std::fs::create_dir_all(dir)?;
    let view = |p: &[f32; 4], _: usize| [to_u8(p[0]), to_u8(p[1]), to_u8(p[2]), 255];
    save(&dir.join(format!("{stem}-ref.png")), a, view)?;
    save(&dir.join(format!("{stem}-ours.png")), b, view)?;
    save(&dir.join(format!("{stem}-heat.png")), a, |p, i| {
        let q = &b.pixels[i];
        let e = (0..4).map(|c| (p[c] - q[c]).abs()).fold(0.0, f32::max);
        let v = if e.is_finite() { e / HEAT_FULL } else { 1.0 };
        [to_u8(v), to_u8(v * 0.6), to_u8(v * 0.2), 255]
    })
}

/// One table row: `name | max | p99 | mean | per-channel max`.
pub fn row(name: &str, d: &TargetDiff) -> String {
    let ch: Vec<String> = d
        .channels
        .iter()
        .map(|c| format!("{:.2e}", c.max_abs))
        .collect();
    let mean = d.channels.iter().map(|c| c.mean_abs).sum::<f32>() / 4.0;
    let cov = d.channels.iter().map(|c| c.coverage).max().unwrap_or(0);
    let nf = d.channels.iter().map(|c| c.non_finite).max().unwrap_or(0);
    let ratio: Vec<String> = d.channels[..3]
        .iter()
        .map(|c| match c.mean_ref.abs() > 1e-6 {
            true => format!("{:.3}", c.mean_ours / c.mean_ref),
            false => "-".into(),
        })
        .collect();
    format!(
        "| {name} | {:.3e} | {:.3e} | {mean:.3e} | {} | {} | {cov} | {nf} |",
        d.max_abs(),
        d.p99_abs(),
        ch.join(" / "),
        ratio.join(" / ")
    )
}

pub const HEADER: &str = "| target | max abs | p99 abs | mean abs | max r / g / b / a | mean ours/ref r / g / b | coverage px | non-finite px |\n|---|---|---|---|---|---|---|---|";
