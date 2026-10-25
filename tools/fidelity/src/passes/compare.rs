//! One pass of the map: find the vanilla target, load ours, mask, decode, measure.

use super::decode::{self, Decode, Img};
use super::{Ctx, MaskKind, PassResult, PassSpec, Sides, report, stats};
use crate::img::Frame;
use crate::metrics::measure;
use std::path::PathBuf;

fn ours_path(sides: &Sides, stem: &str) -> PathBuf {
    if stem == "frame" {
        sides.ours_frame.clone()
    } else {
        sides.ours.join(format!("{stem}.exr"))
    }
}

fn mask_of(ctx: &Ctx, kind: MaskKind, len: usize) -> Vec<bool> {
    if let (Some(s), MaskKind::Surface) = (&ctx.surface, kind)
        && s.len() == len
    {
        return s.clone();
    }
    if let (Some(w), MaskKind::Water) = (&ctx.water, kind)
        && w.len() == len
    {
        return w.clone();
    }
    match (&ctx.sky, kind) {
        (Some((sv, so)), MaskKind::Sky) if sv.len() == len => {
            sv.iter().zip(so).map(|(a, b)| *a && *b).collect()
        }
        (Some((sv, so)), MaskKind::Geometry) if sv.len() == len => {
            sv.iter().zip(so).map(|(a, b)| !*a && !*b).collect()
        }
        _ => vec![true; len],
    }
}

/// Normal angles / depth error / sky agreement, by decode kind.
fn extra(
    ctx: &Ctx,
    r: &mut PassResult,
    d: Decode,
    cv: &[(&str, Vec<f32>)],
    co: &[(&str, Vec<f32>)],
    mask: &[bool],
) {
    match d {
        Decode::Normal => {
            let a: Vec<Vec<f32>> = cv.iter().map(|c| c.1.clone()).collect();
            let b: Vec<Vec<f32>> = co.iter().map(|c| c.1.clone()).collect();
            let (mean, p95) = stats::normal_angle(&a, &b, mask);
            r.extra.insert("normal_angle_mean_deg", mean);
            r.extra.insert("normal_angle_p95_deg", p95);
        }
        Decode::Depth => {
            let (mean, p95) = stats::depth_relative(&cv[0].1, &co[0].1, mask);
            r.extra.insert("depth_rel_mean", mean);
            r.extra.insert("depth_rel_p95", p95);
            if let Some((sv, so)) = &ctx.sky {
                let agree = sv.iter().zip(so).filter(|(a, b)| a == b).count();
                r.extra
                    .insert("sky_agreement", agree as f64 / sv.len().max(1) as f64);
            }
        }
        _ => {}
    }
}

pub(super) fn compare_one(
    ctx: &Ctx,
    spec: &PassSpec,
    all: &[PassSpec],
    sides: &Sides,
) -> PassResult {
    let Some((label, eid, t)) = ctx.ex.find(spec, all) else {
        let why = format!(
            "no exported pass matches {:?} with target {}",
            spec.vanilla, spec.target
        );
        return PassResult::empty(spec, "no-vanilla", why);
    };
    let mut r = PassResult::empty(spec, "compared", String::new());
    (r.vanilla_pass, r.vanilla_eid, r.vanilla_format) = (label, eid, t.format.clone());
    let Some(stem) = &spec.ours else {
        r.status = "gap";
        r.note = spec.gap.clone().unwrap_or_default();
        return r;
    };
    let v = ctx.ex.load_target(sides.vanilla, t, spec.vanilla_srgb);
    let (v, o) = match (v, Img::load(&ours_path(sides, stem))) {
        (Ok(v), Ok(o)) => (v, o),
        (Err(e), _) => {
            return PassResult {
                status: "no-vanilla",
                note: e,
                ..r
            };
        }
        (_, Err(e)) => {
            return PassResult {
                status: "no-ours",
                note: e,
                ..r
            };
        }
    };
    let o = o.resized(v.w, v.h);
    let mask = mask_of(ctx, spec.mask, v.px.len());
    if spec.mask != MaskKind::All && ctx.sky.is_none() {
        r.note = "no depth on both sides: mask not applied".into();
    }
    let dv = (ctx.vanilla_depth.near, ctx.vanilla_depth.far);
    let dor = (ctx.ours_depth.near, ctx.ours_depth.far);
    let cv = decode::channels(&v, spec.decode, dv);
    let co = decode::channels(&o, spec.decode, dor);
    r.channels = cv
        .iter()
        .zip(&co)
        .map(|((n, a), (_, b))| (n.to_string(), stats::channel(a, b, &mask)))
        .collect();
    extra(ctx, &mut r, spec.decode, &cv, &co, &mask);
    let scale = 0.18 / decode::mean_luma(&v).max(1e-6);
    let (fv, fo): (Frame, Frame) = (
        decode::display(&v, spec.decode, dv, scale),
        decode::display(&o, spec.decode, dor, scale),
    );
    let (m, maps) = measure(&fv, &fo, &[], Some(&mask), 60.0, 1.0);
    (r.ssim, r.edge_f1, r.shift, r.scale, r.views_match) =
        (m.ssim, m.edge_f1, m.shift, m.scale, m.views_match);
    r.compared_fraction = m.compared_fraction;
    if matches!(spec.decode, Decode::Rgb | Decode::Hdr | Decode::Ldr) {
        (r.exposure_ev, r.de_mean, r.de_p95) =
            (Some(m.exposure_ev), Some(m.de_mean), Some(m.de_p95));
    }
    if let Err(e) = report::write_images(sides.out, &spec.name, &fv, &fo, &maps, &mask) {
        r.note = e;
    }
    r
}
